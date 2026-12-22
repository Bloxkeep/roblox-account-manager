// What Bloxkeep's own uninstaller does, and the watch over an update's restart, in Bloxkeep.exe itself. Until 1.1.11
// both were BloxkeepUninstall.exe, a small .NET program shipped beside the app (Installer/Setup/Setup.cs built without
// Velopack's installer in it): antivirus programs took that file for a stealer (an unsigned little program that copies
// itself to %TEMP%, reads a log and posts it to a workers.dev address) and blocked the whole update package with it.
// The windows these run are the interface's (setup_window.rs); this is the work under them, on any thread.
//
//   Bloxkeep.exe --uninstall [--silent] [--delete-data]
//       Installed apps › Uninstall. Run from inside the program folder, which is about to go: carries on from a copy
//       in %TEMP% (`relaunch_from_temp`), which then has `--root <folder>`.
//   Bloxkeep.exe --updating <version> --wait-pid <pid> --app <Bloxkeep.exe> --data <folder> [--quiet]
//       The watch over "Restart to update", started by the app from a copy in %TEMP% as it quits (relaunch.rs).
use std::{
    path::{Path, PathBuf},
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use regex::Regex;
use serde_json::json;
use sha2::{Digest, Sha256};
use windows_sys::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject},
};

use super::{
    app::{feedback, online},
    program, vault,
    win_kit::{Hive, RegKey, from_wide, wide},
};

pub const UNINSTALL_ARG: &str = "--uninstall";
pub const UPDATING_ARG: &str = "--updating";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\BloxkeepApp";
/// The folders in %TEMP% the copies run from, removed once they are done.
const UNINSTALL_DIR: &str = "Bloxkeep-Uninstall-";
const UPDATING_DIR: &str = "Bloxkeep-Updating-";

/// This run is one of these (its first argument): the window and the work here, nothing of the app.
pub fn is_setup_run(args: &[String]) -> bool {
    matches!(args.get(1).map(String::as_str), Some(UNINSTALL_ARG) | Some(UPDATING_ARG))
}

/// The value after `name`, as the C#'s Arg.
pub fn arg(args: &[String], name: &str) -> Option<String> {
    let at = args.iter().position(|a| a.eq_ignore_ascii_case(name))?;
    args.get(at + 1).cloned()
}

pub fn has(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a.eq_ignore_ascii_case(name))
}

// ---- language ------------------------------------------------------------------------------------------------------

/// English or Vietnamese, as the installer windows always were.
static VI: AtomicBool = AtomicBool::new(false);

pub fn vi() -> bool {
    VI.load(Ordering::Relaxed)
}

pub fn set_vi(on: bool) {
    VI.store(on, Ordering::Relaxed);
}

/// `en` or `vi`, as this run says it.
pub fn s(en: &str, vi_text: &str) -> String {
    if vi() { vi_text.to_string() } else { en.to_string() }
}

/// The language Bloxkeep already uses on this PC, else Windows' display language; `forced` (--lang) first.
pub fn pick_vietnamese(forced: Option<&str>) -> bool {
    if let Some(f) = forced {
        return f == "vi";
    }
    static LANG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""language"\s*:\s*"(\w+)""#).expect("language pattern"));
    if let Ok(text) = std::fs::read_to_string(data_dir().join("prefs.json")) {
        if let Some(m) = LANG.captures(&text) {
            return &m[1] == "vi";
        }
    }
    // SAFETY: plain call.
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    id & 0x3ff == 0x2a // LANG_VIETNAMESE
}

// ---- where things are ----------------------------------------------------------------------------------------------

pub fn data_dir() -> PathBuf {
    vault::data_dir().to_path_buf()
}

pub fn local_app_data() -> PathBuf {
    bk_base::data_folder::local_app_data()
}

/// Velopack's own log: what went wrong in an install or uninstall.
pub fn velopack_log() -> PathBuf {
    local_app_data().join("velopack").join("velopack.log")
}

/// Where Velopack's Update.exe writes how an update was installed.
pub fn update_log() -> PathBuf {
    local_app_data().join("velopack").join("velopack_BloxkeepApp.log")
}

