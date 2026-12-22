// The status bar's pills out of the bar. A pill can be pulled off it and carried anywhere: it stays a pill while it is
// held, opens into its form where it is let go, and goes back by itself when it is let go near the bar. A click opens it
// where it stands. Play sends the left one up to the middle of the window as the launch's form (launch_form.rs).
//
// Each pill is one body (`Body`): a place and a size on Apple's springs, which keep their speed when they are sent
// somewhere else, so a pill caught in flight, thrown or turned back never jumps. The shape itself, with the neck that
// thins between it and its place in the bar, is drawn on the card (Window::paint_drop). All of it is in the part over the
// app (parts::OverPart): what moves here draws nothing else again. The bar leaves out a pill that is out of it.
use std::time::Instant;

use super::capsule::{self, Pill, Show};
use super::launch_form::{self, Launch};
use super::*;

/// Room kept at the window's edges: right of the rail, before the right edge, under the top edge, over the bar.
const LEFT: f32 = RAIL + 16.;
const RIGHT: f32 = 12.;
const TOP_ROOM: f32 = 48.;
/// How far over the pills' middle a form may reach down, and where the zone that takes a pill back starts.
const FOOT: f32 = 32.;
const ZONE: f32 = 52.;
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
    ca(TEXT, if crate::theme::light() { 0.74 } else { 0.66 })
}

/// Smoothly from 0 at `a` to 1 at `b`.
pub(super) fn sm(a: f32, b: f32, v: f32) -> f32 {
    let v = clamp((v - a) / (b - a), 0., 1.);
    v * v * (3. - 2. * v)
}

/// Apple's spring (a duration and a bounce) as a thing with a speed: sent somewhere else it turns, it doesn't restart.
#[derive(Clone, Copy, Debug)]
pub(super) struct Sp {
    pub x: f32,
    pub to: f32,
    pub v: f32,
    d: f32,
    b: f32,
}

