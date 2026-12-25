//! AppUpdater.cs: updates an installed or portable Bloxkeep from GitHub Releases: downloads in the background, offers
//! "Restart to update", and applies on close otherwise. Copies run from a build folder never update.
//!
//! Velopack's Rust crate stands in for its .NET package: UpdateManager, UpdateSource, VelopackAsset. The .NET package's
//! GithubSource (which the Rust crate lacks) is ported below, reading GitHub's releases as the .NET one does.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use velopack::sources::{AutoSource, UpdateSource};
use velopack::{UpdateCheck, UpdateManager, VelopackAsset};

use crate::core::base::Stamp;
use crate::core::l;
use crate::core::log;
use crate::core::prefs;
use crate::core::whats_new;

/// Bloxkeep's own GitHub repo, where its releases are (scripts/build.bat's default for the C#'s UpdateRepo).
const DEFAULT_REPO: &str = "https://github.com/Bloxkeep/roblox-account-manager";

/// Where releases come from: Bloxkeep's repo, or BLOXKEEP_UPDATE_REPO=https://github.com/owner/name set at build time
/// (a fork; set empty for a build that never updates).
// PORT: the C# reads its AssemblyMetadata "UpdateRepo" (-p:UpdateRepo=…, build.bat defaulting it to Bloxkeep's repo);
// the Rust build takes it from the environment at compile time and has the same default, so a release can't go out
// unable to update. A copy not installed by Velopack (no Update.exe beside it: a build folder, the try-out) still
// never updates: UpdateManager::new answers NotInstalled there.
fn repo() -> Option<&'static str> {
    match option_env!("BLOXKEEP_UPDATE_REPO") {
        Some(repo) => Some(repo).filter(|r| !r.is_empty()),
        None => Some(DEFAULT_REPO),
    }
}

/// Bloxkeep's installer or uninstaller asked this run to quit (Program's quit event): it runs Velopack's Update.exe
/// itself next, so `apply_on_exit` starts no other one to race it for the folder and its lock.
pub static HELD_FOR_INSTALLER: AtomicBool = AtomicBool::new(false);

pub(crate) fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) struct State {
    pub(crate) ready: Option<VelopackAsset>,
    /// A check is running (C#'s `_run` not completed).
    running: bool,
    reported_progress: i32,
    /// idle, checking, downloading, ready, upToDate or error.
    pub(crate) status: String,
    new_version: Option<String>,
    /// The found update's release notes (Markdown) and size in bytes, from its feed entry.
    notes: String,
    size: u64,
    progress: i32,
    offline: Option<bool>,
    /// The last check failed on GitHub's hourly limit for this network (GithubSource::why).
    limited: bool,
    /// The last download was stopped by the PC's antivirus (Windows' "the file contains a virus", error 225): the same
    /// package is stopped at every check, so this copy stays on its version until the antivirus lets it through.
    blocked: bool,
    not_found_logged: bool,
    checked_at: Option<Stamp>,
    /// The one ready was found in the packages folder (put there by hand, or left from before), not downloaded now.
    staged: bool,
    /// The packages folder's files (name, size) at the last look, so it is read again only when they change.
    staged_seen: Option<Vec<(String, u64)>>,
}

