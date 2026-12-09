// How a Roblox client ended (roblox_exit.rs): the exit code read from a handle held while it ran, on processes of the
// test's own (cmd.exe that exits with a code, one ended from outside), what each code says, and the line's wording.
use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

use super::Checks;
use crate::core::{
    roblox_exit::{self, Exit},
    system_memory::MemoryStatus,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn spawn(args: &[&str]) -> std::process::Child {
    Command::new("cmd.exe").args(args).creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("cmd.exe starts")
}

pub async fn run(c: &mut Checks, _dir: &str) {
    // An end of its own, code 7: read after the process is gone and its last other handle (the test's) closed.
    let mut child = spawn(&["/c", "exit 7"]);
    let pid = child.id() as i32;
    roblox_exit::watch(pid, 0);
    let _ = child.wait();
    drop(child);
    let exit = roblox_exit::take(pid);
    c.check("an ended process's own exit code is read from the held handle", exit.as_ref().map(|e| e.code) == Some(7), &exit);
    c.check(
        "with when it ended and the most memory it used",
        exit.as_ref().is_some_and(|e| e.ended_ago_secs.is_some_and(|s| s < 30.) && e.peak_ram_mb.is_some_and(|m| m > 0.) && e.peak_commit_mb.is_some()),
        &exit,
    );
    c.check("the handle goes once read", roblox_exit::take(pid).is_none(), "");

    // Ended from outside: TerminateProcess with 1, as Task Manager does (std's kill).
    let mut long = spawn(&["/c", "ping -n 30 127.0.0.1"]);
    let pid = long.id() as i32;
    roblox_exit::watch(pid, 0);
    c.check("one still running gives no code (and keeps its handle)", roblox_exit::take(pid).is_none(), "");
    roblox_exit::watch(pid, 0);
    let _ = long.kill();
    let _ = long.wait();
    drop(long);
    let exit = roblox_exit::take(pid);
    c.check("one ended from outside reads code 1", exit.as_ref().map(|e| e.code) == Some(1), &exit);

    // Let go of: a pid no longer among the clients.
    let mut other = spawn(&["/c", "exit 3"]);
    let pid = other.id() as i32;
    roblox_exit::watch(pid, 0);
    roblox_exit::keep_only(&HashSet::new());
    let _ = other.wait();
    drop(other);
    c.check("a client no longer listed is let go of, its code not kept", roblox_exit::take(pid).is_none(), "");

    // A pid whose start differs from the process list's is someone else's: not held.
    let mut reused = spawn(&["/c", "exit 4"]);
    let pid = reused.id() as i32;
    roblox_exit::watch(pid, 1);
    let _ = reused.wait();
    drop(reused);
    c.check("a pid now another process's is not held", roblox_exit::take(pid).is_none(), "");

    // What each code says.
    let says = |code: u32, part: &str| roblox_exit::meaning(code).contains(part);
    c.check("0 is Roblox quitting by itself", says(0, "exit code 0, Roblox quit by itself"), roblox_exit::meaning(0));
    c.check("1 is an end from outside", says(1, "ended from outside"), roblox_exit::meaning(1));
    c.check("0xC0000005 is a crash, in hex", says(0xC000_0005, "exit code 0xC0000005, a crash: access violation"), roblox_exit::meaning(0xC000_0005));
    c.check("0xC0000409 is a crash Roblox raised", says(0xC000_0409, "fail-fast"), roblox_exit::meaning(0xC000_0409));
    c.check("no memory is named", says(0xC000_012D, "out of memory") && says(0xC000_0017, "out of memory"), roblox_exit::meaning(0xC000_012D));
    c.check("an unknown error status is still a crash", says(0xC0AB_0001, "a crash (Windows error status)"), roblox_exit::meaning(0xC0AB_0001));
    c.check("an unknown small code is its own", says(42, "exit code 42, ended with a code of its own"), roblox_exit::meaning(42));

    // The line's part.
    let pc = MemoryStatus { total_mb: 16255, available_mb: 1300, load_percent: 92, commit_limit_mb: 20000, commit_available_mb: 800, page_file_room_mb: 0 };
    let e = Exit { code: 0xC000_0005, peak_ram_mb: Some(3120.4), peak_commit_mb: Some(3478.0), ended_ago_secs: Some(1.24) };
    let line = roblox_exit::describe(Some(&e), &pc, Some(98.2));
    c.check(
        "the line says the code, when, its peak and what the PC had left",
        line == "exit code 0xC0000005, a crash: access violation, 1.2 s before it was noticed; at most 3120 MB in RAM and 3478 MB committed. The PC then: 1300 of 16255 MB RAM free (92 % in use), 800 MB left to promise, CPU 98 % busy",
        &line,
    );
    let none = roblox_exit::describe(None, &MemoryStatus::default(), None);
    c.check("no handle: said so, nothing made up", none == "exit code unknown (no handle on it)", &none);
}
