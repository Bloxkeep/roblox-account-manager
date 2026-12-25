//! Roblox allows one client per session through a named event, "ROBLOX_singletonEvent": a client opening it tells the
//! running one to close. Taking the name first as a mutex makes Roblox's create fail (one object per name, whatever its
//! kind), so clients run side by side. Holding the event itself stopped working with October 2026 builds. Nothing is
//! injected into or read from Roblox. Names the Roblox watch finds (RobloxWatch) are taken the same way.
use std::sync::Mutex;

use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError},
    System::Threading::{CreateMutexW, ReleaseMutex},
};

use super::{
    base::{Res, Stamp},
    log,
    win_kit::{self, Hive, RegKey, stamp_to_filetime, wide},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayAutostart {
    pub value_name: String,
    pub enabled: bool,
}

pub const EVENT_NAME: &str = "ROBLOX_singletonEvent";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const STARTUP_APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

struct Held {
    /// Each mutex (its handle) and whether this run owns it.
    held: Vec<(isize, bool)>,
    held_names: Vec<String>,
    extra: Vec<String>,
    armed: bool,
    /// A name is another program's mutex this app may not open (one run as administrator): nothing is held here, so it
    /// is taken again as soon as that program lets it go.
    theirs: bool,
    /// The last try found the name taken as an event.
    blocked: bool,
    /// What the last try came to, as error.log was told.
    told: Option<Outcome>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Ours,
    Theirs,
    Blocked(u32),
}

static STATE: Mutex<Held> =
    Mutex::new(Held { held: Vec::new(), held_names: Vec::new(), extra: Vec::new(), armed: false, theirs: false, blocked: false, told: None });

fn state() -> std::sync::MutexGuard<'static, Held> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// True while every name is held as a mutex — by this app, or by another multi-instance tool (then it works too), also
/// one whose mutex this app may not open.
/// False when a Roblox client got there first: the name is its event, until every client has closed.
pub fn armed() -> bool {
    state().armed
}

/// The checks set it as the C# tests set the Armed property (nothing is taken or let go).
pub(crate) fn set_armed(value: bool) {
    state().armed = value;
}

/// The names held besides EVENT_NAME (the Roblox watch's), for the page.
pub fn extra_held() -> Vec<String> {
    let s = state();
    if s.armed { s.held_names.iter().skip(1).cloned().collect() } else { Vec::new() }
}

/// The last `enable` found the name taken as an event, and nothing let it be taken since: by a Roblox client, or with
/// none running by another program.
pub fn blocked() -> bool {
    let s = state();
    s.blocked && !s.armed
}

/// Held, but the names to hold changed since, or only another program holds them: taken again once no Roblox client is
/// running.
pub fn stale() -> bool {
    let s = state();
    s.armed && (s.theirs || s.held_names != wanted(&s))
}

/// Names to hold next to EVENT_NAME from the next `enable` on.
pub fn set_extra_names(names: &[String]) {
    let mut out: Vec<String> = Vec::new();
    for n in names {
        if n != EVENT_NAME && !out.contains(n) {
            out.push(n.clone());
        }
    }
    state().extra = out;
}

fn wanted(s: &Held) -> Vec<String> {
    std::iter::once(EVENT_NAME.to_string()).chain(s.extra.iter().cloned()).collect()
}

/// Must be called on a thread that stays (the UI thread): a mutex is owned by the thread that creates it.
pub fn enable() {
    let mut s = state();
    disable_locked(&mut s);
    let names = wanted(&s);
    let mut theirs = false;
    for name in &names {
        let n = wide(name);
        // SAFETY: plain call; the handle is kept in `held` and closed by `disable`.
        let (handle, error) = unsafe {
            let h = CreateMutexW(std::ptr::null(), 1, n.as_ptr());
            (h, GetLastError())
        };
        // The name is Roblox's event (a client is running, perhaps the one Windows starts in the tray): the
        // process check tries again once no client is running.
        if handle.is_null() {
            // Refused, not "another kind of object": a mutex of a program run as administrator. Roblox's event can't be
            // made over it either, so its windows do run side by side.
            if error == ERROR_ACCESS_DENIED {
                theirs = true;
                continue;
            }
            disable_locked(&mut s);
            s.blocked = true;
            tell(&mut s, Outcome::Blocked(error));
            return;
        }
        s.held.push((handle as isize, error != ERROR_ALREADY_EXISTS));
    }
    s.held_names = names;
    s.armed = true;
    s.theirs = theirs;
    tell(&mut s, if theirs { Outcome::Theirs } else { Outcome::Ours });
}

/// error.log's line, once each time a try comes to something else than the one before.
fn tell(s: &mut Held, now: Outcome) {
    let before = s.told.replace(now);
    if before == Some(now) || (before.is_none() && now == Outcome::Ours) {
        return;
    }
    log::note(&match now {
        Outcome::Ours => "Multi-Roblox: Roblox's single-window lock taken; ready.".to_string(),
        Outcome::Theirs => "Multi-Roblox: another program, run as administrator, already holds Roblox's single-window lock as Bloxkeep would; ready.".to_string(),
        Outcome::Blocked(error) => format!(
            "Multi-Roblox: Roblox's single-window lock is taken already (Windows error {error}); not ready. Programs of Roblox's or for it running: {}.",
            roblox_programs()
        ),
    });
}

/// The programs running that are Roblox's or made for it, by name: which may hold the lock. (Windows doesn't say whose
/// it is, and other programs' names aren't noted.)
fn roblox_programs() -> String {
    let mut names: Vec<String> = win_kit::process_list()
        .unwrap_or_default()
        .iter()
        .map(|p| win_kit::file_stem(&p.exe))
        .filter(|n| {
            let n = n.to_lowercase();
            ["roblox", "rblx", "strap", "multiblox"].iter().any(|m| n.contains(m))
        })
        .collect();
    names.sort();
    names.dedup();
    if names.is_empty() { "none".into() } else { names.join(", ") }
}

pub fn disable() {
    disable_locked(&mut state());
}

fn disable_locked(s: &mut Held) {
    for &(handle, owned) in &s.held {
        // SAFETY: the handles were made by `enable` and are released and closed once.
        unsafe {
            if owned {
                ReleaseMutex(handle as _); // ApplicationException (not owned by this thread) is let go
            }
            CloseHandle(handle as _);
        }
    }
    s.held.clear();
    s.held_names.clear();
    s.armed = false;
    s.theirs = false;
    s.blocked = false;
}

/// Roblox's start-with-Windows entry ("--launch-to-tray"), whose hidden client grabs the singleton first.
pub fn find_tray_autostart() -> Res<Option<TrayAutostart>> {
    let Some(run) = RegKey::open(Hive::CurrentUser, RUN_KEY, false)? else {
        return Ok(None);
    };
    for name in run.value_names() {
        let Some(command) = run.get_string(&name) else {
            continue;
        };
        let lower = command.to_lowercase();
        if !lower.contains("robloxplayerbeta") || !lower.contains("--launch-to-tray") {
            continue;
        }
        let approved = RegKey::open(Hive::CurrentUser, STARTUP_APPROVED_KEY, false)?;
        // Task Manager marks a disabled startup entry with an odd first byte (0x03); missing means enabled.
        let enabled = match approved.and_then(|k| k.get_binary(&name)) {
            Some(flags) if !flags.is_empty() => flags[0] & 1 == 0,
            _ => true,
        };
        return Ok(Some(TrayAutostart { value_name: name, enabled }));
    }
    Ok(None)
}

/// Same effect as switching the entry off in Task Manager › Startup apps (and reversible there).
pub fn disable_tray_autostart(entry: &TrayAutostart) -> Res<()> {
    let key = RegKey::create(Hive::CurrentUser, STARTUP_APPROVED_KEY)?;
    let mut data = [0u8; 12];
    data[0] = 0x03;
    data[4..12].copy_from_slice(&stamp_to_filetime(Stamp::utc_now()).to_le_bytes());
    key.set_binary(&entry.value_name, &data)
}
