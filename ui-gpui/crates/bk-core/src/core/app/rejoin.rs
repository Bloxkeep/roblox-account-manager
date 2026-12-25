//! Auto-rejoin: a window that ended, why, whether it goes back, and going back (join checks, game bans, waits).
//! (AppController.Rejoin.cs)
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use futures::StreamExt;

use super::{
    App,
    controller::{GET_IN_TIMEOUT, TELEPORT_DEAD, TELEPORT_GIVE_UP, JOINING_TIMEOUT, MAX_NETWORK_RETRIES, MAX_OPEN_RETRIES, MAX_TICKET_RETRIES, PendingLaunch, REJOIN_DELAY, RejoinRequest, DISCONNECT_GRACE},
    launching::{
        Run, add_launch, has_launch, is_running, is_start_error, launch_fail_kind, linked, log_of, remove_launch, retry_delay, running, secs,
        short, vault_now,
    },
};
use crate::core::{
    base::{Cancel, Fail, Guid, Res, Stamp},
    close_plan::{Cause, DropWhy, End, Open, Then, Who},
    game_target::GameTarget,
    l, log,
    models::{Account, GameBan},
    roblox_api::{self, JoinAnswer, Playability, is_fail_kind},
    roblox_log_watcher::ClientState,
    roblox_processes, rt,
    system_memory::{self, MemoryStatus},
};

/// How long a window dropped with Auto-rejoin off is given to come back by itself before its person is told; others
/// that dropped at least OFF_DROP_TOGETHER ago by then are told in the same message. (Seconds.)
const OFF_DROP_WAIT: f64 = 30.0;
const OFF_DROP_TOGETHER: f64 = 15.0;
/// A second refusal of an account's sign-in within this is said rather than opened again (sign_in_refused).
const SIGN_IN_RETRY_SPAN: Duration = Duration::from_secs(10 * 60);

/// A join check's answer as it comes: None while asked, Some(None) no answer (asked again later), Some(Some(..)) Roblox's.
/// (C#'s Task<JoinAnswer?>, read for IsCompleted and Result.)
pub type JoinSlot = Rc<RefCell<Option<Option<JoinAnswer>>>>;

/// A join check kept with its window: the answer and when it was asked.
#[derive(Clone)]
pub struct JoinCheck {
    pub answer: JoinSlot,
    pub at: Stamp,
}

/// Asks Roblox's playability for (account, universe): the checks answer for Roblox.
pub type AskPlayability = Arc<dyn Fn(&Account, i64, &Cancel) -> Res<Option<Playability>> + Send + Sync>;
/// Asks Roblox's join answer for (account, target): the checks answer for Roblox.
pub type AskJoin = Arc<dyn Fn(&Account, &GameTarget, &Cancel) -> Res<JoinAnswer> + Send + Sync>;

#[derive(Default)]
pub struct RejoinState {
    pub game_ban_noted: RefCell<HashSet<i32>>,
    pub no_rejoin_told: RefCell<HashSet<i32>>,
    /// Windows whose drop was logged as not rejoined, and which drop (its time): each one is logged once.
    pub rejoin_held_noted: RefCell<HashMap<i32, Stamp>>,
    /// Windows whose person was told of a drop that Auto-rejoin, being off, does nothing about, and which drop.
    pub off_drop_told: RefCell<HashMap<i32, Stamp>>,
    /// Windows whose wait before a rejoin was said in error.log (once each), and "back by itself" when it ends so.
    pub rejoin_wait_noted: RefCell<HashSet<i32>>,
    /// Windows whose failed teleport, or whose account coming free of another device, was written to error.log.
    pub rejoin_cause_noted: RefCell<HashSet<i32>>,
    /// When each account's dropped window last had Roblox's own lines written to error.log (note_drop_lines).
    pub drop_lines_at: RefCell<HashMap<Guid, Stamp>>,
    pub join_checks: RefCell<HashMap<i32, JoinCheck>>,
    verification: RefCell<HashMap<i32, (Rc<PendingLaunch>, Stamp, JoinCheck)>>,
    last_verified_restart: RefCell<HashMap<Guid, Stamp>>,
    /// The answer that gave a client its place in a full game's line, shown until the new one.
    pub in_line: RefCell<HashMap<i32, JoinAnswer>>,
    /// Launches refused (JoinAnswer::refused): not rejoined once they end. By reference, not value: a launch's start
    /// time moves with a set-back clock.
    pub join_refused: RefCell<Vec<Rc<PendingLaunch>>>,
    /// Launches held for Roblox's human check (on the join, or on a join asked from inside the game). Not relaunched
    /// into the check: once one ends, its account waits in `check_waits` until Roblox lets it in.
    pub check_held: RefCell<Vec<Rc<PendingLaunch>>>,
    /// Accounts whose window met Roblox's human check and ended before Roblox let them in: Roblox's join answer is
    /// asked every CHECK_RECHECK, and the account rejoins once it is let in (the check solved in the window, on
    /// Roblox's site or on a phone).
    pub check_waits: RefCell<HashMap<Guid, CheckWait>>,
    /// A field, so the checks can answer for Roblox. None: roblox_api::get_playability.
    pub ask_playability: RefCell<Option<AskPlayability>>,
    /// A field, so the checks can answer for Roblox. None: roblox_api::join_check.
    pub ask_join: RefCell<Option<AskJoin>>,
    /// Why due rejoins last waited, as logged (None: none waiting).
    pub rejoin_held_why: RefCell<Option<String>>,
    /// A field, so the checks can answer for Windows. None: system_memory::read.
    pub read_memory: RefCell<Option<Rc<dyn Fn() -> MemoryStatus>>>,
    pub memory_held_told: RefCell<HashSet<Guid>>,
    /// Accounts told their rejoin waits for the windows open to close: for Roblox's update (hold_for_roblox_update), or
    /// Multi-Roblox not ready. Once each, until it goes. They open nothing meanwhile, so nothing else waits for them.
    pub update_held_told: RefCell<HashSet<Guid>>,
    /// Accounts whose window was hidden when their client ended: the window their rejoin opens is hidden too.
    pub hide_when_in: RefCell<HashSet<Guid>>,
    pub ran_out_of_memory: RefCell<HashSet<Guid>>,
    /// Accounts whose window was closed only to open again once its bot check passed, before any server took it
    /// (close_desk.rs close_ended): nothing of it is left on Roblox's side to wait out, so it opens again at once.
    pub reopen_at_once: RefCell<HashSet<Guid>>,
    /// When each account's window last went wrong at sign-in: its ticket refused (sign_in_refused), or signed in as
    /// another account (check_signed_in_as). See sign_in_again.
    pub sign_in_refused: RefCell<HashMap<Guid, Stamp>>,
    /// Windows found signed in as another account than the one they were opened for (check_signed_in_as), with the
    /// close still to ask (None: asked).
    pub wrong_sign_in: RefCell<HashMap<i32, Option<(Guid, Then)>>>,
    /// Accounts whose window such a window threw out of its game (273), with that window and when it was found: their
    /// window is opened again once its log says so (check_signed_in_as).
    pub thrown_out: RefCell<HashMap<Guid, (i32, Stamp)>>,
    /// The rejoin `rejoin` is doing now: out of the queue, its window not asked for yet.
    pub rejoin_in_flight: RefCell<Option<Rc<RejoinRequest>>>,
    /// Rejoins that took `rejoin_cts` so far (see rejoin).
    pub rejoin_generation: std::cell::Cell<u64>,
}

/// Rejoins in a row after which "keeps getting disconnected" is said, once. Every rejoin waits REJOIN_DELAY however
/// many came before: a game's ban stops them instead.
pub const KEEPS_DROPPING: i32 = 2;
/// A client in its game this long is fine again: its next drop counts from one.
pub const STAY_RESETS_REJOINS: Duration = Duration::from_secs(10 * 60);
/// No answer in time, no question.
pub const PLAYABILITY_LIMIT: Duration = Duration::from_secs(6);
pub const JOIN_CHECK_RETRY: Duration = Duration::from_secs(30);
pub const QUEUE_RECHECK: Duration = Duration::from_secs(60);
/// How often Roblox's join answer is asked for an account waiting on its human check: for the first while, then less
/// (nobody is solving it).
pub const CHECK_RECHECK: Duration = Duration::from_secs(60);
pub const CHECK_RECHECK_LATER: Duration = Duration::from_secs(5 * 60);
pub const CHECK_SOON_FOR: Duration = Duration::from_secs(10 * 60);
/// How often the person is told an account still waits for them to solve its check.
pub const CHECK_TOLD_EVERY: Duration = Duration::from_secs(60 * 60);
/// After this long, an account still held by the human check stops being asked about (said once).
pub const CHECK_GIVE_UP: Duration = Duration::from_secs(6 * 60 * 60);

/// An account waiting on Roblox's human check after its window ended: where it goes back, and the last question.
pub struct CheckWait {
    pub target: GameTarget,
    pub preset_id: Option<Guid>,
    pub since: Stamp,
    pub asked: Option<JoinCheck>,
    /// Auto-solve captcha is answering its check now (bot_check.rs solve_waiting_check), and whether it was opened
    /// for this wait already (once: one it couldn't pass is left for the person).
    pub solving: bool,
    pub auto_tried: bool,
    /// When the person was last told it waits for them.
    pub told: Option<Stamp>,
    /// A planned restart or a server switch: it goes back whatever auto-rejoin says.
    pub restart: bool,
    /// Its check is still to be shown by itself, once (bot_check.rs show_waiting_check).
    pub show: bool,
}

impl CheckWait {
    pub fn new(target: GameTarget, preset_id: Option<Guid>, restart: bool, since: Stamp) -> CheckWait {
        CheckWait { target, preset_id, since, asked: None, solving: false, auto_tried: false, told: None, restart, show: false }
    }
}
pub const GAME_BAN_RECHECK_LIMIT: Duration = Duration::from_secs(6);
pub const MEMORY_HOLD_RECHECK: Duration = Duration::from_secs(30);
/// A rejoin held back by hold_for_roblox_update looks again this often; each account is told once.
pub const UPDATE_HOLD_RECHECK: Duration = Duration::from_secs(60);

/// How long after the last question a join held `waited` seconds by the human check is asked about again.
pub fn check_recheck(waited: f64) -> Duration {
    if waited < CHECK_SOON_FOR.as_secs_f64() { CHECK_RECHECK } else { CHECK_RECHECK_LATER }
}

/// When a timed ban ends on this PC's clock: "14:30", with its day ("14:30 05/12") when not today.
fn ban_end_local(at: Stamp) -> String {
    let (end, today) = (at.local(), Stamp::utc_now().local());
    if (end.year, end.month, end.day) == (today.year, today.month, today.day) {
        format!("{:02}:{:02}", end.hour, end.minute)
    } else {
        format!("{:02}:{:02} {:02}/{:02}", end.hour, end.minute, end.day, end.month)
    }
}

/// "yyyy-MM-dd HH:mm:ss" of a UTC time, for error.log.
fn ban_time(at: Stamp) -> String {
    let iso = at.to_iso();
    iso.get(..19).map(|t| t.replace('T', " ")).unwrap_or(iso)
}
/// Status checks in a row that must say out of a game before a window whose log says in one is closed.
const STUCK_IN_GAME_STRIKES: i32 = 3;
/// …and for a window whose log says a teleport under way past TELEPORT_GIVE_UP: a move that long is a failed one
/// (Error Code 256 mid-teleport), so two checks are enough, as for a window with no log.
const TELEPORT_STRIKES: i32 = 2;
/// How long anti-AFK waits after a window was held on Roblox's bot check (its nudges would take the front).
pub const BOT_CHECK_HOLD: Duration = Duration::from_secs(5 * 60);
/// Roblox's code for "the same account joined from another device": never fight that with a rejoin.
pub const SAME_ACCOUNT_ELSEWHERE: i32 = 273;
/// Roblox's ServerShutdown: the game's server closed (an update, the developer's shutdown).
pub const SERVER_SHUTDOWN: i32 = 288;
/// Roblox's code for "kicked for being idle 20 minutes".
pub const IDLE_KICK: i32 = 278;
/// Codes whose Roblox error box has no Reconnect button (reconnectDisabledList in Connection.lua, roblox_codes.rs): a
/// rejoin would only be refused again. Bloxkeep skips them too, except a game's kick (267), which games often ask to
/// rejoin after.
/// 545 (PlacelaunchCollaborationCoreGated) is on Roblox's list but not on the C# app's (AppController.Rejoin.cs
/// NoReconnect): left out so a rejoin decides as 1.0.23 did.
pub fn no_reconnect(code: i32) -> bool {
    code != 267 && code != 545 && crate::roblox_codes::NO_RECONNECT.contains(&code)
}

/// Roblox's DisconnectRejoin (276): same message as SAME_ACCOUNT_ELSEWHERE, so taken the same way.
pub fn signed_in_elsewhere(code: Option<i32>) -> bool {
    matches!(code, Some(SAME_ACCOUNT_ELSEWHERE) | Some(276))
}

pub fn roblox_wont_reconnect(code: Option<i32>) -> bool {
    code.is_some_and(no_reconnect)
}

/// Codes Roblox's own error screen reconnects by itself (autoReconnectAllowedList in Connection.lua). Only these are said
/// as a lost connection; a disconnect without a code is said as one with an unknown reason.
/// 1026 is on Roblox's list but not on the C# app's (AppController.Rejoin.cs LostConnection): left out to say it as 1.0.23 did.
pub fn lost_connection(code: i32) -> bool {
    code != 1026 && crate::roblox_codes::AUTO_RECONNECT.contains(&code)
}

