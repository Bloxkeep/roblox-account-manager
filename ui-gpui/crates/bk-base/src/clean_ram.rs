//! Clean RAM, after Mem Reduct (henrypp/memreduct, `_app_memoryclean`): one Windows call for the whole PC per area,
//! so every program's working set is pushed out together with Windows' caches. It needs an administrator: a press
//! starts Bloxkeep.exe again as one (`ARG` and the areas, Windows asks first), that copy does the calls and leaves, and
//! this one tells how much RAM in use went down meanwhile.
//!
//! The areas are Mem Reduct's, in its order and with its defaults (`DEFAULT_AREAS`): every working set, the system file
//! cache, the modified page list, the whole standby list, the low-priority standby list, the volumes' write caches, the
//! registry's cache and identical pages combined. The modified list and the whole standby list are off unless picked,
//! as in Mem Reduct: they can freeze a PC for a moment.
//!
//! Windows asks once, at the first clean or when auto clean (above a RAM level, or every so many minutes; Mem Reduct
//! does both, being an administrator all along) is first turned on: an administrator copy (`SETUP_ARG`) copies
//! Bloxkeep.exe to Program Files and adds a Task Scheduler task that runs that copy with the highest rights. A copy
//! where only an administrator can change it: the task then can't be used to run something else as one (Bloxkeep.exe
//! itself sits in the person's own AppData). From then on Bloxkeep starts the task (a person may start their own task)
//! and Windows asks no more, for the button and for auto clean; the task has no trigger of its own, so it stays when
//! auto clean is turned off. The task can't be given arguments, so what it is to do is left in a file (`mark("ask")`:
//! the areas, or "remove"), and the copy only reads it; it says it is done through a named event, never writing a
//! file. Uninstalling Bloxkeep tells the task to remove itself and its copy (`remove_for_uninstall`): it runs as an
//! administrator, so Windows asks nothing then either.
use std::{
    ffi::c_void,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError, HANDLE, INVALID_HANDLE_VALUE, LUID, WAIT_OBJECT_0},
    Security::{
        AdjustTokenPrivileges, DuplicateTokenEx, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SecurityImpersonation, TOKEN_ADJUST_PRIVILEGES, TOKEN_ALL_ACCESS, TOKEN_ASSIGN_PRIMARY,
        TOKEN_DUPLICATE, TOKEN_PRIVILEGES, TOKEN_QUERY, TokenPrimary,
    },
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, FlushFileBuffers, GetDriveTypeW, GetLogicalDrives, OPEN_EXISTING},
    System::{
        LibraryLoader::{GetModuleHandleW, GetProcAddress},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::{
            CreateEventW, CreateProcessAsUserW, DeleteProcThreadAttributeList, EVENT_MODIFY_STATE, EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess, GetExitCodeProcess,
            InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST, OpenEventW, OpenProcess, OpenProcessToken, PROC_THREAD_ATTRIBUTE_PARENT_PROCESS, PROCESS_CREATE_PROCESS,
            PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, STARTUPINFOEXW, SetEvent, UpdateProcThreadAttribute, WaitForSingleObject,
        },
    },
    UI::{
        Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::SW_HIDE,
    },
};

/// The argument that makes Bloxkeep.exe the cleaning copy (the areas after it; none: read from `mark("ask")`).
pub const ARG: &str = "--clean-ram";
/// The argument that makes it the copy adding auto clean's task.
pub const SETUP_ARG: &str = "--clean-ram-setup";
/// Mem Reduct's page, linked beside the button.
pub const MEM_REDUCT: &str = "https://github.com/henrypp/memreduct";

/// The areas, one bit each (Settings keeps the picked ones as `cleanAreas`).
pub const WORKING_SETS: u32 = 1;
pub const FILE_CACHE: u32 = 1 << 1;
pub const MODIFIED_LIST: u32 = 1 << 2;
pub const STANDBY_ALL: u32 = 1 << 3;
pub const STANDBY_LOW: u32 = 1 << 4;
pub const VOLUMES: u32 = 1 << 5;
pub const REGISTRY: u32 = 1 << 6;
pub const COMBINE: u32 = 1 << 7;
pub const ALL_AREAS: u32 = 0xFF;
/// Mem Reduct's defaults: all but the modified list and the whole standby list.
pub const DEFAULT_AREAS: u32 = ALL_AREAS & !MODIFIED_LIST & !STANDBY_ALL;

