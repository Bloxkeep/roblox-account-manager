//! Unexpected errors go to error.log in the data folder instead of crashing the app.
//! Only exception details are written — never account data. At 1 MB the log moves to error.log.1 and the one there to
//! error.log.2 (the one there goes), so a bug report still has days of lines from before (3 MB in all).
//!
//! The same lines, and what Bloxkeep does for each account (activity.rs), are also kept in memory for Statistics ›
//! Console: the last CONSOLE_MOST of them, a line said again folded into the one before it ("×12").
use std::{
    collections::VecDeque,
    io::Write,
    panic::Location,
    sync::{LazyLock, Mutex, atomic::{AtomicBool, Ordering}},
    time::{Duration, Instant},
};

use super::base::Stamp;
use crate::threads::Hold;
use regex::Regex;

/// error.log's size before it moves to error.log.1: 1 MB each, about a week of a real log (256 KB held about a day and
/// a half, 2026-11-17). Only appended to and its size looked at while the app runs; a bug report sends the end
/// (FEEDBACK_LOG_MAX), so a bigger file costs nothing there.
pub const MAX_SIZE: u64 = 1024 * 1024;
/// How far it may grow while something holds it open.
const HELD_SIZE: u64 = 8 * MAX_SIZE;
// A short per-process tag survives rotation even when the start line is in a different file.
static RUN: LazyLock<String> = LazyLock::new(|| format!("{:x}-{}", Stamp::utc_now().unix_ms(), std::process::id()));

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Info,
    Warn,
    Error,
    Crash,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
            Self::Crash => "CRASH",
        }
    }
}

#[track_caller]
pub fn write(ex: &dyn std::fmt::Display) {
    record(Level::Error, &ex.to_string(), true);
}

/// Pollers on different threads can alternate failures faster than consecutive-line folding can catch.
/// Keep a bounded, one-minute window per reporting site and failure. Only pass stable, non-private descriptions.
#[track_caller]
fn intermittent(level: Level, text: &str) {
    intermittent_at(level, text, true, Location::caller());
}

fn intermittent_at(level: Level, text: &str, show: bool, caller: &'static Location<'static>) {
    struct Seen {
        at: Instant,
        caller: &'static Location<'static>,
        level: Level,
        text: String,
    }
    static RECENT: Mutex<VecDeque<Seen>> = Mutex::new(VecDeque::new());
    {
        let mut recent = RECENT.hold();
        while recent.front().is_some_and(|r| r.at.elapsed() >= Duration::from_secs(60)) {
            recent.pop_front();
        }
        if recent.iter().any(|r| r.caller == caller && r.level == level && r.text == text) {
            return;
        }
        if recent.len() >= 256 {
            recent.pop_front();
        }
        recent.push_back(Seen { at: Instant::now(), caller, level, text: text.into() });
    }
    record_at(level, text, show, caller);
}

/// What the plain modules (bk-base, through its hooks) write: their own caller's place kept, as the core's own lines.
pub fn from_base(kind: bk_base::hooks::LogKind, text: &str, at: &'static Location<'static>) {
    use bk_base::hooks::LogKind;
    match kind {
        LogKind::Note => record_at(Level::Info, text, true, at),
        LogKind::NoteFile => record_at(Level::Info, text, false, at),
        LogKind::ErrorFile => record_at(Level::Error, text, false, at),
        LogKind::Problem => intermittent_at(Level::Error, text, true, at),
        LogKind::Warning => intermittent_at(Level::Warn, text, true, at),
        LogKind::WarningFile => intermittent_at(Level::Warn, text, false, at),
    }
}

#[track_caller]
pub fn problem(text: &str) {
    intermittent(Level::Error, text);
}

#[track_caller]
pub fn warning(text: &str) {
    intermittent(Level::Warn, text);
}

/// Background refreshes have no command reply to report an error. Do not log their raw messages.
#[track_caller]
pub fn background<T>(operation: &'static str, result: super::base::Res<T>) {
    if let Err(error) = result
        && !matches!(error.message(), "cancelled" | "TaskCanceledException: The request was canceled.")
    {
        let kind = super::app::controller::os_error_code(error.message())
            .map(|code| format!("os error {code}"))
            .unwrap_or_else(|| super::app::App::log_kind_of(&error));
        problem(&format!("Background: {operation} failed ({kind})"));
    }
}

/// A short diagnostic line. Callers pass no account data.
#[track_caller]
pub fn note(text: &str) {
    record(Level::Info, text, true);
}

/// A distinct incident, already de-duplicated by its state change.
#[track_caller]
pub fn warn(text: &str) {
    record(Level::Warn, text, true);
}

