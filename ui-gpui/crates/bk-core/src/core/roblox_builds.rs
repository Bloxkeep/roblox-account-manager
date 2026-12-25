//! Bloxkeep's own copies of Roblox's builds, under %LOCALAPPDATA%\Bloxkeep\Roblox\version-…: downloaded from Roblox's
//! setup server the way a launcher does it, package by package, each checked against Roblox's manifest. Roblox's own
//! installer (RobloxPlayerInstaller.exe) is never put in: a client started from here finds no updater beside it, says
//! "Updater not found. Skipping update" and plays on its build, so a new Roblox build never closes a window open.
//! Windows opened later start the newest build here; the ones open keep theirs until they close. Two builds run side by
//! side and join the same servers (tried for 30 minutes with two accounts on 0.749 and 0.750).
//!
//! A build is written to "version-….part" and renamed when whole, with ".complete" in it (as roblox_installs::copy_build
//! does): a half-written build is never started. The packages wait in "version-….packages" until the build is whole, so
//! a download cut off goes on from the packages already fetched.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use crate::core::base::Cancel;
use crate::core::log;
use crate::core::roblox_installs::{self, combine};
use crate::threads::Hold;

/// Roblox's client in a build folder.
pub const CLIENT: &str = "RobloxPlayerBeta.exe";
pub const COMPLETE: &str = ".complete";
const SETUP: &str = "https://setup.rbxcdn.com/";
/// Free space wanted before a download: a build takes about 406 MB on disk and 245 MB while its packages wait.
const ROOM_NEEDED: u64 = 1_000_000_000;
const TRIES: usize = 3;
const AT_ONCE: usize = 4;

/// Where each package of Roblox's manifest goes in the build folder (Bloxstrap's PackageDirectoryMap, checked against
/// a build Roblox's installer put in: every one of its 2,865 files the same, byte for byte).
pub const PACKAGE_DIRS: &[(&str, &str)] = &[
    ("RobloxApp.zip", ""),
    ("redist.zip", ""),
    ("WebView2.zip", ""),
    ("shaders.zip", "shaders"),
    ("ssl.zip", "ssl"),
    ("WebView2RuntimeInstaller.zip", "WebView2RuntimeInstaller"),
    ("content-avatar.zip", "content\\avatar"),
    ("content-configs.zip", "content\\configs"),
    ("content-fonts.zip", "content\\fonts"),
    ("content-sky.zip", "content\\sky"),
    ("content-sounds.zip", "content\\sounds"),
    ("content-textures2.zip", "content\\textures"),
    ("content-models.zip", "content\\models"),
    ("content-platform-fonts.zip", "PlatformContent\\pc\\fonts"),
    ("content-platform-dictionaries.zip", "PlatformContent\\pc\\shared_compression_dictionaries"),
    ("content-terrain.zip", "PlatformContent\\pc\\terrain"),
    ("content-textures3.zip", "PlatformContent\\pc\\textures"),
    ("extracontent-luapackages.zip", "ExtraContent\\LuaPackages"),
    ("extracontent-translations.zip", "ExtraContent\\translations"),
    ("extracontent-models.zip", "ExtraContent\\models"),
    ("extracontent-textures.zip", "ExtraContent\\textures"),
    ("extracontent-places.zip", "ExtraContent\\places"),
];

/// Packages left out on purpose: Roblox's installer (its updater; see the top of this file).
const LEFT_OUT: &[&str] = &[roblox_installs::OWN_INSTALLER];

const APP_SETTINGS: &str =
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<Settings>\r\n\t<ContentFolder>content</ContentFolder>\r\n\t<BaseUrl>http://www.roblox.com</BaseUrl>\r\n</Settings>\r\n";

#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    pub name: String,
    pub md5: String,
    pub zip_size: u64,
    pub size: u64,
}

/// Roblox's rbxPkgManifest.txt: "v0", then four lines a package (name, md5, packed size, unpacked size).
pub fn parse_manifest(text: &str) -> Result<Vec<Package>, String> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.first() != Some(&"v0") {
        return Err(format!("the manifest starts with {:?}, not v0", lines.first().copied().unwrap_or("")));
    }
    let rest = &lines[1..];
    if rest.is_empty() || rest.len() % 4 != 0 {
        return Err(format!("the manifest has {} lines after v0, not four a package", rest.len()));
    }
    rest.chunks(4)
        .map(|c| {
            let number = |s: &str| s.parse::<u64>().map_err(|_| format!("{}: {s:?} isn't a size", c[0]));
            if c[1].len() != 32 || !c[1].bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("{}: {:?} isn't an md5", c[0], c[1]));
            }
            Ok(Package { name: c[0].to_string(), md5: c[1].to_ascii_lowercase(), zip_size: number(c[2])?, size: number(c[3])? })
        })
        .collect()
}

