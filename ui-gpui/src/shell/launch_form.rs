// The form a launch flies up as (fly.rs): the game's picture behind ribbed glass, and a tube with the stations the
// launch runs through (signed in, Roblox open, a server found, in the game). A station fills as its part is done, and
// the glass clears as far as the launch got; in the game, the whole picture is clear. Every step is one the core saw
// done (state › launchSteps); between two of them the liquid creeps on at the pace the same game took last time, and
// never into the next station. One account has the whole form; several have a row each.
//
// The picture and the liquid are drawn on the card (Window::paint_liquid), at the motion's shared 60 a second, without
// the form being made again (motion::here); the words are made again when a step or a second turns.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use bk_base::base::Stamp;
use bk_base::state::{LaunchStepDto, LaunchStepsDto, LaunchWaitDto};

use super::capsule::{Pill, Show};
use super::fly::{Sp, clamp, mix, sm};
use super::*;

/// The form of one account; of several, a row's height and the head's.
const ONE: (f32, f32) = (600., 424.);
const ROW_W: f32 = 540.;
const ROW_W2: f32 = 384.;
const ROW_H: f32 = 100.;
const ROW_GAP: f32 = 8.;
const HEAD: f32 = 72.;
const PAD: f32 = 14.;
/// What the window keeps for itself over and under a form: its top row, the bar, and the room between.
pub(super) const ROOM: f32 = 112.;
/// A form that is over stands this long before it goes.
const STAYS: f32 = 2.3;
/// Where the stations stand along the tube, for a game and for Roblox's home screen (no server there); how long each
/// part takes, before this PC has opened the game once; how much of the bar's small track each is.
const MARKS: [f32; 5] = [0., 0.25, 0.5, 0.75, 1.];
const MARKS_HOME: [f32; 5] = [0., 0.5, 1., -1., -1.];
const TOOK: [f32; 5] = [0.5, 0.7, 3.8, 1.7, 2.1];
const TOOK_HOME: [f32; 5] = [1.2, 3.8, 2.1, 0., 0.];
const PART: [f32; 5] = [0.06, 0.08, 0.44, 0.18, 0.24];
const PART_HOME: [f32; 5] = [0.15, 0.6, 0.25, 0., 0.];
/// How many games' times are remembered (ui-prefs "launchTook").
const KEPT: usize = 40;

const DONE: u32 = 0x35c777;
const BAD_WORDS: u32 = 0xffb0b4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Step {
    /// Its turn hasn't come.
    Wait,
    /// On its way to this station.
    At(usize),
    Done,
    Bad,
    /// Stopped by the person.
    Stopped,
}

/// The liquid of one account: it is drawn to where the launch is, and overshoots as a part is done.
struct Pour {
    front: Sp,
    zoom: Sp,
    fill: [Sp; 5],
    pop: [Sp; 5],
    hit: [bool; 5],
    waves: Vec<(f32, Instant, f32)>,
    time: f32,
    bad: f32,
    clear: f32,
    flow: f32,
    tick: Sp,
    /// How far each part has got (0 to 1).
    f: [f32; 5],
    /// The ring that turns round the station waited at: which one, and how much of it shows.
    spin: (usize, f32),
    ended: Option<Instant>,
    /// The step taken last, and when it began.
    step: Step,
    since: Instant,
    last: Option<Instant>,
}

impl Pour {
    fn new() -> Self {
        let s = |d, b| Sp::new(0., d, b);
        Self {
            front: s(0.55, 0.10),
            zoom: s(0.95, 0.12),
            fill: [s(0.62, 0.30); 5],
            pop: [s(0.50, 0.45); 5],
            hit: [false; 5],
            waves: Vec::new(),
            time: 0.,
            bad: 0.,
            clear: 0.,
            flow: 1.,
            tick: s(0.42, 0.34),
            f: [0.; 5],
            spin: (0, 0.),
            ended: None,
            step: Step::Wait,
            since: Instant::now(),
            last: None,
        }
    }
}

pub(super) struct Item {
    pub id: String,
    /// What opened it: Try again sends it once more, for this account alone.
    pub cmd: Cmd,
    pub(super) row: LaunchStepDto,
    pour: Pour,
    /// How long each part and the whole took last time this game was opened here.
    before: Option<[f32; 6]>,
    kept: bool,
    /// Signed in again since it failed: it can be opened again.
    pub(super) signed: bool,
}

/// How far past the way's seen moments an account is. A game's stations: Roblox's human check, signed in, Roblox open, a
/// server, in the game; the home screen's: signed in, Roblox open, its screen (Roblox checks no join there).
fn step_of(r: &LaunchStepDto) -> Step {
    let home = r.game.is_none();
    let first = usize::from(!home);
    match r.failed.as_deref() {
        Some("stopped") => return Step::Stopped,
        Some(_) => return Step::Bad,
        None => {}
    }
    if r.done.is_some() {
        Step::Done
    } else if r.server.is_some() && !home {
        Step::At(4)
    } else if r.app.is_some() {
        Step::At(first + 2)
    } else if r.ticket.is_some() {
        Step::At(first + 1)
    } else if r.checked.is_some() {
        Step::At(first)
    } else if r.from.is_some() {
        Step::At(0)
    } else {
        Step::Wait
    }
}

fn secs(from: Stamp, to: Stamp) -> f32 {
    to.secs_since(from).max(0.) as f32
}

impl Item {
    fn new(row: &LaunchStepDto, cmd: &Cmd) -> Self {
        Self { id: row.id.clone(), cmd: cmd.clone(), before: took(key_of(row)), row: row.clone(), pour: Pour::new(), kept: false, signed: false }
    }

    /// What opened it, for these accounts.
    pub(super) fn asked(&self, only: Vec<String>) -> Cmd {
        let mut cmd = self.cmd.clone();
        if let Cmd::Launch { ids, .. } | Cmd::JoinServer { ids, .. } | Cmd::RunPreset { ids, .. } = &mut cmd {
            *ids = only;
        }
        cmd
    }

    fn home(&self) -> bool {
        self.row.game.is_none()
    }