impl Sp {
    pub fn new(x: f32, d: f32, b: f32) -> Self {
        Self { x, to: x, v: 0., d, b }
    }
    pub fn go(&mut self, to: f32, d: f32, b: f32) {
        (self.to, self.d, self.b) = (to, d, b);
    }
    pub fn step(&mut self, dt: f32) {
        let w = std::f32::consts::TAU / self.d;
        let c = 2. * std::f32::consts::TAU * (1. - self.b) / self.d;
        self.v += (-w * w * (self.x - self.to) - c * self.v) * dt;
        self.x += self.v * dt;
    }
    fn still(&self) -> bool {
        (self.x - self.to).abs() < 0.05 && self.v.abs() < 2.
    }
    pub fn snap(&mut self, x: f32) {
        (self.x, self.to, self.v) = (x, x, 0.);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Mode {
    #[default]
    Dock,
    Form,
    Drag,
    Home,
}

struct Body {
    pill: Pill,
    x: Sp,
    y: Sp,
    w: Sp,
    h: Sp,
    /// How much it is drawn out along its way (over 0) or across it.
    squash: Sp,
    /// What is left of the way to the mouse as it is caught up with.
    lag: (Sp, Sp),
    /// Its place in the bar lights up while it would go back there.
    hot: Sp,
    mode: Mode,
    /// Its place in the bar: the middle and the width.
    home: (f32, f32, f32),
    /// Its form's size.
    form: (f32, f32),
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
    /// Its speed over the last moments, which draws it out: a hand is never even, and what followed it would tremble.
    pull: (f32, f32),
    was: (f32, f32),
    /// How open it is: 0 a pill, 1 its form. How far it is out of its place, 0 to 1.
    q: f32,
    off: f32,
    /// Its form's corner once it is opening, and what is left to make up since that changed.
    goal: Option<(f32, f32)>,
    slack: (f32, f32),
    /// How far they are from it.
    left: (f32, f32),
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
            squash: s(0.3, 0.),
            lag: (s(0.3, 0.), s(0.3, 0.)),
            hot: s(0.2, 0.),
            mode: Mode::Dock,
            home: (0., 0., 0.),
            form: (440., 200.),
            at: (0., 0.),
            pinned: false,
            anchored: false,
            rising: false,
            wait: 0.,
            grab: (0., 0.),
            free: false,
            speed: (0., 0.),
            pull: (0., 0.),
            was: (0., 0.),
            q: 0.,
            off: 0.,
            goal: None,
            slack: (0., 0.),
            left: (0., 0.),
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
        self.squash.snap(0.);
        self.hot.snap(0.);
        (self.speed, self.was, self.q, self.off, self.wait, self.z) = ((0., 0.), (x, y), 0., 0., 0., 0);
        (self.pinned, self.anchored, self.rising) = (false, false, false);
        (self.goal, self.slack, self.pull) = (None, (0., 0.), (0., 0.));
    }

    /// Its size as drawn.
    fn size(&self) -> (f32, f32) {
        ((self.w.x * (1. + self.squash.x)).max(20.), (self.h.x * (1. - self.squash.x)).max(20.))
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

    /// Where its form stands for being asked at `at`: wholly in the window, clear of the rail and the bar.
    fn place(&mut self, at: (f32, f32), pinned: bool, anchored: bool, view: (f32, f32)) -> (f32, f32) {
        (self.at, self.pinned, self.anchored) = (at, pinned, anchored);
        let (w, h) = self.form;
        let x = clamp(at.0, LEFT + w / 2., (view.0 - RIGHT - w / 2.).max(LEFT + w / 2.));
        let y = if anchored { self.home.1 + BAR_PILL_H / 2. - h / 2. } else { clamp(at.1, TOP_ROOM + h / 2., (self.home.1 - FOOT - h / 2.).max(TOP_ROOM + h / 2.)) };
        (x, y)
    }

    fn bloom(&mut self, at: (f32, f32), pinned: bool, view: (f32, f32)) {
        let (x, y) = self.place(at, pinned, false, view);
        (self.mode, self.wait, self.rising) = (Mode::Form, 0., false);
        // (One beat for all four: an edge that is already in place stays there.)
        self.x.go(x, 0.5, 0.1);
        self.y.go(y, 0.5, 0.1);
        self.w.go(self.form.0, 0.5, 0.1);
        self.h.go(self.form.1, 0.5, 0.1);
    }

    /// Opened on the bar, over its own place: the left one at the left edge, the right one at the right.
    fn open(&mut self, view: (f32, f32)) {
        let w = self.form.0;
        let x = match self.pill {
            Pill::Left => LEFT + w / 2.,
            Pill::Music => self.home.0,
            Pill::Right => view.0 - RIGHT - w / 2.,
        };
        let (x, y) = self.place((x, 0.), false, true, view);
        (self.mode, self.wait, self.rising) = (Mode::Form, 0., false);
        self.x.go(x, 0.5, 0.1);
        self.y.go(y, 0.5, 0.1);
        self.w.go(self.form.0, 0.5, 0.1);
        self.h.go(self.form.1, 0.5, 0.1);
    }

    /// Up to the middle of the window. From the bar it takes a breath first: it sinks a little and gathers itself.
    fn fly(&mut self, view: (f32, f32)) {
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
        self.w.go(self.home.2, 0.3, 0.1);
        self.h.go(BAR_PILL_H, 0.3, 0.1);
        self.x.go(x, 0.84, 0.);
        self.y.go(y, 0.64, 0.);
    }

    fn go_home(&mut self) {
        if matches!(self.mode, Mode::Dock | Mode::Home) {
            return;
        }
        (self.mode, self.rising, self.pinned, self.anchored) = (Mode::Home, false, false, false);
        self.wait = if self.q > 0.4 { 0.1 } else { 0. };
        self.w.go(self.home.2, 0.36, 0.06);
        self.h.go(BAR_PILL_H, 0.34, 0.06);
        if self.wait <= 0. {
            self.homing();
        }
    }

    fn homing(&mut self) {
        self.x.go(self.home.0, 0.5, 0.04);
        self.y.go(self.home.1, 0.62, 0.14);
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
        hold(&mut self.x, self.w.x * (1. + self.squash.x) / 2., view.0);
        hold(&mut self.y, self.h.x * (1. - self.squash.x) / 2., view.1);
    }

    fn still(&self) -> bool {
        self.x.still() && self.y.still() && self.w.still() && self.h.still()
    }

    /// Nothing of it moves.
    fn settled(&self) -> bool {
        matches!(self.mode, Mode::Dock | Mode::Form) && !self.rising && self.wait <= 0. && self.still() && self.slack == (0., 0.) && self.squash.x.abs() < 4e-4 && self.squash.v.abs() < 4e-3 && (self.hot.x - self.hot.to).abs() < 2e-3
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

/// Whether the mouse's main button is down now, wherever the mouse is and whichever window is in front. A window is not
/// told of a button let go over another one once the mouse is no longer its own (Alt+Tab, a prompt over everything).
fn button_down() -> bool {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
        WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON},
    };
    unsafe {
        let main = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(main as i32) < 0
    }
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
    press: Option<Press>,
    mouse: (f32, f32),
    smooth: (f32, f32),
    top: u32,
    last: Option<Instant>,
    view: (f32, f32),
    launch: Shown,
    swap: Option<Swap>,
    /// The launch is over and gone home: its last word stands a moment before the pill is the windows' again.
    resting: Option<f32>,
    /// Play was pressed and its launch hasn't started yet: when, and what was asked.
    asked: Option<(Instant, Cmd)>,
    /// What the launch shown was asked with, for Try again.
    cmd: Option<Cmd>,
    seen: Option<u64>,
    pub(super) pics: launch_form::Pics,
    #[cfg(feature = "shot")]
    shot_opened: bool,
    #[cfg(feature = "shot")]
    shot_launched: bool,
}

impl Default for Fly {
    fn default() -> Self {
        Self {
            bodies: [Body::new(Pill::Left), Body::new(Pill::Music), Body::new(Pill::Right)],
            press: None,
            mouse: (0., 0.),
            smooth: (0., 0.),
            top: 0,
            last: None,
            view: (0., 0.),
            launch: None,
            swap: None,
            resting: None,
            asked: None,
            cmd: None,
            seen: None,
            pics: Default::default(),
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
        self.bodies[p as usize].mode == Mode::Form
    }

    /// A launch is what the left pill shows (its own words for it stand there, not the bar's).
    pub fn launching(&self) -> bool {
        self.launch.is_some()
    }

    /// The bar leaves this pill out: it is somewhere else, or drawn over its place with a launch in it.
    pub fn out(&self, p: Pill) -> bool {
        self.bodies[p as usize].mode != Mode::Dock || (p == Pill::Left && (self.launch.is_some() || self.swap.is_some()))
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

    /// One step of time.
    fn step(&mut self, dt: f32) {
        let k = 1. - (-dt / 0.011).exp();
        self.smooth.0 += (self.mouse.0 - self.smooth.0) * k;
        self.smooth.1 += (self.mouse.1 - self.smooth.1) * k;
        let (view, smooth) = (self.view, self.smooth);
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
        for b in &mut self.bodies {
            let (hx, hy, _) = b.home;
            if b.mode == Mode::Drag {
                let (mut x, mut y) = (smooth.0 - b.grab.0, smooth.1 - b.grab.1);
                if !b.free {
                    let (dx, dy) = (x - hx, y - hy);
                    let l = dx.hypot(dy).max(1e-3);
                    let m = HELD_MOST * (1. - (-l / HELD_MOST * 0.72).exp());
                    // Held back at first; then it comes off and catches the mouse up.
                    if l > LET_GO {
                        b.free = true;
                        b.lag = (Sp { x: dx / l * m - dx, to: 0., v: 0., d: 0.3, b: 0. }, Sp { x: dy / l * m - dy, to: 0., v: 0., d: 0.3, b: 0. });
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
                    b.w.go(b.form.0, 0.56, 0.1);
                    b.h.go(b.form.1, 0.56, 0.1);
                }
            }
            b.w.step(dt);
            b.h.step(dt);
            if b.mode != Mode::Dock {
                b.keep_in(view);
            }
            let r = 1. - (-dt / 0.018).exp();
            b.speed.0 += ((b.x.x - b.was.0) / dt - b.speed.0) * r;
            b.speed.1 += ((b.y.x - b.was.1) / dt - b.speed.1) * r;
            b.was = (b.x.x, b.y.x);
            b.q = clamp((b.h.x - BAR_PILL_H) / (b.form.1 - BAR_PILL_H).max(1.), 0., 1.2);
            b.follow_goal(dt);
            b.off = sm(1., 30., (b.x.x - hx).hypot(b.y.x - hy));
            // Drawn out along its way the faster it goes, less so as a form.
            let r = 1. - (-dt / 0.15).exp();
            b.pull = (b.pull.0 + (b.speed.0 - b.pull.0) * r, b.pull.1 + (b.speed.1 - b.pull.1) * r);
            let v = b.pull.0.hypot(b.pull.1);
            let s = 0.045 * (1. - (-v / 1500.).exp()) * (1. - 0.86 * b.q.min(1.));
            let (c, n) = if v > 1. { (b.pull.0 / v, b.pull.1 / v) } else { (0., 0.) };
            b.squash.to = s * (c * c - n * n);
            b.squash.step(dt);
            b.hot.to = if b.mode == Mode::Drag && b.free && smooth.1 > hy - ZONE { 1. } else { 0. };
            b.hot.step(dt);
            if b.mode == Mode::Home && b.wait <= 0. && b.still() {
                b.dock();
            }
        }
        // Over and gone home: a moment for its last word, then the windows again.
        if let Some(t) = self.resting.as_mut() {
            let b = &self.bodies[Pill::Left as usize];
            if b.mode == Mode::Dock && self.swap.is_none() {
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
        // The place it is held by stays under the mouse as a form closes to a pill.
        let (hw, docked) = (b.home.2, b.mode == Mode::Dock);
        let k = clamp(hw / b.w.x.max(1.), 0., 1.);
        b.grab = (clamp((from.0 - b.x.x) * k, 18. - hw / 2., hw / 2. - 18.), clamp((from.1 - b.y.x) * BAR_PILL_H / b.h.x.max(1.), -9., 9.));
        (b.free, b.mode, b.rising, b.wait) = (!docked, Mode::Drag, false, 0.);
        b.w.go(hw, 0.3, 0.12);
        b.h.go(BAR_PILL_H, 0.3, 0.12);
        if b.free {
            let lag = |x: f32| Sp { x, to: 0., v: 0., d: 0.28, b: 0.1 };
            b.lag = (lag(b.x.x - (at.0 - b.grab.0)), lag(b.y.x - (at.1 - b.grab.1)));
        }
        true
    }

    /// Let go: a click opens a pill where it stands; carried, it opens there or goes back to the bar.
    fn let_go(&mut self) {
        let Some(press) = self.press.take() else { return };
        let (view, mouse, smooth) = (self.view, self.mouse, self.smooth);
        let p = press.pill;
        let b = self.body(p);
        if !press.drag {
            match b.mode {
                Mode::Dock | Mode::Home => self.open(p),
                Mode::Form if b.anchored && mouse.1 > b.home.1 - BAR_PILL_H / 2. => self.home(p),
                _ => {}
            }
        } else if b.mode == Mode::Drag {
            // Where the throw would carry it decides, not only where it is let go.
            let to = (b.x.x + b.speed.0 * 0.09, b.y.x + b.speed.1 * 0.09);
            b.x.v = clamp(b.speed.0, -2600., 2600.);
            b.y.v = clamp(b.speed.1, -2600., 2600.);
            let zone = b.home.1 - ZONE;
            if !b.free || smooth.1 > zone || to.1 > zone { self.home(p) } else { b.bloom(to, true, view) }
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
        self.press.is_none() && self.swap.is_none() && self.resting.is_none() && self.bodies.iter().all(Body::settled)
    }
}

impl Root {
    /// What floats over the app changed: its part alone is drawn again.
    pub(super) fn over_changed(&self, cx: &mut App) {
        if let Some(over) = self.parts.as_ref().map(|p| p.over.entity_id()) {
            App::notify(cx, over);
        }
    }

    fn bar_changed(&self, cx: &mut App) {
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

    /// Something in a pill's form led elsewhere in the app: a form opened on the bar goes back; one the person put
    /// somewhere stays there.
    pub(super) fn pill_led_away(&mut self, p: Pill, cx: &mut Context<Self>) {
        if self.fly.body(p).anchored {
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
                match f.body(Pill::Left).mode {
                    // (Its form is open: one content gives way to the other in it.)
                    Mode::Form => f.change(0.2, Some(launch)),
                    Mode::Drag => {
                        f.swap = None;
                        f.launch = Some(launch);
                    }
                    _ => {
                        f.change(0.2, Some(launch));
                        f.front(Pill::Left);
                        f.body(Pill::Left).form = form;
                        f.body(Pill::Left).fly(view);
                    }
                }
            } else if f.body(Pill::Left).mode == Mode::Dock {
                f.front(Pill::Left);
                f.body(Pill::Left).fly(view);
            }
            self.bar_changed(cx);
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
            if b.mode == Mode::Form && !b.pinned && !b.anchored {
                b.go_home();
                f.change(0.2, None);
            } else {
                f.change(0.3, None);
            }
        }
        self.over_changed(cx);
    }

    /// Try again: these accounts, into the game they were opened for.
    pub(super) fn launch_retry(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(place) = self.fly.launch.as_ref().and_then(|l| l.borrow().items.iter().find(|i| i.id == id).map(|i| i.place)) else { return };
        let ids = vec![id.to_string()];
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
        let sizes = [
            match &launch {
                Some(l) => l.borrow().size(view),
                None => self.left_form_size(view, cx),
            },
            capsule::MUSIC,
            capsule::RIGHT,
        ];
        for p in Pill::ALL {
            let b = self.fly.body(p);
            let form = (sizes[p as usize].0.min(view.0 - LEFT - RIGHT), sizes[p as usize].1);
            let rising = b.rising || b.wait > 0.;
            if b.form != form && !(p == Pill::Left && rising) {
                b.form = form;
                refit = true;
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
        // (The song's pill gone with its song: its form goes with it.)
        if song.is_none() && self.fly.body(Pill::Music).mode != Mode::Dock {
            self.fly.body(Pill::Music).dock();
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
        if self.fly.check_held(button_down) {
            self.bar_changed(cx);
        }
        let now = Instant::now();
        let dt = self.fly.last.map_or(0., |t| now.duration_since(t).as_secs_f32()).min(0.05);
        if dt > 0. {
            let n = (dt * 480.).ceil().max(1.);
            for _ in 0..n as usize {
                self.fly.step(dt / n);
            }
        }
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
            layer = layer.child(self.fly_slot(*p));
        }
        for p in order {
            layer = layer.children(self.fly_body(p, window, cx));
        }
        Some(layer.into_any_element())
    }

    /// The mouse while a pill is held, wherever it goes, and a press outside a form opened on the bar, which closes it.
    fn fly_mouse(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let (moved, up, down) = (this.clone(), this.clone(), this);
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
                    let outside = |b: &Body| b.anchored && b.mode == Mode::Form && ((at.0 - b.x.x).abs() > b.w.x / 2. || (at.1 - b.y.x).abs() > b.h.x / 2.);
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

    /// The place a pill left in the bar: an outline that lights up when letting go would send it back there.
    fn fly_slot(&self, p: Pill) -> Div {
        let b = &self.fly.bodies[p as usize];
        let (x, y, w) = b.home;
        let hot = clamp(b.hot.x, 0., 1.);
        let light = crate::theme::light();
        let line = |a: f32| if light { ca(TEXT, a) } else { hsla(0., 0., 1., a) };
        div()
            .absolute()
            .left(px(x - w / 2.))
            .top(px(y - BAR_PILL_H / 2.))
            .w(px(w))
            .h(px(BAR_PILL_H))
            .rounded(px(BAR_PILL_H / 2.))
            .opacity(b.off)
            .border_1()
            .border_color(line(mix(0.13, 0.5, hot)))
            .child(div().absolute().inset_0().rounded(px(BAR_PILL_H / 2.)).bg(hsla(0., 0., 0., if light { 0.04 } else { 0.2 } * (1. - hot))))
            .child(div().absolute().inset_0().rounded(px(BAR_PILL_H / 2.)).bg(line(0.055 * hot)))
    }

    fn fly_body(&mut self, p: Pill, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let b = &self.fly.bodies[p as usize];
        let (x, y, off) = (b.x.x, b.y.x, b.off);
        let (hx, hy, hw) = b.home;
        let q = clamp(b.q, 0., 1.);
        let (w, h) = b.size();
        let r = (h / 2.).min(mix(16., 26., sm(0., 0.5, q)));
        let (form, mode, rising) = (b.form, b.mode, b.rising || b.wait > 0.);
        // What is in it stands on whole pixels, all of it together: each word rounded to its own would shake.
        let whole = |v: f32| (v * window.scale_factor()).round() / window.scale_factor();
        let words = b.words();
        let (left, top) = (x - w / 2., y - h / 2.);
        let inset = (whole(words.0) - left, whole(words.1) - top);
        let small = (whole(x - hw / 2.) - left, whole(y - BAR_PILL_H / 2.) - top);
        let show = Show { q, gone: matches!(mode, Mode::Home | Mode::Drag), inset, small };
        let alpha = self.fly.swap_alpha(p);
        let light = crate::theme::light();
        let launch = if p == Pill::Left { self.fly.launch.clone() } else { None };

        // ── What is in it ──
        let mut tint: Hsla = c(RAISED_2);
        let mut dark = !light;
        // (The picture both have, from its place in the pill to its place in the form.)
        let mut hero: Option<AnyElement> = None;
        let mut full = false;
        let content: AnyElement = match (p, &launch) {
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
                let k = clamp(q * 1.08, 0., 1.);
                let at = |a: f32, b: f32| mix(a, b, k);
                hero = Some(
                    div()
                        .absolute()
                        .left(px(at(small.0 + BAR_PAD + 6.5 - 14., inset.0 + 18.)))
                        .top(px(at(small.1 + 2., inset.1 + 31.)))
                        .size(px(at(28., 44.)))
                        .rounded(px(14.))
                        .bg(ca(WHITE, 0.09 * k))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("roblox", at(13., 20.), ca(TEXT, at(0.6, 0.86))))
                        .into_any_element(),
                );
                self.left_form(&show, form, window, cx)
            }
            (Pill::Music, _) => {
                let (body, picture, ground) = self.music_form(&show, (w, h, r), cx)?;
                (hero, full, tint, dark) = (Some(picture), true, ground, true);
                body
            }
            (Pill::Right, _) => self.right_form(&show, form, cx),
        };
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
            (true, true) => 1. - sm(0., 0.12, q),
            (true, false) => 1.,
            _ => 0.,
        };
        let (solid, pale) = (tint.to_rgb(), c(RAISED_2).to_rgb());
        let solid = if dark && bright > 0. { Rgba { r: mix(solid.r, pale.r, bright), g: mix(solid.g, pale.g, bright), b: mix(solid.b, pale.b, bright), a: 1. } } else { solid };
        let out = off.max(q);
        let look = DropLook {
            at: [x, y],
            half_size: [w / 2., h / 2.],
            rest_at: [mix(hx, x, 0.25 * t), hy + BAR_PILL_H / 2. - dh],
            rest_half: [dw.max(0.01), dh.max(0.01)],
            tint: [solid.r, solid.g, solid.b, sm(0., 0.5, out)],
            radius: r,
            neck,
            unit: 1.,
            open: q,
            off: out,
            light: bright,
            day: if light { 1. } else { 0. },
            // (A form that is all picture lets nothing through.)
            glass: if full && p == Pill::Left { 1. - sm(0.1, 0.5, q) } else { 1. },
        };
        // BLOXKEEP_SHOT_SOLID: as before there was glass, to measure what it costs.
        #[cfg(feature = "shot")]
        let look = DropLook { glass: if std::env::var_os("BLOXKEEP_SHOT_SOLID").is_some() { 0. } else { look.glass }, ..look };
        let (rx, ry) = (w / 2. + 90., h / 2. + 90.);
        let foot = if neck > 0. { hy + BAR_PILL_H } else { 0. };
        let area = (
            (x - rx).min(if neck > 0. { hx - dw - 30. } else { x - rx }),
            y - ry,
            (x + rx).max(if neck > 0. { hx + dw + 30. } else { x + rx }),
            (y + ry).max(foot),
        );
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
        let glass = 1. - sm(0.3, 1., out);
        let rim = sm(0.3, 0.8, q);
        let edge = if dark { hsla(0., 0., 1., 0.17) } else { c(LINE) };
        // (While it moves nothing in it takes a press but itself.)
        let busy = held || rising || mode == Mode::Home || q < 0.8;
        let body = div()
            .id(("fly", p as usize))
            .absolute()
            .left(px(x - w / 2.))
            .top(px(y - h / 2.))
            .w(px(w))
            .h(px(h))
            .rounded(px(r))
            .overflow_hidden()
            .occlude()
            .map(|d| if held { d.cursor_grabbing() } else if q > 0.5 { d.cursor_grab() } else { d.cursor_pointer() })
            .on_mouse_down(MouseButton::Left, press)
            .when(glass > 0.004, |d| d.child(div().absolute().inset_0().opacity(glass).children(bar_skin(r, None))))
            .when_some(pill_words, |d, words_el| {
                d.child(div().absolute().left(px(small.0)).top(px(small.1)).w(px(hw)).h(px(BAR_PILL_H)).opacity(words).font_features(tnum()).text_size(px(BAR_VALUE)).text_color(crate::kit::mix(c(TEXT_2), c(TEXT), 0.7 * out)).child(words_el))
            })
            .children(hero.map(|h| div().absolute().inset_0().when(!full || p == Pill::Music, |d| d.opacity(alpha)).child(h)))
            // (Its form is laid out, unseen, from the moment it is held or sent up: the first look at its words costs
            // several frames, which would be missed as it opens.)
            .when(q >= 0.1 || matches!(mode, Mode::Drag | Mode::Form), |d| {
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
            .when(rim > 0.01, |d| {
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
    use super::{Fly, Mode, Pill};

    const VIEWS: [(f32, f32); 4] = [(1280., 800.), (860., 500.), (1920., 1040.), (2560., 1400.)];

    fn fly(view: (f32, f32)) -> Fly {
        let mut f = Fly { view, ..Default::default() };
        let y = view.1 - 32.;
        for (b, home, form) in [(0, (260., y, 340.), (560., 330.)), (1, (view.0 / 2., y, 200.), (420., 220.)), (2, (view.0 - 12. - 140., y, 280.), (440., 380.))] {
            f.bodies[b].home = home;
            f.bodies[b].form = form;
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
            let (w, h) = (b.w.x * (1. + b.squash.x) / 2., b.h.x * (1. - b.squash.x) / 2.);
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
                    assert!(f.shows(p) && f.settled(), "{p:?} at {to:?}: {:?}", f.bodies[p as usize].mode);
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
        // A hand's speed: never even, in steps.
        let mut f = fly(VIEWS[0]);
        let (x, y, _) = f.bodies[0].home;
        f.hold(Pill::Left, (x, y), false);
        let (mut at, mut turns, mut was, mut way) = (x, 0, f.bodies[0].squash.x, 0.);
        for i in 0..480 {
            if i % 4 == 0 {
                at += if i / 4 % 2 == 0 { 9. } else { 3. };
                f.carry((at.min(1000.), y - 300.));
            }
            f.step(1. / 480.);
            let d = f.bodies[0].squash.x - was;
            if d.abs() > 1e-4 {
                turns += (d * way < 0.) as i32;
                way = d;
            }
            was = f.bodies[0].squash.x;
        }
        assert!(turns <= 3, "its width turned {turns} times");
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
                match roll(9) {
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
            assert!(f.settled(), "round {round}");
        }
    }
}
