// Tests/Bloxkeep.Tests/TickSuite.cs: the process check (App::track_processes) as a whole: one of its jobs that throws
// is logged and the rest still run, above all the save and auto-rejoin (audit R1). The check runs as in the tray with
// nothing of Roblox's found, so it reads no process list and touches no window; the Roblox logs are a folder of the
// test's own.
//
// PORT: the C# made a job throw by setting `_maximised` (Settings' Maximise) to null, a NullReferenceException. Here the
// same job (maximise_new_windows) is made to fail by holding its map borrowed, so its borrow panics; the error logged is
// that panic. The steps are named by the code without C#'s "() => " (App::step).
use std::{collections::HashSet, path::Path, rc::Rc};

use super::rejoin::{no_network, quiet_app, seed_with};
use super::{Checks, unlock};
use crate::core::app::{App, controller::PendingLaunch};
use crate::core::base::{Stamp, new_guid};
use crate::core::close_plan::{Cause, Then};
use crate::core::game_target::GameTarget;
use crate::core::roblox_log_watcher::{Tail, apply_text};
use crate::core::prefs;

/// One check in the tray: whether it panicked out, and the jobs that ran.
fn tick(app: &std::rc::Rc<App>) -> (Option<String>, Vec<String>) {
    // In the tray, nothing found at the last read moments ago: no process list is read (scan_due).
    app.controller.background.set(true);
    app.processes.last_scan_found_none.set(true);
    app.processes.last_scan.set(Stamp::utc_now());
    app.persist.save_due.set(Some(Stamp::utc_now().plus_secs(-1.0)));
    *app.processes.tick_parts.borrow_mut() = Some(Vec::new());
    let thrown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.track_processes())).err().map(|p| {
        p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "panic".into())
    });
    let parts = app.processes.tick_parts.borrow_mut().take().unwrap_or_default();
    (thrown, parts.into_iter().map(|p| p.0).collect())
}

pub async fn run(c: &mut Checks, dir: &str) {
    no_network();
    let logs = Path::new(dir).join("roblox-logs");
    std::fs::create_dir_all(&logs).expect("logs folder");
    // SAFETY: this suite's own process, before any other thread reads the environment.
    unsafe { std::env::set_var("BLOXKEEP_ROBLOX_LOGS", &logs) };
    {
        let mut p = prefs::lock();
        p.count_online = false;
        p.check_updates = false;
    }
    seed_with(Vec::new(), |_| {});
    let (app, _said) = quiet_app();
    unlock(&app).await;

    // Bad data in one job of the first half (here: what Settings' Maximise keeps, unusable).
    let (thrown, ran) = {
        let _held = app.presets.maximised.borrow_mut();
        tick(&app)
    };
    c.check("a job that throws doesn't end the process check", thrown.is_none(), &thrown);
    c.check(
        "…the save still runs in the same check",
        ran.iter().any(|r| r == "PersistIfDue(now)") && app.persist.save_due.get().is_none(),
        ran.join(" | "),
    );
    c.check("…and so does auto-rejoin", ran.iter().any(|r| r == "RunDueRejoin(now)"), ran.join(" | "));
    c.check(
        "…with the jobs after the one that threw",
        ran.iter().any(|r| r == "TickMacros(now)") && ran.iter().any(|r| r == "TickPanels()"),
        ran.join(" | "),
    );
    let log = std::fs::read_to_string(Path::new(dir).join("error.log")).unwrap_or_default();
    c.check("…and the error is logged", log.contains("panic"), &log);

    let (thrown, ran) = tick(&app);
    c.check("the next check runs whole", thrown.is_none() && ran.iter().any(|r| r == "RunDueRejoin(now)"), &thrown);

    // A window that ended five minutes after its start: its end counts at once, unless Roblox's human check held it (once
    // solved, Roblox may open another in its place).
    const START: &str = "2026-12-17T06:08:36.000Z,2.0,484c,6 [FLog::SingleSurfaceApp] launchUGCGameInternal\n";
    const CHECK: &str = "2026-12-17T06:08:37.212Z,3.2,8c50,12 [DFLog::HttpTraceError] HttpResponse(#18 0x18404155bf8) time:379.0ms status:403  bodySize:82 url:{ \"https://gamejoin.roblox.com/v1/join-game\" } ip:128.116.97.3 external:0 numberOfTimesRetried:0 challengedByGcs\n";
    let ends = |pid: i32, lines: String, asked: bool| {
        let id = new_guid();
        let launch = Rc::new(PendingLaunch::new(id, HashSet::new(), Stamp::utc_now().plus_secs(-300.0), Some(GameTarget::new(1818, None, None, None)), false, None));
        let mut tail = Tail::new("stand-in.log".into(), pid);
        apply_text(&mut tail, &lines);
        app.controller.logs.borrow_mut().tails.insert(pid, tail);
        app.controller.running.borrow_mut().insert(id, (pid, launch.clone()));
        if asked {
            app.ask_close(Some(id), pid, Cause::User, Then::StayClosed, false);
        }
        let _ = tick(&app);
        let waited = app.controller.pending.borrow().iter().any(|l| Rc::ptr_eq(l, &launch)) && app.launching.opens_itself.borrow().iter().any(|(l, _)| Rc::ptr_eq(l, &launch));
        let gone = !app.controller.running.borrow().contains_key(&id);
        app.controller.pending.borrow_mut().clear();
        app.launching.handed_over.borrow_mut().clear();
        app.controller.tray_sweep.borrow_mut().clear();
        (gone, waited)
    };
    let held = ends(777_000_001, format!("{START}{CHECK}"), false);
    c.check("a window that ended on Roblox's human check: one Roblox opens itself is waited for", held == (true, true), held);
    let plain = ends(777_000_003, START.into(), false);
    c.check("…one no check held: its end counts at once", plain == (true, false), plain);
    let closed = ends(777_000_005, format!("{START}{CHECK}"), true);
    c.check("…nor one held that the person closed in Bloxkeep", closed == (true, false), closed);
}