    fn marks(&self) -> &'static [f32; 5] {
        if self.home() { &MARKS_HOME } else { &MARKS }
    }

    fn last_mark(&self) -> usize {
        if self.home() { 2 } else { 4 }
    }

    fn step(&self) -> Step {
        step_of(&self.row)
    }

    fn over(&self) -> bool {
        matches!(self.step(), Step::Done | Step::Bad | Step::Stopped)
    }

    /// The parts done: those before the step under way; a failed one's, those seen done.
    fn parts(&self) -> usize {
        match self.step() {
            Step::Wait => 0,
            Step::At(k) => k,
            Step::Done => self.last_mark() + 1,
            Step::Bad | Step::Stopped => {
                let (r, first) = (&self.row, usize::from(!self.home()));
                if r.server.is_some() { 4 } else if r.app.is_some() { first + 2 } else if r.ticket.is_some() { first + 1 } else if r.checked.is_some() { first } else { 0 }
            }
        }
        .min(self.last_mark() + 1)
    }

    /// When a part was seen done.
    fn at(&self, k: usize) -> Option<Stamp> {
        let r = &self.row;
        match (k, self.home()) {
            (0, false) => r.checked,
            (1, false) | (0, true) => r.ticket,
            (2, false) | (1, true) => r.app,
            (3, false) => r.server,
            (4, false) | (2, true) => r.done,
            _ => None,
        }
    }

    /// How long a part took. (A part whose own moment went unseen counts with the next.)
    fn part_took(&self, k: usize) -> Option<f32> {
        let to = self.at(k)?;
        let from = (0..k).rev().find_map(|j| self.at(j)).or(self.row.from)?;
        Some(secs(from, to))
    }

    /// Seconds from its turn to now, or to where it ended.
    fn secs(&self) -> Option<f32> {
        let from = self.row.from?;
        Some(secs(from, self.row.done.or(self.row.failed_at).unwrap_or_else(Stamp::utc_now)))
    }

    /// How much of its way is behind it, for the bar's small track.
    fn whole(&self) -> f32 {
        let part = if self.home() { &PART_HOME } else { &PART };
        self.pour.f.iter().zip(part).map(|(f, p)| f * p).sum()
    }

    /// The core's record of it as it is now.
    fn take(&mut self, row: &LaunchStepDto) {
        // (Again from the start: tried once more, or its first server was full.)
        if self.over() && !matches!(step_of(row), Step::Bad | Step::Stopped | Step::Done) || self.row.from != row.from && self.row.from.is_some() {
            self.pour = Pour::new();
            self.kept = false;
        }
        self.row = row.clone();
        if self.step() == Step::Done && !std::mem::replace(&mut self.kept, true) {
            self.keep_times();
        }
    }

    /// What this game took is kept for its next launch.
    fn keep_times(&self) {
        let Some(whole) = self.secs() else { return };
        let mut t = [0.; 6];
        for (k, t) in t.iter_mut().enumerate().take(self.last_mark() + 1) {
            *t = self.part_took(k).unwrap_or(0.);
        }
        t[5] = whole;
        let key = key_of(&self.row).to_string();
        let mut all = crate::prefs::get("launchTook").and_then(|v| v.as_array().cloned()).unwrap_or_default();
        all.retain(|v| v.get(0).and_then(Value::as_str) != Some(key.as_str()));
        all.push(json!([key, t.map(|v| (f64::from(v) * 10.).round() / 10.)]));
        let over = all.len().saturating_sub(KEPT);
        all.drain(..over);
        crate::prefs::set("launchTook", Value::Array(all));
    }

    /// Moves its liquid on to `now`. True when something the form's words or marks show turned.
    fn advance(&mut self, now: Instant) -> bool {
        let step = self.step();
        if step != self.pour.step {
            self.pour.step = step;
            // (Its part began when the one before it was seen done, which its log says a little late.)
            let late = match step {
                Step::At(k) => (0..k).rev().find_map(|j| self.at(j)).or(self.row.from).map_or(0., |at| secs(at, Stamp::utc_now())),
                _ => 0.,
            };
            self.pour.since = now.checked_sub(Duration::from_secs_f32(late.min(60.))).unwrap_or(now);
        }
        let dt = self.pour.last.replace(now).map_or(1. / 60., |t| now.duration_since(t).as_secs_f32()).min(0.05);
        let (marks, last, parts, before) = (self.marks(), self.last_mark(), self.parts(), self.before);
        let home = self.home();
        let p = &mut self.pour;
        let (bad, stopped, done) = (step == Step::Bad, step == Step::Stopped, step == Step::Done);
        let halted = bad || stopped;
        let a = now.duration_since(p.since).as_secs_f32();
        for k in 0..5 {
            let to = if k < parts {
                1.
            } else if k == parts && halted {
                0.55
            } else if step == Step::At(k) {
                let whole = before.map(|b| b[k]).filter(|t| *t > 0.3).unwrap_or(if home { TOOK_HOME[k] } else { TOOK[k] });
                if k == 0 { sm(0., whole, a) } else { 0.86 * (1. - (-2.6 * (a - 0.28).max(0.) / whole).exp()) }
            } else {
                0.
            };
            p.f[k] += (to - p.f[k]) * (1. - (-dt * if to == 1. { 16. } else { 12. }).exp());
        }
        let hits = p.hit;
        let n = (dt * 480.).ceil().max(1.) as usize;
        let dt1 = dt / n as f32;
        for _ in 0..n {
            p.front.to = if done { 1. } else if parts > 0 { mix(marks[parts - 1], marks[parts.min(last)], p.f[parts.min(4)]) } else { 0. };
            p.front.step(dt1);
            // A station takes the liquid when the front has reached it; that sends a wave through the picture.
            for i in 0..=last {
                if parts > i && !p.hit[i] && p.front.x > marks[i] - 0.035 {
                    p.hit[i] = true;
                    p.pop[i].v += 3.6;
                    p.waves.push((marks[i], now, if i == last { 820. } else { 540. }));
                    if i == last {
                        p.ended = Some(now);
                    }
                }
                p.fill[i].to = if p.hit[i] { 1. } else if i == 0 && matches!(step, Step::At(0)) { 0.06 + 0.62 * p.f[0] } else if i == 0 && halted { 0.34 } else { 0. };
                p.fill[i].step(dt1);
                p.pop[i].step(dt1);
            }
            p.zoom.to = if p.ended.is_some() { 1. } else { 0. };
            p.zoom.step(dt1);
            p.tick.to = if p.ended.is_some_and(|t| now.duration_since(t).as_secs_f32() > 0.14) { 1. } else { 0. };
            p.tick.step(dt1);
        }
        let near = |v: &mut f32, to: f32, over: f32| *v += (to - *v) * (1. - (-dt / over).exp());
        near(&mut p.flow, if halted { 0. } else { 1. }, 0.25);
        near(&mut p.bad, if bad { 1. } else { 0. }, 0.12);
        // (From one station to the next it goes out, and comes in there.)
        let at = if let Step::At(k) = step { Some(k) } else { None };
        near(&mut p.spin.1, if at == Some(p.spin.0) && crate::kit::looping() { 1. } else { 0. }, 0.12);
        if let Some(k) = at.filter(|k| *k != p.spin.0 && p.spin.1 < 0.06) {
            p.spin.0 = k;
        }
        near(&mut p.clear, if p.ended.is_some_and(|t| now.duration_since(t).as_secs_f32() > 0.10) { 1. } else { 0. }, 0.24);
        p.time += dt * p.flow;
        p.waves.retain(|(_, at, _)| now.duration_since(*at).as_secs_f32() < 2.6);
        hits != p.hit
    }

    /// Its marks move (a station's pop, the tick, a word coming in): the form's words are drawn along with them.
    fn lively(&self, now: Instant) -> bool {
        let p = &self.pour;
        let still = |s: &Sp| (s.x - s.to).abs() < 0.004 && s.v.abs() < 0.03;
        let filling = p.step == Step::At(0);
        now.duration_since(p.since).as_secs_f32() < 0.3
            || p.fill.iter().enumerate().any(|(i, s)| !still(s) && !(i == 0 && filling))
            || !p.pop.iter().all(still)
            || !still(&p.tick)
            || p.ended.is_some_and(|t| now.duration_since(t).as_secs_f32() < 0.3)
    }

    /// The liquid moves on: it flows until the launch halted.
    fn runs(&self) -> bool {
        self.pour.flow > 0.004 || !(0.004..0.996).contains(&self.pour.bad) && self.pour.bad > 0.996 && self.step() != Step::Bad || (0.004..0.996).contains(&self.pour.bad) || (self.pour.front.x - self.pour.front.to).abs() > 5e-4 || !self.pour.waves.is_empty()
    }

    /// What `paint_liquid` is told. `row`: a row of several; `on`: how far the glass is there, `bar`: the tube.
    fn liquid(&self, size: (f32, f32), row: bool, on: f32, bar: f32, hues: &Hues, now: Instant) -> LiquidLook {
        let (w, h) = size;
        let p = &self.pour;
        let marks = self.marks();
        let (y, half, station) = if row { (h - 19., 4., 7.5) } else { (h - 88., 6.5, 16.) };
        let (a, b) = if row { (14. + station, w - 16. - station) } else { (24. + station, w - 24. - station) };
        let mut waves = [[0.; 4]; 3];
        for (to, (at, since, speed)) in waves.iter_mut().zip(p.waves.iter().rev().take(3)) {
            *to = [mix(a, b, *at), y, now.duration_since(*since).as_secs_f32().max(1e-3), speed * if row { 0.8 } else { 1. }];
        }
        let good = p.hit.iter().rposition(|h| *h).map_or(0., |i| marks[i].max(0.));
        let v = p.front.v;
        let filled = |i: usize| clamp(p.fill[i].x, 0., 1.05);
        let popped = |i: usize| clamp(p.pop[i].x, -0.15, 0.3);
        LiquidLook {
            opacity: 1.,
            size: [w, h],
            anchor: [0.5, 0.4, p.front.x, p.zoom.x],
            light_color: hues.light,
            deep_color: hues.deep,
            shade_color: hues.shade,
            reach: p.front.x.max(0.),
            speed: v * w,
            time: p.time,
            tube: [a - half, b + half, y],
            bad: p.bad,
            waves,
            marks: std::array::from_fn(|i| marks[i]),
            fills: std::array::from_fn(filled),
            pops: std::array::from_fn(popped),
            fifth: [marks[4], filled(4), popped(4), marks[p.spin.0].max(0.)],
            spin: p.spin.1,
            station,
            good_until: mix(a, b, good) + station,
            clear: p.clear,
            on,
            tube_half: half,
            flow: p.flow,
            row: if row { 1. } else { 0. },
            pull: clamp(v * w * 0.16, -30., 130.),
            bar,
            ..Default::default()
        }
    }
}

