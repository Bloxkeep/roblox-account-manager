// How far a launch has got (app/launch_steps.rs), from lines a Roblox log really has (ids and addresses made up) and from
// a launch's own turns: signed in, Roblox up, a server, in the game, and each way it can stop short.
use std::{collections::HashSet, rc::Rc, time::Duration};

use bk_base::state::LaunchStepDto;

use super::{
    Checks,
    rejoin::{no_network, quiet_app, seed},
    unlock,
};
use crate::core::{
    app::{controller::PendingLaunch, launch_steps::take_down},
    base::{Cancel, Stamp, new_guid},
    close_plan::{Cause, End},
    game_target::GameTarget,
    models::Account,
    roblox_log_watcher::{Tail, apply_text},
    rt,
    system_memory::MemoryStatus,
};

const JOB: &str = "0f0e0d0c-1111-2222-3333-444455556666";

/// A log line `at` seconds after `start`.
fn line(start: Stamp, at: f64, text: &str) -> String {
    format!("{},{at:.6},5d7c,6 {text}\n", start.plus_secs(at).to_iso())
}

fn way_in(start: Stamp) -> Vec<String> {
    vec![
        line(start, 1.9, "[FLog::SingleSurfaceApp] initializeWithAppStarter"),
        line(start, 2.0, "[FLog::SingleSurfaceApp] launchUGCGame: (stage:Native)."),
        line(start, 2.0, "[FLog::SingleSurfaceApp] launchUGCGameInternal"),
        line(start, 4.0, &format!("[FLog::Output] ! Joining game '{JOB}' place 1818 at 10.32.1.2")),
        line(start, 4.1, "[FLog::Network] UDMUX Address = 128.116.50.33, Port = 51668 | RCC Server Address = 10.32.1.2, Port = 51668"),
        line(start, 9.7, "[FLog::Network] serverId: 128.116.50.33|51668"),
    ]
}

