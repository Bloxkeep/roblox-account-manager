//! Calls into another program's window that wait for that program's answer: a move or restack (SetWindowPos without
//! SWP_ASYNCWINDOWPOS), a new style (SetWindowLong sends WM_STYLECHANGING and WM_STYLECHANGED), a placement, a title.
//! Windows runs each on the window's own thread and holds the caller until it is done. A Roblox window answers late
//! while it closes, loads or is held to a few % of the CPU (Settings' CPU limit), and IsHungAppWindow says so only after
//! 5 s of silence: such a call made on the app's thread froze Bloxkeep with it (anti-AFK's nudge 2.8 s, the titles
//! 0.5 s every check, until it was ended in Task Manager).
//!
//! So they run here, on threads of their own. The caller waits a moment at most (`wait`) or not at all (`send`); a window
//! still busy with an earlier call is passed over until that call returns, and the thread it holds is the only one held.
use std::{
    sync::{
        Mutex, MutexGuard,
        mpsc::{self, Sender},
    },
    time::Duration,
};

use super::log;

/// How long the caller waits for a window's answer. A window that answers at all does in a few ms.
pub const WAIT: Duration = Duration::from_millis(250);
/// Threads at most: each one held by a window that doesn't answer, the rest free.
const MOST: usize = 8;

type Job = Box<dyn FnOnce() + Send + 'static>;

struct Desk {
    /// The threads free now (a sender to each).
    idle: Vec<Sender<Job>>,
    made: usize,
    /// Windows with a call not returned yet (one each: a second waits for the first).
    busy: Vec<isize>,
    /// Calls to make on a window right after the one it still has under way, in order (`after`).
    queued: Vec<(isize, Job)>,
    /// Windows already written to error.log as late (once each).
    noted: Vec<isize>,
}

static DESK: Mutex<Desk> = Mutex::new(Desk { idle: Vec::new(), made: 0, busy: Vec::new(), queued: Vec::new(), noted: Vec::new() });

fn desk() -> MutexGuard<'static, Desk> {
    DESK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the window has a call not returned yet (it hasn't answered the last one).
pub fn busy(h: isize) -> bool {
    desk().busy.contains(&h)
}

/// A free thread, made when none is and there is room for one more.
fn thread() -> Option<Sender<Job>> {
    let mut d = desk();
    if let Some(tx) = d.idle.pop() {
        return Some(tx);
    }
    if d.made >= MOST {
        return None;
    }
    d.made += 1;
    let n = d.made;
    drop(d);
    let (tx, rx) = mpsc::channel::<Job>();
    let back = tx.clone();
    let made = crate::threads::own(&format!("window-call-{n}"), move || {
        // A thread with its own input queue, as the app's thread has: AttachThreadInput (anti-AFK's focus) needs one.
        #[cfg(windows)]
        // SAFETY: a plain call on this thread.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::IsGUIThread(1);
        }
        while let Ok(job) = rx.recv() {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            desk().idle.push(back.clone());
        }
    });
    if made.is_err() {
        desk().made -= 1;
        return None;
    }
    Some(tx)
}

/// `job` on a thread of its own. A window still busy with an earlier call: left out (false), or with `queue`, made right
/// after that call on its thread (true).
fn start(h: isize, job: Job, queue: bool) -> bool {
    {
        let mut d = desk();
        if d.busy.contains(&h) {
            if queue {
                d.queued.push((h, job));
            }
            return queue;
        }
        d.busy.push(h);
    }
    // Nothing more runs for it: free again, and what was queued behind it dropped with it.
    let given_up = move || {
        let mut d = desk();
        d.busy.retain(|b| *b != h);
        d.queued.retain(|(q, _)| *q != h);
    };
    let Some(tx) = thread() else {
        given_up();
        return false;
    };
    let ok = tx
        .send(Box::new(move || {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            // What was asked after it, in order, on this same thread; the window free only once none is left (looked at
            // under the desk's lock, so nothing queued meanwhile is missed).
            loop {
                let next = {
                    let mut d = desk();
                    match d.queued.iter().position(|(q, _)| *q == h) {
                        Some(i) => Some(d.queued.remove(i).1),
                        None => {
                            d.busy.retain(|b| *b != h);
                            None
                        }
                    }
                };
                match next {
                    Some(next) => {
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(next));
                    }
                    None => break,
                }
            }
        }))
        .is_ok();
    if !ok {
        // (The thread is gone, and its job with it.)
        {
            let mut d = desk();
            d.made = d.made.saturating_sub(1);
        }
        given_up();
    }
    ok
}

/// Bloxkeep's own windows are called as before, on the caller's thread: their threads answer, and one of them may be
/// the caller's own (a call from another thread would then wait for the very thread that waits for it).
fn ours(h: isize) -> bool {
    if FOREIGN_IN_CHECKS.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    #[cfg(windows)]
    {
        let mut pid = 0u32;
        // SAFETY: plain queries; one out value on the stack.
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(h as _, &mut pid);
            pid == windows_sys::Win32::System::Threading::GetCurrentProcessId()
        }
    }
    #[cfg(not(windows))]
    true
}