/// Why Roblox's join answer refuses: the status in the client's own words (its error is 512 + the status, so 12 is 524
/// PlacelaunchUnauthorized, 30 is 542 PlacelaunchAgeVerificationRequired: roblox_codes.rs), then Roblox's message when it
/// sent one ("Unable to join Game 311"); a status outside 1 to 33 (the ones that line up by name) is said by its number.
pub fn join_refusal_words(status: Option<i32>, message: Option<&str>) -> String {
    let known = status.and_then(|s| crate::roblox_codes::why(512 + s)).filter(|c| (513..=545).contains(&c.code));
    let message = message.map(str::trim).filter(|m| !m.is_empty());
    // Roblox's own words win: status and code don't always line up (status 29 came with a trusted-friend message,
    // while 512 + 29 is the private-server-owner code), so the table's words only stand in when Roblox said nothing.
    // A bare "Unable to join Game 211" is Roblox's own note, never shown in its window: the window says the code's
    // words and number (status 12 came with it while the window said "You do not have permission to join this
    // experience. (Error Code: 524)").
    let bare = message.is_some_and(|m| crate::core::roblox_api::bare_join_refusal(m));
    match (known, message) {
        (Some(c), Some(_)) if bare => l::f("{0} (Error Code: {1})", &[&l::t(c.words), &c.code]),
        (_, Some(m)) => m.to_string(),
        (Some(c), None) => l::t(c.words),
        (None, None) => l::f("Roblox answered status {0}", &[&status.map(|s| s.to_string()).unwrap_or_default()]),
    }
}

pub fn rejoin_place(launch: &PendingLaunch, last_log: Option<&ClientState>) -> i64 {
    last_log.and_then(|l| l.chosen_place).or(launch.target.as_ref().map(|t| t.place_id)).or(last_log.and_then(|l| l.place_id)).unwrap_or(0)
}

/// Where a rejoin goes: the game or private server opened (any server: the one it was on may be gone), or a game the
/// person started in the window since. A window opened on Roblox's home screen goes back to the game the person was in
/// there (a user's dropped with "Disconnected from game" and stayed on Roblox's error box, left as "opened without a
/// game"); None while it has been in none. A window adopted from outside Bloxkeep gets none: its server may be a private
/// or reserved one, and going back would be into a public one (audit R9).
pub fn rejoin_target(launch: &PendingLaunch, last_log: Option<&ClientState>) -> Option<GameTarget> {
    if let Some(opened) = &launch.target {
        return Some(match last_log.and_then(|l| l.chosen_place) {
            Some(chosen) if chosen != opened.place_id => GameTarget { place_id: chosen, follow: opened.follow.clone(), ..Default::default() },
            _ => GameTarget { job_id: None, ..opened.clone() },
        });
    }
    let place = last_log.and_then(|l| l.chosen_place.or(l.place_id)).filter(|p| *p > 0)?;
    launch.home_screen.then(|| GameTarget { place_id: place, ..Default::default() })
}

/// Roblox's codes for a server that closed (shutting down, by the developer, for maintenance, by moderation): going back
/// to it would only meet "This experience has ended".
const SERVER_CLOSED: [i32; 6] = [271, 274, 275, 287, SERVER_SHUTDOWN, 309];

/// The server a dropped window was in, when its rejoin goes back there first (Settings' "Rejoin the same server"): a
/// public server of the very place the rejoin goes to, left by a drop or a crash. Not one that closed, not one the game
/// sent it out of (a kick, code 267, with words or without: the server restarting, an anti-cheat, a game that allows
/// one account per server; going back there only meets the same kick), and not the one it was just rejoined into and
/// dropped from again before settling (`again`): that one goes to the game. A server that has ended or is full by the
/// time the window opens is met as any chosen one is (never_got_in, server_gone): the window goes to the game.
pub fn same_server(target: &GameTarget, launch: &PendingLaunch, last_log: Option<&ClientState>, again: bool) -> Option<String> {
    if target.job_id.is_some() || target.is_private() || target.share_code.is_some() || target.follow.is_some() {
        return None;
    }
    let log = last_log?;
    let job = log.job_id.as_deref().map(str::trim).filter(|j| !j.is_empty())?;
    let left_by_drop = log.status == "disconnected" || log.status == "ingame";
    let closed = log.reason.is_some_and(|c| SERVER_CLOSED.contains(&c));
    let sent_out = log.banned_by_game || log.reason == Some(267) || log.kick_message.as_deref().is_some_and(|m| !m.trim().is_empty());
    let same_again = again && launch.target.as_ref().and_then(|t| t.job_id.as_deref()).is_some_and(|j| j.eq_ignore_ascii_case(job));
    (left_by_drop && log.place_id == Some(target.place_id) && !closed && !sent_out && !same_again).then(|| job.to_string())
}

pub fn playability_why(answer: &Playability) -> String {
    match answer.status {
        Some(2) => l::t("Roblox doesn't take this account's sign-in"),
        Some(3 | 9) => l::t("the game is under review by Roblox"),
        Some(4 | 13) => l::t("the game isn't set up to be played"),
        Some(5) => l::t("the game is private"),
        Some(6) => l::t("only the creator's friends can play it"),
        Some(7) => l::t("only the group's members can play it"),
        Some(8 | 22) => l::t("it can't be played on this device"),
        Some(10 | 21) => l::t("the game has to be bought first"),
        Some(11) => l::t("Roblox has restricted this account"),
        Some(12) => l::t("the game is temporarily unavailable"),
        Some(14..=16) => l::t("it isn't available in this region"),
        Some(17 | 18 | 27) => l::t("parental controls block it"),
        Some(19 | 20 | 24 | 26) => l::t("it needs an age check"),
        Some(23) => l::t("the game has no age rating yet"),
        Some(29) => l::t("it needs a trusted friend"),
        Some(30) => l::t("it needs Roblox Plus"),
        Some(31..=33) => l::t("only the game's editors or testers can play it"),
        _ => match &answer.text {
            Some(said) => said.trim_end_matches('.').to_string(),
            None => {
                let status = answer.status.map(|s| s.to_string()).unwrap_or_else(|| "?".into());
                l::f("Roblox says no (status {0})", &[&status])
            }
        },
    }
}

impl App {
    /// `end`: what the close desk says follows (close_desk.rs `close_ended`).
    pub fn on_session_ended(&self, account_id: Guid, launch: &Rc<PendingLaunch>, last_log: Option<ClientState>, end: End) {
        self.note_session_end(account_id, launch, last_log.as_ref(), matches!(end, End::Reopen(_))); // before auto-rejoin reads (and forgets) whether Roblox closed it
        self.steps_client_ended(launch, last_log.as_ref(), &end);
        self.controller.offline_strikes.borrow_mut().remove(&account_id);
        // A game ban in its last lines, unseen before the window closed: noted all the same, or the next preset would
        // open the account into Join Error 600.
        if let Some(log) = last_log.as_ref().filter(|l| l.banned_by_game)
            && self.find_account(account_id).is_some()
        {
            let place = log.chosen_place.or(launch.target.as_ref().map(|t| t.place_id)).or(log.place_id);
            self.note_game_ban(account_id, place, log.kick_message.clone(), launch.started_at.get(), log.ban_ends);
        }
        // Closed for good: a scheduled stop no longer owns the account, so a client opened by hand later stays open.
        if !self.queue_rejoin(account_id, launch, last_log.as_ref(), end) {
            self.forget_scheduled_open(account_id);
        }
    }

    /// True when auto-rejoin (or a reopen Bloxkeep closed it for: a restart, a server switch) will bring the client back.
    pub(crate) fn queue_rejoin(&self, account_id: Guid, launch: &Rc<PendingLaunch>, last_log: Option<&ClientState>, end: End) -> bool {
        let out_of_memory = self.rejoin.ran_out_of_memory.borrow_mut().remove(&account_id);
        let at_once = self.rejoin.reopen_at_once.borrow_mut().remove(&account_id); // read once, kept by no later end
        let restarting = match &end {
            End::Reopen(target) => Some(target.clone()),
            _ => None,
        };
        let Some(account) = self.should_rejoin(account_id, launch, last_log, &end) else {
            self.controller.rejoins_in_a_row.borrow_mut().remove(&account_id); // closed for good: a client opened later counts from one again
            self.close_desk.stop_moving(account_id); // its server switch, if any, ends here
            return false;
        };
        self.controller.rejoin_queue.borrow_mut().retain(|r| r.account_id != account_id);
        if let Some(restart_target) = restarting {
            // Not a drop: not counted, and goes ahead whatever auto-rejoin says.
            let place = restart_target.place_id;
            let wait = if at_once { Duration::ZERO } else { REJOIN_DELAY };
            self.controller.rejoin_queue.borrow_mut().push(RejoinRequest {
                account_id,
                target: restart_target,
                due: Stamp::utc_now().plus_secs(secs(wait)),
                network_retries: 0,
                preset_id: launch.preset_id,
                restart: true,
                open_retries: 0,
            });
            log::note(&format!(
                "Rejoin: account {} reopens in {} s (a restart{}), place {place}.",
                short(account_id),
                wait.as_secs(),
                if at_once { ", its bot check passed before it got into a server" } else { "" }
            ));
            return true;
        }
        let in_a_row = self.controller.rejoins_in_a_row.borrow().get(&account_id).copied().unwrap_or(0);
        self.controller.rejoins_in_a_row.borrow_mut().insert(account_id, in_a_row + 1);
        self.join_player.follow_wait_told.borrow_mut().remove(&account_id); // a new drop: waiting for its followed player is said again
        let wait = REJOIN_DELAY;
        // A followed player is looked up again (follow_target).
        let mut target = rejoin_target(launch, last_log).unwrap_or_default();
        let same = self.vault(|d| d.settings.rejoin_same_server).unwrap_or(true).then(|| same_server(&target, launch, last_log, in_a_row > 0)).flatten();
        if let Some(job) = &same {
            target.job_id = Some(job.clone());
        }
        self.controller.rejoin_queue.borrow_mut().push(RejoinRequest {
            account_id,
            target: target.clone(),
            due: Stamp::utc_now().plus_secs(secs(wait)),
            network_retries: 0,
            preset_id: launch.preset_id,
            restart: false,
            open_retries: 0,
        });
        log::note(&format!(
            "Rejoin: account {} queued in {} s, drop {} in a row, place {}{}{}{} (last log: {}{}).",
            short(account_id),
            wait.as_secs(),
            in_a_row + 1,
            target.place_id,
            if same.is_some() { ", the same server first" } else { "" },
            if target.follow.is_some() { ", following a player" } else { "" },
            if out_of_memory { ", ran out of memory" } else { "" },
            last_log.map(|l| l.status.as_str()).unwrap_or("none"),
            last_log.and_then(|l| l.reason).map(|c| format!(", code {c}")).unwrap_or_default()
        ));
        let n = self.name(&account);
        let w = wait.as_secs();
        if in_a_row == KEEPS_DROPPING {
            // Said once; it goes on trying all the same.
            self.notify(&l::f("{0} keeps getting disconnected — Bloxkeep keeps rejoining every {1}s.", &[&n, &w]), "warn", "rejoinSlow", account.id, true, None);
        }
        // Its rejoin waits for room (run_due_rejoin).
        else if out_of_memory {
            self.notify(&l::f("{0} ran out of memory and Roblox crashed — rejoining in {1}s…", &[&n, &w]), "warn", "drop", account.id, true, None);
        } else {
            self.notify(&l::f("{0} left the game — rejoining in {1}s…", &[&n, &w]), "info", "drop", account.id, true, None);
        }
        true
    }

    /// A window whose sign-in went wrong (refused, or another account's) may be opened once more; not a second time
    /// within SIGN_IN_RETRY_SPAN. Counts this one.
    pub(crate) fn sign_in_again(&self, id: Guid, now: Stamp) -> bool {
        let mut seen = self.rejoin.sign_in_refused.borrow_mut();
        let lately = seen.get(&id).is_some_and(|at| *at <= now && now.secs_since(*at) < secs(SIGN_IN_RETRY_SPAN));
        seen.insert(id, now);
        !lately
    }

    /// Roblox's client refused the sign-in ticket it was started with (`code`) and quit. The ticket is bound to the
    /// address that asked for it, so a new one may pass: the game is opened once more with a new ticket (Some: the
    /// target, as a reopen). Refused again within SIGN_IN_RETRY_SPAN, or a window with no game to go back to (the home
    /// screen): said, not opened again. It read as a close by the person before, with nothing said.
    pub(crate) fn sign_in_refused(&self, id: Guid, pid: i32, launch: &Rc<PendingLaunch>, code: i32, now: Stamp) -> Option<GameTarget> {
        let account = self.find_account(id)?;
        let again = self.sign_in_again(id, now);
        let moved = launch.launch_route.is_some_and(|route| route.changed());
        if moved {
            log::note(&format!("Sign-in: network route changed while opening window {pid} (HTTP {code})."));
        }
        let n = self.name(&account);
        match launch.target.clone().filter(|t| t.place_id > 0 && again) {
            Some(target) => {
                // (The new start signs in with its ticket alone: clean_sign_in.)
                log::note(&format!("Sign-in: Roblox's client refused account {}'s ticket in window {pid} (HTTP {code}); opened once more with a new ticket.", short(id)));
                self.notify(&l::f("Roblox refused {0}'s sign-in (error {1}). Trying once more with a new one…", &[&n, &code]), "info", "launch", account.id, true, None);
                Some(target)
            }
            None => {
                log::note(&format!(
                    "Sign-in: Roblox's client refused account {}'s ticket in window {pid} (HTTP {code}); not opened again ({}).",
                    short(id),
                    if again { "no game to go back to" } else { "refused again" }
                ));
                self.notify(
                    &if moved { l::t("The network changed while Roblox was opening. Keep your VPN or network stable and try again. Your saved sign-in was left unchanged.") } else { l::f("Roblox refused {0}'s sign-in in its window (error {1}). Try again in a few minutes; a VPN or proxy that changes your address can cause this.", &[&n, &code]) },
                    "warn",
                    "launch",
                    account.id,
                    true,
                    None,
                );
                None
            }
        }
    }