/// File only, e.g. a block of Roblox's own log lines.
#[track_caller]
pub fn note_file(text: &str) {
    record(Level::Info, text, false);
}

#[track_caller]
pub fn warn_file(text: &str) {
    record(Level::Warn, text, false);
}

#[track_caller]
pub fn error_file(text: &str) {
    record(Level::Error, text, false);
}

#[track_caller]
pub fn shown(kind: &str, text: &str) {
    let level = if kind == "error" { Level::Error } else { Level::Warn };
    record(level, &format!("Shown ({kind}): {text}"), false);
}

/// A last guard for both the Console and the file. Never log a request or its arguments deliberately.
static SECRETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)_\|WARNING:-DO-NOT-SHARE-THIS[^\t\n\x0B\x0C\r "']*|https?://(?:[a-z]+\.)?discord(?:app)?\.com/api/(?:v[0-9]+/)?webhooks/[^\t\n\x0B\x0C\r ]+"#,
        r#"|(?-u:\b)(?:authorization|cookie|set-cookie)(?-u:\b)["']?[ \t]*:[^\r\n]*"#,
        r#"|(?-u:\b)(?:ROBLOSECURITY|x-csrf-token|access_token|refresh_token|password|authenticationticket|ticket|token)(?-u:\b)["']?[ \t]*[:=][ \t]*(?:"(?:\\.|[^"\\])*"|'[^']*'|[^\t\n\x0B\x0C\r &,;]+)"#,
    )).expect("secrets pattern")
});

// Strip any build machine directory. Relative paths disambiguate e.g. core/app/games.rs and pages/games.rs.
pub(super) fn site(loc: &Location<'_>) -> String {
    let file = loc.file().replace('\\', "/");
    let relative = file.rsplit_once("/src/").map(|(_, s)| s)
        .or_else(|| file.strip_prefix("src/")).unwrap_or_else(|| file.rsplit('/').next().unwrap_or(""));
    format!("{relative}:{}", loc.line())
}

struct Repeat {
    level: Level,
    site: String,
    text: String,
    times: u32,
    since: Instant,
    last: Stamp,
    elapsed: Duration,
    thread: String,
}

// One lock covers folding, rotation and writing, so a summary follows the record it describes.
static LAST: Mutex<Option<Repeat>> = Mutex::new(None);
const REPEAT_SPAN: Duration = Duration::from_secs(600);

#[track_caller]
fn record(level: Level, text: &str, show: bool) {
    record_at(level, text, show, Location::caller());
}

fn record_at(level: Level, text: &str, show: bool, at: &'static Location<'static>) {
    let text = SECRETS.replace_all(text, "[secret]").into_owned();
    let site = site(at);
    let now = Stamp::utc_now();
    if show {
        let (kind, tone, words) = match level {
            Level::Error | Level::Crash => ("error", "bad", text.trim().to_string()),
            Level::Warn => ("warn", "warn", text.trim().to_string()),
            Level::Info => ("note", "note", text.trim().to_string()),
        };
        push_line(kind, None, tone, "", words, now.unix_secs());
    }
    let current = std::thread::current();
    let thread = current.name().unwrap_or("unnamed");
    let mut last = LAST.hold();
    if let Some(r) = last.as_mut()
        && r.level == level && r.site == site && r.text == text
        && r.since.elapsed() < REPEAT_SPAN
    {
        r.times = r.times.saturating_add(1);
        r.last = now;
        r.elapsed = r.since.elapsed();
        thread.clone_into(&mut r.thread);
        return;
    }
    if let Some(r) = last.take() {
        r.summary();
    }
    // Retry the next occurrence if the disk was temporarily unavailable.
    static DISK_FAILED: AtomicBool = AtomicBool::new(false);
    match put(now, level, thread, &site, &text) {
        Ok(()) => {
            *last = Some(Repeat { level, site, text, times: 0, since: Instant::now(), last: now, elapsed: Duration::ZERO, thread: thread.into() });
            if DISK_FAILED.swap(false, Ordering::Relaxed) {
                push_line("note", None, "note", "", "Logger: writing to error.log resumed.".into(), now.unix_secs());
            }
        }
        Err(e) => {
            // Do not recurse into the failing writer. The Console is still available.
            if !DISK_FAILED.swap(true, Ordering::Relaxed) {
                push_line("error", None, "bad", "", format!("Logger: could not write error.log ({e})"), now.unix_secs());
            }
        }
    }
}

impl Repeat {
    fn summary(&self) {
        if self.times > 0 {
            let text = format!("(the line above came {} more times in {})", self.times, span(self.elapsed));
            let _ = put(self.last, self.level, &self.thread, &self.site, &text);
        }
    }
}

