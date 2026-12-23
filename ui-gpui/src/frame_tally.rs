// How hard the window's thread works, in error.log: every 10 minutes that had any frame, one line with the frames
// drawn and the frames only presented again (GPUI presents every display refresh for a second after fast mouse input,
// 240 a second on a 240 Hz screen), the busiest second, and the UI thread's CPU time over those minutes. Measured
// 2026-11-17 on a real PC: the UI thread used ~30 % of a core while they used the app, ~1 % idle; this line says how
// many frames that was before anything is capped.
use std::time::{Duration, Instant};

use gpui_kit::App;

const EVERY: Duration = Duration::from_secs(600);

/// Starts the count's timer on the UI thread (its CPU time is the UI thread's).
pub fn start(cx: &mut App) {
    let _ = gpui_kit::take_frame_tally();
    let _ = gpui_kit::take_frame_asks();
    let mut cpu_before = ui_thread_cpu();
    watch_still(cx);
    // Window messages Windows handed over while the app was inside an update (GPUI's `when_free`: done after it, where
    // they used to crash the start): said once the start is over, then with each count.
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(5)).await;
        late_messages("while starting");
    })
    .detach();
    cx.spawn(async move |cx| {
        // (A shot's count, BLOXKEEP_SHOT_TALLY=<s>: every s seconds, to compare builds; the app's own the same way with
        // BLOXKEEP_TALLY=<s>, to measure a run.)
        let every = std::env::var("BLOXKEEP_SHOT_TALLY").or_else(|_| std::env::var("BLOXKEEP_TALLY")).ok().and_then(|v| v.parse().ok()).map_or(EVERY, Duration::from_secs);
        loop {
            cx.background_executor().timer(every).await;
            late_messages("in the last 10 min");
            let t = gpui_kit::take_frame_tally();
            let cpu = ui_thread_cpu();
            let used = cpu.saturating_sub(cpu_before);
            cpu_before = cpu;
            if t.busy_secs == 0 {
                continue;
            }
            let busy = t.busy_secs as f64;
            let avg_ms = if t.draws > 0 { t.draw_time.as_secs_f64() * 1000. / t.draws as f64 } else { 0. };
            write(&format!(
                "UI frames, last {} min: busy {} s; drawn {} ({:.0}/s while busy, {:.1} ms each); shown again with nothing redrawn {} ({:.0}/s while busy); most in one second {}; UI thread CPU {:.1} s.",
                EVERY.as_secs() / 60,
                t.busy_secs,
                t.draws,
                t.draws as f64 / busy,
                avg_ms,
                t.presents,
                t.presents as f64 / busy,
                t.most_in_a_sec,
                used.as_secs_f64(),
            ));
        }
    })
    .detach();
    // Which lines asked for frames, most first, each minute they asked for more than 20 a second: a page that keeps
    // drawing while nothing moves names itself here. Said again only when the three that ask most change, or after
    // half an hour of the same: the same names every minute filled an eighth of a day's error.log.
    cx.spawn(async move |cx| {
        let mut said: Option<(Vec<String>, Instant)> = None;
        loop {
            cx.background_executor().timer(ASKS_EVERY).await;
            let asks = gpui_kit::take_frame_asks();
            let all: u64 = asks.iter().map(|(_, n)| n).sum();
            if all < 20 * ASKS_EVERY.as_secs() {
                continue;
            }
            let leaders: Vec<String> = asks.iter().take(3).map(|(at, _)| short_path(at)).collect();
            if said.as_ref().is_some_and(|(names, at)| *names == leaders && at.elapsed() < ASKS_SAME) {
                continue;
            }
            said = Some((leaders, Instant::now()));
            let top: Vec<String> = asks.iter().take(8).map(|(at, n)| format!("{} ×{n}", short_path(at))).collect();
            write(&format!("UI frames asked, last minute: {all}; most by {}.", top.join(", ")));
        }
    })
    .detach();
}

const ASKS_EVERY: Duration = Duration::from_secs(60);
/// How long the same askers go unsaid.
const ASKS_SAME: Duration = Duration::from_secs(1800);

/// How long a window on screen may wait for an asked frame before error.log says its picture stands still.
const STILL: Duration = Duration::from_secs(5);

/// A window with a frame asked for counts as waiting only when it drew none for this long: one that moves all the time
/// has the next frame asked for at every look, while it draws dozens a second.
const NOT_DRAWN: Duration = Duration::from_millis(900);

