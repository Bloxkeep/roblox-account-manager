//! How far each account of a launch has got, for the launch form (shell/launch_form.rs): Roblox's human check behind it,
//! signed in, Roblox open, a server found, in the game. Every moment is one that was seen: Roblox's answer to the join
//! asked ahead, the sign-in ticket as it came, and Roblox's own log lines with
//! their own times (roblox_log_watcher.rs › Marks). Nothing here changes a launch; it only takes down what happened.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use bk_base::state::{LaunchStepDto, LaunchStepsDto, LaunchWaitDto};

use super::{App, controller::PendingLaunch};
use crate::core::{
    base::{Guid, Res, Stamp},
    close_plan::{Cause, End},
    roblox_log_watcher::{ClientState, Marks},
    rt,
};

/// A row still under way is looked at every half second for this long after its Roblox started (the process check's
/// pace, processes.rs); past it, at the check's own pace.
const WATCH_CLOSELY: f64 = 90.0;
/// A log mark this much older than the start is another start's (a notification-area copy's log goes back days).
const EARLIER: f64 = 2.0;
/// A window closed to be opened again has this long to be: past it, it is said closed.
const OPENS_AGAIN: f64 = 180.0;

#[derive(Default)]
pub struct LaunchStepsState {
    pub now: RefCell<Option<Steps>>,
    count: Cell<u64>,
}

pub struct Steps {
    n: u64,
    began: Stamp,
    preset: Option<String>,
    stopped: bool,
    wait: Option<LaunchWaitDto>,
    pub rows: Vec<Row>,
}

#[derive(Default)]
pub struct Row {
    pub id: Guid,
    /// The game it was opened for (none: Roblox's home screen).
    place: Option<i64>,
    launch: Option<Rc<PendingLaunch>>,
    /// The address its server was asked the place of (once).
    asked: Option<String>,
    /// Its window was closed to be opened again (Roblox's check solved, a restart): its way goes on with the next one.
    again: bool,
    pub dto: LaunchStepDto,
}

impl Row {
    fn over(&self) -> bool {
        self.dto.done.is_some() || self.dto.failed.is_some() || self.dto.skipped
    }

    fn fail(&mut self, kind: &str, code: Option<i32>, text: Option<String>, at: Stamp) {
        if !self.over() {
            self.dto.failed = Some(kind.to_string());
            self.dto.code = code;
            self.dto.text = text;
            self.dto.failed_at = Some(at);
            self.dto.note = None;
        }
    }
}

/// What a client's log and window say, taken down in its row. `home`: opened on Roblox's home screen, so its window is
/// the end of the way. `started`: when its Roblox was started; marks from before it are another start's.
pub fn take_down(row: &mut LaunchStepDto, marks: &Marks, state: Option<&ClientState>, window: bool, home: bool, started: Stamp, now: Stamp) {
    let mine = |at: Option<Stamp>| at.filter(|at| at.secs_since(started) > -EARLIER);
    row.app = row.app.or(mine(marks.app));
    if home {
        if window {
            row.app = row.app.or(Some(now));
            row.done = row.done.or(Some(now));
        }
        return;
    }
    if row.server.is_none()
        && let Some(at) = mine(marks.server)
    {
        // (A start handed to a copy of Roblox already running has no opening line of its own.)
        row.app = row.app.or(Some(at));
        row.server = Some(at);
    }
    if row.server.is_some() {
        row.done = row.done.or(mine(marks.joined));
    }
    if row.done.is_some() {
        row.note = None;
        return;
    }
    let Some(state) = state.filter(|s| s.at.secs_since(started) > -EARLIER) else { return };
    if matches!(state.status.as_str(), "left" | "disconnected" | "signedout") {
        row.failed = Some(if state.banned_by_game { "banned".into() } else { state.status.clone() });
        row.code = state.reason;
        row.failed_at = Some(state.at);
        row.note = None;
    }
}