/// Include pending counts in a report even if no new event has arrived yet.
pub fn flush_repeats() {
    let mut last = LAST.hold();
    if let Some(r) = last.take() {
        r.summary();
    }
}

fn span(d: Duration) -> String {
    match d.as_secs() {
        s if s < 90 => format!("{s} s"),
        s => format!("{} min", s.div_ceil(60)),
    }
}

fn put(at: Stamp, level: Level, thread: &str, site: &str, text: &str) -> std::io::Result<()> {
    let dir = crate::core::vault::data_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("error.log");
    // At the limit the log moves down one: error.log.1 becomes error.log.2 (the one before that goes) and the log
    // becomes error.log.1, so a report sent days after the trouble still has its lines.
    if let Ok(meta) = std::fs::metadata(&path) {
        // Not a reason to stop logging: a file held open (read, scanned) makes a rename fail, and the line is still
        // written, the move tried again at the next one. Only a log that could never be moved for HELD_SIZE starts
        // over, so it can't grow without end either.
        if meta.len() > MAX_SIZE {
            let (older, oldest) = (dir.join("error.log.1"), dir.join("error.log.2"));
            if older.is_file() {
                let _ = std::fs::rename(&older, &oldest);
            }
            if std::fs::rename(&path, &older).is_err() && meta.len() > HELD_SIZE {
                let _ = std::fs::File::create(&path);
            }
        }
    }
    let c = at.local();
    let ms = at.unix_ms().rem_euclid(1000);
    let line = format!(
        "[{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{ms:03}] [{}] [run={} thread={thread} {site}] {text}\r\n\r\n",
        c.year, c.month, c.day, c.hour, c.minute, c.second, level.label(), *RUN
    );
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
    file.write_all(line.as_bytes())
}

// ── Each run ────────────────────────────────────────────────────────────────────────────────────────────────────

/// Left in the data folder while Bloxkeep runs and taken away when it closes: still there at the next start means the
/// run before ended without closing (a crash, End task, the PC turned off).
fn running_mark() -> std::path::PathBuf {
    crate::core::vault::data_dir().join("running.mark")
}

/// The first line of a run: which Bloxkeep on which Windows, so a report's lines can be told apart by run; and the
/// run before it, when it didn't close.
pub fn run_started(version: &str, windows_build: u32, language: &str, after_update: bool) {
    let mark = running_mark();
    let mut before_run = None;
    if let Ok(before) = std::fs::read_to_string(&mark)
        && !after_update
    {
        record(Level::Warn, &format!(
            "The last run ({}) ended without closing: a crash, End task in Task Manager, or the PC turned off or restarted.",
            before.lines().next().unwrap_or_default().trim()
        ), true);
        before_run = Some((before, std::fs::metadata(&mark).and_then(|m| m.modified()).ok()));
    }
    if let Some(d) = mark.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&mark, format!("Bloxkeep {version}, started {}\n{}\n", now_words(), super::last_run::mark_line()));
    note(&format!("Bloxkeep {version} started (Windows build {windows_build}, {language})."));
    // Which of those it was, from Windows' records (a line of its own, once they are read).
    if let Some((before, modified)) = before_run {
        super::last_run::explain(before, modified);
    }
    super::last_run::keep_beating(mark);
}

/// The run closed as it should: the mark goes, and a line said again is written out.
pub fn run_ended() {
    flush_repeats();
    let _ = std::fs::remove_file(running_mark());
}

fn now_words() -> String {
    let c = super::base::Stamp::now().local();
    format!("{:04}-{:02}-{:02} {:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute)
}

/// Windows' own crash (an access violation, a stack overflow, a fault inside a driver's code): a Rust panic is caught
/// by the panic hook, but these end the process at once and left nothing at all. Writes the code and the address
/// before Windows ends it.
#[cfg(windows)]
pub fn catch_crashes() {
    use windows_sys::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
    unsafe extern "system" fn on_crash(info: *const EXCEPTION_POINTERS) -> i32 {
        // SAFETY: Windows passes a valid record for the exception being handled.
        let (code, at) = unsafe {
            match info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) {
                Some(r) => (r.ExceptionCode as u32, r.ExceptionAddress as usize),
                None => (0, 0),
            }
        };
        let what = match code {
            0xC000_0005 => "an access violation",
            0xC000_00FD => "a stack overflow",
            0xC000_0409 => "a fail-fast (stack buffer overrun or abort)",
            0xC000_001D => "an illegal instruction",
            0xC000_0374 => "heap corruption",
            0xC000_0094 => "an integer divided by zero",
            _ => "a crash",
        };
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let base = module_base();
        // Bypass LAST: the faulting thread may already hold it.
        let _ = put(Stamp::utc_now(), Level::Crash, &thread, "native", &format!(
            "Bloxkeep crashed: {what} (0x{code:08X}) on thread \"{thread}\" at 0x{at:X} (Bloxkeep.exe +0x{:X}).",
            at.wrapping_sub(base)
        ));
        // A CPU limit outlives Bloxkeep and no later one can reach it: switched off now, while the jobs are in reach.
        super::cpu_cap::lift_all_at_crash();
        0 // EXCEPTION_CONTINUE_SEARCH: Windows ends the process as it would have, and Windows Error Reporting still sees it
    }
    // SAFETY: a plain call; the filter lives as long as the process.
    unsafe {
        SetUnhandledExceptionFilter(Some(on_crash));
    }
}

