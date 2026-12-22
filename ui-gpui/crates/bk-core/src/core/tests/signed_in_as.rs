// A window Bloxkeep opened that joined its game signed in as another account (app/signed_in_as.rs): Roblox's join report
// names who joined. That window is closed and opened again with a new ticket, once; the window of the account it was
// signed in as, which Roblox threw out of its game (273), is opened again too. A second time within the retry span it is
// closed and said, not opened again. A window that joined as its own account is left alone. No window is really closed.
use std::{cell::RefCell, collections::HashSet, rc::Rc};

use super::{
    Checks,
    rejoin::{no_network, quiet_app, seed},
    unlock,
};
use crate::core::{
    app::controller::PendingLaunch,
    base::Stamp,
    close_plan::{Cause, Then},
    game_target::GameTarget,
    models::Account,
    multi_instance,
    roblox_log_watcher::{ClientState, Tail},
};

const PLACE: i64 = 5151;
const NEW_PID: i32 = 778001;
const OLD_PID: i32 = 778002;
const RIGHT_PID: i32 = 778003;

fn error_log() -> String {
    std::fs::read_to_string(crate::core::vault::data_dir().join("error.log")).unwrap_or_default()
}

pub async fn run(c: &mut Checks, _dir: &str) {
    no_network();
    let new_account = Account { username: "Fifth".into(), user_id: 55, cookie: "cookie-5".into(), cookie_valid: Some(true), ..Default::default() };
    let old_account = Account { username: "Fourth".into(), user_id: 44, cookie: "cookie-4".into(), cookie_valid: Some(true), ..Default::default() };
    let right_account = Account { username: "Third".into(), user_id: 33, cookie: "cookie-3".into(), cookie_valid: Some(true), ..Default::default() };
    let (new_id, old_id, right_id) = (new_account.id, old_account.id, right_account.id);
    seed(vec![new_account, old_account, right_account]);
    let (app, _said) = quiet_app();
    unlock(&app).await;
    let was_armed = multi_instance::armed();
    multi_instance::set_armed(true);
    let closed: Rc<RefCell<Vec<i32>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let closed = closed.clone();
        *app.close_desk.close_hook.borrow_mut() = Some(Rc::new(move |pid, _| closed.borrow_mut().push(pid)));
    }
    let window = |pid: i32, id, user: i64, status: &str, reason: Option<i32>| {
        let mut tail = Tail::new(format!("stand-in-{pid}.log"), pid);
        tail.state = Some(ClientState::new(status, Some(PLACE), Some("job-1".into()), reason, Stamp::utc_now()));
        tail.user_id = Some(user);
        app.controller.logs.borrow_mut().tails.insert(pid, tail);
        let launch = Rc::new(PendingLaunch::new(id, HashSet::new(), Stamp::utc_now().plus_secs(-60.0), Some(GameTarget::new(PLACE, None, None, None)), false, None));
        app.controller.running.borrow_mut().insert(id, (pid, launch));
    };

    // The fifth account's window joined as the fourth (its ticket refused, the sign-in from before kept); the third's
    // window joined as itself; the fourth's own window still plays.
    window(NEW_PID, new_id, 44, "ingame", None);
    window(OLD_PID, old_id, 44, "ingame", None);
    window(RIGHT_PID, right_id, 33, "ingame", None);
    app.check_signed_in_as(Stamp::utc_now());
    let wrong = app.close_desk.closing_of(NEW_PID);
    c.check(
        "a window signed in as another account: closed, to open again into its game",
        wrong.as_ref().is_some_and(|w| w.cause == Cause::WrongAccount && matches!(&w.then, Then::Reopen(t) if t.place_id == PLACE)) && closed.borrow().contains(&NEW_PID),
        format!("{wrong:?} {:?}", closed.borrow()),
    );
    c.check(
        "a window signed in as its own account: left alone",
        app.close_desk.closing_of(RIGHT_PID).is_none() && !closed.borrow().contains(&RIGHT_PID),
        format!("{:?}", closed.borrow()),
    );
    c.check(
        "the account it was signed in as: its window not closed while it still plays",
        app.close_desk.closing_of(OLD_PID).is_none(),
        format!("{:?}", app.close_desk.closing_of(OLD_PID)),
    );
    let log = error_log();
    c.check(
        "error.log names the window, its account and who it joined as",
        log.contains(&format!("Sign-in: window {NEW_PID}, opened for account")) && log.contains("joined signed in as account") && log.contains("opened once more with a new ticket"),
        log.lines().filter(|l| l.contains("Sign-in:")).collect::<Vec<_>>().join(" | "),
    );

    // Roblox throws the fourth's window out of its game for it (273): opened again into its game.
    window(OLD_PID, old_id, 44, "disconnected", Some(273));
    app.check_signed_in_as(Stamp::utc_now());
    let thrown = app.close_desk.closing_of(OLD_PID);
    c.check(
        "the window thrown out of its game by it (273): opened again into its game",
        thrown.as_ref().is_some_and(|w| w.cause == Cause::WrongAccount && matches!(&w.then, Then::Reopen(t) if t.place_id == PLACE)),
        format!("{thrown:?}"),
    );
    c.check("error.log says the thrown-out window is opened again", error_log().contains(&format!("Sign-in: window {OLD_PID} of account")), "");

    // The same account comes up as another one again within the retry span: closed and said, not opened again.
    app.close_desk.closing.borrow_mut().clear();
    const AGAIN_PID: i32 = 778004;
    window(AGAIN_PID, new_id, 44, "ingame", None);
    app.check_signed_in_as(Stamp::utc_now());
    let again = app.close_desk.closing_of(AGAIN_PID);
    c.check(
        "again within the span: closed, not opened again",
        again.as_ref().is_some_and(|w| w.cause == Cause::WrongAccount && w.then == Then::StayClosed),
        format!("{again:?}"),
    );
    // Seen once: the next tick doesn't ask again.
    let asks = closed.borrow().len();
    app.check_signed_in_as(Stamp::utc_now());
    c.check("a window found wrong is handled once", closed.borrow().len() == asks, format!("{} then {}", asks, closed.borrow().len()));

    // Without Multi-Roblox a reopen would close the other windows: the wrong window is still closed, not opened again.
    multi_instance::set_armed(false);
    app.close_desk.closing.borrow_mut().clear();
    *app.rejoin.sign_in_refused.borrow_mut() = Default::default();
    const UNARMED_PID: i32 = 778005;
    window(UNARMED_PID, right_id, 44, "ingame", None);
    app.check_signed_in_as(Stamp::utc_now());
    let unarmed = app.close_desk.closing_of(UNARMED_PID);
    c.check(
        "Multi-Roblox not ready: the wrong window is still closed, not opened again",
        unarmed.as_ref().is_some_and(|w| w.then == Then::StayClosed) && error_log().contains(&format!("Sign-in: window {UNARMED_PID} can't be opened again now")),
        format!("{unarmed:?}"),
    );
    multi_instance::set_armed(true);

    // The person's own doing: never closed. Signed out inside and in again as another; played as its own account first;
    // opened on the home screen, where they see who is signed in.
    app.close_desk.closing.borrow_mut().clear();
    app.controller.running.borrow_mut().clear();
    *app.rejoin.sign_in_refused.borrow_mut() = Default::default();
    let asks = closed.borrow().len();
    let let_go = |pid: i32, id| {
        app.close_desk.closing_of(pid).is_none() && closed.borrow().len() == asks && !app.controller.running.borrow().contains_key(&id)
            && error_log().contains(&format!("Sign-in: window {pid}, kept for account"))
    };
    const OUT_PID: i32 = 778006;
    window(OUT_PID, new_id, 999, "ingame", None);
    app.controller.logs.borrow_mut().tails.get_mut(&OUT_PID).expect("tail").signed_out = true;
    app.check_signed_in_as(Stamp::utc_now());
    c.check("signed out inside, in again as someone not in Bloxkeep: stays open, no longer that account's", let_go(OUT_PID, new_id), format!("{:?}", closed.borrow()));
    const SWAPPED_PID: i32 = 778007;
    window(SWAPPED_PID, right_id, 44, "ingame", None);
    app.controller.logs.borrow_mut().tails.get_mut(&SWAPPED_PID).expect("tail").joined_as = vec![33, 44];
    app.check_signed_in_as(Stamp::utc_now());
    c.check("joined as its own account before, now another: stays open, let go", let_go(SWAPPED_PID, right_id), format!("{:?}", closed.borrow()));
    const HOME_PID: i32 = 778008;
    window(HOME_PID, old_id, 55, "ingame", None);
    let launch = Rc::new(PendingLaunch::new(old_id, HashSet::new(), Stamp::utc_now().plus_secs(-60.0), None, false, None));
    app.controller.running.borrow_mut().insert(old_id, (HOME_PID, launch));
    app.check_signed_in_as(Stamp::utc_now());
    c.check("opened without a game, the person's pick: stays open, let go", let_go(HOME_PID, old_id), format!("{:?}", closed.borrow()));
    let saved = crate::core::l::f("{0}'s Roblox window is now signed in as {1}.", &[&"Fourth", &"Fifth"]);
    c.check("…the person is told whose it is now", _said.borrow().iter().any(|m| m.contains(&saved)), &saved);
    multi_instance::set_armed(was_armed);
    *app.close_desk.close_hook.borrow_mut() = None;
    app.controller.running.borrow_mut().clear();
}
