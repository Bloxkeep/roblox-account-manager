// A Roblox client that ends as it starts (app/launching.rs claim_windows, app/own_builds.rs own_build_quit): held from
// its start, so its end is noticed and its exit code read though no look at the processes ever found it, and Bloxkeep's
// own builds left for Roblox's own install when they end so again and again. The clients are Windows' own programs
// (cmd.exe that exits with a code); the installs are files in the suite's folder. Nothing of Roblox runs.
use std::{
    collections::HashSet,
    os::windows::{io::AsHandle, process::CommandExt},
    path::Path,
    process::{Child, Command, Stdio},
    rc::Rc,
};

use super::{
    Checks,
    rejoin::{no_network, quiet_app, seed},
    unlock,
};
use crate::core::{
    app::{
        controller::PendingLaunch,
        launching::{UPDATE_HOLD_TEXT, is_update_hold},
    },
    base::{Cancel, Fail, Res, Stamp},
    game_target::GameTarget,
    models::Account,
    prefs, roblox_builds, roblox_exit, roblox_installs,
    roblox_launcher::{self, StartedClient},
    win_kit,
};

const FIRST: &str = "version-aaaaaaaaaaaaaaaa";
const NEXT: &str = "version-bbbbbbbbbbbbbbbb";
const OFFICIAL: &str = "version-cccccccccccccccc";

fn cmd(args: &[&str]) -> Child {
    Command::new("cmd.exe").args(args).creation_flags(0x0800_0000).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("cmd.exe starts")
}

/// Started, held as a launch holds its client, and over before anything looks.
fn ended(code: u32) -> StartedClient {
    let mut child = cmd(&["/c", &format!("exit {code}")]);
    let pid = child.id() as i32;
    let _ = child.wait();
    let created = roblox_exit::hold_started(pid, child.as_handle()).expect("held");
    StartedClient { pid, created }
}

fn put_client(folder: &Path, mark: &str) {
    std::fs::create_dir_all(folder).expect("build folder");
    for file in ["RobloxPlayerBeta.exe", "RobloxPlayerBeta.dll"] {
        std::fs::write(folder.join(file), b"stand-in").expect("client file");
    }
    std::fs::write(folder.join(mark), b"0.751.0.1").expect("mark");
}