pub struct AppUpdater {
    manager: Option<UpdateManager>,
    current_version: String,
    pub(crate) state: Mutex<State>,
    done: Condvar,
    /// Raised, possibly from a background thread, when the status or download progress changes.
    on_changed: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl Default for AppUpdater {
    fn default() -> AppUpdater {
        AppUpdater::new()
    }
}

impl AppUpdater {
    pub fn new() -> AppUpdater {
        // For trying an update end to end before publishing: a folder (or URL) holding vpk's release files.
        let source = std::env::var("BLOXKEEP_UPDATE_SOURCE").ok().filter(|s| !s.is_empty());
        // PORT: new UpdateManager(…) in .NET is made even when not installed (IsInstalled false); the Rust one fails
        // instead, which is taken as "not installed" (not logged: a build folder's copy is expected to fail).
        let manager = if let Some(source) = source {
            UpdateManager::new(AutoSource::new(&source), None, None).ok()
        } else if let Some(repo) = repo() {
            UpdateManager::new(ReleaseSource::new(repo), None, None).ok()
        } else {
            None
        };
        let current_version = manager.as_ref().map(|m| m.get_current_version_as_string())
            .unwrap_or_else(|| option_env!("BLOXKEEP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")).to_string());
        let updater = AppUpdater {
            manager,
            current_version,
            state: Mutex::new(State {
                ready: None,
                running: false,
                reported_progress: -1,
                status: "idle".into(),
                new_version: None,
                notes: String::new(),
                size: 0,
                progress: 0,
                offline: None,
                limited: false,
                blocked: false,
                not_found_logged: false,
                checked_at: None,
                staged: false,
                staged_seen: None,
            }),
            done: Condvar::new(),
            on_changed: Mutex::new(None),
        };
        // Downloaded earlier but not applied yet (normally applied on exit already).
        if let Some(pending) = updater.manager.as_ref().and_then(|m| m.get_update_pending_restart()) {
            {
                let mut s = guard(&updater.state);
                s.new_version = Some(pending.Version.clone());
                s.notes = pending.NotesMarkdown.clone();
                s.size = pending.Size;
                s.ready = Some(pending);
                s.status = "ready".into();
                s.staged = true;
            }
            if updater.drop_unwanted_beta() {
                guard(&updater.state).status = "idle".into();
            }
        }
        updater
    }

    /// C#'s `Changed` event.
    pub fn set_on_changed(&self, handler: Option<Arc<dyn Fn() + Send + Sync>>) {
        *guard(&self.on_changed) = handler;
    }

    fn raise_changed(&self) {
        let handler = guard(&self.on_changed).clone();
        if let Some(h) = handler {
            h();
        }
    }

