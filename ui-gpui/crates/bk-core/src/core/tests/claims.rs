// Tests/Bloxkeep.Tests/ClaimsSuite.cs: which Roblox window is which launch's. Each launch link has a browser tracker id
// of its own, which the client's command line carries: a window naming a launch's is that launch's whatever started
// first, one naming another isn't, and one naming none goes by the order of starts. The C# read command lines off
// stand-in processes (cmd, ping); starting those is skipped here. The windows handed to launches are made-up process ids,
// nothing of Roblox runs.
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::{Arc, Mutex},
};

use regex::Regex;

use super::{
    Checks,
    rejoin::{no_network, quiet_app, seed},
    unlock,
};
use crate::core::{
    app::{
        App,
        controller::{LaunchRef, PendingLaunch, start_error_text},
        schedule::ScheduledRun,
    },
    base::{Fail, Guid, Stamp, new_guid},
    game_target::GameTarget,
    models::Account,
    multi_instance,
    roblox_api::fail_of,
    roblox_launcher::build_launch_uri,
    roblox_log_watcher::{Tail, apply_text},
    roblox_processes,
};

const FIRST: &str = "111111111111";
const SECOND: &str = "222222222222";

fn launch(who: Guid, seconds_ago: f64, tracker: &str, preset: Option<Guid>) -> Rc<PendingLaunch> {
    let mut l = PendingLaunch::new(who, HashSet::new(), Stamp::utc_now().plus_secs(-seconds_ago), Some(GameTarget::new(1818, None, None, None)), false, preset);
    l.tracker = Some(tracker.to_string());
    Rc::new(l)
}

fn window(app: &App, who: Guid) -> i32 {
    app.controller.running.borrow().get(&who).map(|r| r.0).unwrap_or(0)
}

fn has(list: &[Rc<PendingLaunch>], l: &Rc<PendingLaunch>) -> bool {
    list.iter().any(|x| Rc::ptr_eq(x, l))
}

fn reset(app: &App) {
    app.controller.pending.borrow_mut().clear();
    app.launching.late.borrow_mut().clear();
    app.controller.running.borrow_mut().clear();
}

