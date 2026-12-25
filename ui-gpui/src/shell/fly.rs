// The status bar's pills out of the bar. A pill can be pulled off it and carried anywhere: it stays a pill while it is
// held, opens into its form where it is let go, and goes back by itself when it is let go near the bar. A click opens it
// where it stands. Play sends the left one up to the middle of the window as the launch's form (launch_form.rs).
//
// Each pill is one body (`Body`): a place and a size on Apple's springs, which keep their speed when they are sent
// somewhere else, so a pill caught in flight, thrown or turned back never jumps. The shape itself, with the neck that
// thins between it and its place in the bar, is drawn on the card (Window::paint_drop). All of it is in the part over the
// app (parts::OverPart): what moves here draws nothing else again. The bar leaves out a pill that is out of it.
//
// The window's top edge is sticky (`hung`). A pill carried near it is caught by what the edge puts out (`strand`), and
// let go there it is no pill any more: it hangs from the edge, flowing out into it on both sides, with a face of its own
// (`Face`, top_form.rs): a line at rest, more with the mouse on it, all of it when it is pressed. Pulled down it is
// drawn out as dough is, and snaps off once it is pulled far enough; let go before that, it goes back. Those up there
// stand side by side as one strip; one open, the others make room. Which ones are up is kept between runs.
use std::time::Instant;

use super::capsule::{self, Pill, Show};
use super::launch_form::{self, Launch};
use super::*;
pub(super) use crate::motion::{Sp, button_down};

/// Room kept at the window's edges: right of the rail, before the right edge, under the top edge, over the bar.
pub(super) const LEFT: f32 = RAIL + 16.;
const RIGHT: f32 = 12.;
const TOP_ROOM: f32 = 48.;
/// How far over the pills' middle a form may reach down, and where the zone that takes a pill back starts.
const FOOT: f32 = 32.;
const ZONE: f32 = 52.;
/// How near the window's top edge a pill is caught by it (its own top from there), how far the mouse pulls one down
/// before it snaps off, how far apart those up there are, what the window's buttons need at the right of the edge, and
/// the key the title bar's free room is noted under.
const CATCH: f32 = 72.;
const SNAP: f32 = 118.;
const UP_GAP: f32 = 6.;
pub(super) const BUTTONS: f32 = 148.;
/// The mouse rests on one this long before it shows more.
const PEEK_AFTER: f32 = 0.09;
/// How far one flows out into the edge on either side.
const LIP: f32 = 18.;
pub(super) const TOP_ROOM_KEY: &str = "top-room";
const KEPT_UP: &str = "pillsUp";
/// The mark a pill leaves in the bar: its size, and how wide a press on it may be.
const MARK: (f32, f32) = (40., 4.);
const MARK_PRESS: f32 = 72.;
/// A pill pulled at follows this far at most; pulled further than `LET_GO` it comes off the bar.
const HELD_MOST: f32 = 42.;
const LET_GO: f32 = 52.;
/// A press that moves less than this is a click.
const DRAG_FROM: f32 = 4.;
/// What is out of the bar keeps at least this far inside the window's edges.
const EDGE: f32 = 8.;

pub(super) fn clamp(v: f32, a: f32, b: f32) -> f32 {
    v.max(a).min(b.max(a))
}
pub(super) fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// The quieter words on a form's glass: still 4.5 to 1 on it over the worst that can lie behind (drop_glass in
/// shaders.hlsl holds back what is too bright or too dark there).
pub(super) fn quiet() -> Hsla {
    crate::kit::glass_quiet()
}

/// Smoothly from 0 at `a` to 1 at `b`.
pub(super) fn sm(a: f32, b: f32, v: f32) -> f32 {
    let v = clamp((v - a) / (b - a), 0., 1.);
    v * v * (3. - 2. * v)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Mode {
    #[default]
    Dock,
    Form,
    Drag,
    Home,
    /// Hung on the window's top edge, whatever its face.
    Up,
}

/// What a pill shows: its words as in the bar (or its form); hung on the top edge: an icon beside an open one, a line,
/// more of it with the mouse on it, all of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Face {
    #[default]
    Pill,
    Bud,
    Rest,
    Peek,
    Open,
}

impl Face {
    pub const HUNG: [Face; 4] = [Face::Bud, Face::Rest, Face::Peek, Face::Open];
}

/// One of the accounts on the open left one's stage: how far it has come up onto it, and how much the mouse grows it.
pub(super) struct Actor {
    pub id: String,
    pub rise: Sp,
    pub grow: Sp,
}

struct Body {
    pill: Pill,
    x: Sp,
    y: Sp,
    w: Sp,
    h: Sp,
    /// What is left of the way to the mouse as it is caught up with.
    lag: (Sp, Sp),
    /// Its place in the bar lights up while it would go back there.
    hot: Sp,
    /// It lives on the window's top edge, not in the bar; its middle there, and how large each of its faces there is.
    hung: bool,
    seat: f32,
    faces: [(f32, f32); 4],
    /// How far its own top is from the edge; whether the edge holds it, how much, and where; pulled down from there: the
    /// mouse as it took hold of it.
    top: Sp,
    tied: bool,
    grip: Sp,
    tie_x: f32,
    pulled: Option<(f32, f32)>,
    /// What is drawn out between them: how far down it ends, half its width, and whether it has reached the pill.
    strand: Sp,
    girth: Sp,
    met: bool,
    /// Opened up there; the mouse on it, and for how long; no room for its line; its song is over and it goes.
    wide: bool,
    over: bool,
    dwell: f32,
    tight: bool,
    leaving: bool,
    /// The face it shows, and how much of each does as one gives way to another.
    face: Face,
    shown: [f32; 5],
    /// The screen pixel each of its faces there was last drawn from.
    face_on: [f32; 4],
    mode: Mode,
    /// Its place in the bar: the middle and the width.
    home: (f32, f32, f32),
    /// What it opens as: where it stands, its small card; carried off or sent up, its form. Their sizes, the form's
    /// first, and which of them it is.
    sizes: [(f32, f32); 2],
    card: bool,
    form: (f32, f32),
    /// How tall the two are without what makes them longer (the song's words), and the height it counts as open at.
    base: [f32; 2],
    whole: f32,
    /// Where its form was asked to stand; put there by the person; standing on the bar at its pill's place.
    at: (f32, f32),
    pinned: bool,
    anchored: bool,
    /// On its way up as a pill, not opened yet.
    rising: bool,
    /// Seconds left before it leaves (the breath it takes first, or the form closing before it goes).
    wait: f32,
    grab: (f32, f32),
    free: bool,
    speed: (f32, f32),
    was: (f32, f32),
    /// How open it is: 0 a pill, 1 its form. How far it is out of its place, 0 to 1.
    q: f32,
    off: f32,
    /// Its form's corner once it is opening, and what is left to make up since that changed.
    goal: Option<(f32, f32)>,
    slack: (f32, f32),
    /// How far they are from it.
    left: (f32, f32),
    /// The screen pixels its form's words and its pill's were last drawn from.
    on: [(f32, f32); 2],
    z: u32,
}

impl Body {
    fn new(pill: Pill) -> Self {
        let s = |d, b| Sp::new(0., d, b);
        Self {
            pill,
            x: s(0.5, 0.),
            y: s(0.5, 0.),
            w: s(0.5, 0.),
            h: Sp::new(BAR_PILL_H, 0.5, 0.),
            lag: (s(0.3, 0.), s(0.3, 0.)),
            hot: s(0.2, 0.),
            hung: false,
            seat: 0.,
            faces: [(58., 40.), (240., 40.), (340., 82.), (600., 220.)],
            top: s(0.36, 0.),
            tied: false,
            grip: s(0.24, 0.),
            tie_x: 0.,
            pulled: None,
            strand: s(0.42, 0.),
            girth: s(0.25, 0.),
            met: false,
            wide: false,
            over: false,
            dwell: 0.,
            tight: false,
            leaving: false,
            face: Face::Pill,
            shown: [1., 0., 0., 0., 0.],
            face_on: [0.; 4],
            mode: Mode::Dock,
            home: (0., 0., 0.),
            sizes: [(440., 200.); 2],
            card: false,
            form: (440., 200.),
            base: [200.; 2],
            whole: 200.,
            at: (0., 0.),
            pinned: false,
            anchored: false,
            rising: false,
            wait: 0.,
            grab: (0., 0.),
            free: false,
            speed: (0., 0.),
            was: (0., 0.),
            q: 0.,
            off: 0.,
            goal: None,
            slack: (0., 0.),
            left: (0., 0.),
            on: [(0., 0.); 2],
            z: 0,
        }
    }

    fn dock(&mut self) {
        let (x, y, w) = self.home;
        self.mode = Mode::Dock;
        self.x.snap(x);
        self.y.snap(y);
        self.w.snap(w);
        self.h.snap(BAR_PILL_H);
        self.hot.snap(0.);
        self.top.snap(y - BAR_PILL_H / 2.);
        self.grip.snap(0.);
        self.strand.snap(0.);
        (self.hung, self.tied, self.pulled, self.wide, self.over, self.leaving, self.dwell) = (false, false, None, false, false, false, 0.);
        (self.face, self.shown) = (Face::Pill, [1., 0., 0., 0., 0.]);
        (self.speed, self.was, self.q, self.off, self.wait, self.z) = ((0., 0.), (x, y), 0., 0., 0., 0);
        (self.pinned, self.anchored, self.rising) = (false, false, false);
        (self.goal, self.slack) = (None, (0., 0.));
    }

    /// Hung there at once, at rest.
    fn hang(&mut self) {
        let (w, h) = self.size_of(self.face_now(false));
        self.stick();
        self.x.snap(self.seat);
        self.w.snap(w);
        self.h.snap(h);
        self.top.snap(0.);
        self.y.snap(h / 2.);
        self.grip.snap(1.);
        self.strand.snap(0.);
        self.girth.snap(w * 0.47);
        (self.met, self.wide, self.tie_x, self.was) = (true, false, self.seat, (self.seat, h / 2.));
        self.face = self.face_now(false);
        self.shown = [0.; 5];
        self.shown[self.face as usize] = 1.;
    }

    /// Let go near the edge, or sent there: it goes flat against it, as fast as it was going.
    fn stick(&mut self) {
        let v = self.speed.1;
        (self.mode, self.hung, self.tied, self.pulled) = (Mode::Up, true, true, None);
        (self.rising, self.wait, self.pinned, self.anchored, self.dwell) = (false, 0., false, false, f32::NEG_INFINITY);
        self.top.go(0., 0.36, 0.);
        self.top.v = clamp(v, -1600., 600.);
    }

    /// No longer held by the edge: what was drawn out goes back into it.
    fn loose(&mut self) {
        if !std::mem::take(&mut self.tied) {
            return;
        }
        self.strand.x = clamp(self.top.x, 0., 44.);
        self.strand.v = -260.;
        self.strand.go(0., 0.4, 0.);
        (self.pulled, self.met, self.wide, self.dwell) = (None, false, false, 0.);
    }

    /// The face it shows now, `beside`: another one is open up there.
    fn face_now(&self, beside: bool) -> Face {
        match self.mode {
            Mode::Up if self.wide => Face::Open,
            Mode::Up if beside => Face::Bud,
            Mode::Up if self.dwell >= PEEK_AFTER => Face::Peek,
            Mode::Up if self.tight => Face::Bud,
            Mode::Up => Face::Rest,
            Mode::Drag if self.pulled.is_some() => if self.tight { Face::Bud } else { Face::Rest },
            _ => Face::Pill,
        }
    }

    fn size_of(&self, face: Face) -> (f32, f32) {
        match face {
            Face::Pill => (self.home.2, BAR_PILL_H),
            f => self.faces[f as usize - 1],
        }
    }

    /// How open it is up there, 0 at its line to 1.
    fn opened(&self) -> f32 {
        clamp((self.h.x - self.faces[1].1) / (self.faces[3].1 - self.faces[1].1).max(1.), 0., 1.)
    }

    /// How much it lies flat against the edge: 1 there, 0 a little under it.
    fn flat(&self) -> f32 {
        clamp(self.grip.x, 0., 1.) * clamp(1. - self.top.x / 14., 0., 1.)
    }

    /// Its size as drawn.
    fn size(&self) -> (f32, f32) {
        (self.w.x.max(20.), self.h.x.max(20.))
    }

    /// Its corner, but for how it is drawn out: that never carries the words.
    fn corner(&self) -> (f32, f32) {
        (self.x.x - self.w.x / 2., self.y.x - self.h.x / 2.)
    }

    /// How far from its corner its form's words stand for a goal: they are at their own place a little before it is.
    fn lead(&self, goal: Option<(f32, f32)>) -> (f32, f32) {
        let Some(g) = goal else { return (0., 0.) };
        let c = self.corner();
        let far = (g.0 - c.0, g.1 - c.1);
        let t = 1. - sm(3., 70., far.0.hypot(far.1));
        (far.0 * t, far.1 * t)
    }

    /// The corner of its form's words.
    fn words(&self) -> (f32, f32) {
        match self.goal {
            Some(g) => (g.0 + self.left.0, g.1 + self.left.1),
            None => {
                let c = self.corner();
                (c.0 + self.slack.0, c.1 + self.slack.1)
            }
        }
    }

    /// Where its form's words and its pill's stand now, in whole pixels of the screen, and how far that is from where
    /// they are, by which all of it is drawn moved. (Up on the edge its faces have pixels of their own.)
    fn on_pixels(&mut self, scale: f32) -> ([(f32, f32); 2], (f32, f32)) {
        let at = [self.words(), (self.x.x - self.home.2 / 2., self.y.x - BAR_PILL_H / 2.)];
        let keep = |v: f32, was: f32| if (v * scale - was).abs() < 0.7 { was } else { (v * scale).round() };
        for (on, at) in self.on.iter_mut().zip(at) {
            *on = (keep(at.0, on.0), keep(at.1, on.1));
        }
        let off = |i: usize| (self.on[i].0 / scale - at[i].0, self.on[i].1 / scale - at[i].1);
        let (form, pill) = (off(0), off(1));
        let k = if self.hung || self.tied { 0. } else { 1. };
        let q = sm(0., 1., self.q);
        (self.on, (mix(pill.0, form.0, q) * k, mix(pill.1, form.1, q) * k))
    }

