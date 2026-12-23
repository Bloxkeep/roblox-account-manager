// How the mini window's bar comes, goes and is carried (its drawing: strip.rs). It comes as a drop that rises and swells,
// draws out into the bar, and then the faces pop up on it one after another and its words last; it goes the same way
// back. Carried, the glass trails behind the mouse as a drop does and gathers again where it stops, while the faces and
// the words stay still on it. At rest nothing here moves and no frame is asked for.
use std::{collections::HashMap, time::Instant};

use crate::motion::Sp;

/// How far the glass trails at most, along the bar and across it (its window has little room there).
pub const TAIL: (f32, f32) = (38., 9.);
/// When the bar draws out, when the first face pops up and how long after it the next, and when the words come: seconds
/// after the window is asked for (it is seen a frame or two later).
const DRAWN: f32 = 0.15;
const FACES: f32 = 0.27;
const NEXT: f32 = 0.05;
const WORDS: f32 = 0.40;
/// Going: when the bar has gathered enough for the drop to go.
const GATHERED: f32 = 0.10;

/// The bar as it is at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Now {
    /// The drop's size, how far it is drawn out into the bar, how much of the words is there: 0 to 1, a little over
    /// where it bounces.
    pub size: f32,
    pub drawn: f32,
    pub words: f32,
    /// Where the glass trails to, and how far it is lifted (0 to 1).
    pub tail: (f32, f32),
    pub lift: f32,
}

#[cfg(test)]
impl Now {
    pub const REST: Now = Now { size: 1., drawn: 1., words: 1., tail: (0., 0.), lift: 0. };
}

pub struct Life {
    here: bool,
    since: Instant,
    last: Instant,
    size: Sp,
    drawn: Sp,
    words: Sp,
    pops: HashMap<String, Sp>,
    /// The end of the glass, following the window's place on the screen; which place that was last.
    end: (Sp, Sp),
    at: Option<(f32, f32)>,
    lift: Sp,
    held: bool,
}

fn there(s: &Sp) -> bool {
    (s.x - s.to).abs() < 0.002 && s.v.abs() < 0.02
}

/// `x` up to `most`, ever harder to pull.
fn soft(x: f32, most: f32) -> f32 {
    most * (x / most).tanh()
}

impl Life {
    pub fn new() -> Life {
        let now = Instant::now();
        let s = |x| Sp::new(x, 0.4, 0.);
        Life { here: true, since: now, last: now, size: s(0.), drawn: s(0.), words: s(0.), pops: HashMap::new(), end: (s(0.), s(0.)), at: None, lift: s(0.), held: false }
    }

    /// The window is shown: from nothing, or on from where it was as it went.
    pub fn come(&mut self, anew: bool) {
        (self.here, self.since) = (true, Instant::now());
        if anew {
            self.last = self.since;
            for s in [&mut self.size, &mut self.drawn, &mut self.words] {
                s.snap(0.);
            }
            self.pops.clear();
            self.drop_it();
            self.lift.snap(0.);
        }
    }

    pub fn go(&mut self) {
        (self.here, self.since, self.held) = (false, Instant::now(), false);
    }

    pub fn here(&self) -> bool {
        self.here
    }

    /// Taken hold of, and let go.
    pub fn hold(&mut self) {
        self.held = true;
    }
    pub fn held(&self) -> bool {
        self.held
    }
    pub fn let_go(&mut self) {
        self.held = false;
    }

    fn drop_it(&mut self) {
        (self.at, self.held) = (None, false);
    }

    /// Everything where it belongs, at once.
    pub fn settle(&mut self) {
        let to = if self.here { 1. } else { 0. };
        for s in [&mut self.size, &mut self.drawn, &mut self.words] {
            s.snap(to);
        }
        self.pops.values_mut().for_each(|s| s.snap(to));
        self.lift.snap(0.);
        self.at = None;
    }

    /// On to now; whether anything still moves. `place`: where its window is on the screen, asked only while it matters.
    pub fn step(&mut self, faces: &[String], place: impl FnOnce() -> Option<(f32, f32)>) -> bool {
        let now = Instant::now();
        // (Drawn rarely at rest: the time that went by then is nobody's motion.)
        let dt = (now - self.last).as_secs_f32().min(0.05);
        self.last = now;
        self.on(dt, (now - self.since).as_secs_f32(), faces, if self.held || self.at.is_some() { place() } else { None })
    }