/// A window on screen asked to draw that doesn't: its picture stands still while the app goes on underneath. The window
/// still answers Windows, so the watch's "The window stopped answering" never says so (a minimised window closed to
/// the tray and opened again lost GPUI's frame callback that way, and nothing in error.log showed it). Said once when a
/// window has waited STILL, and again when it draws, with how long it stood.
fn watch_still(cx: &mut App) {
    cx.spawn(async move |cx| {
        let mut waiting: std::collections::HashMap<gpui_kit::WindowId, (Instant, bool)> = Default::default();
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let now = Instant::now();
            // (With its size and whether it is the one in front: a window shown at no size gets no paint from Windows.)
            let windows: Vec<(gpui_kit::WindowId, bool, Duration, bool, String)> = cx.update(|cx| {
                cx.windows()
                    .into_iter()
                    .filter_map(|w| {
                        w.update(cx, |_, window, _| {
                            let size = window.bounds().size;
                            let about = format!("{:.0}×{:.0}, {}", f32::from(size.width), f32::from(size.height), if window.is_window_active() { "in front" } else { "behind" });
                            (w.window_id(), window.is_visible() && window.draw_pending() && window.since_draw() >= NOT_DRAWN, window.since_draw(), crate::motion::is_main(window), about)
                        })
                        .ok()
                    })
                    .collect()
            });
            for (id, stuck, since_draw, main, about) in &windows {
                let what = if *main { format!("Bloxkeep's window ({about})") } else { format!("A window of Bloxkeep's (not the main one; {about})") };
                match (waiting.get_mut(id), stuck) {
                    (None, true) => {
                        waiting.insert(*id, (now, false));
                    }
                    (Some((since, told)), true) => {
                        // (One that draws once a second, each time just after this look, is found waiting at every look.)
                        if !*told && now.duration_since(*since) >= STILL && *since_draw >= STILL {
                            *told = true;
                            write(&format!("{what} is on screen but hasn't drawn for {} s although asked to: its picture stands still.{}", STILL.as_secs(), still_detail()));
                        }
                    }
                    (Some(&mut (since, told)), false) => {
                        if told {
                            write(&format!("{what} drew again after standing still for {:.0} s.", now.duration_since(since).as_secs_f64()));
                        }
                        waiting.remove(id);
                    }
                    (None, false) => {}
                }
            }
            waiting.retain(|id, _| windows.iter().any(|(w, ..)| w == id));
            brought_back();
            hitches(cx);
        }
    })
    .detach();
}