    /// They go with the body, only ever towards their place, and stand still once there, whatever the edges round them
    /// do. Their place changed (the form grew, went home, was taken hold of): they go on from where they are.
    fn follow_goal(&mut self, dt: f32) {
        let goal = (self.mode == Mode::Form && !self.rising && self.wait <= 0.).then_some((self.x.to - self.form.0 / 2., self.y.to - self.form.1 / 2.));
        let (c, l) = (self.corner(), self.lead(goal));
        let new = goal != self.goal;
        if new {
            let at = self.words();
            self.slack = (at.0 - c.0 - l.0, at.1 - c.1 - l.1);
            self.goal = goal;
        }
        let k = (-dt / 0.07).exp();
        let less = |v: f32| if (v * k).abs() < 0.2 { 0. } else { v * k };
        self.slack = (less(self.slack.0), less(self.slack.1));
        if let Some(g) = goal {
            let to = |was: f32, now: f32| if new { now } else { now.clamp(was.min(0.), was.max(0.)) };
            self.left = (to(self.left.0, c.0 + l.0 + self.slack.0 - g.0), to(self.left.1, c.1 + l.1 + self.slack.1 - g.1));
        }
    }

    fn becomes(&mut self, card: bool) {
        (self.card, self.form) = (card, self.sizes[card as usize]);
    }

    /// Where its form stands for being asked at `at`: wholly in the window, clear of the rail and the bar.
    fn place(&mut self, at: (f32, f32), pinned: bool, anchored: bool, view: (f32, f32)) -> (f32, f32) {
        (self.at, self.pinned, self.anchored) = (at, pinned, anchored);
        self.becomes(anchored);
        let w = self.form.0;
        (clamp(at.0, LEFT + w / 2., (view.0 - RIGHT - w / 2.).max(LEFT + w / 2.)), self.level())
    }

    /// How high its form's middle stands: on its pill's place, or where it was put, its top
    /// there however long it is.
    fn level(&self) -> f32 {
        let (h, base) = (self.form.1, self.base[self.card as usize]);
        if self.anchored {
            return self.home.1 + BAR_PILL_H / 2. - h / 2.;
        }
        let hold = |y: f32, h: f32| clamp(y, TOP_ROOM + h / 2., (self.home.1 - FOOT - h / 2.).max(TOP_ROOM + h / 2.));
        hold(hold(self.at.1, base) + (h - base) / 2., h)
    }

    /// Its form is that tall now. An open one is so at once, its words with it (what grows does so smoothly itself),
    /// from the edge it stands on.
    fn grown(&mut self, sizes: [(f32, f32); 2]) {
        self.sizes = sizes;
        let (was, form) = (self.form, sizes[self.card as usize]);
        if was == form {
            return;
        }
        if self.mode != Mode::Form || self.rising || self.wait > 0. || was.0 != form.0 {
            // (The form it closes from keeps its height for how far it still is open.)
            if self.mode == Mode::Form || self.mode == Mode::Dock || self.mode == Mode::Up {
                self.form = form;
            }
            return;
        }
        self.form = form;
        let (dh, dy) = (form.1 - was.1, self.level() - self.y.to);
        (self.h.x, self.h.to) = (self.h.x + dh, form.1);
        (self.y.x, self.y.to) = (self.y.x + dy, self.y.to + dy);
        self.was.1 += dy;
        if let Some(g) = self.goal.as_mut() {
            // (As follow_goal works it out, or it would take it for another place.)
            *g = (self.x.to - form.0 / 2., self.y.to - form.1 / 2.);
        }
    }

    fn bloom(&mut self, at: (f32, f32), pinned: bool, view: (f32, f32)) {
        let (x, y) = self.place(at, pinned, false, view);
        (self.mode, self.wait, self.rising) = (Mode::Form, 0., false);
        // (One beat for all four: an edge that is already in place stays there.)
        self.x.go(x, 0.5, 0.);
        self.y.go(y, 0.5, 0.);
        self.w.go(self.form.0, 0.5, 0.);
        self.h.go(self.form.1, 0.5, 0.);
    }

    /// Opened on the bar, over its own place: the left one at the left edge, the right one at the right. Hung on the top
    /// edge it opens there.
    fn open(&mut self, view: (f32, f32)) {
        if self.hung {
            self.wide = true;
            return;
        }
        let w = self.sizes[1].0;
        let x = match self.pill {
            Pill::Left => LEFT + w / 2.,
            Pill::Music => self.home.0,
            Pill::Right => view.0 - RIGHT - w / 2.,
        };
        let (x, y) = self.place((x, 0.), false, true, view);
        (self.mode, self.wait, self.rising) = (Mode::Form, 0., false);
        self.x.go(x, 0.5, 0.);
        self.y.go(y, 0.5, 0.);
        self.w.go(self.form.0, 0.5, 0.);
        self.h.go(self.form.1, 0.5, 0.);
    }

    /// Up to the middle of the window. From the bar it takes a breath first: it sinks a little and gathers itself.
    fn fly(&mut self, view: (f32, f32)) {
        // (One on the top edge opens where it is.)
        if self.hung {
            return self.open(view);
        }
        let docked = self.mode == Mode::Dock;
        self.mode = Mode::Form;
        self.place(middle(view), false, false, view);
        self.rising = false;
        if docked {
            self.wait = 0.11;
            self.y.go(self.home.1 + 5., 0.2, 0.);
            self.w.go((self.home.2 - 16.).max(40.), 0.2, 0.);
            self.h.go(29., 0.2, 0.);
        } else {
            self.wait = 0.;
            self.leave(view);
        }
    }

    /// Up first, then across, so its way there curves; it opens as it arrives.
    fn leave(&mut self, view: (f32, f32)) {
        let (x, y) = self.place(middle(view), false, false, view);
        self.rising = true;
        self.w.go(self.home.2, 0.3, 0.);
        self.h.go(BAR_PILL_H, 0.3, 0.);
        self.x.go(x, 0.84, 0.);
        self.y.go(y, 0.64, 0.);
    }

    fn go_home(&mut self) {
        // (Up there it only closes; carried off a little way, it goes back.)
        if self.hung {
            (self.wide, self.dwell) = (false, f32::NEG_INFINITY);
            if self.mode != Mode::Up {
                self.stick();
            }
            return;
        }
        self.loose();
        if matches!(self.mode, Mode::Dock | Mode::Home | Mode::Up) {
            return;
        }
        (self.mode, self.rising, self.pinned, self.anchored) = (Mode::Home, false, false, false);
        self.wait = if self.q > 0.4 { 0.1 } else { 0. };
        self.w.go(self.home.2, 0.36, 0.);
        self.h.go(BAR_PILL_H, 0.34, 0.);
        if self.wait <= 0. {
            self.homing();
        }
    }

    fn homing(&mut self) {
        self.x.go(self.home.0, 0.5, 0.);
        self.y.go(self.home.1, 0.62, 0.);
    }

    /// Down from the top edge, to its place in the bar.
    fn unhang(&mut self) {
        if !std::mem::take(&mut self.hung) {
            return;
        }
        self.loose();
        if self.mode == Mode::Up {
            self.mode = Mode::Form;
            self.go_home();
        }
        self.free = true;
    }

    /// Its form's size changed, or the window's: it settles anew where it stands.
    fn refit(&mut self, view: (f32, f32)) {
        if self.mode != Mode::Form || self.rising || self.wait > 0. {
            return;
        }
        if self.anchored { self.open(view) } else { self.bloom(self.at, self.pinned, view) }
    }

    /// Wholly in the window, however far the mouse went or a form grows on its way: at an edge it stops, and grows
    /// inwards.
    fn keep_in(&mut self, view: (f32, f32)) {
        let hold = |s: &mut Sp, half: f32, whole: f32| {
            let x = clamp(s.x, half + EDGE, whole - half - EDGE);
            if x != s.x {
                if (s.x - x) * s.v > 0. {
                    s.v = 0.;
                }
                s.x = x;
            }
        };
        hold(&mut self.x, self.w.x / 2., view.0);
        let half = self.h.x / 2.;
        // (Held by the top edge it may go right up to it.)
        if self.tied && self.y.x < half + EDGE { self.y.x = self.y.x.max(half) } else { hold(&mut self.y, half, view.1) }
    }

    /// What the edge has to do with it, one step on.
    fn tie(&mut self, dt: f32) {
        self.grip.to = if self.tied { 1. } else { 0. };
        self.grip.step(dt);
        if !self.tied {
            self.strand.step(dt);
            if self.strand.x.abs() < 0.3 && self.strand.v.abs() < 4. {
                self.strand.snap(0.);
            }
            return;
        }
        // (Carried along the edge it draws its hold on it after it.)
        if self.pulled.is_none() {
            self.tie_x += (self.x.x - self.tie_x) * (1. - (-dt / 0.05).exp());
        }
        let gap = self.top.x.max(0.);
        if !self.met {
            self.strand.go(gap, 0.24, 0.);
            self.strand.step(dt);
            self.met = self.strand.x >= gap - 1.5;
        }
        if self.met {
            (self.strand.x, self.strand.v) = (gap, 0.);
        }
        let t = clamp(gap / SNAP, 0., 1.);
        self.girth.to = if self.met { mix(self.w.x * 0.47, 7., t.powf(0.55)) } else { 11. };
        self.girth.step(dt);
    }

    /// What is drawn out from the edge now: how far down it ends, half its width, and how round it joins.
    fn drawn_out(&self) -> Option<(f32, f32, f32)> {
        if self.tied {
            let end = if self.met { self.top.x + 6. } else { self.strand.x };
            return (self.top.x > 0.6 && end > 1.).then(|| (end, self.girth.x.max(4.), if self.met { 30. * clamp(self.top.x / 36., 0.05, 1.) } else { end.min(24.) }));
        }
        (self.strand.x > 0.6).then(|| (self.strand.x, 6. + self.strand.x * 0.24, (self.strand.x * 1.1).min(26.)))
    }

    /// One face gives way to another: out first, then in.
    fn turn(&mut self, dt: f32) {
        let now = self.face as usize;
        let busy = (0..5).any(|i| i != now && self.shown[i] > 0.25);
        for (i, a) in self.shown.iter_mut().enumerate() {
            let to = if i == now && !busy { 1. } else { 0. };
            *a += (to - *a) * (1. - (-dt * if to > 0. { 13. } else { 26. }).exp());
            if (to - *a).abs() < 0.004 {
                *a = to;
            }
        }
    }

    /// Nothing about the top edge moves on it.
    fn hangs_still(&self) -> bool {
        let edge = if self.tied { self.met && (self.mode != Mode::Up || (self.top.x == 0. && self.top.to == 0.)) } else { self.strand.x == 0. };
        edge && (self.grip.x - self.grip.to).abs() < 2e-3 && self.shown[self.face as usize] == 1. && !(self.mode == Mode::Up && self.over && !self.leaving && (0. ..PEEK_AFTER).contains(&self.dwell))
    }

    fn still(&self) -> bool {
        self.x.still() && self.y.still() && self.w.still() && self.h.still()
    }

    /// Nothing of it moves.
    fn settled(&self) -> bool {
        matches!(self.mode, Mode::Dock | Mode::Form | Mode::Up) && self.hangs_still() && !self.rising && self.wait <= 0. && self.still() && self.slack == (0., 0.) && (self.hot.x - self.hot.to).abs() < 2e-3
    }
}

/// Where a launch's form stands: the middle of the room right of the rail, a little over the window's own.
fn middle(view: (f32, f32)) -> (f32, f32) {
    ((LEFT + view.0 - RIGHT) / 2., view.1 * 0.465)
}

struct Press {
    pill: Pill,
    at: (f32, f32),
    drag: bool,
    /// The mouse's button itself was seen down as the press came (not so for a finger, or a press handed to this
    /// window alone): then the button is what says when it is let go.
    seen: bool,
}

/// What the left pill shows: the open windows, or a launch.
type Shown = Option<std::rc::Rc<std::cell::RefCell<Launch>>>;

/// One content giving way to another: out, then in.
struct Swap {
    left: f32,
    whole: f32,
    next: Option<Shown>,
}

/// The pills out of the bar and the launch shown (Root's own).
pub struct Fly {
    bodies: [Body; 3],
    /// The pills the bar leaves out and this layer draws, as both were last told (`bar_changed`).
    told: [bool; 3],
    press: Option<Press>,
    mouse: (f32, f32),
    smooth: (f32, f32),
    top: u32,
    last: Option<Instant>,
    view: (f32, f32),
    /// The title bar's free room, from its left to its right; the pills up there as kept last (None: not read yet).
    room: (f32, f32),
    kept: Option<Vec<Pill>>,
    launch: Shown,
    swap: Option<Swap>,
    /// The song as it last played (its pill still shows it on its way out of the top edge); the accounts on the left
    /// one's stage; how far each of the right one's strips hangs; the accounts' pictures there, by user, and those asked
    /// for.
    pub(super) song: Option<crate::media::Playing>,
    pub(super) stage: Vec<Actor>,
    pub(super) strips: [Sp; 5],
    pub(super) busts: std::collections::HashMap<i64, String>,
    pub(super) busts_asked: std::collections::HashSet<i64>,
    /// The launch is over and gone home: its last word stands a moment before the pill is the windows' again.
    resting: Option<f32>,
    /// Play was pressed and its launch hasn't started yet: when, and what was asked.
    asked: Option<(Instant, Cmd)>,
    /// What the launch shown was asked with, for Try again.
    cmd: Option<Cmd>,
    seen: Option<u64>,
    pub(super) pics: launch_form::Pics,
    pub(super) words: super::song_words::Words,
    #[cfg(feature = "shot")]
    shot_opened: bool,
    #[cfg(feature = "shot")]
    shot_launched: bool,
}