    pub fn supported(&self) -> bool {
        self.manager.is_some()
    }
    pub fn current_version(&self) -> &str {
        &self.current_version
    }
    /// idle, checking, downloading, ready, upToDate or error.
    pub fn status(&self) -> String {
        guard(&self.state).status.clone()
    }
    /// Where updating stands, for the online beat (the bot's UPDATES): current, getting, waiting, limit, blocked, offline, error,
    /// or none for a copy that can't update itself. Off and failed (the app's own) are said by App::update_state.
    pub fn beat_state(&self) -> &'static str {
        if self.manager.is_none() {
            return "none";
        }
        let s = guard(&self.state);
        match s.status.as_str() {
            "upToDate" => "current",
            "ready" => "waiting",
            "error" if s.limited => "limit",
            "error" if s.blocked => "blocked",
            "error" if s.offline == Some(true) => "offline",
            "error" => "error",
            _ => "getting",
        }
    }

    pub fn new_version(&self) -> Option<String> {
        guard(&self.state).new_version.clone()
    }

    /// Why the last check failed, in the app's language at the time it is asked for; the details are in the log.
    pub fn error(&self) -> Option<String> {
        let offline = guard(&self.state).offline;
        offline.map(|o| {
            if o { l::t("Couldn't reach the update server. Check your internet connection.") } else { l::t("The update couldn't be checked or downloaded. Bloxkeep tries again later.") }
        })
    }

    /// Checks for a newer version and downloads it. Calls made while one is running share it (wait for it).
    pub fn check(&self) {
        let Some(manager) = &self.manager else { return };
        {
            let mut s = guard(&self.state);
            if s.ready.is_some() {
                return;
            }
            if s.running {
                while s.running {
                    s = self.done.wait(s).unwrap_or_else(|e| e.into_inner());
                }
                return;
            }
            s.running = true;
        }
        // Let go even when the check panics: a flag left on had every later check wait forever.
        struct Running<'a>(&'a AppUpdater);
        impl Drop for Running<'_> {
            fn drop(&mut self) {
                let mut s = guard(&self.0.state);
                s.running = false;
                // A check that panicked midway isn't left showing "Checking…" for good.
                if std::thread::panicking() && (s.status == "checking" || s.status == "downloading") {
                    s.status = "error".into();
                }
                drop(s);
                self.0.done.notify_all();
            }
        }
        let _running = Running(self);
        self.run(manager);
    }

    fn run(&self, manager: &UpdateManager) {
        let failed_before = guard(&self.state).status == "error";
        {
            let mut s = guard(&self.state);
            s.offline = None;
            s.limited = false;
            s.blocked = false;
        }
        self.set("checking");
        let result = (|| -> Result<(), velopack::Error> {
            let update = match manager.check_for_updates()? {
                UpdateCheck::UpdateAvailable(update) => update,
                _ => {
                    if failed_before {
                        log::note("Update: check recovered, up to date.");
                    }
                    self.set("upToDate");
                    return Ok(());
                }
            };
            let version = update.TargetFullRelease.Version.clone();
            {
                let mut s = guard(&self.state);
                s.new_version = Some(version.clone());
                s.notes = update.TargetFullRelease.NotesMarkdown.clone();
                s.size = update.TargetFullRelease.Size;
                s.progress = 0;
                s.reported_progress = -1;
            }
            log::note(&format!("Update: {version} found, downloading."));
            self.set("downloading");
            let (tx, rx) = std::sync::mpsc::channel::<i16>();
            let downloaded = crate::threads::scope(|scope| {
                scope.spawn(|| {
                    for percent in rx {
                        self.on_progress(percent as i32);
                    }
                });
                manager.download_updates(&update, Some(tx))
            });
            downloaded?;
            {
                let mut s = guard(&self.state);
                s.ready = Some(update.TargetFullRelease.clone());
                s.staged = false;
            }
            log::note(&format!("Update: {version} downloaded, ready to install."));
            // Get beta versions turned off during the download: not this one.
            let status = if self.drop_unwanted_beta() { "idle" } else { "ready" };
            self.set(status);
            Ok(())
        })();
        // Offline, GitHub busy, or a download that failed its checksum: report it and try again later.
        if let Err(e) = result {
            // PORT: .NET tells these apart by HttpRequestException.StatusCode; velopack's error is read by its text.
            let text = e.to_string();
            let not_found = text.contains("404");
            {
                let mut s = guard(&self.state);
                let lower = text.to_lowercase();
                s.limited = text.contains("hourly limit");
                // (Windows refuses to open a file its antivirus flagged with error 225; velopack says it as an IO error, which
                // isn't the network.)
                s.blocked = blocked_by_antivirus(&lower);
                let offline = !s.blocked && !lower.contains("status") && (lower.contains("dns") || lower.contains("connect") || lower.contains("timed out") || lower.contains("network") || lower.contains("io error"));
                s.offline = Some(offline);
                if s.blocked {
                    log::note(&format!("Update: the download was stopped by this PC's antivirus ({}); tried again at the next check.", text.trim()));
                } else if offline {
                    // No internet (a PC just woken from sleep checks before its network is back): said as the other
                    // parts say it, not as an error with its address.
                    log::note(&format!(
                        "Update: check failed (network error ({})); tried again at the next check.",
                        crate::core::app::sign_ins::network_reason(&text)
                    ));
                } else if !not_found || !s.not_found_logged {
                    // A private (or renamed) repository answers 404 every time: that says nothing new after the first one.
                    log::write(&e);
                }
                s.not_found_logged |= not_found;
            }
            self.set("error");
        }
    }

    /// A newer package put into the packages folder while Bloxkeep runs (a test build copied there): taken as ready,
    /// as one found there at the start is, without a restart first. Cheap when nothing changed (one folder listing).
    pub fn notice_staged(&self) {
        let Some(manager) = &self.manager else { return };
        let Ok(locator) = velopack::locator::auto_locate_app_manifest(velopack::locator::LocationContext::FromCurrentExe) else { return };
        let dir = locator.get_packages_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else { return };
        let mut files: Vec<(String, u64)> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.to_ascii_lowercase().ends_with(".nupkg").then(|| (name, e.metadata().map_or(0, |m| m.len())))
            })
            .collect();
        files.sort();
        {
            let mut s = guard(&self.state);
            if s.running || s.staged_seen.as_ref() == Some(&files) {
                return;
            }
            // (The first look only notes what is there: what was there at the start was read by `new`.)
            let first = s.staged_seen.is_none();
            s.staged_seen = Some(files);
            if first {
                return;
            }
        }
        let Some(pending) = manager.get_update_pending_restart() else { return };
        {
            let mut s = guard(&self.state);
            if s.ready.as_ref().is_some_and(|r| r.Version == pending.Version) {
                return;
            }
            log::note(&format!("Update: {} found in the packages folder, ready to install.", pending.Version));
            s.new_version = Some(pending.Version.clone());
            s.notes = pending.NotesMarkdown.clone();
            s.size = pending.Size;
            s.ready = Some(pending);
            s.staged = true;
        }
        let status = if self.drop_unwanted_beta() { "idle" } else { "ready" };
        self.set(status);
    }

    fn on_progress(&self, percent: i32) {
        {
            let mut s = guard(&self.state);
            s.progress = percent;
            if percent / 5 == s.reported_progress / 5 {
                return;
            }
            s.reported_progress = percent;
        }
        self.raise_changed();
    }

    fn set(&self, status: &str) {
        {
            let mut s = guard(&self.state);
            s.status = status.to_string();
            // When the answer came, so "up to date" says as of when (it may be an hour old).
            if matches!(status, "upToDate" | "ready" | "error") {
                s.checked_at = Some(Stamp::utc_now());
            }
        }
        self.raise_changed();
    }

    /// Get beta versions turned off: a beta downloaded but not installed yet is dropped, and true is returned so the
    /// regular versions are checked again.
    pub fn beta_turned_off(&self) -> bool {
        if !self.drop_unwanted_beta() {
            return false;
        }
        self.set("idle");
        true
    }

    /// A beta downloaded while Get beta versions was on, now off: not installed after all. A quiet restart or the quit
    /// still installed it (2026-10-30 review). Its package goes too, else Velopack would install it at the next start.
    fn drop_unwanted_beta(&self) -> bool {
        let beta_updates = prefs::lock().beta_updates;
        let ready = {
            let mut s = guard(&self.state);
            let Some(ready) = s.ready.clone() else { return false };
            if beta_updates || !whats_new::is_beta(Some(&ready.Version)) {
                return false;
            }
            s.ready = None;
            s.new_version = None;
            ready
        };
        log::note(&format!("Update: downloaded beta {} dropped (Get beta versions is off).", ready.Version));
        if self.manager.is_some() {
            // PORT: VelopackLocator.Current.PackagesDir; the Rust crate's locator found from this exe.
            if let Ok(locator) = velopack::locator::auto_locate_app_manifest(velopack::locator::LocationContext::FromCurrentExe) {
                let packages = locator.get_packages_dir();
                if !packages.as_os_str().is_empty() {
                    if let Err(e) = std::fs::remove_file(packages.join(&ready.FileName)) {
                        if e.kind() != std::io::ErrorKind::NotFound {
                            log::write(&e);
                        }
                    }
                }
            }
        }
        true
    }

    /// Installs the download once this process exits; restarts with `restart_args` when given (see Relaunch), else it
    /// waits for the next start.
    pub fn apply_on_exit(&self, restart_args: Option<&[String]>) {
        let Some(manager) = &self.manager else { return };
        let Some(ready) = guard(&self.state).ready.clone() else { return };
        if HELD_FOR_INSTALLER.load(Ordering::SeqCst) {
            log::note("Update: not applied on exit; Bloxkeep's installer runs the update itself.");
            return;
        }
        log::note(&format!("Update: {} installs once Bloxkeep exits{}.", ready.Version, if restart_args.is_none() { "" } else { ", then it restarts" }));
        // (The restarted run may come to the front: Windows lets it only if this one passes its right on.)
        if restart_args.is_some() {
            // SAFETY: plain call.
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX) };
        }
        if let Err(e) = manager.wait_exit_then_apply_updates(ready, true, restart_args.is_some(), restart_args.unwrap_or(&[])) {
            log::write(&e);
        }
    }

    pub fn dto(&self) -> bk_base::state::UpdateDto {
        let (status, new_version, progress, checked_at, staged, notes, size) = {
            let s = guard(&self.state);
            (s.status.clone(), s.new_version.clone(), s.progress, s.checked_at, s.staged, s.notes.clone(), s.size)
        };
        let (check_updates, beta_updates) = {
            let p = prefs::lock();
            (p.check_updates, p.beta_updates)
        };
        bk_base::state::UpdateDto {
            supported: self.supported(),
            // A quiet fix shows as the version it fixes; the full number stays for anyone looking closer.
            current: whats_new::shown(&self.current_version).to_string(),
            build: self.current_version.to_string(),
            // A quiet fix (or a beta copy's next beta) on its way: no "Restart to update" while automatic updates install it by themselves.
            quiet: whats_new::is_quiet_update(new_version.as_deref(), Some(&self.current_version)) && check_updates,
            progress,
            // Found in the packages folder, not downloaded (a test build put there): offered even when quiet.
            staged: staged && status == "ready",
            status,
            version: new_version,
            error: self.error(),
            auto: check_updates,
            beta: beta_updates,
            checked_at: checked_at.map(round_trip),
            notes,
            size,
        }
    }
}

