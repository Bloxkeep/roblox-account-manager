//! Roblox's bot check on a join (the window held on Roblox's Security page, blank in Vietnam): "Solve the bot check" asks
//! the join itself, shows the check in Bloxkeep's own window (puzzle, press-and-hold; proof of work is computed, as
//! roblox.com does), hands the answer to Roblox and asks the join again carrying it; if let in, the held window reopens.
//! error.log notes each step by kind and field names only, so an unhandled kind shows what it was.
//! (AppController.BotCheck.cs)
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use futures::StreamExt;
use serde_json::Value;

use super::{
    App,
    launching::{require_vault, run_of, same_vault, short},
    rejoin::{CheckWait, JoinCheck},
};
use crate::core::{
    base::{Cancel, Fail, Guid, Res, Stamp},
    close_plan::{Cause, Then},
    forms::captcha_form::{AutoSolve, CaptchaForm},
    l, log,
    models::Account,
    roblox_api::{self, JoinChallenge},
    rt,
};

/// Checks opened by themselves for one account within an hour; past that the next one waits for the person (a solve
/// reopens the window, and a window held again would otherwise go round for good).
const AUTO_PER_HOUR: usize = 3;

#[derive(Default)]
pub struct BotCheckState {
    /// When each account's checks were opened by themselves (Auto-solve captcha), for AUTO_PER_HOUR.
    pub auto_runs: RefCell<HashMap<Guid, Vec<Stamp>>>,
}


/// Fresh checks asked in a row when Roblox forgot the one being solved (its window took too long); past that it stops.
const MAX_FRESH_CHECKS: usize = 3;

/// What became of a check.
enum Checked {
    /// Its answer, as the check's metadata.
    Answer(String),
    /// Its window closed unsolved.
    Closed,
    /// Roblox no longer knew it when the answer was sent (404 "session not found"): a fresh one can be asked for.
    Forgotten,
}

/// The check's whole metadata plus captchaToken: sent back with only unifiedCaptchaId, captchaToken and actionType, Roblox
/// answered 403 "an internal error occurred" (2026-10-27).
pub(crate) fn captcha_answer(challenge: &JoinChallenge, token: &str) -> Res<String> {
    challenge.meta_with("captchaToken", token)
}