/// A vault is kept here: the accounts stay after an uninstall that kept them.
pub fn has_data() -> bool {
    data_dir().join("vault.rmv").is_file()
}

/// An installed Bloxkeep: Velopack's Update.exe with current\Bloxkeep.exe, not a portable copy.
fn is_bloxkeep_folder(dir: &Path) -> bool {
    dir.join("Update.exe").is_file() && dir.join("current").join("Bloxkeep.exe").is_file() && !dir.join(".portable").exists() && !dir.join("data").is_dir()
}

/// The install folder of a program folder (its current\), if it is one.
pub fn root_of(dir: &Path) -> Option<PathBuf> {
    let parent = dir.parent()?;
    (dir.file_name()?.to_string_lossy().eq_ignore_ascii_case("current") && parent.join("Update.exe").is_file()).then(|| parent.to_path_buf())
}

/// Where Installed apps says Bloxkeep is, if it is there.
pub fn existing_install() -> Option<PathBuf> {
    let key = RegKey::open(Hive::CurrentUser, UNINSTALL_KEY, false).ok()??;
    let at = key.get_string("InstallLocation")?;
    let at = PathBuf::from(at.trim_end_matches(['\\', '/']));
    is_bloxkeep_folder(&at).then_some(at)
}

/// The version installed in a folder, as Velopack wrote it (current\sq.version).
pub fn installed_version(root: &Path) -> Option<String> {
    static VERSION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<version>([0-9A-Za-z.+-]{1,30})</version>").expect("version pattern"));
    let text = std::fs::read_to_string(root.join("current").join("sq.version")).ok()?;
    VERSION.captures(&text).map(|m| m[1].to_string())
}

/// This program's own version (the build's), for the window's line.
pub fn own_version() -> String {
    let v = option_env!("BLOXKEEP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    v.split('+').next().unwrap_or(v).to_string()
}

/// Settings › Add me to the online count, as the app saved it (on unless turned off): read before uninstalling, which
/// may delete prefs.json.
pub fn counts_online() -> bool {
    static OFF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""countOnline"\s*:\s*false"#).expect("count pattern"));
    let prefs = data_dir().join("prefs.json");
    if !prefs.exists() {
        return true;
    }
    std::fs::read_to_string(prefs).map(|t| !OFF.is_match(&t)).unwrap_or(false)
}

/// "new", "week" or "old", as the app says it in its beats; None without a data folder.
pub fn install_age() -> Option<String> {
    data_dir().is_dir().then(|| online::install_age().to_string())
}

// ---- the running app -----------------------------------------------------------------------------------------------

pub fn app_running() -> bool {
    program::app_running()
}

// ---- the copy in %TEMP% --------------------------------------------------------------------------------------------

/// This program copied into a new folder of %TEMP% named `prefix`…; the copy's path.
fn copy_to_temp(prefix: &str) -> std::io::Result<PathBuf> {
    let me = std::env::current_exe()?;
    let dir = std::env::temp_dir().join(format!("{prefix}{}", &super::base::new_guid().simple().to_string()[..8]));
    std::fs::create_dir_all(&dir)?;
    let copy = dir.join("Bloxkeep.exe");
    std::fs::copy(&me, &copy)?;
    Ok(copy)
}

/// Installed apps runs the uninstaller inside the program folder, which is about to be deleted: carry on from a copy.
pub fn relaunch_from_temp(root: &Path, args: &[String]) -> std::io::Result<()> {
    let copy = copy_to_temp(UNINSTALL_DIR)?;
    let mut command = std::process::Command::new(&copy);
    command.current_dir(copy.parent().unwrap_or(Path::new(".")));
    command.arg(UNINSTALL_ARG).arg("--root").arg(root).args(["--lang", if vi() { "vi" } else { "en" }]);
    for flag in ["--silent", "--delete-data"] {
        if has(args, flag) {
            command.arg(flag);
        }
    }
    command.spawn().map(drop)
}

/// The watch over an update's restart, started from a copy in %TEMP% (the program folder is about to be replaced).
pub fn start_update_watch(version: Option<&str>, lang: &str, root: &Path, quiet: bool) -> std::io::Result<()> {
    let copy = copy_to_temp(UPDATING_DIR)?;
    let mut command = std::process::Command::new(&copy);
    command.current_dir(copy.parent().unwrap_or(Path::new(".")));
    command.args([UPDATING_ARG, version.unwrap_or(""), "--lang", lang, "--wait-pid", &std::process::id().to_string()]);
    command.arg("--app").arg(root.join("Bloxkeep.exe"));
    command.arg("--data").arg(vault::data_dir());
    if quiet {
        command.arg("--quiet");
    }
    command.spawn().map(drop)
}

/// The copy in %TEMP% can't delete itself while it runs: a moment after it ends, cmd does (uninstall only: nothing of
/// Bloxkeep starts after that one; the update watch's copies go at the app's next start, `remove_old_copies`).
pub fn remove_temp_copy() {
    let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) else { return };
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = std::env::temp_dir();
    let in_temp = dir.parent().is_some_and(|p| same_path(p, &temp));
    if !name.starts_with(UNINSTALL_DIR) || !in_temp {
        return;
    }
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let line = format!("/C choice /C Y /N /D Y /T 3 >NUL & rmdir /s /q \"{}\"", dir.display());
    let _ = std::process::Command::new("cmd.exe").raw_arg(line).current_dir(&temp).creation_flags(CREATE_NO_WINDOW).spawn();
}

