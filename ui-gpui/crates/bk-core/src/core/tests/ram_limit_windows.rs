// The ram-limit suite's checks on a real window, run on a desktop that is never shown (hidden_desktop.rs): a window of the
// test's own process titled "Roblox" stands in for a client's, so the RAM limit's pass and Save RAM's emptying act on
// this process, as the suite's other checks already do. Minimised, hidden, lent to a nudge, shown: each read from the
// window as the app reads a Roblox window's. Times past "now" are handed in, as the app's tick hands its own.
use std::{collections::HashMap, rc::Rc, time::Duration};

use serde_json::json;
use windows_sys::Win32::{
    System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::GetCurrentProcess,
    },
    UI::WindowsAndMessaging::{SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, WS_OVERLAPPEDWINDOW},
};

use super::{
    PASSWORD, call,
    hidden_desktop::{self as hd, Rec, iconic, make_windows, visible},
    unlock,
    window::quiet_app as app,
};
use crate::core::{
    app::{
        App,
        hotkeys::{focus_next_window_by, minimize_or_restore_all_by},
    },
    base::Stamp,
    roblox_processes::{self, PlayerProcess},
    rt,
    system_memory::MemoryStatus,
    vault::Vault,
    window_loan::{self as wl, How},
};

const MB: i64 = 1024 * 1024;

/// This process's working set, in bytes.
fn working_set() -> i64 {
    let mut c: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: one counters struct of the size told.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    c.WorkingSetSize as i64
}

/// Waits for the client's RAM limit ask to be answered, then what it is limited to (None: not limited).
async fn limit_after(app: &Rc<App>, me: i32) -> Option<i64> {
    for _ in 0..40 {
        if app.memory.ram_asks.borrow().get(&me).is_none_or(|a| a.asked.is_none()) {
            break;
        }
        rt::sleep(Duration::from_millis(50)).await;
    }
    app.memory.ram_limited.borrow().get(&me).copied()
}