/// Where the code is now, as the calls that led here: each one's place in Bloxkeep.exe (" stack: +0x1A2B3C +0x…"),
/// the nearest first. A panic's own words name only the line that gave up (GPUI's, say), not Bloxkeep's call that led
/// to it: a start that crashed every time (2026-11-18) could not be traced from error.log. The numbers are read back
/// with the build's bloxkeep_ui.pdb (kept beside each test build).
#[cfg(windows)]
pub fn stack_here() -> String {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
    let mut frames = [std::ptr::null_mut::<core::ffi::c_void>(); 48];
    // SAFETY: fills at most 48 entries of this array; the first two frames (this function, the hook) are skipped.
    let n = unsafe { RtlCaptureStackBackTrace(2, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
    let base = module_base();
    let mut out = String::from(" stack:");
    for at in frames.iter().take(n).map(|f| *f as usize) {
        // (Only Bloxkeep's own code: Windows' frames between say nothing without Windows' symbols.)
        if at >= base && at - base < 0x2000_0000 {
            out.push_str(&format!(" +0x{:X}", at - base));
        }
    }
    out
}

#[cfg(not(windows))]
pub fn stack_here() -> String {
    String::new()
}

#[cfg(windows)]
fn module_base() -> usize {
    // SAFETY: a null name asks for this process's own exe, which stays loaded.
    unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()) as usize }
}

// ── The window stopping ─────────────────────────────────────────────────────────────────────────────────────────

static BEAT: Mutex<Option<Instant>> = Mutex::new(None);
/// The window's thread (the one that beats), so a stop can say where that thread is.
static WINDOW_THREAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Called by the window every half second (shell.rs): it is still answering.
pub fn window_beat() {
    #[cfg(windows)]
    // SAFETY: a plain call.
    WINDOW_THREAD.store(unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }, std::sync::atomic::Ordering::Relaxed);
    *BEAT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