/// The window brought to the front (taskbar click, Alt+Tab, the tray) and slow to show: said when it took BACK_SLOW or
/// more (a hitch felt as one beat late, well under a second; an ordinary one takes a few ms) from Windows' message to the
/// first frame drawn after, split into the wait behind the busy app and the time to
/// that frame (with how long drawing it took). One still waiting after 2 s is said once too, with where this thread is.
fn brought_back() {
    const BACK_SLOW: u64 = 50;
    thread_local!(static TOLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    let (seen, waiting) = gpui_kit::take_brought_back();
    for b in seen {
        let whole = b.queued_ms as u64 + b.to_frame_ms;
        if whole >= BACK_SLOW || TOLD.get() {
            write(&format!(
                "Bloxkeep's window brought to the front ({}) took {whole} ms to show: its message waited {} ms behind the busy app, then the first frame came {} ms after (drawing it {} ms).",
                b.how, b.queued_ms, b.to_frame_ms, b.frame_ms
            ));
        }
        TOLD.set(false);
    }
    if let Some((how, queued, so_far)) = waiting {
        if so_far >= 2000 && !TOLD.get() {
            TOLD.set(true);
            write(&format!("Bloxkeep's window brought to the front ({how}) has shown no frame for {so_far} ms (its message waited {queued} ms).{}", still_detail()));
        }
    }
}

/// The UI thread's hitches (gpui_kit::take_hitches: a task holding it 33 ms or more, or a frame that slow to draw), said
/// only while Bloxkeep's window is on screen and in front, where a hitch is felt: each as one line, with the page shown,
/// at most HITCH_LINES in ten minutes (then how many more there were, once).
fn hitches(cx: &mut gpui_kit::AsyncApp) {
    const HITCH_LINES: usize = 40;
    thread_local!(static SAID: std::cell::Cell<(Instant, usize, usize)> = std::cell::Cell::new((Instant::now(), 0, 0)));
    let list = gpui_kit::take_hitches();
    if list.is_empty() {
        return;
    }
    let shown = cx.update(|cx| {
        cx.windows().into_iter().find_map(|w| {
            w.update(cx, |view, window, cx| {
                let page = view.downcast::<gpui_kit::base::Root>().ok().and_then(|r| r.read(cx).view().clone().downcast::<crate::shell::Root>().ok()).map(|r| format!("{:?}", r.read(cx).page)).unwrap_or_else(|| "a tool window".into());
                (crate::motion::is_main(window) && window.is_visible() && window.is_window_active()).then_some(page)
            })
            .ok()
            .flatten()
        })
    });
    let Some(page) = shown else { return };
    let (mut since, mut said, mut more) = SAID.get();
    if since.elapsed() >= Duration::from_secs(600) {
        if more > 0 {
            write(&format!("Hitches: {more} more in those ten minutes, not written."));
        }
        (since, said, more) = (Instant::now(), 0, 0);
    }
    for h in list {
        if said >= HITCH_LINES {
            more += 1;
            continue;
        }
        said += 1;
        write(&match h {
            gpui_kit::Hitch::Task { ms, at } => format!("Hitch on {page}: one task held the UI thread {ms} ms (spawned at {}:{}).", short_path(at.file()), at.line()),
            gpui_kit::Hitch::Frame { ms, pictures, picture_bytes, letters, tiles_ms } => format!(
                "Hitch on {page}: a frame took {ms} ms to draw; in it {pictures} new pictures to the graphics card ({:.1} MB) and {letters} new letters, making and sending them {tiles_ms} ms.",
                picture_bytes as f64 / 1_048_576.
            ),
        });
    }
    SAID.set((since, said, more));
}

/// What a picture standing still has to do with: how long since Windows last handed any window its paint, whether a paint
/// and posted messages wait on this thread now, and where this thread is (the watch runs on it: a draw still under way
/// beneath, or a loop of Windows' own such as a menu's, shows in the stack).
fn still_detail() -> String {
    #[cfg(windows)]
    let waiting = {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetQueueStatus, QS_PAINT, QS_POSTMESSAGE};
        // SAFETY: reads this thread's message queue state only.
        let now = unsafe { GetQueueStatus(QS_PAINT | QS_POSTMESSAGE) } >> 16;
        format!(" paint waiting: {}, posted waiting: {};", if now & QS_PAINT != 0 { "yes" } else { "no" }, if now & QS_POSTMESSAGE != 0 { "yes" } else { "no" })
    };
    #[cfg(not(windows))]
    let waiting = String::new();
    #[cfg(feature = "core")]
    let stack = crate::core::log::stack_here();
    #[cfg(not(feature = "core"))]
    let stack = String::new();
    format!(" Last paint {} ms ago;{waiting}{stack}", gpui_kit::ms_since_paint())
}

/// "…\src\pages\accounts.rs:120" as "pages/accounts.rs:120"; a library's file by its crate folder and name.
fn short_path(at: &str) -> String {
    let at = at.replace('\\', "/");
    match at.rfind("/src/") {
        Some(i) if !at.contains("/vendor/") && !at.contains("/registry/") => at[i + 5..].to_string(),
        _ => at.rsplit('/').take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("/"),
    }
}

fn late_messages(when: &str) {
    let late = gpui_kit::take_late_window_messages();
    if !late.is_empty() {
        write(&format!("Window messages that came while the app was busy {when}, done after: {}.", late.join(", ")));
    }
}

fn write(line: &str) {
    // (A shot's count is read where it was started.)
    #[cfg(all(feature = "core", feature = "shot"))]
    if std::env::var_os("BLOXKEEP_SHOT_TALLY").is_some() {
        eprintln!("{line}");
    }
    #[cfg(feature = "core")]
    crate::core::log::note_file(line);
    #[cfg(not(feature = "core"))]
    eprintln!("{line}");
}

/// This thread's CPU time so far (kernel + user); zero where Windows won't say.
#[cfg(windows)]
fn ui_thread_cpu() -> Duration {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentThread, GetThreadTimes},
    };
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut ended, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: GetCurrentThread is a pseudo handle needing no close; the four FILETIMEs are this frame's own.
    if unsafe { GetThreadTimes(GetCurrentThread(), &mut created, &mut ended, &mut kernel, &mut user) } == 0 {
        return Duration::ZERO;
    }
    let ticks = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    Duration::from_nanos((ticks(kernel) + ticks(user)).saturating_mul(100))
}

#[cfg(not(windows))]
fn ui_thread_cpu() -> Duration {
    Duration::ZERO
}