pub async fn run(c: &mut Checks, dir: &str) {
    // The handle alone.
    let gone = ended(7);
    roblox_exit::keep_only(&HashSet::new());
    c.check("a client that ended before any look is still held", roblox_exit::ended_at(gone.pid).is_some(), ());
    let exit = roblox_exit::take(gone.pid);
    c.check("…and its exit code read", exit.as_ref().map(|e| e.code) == Some(7), &exit);
    let left = ended(3);
    roblox_exit::let_go(left.pid);
    roblox_exit::keep_only(&HashSet::new());
    c.check("no longer waited for: let go of as any other", roblox_exit::take(left.pid).is_none(), ());

    // The two ways a client is started, with a Windows program that shows nothing and ends at once.
    let quiet = format!("{}\\System32\\rundll32.exe", std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()));
    match win_kit::start_beside_shell(&quiet, &[], "", &[]) {
        Some(Ok((pid, created, process))) => {
            let held = roblox_exit::hold_started(pid as i32, process.as_handle());
            c.check("started under Explorer: held, with its own start time", held == Some(created), (held, created));
        }
        Some(Err(e)) => c.check("started under Explorer: held, with its own start time", false, e.to_string()),
        None => c.skip("started under Explorer: held, with its own start time", "no Explorer here"),
    }
    let by_shell = roblox_launcher::shell_start(&quiet, "").ok().flatten();
    c.check("started as Windows opens a link: held too", by_shell.is_some_and(|s| s.pid > 0 && s.created > 0), by_shell);

    // Bloxkeep's build and Roblox's own install, in the suite's folder.
    let local = Path::new(dir).join("local");
    let ours = local.join("Bloxkeep").join("Roblox");
    put_client(&ours.join(FIRST), roblox_builds::COMPLETE);
    roblox_installs::set_local(Some(local.to_string_lossy().into_owned()));
    no_network();
    let account = Account { username: "First".into(), user_id: 31, ..Default::default() };
    let a = account.id;
    seed(vec![account]);
    let (app, heard) = quiet_app();
    unlock(&app).await;
    let _ = app.update_account(a, |x| x.auto_rejoin = false);
    roblox_builds::turn_on();

    let error_log = || std::fs::read_to_string(Path::new(dir).join("error.log")).unwrap_or_default();
    let said = || heard.borrow().iter().filter(|line| line.contains("\"toast\"") && line.contains("First: Roblox closed before its window opened")).count();
    let waiting = || app.controller.pending.borrow().len();
    let start = |client: StartedClient, build: Option<&str>, before: &[i32]| {
        let l = Rc::new(PendingLaunch::new(a, before.iter().copied().collect(), Stamp::utc_now(), Some(GameTarget::new(1818, None, None, None)), false, None));
        app.launching.started.borrow_mut().push((l.clone(), (client, build.map(str::to_string))));
        app.controller.pending.borrow_mut().push(l);
    };
    // A look at the processes `later` seconds from now, with these clients running and none of them showing a window but `shown`.
    let look = |pids: &[i32], shown: Option<i32>, updating: bool, later: f64| {
        let pids: HashSet<i32> = pids.iter().copied().collect();
        app.claim_windows(&pids, &|p| Some(p) == shown, &|_| Vec::new(), &|_| Some(String::new()), &move |_| updating, Stamp::utc_now().plus_secs(later));
    };

    // Still running: waited for, whatever the look found.
    let mut running = cmd(&["/c", "ping -n 30 127.0.0.1"]);
    let created = roblox_exit::hold_started(running.id() as i32, running.as_handle()).expect("held");
    start(StartedClient { pid: running.id() as i32, created }, Some(FIRST), &[]);
    look(&[], None, false, 60.0);
    c.check("a client still running is waited for", waiting() == 1 && said() == 0, waiting());
    let _ = running.kill();
    let _ = running.wait();
    app.controller.pending.borrow_mut().clear();
    look(&[], None, false, 0.0);
    c.check("a launch no longer pending: its client is let go of", app.launching.started.borrow().is_empty(), ());

    // Ended at once, never seen: noticed 5 s on, not after two minutes.
    start(ended(9), Some(FIRST), &[]);
    look(&[], None, false, 1.0);
    c.check("ended a second ago: one it may have handed on to is still waited for", waiting() == 1, waiting());
    look(&[], None, true, 6.0);
    c.check("…and while Roblox's updater runs", waiting() == 1, waiting());
    look(&[], None, false, 12.0);
    c.check("never seen running: no longer waited for a few seconds on, and said", waiting() == 0 && said() == 1, (waiting(), said()));
    let mut told = false;
    for _ in 0..50 {
        told = error_log().contains("exit code 9, ended with a code of its own");
        if told {
            break;
        }
        crate::core::rt::sleep(std::time::Duration::from_millis(100)).await;
    }
    c.check("error.log has its exit code", told, ());

    // Bloxkeep's build ending so again and again.
    let own = || roblox_builds::applies_to("roblox");
    let quit = |build: Option<&str>, before: &[i32]| {
        start(ended(9), build, before);
        look(before, None, false, 6.0);
    };
    c.check("one such end: windows go on opening on Bloxkeep's build", own(), ());
    quit(Some(FIRST), &[]);
    c.check("Roblox's own install not here: nothing else to open on", own() && prefs::lock().own_build_fails.is_none(), ());
    put_client(&local.join("Roblox").join("Versions").join(OFFICIAL), "AppSettings.xml");
    app.own_build_opened();
    for _ in 0..3 {
        quit(Some(FIRST), &[4242]);
    }
    c.check("beside another Roblox: not held against the build", own(), prefs::lock().own_build_fails.clone());
    for _ in 0..3 {
        quit(None, &[]);
    }
    c.check("nor clients that weren't Bloxkeep's build", own(), prefs::lock().own_build_fails.clone());
    quit(Some(FIRST), &[]);
    c.check("the first in a row: still Bloxkeep's build", own(), ());
    quit(Some(FIRST), &[]);
    c.check(
        "the second in a row: Roblox's own install from now on",
        !own() && roblox_builds::fails_here() && roblox_builds::meant_for("roblox"),
        prefs::lock().own_build_fails.clone(),
    );
    c.check("error.log says so", error_log().contains(&format!("Bloxkeep's build {FIRST} ends as it starts on this PC (2 in a row)")), ());
    prefs::load();
    c.check("still so after Bloxkeep starts again", !own(), prefs::lock().own_build_fails.clone());

    // Another build: tried, and left at its first such end.
    put_client(&ours.join(NEXT), roblox_builds::COMPLETE);
    roblox_builds::set_wanted(NEXT, "0.752.0.1");
    c.check("another build is tried", own(), ());
    quit(Some(NEXT), &[]);
    c.check("…and left at once when it ends so too", !own() && prefs::lock().own_build_fails.as_deref() == Some(NEXT), prefs::lock().own_build_fails.clone());

    // A launch held because Roblox's own install would update: opened on Bloxkeep's build instead, where there is one.
    let own_hold = || Fail::User(crate::core::l::t(UPDATE_HOLD_TEXT));
    let held = |r: &Res<String>| matches!(r, Err(ex) if is_update_hold(ex));
    app.own_builds.asked_at.set(Some(Stamp::utc_now()));
    let none = app.instead_of_hold(a, own_hold(), false, &Cancel::new()).await;
    c.check("held for Roblox's update, Bloxkeep's builds end as they start here: still held", held(&none), &none);
    app.own_build_opened();
    app.own_builds.asked_at.set(Some(Stamp::utc_now()));
    let instead = app.instead_of_hold(a, own_hold(), false, &Cancel::new()).await;
    c.check("…else opened on Bloxkeep's build, not refused", instead.as_ref().is_ok_and(|p| p.contains(NEXT)), &instead);
    let launcher = Fail::User(crate::core::l::f(
        "{0} would update Roblox as this window opens, and that closes every Roblox window open. Close the other Roblox windows first, or use Close, update, reopen under Settings › Roblox version.",
        &[&"Bloxstrap"],
    ));
    let launchers = app.instead_of_hold(a, launcher, false, &Cancel::new()).await;
    c.check("…a launcher's own Roblox: still the launcher's, held", held(&launchers), &launchers);
    let other = app.instead_of_hold(a, Fail::User("Another reason.".into()), false, &Cancel::new()).await;
    c.check("…and any other reason stays that reason", matches!(&other, Err(Fail::User(m)) if m == "Another reason."), &other);

    // What is held at all, by the Roblox the option starts. (The stand-in files read as build 0.0.0.0.)
    {
        let account = app.find_account(a).expect("seeded");
        let live = |v: &str| Some(roblox_installs::ClientVersion { version: v.into(), folder: "version-eeeeeeeeeeeeeeee".into(), ..Default::default() });
        let strap = local.join("Bloxstrap");
        put_client(&strap.join("Versions").join("version-dddddddddddddddd"), "AppSettings.xml");
        std::fs::write(strap.join("Bloxstrap.exe"), b"stand-in").expect("launcher");
        let ask = |via: &str, open: usize| app.hold_for_roblox_update(&account, via, "", open);
        let goes = |r: &Res<Option<String>>| matches!(r, Ok(None));
        let holds = |r: &Res<Option<String>>| matches!(r, Err(ex) if is_update_hold(ex));
        *app.updates.latest_roblox.borrow_mut() = live("0.0.0.5");
        prefs::lock().roblox_not_here = None;
        c.check("Roblox's own install behind, no Roblox open: it updates first, nothing held", goes(&ask("roblox", 0)), ask("roblox", 0));
        c.check("…with Roblox open: held (and opened on Bloxkeep's build)", holds(&ask("roblox", 2)), ask("roblox", 2));
        prefs::lock().roblox_not_here = Some(("version-eeeeeeeeeeeeeeee".into(), Stamp::utc_now()));
        c.check("…the live build not given to this PC yet: not held", goes(&ask("roblox", 2)), ask("roblox", 2));
        prefs::lock().roblox_not_here = None;
        let straps = ask("bloxstrap", 2);
        c.check("a launcher's Roblox a build behind, Roblox open: opened as it is, no update, not held", matches!(&straps, Ok(Some(p)) if p.contains("Bloxstrap")), &straps);
        c.check("…no Roblox open: the launcher updates it", goes(&ask("bloxstrap", 0)), ());
        *app.updates.latest_roblox.borrow_mut() = live("0.5.0.0");
        c.check("…too old for Roblox's servers: held, said why", holds(&ask("bloxstrap", 2)), ask("bloxstrap", 2));
        *app.updates.latest_roblox.borrow_mut() = None;
        c.check("the live build not known: nothing held", goes(&ask("roblox", 2)) && goes(&ask("bloxstrap", 2)), ());
        let _ = std::fs::remove_dir_all(&strap);
    }

    // A window of Bloxkeep's build that does come up.
    let mut up = cmd(&["/c", "ping -n 30 127.0.0.1"]);
    let pid = up.id() as i32;
    let created = roblox_exit::hold_started(pid, up.as_handle()).expect("held");
    start(StartedClient { pid, created }, Some(NEXT), &[]);
    look(&[pid], Some(pid), false, 1.0);
    c.check("a window of Bloxkeep's build came up: those are used again", own() && prefs::lock().own_build_fails.is_none(), prefs::lock().own_build_fails.clone());
    let _ = up.kill();
    let _ = up.wait();
    roblox_builds::turn_off();
    roblox_installs::set_local(None);
}