fn dir_of(package: &str) -> Option<&'static str> {
    PACKAGE_DIRS.iter().find(|(n, _)| n.eq_ignore_ascii_case(package)).map(|(_, d)| *d)
}

fn left_out(package: &str) -> bool {
    LEFT_OUT.iter().any(|n| n.eq_ignore_ascii_case(package))
}

/// The packages to put in, or the first one Bloxkeep doesn't know: a build with a package of unknown place isn't
/// guessed at (its files could land where Roblox doesn't look for them).
pub fn wanted(packages: &[Package]) -> Result<Vec<Package>, String> {
    if let Some(unknown) = packages.iter().find(|p| !left_out(&p.name) && dir_of(&p.name).is_none()) {
        return Err(format!("Roblox's manifest has a package Bloxkeep doesn't know where to put: {}", unknown.name));
    }
    if !packages.iter().any(|p| p.name.eq_ignore_ascii_case("RobloxApp.zip")) {
        return Err("Roblox's manifest has no RobloxApp.zip".into());
    }
    Ok(packages.iter().filter(|p| !left_out(&p.name)).cloned().collect())
}

// ───────── Where builds are ─────────

/// Tests: another folder in place of %LOCALAPPDATA%\Bloxkeep\Roblox.
static ROOT_OVERRIDE: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn root() -> PathBuf {
    if let Some(r) = ROOT_OVERRIDE.hold().clone() {
        return r;
    }
    PathBuf::from(combine(&combine(&roblox_installs::local(), "Bloxkeep"), "Roblox"))
}

pub fn is_build_name(folder: &str) -> bool {
    folder.len() > 8
        && crate::core::roblox_api::starts_with_ci(folder, "version-")
        && folder[8..].bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The client of a whole build here, else None.
pub fn client_of(folder: &str) -> Option<String> {
    if !is_build_name(folder) {
        return None;
    }
    let dir = root().join(folder);
    let exe = dir.join(CLIENT);
    (dir.join(COMPLETE).is_file() && exe.is_file()).then(|| exe.to_string_lossy().into_owned())
}

/// The whole builds here: (folder, version as Roblox numbered it, when it was put in).
pub fn installed() -> Vec<(String, String, std::time::SystemTime)> {
    let Ok(entries) = std::fs::read_dir(root()) else { return Vec::new() };
    let mut builds = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !is_build_name(&name) || client_of(&name).is_none() {
            continue;
        }
        let mark = e.path().join(COMPLETE);
        let version = std::fs::read_to_string(&mark).unwrap_or_default().trim().to_string();
        let at = std::fs::metadata(&mark).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
        builds.push((name, version, at));
    }
    builds
}

/// The newest whole build here (by Roblox's number, then when it came): what a window opens on when the live one
/// couldn't be had.
pub fn newest_installed() -> Option<String> {
    let number = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    installed().into_iter().max_by(|a, b| number(&a.1).cmp(&number(&b.1)).then(a.2.cmp(&b.2))).map(|b| b.0)
}

/// Whether a window may open on build `have` while `live` is still on its way: Roblox lets the build of the week before
/// into its servers too (0.749 and 0.750 played together in one server for 30 minutes), an older one it may not.
pub fn plays_beside(have: &str, live: &str) -> bool {
    let week = |v: &str| -> Option<(u64, i64)> {
        let mut p = v.split('.');
        Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
    };
    match (week(have), week(live)) {
        (Some((a, have)), Some((b, live))) => a == b && (0..=1).contains(&(live - have)),
        _ => false,
    }
}