/// A game as its times are remembered: its start place, or 0 for Roblox's home screen.
fn key_of(row: &LaunchStepDto) -> i64 {
    row.game.as_ref().map_or(0, look_place)
}

fn look_place(g: &bk_base::state::GameDto) -> i64 {
    if g.start_place_id > 0 { g.start_place_id } else { g.place_id }
}

fn took(key: i64) -> Option<[f32; 6]> {
    let all = crate::prefs::get("launchTook")?;
    let (home, key) = (key == 0, key.to_string());
    let t = all.as_array()?.iter().find(|v| v.get(0).and_then(Value::as_str) == Some(key.as_str()))?.get(1)?.as_array()?;
    let t: Vec<f32> = t.iter().map(|v| v.as_f64().map(|v| v as f32)).collect::<Option<_>>()?;
    Some(match t[..] {
        // (Kept before the check had a station of its own: signing in took both.)
        [sign_in, app, server, done, whole] if !home => [sign_in * 0.4, sign_in * 0.6, app, server, done, whole],
        [sign_in, app, done, _, whole] => [sign_in, app, done, 0., 0., whole],
        [a, b, c, d, e, whole] => [a, b, c, d, e, whole],
        _ => return None,
    })
}

/// A launch as its form shows it.
pub(super) struct Launch {
    n: u64,
    began: Stamp,
    /// What the next account waits for, between two accounts.
    wait: Option<LaunchWaitDto>,
    pub items: Vec<Item>,
    ended: Option<Instant>,
    took: f32,
    page: usize,
    /// The person turned the page: it is theirs then.
    paged: bool,
    /// The second drawn last, and whether a frame for the next one is asked for.
    second: i64,
    leave_asked: bool,
}

impl Launch {
    pub fn new(steps: &LaunchStepsDto, cmd: &Cmd, before: Option<&Rc<RefCell<Launch>>>) -> Self {
        let mut items: Vec<Item> = steps.rows.iter().filter(|r| !r.skipped).map(|r| Item::new(r, cmd)).collect();
        // (Accounts of the launch before still on their way go on in this one's form.)
        if let Some(before) = before {
            for old in std::mem::take(&mut before.borrow_mut().items) {
                if let Some(it) = items.iter_mut().find(|i| i.id == old.id && i.row.from == old.row.from && i.row.from.is_some()) {
                    *it = old;
                }
            }
        }
        Self { n: steps.n, began: steps.began, wait: steps.wait.clone(), items, ended: None, took: 0., page: 0, paged: false, second: -1, leave_asked: false }
    }

    /// Whether this launch is of accounts already shown here that didn't get in: tried again, in the same form.
    pub fn has_all(&self, steps: &LaunchStepsDto) -> bool {
        let of = |id: &str| self.items.iter().find(|i| i.id == id);
        !steps.rows.is_empty() && steps.rows.iter().all(|r| of(&r.id).is_some()) && steps.rows.iter().any(|r| of(&r.id).is_some_and(|i| i.step() == Step::Bad))
    }

    pub fn again(&mut self, steps: &LaunchStepsDto, cmd: &Cmd) {
        self.n = steps.n;
        self.ended = None;
        self.leave_asked = false;
        if self.items.len() == 1 {
            self.began = steps.began;
        }
        for r in &steps.rows {
            if let Some(it) = self.items.iter_mut().find(|i| i.id == r.id)
                && it.over()
            {
                it.cmd = cmd.clone();
                it.before = took(key_of(r));
                it.pour = Pour::new();
                it.signed = false;
                it.row = LaunchStepDto { id: r.id.clone(), game: r.game.clone(), ..Default::default() };
            }
        }
    }

    /// The core's record as it is now.
    pub fn follow(&mut self, steps: &LaunchStepsDto) {
        let mine = steps.n == self.n;
        self.wait = steps.wait.clone().filter(|_| mine);
        self.items.retain_mut(|it| {
            match steps.rows.iter().find(|r| r.id == it.id) {
                Some(r) if r.skipped && mine => return false,
                // (In another launch's record it is ours only while it is the same opening.)
                Some(r) if mine || r.from == it.row.from && it.row.from.is_some() => {
                    if it.row != *r {
                        it.take(r);
                    }
                }
                _ if !mine && !it.over() => {
                    it.row.failed = Some("stopped".into());
                    it.row.failed_at = Some(Stamp::utc_now());
                }
                _ => {}
            }
            true
        });
        if self.over() {
            if self.ended.is_none() {
                self.ended = Some(Instant::now());
                self.took = secs(self.began, Stamp::utc_now());
            }
        } else {
            self.ended = None;
        }
    }

    pub fn over(&self) -> bool {
        self.items.iter().all(Item::over)
    }

    pub fn failed(&self) -> usize {
        self.items.iter().filter(|i| i.step() == Step::Bad).count()
    }

    fn done(&self) -> usize {
        self.items.iter().filter(|i| i.step() == Step::Done).count()
    }

    pub fn unfinished(&self) -> Vec<String> {
        self.items.iter().filter(|i| !i.over()).map(|i| i.id.clone()).collect()
    }

    /// Over, nothing to put right, and seen for a moment: its form may go.
    pub fn may_go(&self) -> bool {
        let stays = if self.done() == 0 { 0. } else { STAYS };
        self.failed() == 0 && self.over() && (self.items.is_empty() || self.ended.is_some_and(|t| t.elapsed().as_secs_f32() >= stays))
    }

    /// Columns, a row's width, and how many rows a page of the form holds.
    fn grid(&self, view: (f32, f32)) -> (usize, f32, usize) {
        let room = view.0 - 84. - 12. - 2. * PAD;
        let rows = (((view.1 - ROOM - HEAD - 6.) / (ROW_H + ROW_GAP)).floor() as usize).max(1);
        let two = (room - 10.) / 2.;
        let n = self.items.len();
        if (n >= 6 || n > rows) && two >= 300. { (2, two.min(ROW_W2), rows * 2) } else { (1, room.min(ROW_W), rows) }
    }

    pub fn size(&self, view: (f32, f32)) -> (f32, f32) {
        if self.items.len() < 2 {
            return (ONE.0, clamp(view.1 - ROOM, 330., ONE.1));
        }
        let (cols, w, per) = self.grid(view);
        let rows = self.items.len().min(per).div_ceil(cols);
        (cols as f32 * w + (cols - 1) as f32 * 10. + 2. * PAD, HEAD + rows as f32 * (ROW_H + ROW_GAP) + 6.)
    }

    fn advance(&mut self, now: Instant) -> bool {
        let mut turned = false;
        for it in &mut self.items {
            turned |= it.advance(now);
        }
        turned
    }
}

// ── The game's picture ────────────────────────────────────────────────────────────────────────────────────────────────

/// The liquid's colours, from the game's picture: light, deep, and the shade its glass and words stand on.
#[derive(Clone, Copy)]
pub(super) struct Hues {
    light: [f32; 3],
    deep: [f32; 3],
    shade: [f32; 3],
}

enum Pic {
    Coming,
    Here(Arc<LiquidPicture>, Hues, Instant),
    None,
}

/// The pictures of the launch shown, by address: read for the card while it shows, let go with it.
#[derive(Default)]
pub struct Pics {
    all: HashMap<String, Pic>,
    flat: Option<Arc<LiquidPicture>>,
    home: Option<Arc<LiquidPicture>>,
}

impl Pics {
    pub(super) fn clear(&mut self) {
        self.all.clear();
        self.flat = None;
        self.home = None;
    }