/// The checks' windows are this process's own: taken as another program's.
static FOREIGN_IN_CHECKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// For the checks: their own windows' calls go through here as another program's do (a window that doesn't answer in
/// time, a call still under way).
pub(crate) fn treat_own_as_foreign(on: bool) {
    FOREIGN_IN_CHECKS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// `call` on the window `h` from a thread of its own; its answer if it came within WAIT. None: the window is still busy
/// with an earlier call, or didn't answer in time (the call goes on there, and is done when it answers).
pub fn wait<T: Send + 'static>(h: isize, what: &'static str, call: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    if h == 0 {
        return None;
    }
    if ours(h) {
        return Some(call());
    }
    let (tx, rx) = mpsc::channel();
    if !start(
        h,
        Box::new(move || {
            let _ = tx.send(call());
        }),
        false,
    ) {
        return None;
    }
    match rx.recv_timeout(WAIT) {
        Ok(answer) => Some(answer),
        Err(_) => {
            let first = {
                let mut d = desk();
                let first = !d.noted.contains(&h);
                if first {
                    d.noted.push(h);
                    if d.noted.len() > 64 {
                        d.noted.remove(0);
                    }
                }
                first
            };
            if first {
                log::note(&format!(
                    "Window {h:#x} didn't answer \"{what}\" within {} ms (busy, closing, or held to little CPU): Bloxkeep went on without waiting, and leaves it be until it answers.",
                    WAIT.as_millis()
                ));
            }
            None
        }
    }
}

/// `call` on the window `h` from a thread of its own, not waited for. False: the window is still busy with an earlier
/// call (this one is left out).
pub fn send(h: isize, call: impl FnOnce() + Send + 'static) -> bool {
    if h != 0 && ours(h) {
        call();
        return true;
    }
    h != 0 && start(h, Box::new(call), false)
}

/// `call` on the window `h`, not waited for: right after the call it still has under way (on that call's thread), else
/// at once on a thread of its own. For a way back that must land after what it undoes: always on top for an instant,
/// whose way back was left out while the lift hadn't answered, ended with the lift landing alone and the window kept
/// over every app.
pub fn after(h: isize, call: impl FnOnce() + Send + 'static) {
    if h == 0 {
        return;
    }
    if ours(h) {
        call();
        return;
    }
    start(h, Box::new(call), true);
}

#[cfg(all(test, windows))]
mod tests {
    use std::time::{Duration, Instant};

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
        TranslateMessage, WS_OVERLAPPEDWINDOW,
    };

    use super::*;

    /// A window whose thread stops answering for 2 s: the caller waits WAIT, not 2 s; a second call while the first
    /// is still there isn't made; once the window answers, it is free again.
    #[test]
    fn a_window_that_does_not_answer_holds_no_caller() {
        FOREIGN_IN_CHECKS.store(true, std::sync::atomic::Ordering::Relaxed);
        let (tx, rx) = mpsc::channel::<isize>();
        let owner = crate::threads::own("window-calls-check", move || {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // SAFETY: a plain window of a system class, destroyed on this same thread below.
            let h = unsafe {
                CreateWindowExW(0, class.as_ptr(), std::ptr::null(), WS_OVERLAPPEDWINDOW, 0, 0, 100, 100, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null())
            } as isize;
            let _ = tx.send(h);
            // Not answering: no messages looked at for 2 s.
            std::thread::sleep(Duration::from_secs(2));
            let until = Instant::now() + Duration::from_secs(2);
            // SAFETY: the usual message loop on the window's own thread.
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while Instant::now() < until {
                    while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                DestroyWindow(h as _);
            }
        })
        .unwrap();
        let h = rx.recv().unwrap();
        assert!(h != 0);
        let begun = Instant::now();
        let first = wait(h, "move", move || unsafe { SetWindowPos(h as _, std::ptr::null_mut(), 10, 10, 120, 120, SWP_NOZORDER | SWP_NOACTIVATE) != 0 });
        let took = begun.elapsed();
        assert!(first.is_none() && took < WAIT + Duration::from_millis(150), "{first:?} {took:?}");
        assert!(busy(h));
        let begun = Instant::now();
        let second = wait(h, "move", move || unsafe { SetWindowPos(h as _, std::ptr::null_mut(), 20, 20, 120, 120, SWP_NOZORDER | SWP_NOACTIVATE) != 0 });
        assert!(second.is_none() && begun.elapsed() < Duration::from_millis(50), "{:?}", begun.elapsed());
        // The window answers again: the call there returns, and the window is free.
        let free_by = Instant::now() + Duration::from_secs(3);
        while busy(h) && Instant::now() < free_by {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!busy(h));
        let third = wait(h, "move", move || unsafe { SetWindowPos(h as _, std::ptr::null_mut(), 30, 30, 120, 120, SWP_NOZORDER | SWP_NOACTIVATE) != 0 });
        assert_eq!(third, Some(true));
        owner.join().unwrap();
    }
}