/// DateTime.ToString("o"): always seven fraction digits ("2026-11-11T10:00:00.0000000Z").
fn round_trip(at: Stamp) -> String {
    let iso = at.to_iso();
    // to_iso leaves the fraction out (or short); the zone ("Z", "+07:00") or the end follows the seconds.
    let (date, time) = iso.split_once('T').unwrap_or((&iso, ""));
    let zone_at = time.find(['Z', '+', '-']).unwrap_or(time.len());
    let (clock, zone) = time.split_at(zone_at);
    let (hms, frac) = clock.split_once('.').unwrap_or((clock, ""));
    format!("{date}T{hms}.{frac:0<7}{zone}")
}

/// GitHub releases, pre-releases only while Get beta versions is on at that check. Turned off on a beta, that
/// beta stays until a newer regular version comes out.
#[derive(Clone)]
struct ReleaseSource {
    regular: GithubSource,
    beta: GithubSource,
    /// The source that listed the last feed (true: the beta one); shared by the copies Velopack makes.
    asked: Arc<Mutex<Option<bool>>>,
}

impl ReleaseSource {
    fn new(repo: &str) -> ReleaseSource {
        ReleaseSource { regular: GithubSource::new(repo, None, false), beta: GithubSource::new(repo, None, true), asked: Arc::new(Mutex::new(None)) }
    }
}