    /// Roblox's home screen has no picture of its own: Roblox's mark, large, a shade off the dark it stands on.
    fn home(&mut self) -> Arc<LiquidPicture> {
        if self.home.is_none() {
            let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 424"><rect width="600" height="424" fill="#17191d"/><g transform="translate(404 150) rotate(15)"><path fill="#30353d" fill-rule="evenodd" d="M-168-168h336v336h-336zM-46-46h92v92h-92z"/><path fill="#454c57" d="M-168-168h336v5h-336zM-168-163h5v331h-5zM-46 41h92v5h-92z"/></g></svg>"##;
            self.home = crate::crisp::cover_bgra(svg, 600, 424).map(|p| Arc::new(LiquidPicture::new(600, 424, p.into_boxed_slice())));
        }
        self.home.clone().unwrap_or_else(|| self.flat())
    }

    /// What stands before a picture is in: a plain dark.
    fn flat(&mut self) -> Arc<LiquidPicture> {
        self.flat.get_or_insert_with(|| Arc::new(LiquidPicture::new(4, 4, [0x24u8, 0x1f, 0x1c, 0xff].repeat(16).into_boxed_slice()))).clone()
    }
}

/// Colours round a hue (degrees) as the liquid wears them: light at the hue, the deep one turned towards what a lit
/// liquid's shade goes to (red under yellow, blue under green), the shade near black.
fn hues(hue: f32) -> Hues {
    let rgb = |h: f32, s: f32, l: f32| {
        let v = hsla((h.rem_euclid(360.)) / 360., s, l, 1.).to_rgb();
        [v.r, v.g, v.b]
    };
    let warm = hue < 50. || hue >= 330.;
    let deep = if warm { hue - 20. } else if hue < 170. { hue + 34. } else { hue + 20. };
    Hues { light: rgb(hue, 0.96, if warm { 0.63 } else { 0.72 }), deep: rgb(deep, if warm { 0.90 } else { 0.80 }, if warm { 0.49 } else { 0.46 }), shade: rgb(deep, 0.66, 0.095) }
}

/// The hue a picture is mostly of, weighed by how strong each pixel's colour is; None for a grey one.
fn hue_of(rgba: &image::RgbaImage) -> Option<f32> {
    let mut bins = [0f32; 24];
    let mut seen = 0f32;
    for p in rgba.pixels().step_by(37) {
        let [r, g, b, _] = p.0.map(|v| f32::from(v) / 255.);
        let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
        let d = hi - lo;
        seen += 1.;
        if hi < 0.12 || d / hi < 0.18 {
            continue;
        }
        let h = 60. * if hi == r { ((g - b) / d).rem_euclid(6.) } else if hi == g { (b - r) / d + 2. } else { (r - g) / d + 4. };
        bins[(h / 15.) as usize % 24] += d * hi;
    }
    let near = |i: usize| bins[i] + 0.6 * (bins[(i + 23) % 24] + bins[(i + 1) % 24]);
    let top = (0..24).max_by(|a, b| near(*a).total_cmp(&near(*b)))?;
    if near(top) / seen.max(1.) < 0.02 {
        return None;
    }
    // (Between the bins: where the weight of the three lies.)
    let (l, m, r) = (bins[(top + 23) % 24], bins[top], bins[(top + 1) % 24]);
    Some(top as f32 * 15. + 7.5 + 15. * (r - l) / (l + m + r).max(1e-6))
}

/// A picture made ready for the card: at most 768 × 432 of its middle, and its colours.
fn read_picture(url: &str, grey: Hues) -> Option<(LiquidPicture, Hues)> {
    let (bytes, _) = images::fetch_bytes(url)?;
    let src = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = src.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let k = (768. / w as f32).min(432. / h as f32).max(256. / w.min(h) as f32).min(1.);
    let (tw, th) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
    let small = if (tw, th) == (w, h) { src } else { images::resize_part(&src, (0, 0, w, h), tw, th, images::Kernel::CatmullRom) };
    let colours = hue_of(&small).map_or(grey, hues);
    let mut px = small.into_raw();
    for p in px.chunks_exact_mut(4) {
        // (A see-through icon stands on the dark; the card takes blue first.)
        let a = u32::from(p[3]);
        let on = |v: u8, under: u32| ((u32::from(v) * a + under * (255 - a)) / 255) as u8;
        (p[0], p[1], p[2], p[3]) = (on(p[2], 0x24), on(p[1], 0x1f), on(p[0], 0x1c), 255);
    }
    Some((LiquidPicture::new(tw, th, px.into_boxed_slice()), colours))
}

// ── Keys on the form ──────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Look {
    /// On the theme's own ground.
    Plain,
    /// Over the picture: dark glass, white words, in every theme.
    Picture,
    /// The one to press.
    Main,
}

/// A round-ended key 32 tall: an icon, words, or both.
pub(super) fn key(id: impl Into<ElementId>, mark: Option<&'static str>, words: &str, look: Look, tip: Option<String>, on: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Stateful<Div> {
    let (fg, bg, over) = match look {
        Look::Plain => (c(TEXT), ca(WHITE, 0.08), ca(WHITE, 0.16)),
        Look::Picture => (hsla(0., 0., 0.96, 1.), hsla(0.625, 0.14, 0.055, 0.62), hsla(0.625, 0.14, 0.055, 0.86)),
        Look::Main => (c(INK), c(FACE), c(FACE_HI)),
    };
    let bare = words.is_empty();
    focusable(div().id(id))
        .h(px(32.))
        .when(bare, |d| d.w(px(32.)))
        .when(!bare, |d| d.px(px(14.)))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .rounded_full()
        .bg(bg)
        .hover(move |d| d.bg(over))
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fg)
        .whitespace_nowrap()
        .when_some(mark, |d, m| d.child(icon(m, 15., fg)))
        .when(!bare, |d| d.child(words.to_string()))
        .when_some(tip, |d, t| {
            let t: SharedString = t.into();
            d.tooltip(move |_, cx| cx.new(|_| Tip(t.clone())).into())
        })
        .on_click(move |e, w, cx| {
            cx.stop_propagation();
            on(e, w, cx)
        })
}

/// The green round tick an account that is in ends with, `grown` from 0 to 1 (and a little over).
fn tick(size: f32, grown: f32) -> Div {
    let s = size * grown.max(0.);
    div()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .child(div().size(px(s)).rounded_full().bg(c(DONE)).flex().items_center().justify_center().when(s > 4., |d| d.child(icon("check", s * 0.52, hsla(0.39, 0.6, 0.08, 1.)))))
}

/// The wait between two accounts: its seconds left in a ring that empties, or a turning mark when no one can say how
/// long it will be.
fn wait_mark(w: &LaunchWaitDto) -> AnyElement {
    const SIZE: f32 = 34.;
    let white = |a: f32| hsla(0., 0., 1., a);
    let Some(until) = w.until.filter(|t| w.whole > 0 && *t > Stamp::utc_now()) else { return spinner(20., white(0.92)) };
    let whole = w.whole as f32;
    let left = secs(Stamp::utc_now(), until).min(whole);
    let words = (left.ceil() as i64).to_string();
    div()
        .relative()
        .size(px(SIZE))
        .flex()
        .items_center()
        .justify_center()
        .child(div().absolute().inset_0().child(crate::motion::here(move |b, _, window, _| {
            let left = secs(Stamp::utc_now(), until).min(whole);
            paint_ring(b, left / whole, 2.5, white(0.95), white(0.2), window);
            left > 0.
        }).size_full()))
        .child(div().text_size(px(if words.len() > 2 { 11.5 } else { 14. })).font_weight(FontWeight::BOLD).text_color(white(1.)).child(words))
        .into_any_element()
}

fn decimal(v: f32) -> String {
    crate::lang::cur().decimal(&format!("{v:.1}"))
}