/// The newest whole build here that a window may open on in place of `live`, not `live` itself: (folder, version, client).
pub fn stand_in(live: &str, version: &str) -> Option<(String, String, String)> {
    let number = |v: &str| -> Vec<u64> { v.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    let (folder, had, _) = installed()
        .into_iter()
        .filter(|b| !b.0.eq_ignore_ascii_case(live) && plays_beside(&b.1, version))
        .max_by(|a, b| number(&a.1).cmp(&number(&b.1)).then(a.2.cmp(&b.2)))?;
    let client = client_of(&folder)?;
    Some((folder, had, client))
}

/// Roblox's own install copied in as one of these builds (hard links where they can be, so in a moment and with no space
/// taken; without its updater): its client. Err: why not. Not while Roblox's installer works on it, nor when it is
/// being put in already.
pub fn take_own_install(exe: &str, folder: &str, version: &str) -> Result<String, String> {
    if !is_build_name(folder) {
        return Err(format!("{folder:?} isn't a Roblox build"));
    }
    if let Some(client) = client_of(folder) {
        return Ok(client);
    }
    if crate::core::roblox_processes::updater_running() {
        return Err("Roblox's installer is running".into());
    }
    {
        let mut jobs = JOBS.hold();
        let job = jobs.entry(folder.to_ascii_lowercase()).or_default();
        if job.running {
            return Err("it is being downloaded".into());
        }
        *job = Job { version: version.to_string(), running: true, ..Job::default() };
    }
    let r = copy_own_install(exe, &root(), version);
    if r.is_ok() {
        crate::core::roblox_build_watch::put_in(folder, version);
    }
    set_job(folder, |j| {
        j.running = false;
        j.failed = r.as_ref().err().cloned();
    });
    r
}

fn copy_own_install(exe: &str, root: &Path, version: &str) -> Result<String, String> {
    let client = roblox_installs::copy_build(exe, &root.to_string_lossy()).map_err(|e| e.to_string())?;
    let mark = Path::new(&client).parent().ok_or("it has no folder")?.join(COMPLETE);
    std::fs::write(mark, version).map_err(|e| e.to_string())?;
    Ok(client)
}

/// Whether the client is one of Bloxkeep's builds.
pub fn is_ours(exe: &str) -> bool {
    let root = root();
    Path::new(exe).starts_with(&root)
}

/// The build Roblox serves this PC now (its channel's live build): (folder, version). None until Roblox answered.
static WANTED: Mutex<Option<(String, String)>> = Mutex::new(None);

pub fn set_wanted(folder: &str, version: &str) {
    if is_build_name(folder) {
        *WANTED.hold() = Some((folder.to_string(), version.to_string()));
    }
}

pub fn wanted_build() -> Option<(String, String)> {
    WANTED.hold().clone()
}

/// The build a hold keeps new windows on (roblox_hold.rs), set by the app while it lasts.
static HELD: Mutex<Option<String>> = Mutex::new(None);

pub fn set_held(folder: Option<&str>) {
    *HELD.hold() = folder.filter(|f| is_build_name(f)).map(str::to_string);
}

/// The client a window opens on: a held build when it is here, else the live build when it is here, else the newest
/// one here (the live one still on its way, or Roblox not answering). None when no build is here yet.
pub fn current_client() -> Option<String> {
    let held = HELD.hold().clone();
    held.and_then(|f| client_of(&f))
        .or_else(|| wanted_build().and_then(|(f, _)| client_of(&f)))
        .or_else(|| newest_installed().and_then(|f| client_of(&f)))
}

static OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The core suites: no network and no Roblox there, so windows open the way they did before and no build is fetched.
pub fn turn_off() {
    OFF.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A suite about these builds, with a %LOCALAPPDATA% of its own (roblox_installs::set_local).
pub(crate) fn turn_on() {
    OFF.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// The folder of the build a client file is in.
pub fn folder_of(exe: &str) -> Option<String> {
    roblox_installs::dir_name(exe).map(|d| roblox_installs::file_name(&d))
}

/// The build windows would open on ends as it starts on this PC (App::own_build_quit), and Roblox's own install is here
/// to open them instead. Over once another build comes, which is tried again.
pub fn fails_here() -> bool {
    let Some(fails) = crate::core::prefs::lock().own_build_fails.clone() else { return false };
    current_client().and_then(|c| folder_of(&c)).is_some_and(|f| f.eq_ignore_ascii_case(&fails)) && roblox_installs::find_official_client().is_some()
}

/// Whether windows opened this way start Bloxkeep's builds: the option is for them (`meant_for`) and they run here.
pub fn applies_to(launch_via: &str) -> bool {
    meant_for(launch_via) && !fails_here()
}

/// Whether this launch option is one for Bloxkeep's builds: "Roblox" and "Directly", and "Default" when the links
/// open Roblox's own client (or nothing: Roblox isn't installed). Launchers (Bloxstrap and the like, a hand-picked one),
/// the Store edition and Roblox VNG keep their own copies of Roblox.
pub fn meant_for(launch_via: &str) -> bool {
    if OFF.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    match launch_via {
        "roblox" | "direct" => true,
        "" | "auto" => {
            let handler = if crate::core::roblox_links::held() {
                crate::core::roblox_links::before().and_then(|c| roblox_installs::exe_of_command(&c))
            } else {
                roblox_installs::protocol_handler_path()
            };
            match handler {
                None => true,
                Some(h) => {
                    roblox_installs::is_roblox_own(&h)
                        && !roblox_installs::is_vng_client(&h)
                        && roblox_installs::file_name(&h).eq_ignore_ascii_case(CLIENT)
                }
            }
        }
        _ => false,
    }
}

// ───────── Downloading ─────────

/// What a download fetches: an address, read whole.
pub type Fetch<'a> = dyn Fn(&str) -> Result<Vec<u8>, String> + Sync + 'a;

static HTTP: LazyLock<ureq::Agent> =
    LazyLock::new(|| crate::net::builder().timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(60)).build());

fn fetch_from_roblox(url: &str) -> Result<Vec<u8>, String> {
    let res = HTTP.get(url).call().map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("HTTP {code}"),
        other => other.to_string(),
    })?;
    let mut bytes = Vec::new();
    res.into_reader().take(1_000_000_000).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

fn md5_hex(bytes: &[u8]) -> String {
    use md5::{Digest, Md5};
    Md5::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A build being put in now: its bytes so far and in all, and how it ended.
#[derive(Clone, Debug, Default)]
pub struct Job {
    pub version: String,
    pub done: u64,
    pub total: u64,
    pub running: bool,
    pub failed: Option<String>,
}

static JOBS: LazyLock<Mutex<HashMap<String, Job>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// How the download of this build stands (None: none was started since Bloxkeep opened).
pub fn job(folder: &str) -> Option<Job> {
    JOBS.hold().get(&folder.to_ascii_lowercase()).cloned()
}

fn set_job(folder: &str, change: impl FnOnce(&mut Job)) {
    let mut jobs = JOBS.hold();
    change(jobs.entry(folder.to_ascii_lowercase()).or_default());
}

/// Starts putting this build in, in the background, unless it is here already or on its way. `channel`: the one
/// Roblox has this PC on, for builds only its channel's folder holds.
pub fn start(folder: &str, version: &str, channel: Option<&str>) {
    if client_of(folder).is_some() {
        return;
    }
    {
        let mut jobs = JOBS.hold();
        let job = jobs.entry(folder.to_ascii_lowercase()).or_default();
        if job.running {
            return;
        }
        *job = Job { version: version.to_string(), running: true, ..Job::default() };
    }
    let (folder, version, channel) = (folder.to_string(), version.to_string(), channel.map(str::to_string));
    crate::threads::run(move || {
        let started = std::time::Instant::now();
        // Roblox's own install is this very build: copied in at once, nothing to download.
        let own = roblox_installs::find_official_client()
            .filter(|exe| roblox_installs::dir_name(exe).is_some_and(|d| roblox_installs::file_name(&d).eq_ignore_ascii_case(&folder)))
            .filter(|_| !crate::core::roblox_processes::updater_running());
        if let Some(exe) = own {
            match copy_own_install(&exe, &root(), &version) {
                Ok(_) => {
                    crate::core::roblox_build_watch::put_in(&folder, &version);
                    log::note(&format!("Roblox builds: {version} ({folder}) put in from Roblox's own install."));
                    set_job(&folder, |j| j.running = false);
                    return;
                }
                Err(e) => log::note(&format!("Roblox builds: {version} ({folder}) couldn't be copied from Roblox's own install ({e}); downloaded instead.")),
            }
        }
        let r = install(&root(), &folder, &version, channel.as_deref(), &fetch_from_roblox, &Cancel::new(), &|done, total| {
            set_job(&folder, |j| {
                j.done = done;
                j.total = total;
            })
        });
        match &r {
            Ok(_) => {
                crate::core::roblox_build_watch::put_in(&folder, &version);
                log::note(&format!("Roblox builds: {version} ({folder}) put in, in {} s.", started.elapsed().as_secs()));
            }
            Err(e) => log::note(&format!("Roblox builds: {version} ({folder}) couldn't be put in: {e}")),
        }
        set_job(&folder, |j| {
            j.running = false;
            j.failed = r.err();
        });
    });
}

/// Free space for this user on the drive holding `dir` (the nearest folder that exists).
fn free_bytes(dir: &Path) -> Option<u64> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut at = Some(dir);
    while let Some(d) = at {
        if d.is_dir() {
            let w = crate::core::win_kit::wide(&d.to_string_lossy());
            let (mut available, mut total, mut free) = (0u64, 0u64, 0u64);
            // SAFETY: plain call with three out values on the stack.
            let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut available, &mut total, &mut free) };
            return (ok != 0).then_some(available);
        }
        at = d.parent();
    }
    None
}

