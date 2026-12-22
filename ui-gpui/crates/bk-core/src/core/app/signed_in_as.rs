//! Every window Bloxkeep opened plays as the account it was opened for. Roblox's join report names who joined
//! ("game_join_loadtime … userid:…", roblox_log_watcher); a window that joined as another account (its ticket refused and
//! the client went on with a sign-in it had from before: App::clean_sign_in) is closed and opened again with a new
//! ticket, and the window of the account it was signed in as, which Roblox threw out of its game for it ("Same account
//! launched experience from different device", 273), is opened again too.
//!
//! Only that: a window whose account the person changed themself (signed out inside it, or it had joined as its own
//! account before), or one opened on Roblox's home screen, where the person sees who is signed in and picks the game,
//! is theirs. It is never closed: the account it was kept for lets go of it, and the account now in it takes it when it
//! is a saved one (adopt_windows_opened_elsewhere).
use std::rc::Rc;

use super::{
    App,
    close_desk::Asked,
    launching::{log_of, running, short},
    rejoin::{rejoin_target, signed_in_elsewhere},
};
use crate::core::{
    base::{Guid, Stamp},
    close_plan::{Cause, Then},
    l, log,
};

/// How long after a wrong window is found its account's thrown-out window is watched for (Roblox throws it out as the
/// wrong one joins, so it is there within seconds).
const THROWN_OUT_WATCH: f64 = 120.0;
/// A thrown-out window's disconnect counts from a little before the wrong window was found (the logs are read in turns).
const THROWN_OUT_EARLY: f64 = 30.0;

impl App {
    /// Every process tick, after the logs are read.
    pub(crate) fn check_signed_in_as(self: &Rc<Self>, now: Stamp) {
        for (id, (pid, launch)) in running(self) {
            let Some(joined) = self.controller.logs.borrow().user_id_of(pid) else { continue };
            let Some(account) = self.find_account(id) else { continue };
            if account.user_id <= 0 || joined == account.user_id || self.rejoin.wrong_sign_in.borrow().contains_key(&pid) {
                continue;
            }
            // Two saved accounts may share a user id (a Global and a Roblox VNG account): either is it.
            let other: Option<Guid> = self.vault(|d| d.accounts.iter().find(|a| a.user_id == joined && a.id != id).map(|a| a.id)).ok().flatten();
            let as_whom = match other {
                Some(o) => format!("account {}", short(o)),
                None => format!("Roblox user {joined}, not a saved account"),
            };
            let by_hand = self.controller.logs.borrow().changed_inside(pid, account.user_id);
            if let Some(why) = by_hand.or_else(|| launch.target.is_none().then_some("it was opened without a game, so the game is the person's pick")) {
                self.let_go_of_window(id, now);
                log::note(&format!("Sign-in: window {pid}, kept for account {}, now plays as {as_whom}: {why}. It stays open and is no longer account {}'s.", short(id), short(id)));
                let name = self.name(&account);
                let text = match other.and_then(|o| self.find_account(o)).map(|a| self.name(&a)) {
                    Some(o) => l::f("{0}'s Roblox window is now signed in as {1}.", &[&name, &o]),
                    None => l::f("{0}'s Roblox window is now signed in as an account that isn't in Bloxkeep.", &[&name]),
                };
                self.toast(&text, "info");
                continue;
            }
            let target = launch.target.clone();
            let again = target.is_some() && self.sign_in_again(id, now);
            log::note(&format!(
                "Sign-in: window {pid}, opened for account {}, joined signed in as {as_whom}: its client went on with a sign-in it had from before instead of its ticket. It is closed{}.",
                short(id),
                if again {
                    " and opened once more with a new ticket"
                } else {
                    ", not opened again (it happened again)"
                }
            ));
            let name = self.name(&account);
            let other_name = other.and_then(|o| self.find_account(o)).map(|a| self.name(&a));
            let then = match target.filter(|_| again) {
                Some(target) => {
                    let text = match &other_name {
                        Some(o) => l::f("{0}'s window came up signed in as {1}. Bloxkeep closes it and opens {0} again.", &[&name, o]),
                        None => l::f("{0}'s window came up signed in as another Roblox account. Bloxkeep closes it and opens {0} again.", &[&name]),
                    };
                    self.notify(&text, "info", "launch", id, true, None);
                    Then::Reopen(target)
                }
                None => {
                    self.notify(
                        &l::f("{0}'s window came up signed in as another Roblox account again, so Bloxkeep closed it. Open {0} again in a few minutes.", &[&name]),
                        "warn",
                        "launch",
                        id,
                        true,
                        None,
                    );
                    Then::StayClosed
                }
            };
            self.rejoin.wrong_sign_in.borrow_mut().insert(pid, Some((id, then)));
            if let Some(o) = other {
                self.rejoin.thrown_out.borrow_mut().insert(o, (pid, now));
            }
        }
        self.close_wrong_windows();
        self.reopen_thrown_out(now);
    }