/// Auto clean's recommended level on this PC (`total_mb` of RAM, `each_mb` what one of this person's Roblox windows
/// takes, capacity.rs): the highest choice at which RAM still has room for two more of them, a window starting or one
/// loading its next place. Under it a clean frees nothing that lasts: the windows read back what was taken within
/// minutes (cleaned every 5 minutes at under 40 % in use, 1 to 4 GB "freed" each time and back by the next).
pub fn best_at(total_mb: f64, each_mb: f64) -> i64 {
    let level = 100. * (1. - 2. * each_mb / total_mb.max(1.));
    [95, 90, 85, 80].into_iter().find(|n| *n as f64 <= level).unwrap_or(80)
}

/// The task's name in Task Scheduler (its root folder, so nothing is left behind once it is deleted).
const TASK: &str = "Bloxkeep Clean RAM";
/// The event the copy sets when it is done (the person's own session: the task runs in it).
const DONE_EVENT: &str = "Local\\Bloxkeep.CleanRam.Done";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
const DRIVE_FIXED: u32 = 3;

const SYSTEM_MEMORY_LIST_INFORMATION: i32 = 80;
const SYSTEM_FILE_CACHE_INFORMATION_EX: i32 = 81;
const SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION: i32 = 130;
const SYSTEM_REGISTRY_RECONCILIATION_INFORMATION: i32 = 155;
const MEMORY_EMPTY_WORKING_SETS: i32 = 2;
const MEMORY_FLUSH_MODIFIED_LIST: i32 = 3;
const MEMORY_PURGE_STANDBY_LIST: i32 = 4;
const MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST: i32 = 5;

/// The copy's exit code, past the areas' own bits (each set when that area failed).
const NO_PRIVILEGES: u32 = 1 << 8;
const NO_NT_CALL: u32 = 1 << 9;
const NOT_REMOVED: u32 = 1 << 10;

#[repr(C)]
pub struct FileCacheInfo {
    pub current_size: usize,
    pub peak_size: usize,
    page_fault_count: u32,
    minimum_working_set: usize,
    maximum_working_set: usize,
    current_size_including_transition_in_pages: usize,
    peak_size_including_transition_in_pages: usize,
    transition_re_purpose_count: u32,
    flags: u32,
}

#[repr(C)]
struct CombineInfoEx {
    handle: HANDLE,
    pages_combined: usize,
    flags: u32,
}

type NtSetSystemInformation = unsafe extern "system" fn(i32, *mut c_void, u32) -> i32;

// ───────────────────────── the administrator copies ─────────────────────────

/// The cleaning copy (started with `ARG`, as an administrator, by the button or by the task): cleans the areas asked
/// for, or removes the task, tells a waiting Bloxkeep it is done and answers what failed (its exit code).
pub fn run_as_admin() -> i32 {
    let order = match std::env::args().nth(2) {
        Some(order) => order,
        None => {
            // Started by the task: its parent is Task Scheduler's service, so Task Manager showed it on its own, apart
            // from Bloxkeep. It runs again under the Bloxkeep that asked (the same rights, the order as an argument)
            // and leaves; done here only when that can't be.
            let order = std::fs::read_to_string(mark("ask")).unwrap_or_default();
            if again_under_bloxkeep(order.trim()) {
                return 0;
            }
            order
        }
    };
    let order = order.trim();
    let code = if order == "remove" { remove_task() } else { clean_areas(order.parse::<u32>().map_or(DEFAULT_AREAS, |a| a & ALL_AREAS)) };
    let name = wide(DONE_EVENT);
    unsafe {
        let done = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if !done.is_null() {
            SetEvent(done);
            CloseHandle(done);
        }
    }
    code as i32
}