impl UpdateSource for ReleaseSource {
    fn get_release_feed(&self, channel: &str, app: &velopack::bundle::Manifest, staged_user_id: &str) -> Result<velopack::VelopackAssetFeed, velopack::Error> {
        let beta = prefs::lock().beta_updates;
        *guard(&self.asked) = Some(beta);
        if beta { self.beta.get_release_feed(channel, app, staged_user_id) } else { self.regular.get_release_feed(channel, app, staged_user_id) }
    }

    // From the source that listed it, should the switch have changed in between.
    fn download_release_entry(&self, asset: &VelopackAsset, local_file: &str, progress_sender: Option<std::sync::mpsc::Sender<i16>>) -> Result<(), velopack::Error> {
        if *guard(&self.asked) == Some(true) {
            self.beta.download_release_entry(asset, local_file, progress_sender)
        } else {
            self.regular.download_release_entry(asset, local_file, progress_sender)
        }
    }

    fn clone_boxed(&self) -> Box<dyn UpdateSource> {
        Box::new(self.clone())
    }
}

/// Velopack's GithubSource (.NET, Velopack.Sources): the update feed from a GitHub repository's releases. No access
/// token (the C# passed none), so assets come from their browser download addresses.
#[derive(Clone)]
struct GithubSource {
    /// The repository's address, as given ("https://github.com/owner/name").
    repo: String,
    /// Pre-releases are listed too.
    prerelease: bool,
    /// Each asset (file name, version) listed by the last feed and its address in the release it came from (.NET keeps
    /// the release on the asset, a GitBaseAsset); shared by the copies Velopack makes.
    listed: Arc<Mutex<HashMap<(String, String), String>>>,
}