impl Default for Fly {
    fn default() -> Self {
        Self {
            bodies: [Body::new(Pill::Left), Body::new(Pill::Music), Body::new(Pill::Right)],
            told: [false; 3],
            press: None,
            mouse: (0., 0.),
            smooth: (0., 0.),
            top: 0,
            last: None,
            view: (0., 0.),
            room: (0., 0.),
            kept: None,
            launch: None,
            swap: None,
            song: None,
            stage: Vec::new(),
            strips: [Sp::new(0., 0.32, 0.); 5],
            busts: Default::default(),
            busts_asked: Default::default(),
            resting: None,
            asked: None,
            cmd: None,
            seen: None,
            pics: Default::default(),
            words: Default::default(),
            #[cfg(feature = "shot")]
            shot_opened: false,
            #[cfg(feature = "shot")]
            shot_launched: false,
        }
    }
}

impl Fly {
    fn body(&mut self, p: Pill) -> &mut Body {
        &mut self.bodies[p as usize]
    }

    fn front(&mut self, p: Pill) {
        self.top += 1;
        self.bodies[p as usize].z = self.top;
    }

    /// The pill's form is open, or on its way there.
    pub fn shows(&self, p: Pill) -> bool {
        let b = &self.bodies[p as usize];
        b.mode == Mode::Form || (b.mode == Mode::Up && b.wide)
    }

    /// It hangs on the window's top edge.
    pub fn hangs(&self, p: Pill) -> bool {
        self.bodies[p as usize].hung
    }

    /// It is a pill at rest.
    pub(super) fn at_rest(&self, p: Pill) -> bool {
        matches!(self.bodies[p as usize].mode, Mode::Dock | Mode::Up)
    }

    /// A launch is what the left pill shows (its own words for it stand there, not the bar's).
    pub fn launching(&self) -> bool {
        self.launch.is_some()
    }

    /// The bar leaves this pill out, and it is drawn here. (Not `away` itself: a pill that lands does so as this layer
    /// is drawn, after the bar was; left to neither, it would be gone for a frame.)
    pub fn out(&self, p: Pill) -> bool {
        self.told[p as usize]
    }

    /// The pill is more than a pill: its picture is drawn apart from its words, on its way to its place in the form.
    pub(super) fn grows(&self, p: Pill) -> bool {
        self.bodies[p as usize].q > 0.004
    }

    /// The pills that are somewhere else than in the bar, or drawn over their place with a launch in them.
    pub(super) fn away(&self) -> [bool; 3] {
        Pill::ALL.map(|p| self.bodies[p as usize].mode != Mode::Dock || (p == Pill::Left && (self.launch.is_some() || self.swap.is_some())))
    }

    pub(super) fn view(&self) -> (f32, f32) {
        self.view
    }

    pub(super) fn view_h(&self) -> f32 {
        self.view.1
    }

    pub(super) fn launch_shown(&self) -> Shown {
        self.launch.clone()
    }

    /// The launch it shows next, or now.
    pub(super) fn launch_coming(&self) -> Shown {
        match self.swap.as_ref().and_then(|s| s.next.clone()) {
            Some(next) => next,
            None => self.launch.clone(),
        }
    }

    /// The pills on the top edge, in the bar's order.
    fn up(&self) -> Vec<Pill> {
        Pill::ALL.into_iter().filter(|p| self.bodies[*p as usize].hung).collect()
    }

    /// Whether `p` finds room on the top edge beside the ones there, each an icon if need be.
    fn fits_up(&self, p: Pill) -> bool {
        let with: Vec<f32> = Pill::ALL.into_iter().filter(|q| *q == p || self.bodies[*q as usize].hung).map(|q| self.bodies[q as usize].faces[0].0).collect();
        row(&with) <= self.room.1 - self.room.0
    }

    /// The pill carried near enough to the top edge to be caught by it.
    fn over_top(&self) -> Option<Pill> {
        Pill::ALL.into_iter().find(|p| {
            let b = &self.bodies[*p as usize];
            b.mode == Mode::Drag && b.free && b.pulled.is_none() && b.top.x < if b.tied { CATCH + 26. } else { CATCH } && self.fits_up(*p)
        })
    }

    /// The top edge's pills side by side, in the window's middle as far as the title bar's free room lets them: with too
    /// little for all their lines the last ones are icons, and with too little for that they go down. One open or with
    /// the mouse on it may lie over what else is in the title bar, but for the window's buttons. `extra`: one carried
    /// there, counted in.
    fn seats(&mut self, extra: Option<Pill>) {
        let room = self.room.1 - self.room.0;
        let mut pills: Vec<Pill> = Pill::ALL.into_iter().filter(|q| Some(*q) == extra || self.bodies[*q as usize].hung).collect();
        while !pills.is_empty() && row(&pills.iter().map(|p| self.bodies[*p as usize].faces[0].0).collect::<Vec<_>>()) > room {
            if let Some(p) = pills.pop() {
                self.body(p).unhang();
            }
        }
        if pills.is_empty() {
            return;
        }
        let mut lines: Vec<f32> = pills.iter().map(|p| self.bodies[*p as usize].faces[1].0).collect();
        for i in (0..pills.len()).rev() {
            let tight = row(&lines) > room;
            if tight {
                lines[i] = self.bodies[pills[i] as usize].faces[0].0;
            }
            self.body(pills[i]).tight = tight;
        }
        let wide = pills.iter().copied().find(|p| self.bodies[*p as usize].mode == Mode::Up && self.bodies[*p as usize].wide);
        let mut sizes = Vec::with_capacity(pills.len());
        for p in &pills {
            let b = self.body(*p);
            let face = b.face_now(wide.is_some_and(|w| w != *p));
            // (One carried there isn't one of them yet: the room its line will take.)
            sizes.push(b.size_of(if face == Face::Pill { if b.tight { Face::Bud } else { Face::Rest } } else { face }));
            b.face = face;
        }
        let (lo, hi) = if sizes.iter().any(|s| s.1 > 41.) { (LEFT.min(self.room.0), (self.view.0 - BUTTONS).max(self.room.1)) } else { self.room };
        let all = |sizes: &[(f32, f32)]| row(&sizes.iter().map(|s| s.0).collect::<Vec<_>>());
        // (Never wider than there is room for: the one that is more than a line gives.)
        let over = all(&sizes) - (hi - lo);
        if let Some(s) = sizes.iter_mut().find(|s| s.1 > 41.).filter(|_| over > 0.) {
            s.0 = (s.0 - over).max(58.);
        }
        let whole = all(&sizes);
        let mut x = clamp(self.view.0 / 2. - whole / 2., lo, hi - whole);
        for (p, (w, h)) in pills.into_iter().zip(sizes) {
            let b = self.body(p);
            b.seat = (x + w / 2.).round();
            x += w + UP_GAP;
            if b.mode == Mode::Up || b.pulled.is_some() {
                let dur = if h > 41. { 0.44 } else { 0.4 };
                if (b.w.to, b.h.to) != (w, h) {
                    b.w.go(w, dur, 0.);
                    b.h.go(h, dur, 0.);
                }
                if b.mode == Mode::Up && b.x.to != b.seat {
                    b.x.go(b.seat, 0.4, 0.);
                }
            }
        }
    }

    /// Which of those hung on the top edge the mouse at `at` is on (told by where they are: what covers a face as it
    /// comes or goes would hide the pill under it from the mouse). True when that changed.
    fn point(&mut self, at: Option<(f32, f32)>) -> bool {
        let mut changed = false;
        for p in Pill::ALL {
            let b = &self.bodies[p as usize];
            // (One carried is under it all along, and still is as it is let go.)
            let over = b.mode == Mode::Drag || at.is_some_and(|at| (at.0 - b.x.x).abs() <= b.w.x / 2. && (at.1 - b.y.x).abs() <= b.h.x / 2.);
            if over != b.over {
                self.point_at(p, over);
                changed = true;
            }
        }
        changed
    }

    /// The mouse came onto one hung on the top edge, or left it.
    fn point_at(&mut self, p: Pill, over: bool) {
        let b = self.body(p);
        if std::mem::replace(&mut b.over, over) != over {
            b.dwell = 0.;
        }
    }

    fn change(&mut self, over: f32, next: Shown) {
        self.swap = Some(Swap { left: over, whole: over, next: Some(next) });
    }

    /// The content on its way in is there at once (the pill is taken hold of).
    fn finish_change(&mut self) {
        if let Some(next) = self.swap.take().and_then(|s| s.next) {
            self.launch = next;
        }
        self.resting = None;
    }

    /// How much of the left pill's content shows while one gives way to another.
    fn swap_alpha(&self, p: Pill) -> f32 {
        match &self.swap {
            Some(s) if p == Pill::Left => sm(0., 1., (s.left / s.whole * 2. - 1.).abs()),
            _ => 1.,
        }
    }

    /// What is on the open ones moves: the accounts come up onto the stage one after the other, one that is new too;
    /// those that are gone are taken off it.
    pub(super) fn cast(&mut self, ids: &[String]) {
        self.stage.retain(|a| ids.contains(&a.id));
        for id in ids {
            if !self.stage.iter().any(|a| a.id == *id) {
                self.stage.push(Actor { id: id.clone(), rise: Sp::new(0., 0.5, 0.08), grow: Sp::new(0., 0.24, 0.) });
            }
        }
        self.stage.sort_by_key(|a| ids.iter().position(|i| *i == a.id));
    }

    fn play(&mut self, dt: f32) {
        let on = self.bodies[Pill::Left as usize].shown[Face::Open as usize];
        for (i, a) in self.stage.iter_mut().enumerate() {
            a.rise.to = if on > 0.12 + 0.13 * i.min(5) as f32 { 1. } else { 0. };
            a.rise.step(dt);
            a.grow.step(dt);
            if on == 0. {
                a.rise.snap(0.);
                a.grow.snap(0.);
            }
        }
        for s in &mut self.strips {
            s.step(dt);
        }
    }

    fn played(&self) -> bool {
        let still = |s: &Sp, by: f32| (s.x - s.to).abs() < by && s.v.abs() < by * 20.;
        self.stage.iter().all(|a| still(&a.rise, 2e-3) && still(&a.grow, 4e-3)) && self.strips.iter().all(|s| still(s, 0.05))
    }