impl App {
    /// One check window at a time, Auto-solve captcha's too: every window is in the one shared browser profile.
    pub async fn solve_bot_check(self: &Rc<Self>, id: Guid) -> Res<Value> {
        let vault = require_vault(self)?;
        let account = self.account(id)?;
        let run = run_of(self, id);
        // Held at its join, or met the check inside its game (a teleport the game asked for).
        let held = run.as_ref().filter(|r| {
            let logs = self.controller.logs.borrow();
            r.1.target.is_some() && (logs.join_challenged_at(r.0).is_some() || logs.in_game_check_at(r.0).is_some())
        });
        let Some(run) = held.cloned() else {
            // Its window gone, its rejoin waiting on the check (rejoin.rs check_waits): solved by the person here.
            if run.is_none() && self.rejoin.check_waits.borrow().contains_key(&id) {
                return self.solve_waiting_by_hand(id).await;
            }
            return Err(Fail::user(l::f("{0} isn't held by a bot check right now.", &[&self.name(&account)])));
        };
        // The manual "Bot check" button always works: the held window is closed and opened again once solved.
        let target = run.1.target.clone().expect("checked above");
        let place = self.controller.logs.borrow().state_of(run.0).and_then(|s| s.place_id).unwrap_or(target.place_id);

        // As a preset's restart does: whatever auto-rejoin says, where it can be opened again (close_plan.rs A4).
        // True when the window is being closed to open again; the toast says "opening again" only then.
        let reopen = |app: &App| -> bool {
            let Some(now) = run_of(app, id) else {
                return false;
            };
            if now.0 != run.0 {
                return false;
            }
            let restart = app.restart_target(now.0, &now.1);
            let asked = app.ask_close_with(Some(id), now.0, Cause::BotCheck, Then::Reopen(restart), false, || {
                app.rejoin.join_refused.borrow_mut().retain(|l| !Rc::ptr_eq(l, &now.1));
                app.rejoin.check_held.borrow_mut().retain(|l| !Rc::ptr_eq(l, &now.1));
            });
            app.push_state();
            asked.closing()
        };

        // Other accounts' check windows first, and only then the join asked: a check asked while it waited in line
        // could be gone (Roblox forgets one about a minute after asking) by the time its window opened.
        let turns = self.accounts.captcha_turns.clone();
        let turn = turns.take().await;
        // The window it was for closed while it waited: nothing to answer for.
        if !same_vault(self, &vault) || run_of(self, id).is_none_or(|now| now.0 != run.0) {
            return Ok(Value::Null);
        }
        // A check Roblox forgot while its window was open (the person came back to it late) is asked for afresh and
        // shown again, and pressed by itself again with Auto-solve captcha on (MAX_FRESH_CHECKS ends a run of them).
        let mut fresh = 0;
        let (challenge, answer) = loop {
            let (cookie, account_realm, job) = (account.cookie.clone(), account.realm.clone(), target.job_id.clone());
            let first = rt::blocking(move || roblox_api::join_check(&cookie, place, job.as_deref(), &account_realm, &Cancel::new(), None)).await?;
            let Some(challenge) = first.challenge.clone() else {
                log::note(&format!(
                    "Bot check asked about: no check now (http {}, status {}).",
                    first.http,
                    first.status.map(|s| s.to_string()).unwrap_or_default()
                ));
                if reopen(self) {
                    self.toast(&l::f("Roblox no longer asks {0} for a check. Opening its window again…", &[&self.name(&account)]), "ok");
                }
                return Ok(Value::Null);
            };
            match self.check_answer(&account, &challenge, true, fresh > 0, false).await? {
                Checked::Answer(answer) => break (challenge, answer),
                Checked::Closed => return Ok(Value::Null),
                Checked::Forgotten if fresh < MAX_FRESH_CHECKS && same_vault(self, &vault) && run_of(self, id).is_some_and(|now| now.0 == run.0) => {
                    fresh += 1;
                    log::note(&format!("Bot check: Roblox no longer knew the check its window was solving; a fresh one asked ({fresh} of {MAX_FRESH_CHECKS})."));
                }
                Checked::Forgotten => {
                    log::note("Bot check: Roblox forgot the check again; left as it is (its Bot check button asks again).");
                    return Ok(Value::Null);
                }
            }
        };
        drop(turn);
        if !same_vault(self, &vault) {
            return Ok(Value::Null);
        }
        // The account as it is once the check was solved (that can take minutes; the C# held the live one): a sign-in
        // renewed meanwhile is the one the answer goes with.
        let Some(account) = self.find_account(id) else { return Ok(Value::Null) };

        let again = join_with_answer(&account, &challenge, answer, place, target.job_id.clone()).await?;
        log::note(&format!(
            "Bot check answered: the join asked again got http {}, status {}{}.",
            again.http,
            again.status.map(|s| s.to_string()).unwrap_or_default(),
            if again.challenge.is_none() { "" } else { ", held again" }
        ));
        if again.challenge.is_some() || again.http == 403 {
            return Err(Fail::user(l::f("The check was solved, but Roblox still won't let {0} join.", &[&self.name(&account)])));
        }
        if reopen(self) {
            self.toast(&l::f("Check passed. Opening {0}'s window again…", &[&self.name(&account)]), "ok");
        }
        Ok(Value::Null)
    }

    /// A check's answer as its metadata (proof of work computed, a puzzle in Bloxkeep's own window); None when the window
    /// was closed unsolved. A join's and a friend request's checks alike. `turn_held`: the caller holds the captcha
    /// window turn (`captcha_turns`); else a window waits for it.
    pub async fn answer_check(self: &Rc<Self>, account: &Account, challenge: &JoinChallenge, turn_held: bool) -> Res<Option<String>> {
        Ok(match self.check_answer(account, challenge, turn_held, false, false).await? {
            Checked::Answer(answer) => Some(answer),
            Checked::Closed | Checked::Forgotten => None,
        })
    }