pub async fn run(c: &mut Checks, dir: &str) {
    let start = Stamp::utc_now().plus_secs(-30.0);
    let after = |at: Option<Stamp>| at.map(|a| (a.secs_since(start) * 10.0).round() / 10.0);
    let mut tail = Tail::new(format!("{dir}/none.log"), 0);
    let mut row = LaunchStepDto::default();
    let mut seen: Vec<(bool, bool, bool)> = Vec::new();
    for l in way_in(start) {
        apply_text(&mut tail, &l);
        take_down(&mut row, &tail.marks, tail.state.as_ref(), true, false, start, start.plus_secs(10.0));
        seen.push((row.app.is_some(), row.server.is_some(), row.done.is_some()));
    }
    let (y, n) = (true, false);
    c.check("each part is reached at its own line", seen == [(y, n, n), (y, n, n), (y, n, n), (y, y, n), (y, y, n), (y, y, y)], &seen);
    c.check("at the log's own times", (after(row.app), after(row.server), after(row.done)) == (Some(1.9), Some(4.0), Some(9.7)), (after(row.app), after(row.server), after(row.done)));
    c.check("the server's address is the public one", tail.marks.address.as_deref() == Some("128.116.50.33"), &tail.marks);
    let kept = row.clone();
    apply_text(&mut tail, &line(start, 20.0, "[FLog::SingleSurfaceApp] launchUGCGameInternal"));
    apply_text(&mut tail, &line(start, 22.0, &format!("[FLog::Output] ! Joining game '{JOB}' place 1818 at 10.32.1.2")));
    take_down(&mut row, &tail.marks, tail.state.as_ref(), true, false, start, start.plus_secs(23.0));
    c.check("another game picked later in the window changes nothing", row == kept, &row);

    // A start taken by a notification-area copy: its log's opening line is hours old.
    let mut old = Tail::new(format!("{dir}/none.log"), 0);
    apply_text(&mut old, &line(start, -7200.0, "[FLog::SingleSurfaceApp] initializeWithAppStarter"));
    let mut row = LaunchStepDto::default();
    take_down(&mut row, &old.marks, old.state.as_ref(), true, false, start, start);
    c.check("a copy's old opening line isn't this start's", row.app.is_none(), &row);
    for l in &way_in(start)[2..] {
        apply_text(&mut old, l);
    }
    take_down(&mut row, &old.marks, old.state.as_ref(), true, false, start, start.plus_secs(10.0));
    c.check("it is up by the time a server is found", after(row.app) == Some(4.0) && row.done.is_some(), &row);

    // On the home screen its window is the end of the way.
    let mut home = LaunchStepDto::default();
    let mut tail = Tail::new(format!("{dir}/none.log"), 0);
    apply_text(&mut tail, &way_in(start)[0]);
    take_down(&mut home, &tail.marks, None, false, true, start, start.plus_secs(2.0));
    c.check("home screen: up, no window yet", home.app.is_some() && home.done.is_none(), &home);
    take_down(&mut home, &tail.marks, None, true, true, start, start.plus_secs(3.0));
    c.check("home screen: done with its window", after(home.done) == Some(3.0) && home.server.is_none(), &home);

    // Left before it got in.
    let mut tail = Tail::new(format!("{dir}/none.log"), 0);
    let mut row = LaunchStepDto::default();
    for l in &way_in(start)[..4] {
        apply_text(&mut tail, l);
    }
    if let Some(s) = tail.state.as_mut() {
        (s.status, s.reason, s.at) = ("disconnected".into(), Some(267), start.plus_secs(6.0));
    }
    take_down(&mut row, &tail.marks, tail.state.as_ref(), true, false, start, start.plus_secs(7.0));
    c.check("cut off on the way in: said, with Roblox's code", row.failed.as_deref() == Some("disconnected") && row.code == Some(267) && row.done.is_none(), &row);

    // A launch's own turns.
    no_network();
    let accounts: Vec<Account> = (0..5).map(|i| Account { id: new_guid(), username: format!("steps{i}"), cookie: "c".into(), ..Default::default() }).collect();
    let ids: Vec<_> = accounts.iter().map(|a| a.id).collect();
    seed(accounts);
    let (app, _said) = quiet_app();
    unlock(&app).await;
    c.check("nothing before a launch", app.launch_steps_dto().is_none(), "");
    app.steps_begin(start, None, Some(1818), ids.iter().copied());
    let open = |i: usize| {
        app.steps_turn(ids[i], Stamp::utc_now());
        app.steps_signed_in(ids[i]);
        let l = Rc::new(PendingLaunch::new(ids[i], HashSet::new(), Stamp::utc_now(), Some(GameTarget::new(1818, None, None, None)), false, None));
        app.steps_started(&l);
        l
    };
    let first = open(0);
    let second = open(1);
    app.steps_turn(ids[2], Stamp::utc_now());
    app.steps_not_opened(ids[2], "Roblox says no.");
    app.steps_skipped(ids[3]);
    app.steps_end(true);
    let failed = |i: usize| app.launch_steps_dto().and_then(|s| s.rows[i].failed.clone());
    c.check("signed in is noted", app.launch_steps_dto().is_some_and(|s| s.rows[0].ticket.is_some() && s.rows[2].ticket.is_none()), "");
    c.check("not opened: Bloxkeep's words kept", failed(2).as_deref() == Some("start") && app.launch_steps_dto().is_some_and(|s| s.rows[2].text.as_deref() == Some("Roblox says no.")), failed(2));
    c.check("one already there is only skipped", failed(3).is_none(), failed(3));
    c.check("one whose turn never came was stopped", failed(4).as_deref() == Some("stopped"), failed(4));
    c.check("the ones opening go on after Stop", failed(0).is_none() && app.steps_under_way(Stamp::utc_now()), failed(0));
    app.steps_client_ended(&first, None, &End::Unasked);
    c.check("Roblox quit on its own", failed(0).as_deref() == Some("closed"), failed(0));
    app.steps_client_ended(&second, None, &End::Closed { cause: Cause::User, why: "" });
    c.check("closed by the person", failed(1).as_deref() == Some("stopped"), failed(1));
    c.check("nothing left under way", !app.steps_under_way(Stamp::utc_now()), "");
    // The same account opened again (its server was full): from nothing.
    let again = open(0);
    c.check("a second turn starts over", failed(0).is_none(), failed(0));
    app.steps_client_ended(&first, None, &End::Unasked);
    c.check("the first try's end isn't the second's", failed(0).is_none(), failed(0));
    app.steps_no_window(&again, false, false);
    c.check("quit before its window", failed(0).as_deref() == Some("closed"), failed(0));
    let before = app.launch_steps_dto().map(|s| s.n);
    app.steps_begin(start, None, None, ids[..1].iter().copied());
    let now = app.launch_steps_dto();
    c.check("the next launch is another one", now.as_ref().map(|s| s.n) > before && now.is_some_and(|s| s.rows.len() == 1 && s.rows[0].game.is_none()), before);
    // Another account played while the first is still on its way: both are shown, each with its own game.
    let home = open(0);
    app.steps_begin(start, None, Some(1818), ids[1..2].iter().copied());
    let both = app.launch_steps_dto().map(|s| s.rows.iter().map(|r| (r.id.clone(), r.game.as_ref().map(|g| g.place_id))).collect::<Vec<_>>());
    c.check("one still on its way stays beside the next", both == Some(vec![(ids[0].to_string(), None), (ids[1].to_string(), Some(1818))]), &both);
    app.steps_end(false);
    c.check("…and goes on", failed(0).is_none(), failed(0));
    app.steps_client_ended(&home, None, &End::Unasked);
    // Roblox's human check, asked before it opens.
    let how = |i: usize| app.launch_steps_dto().map(|s| (s.rows[i].check.clone().unwrap_or_default(), s.rows[i].checked.is_some()));
    let is = |i: usize, check: &str, done: bool| how(i) == Some((check.to_string(), done));
    app.steps_begin(start, None, Some(1818), ids[..2].iter().copied());
    app.steps_turn(ids[0], Stamp::utc_now());
    app.steps_check_says(ids[0], "auto");
    c.check("a check of something else isn't this join's", is(0, "", false), how(0));
    app.steps_held(ids[0], Some("update"));
    c.check("held by Roblox's update", app.launch_steps_dto().is_some_and(|s| s.rows[0].note.as_deref() == Some("update")), "");
    app.steps_held(ids[0], None);
    app.steps_check_asked(ids[0]);
    c.check("being asked", is(0, "ask", false), how(0));
    app.steps_check_says(ids[0], "auto");
    c.check("solved by Bloxkeep: under way", is(0, "auto", false), how(0));
    app.steps_checked(ids[0], "solved");
    c.check("solved", is(0, "solved", true), how(0));
    app.steps_check_says(ids[0], "yours");
    c.check("a late word of it changes nothing", is(0, "solved", true), how(0));
    // Its window closed to be opened again: its way goes on with the next one.
    let l = open(1);
    app.steps_end(false);
    app.steps_client_ended(&l, None, &End::Reopen(GameTarget::new(1818, None, None, None)));
    c.check("closed to open again isn't an end", failed(1).is_none() && app.steps_goes_on(ids[1]) && app.launch_steps_dto().is_some_and(|s| s.rows[1].ticket.is_none()), failed(1));
    app.steps_check(Stamp::utc_now().plus_secs(100.0));
    c.check("it is waited for", failed(1).is_none(), failed(1));
    app.steps_signed_in(ids[1]);
    let l = Rc::new(PendingLaunch::new(ids[1], HashSet::new(), Stamp::utc_now(), Some(GameTarget::new(1818, None, None, None)), true, None));
    app.steps_started(&l);
    c.check("the window opened again is its own", !app.steps_goes_on(ids[1]) && app.steps_under_way(Stamp::utc_now()), "");
    app.steps_client_ended(&l, None, &End::Reopen(GameTarget::new(1818, None, None, None)));
    app.steps_check(Stamp::utc_now().plus_secs(200.0));
    c.check("never opened again: said closed", failed(1).as_deref() == Some("closed") && !app.steps_goes_on(ids[1]), failed(1));
    app.steps_begin(start, None, Some(1818), ids[2..3].iter().copied());
    c.check("one that ended doesn't", app.launch_steps_dto().is_some_and(|s| s.rows.len() == 1), "");
    // Between two accounts: the one that waits says what for.
    let real_read = app.rejoin.read_memory.borrow().clone();
    *app.rejoin.read_memory.borrow_mut() = Some(Rc::new(|| MemoryStatus { total_mb: 32768, available_mb: 20480, load_percent: 37, commit_limit_mb: 65536, commit_available_mb: 40960, page_file_room_mb: 0 }));
    app.steps_begin(start, None, Some(1818), ids[..3].iter().copied());
    app.steps_turn(ids[0], Stamp::utc_now());
    app.steps_turn(ids[1], Stamp::utc_now());
    app.steps_not_opened(ids[1], "Roblox says no.");
    let wait = || app.launch_steps_dto().and_then(|s| s.wait);
    c.check("nothing is waited for yet", wait().is_none(), wait());
    let began = Stamp::utc_now();
    let first = Account { id: ids[0], ..Default::default() };
    let (app2, next) = (app.clone(), vec![ids[1], ids[2]]);
    let waited = Rc::new(std::cell::Cell::new(false));
    let over = waited.clone();
    rt::spawn(async move {
        let _ = app2.wait_before_next_launch(&first, began, 2, next, &Cancel::new()).await;
        over.set(true);
    });
    rt::sleep(Duration::from_millis(300)).await;
    let w = wait().unwrap_or_default();
    c.check("the wait set between two accounts, with its end", w.why == "delay" && w.whole == 2 && w.until.is_some_and(|t| (t.secs_since(began) - 2.).abs() < 0.05), &w);
    c.check("…on the next one still to open, after the one before it", w.id == ids[2].to_string() && w.after == ids[0].to_string(), &w);
    while !waited.get() && Stamp::utc_now().secs_since(began) < 20. {
        rt::sleep(Duration::from_millis(50)).await;
    }
    c.check("…and it was kept", waited.get() && Stamp::utc_now().secs_since(began) >= 1.9, Stamp::utc_now().secs_since(began));
    // The window before it still opening once the wait is over.
    let slow = Rc::new(PendingLaunch::new(ids[0], HashSet::new(), Stamp::utc_now(), None, false, None));
    app.controller.pending.borrow_mut().push(slow);
    let (app2, first) = (app.clone(), Account { id: ids[0], ..Default::default() });
    let next = vec![ids[2]];
    let stop = Cancel::new();
    let ct = stop.clone();
    rt::spawn(async move {
        let _ = app2.wait_before_next_launch(&first, Stamp::utc_now(), 0, next, &ct).await;
    });
    rt::sleep(Duration::from_millis(400)).await;
    c.check("the window before it still opening", wait().is_some_and(|w| w.why == "window" && w.until.is_none()), wait());
    stop.cancel();
    app.controller.pending.borrow_mut().clear();
    rt::sleep(Duration::from_millis(300)).await;
    app.steps_wait(&[ids[2]], ids[0], "ram", None, 0);
    c.check("too little RAM for one more", wait().is_some_and(|w| w.why == "ram"), wait());
    app.steps_turn(ids[2], Stamp::utc_now());
    c.check("its turn ends the wait", wait().is_none(), wait());
    app.steps_wait(&[ids[2]], ids[0], "join", None, 0);
    app.steps_end(true);
    c.check("so does Stop", wait().is_none(), wait());
    *app.rejoin.read_memory.borrow_mut() = real_read;
}