impl App {
    /// A launch goes ahead with these accounts (its questions answered). `began`: when it was asked for. Accounts of the
    /// launch before it still on their way stay, before the new ones: two accounts played one after the other.
    pub fn steps_begin(&self, began: Stamp, preset: Option<String>, place: Option<i64>, ids: impl Iterator<Item = Guid>) {
        let n = self.launch_steps.count.get() + 1;
        self.launch_steps.count.set(n);
        let new: Vec<Row> = ids.map(|id| Row { id, place, dto: LaunchStepDto { id: id.to_string(), ..Default::default() }, ..Default::default() }).collect();
        let mut now = self.launch_steps.now.borrow_mut();
        let mut rows = now.take().map_or(Vec::new(), |s| s.rows);
        rows.retain(|r| (r.launch.is_some() || r.again) && !r.over() && !new.iter().any(|x| x.id == r.id));
        rows.extend(new);
        *now = Some(Steps { n, began, preset, stopped: false, wait: None, rows });
    }

    fn step_row(&self, id: Guid, f: impl FnOnce(&mut Row)) {
        if let Some(row) = self.launch_steps.now.borrow_mut().as_mut().and_then(|s| s.rows.iter_mut().find(|r| r.id == id)) {
            f(row);
        }
    }

    /// The account's turn came (again, when its first server was full: from nothing then).
    pub fn steps_turn(&self, id: Guid, at: Stamp) {
        self.step_row(id, |r| {
            r.launch = None;
            r.asked = None;
            r.again = false;
            r.dto = LaunchStepDto { id: r.dto.id.clone(), from: Some(at), ..Default::default() };
        });
        self.steps_go();
        self.push_state();
    }

    /// The next of `next` still to open waits for this, after `after` (LaunchWaitDto).
    pub fn steps_wait(&self, next: &[Guid], after: Guid, why: &str, until: Option<Stamp>, whole: i32) {
        let changed = self.launch_steps.now.borrow_mut().as_mut().is_some_and(|s| {
            let id = next.iter().find(|id| s.rows.iter().any(|r| r.id == **id && !r.over()));
            let wait = id.map(|id| LaunchWaitDto { id: id.to_string(), after: after.to_string(), why: why.into(), until, whole });
            let changed = s.wait != wait;
            s.wait = wait;
            changed
        });
        if changed {
            self.push_state();
        }
    }

    /// The wait between two accounts is over.
    pub fn steps_go(&self) {
        if let Some(s) = self.launch_steps.now.borrow_mut().as_mut() {
            s.wait = None;
        }
    }

    pub fn steps_skipped(&self, id: Guid) {
        self.step_row(id, |r| r.dto.skipped = true);
    }

    /// What it waits for before Roblox opens ("update", "download"); None: no longer.
    pub fn steps_held(&self, id: Guid, note: Option<&str>) {
        let mut changed = false;
        self.step_row(id, |r| {
            if !r.over() && r.launch.is_none() && r.dto.note.as_deref() != note {
                r.dto.note = note.map(str::to_string);
                changed = true;
            }
        });
        if changed {
            self.push_state();
        }
    }

    /// Roblox is asked whether it wants a human check of this join.
    pub fn steps_check_asked(&self, id: Guid) {
        self.step_row(id, |r| {
            if !r.over() && r.dto.checked.is_none() {
                r.dto.check = Some("ask".into());
            }
        });
        self.push_state();
    }

    /// How a check under way goes, before Roblox opens or in its window (LaunchStepDto::check).
    pub fn steps_check_says(&self, id: Guid, how: &str) {
        self.step_row(id, |r| {
            let under_way = r.dto.checked.is_none() && r.dto.check.is_some() || r.dto.note.as_deref() == Some("challenged");
            if !r.over() && under_way {
                r.dto.check = Some(how.into());
            }
        });
        self.push_state();
    }

    /// The check is behind it.
    pub fn steps_checked(&self, id: Guid, how: &str) {
        self.step_row(id, |r| {
            if !r.over() && r.dto.checked.is_none() {
                r.dto.checked = Some(Stamp::utc_now());
                r.dto.check = Some(how.into());
            }
        });
        self.push_state();
    }

    /// Whether a window opened by itself for this account is the launch's still: the one before it was closed for it.
    pub fn steps_goes_on(&self, id: Guid) -> bool {
        self.launch_steps.now.borrow().as_ref().is_some_and(|s| s.rows.iter().any(|r| r.id == id && r.again && !r.over()))
    }