    /// An account whose window another device took (273, 276) and that Roblox's own status now says is in no game:
    /// the other device has left, a minute and a half at least after it took the place (the status lags a sign-in).
    pub(crate) fn free_again(&self, account: &Account, log: &ClientState) -> bool {
        log.status == "disconnected"
            && signed_in_elsewhere(log.reason)
            && account.realm == crate::core::roblox_api::realm::GLOBAL
            && Stamp::utc_now().secs_since(log.at) >= secs(TELEPORT_GIVE_UP)
            && self.controller.presence.borrow().get(&account.user_id).is_some_and(|p| p.r#type == 0 || p.r#type == 1)
    }

    /// Why this account's window would not go back, None when it may: the one rule for a window that ended
    /// (should_rejoin) and one that dropped and is still open (the drop check), checked in this order, so the reason
    /// logged is the one that decided. The person's choice first (auto-rejoin off; a reopen asked for goes ahead
    /// whatever it says), then Roblox's (banned on Roblox, banned by the game: only the ban again), then where to:
    /// none known. A window opened outside Bloxkeep that was in a game is said apart from one that never was in any.
    pub(crate) fn held_back(&self, account: &Account, launch: &PendingLaunch, log: Option<&ClientState>, reopen: bool) -> Option<&'static str> {
        if !reopen && !self.rejoin_on(account, launch.preset_id) {
            Some("auto-rejoin off")
        } else if account.banned == Some(true) {
            Some("banned on Roblox")
        } else if log.is_some_and(|l| l.banned_by_game) || self.game_ban_of(account, Some(rejoin_place(launch, log))).is_some() {
            Some("banned by the game")
        } else if rejoin_target(launch, log).is_some() {
            None
        } else if log.and_then(|l| l.chosen_place.or(l.place_id)).is_some_and(|p| p > 0) {
            Some("opened outside Bloxkeep: its server may be a private one, not sent to a public one")
        } else {
            Some("opened without a game, in none since")
        }
    }

    /// The account when its window goes back; None (logged why) when it doesn't. `end`: what the close desk says
    /// follows; a reopen goes ahead whatever auto-rejoin says.
    pub(crate) fn should_rejoin(&self, account_id: Guid, launch: &Rc<PendingLaunch>, last_log: Option<&ClientState>, end: &End) -> Option<Account> {
        let no = |reason: &str| -> Option<Account> {
            log::note(&format!("Rejoin: account {}'s window ended, not rejoined ({reason}).", short(account_id)));
            None
        };
        if let End::Closed { why, .. } = end {
            return no(why);
        }
        let restart = matches!(end, End::Reopen(_));
        // Roblox closed it when another window opened: a rejoin would only close the next one (roblox_updates.rs).
        if self.roblox_updates.closed_by_roblox.borrow_mut().remove(&account_id) {
            return no("Roblox closed it as another opened");
        }
        // Roblox refused the account its game (rejoin_from_logs): a new window would only be refused again.
        if remove_launch(&mut self.rejoin.join_refused.borrow_mut(), launch) {
            return no("Roblox refused the join");
        }
        // Held for Roblox's human check: a new window now would meet the check again. The account waits, and goes back
        // once Roblox's join answer lets it in (tend_check_waits).
        if remove_launch(&mut self.rejoin.check_held.borrow_mut(), launch) {
            if let Some(account) = self.find_account(account_id)
                && self.rejoin_on(&account, launch.preset_id)
                && let Some(target) = rejoin_target(launch, last_log)
            {
                self.rejoin.check_waits.borrow_mut().insert(account_id, CheckWait::new(target, launch.preset_id, restart, Stamp::utc_now()));
                return no("held by Roblox's human check; rejoined once Roblox lets it in");
            }
            return no("held by Roblox's human check");
        }
        let Some(found) = self.find_account(account_id) else {
            return no("account gone");
        };
        if let Some(why) = self.held_back(&found, launch, last_log, restart) {
            return no(why);
        }
        if restart {
            return Some(found);
        }
        // A leave by choice, a sign-in from another device, or a code Roblox won't reconnect after: not a drop. (A
        // sign-in from another device is one again once that device has left: `free_again`.)
        let drop = !last_log.is_some_and(|l| l.status == "left" || l.status == "signedout")
            && !last_log.is_some_and(|l| l.status == "disconnected" && ((signed_in_elsewhere(l.reason) && !self.free_again(&found, l)) || roblox_wont_reconnect(l.reason)));
        if drop {
            Some(found)
        } else {
            no(&format!(
                "log says {}{}",
                last_log.map(|l| l.status.as_str()).unwrap_or(""),
                last_log.and_then(|l| l.reason).map(|c| format!(", code {c}")).unwrap_or_default()
            ))
        }
    }