    /// The same, telling a closed window from one Roblox forgot the check of. `again`: a fresh check after one
    /// Roblox forgot: its news isn't sent again. `by_hand`: the person opened it to solve it themselves: Auto-solve
    /// captcha leaves it to them, and they needn't be told.
    async fn check_answer(self: &Rc<Self>, account: &Account, challenge: &JoinChallenge, turn_held: bool, again: bool, by_hand: bool) -> Res<Checked> {
        let unknown = |kind: &str| {
            Fail::user(l::f(
                "Roblox asked {0} for a kind of check Bloxkeep can't show yet ({1}). It was noted, to be added.",
                &[&self.name(account), &(if kind.is_empty() { "?" } else { kind })],
            ))
        };
        match challenge.r#type.as_str() {
            "proofofwork" if challenge.meta("sessionId").is_some_and(|s| !s.is_empty()) => {
                let session = challenge.meta("sessionId").unwrap_or_default();
                let account_realm = account.realm.clone();
                let token = rt::blocking(move || roblox_api::proof_of_work_token(&account_realm, &session, &Cancel::new())).await?;
                self.tell_check(account.id, &l::f("{0}: Roblox asked for a bot check (proof of work); Bloxkeep worked it out by itself.", &[&self.name(account)]), "captchaProof");
                Ok(Checked::Answer(challenge.meta_with("redemptionToken", &token)?))
            }
            "captchav2" if challenge.meta("challengeId").is_some_and(|s| !s.is_empty()) => {
                let human = challenge.meta("challengeId").unwrap_or_default();
                let auto_solve = !by_hand && self.vault(|d| d.settings.auto_solve_captcha).unwrap_or(false);
                let mut form = CaptchaForm::human(&account.realm, &human, auto_solve).for_account(&self.name(account).to_string());
                if auto_solve {
                    // Told as it happens: a failed hold leaves the window open, waiting for the person.
                    let mut news = form.auto_outcomes();
                    let (app, id) = (self.clone(), account.id);
                    rt::spawn(async move {
                        while let Some(outcome) = news.next().await {
                            app.tell_hold(id, outcome);
                        }
                    });
                } else if !again && !by_hand {
                    self.tell_check(account.id, &l::f("{0}: Roblox asked for a bot check (press and hold). It's waiting for you in Bloxkeep.", &[&self.name(account)]), "captchaHold");
                }
                let Some(form) = self.show_captcha_form(form, turn_held).await else { return Ok(Checked::Closed) };
                match form.token() {
                    Some(redemption) => Ok(Checked::Answer(challenge.meta_with("redemptionToken", &redemption)?)),
                    None if form.expired() => Ok(Checked::Forgotten),
                    None => Ok(Checked::Closed),
                }
            }
            "captcha"
                if challenge.meta("dataExchangeBlob").is_some_and(|s| !s.is_empty())
                    && challenge.meta("unifiedCaptchaId").is_some_and(|s| !s.is_empty()) =>
            {
                let blob = challenge.meta("dataExchangeBlob").unwrap_or_default();
                let action_type = challenge.meta("actionType").unwrap_or_else(|| "Generic".to_string());
                Ok(match self.arkose_answer(account, challenge, &blob, &action_type, turn_held).await? {
                    Some(answer) => Checked::Answer(answer),
                    None => Checked::Closed,
                })
            }
            other => Err(unknown(other)),
        }
    }

    /// The puzzle kind of check, in Bloxkeep's captcha window; None when it was closed unsolved.
    async fn arkose_answer(self: &Rc<Self>, account: &Account, challenge: &JoinChallenge, blob: &str, action_type: &str, turn_held: bool) -> Res<Option<String>> {
        let (account_realm, action) = (account.realm.clone(), action_type.to_string());
        let key = rt::blocking(move || roblox_api::get_captcha_key(&account_realm, &action, &Cancel::new())).await?;
        let Some(key) = key else {
            return Err(Fail::user(l::f(
                "Roblox asked {0} for a kind of check Bloxkeep can't show yet ({1}). It was noted, to be added.",
                &[&self.name(account), &action_type],
            )));
        };
        self.tell_check(account.id, &l::f("{0}: Roblox asked for a bot check (Arkose puzzle). It's waiting for you in Bloxkeep.", &[&self.name(account)]), "captchaPuzzle");
        match self.show_captcha(CaptchaForm::arkose(&account.realm, &key, blob).for_account(&self.name(account).to_string()), turn_held).await {
            Some(token) => Ok(Some(captcha_answer(challenge, &token)?)),
            None => Ok(None),
        }
    }

    /// Settings' "Auto-solve captcha": a window just held on a bot check gets it opened by itself, as its "Bot check"
    /// button would (proof of work worked out, press-and-hold pressed, an Arkose puzzle left open for the person).
    /// False when it wasn't (no such account, or past the hourly limit: left for the person).
    pub fn solve_bot_check_by_itself(self: &Rc<Self>, id: Guid) -> bool {
        if !self.auto_turn(id) {
            return false;
        }
        log::note("Bot check: opened by itself (Auto-solve captcha).");
        let app = self.clone();
        rt::spawn(async move {
            if let Err(fail) = app.solve_bot_check(id).await {
                let text = super::controller::error_text(&fail);
                app.tell_check(id, &text, "captchaError");
            }
        });
        true
    }

    /// As `solve_bot_check_by_itself`, but tries in-window solve first (pressing the button inside Roblox's own WebView2
    /// through CDP), falling back to Bloxkeep's own solve window when the challenge page isn't reachable or the press fails.
    pub fn solve_bot_check_in_window_or_itself(self: &Rc<Self>, id: Guid, pid: i32) -> bool {
        if !self.auto_turn(id) {
            return false;
        }
        log::note("Bot check: trying in-window solve (Auto-solve captcha).");
        self.steps_check_says(id, "auto");
        let app = self.clone();
        rt::spawn(async move {
            let in_window = rt::blocking(move || crate::core::in_window_solve::try_solve(pid)).await;
            match in_window {
                Ok(true) => {
                    log::note("Bot check: solved in Roblox's own window.");
                }
                other => {
                    if let Ok(false) = other {
                        log::note("Bot check: no challenge page in the window; opening Bloxkeep's solve window.");
                    } else if let Err(ref e) = other {
                        log::note(&format!("Bot check: in-window solve failed ({e}); opening Bloxkeep's solve window."));
                    }
                    // (Closed meanwhile, or another one opened by Roblox in its place: nothing left to solve.)
                    if run_of(&app, id).is_none_or(|now| now.0 != pid) {
                        return;
                    }
                    if let Err(fail) = app.solve_bot_check(id).await {
                        let text = super::controller::error_text(&fail);
                        app.tell_check(id, &text, "captchaError");
                    }
                }
            }
        });
        true
    }

    /// Auto-solve captcha for an account whose window is gone while its rejoin waits on Roblox's human check (rejoin.rs
    /// check_waits: a check met in the game, then dropped). Its join's check is asked for afresh and answered as the
    /// "Bot check" button's would be; once Roblox lets the join in, the waiting rejoin goes at its next look. False
    /// when it wasn't opened (past the hourly limit: left for the person).
    pub fn solve_waiting_check(self: &Rc<Self>, id: Guid, target: crate::core::game_target::GameTarget) -> bool {
        if !self.auto_turn(id) {
            return false;
        }
        self.open_waiting_check(id, target, "Auto-solve captcha");
        true
    }

    /// The check of a rejoin that met it before its window opened, shown once in Bloxkeep's window as it always was,
    /// while the other rejoins go on; the person is told. (Auto-solve captcha off.)
    pub fn show_waiting_check(self: &Rc<Self>, id: Guid, target: crate::core::game_target::GameTarget) {
        self.open_waiting_check(id, target, "met before its window opened, shown for the person");
    }

    fn open_waiting_check(self: &Rc<Self>, id: Guid, target: crate::core::game_target::GameTarget, why: &str) {
        log::note(&format!("Bot check: a rejoin waiting on it opened it by itself ({why})."));
        let app = self.clone();
        rt::spawn(async move {
            let passed = match app.answer_waiting_check(id, &target, false).await {
                Ok(passed) => passed,
                Err(fail) => {
                    app.tell_check(id, &super::controller::error_text(&fail), "captchaError");
                    false
                }
            };
            if let Some(w) = app.rejoin.check_waits.borrow_mut().get_mut(&id) {
                w.solving = false;
                // (Let in: asked again at the next look, not a minute later.)
                if passed {
                    w.asked = None;
                }
            }
        });
    }

    /// The "Bot check" of an account whose window is gone while its rejoin waits on the check: shown in Bloxkeep's window
    /// for the person to solve; let in, the rejoin goes at its next look. A second click while it is open does nothing.
    async fn solve_waiting_by_hand(self: &Rc<Self>, id: Guid) -> Res<Value> {
        let target = {
            let mut waits = self.rejoin.check_waits.borrow_mut();
            let Some(w) = waits.get_mut(&id).filter(|w| !w.solving) else { return Ok(Value::Null) };
            w.solving = true;
            w.target.clone()
        };
        log::note("Bot check: a rejoin waiting on it opened by the person.");
        let passed = self.answer_waiting_check(id, &target, true).await;
        if let Some(w) = self.rejoin.check_waits.borrow_mut().get_mut(&id) {
            w.solving = false;
            if matches!(passed, Ok(true)) {
                w.asked = None;
            }
        }
        passed.map(|_| Value::Null)
    }

    /// Roblox holding this account's joins for its human check, asked before its window opens (launching.rs
    /// start_session). In Vietnam Roblox's own Security page stays blank (www.roblox.com can't be reached there: its name
    /// resolves to 127.0.0.1, its address doesn't answer), and a check solved afterwards in Bloxkeep's window never
    /// reaches the window held on that page, which then had to be closed and opened again. Solved first in Bloxkeep's
    /// window, Roblox opens and goes straight in (a window opened right after a solve went in unasked, 2026-12-16).
    /// A join that couldn't be asked opens as before. Err: the check's window closed unsolved, or Roblox still refused.
    /// `comeback`: a rejoin (its preset, and whether it is a restart). It isn't held here for the check, which would
    /// keep every other account's rejoin waiting for as long as nobody solves it: it goes to `check_waits`, and
    /// Ok(false) says so.
    pub async fn check_before_start(
        self: &Rc<Self>,
        account: &Account,
        target: &crate::core::game_target::GameTarget,
        comeback: Option<(Option<Guid>, bool)>,
        ct: &Cancel,
    ) -> Res<bool> {
        // Where Roblox's check page loads, and through which addresses: known before Roblox starts (roblox_launcher.rs
        // gives them to its window), asked now the first time.
        rt::blocking(crate::core::roblox_site::settled).await;
        if target.place_id <= 0 {
            self.steps_checked(account.id, "unasked");
            return Ok(true);
        }
        self.steps_check_asked(account.id);
        let asked = self.ask_join_once(account, target, ct).await;
        ct.check()?;
        let first = match asked {
            Ok(first) => first,
            Err(ex) => {
                log::note(&format!("Roblox start: account's join couldn't be asked ahead ({ex}); its window opens as it is."));
                self.steps_checked(account.id, "unasked");
                return Ok(true);
            }
        };
        let Some(challenge) = first.challenge.as_ref() else {
            self.steps_checked(account.id, "none");
            return Ok(true);
        };
        self.steps_check_says(account.id, "asked");
        if let Some((preset, restart)) = comeback {
            log::note(&format!(
                "Rejoin: account {} met Roblox's human check (type '{}') before its window opened; it waits, the other rejoins go on.",
                short(account.id),
                challenge.r#type
            ));
            let now = Stamp::utc_now();
            let mut wait = CheckWait::new(target.clone(), preset, restart, now);
            wait.asked = Some(JoinCheck { answer: Rc::new(RefCell::new(Some(Some(first)))), at: now });
            wait.show = true;
            self.rejoin.check_waits.borrow_mut().insert(account.id, wait);
            self.steps_checked(account.id, "yours");
            return Ok(false);
        }
        let auto = self.vault(|d| d.settings.auto_solve_captcha).unwrap_or(false);
        // (Past the hourly limit of checks opened by themselves: the window opens held, as before, and waits for the person.)
        if auto && !self.auto_turn(account.id) {
            self.steps_checked(account.id, "yours");
            return Ok(true);
        }
        log::note(&format!(
            "Roblox start: Roblox holds the join for its human check (type '{}'); solved in Bloxkeep's window before Roblox opens.",
            challenge.r#type
        ));
        self.progress(Some(&l::t("Roblox wants a bot check first…")));
        if !self.answer_waiting_check(account.id, target, false).await? {
            return Err(Fail::user(l::f("{0}: the bot check was closed unsolved, so Roblox wasn't opened.", &[&self.name(account)])));
        }
        log::note("Roblox start: the check passed; Roblox opens.");
        self.steps_checked(account.id, "solved");
        Ok(true)
    }

    async fn answer_waiting_check(self: &Rc<Self>, id: Guid, target: &crate::core::game_target::GameTarget, by_hand: bool) -> Res<bool> {
        let vault = require_vault(self)?;
        let turns = self.accounts.captcha_turns.clone();
        let turn = turns.take().await;
        let Some(account) = self.find_account(id) else { return Ok(false) };
        let (cookie, realm, job, place) = (account.cookie.clone(), account.realm.clone(), target.job_id.clone(), target.place_id);
        // (Forgotten by Roblox before the person got to it: a fresh one, a few times.)
        let mut fresh = 0;
        let (challenge, answer) = loop {
            let (cookie, realm, job) = (cookie.clone(), realm.clone(), job.clone());
            let first = rt::blocking(move || roblox_api::join_check(&cookie, place, job.as_deref(), &realm, &Cancel::new(), None)).await?;
            let Some(challenge) = first.challenge.clone() else {
                log::note("Bot check: Roblox no longer asks this join for a check.");
                return Ok(true);
            };
            match self.check_answer(&account, &challenge, true, false, by_hand).await? {
                Checked::Answer(answer) => break (challenge, answer),
                Checked::Forgotten if by_hand && fresh < MAX_FRESH_CHECKS && same_vault(self, &vault) => fresh += 1,
                Checked::Closed | Checked::Forgotten => return Ok(false),
            }
        };
        drop(turn);
        if !same_vault(self, &vault) {
            return Ok(false);
        }
        let Some(account) = self.find_account(id) else { return Ok(false) };
        let again = join_with_answer(&account, &challenge, answer, place, target.job_id.clone()).await?;
        let passed = again.challenge.is_none() && again.http != 403;
        log::note(&format!(
            "Bot check answered for a join waiting on it: the join asked again got http {}, status {}{}.",
            again.http,
            again.status.map(|s| s.to_string()).unwrap_or_default(),
            if passed { "" } else { ", held again" }
        ));
        if !passed {
            return Err(Fail::user(l::f("The check was solved, but Roblox still won't let {0} join.", &[&self.name(&account)])));
        }
        Ok(true)
    }

    /// Whether Auto-solve may open one more check for the account this hour (and that one is counted); past
    /// AUTO_PER_HOUR the person is told it waits for them.
    fn auto_turn(&self, id: Guid) -> bool {
        let Some(account) = self.find_account(id) else { return false };
        let now = Stamp::utc_now();
        let recent = {
            let mut runs = self.bot_check.auto_runs.borrow_mut();
            let list = runs.entry(id).or_default();
            list.retain(|at| *at <= now && now.secs_since(*at) < 3600.0);
            let recent = list.len();
            if recent < AUTO_PER_HOUR {
                list.push(now);
            }
            recent
        };
        if recent >= AUTO_PER_HOUR {
            log::note("Bot check: held again past the hourly limit; left for the person.");
            self.tell_check(
                id,
                &l::f("{0}: Bloxkeep already opened {1} bot checks for it this hour. The next one waits for you.", &[&self.name(&account), &AUTO_PER_HOUR]),
                "captchaError",
            );
            return false;
        }
        true
    }

    /// A bot check's news: in Statistics › Activity (no toast), and on Discord whenever it is set up, whatever its
    /// event switches say (discord.rs). `text` is the sentence L.F just made.
    fn tell_check(&self, account: Guid, text: &str, type_: &str) {
        match type_ {
            "captchaAuto" | "captchaProof" | "captchaSolved" => self.steps_check_says(account, "auto"),
            "captchaHold" | "captchaPuzzle" | "captchaFailed" => self.steps_check_says(account, "yours"),
            _ => {}
        }
        let kind = if matches!(type_, "captchaSolved" | "captchaProof") { "ok" } else { "warn" };
        self.note_notified(text, kind, type_, account);
        self.notify_discord(text, type_, account);
        log::note(&format!("Bot check: told {type_}."));
    }

    /// How pressing the press-and-hold for the person went.
    fn tell_hold(&self, account: Guid, outcome: AutoSolve) {
        let Some(found) = self.find_account(account) else { return };
        let name = self.name(&found);
        match outcome {
            AutoSolve::Started => {
                self.tell_check(account, &l::f("{0}: Roblox asked for a bot check (press and hold); Bloxkeep is pressing it.", &[&name]), "captchaAuto")
            }
            AutoSolve::Solved => self.tell_check(account, &l::f("{0}: Bloxkeep solved the press-and-hold check.", &[&name]), "captchaSolved"),
            AutoSolve::Failed => self.tell_check(
                account,
                &l::f("{0}: Bloxkeep couldn't solve the press-and-hold check. It's waiting for you in Bloxkeep.", &[&name]),
                "captchaFailed",
            ),
            AutoSolve::NoResult => self.tell_check(
                account,
                &l::f("{0}: Bloxkeep got no answer pressing the press-and-hold check. It's waiting for you in Bloxkeep.", &[&name]),
                "captchaFailed",
            ),
        }
    }
}

/// A join asked again carrying a check's answer. challenge/continue refused a join's check (2026-10-27) with 403 "an
/// internal error occurred", whatever the answer's shape: then the join is asked again carrying the answer, as that
/// request's retry.
async fn join_with_answer(account: &Account, challenge: &JoinChallenge, answer: String, place: i64, job: Option<String>) -> Res<roblox_api::JoinAnswer> {
    let solved = JoinChallenge { metadata_json: answer, ..challenge.clone() };
    let (account_realm, cookie, sent) = (account.realm.clone(), account.cookie.clone(), solved.clone());
    let passed = match rt::blocking(move || roblox_api::continue_challenge(&account_realm, &cookie, &sent, &Cancel::new())).await {
        Ok(passed) => passed,
        Err(ex @ Fail::Roblox { .. }) if !ex.server_error() && !ex.rate_limited() => {
            let _ = ex;
            log::note("Bot check: continue refused; asking the join again carrying the answer.");
            solved
        }
        Err(ex) => return Err(ex),
    };
    let (cookie, account_realm) = (account.cookie.clone(), account.realm.clone());
    rt::blocking(move || roblox_api::join_check(&cookie, place, job.as_deref(), &account_realm, &Cancel::new(), Some(&passed))).await
}