/// Where the window's thread is while it doesn't answer: its calls, the nearest first, as places in Bloxkeep.exe
/// ("+0x1A2B3C", read back with the build's pdb) and in Windows' files ("win32u.dll+0x14E4"). Without it a stop said
/// only that it happened. The thread is held for a moment while its stack is copied (nothing else is done then: it
/// may hold a lock this one would need), and the copy is walked once it runs again.
#[cfg(all(windows, target_arch = "x86_64"))]
fn window_stack() -> String {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext, RtlLookupFunctionEntry, RtlVirtualUnwind, UNW_FLAG_NHANDLER};
    use windows_sys::Win32::System::LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW};
    use windows_sys::Win32::System::Memory::{MEMORY_BASIC_INFORMATION, VirtualQuery};
    use windows_sys::Win32::System::Threading::{OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME};
    const COPIED: usize = 1024 * 1024;
    let id = WINDOW_THREAD.load(std::sync::atomic::Ordering::Relaxed);
    if id == 0 {
        return String::new();
    }
    // Made before the thread is held: nothing may be asked of the heap while it is. (A little more than is copied, so
    // an unwind reading just past the copied part reads zeros.)
    let mut copy = vec![0u8; COPIED + 4096];
    // SAFETY: CONTEXT is plain data; all zero is a valid start.
    let mut ctx: Box<CONTEXT> = Box::new(unsafe { std::mem::zeroed() });
    ctx.ContextFlags = CONTEXT_FULL_AMD64;
    let (low, high);
    // SAFETY: the handle is closed below; the thread is resumed on every path that suspended it; the copy reads only
    // the committed part of its stack that VirtualQuery names, into a buffer of the size given.
    unsafe {
        let thread = OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, 0, id);
        if thread.is_null() {
            return String::new();
        }
        if SuspendThread(thread) == u32::MAX {
            CloseHandle(thread);
            return String::new();
        }
        let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        let got = GetThreadContext(thread, &mut *ctx) != 0
            && VirtualQuery(ctx.Rsp as *const _, &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) != 0;
        let top = info.BaseAddress as usize + info.RegionSize;
        let size = if got { top.saturating_sub(ctx.Rsp as usize).min(COPIED) } else { 0 };
        if size > 0 {
            std::ptr::copy_nonoverlapping(ctx.Rsp as *const u8, copy.as_mut_ptr(), size);
        }
        ResumeThread(thread);
        CloseHandle(thread);
        if size == 0 {
            return String::new();
        }
        low = ctx.Rsp;
        high = low + size as u64;
    }
    // Walked on the copy: a register pointing into the stack is moved to the same place in it.
    let shift = copy.as_ptr() as u64;
    let moved = |v: u64| if (low..high).contains(&v) { v - low + shift } else { v };
    let mut out = String::from(" stack:");
    let base = module_base();
    let mut name_of: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    for _ in 0..48 {
        let pc = ctx.Rip;
        if pc == 0 {
            break;
        }
        let at = pc as usize;
        if at >= base && at - base < 0x2000_0000 {
            out.push_str(&format!(" +0x{:X}", at - base));
        } else {
            let mut module = std::ptr::null_mut();
            // SAFETY: asks which loaded file holds the address; the count of its use isn't changed.
            let found = unsafe {
                GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, at as *const u16, &mut module) != 0
            };
            if found {
                let name = name_of.entry(module as usize).or_insert_with(|| {
                    let mut path = [0u16; 260];
                    // SAFETY: writes at most 260 characters.
                    let n = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
                    let path = String::from_utf16_lossy(&path[..n]);
                    // (The file's name alone: its folder may hold the Windows user's name.)
                    path.rsplit('\\').next().unwrap_or("?").to_string()
                });
                out.push_str(&format!(" {name}+0x{:X}", at - module as usize));
            } else {
                out.push_str(&format!(" 0x{at:X}"));
            }
        }
        for r in [&mut ctx.Rsp, &mut ctx.Rbp, &mut ctx.Rbx, &mut ctx.Rsi, &mut ctx.Rdi, &mut ctx.R12, &mut ctx.R13, &mut ctx.R14, &mut ctx.R15] {
            *r = moved(*r);
        }
        let in_copy = |v: u64| v >= shift && v + 8 <= shift + (high - low);
        if !in_copy(ctx.Rsp) {
            break;
        }
        let mut image = 0u64;
        // SAFETY: looks the address up in the loaded files' unwind tables (the held thread runs again by now).
        let entry = unsafe { RtlLookupFunctionEntry(pc, &mut image, std::ptr::null_mut()) };
        if entry.is_null() {
            // A leaf: its return address is on top of the stack.
            // SAFETY: Rsp is inside the copy (checked above).
            ctx.Rip = unsafe { std::ptr::read_unaligned(ctx.Rsp as *const u64) };
            ctx.Rsp += 8;
        } else {
            let (mut data, mut frame) = (std::ptr::null_mut(), 0u64);
            // SAFETY: unwinds one call on the copied stack, the context moved into it.
            unsafe { RtlVirtualUnwind(UNW_FLAG_NHANDLER, image, pc, entry, &mut *ctx, &mut data, &mut frame, std::ptr::null_mut()) };
        }
        if !in_copy(ctx.Rsp) && !(low..high).contains(&ctx.Rsp) {
            break;
        }
    }
    out
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn window_stack() -> String {
    String::new()
}

/// A thread of its own, for as long as the app runs, that notes when the window stops answering for 5 s or more, and for how long. A watch that
/// itself woke late (the PC slept, or was too busy to run it) says nothing: that pause wasn't Bloxkeep's.
pub fn watch_window() {
    let _ = crate::threads::own("window-watch", || {
        let mut stuck_since: Option<Instant> = None;
        let mut sampled_late = false;
        let mut woke = Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let late = woke.elapsed() > Duration::from_secs(3);
            woke = Instant::now();
            super::ui_hooks::check_pending();
            let Some(beat) = *BEAT.lock().unwrap_or_else(|e| e.into_inner()) else { continue };
            if late {
                stuck_since = None;
                continue;
            }
            let quiet = beat.elapsed();
            match stuck_since {
                None if quiet >= Duration::from_secs(5) => {
                    stuck_since = Some(beat);
                    sampled_late = false;
                    record(Level::Warn, &format!("The window stopped answering (5 s so far).{}", window_stack()), true);
                }
                // Still at it later: where it is then (the same place: one long wait; elsewhere: a long run of work).
                Some(_) if quiet >= Duration::from_secs(20) && !sampled_late => {
                    sampled_late = true;
                    record(Level::Warn, &format!("The window still isn't answering (20 s).{}", window_stack()), true);
                }
                Some(since) if quiet < Duration::from_secs(2) => {
                    note(&format!("The window answered again after {}.", span(since.elapsed().saturating_sub(quiet))));
                    stuck_since = None;
                }
                _ => {}
            }
        }
    });
}