impl Root {
    /// What to paint for an account's game: the plain dark, then its picture coming in over it, and the liquid's
    /// colours. The picture is asked for the first time.
    pub(super) fn launch_picture(&mut self, it: &Item, cx: &mut Context<Self>) -> (Arc<LiquidPicture>, Option<(Arc<LiquidPicture>, Instant)>, Hues) {
        let accent = c(FACE);
        let grey = hues(accent.h * 360.);
        let flat = self.fly.pics.flat();
        let Some(game) = it.row.game.clone() else { return (self.fly.pics.home(), None, grey) };
        let place = look_place(&game);
        let cover = crate::pages::home::look(self, place, "cover").map(str::to_string);
        if cover.is_none() {
            self.want_looks(vec![place], cx);
        }
        // (Its cover; where it has none, or it can't be had, its icon.)
        let icon = game.icon_url.clone().filter(|u| !u.is_empty()).filter(|_| cover.is_some() || self.looks.contains_key(&place));
        let url = [cover, icon].into_iter().flatten().find(|u| !matches!(self.fly.pics.all.get(u), Some(Pic::None)));
        let Some(url) = url else { return (flat, None, grey) };
        match self.fly.pics.all.get(&url) {
            Some(Pic::Here(p, h, at)) => (flat, Some((p.clone(), *at)), *h),
            Some(_) => (flat, None, grey),
            None => {
                self.fly.pics.all.insert(url.clone(), Pic::Coming);
                cx.spawn(async move |this, cx| {
                    let u = url.clone();
                    let got = cx.background_executor().spawn(async move { read_picture(&u, grey) }).await;
                    let _ = this.update(cx, |r, cx| {
                        // (Its launch gone meanwhile: not kept.)
                        if let Some(p) = r.fly.pics.all.get_mut(&url) {
                            *p = got.map_or(Pic::None, |(p, h)| Pic::Here(Arc::new(p), h, Instant::now()));
                        }
                        r.over_changed(cx);
                    });
                })
                .detach();
                (flat, None, grey)
            }
        }
    }

    /// An account's picture and liquid, filling its box: painted anew at the motion's own pace, the form kept.
    /// `place`: where in that box, between pixels, for one that moves and grows (its corner and size).
    fn liquid_box(&mut self, l: &Rc<RefCell<Launch>>, i: usize, size: (f32, f32), row: bool, place: Option<(f32, f32, f32, f32)>, radius: (f32, f32), on: f32, bar: f32, alpha: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (flat, picture, hues) = {
            let l = l.borrow();
            self.launch_picture(l.items.get(i)?, cx)
        };
        let l = l.clone();
        Some(
            crate::motion::here(move |b, seen, window, cx| {
                let b = place.map_or(b, |(x, y, w, h)| Bounds::new(point(b.origin.x + px(x), b.origin.y + px(y)), gpui_kit::size(px(w), px(h))));
                let now = Instant::now();
                let mut launch = l.borrow_mut();
                let turned = {
                    let Some(it) = launch.items.get_mut(i) else { return false };
                    it.advance(now)
                };
                let Some(it) = launch.items.get(i) else { return false };
                let mut look = it.liquid(size, row, on, bar, &hues, now);
                let corners = Corners { top_left: px(radius.1), top_right: px(radius.1), bottom_left: px(radius.0), bottom_right: px(radius.0) };
                // (Under the picture only until it is wholly there.)
                let shown = picture.as_ref().map_or(0., |(_, at)| sm(0., 0.35, now.duration_since(*at).as_secs_f32()));
                if shown < 1. {
                    look.opacity = alpha;
                    window.paint_liquid(b, corners, flat.clone(), look);
                }
                if let Some((p, _)) = &picture
                    && shown > 0.
                {
                    look.opacity = alpha * shown;
                    window.paint_liquid(b, corners, p.clone(), look);
                }
                // The words' turn: a station filled, a second gone by.
                let second = it.secs().map_or(-1, |s| s as i64);
                let lively = turned || it.lively(now);
                let runs = it.runs() || (picture.is_some() && shown < 1.);
                let whole = secs(launch.began, Stamp::utc_now()) as i64;
                let tickd = !launch.over() && std::mem::replace(&mut launch.second, whole.max(second)) != whole.max(second);
                if lively || tickd {
                    super::parts::over_next_frame(window);
                }
                if !seen && !lively {
                    // (Something lies over it: it is looked at again before long.)
                    crate::motion::ask_after(window, Duration::from_millis(250), cx);
                    return false;
                }
                if runs && !crate::kit::looping() {
                    // (The window behind Roblox's: still moving on, at half the frames.)
                    crate::motion::ask_after(window, Duration::from_millis(33), cx);
                    return false;
                }
                runs
            })
            .size_full()
            .into_any_element(),
        )
    }

    /// It didn't get in because its sign-in is gone: signing in comes before trying again.
    fn launch_signed_out(&self, it: &Item, cx: &App) -> bool {
        it.step() == Step::Bad && !it.signed && (it.row.failed.as_deref() == Some("signedout") || self.accounts_in(cx).iter().any(|a| a.id == it.id && a.cookie_valid == Some(false)))
    }

    /// The button beside an account that didn't get in: Sign in, or Try again.
    fn launch_way_back(&self, key: impl Into<ElementId>, icon: bool, it: &Item, launching: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = it.id.clone();
        if self.launch_signed_out(it, cx) {
            return no_pick(self::key(key, icon.then_some("logIn"), &self.tr("card.relogin"), Look::Main, None, cx.listener(move |r, _, window, cx| pages::quick::open_for(r, &id, window, cx)))).into_any_element();
        }
        no_pick(self::key(key, icon.then_some("refresh"), &self.tr("pw.retry"), Look::Main, None, cx.listener(move |r, _, _, cx| r.launch_retry(vec![id.clone()], cx))).when(launching, |d| d.opacity(0.5))).into_any_element()
    }

    /// The accounts one press may try again together: those that didn't get in and may at once (not one that must sign
    /// in first, nor one the game banned), when all of them were asked for the same way.
    fn launch_again(&self, l: &Launch, cx: &App) -> Vec<String> {
        let able: Vec<&Item> = l.items.iter().filter(|it| it.step() == Step::Bad && it.row.failed.as_deref() != Some("banned") && !self.launch_signed_out(it, cx)).collect();
        if able.windows(2).any(|two| format!("{:?}", two[0].asked(Vec::new())) != format!("{:?}", two[1].asked(Vec::new()))) {
            return Vec::new();
        }
        able.into_iter().map(|it| it.id.clone()).collect()
    }

    fn launch_name(&self, id: &str, cx: &App) -> String {
        self.accounts_in(cx).iter().find(|a| a.id == id).map(pages::accounts::label).unwrap_or_default()
    }