/// This copy started again, with `order`, as a child of the Bloxkeep whose pid is in `mark("by")` (checked to be a
/// Bloxkeep.exe): with this copy's own rights (its token, duplicated), only its parent changed, as Windows' own
/// "run as administrator" does it. Whether it started.
fn again_under_bloxkeep(order: &str) -> bool {
    let Some(pid) = std::fs::read_to_string(mark("by")).ok().and_then(|s| s.trim().parse::<u32>().ok()) else { return false };
    let Ok(exe) = std::env::current_exe() else { return false };
    if order.is_empty() || !order.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return false;
    }
    unsafe {
        let parent = OpenProcess(PROCESS_CREATE_PROCESS | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if parent.is_null() {
            return false;
        }
        let started = is_bloxkeep(parent) && start_under(parent, &exe, order);
        CloseHandle(parent);
        started
    }
}

/// Whether process `p` runs a Bloxkeep.exe.
unsafe fn is_bloxkeep(p: HANDLE) -> bool {
    let mut buf = [0u16; 1024];
    let mut n = buf.len() as u32;
    if unsafe { QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut n) } == 0 {
        return false;
    }
    String::from_utf16_lossy(&buf[..n as usize]).rsplit('\\').next().is_some_and(|f| f.eq_ignore_ascii_case("Bloxkeep.exe"))
}

/// `exe` started with `ARG order`, a child of `parent`, with this process's own token.
unsafe fn start_under(parent: HANDLE, exe: &std::path::Path, order: &str) -> bool {
    unsafe {
        let mut own: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY, &mut own) == 0 {
            return false;
        }
        let mut token: HANDLE = std::ptr::null_mut();
        let made = DuplicateTokenEx(own, TOKEN_ALL_ACCESS, std::ptr::null(), SecurityImpersonation, TokenPrimary, &mut token) != 0;
        CloseHandle(own);
        if !made {
            return false;
        }
        let mut size = 0usize;
        InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut size);
        // (usize-aligned room for the list.)
        let mut room = vec![0usize; size.div_ceil(size_of::<usize>()).max(1)];
        let list: LPPROC_THREAD_ATTRIBUTE_LIST = room.as_mut_ptr().cast();
        let mut started = false;
        if InitializeProcThreadAttributeList(list, 1, 0, &mut size) != 0 {
            let parent_slot = parent;
            if UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_PARENT_PROCESS as usize, (&raw const parent_slot).cast(), size_of::<HANDLE>(), std::ptr::null_mut(), std::ptr::null()) != 0 {
                let mut si: STARTUPINFOEXW = std::mem::zeroed();
                si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
                si.lpAttributeList = list;
                let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
                let app: Vec<u16> = {
                    use std::os::windows::ffi::OsStrExt;
                    exe.as_os_str().encode_wide().chain([0]).collect()
                };
                let mut line = wide(&format!("\"{}\" {ARG} {order}", exe.display()));
                started = CreateProcessAsUserW(
                    token,
                    app.as_ptr(),
                    line.as_mut_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    EXTENDED_STARTUPINFO_PRESENT | CREATE_NO_WINDOW,
                    std::ptr::null(),
                    std::ptr::null(),
                    &si.StartupInfo,
                    &mut pi,
                ) != 0;
                if started {
                    CloseHandle(pi.hThread);
                    CloseHandle(pi.hProcess);
                }
            }
            DeleteProcThreadAttributeList(list);
        }
        CloseHandle(token);
        started
    }
}