    /// Roblox gave the sign-in ticket.
    pub fn steps_signed_in(&self, id: Guid) {
        self.step_row(id, |r| r.dto.ticket = r.dto.ticket.or(Some(Stamp::utc_now())));
        self.push_state();
    }

    pub fn steps_started(&self, launch: &Rc<PendingLaunch>) {
        self.step_row(launch.account_id, |r| {
            if !r.over() {
                r.launch = Some(launch.clone());
                r.again = false;
            }
        });
    }

    /// It didn't open: Bloxkeep's words for it.
    pub fn steps_not_opened(&self, id: Guid, text: &str) {
        self.step_row(id, |r| r.fail("start", None, Some(text.to_string()), Stamp::utc_now()));
    }

    /// The launch is over: accounts whose turn never came are said so (stopped, or an error for all of them).
    pub fn steps_end(&self, stopped: bool) {
        if let Some(s) = self.launch_steps.now.borrow_mut().as_mut() {
            s.stopped = stopped;
            s.wait = None;
            let now = Stamp::utc_now();
            for r in s.rows.iter_mut().filter(|r| r.launch.is_none() && !r.again) {
                r.fail("stopped", None, None, now);
            }
        }
    }

    /// Bloxkeep stopped waiting for the launch's window. `late`: it is still taken when it comes.
    pub fn steps_no_window(&self, launch: &Rc<PendingLaunch>, closed: bool, late: bool) {
        self.of_launch(launch, |r| r.fail(if closed { "stopped" } else if late { "noWindow" } else { "closed" }, None, None, Stamp::utc_now()));
    }

    /// The client ended before it was in its game (one ended after changes nothing here).
    pub fn steps_client_ended(&self, launch: &Rc<PendingLaunch>, log: Option<&ClientState>, end: &End) {
        self.of_launch(launch, |r| {
            if matches!(end, End::Reopen(_)) {
                if !r.over() {
                    r.launch = None;
                    r.asked = None;
                    r.again = true;
                    r.dto = LaunchStepDto { id: r.dto.id.clone(), from: Some(Stamp::utc_now()), ..Default::default() };
                }
            } else if matches!(end, End::Closed { cause: Cause::User | Cause::Stop, .. }) {
                r.fail("stopped", None, None, Stamp::utc_now());
            } else if let Some(s) = log.filter(|s| matches!(s.status.as_str(), "left" | "disconnected" | "signedout")) {
                r.fail(if s.banned_by_game { "banned" } else { &s.status }, s.reason, None, s.at);
            } else {
                r.fail("closed", None, None, Stamp::utc_now());
            }
        });
    }

    /// Its window ended on Roblox's human check and Roblox may open the next one itself (launching.rs wait_opens_itself):
    /// its way goes on from there, signed in as it was.
    pub fn steps_opens_itself(&self, launch: &Rc<PendingLaunch>, now: Stamp) {
        self.of_launch(launch, |r| {
            if !r.over() {
                r.asked = None;
                r.dto = LaunchStepDto { id: r.dto.id.clone(), from: Some(now), checked: Some(now), ticket: Some(now), ..Default::default() };
            }
        });
    }

    /// A window opened outside Bloxkeep is this account's: one said closed a moment ago in the launch shown (its check
    /// solved, Roblox took longer than it was waited for) is followed on into its game.
    pub fn steps_came_back(&self, launch: &Rc<PendingLaunch>) {
        let now = Stamp::utc_now();
        self.step_row(launch.account_id, |r| {
            let closed = r.dto.failed.as_deref() == Some("closed") && r.dto.failed_at.is_some_and(|at| now.secs_since(at) < OPENS_AGAIN);
            if closed {
                let from = launch.started_at.get();
                r.launch = Some(launch.clone());
                r.asked = None;
                r.again = false;
                r.dto = LaunchStepDto { id: r.dto.id.clone(), from: Some(from), checked: Some(from), ticket: Some(from), ..Default::default() };
            }
        });
    }