    /// One step of time.
    fn step(&mut self, dt: f32) {
        self.play(dt);
        let k = 1. - (-dt / 0.011).exp();
        self.smooth.0 += (self.mouse.0 - self.smooth.0) * k;
        self.smooth.1 += (self.mouse.1 - self.smooth.1) * k;
        let (view, smooth) = (self.view, self.smooth);
        // (From the first step it is near enough those up there make room for it.)
        let over_top = self.over_top();
        self.seats(over_top);
        if let Some(s) = self.swap.as_mut() {
            s.left -= dt;
            let half = s.left <= s.whole / 2.;
            let next = if half { s.next.take() } else { None };
            let over = s.left <= 0.;
            if let Some(next) = next {
                self.launch = next;
                self.resting = None;
            }
            if over {
                self.swap = None;
            }
        }
        self.words.step(dt);
        for b in &mut self.bodies {
            let (hx, hy, _) = b.home;
            if b.mode == Mode::Up {
                b.x.step(dt);
                b.top.step(dt);
                // (Just hung or closed under the mouse it stays a line until the mouse comes back to it.)
                b.dwell = if b.over && !b.leaving { (b.dwell + dt).min(1.) } else { 0. };
                if b.top.to == 0. && (b.top.x < 0. && b.top.v < 0. || b.top.x.abs() < 0.05 && b.top.v.abs() < 2.) {
                    // It meets the edge and goes flat: as wide as it was fast.
                    let v = clamp(-b.top.v, 0., 900.);
                    b.w.v += v * 0.5;
                    b.h.v -= v * 0.14;
                    b.top.snap(0.);
                }
            } else if let (Mode::Drag, Some(from)) = (b.mode, b.pulled) {
                // Pulled down from the edge: it gives, less than it is pulled; far enough, and it snaps off.
                let d = (smooth.1 - from.1).max(0.);
                let top = d * 0.8;
                b.top.v = (top - b.top.x) / dt;
                b.top.x += (top - b.top.x) * (1. - (-dt / 0.02).exp());
                let x = b.seat + (smooth.0 - from.0) * clamp(d / SNAP, 0., 1.) * 0.8;
                let x = clamp(x, b.w.x / 2. + EDGE, view.0 - b.w.x / 2. - EDGE);
                b.x.x += (x - b.x.x) * (1. - (-dt / 0.03).exp());
                b.x.to = b.x.x;
                b.tie_x += (b.seat - b.tie_x) * (1. - (-dt / 0.05).exp());
                if d > SNAP {
                    b.loose();
                    (b.hung, b.free, b.face) = (false, true, Face::Pill);
                    b.y.x = b.top.x + b.h.x / 2.;
                    b.grab = (clamp(from.0 - b.seat, 18. - b.home.2 / 2., b.home.2 / 2. - 18.), 0.);
                    b.lag = (Sp::home(b.x.x - (smooth.0 - b.grab.0), 0.3, 0.), Sp::home(b.y.x - smooth.1, 0.3, 0.));
                    b.w.go(b.home.2, 0.34, 0.);
                    b.h.go(BAR_PILL_H, 0.34, 0.);
                }
            } else if b.mode == Mode::Drag {
                let (mut x, mut y) = (smooth.0 - b.grab.0, smooth.1 - b.grab.1);
                if !b.free {
                    let (dx, dy) = (x - hx, y - hy);
                    let l = dx.hypot(dy).max(1e-3);
                    let m = HELD_MOST * (1. - (-l / HELD_MOST * 0.72).exp());
                    // Held back at first; then it comes off and catches the mouse up.
                    if l > LET_GO {
                        b.free = true;
                        b.lag = (Sp::home(dx / l * m - dx, 0.3, 0.), Sp::home(dy / l * m - dy, 0.3, 0.));
                    } else {
                        (x, y) = (hx + dx / l * m, hy + dy / l * m);
                    }
                }
                if b.free {
                    b.lag.0.step(dt);
                    b.lag.1.step(dt);
                    x += b.lag.0.x;
                    y += b.lag.1.x;
                }
                (b.x.x, b.x.to, b.y.x, b.y.to) = (x, x, y, y);
            } else {
                if b.wait > 0. {
                    b.wait -= dt;
                    if b.wait <= 0. {
                        b.wait = 0.;
                        match b.mode {
                            Mode::Home => b.homing(),
                            Mode::Form => b.leave(view),
                            _ => {}
                        }
                    }
                }
                b.x.step(dt);
                b.y.step(dt);
            }
            if b.rising && b.mode == Mode::Form {
                let (tx, ty) = (b.x.to, b.y.to);
                if (b.x.x - tx).hypot(b.y.x - ty) < 0.52 * (hx - tx).hypot(hy - ty) {
                    b.rising = false;
                    b.w.go(b.form.0, 0.56, 0.);
                    b.h.go(b.form.1, 0.56, 0.);
                }
            }
            b.w.step(dt);
            b.h.step(dt);
            if b.hung {
                (b.w.x, b.h.x) = (b.w.x.max(24.), b.h.x.max(22.));
                // (Still drawn out from how fast it came, it is so from its top down.)
                b.y.snap(b.top.x + b.h.x / 2.);
                // (Sent up at the window's side it grows inwards.)
                let half = b.w.x / 2.;
                b.x.x = clamp(b.x.x, half + EDGE, view.0 - half - EDGE);
            } else if b.mode != Mode::Dock {
                b.keep_in(view);
                b.top.snap(b.y.x - b.h.x / 2.);
                if b.mode == Mode::Drag {
                    if over_top == Some(b.pill) {
                        if !b.tied {
                            (b.tied, b.met, b.tie_x) = (true, false, b.x.x);
                            b.strand.x = b.strand.x.max(0.);
                            b.girth.snap(11.);
                        }
                    } else {
                        b.loose();
                    }
                } else {
                    // (Sent somewhere else while the edge had hold of it.)
                    b.loose();
                }
            }
            b.tie(dt);
            if !b.hung {
                b.face = Face::Pill;
            }
            b.turn(dt);
            let r = 1. - (-dt / 0.018).exp();
            b.speed.0 += ((b.x.x - b.was.0) / dt - b.speed.0) * r;
            b.speed.1 += ((b.y.x - b.was.1) / dt - b.speed.1) * r;
            b.was = (b.x.x, b.y.x);
            // (What makes a card longer comes after it is open; on its way back it closes from its whole height.)
            let whole = if matches!(b.mode, Mode::Home | Mode::Drag) { b.form.1 } else { b.form.1.min(b.base[b.card as usize]) };
            b.whole = if b.pill == Pill::Music && b.mode != Mode::Dock { whole + (b.whole - whole) * (-dt / 0.06).exp() } else { whole };
            b.q = if b.hung { 0. } else { clamp((b.h.x - BAR_PILL_H) / (b.whole - BAR_PILL_H).max(1.), 0., 1.2) };
            b.follow_goal(dt);
            b.off = sm(1., 30., (b.x.x - hx).hypot(b.y.x - hy));
            // (Carried, it will open as its form: laid out so from when nothing of the card shows any more.)
            if b.mode == Mode::Drag && b.card && b.q < 0.03 {
                b.becomes(false);
            }
            b.hot.to = if b.mode == Mode::Drag && b.free && smooth.1 > hy - ZONE { 1. } else { 0. };
            b.hot.step(dt);
            if b.mode == Mode::Home && b.wait <= 0. && b.still() && b.strand.x == 0. && b.shown[0] == 1. {
                b.dock();
            }
            if b.leaving && b.top.x < -b.h.x - LIP {
                b.dock();
            }
        }
        // Over and gone home: a moment for its last word, then the windows again.
        if let Some(t) = self.resting.as_mut() {
            let b = &self.bodies[Pill::Left as usize];
            if (b.mode == Mode::Dock || b.mode == Mode::Up && !b.wide) && self.swap.is_none() {
                *t -= dt;
                if *t <= 0. {
                    self.resting = None;
                    self.change(0.32, None);
                }
            }
        }
    }

    /// The button went down on a pill.
    fn hold(&mut self, p: Pill, at: (f32, f32), seen: bool) {
        // (One still held from a press whose end was never told is let go first: no two are carried at once.)
        self.let_go();
        (self.mouse, self.smooth) = (at, at);
        self.press = Some(Press { pill: p, at, drag: false, seen });
        if self.shows(p) {
            self.front(p);
        }
    }

    /// The mouse went to `at` with a pill held: true as it starts to carry it.
    fn carry(&mut self, at: (f32, f32)) -> bool {
        self.mouse = at;
        let Some(press) = self.press.as_mut() else { return false };
        if press.drag || (at.0 - press.at.0).hypot(at.1 - press.at.1) <= DRAG_FROM {
            return false;
        }
        press.drag = true;
        let (p, from) = (press.pill, press.at);
        if p == Pill::Left {
            self.finish_change();
        }
        self.front(p);
        let b = self.body(p);
        // (Taken from the top edge: it is pulled at first.)
        if b.mode == Mode::Up {
            (b.mode, b.pulled, b.free, b.wide, b.dwell) = (Mode::Drag, Some(from), false, false, 0.);
            return true;
        }
        // The place it is held by stays under the mouse as a form closes to a pill.
        let (hw, docked) = (b.home.2, b.mode == Mode::Dock);
        let k = clamp(hw / b.w.x.max(1.), 0., 1.);
        b.grab = (clamp((from.0 - b.x.x) * k, 18. - hw / 2., hw / 2. - 18.), clamp((from.1 - b.y.x) * BAR_PILL_H / b.h.x.max(1.), -9., 9.));
        (b.free, b.mode, b.rising, b.wait) = (!docked, Mode::Drag, false, 0.);
        b.w.go(hw, 0.3, 0.);
        b.h.go(BAR_PILL_H, 0.3, 0.);
        if b.free {
            let lag = |x: f32| Sp::home(x, 0.28, 0.);
            b.lag = (lag(b.x.x - (at.0 - b.grab.0)), lag(b.y.x - (at.1 - b.grab.1)));
        }
        true
    }

    /// Let go: a click opens a pill where it stands; carried, it opens there or goes back to the bar.
    fn let_go(&mut self) {
        let Some(press) = self.press.take() else { return };
        let (view, mouse, smooth) = (self.view, self.mouse, self.smooth);
        let p = press.pill;
        let fits = self.fits_up(p);
        let b = self.body(p);
        if !press.drag {
            match b.mode {
                Mode::Up if b.wide => self.home(p),
                Mode::Dock | Mode::Home | Mode::Up => self.open(p),
                Mode::Form if b.anchored && mouse.1 > b.home.1 - BAR_PILL_H / 2. => self.home(p),
                _ => {}
            }
        } else if b.mode == Mode::Drag {
            // (Not pulled far enough from the top edge: it goes back.)
            if b.pulled.is_some() {
                b.stick();
                return;
            }
            // Where the throw would carry it decides, not only where it is let go.
            let to = (b.x.x + b.speed.0 * 0.09, b.y.x + b.speed.1 * 0.09);
            b.x.v = clamp(b.speed.0, -2600., 2600.);
            b.y.v = clamp(b.speed.1, -2600., 2600.);
            let zone = b.home.1 - ZONE;
            if !b.free || smooth.1 > zone || to.1 > zone {
                self.home(p);
            } else if fits && (b.tied || to.1 < BAR_PILL_H) {
                // (Thrown there from further off it is caught on its way.)
                if !b.tied {
                    (b.met, b.tie_x) = (false, b.x.x);
                    b.girth.snap(11.);
                }
                b.stick();
                self.seats(None);
            } else {
                b.loose();
                b.bloom(to, true, view);
            }
        }
    }

    /// The mouse is no longer this window's (another one came in front): a pill carried is put down where it is; a press
    /// that carried nothing comes to nothing.
    fn lost(&mut self) {
        if self.press.as_ref().is_some_and(|p| p.drag) {
            self.let_go();
        }
        self.press = None;
    }

    fn open(&mut self, p: Pill) {
        if p == Pill::Left {
            self.finish_change();
        }
        let view = self.view;
        self.front(p);
        self.body(p).open(view);
        self.alone(p);
    }

    /// One open on the top edge closes the others there.
    fn alone(&mut self, p: Pill) {
        if self.bodies[p as usize].hung {
            for q in Pill::ALL.into_iter().filter(|q| *q != p) {
                self.body(q).wide = false;
            }
        }
    }

    fn home(&mut self, p: Pill) {
        self.body(p).go_home();
        // (A launch that is over leaves with its form.)
        if p == Pill::Left && self.launch.as_ref().is_some_and(|l| l.borrow().over()) {
            self.resting = Some(0.9);
        }
    }

    /// Before each step: a pill is carried only while a press holds it, and a press lasts only as long as the button it
    /// came from. True when that ended one.
    fn check_held(&mut self, down: impl Fn() -> bool) -> bool {
        let over = self.press.as_ref().is_some_and(|p| p.seen) && !down();
        if over {
            self.let_go();
        }
        let held = self.press.as_ref().filter(|p| p.drag).map(|p| p.pill);
        for p in Pill::ALL {
            if self.bodies[p as usize].mode == Mode::Drag && held != Some(p) {
                self.home(p);
            }
        }
        over
    }

    fn settled(&self) -> bool {
        self.press.is_none() && self.words.settled() && self.swap.is_none() && self.resting.is_none() && self.played() && self.bodies.iter().all(Body::settled)
    }
}

/// How wide things this wide are side by side on the top edge.
fn row(widths: &[f32]) -> f32 {
    widths.iter().sum::<f32>() + UP_GAP * widths.len().saturating_sub(1) as f32
}

impl Root {
    /// What floats over the app changed: its part alone is drawn again.
    pub(super) fn over_changed(&self, cx: &mut App) {
        if let Some(over) = self.parts.as_ref().map(|p| p.over.entity_id()) {
            App::notify(cx, over);
        }
    }

    /// The bar and this layer both go by where the pills are now, from the same frame on. (Not while either is drawn:
    /// shell.rs `over_part` asks for it at the next frame then.)
    pub(super) fn bar_changed(&mut self, cx: &mut App) {
        self.fly.told = self.fly.away();
        if let Some(status) = self.parts.as_ref().map(|p| p.status.entity_id()) {
            App::notify(cx, status);
        }
    }

    /// The button went down on a pill, in the bar or out of it.
    pub(super) fn pill_down(&mut self, p: Pill, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        // (What lies under the pill takes no press, and the window isn't drawn anew for one.)
        window.prevent_default();
        self.fly.hold(p, (f32::from(at.x), f32::from(at.y)), button_down());
        self.over_changed(cx);
    }

    fn pill_move(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if self.fly.carry((f32::from(at.x), f32::from(at.y))) {
            self.bar_changed(cx);
        }
        self.over_changed(cx);
        self.fly.press.as_ref().is_some_and(|p| p.drag)
    }

    fn pill_up(&mut self, cx: &mut Context<Self>) {
        self.fly.let_go();
        self.bar_changed(cx);
        self.over_changed(cx);
    }

    /// Another window came in front, or this one was put away.
    pub(super) fn pill_lost(&mut self, cx: &mut Context<Self>) {
        if self.fly.press.is_some() {
            self.fly.lost();
            self.bar_changed(cx);
            self.over_changed(cx);
        }
    }

    pub(super) fn pill_open(&mut self, p: Pill, cx: &mut Context<Self>) {
        self.fly.open(p);
        self.bar_changed(cx);
        self.over_changed(cx);
    }

    /// The pill goes back to the bar.
    pub(super) fn pill_home(&mut self, p: Pill, cx: &mut Context<Self>) {
        self.fly.home(p);
        self.over_changed(cx);
    }

    /// The mark a pill left in the bar was pressed: it comes back, from wherever it is.
    fn pill_down_home(&mut self, p: Pill, cx: &mut Context<Self>) {
        if self.fly.body(p).hung { self.fly.body(p).unhang() }
        self.pill_home(p, cx);
    }

    /// Something in a pill's form led elsewhere in the app: a form opened on the bar goes back; one the person put
    /// somewhere stays there.
    pub(super) fn pill_led_away(&mut self, p: Pill, cx: &mut Context<Self>) {
        let b = self.fly.body(p);
        if b.anchored || b.hung {
            self.pill_home(p, cx);
        }
    }

    /// Esc: a pill being carried goes back, or else every open form. False when there was neither.
    pub(super) fn pills_all_home(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(p) = self.fly.press.take_if(|p| p.drag) {
            self.pill_home(p.pill, cx);
            return true;
        }
        let open: Vec<Pill> = Pill::ALL.into_iter().filter(|p| self.fly.shows(*p)).collect();
        for p in &open {
            self.pill_home(*p, cx);
        }
        !open.is_empty()
    }

    /// Play was pressed: the launch that starts next is the person's, and its form flies up.
    pub(super) fn launch_asked(&mut self, cmd: &Cmd) {
        self.fly.asked = Some((Instant::now(), cmd.clone()));
    }

    /// It didn't start (a question first, or an error).
    pub(super) fn launch_not_begun(&mut self) {
        self.fly.asked = None;
    }