// ── Console ─────────────────────────────────────────────────────────────────────────────────────────────────────

/// How many lines the Console keeps.
pub const CONSOLE_MOST: usize = 1500;
/// A line the same as one of the last few (same kind, source, account and words) is folded into it.
const FOLD_WITHIN: usize = 40;

pub use bk_base::reply::ConsoleLine as Line;

struct Console {
    lines: VecDeque<Line>,
    next: u64,
    /// Changes with every line: the page asks again only when it moved.
    version: u64,
}

static CONSOLE: Mutex<Console> = Mutex::new(Console { lines: VecDeque::new(), next: 1, version: 0 });

/// A line for the Console with its source and tone given (an account's activity: its group, "Games", "Disconnects").
pub fn console_line(kind: &str, source: Option<&str>, tone: &str, account: &str, text: &str) {
    let text = SECRETS.replace_all(text.trim(), "[secret]").into_owned();
    push_line(kind, source, tone, account, text, Stamp::utc_now().unix_secs());
}

fn push_line(kind: &str, source: Option<&str>, tone: &str, account: &str, text: String, at: i64) {
    if text.is_empty() {
        return;
    }
    let (source, words) = match source {
        Some(s) => (s.to_string(), text),
        None => split_source(&text),
    };
    let mut c = CONSOLE.lock().unwrap_or_else(|e| e.into_inner());
    c.version += 1;
    let len = c.lines.len();
    if let Some(i) = (len.saturating_sub(FOLD_WITHIN)..len)
        .rev()
        .find(|&i| c.lines[i].kind == kind && c.lines[i].account == account && c.lines[i].text == words && c.lines[i].source == source)
    {
        // Said again: counted on it, and it moves to the end (the newest), keeping its id.
        let mut line = c.lines.remove(i).expect("index in range");
        line.times += 1;
        line.last = at;
        c.lines.push_back(line);
        return;
    }
    let id = c.next;
    c.next += 1;
    c.lines.push_back(Line { id, at, last: at, kind: kind.into(), source, account: account.into(), tone: tone.into(), text: words, times: 1 });
    while c.lines.len() > CONSOLE_MOST {
        c.lines.pop_front();
    }
}

fn split_source(text: &str) -> (String, String) {
    if let Some((head, rest)) = text.split_once(": ")
        && !head.is_empty()
        && head.len() <= 24
        && head.split(' ').count() <= 3
        && head.chars().next().is_some_and(char::is_uppercase)
        && !head.contains(['(', '[', '"', '\''])
        && !rest.trim().is_empty()
    {
        return (head.to_string(), rest.trim().to_string());
    }
    ("Bloxkeep".into(), text.to_string())
}

/// The Console's lines when they changed since `version` (None: nothing new), with the version now.
pub fn console_lines(version: u64) -> Option<(u64, Vec<Line>)> {
    let c = CONSOLE.lock().unwrap_or_else(|e| e.into_inner());
    (c.version != version).then(|| (c.version, c.lines.iter().cloned().collect()))
}

