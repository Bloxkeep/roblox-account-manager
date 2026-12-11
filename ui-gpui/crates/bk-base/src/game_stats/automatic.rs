use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use crate::threads::Hold;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Stopped,
    Running,
    Exited,
}

struct Collector {
    child: Option<Child>,
    status: Status,
}

static COLLECTOR: Mutex<Collector> = Mutex::new(Collector {
    child: None,
    status: Status::Stopped,
});

pub fn status() -> Status {
    let mut collector = COLLECTOR.hold();
    if collector
        .child
        .as_mut()
        .is_some_and(|child| matches!(child.try_wait(), Ok(Some(_))))
    {
        collector.child = None;
        collector.status = Status::Exited;
    }
    collector.status
}

#[derive(Debug)]
pub enum Error {
    Missing,
    Launch,
    Stop,
}

pub fn start() -> Result<(), Error> {
    let mut collector = COLLECTOR.hold();
    if collector.child.is_some() {
        return Ok(());
    }
    let app = std::env::current_exe().map_err(|_| Error::Launch)?;
    let executable = app.with_file_name("BloxkeepStats.exe");
    if !executable.is_file() {
        return Err(Error::Missing);
    }
    // (The ready-made setups, where the collector looks for them.)
    super::setup::write_ready_made();
    // (And each game's kind, where the collector looks for it.)
    crate::threads::run(super::setup::note_kept_genres);
    let mut command = Command::new(executable);
    command
        .args(["--collect", "--port"])
        .arg(super::PORT.to_string())
        .arg("--parent-pid")
        .arg(std::process::id().to_string())
        .arg("--status-file")
        .arg(status_file())
        .arg("--setups-dir")
        .arg(super::setup::dir())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log_file().map_or_else(Stdio::null, Stdio::from));
    // (A status left by an earlier run would say things about processes this one hasn't looked at yet.)
    let _ = std::fs::remove_file(status_file());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    collector.child = Some(command.spawn().map_err(|_| Error::Launch)?);
    collector.status = Status::Running;
    Ok(())
}

/// Turns tracking on or off from the page's button, and keeps the choice: with it on, the collector is started
/// again each time Bloxkeep opens (an update's restart included).
pub fn turn(on: bool) -> Result<(), Error> {
    let r = if on { start() } else { stop() };
    if r.is_ok() {
        let mark = wanted_file();
        let _ = if on { std::fs::write(&mark, b"on") } else { std::fs::remove_file(&mark).or(Ok(())) };
    }
    r
}

/// Starts the collector when tracking was left on. Called once as Bloxkeep opens.
pub fn resume() {
    if wanted_file().is_file() {
        if let Err(e) = start() {
            crate::hooks::note(&format!("Game stats: tracking was on, the collector didn't start again ({e:?})."));
        }
    }
}

fn wanted_file() -> std::path::PathBuf {
    super::data_dir().join("game-stats-tracking")
}

/// What the collector says it did (`--status-file`, written by it as things change).
fn status_file() -> std::path::PathBuf {
    super::data_dir().join("game-stats-collector.json")
}

/// Its errors reading or sending, with their times: kept beside the numbers, started afresh past 512 KB.
fn log_file() -> Option<std::fs::File> {
    let path = super::data_dir().join("game-stats-collector.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 512 * 1024) {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).ok()?;
    let _ = std::io::Write::write_all(&mut file, format!("[{}] Bloxkeep started the collector
", crate::time::iso(crate::time::now_secs())).as_bytes());
    Some(file)
}

/// One Roblox process as the collector last told of it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Seen {
    pub user: i64,
    pub place: i64,
    pub reports: u64,
    pub sent_at: Option<i64>,
    pub error: Option<String>,
}

/// The Roblox processes the collector is looking at, read from its status (at most once a second).
pub fn seen() -> Vec<Seen> {
    static LAST: Mutex<Option<(std::time::Instant, Vec<Seen>)>> = Mutex::new(None);
    if status() != Status::Running {
        return Vec::new();
    }
    let mut last = LAST.hold();
    if let Some((at, list)) = last.as_ref().filter(|(at, _)| at.elapsed().as_secs() < 1) {
        let _ = at;
        return list.clone();
    }
    let list: Vec<Seen> = std::fs::read(status_file())
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("processes")?.as_object().cloned())
        .map(|m| {
            m.values()
                .map(|p| Seen {
                    user: p.get("userId").and_then(serde_json::Value::as_i64).unwrap_or(0),
                    place: p.get("placeId").and_then(serde_json::Value::as_i64).unwrap_or(0),
                    reports: p.get("reports").and_then(serde_json::Value::as_u64).unwrap_or(0),
                    sent_at: p.get("lastSentAt").and_then(serde_json::Value::as_i64),
                    error: p.get("lastError").and_then(serde_json::Value::as_str).map(str::to_owned),
                })
                .collect()
        })
        .unwrap_or_default();
    *last = Some((std::time::Instant::now(), list.clone()));
    list
}

pub fn stop() -> Result<(), Error> {
    let mut collector = COLLECTOR.hold();
    if let Some(child) = collector.child.as_mut() {
        if child.kill().is_err() && !matches!(child.try_wait(), Ok(Some(_))) {
            return Err(Error::Stop);
        }
        child.wait().map_err(|_| Error::Stop)?;
    }
    collector.child = None;
    collector.status = Status::Stopped;
    Ok(())
}