    /// Whether the launch shown says itself how its accounts got on: how many failed there.
    pub(super) fn launch_told(&self) -> Option<usize> {
        self.fly.launch.as_ref().map(|l| l.borrow().failed())
    }

    /// The core's record of the launch (state › launchSteps): a new one the person asked for sends the pill up; the one
    /// shown is brought up to date.
    fn follow_launch(&mut self, cx: &mut Context<Self>) {
        let st = self.state_in(cx);
        let Some(steps) = st.launch_steps.as_ref() else {
            self.fly.seen.get_or_insert(0);
            return;
        };
        let new = self.fly.seen.replace(steps.n).is_some_and(|n| n != steps.n);
        if new
            && let Some((at, cmd)) = self.fly.asked.take()
            && at.elapsed() < Duration::from_secs(300)
        {
            let shown = self.fly.launch.clone().filter(|l| l.borrow().has_all(steps));
            let retry = shown.is_some();
            let launch = match shown {
                Some(l) => {
                    l.borrow_mut().again(steps);
                    l
                }
                None => {
                    self.fly.cmd = Some(cmd);
                    std::rc::Rc::new(std::cell::RefCell::new(Launch::new(steps, self.fly.launch.as_ref())))
                }
            };
            let view = self.fly.view;
            let f = &mut self.fly;
            f.resting = None;
            if !retry {
                let form = launch.borrow().size(view);
                let open = f.shows(Pill::Left);
                match f.body(Pill::Left).mode {
                    // (Its form is open: one content gives way to the other in it.)
                    Mode::Form => f.change(0.2, Some(launch)),
                    Mode::Up if open => f.change(0.2, Some(launch)),
                    Mode::Drag => {
                        f.swap = None;
                        f.launch = Some(launch);
                    }
                    _ => {
                        f.change(0.2, Some(launch));
                        f.front(Pill::Left);
                        f.body(Pill::Left).sizes = [form; 2];
                        f.body(Pill::Left).fly(view);
                        f.alone(Pill::Left);
                    }
                }
            } else if matches!(f.body(Pill::Left).mode, Mode::Dock | Mode::Up) {
                f.front(Pill::Left);
                f.body(Pill::Left).fly(view);
                f.alone(Pill::Left);
            }
        }
        let shown = [self.fly.launch.clone(), self.fly.swap.as_ref().and_then(|s| s.next.clone().flatten())];
        for l in shown.into_iter().flatten() {
            l.borrow_mut().follow(steps);
        }
    }

    /// The launch shown is over and every account is in: its form has stood a moment, and goes.
    fn launch_ended(&mut self, cx: &mut Context<Self>) {
        let f = &mut self.fly;
        if f.press.is_some() || f.swap.is_some() || f.resting.is_some() {
            return;
        }
        let Some(l) = f.launch.clone() else { return };
        if !l.borrow().may_go() {
            return;
        }
        let b = f.body(Pill::Left);
        if b.mode == Mode::Form && (b.pinned || b.anchored) {
            f.change(0.3, None);
        } else {
            b.go_home();
            f.resting = Some(0.9);
        }
        self.over_changed(cx);
    }

    /// Cancel: what is still on its way is closed, and nothing more is opened.
    pub(super) fn launch_cancel(&mut self, cx: &mut Context<Self>) {
        let Some(l) = self.fly.launch.clone() else { return };
        let (left, one) = (l.borrow().unfinished(), l.borrow().items.len() == 1);
        self.send(Cmd::CancelLaunch);
        if !left.is_empty() {
            self.send(Cmd::CloseAccounts { force: false, ids: left });
        }
        if one {
            let f = &mut self.fly;
            let b = f.body(Pill::Left);
            if b.mode == Mode::Up || b.mode == Mode::Form && !b.pinned && !b.anchored {
                b.go_home();
                f.change(0.2, None);
            } else {
                f.change(0.3, None);
            }
        }
        self.over_changed(cx);
    }

    /// An account signed in again: in the launch shown it can be tried again.
    pub(crate) fn launch_signed(&mut self, id: &str) {
        if let Some(l) = &self.fly.launch {
            for it in l.borrow_mut().items.iter_mut().filter(|i| i.id == id) {
                it.signed = true;
            }
        }
    }

    /// Try again: these accounts, into the game they were opened for.
    pub(super) fn launch_retry(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let Some(place) = self.fly.launch.as_ref().and_then(|l| l.borrow().items.iter().find(|i| ids.contains(&i.id)).map(|i| i.place)) else { return };
        let mut cmd = match self.fly.cmd.clone() {
            // (As it was asked: the same private server's link, the same player's server.)
            Some(c @ (Cmd::Launch { .. } | Cmd::JoinServer { .. })) => c,
            _ => Cmd::Launch { ids: Vec::new(), app_only: place.is_none(), force: false, place_input: place.map(|p| p.to_string()).unwrap_or_default(), job_id: String::new() },
        };
        if let Cmd::Launch { ids: i, .. } | Cmd::JoinServer { ids: i, .. } = &mut cmd {
            *i = ids;
        }
        self.launch(cmd, false, cx);
    }

    /// The pills out of the bar, over everything.
    pub(super) fn fly_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let v = window.viewport_size();
        let view = (f32::from(v.width), f32::from(v.height));
        if self.frame.locked || self.frame.lost {
            // (Nothing of the app shows: they are back in their places when it does.)
            let seen = self.fly.seen;
            self.fly = Fly { seen, ..Default::default() };
            return None;
        }
        self.follow_launch(cx);
        self.launch_ended(cx);
        if self.fly.launch.is_none() && self.fly.swap.is_none() {
            self.fly.pics.clear();
        }

        // ── Where the pills' places are, and their forms' sizes ──
        let song = self.music(cx);
        let mut refit = self.fly.view != view;
        self.fly.view = view;
        let launch = self.fly.launch.clone();
        let room = (view.1 - TOP_ROOM - FOOT - 32. - capsule::MUSIC.1).max(0.);
        let more = self.follow_song_words(song.as_ref(), room, window.scale_factor());
        let base = [capsule::MUSIC.1, capsule::MUSIC_CARD.1];
        let sizes = [
            match &launch {
                Some(l) => [l.borrow().size(view); 2],
                None => [self.left_form_size(view, cx), self.left_card_size(cx)],
            },
            [(capsule::MUSIC.0, base[0] + more[0]), (capsule::MUSIC_CARD.0, base[1] + more[1])],
            [capsule::RIGHT, capsule::RIGHT_CARD],
        ];
        for p in Pill::ALL {
            let b = self.fly.body(p);
            let rising = b.rising || b.wait > 0.;
            if !(p == Pill::Left && rising) {
                let sizes = sizes[p as usize].map(|(w, h)| (w.min(view.0 - LEFT - RIGHT), h));
                if p == Pill::Music {
                    b.base = base;
                    b.grown(sizes);
                } else {
                    b.base = sizes.map(|s| s.1);
                }
                b.sizes = sizes;
                let form = b.sizes[b.card as usize];
                if p != Pill::Music || b.form.0 != form.0 {
                    refit |= std::mem::replace(&mut b.form, form) != form;
                }
            }
            let Some(at) = capsule::pill_at(p) else { continue };
            let home = (f32::from(at.center().x), f32::from(at.center().y), f32::from(at.size.width));
            if b.home != home {
                b.home = home;
                match b.mode {
                    Mode::Dock => b.dock(),
                    Mode::Home if b.wait <= 0. => {
                        (b.x.to, b.y.to, b.w.to) = home;
                    }
                    Mode::Form if b.anchored => refit = true,
                    _ => {}
                }
            }
        }
        // ── The top edge's ──
        if song.is_some() {
            self.fly.song = song.clone();
        }
        let faces = self.top_sizes(view, window, cx);
        for p in Pill::ALL {
            self.fly.body(p).faces = faces[p as usize];
        }
        let was = self.fly.room;
        if let Some(r) = capsule::noted(TOP_ROOM_KEY) {
            self.fly.room = (f32::from(r.left()) + 8., f32::from(r.right()) - 8.);
        }
        if self.fly.kept.is_none() && self.fly.room.1 > self.fly.room.0 && self.fly.bodies.iter().all(|b| b.pill == Pill::Music || b.home.2 > 0.) {
            let kept = crate::prefs::get(KEPT_UP).and_then(|v| serde_json::from_value::<Vec<String>>(v).ok()).unwrap_or_default();
            let mut kept: Vec<Pill> = Pill::ALL.into_iter().filter(|p| kept.iter().any(|k| k == p.key())).collect();
            kept.sort_by_key(|p| *p as usize);
            // (No song plays: its pill comes up with the next one, below.)
            for p in &kept {
                let b = self.fly.body(*p);
                b.hung = b.home.2 > 0. && b.mode == Mode::Dock && (*p != Pill::Music || song.is_some());
                if b.hung {
                    b.mode = Mode::Up;
                }
            }
            self.fly.seats(None);
            for p in &kept {
                let b = self.fly.body(*p);
                if b.hung {
                    b.hang();
                }
            }
            self.fly.kept = Some(kept);
        }
        if self.fly.kept.is_some() {
            let over_top = self.fly.over_top();
            self.fly.seats(over_top);
        }
        if was != self.fly.room {
            window.request_animation_frame();
        }
        // (The song's pill gone with its song: its form goes with it. From the top edge it is drawn up into it, and comes
        // back down out of it with the next one.)
        if song.is_some() && self.fly.body(Pill::Music).mode == Mode::Dock && self.fly.body(Pill::Music).home.2 > 60. && self.fly.kept.as_ref().is_some_and(|k| k.contains(&Pill::Music)) && self.fly.fits_up(Pill::Music) {
            self.fly.body(Pill::Music).hung = true;
            self.fly.body(Pill::Music).mode = Mode::Up;
            self.fly.seats(None);
            let b = self.fly.body(Pill::Music);
            b.hang();
            b.top.snap(-b.h.x - LIP);
            b.top.go(0., 0.5, 0.);
        }
        if song.is_some() && self.fly.body(Pill::Music).leaving {
            let b = self.fly.body(Pill::Music);
            b.leaving = false;
            b.top.go(0., 0.4, 0.);
        }
        let b = self.fly.body(Pill::Music);
        if song.is_none() && b.mode == Mode::Up {
            if !std::mem::replace(&mut b.leaving, true) {
                (b.wide, b.dwell) = (false, 0.);
                b.top.go(-160., 0.7, 0.);
            }
        } else if song.is_none() && b.mode != Mode::Dock {
            b.dock();
            if self.fly.press.as_ref().is_some_and(|p| p.pill == Pill::Music) {
                self.fly.press = None;
            }
        }
        if refit {
            for b in &mut self.fly.bodies {
                b.refit(view);
            }
        }
        #[cfg(feature = "shot")]
        if !std::mem::replace(&mut self.fly.shot_opened, true)
            && let Some(p) = match std::env::var("BLOXKEEP_SHOT_PILL").ok().as_deref() {
                Some("left") => Some(Pill::Left),
                Some("music") => Some(Pill::Music),
                Some("right") => Some(Pill::Right),
                _ => None,
            }
        {
            if self.fly.body(p).home.2 > 0. {
                self.fly.front(p);
                self.fly.body(p).open(view);
            } else {
                self.fly.shot_opened = false;
                window.request_animation_frame();
            }
        }