/// At the app's start: the folders the update watch and the uninstaller ran from, left in %TEMP%. Only those a while
/// old (a watch may still be closing its window as the new version starts).
pub fn remove_old_copies() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !(name.starts_with(UPDATING_DIR) || name.starts_with(UNINSTALL_DIR)) {
            continue;
        }
        let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > Duration::from_secs(600));
        if old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
    norm(a) == norm(b)
}

// ---- uninstalling --------------------------------------------------------------------------------------------------

/// Closes Bloxkeep and has Velopack remove the program (folder, shortcuts, Installed apps entry); its exit code, -2
/// when it took over three minutes. The app's own uninstall step reads BLOXKEEP_UNINSTALL_DATA and deletes the
/// accounts and settings too when asked.
pub fn uninstall(root: &Path, delete_data: bool) -> std::io::Result<i32> {
    program::close_running_app();
    remove_startup_entry();
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut child = std::process::Command::new(root.join("Update.exe"))
        .args(["--uninstall", "--silent"])
        .current_dir(std::env::temp_dir())
        .env("BLOXKEEP_UNINSTALL_DATA", if delete_data { "delete" } else { "keep" })
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    let started = Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait()? {
            break status.code().unwrap_or(-1);
        }
        if started.elapsed() > Duration::from_secs(180) {
            return Ok(-2);
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    // Velopack removes the folder itself a few seconds after it ends.
    for _ in 0..40 {
        if !root.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(code)
}

/// Settings › Start with Windows' entry: gone with the app. (A test copy on its own data folder, BLOXKEEP_DATA, leaves
/// the installed Bloxkeep's entry alone, as start_with_windows does.)
fn remove_startup_entry() {
    if std::env::var("BLOXKEEP_DATA").is_ok_and(|d| !d.is_empty()) {
        return;
    }
    for key in [r"Software\Microsoft\Windows\CurrentVersion\Run", r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"] {
        if let Ok(Some(k)) = RegKey::open(Hive::CurrentUser, key, true) {
            let _ = k.delete_value("Bloxkeep");
        }
    }
}

// ---- what is told -------------------------------------------------------------------------------------------------

fn http() -> ureq::Agent {
    crate::net::builder().redirects(0).timeout(Duration::from_secs(10)).build()
}

/// Tells Bloxkeep's bot this PC removed Bloxkeep, with the reason picked, how long it had it and the version removed
/// (each left out if unknown): it only counts how many of each per day. Only for someone who counts online.
pub fn say_removed(why: Option<&str>, age: Option<&str>, app: Option<&str>) {
    let Some(id) = online::online_id_for_this_pc() else { return };
    let mut body = json!({ "id": id, "gone": true, "removed": true });
    for (name, value) in [("why", why), ("age", age), ("app", app)] {
        if let Some(v) = value {
            body[name] = json!(v);
        }
    }
    let url = online::online_test_url().unwrap_or_else(|| online::ONLINE_URL.to_string());
    let _ = crate::net::builder()
        .redirects(0)
        .timeout(Duration::from_secs(4))
        .build()
        .post(&url)
        .set("Content-Type", "application/json")
        .send_string(&body.to_string());
}

/// The app's error log (the older part too), its last part, ready to send: account names taken out by the marks the
/// app keeps beside the vault (name-marks.txt, a hash of each word: without it there is nothing to send), then
/// cookies, Discord links, e-mail addresses, long tokens and this PC's user and machine names (feedback's scrub).
pub fn read_log() -> Option<String> {
    let dir = data_dir();
    let marks: std::collections::HashSet<String> =
        std::fs::read_to_string(dir.join(vault::NAME_MARKS_FILE)).ok()?.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect();
    let mut text = String::new();
    for name in ["error.log.1", "error.log"] {
        if let Ok(bytes) = std::fs::read(dir.join(name)) {
            text.push_str(String::from_utf8_lossy(&bytes).trim_start_matches('\u{feff}'));
        }
    }
    if text.trim().is_empty() {
        return None;
    }
    const MAX: usize = 190_000;
    if text.chars().count() > MAX {
        let skip = text.chars().count() - MAX;
        let cut: String = text.chars().skip(skip).collect();
        text = cut.find('\n').map(|at| cut[at + 1..].to_string()).unwrap_or(cut);
    }
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}_]{3,}").expect("word pattern"));
    let named = WORD.replace_all(&text, |m: &regex::Captures| {
        let hash = Sha256::digest(format!("bloxkeep-name:{}", m[0].to_lowercase()).as_bytes());
        if marks.contains(&format!("{hash:x}")) { "[account]".to_string() } else { m[0].to_string() }
    });
    Some(feedback::scrub_text(&named, Vec::new()))
}