    fn launch_face(&self, id: &str, size: f32, cx: &mut Context<Self>) -> Div {
        let a = self.accounts_in(cx).iter().find(|a| a.id == id).cloned();
        let radius = (size * 0.32).round();
        let picture = a.as_ref().and_then(|a| a.avatar_url.clone()).filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(&u, size, cx));
        let d = div().size(px(size)).flex_none().rounded(px(radius)).bg(hsla(0.625, 0.12, 0.2, 1.));
        match (picture, a) {
            (Some(p), _) => d.child(img(p).size_full().rounded(px(radius)).object_fit(ObjectFit::Cover)),
            (None, Some(a)) => {
                let (first, bg) = pages::accounts::letter_of(&a);
                d.bg(bg).flex().items_center().justify_center().text_size(px((size * 0.45).round())).font_weight(FontWeight::BOLD).text_color(hsla(0., 0., 1., 1.)).child(first)
            }
            _ => d,
        }
    }

    /// Where its server is, in a word: its country's name.
    fn launch_region(&self, it: &Item) -> Option<String> {
        it.row.region.as_ref().map(|(cc, _)| crate::pages::games::country_name(self, cc)).filter(|s| !s.is_empty())
    }

    /// Why an account didn't get in: in words, and in a word or two under its station.
    fn launch_why(&self, it: &Item) -> (String, String) {
        let r = &it.row;
        let (long, short) = match r.failed.as_deref().unwrap_or_default() {
            "start" => (r.text.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| self.tr("lf.notOpened")), self.tr("lf.notOpenedShort")),
            "closed" => (self.tr("lf.closed"), self.tr("lf.closedShort")),
            "noWindow" => (self.tr("lf.noWindow"), self.tr("lf.noWindowShort")),
            "left" => (self.tr("lf.left"), self.tr("lf.leftShort")),
            "signedout" => (self.tr("lf.signedOut"), self.tr("lf.signedOutShort")),
            "banned" => (self.tr("act.bannedByGame"), self.tr("act.bannedByGame")),
            _ => match r.code {
                Some(code) => (self.i18n.tv("lf.cutCode", &[("code", &code.to_string())]), self.i18n.tv("lf.code", &[("code", &code.to_string())])),
                None => (self.tr("lf.cut"), self.tr("lf.cutShort")),
            },
        };
        (long, short)
    }

    /// How Roblox's human check of its join goes, before Roblox opens or held in its window.
    fn check_words(&self, it: &Item) -> String {
        let held = it.row.note.as_deref() == Some("challenged");
        self.tr(match it.row.check.as_deref() {
            Some("auto") => "lf.check.auto",
            Some("yours") => "lf.check.yours",
            Some("asked") => "act.botCheck",
            _ if held => "act.botCheck",
            _ => "lf.check.ask",
        })
    }

    /// What the next account waits for, in a line.
    fn wait_words(&self, w: &LaunchWaitDto, cx: &App) -> String {
        let key = match w.why.as_str() {
            "delay" => "lf.wait.delay",
            "window" => "lf.wait.window",
            "join" => "lf.wait.join",
            "ram" => "lf.wait.ram",
            _ => "lf.wait",
        };
        self.i18n.tv(key, &[("name", &self.launch_name(&w.after, cx))])
    }

    /// Where an account is, in a line.
    fn launch_words(&self, it: &Item, row: bool, cx: &App) -> String {
        match it.row.note.as_deref() {
            Some("full") if !it.over() => return self.tr("act.serverFull"),
            Some("challenged") if !it.over() => return self.check_words(it),
            Some("update") if !it.over() => return self.tr("lf.update"),
            Some("download") if !it.over() => return self.tr("lf.download"),
            _ => {}
        }
        let region = self.launch_region(it);
        // (Counted from signing in on: the home screen's first.)
        let from_sign_in = |k: usize| (k + usize::from(it.home())).checked_sub(1);
        match it.step() {
            Step::Wait => self.tr("lf.wait"),
            Step::At(k) if from_sign_in(k).is_none() => self.check_words(it),
            Step::At(k) if from_sign_in(k) == Some(0) => self.tr("lf.signIn"),
            Step::At(k) if from_sign_in(k) == Some(1) => self.tr("lf.roblox"),
            Step::At(_) if it.home() => self.tr("lf.toHome"),
            Step::At(3) => self.tr("lf.server"),
            Step::At(_) => region.map_or_else(|| self.tr("lf.join"), |r| self.i18n.tv("lf.joinAt", &[("place", &r)])),
            Step::Done if it.home() => self.tr("lf.inHome"),
            Step::Done if row => {
                let game = it.row.game.as_ref().map(|g| crate::pages::home::clean(&g.name)).unwrap_or_default();
                match region {
                    Some(r) => self.i18n.tv("lf.inAt", &[("game", &game), ("place", &r)]),
                    None => self.i18n.tv("lf.inGame", &[("game", &game)]),
                }
            }
            Step::Done => self.tr("lf.in"),
            Step::Bad => self.launch_why(it).0,
            Step::Stopped => self.tr("lf.stopped"),
        }
        .replace("{name}", &self.launch_name(&it.id, cx))
    }

    /// The pill's own words while a launch is what it shows, `w` wide: the game's mark, who is opening, how far.
    pub(super) fn launch_pill(&mut self, l: &Rc<RefCell<Launch>>, w: f32, cx: &mut Context<Self>) -> AnyElement {
        let (n, words, tone, url) = {
            let l = l.borrow();
            let n = l.items.len();
            let bad = l.failed();
            let words = match l.items.first() {
                Some(it) if n == 1 => {
                    let name = self.launch_name(&it.id, cx);
                    self.i18n.tv(match it.step() { Step::Done if it.home() => "lf.pillHome", Step::Done => "lf.pillIn", Step::Bad => "lf.pillBad", Step::Stopped => "lf.stopped", _ => "lf.pillOpening" }, &[("name", &name)])
                }
                _ if !l.over() => self.i18n.tn("lf.opening", n as i64, &[]),
                _ if bad > 0 => self.i18n.tn("lf.someOut", bad as i64, &[]),
                _ if l.done() == 0 => self.tr("lf.stopped"),
                _ => self.i18n.tn("lf.allIn", l.done() as i64, &[]),
            };
            let none = l.over() && bad == 0 && l.done() == 0;
            let tone = if none { ca(TEXT, 0.45) } else if !l.over() { hsla(0., 0., 1., 0.95) } else if bad > 0 { c(BAD) } else { c(DONE) };
            let url = l.items.first().and_then(|i| i.row.game.as_ref()).and_then(|g| g.icon_url.clone()).filter(|u| !u.is_empty());
            (n, words, if crate::theme::light() && !l.over() { c(TEXT) } else { tone }, url)
        };
        let mark = (n != 1).then(|| url.and_then(|u| images::pic_sq(&u, 22., cx)));
        let track = {
            let l = l.clone();
            let under = if crate::theme::light() { ca(TEXT, 0.16) } else { hsla(0., 0., 1., 0.16) };
            crate::motion::here(move |b, _, window, cx| {
                let now = Instant::now();
                let mut l = l.borrow_mut();
                let turned = l.advance(now);
                let far = l.items.iter().map(Item::whole).sum::<f32>() / l.items.len().max(1) as f32;
                let r = b.size.height / 2.;
                window.paint_quad(fill(b, under).corner_radii(r));
                let to = b.size.width * clamp(far, 0., 1.);
                if to > px(0.5) {
                    window.paint_quad(fill(Bounds::new(b.origin, size(to.max(b.size.height), b.size.height)), tone).corner_radii(r));
                }
                if turned {
                    super::parts::over_next_frame(window);
                }
                let on = !l.over() || l.items.iter().any(|i| i.pour.f.iter().zip(0..).any(|(f, k)| k < i.parts() && *f < 0.998));
                if on && !crate::kit::looping() {
                    crate::motion::ask_after(window, Duration::from_millis(100), cx);
                    return false;
                }
                on
            })
        };
        div()
            .w(px(w))
            .h(px(BAR_PILL_H))
            .pl(px(5.))
            .pr(px(14.))
            .flex()
            .items_center()
            .gap(px(9.))
            .child(match mark {
                // (One account: its game's picture stands here, the form's own, grown from it.)
                None => div().size(px(22.)).flex_none(),
                Some(p) => div().size(px(22.)).flex_none().rounded(px(6.)).bg(ca(WHITE, 0.08)).map(|d| match p {
                    Some(p) => d.child(img(p).size_full().rounded(px(6.))),
                    None => d.flex().items_center().justify_center().child(icon("roblox", 13., ca(TEXT, 0.7))),
                }),
            })
            .child(div().flex_1().min_w_0().truncate().text_size(px(BAR_VALUE)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(words))
            .child(div().w(px((w * 0.27).min(104.))).h(px(4.)).flex_none().child(track.size_full()))
            .into_any_element()
    }

    /// The launch's form, `body` large now (its width, height and corner) on its way to `form`. Gives the picture
    /// filling it (one account's), what stands on it, and whether the picture covers the ground.
    pub(super) fn launch_form(&mut self, l: &Rc<RefCell<Launch>>, show: &Show, body: (f32, f32, f32), form: (f32, f32), alpha: f32, window: &mut Window, cx: &mut Context<Self>) -> (Option<AnyElement>, AnyElement, bool) {
        let now = Instant::now();
        {
            let mut l = l.borrow_mut();
            l.advance(now);
            if l.items.iter().any(|i| i.lively(now)) {
                window.request_animation_frame();
            }
            // Over and well: looked at again when it is to go.
            if l.over() && l.failed() == 0 && !std::mem::replace(&mut l.leave_asked, true) {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_secs_f32(STAYS + 0.03)).await;
                    let _ = this.update(cx, |r, cx| r.over_changed(cx));
                })
                .detach();
            }
        }
        let n = l.borrow().items.len();
        match n {
            0 => return (None, div().into_any_element(), false),
            1 => {}
            _ => return (None, self.launch_rows(l, show, form, cx), false),
        }
        let (w, h, r) = body;
        let k = sm(0.04, 0.27, show.q);
        let (pw, ph) = (mix(22., w, k), mix(22., h, k));
        let radius = mix(6., r, sm(0., 0.35, k));
        let (on, bar) = (sm(0.15, 0.85, k), sm(0.62, 0.92, show.q));
        let place = (mix(show.small_at.0 + 5., show.glass.0, k), mix(show.small_at.1 + 5., show.glass.1, k), pw, ph);
        let picture = self.liquid_box(l, 0, (ONE.0, form.1), false, Some(place), (radius, if show.flat { 0. } else { radius }), on, bar, alpha, cx).map(|p| div().absolute().inset_0().child(p).into_any_element());
        (picture, self.launch_one(l, show, (w, h), form, cx), true)
    }

    fn launch_one(&mut self, l: &Rc<RefCell<Launch>>, show: &Show, body: (f32, f32), form: (f32, f32), cx: &mut Context<Self>) -> AnyElement {
        let now = Instant::now();
        let l = l.borrow();
        let it = &l.items[0];
        let p = &it.pour;
        let step = it.step();
        let (bad, halted) = (step == Step::Bad, matches!(step, Step::Bad | Step::Stopped));
        let white = |a: f32| hsla(0., 0., 1., a);
        let id = it.id.clone();
        // A line that changes comes up into its place.
        let fresh = sm(0., 0.26, now.duration_since(p.since).as_secs_f32());
        let fresh = if matches!(step, Step::At(_) | Step::Wait) { fresh.max(if p.step == step { fresh } else { 0. }) } else { fresh };

        let name = match &it.row.game {
            Some(g) => crate::pages::home::clean(&g.name),
            None => "Roblox".to_string(),
        };
        let name = if name.is_empty() { "Roblox".to_string() } else { name };
        let words = self.launch_words(it, false, cx);
        let count = it.row.done.or(it.row.failed_at).map_or_else(|| secs(l.began, Stamp::utc_now()), |at| secs(l.began, at)) as i64;
        let launching = self.state_in(cx).launching;

        let head = show.on(1, div()).size_full().child(
            div()
                .absolute()
                .left_0()
                .bottom_0()
                .right(px(if bad { 268. } else { 150. }))
                .child(div().text_size(px(34.)).line_height(px(41.)).font_weight(FontWeight::BOLD).text_color(white(1.)).truncate().child(name))
                .child(
                    div()
                        .id("lf-words")
                        .relative()
                        .mt(px(4.))
                        .min_h(px(20.))
                        .opacity(fresh)
                        .top(px((1. - fresh) * 9.))
                        .text_size(px(15.))
                        .line_height(px(20.))
                        .text_color(if bad { c(BAD_WORDS) } else { hsla(0.6, 0.1, 0.93, 1.) })
                        .map(|d| if bad { d.line_clamp(2).tooltip({
                            let t: SharedString = words.clone().into();
                            move |_, cx| cx.new(|_| Tip(t.clone())).into()
                        }) } else { d.truncate() })
                        .child(words),
                ),
        );
        let head = if halted {
            head.when(bad, |d| {
                d.child(
                    div()
                        .absolute()
                        .right_0()
                        .bottom(px(2.))
                        .flex()
                        .gap(px(8.))
                        .opacity(fresh)
                        .child(no_pick(key("lf-activity", Some("history"), &self.tr("lf.activity"), Look::Picture, None, cx.listener(|r, _, _, cx| {
                            // (Home wherever it is: over the window's middle it lay on what it leads to.)
                            r.pill_home(Pill::Left, cx);
                            r.stats.tab = pages::stats::Tab::Activity;
                            r.go(Page::Stats);
                            cx.notify();
                        }))))
                        .child(self.launch_way_back("lf-again", true, it, launching, cx)),
                )
            })
        } else {
            head.child(
                div()
                    .absolute()
                    .right_0()
                    .bottom(px(-4.))
                    .flex()
                    .items_baseline()
                    .gap(px(6.))
                    .text_color(white(1.))
                    .child(div().text_size(px(52.)).line_height(px(56.)).font_weight(FontWeight::BOLD).child(count.to_string()))
                    .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).opacity(0.8).child(self.i18n.tn("lf.unit", count, &[]))),
            )
        };

        // ── The stations ──
        // Each stands where the liquid's own is drawn, whose box is scaled to cover the form's as it grows.
        let (w, h) = body;
        let fit = (w / form.0).max(h / form.1);
        let (ox, oy) = show.inset;
        let on_form = |x: f32, y: f32| (w / 2. + (x - form.0 / 2.) * fit - ox, h / 2. + (y - form.1 / 2.) * fit - oy);
        let marks = it.marks();
        let last = it.last_mark();
        let (icons, names): (&[&str], &[&str]) = if it.home() { (&["key", "roblox", "home"], &["lf.s.signIn", "lf.s.roblox", "lf.s.home"]) } else { (&["shieldCheck", "key", "roblox", "server", "play"], &["lf.s.check", "lf.s.signIn", "lf.s.roblox", "lf.s.server", "lf.s.game"]) };
        // (Roblox's check met later, in its window: the station waited at says so.)
        let held = |k: usize| it.row.note.as_deref() == Some("challenged") && step == Step::At(k);
        let region = self.launch_region(it);
        let short = if bad { self.launch_why(it).1 } else { String::new() };
        let mut stations = div().absolute().inset_0();
        let inside = sm(0.86, 0.98, show.q);
        for k in 0..=last {
            let hit = p.hit[k];
            let no = bad && k == it.parts().min(last);
            let f = clamp(p.fill[k].x, 0., 1.);
            let (x, y) = on_form(40. + 520. * marks[k], form.1 - 88.);
            let size = 15. * fit * (1. + p.pop[k].x * 1.5);
            let tone = if no { white(1.) } else if hit && f > 0.5 { hsla(0.6, 0.48, 0.085, 1.) } else { white(1.) };
            let strong = inside * (0.55 + 0.45 * f.max(if no { 1. } else { 0. })) * if k == last { 1. - sm(0., 0.5, p.tick.x) } else { 1. };
            stations = stations.child(div().absolute().left(px(x - size / 2.)).top(px(y - size / 2.)).opacity(strong).child(icon(if no { "x" } else if held(k) { "shieldCheck" } else { icons[k] }, size, tone)));
            if k == last && p.tick.x > 0.01 {
                stations = stations.child(div().absolute().left(px(x - 18.)).top(px(y - 18.)).child(tick(36., p.tick.x)));
            }
            let lit = hit || no || (!halted && matches!(step, Step::At(s) if s >= k));
            let title = if held(k) { self.tr("lf.s.check") } else if k == 3 && hit { region.clone().unwrap_or_else(|| self.tr(names[k])) } else { self.tr(names[k]) };
            let under = if no {
                short.clone()
            } else if hit && k == 0 && it.row.check.as_deref() == Some("none") {
                self.tr("lf.check.none")
            } else if hit && k == 0 && it.row.check.as_deref() == Some("solved") {
                self.tr("lf.check.solved")
            } else if hit {
                it.part_took(k).map(|t| self.i18n.tv("set.seconds", &[("n", &decimal(t))])).unwrap_or_default()
            } else if k == last && !halted {
                it.before.filter(|b| b[5] > 0.5).map(|b| self.i18n.tv("lf.lastTime", &[("n", &(b[5].round() as i64).to_string())])).unwrap_or_default()
            } else {
                String::new()
            };
            let tone = if no { c(BAD_WORDS) } else { white(1.) };
            let wide = if it.home() { 170. } else if k == 0 || k == last { 96. } else { 112. };
            let left = if k == 0 { 40. - 16. } else if k == last { 560. - wide + 16. } else { 40. + 520. * marks[k] - wide / 2. };
            stations = stations.child(
                show.on(3, div())
                    .size_full()
                    .absolute()
                    .child(
                        div()
                            .absolute()
                            .left(px(left))
                            .top(px(form.1 - 88. + 25.))
                            .w(px(wide))
                            .map(|d| if k == 0 { d.text_left() } else if k == last { d.text_right() } else { d.text_center() })
                            .opacity(if lit { 1. } else { 0.62 })
                            .text_color(tone)
                            .child(div().text_size(px(13.5)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).truncate().child(title))
                            .child(div().mt(px(1.)).text_size(px(12.5)).line_height(px(17.)).opacity(if no { 1. } else { 0.8 }).truncate().child(under)),
                    ),
            );
        }

        div()
            .relative()
            .size_full()
            .font_features(tnum())
            .child(stations)
            .child(
                show.on(0, div()).size_full().absolute().child(
                    div()
                        .absolute()
                        .left(px(14.))
                        .top(px(14.))
                        .h(px(32.))
                        .max_w(px(300.))
                        .pl(px(4.))
                        .pr(px(13.))
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .rounded_full()
                        .bg(hsla(0.625, 0.14, 0.055, 0.62))
                        .child(self.launch_face(&it.id, 24., cx).rounded_full())
                        .child(div().min_w_0().truncate().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(white(0.98)).child(self.launch_name(&it.id, cx))),
                ),
            )
            .child(div().absolute().left(px(24.)).right(px(24.)).top(px(form.1 - 228.)).h(px(106.)).child(head))
            .when(!it.over(), |d| {
                d.child(show.on(2, div()).absolute().right(px(54.)).top(px(14.)).child(no_pick(key("lf-stop", None, &self.tr("common.cancel"), Look::Picture, None, cx.listener(|r, _, _, cx| r.launch_cancel(cx))))))
            })
            .child(self.tuck(Pill::Left, show, 14., true, cx))
            .into_any_element()
    }

    fn launch_rows(&mut self, l: &Rc<RefCell<Launch>>, show: &Show, form: (f32, f32), cx: &mut Context<Self>) -> AnyElement {
        let now = Instant::now();
        let view = self.fly.view();
        let (cols, w, per) = l.borrow().grid(view);
        {
            // The page of the account opening now, unless the person turned it.
            let mut l = l.borrow_mut();
            let pages = l.items.len().div_ceil(per);
            if !l.paged
                && let Some(i) = l.items.iter().position(|i| matches!(i.step(), Step::At(_))).or_else(|| l.over().then(|| l.items.iter().position(|i| i.step() == Step::Bad)).flatten())
            {
                l.page = i / per;
            }
            l.page = l.page.min(pages.saturating_sub(1));
        }
        let (n, done, bad, over, page, pages) = {
            let l = l.borrow();
            (l.items.len(), l.done(), l.failed(), l.over(), l.page, l.items.len().div_ceil(per))
        };
        let count = {
            let l = l.borrow();
            if over { l.took } else { secs(l.began, Stamp::utc_now()) }
        } as i64;
        let title = if !over {
            self.i18n.tn("lf.opening", n as i64, &[])
        } else if bad > 0 {
            self.i18n.tn("lf.someOut", bad as i64, &[])
        } else if done == 0 {
            self.tr("lf.stopped")
        } else {
            self.i18n.tn("lf.allIn", done as i64, &[])
        };
        let sub = if over && bad > 0 {
            if done > 0 { self.i18n.tn("lf.othersIn", done as i64, &[]) } else { self.tr("lf.noneIn") }
        } else if over {
            self.i18n.tv("lf.after", &[("n", &count.to_string())])
        } else {
            let mut parts = vec![self.i18n.tv("set.seconds", &[("n", &count.to_string())])];
            if done > 0 {
                parts.push(self.i18n.tv("lf.nDone", &[("n", &done.to_string())]));
            }
            parts.push(self.i18n.tv("lf.nLeft", &[("n", &(n - done - bad).to_string())]));
            if bad > 0 {
                parts.push(self.i18n.tv("lf.nBad", &[("n", &bad.to_string())]));
            }
            parts.join(", ")
        };
        let launching = self.state_in(cx).launching;
        let again = if over { self.launch_again(&l.borrow(), cx) } else { Vec::new() };
        let turn = |to: usize| {
            cx.listener(move |r: &mut Root, _: &ClickEvent, _, cx| {
                if let Some(l) = &r.fly.launch_shown() {
                    let mut l = l.borrow_mut();
                    (l.page, l.paged) = (to, true);
                }
                r.over_changed(cx);
            })
        };
        let pager = (pages > 1).then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.))
                .child(no_pick(IconButton::new("lf-prev", "chevronLeft").size(28.).round().tip(self.tr("rx.prev")).disabled(page == 0).on_click(turn(page.saturating_sub(1)))))
                .child(div().min_w(px(34.)).text_center().text_size(px(12.5)).text_color(super::fly::quiet()).child(format!("{}/{pages}", page + 1)))
                .child(no_pick(IconButton::new("lf-next", "chevronRight").size(28.).round().tip(self.tr("rx.next")).disabled(page + 1 >= pages).on_click(turn((page + 1).min(pages - 1)))))
        });
        let head = show
            .on(0, div())
            .h(px(HEAD))
            .pl(px(20.))
            .pr(px(58.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .child(div().text_size(px(19.)).line_height(px(23.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).truncate().child(title))
                    .child(div().mt(px(3.)).text_size(px(12.5)).text_color(super::fly::quiet()).truncate().child(sub)),
            )
            .children(pager)
            .when(again.len() > 1, |d| {
                d.child(no_pick(key("lf-again-all", Some("refresh"), &self.tr("lf.retryAll"), Look::Main, None, cx.listener(move |r, _, _, cx| r.launch_retry(again.clone(), cx))).when(launching, |d| d.opacity(0.5))))
            })
            .when(!over, |d| d.child(no_pick(key("lf-stop", None, &self.tr("lf.stopRest"), Look::Plain, None, cx.listener(|r, _, _, cx| r.launch_cancel(cx))))));

        let white = |a: f32| hsla(0., 0., 1., a);
        let mut rows = div().px(px(PAD)).flex().flex_wrap().gap_x(px(10.)).gap_y(px(ROW_GAP));
        for (nth, i) in (page * per..n.min((page + 1) * per)).enumerate() {
            let liquid = self.liquid_box(l, i, (w, ROW_H), true, None, (18., 18.), 1., 1., show.part(nth + 1), cx);
            let l = l.borrow();
            let it = &l.items[i];
            let step = it.step();
            let is_bad = step == Step::Bad;
            let wait = l.wait.as_ref().filter(|w| step == Step::Wait && w.id == it.id);
            let words = wait.map_or_else(|| self.launch_words(it, true, cx), |w| self.wait_words(w, cx));
            let whole: SharedString = words.clone().into();
            let fresh = sm(0., 0.26, now.duration_since(it.pour.since).as_secs_f32());
            let last = {
                let d = div().flex_none().h(px(34.)).min_w(px(30.)).flex().items_center().justify_end();
                if is_bad {
                    d.opacity(fresh).child(self.launch_way_back(("lf-again", i), false, it, launching, cx))
                } else if step == Step::Done && it.pour.tick.to > 0. {
                    d.child(tick(30., it.pour.tick.x))
                } else if let Some(w) = wait {
                    d.child(wait_mark(w))
                } else {
                    d.when_some(it.secs().filter(|_| step != Step::Stopped), |d, s| d.child(div().text_size(px(21.)).font_weight(FontWeight::BOLD).text_color(white(1.)).child(self.i18n.tv("set.seconds", &[("n", &(s as i64).to_string())]))))
                }
            };
            rows = rows.child(
                show.on(nth + 1, div()).child(
                    div()
                        .relative()
                        .w(px(w))
                        .h(px(ROW_H))
                        .rounded(px(18.))
                        .children(liquid.map(|p| div().absolute().inset_0().child(p)))
                        .child(div().absolute().inset_0().rounded(px(18.)).border_1().border_color(white(0.13)))
                        .child(
                            div()
                                .absolute()
                                .left(px(14.))
                                .right(px(16.))
                                .top(px(14.))
                                .h(px(48.))
                                .flex()
                                .items_center()
                                .gap(px(12.))
                                .child(self.launch_face(&it.id, 44., cx))
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .child(div().text_size(px(16.5)).line_height(px(21.)).font_weight(FontWeight::BOLD).text_color(white(1.)).truncate().child(self.launch_name(&it.id, cx)))
                                        .child(
                                            div()
                                                .id(("lf-words", i))
                                                .mt(px(1.))
                                                .opacity(fresh)
                                                .text_size(px(13.))
                                                .line_height(px(17.))
                                                .text_color(if is_bad { c(BAD_WORDS) } else { hsla(0.6, 0.1, 0.93, 1.) })
                                                .truncate()
                                                .when(is_bad, |d| d.tooltip(move |_, cx| cx.new(|_| Tip(whole.clone())).into()))
                                                .child(words),
                                        ),
                                )
                                .child(last),
                        ),
                ),
            );
        }
        let _ = (form, cols);
        div().relative().size_full().font_features(tnum()).child(head).child(rows).child(self.tuck(Pill::Left, show, 20., false, cx)).into_any_element()
    }
}