        // BLOXKEEP_SHOT_LAUNCH=<accounts>:<game's number, 0 for the home screen>:<ms>: that launch asked for then.
        #[cfg(feature = "shot")]
        if !std::mem::replace(&mut self.fly.shot_launched, true)
            && let Ok(s) = std::env::var("BLOXKEEP_SHOT_LAUNCH")
        {
            let n: Vec<u64> = s.split(':').filter_map(|v| v.parse().ok()).collect();
            if let [many, place, after] = n[..] {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(after)).await;
                    let _ = this.update(cx, |r, cx| {
                        let ids = r.accounts_in(cx).iter().filter(|a| a.state.as_str() == "idle" && !a.banned).take(many as usize).map(|a| a.id.clone()).collect();
                        r.launch(Cmd::Launch { ids, app_only: place == 0, force: true, place_input: if place == 0 { String::new() } else { place.to_string() }, job_id: String::new() }, false, cx);
                    });
                })
                .detach();
            }
        }

        // ── Time ──
        self.fly.check_held(button_down);
        let now = Instant::now();
        let dt = self.fly.last.map_or(0., |t| now.duration_since(t).as_secs_f32()).min(0.05);
        if dt > 0. {
            let n = (dt * 480.).ceil().max(1.);
            for _ in 0..n as usize {
                self.fly.step(dt / n);
            }
        }
        self.keep_up(song.is_some());
        if self.fly.settled() {
            self.fly.last = None;
        } else {
            self.fly.last = Some(now);
            window.request_animation_frame();
        }

        // ── Drawing ──
        let mut layer = div().absolute().inset_0().child(self.fly_mouse(cx));
        let mut order: Vec<Pill> = Pill::ALL.into_iter().filter(|p| self.fly.out(*p)).collect();
        order.sort_by_key(|p| self.fly.bodies[*p as usize].z);
        for p in &order {
            layer = layer.child(self.fly_slot(*p, cx));
        }
        for p in order {
            layer = layer.children(self.fly_body(p, window, cx));
        }
        Some(layer.into_any_element())
    }

    /// Which pills are in the title bar is kept between runs (none while one is being carried: where it ends says).
    fn keep_up(&mut self, song: bool) {
        let Some(kept) = self.fly.kept.clone() else { return };
        if self.fly.press.is_some() {
            return;
        }
        let up: Vec<Pill> = Pill::ALL.into_iter().filter(|p| self.fly.bodies[*p as usize].hung || (*p == Pill::Music && !song && kept.contains(p))).collect();
        if up != kept {
            crate::prefs::set(KEPT_UP, serde_json::json!(up.iter().map(|p| p.key()).collect::<Vec<_>>()));
            self.fly.kept = Some(up);
        }
    }

    /// The mouse while a pill is held, wherever it goes, and a press outside a form opened on the bar, which closes it.
    fn fly_mouse(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let (moved, up, down, over, gone) = (this.clone(), this.clone(), this.clone(), this.clone(), this);
                let point = |r: &Entity<Root>, at: Option<(f32, f32)>, cx: &mut App| {
                    let f = &r.read(cx).fly;
                    if f.press.is_none() && f.up().is_empty() {
                        return;
                    }
                    r.update(cx, |r, cx| {
                        // (Under a dialog nothing there answers the mouse.)
                        if r.fly.point(at.filter(|_| !r.busy_told)) {
                            r.over_changed(cx);
                        }
                    });
                };
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        point(&over, Some((f32::from(e.position.x), f32::from(e.position.y))), cx);
                    }
                });
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        point(&gone, None, cx);
                    }
                });
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture || moved.read(cx).fly.press.is_none() {
                        return;
                    }
                    let carried = moved.update(cx, |r, cx| {
                        // (Let go where no word of it came: the move without the button ends it.)
                        if e.pressed_button != Some(MouseButton::Left) {
                            r.pill_up(cx);
                            return false;
                        }
                        r.pill_move(e.position, cx)
                    });
                    if carried {
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left && up.read(cx).fly.press.is_some() {
                        up.update(cx, |r, cx| r.pill_up(cx));
                    }
                });
                window.on_mouse_event(move |e: &MouseDownEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    // (Another button while a pill is carried opens nothing under it.)
                    if e.button != MouseButton::Left && down.read(cx).fly.press.as_ref().is_some_and(|p| p.drag) {
                        cx.stop_propagation();
                        return;
                    }
                    let at = (f32::from(e.position.x), f32::from(e.position.y));
                    let outside = |b: &Body| (b.anchored && b.mode == Mode::Form || b.mode == Mode::Up && b.wide) && ((at.0 - b.x.x).abs() > b.w.x / 2. || (at.1 - b.y.x).abs() > b.h.x / 2.);
                    let gone: Vec<Pill> = down.read(cx).fly.bodies.iter().filter(|b| outside(b)).map(|b| b.pill).collect();
                    if !gone.is_empty() {
                        down.update(cx, |r, cx| gone.into_iter().for_each(|p| r.pill_home(p, cx)));
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    /// What a pill leaves in the bar: its room closes to a small mark, which a press brings it back with, and opens up
    /// again as the pill comes near enough to go there.
    fn fly_slot(&self, p: Pill, cx: &mut Context<Self>) -> Stateful<Div> {
        let b = &self.fly.bodies[p as usize];
        let (x, y, w) = b.home;
        let hot = clamp(b.hot.x, 0., 1.);
        let shut = sm(0., 1., b.off) * (1. - hot);
        let (mw, mh) = (mix(w, MARK.0, shut), mix(BAR_PILL_H, MARK.1, shut));
        let light = crate::theme::light();
        let line = |a: f32| if light { ca(TEXT, a) } else { hsla(0., 0., 1., a) };
        let near = sm(0.55, 1., hot);
        let press = MARK_PRESS.min(w.max(MARK.0));
        let group = SharedString::from(format!("{}-mark", p.key()));
        div()
            .id((p.key(), 1usize))
            .group(group.clone())
            .absolute()
            .left(px((x - press / 2.).round()))
            .top(px(y - BAR_PILL_H / 2.))
            .w(px(press))
            .h(px(BAR_PILL_H))
            .when(shut > 0.9, |d| d.cursor_pointer().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_click(cx.listener(move |r, _, _, cx| r.pill_down_home(p, cx))))
            .child(
                div()
                    .absolute()
                    .left(px(press / 2. - mw / 2.))
                    .top(px(BAR_PILL_H / 2. - mh / 2.))
                    .w(px(mw))
                    .h(px(mh))
                    .rounded(px(mh / 2.))
                    .opacity(b.off)
                    .bg(line(mix(mix(0.05, 0.2, shut), 0.1, near)))
                    .group_hover(group, move |d| if shut > 0.9 { d.bg(line(0.42)) } else { d })
                    .when(near > 0.01, |d| d.border_1().border_color(line(0.4 * near))),
            )
    }

    /// Roblox's mark on its way from the pill to its form's head. Laid out once, at its largest, on the pixel the form's
    /// words stand on, and carried and scaled from there on the card, between pixels: laid out anew each frame, its
    /// size and its place were each rounded to a pixel on their own, and it shook in its tile.
    /// `small`/`inset`: the pill's and the form's words, on whole pixels; `small_at`/`inset_at`: as they are.
    /// `tile`: the head's tile in the form, its corner and size.
    fn pill_mark(&self, show: &Show, small_at: (f32, f32), inset_at: (f32, f32), tile: (f32, f32, f32)) -> AnyElement {
        const BIG: f32 = 20.;
        let Show { q, small, inset, .. } = *show;
        // (Its tile and it stand on whole pixels of the form's too, so that it comes to rest without being carried.)
        let (left, top, side) = (show.px(tile.0), show.px(tile.1), show.px(tile.2));
        let rim = show.px((side - BIG) / 2.);
        let middle = rim + BIG / 2.;
        let k = clamp(q * 1.08, 0., 1.);
        let (from, to) = ((1. - k).powi(4), k.powi(4));
        // (With the pill's words while it is a pill, with the form's as it is one; between them, by no pixel at all.)
        let path = |small: f32, at: f32, inset: f32, goal: f32, a: f32, b: f32| mix(at, goal, k) + (small - at) * from + (inset - goal) * to + mix(a, b, k);
        let cx = path(small.0, small_at.0, inset.0, inset_at.0, BAR_PAD + 6.5, left + middle);
        let cy = path(small.1, small_at.1, inset.1, inset_at.1, BAR_PILL_H / 2., top + middle);
        let (tx, ty) = (inset.0 + left, inset.1 + top);
        let scale = mix(13. / BIG, 1., k);
        div()
            .absolute()
            .left(px(tx))
            .top(px(ty))
            .size(px(side))
            .child(div().absolute().inset_0().rounded(px(14.)).bg(ca(WHITE, 0.09)).opacity(sm(0.45, 0.95, q)))
            .child(
                icon("roblox", BIG, ca(TEXT, mix(0.6, 0.86, k)))
                    .absolute()
                    .left(px(rim))
                    .top(px(rim))
                    .with_transformation(Transformation::scale(size(scale, scale)).with_translation(point(px(cx - tx - middle), px(cy - ty - middle)))),
            )
            .into_any_element()
    }

    fn fly_body(&mut self, p: Pill, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        // What is in it stands on whole screen pixels, all of it together: each part rounded to its own would shake.
        // (GPUI rounds the card's corner and then each distance from it, so both are given rounded; and a pixel once
        // taken is kept until the place is well past it, or what comes to rest near a half goes back and forth.)
        let scale = window.scale_factor();
        let (on, by) = self.fly.bodies[p as usize].on_pixels(scale);
        let b = &self.fly.bodies[p as usize];
        // (And its glass goes with them: gliding between pixels while they went by whole ones, they shook in it.)
        let (x, y, off) = (b.x.x + by.0, b.y.x + by.1, b.off);
        let (hx, hy, hw) = b.home;
        let q = clamp(b.q, 0., 1.);
        let (w, h) = b.size();
        let r = (h / 2.).min(mix(16., if b.card { 22. } else { 26. }, sm(0., 0.5, q)));
        let (form, card, mode, rising) = (b.form, b.card, b.mode, b.rising || b.wait > 0.);
        let words = b.words();
        // (The card's corner as GPUI will round it: a half goes towards zero.)
        // (The hundredth: its place is worked out from its middle, and comes back a hair off a half.)
        let corner = |v: f32| ((v * scale).abs() - 0.51).ceil().copysign(v);
        let (left, top) = (corner(x - w / 2.), corner(y - h / 2.));
        let [inset, small] = on.map(|at| ((at.0 - left) / scale, (at.1 - top) / scale));
        let (left, top) = (left / scale, top / scale);
        let glass = (x - w / 2. - left, y - h / 2. - top);
        let show = Show {
            q,
            gone: matches!(mode, Mode::Home | Mode::Drag),
            inset,
            small,
            glass,
            small_at: (x - hw / 2. - left, y - BAR_PILL_H / 2. - top),
            inset_at: (words.0 + by.0 - left, words.1 + by.1 - top),
            scale,
            flat: false,
        };
        let widens = b.w.to.max(1.);
        let (hung, held_up, flat, shown, face, opened, seat_at) = (b.hung, b.tied, b.flat(), b.shown, b.face, b.opened(), b.x.x);
        let r = mix(r, mix(20., 28., sm(0., 0.6, opened)).min(h / 2.), flat);
        let strand = b.drawn_out().map(|d| (d, b.tie_x));
        let swap = self.fly.swap_alpha(p);
        // (What it shows as a pill, or as its form; its faces on the top edge are drawn over it, below.)
        let alpha = swap * shown[0];
        let light = crate::theme::light();
        let launch = if p == Pill::Left { self.fly.launch.clone() } else { None };

        // ── What is in it ──
        let mut tint: Hsla = c(RAISED_2);
        let mut dark = !light;
        // (The picture both have, from its place in the pill to its place in the form.)
        let mut hero: Option<AnyElement> = None;
        let mut full = false;
        let content = if shown[0] <= 0.004 {
            None
        } else {
            Some(match (p, &launch) {
                (Pill::Left, Some(l)) => {
                    let (picture, body, covered) = self.launch_form(l, &show, (w, h, r), form, alpha, window, cx);
                    (hero, full) = (picture, covered);
                    if covered {
                        dark = true;
                        tint = hsla(0., 0., 0.05, 1.);
                    }
                    body
                }
                (Pill::Left, None) => {
                    hero = Some(self.pill_mark(&show, (x - hw / 2. - left, y - BAR_PILL_H / 2. - top), (words.0 - left, words.1 - top), if card { (18., 25., 44.) } else { (18., 31., 44.) }));
                    if card { self.left_card(&show, cx) } else { self.left_form(&show, form, window, cx) }
                }
                (Pill::Music, _) => {
                    let (body, picture, ground) = (if card { self.music_card(&show, form, cx) } else { self.music_form(&show, (w, h, r), form, cx) })?;
                    (hero, full, tint, dark) = (Some(picture), true, ground, true);
                    body
                }
                (Pill::Right, _) => self.right_form(&show, form, card, cx),
            })
        };
        // ── Its faces on the top edge ──
        // (They hang from the middle of its own top, wherever its sides are.)
        let mut faces: Vec<AnyElement> = Vec::new();
        let mut faced = false;
        if shown[0] < 0.996 {
            let (ground, night) = self.top_ground(p, cx);
            let over = clamp(1. - shown[0], 0., 1.);
            (tint, dark) = if over > 0.5 || hung { (ground, night) } else { (tint, dark) };
            faced = night;
            for (i, f) in Face::HUNG.into_iter().enumerate() {
                let much = shown[i + 1];
                if much <= 0.004 {
                    continue;
                }
                let size = self.fly.bodies[p as usize].faces[i];
                // (A larger one comes in once there is width for it, or its words would be cut by the sides.)
                let much = if f == face && i > 1 { much * sm(0.7, 0.96, w / widens) } else { much };
                let keep = |v: f32, was: f32| if (v * scale - was).abs() < 0.7 { was } else { (v * scale).round() };
                let at = {
                    let b = &mut self.fly.bodies[p as usize];
                    b.face_on[i] = keep(seat_at - size.0 / 2., b.face_on[i]);
                    b.face_on[i] / scale - left
                };
                let el = self.top_face(p, f, size, (at, w, h, r), glass.0, opened, much * swap, scale, window, cx);
                faces.push(div().absolute().left(px(at)).top_0().w(px(size.0)).h(px(size.1)).opacity(much * swap).child(el).when(f != face || much < 0.6, |d| {
                    // (Nothing on a face half there is pressed; it still is the pill that is.)
                    let press = cx.listener(move |r, e: &MouseDownEvent, window, cx| {
                        r.pill_down(p, e.position, window, cx);
                        cx.stop_propagation();
                    });
                    d.child(div().absolute().inset_0().occlude().cursor_pointer().on_mouse_down(MouseButton::Left, press))
                }).into_any_element());
            }
        }
        let words = (1. - if full { sm(0., 0.09, q) } else { sm(0.02, 0.3, q) }) * alpha;
        let pill_words = (words > 0.01).then(|| match &launch {
            Some(l) => self.launch_pill(l, hw, cx),
            None => self.status(self.frame.with_side, Some(p), window, cx).into_any_element(),
        });

        // ── Its shape ──
        // What stays behind in the bar as it is pulled out: it thins, and lets go.
        let far = if y > hy { 0. } else { (x - hx).hypot(y - hy) };
        let t = clamp(far / 86., 0., 1.);
        let neck = if q > 0.6 { 0. } else { 58. * (t * 5.).min(1.) * (1. - t) };
        let dw = (hw * 0.24).min(74.) * (1. - t).powf(1.5);
        let dh = (16. * (1. - t).powf(0.8)).min(dw);
        // (On a light page a dark form comes from a light pill, whose words are dark: it darkens as they go.)
        let bright = match (light, dark) {
            (true, true) if faced => 0.,
            (true, true) => 1. - sm(0., 0.12, q),
            (true, false) => 1.,
            _ => 0.,
        };
        let (solid, pale) = (tint.to_rgb(), c(RAISED_2).to_rgb());
        let solid = if dark && bright > 0. { Rgba { r: mix(solid.r, pale.r, bright), g: mix(solid.g, pale.g, bright), b: mix(solid.b, pale.b, bright), a: 1. } } else { solid };
        let out = off.max(q);
        // (Flat against the top edge its own upper corners are out of sight, and it flows out into the edge.)
        let up_by = 30. * flat;
        // (Those beside it up there make one strip with it, and one shadow.)
        let strip = if hung { Pill::ALL.into_iter().filter(|o| self.fly.hangs(*o)).map(|o| self.fly.bodies[o as usize].opened()).fold(0., f32::max) } else { 0. };
        let mut beside = [[0f32; 8]; 2];
        let mut joins = [0f32; 2];
        let mut foot_most = 0f32;
        if flat > 0.01 && mode == Mode::Up {
            for (i, o) in [(0, Pill::ALL[..p as usize].iter().rev().find(|o| self.fly.hangs(**o))), (1, Pill::ALL[p as usize + 1..].iter().find(|o| self.fly.hangs(**o)))] {
                let Some(o) = o else { continue };
                let b = &self.fly.bodies[*o as usize];
                if b.mode != Mode::Up || b.flat() < 0.01 {
                    continue;
                }
                let (x, w, h, foot, flat_o, open) = (b.x.x, b.w.x, b.h.x, b.top.x + b.h.x, b.flat(), b.opened());
                let (ground, night) = self.top_ground(*o, cx);
                let t = ground.to_rgb();
                beside[i] = [x, w / 2., foot, mix(20., 28., sm(0., 0.6, open)).min(h / 2.), t.r, t.g, t.b, if light && !night { 1. } else { 0. }];
                joins[i] = 11. * flat.min(flat_o);
                foot_most = foot_most.max(foot);
            }
        }
        let ((end, girth, round), tie_x) = strand.unwrap_or(((0., 0., 0.), 0.));
        let look = DropLook {
            at: [x, y - up_by / 2.],
            half_size: [w / 2., (h + up_by) / 2.],
            rest_at: [mix(hx, x, 0.25 * t), hy + BAR_PILL_H / 2. - dh],
            rest_half: [dw.max(0.01), dh.max(0.01)],
            tint: [solid.r, solid.g, solid.b, sm(0., 0.5, out)],
            radius: r,
            neck,
            unit: 1.,
            open: if hung { strip } else { q },
            off: if hung || held_up { mix(1., mix(0.45, 1., strip), flat) } else { out },
            light: bright,
            day: if light { 1. } else { 0. },
            // (A form that is all picture lets nothing through.)
            glass: if full && p == Pill::Left { 1. - sm(0.1, 0.5, q) } else { 1. },
            lip: LIP * flat,
            strand_x: tie_x,
            strand_end: [if self.fly.bodies[p as usize].met { x } else { tie_x }, end],
            strand_half: girth,
            strand_round: round,
            joins,
            beside,
            seen: 1.,
        };
        // BLOXKEEP_SHOT_SOLID: as before there was glass, to measure what it costs.
        #[cfg(feature = "shot")]
        let look = DropLook { glass: if std::env::var_os("BLOXKEEP_SHOT_SOLID").is_some() { 0. } else { look.glass }, ..look };
        let (rx, ry) = (w / 2. + 90., h / 2. + 90.);
        let foot = if neck > 0. { hy + BAR_PILL_H } else { 0. };
        let mut area = (
            (x - rx).min(if neck > 0. { hx - dw - 30. } else { x - rx }),
            y - ry,
            (x + rx).max(if neck > 0. { hx + dw + 30. } else { x + rx }),
            (y + ry).max(foot).max(if foot_most > 0. { foot_most + 90. } else { 0. }),
        );
        if girth > 0. {
            area = (area.0.min(tie_x - girth - 60.), area.1.min(0.), area.2.max(tie_x + girth + 60.), area.3.max(end + 30.));
        }
        let shape = canvas(
            |_, _, _| {},
            move |_, _, window, _| window.paint_drop(Bounds::new(point(px(area.0), px(area.1)), size(px(area.2 - area.0), px(area.3 - area.1))), look),
        )
        .absolute()
        .inset_0();

        let held = mode == Mode::Drag;
        let press = cx.listener(move |r, e: &MouseDownEvent, window, cx| {
            r.pill_down(p, e.position, window, cx);
            cx.stop_propagation();
        });
        let press2 = cx.listener(move |r, e: &MouseDownEvent, window, cx| {
            r.pill_down(p, e.position, window, cx);
            cx.stop_propagation();
        });
        let glass = if hung || shown[0] < 1. { 0. } else { 1. - sm(0.3, 1., out) };
        // (The bar's own shadow at its place there; the drop's takes over as it leaves.)
        let shade = if out < 1. && !hung {
            let song = if p == Pill::Music { self.music_shade(cx) } else { None };
            bar_shade(song, 1. - out)
        } else {
            Vec::new()
        };
        let hero = hero.filter(|_| self.fly.grows(p) || launch.is_some());
        let rim = sm(0.3, 0.8, q);
        let edge = if dark { hsla(0., 0., 1., 0.17) } else { c(LINE) };
        // (While it moves nothing in it takes a press but itself.)
        let busy = held || rising || mode == Mode::Home || (q < 0.8 && mode != Mode::Up);
        let corner_up = r * (1. - (flat * 2.).min(1.));
        let body = div()
            .id(("fly", p as usize))
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(w))
            .h(px(h))
            .rounded_b(px(r))
            .rounded_t(px(corner_up))
            .shadow(shade)
            .overflow_hidden()
            .occlude()
            .map(|d| if held { d.cursor_grabbing() } else if q > 0.5 { d.cursor_grab() } else { d.cursor_pointer() })
            .on_mouse_down(MouseButton::Left, press)
            .when(glass > 0.004, |d| {
                // (The bar's pills count as on the page: their glass is the frosted picture.)
                d.child(crate::scene::on_page(true)).child(div().absolute().inset_0().opacity(glass).children(bar_skin(r, None, self.frame.under))).child(crate::scene::on_page(false))
            })
            .when_some(pill_words, |d, words_el| {
                d.child(div().absolute().left(px(small.0)).top(px(small.1)).w(px(hw)).h(px(BAR_PILL_H)).opacity(words).font_features(tnum()).text_size(px(BAR_VALUE)).text_color(crate::kit::mix(c(TEXT_2), c(TEXT), 0.7 * out)).child(words_el))
            })
            .children(hero.map(|h| div().absolute().inset_0().when(!full || p == Pill::Music, |d| d.opacity(alpha)).child(h)))
            // (Its form is laid out, unseen, from the moment it is held or sent up: the first look at its words costs
            // several frames, which would be missed as it opens.)
            .when_some(content.filter(|_| q >= 0.1 || matches!(mode, Mode::Drag | Mode::Form)), |d, content| {
                d.child(
                    div()
                        .absolute()
                        .left(px(inset.0))
                        .top(px(inset.1))
                        .w(px(form.0))
                        .h(px(form.1))
                        .opacity(if q >= 0.1 { alpha } else { 0. })
                        .child(content),
                )
            })
            .children(faces)
            .when(rim > 0.01 && !hung, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .opacity(rim)
                        .child(div().absolute().inset_0().rounded(px(r)).border_1().border_color(edge))
                        .when(dark, |d| d.child(div().absolute().inset_0().rounded(px(r)).border_t_1().border_color(hsla(0., 0., 1., 0.23)))),
                )
            })
            .when(busy, |d| d.child(div().id(("fly-hold", p as usize)).absolute().inset_0().occlude().map(|d| if held { d.cursor_grabbing() } else { d.cursor_pointer() }).on_mouse_down(MouseButton::Left, press2)));
        Some(div().absolute().inset_0().child(shape).child(body).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::{Face, Fly, Mode, Pill};

    const VIEWS: [(f32, f32); 4] = [(1280., 800.), (860., 500.), (1920., 1040.), (2560., 1400.)];

    fn fly(view: (f32, f32)) -> Fly {
        // (As the title bar has it: the brand at its left, quick search and the window's buttons at its right.)
        let mut f = Fly { view, room: (170., view.0 - 420.), kept: Some(Vec::new()), ..Default::default() };
        let y = view.1 - 32.;
        for (b, home, form) in [(0, (260., y, 340.), (560., 330.)), (1, (view.0 / 2., y, 200.), (420., 220.)), (2, (view.0 - 12. - 140., y, 280.), (440., 380.))] {
            f.bodies[b].home = home;
            f.bodies[b].sizes = [form, (form.0 - 40., form.1 * 0.7)];
            f.bodies[b].form = form;
            f.bodies[b].base = f.bodies[b].sizes.map(|s| s.1);
            f.bodies[b].dock();
        }
        f
    }

    fn run(f: &mut Fly, secs: f32) {
        for _ in 0..(secs * 480.) as usize {
            f.step(1. / 480.);
            inside(f);
        }
    }

    fn inside(f: &Fly) {
        for b in &f.bodies {
            let (w, h) = (b.w.x / 2., b.h.x / 2.);
            let ok = b.x.x - w >= -0.5 && b.x.x + w <= f.view.0 + 0.5 && b.y.x - h >= -0.5 && b.y.x + h <= f.view.1 + 0.5;
            assert!(ok, "{:?} of {:?} out of the window {:?}: {} {} {} {}", b.mode, b.pill, f.view, b.x.x, b.y.x, w * 2., h * 2.);
        }
    }

    /// Carried into each corner, over each edge and far outside: always wholly in sight, and its form too.
    #[test]
    fn corners() {
        for view in VIEWS {
            for p in Pill::ALL {
                for to in [(0., 0.), (view.0, 0.), (0., view.1 * 0.6), (view.0, view.1 * 0.6), (-3000., -3000.), (9000., 200.), (view.0 / 2., -900.)] {
                    let mut f = fly(view);
                    let (x, y, _) = f.bodies[p as usize].home;
                    f.hold(p, (x, y), false);
                    f.carry(to);
                    run(&mut f, 0.6);
                    f.let_go();
                    run(&mut f, 2.);
                    let b = &f.bodies[p as usize];
                    let up = b.mode == Mode::Up;
                    assert!((f.shows(p) && !b.card || up) && f.settled(), "{p:?} at {to:?}: {:?}", b.mode);
                    // (At the top edge it stays up there, wherever along it, as long as it finds room.)
                    assert!(up == (to.1 <= 0. && f.fits_up(p)), "{p:?} at {to:?} in {view:?}: {:?}", b.mode);
                    if up {
                        assert!(b.x.x - b.w.x / 2. >= f.room.0 - 0.5 && b.x.x + b.w.x / 2. <= f.room.1 + 0.5);
                    }
                }
                // Under the window: back in the bar.
                let mut f = fly(view);
                let (x, y, _) = f.bodies[p as usize].home;
                f.hold(p, (x, y), false);
                f.carry((view.0 / 2., 100.));
                run(&mut f, 0.3);
                f.carry((view.0 / 2., view.1 + 700.));
                run(&mut f, 0.3);
                f.let_go();
                run(&mut f, 2.);
                assert!(f.bodies[p as usize].mode == Mode::Dock && f.settled());
            }
        }
    }

    /// Pressed where it stands it opens as its small card, carried off as its form, and back in the bar it is a pill.
    #[test]
    fn three_ways() {
        for view in VIEWS {
            for p in Pill::ALL {
                let mut f = fly(view);
                let (x, y, w) = f.bodies[p as usize].home;
                let sizes = f.bodies[p as usize].sizes;
                let is = |f: &Fly, s: (f32, f32)| {
                    let b = &f.bodies[p as usize];
                    assert!((b.w.x - s.0).abs() < 1. && (b.h.x - s.1).abs() < 1., "{p:?}: {} {} for {s:?}", b.w.x, b.h.x);
                };
                f.hold(p, (x, y), false);
                f.let_go();
                run(&mut f, 2.);
                is(&f, sizes[1]);
                // (Off its place with the card open: a form then.)
                let b = &f.bodies[p as usize];
                f.hold(p, (b.x.x, b.y.x), false);
                f.carry((view.0 / 2., view.1 * 0.45));
                run(&mut f, 0.5);
                f.let_go();
                run(&mut f, 2.);
                is(&f, sizes[0]);
                f.home(p);
                run(&mut f, 2.);
                assert!(f.bodies[p as usize].mode == Mode::Dock);
                is(&f, (w, super::BAR_PILL_H));
            }
        }
    }

    /// A pill that lands is drawn here until the bar has been told it is back: never by neither.
    #[test]
    fn handed_over() {
        let mut f = fly((1280., 800.));
        for p in Pill::ALL {
            let (x, y, _) = f.bodies[p as usize].home;
            f.hold(p, (x, y), false);
            f.let_go();
            f.told = f.away();
            assert!(f.out(p));
            f.home(p);
            run(&mut f, 2.);
            assert!(f.bodies[p as usize].mode == Mode::Dock && f.out(p) && !f.away()[p as usize]);
            f.told = f.away();
            assert!(!f.out(p));
        }
    }

    /// Hangs `p` near the middle of the top edge.
    fn put_up(f: &mut Fly, p: Pill) {
        let (x, y, _) = f.bodies[p as usize].home;
        f.hold(p, (x, y), false);
        f.carry((f.view.0 / 2., 30.));
        run(f, 0.5);
        assert!(f.bodies[p as usize].tied && f.bodies[p as usize].met, "{p:?} is not caught");
        f.let_go();
        run(f, 2.);
        let b = &f.bodies[p as usize];
        assert!(b.mode == Mode::Up && b.hung && b.top.x == 0. && b.face == Face::Rest && f.settled(), "{p:?}: {:?} {}", b.mode, b.top.x);
    }

    fn is(f: &Fly, p: Pill, face: Face) {
        let b = &f.bodies[p as usize];
        let s = b.faces[face as usize - 1];
        assert!(b.face == face && (b.w.x - s.0).abs() < 1. && (b.h.x - s.1).abs() < 1. && b.shown[face as usize] == 1., "{p:?}: {:?} {} {} for {face:?}", b.face, b.w.x, b.h.x);
    }

    /// Caught by the top edge they hang there side by side; one open, the others are icons; too narrow, they become
    /// icons one after the other, then go down.
    #[test]
    fn up_there() {
        let mut f = fly((1920., 1040.));
        for p in Pill::ALL {
            put_up(&mut f, p);
            is(&f, p, Face::Rest);
        }
        assert_eq!(f.up(), Pill::ALL.to_vec());
        let apart = |f: &Fly| f.bodies.windows(2).all(|w| (w[1].x.x - w[1].w.x / 2. - w[0].x.x - w[0].w.x / 2. - super::UP_GAP).abs() < 1.);
        assert!(apart(&f));
        // The mouse on one: more of it, and back.
        f.point_at(Pill::Music, true);
        run(&mut f, 0.03);
        is(&f, Pill::Music, Face::Rest);
        run(&mut f, 2.);
        is(&f, Pill::Music, Face::Peek);
        f.point_at(Pill::Music, false);
        run(&mut f, 2.);
        is(&f, Pill::Music, Face::Rest);
        // Pressed it opens and the others make room; another one pressed then takes over; pressed again it closes.
        for p in Pill::ALL {
            let b = &f.bodies[p as usize];
            f.hold(p, (b.x.x, b.y.x), false);
            f.let_go();
            run(&mut f, 2.);
            for q in Pill::ALL {
                is(&f, q, if q == p { Face::Open } else { Face::Bud });
            }
            assert!(apart(&f) && f.shows(p) && f.settled());
        }
        let b = &f.bodies[2];
        f.hold(Pill::Right, (b.x.x, 20.), false);
        f.let_go();
        run(&mut f, 2.);
        Pill::ALL.into_iter().for_each(|p| is(&f, p, Face::Rest));
        // (Narrower: the last ones are icons.)
        f.room = (170., 170. + 240. + 58. * 2. + 12. + 5.);
        run(&mut f, 2.);
        is(&f, Pill::Left, Face::Rest);
        is(&f, Pill::Right, Face::Bud);
        f.room = (170., 170. + 60.);
        run(&mut f, 3.);
        assert_eq!(f.up(), vec![Pill::Left]);
        assert!(f.bodies[2].mode == Mode::Dock && f.settled());
    }

    /// Hung, or closed, with the mouse on it: a line, until the mouse comes back to it.
    #[test]
    fn under_the_mouse() {
        let mut f = fly((1280., 800.));
        let (x, y, _) = f.bodies[0].home;
        f.hold(Pill::Left, (x, y), false);
        for at in [(500., 300.), (640., 30.)] {
            f.carry(at);
            f.point(Some(at));
            run(&mut f, 0.5);
        }
        f.let_go();
        run(&mut f, 2.);
        f.point(Some((641., 24.)));
        run(&mut f, 1.);
        is(&f, Pill::Left, Face::Rest);
        for (at, face) in [((640., 300.), Face::Rest), ((640., 20.), Face::Peek), ((640., 60.), Face::Peek)] {
            f.point(Some(at));
            run(&mut f, 1.5);
            is(&f, Pill::Left, face);
        }
        for face in [Face::Open, Face::Rest] {
            f.hold(Pill::Left, (f.bodies[0].x.x, 20.), false);
            f.let_go();
            run(&mut f, 2.);
            is(&f, Pill::Left, face);
        }
        assert!(f.settled());
    }

    /// Pulled a little it goes back, its neighbour where it was; pulled far enough it snaps off, and is a pill again.
    #[test]
    fn pulled_down() {
        for view in [(1280., 800.), (1920., 1040.)] {
            for far in [30., 100.] {
                let mut f = fly(view);
                put_up(&mut f, Pill::Left);
                put_up(&mut f, Pill::Music);
                let (x, by) = (f.bodies[0].x.x, f.bodies[1].x.x);
                f.hold(Pill::Left, (x, 20.), false);
                f.carry((x + 40., 20. + far));
                run(&mut f, 0.6);
                let b = &f.bodies[0];
                assert!(b.pulled.is_some() && b.tied && b.top.x > far * 0.7 && b.drawn_out().is_some() && (f.bodies[1].x.x - by).abs() < 1.);
                f.let_go();
                run(&mut f, 2.);
                is(&f, Pill::Left, Face::Rest);
                assert!((f.bodies[0].x.x - x).abs() < 1. && f.settled());
            }
            let mut f = fly(view);
            put_up(&mut f, Pill::Left);
            let x = f.bodies[0].x.x;
            f.hold(Pill::Left, (x, 20.), false);
            f.carry((x, 20. + super::SNAP + 60.));
            run(&mut f, 1.);
            let b = &f.bodies[0];
            assert!(b.pulled.is_none() && !b.tied && !b.hung && b.face == Face::Pill && b.strand.x.abs() < 2.);
            // (And back up, still held.)
            f.carry((x, 30.));
            run(&mut f, 1.);
            assert!(f.bodies[0].tied);
            f.carry((view.0 / 2., view.1 * 0.5));
            run(&mut f, 0.5);
            f.let_go();
            run(&mut f, 2.);
            assert!(f.bodies[0].mode == Mode::Form && !f.bodies[0].hung && f.settled());
        }
    }

    /// The song's words make its card longer: the one on the bar grows up from it, the one put somewhere down from its
    /// top as far as the window lets it, the words in it with it and nothing else moving.
    #[test]
    fn grows_from_its_edge() {
        for view in VIEWS {
            for way in 0..3 {
                let mut f = fly(view);
                let short = f.bodies[1].sizes;
                match way {
                    0 => f.body(Pill::Music).open(view),
                    _ => f.body(Pill::Music).bloom((view.0 / 2., if way == 1 { 160. } else { view.1 }), true, view),
                }
                run(&mut f, 2.);
                let edges = |f: &Fly| (f.bodies[1].y.x - f.bodies[1].h.x / 2., f.bodies[1].y.x + f.bodies[1].h.x / 2.);
                let was = edges(&f);
                for i in 0..=20 {
                    let more = i as f32 * 7.;
                    f.body(Pill::Music).grown(short.map(|(w, h)| (w, h + more)));
                    f.step(1. / 480.);
                    inside(&f);
                    let (b, now) = (&f.bodies[1], edges(&f));
                    assert!((now.1 - now.0 - (was.1 - was.0) - more).abs() < 0.1, "{way} {view:?}");
                    if way == 0 {
                        assert!((now.1 - was.1).abs() < 0.1, "{view:?}: {now:?} from {was:?}");
                    } else if was.0 + b.form.1 < b.home.1 - super::FOOT {
                        assert!((now.0 - was.0).abs() < 0.1, "{way} {view:?}: {now:?} from {was:?}");
                    }
                    let (c, words) = (b.corner(), b.words());
                    assert!((c.0 - words.0).abs() < 0.1 && (c.1 - words.1).abs() < 0.1 && b.settled(), "{way} {view:?}: {words:?} on {c:?}");
                    assert!(b.q > 0.99);
                }
                // (And home from there, to a pill.)
                f.home(Pill::Music);
                run(&mut f, 2.);
                assert!(f.at_rest(Pill::Music) && f.bodies[1].q < 0.01);
            }
        }
    }

    /// Opening, the form's words go to their place once and stay there; carried, the pill's width doesn't swing.
    #[test]
    fn nothing_shakes() {
        for view in VIEWS {
            for p in Pill::ALL {
                for fly_up in [false, true] {
                    let mut f = fly(view);
                    if fly_up { f.body(p).fly(view) } else { f.body(p).open(view) }
                    let mut was: Option<(f32, f32)> = None;
                    for _ in 0..960 {
                        f.step(1. / 480.);
                        let b = &f.bodies[p as usize];
                        // (From where they can first be seen.)
                        let Some(goal) = b.goal.filter(|_| b.q > 0.2) else { continue };
                        let at = b.words();
                        let left = ((goal.0 - at.0).abs(), (goal.1 - at.1).abs());
                        if let Some(w) = was {
                            assert!(left.0 <= w.0 + 0.01 && left.1 <= w.1 + 0.01, "{p:?} {view:?}: back from {w:?} to {left:?}");
                        }
                        let c = b.corner();
                        if (goal.0 - c.0).hypot(goal.1 - c.1) < 3. {
                            assert!(left.0 < 0.5 && left.1 < 0.5, "{p:?}: {left:?} off as the edges arrive");
                        }
                        let over = (b.w.x - b.form.0).max(b.h.x - b.form.1);
                        assert!(over < 1.5, "{p:?}: {over} too large");
                        was = Some(left);
                    }
                    assert!(was.is_some_and(|l| l.0 < 0.01 && l.1 < 0.01), "{p:?} {view:?}: {was:?} off at rest");
                }
            }
        }
        // Carried by a hand, never even: once it is a pill its size stays, and its glass is where what is in it is.
        for scale in [1., 1.25, 1.5, 2.] {
            let mut f = fly(VIEWS[0]);
            let (x, y, w) = f.bodies[1].home;
            f.hold(Pill::Music, (x, y), false);
            let mut at = (x, y);
            let mut edge: Option<(f32, f32)> = None;
            for i in 0..1920 {
                if i % 4 == 0 {
                    at = (at.0 - if i / 4 % 2 == 0 { 0.9 } else { 0.2 }, if i < 200 { y - 300. } else { at.1 + 0.35 });
                    f.carry(at);
                }
                f.step(1. / 480.);
                let b = &mut f.bodies[1];
                let (on, by) = b.on_pixels(scale);
                assert!(by.0.abs() * scale < 1.2 && by.1.abs() * scale < 1.2, "{by:?} moved");
                if i > 960 {
                    assert!((b.w.x - w).abs() < 0.1 && (b.h.x - super::BAR_PILL_H).abs() < 0.1, "{} wide, {} high", b.w.x, b.h.x);
                    let now = ((b.x.x + by.0 - b.w.x / 2.) * scale - on[1].0, (b.y.x + by.1 - b.h.x / 2.) * scale - on[1].1);
                    let was = *edge.get_or_insert(now);
                    assert!((now.0 - was.0).abs() < 0.12 && (now.1 - was.1).abs() < 0.12, "at {scale}: from {was:?} to {now:?}");
                }
            }
        }
        // Taken hold of open, it only ever gets smaller.
        let mut f = fly(VIEWS[0]);
        f.body(Pill::Music).open(VIEWS[0]);
        run(&mut f, 2.);
        let at = (f.bodies[1].x.x, f.bodies[1].y.x);
        f.hold(Pill::Music, at, false);
        let mut was = (f32::MAX, f32::MAX);
        for i in 0..480 {
            f.carry((at.0 + 20. + i as f32 * 0.3, at.1));
            f.step(1. / 480.);
            let now = f.bodies[1].size();
            assert!(now.0 <= was.0 + 0.01 && now.1 <= was.1 + 0.01, "from {was:?} to {now:?}");
            was = now;
        }
    }

    /// The button let go where the window is never told: the mouse's next move carries nothing.
    #[test]
    fn let_go_unheard() {
        for lost in [false, true] {
            let mut f = fly(VIEWS[0]);
            let (x, y, _) = f.bodies[0].home;
            f.hold(Pill::Left, (x, y), true);
            f.carry((600., 300.));
            assert!(!f.check_held(|| true));
            run(&mut f, 0.3);
            if lost { f.lost() } else { assert!(f.check_held(|| false)) }
            f.carry((100., 100.));
            run(&mut f, 2.);
            let b = &f.bodies[0];
            assert!(f.shows(Pill::Left) && f.settled() && b.x.x > 400., "{}", b.x.x);
        }
        // (A press alone, then another window: nothing opens.)
        let mut f = fly(VIEWS[0]);
        let (x, y, _) = f.bodies[0].home;
        f.hold(Pill::Left, (x, y), true);
        f.lost();
        run(&mut f, 1.);
        assert!(f.bodies[0].mode == Mode::Dock && f.settled());
    }

    /// Anything in any order: at most the pill pressed is carried, all stay in sight, and once the button is up every
    /// one of them comes to rest.
    #[test]
    fn anything_goes() {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut roll = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for round in 0..600 {
            let view = VIEWS[round % VIEWS.len()];
            let mut f = fly(view);
            for _ in 0..40 {
                let at = (roll(view.0 as u64 + 800) as f32 - 400., roll(view.1 as u64 + 800) as f32 - 400.);
                let p = Pill::ALL[roll(3) as usize];
                match roll(10) {
                    8 => {
                        f.room.1 = 200. + roll(view.0 as u64) as f32;
                        f.seats(None);
                    }
                    9 if roll(2) == 0 => f.point_at(p, roll(2) == 0),
                    0 | 1 => {
                        let b = &f.bodies[p as usize];
                        let on = (b.x.x + b.w.x * 0.3, b.y.x);
                        f.hold(p, on, roll(2) == 0);
                    }
                    2..=4 => {
                        f.carry(at);
                    }
                    5 => f.let_go(),
                    6 => f.lost(),
                    7 => f.home(p),
                    _ => f.body(p).fly(view),
                }
                let up = roll(4) == 0;
                f.check_held(|| !up);
                let carried: Vec<Pill> = Pill::ALL.into_iter().filter(|p| f.bodies[*p as usize].mode == Mode::Drag).collect();
                assert!(carried.len() <= 1 && carried.first().is_none_or(|p| f.press.as_ref().is_some_and(|q| q.pill == *p)));
                run(&mut f, roll(60) as f32 / 100.);
            }
            f.let_go();
            f.check_held(|| false);
            run(&mut f, 3.);
            let b = f.bodies.iter().find(|b| !b.settled());
            assert!(f.settled(), "round {round}: {:?}", b.map(|b| (b.pill, b.mode, b.face, b.shown, b.hung, b.tied, b.over)));
        }
    }
}
