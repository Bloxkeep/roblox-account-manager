// How a Roblox client ended, for error.log: its exit code, its peak memory and when it ended, read from a handle held
// while it runs. Windows keeps a process's exit code only while someone holds a handle to it, so one asked for after
// the process is gone finds nothing. The handle asks for the least there is (PROCESS_QUERY_LIMITED_INFORMATION, as
// Task Manager's): no reading of its memory, no ending it.
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, BorrowedHandle};
use std::sync::{LazyLock, Mutex};

use windows_sys::Win32::{
    Foundation::{CloseHandle, DuplicateHandle, FILETIME},
    System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        SystemInformation::GetSystemTimeAsFileTime,
        Threading::{GetCurrentProcess, GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    },
};

use super::system_memory::MemoryStatus;

const STILL_ACTIVE: u32 = 259;
const MB: f64 = 1024. * 1024.;

/// pid to (handle, creation time). The handle as a number, so the map may sit in a static.
static HELD: LazyLock<Mutex<HashMap<i32, (usize, i64)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn held() -> std::sync::MutexGuard<'static, HashMap<i32, (usize, i64)>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// The clients Bloxkeep started itself and still waits for: held although no process list ever named them (one that ends
/// as it starts is gone before the first look), until `let_go` or `take`.
static STARTED: LazyLock<Mutex<HashSet<i32>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

fn started() -> std::sync::MutexGuard<'static, HashSet<i32>> {
    STARTED.lock().unwrap_or_else(|e| e.into_inner())
}

fn close(handle: usize) {
    // SAFETY: a handle opened by `watch`, closed once (it leaves the map first).
    unsafe {
        CloseHandle(handle as *mut c_void);
    }
}