    pub fn forget_settled_rejoins(&self, now: Stamp) {
        if self.controller.rejoins_in_a_row.borrow().is_empty() {
            return;
        }
        for (id, info) in running(self) {
            if !self.controller.rejoins_in_a_row.borrow().contains_key(&id) {
                continue;
            }
            // From the window's start, not its last server: a game that teleports every few minutes would never
            // settle, and three drops in a day would read as "keeps getting disconnected".
            let long_enough = now.secs_since(info.1.started_at.get()) >= secs(STAY_RESETS_REJOINS);
            let state = log_of(self, info.0);
            let settled = match &state {
                Some(log) => log.status == "ingame" && long_enough,
                None => {
                    long_enough
                        && self
                            .find_account(id)
                            .is_some_and(|account| self.controller.presence.borrow().get(&account.user_id).is_some_and(|p| p.r#type == 2))
                }
            };
            if settled && let Some(drops) = self.controller.rejoins_in_a_row.borrow_mut().remove(&id) {
                log::note(&format!(
                    "Rejoin: account {} pid={} settled source={} drops-reset={drops} window-age={}s",
                    short(id), info.0, if state.is_some() { "log" } else { "presence" }, now.secs_since(info.1.started_at.get()) as i64
                ));
            }
        }
    }

    pub fn cancel_rejoin(&self, id: Guid) -> serde_json::Value {
        let called_off = self.cancel_comeback(id);
        if called_off.any() {
            log::note(&format!("Rejoin: account {} cancelled by hand, {called_off}", short(id)));
            self.forget_scheduled_open(id); // closed for good now
        } else {
            log::note_file(&format!("Rejoin: account {} nothing left to cancel.", short(id)));
        }
        self.push_state();
        serde_json::Value::Null
    }

    /// Accounts held by Roblox's human check whose window ended: Roblox's join answer is asked every CHECK_RECHECK, and
    /// one let in goes back to its game. Dropped when auto-rejoin is turned off, the account opens again some other way,
    /// or after CHECK_GIVE_UP.
    fn tend_check_waits(self: &Rc<Self>) {
        let now = Stamp::utc_now();
        let ids: Vec<Guid> = self.rejoin.check_waits.borrow().keys().copied().collect();
        for id in ids {
            let open = running(self).iter().any(|(a, _)| *a == id) || self.controller.rejoin_queue.borrow().iter().any(|r| r.account_id == id);
            let account = self.find_account(id);
            let (preset, since, target, restart) = {
                let waits = self.rejoin.check_waits.borrow();
                let Some(w) = waits.get(&id) else { continue };
                (w.preset_id, w.since, w.target.clone(), w.restart)
            };
            let keep = account.as_ref().is_some_and(|a| (restart || self.rejoin_on(a, preset)) && !a.cookie.is_empty()) && !open;
            if !keep {
                self.rejoin.check_waits.borrow_mut().remove(&id);
                log::note(&format!("Rejoin: account {} no longer waits for Roblox's human check (auto-rejoin off, opened again or gone).", short(id)));
                continue;
            }
            let account = account.expect("checked above");
            // Roblox may have opened its window itself, the check solved: a second one of the account's would only put
            // the first out of its game. It is the account's as soon as it joins (adopt_windows_opened_elsewhere).
            if self.may_have_opened_itself(&account, since, now) {
                continue;
            }
            if now.secs_since(since) >= secs(CHECK_GIVE_UP) {
                self.rejoin.check_waits.borrow_mut().remove(&id);
                log::note(&format!("Rejoin: account {} still held by Roblox's human check after {} h; stopped asking.", short(id), CHECK_GIVE_UP.as_secs() / 3600));
                let n = self.name(&account);
                self.notify(&l::f("{0} is still held by Roblox's human check, so Bloxkeep stopped waiting. Solve it, then open the account again.", &[&n]), "warn", "drop", id, true, None);
                continue;
            }
            let answer = self.rejoin.check_waits.borrow().get(&id).and_then(|w| w.asked.as_ref().map(|c| (c.answer.borrow().clone(), c.at)));
            match answer {
                // Asked, no answer yet.
                Some((None, _)) => {}
                Some((Some(Some(a)), _)) if verified_join(&a) => {
                    self.rejoin.check_waits.borrow_mut().remove(&id);
                    log::note(&format!("Rejoin: account {} passed Roblox's human check (its join is let in again); rejoining place {}.", short(id), target.place_id));
                    self.controller.rejoin_queue.borrow_mut().retain(|r| r.account_id != id);
                    self.controller.rejoin_queue.borrow_mut().push(RejoinRequest {
                        account_id: id,
                        target,
                        due: now,
                        network_retries: 0,
                        preset_id: preset,
                        restart,
                        open_retries: 0,
                    });
                    let n = self.name(&account);
                    self.notify(&l::f("{0} passed Roblox's human check, rejoining…", &[&n]), "info", "drop", id, true, None);
                    self.push_state();
                }
                // No check any more, but a ban by the game or a refusal for good: it would be asked for hours for nothing.
                // (A private server's join is asked as its public game's: only a ban counts from that answer.)
                Some((Some(Some(a)), _)) if a.challenge.is_none() && (a.banned() || (a.refused() && !target.is_private() && target.share_code.is_none())) => {
                    self.rejoin.check_waits.borrow_mut().remove(&id);
                    log::note(&format!(
                        "Rejoin: account {} no longer held by Roblox's human check, but refused by the game (status {}, banned={}); stopped waiting.",
                        short(id),
                        a.status.map(|s| s.to_string()).unwrap_or_default(),
                        a.banned()
                    ));
                    if a.banned() {
                        self.note_game_ban(id, Some(target.place_id), a.reason(), since, a.creator_ban().and_then(|b| b.until));
                    } else {
                        let n = self.name(&account);
                        let why = join_refusal_words(a.status, a.message.as_deref());
                        self.notify(&l::f("{0} can't get into the game, so Bloxkeep doesn't try again: {1}", &[&n, &why]), "warn", "drop", id, true, None);
                    }
                    self.forget_scheduled_open(id);
                    self.push_state();
                }
                // Still the check, and Auto-solve captcha on: answered by itself (the hourly limit holds), then looked
                // at again.
                Some((Some(Some(a)), _))
                    if a.challenge.is_some()
                        && !self.rejoin.check_waits.borrow().get(&id).is_some_and(|w| w.solving)
                        && self.vault(|d| d.settings.auto_solve_captcha).unwrap_or(false)
                        && !self.rejoin.check_waits.borrow().get(&id).is_some_and(|w| w.auto_tried) =>
                {
                    let opened = self.solve_waiting_check(id, target);
                    if let Some(w) = self.rejoin.check_waits.borrow_mut().get_mut(&id) {
                        w.solving = opened;
                        w.auto_tried = true;
                        w.show = false;
                    }
                }
                // Still the check, met as its window was about to open: shown for the person, once.
                Some((Some(Some(a)), _)) if a.challenge.is_some() && self.rejoin.check_waits.borrow().get(&id).is_some_and(|w| w.show && !w.solving) => {
                    if let Some(w) = self.rejoin.check_waits.borrow_mut().get_mut(&id) {
                        w.solving = true;
                        w.show = false;
                        w.told = Some(now); // (said as it is shown)
                    }
                    self.show_waiting_check(id, target);
                    self.push_state();
                }
                // Not let in yet (still the check, or no answer): asked again after check_recheck. Still the check and
                // nothing solving it: the person's, and they are told so, its window being gone.
                Some((Some(answer), at)) if now.secs_since(at) < secs(check_recheck(now.secs_since(since))) => {
                    let tell = answer.is_some_and(|a| a.challenge.is_some())
                        && self.rejoin.check_waits.borrow().get(&id).is_some_and(|w| !w.solving && w.told.is_none_or(|t| now.secs_since(t) >= secs(CHECK_TOLD_EVERY)));
                    if tell {
                        if let Some(w) = self.rejoin.check_waits.borrow_mut().get_mut(&id) {
                            w.told = Some(now);
                        }
                        log::note(&format!("Rejoin: account {} waits for the person to solve Roblox's human check (Bot check in its menu); told.", short(id)));
                        let n = self.name(&account);
                        self.notify(&l::f("{0}: Roblox asked for a bot check (press and hold). It's waiting for you in Bloxkeep.", &[&n]), "warn", "captchaHold", id, true, None);
                        self.push_state();
                    }
                }
                _ => {
                    let slot = self.spawn_check_join(account, target, "Waiting for Roblox's human check", Cancel::new());
                    if let Some(w) = self.rejoin.check_waits.borrow_mut().get_mut(&id) {
                        w.asked = Some(JoinCheck { answer: slot, at: now });
                    }
                }
            }
        }
    }

    /// Acts on a kick or lost connection as soon as the client logs it, rather than after two presence checks, and on
    /// a game start that never got a server (GET_IN_TIMEOUT).
    pub fn rejoin_from_logs(self: &Rc<Self>) {
        // First, also with nothing open: a process id Windows gives a later client mustn't come with an old one's answer.
        let alive: HashSet<i32> = running(self).iter().map(|(_, r)| r.0).collect();
        self.rejoin.verification.borrow_mut().retain(|pid, (_, at, _)| {
            alive.contains(pid) && self.unlocked() && self.controller.logs.borrow().join_challenged_at(*pid) == Some(*at)
        });
        self.rejoin.join_checks.borrow_mut().retain(|pid, _| alive.contains(pid));
        self.rejoin.game_ban_noted.borrow_mut().retain(|pid| alive.contains(pid));
        self.rejoin.no_rejoin_told.borrow_mut().retain(|pid| alive.contains(pid));
        self.rejoin.rejoin_held_noted.borrow_mut().retain(|pid, _| alive.contains(pid));
        self.rejoin.off_drop_told.borrow_mut().retain(|pid, _| alive.contains(pid));
        self.rejoin.rejoin_wait_noted.borrow_mut().retain(|pid| alive.contains(pid));
        self.rejoin.in_line.borrow_mut().retain(|pid, _| alive.contains(pid));
        let launches: Vec<Rc<PendingLaunch>> = running(self).into_iter().map(|(_, r)| r.1).collect();
        self.rejoin.join_refused.borrow_mut().retain(|l| has_launch(&launches, l));
        // (One whose window Roblox may be opening itself is held still: wait_opens_itself.)
        let opens_itself = self.launching.opens_itself.borrow();
        self.rejoin.check_held.borrow_mut().retain(|l| has_launch(&launches, l) || opens_itself.iter().any(|(o, _)| Rc::ptr_eq(o, l)));
        drop(opens_itself);
        if vault_now(self).is_some() && !self.settling() {
            self.tend_check_waits();
        }
        if vault_now(self).is_none() || self.controller.running.borrow().is_empty() || self.settling() {
            return;
        }
        let now = Stamp::utc_now();
        self.rejoin.last_verified_restart.borrow_mut().retain(|_, t| (0.0..300.0).contains(&now.secs_since(*t)));
        self.tell_off_drops(now);
        for (id, info) in running(self) {
            let Some(state) = log_of(self, info.0) else {
                continue;
            };
            // Closing already, whoever asked (a person's close of a window slow to go included): not closed again.
            if self.close_desk.closing_of(info.0).is_some() {
                continue;
            }
            // A rejoin of a hidden window: hidden again once in its game.
            if state.status == "ingame" {
                self.rejoin.last_verified_restart.borrow_mut().remove(&id);
                remove_launch(&mut self.rejoin.join_refused.borrow_mut(), &info.1);
                // A join asked from inside the game (its teleport) held for Roblox's human check: said at once, while
                // the window is still there to solve it in; if Roblox drops it, it isn't relaunched into the check.
                if self.controller.logs.borrow().in_game_check_at(info.0).is_some() {
                    if add_launch(&mut self.rejoin.check_held.borrow_mut(), &info.1) {
                        log::note(&format!("Rejoin: window {} met Roblox's human check inside its game; held, not relaunched into it.", info.0));
                        // Auto-solve captcha: answered by itself as at a join, and once let in the window opens again
                        // into its game (the one held on the check goes nowhere meanwhile). Its own news says so.
                        let solving = self.vault(|d| d.settings.auto_solve_captcha).unwrap_or(false)
                            && self.solve_bot_check_by_itself(id);
                        if !solving && let Some(held) = self.find_account(id) {
                            let n = self.name(&held);
                            self.notify(
                                &l::f("{0} hit Roblox's human check in the game: solve it in the Roblox window. If Roblox drops it, Bloxkeep rejoins once Roblox lets it in.", &[&n]),
                                "warn",
                                "drop",
                                held.id,
                                true,
                                None,
                            );
                        }
                    }
                } else {
                    remove_launch(&mut self.rejoin.check_held.borrow_mut(), &info.1);
                }
                let marked = self.rejoin.hide_when_in.borrow_mut().remove(&id);
                if marked && info.1.rejoin {
                    roblox_processes::hide_windows(&[info.0]);
                    self.push_state();
                }
            }
            // Got a server since, or the person started a game: no longer held as banned.
            if state.status == "ingame" || (state.status == "joining" && (state.job_id.is_some() || state.person_started)) {
                self.rejoin.game_ban_noted.borrow_mut().remove(&info.0);
                self.rejoin.join_checks.borrow_mut().remove(&info.0);
            }
            // Banned by the game (code 267 as for any kick): a new window would only meet Join Error 600. The window
            // stays, with Roblox's message. The ban is noted for the game a rejoin would open, not the place it was in.
            if state.status == "disconnected" && state.banned_by_game {
                let newly = self.rejoin.game_ban_noted.borrow_mut().insert(info.0);
                if newly && self.find_account(id).is_some() {
                    let place = state.chosen_place.or(info.1.target.as_ref().map(|t| t.place_id)).or(state.place_id);
                    self.note_game_ban(id, place, state.kick_message.clone(), info.1.started_at.get(), state.ban_ends);
                }
                continue;
            }
            let stuck_joining = state.status == "joining" && state.job_id.is_none() && !state.person_started;
            // Held for Roblox's bot check (RobloxLogWatcher's CHALLENGED_MARK): closing and reopening it looped into the same
            // check for good. The window stays, why is said once, and it isn't rejoined once closed.
            let challenge_at = self.controller.logs.borrow().join_challenged_at(info.0);
            if stuck_joining && let Some(at) = challenge_at {
                let newly_held = add_launch(&mut self.rejoin.check_held.borrow_mut(), &info.1);
                let mut solving = false;
                // Auto-solve captcha on: Bloxkeep solves it in its own window and opens the held window again.
                // Off: where Roblox's own page loads, the person solves it in the Roblox window (which then goes
                // straight in, so Bloxkeep doesn't close it to open it again, nor asks its join every minute below);
                // where it stays blank (Vietnam) the person solves it on the site or app.
                let auto_solve = self.vault(|d| d.settings.auto_solve_captcha).unwrap_or(false);
                let page_loads = !auto_solve && crate::core::roblox_site::reachable() == Some(true);
                if newly_held {
                    log::note(&format!(
                        "Rejoin: window {} held on Roblox's bot check; {}.",
                        info.0,
                        if auto_solve { "Auto-solve captcha is on" }
                        else if page_loads { "waiting for manual verification in the Roblox window (Roblox's site opens on this PC)" }
                        else { "waiting for manual verification" }
                    ));
                    if auto_solve {
                        solving = self.solve_bot_check_in_window_or_itself(id, info.0);
                    }
                }
                // Opened by itself: its own news says so (and the window reopens once solved), so not "left open".
                if newly_held
                    && !solving
                    && let Some(challenged) = self.find_account(id)
                    && self.rejoin_on(&challenged, info.1.preset_id)
                {
                    let n = self.name(&challenged);
                    self.notify(
                        &l::f(
                            "{0} hit Roblox's human check: solve it in the Roblox window (or on Roblox's site or app). Bloxkeep rejoins by itself once Roblox lets it in.",
                            &[&n],
                        ),
                        "warn",
                        "drop",
                        challenged.id,
                        true,
                        None,
                    );
                }
                if let Some(account) = self.find_account(id).filter(|a| !page_loads && self.unlocked()
                    && self.rejoin_on(a, info.1.preset_id) && !a.cookie.is_empty())
                    && let Some(target) = info.1.target.clone()
                    && self.game_ban_of(&account, Some(target.place_id)).is_none()
                    && !self.rejoin.last_verified_restart.borrow().contains_key(&id)
                {
                    let check = self.rejoin.verification.borrow().get(&info.0)
                        .filter(|v| Rc::ptr_eq(&v.0, &info.1) && v.1 == at).map(|v| v.2.clone());
                    let answer = check.as_ref().and_then(|v| v.answer.borrow().clone());
                    let age = now.secs_since(check.as_ref().map_or(at, |v| v.at));
                    if age >= 60.0 && (check.is_none() || answer.is_some()) {
                        let slot = self.spawn_check_join(account, target, "Waiting for manual verification", Cancel::new());
                        self.rejoin.verification.borrow_mut().insert(info.0, (info.1.clone(), at, JoinCheck { answer: slot, at: now }));
                    } else if (0.0..60.0).contains(&age) && answer.flatten().as_ref().is_some_and(verified_join) {
                        self.rejoin.verification.borrow_mut().remove(&info.0);
                        // Reopen the exact launch that was checked, including a requested server.
                        let asked = self.ask_close_with(Some(id), info.0, Cause::BotCheck, Then::Reopen(target), false, || {
                            remove_launch(&mut self.rejoin.check_held.borrow_mut(), &info.1);
                        });
                        if asked.closing() {
                            self.rejoin.last_verified_restart.borrow_mut().insert(id, now);
                            self.push_state();
                        }
                    }
                } else {
                    self.rejoin.verification.borrow_mut().remove(&info.0);
                }
                continue;
            }
            // Not in after join_check_after: Roblox says why only in the window (a game's ban is Join Error 600) and logs
            // nothing, so its join API is asked. A ban or refusal stops auto-rejoin; a place in a full game's line keeps
            // the window; any other answer leaves it to GET_IN_TIMEOUT.
            if stuck_joining
                && let Some(wanted) = info.1.target.clone()
                && let Some(asking) = self.find_account(id).filter(|a| !a.cookie.is_empty())
                && now.secs_since(state.at) >= secs(self.join_check_after(&asking, &wanted))
                && !self.rejoin.game_ban_noted.borrow().contains(&info.0)
            {
                // Asked again after JOIN_CHECK_RETRY without an answer (often no network after a wake), and every
                // QUEUE_RECHECK while in line.
                let asked = self.rejoin.join_checks.borrow().get(&info.0).cloned();
                let answer_now: Option<Option<JoinAnswer>> = asked.as_ref().and_then(|a| a.answer.borrow().clone());
                let in_line_answer = match &answer_now {
                    Some(Some(r)) if r.queue_position.is_some_and(|q| q > 0) => Some(r.clone()),
                    _ => None,
                };
                let asked_at = asked.as_ref().map(|a| a.at);
                let since_asked = asked_at.map(|at| now.secs_since(at)).unwrap_or(0.0);
                if asked.is_none()
                    || (matches!(answer_now, Some(None)) && since_asked >= secs(JOIN_CHECK_RETRY))
                    || (in_line_answer.is_some() && since_asked >= secs(QUEUE_RECHECK))
                {
                    match &in_line_answer {
                        Some(r) => {
                            self.rejoin.in_line.borrow_mut().insert(info.0, r.clone());
                        }
                        None => {
                            self.rejoin.in_line.borrow_mut().remove(&info.0);
                        }
                    }
                    let why = if in_line_answer.is_some() { "A join in a full game's line, asked again" } else { "A join that never got in, asked again" };
                    let slot = self.spawn_check_join(asking.clone(), wanted.clone(), why, Cancel::new());
                    self.rejoin.join_checks.borrow_mut().insert(info.0, JoinCheck { answer: slot, at: now });
                    continue;
                }
                if let Some(Some(r)) = &answer_now
                    && r.banned()
                {
                    self.rejoin.game_ban_noted.borrow_mut().insert(info.0);
                    // The end from Roblox's ban record, else a timed ban noted earlier keeps its own.
                    let until = r.creator_ban().and_then(|b| b.until).or_else(|| self.game_ban_of(&asking, Some(wanted.place_id)).and_then(|b| b.until));
                    self.note_game_ban(asking.id, Some(wanted.place_id), r.reason(), info.1.started_at.get(), until);
                    continue;
                }
                if let Some(result) = &answer_now {
                    self.forget_ban_if_let_in(asking.id, wanted.place_id, result.as_ref());
                }
                // A private server's join is asked as its public game's, so only a ban counts from that answer.
                if let Some(Some(said)) = &answer_now
                    && wanted.link_code.is_none()
                    && wanted.share_code.is_none()
                    && wanted.access_code.is_none()
                {
                    // Refused a plain join (no server) to one of a game's other places: a game may take players there
                    // only by its own teleport, from its start place (a lobby). The window is opened again there.
                    let start = (said.status == Some(12) && wanted.job_id.is_none() && wanted.follow.is_none())
                        .then(|| self.controller.games.borrow().get(&wanted.place_id).cloned().flatten().map(|g| g.place_id))
                        .flatten()
                        .filter(|p| *p > 0 && *p != wanted.place_id);
                    if let Some(start) = start {
                        let place = wanted.place_id;
                        let to = GameTarget { place_id: start, ..Default::default() };
                        let asked = self.ask_close_with(Some(asking.id), info.0, Cause::Switch, Then::Reopen(to), false, || {
                            log::note(&format!(
                                "Rejoin: window {} refused a plain join to place {place} (status 12), not its game's start place; opened again at the start place {start}.",
                                info.0
                            ));
                        });
                        if asked.closing() {
                            continue;
                        }
                    }
                    // A new window would only be refused again, every minute for good. The window stays; why is said once.
                    if said.refused() {
                        let newly_refused = add_launch(&mut self.rejoin.join_refused.borrow_mut(), &info.1);
                        if newly_refused {
                            log::note(&format!(
                                "Rejoin: window {} refused by Roblox's join answer (status {}); its window left open, not tried again.",
                                info.0,
                                said.status.map(|s| s.to_string()).unwrap_or_default()
                            ));
                        }
                        if newly_refused && self.rejoin_on(&asking, info.1.preset_id) {
                            let n = self.name(&asking);
                            let why = join_refusal_words(said.status, said.message.as_deref());
                            self.notify(&l::f("{0} can't get into the game, so Bloxkeep doesn't try again: {1}", &[&n, &why]), "warn", "drop", asking.id, true, None);
                        }
                        continue;
                    }
                    // In a full game's line: a new window would start at its end.
                    if said.queue_position.is_some_and(|q| q > 0) {
                        continue;
                    }
                }
            }
            // Stuck on a game's ban (Join Error 600): left as it is, not closed by the timeout below.
            if self.rejoin.game_ban_noted.borrow().contains(&info.0) {
                continue;
            }
            // Roblox's error box has no Reconnect for this code: the window stays, and why is said once (not for a drop
            // from before this run).
            if state.status == "disconnected"
                && let Some(refused) = state.reason
                && roblox_wont_reconnect(Some(refused))
            {
                let newly_kept = self.rejoin.no_rejoin_told.borrow_mut().insert(info.0);
                if newly_kept {
                    log::note(&format!("Rejoin: window {} disconnected with code {refused}, which Roblox doesn't reconnect after; left open.", info.0));
                }
                if newly_kept
                    && state.at >= self.relaunch.started.get()
                    && let Some(kept) = self.find_account(id)
                    && self.rejoin_on(&kept, info.1.preset_id)
                {
                    let n = self.name(&kept);
                    let why = super::activity::kick_reason(refused);
                    self.notify(&l::f("{0} isn't rejoined ({1}): Roblox doesn't allow reconnecting after this.", &[&n, &why]), "warn", "drop", kept.id, true, None);
                }
                continue;
            }
            // (Still disconnected after the wait the person set, 3 s at least: a window that got into a game by itself
            // meanwhile, as a game moving between servers does, is no longer "disconnected" and is left alone.)
            let wait = self.vault(|d| d.settings.rejoin_wait_seconds).unwrap_or(0).max(3) as f64;
            let waiting = state.status == "disconnected" && !signed_in_elsewhere(state.reason) && now.secs_since(state.at) < wait;
            if waiting && wait > 3.0 && self.rejoin.rejoin_wait_noted.borrow_mut().insert(info.0) {
                log::note(&format!(
                    "Rejoin: window {} disconnected (code {}); waiting {} s before closing it, as set.",
                    info.0,
                    state.reason.map(|c| c.to_string()).unwrap_or_else(|| "none".into()),
                    wait as i64
                ));
            }
            if state.status != "disconnected" && self.rejoin.rejoin_wait_noted.borrow_mut().remove(&info.0) {
                log::note(&format!("Rejoin: window {} is {} again by itself within the wait; left as it is.", info.0, state.status));
            }
            let dropped = state.status == "disconnected" && !signed_in_elsewhere(state.reason) && now.secs_since(state.at) >= wait;
            // Taken by another device (273): never fought while that device plays. Once Roblox's own status says the
            // account is in no game any more, the other device has left: the window here is a drop like any other.
            let free_again = self.find_account(id).is_some_and(|a| self.free_again(&a, &state));
            let dropped = dropped || free_again;
            // One the person started in the window is theirs: closing it would reopen the game Bloxkeep opened instead.
            // On Roblox's home screen every game is the person's own pick, so only a drop counts there.
            let never_got_in = stuck_joining && info.1.target.is_some() && now.secs_since(state.at) >= secs(GET_IN_TIMEOUT);
            // A chosen server Roblox's join answer says ended or full: another one at once, not after GET_IN_TIMEOUT.
            let server_gone = stuck_joining
                && info.1.target.as_ref().is_some_and(|t| t.job_id.as_deref().is_some_and(|j| !j.is_empty()))
                && self.rejoin.join_checks.borrow().get(&info.0).is_some_and(|gone| {
                    gone.answer.borrow().as_ref().is_some_and(|a| a.as_ref().is_some_and(|a| a.ended() || (a.full() && !a.queue_position.is_some_and(|q| q > 0))))
                });
            // A teleport that started three minutes ago (TELEPORT_DEAD) and never arrived: failed, whatever Roblox's status says.
            let teleport_dead = (state.status == "ingame" || state.status == "joining") && state.teleport_started.is_some_and(|t| now.secs_since(t) >= secs(TELEPORT_DEAD));
            if teleport_dead && self.rejoin.rejoin_cause_noted.borrow_mut().insert(info.0) {
                log::note(&format!("Rejoin: window {} started a teleport {} s ago and never reached a server; taken as dropped.", info.0, secs(TELEPORT_DEAD) as i64));
            }
            let never_got_in = never_got_in || server_gone || teleport_dead;
            // No rejoin follows (should_rejoin, the same rule): the window stays rather than closing for nothing.
            let account = self.find_account(id);
            let held = match &account {
                None => Some("account gone"),
                Some(a) => self.held_back(a, &info.1, Some(&state), false),
            };
            if free_again && self.rejoin.rejoin_cause_noted.borrow_mut().insert(info.0) {
                log::note(&format!(
                    "Rejoin: window {} was taken by another device; Roblox says the account is in no game now, {}.",
                    info.0,
                    held.map_or_else(|| "so it is rejoined".to_string(), |why| format!("but it isn't rejoined ({why})"))
                ));
            }
            let go = (dropped || never_got_in) && held.is_none();
            if !go {
                // Once per drop: why it doesn't lead to a rejoin.
                if let Some(why) = held.filter(|_| (dropped || never_got_in) && self.rejoin.rejoin_held_noted.borrow_mut().insert(info.0, state.at) != Some(state.at)) {
                    self.note_drop_lines(id, info.0, "dropped, left open (not rejoined)");
                    log::note(&format!(
                        "Rejoin: window {} {}, left open ({why}).",
                        info.0,
                        if dropped {
                            format!("disconnected (code {})", state.reason.map(|c| c.to_string()).unwrap_or_else(|| "none".into()))
                        } else {
                            "never got into its game".to_string()
                        }
                    ));
                }
                continue;
            }
            let account = account.expect("checked above");
            let target_job = info.1.target.as_ref().and_then(|t| t.job_id.clone());
            // Not trying again before Roblox's answer is in (asked at join_check_after, above).
            if never_got_in
                && let Some(pending) = self.rejoin.join_checks.borrow().get(&info.0)
                && pending.answer.borrow().is_none()
            {
                continue;
            }
            // Roblox's join answer for a window that never got in, when it said why (not "wait" or "go in"): the
            // window shows those words and code, so the alert says them too.
            let not_in_answer = (!dropped).then(|| self.rejoin.join_checks.borrow().get(&info.0).and_then(|c| c.answer.borrow().clone().flatten())).flatten();
            let not_in_why = not_in_answer
                .as_ref()
                .filter(|a| !matches!(a.status, None | Some(0) | Some(1) | Some(2)) && !a.server_gone)
                .map(|a| join_refusal_words(a.status, a.message.as_deref()));
            // Why the server picked didn't take it, as Roblox's answer said: the alert names it.
            let server_why = match &not_in_answer {
                Some(a) if a.ended() => l::t("the server has closed"),
                Some(a) if a.full() => l::t("the server is full"),
                Some(a) if !matches!(a.status, None | Some(0) | Some(1) | Some(2)) => join_refusal_words(a.status, a.message.as_deref()),
                _ if teleport_dead => l::t("its teleport never reached a server"),
                _ => l::f("no server took it within {0} s", &[&GET_IN_TIMEOUT.as_secs()]),
            };
            let why = if dropped {
                DropWhy::Dropped
            } else if teleport_dead {
                DropWhy::DeadTeleport
            } else {
                DropWhy::NeverGotIn
            };
            self.ask_close_with(Some(account.id), info.0, Cause::Drop(why), Then::Rejoin, false, || {
                log::note(&format!(
                    "Rejoin: account {} closing window {} to rejoin, {}.",
                    short(account.id),
                    info.0,
                    if dropped {
                        format!(
                            "disconnected (code {}{})",
                            state.reason.map(|c| c.to_string()).unwrap_or_else(|| "none".into()),
                            if state.kick_message.as_deref().is_some_and(|m| !m.is_empty()) { ", kicked with a message" } else { "" }
                        )
                    } else if server_gone {
                        "its chosen server ended or is full".to_string()
                    } else {
                        format!("no server after {} s", GET_IN_TIMEOUT.as_secs())
                    }
                ));
                self.note_drop_lines(
                    account.id,
                    info.0,
                    &if dropped {
                        format!("dropped, code {}, closed to rejoin", state.reason.map(|c| c.to_string()).unwrap_or_else(|| "none".into()))
                    } else if teleport_dead {
                        "a teleport that never reached a server, closed to rejoin".to_string()
                    } else {
                        "never got into its game, closed to rejoin".to_string()
                    },
                );
                // Said as what it was: on 2026-10-21 a game's "DataStore lock lost, please rejoin the game." went out as
                // "Lost connection".
                let n = self.name(&account);
                let text = if !dropped {
                    if target_job.is_some() {
                        l::f("{0} couldn't get into that server, joining another: {1}", &[&n, &server_why])
                    } else if let Some(said) = &not_in_why {
                        l::f("{0} couldn't get into the game, trying again: {1}", &[&n, said])
                    } else {
                        l::f("{0} couldn't get into the game — trying again…", &[&n])
                    }
                } else if let Some(words) = state.kick_message.as_deref().filter(|m| !m.is_empty()) {
                    l::f("{0} was kicked by the game, rejoining: {1}", &[&n, &words])
                } else if state.reason == Some(267) {
                    l::f("{0} was kicked by the game — rejoining…", &[&n])
                } else if state.reason == Some(SERVER_SHUTDOWN) {
                    l::f("{0}'s server shut down — joining another one…", &[&n])
                } else if let Some(lost) = state.reason.filter(|c| lost_connection(*c)) {
                    let _ = lost;
                    l::f("{0} lost connection — restarting Roblox…", &[&n])
                } else if let Some(other) = state.reason {
                    let why = super::activity::kick_reason(other);
                    l::f("{0} was disconnected ({1}) — restarting Roblox…", &[&n, &why])
                } else {
                    l::f("{0} dropped out of the game, reason unknown — restarting Roblox…", &[&n])
                };
                // Held by Roblox's human check: it was said at the check, and it goes back only once Roblox lets it in.
                if has_launch(&self.rejoin.check_held.borrow(), &info.1) {
                    log::note(&format!("Rejoin: account {} dropped while held by Roblox's human check; no rejoin until Roblox lets it in.", short(account.id)));
                } else {
                    self.notify(&text, "info", "drop", account.id, true, None);
                }
            });
        }
    }

    /// Windows that dropped out of their game while Auto-rejoin is off: nothing brings them back, so the person is told,
    /// once per drop and in one message for all that fell together. Only once Roblox's own reconnect had its chance
    /// (OFF_DROP_WAIT), and only for drops since Bloxkeep started.
    fn tell_off_drops(&self, now: Stamp) {
        let mut due = false;
        let mut fell: Vec<(i32, Stamp, Account)> = Vec::new();
        for (id, info) in running(self) {
            let Some(state) = log_of(self, info.0) else { continue };
            let age = now.secs_since(state.at);
            if state.status != "disconnected"
                || signed_in_elsewhere(state.reason)
                // (Each has news of its own.)
                || self.anti_afk.idle_kick_reported.borrow().contains(&info.0)
                || state.banned_by_game
                || state.at < self.relaunch.started.get()
                || age < OFF_DROP_TOGETHER
                || self.close_desk.closing_of(info.0).is_some()
                || self.rejoin.off_drop_told.borrow().get(&info.0) == Some(&state.at)
            {
                continue;
            }
            let Some(account) = self.find_account(id) else { continue };
            if self.held_back(&account, &info.1, Some(&state), false) != Some("auto-rejoin off") {
                continue;
            }
            due |= age >= OFF_DROP_WAIT;
            fell.push((info.0, state.at, account));
        }
        if !due {
            return;
        }
        self.rejoin.off_drop_told.borrow_mut().extend(fell.iter().map(|(pid, at, _)| (*pid, *at)));
        let accounts: Vec<Account> = fell.into_iter().map(|(_, _, a)| a).collect();
        if let [account] = &accounts[..] {
            let n = self.name(account);
            self.notify(&l::f("{0} isn't rejoined: it was disconnected, and Auto-rejoin is off.", &[&n]), "warn", "drop", account.id, true, None);
        } else {
            let n = self.names(&accounts);
            let text = l::p(
                accounts.len() as i64,
                "{0} account was disconnected and isn't rejoined, as Auto-rejoin is off: {1}",
                "{0} accounts were disconnected and aren't rejoined, as Auto-rejoin is off: {1}",
                &[&accounts.len(), &n],
            );
            self.notify(&text, "warn", "drop", Guid::nil(), true, None);
        }
    }

    /// The accounts Roblox says can't play the game, with why. An unknown game, no sign-in or no answer in time: none.
    pub async fn unplayable(self: &Rc<Self>, accounts: &[Account], place_id: i64, ct: &Cancel) -> Res<Vec<(Account, String)>> {
        let asking: Vec<Account> = accounts.iter().filter(|a| !a.cookie.is_empty() && a.cookie_valid != Some(false)).cloned().collect();
        if asking.is_empty() {
            return Ok(Vec::new());
        }
        let limit = linked(ct, PLAYABILITY_LIMIT);
        let timed_out = |limit: &Cancel| limit.is_cancelled() && !ct.is_cancelled();
        if !self.has_game(place_id, false) {
            // LoadGamesAsync(...).WaitAsync(limit): given up on (not called off) when the limit comes first.
            let load = self.load_games(vec![(place_id, 0)], false);
            // Told to stop once the game is in, so the waiting task doesn't go on polling until the limit for nothing.
            let loaded = Cancel::new();
            let wait = {
                let (l2, loaded) = (limit.clone(), loaded.clone());
                async move {
                    while !l2.is_cancelled() && !loaded.is_cancelled() {
                        rt::sleep(Duration::from_millis(25)).await;
                    }
                }
            };
            futures::pin_mut!(load);
            futures::pin_mut!(wait);
            match futures::future::select(load, wait).await {
                futures::future::Either::Left((done, _)) => {
                    loaded.cancel();
                    done?
                }
                futures::future::Either::Right(_) => {
                    if timed_out(&limit) {
                        log::note(&format!("Playability of place {place_id}: no answer within {} s; not asked.", PLAYABILITY_LIMIT.as_secs()));
                        return Ok(Vec::new());
                    }
                    return Err(Fail::other("cancelled"));
                }
            }
        }
        let universe = self.controller.games.borrow().get(&place_id).and_then(|g| g.as_ref()).map(|g| g.universe_id);
        let Some(universe) = universe.filter(|u| *u > 0) else {
            return Ok(Vec::new());
        };
        let ask = self.rejoin.ask_playability.borrow().clone();
        // Eight at a time (SemaphoreSlim(8)); answers in the accounts' order.
        let asked: Vec<(Account, Res<Option<Playability>>)> = futures::stream::iter(asking.iter().cloned())
            .map(|account| {
                let (ask, limit, outer) = (ask.clone(), limit.clone(), ct.clone());
                async move {
                    if limit.is_cancelled() {
                        let answer = if outer.is_cancelled() { Err(Fail::other("cancelled")) } else { Ok(None) };
                        return (account, answer);
                    }
                    let a = account.clone();
                    let answer = rt::blocking(move || match ask {
                        Some(f) => f(&a, universe, &limit),
                        None => roblox_api::get_playability(&a.cookie, &a.realm, universe, &limit),
                    })
                    .await;
                    let answer = match answer {
                        Ok(p) => Ok(p),
                        // Expected errors, or the limit (not the caller) calling it off: no answer.
                        Err(ex) if roblox_api::is_expected_error(&ex) && !(is_fail_kind(&ex, roblox_api::TASK_CANCELED_EXCEPTION) && outer.is_cancelled()) => Ok(None),
                        Err(ex) if is_fail_kind(&ex, roblox_api::TASK_CANCELED_EXCEPTION) && !outer.is_cancelled() => Ok(None),
                        Err(ex) => Err(ex),
                    };
                    (account, answer)
                }
            })
            .buffered(8)
            .collect()
            .await;
        let mut answers: Vec<(Account, Option<Playability>)> = Vec::new();
        for (account, answer) in asked {
            answers.push((account, answer?));
        }
        let unanswered = answers.iter().filter(|x| x.1.is_none()).count();
        let refused_here = answers.iter().filter(|x| x.1.as_ref().is_some_and(|a| !a.playable)).count();
        if unanswered > 0 || refused_here > 0 {
            let mut statuses: Vec<String> = Vec::new();
            for s in answers.iter().filter_map(|x| x.1.as_ref().filter(|a| !a.playable)).map(|a| a.status.map(|s| s.to_string()).unwrap_or_else(|| "?".into())) {
                if !statuses.contains(&s) {
                    statuses.push(s);
                }
            }
            log::note(&format!(
                "Playability of place {place_id}: {refused_here} of {} account(s) can't play{}, {unanswered} unanswered.",
                asking.len(),
                if refused_here > 0 { format!(" (status {})", statuses.join(", ")) } else { String::new() }
            ));
        }
        Ok(answers.into_iter().filter_map(|(acc, a)| a.filter(|a| !a.playable).map(|a| (acc, playability_why(&a)))).collect())
    }

    /// check_join run on its own; its answer lands in the slot (as C#'s Task kept with the window).
    pub fn spawn_check_join(self: &Rc<Self>, account: Account, target: GameTarget, why: &str, ct: Cancel) -> JoinSlot {
        let slot: JoinSlot = Rc::new(RefCell::new(None));
        let (app, s, why) = (self.clone(), slot.clone(), why.to_string());
        rt::spawn(async move {
            let answer = app.check_join(&account, &target, &why, &ct).await;
            *s.borrow_mut() = Some(answer);
        });
        slot
    }

    /// Log typed join results only. Messages and statusData can contain arbitrary game or player text.
    pub async fn check_join(self: &Rc<Self>, account: &Account, target: &GameTarget, why: &str, ct: &Cancel) -> Option<JoinAnswer> {
        match self.ask_join_once(account, target, ct).await {
            Ok(mut answer) => {
                // A bare 211 (no ban record) is a refusal only if the game's start place refuses too: one of a game's
                // other places answered 211 for a join to a full server (JoinAnswer::start_status). Asked again later
                // when the start place can't be known or asked. Never a ban: that takes Roblox's ban record.
                if answer.bare_211() {
                    match self.start_place_of(target.place_id).await {
                        Some(start) if start == target.place_id => {}
                        None => {
                            log::note(&format!("{why}: Roblox answered 211 without a ban record; the game's start place isn't known yet, so it is asked again."));
                            return None;
                        }
                        Some(start) => {
                            let at_start = GameTarget { place_id: start, ..Default::default() };
                            match self.ask_join_once(account, &at_start, ct).await {
                                Ok(there) if there.banned() => {
                                    log::note(&format!("{why}: Roblox answered 211 here and a ban at the game's start place {start}."));
                                    answer.data = there.data.clone();
                                }
                                Ok(there) if there.status.is_some() => {
                                    log::note(&format!(
                                        "{why}: Roblox answered 211 here and status {} at the game's start place {start}, without a ban record: not a ban.",
                                        there.status.unwrap_or_default()
                                    ));
                                    answer.start_status = there.status;
                                }
                                _ => {
                                    log::note(&format!("{why}: Roblox answered 211 without a ban record; the game's start place {start} gave no answer, so it is asked again."));
                                    return None;
                                }
                            }
                        }
                    }
                }
                // A server named and refused without a ban: that server is gone (JoinAnswer::server_gone).
                if target.job_id.as_deref().is_some_and(|j| !j.is_empty()) && answer.status == Some(12) && !answer.banned() {
                    answer.server_gone = true;
                }
                // How it went, at the weight it has: a ban or a refusal is an error, an ended server a warning.
                // (`result=` and `join-code=` are fixed words a reader of many logs can search for.)
                let result = if answer.banned() {
                    "game-ban"
                } else if answer.challenge.is_some() {
                    "challenge"
                } else if answer.ended() {
                    "server-ended"
                } else if answer.full() {
                    "full"
                } else if answer.refused() {
                    "refused"
                } else if answer.status.is_none() {
                    "no-status"
                } else {
                    "answered"
                };
                let message = format!(
                    "{why}: Roblox answered {}, status {}: {}{}{}{}{} result={result}",
                    answer.http,
                    answer.status.map(|s| s.to_string()).unwrap_or_default(),
                    answer.message.as_deref().unwrap_or("(no message)"),
                    answer.data.as_ref().map(|d| format!(", statusData {d}")).unwrap_or_default(),
                    match answer.creator_ban().filter(|_| answer.banned()) {
                        Some(b) => format!(
                            " (a ban by the game, Roblox's ban record{})",
                            b.until.map(|u| format!(", until {} UTC", ban_time(u))).unwrap_or_else(|| ", for good".into())
                        ),
                        None if answer.banned() => " (a ban by the game, Roblox's words)".into(),
                        None => String::new(),
                    },
                    if answer.server_gone { " (that server is gone)" } else { "" },
                    answer.code().map(|c| format!(" join-code={c}")).unwrap_or_default()
                );
                match result {
                    "game-ban" | "refused" | "challenge" => log::write(&message),
                    "no-status" | "server-ended" => log::warn(&message),
                    _ => log::note(&message),
                }
                // No status: the request itself was refused (rate limit, server error, sign-in), so it is asked again.
                if answer.status.is_none() && !answer.banned() { None } else { Some(answer) }
            }
            Err(ex) => {
                log::warn(&format!("Roblox join: account {} place={} no answer ({why}, {}).", short(account.id), target.place_id, roblox_api::fail_type_name(&ex)));
                None
            }
        }
    }

    pub(crate) async fn ask_join_once(self: &Rc<Self>, account: &Account, target: &GameTarget, ct: &Cancel) -> Res<JoinAnswer> {
        let ask = self.rejoin.ask_join.borrow().clone();
        let (a, t, c) = (account.clone(), target.clone(), ct.clone());
        rt::blocking(move || match ask {
            Some(f) => f(&a, &t, &c),
            None => roblox_api::join_check(&a.cookie, t.place_id, t.job_id.as_deref(), &a.realm, &c, None),
        })
        .await
    }

    /// The game's start place (its root place) for a place, looked up when not known yet; None when Roblox doesn't say.
    async fn start_place_of(self: &Rc<Self>, place_id: i64) -> Option<i64> {
        let known = |app: &Rc<Self>| app.controller.games.borrow().get(&place_id).cloned().flatten().map(|g| g.place_id).filter(|p| *p > 0);
        if let Some(start) = known(self) {
            return Some(start);
        }
        let _ = self.load_games(vec![(place_id, 0)], false).await;
        known(self)
    }

    /// Roblox answered the join without a ban record (Roblox's own window would show no ban either): a ban noted for this
    /// game is over, or was never one (noted from a bare 211 by an older Bloxkeep).
    fn forget_ban_if_let_in(&self, account_id: Guid, place_id: i64, answer: Option<&JoinAnswer>) -> bool {
        // Let in, or refused without a ban record. A full game (status 6) or a line says nothing either way.
        if !answer.is_some_and(|a| !a.banned() && matches!(a.status, Some(2) | Some(12))) {
            return false;
        }
        let Some(account) = self.find_account(account_id) else {
            return false;
        };
        let gone: Vec<i64> = account.game_bans.iter().filter(|b| self.same_game(b.place_id, place_id)).map(|b| b.place_id).collect();
        if gone.is_empty() {
            return false;
        }
        let _ = self.update_account(account_id, |a| a.game_bans.retain(|b| !gone.contains(&b.place_id)));
        log::note(&format!("Game ban: account {}'s ban from place {place_id} is over (Roblox's join answer holds no ban).", short(account_id)));
        self.persist_soon();
        self.push_state();
        true
    }

    /// A game's ban may last a day: before opening, Roblox's join answer says whether a noted one is over. No answer
    /// within GAME_BAN_RECHECK_LIMIT keeps the ban.
    pub async fn recheck_game_bans(self: &Rc<Self>, accounts: &[Account], target: &GameTarget, ct: &Cancel) -> Res<()> {
        let asking: Vec<Account> = accounts.iter().filter(|acc| self.game_ban_of(acc, Some(target.place_id)).is_some() && !acc.cookie.is_empty()).cloned().collect();
        if asking.is_empty() {
            return Ok(());
        }
        let limit = linked(ct, GAME_BAN_RECHECK_LIMIT);
        self.progress(Some(&l::t("Asking Roblox whether the game's ban still stands…")));
        let answers = futures::future::join_all(asking.iter().map(|acc| self.check_join(acc, target, "A game's ban noted before, asked before opening", &limit))).await;
        self.progress(None);
        for (acc, answer) in asking.iter().zip(answers.iter()) {
            self.forget_ban_if_let_in(acc.id, target.place_id, answer.as_ref());
        }
        Ok(())
    }

    /// Noted with the account so auto-rejoin stops trying that game, and notified. Getting in again later drops it
    /// (forget_lifted_game_bans).
    /// `since`: when the window opened: a ban noted since is this one, seen again after Bloxkeep restarted with the
    /// window still open, and isn't told again.
    /// `until`: when a timed ban ends (GameBan::until); None for a permanent one.
    pub fn note_game_ban(&self, account_id: Guid, place_id: Option<i64>, message: Option<String>, since: Stamp, until: Option<Stamp>) {
        let Some(place) = place_id.filter(|p| *p > 0) else {
            return;
        };
        let Some(account) = self.find_account(account_id) else {
            return;
        };
        let known = self.game_ban_of(&account, Some(place));
        if let Some(known) = known.as_ref().filter(|k| k.at >= since) {
            if (known.message.is_none() && message.is_some()) || (known.until.is_none() && until.is_some()) {
                let known_place = known.place_id;
                let _ = self.update_account(account_id, |a| {
                    if let Some(b) = a.game_bans.iter_mut().find(|b| b.place_id == known_place) {
                        if b.message.is_none() {
                            b.message = message.clone();
                        }
                        if b.until.is_none() {
                            b.until = until;
                        }
                    }
                });
                self.persist_soon();
                self.push_state();
            }
            return;
        }
        // Roblox's join answer carries none of the game's words: the earlier ones are kept.
        let message = message.or_else(|| known.and_then(|k| k.message));
        let game_name = self.controller.games.borrow().get(&place).and_then(|g| g.as_ref()).map(|g| g.name.clone());
        let game = match game_name.as_deref().filter(|n| !n.is_empty()) {
            Some(name) => name.to_string(),
            None => l::f("Place {0}", &[&place]),
        };
        let gone: Vec<i64> = account.game_bans.iter().filter(|b| self.same_game(b.place_id, place)).map(|b| b.place_id).collect();
        let _ = self.update_account(account_id, |a| {
            a.game_bans.retain(|b| !gone.contains(&b.place_id));
            a.game_bans.push(GameBan { place_id: place, game_name: game_name.clone(), at: Stamp::utc_now(), message: message.clone(), until });
        });
        let with_words = message.as_deref().is_some_and(|m| !m.is_empty());
        log::note(&format!(
            "Game ban: account {} banned from place {place}{}{}; no rejoins there.",
            short(account_id),
            if with_words { ", with the game's message" } else { "" },
            until.map(|u| format!(" until {} UTC", ban_time(u))).unwrap_or_default()
        ));
        self.persist_soon();
        let n = self.name(&account);
        let text = match (message.as_deref().filter(|m| !m.is_empty()), until) {
            (Some(m), Some(u)) => l::f("{0} was banned from {1} by the game until {2}: {3}", &[&n, &game, &ban_end_local(u), &m]),
            (Some(m), None) => l::f("{0} was banned from {1} by the game: {2}", &[&n, &game, &m]),
            (None, Some(u)) => l::f("{0} was banned from {1} by the game until {2}.", &[&n, &game, &ban_end_local(u)]),
            (None, None) => l::f("{0} was banned from {1} by the game.", &[&n, &game]),
        };
        self.notify(&text, "error", "gameBan", account_id, true, None);
        self.push_state();
    }

    /// Only a window the join answer showed stuck on the ban (Join Error 600): one opened into a game that banned the
    /// account once may well get in.
    pub fn banned_window(&self, account: &Account, run: &Run) -> Option<GameBan> {
        let stuck = self.rejoin.game_ban_noted.borrow().contains(&run.0)
            && log_of(self, run.0).is_some_and(|l| l.status == "joining" && l.job_id.is_none() && !l.person_started);
        if stuck { self.game_ban_of(account, run.1.target.as_ref().map(|t| t.place_id)) } else { None }
    }

    /// Any place of the game: a game's ban holds in all of them. A timed ban past its end holds no longer.
    pub fn game_ban_of(&self, account: &Account, place_id: Option<i64>) -> Option<GameBan> {
        let place = place_id?;
        let now = Stamp::utc_now();
        account.game_bans.iter().find(|b| self.same_game(b.place_id, place) && !b.until.is_some_and(|u| u <= now)).cloned()
    }

    pub fn forget_lifted_game_bans(&self) {
        // A timed ban whose end has passed: forgotten, so the account's card and the warning before opening go too.
        let now = Stamp::utc_now();
        for account in self.vault(|d| d.accounts.clone()).unwrap_or_default() {
            let ended: Vec<GameBan> = account.game_bans.iter().filter(|b| b.until.is_some_and(|u| u <= now)).cloned().collect();
            for ban in ended {
                let _ = self.update_account(account.id, |a| a.game_bans.retain(|b| !(b.place_id == ban.place_id && b.until == ban.until)));
                log::note(&format!(
                    "Game ban: account {}'s ban from place {} is over (it ended {} UTC).",
                    short(account.id),
                    ban.place_id,
                    ban.until.map(ban_time).unwrap_or_default()
                ));
                self.persist_soon();
                self.push_state();
            }
        }
        for (id, info) in running(self) {
            let Some(here) = log_of(self, info.0).filter(|l| l.status == "ingame").and_then(|l| l.place_id) else {
                continue;
            };
            let Some(account) = self.find_account(id).filter(|a| !a.game_bans.is_empty()) else {
                continue;
            };
            // The game it is in now, not the one it was opened into.
            let gone: Vec<i64> = account.game_bans.iter().filter(|b| self.same_game(b.place_id, here)).map(|b| b.place_id).collect();
            if !gone.is_empty() {
                let _ = self.update_account(id, |a| a.game_bans.retain(|b| !gone.contains(&b.place_id)));
                log::note(&format!("Game ban: account {}'s ban from place {here} is over (in the game again).", short(id)));
                self.persist_soon();
                self.push_state();
            }
        }
    }

    pub fn run_due_rejoin(self: &Rc<Self>, now: Stamp) {
        // One client at a time, after the wait between accounts. A multi-account launch lets rejoins go while it waits
        // between two, except of the accounts it is about to open.
        if self.controller.rejoin_queue.borrow().is_empty() {
            return;
        }
        let launch_waiting = self.controller.launch_waiting.borrow().clone();
        if let Some(why) = self.rejoins_held(now) {
            // Logged when the reason a due rejoin waits changes, not every tick.
            let any_due = self.controller.rejoin_queue.borrow().iter().any(|r| r.due <= now);
            if any_due {
                self.note_rejoin_held(Some(why));
            }
            return;
        }
        // One window at a time: the usual pace.
        if self.controller.rejoining.get() || !self.controller.pending.borrow().is_empty() {
            return;
        }
        let due = self
            .controller
            .rejoin_queue
            .borrow()
            .iter()
            .find(|r| r.due <= now && !launch_waiting.as_ref().is_some_and(|w| w.contains(&r.account_id)))
            .cloned();
        let Some(due) = due else {
            return;
        };
        // What the waits above don't cover (close_plan.rs O1, O3): Roblox's own updater running from Bloxkeep, a window
        // of this account still closing. (A Close of it took its rejoin out of the queue: O2 has nothing to add.)
        if let Open::Wait(why) = self.may_open(Who::Auto, Some(due.account_id), now) {
            self.note_rejoin_held(Some(why.words()));
            return;
        }
        if now.secs_since(self.controller.last_session_start.get()) < secs(self.rejoin_spacing(&due)) {
            return;
        }
        // Commit limit all but used up: a new window would crash as it opens (2026-10-22: "cannot commit OS memory",
        // OutOfMemoryGraphics) and rejoin into the same crash every 10 s. It waits for room; said once.
        let warnings_on = self.vault(|d| d.settings.memory_warnings).ok() != Some(false);
        let reader = self.rejoin.read_memory.borrow().clone();
        let short_of_memory = warnings_on && {
            let memory = match reader {
                Some(f) => f(),
                None => system_memory::read(),
            };
            let players = self.processes.last_players.borrow().as_ref().map(|p| p.0.clone()).unwrap_or_default();
            App::virtual_memory_short(&memory, 1, App::client_commit_mb(&players))
        };
        if short_of_memory {
            {
                let mut q = self.controller.rejoin_queue.borrow_mut();
                if let Some(r) = q.iter_mut().find(|r| **r == due) {
                    r.due = now.plus_secs(secs(MEMORY_HOLD_RECHECK));
                }
            }
            let newly_held = self.rejoin.memory_held_told.borrow_mut().insert(due.account_id);
            if newly_held {
                log::note(&format!("Rejoin: account {} waits, Windows' virtual memory is almost full.", short(due.account_id)));
            }
            if newly_held && let Some(held) = self.find_account(due.account_id) {
                let n = self.name(&held);
                self.notify(
                    &l::f(
                        "{0} waits to rejoin: Windows' virtual memory is almost full, so a new Roblox window would crash as it opens. It rejoins once there's room.",
                        &[&n],
                    ),
                    "warn",
                    "rejoinFail",
                    held.id,
                    true,
                    None,
                );
            }
            self.push_state();
            return;
        }
        self.rejoin.memory_held_told.borrow_mut().remove(&due.account_id);
        self.note_rejoin_held(None);
        {
            let mut q = self.controller.rejoin_queue.borrow_mut();
            if let Some(i) = q.iter().position(|r| *r == due) {
                q.remove(i);
            }
        }
        // Set now, not when the task first runs (after this tick): the restarts and server switches below in this same
        // tick must see it, as C#'s RejoinAsync set it at once. Cleared when the task ends, even one that stopped early.
        self.controller.rejoining.set(true);
        // The rejoin under way and its cancel are set now too: C#'s RejoinAsync set them before its first await, so a
        // Close of that account in this same turn (before the task first runs) calls it off (cancel_rejoin_under_way).
        let under_way = Rc::new(due.clone());
        let cts = Cancel::new();
        *self.rejoin.rejoin_in_flight.borrow_mut() = Some(under_way.clone());
        *self.controller.rejoin_cts.borrow_mut() = Some(cts.clone());
        let generation = self.rejoin.rejoin_generation.get() + 1;
        self.rejoin.rejoin_generation.set(generation);
        rt::spawn({
            let app = self.clone();
            async move {
                let _rejoining = crate::core::base::Busy::set(&app.controller.rejoining);
                app.clone().rejoin_taken(due, Some((under_way, cts, generation))).await
            }
        });
    }

    /// What holds every rejoin back for now, in error.log's words.
    pub fn rejoins_held(&self, now: Stamp) -> Option<&'static str> {
        if self.tray.opening_home.get() {
            Some("a home screen opening")
        } else if self.controller.launch_cts.borrow().is_some() && self.controller.launch_waiting.borrow().is_none() {
            Some("a launch under way")
        } else if now < self.controller.sweep_background_until.get() {
            Some("Roblox still closing")
        } else if !self.network_up() {
            Some("no network")
        } else if self.settling() {
            Some("the PC just woke")
        } else if self.roblox_updates.update_reopen_since.get().is_some() {
            Some("Roblox updating (Close, update, reopen)")
        } else {
            None
        }
    }

    fn note_rejoin_held(&self, why: Option<&str>) {
        if self.rejoin.rejoin_held_why.borrow().as_deref() == why {
            return;
        }
        *self.rejoin.rejoin_held_why.borrow_mut() = why.map(str::to_string);
        if let Some(why) = why {
            let now = Stamp::utc_now();
            let due = self.controller.rejoin_queue.borrow().iter().filter(|r| r.due <= now).count();
            log::note(&format!("Rejoin: {due} due rejoin(s) wait: {why}."));
        }
    }

    /// The preset's wait between accounts, else Settings'; 3 s at least.
    fn rejoin_spacing(&self, request: &RejoinRequest) -> Duration {
        let seconds = self
            .preset_for(request.preset_id)
            .and_then(|p| p.delay_seconds)
            .or_else(|| self.vault(|d| d.settings.launch_delay_seconds).ok())
            .unwrap_or(0);
        Duration::from_secs(seconds.max(3) as u64)
    }

    /// Calls off the account's rejoin under way, so Close (an account, a preset, a scheduled stop) wins over it: it opens
    /// nothing and doesn't go back in the queue. Before, only Close all and the lock could stop it.
    /// Returns whether one was under way.
    pub fn cancel_rejoin_under_way(&self, account_id: Guid) -> bool {
        let in_flight = self.rejoin.rejoin_in_flight.borrow().as_ref().map(|r| r.account_id);
        let cts = self.controller.rejoin_cts.borrow().clone();
        match cts {
            Some(cts) if in_flight == Some(account_id) && !cts.is_cancelled() => {
                cts.cancel();
                true
            }
            _ => false,
        }
    }

    pub(crate) async fn rejoin(self: Rc<Self>, request: RejoinRequest) {
        self.rejoin_taken(request, None).await
    }

    /// `taken`: the request, cancel and generation run_due_rejoin already set as under way (None: set here).
    async fn rejoin_taken(self: Rc<Self>, request: RejoinRequest, taken: Option<(Rc<RejoinRequest>, Cancel, u64)>) {
        // Let go of what run_due_rejoin set, if nothing newer took it (a rejoin that stops before starting).
        let let_go = |app: &App, taken: &Option<(Rc<RejoinRequest>, Cancel, u64)>| {
            if let Some((r, _, generation)) = taken {
                if app.rejoin.rejoin_in_flight.borrow().as_ref().is_some_and(|x| Rc::ptr_eq(x, r)) {
                    *app.rejoin.rejoin_in_flight.borrow_mut() = None;
                }
                if app.rejoin.rejoin_generation.get() == *generation {
                    *app.controller.rejoin_cts.borrow_mut() = None;
                }
            }
        };
        let vault = vault_now(&self);
        let account = self.find_account(request.account_id);
        // On its way to another server (server_hop.rs): not sent to another account's server. The switch lasts until its
        // window is in its game (close_desk.rs), or ends here with a rejoin that stops below.
        let hopping = self.close_desk.moving_of(request.account_id);
        let already_open = |app: &App, id: Guid| is_running(app, id) || app.controller.pending.borrow().iter().any(|p| p.account_id == id);
        let stop = match (&vault, &account) {
            (None, _) => Some("locked"),
            (_, None) => Some("account gone"),
            (Some(_), Some(account)) => {
                if account.banned == Some(true) {
                    Some("banned on Roblox")
                } else if !request.restart && !self.rejoin_on(account, request.preset_id) {
                    Some("auto-rejoin off")
                } else if already_open(&self, account.id) {
                    Some("already open")
                // Banned by that game since it was queued: only Join Error 600 again. A followed player's game is checked
                // once they are found (follow_target).
                } else if request.target.follow.is_none() && self.game_ban_of(account, Some(request.target.place_id)).is_some() {
                    Some("banned by the game")
                } else {
                    None
                }
            }
        };
        if let Some(why) = stop {
            log::note(&format!("Rejoin: account {} dropped from the queue ({why}).", short(request.account_id)));
            self.close_desk.stop_moving(request.account_id);
            let_go(&self, &taken);
            return;
        }
        let (Some(_vault), Some(account)) = (vault, account) else {
            let_go(&self, &taken);
            return;
        };
        self.controller.rejoining.set(true);
        log::note(&format!(
            "Rejoin: account {} starting{}{}{}.",
            short(account.id),
            if request.restart {
                " (a restart)"
            } else if hopping {
                " (a server switch)"
            } else {
                ""
            },
            if request.network_retries > 0 { format!(", network try {}", request.network_retries + 1) } else { String::new() },
            if request.open_retries > 0 { format!(", open try {}", request.open_retries + 1) } else { String::new() }
        ));
        // PORT: `_rejoinCts == cts` below is a reference compare; base::Cancel doesn't expose its Arc, so a count of the
        // rejoins that took `rejoin_cts` stands in.
        let (request, cts, generation) = match taken {
            Some(taken) => taken,
            None => {
                let request = Rc::new(request);
                *self.rejoin.rejoin_in_flight.borrow_mut() = Some(request.clone());
                let cts = Cancel::new();
                *self.controller.rejoin_cts.borrow_mut() = Some(cts.clone());
                let generation = self.rejoin.rejoin_generation.get() + 1;
                self.rejoin.rejoin_generation.set(generation);
                (request, cts, generation)
            }
        };
        let ct: Cancel = cts.clone();
        // Back in the queue to try again later, unless it was called off meanwhile.
        let again = |app: &App, next: RejoinRequest| {
            if !ct.is_cancelled() {
                app.controller.rejoin_queue.borrow_mut().push(next);
            }
        };
        let route = super::presence::Route::current();
        let outcome: Res<()> = async {
            // Where a followed player is now. Not found (offline, hidden or full server): waits and looks again.
            let mut target = request.target.clone();
            if target.follow.is_some() {
                match self.follow_target(&account, &request, &ct).await? {
                    Some(found) => target = found,
                    None => return Ok(()),
                }
            }
            // The preset's "Rejoin server": the server another of its accounts plays in, if it has room.
            else if !hopping && let Some(teammate) = self.teammate_target(&account, &request, &ct).await? {
                log::note(&format!("Rejoin: account {} goes to another account's server (Rejoin into).", short(account.id)));
                target = teammate;
            }
            // Banned while it played (the daily check would say so hours later): a new window would only show the ban
            // every few minutes. No clear answer lets the rejoin go on.
            // The account as it is after the follow and teammate waits (the C# held the live one): its cookie now.
            let account = self.find_account(account.id).unwrap_or_else(|| account.clone());
            match self.check_ban(&account).await {
                Ok(Some(true)) => {
                    log::note(&format!("Rejoin: account {} not rejoined, banned on Roblox.", short(account.id)));
                    if let Some(now) = self.find_account(account.id) {
                        self.notify_banned(vec![now]);
                    }
                    self.persist();
                    self.push_state();
                    return Ok(());
                }
                Ok(_) => {}
                Err(ex) if roblox_api::is_expected_error(&ex) => {
                    log::note(&format!("Rejoin: account {}'s ban check got no answer ({}); rejoining anyway.", short(account.id), launch_fail_kind(&ex)));
                }
                Err(ex) => return Err(ex),
            }
            ct.check()?;
            let players: Vec<i32> = roblox_processes::get_player_pids().into_iter().collect();
            self.arm_multi_if_free(&players);
            // Without Multi-Roblox the new client closes the open one, which would then rejoin and close this one: it
            // waits for that one to close, said once.
            if self.would_close_open_one(&players) {
                if self.rejoin.update_held_told.borrow_mut().insert(account.id) {
                    log::warn(&format!(
                        "Rejoin: account {} waits, Multi-Roblox not ready with {} Roblox open; recheck in {} s.",
                        short(account.id),
                        players.len(),
                        UPDATE_HOLD_RECHECK.as_secs()
                    ));
                    let n = self.name(&account);
                    self.notify(
                        &super::said(
                            "{0} waits to rejoin: Multi-Roblox isn't ready, so a new Roblox window would close the one that's open. It rejoins once that one is closed.",
                            "{0} chờ để vào lại: Multi-Roblox chưa sẵn sàng nên cửa sổ Roblox mới sẽ đóng cửa sổ đang mở. Nó sẽ tự vào lại khi cửa sổ đó đóng.",
                            &[&n],
                        ),
                        "warn",
                        "rejoinFail",
                        account.id,
                        true,
                        None,
                    );
                }
                again(&self, RejoinRequest { due: Stamp::utc_now().plus_secs(secs(UPDATE_HOLD_RECHECK)), ..(*request).clone() });
                self.push_state();
                return Ok(());
            }
            let via = self.vault(|d| d.settings.launch_via.clone())?;
            // The account as it is now: a cookie renewed while the follow, teammate or ban checks waited is the one used.
            let Some(account) = self.find_account(account.id) else {
                log::note(&format!("Rejoin: account {} not rejoined, deleted meanwhile.", short(request.account_id)));
                return Ok(());
            };
            self.start_session(&account, Some(target), &via, &ct, true, request.preset_id, request.restart, request.open_retries).await?;
            self.rejoin.update_held_told.borrow_mut().remove(&account.id);
            self.persist();
            self.push_state();
            Ok(())
        }
        .await;

        if let Err(ex) = outcome {
            let network = is_fail_kind(&ex, roblox_api::HTTP_REQUEST_EXCEPTION) || is_fail_kind(&ex, roblox_api::TASK_CANCELED_EXCEPTION) || ex.rate_limited() || ex.server_error();
            if ct.is_cancelled() {
                // Close all, or Close of this account: whatever it ran into meanwhile, nothing to say.
                log::note(&format!("Rejoin: account {}'s rejoin called off.", short(account.id)));
            } else if super::launching::is_update_hold(&ex) {
                // Opening it would update Roblox and close every window open (hold_for_roblox_update): it waits, said once.
                if self.rejoin.update_held_told.borrow_mut().insert(account.id) {
                    log::warn(&format!("Rejoin: account {} waiting for Roblox update, recheck in {} s.", short(account.id), UPDATE_HOLD_RECHECK.as_secs()));
                    let n = self.name(&account);
                    self.notify(
                        &l::f("{0} waits to rejoin: opening it now would make Roblox update and close every Roblox window open. It rejoins once the other windows are closed or Roblox is updated.", &[&n]),
                        "warn",
                        "rejoinFail",
                        account.id,
                        true,
                        None,
                    );
                }
                again(&self, RejoinRequest { due: Stamp::utc_now().plus_secs(secs(UPDATE_HOLD_RECHECK)), ..(*request).clone() });
            } else if matches!(ex, Fail::User(_)) && self.find_account(request.account_id).is_none() {
                // The account was deleted while the ticket was fetched. (Only then: the launcher's "Roblox isn't installed" sentences are
                // Fail::User too, and were taken for a deletion, the rejoin dropped without a word; review 2026-11-13.)
                log::note(&format!("Rejoin: account {} not rejoined, deleted meanwhile.", short(request.account_id)));
            } else if network && request.network_retries < MAX_NETWORK_RETRIES {
                // No connection (often right after sleep) or Roblox busy: try again, each time later; not counted as a
                // rejoin. A refusal is reported below instead: silent retries wouldn't change it.
                let delay = retry_delay(request.network_retries);
                log::warn(&format!(
                    "Rejoin: account {} got no answer ({}); try {} in {} s.",
                    short(account.id),
                    launch_fail_kind(&ex),
                    request.network_retries + 2,
                    delay.as_secs()
                ));
                again(&self, RejoinRequest { due: Stamp::utc_now().plus_secs(secs(delay)), network_retries: request.network_retries + 1, ..(*request).clone() });
            } else if (is_start_error(&ex) || matches!(ex, Fail::User(_))) && request.open_retries < MAX_OPEN_RETRIES {
                // Roblox wouldn't start: most likely its updater swapping the build folder under the launch. Tried again later,
                // as a client that quits before its window is (retry_open); before, the account was left out for good while a
                // drop in game is rejoined (review, 2026-10-30).
                let delay = retry_delay(request.open_retries);
                log::warn(&format!(
                    "Rejoin: account {} Roblox didn't start ({}), try {} in {} s.",
                    short(account.id), launch_fail_kind(&ex), request.open_retries + 2, delay.as_secs()
                ));
                again(&self, RejoinRequest { due: Stamp::utc_now().plus_secs(secs(delay)), open_retries: request.open_retries + 1, ..(*request).clone() });
            } else if roblox_api::is_expected_error(&ex) || is_start_error(&ex) || matches!(ex, Fail::User(_)) {
                log::warn(&format!("Rejoin: account {} attempt failed ({}).", short(account.id), launch_fail_kind(&ex)));
                let mut why: Option<String> = None;
                let mut said = true;
                if ex.cookie_invalid() {
                    // One refused ticket isn't proof of a sign-out (an outage answers 401 for everyone): retried a few
                    // times, then said as a refusal, auto-rejoin staying on.
                    let signed_out = self.confirm_on_route(account.id, &Cancel::new(), false, route).await;
                    match signed_out {
                        false => {
                            if request.network_retries < MAX_TICKET_RETRIES {
                                let delay = retry_delay(request.network_retries);
                                log::note(&format!(
                                    "Rejoin: account {}'s ticket refused, sign-out unconfirmed; try {} in {} s.",
                                    short(account.id),
                                    request.network_retries + 2,
                                    delay.as_secs()
                                ));
                                again(&self, RejoinRequest { due: Stamp::utc_now().plus_secs(secs(delay)), network_retries: request.network_retries + 1, ..(*request).clone() });
                                said = false;
                            } else {
                                why = Some(super::controller::refused_text());
                            }
                        }
                        true => {
                            log::note(&format!("Rejoin: account {} is signed out; auto-rejoin off until it signs in again.", short(account.id)));
                            // Back on by itself once signed in again (signed_in_again).
                            let _ = self.update_account(account.id, |a| {
                                if a.auto_rejoin {
                                    a.rejoin_off_by_sign_out = true;
                                }
                                a.auto_rejoin = false;
                            });
                            self.persist();
                            self.push_state();
                        }
                    }
                }
                if said {
                    log::write(&format!("Rejoin: account {} stopped ({}).", short(account.id), launch_fail_kind(&ex)));
                    let n = self.name(&account);
                    let text = why.unwrap_or_else(|| if is_start_error(&ex) { super::controller::start_error_text(&ex) } else { App::error_text(&ex) });
                    self.notify(&l::f("Couldn't rejoin {0}: {1}", &[&n, &text]), "error", "rejoinFail", account.id, true, None);
                }
            } else {
                log::write(&format!("Rejoin: account {} stopped ({}).", short(account.id), launch_fail_kind(&ex)));
                let n = self.name(&account);
                let text = App::error_text(&ex);
                self.notify(&l::f("Couldn't rejoin {0}: {1}", &[&n, &text]), "error", "rejoinFail", account.id, true, None);
            }
        }
        // finally
        self.controller.rejoining.set(false);
        // What it said while it got ready (Roblox downloading, an update waited for) goes with it, however it ended; a
        // launch under way says its own.
        if self.controller.launch_cts.borrow().is_none() {
            self.progress(None);
        }
        let mine = self.rejoin.rejoin_in_flight.borrow().as_ref().is_some_and(|r| Rc::ptr_eq(r, &request));
        if mine {
            *self.rejoin.rejoin_in_flight.borrow_mut() = None;
        }
        let own_cts = self.rejoin.rejoin_generation.get() == generation && self.controller.rejoin_cts.borrow().is_some();
        if own_cts {
            *self.controller.rejoin_cts.borrow_mut() = None;
        }
    }

    /// The log is the better source while current; one stuck in "joining" is left to Roblox's status again, unless
    /// the person started that game (the status check would close it and reopen Bloxkeep's).
    pub fn log_followed(&self, pid: i32) -> bool {
        log_of(self, pid).is_some_and(|log| !(log.status == "joining" && !log.person_started && log.at.age_secs() > secs(JOINING_TIMEOUT)))
    }

    /// Bloxkeep's own close makes Roblox log a leave first; that leave is not the person's, so auto-rejoin still brings
    /// the client back. 2026-10-17 (0.743): five clients closed this way logged leaveUGCGameInternal and none came back.
    pub fn ended_state(&self, pid: i32) -> Option<ClientState> {
        let log = self.controller.logs.borrow_mut().last_state_of(pid);
        match log {
            Some(l) if l.status == "left" && self.close_desk.own_close(pid) => {
                Some(ClientState { status: "disconnected".into(), reason: None, ..l })
            }
            other => other,
        }
    }

    /// A client open while its account was out of a game for two presence checks is usually on a kick screen: closed
    /// so auto-rejoin starts a fresh one.
    /// `reliable`: accounts whose status came from their own cookie or shows them in a game.
    pub fn detect_disconnected_sessions(&self, reliable: &HashSet<i64>) {
        // Right after sleep everyone looks offline until the network is back; that says nothing about the clients.
        if self.settling() {
            self.controller.offline_strikes.borrow_mut().clear();
            return;
        }
        for (id, info) in running(self) {
            let account = self.find_account(id);
            // A log in its game while Roblox's own status, asked with the account's own sign-in, says it isn't, several
            // checks running: Roblox's "Disconnected" box with no disconnect line logged (a game that failed while loading,
            // a RoALT user's report 2026-11-14). Roblox accounts only: a VNG account's status isn't trusted for this.
            let stuck_in_game = account.as_ref().is_some_and(|a| {
                a.realm == crate::core::roblox_api::realm::GLOBAL
                    && self.controller.logs.borrow().state_of(info.0).is_some_and(|s| {
                        (s.status == "ingame" && s.teleport_started.is_none() && Stamp::utc_now().secs_since(s.at) >= secs(DISCONNECT_GRACE))
                            // A teleport that never reached its next server (Error Code 256 mid-teleport, reported by
                            // many of several apps' users, 2026-11-15: "it doesn't reconnect when this disconnect
                            // prompt pops up, still flags it as in game"): the log goes on saying it is moving.
                            || ((s.status == "ingame" || s.status == "joining") && s.teleport_started.is_some_and(|t| Stamp::utc_now().secs_since(t) >= secs(TELEPORT_GIVE_UP)))
                    })
                    && self.controller.presence.borrow().get(&a.user_id).is_some_and(|p| p.r#type == 0 || p.r#type == 1)
            });
            // Otherwise the log is the better source (rejoin_from_logs); a strike from before it was found says nothing.
            if self.log_followed(info.0) && !stuck_in_game {
                self.controller.offline_strikes.borrow_mut().remove(&id);
                continue;
            }
            // A status hidden by privacy settings or a failed request proves nothing; wait for a clear answer.
            if let Some(a) = &account
                && !reliable.contains(&a.user_id)
            {
                continue;
            }
            // Nor one a game banned (Join Error 600, log silent): on 2026-10-21 one was closed here as "Lost connection"
            // two minutes after its ban was told.
            let presence = account.as_ref().and_then(|a| self.controller.presence.borrow().get(&a.user_id).cloned());
            let leave_alone = match &account {
                None => true,
                Some(a) => {
                    !self.rejoin_on(a, info.1.preset_id)
                        || a.banned == Some(true)
                        || info.1.target.is_none()
                        || Stamp::utc_now().secs_since(info.1.started_at.get()) < secs(DISCONNECT_GRACE)
                        || self.game_ban_of(a, Some(rejoin_place(&info.1, log_of(self, info.0).as_ref()))).is_some()
                        || presence.as_ref().is_none_or(|p| p.r#type == 2 || p.r#type == 4)
                        // Held on Roblox's human check: out of a game because it waits there, and closing it threw the
                        // check away with the window.
                        || has_launch(&self.rejoin.check_held.borrow(), &info.1)
                        || self.controller.logs.borrow().join_challenged_at(info.0).is_some()
                        || self.controller.logs.borrow().in_game_check_at(info.0).is_some()
                }
            };
            if leave_alone {
                self.controller.offline_strikes.borrow_mut().remove(&id);
                continue;
            }
            let account = account.expect("checked above");
            let strikes = {
                let mut s = self.controller.offline_strikes.borrow_mut();
                let n = s.get(&id).copied().unwrap_or(0) + 1;
                s.insert(id, n);
                n
            };
            let moving = self.controller.logs.borrow().state_of(info.0).is_some_and(|s| s.teleport_started.is_some());
            if strikes < if stuck_in_game && moving { TELEPORT_STRIKES } else if stuck_in_game { STUCK_IN_GAME_STRIKES } else { 2 } {
                continue;
            }
            self.controller.offline_strikes.borrow_mut().remove(&id);
            // Bloxkeep's own close: never taken for Roblox closing it. Not a window already closing (close_plan.rs A2).
            self.ask_close_with(Some(account.id), info.0, Cause::Drop(DropWhy::OutOfGame), Then::Rejoin, false, || {
                log::note(&if stuck_in_game && moving {
                    format!("Rejoin: closing window {} to rejoin, its log says a teleport under way for over {} s but its account was out of a game on {TELEPORT_STRIKES} status checks.", info.0, secs(TELEPORT_GIVE_UP) as i64)
                } else if stuck_in_game {
                    format!("Rejoin: closing window {} to rejoin, its log says in a game but its account was out of one on {STUCK_IN_GAME_STRIKES} status checks.", info.0)
                } else {
                    format!("Rejoin: closing window {} to rejoin, its account was out of a game on two status checks (no log to go by).", info.0)
                });
                self.note_drop_lines(account.id, info.0, if moving { "a teleport under way too long while Roblox says out of a game, closed to rejoin" } else { "no disconnect logged while Roblox says out of a game, closed to rejoin" });
                let n = self.name(&account);
                // Said as what Bloxkeep saw: the close is its own, on Roblox's status and the log.
                let text = if stuck_in_game && moving {
                    l::f("{0} was closed to rejoin: a teleport ran over {1} s while Roblox said it was out of a game", &[&n, &(secs(TELEPORT_GIVE_UP) as i64).to_string()])
                } else if stuck_in_game {
                    l::f("{0} was closed to rejoin: its log said in a game, but Roblox said it was out of one {1} times", &[&n, &STUCK_IN_GAME_STRIKES.to_string()])
                } else {
                    l::f("{0} was closed to rejoin: Roblox said it was out of a game twice, and its log said nothing", &[&n])
                };
                self.notify(&text, "info", "drop", account.id, true, None);
            });
        }
    }
}

/// Only a positive admission can resume a held launch. Missing challenge headers alone prove nothing.
pub(crate) fn verified_join(answer: &JoinAnswer) -> bool {
    answer.http == 200 && answer.status == Some(2) && answer.challenge.is_none()
        && !answer.banned() && !answer.refused() && !answer.ended() && answer.queue_position.unwrap_or(0) == 0
}

#[test]
fn verification_needs_positive_admission() {
    for (http, status, expected) in [(200, Some(2), true), (403, Some(2), false), (200, None, false), (200, Some(12), false), (200, Some(6), false)] {
        assert_eq!(verified_join(&JoinAnswer { http, status, ..Default::default() }), expected);
    }
}