/// Sends the error log (`read_log`) to Bloxkeep's bug reports, saying it came from an uninstall and why.
pub fn send_log(why: Option<&str>, app: Option<&str>, log: &str) {
    let url = std::env::var("BLOXKEEP_FEEDBACK_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| feedback::FEEDBACK_URL.to_string());
    let text = format!("Bloxkeep was uninstalled (reason: {}). Its error log, sent from the uninstaller.", why.unwrap_or("none given"));
    let mut body = json!({
        "kind": "bug",
        "text": text,
        "windows": feedback::windows_text(),
        "language": if vi() { "vi" } else { "en" },
        "log": log,
    });
    if let Some(app) = app {
        body["app"] = json!(app);
    }
    let _ = http().post(&url).set("Content-Type", "application/json").send_string(&body.to_string());
}

// ---- the watch over an update's restart ----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Watched {
    /// The new version is up.
    Back,
    /// The old run didn't quit (its close was refused): it says why itself.
    Stayed,
    /// Not up again, even after being started.
    NotBack,
}

/// Waits for the run that started it to end, then for Bloxkeep to be up again. When it isn't in time (the install
/// failed, the new version crashed), it removes the vault key's hand-over, which mustn't wait on disk, and starts
/// Bloxkeep itself.
pub struct UpdateWatch {
    pid: u32,
    app: Option<PathBuf>,
    hand_over: Option<PathBuf>,
    version: String,
    pub quiet: bool,
}

/// Velopack applies a full package under packages/VelopackTemp before swapping current.
/// Measure only new staging directories and expected files. A missing package falls back
/// to the observed process/manifest milestones, never an elapsed-time estimate.
pub(super) struct ApplyProgress {
    root: PathBuf,
    version: String,
    existing: Vec<PathBuf>,
    files: Vec<(PathBuf, u64)>,
    total: u64,
}