/// Clear on the Console: the lines go (error.log stays as it is).
pub fn console_clear() {
    let mut c = CONSOLE.lock().unwrap_or_else(|e| e.into_inner());
    c.lines.clear();
    c.version += 1;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_folds_and_splits() {
        console_clear();
        console_line("note", None, "note", "", "Rejoin: account 3's window ended, not rejoined (closed).");
        console_line("note", None, "note", "", "Rejoin: account 3's window ended, not rejoined (closed).");
        console_line("disconnected", None, "warn", "Alt 2", "Lost connection (277)");
        console_line("note", None, "note", "", "Rejoin: account 3's window ended, not rejoined (closed).");
        console_line("error", None, "bad", "", "something odd: (os error 5)");
        let (_, lines) = console_lines(u64::MAX).unwrap();
        assert_eq!(lines.len(), 3);
        let rejoin = lines.iter().find(|l| l.source == "Rejoin").unwrap();
        assert_eq!(rejoin.times, 3);
        assert_eq!(rejoin.text, "account 3's window ended, not rejoined (closed).");
        // Said again moves it to the end; a lower-case head isn't a source.
        assert_eq!(lines[1].source, "Rejoin");
        assert_eq!(lines[2].source, "Bloxkeep");
        assert_eq!(lines[0].account, "Alt 2");
        console_clear();
    }

    // The checks below run in a child of the test (its data folder a temp one, set before anything reads it), one
    // test each, with no window: `cargo test --features core -- --ignored log::tests::real_`.

    /// Runs this test binary again for one ignored test, its data folder `dir`; the child's error.log after.
    fn child(test: &str, dir: &std::path::Path, extra: &[(&str, &str)]) -> (bool, String) {
        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        cmd.args(["--ignored", "--exact", "--nocapture", test]).env("BLOXKEEP_DATA", dir).env("BLOXKEEP_LOG_CHILD", "1");
        for (k, v) in extra {
            cmd.env(k, v);
        }
        let ok = cmd.output().map(|o| o.status.success()).unwrap_or(false);
        (ok, std::fs::read_to_string(dir.join("error.log")).unwrap_or_default())
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("bloxkeep-log-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn file_and_console_keep_distinct_callers_and_hide_secrets() {
        let dir = temp("context");
        let (ok, log) = child("core::log::tests::child_context", &dir, &[]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(ok, "{log}");
        assert!(!log.contains("PRIVATE"), "{log}");
        let lines: Vec<_> = log.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(lines.len(), 5, "{log}");
        let header = Regex::new(r"^\[\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\.\d{3}\] \[ERROR\] \[run=(\S+) thread=\S+ core/log.rs:(\d+)\]").unwrap();
        let first = header.captures(lines[0]).unwrap();
        let second = header.captures(lines[2]).unwrap();
        assert_eq!(first[1], second[1]);
        assert_ne!(first[2], second[2]);
        assert!(lines[1].contains("2 more times"));
        assert!(lines[3].contains("[WARN]"));
        assert!(lines[4].contains("[INFO]"));
    }

    #[test]
    #[ignore]
    fn child_context() {
        if std::env::var("BLOXKEEP_LOG_CHILD").is_err() {
            return;
        }
        let message = "Read: failed ?token=PRIVATE1&n=2 Authorization: Bearer PRIVATE2";
        for _ in 0..3 {
            write(&message);
        }
        write(&message);
        warn_file(r#"{"password":"PRIVATE 3","x-csrf-token":"PRIVATE4"}"#);
        note("Cookie: .ROBLOSECURITY=PRIVATE5; session=PRIVATE6");
        let (_, lines) = console_lines(u64::MAX).unwrap();
        // The Console shows the words only (the place in the code is in the file): the same words fold into one line.
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].times, 4);
        assert!(!lines[0].text.contains("core/log.rs:"));
        assert!(lines[0].text.contains("&n=2"));
        assert!(lines.iter().all(|l| !l.text.contains("PRIVATE")));
    }

    #[test]
    fn silent_failures_reach_the_log() {
        let dir = temp("failures");
        let (ok, log) = child("core::log::tests::child_failures", &dir, &[]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(ok, "{log}");
        for text in ["returned 503", "returned 429", "name lookup failed", "invalid JSON", "os error 5",
                     "required field 'userId' is missing", "expected Number, received String", "background task started at",
                     "executor unavailable", "queue unavailable"] {
            assert!(log.contains(text), "missing {text}: {log}");
        }
        for marker in [
            "state=disconnected place=1234 code=277 reason=DisconnectConnectionLost", "state=teleport", "state=leaving",
            "state=left place=", "state=left-before-join", "state=signedout", "state=challenge", "code=9876 reason=unknown",
            "game-ban=true", "pid=4101 memory allocation failed", "pid=4103 no matching log",
        ] {
            assert_eq!(log.matches(marker).count(), 1, "missing or repeated {marker}: {log}");
        }
        assert!(log.contains("state=roblox-play") && log.contains("state=ingame") && log.contains("source=history"));
        assert!(!log.contains("ad0123-beef"));
        assert_eq!(log.matches("returned 503").count(), 1, "{log}");
        // A refusal is said by the caller, which knows what it means.
        assert_eq!(log.matches("returned 403").count(), 0, "{log}");
        assert!(!log.contains("PRIVATE") && !log.contains("cancelled") && !log.contains("timeout") && !log.contains("optional"), "{log}");
    }

    #[test]
    #[ignore]
    fn child_failures() {
        if std::env::var("BLOXKEEP_LOG_CHILD").is_err() {
            return;
        }
        // The plain crate's lines (its Roblox calls) come here as in the app (ui_hooks::set).
        bk_base::hooks::set_log(from_base);
        // A directory where the log file should be: fail twice, recover, and see both transitions in memory.
        let path = crate::core::vault::data_dir().join("error.log");
        std::fs::create_dir(&path).unwrap();
        for _ in 0..2 {
            note_file("disk test");
        }
        std::fs::remove_dir(&path).unwrap();
        note_file("disk test");
        let (_, lines) = console_lines(0).unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].text.contains("could not write") && lines[1].text.contains("resumed"));
        crate::core::roblox_api::test_diagnostics();
        crate::core::roblox_log_watcher::test_diagnostics();
        use crate::core::rt;
        rt::spawn(async {});
        rt::post(|| {});
        rt::run(|| async {
            let (tx, rx) = futures::channel::oneshot::channel::<()>();
            rt::spawn(async move {
                let _sender = tx;
                panic!("simulated task failure");
            });
            assert!(rx.await.is_err());
        });
        background::<()>("refresh", Err(crate::core::base::Fail::other("PRIVATE (os error 5)")));
        background::<()>("cancelled", Err(crate::core::base::Fail::other("cancelled")));
    }

    #[test]
    #[ignore]
    fn child_starts() {
        if std::env::var("BLOXKEEP_LOG_CHILD").is_err() {
            return;
        }
        run_started("9.9.9", 26300, "en", false);
        if std::env::var("BLOXKEEP_LOG_CLOSE").is_ok() {
            run_ended();
        }
        // Long enough for the line on the run before (Windows' records read off the start's way), or to be ended.
        if let Some(secs) = std::env::var("BLOXKEEP_LOG_STAY").ok().and_then(|s| s.parse().ok()) {
            std::thread::sleep(Duration::from_secs(secs));
        }
    }

    /// A run ended from outside (as End task does): the start after it says so.
    #[test]
    #[ignore]
    fn real_end_is_explained() {
        let dir = temp("explained");
        let mut held = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "--nocapture", "core::log::tests::child_starts"])
            .env("BLOXKEEP_DATA", &dir)
            .env("BLOXKEEP_LOG_CHILD", "1")
            .env("BLOXKEEP_LOG_STAY", "120")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        while !std::fs::read_to_string(dir.join("running.mark")).is_ok_and(|m| m.contains(&format!("pid {}", held.id()))) {
            std::thread::sleep(Duration::from_millis(100));
        }
        // TerminateProcess, as Task Manager's End task.
        held.kill().unwrap();
        let _ = held.wait();
        let (_, log) = child("core::log::tests::child_starts", &dir, &[("BLOXKEEP_LOG_STAY", "8")]);
        assert!(log.contains("The last run's end: Windows kept running and has no crash or hang record of it: it was ended from outside"), "{log}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn real_unclean_exit() {
        let dir = temp("unclean");
        // A run that didn't close, then the next start says so; a run that closed leaves nothing to say.
        child("core::log::tests::child_starts", &dir, &[]);
        let (_, log) = child("core::log::tests::child_starts", &dir, &[("BLOXKEEP_LOG_CLOSE", "1")]);
        assert!(log.contains("ended without closing"), "{log}");
        assert!(!dir.join("running.mark").exists());
        let (_, log) = child("core::log::tests::child_starts", &dir, &[]);
        assert_eq!(log.matches("ended without closing").count(), 1, "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn child_crashes() {
        if std::env::var("BLOXKEEP_LOG_CHILD").is_err() {
            return;
        }
        use windows_sys::Win32::System::Diagnostics::Debug::{SEM_NOGPFAULTERRORBOX, SetErrorMode};
        // No "has stopped working" box on the screen.
        unsafe { SetErrorMode(SEM_NOGPFAULTERRORBOX) };
        catch_crashes();
        let bad = std::hint::black_box(8usize) as *mut u8;
        // SAFETY: none; the point is the access violation.
        unsafe { std::ptr::write_volatile(bad, 1) };
    }

    #[test]
    #[ignore]
    fn real_crash_is_written() {
        let dir = temp("crash");
        let (ok, log) = child("core::log::tests::child_crashes", &dir, &[]);
        assert!(!ok);
        assert!(log.contains("[CRASH]"), "{log}");
        assert!(log.contains("Bloxkeep crashed: an access violation (0xC0000005)"), "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn child_freezes() {
        if std::env::var("BLOXKEEP_LOG_CHILD").is_err() {
            return;
        }
        watch_window();
        window_beat();
        std::thread::sleep(Duration::from_secs(7));
        for _ in 0..6 {
            window_beat();
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    #[test]
    #[ignore]
    fn real_freeze_is_written() {
        let dir = temp("freeze");
        let (ok, log) = child("core::log::tests::child_freezes", &dir, &[]);
        assert!(ok);
        assert!(log.contains("The window stopped answering (5 s so far). stack:"), "{log}");
        // Where it was: asleep in Windows (ntdll's wait), called from Bloxkeep's own code.
        let line = log.lines().find(|l| l.contains("stopped answering")).unwrap_or_default();
        assert!(line.contains("ntdll.dll+0x") && line.contains(" +0x"), "{line}");
        assert!(log.contains("The window answered again after 7 s."), "{log}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