fn clean_areas(areas: u32) -> u32 {
    let mut failed = 0;
    if !privilege("SeProfileSingleProcessPrivilege") || !privilege("SeIncreaseQuotaPrivilege") {
        failed |= NO_PRIVILEGES;
    }
    let Some(set) = nt_set() else { return failed | NO_NT_CALL };
    // (The sizes checked against Windows 2026-11-24: one short gives 0xc0000004, a wrong size.)
    let call = |class: i32, data: *mut c_void, size: usize| unsafe { set(class, data, size as u32) } >= 0;
    let list = |command: i32| {
        let mut command = command;
        call(SYSTEM_MEMORY_LIST_INFORMATION, (&raw mut command).cast(), 4)
    };
    let mut step = |area: u32, done: &mut dyn FnMut() -> bool| {
        if areas & area != 0 && !done() {
            failed |= area;
        }
    };
    step(WORKING_SETS, &mut || list(MEMORY_EMPTY_WORKING_SETS));
    step(FILE_CACHE, &mut || {
        let mut cache: FileCacheInfo = unsafe { std::mem::zeroed() };
        cache.minimum_working_set = usize::MAX;
        cache.maximum_working_set = usize::MAX;
        call(SYSTEM_FILE_CACHE_INFORMATION_EX, (&raw mut cache).cast(), size_of::<FileCacheInfo>())
    });
    step(MODIFIED_LIST, &mut || list(MEMORY_FLUSH_MODIFIED_LIST));
    step(STANDBY_ALL, &mut || list(MEMORY_PURGE_STANDBY_LIST));
    step(STANDBY_LOW, &mut || list(MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST));
    step(VOLUMES, &mut flush_volumes);
    step(REGISTRY, &mut || call(SYSTEM_REGISTRY_RECONCILIATION_INFORMATION, std::ptr::null_mut(), 0));
    step(COMBINE, &mut || {
        let mut combine: CombineInfoEx = unsafe { std::mem::zeroed() };
        call(SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION, (&raw mut combine).cast(), size_of::<CombineInfoEx>())
    });
    failed
}

/// Every fixed drive's write cache written to the disk (Mem Reduct's "modified file cache"): pages waiting to be
/// written can then be let go. True when every drive took it.
fn flush_volumes() -> bool {
    let drives = unsafe { GetLogicalDrives() };
    let mut all = true;
    for i in 0..26u32 {
        if drives & (1 << i) == 0 {
            continue;
        }
        let letter = char::from(b'A' + i as u8);
        if unsafe { GetDriveTypeW(wide(&format!("{letter}:\\")).as_ptr()) } != DRIVE_FIXED {
            continue;
        }
        let path = wide(&format!("\\\\.\\{letter}:"));
        unsafe {
            let h = CreateFileW(path.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
            if h == INVALID_HANDLE_VALUE {
                all = false;
                continue;
            }
            all &= FlushFileBuffers(h) != 0;
            CloseHandle(h);
        }
    }
    all
}

/// The copy adding the task (started with `SETUP_ARG`, as an administrator): Bloxkeep.exe copied to Program Files, the
/// task made to run that copy. 0 when both are done.
pub fn set_up_task() -> i32 {
    let Ok(exe) = std::env::current_exe() else { return 1 };
    let dir = program_dir();
    let copy = dir.join("BloxkeepCleanRam.exe");
    if std::fs::create_dir_all(&dir).is_err() || std::fs::copy(&exe, &copy).is_err() {
        return 2;
    }
    let command = copy.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    // No trigger: only Bloxkeep starts it. Two minutes at most; a start while one runs is let go.
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Bloxkeep's Clean RAM. Started by Bloxkeep, so Windows asks for administrator rights only once. It runs only when Bloxkeep starts it.</Description></RegistrationInfo>
  <Principals><Principal id="Author"><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT2M</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{command}</Command><Arguments>{ARG}</Arguments></Exec></Actions>
</Task>
"#
    );
    // schtasks reads the file as UTF-16 (its byte order mark first). Written where only an administrator writes.
    let bytes: Vec<u8> = [0xFEFFu16].into_iter().chain(xml.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    let file = dir.join("task.xml");
    if std::fs::write(&file, bytes).is_err() {
        return 3;
    }
    let added = schtasks(&["/create", "/tn", TASK, "/xml", &file.to_string_lossy(), "/f"]);
    let _ = std::fs::remove_file(&file);
    if added { 0 } else { 4 }
}

/// The copy asked to remove the task: the task deleted, and its folder once this copy has left (it runs from it).
fn remove_task() -> u32 {
    let gone = schtasks(&["/delete", "/tn", TASK, "/f"]);
    let dir = program_dir();
    let from_there = std::env::current_exe().is_ok_and(|e| e.starts_with(&dir));
    if from_there {
        let _ = Command::new(system32("cmd.exe"))
            .raw_arg(format!("/c ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{}\"", dir.display()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    } else {
        let _ = std::fs::remove_dir_all(&dir);
    }
    if gone { 0 } else { NOT_REMOVED }
}

/// Where the task's copy lives: Program Files, which only an administrator can change.
fn program_dir() -> PathBuf {
    std::env::var_os("ProgramFiles").map_or_else(|| PathBuf::from(r"C:\Program Files"), PathBuf::from).join("Bloxkeep Clean RAM")
}

fn system32(exe: &str) -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join("System32").join(exe)
}

/// Windows' schtasks.exe, hidden; whether it went through.
fn schtasks(args: &[&str]) -> bool {
    Command::new(system32("schtasks.exe"))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success())
}

fn nt_set() -> Option<NtSetSystemInformation> {
    let ntdll = wide("ntdll.dll");
    unsafe {
        let module = GetModuleHandleW(ntdll.as_ptr());
        if module.is_null() {
            return None;
        }
        let f = GetProcAddress(module, c"NtSetSystemInformation".as_ptr().cast())?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, NtSetSystemInformation>(f))
    }
}