/// Puts the build in under `root` and returns its client. Packages already fetched (in "<folder>.packages") are kept
/// when their md5 holds; each other one is fetched, up to three tries when its md5 doesn't match.
#[allow(clippy::too_many_arguments)]
pub fn install(
    root: &Path,
    folder: &str,
    version: &str,
    channel: Option<&str>,
    fetch: &Fetch<'_>,
    ct: &Cancel,
    progress: &(dyn Fn(u64, u64) + Sync),
) -> Result<String, String> {
    if !is_build_name(folder) {
        return Err(format!("{folder:?} isn't a Roblox build"));
    }
    let done = root.join(folder);
    if done.join(COMPLETE).is_file() && done.join(CLIENT).is_file() {
        return Ok(done.join(CLIENT).to_string_lossy().into_owned());
    }
    if let Some(free) = free_bytes(root)
        && free < ROOM_NEEDED
    {
        return Err(format!("only {} MB free on the drive, {} MB wanted", free / 1_000_000, ROOM_NEEDED / 1_000_000));
    }
    // Roblox serves a test channel's builds from that channel's folder; the main one's from the top.
    let mut base = format!("{SETUP}{folder}-");
    let manifest = match fetch(&format!("{base}rbxPkgManifest.txt")) {
        Ok(m) => m,
        Err(first) => match channel.filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case("production") && !c.eq_ignore_ascii_case("live")) {
            Some(c) => {
                base = format!("{SETUP}channel/{}/{folder}-", c.to_ascii_lowercase());
                fetch(&format!("{base}rbxPkgManifest.txt")).map_err(|e| format!("its manifest: {first}; from channel {c}: {e}"))?
            }
            None => return Err(format!("its manifest: {first}")),
        },
    };
    let packages = wanted(&parse_manifest(&String::from_utf8_lossy(&manifest))?)?;
    let total: u64 = packages.iter().map(|p| p.zip_size).sum();
    let packed = root.join(format!("{folder}.packages"));
    std::fs::create_dir_all(&packed).map_err(|e| format!("making its folder: {e}"))?;

    // Fetched AT_ONCE at a time; each written whole before it counts. A package that fails doesn't stop the others: what
    // was fetched stays for the next try, which then fetches only what is missing.
    let fetched = std::sync::atomic::AtomicU64::new(0);
    let queue = Mutex::new(packages.clone());
    let failed: Mutex<Option<String>> = Mutex::new(None);
    progress(0, total);
    crate::threads::scope(|s| {
        for _ in 0..AT_ONCE {
            s.spawn(|| {
                loop {
                    if ct.is_cancelled() {
                        return;
                    }
                    let Some(p) = queue.hold().pop() else { return };
                    if let Err(e) = fetch_package(&base, &packed, &p, fetch) {
                        failed.hold().get_or_insert(e);
                        continue;
                    }
                    let now = fetched.fetch_add(p.zip_size, std::sync::atomic::Ordering::Relaxed) + p.zip_size;
                    progress(now.min(total), total);
                }
            });
        }
    });
    if let Some(e) = failed.into_inner().unwrap_or_else(|e| e.into_inner()) {
        return Err(e);
    }
    if ct.is_cancelled() {
        return Err("stopped".into());
    }

    let part = root.join(format!("{folder}.part"));
    if part.exists() {
        std::fs::remove_dir_all(&part).map_err(|e| format!("clearing an earlier try: {e}"))?;
    }
    for p in &packages {
        let into = part.join(dir_of(&p.name).unwrap_or_default());
        unpack(&packed.join(&p.name), &into).map_err(|e| format!("unpacking {}: {e}", p.name))?;
    }
    std::fs::write(part.join("AppSettings.xml"), APP_SETTINGS).map_err(|e| format!("writing AppSettings.xml: {e}"))?;
    if !part.join(CLIENT).is_file() {
        return Err(format!("{CLIENT} isn't in the build"));
    }
    std::fs::write(part.join(COMPLETE), version).map_err(|e| e.to_string())?;
    if done.exists() {
        std::fs::remove_dir_all(&done).map_err(|e| format!("clearing a half build: {e}"))?;
    }
    std::fs::rename(&part, &done).map_err(|e| format!("naming the build: {e}"))?;
    let _ = std::fs::remove_dir_all(&packed);
    progress(total, total);
    Ok(done.join(CLIENT).to_string_lossy().into_owned())
}