pub async fn checks(r: &mut Rec<'_>) {
    let me = std::process::id() as i32;
    let ws = make_windows(1, WS_OVERLAPPEDWINDOW);
    let w = ws.all[0];
    hd::set_title(w, "Roblox");
    hd::settle();
    Vault::create(PASSWORD, None).expect("vault");
    let (app, _said) = app();
    unlock(&app).await;
    let half_used = MemoryStatus { total_mb: 16000, available_mb: 8000, load_percent: 50, ..Default::default() };
    let players = || [PlayerProcess { pid: me, working_set: working_set(), ..Default::default() }];
    let windows = || roblox_processes::visible_windows(&[me]);
    // The RAM limit's pass at `now`, as the process check runs it.
    let limit_pass = |now: Stamp| app.limit_resting_ram(&players(), &windows(), now, &half_used);
    let minimise = || {
        hd::show(w, SW_SHOWMINNOACTIVE as i32);
        hd::wait_for(2000, || iconic(w));
    };
    let open = || {
        hd::show(w, SW_SHOWNOACTIVATE as i32);
        hd::wait_for(2000, || !iconic(w));
    };
    let set = |what: serde_json::Value| {
        let app = app.clone();
        async move {
            let _ = call(&app, "setSettings", what).await;
        }
    };

    // ── the RAM limit ──
    minimise();
    limit_pass(Stamp::utc_now());
    let off = limit_after(&app, me).await;
    r.check("off by default: a minimized window isn't limited", off.is_none(), off);
    set(json!({ "ramLimitMb": 1024 })).await;
    limit_pass(Stamp::utc_now());
    let on = limit_after(&app, me).await;
    r.check("1 GB chosen: the minimized window is limited", on == Some(1024), on);

    let mut round = wl::borrow_round(&[w], How::NUDGE);
    round.forget_front();
    let lent = round.lend(w).is_some() && hd::wait_for(2000, || !iconic(w));
    limit_pass(Stamp::utc_now());
    let during = limit_after(&app, me).await;
    round.put_away(w);
    round.give_back_with(Some(false), wl::WAIT);
    r.check("…left limited while anti-AFK shows it for a moment", lent && during == Some(1024), (lent, during));

    open();
    limit_pass(Stamp::utc_now());
    let in_view = limit_after(&app, me).await;
    r.check("in view: lifted", in_view.is_none(), in_view);
    roblox_processes::hide_windows(&[me]);
    let hidden = hd::wait_for(2000, || !visible(w));
    limit_pass(Stamp::utc_now());
    let while_hidden = limit_after(&app, me).await;
    r.check("hidden by Bloxkeep: limited", hidden && while_hidden == Some(1024), (hidden, while_hidden));
    roblox_processes::show_windows(Some(&[me]));
    let shown = hd::wait_for(2000, || visible(w));
    limit_pass(Stamp::utc_now());
    let after_shown = limit_after(&app, me).await;
    r.check("…shown again: lifted", shown && after_shown.is_none(), (shown, after_shown));

    // The pass asks and goes on; a lift asked before the limit's answer is answered after it.
    minimise();
    limit_pass(Stamp::utc_now());
    let pending = app.memory.ram_asks.borrow().get(&me).and_then(|a| a.asked);
    r.check("the process check doesn't wait for a limit being set", pending == Some(Some(1024)), pending);
    open();
    limit_pass(Stamp::utc_now());
    let last = limit_after(&app, me).await;
    r.check("…and a lift asked meanwhile comes after it, so the window isn't left limited", last.is_none(), last);

    // ── the hotkeys (their actions, called as the key's handler calls them) ──
    let order = HashMap::new();
    minimize_or_restore_all_by(Some(&[me]), &order);
    let minimised = hd::wait_for(2000, || iconic(w));
    r.check("Ctrl+Alt+M with a window open: minimized", minimised, ());
    limit_pass(Stamp::utc_now());
    let after_m = limit_after(&app, me).await;
    r.check("…and so the RAM limit applies to it", after_m == Some(1024), after_m);
    minimize_or_restore_all_by(Some(&[me]), &order);
    let opened = hd::wait_for(2000, || !iconic(w));
    r.check("Ctrl+Alt+M with all minimized: opened again", opened, ());
    minimise();
    focus_next_window_by(Some(&[me]), &order);
    let next = hd::wait_for(2000, || !iconic(w));
    r.check("Ctrl+Alt+N: the next window opened from minimized", next, ());
    roblox_processes::hide_windows(&[me]);
    hd::wait_for(2000, || !visible(w));
    minimize_or_restore_all_by(Some(&[me]), &order);
    hd::settle();
    r.check("…a window hidden with Ctrl+Alt+H is left hidden by Ctrl+Alt+M", !visible(w) && !iconic(w), (visible(w), iconic(w)));
    roblox_processes::show_windows(Some(&[me]));
    hd::wait_for(2000, || visible(w));

    // ── Auto: the window's part (its steps by the RAM it holds and its faults are the "plan: Auto" checks) ──
    set(json!({ "ramLimitMb": -1 })).await;
    minimise();
    let t = Stamp::utc_now();
    limit_pass(t);
    let waiting = limit_after(&app, me).await;
    let first_rest = app.memory.auto_ram.borrow().get(&me).map(|a| a.resting_since);
    r.check("Auto: a window minimized a moment ago isn't limited yet", waiting.is_none() && first_rest.is_some(), (waiting, first_rest));
    open();
    limit_pass(t.plus_secs(30.0));
    minimise();
    limit_pass(t.plus_secs(40.0));
    let again = app.memory.auto_ram.borrow().get(&me).map(|a| a.resting_since);
    let still_waiting = limit_after(&app, me).await;
    r.check(
        "shown and minimized again: Auto starts over, waiting its minute",
        again.is_some_and(|s| s == t.plus_secs(40.0)) && still_waiting.is_none(),
        (first_rest, again, still_waiting),
    );

    set(json!({ "ramLimitMb": 1024 })).await;
    limit_pass(Stamp::utc_now());
    let before_off = limit_after(&app, me).await;
    set(json!({ "ramLimitMb": 0 })).await;
    limit_pass(Stamp::utc_now());
    let turned_off = limit_after(&app, me).await;
    r.check("turned off: lifted, though still minimized", before_off == Some(1024) && turned_off.is_none() && iconic(w), (before_off, turned_off));

    // Locked, nothing looks after the windows; unlocked, the pass limits the minimized window again.
    set(json!({ "ramLimitMb": 1024 })).await;
    limit_pass(Stamp::utc_now());
    let _ = limit_after(&app, me).await;
    let _ = call(&app, "lock", json!({})).await;
    let locked = limit_after(&app, me).await;
    let _ = call(&app, "unlock", json!({ "password": PASSWORD })).await;
    limit_pass(Stamp::utc_now());
    let unlocked = limit_after(&app, me).await;
    r.check("…unlocked: limited again", locked.is_none() && unlocked == Some(1024), (locked, unlocked));
    set(json!({ "ramLimitMb": 0 })).await;
    limit_pass(Stamp::utc_now());
    let _ = limit_after(&app, me).await;

    // ── Save RAM: emptied once a minute into a rest ──
    // A working set the test can grow at will: 96 MB touched again before each look.
    let mut ballast = vec![0u8; 96 * MB as usize];
    let touch = |b: &mut Vec<u8>| {
        for i in (0..b.len()).step_by(4096) {
            b[i] = b[i].wrapping_add(1);
        }
    };
    let save_pass = |now: Stamp| app.empty_resting_ram_once(&players(), &windows(), now);
    let emptied = || app.memory.ram_emptied.borrow().contains(&me);
    let rest = || app.memory.resting_since.borrow().get(&me).copied();
    // Emptied when the working set falls well under what it held (Windows takes it at once).
    let watch_empty = |held: i64| hd::wait_for(1500, || working_set() < held - 48 * MB);

    set(json!({ "trimBackground": false })).await;
    minimise();
    let t = Stamp::utc_now();
    touch(&mut ballast);
    save_pass(t);
    save_pass(t.plus_secs(61.0));
    let held = working_set();
    r.check("Save RAM off: a resting window keeps its RAM", !emptied() && !watch_empty(held), (emptied(), held / MB, working_set() / MB));

    set(json!({ "trimBackground": true })).await;
    let t = Stamp::utc_now();
    save_pass(t);
    r.check("Save RAM on: not emptied when its rest begins", !emptied() && rest() == Some(t), (emptied(), rest()));
    save_pass(t.plus_secs(30.0));
    r.check("…nor half a minute on", !emptied(), ());
    touch(&mut ballast);
    let held = working_set();
    save_pass(t.plus_secs(61.0));
    let fell = watch_empty(held);
    r.check("…emptied a minute on", emptied() && fell, (emptied(), held / MB, working_set() / MB));
    touch(&mut ballast);
    let held = working_set();
    save_pass(t.plus_secs(200.0));
    let again = watch_empty(held);
    r.check("…only once", emptied() && !again, (held / MB, working_set() / MB));

    let mut round = wl::borrow_round(&[w], How::NUDGE);
    round.forget_front();
    let lent = round.lend(w).is_some() && hd::wait_for(2000, || !iconic(w));
    touch(&mut ballast);
    let held = working_set();
    save_pass(t.plus_secs(300.0));
    let during = watch_empty(held);
    r.check("…left alone while anti-AFK shows it for a moment", lent && !during && rest() == Some(t), (lent, during, rest()));
    round.put_away(w);
    round.give_back_with(Some(false), wl::WAIT);
    hd::wait_for(2000, || iconic(w));
    save_pass(t.plus_secs(310.0));
    r.check("…and that doesn't start a new rest", rest() == Some(t) && emptied(), (rest(), emptied()));

    open();
    save_pass(t.plus_secs(400.0));
    let ended = rest();
    minimise();
    let t2 = t.plus_secs(410.0);
    save_pass(t2);
    r.check(
        "shown and minimized again: a new rest, waiting its minute",
        ended.is_none() && rest() == Some(t2) && !emptied(),
        (ended, rest(), emptied()),
    );
    touch(&mut ballast);
    let held = working_set();
    save_pass(t2.plus_secs(61.0));
    let fell = watch_empty(held);
    r.check("…then emptied once more", emptied() && fell, (held / MB, working_set() / MB));
    drop(ballast);
    set(json!({ "trimBackground": false })).await;
}