pub async fn run(c: &mut Checks, dir: &str) {
    let link = build_launch_uri("TICKET", Some(&GameTarget::new(1818, None, None, None)), Some(FIRST));
    c.check("a launch link names the browser tracker id it was given", link.contains(&format!("+browsertrackerid:{FIRST}")), link.replace("TICKET", "…"));
    let fresh = build_launch_uri("TICKET", None, None);
    c.check("…and a new one when none is given", Regex::new(r"\+browsertrackerid:\d{12}\+").unwrap().is_match(&fresh), ());

    for what in [
        "a client started with a launch link: its browser tracker id read from its command line",
        "…one started by Roblox's launcher of old (-b N) too",
        "…one naming none: none",
    ] {
        c.skip(what, "starts a program (stand-in processes: cmd waiting on ping)");
    }
    c.check("…a process that isn't there: not read", roblox_processes::launch_tracker_of(i32::MAX - 7, 1).is_none(), ());

    no_network();
    let (fa, fb) = (Account { username: "First".into(), user_id: 31, ..Default::default() }, Account { username: "Second".into(), user_id: 32, ..Default::default() });
    let (a, b) = (fa.id, fb.id);
    seed(vec![fa, fb]);
    let (app, heard) = quiet_app();
    unlock(&app).await;

    let updating = Rc::new(Cell::new(false));
    let claim = |windows: &[(i32, Option<&str>)]| {
        let map: HashMap<i32, Option<String>> = windows.iter().map(|(p, t)| (*p, t.map(str::to_string))).collect();
        let pids: HashSet<i32> = map.keys().copied().collect();
        let up = updating.clone();
        app.claim_windows(&pids, &|_| true, &|_| Vec::new(), &|pid| map.get(&pid).cloned().flatten(), &move |_| up.get(), Stamp::utc_now());
    };
    let pending_len = || app.controller.pending.borrow().len();

    let diagnostic_log = || std::fs::read_to_string(std::path::Path::new(dir).join("error.log")).unwrap_or_default();
    // Two accounts opening, each window naming its launch: each gets its own, whichever started first.
    app.controller.pending.borrow_mut().push(launch(a, 30.0, FIRST, None));
    app.controller.pending.borrow_mut().push(launch(b, 10.0, SECOND, None));
    claim(&[(1001, Some(FIRST)), (1002, Some(SECOND))]);
    c.check(
        "two launches, each window naming its own: each account gets its window",
        window(&app, a) == 1001 && window(&app, b) == 1002,
        format!("{} {}", window(&app, a), window(&app, b)),
    );
    let report = diagnostic_log();
    c.check(
        "window diagnostics bind each PID to its account, without the launch trackers",
        report.contains(&format!("account {} pid=1001 window=opened rejoin=false", &a.to_string()[..8]))
            && report.contains(&format!("account {} pid=1002 window=opened rejoin=false", &b.to_string()[..8]))
            && !report.contains(FIRST) && !report.contains(SECOND),
        (),
    );
    // A launch past its wait and the next account's still opening: the window that comes, naming the first, is the first's.
    reset(&app);
    app.launching.late.borrow_mut().push(launch(a, 150.0, FIRST, None));
    app.controller.pending.borrow_mut().push(launch(b, 10.0, SECOND, None));
    claim(&[(1003, Some(FIRST))]);
    c.check(
        "a late launch's window, the next account still opening: the late one's, not the next account's",
        window(&app, a) == 1003 && window(&app, b) == 0 && pending_len() == 1,
        format!("{} {}", window(&app, a), window(&app, b)),
    );
    // A window the person opened from the website (its tracker id is the browser's): no launch's.
    reset(&app);
    app.controller.pending.borrow_mut().push(launch(b, 10.0, SECOND, None));
    claim(&[(1004, Some("999999999999"))]);
    c.check(
        "a window naming another tracker id (the person's own, from the website): not taken for a launch's",
        window(&app, b) == 0 && pending_len() == 1,
        window(&app, b),
    );
    app.launching.late.borrow_mut().push(launch(a, 150.0, FIRST, None));
    claim(&[(1004, Some("999999999999"))]);
    c.check("…nor for a late one's", window(&app, a) == 0, window(&app, a));
    // A command line naming none, or not read: the order of starts, as before.
    reset(&app);
    app.controller.pending.borrow_mut().push(launch(b, 10.0, SECOND, None));
    claim(&[(1005, Some(""))]);
    c.check("a window naming no tracker id: taken by the order of starts, as before", window(&app, b) == 1005, window(&app, b));
    reset(&app);
    app.controller.pending.borrow_mut().push(launch(b, 10.0, SECOND, None));
    claim(&[(1006, None)]);
    c.check("…and one whose command line can't be read", window(&app, b) == 1006, window(&app, b));
    // Roblox's notification-area copy left running as the launch started (other windows open): its client hands the start
    // to it, and the copy's window is the launch's though it ran before it (a run on Roblox 0.749, 2026-12-03).
    reset(&app);
    let via_tray = |tray_copies: Vec<i32>| {
        let mut l = PendingLaunch::new(b, HashSet::from([2001, 2002]), Stamp::utc_now().plus_secs(-10.0), Some(GameTarget::new(1818, None, None, None)), false, None);
        l.tracker = Some(SECOND.to_string());
        l.tray_copies = tray_copies;
        Rc::new(l)
    };
    app.controller.pending.borrow_mut().push(via_tray(vec![2001]));
    claim(&[(2001, Some("")), (2002, Some(""))]);
    c.check("a tray copy left running as the launch started takes it: its window is the launch's (fails on the old code)", window(&app, b) == 2001, window(&app, b));
    reset(&app);
    app.controller.pending.borrow_mut().push(via_tray(Vec::new()));
    claim(&[(2001, Some("")), (2002, Some(""))]);
    c.check("…a window that ran before it, no tray copy of its: not the launch's", window(&app, b) == 0 && pending_len() == 1, window(&app, b));
    reset(&app);
    app.launching.late.borrow_mut().push(via_tray(vec![2002]));
    claim(&[(2002, Some(""))]);
    c.check("…a late launch takes its tray copy's window too", window(&app, b) == 2002, window(&app, b));

    // Ending a tray copy while another Roblox runs leaves Roblox's record of where a start goes naming a window that is
    // gone, and every start after it crashes (error 1400): ended only with every other Roblox.
    c.check("a tray copy alone: may be ended", roblox_processes::tray_copy_may_end(7, &[7], &[]), ());
    c.check("…with an account's window open: left (fails on the old code)", !roblox_processes::tray_copy_may_end(7, &[7, 8], &[]), ());
    c.check("…two tray copies and nothing else, ended together: may be", roblox_processes::tray_copy_may_end(7, &[7, 9], &[7, 9]), ());
    c.check("…a closed window's copy while that window is closing with every other one (Close all): may be", roblox_processes::tray_copy_may_end(7, &[7, 8], &[8, 7]), ());
    c.check("…while a window not being closed runs: left", !roblox_processes::tray_copy_may_end(7, &[7, 8, 10], &[8, 7]), ());

    // The client's own words: handed to the copy and quit (the copy opens the window), or crashed handing it.
    let said = |lines: &[&str]| crate::core::app::roblox_words::handed_to_tray_by(&lines.iter().map(|l| l.to_string()).collect::<Vec<_>>());
    c.check(
        "a client that handed its start to the tray copy and quit: handed over",
        said(&["[FLog::Output] NoReload Detector: warm start adjustment: 212", "[FLog::Output] NoReload Detector: WebPlay NoReload with Tray only!"]),
        (),
    );
    c.check(
        "…one that crashed handing it (the copy's window gone): not",
        !said(&[
            "[FLog::Output] NoReload Detector: WebPlay NoReload with Tray only!",
            r"[LOGCHANNELS + 1] RBXCRASH: UnhandledException (class wil::ResultException B:\Client\WindowsClient\SingleInstanceGuard.cpp(146)",
        ]),
        (),
    );
    c.check("…one that said nothing of it: not", !said(&["[FLog::Network] Sending disconnect with reason: 277"]), ());
    reset(&app);

    // An outdated client hands its launch to Roblox's updater and quits; the updated client comes a while later.
    let handed = launch(b, 20.0, SECOND, None);
    app.controller.pending.borrow_mut().push(handed.clone());
    app.controller.pending_seen_alive.borrow_mut().insert(LaunchRef(handed.clone()), Stamp::utc_now().plus_secs(-10.0));
    updating.set(true);
    claim(&[]);
    c.check(
        "every client of a launch quit, Roblox's updater started since: still waited for",
        has(&app.controller.pending.borrow(), &handed),
        pending_len(),
    );
    updating.set(false);
    app.controller.pending_seen_alive.borrow_mut().insert(LaunchRef(handed.clone()), Stamp::utc_now().plus_secs(-10.0));
    claim(&[]);
    c.check("…without it: no longer waited for, as before", !has(&app.controller.pending.borrow(), &handed), pending_len());
    reset(&app);

    // Why Roblox wouldn't start, as the person reads it.
    c.skip(".NET's message for a start that failed names the program (the link, when Windows opens one)", "starts a program (a missing one, to get Windows' error)");
    // What a start that failed gives here (roblox_launcher: the spawn's io error as a Win32Exception), without starting anything.
    let ticketed = format!("{dir}\\gameinfo_SECRET-TICKET.exe");
    // Worded as .NET's (the program named) so the check still means something: the spawn's own text doesn't name it.
    let failed = fail_of(
        "Win32Exception",
        format!("An error occurred trying to start process '{ticketed}' with working directory 'C:\\'. {}", std::io::Error::from_raw_os_error(2)),
    );
    let said = start_error_text(&failed);
    c.check("…never shown: a sentence of Bloxkeep's with Windows' error number", !said.contains("SECRET") && said.contains("(error 2)"), &said);
    let link_named = build_launch_uri("SECRET-TICKET", Some(&GameTarget::new(1818, None, None, None)), None);
    let shell_failed = fail_of(
        "Win32Exception",
        format!("An error occurred trying to start process '{link_named}' with working directory 'C:\\'. No application is associated."),
    );
    let said = start_error_text(&shell_failed);
    c.check("…nor the link Windows was asked to open", !said.contains("SECRET"), &said);
    // A real start of a program that isn't there, as the launcher starts one (Command::spawn, its error kept).
    match std::process::Command::new(&ticketed).spawn() {
        Ok(mut child) => {
            let _ = child.kill();
            c.check("a program that isn't there doesn't start", false, ());
        }
        Err(e) => {
            let said = start_error_text(&fail_of("Win32Exception", e));
            c.check("…a real failed start: a sentence of Bloxkeep's with Windows' error number", !said.contains("SECRET") && said.contains("(error 2)"), &said);
        }
    }
    // No program for the roblox-player: link (ShellExecute's SE_ERR_NOASSOC): Windows' number, as .NET's Win32Exception.
    let said = start_error_text(&fail_of("Win32Exception", std::io::Error::from_raw_os_error(1155)));
    c.check("no program opens the link: Windows' error number, not a raw text", said == crate::core::l::f("Windows couldn't start Roblox (error {0}).", &[&1155]), &said);
    let not_installed = Fail::user("Bloxstrap is not installed.");
    let said = start_error_text(&not_installed);
    c.check("Bloxkeep's own sentence (a launcher not installed) is shown as it is", said == "Bloxstrap is not installed.", &said);
    c.check("…a ticket in one hidden all the same", !start_error_text(&Fail::user(format!("gone: {link_named}"))).contains("SECRET"), ());

    // A launch handed to Roblox's updater and past its 2 minutes, the updater still downloading: still waited for.
    let handed_over = |l: &Rc<PendingLaunch>| app.launching.handed_over.borrow().iter().any(|(x, _)| Rc::ptr_eq(x, l));
    let expire = |up: bool| {
        app.expire_pending(Stamp::utc_now(), &move |_| up);
    };
    let slow = launch(b, 150.0, SECOND, None);
    app.controller.pending.borrow_mut().push(slow.clone());
    app.launching.handed_over.borrow_mut().push((slow.clone(), (4242, None)));
    expire(true);
    c.check(
        "handed to Roblox's updater, past 2 minutes, the updater still at it: still waited for",
        has(&app.controller.pending.borrow(), &slow) && handed_over(&slow),
        (),
    );
    expire(false);
    c.check(
        "…once the updater is done without a window: no longer waited for, as before",
        !has(&app.controller.pending.borrow(), &slow) && !handed_over(&slow),
        (),
    );
    let stuck = launch(b, 60.0 * 8.0, SECOND, None);
    app.controller.pending.borrow_mut().push(stuck.clone());
    app.launching.handed_over.borrow_mut().push((stuck.clone(), (4242, None)));
    expire(true);
    c.check("…nor for ever: past 7 minutes, given up whatever the updater does", !has(&app.controller.pending.borrow(), &stuck), ());
    reset(&app);

    // Held on Roblox's human check, solved in its window: Roblox closes it and opens one itself, minutes after the start.
    const CHECK: &str = r#"2026-12-17T06:08:37.212Z,3.212799,8c50,12 [DFLog::HttpTraceError] HttpResponse(#18 0x18404155bf8) time:379.0ms (net:378.9ms timeInRetryQueue:0.0ms)status:403  bodySize:82 url:{ "https://gamejoin.roblox.com/v1/join-game" } ip:128.116.97.3 external:0 numberOfTimesRetried:0 challengedByGcs"#;
    let log_of = |pid: i32, lines: &[&str]| {
        let mut tail = Tail::new("stand-in.log".into(), pid);
        apply_text(&mut tail, &(lines.join("\n") + "\n"));
        app.controller.logs.borrow_mut().tails.insert(pid, tail);
    };
    let joined = |user: i64| format!("2026-12-17T06:09:33.195Z,3.195143,34b8,6 [FLog::GameJoinLoadTime] Report game_join_loadtime: placeid:1818, join_time:1.2, universeid:9, referral_page:RequestGame, sid:b7b8b8e7-5ce4-470b-acd6-1d78d112fe42, clienttime:1.2, userid:{user},");
    let client = |pid: i32, ago: f64| roblox_processes::PlayerProcess { pid, created: crate::core::win_kit::stamp_to_filetime(Stamp::utc_now().plus_secs(-ago)), ..Default::default() };
    let failed = || app.launch_steps_dto().and_then(|s| s.rows[0].failed.clone());
    // What the process check does with a window that ended on the check (track_processes).
    let ends_on_check = |l: &Rc<PendingLaunch>, players: &[roblox_processes::PlayerProcess]| {
        reset(&app);
        app.launching.handed_over.borrow_mut().clear();
        app.steps_begin(Stamp::utc_now(), None, Some(1818), [a].into_iter());
        app.steps_turn(a, Stamp::utc_now());
        app.steps_started(l);
        app.controller.pending.borrow_mut().push(l.clone());
        app.launching.handed_over.borrow_mut().push((l.clone(), (6001, None)));
        app.controller.pending_seen_alive.borrow_mut().insert(LaunchRef(l.clone()), Stamp::utc_now());
        app.wait_opens_itself(l, players, Stamp::utc_now());
    };
    let seen_ago = |l: &Rc<PendingLaunch>, ago: f64| {
        app.controller.pending_seen_alive.borrow_mut().insert(LaunchRef(l.clone()), Stamp::utc_now().plus_secs(-ago));
    };
    log_of(6001, &["2026-12-17T06:08:36.000Z,2.0,484c,6 [FLog::SingleSurfaceApp] launchUGCGameInternal", CHECK]);
    c.check("a window held on Roblox's human check is known as one", app.held_on_check(6001) && !app.held_on_check(6002), ());
    let l = launch(a, 300.0, FIRST, None);
    ends_on_check(&l, &[client(6009, 900.0)]);
    seen_ago(&l, 10.0);
    claim(&[(6009, Some(""))]);
    expire(false);
    c.check("held on the check for minutes, its window ended: the one Roblox opens itself is waited for", has(&app.controller.pending.borrow(), &l) && failed().is_none(), failed());
    c.check("…a window open since before is not taken for it", window(&app, a) == 0, window(&app, a));
    claim(&[(6009, Some("")), (6002, Some(FIRST))]);
    c.check("…its new window is the account's, and the form goes on", window(&app, a) == 6002 && failed().is_none() && !app.rejoin.check_held.borrow().iter().any(|x| Rc::ptr_eq(x, &l)), window(&app, a));
    // Under a tracker id of its own: told by who joined in it.
    let l = launch(a, 300.0, FIRST, None);
    ends_on_check(&l, &[]);
    log_of(6003, &[&joined(32)]);
    claim(&[(6003, Some("999999999999"))]);
    c.check("…another account's window is not taken", window(&app, a) == 0, window(&app, a));
    claim(&[(6003, Some(""))]);
    c.check("…nor one naming no tracker id", window(&app, a) == 0, window(&app, a));
    log_of(6004, &[&joined(31)]);
    claim(&[(6004, Some("999999999999"))]);
    c.check("…the account's own is, whatever its tracker id", window(&app, a) == 6004 && failed().is_none(), window(&app, a));
    // Already there as the held one ended: what its log said since its own start counts.
    let l = launch(a, 300.0, FIRST, None);
    ends_on_check(&l, &[client(6005, 6.0)]);
    let since = Stamp::utc_now().secs_since(l.started_at.get());
    c.check("…started before the held one ended: counted from its own start", (5.0..8.0).contains(&since), since);
    // None came: the end counts, and the account waits for Roblox to let it in.
    app.update_account(a, |x| { x.auto_rejoin = true; x.cookie = "c".into(); });
    let l = launch(a, 300.0, FIRST, None);
    ends_on_check(&l, &[]);
    seen_ago(&l, 16.0);
    claim(&[]);
    c.check("…none came: said closed, and the account waits for Roblox's check", failed().as_deref() == Some("closed") && !has(&app.controller.pending.borrow(), &l) && app.rejoin.check_waits.borrow().contains_key(&a), failed());
    // Later than that: no second window is opened for it, and the form follows it in once it says whose it is.
    let owner = app.find_account(a).expect("seeded");
    let at = Stamp::utc_now();
    *app.processes.last_players.borrow_mut() = Some((vec![client(6006, 1.0)], at));
    c.check("a client that came later, not yet known: it may be the account's", app.may_have_opened_itself(&owner, at, at), ());
    log_of(6006, &[&joined(32)]);
    c.check("…another account's is not", !app.may_have_opened_itself(&owner, at, at), ());
    *app.processes.last_players.borrow_mut() = Some((vec![client(6007, 600.0)], at));
    c.check("…nor one from long before", !app.may_have_opened_itself(&owner, at, at), ());
    log_of(6008, &[&joined(31)]);
    let adopted = app.adopt_windows_opened_elsewhere(&[client(6008, 3.0)]);
    c.check("…once it joined it is the account's, and the form follows it", adopted && window(&app, a) == 6008 && failed().is_none(), failed());
    *app.processes.last_players.borrow_mut() = None;
    app.rejoin.check_waits.borrow_mut().clear();
    app.controller.logs.borrow_mut().tails.clear();
    app.launching.handed_over.borrow_mut().clear();
    reset(&app);

    // Which client handed its launch to the updater, by its log.
    const UPDATE_START: &str = r#"2026-10-30T04:53:44.774Z,0.774840,9b3c,6,Info [FLog::UpdateController] Update thread: start ""C:\Users\A\AppData\Local\Roblox\Versions\version-1\RobloxPlayerInstaller.exe" roblox-player:1+launchmode:play+gameinfo:TICKET+launchtime:1+browsertrackerid:111111111111""#;
    const BACKGROUND: &str = "2026-10-30T04:53:44.770Z,0.770000,9b3c,6,Info [FLog::UpdateController] Update mode is chosen as BACKGROUND. Telemetry sent";
    const REQUIRED: &str = "2026-10-30T04:53:44.691Z,0.691337,54a0,6,Info [FLog::UpdateController] Update check thread: updateRequired TRUE";
    const GAME_START: &str = "2026-10-30T04:53:46.342Z,2.342439,956c,6 [FLog::SingleSurfaceApp] launchUGCGameInternal";
    let follow = |pid: i32, lines: &[&str]| {
        let mut tail = Tail::new("stand-in.log".into(), pid);
        apply_text(&mut tail, &(lines.join("\n") + "\n"));
        app.controller.logs.borrow_mut().tails.insert(pid, tail);
    };
    follow(5001, &[REQUIRED, UPDATE_START]);
    follow(5002, &[REQUIRED, BACKGROUND, UPDATE_START, GAME_START]);
    follow(5003, &[GAME_START]);
    let hand_off = |pid: i32| app.controller.logs.borrow().update_hand_off_at(pid);
    c.check(
        "a client that started Roblox's updater in the foreground handed its launch to it",
        hand_off(5001).is_some() && app.may_have_handed_to_updater(5001),
        (),
    );
    {
        use crate::core::prefs;
        const NOT_REQUIRED: &str = "2026-10-30T04:53:44.691Z,0.691337,54a0,6,Info [FLog::UpdateController] Update check thread: updateRequired FALSE";
        const NO_UPDATER: &str = "2026-10-30T04:53:44.690Z,0.690337,54a0,6,Info [FLog::UpdateController] Updater not found. Skipping update";
        let needs = |pid: i32| app.controller.logs.borrow().update_required_of(pid);
        follow(5010, &[NOT_REQUIRED]);
        follow(5011, &[NO_UPDATER, NOT_REQUIRED]);
        c.check("a client's word on the update: needed, not needed", needs(5001) == Some(true) && needs(5010) == Some(false), (needs(5001), needs(5010)));
        c.check("…one with no updater beside it says nothing of this PC's update", needs(5011).is_none(), needs(5011));
        c.check("…nor one that hasn't said, or whose log isn't followed", needs(5003).is_none() && needs(5012).is_none(), ());

        // Roblox's live build, not given to this PC yet: known from the first window's word, before it is in any game.
        let build = |v: &str, f: &str| crate::core::roblox_installs::ClientVersion { version: v.into(), folder: f.into(), ..Default::default() };
        let live = build("0.745.0.100", "version-1111111111111111");
        let old = build("0.744.0.100", "version-2222222222222222");
        let now = Stamp::utc_now();
        let player = |pid: i32, ago: f64| crate::core::roblox_processes::PlayerProcess {
            pid,
            created: crate::core::win_kit::stamp_to_filetime(now.plus_secs(-ago)),
            ..Default::default()
        };
        let before = app.updates.latest_roblox.borrow().clone();
        *app.updates.latest_roblox.borrow_mut() = Some(live.clone());
        let probe = |pid: i32| {
            app.roblox_updates.rollout_probes.borrow_mut().insert(pid, live.folder.clone());
            app.roblox_updates.client_builds.borrow_mut().insert(pid, Some(old.clone()));
        };
        prefs::lock().roblox_not_here = None;
        probe(5012);
        c.check("the window before hasn't said yet: the next launch waits for it", app.rollout_unsaid(&live, &[player(5012, 2.0)], now), ());
        c.check("…not past 20 s", !app.rollout_unsaid(&live, &[player(5012, 21.0)], now), ());
        c.check("…nor for a window that wasn't started for that build", {
            app.roblox_updates.client_builds.borrow_mut().insert(5013, Some(live.clone()));
            !app.rollout_unsaid(&live, &[player(5013, 2.0)], now)
        }, ());
        app.roblox_updates.rollout_probes.borrow_mut().clear();
        probe(5001);
        c.check("…nor one that said it needs the update", !app.rollout_unsaid(&live, &[player(5001, 2.0)], now), ());
        app.note_client_builds(&[player(5001, 2.0)]);
        c.check("needs the update: launches beside it are still held for it", !app.live_not_here(&live), ());
        app.roblox_updates.rollout_probes.borrow_mut().clear();
        probe(5010);
        app.note_client_builds(&[player(5010, 2.0)]);
        c.check("needs none, still on its home screen: the build isn't this PC's yet, nothing held for it", app.live_not_here(&live), ());
        prefs::load();
        c.check("…still known after Bloxkeep starts again", app.live_not_here(&live), prefs::lock().roblox_not_here.clone());
        c.check("…another build released: asked anew", !app.live_not_here(&build("0.746.0.100", "version-3333333333333333")), ());
        prefs::lock().roblox_not_here = Some((live.folder.clone(), now.plus_secs(-31.0 * 60.0)));
        c.check("…and after half an hour", !app.live_not_here(&live), ());
        probe(5010);
        app.note_client_builds(&[player(5010, 2.0)]);
        c.check("…seen again then: known again", app.live_not_here(&live), ());
        prefs::lock().roblox_not_here = None;
        prefs::save();
        app.roblox_updates.rollout_probes.borrow_mut().clear();
        app.roblox_updates.client_builds.borrow_mut().clear();
        *app.updates.latest_roblox.borrow_mut() = before;
    }
    let state = app.controller.logs.borrow().state_of(5002);
    c.check(
        "…one updating in the background didn't: it went on into its game",
        hand_off(5002).is_none() && !app.may_have_handed_to_updater(5002) && state.as_ref().is_some_and(|s| s.status == "joining"),
        &state,
    );
    c.check("…nor one that started no update", hand_off(5003).is_none() && !app.may_have_handed_to_updater(5003), ());
    c.check("…one whose log isn't found yet (it quit within a second or two) may have", app.may_have_handed_to_updater(5004), ());
    app.controller.logs.borrow_mut().tails.clear();

    // Roblox's notification-area copy held the name Multi-Roblox takes: once it is ended with no Roblox left, the name is
    // taken before the launch's client can; with a Roblox still running it can't be.
    let _ = app.vault_mut(|d| d.settings.multi_instance = true);
    let was_armed = multi_instance::armed();
    multi_instance::disable();
    app.arm_multi_if_free(&[4242]);
    c.check("a Roblox still running: Multi-Roblox not taken", !multi_instance::armed(), ());
    // Taken only with no Roblox on this PC (a real one holds the name: nothing to check then), and let go at once.
    if roblox_processes::get_player_pids().is_empty() {
        app.arm_multi_if_free(&[]);
        let taken = multi_instance::armed();
        multi_instance::disable();
        c.check("…none left: taken at once", taken, ());
    }
    multi_instance::disable();
    let _ = app.vault_mut(|d| d.settings.multi_instance = false);
    if was_armed {
        multi_instance::enable();
    }

    // Opened again after Close all: the earlier launch still awaited late leaves the launches to close as well.
    let late_one = launch(a, 150.0, FIRST, None);
    let closing = launch(a, 5.0, FIRST, None);
    app.launching.late.borrow_mut().push(late_one.clone());
    app.controller.close_when_claimed.borrow_mut().insert(LaunchRef(late_one.clone()));
    app.controller.pending.borrow_mut().push(closing.clone());
    app.controller.close_when_claimed.borrow_mut().insert(LaunchRef(closing.clone()));
    app.forget_late(a);
    c.check(
        "opened again: the earlier late launch is forgotten, from the launches to close too",
        !has(&app.launching.late.borrow(), &late_one) && !app.controller.close_when_claimed.borrow().contains(&LaunchRef(late_one.clone())),
        (),
    );
    c.check("…one still opening, to be closed, isn't", app.controller.close_when_claimed.borrow().contains(&LaunchRef(closing.clone())), ());
    app.controller.close_when_claimed.borrow_mut().clear();
    reset(&app);

    // Closed while its window is late: the window that comes later is closed as it is claimed.
    let closed_pids: Arc<Mutex<Vec<i32>>> = Arc::new(Mutex::new(Vec::new()));
    let real_close = app.close_desk.close_hook.borrow().clone();
    {
        let closed = closed_pids.clone();
        *app.close_desk.close_hook.borrow_mut() = Some(Rc::new(move |pid, _| closed.lock().unwrap().push(pid)));
    }
    let closed_now = || closed_pids.lock().unwrap().clone();
    app.launching.late.borrow_mut().push(launch(a, 150.0, FIRST, None));
    app.handle("closeAccounts", &serde_json::json!({"ids":[a],"unused":"PRIVATE-ARGUMENT"})).await.unwrap();
    claim(&[(1010, Some(FIRST))]);
    let report = diagnostic_log();
    c.check(
        "closing a pending launch records the UI command, pending count and late arrival without claiming an exit",
        report.contains("Roblox UI action=closeAccounts") && report.contains("pid=none force=false pending=1")
            && report.contains("pid=1010 window=late-close-requested") && !report.contains("pid=1010 exit=") && !report.contains("PRIVATE-ARGUMENT"),
        (),
    );
    c.check(
        "Close on an account whose window is late: that window is closed once it comes, not kept",
        window(&app, a) == 0 && closed_now().contains(&1010),
        format!("{} closed {:?}", window(&app, a), closed_now()),
    );
    reset(&app);
    app.controller.close_when_claimed.borrow_mut().clear();

    let preset_id = new_guid();
    app.launching.late.borrow_mut().push(launch(a, 150.0, FIRST, Some(preset_id)));
    let preset_windows = app.preset_windows(preset_id);
    c.check("…a preset whose window is late counts it as open, so its Close is offered", preset_windows.contains(&a), preset_windows.len());
    let vault_path = app.controller.vault.borrow().as_ref().map(|v| v.file_path().to_string_lossy().into_owned()).unwrap_or_default();
    let run = ScheduledRun::new(preset_id, vault_path, "Night farm".into(), vec![a]);
    app.schedule.scheduled_runs.borrow_mut().push(run.clone());
    app.stop_scheduled_run(run);
    claim(&[(1011, Some(FIRST))]);
    c.check(
        "…its scheduled stop too: the late window is closed once it comes",
        window(&app, a) == 0 && closed_now().contains(&1011),
        format!("{} closed {:?}", window(&app, a), closed_now()),
    );
    *app.close_desk.close_hook.borrow_mut() = real_close;
    app.controller.close_when_claimed.borrow_mut().clear();
    reset(&app);

    // A rejoin whose client quit before its window: tried again, as a drop in game is, for as long as auto-rejoin is on.
    app.update_account(a, |x| x.auto_rejoin = true);
    let rejoin = |tries: i32| {
        let mut l = PendingLaunch::new(a, HashSet::new(), Stamp::utc_now().plus_secs(-20.0), Some(GameTarget::new(1818, None, None, None)), true, None);
        l.open_retries = tries;
        let l = Rc::new(l);
        app.controller.pending.borrow_mut().push(l.clone());
        app.controller.pending_seen_alive.borrow_mut().insert(LaunchRef(l), Stamp::utc_now().plus_secs(-10.0));
    };
    rejoin(0);
    claim(&[]);
    let (len, tries, due) = {
        let q = app.controller.rejoin_queue.borrow();
        (q.len(), q.first().map(|r| r.open_retries), q.first().map(|r| r.due))
    };
    c.check(
        "a rejoin whose client quit before its window: tried again 10 s on",
        len == 1 && tries == Some(1) && due.is_some_and(|d| d > Stamp::utc_now().plus_secs(5.0) && d < Stamp::utc_now().plus_secs(15.0)),
        len,
    );
    app.handle("cancelRejoin", &serde_json::json!({"id":a})).await.unwrap();
    let report = diagnostic_log();
    c.check(
        "the failed start, retry delay and cancellation of that queued attempt are traceable",
        report.contains("opened no window; try 2 in 10 s") && report.contains("Roblox UI action=cancelRejoin")
            && report.contains("cancelled by hand, queued-removed=1 rejoin-interrupted=false") && app.controller.rejoin_queue.borrow().is_empty(),
        (),
    );
    rejoin(1);
    claim(&[]);
    {
        let q = app.controller.rejoin_queue.borrow();
        let now = Stamp::utc_now();
        c.check(
            "the next failed start queues try 3 in 30 s and logs the same delay",
            q.len() == 1 && q[0].open_retries == 2 && q[0].due > now.plus_secs(25.0) && q[0].due < now.plus_secs(35.0)
                && diagnostic_log().contains("opened no window; try 3 in 30 s"),
            q.len(),
        );
    }
    app.controller.rejoin_queue.borrow_mut().clear();
    rejoin(3);
    claim(&[]);
    let (len, tries, due) = {
        let q = app.controller.rejoin_queue.borrow();
        (q.len(), q.first().map(|r| r.open_retries), q.first().map(|r| r.due))
    };
    c.check(
        "…after four tries it still goes again, two minutes on: there is no last try while auto-rejoin is on",
        len == 1 && tries == Some(4) && due.is_some_and(|d| d > Stamp::utc_now().plus_secs(100.0)) && pending_len() == 0,
        format!("{len} queued, tries {tries:?}"),
    );
    app.controller.rejoin_queue.borrow_mut().clear();
    rejoin(9);
    claim(&[]);
    let due = app.controller.rejoin_queue.borrow().first().map(|r| r.due);
    c.check(
        "…and from then on every five minutes",
        due.is_some_and(|d| d > Stamp::utc_now().plus_secs(280.0) && d < Stamp::utc_now().plus_secs(310.0)),
        due.is_some(),
    );
    app.controller.rejoin_queue.borrow_mut().clear();
    app.update_account(a, |x| x.auto_rejoin = false);
    rejoin(0);
    claim(&[]);
    let len = app.controller.rejoin_queue.borrow().len();
    c.check("…nor with auto-rejoin off", len == 0, len);
    reset(&app);
    app.controller.rejoin_queue.borrow_mut().clear();

    // A launch by hand whose client quit before its window: said. "Opened 1 account." was the last word with no window
    // to show for it.
    let by_hand = |closing: bool| {
        let l = launch(a, 20.0, FIRST, None);
        app.controller.pending.borrow_mut().push(l.clone());
        app.controller.pending_seen_alive.borrow_mut().insert(LaunchRef(l.clone()), Stamp::utc_now().plus_secs(-10.0));
        if closing {
            app.controller.close_when_claimed.borrow_mut().insert(LaunchRef(l));
        }
    };
    let quit_said = || heard.borrow().iter().filter(|line| line.contains("\"toast\"") && line.contains("First: Roblox closed before its window opened")).count();
    let before = quit_said();
    by_hand(false);
    claim(&[]);
    c.check("a launch by hand whose client quit before its window: said, and no longer waited for", quit_said() == before + 1 && pending_len() == 0, quit_said() - before);
    by_hand(true);
    claim(&[]);
    c.check("…one Close was pressed on meanwhile: not said", quit_said() == before + 1 && pending_len() == 0, quit_said() - before);
    app.controller.close_when_claimed.borrow_mut().clear();
    reset(&app);

    // Roblox's updater read from Windows' process list: the C# started a stand-in under its name (ping, copied).
    for what in [
        "Roblox's updater running, started after the launch: seen",
        "…one started before the launch isn't this launch's",
        "…and once it has quit, none",
    ] {
        c.skip(what, "starts a program (a copy of ping named RobloxPlayerInstaller.exe)");
    }
}
