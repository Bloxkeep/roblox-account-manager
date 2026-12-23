// How the desktop widgets come, go and are carried (what they are: widgets.rs, their glass: glass.rs). They rise onto the
// desktop one after another and sink away the other way round. Carried, the piece under the mouse goes with it and the
// others follow, each a little later than the one before it; what is on a piece never moves on it. At rest nothing
// here moves and no frame is asked for.
use std::time::Instant;

use super::What;
use crate::motion::Sp;

/// How far a piece may stay behind, across and down (the window ends close by, and so does the next piece).
const BEHIND: (f32, f32) = (13., 9.);
/// How far below its place a piece comes from.
const FROM: f32 = 24.;
/// One after another, coming and going, in seconds.
const NEXT: f32 = 0.085;
const NEXT_OUT: f32 = 0.035;

struct Part {
    what: What,
    come: Sp,
    /// Since when it is among them (the life's own seconds).
    since: f32,
    /// Its place, following the window's on the screen.
    end: (Sp, Sp),
}

/// A piece as it is at one moment: how far it is from its place, its size about its middle, how solid the glass is and
/// how solid what is on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub off: (f32, f32),
    pub size: f32,
    pub glass: f32,
    pub words: f32,
}

impl Stand {
    pub const REST: Stand = Stand { off: (0., 0.), size: 1., glass: 1., words: 1. };
}

pub struct Life {
    here: bool,
    /// Seconds lived, and when it last came or went.
    t: f32,
    turned: f32,
    last: Instant,
    parts: Vec<Part>,
    /// The piece the mouse holds, while it does.
    held: Option<usize>,
    /// Which one it was: the others gather towards it.
    first: usize,
    lift: Sp,
    at: Option<(f32, f32)>,
}

fn soft(x: f32, most: f32) -> f32 {
    most * (x / most).tanh()
}

fn sm(a: f32, b: f32, v: f32) -> f32 {
    let v = ((v - a) / (b - a)).clamp(0., 1.);
    v * v * (3. - 2. * v)
}

impl Life {
    pub fn new() -> Life {
        Life { here: false, t: 0., turned: 0., last: Instant::now(), parts: Vec::new(), held: None, first: 0, lift: Sp::new(0., 0.3, 0.), at: None }
    }

    pub fn come(&mut self) {
        (self.here, self.turned, self.last) = (true, self.t, Instant::now());
        self.parts.iter_mut().for_each(|p| p.since = self.t);
    }

    pub fn go(&mut self) {
        (self.here, self.turned, self.held, self.last) = (false, self.t, None, Instant::now());
    }

    pub fn hold(&mut self, i: usize) {
        (self.held, self.first, self.last) = (Some(i), i, Instant::now());
    }
    pub fn held(&self) -> bool {
        self.held.is_some()
    }
    pub fn let_go(&mut self) {
        self.held = None;
    }

    /// Everything where it belongs, at once.
    pub fn settle(&mut self, whats: &[What]) {
        self.join(whats);
        let to = if self.here { 1. } else { 0. };
        self.parts.iter_mut().for_each(|p| p.come.snap(to));
        self.lift.snap(0.);
        (self.at, self.held) = (None, None);
    }

    fn join(&mut self, whats: &[What]) {
        if self.parts.iter().map(|p| p.what).eq(whats.iter().copied()) {
            return;
        }
        let mut old = std::mem::take(&mut self.parts);
        for w in whats {
            let had = old.iter().position(|p| p.what == *w).map(|i| old.swap_remove(i));
            self.parts.push(had.unwrap_or_else(|| {
                let s = || Sp::new(0., 0.3, 0.);
                let mut end = (s(), s());
                if let Some(p) = self.at {
                    end.0.snap(p.0);
                    end.1.snap(p.1);
                }
                Part { what: *w, come: Sp::new(0., 0.5, 0.2), since: self.t, end }
            }));
        }
        self.first = self.first.min(self.parts.len().saturating_sub(1));
    }