impl ApplyProgress {
    pub(super) fn new(watch: &UpdateWatch) -> Option<Self> {
        let root = watch.app.as_ref()?.parent()?.to_owned();
        let version = watch.version.clone();
        if version.is_empty() || !version.bytes().all(|c| c.is_ascii_alphanumeric() || b".+-".contains(&c)) {
            return None;
        }
        let packages = root.join("packages");
        let existing = std::fs::read_dir(packages.join("VelopackTemp")).into_iter().flatten().flatten().map(|e| e.path()).collect();
        let mut reading = Self { root, version, existing, files: Vec::new(), total: 0 };
        reading.load_package();
        Some(reading)
    }

    fn load_package(&mut self) {
        let mut files = Vec::new();
        let package = self.root.join("packages").join(format!("BloxkeepApp-{}-full.nupkg", self.version));
        if let Some(mut zip) = std::fs::File::open(package).ok().and_then(|f| zip::ZipArchive::new(f).ok()) {
            for i in 0..zip.len() {
                let Ok(f) = zip.by_index_raw(i) else { continue };
                let Some(path) = f.enclosed_name() else { continue };
                let Ok(name) = path.strip_prefix("lib/app") else { continue };
                if f.is_file() && !matches!(name.to_str(), Some("Squirrel.exe" | "Bloxkeep_ExecutionStub.exe")) {
                    files.push((name.to_owned(), f.size()));
                }
            }
        }
        self.total = files.iter().fold(0u64, |sum, (_, size)| sum.saturating_add(*size));
        self.files = files;
    }

    pub(super) fn sample(&self, running: bool) -> u8 {
        if installed_version(&self.root).as_deref() == Some(&self.version) {
            return if running { 100 } else { 94 };
        }
        if self.total == 0 { return 10; }
        let mut pct = 10;
        for dir in std::fs::read_dir(self.root.join("packages/VelopackTemp")).into_iter().flatten().flatten() {
            let path = dir.path();
            if self.existing.contains(&path) || !dir.file_type().is_ok_and(|t| t.is_dir()) || !path.join("Bloxkeep.exe").is_file() {
                continue;
            }
            // The updater also moves the previous installation to a sibling directory.
            if let Ok(xml) = std::fs::read_to_string(path.join("sq.version"))
                && xml.contains("</version>") && !xml.contains(&format!("<version>{}</version>",self.version)) {
                continue;
            }
            let bytes = self.files.iter().fold(0u64, |sum,(name,limit)| {
                sum.saturating_add(std::fs::metadata(path.join(name)).map_or(0, |m| m.len().min(*limit)))
            });
            pct = pct.max(10 + (bytes as u128 * 79 / self.total as u128).min(79) as u8);
        }
        pct
    }
}

/// Follow observed work with a bounded velocity. A stopped install stays stopped.
/// Only a confirmed restart can request the final sweep to 100.
pub fn display_progress(shown: f32, measured: u8, seconds: f32) -> f32 {
    let remaining = (measured.min(100) as f32 - shown).max(0.);
    let dt = seconds.clamp(0., 0.05);
    if measured == 100 {
        // The watcher stays up for 700 ms after detecting the new app.
        return (shown + dt * (remaining * 8.).max(32.)).min(100.);
    }
    let step = dt * (remaining * 2.7).clamp(1.8, 35.);
    shown + step.min(remaining)
}