    fn of_launch(&self, launch: &Rc<PendingLaunch>, f: impl FnOnce(&mut Row)) {
        if let Some(row) = self
            .launch_steps
            .now
            .borrow_mut()
            .as_mut()
            .and_then(|s| s.rows.iter_mut().find(|r| r.launch.as_ref().is_some_and(|l| Rc::ptr_eq(l, launch))))
        {
            f(row);
        }
    }

    /// Whether a client of the launch shown is still on its way (its log is then read every half second).
    pub fn steps_under_way(&self, now: Stamp) -> bool {
        self.launch_steps.now.borrow().as_ref().is_some_and(|s| {
            s.rows.iter().any(|r| !r.over() && r.launch.as_ref().is_some_and(|l| now.secs_since(l.started_at.get()) < WATCH_CLOSELY))
        })
    }

    /// Every client under way: what its log says now. True when a row changed.
    pub fn steps_check(self: &Rc<Self>, now: Stamp) -> bool {
        let mut ask: Vec<(Guid, String)> = Vec::new();
        let mut changed = false;
        {
            let mut steps = self.launch_steps.now.borrow_mut();
            let Some(steps) = steps.as_mut() else { return false };
            for r in steps.rows.iter_mut() {
                let Some(launch) = r.launch.clone() else {
                    if r.again && !r.over() && r.dto.from.is_some_and(|from| now.secs_since(from) > OPENS_AGAIN) {
                        r.fail("closed", None, None, now);
                        changed = true;
                    }
                    continue;
                };
                // (A server's place may still be on its way to a row already in its game.)
                if r.over() && (r.dto.done.is_none() || r.asked.is_some() || r.dto.region.is_some()) {
                    continue;
                }
                let running = self.controller.running.borrow().get(&r.id).filter(|x| Rc::ptr_eq(&x.1, &launch)).map(|x| x.0);
                let pid = running.or_else(|| self.controller.pending_seen_pid.borrow().get(&super::controller::LaunchRef(launch.clone())).copied());
                let Some(pid) = pid else { continue };
                let before = r.dto.clone();
                let (marks, state) = {
                    let logs = self.controller.logs.borrow();
                    (logs.marks_of(pid), logs.state_of(pid))
                };
                let home = launch.target.is_none();
                if !r.over() {
                    take_down(&mut r.dto, &marks, state.as_ref(), running.is_some(), home, launch.started_at.get(), now);
                }
                if !r.over() && running.is_some() && !home {
                    r.dto.note = self.phase(pid).filter(|p| matches!(p.as_str(), "challenged" | "full"));
                    if r.dto.note.as_deref() != Some("challenged") && matches!(r.dto.check.as_deref(), Some("auto" | "yours")) {
                        r.dto.check = Some("solved".into());
                    }
                }
                if r.dto.server.is_some()
                    && r.asked.is_none()
                    && let Some(ip) = marks.address
                {
                    match crate::core::server_regions::region_known(&ip) {
                        Some(at) => r.dto.region = at,
                        None => ask.push((r.id, ip.clone())),
                    }
                    r.asked = Some(ip);
                }
                changed |= r.dto != before;
            }
        }
        for (id, ip) in ask {
            let app = self.clone();
            rt::spawn(async move {
                let asked = ip.clone();
                let Ok(Some(at)) = rt::blocking(move || Res::Ok(crate::core::server_regions::region_of(&asked))).await else { return };
                // (Sent to another server meanwhile: this answer isn't its own any more.)
                app.step_row(id, |r| {
                    if r.asked.as_deref() == Some(ip.as_str()) {
                        r.dto.region = Some(at);
                    }
                });
                app.push_state();
            });
        }
        changed
    }

    pub fn launch_steps_dto(&self) -> Option<LaunchStepsDto> {
        let steps = self.launch_steps.now.borrow();
        let s = steps.as_ref()?;
        Some(LaunchStepsDto {
            n: s.n,
            began: s.began,
            preset: s.preset.clone(),
            stopped: s.stopped,
            wait: s.wait.clone(),
            rows: s.rows.iter().map(|r| LaunchStepDto { game: self.game_dto(r.place), ..r.dto.clone() }).collect(),
        })
    }
}