fn privilege(name: &str) -> bool {
    let wide = wide(name);
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut luid = LUID { LowPart: 0, HighPart: 0 };
        let mut ok = LookupPrivilegeValueW(std::ptr::null(), wide.as_ptr(), &mut luid) != 0;
        if ok {
            let tp = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }] };
            ok = AdjustTokenPrivileges(token, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut()) != 0 && GetLastError() == 0;
        }
        CloseHandle(token);
        ok
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

// ───────────────────────── Bloxkeep's side ─────────────────────────

/// A file both copies see: the same person's temp folder, administrator or not. Only Bloxkeep writes it.
fn mark(what: &str) -> PathBuf {
    std::env::temp_dir().join(format!("bloxkeep-clean-ram.{what}"))
}

/// The PC's RAM in use, in bytes.
fn in_use() -> u64 {
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return 0;
    }
    m.ullTotalPhys.saturating_sub(m.ullAvailPhys)
}

/// How a clean went.
pub enum Cleaned {
    /// RAM in use went down this many bytes (0 when it didn't).
    Freed(u64),
    /// The person said no to Windows' question.
    Refused,
    /// It couldn't be done (why, for the log).
    Failed(String),
    /// Auto clean's task isn't there (deleted in Task Scheduler, or never added).
    Gone,
}

/// What only a copy that runs its clean under Bloxkeep holds (`again_under_bloxkeep`): a copy without it is older.
#[used]
static COPY_MARK: [u8; 31] = *b"bloxkeep-clean-ram-copy/under-1";

/// Whether the task's copy in Program Files is one made before `COPY_MARK` (read off the UI thread).
fn copy_is_old() -> bool {
    std::fs::read(program_dir().join("BloxkeepCleanRam.exe")).is_ok_and(|b| !b.windows(COPY_MARK.len()).any(|w| w == COPY_MARK))
}

/// Whether auto clean's task is there.
pub fn task_there() -> bool {
    schtasks(&["/query", "/tn", TASK])
}

/// Starts the task with an order (the areas, or "remove") and waits for its copy up to `wait` (run off the UI
/// thread): whether it said it was done in time. `under_me`: the copy does it as a child of this Bloxkeep (a clean, in
/// Task Manager with Bloxkeep's own); else it does it itself (this run may be gone before it starts: uninstalling).
fn run_task(order: &str, wait: std::time::Duration, under_me: bool) -> Result<(), Cleaned> {
    if !task_there() {
        return Err(Cleaned::Gone);
    }
    if std::fs::write(mark("ask"), order).is_err() {
        return Err(Cleaned::Failed("the order couldn't be written".into()));
    }
    if under_me {
        let _ = std::fs::write(mark("by"), std::process::id().to_string());
    } else {
        let _ = std::fs::remove_file(mark("by"));
    }
    let name = wide(DONE_EVENT);
    let done = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    if done.is_null() {
        return Err(Cleaned::Failed("no event".into()));
    }
    let started = schtasks(&["/run", "/tn", TASK]);
    let answered = started && unsafe { WaitForSingleObject(done, wait.as_millis().min(u32::MAX as u128) as u32) } == WAIT_OBJECT_0;
    unsafe { CloseHandle(done) };
    // (Not answered yet but started: the order stays for the copy to read.)
    if answered || !started {
        let _ = std::fs::remove_file(mark("ask"));
    }
    if answered { Ok(()) } else { Err(Cleaned::Failed("the task gave no answer".into())) }
}

