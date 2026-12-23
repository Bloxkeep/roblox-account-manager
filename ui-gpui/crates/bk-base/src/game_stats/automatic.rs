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
    latest: Option<std::sync::Arc<Mutex<Vec<Seen>>>>,
}

static COLLECTOR: Mutex<Collector> = Mutex::new(Collector {
    child: None,
    latest: None,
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
        collector.latest = None;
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
        .arg("--status-stdout")
        .arg("--setups-dir")
        .arg(super::setup::dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(log_file().map_or_else(Stdio::null, Stdio::from));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|_| Error::Launch)?;
    let pid = child.id();
    let latest = std::sync::Arc::new(Mutex::new(Vec::new()));
    let sink = latest.clone();
    let pipe = child.stdout.take().expect("piped stdout");
    if crate::threads::own("stats-status", move || {
        read_status(std::io::BufReader::new(pipe), &sink);
        sink.hold().clear();
        ended(pid);
    })
    .is_err()
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(Error::Launch);
    }
    collector.latest = Some(latest);
    collector.child = Some(child);
    collector.status = Status::Running;
    Ok(())
}

/// The collector `pid` closed its pipe: one that wasn't stopped ended by itself, and with tracking on is started again
/// (a run of days would otherwise have no numbers till someone opens the page), a few times in ten minutes at most.
fn ended(pid: u32) {
    use std::time::{Duration, Instant};
    const TRIES: usize = 3;
    const WITHIN: Duration = Duration::from_secs(600);
    static STARTED: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
    if COLLECTOR.hold().child.as_ref().is_none_or(|c| c.id() != pid) {
        return;
    }
    crate::threads::after(Duration::from_secs(5), || {
        if status() != Status::Exited || !wanted_file().is_file() {
            return;
        }
        let mut started = STARTED.hold();
        started.retain(|at| at.elapsed() < WITHIN);
        if started.len() >= TRIES {
            crate::hooks::note("Game stats: the collector ended by itself again and again; not started again.");
            return;
        }
        started.push(Instant::now());
        crate::hooks::note(&match start() {
            Ok(()) => "Game stats: the collector ended by itself and was started again.".to_string(),
            Err(e) => format!("Game stats: the collector ended by itself and didn't start again ({e:?})."),
        });
    });
}

/// Turns tracking on or off from the page's button, and keeps the choice: with it on, the collector is started
/// again each time Bloxkeep opens (an update's restart included).
pub fn turn(on: bool) -> Result<(), Error> {
    let r = if on { start() } else { stop() };
    if r.is_ok() {
        let mark = wanted_file();
        let _ = if on {
            std::fs::write(&mark, b"on")
        } else {
            std::fs::remove_file(&mark).or(Ok(()))
        };
    }
    r
}

/// Starts the collector when tracking was left on. Called once as Bloxkeep opens.
pub fn resume() {
    if wanted_file().is_file() {
        if let Err(e) = start() {
            crate::hooks::note(&format!(
                "Game stats: tracking was on, the collector didn't start again ({e:?})."
            ));
        }
    }
}

fn wanted_file() -> std::path::PathBuf {
    super::data_dir().join("game-stats-tracking")
}

/// Its errors reading or sending, with their times: kept beside the numbers, started afresh past 512 KB.
fn log_file() -> Option<std::fs::File> {
    let path = super::data_dir().join("game-stats-collector.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 512 * 1024) {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok()?;
    let _ = std::io::Write::write_all(
        &mut file,
        format!(
            "[{}] Bloxkeep started the collector
",
            crate::time::iso(crate::time::now_secs())
        )
        .as_bytes(),
    );
    Some(file)
}

/// One Roblox process as the collector last told of it.
#[derive(Clone, Debug, PartialEq, Default, serde::Deserialize)]
#[serde(default)]
pub struct Seen {
    #[serde(rename = "userId")]
    pub user: i64,
    #[serde(rename = "placeId")]
    pub place: i64,
    pub reports: u64,
    #[serde(rename = "lastSentAt")]
    pub sent_at: Option<i64>,
    #[serde(rename = "lastError")]
    pub error: Option<String>,
}

/// A fresh channel per launch prevents late frames from an old child reaching a new session.
fn read_status(mut reader: impl std::io::BufRead, latest: &Mutex<Vec<Seen>>) {
    use std::io::{BufRead, Read};
    const LIMIT: u64 = 4 * 1024 * 1024;
    let mut line = Vec::new();
    loop {
        line.clear();
        let Ok(n) = reader.by_ref().take(LIMIT).read_until(b'\n', &mut line) else {
            break;
        };
        if n == 0 {
            break;
        }
        if !line.ends_with(b"\n") {
            if reader.skip_until(b'\n').is_err() {
                break;
            }
            continue;
        }
        if let Some(list) = line.strip_prefix(b"BK_STATUS_V1 ").and_then(decode_status) {
            *latest.hold() = list;
        }
    }
}

pub fn seen() -> Vec<Seen> {
    if status() != Status::Running {
        return Vec::new();
    }
    COLLECTOR
        .hold()
        .latest
        .as_ref()
        .map(|s| s.hold().clone())
        .unwrap_or_default()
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
    collector.latest = None;
    collector.status = Status::Stopped;
    Ok(())
}

fn decode_status(bytes: &[u8]) -> Option<Vec<Seen>> {
    #[derive(serde::Deserialize)]
    struct StatusFrame {
        processes: std::collections::BTreeMap<String, Option<Seen>>,
    }
    let status = serde_json::from_slice::<StatusFrame>(bytes).ok()?;
    Some(status.processes.into_values().flatten().collect())
}

#[cfg(test)]
#[test]
fn status_handles_partial_writes_and_missing_fields() {
    assert!(decode_status(br#"{"processes":{"#).is_none());
    let entries =
        decode_status(br#"{"processes":{"1":{"userId":5,"placeId":9,"lastSentAt":23},"2":null}}"#)
            .unwrap();
    assert_eq!(
        entries,
        vec![Seen {
            user: 5,
            place: 9,
            sent_at: Some(23),
            ..Seen::default()
        }]
    );
}

#[test]
fn status_stream_ignores_noise_truncation_and_malformed_updates() {
    let latest = Mutex::new(Vec::new());
    read_status(&b"note\nBK_STATUS_V1 {\"processes\":{\"1\":{\"userId\":42}}}\r\nBK_STATUS_V1 bad\nBK_STATUS_V1 {\"processes\":{}}"[..], &latest);
    assert_eq!(latest.hold()[0].user, 42);
    read_status(&b"BK_STATUS_V1 {\"processes\":{}}\n"[..], &latest);
    assert!(latest.hold().is_empty());
}
