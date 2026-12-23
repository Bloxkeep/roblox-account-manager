//! Bloxkeep: short waits that end when they should.
//!
//! The thread pool's timers end on Windows' 15.6 ms tick, whatever finer tick `timeBeginPeriod` asked for (measured on
//! build 26300: 64 waits of 8.3 ms a second, 116 with the timer below). A step of 16.7 ms then missed every other tick,
//! and what should move 60 times a second moved 30 times. While something moves (`increase_timer_resolution`), waits
//! shorter than `SHORT` are kept here instead: one thread, one high-resolution timer, set for whichever ends first.

use std::{
    collections::BinaryHeap,
    ffi::c_void,
    ptr::NonNull,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use gpui::RunnableVariant;
use windows::Win32::{
    Foundation::HANDLE,
    System::Threading::{
        CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateEventW, CreateWaitableTimerExW, INFINITE, SetEvent,
        SetWaitableTimer, TIMER_ALL_ACCESS, WaitForMultipleObjects,
    },
};

/// Longer waits aren't steps of a motion: the pool's timers do for them.
const SHORT: Duration = Duration::from_millis(100);

/// How many have asked for fine waits and still want them.
static ASKED: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn asked() {
    ASKED.fetch_add(1, Ordering::Relaxed);
}

pub(crate) fn let_go() {
    ASKED.fetch_sub(1, Ordering::Relaxed);
}

/// What waits, the first to end on top.
struct Wait {
    ends: Instant,
    /// (A `RunnableVariant` as its raw pointer: made by `into_raw`, taken back once, when its time comes.)
    runnable: usize,
}

impl PartialEq for Wait {
    fn eq(&self, o: &Self) -> bool {
        self.ends == o.ends
    }
}
impl Eq for Wait {}
impl PartialOrd for Wait {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Wait {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        o.ends.cmp(&self.ends)
    }
}

struct Fine {
    waits: Mutex<BinaryHeap<Wait>>,
    /// (Event and timer, made once and never closed.)
    news: isize,
    timer: isize,
}

/// The one thread's things; None where Windows has no such timer (before Windows 10 1803).
fn fine() -> Option<&'static Fine> {
    static FINE: OnceLock<Option<Fine>> = OnceLock::new();
    static THREAD: OnceLock<bool> = OnceLock::new();
    // SAFETY: plain creations, no names and default security.
    let fine = FINE
        .get_or_init(|| unsafe {
            let timer = CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).ok()?;
            let news = CreateEventW(None, false, false, None).ok()?;
            Some(Fine { waits: Mutex::default(), news: news.0 as isize, timer: timer.0 as isize })
        })
        .as_ref()?;
    THREAD
        .get_or_init(|| std::thread::Builder::new().name("fine timer".into()).spawn(move || run(fine)).is_ok())
        .then_some(fine)
}

/// Runs `runnable` after `wait`, on time; given back when it isn't for here (the pool's timer then does it).
pub(crate) fn after(wait: Duration, runnable: RunnableVariant) -> Result<(), RunnableVariant> {
    if wait >= SHORT || ASKED.load(Ordering::Relaxed) == 0 {
        return Err(runnable);
    }
    let Some(fine) = fine() else { return Err(runnable) };
    let ends = Instant::now() + wait;
    let first = {
        let mut waits = fine.waits.lock().unwrap_or_else(|e| e.into_inner());
        let first = waits.peek().is_none_or(|w| ends < w.ends);
        waits.push(Wait { ends, runnable: runnable.into_raw().as_ptr() as usize });
        first
    };
    // (Only one that ends before all the others changes what the timer is set for.)
    if first {
        // SAFETY: an event of our own, never closed.
        unsafe { SetEvent(HANDLE(fine.news as *mut c_void)) }.ok();
    }
    Ok(())
}

fn run(fine: &'static Fine) {
    let (news, timer) = (HANDLE(fine.news as *mut c_void), HANDLE(fine.timer as *mut c_void));
    loop {
        let next = loop {
            let mut waits = fine.waits.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            match waits.peek() {
                Some(w) if w.ends <= now => {
                    let w = waits.pop().unwrap();
                    drop(waits);
                    // SAFETY: from `into_raw` in `after`, and out of the heap: taken back this once.
                    let runnable = unsafe { RunnableVariant::from_raw(NonNull::new_unchecked(w.runnable as *mut ())) };
                    crate::WindowsDispatcher::execute_runnable(runnable);
                }
                Some(w) => break Some(w.ends - now),
                None => break None,
            }
        };
        // SAFETY: handles of our own, never closed.
        unsafe {
            match next {
                Some(left) => {
                    // (Relative: negative, in 100 ns; at least one, 0 would be a moment in 1601.)
                    let due = -((left.as_nanos() / 100).max(1) as i64);
                    if SetWaitableTimer(timer, &due, 0, None, None, false).is_err() {
                        std::thread::sleep(left);
                        continue;
                    }
                    WaitForMultipleObjects(&[news, timer], false, INFINITE);
                }
                None => {
                    WaitForMultipleObjects(&[news], false, INFINITE);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_to_end_is_on_top() {
        let now = Instant::now();
        let mut waits = BinaryHeap::new();
        for ms in [30, 8, 16] {
            waits.push(Wait { ends: now + Duration::from_millis(ms), runnable: ms as usize });
        }
        assert_eq!(std::iter::from_fn(|| waits.pop().map(|w| w.runnable)).collect::<Vec<_>>(), [8, 16, 30]);
    }
}