    /// On to now; whether anything still moves. `place`: where the window is on the screen.
    pub fn step(&mut self, whats: &[What], place: (f32, f32)) -> bool {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.05);
        self.last = now;
        self.on(dt, whats, place)
    }

    fn on(&mut self, dt: f32, whats: &[What], place: (f32, f32)) -> bool {
        self.t += dt;
        self.join(whats);
        let n = self.parts.len();
        let mut waits = false;
        for (i, p) in self.parts.iter_mut().enumerate() {
            let (to, begins) = if self.here { (1., p.since + NEXT * i as f32) } else { (0., self.turned + NEXT_OUT * (n - 1 - i) as f32) };
            if self.t > begins {
                if self.here { p.come.go(1., 0.52, 0.2) } else { p.come.go(0., 0.24, 0.) }
            } else if p.come.to != to {
                waits = true;
            }
        }
        self.lift.go(if self.held.is_some() { 1. } else { 0. }, 0.26, 0.);
        if self.at.is_none() && self.held.is_some() {
            self.parts.iter_mut().for_each(|p| {
                p.end.0.snap(place.0);
                p.end.1.snap(place.1);
            });
            self.at = Some(place);
        }
        if self.at.is_some() {
            self.at = Some(place);
            for (i, p) in self.parts.iter_mut().enumerate() {
                match i.abs_diff(self.first) {
                    0 => {
                        p.end.0.snap(place.0);
                        p.end.1.snap(place.1);
                    }
                    // (Held, they follow without swinging; let go, they gather and give a little, once.)
                    by => {
                        let (d, b) = if self.held.is_some() { (0.16 + 0.06 * by as f32, 0.) } else { (0.30 + 0.04 * by as f32, 0.28) };
                        p.end.0.go(place.0, d, b);
                        p.end.1.go(place.1, d, b);
                    }
                }
            }
        }
        let steps = (dt / 0.004).ceil().max(1.);
        for _ in 0..steps as usize {
            self.lift.step(dt / steps);
            for p in &mut self.parts {
                p.come.step(dt / steps);
                p.end.0.step(dt / steps);
                p.end.1.step(dt / steps);
            }
        }
        if self.held.is_none() && self.parts.iter().all(|p| p.end.0.still() && p.end.1.still()) {
            self.at = None;
        }
        let mut moving = waits || self.held.is_some() || self.at.is_some();
        for s in std::iter::once(&mut self.lift).chain(self.parts.iter_mut().map(|p| &mut p.come)) {
            if (s.x - s.to).abs() < 0.002 && s.v.abs() < 0.02 {
                s.snap(s.to);
            } else {
                moving = true;
            }
        }
        moving
    }

    pub fn stand(&self, i: usize) -> Stand {
        let Some(p) = self.parts.get(i) else { return Stand::REST };
        let c = p.come.x;
        let (x, y) = self.at.map_or((0., 0.), |at| (soft(p.end.0.x - at.0, BEHIND.0), soft(p.end.1.x - at.1, BEHIND.1)));
        Stand { off: (x, y + (1. - c) * FROM), size: 0.88 + 0.12 * c + 0.012 * self.lift.x, glass: sm(0., 0.55, c), words: sm(0.45, 0.95, c) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1. / 60.;
    const ALL: [What; 4] = [What::Playing, What::Games, What::Figure, What::Pc];

    fn run(l: &mut Life, whats: &[What], at: (f32, f32)) -> f32 {
        let mut t = 0.;
        while l.on(DT, whats, at) {
            t += DT;
            assert!(t < 3., "they never come to rest");
        }
        t
    }

    #[test]
    fn they_come_one_after_another_and_rest() {
        let mut l = Life::new();
        l.on(DT, &ALL, (0., 0.));
        l.come();
        for _ in 0..12 {
            l.on(DT, &ALL, (0., 0.));
        }
        let at = [0, 1, 2, 3].map(|i| l.stand(i).glass);
        assert!(at[0] > at[1] && at[1] > at[2] && at[2] >= at[3], "{at:?}");
        assert!(run(&mut l, &ALL, (0., 0.)) < 1.6);
        assert!((0..4).all(|i| l.stand(i) == Stand::REST));
        assert!(!l.on(DT, &ALL, (500., 0.)), "a frame asked for at rest");
    }

    #[test]
    fn one_that_joins_comes_by_itself() {
        let mut l = Life::new();
        l.come();
        run(&mut l, &ALL[..2], (0., 0.));
        l.on(DT, &ALL[..3], (0., 0.));
        assert_eq!(l.stand(0), Stand::REST);
        assert!(l.stand(2).words == 0.);
        run(&mut l, &ALL[..3], (0., 0.));
        assert_eq!(l.stand(2), Stand::REST);
    }

    #[test]
    fn they_are_gone_before_their_window() {
        let mut l = Life::new();
        l.come();
        run(&mut l, &ALL, (0., 0.));
        l.go();
        for _ in 0..(super::super::GOES.as_secs_f32() / DT) as usize {
            l.on(DT, &ALL, (0., 0.));
        }
        let left = [0, 1, 2, 3].map(|i| l.stand(i).glass);
        assert!(left.iter().all(|g| *g < 0.01), "still seen as their window goes: {left:?}");
    }

    #[test]
    fn the_others_follow_and_never_run_into_each_other() {
        let mut l = Life::new();
        l.come();
        run(&mut l, &ALL, (0., 0.));
        l.hold(1);
        let mut y = 0.;
        for i in 0..90 {
            y += if i < 45 { 1400. * DT } else { -1400. * DT };
            l.on(DT, &ALL, (0., y));
            assert_eq!(l.stand(1).off, (0., 0.), "the one the mouse holds");
            for (a, b) in [(0, 1), (1, 2)] {
                assert!((l.stand(b).off.1 - l.stand(a).off.1).abs() < super::super::GAP, "they touch");
            }
        }
        assert!(l.stand(0).off.1 > 5. && l.stand(2).off.1 > 5.);
        l.let_go();
        run(&mut l, &ALL, (0., y));
        assert!((0..4).all(|i| l.stand(i) == Stand::REST));
    }
}