impl UpdateWatch {
    pub fn from_args(args: &[String]) -> Self {
        UpdateWatch {
            pid: arg(args, "--wait-pid").and_then(|p| p.parse().ok()).unwrap_or(0),
            app: arg(args, "--app").map(PathBuf::from),
            hand_over: arg(args, "--data").map(|d| PathBuf::from(d).join("resume.bin")),
            version: arg(args, UPDATING_ARG).unwrap_or_default(),
            quiet: has(args, "--quiet"),
        }
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    /// `slow` runs when it starts Bloxkeep itself.
    pub fn run(&self, slow: impl FnOnce(), mut report: impl FnMut(u8)) -> Watched {
        let mut reading = if self.quiet { None } else { ApplyProgress::new(self) };
        if !self.old_run_ended() {
            return Watched::Stayed;
        }
        // An updater may finish staging the archive after the watch starts. Keep the
        // original directory snapshot so a fast extraction is still counted.
        let mut retry = Instant::now();
        let mut last = 0;
        let mut sample = |running| {
            if let Some(meter) = reading.as_mut()
                && meter.total == 0 && Instant::now() >= retry {
                meter.load_package();
                retry = Instant::now() + Duration::from_millis(250);
            }
            let next = reading.as_ref().map_or(10, |m| m.sample(running));
            if next > last {
                last = next;
                report(next);
            }
        };
        sample(false);
        // Velopack installs the update now and starts the new version.
        if self.wait_for_app(Duration::from_secs(if self.quiet { 90 } else { 60 }), true, &mut sample) {
            return Watched::Back;
        }
        if let Some(h) = &self.hand_over {
            let _ = std::fs::remove_file(h);
        }
        slow();
        let Some(app) = self.app.as_ref().filter(|a| a.is_file()) else { return Watched::NotBack };
        let mut command = std::process::Command::new(app);
        command.current_dir(app.parent().unwrap_or(Path::new(".")));
        // In the background it comes back in the tray, saying it needs unlocking (relaunch's after_update).
        if self.quiet {
            command.args([super::relaunch::AFTER_UPDATE_ARG, &self.version]);
        }
        if command.spawn().is_err() {
            return Watched::NotBack;
        }
        if self.wait_for_app(Duration::from_secs(30), false, &mut sample) { Watched::Back } else { Watched::NotBack }
    }

    fn old_run_ended(&self) -> bool {
        const QUIT_WAIT: Duration = Duration::from_secs(30);
        let clock = Instant::now();
        if self.pid == 0 {
            // Not told which run: Bloxkeep's single-instance name going away.
            while app_running() {
                if clock.elapsed() > QUIT_WAIT {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            return true;
        }
        // SAFETY: a plain open; the handle is closed below.
        let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, self.pid) };
        if h.is_null() {
            return true; // gone already
        }
        let ended = loop {
            // SAFETY: our open handle.
            if unsafe { WaitForSingleObject(h, 150) } == WAIT_OBJECT_0 {
                break true;
            }
            // Its close was refused: the app removes the hand-over at once and stays open.
            if self.hand_over.as_ref().is_some_and(|h| !h.exists()) || clock.elapsed() > QUIT_WAIT {
                break false;
            }
        };
        // SAFETY: closed once.
        unsafe { CloseHandle(h) };
        ended
    }

    /// Bloxkeep holds its single-instance name within `wait` (longer while its install is still at work).
    fn wait_for_app(&self, wait: Duration, while_installing: bool, sample: &mut impl FnMut(bool)) -> bool {
        const INSTALL_LIMIT: Duration = Duration::from_secs(600);
        let clock = Instant::now();
        loop {
            let running = app_running();
            sample(running);
            if running {
                std::thread::sleep(Duration::from_millis(700)); // its window comes up meanwhile
                return true;
            }
            let elapsed = clock.elapsed();
            if elapsed > wait && !(while_installing && elapsed < INSTALL_LIMIT && self.installing()) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(if !self.quiet && elapsed < Duration::from_secs(8) { 40 } else { 250 }));
        }
    }

    /// Velopack's Update.exe of this install still at work (a large update, a slow disk).
    fn installing(&self) -> bool {
        let Some(update) = self.app.as_ref().and_then(|a| a.parent()).map(|d| d.join("Update.exe")) else { return false };
        let Some(list) = super::win_kit::process_list() else { return false };
        list.iter().filter(|p| p.exe.eq_ignore_ascii_case("Update.exe")).any(|p| process_path(p.pid).is_some_and(|path| same_path(&path, &update)))
    }
}

fn process_path(pid: u32) -> Option<PathBuf> {
    // SAFETY: a plain open; the handle is closed below; the buffer's length is passed.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size) != 0;
        CloseHandle(h);
        ok.then(|| PathBuf::from(from_wide(&buf[..size as usize])))
    }
}

/// A plain message box (Bloxkeep isn't installed, …).
pub fn message(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW};
    let (t, c) = (wide(text), wide("Bloxkeep"));
    // SAFETY: zero-ended strings; no owner window.
    unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONINFORMATION) };
}