    fn on(&mut self, dt: f32, t: f32, faces: &[String], place: Option<(f32, f32)>) -> bool {
        if self.here {
            self.size.go(1., 0.36, 0.34);
            if t > DRAWN || self.drawn.x > 0.05 {
                self.drawn.go(1., 0.46, 0.22);
            }
            if t > WORDS {
                self.words.go(1., 0.34, 0.);
            }
        } else {
            self.words.go(0., 0.14, 0.);
            // (The words are gone before the bar closes over them.)
            if t > 0.05 {
                self.drawn.go(0., 0.24, 0.);
            }
            if t > GATHERED {
                self.size.go(0., 0.26, 0.);
            }
        }
        self.pops.retain(|id, _| faces.contains(id));
        for (i, id) in faces.iter().enumerate() {
            let pop = self.pops.entry(id.clone()).or_insert_with(|| Sp::new(0., 0.36, 0.3));
            if !self.here {
                pop.go(0., 0.16, 0.);
            } else if t > FACES + NEXT * i.min(12) as f32 {
                pop.go(1., 0.38, 0.32);
            }
        }
        self.lift.go(if self.held { 1. } else { 0. }, 0.3, if self.held { 0.2 } else { 0. });
        match (place, self.at) {
            (Some(p), None) => {
                self.end.0.snap(p.0);
                self.end.1.snap(p.1);
                self.at = Some(p);
            }
            (Some(p), Some(_)) => {
                // (Held it follows without ever swinging; let go it runs together and gives a little, once.)
                let (d, b) = if self.held { (0.30, 0.) } else { (0.34, 0.38) };
                self.end.0.go(p.0, d, b);
                self.end.1.go(p.1, d, b);
                self.at = Some(p);
            }
            (None, _) => self.at = None,
        }
        // (In small steps: a stiff spring and a long frame don't get on.)
        let n = (dt / 0.004).ceil().max(1.);
        for _ in 0..n as usize {
            for s in [&mut self.size, &mut self.drawn, &mut self.words, &mut self.lift, &mut self.end.0, &mut self.end.1].into_iter().chain(self.pops.values_mut()) {
                s.step(dt / n);
            }
        }
        let gathered = self.end.0.still() && self.end.1.still();
        if !self.held && gathered {
            self.at = None;
        }
        let mut moving = self.held || self.at.is_some();
        for s in [&mut self.size, &mut self.drawn, &mut self.words, &mut self.lift].into_iter().chain(self.pops.values_mut()) {
            if there(s) {
                s.snap(s.to);
            } else {
                moving = true;
            }
        }
        // (What has not begun yet.)
        moving || (self.here && (self.drawn.to < 1. || self.words.to < 1. || self.pops.values().any(|p| p.to < 1.))) || (!self.here && self.size.to > 0.)
    }

    pub fn now(&self) -> Now {
        let tail = self.at.map_or((0., 0.), |p| (soft(self.end.0.x - p.0, TAIL.0), soft(self.end.1.x - p.1, TAIL.1)));
        Now { size: self.size.x.max(0.), drawn: self.drawn.x.max(0.), words: self.words.x.clamp(0., 1.), tail, lift: self.lift.x.max(0.) }
    }

    /// How much of a face is there.
    pub fn pop(&self, id: &str) -> f32 {
        self.pops.get(id).map_or(1., |s| s.x.max(0.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1. / 60.;

    fn faces(n: usize) -> Vec<String> {
        (0..n).map(|i| i.to_string()).collect()
    }

    /// Runs until nothing moves; how long that took.
    fn run(l: &mut Life, who: &[String]) -> f32 {
        let mut t = 0.;
        while l.on(DT, t, who, None) {
            t += DT;
            assert!(t < 3., "it never comes to rest");
        }
        t
    }

    #[test]
    fn it_comes_whole_and_rests() {
        let mut l = Life::new();
        l.come(true);
        let who = faces(30);
        assert!(run(&mut l, &who) < 2.);
        assert_eq!(l.now(), Now::REST);
        assert!(who.iter().all(|id| l.pop(id) == 1.));
        assert!(!l.on(DT, 9., &who, None), "a frame asked for at rest");
    }

    #[test]
    fn it_is_gone_before_its_window_is_hidden() {
        let who = faces(4);
        let mut l = Life::new();
        run(&mut l, &who);
        l.go();
        let mut t = 0.;
        while t < 0.34 {
            l.on(DT, t, &who, None);
            t += DT;
        }
        assert!(l.now().size < 0.12, "{:?}", l.now());
    }

    #[test]
    fn it_turns_back_where_it_is() {
        let who = faces(4);
        let mut l = Life::new();
        run(&mut l, &who);
        l.go();
        for i in 0..8 {
            l.on(DT, i as f32 * DT, &who, None);
        }
        let was = l.now();
        assert!(was.drawn < 0.9 && was.drawn > 0.);
        l.come(false);
        l.on(DT, 0., &who, None);
        assert!((l.now().drawn - was.drawn).abs() < 0.15, "it jumped");
        run(&mut l, &who);
        assert_eq!(l.now(), Now::REST);
    }

    #[test]
    fn its_glass_trails_behind_and_gathers() {
        let who = faces(3);
        let mut l = Life::new();
        run(&mut l, &who);
        l.hold();
        let mut x = 100.;
        let mut most: f32 = 0.;
        let mut before = 0.;
        for i in 0..40 {
            x += 900. * DT;
            l.on(DT, 9. + i as f32 * DT, &who, Some((x, 50.)));
            let tail = l.now().tail.0;
            assert!(tail <= 0.01 && tail >= -TAIL.0, "{tail}");
            // (At an even pace it only ever grows: no trembling.)
            assert!(tail <= before + 0.05, "it trembles: {before} then {tail}");
            before = tail;
            most = most.max(-tail);
        }
        assert!(most > 20., "hardly there: {most}");
        l.let_go();
        let mut t = 0.;
        while l.on(DT, 12. + t, &who, Some((x, 50.))) {
            t += DT;
            assert!(t < 2.);
        }
        assert_eq!(l.now(), Now::REST);
    }
}