/// Uninstalling: the task told to remove itself and its copy in Program Files, waited for up to `wait` (it goes on by
/// itself after). None: there was no task; else whether it is gone.
pub fn remove_for_uninstall(wait: std::time::Duration) -> Option<Result<(), String>> {
    match run_task("remove", wait, false) {
        Err(Cleaned::Gone) => None,
        Ok(()) if !task_there() => Some(Ok(())),
        Ok(()) => Some(Err("the task is still there".into())),
        Err(Cleaned::Failed(why)) => Some(Err(why)),
        Err(_) => Some(Err("no answer".into())),
    }
}

/// A clean through the task (no question): `Gone` when auto clean is off.
fn clean_by_task(areas: u32) -> Cleaned {
    let before = in_use();
    match run_task(&areas.to_string(), std::time::Duration::from_secs(60), true) {
        Ok(()) => Cleaned::Freed(before.saturating_sub(in_use())),
        Err(e) => e,
    }
}

/// The button's clean (run off the UI thread): through the task, added first when it isn't there yet (Windows' one
/// question); a copy started as an administrator only when the task can't be added.
pub fn clean(areas: u32) -> Cleaned {
    if task_there() {
        if copy_is_old() {
            // (Refused or failed: the old copy still cleans.)
            let _ = elevated(SETUP_ARG);
        }
    } else {
        match elevated(SETUP_ARG) {
            Ok(0) => {}
            Err(Cleaned::Refused) => return Cleaned::Refused,
            // Said yes, but no task: this clean is done by a copy of its own (a second question), as before the task.
            Ok(code) => eprintln!("Clean RAM: the task wasn't added (setup answered {code})"),
            Err(Cleaned::Failed(why)) => eprintln!("Clean RAM: the task wasn't added ({why})"),
            Err(_) => {}
        }
    }
    match clean_by_task(areas) {
        Cleaned::Gone => {}
        got => return got,
    }
    let before = in_use();
    match elevated(&format!("{ARG} {areas}")) {
        Ok(code) => {
            if code != 0 {
                eprintln!("Clean RAM: some areas failed ({code:#x})");
            }
            if code & NO_NT_CALL != 0 {
                return Cleaned::Failed(format!("{code:#x}"));
            }
            Cleaned::Freed(before.saturating_sub(in_use()))
        }
        Err(e) => e,
    }
}

/// Bloxkeep.exe again as an administrator with `params`, waited for: its exit code, or why not.
pub fn elevated(params: &str) -> Result<u32, Cleaned> {
    let Ok(exe) = std::env::current_exe() else { return Err(Cleaned::Failed("no exe path".into())) };
    let file: Vec<u16> = {
        use std::os::windows::ffi::OsStrExt;
        exe.as_os_str().encode_wide().chain([0]).collect()
    };
    let verb = wide("runas");
    let params = wide(params);
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = params.as_ptr();
    info.nShow = SW_HIDE;
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            let e = GetLastError();
            return Err(if e == ERROR_CANCELLED { Cleaned::Refused } else { Cleaned::Failed(format!("start: {e}")) });
        }
        if info.hProcess.is_null() {
            return Err(Cleaned::Failed("no process".into()));
        }
        WaitForSingleObject(info.hProcess, 60_000);
        let mut code = 0u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Ok(code)
    }
}

/// A clean is under way.
pub static RUNNING: AtomicBool = AtomicBool::new(false);

/// Whether a clean is under way (its buttons wait).
pub fn running() -> bool {
    RUNNING.load(Relaxed)
}

/// The areas picked in Settings (the app's state), Mem Reduct's defaults before any pick.
pub fn areas(state: &serde_json::Value) -> u32 {
    state.pointer("/settings/cleanAreas").and_then(serde_json::Value::as_u64).map_or(DEFAULT_AREAS, |a| a as u32 & ALL_AREAS)
}

/// Auto clean's run (the core's memory watch, off the UI thread): through the task only, never a question.
pub fn auto_clean(areas: u32) -> Cleaned {
    if RUNNING.swap(true, Relaxed) {
        return Cleaned::Failed("a clean is under way".into());
    }
    let got = clean_by_task(areas);
    RUNNING.store(false, Relaxed);
    got
}