    /// The account's window is another account's now: it is this account's no more, and stays as it is.
    fn let_go_of_window(self: &Rc<Self>, id: Guid, now: Stamp) {
        self.end_play(id, None, now);
        self.controller.running.borrow_mut().shift_remove(&id);
        self.persist_soon();
        self.push_state_if_changed();
    }

    /// Each wrong window's close, asked until the close desk takes it (a close that waits is asked again next tick). One
    /// that can't be opened again (Multi-Roblox not ready, and the like) is still closed: it plays as another account.
    fn close_wrong_windows(self: &Rc<Self>) {
        let asks: Vec<(i32, Guid, Then)> =
            self.rejoin.wrong_sign_in.borrow().iter().filter_map(|(pid, ask)| ask.clone().map(|(id, then)| (*pid, id, then))).collect();
        for (pid, id, then) in asks {
            let still = self.controller.running.borrow().get(&id).is_some_and(|r| r.0 == pid);
            let done = if !still {
                true
            } else {
                match self.ask_close_with(Some(id), pid, Cause::WrongAccount, then.clone(), false, || {}) {
                    Asked::Closing => true,
                    Asked::Waiting(_) => false,
                    Asked::Refused(no) if matches!(then, Then::Reopen(_)) => {
                        log::note(&format!("Sign-in: window {pid} can't be opened again now ({}); it is only closed.", no.words()));
                        let closed = self.ask_close_with(Some(id), pid, Cause::WrongAccount, Then::StayClosed, false, || {});
                        !matches!(closed, Asked::Waiting(_))
                    }
                    Asked::Refused(_) => true,
                }
            };
            if done {
                self.rejoin.wrong_sign_in.borrow_mut().insert(pid, None);
            }
        }
    }

    /// The window of an account a wrong window was signed in as: once its log says another device took its place (273,
    /// 276) after that window was found, it is opened again into its game, whatever auto-rejoin says (Bloxkeep's own doing,
    /// not the person's other device). Refused (Multi-Roblox not ready, and the like): left to auto-rejoin's own rules.
    fn reopen_thrown_out(self: &Rc<Self>, now: Stamp) {
        let watched: Vec<(Guid, (i32, Stamp))> = self.rejoin.thrown_out.borrow().iter().map(|(k, v)| (*k, *v)).collect();
        for (id, (by, found)) in watched {
            if now.secs_since(found) > THROWN_OUT_WATCH {
                self.rejoin.thrown_out.borrow_mut().remove(&id);
                continue;
            }
            let Some((pid, launch)) = self.controller.running.borrow().get(&id).cloned() else { continue };
            let Some(state) = log_of(self, pid) else { continue };
            if state.status != "disconnected" || !signed_in_elsewhere(state.reason) || state.at.secs_since(found) < -THROWN_OUT_EARLY {
                continue;
            }
            let Some(target) = rejoin_target(&launch, Some(&state)) else {
                self.rejoin.thrown_out.borrow_mut().remove(&id);
                log::note(&format!("Sign-in: window {pid} of account {} was thrown out by window {by}; it has no game to go back to.", short(id)));
                continue;
            };
            match self.ask_close_with(Some(id), pid, Cause::WrongAccount, Then::Reopen(target), false, || {}) {
                Asked::Waiting(_) => continue,
                Asked::Closing => {
                    log::note(&format!("Sign-in: window {pid} of account {} was thrown out of its game by window {by} (signed in as it); opened again.", short(id)));
                }
                Asked::Refused(no) => {
                    log::note(&format!("Sign-in: window {pid} of account {} was thrown out of its game by window {by}; not opened again now ({}).", short(id), no.words()));
                }
            }
            self.rejoin.thrown_out.borrow_mut().remove(&id);
        }
    }
}