fn fetch_package(base: &str, packed: &Path, p: &Package, fetch: &Fetch<'_>) -> Result<(), String> {
    let file = packed.join(&p.name);
    if std::fs::read(&file).is_ok_and(|b| md5_hex(&b) == p.md5) {
        return Ok(());
    }
    let mut last = String::new();
    for _ in 0..TRIES {
        match fetch(&format!("{base}{}", p.name)) {
            Ok(bytes) if md5_hex(&bytes) == p.md5 => {
                let tmp = packed.join(format!("{}.tmp", p.name));
                std::fs::write(&tmp, &bytes).map_err(|e| format!("writing {}: {e}", p.name))?;
                std::fs::rename(&tmp, &file).map_err(|e| format!("writing {}: {e}", p.name))?;
                return Ok(());
            }
            Ok(bytes) => last = format!("{}: md5 {} isn't the manifest's {}", p.name, md5_hex(&bytes), p.md5),
            Err(e) => last = format!("{}: {e}", p.name),
        }
    }
    Err(last)
}

/// A package's files into `into`; a name that would leave `into` (absolute, "..") is refused.
fn unpack(zip_file: &Path, into: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip_file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().replace('/', "\\");
        let rel = PathBuf::from(name.trim_start_matches('\\'));
        if rel.components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
            return Err(format!("{:?} would land outside the build", entry.name()));
        }
        let target = into.join(&rel);
        if entry.is_dir() || name.ends_with('\\') {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&target).map_err(|e| format!("{}: {e}", rel.display()))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| format!("{}: {e}", rel.display()))?;
    }
    Ok(())
}