/// Each release's feed text as last read, by its asset's API address (see `get_release_feed`).
static FEEDS: std::sync::LazyLock<Mutex<HashMap<String, String>>> = std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

/// GitHub's release as its API lists it (the fields Velopack reads).
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct GithubRelease {
    prerelease: bool,
    published_at: Option<String>,
    assets: Option<Vec<GithubReleaseAsset>>,
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct GithubReleaseAsset {
    name: Option<String>,
    url: Option<String>,
    browser_download_url: Option<String>,
}

impl GithubSource {
    fn new(repo: &str, _access_token: Option<&str>, prerelease: bool) -> GithubSource {
        GithubSource { repo: repo.trim_end_matches('/').to_string(), prerelease, listed: Arc::new(Mutex::new(HashMap::new())) }
    }

    /// GetApiBaseUrl: api.github.com for github.com, else a GitHub Enterprise server's /api/v3/.
    fn api_base(repo: &url::Url) -> String {
        let host = repo.host_str().unwrap_or("");
        if host.eq_ignore_ascii_case("github.com") {
            "https://api.github.com/".to_string()
        } else {
            match repo.port() {
                Some(port) => format!("{}://{}:{}/api/v3/", repo.scheme(), host, port),
                None => format!("{}://{}/api/v3/", repo.scheme(), host),
            }
        }
    }

    /// GetReleases: the first page of 10, newest published first, pre-releases left out unless asked for.
    fn releases(&self, include_prereleases: bool) -> Result<Vec<GithubRelease>, velopack::Error> {
        const PER_PAGE: i32 = 10;
        const PAGE: i32 = 1;
        let repo = url::Url::parse(&self.repo)?;
        let path = format!("repos{}/releases?per_page={PER_PAGE}&page={PAGE}", repo.path().trim_end_matches('/'));
        let address = url::Url::parse(&GithubSource::api_base(&repo))?.join(&path)?;
        static HTTP: std::sync::LazyLock<ureq::Agent> = std::sync::LazyLock::new(|| crate::net::builder().build());
        let text = HTTP.get(address.as_str())
            .set("Accept", "application/vnd.github.v3+json")
            .call()
            .map_err(|e| velopack::Error::Generic(GithubSource::why(e)))?
            .into_string()?;
        let mut releases: Vec<GithubRelease> = serde_json::from_str(&text)?;
        // OrderByDescending(PublishedAt): stable, none (a draft) last. GitHub writes every date one way, so the text sorts.
        releases.sort_by(|a, b| b.published_at.cmp(&a.published_at));
        releases.retain(|r| include_prereleases || !r.prerelease);
        Ok(releases)
    }

    /// Why GitHub refused, for error.log: its 403/429 with no asks left is the hourly limit GitHub gives one network
    /// (60 asks without a sign-in, shared by everything on it), said as that with the minutes until it opens again.
    fn why(e: ureq::Error) -> String {
        if let ureq::Error::Status(code @ (403 | 429), r) = &e {
            if r.header("x-ratelimit-remaining") == Some("0") {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let wait = r.header("x-ratelimit-reset").and_then(|t| t.parse::<u64>().ok()).map_or(0, |at| at.saturating_sub(now).div_ceil(60));
                return format!("GitHub's hourly limit for this network is used up (status {code}); it opens again in about {wait} min, and the next hourly update check asks again");
            }
        }
        e.to_string()
    }

    /// The newest release's feed read from its download address, which GitHub's API limit doesn't cover; each file is
    /// then fetched from that same release, as the API route does: a quiet fix's package sits in the newest public
    /// release, not under a tag of its own version (1.1.11-alpha.20 in v1.1.10 answered 404 from v1.1.11-alpha.20).
    /// Velopack takes the full package when a delta can't be had. The API's refusal stands when this fails too.
    fn feed_without_api(&self, channel: &str, refused: velopack::Error) -> Result<velopack::VelopackAssetFeed, velopack::Error> {
        let Ok(text) = velopack::download::download_url_as_string(&format!("{}/releases/latest/download/releases.{channel}.json", self.repo)) else {
            return Err(refused);
        };
        let feed: velopack::VelopackAssetFeed = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
        let listed = feed.Assets.iter().map(|a| ((a.FileName.clone(), a.Version.clone()), format!("{}/releases/latest/download/{}", self.repo, a.FileName))).collect();
        *guard(&self.listed) = listed;
        static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !SAID.swap(true, std::sync::atomic::Ordering::SeqCst) {
            log::note("Update: GitHub's hourly limit for this network is used up; the newest release's list was read from its download address instead.");
        }
        Ok(feed)
    }

    /// GetAssetUrlFromName: the release's first asset of that name; its browser address (no access token).
    fn asset_url(release: &GithubRelease, name: &str) -> Result<String, velopack::Error> {
        let Some(assets) = release.assets.as_ref().filter(|a| !a.is_empty()) else {
            return Err(velopack::Error::Generic("No assets found in GitHub Release.".to_string()));
        };
        let Some(asset) = assets.iter().find(|a| a.name.as_deref() == Some(name)) else {
            return Err(velopack::Error::Generic(format!("Could not find asset called '{name}' in GitHub Release.")));
        };
        match (&asset.url, &asset.browser_download_url) {
            (Some(_), Some(browser)) => Ok(browser.clone()),
            _ => Err(velopack::Error::Generic(format!("Could not find a valid asset url for the specified asset '{name}'."))),
        }
    }
}

impl UpdateSource for GithubSource {
    /// GitBase.GetReleaseFeed: each listed release's releases.{channel}.json, their assets together.
    fn get_release_feed(&self, channel: &str, _app: &velopack::bundle::Manifest, _staged_user_id: &str) -> Result<velopack::VelopackAssetFeed, velopack::Error> {
        let releases = match self.releases(self.prerelease) {
            Ok(releases) => releases,
            // GitHub's API refused this network for the hour: one address is shared by many (a provider's, an internet
            // café's), and a copy behind one that is always used up never saw a new version.
            Err(refused) if !self.prerelease && refused.to_string().contains("hourly limit") => return self.feed_without_api(channel, refused),
            Err(e) => return Err(e),
        };
        let mut feed = velopack::VelopackAssetFeed { Assets: Vec::new() };
        let mut listed = HashMap::new();
        let releases_file = format!("releases.{channel}.json");
        // Every listed release's feed is still read (a delta's base is in an older release, and a quiet fix sits in the
        // newest public one), but each only once: kept by its asset's API address, which carries the asset's id, so a
        // feed uploaded again (release-fix.ps1) is a new address and is read anew. Ten downloads per check before.
        let mut seen = HashMap::new();
        for release in &releases {
            // A release without the feed file is skipped.
            let Ok(feed_url) = GithubSource::asset_url(release, &releases_file) else { continue };
            let key = release.assets.iter().flatten().find(|a| a.name.as_deref() == Some(releases_file.as_str())).and_then(|a| a.url.clone());
            let kept = key.as_ref().and_then(|k| guard(&FEEDS).get(k).cloned());
            let text = match kept {
                Some(text) => text,
                None => velopack::download::download_url_as_string(&feed_url)?,
            };
            let part: velopack::VelopackAssetFeed = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
            if let Some(key) = key {
                seen.insert(key, text);
            }
            for asset in part.Assets {
                if let Ok(address) = GithubSource::asset_url(release, &asset.FileName) {
                    listed.entry((asset.FileName.clone(), asset.Version.clone())).or_insert(address);
                }
                feed.Assets.push(asset);
            }
        }
        *guard(&self.listed) = listed;
        *guard(&FEEDS) = seen; // only the releases listed now
        Ok(feed)
    }

    /// GitBase.DownloadReleaseEntry: from the release that listed it.
    fn download_release_entry(&self, asset: &VelopackAsset, local_file: &str, progress_sender: Option<std::sync::mpsc::Sender<i16>>) -> Result<(), velopack::Error> {
        let address = guard(&self.listed).get(&(asset.FileName.clone(), asset.Version.clone())).cloned();
        let Some(address) = address else {
            return Err(velopack::Error::Generic(format!("Could not find asset called '{}' in GitHub Release.", asset.FileName)));
        };
        download(&address, std::path::Path::new(local_file), STALLED, move |p| {
            if let Some(sender) = &progress_sender {
                let _ = sender.send(p);
            }
        })
    }

    fn clone_boxed(&self) -> Box<dyn UpdateSource> {
        Box::new(self.clone())
    }
}

/// A download that brings nothing for this long has died (the PC slept, the network changed): it fails, and the next check
/// starts it again. Velopack's own waits for ever, and the update stayed "downloading" until Bloxkeep was restarted.
const STALLED: Duration = Duration::from_secs(60);

/// `address` into `file`, its progress told in steps of 5 %.
fn download(address: &str, file: &std::path::Path, stalled: Duration, mut progress: impl FnMut(i16)) -> Result<(), velopack::Error> {
    use std::io::{Read, Write};
    let http = crate::net::builder().timeout_connect(Duration::from_secs(30)).timeout_read(stalled).build();
    let answer = http.get(address).call().map_err(|e| velopack::Error::Generic(e.to_string()))?;
    let total = answer.header("Content-Length").and_then(|n| n.parse::<u64>().ok()).filter(|n| *n > 0);
    let mut out = std::fs::File::create(file)?;
    let mut from = answer.into_reader();
    let mut buffer = vec![0; 256 * 1024];
    let (mut done, mut told) = (0u64, 0i16);
    loop {
        let read = from.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        out.write_all(&buffer[..read])?;
        done += read as u64;
        let now = total.map_or(0, |t| (done as f64 / t as f64 * 20.0).floor().min(20.0) as i16 * 5);
        if now > told {
            told = now;
            progress(told);
        }
    }
    if let Some(total) = total.filter(|t| *t != done) {
        return Err(velopack::Error::Generic(format!("the download ended at {done} of {total} bytes")));
    }
    Ok(())
}

/// An error's words (lower case) saying Windows refused a file because its antivirus flagged it: ERROR_VIRUS_INFECTED
/// (225) as std writes it, or its message.
fn blocked_by_antivirus(lower: &str) -> bool {
    lower.contains("os error 225") || lower.contains("contains a virus or potentially unwanted software")
}

#[cfg(test)]
mod tests {
    use super::blocked_by_antivirus;

    #[test]
    fn an_antivirus_block_is_not_the_network() {
        // As velopack says Windows' refusal (Defender quarantining the downloaded package).
        let io = std::io::Error::from_raw_os_error(225);
        let said = format!("IO error: {io}").to_lowercase();
        assert!(blocked_by_antivirus(&said), "{said}");
        assert!(!blocked_by_antivirus("network error: dns lookup failed"));
        assert!(!blocked_by_antivirus("io error: the process cannot access the file because it is being used by another process. (os error 32)"));
    }
}