fn filetime(f: &FILETIME) -> i64 {
    (((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64) as i64
}

fn times(handle: *mut c_void) -> Option<(i64, i64)> {
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exit, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: four out values on the stack.
    (unsafe { GetProcessTimes(handle, &mut created, &mut exit, &mut kernel, &mut user) } != 0).then(|| (filetime(&created), filetime(&exit)))
}

/// Holds a handle to this client from now on, once. `created`: its start (FILETIME) as the process list read it, so a
/// pid Windows gave to another process meanwhile is not held; 0 takes whatever runs under the pid.
pub fn watch(pid: i32, created: i64) {
    let mut map = held();
    if let Some(&(handle, was)) = map.get(&pid) {
        if was == created || created == 0 {
            return;
        }
        map.remove(&pid);
        close(handle);
    }
    // SAFETY: plain call; the handle is closed by `take` or `keep_only`.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32) };
    if handle.is_null() {
        return; // refused (its anti-tamper, or gone already): its end is told without a code
    }
    let started = times(handle).map(|t| t.0).unwrap_or(0);
    if created != 0 && started != created {
        close(handle as usize);
        return;
    }
    map.insert(pid, (handle as usize, started));
}

/// Holds a client Bloxkeep has just started, from the handle its start gave (so it is held even when it ended already):
/// a handle of its own with the least rights. Its creation time (FILETIME); None when Windows refused.
pub fn hold_started(pid: i32, process: BorrowedHandle<'_>) -> Option<i64> {
    let mut own = std::ptr::null_mut();
    // SAFETY: `process` is open for the whole call; the copy goes in the map and is closed by `take` or `keep_only`.
    let copied = unsafe {
        DuplicateHandle(GetCurrentProcess(), process.as_raw_handle(), GetCurrentProcess(), &mut own, PROCESS_QUERY_LIMITED_INFORMATION, 0, 0)
    } != 0;
    if !copied {
        return None;
    }
    let created = times(own).map_or(0, |t| t.0);
    if let Some((old, _)) = held().insert(pid, (own as usize, created)) {
        close(old);
    }
    started().insert(pid);
    Some(created)
}

/// When a held client ended (FILETIME); None while it runs, or when it isn't held.
pub fn ended_at(pid: i32) -> Option<i64> {
    let map = held();
    let h = map.get(&pid)?.0 as *mut c_void;
    let mut code = 0u32;
    // SAFETY: an out value on the stack; the handle stays in the map, which is locked meanwhile.
    let read = unsafe { GetExitCodeProcess(h, &mut code) } != 0;
    if !read || code == STILL_ACTIVE {
        return None;
    }
    times(h).map(|t| t.1).filter(|&e| e > 0)
}

/// A client Bloxkeep started is no longer waited for: held on only as any other is (`keep_only`).
pub fn let_go(pid: i32) {
    started().remove(&pid);
}

/// Lets go of every held client not in `pids` (ended and already taken, or never a client of ours), but for the ones
/// Bloxkeep started and still waits for.
pub fn keep_only(pids: &HashSet<i32>) {
    let waited = started().clone();
    let mut map = held();
    let gone: Vec<i32> = map.keys().filter(|p| !pids.contains(p) && !waited.contains(p)).copied().collect();
    for pid in gone {
        if let Some((handle, _)) = map.remove(&pid) {
            close(handle);
        }
    }
}

/// What the held handle says of a client that ended; None when none was held, or it still runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Exit {
    pub code: u32,
    /// The most it had in RAM, and the most memory it had promised to it (committed), MB.
    pub peak_ram_mb: Option<f64>,
    pub peak_commit_mb: Option<f64>,
    /// Seconds from its end to this read.
    pub ended_ago_secs: Option<f64>,
}

/// Its exit code and the rest, then the handle goes.
pub fn take(pid: i32) -> Option<Exit> {
    let_go(pid);
    let (handle, _) = held().remove(&pid)?;
    let h = handle as *mut c_void;
    let mut code = 0u32;
    // SAFETY: an out value on the stack; the handle is ours until `close`.
    let read = unsafe { GetExitCodeProcess(h, &mut code) } != 0;
    if !read || code == STILL_ACTIVE {
        close(handle);
        return None;
    }
    // SAFETY: the struct is plain data, its size given.
    let memory = unsafe {
        let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        m.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        (GetProcessMemoryInfo(h, &mut m, m.cb) != 0).then_some(m)
    };
    let ended_ago_secs = times(h).map(|t| t.1).filter(|&e| e > 0).map(|ended| {
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let mut now = zero;
        // SAFETY: an out value on the stack.
        unsafe { GetSystemTimeAsFileTime(&mut now) };
        ((filetime(&now) - ended) as f64 / 10_000_000.).max(0.)
    });
    close(handle);
    Some(Exit {
        code,
        peak_ram_mb: memory.map(|m| m.PeakWorkingSetSize as f64 / MB),
        peak_commit_mb: memory.map(|m| m.PeakPagefileUsage as f64 / MB),
        ended_ago_secs,
    })
}

/// What an exit code says, in Windows' own terms.
pub fn meaning(code: u32) -> String {
    let said = match code {
        0 => "Roblox quit by itself",
        1 => "ended from outside, as Task Manager and most programs end a process",
        0xFFFF_FFFF => "ended from outside by a program (code -1)",
        0xC000_0005 => "a crash: access violation",
        0xC000_0409 => "a crash Roblox raised itself: fail-fast on an error it caught",
        0xC000_00FD => "a crash: stack overflow",
        0xC000_001D => "a crash: illegal instruction",
        0xC000_0094 | 0xC000_0095 => "a crash: arithmetic error",
        0xC000_0017 | 0xC000_012D | 0xC000_009A => "out of memory: Windows could not give it more",
        0xC000_0142 => "Windows could not start it (desktop heap or shutdown)",
        0xC000_013A => "ended by Windows signing out or shutting down (Ctrl+C or close event)",
        0xE06D_7363 => "a crash: unhandled C++ exception",
        0x4001_0004 => "ended by a debugger or by Windows Error Reporting",
        0x8000_0003 => "a crash: breakpoint",
        c if c >= 0xC000_0000 => "a crash (Windows error status)",
        _ => "ended with a code of its own",
    };
    if code >= 0x8000_0000 { format!("exit code 0x{code:08X}, {said}") } else { format!("exit code {code}, {said}") }
}

/// The part of the "ended on its own" line on how it ended and what the PC had left then. `cpu`: the PC's CPU busy at
/// the last tick, percent.
pub fn describe(exit: Option<&Exit>, pc: &MemoryStatus, cpu: Option<f64>) -> String {
    let mut how = match exit {
        Some(e) => {
            let mut s = meaning(e.code);
            if let Some(ago) = e.ended_ago_secs {
                s.push_str(&format!(", {ago:.1} s before it was noticed"));
            }
            if let (Some(ram), Some(commit)) = (e.peak_ram_mb, e.peak_commit_mb) {
                s.push_str(&format!("; at most {ram:.0} MB in RAM and {commit:.0} MB committed"));
            }
            s
        }
        None => "exit code unknown (no handle on it)".to_string(),
    };
    if pc.total_mb > 0 {
        how.push_str(&format!(
            ". The PC then: {} of {} MB RAM free ({} % in use), {} MB left to promise",
            pc.available_mb,
            pc.total_mb,
            pc.load_percent,
            pc.commit_room_mb()
        ));
    }
    if let Some(cpu) = cpu {
        how.push_str(&format!(", CPU {cpu:.0} % busy"));
    }
    how
}