// ───────── Clearing out ─────────

/// Removes the builds not in `keep` that no Roblox runs from (`running`: the clients' files), and what was left of
/// downloads that didn't finish (unless one runs now). Returns the builds removed. `letting_go`: told of each build
/// before anything of it goes.
pub fn sweep(keep: &HashSet<String>, running: &[String], letting_go: &dyn Fn(&str)) -> Vec<String> {
    let root = root();
    let Ok(entries) = std::fs::read_dir(&root) else { return Vec::new() };
    let keep: HashSet<String> = keep.iter().map(|k| k.to_ascii_lowercase()).collect();
    let mut removed = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let build = name.split('.').next().unwrap_or_default().to_string();
        if !is_build_name(&build) || keep.contains(&build.to_ascii_lowercase()) || job(&build).is_some_and(|j| j.running) {
            continue;
        }
        let path = e.path();
        if running.iter().any(|exe| Path::new(exe).starts_with(&path)) {
            continue;
        }
        letting_go(&name);
        // Its mark first: one only half removed (a file in use) must not pass for whole.
        let _ = std::fs::remove_file(path.join(COMPLETE));
        match std::fs::remove_dir_all(&path) {
            Ok(()) => removed.push(name),
            // A file still in use (a Roblox closing just now): tried again at the next sweep.
            Err(err) => log::note(&format!("Roblox builds: {name} couldn't be removed yet: {err}")),
        }
    }
    removed
}

/// The channel Roblox has this PC on (what Roblox's client reads as it starts: "RobloxChannel has been set to …"),
/// None for the main one.
pub fn channel() -> Option<String> {
    roblox_installs::registry::current_user(r"Software\ROBLOX Corporation\Environments\RobloxPlayer\Channel")?
        .string(Some("www.roblox.com"))
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case("production") && !c.eq_ignore_ascii_case("live"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            for (name, bytes) in files {
                z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(bytes).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    fn manifest_of(packages: &[(&str, &[u8])]) -> String {
        let mut text = String::from("v0\r\n");
        for (name, bytes) in packages {
            text.push_str(&format!("{name}\r\n{}\r\n{}\r\n{}\r\n", md5_hex(bytes), bytes.len(), bytes.len() * 2));
        }
        text
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bloxkeep-builds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The tests that stand in for the builds' folder (ROOT_OVERRIDE) run one at a time.
    static ONE_ROOT: Mutex<()> = Mutex::new(());

    /// By hand, with the network: BUILD_CHECK_FOLDER (version-…) put in under BUILD_CHECK_ROOT from Roblox's own servers.
    #[test]
    #[ignore]
    fn puts_in_a_real_build() {
        let root = PathBuf::from(std::env::var("BUILD_CHECK_ROOT").unwrap());
        let folder = std::env::var("BUILD_CHECK_FOLDER").unwrap();
        let started = std::time::Instant::now();
        install(&root, &folder, "check", None, &fetch_from_roblox, &Cancel::new(), &|d, t| {
            if t > 0 && d * 10 / t != (d.saturating_sub(1)) * 10 / t {
                println!("{}%", d * 100 / t);
            }
        })
        .unwrap();
        println!("put in, in {} s", started.elapsed().as_secs());
    }

    #[test]
    fn reads_a_manifest() {
        let p = parse_manifest("v0\nRobloxApp.zip\n0123456789abcdef0123456789ABCDEF\n10\n20\n").unwrap();
        assert_eq!(p, vec![Package { name: "RobloxApp.zip".into(), md5: "0123456789abcdef0123456789abcdef".into(), zip_size: 10, size: 20 }]);
        assert!(parse_manifest("v1\n").is_err());
        assert!(parse_manifest("v0\nRobloxApp.zip\nnot-md5\n1\n2\n").is_err());
        assert!(parse_manifest("v0\nRobloxApp.zip\n0123456789abcdef0123456789abcdef\n1\n").is_err());
    }

    #[test]
    fn leaves_the_installer_out_and_refuses_an_unknown_package() {
        let p = |n: &str| Package { name: n.into(), md5: "0".repeat(32), zip_size: 1, size: 1 };
        let got = wanted(&[p("RobloxApp.zip"), p("RobloxPlayerInstaller.exe"), p("content-sky.zip")]).unwrap();
        assert_eq!(got.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["RobloxApp.zip", "content-sky.zip"]);
        assert!(wanted(&[p("RobloxApp.zip"), p("content-new.zip")]).unwrap_err().contains("content-new.zip"));
        assert!(wanted(&[p("content-sky.zip")]).is_err());
    }

    #[test]
    fn puts_a_build_in_from_its_packages() {
        let root = temp("install");
        let app = zip_of(&[("RobloxPlayerBeta.exe", b"client"), ("RobloxPlayerBeta.dll", b"dll")]);
        let sky = zip_of(&[("sky512.tex", b"sky"), ("sub/x.tex", b"x")]);
        let installer = b"MZ installer".to_vec();
        let manifest = manifest_of(&[("RobloxApp.zip", &app), ("content-sky.zip", &sky), ("RobloxPlayerInstaller.exe", &installer)]);
        let asked = Mutex::new(Vec::new());
        let fetch = |url: &str| -> Result<Vec<u8>, String> {
            asked.hold().push(url.to_string());
            let name = url.rsplit_once("version-abc123-").map(|(_, n)| n).unwrap_or_default();
            match name {
                "rbxPkgManifest.txt" => Ok(manifest.clone().into_bytes()),
                "RobloxApp.zip" => Ok(app.clone()),
                "content-sky.zip" => Ok(sky.clone()),
                _ => Err("HTTP 404".into()),
            }
        };
        let exe = install(&root, "version-abc123", "0.750.0.1", None, &fetch, &Cancel::new(), &|_, _| {}).unwrap();
        let build = root.join("version-abc123");
        assert_eq!(PathBuf::from(&exe), build.join(CLIENT));
        assert_eq!(std::fs::read(build.join("content\\sky\\sub\\x.tex")).unwrap(), b"x");
        assert!(!build.join("RobloxPlayerInstaller.exe").exists());
        assert!(build.join("AppSettings.xml").is_file());
        assert_eq!(std::fs::read_to_string(build.join(COMPLETE)).unwrap(), "0.750.0.1");
        assert!(!root.join("version-abc123.part").exists() && !root.join("version-abc123.packages").exists());
        assert!(!asked.hold().iter().any(|u| u.ends_with(".exe")));
        // Asked again: already there, nothing fetched.
        asked.hold().clear();
        install(&root, "version-abc123", "0.750.0.1", None, &fetch, &Cancel::new(), &|_, _| {}).unwrap();
        assert!(asked.hold().is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_bad_package_leaves_no_build_and_its_good_ones_wait() {
        let root = temp("bad");
        let app = zip_of(&[("RobloxPlayerBeta.exe", b"client")]);
        let sky = zip_of(&[("a.tex", b"a")]);
        let manifest = manifest_of(&[("RobloxApp.zip", &app), ("content-sky.zip", &sky)]);
        let tries = Mutex::new(0);
        let broken = |url: &str| -> Result<Vec<u8>, String> {
            if url.ends_with("rbxPkgManifest.txt") {
                return Ok(manifest.clone().into_bytes());
            }
            if url.ends_with("content-sky.zip") {
                *tries.hold() += 1;
                return Ok(b"garbage".to_vec());
            }
            Ok(app.clone())
        };
        let err = install(&root, "version-bad1", "1", None, &broken, &Cancel::new(), &|_, _| {}).unwrap_err();
        assert!(err.contains("md5"), "{err}");
        assert_eq!(*tries.hold(), TRIES);
        assert!(!root.join("version-bad1").exists());
        assert!(root.join("version-bad1.packages").join("RobloxApp.zip").is_file());
        // The next try fetches only what's missing.
        let fetched = Mutex::new(Vec::new());
        let good = |url: &str| -> Result<Vec<u8>, String> {
            fetched.hold().push(url.rsplit('-').next().unwrap_or_default().to_string());
            if url.ends_with("rbxPkgManifest.txt") {
                Ok(manifest.clone().into_bytes())
            } else if url.ends_with("content-sky.zip") {
                Ok(sky.clone())
            } else {
                Ok(app.clone())
            }
        };
        install(&root, "version-bad1", "1", None, &good, &Cancel::new(), &|_, _| {}).unwrap();
        assert!(!fetched.hold().iter().any(|n| n == "RobloxApp.zip"), "{:?}", fetched.hold());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_test_channels_build_comes_from_its_folder() {
        let root = temp("channel");
        let app = zip_of(&[("RobloxPlayerBeta.exe", b"client")]);
        let manifest = manifest_of(&[("RobloxApp.zip", &app)]);
        let fetch = |url: &str| -> Result<Vec<u8>, String> {
            if !url.contains("/channel/ztest/") {
                return Err("HTTP 403".into());
            }
            if url.ends_with("rbxPkgManifest.txt") { Ok(manifest.clone().into_bytes()) } else { Ok(app.clone()) }
        };
        install(&root, "version-ch1", "1", Some("ZTest"), &fetch, &Cancel::new(), &|_, _| {}).unwrap();
        assert!(install(&root, "version-ch2", "1", None, &fetch, &Cancel::new(), &|_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refuses_a_file_outside_the_build() {
        let root = temp("escape");
        let app = zip_of(&[("RobloxPlayerBeta.exe", b"client"), ("../evil.txt", b"x")]);
        let manifest = manifest_of(&[("RobloxApp.zip", &app)]);
        let fetch = |url: &str| -> Result<Vec<u8>, String> { if url.ends_with(".txt") { Ok(manifest.clone().into_bytes()) } else { Ok(app.clone()) } };
        assert!(install(&root, "version-esc1", "1", None, &fetch, &Cancel::new(), &|_, _| {}).is_err());
        assert!(!root.join("evil.txt").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn opens_beside_only_a_build_of_this_week_or_the_last() {
        assert!(plays_beside("0.751.0.7511591", "0.751.0.7511602"));
        assert!(plays_beside("0.750.1.7502041", "0.751.0.7511602"));
        assert!(!plays_beside("0.749.0.7490001", "0.751.0.7511602"));
        assert!(!plays_beside("0.752.0.7520001", "0.751.0.7511602"), "a test channel's newer one");
        assert!(!plays_beside("", "0.751.0.7511602") && !plays_beside("0.751.0.1", ""));
    }

    #[test]
    fn opens_on_the_newest_close_build_while_the_live_one_comes() {
        let _one = ONE_ROOT.hold();
        let root = temp("stand");
        *ROOT_OVERRIDE.hold() = Some(root.clone());
        for (b, v) in [("version-a749", "0.749.0.1"), ("version-a750", "0.750.0.9"), ("version-b750", "0.750.0.10"), ("version-c751", "0.751.0.2")] {
            std::fs::create_dir_all(root.join(b)).unwrap();
            std::fs::write(root.join(b).join(CLIENT), "x").unwrap();
            std::fs::write(root.join(b).join(COMPLETE), v).unwrap();
        }
        let pick = |live: &str, v: &str| stand_in(live, v).map(|s| s.0);
        assert_eq!(pick("version-new", "0.751.0.3").as_deref(), Some("version-c751"));
        assert_eq!(pick("version-c751", "0.751.0.2").as_deref(), Some("version-b750"), "never the one still coming itself");
        assert_eq!(pick("version-new", "0.753.0.1"), None, "two weeks old: waited for instead");
        *ROOT_OVERRIDE.hold() = None;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn roblox_own_install_becomes_a_build() {
        let base = temp("own");
        let own = base.join("Versions").join("version-own1");
        std::fs::create_dir_all(own.join("content")).unwrap();
        for f in [CLIENT, roblox_installs::OWN_INSTALLER, "content\\a.txt"] {
            std::fs::write(own.join(f), "x").unwrap();
        }
        let root = base.join("ours");
        std::fs::create_dir_all(&root).unwrap();
        copy_own_install(&own.join(CLIENT).to_string_lossy(), &root, "0.751.0.1").unwrap();
        let made = root.join("version-own1");
        assert_eq!(std::fs::read_to_string(made.join(COMPLETE)).unwrap(), "0.751.0.1");
        assert!(made.join(CLIENT).is_file() && made.join("content\\a.txt").is_file());
        assert!(!made.join(roblox_installs::OWN_INSTALLER).exists(), "without its updater");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sweeps_builds_nobody_needs() {
        let _one = ONE_ROOT.hold();
        let root = temp("sweep");
        *ROOT_OVERRIDE.hold() = Some(root.clone());
        for b in ["version-old1", "version-live1", "version-run1"] {
            std::fs::create_dir_all(root.join(b)).unwrap();
            std::fs::write(root.join(b).join(CLIENT), "x").unwrap();
            std::fs::write(root.join(b).join(COMPLETE), "1").unwrap();
        }
        std::fs::create_dir_all(root.join("version-half1.part")).unwrap();
        std::fs::create_dir_all(root.join("other")).unwrap();
        let running = vec![root.join("version-run1").join(CLIENT).to_string_lossy().into_owned()];
        let mut removed = sweep(&HashSet::from(["VERSION-LIVE1".to_string()]), &running, &|_| {});
        removed.sort();
        assert_eq!(removed, ["version-half1.part", "version-old1"]);
        assert!(root.join("version-live1").is_dir() && root.join("version-run1").is_dir() && root.join("other").is_dir());
        *ROOT_OVERRIDE.hold() = None;
        let _ = std::fs::remove_dir_all(&root);
    }
}
