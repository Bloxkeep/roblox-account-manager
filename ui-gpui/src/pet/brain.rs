//! What a pet does, alone and with the others: a list of steps (go there, sit down, chew) that is worked through and made up anew when it runs
//! out, over a ground made of the window's foot and the tops of the pills standing on it, and over the shelves above it
//! (world.rs: the tops of the cards the page shows). No window and no pictures in here: it is told the ground, the mouse
//! and the time, and says which drawing shows where.
mod world;

use std::collections::VecDeque;

pub use world::{Found, Place, Seen, World, find, free};

/// How tall the cat stands, and half of what it takes up across.
pub const TALL: f32 = 60.;
const HALF: f32 = 30.;
/// How far its tail reaches from its middle, on whichever side it has it.
const REACH: f32 = 50.;
const PULL: f32 = 1500.;
/// Its two paces, px a second.
const WALK: f32 = 52.;
const RUN: f32 = 205.;
/// The ball's half.
pub const BALL: f32 = 8.4;
/// How long a ball nobody plays with lies about, and how long the light runs.
const BALL_STAYS: f32 = 45.;
/// How long its head spins, and how many answers it has to a click.
const DIZZY: f32 = 2.6;
pub const ANSWERS: usize = 5;
const LIGHT_RUNS: f32 = 25.;
/// The drawings that go round and round (as pet.json has them): one of them going on into the next step goes on.
pub const ROUND: [&str; 12] = ["walk", "run", "sit", "groom", "sleep", "purr", "held", "eat", "carry", "bat", "stare", "beg"];

/// A piece of ground, from the left: where it starts and ends, and how high it lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ledge {
    pub x0: f32,
    pub x1: f32,
    pub y: f32,
}

/// The ground: the foot between `x0` and `x1`, the pills on it (they are in the way: the cat goes over them).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ground {
    pub x0: f32,
    pub x1: f32,
    pub foot: f32,
    pub pills: Vec<Ledge>,
    /// Where on it one may stay, from and to (it would hide words or a button elsewhere); none: anywhere.
    pub rests: Vec<(f32, f32)>,
}

impl Ground {
    /// How high the ground is at `x`: a pill's top, else the foot.
    pub fn at(&self, x: f32) -> f32 {
        self.pills.iter().filter(|p| x > p.x0 - HALF * 0.55 && x < p.x1 + HALF * 0.55).map(|p| p.y).fold(self.foot, f32::min)
    }
    fn keep(&self, x: f32) -> f32 {
        x.clamp(self.x0 + HALF, (self.x1 - HALF).max(self.x0 + HALF))
    }
    /// The nearest place to `x` to stay at: not half before a pill (it would hide the pill's end), nor half off one.
    fn stay(&self, x: f32) -> f32 {
        let x = self.keep(x);
        let rests = |x: f32| self.rests.is_empty() || self.rests.iter().any(|r| x >= r.0 && x <= r.1);
        let ends = self.rests.iter().flat_map(|r| [x.clamp(r.0, r.1), r.0, r.1]);
        std::iter::once(x).chain(ends).map(|x| self.beside_pills(x)).filter(|x| rests(*x)).min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs())).unwrap_or_else(|| self.beside_pills(x))
    }
    /// The nearest place to `x` that is wholly on a pill or clear of it.
    fn beside_pills(&self, x: f32) -> f32 {
        for p in &self.pills {
            for (edge, out) in [(p.x0, -1f32), (p.x1, 1.)] {
                let off = (x - edge) * out;
                if off > -(HALF + 4.) && off < REACH {
                    let (clear, on) = (edge + out * REACH, edge - out * (HALF + 4.));
                    let free = self.keep(clear) == clear && self.at(clear) == self.foot;
                    return if off > 0. && free { clear } else { self.keep(on) };
                }
            }
        }
        x
    }
    /// The next place on the way from `x` to `to` where the ground steps up or down.
    fn step(&self, x: f32, to: f32) -> Option<f32> {
        let way = (to - x).signum();
        self.pills
            .iter()
            .flat_map(|p| [p.x0 - HALF * 0.55, p.x1 + HALF * 0.55])
            .filter(|e| (e - x) * way > 0. && (to - e) * way > 0.)
            .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
    }
}

/// How far off a place to stay it steps aside (more than `walk` takes for being there).
const ASIDE: f32 = 8.;

/// How the body rests between two steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pose {
    Up,
    Sitting,
    Lying,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// To `x` on foot, running or not (it jumps where the ground steps).
    Go(f32, bool),
    /// Off to another place, coming down at `x` there.
    Leap(Place, f32),
    /// After the ball, the light: wherever it is now.
    Chase,
    /// Back to the mouse with the ball.
    Bring,
    /// A drawing played for so long (0: once through), backwards or not.
    Play(&'static str, f32, bool),
    Face(f32),
    Into(Pose),
    /// The ball is taken up, put down; the bowl is emptied.
    Take,
    Put,
    Emptied,
    Slept,
    /// A heart for the other one.
    Glad,
    /// Round to its other side.
    Turn,
}

/// A thing lying or flying about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    /// How far it has turned.
    pub turn: f32,
    pub how: Hold,
    left: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// In the person's hand, waiting to be thrown.
    Hand,
    Free,
    Mouth,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bowl {
    pub x: f32,
    pub y: f32,
    pub full: bool,
    /// How much of it still shows.
    pub fade: f32,
}

/// How a puff goes: up from the head, out from the body at a speed, or round the head from a place on the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Rise,
    Out(f32, f32),
    Round(f32),
}

impl Way {
    /// How long it is seen.
    pub fn lasts(self) -> f32 {
        match self {
            Way::Rise => 1.5,
            Way::Out(..) => 0.85,
            Way::Round(_) => DIZZY,
        }
    }
}

/// What comes off the cat: a heart, a z, a mark, a star, a note, a paw print.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puff {
    pub what: &'static str,
    pub x: f32,
    pub y: f32,
    pub age: f32,
    pub lean: f32,
    pub way: Way,
}

/// The drawing to show: which strip, how far through it (seconds), and mirrored or not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub strip: &'static str,
    pub at: f32,
    pub back: bool,
    pub left: bool,
}

/// How long each strip lasts once through, told by the drawings (pet.json).
/// (Of which kind of pet, by its place in pet.rs' KINDS.)
pub type Lasts = fn(usize, &str) -> f32;

pub struct Cat {
    /// Which of pet.rs' KINDS it is.
    pub kind: usize,
    pub x: f32,
    /// Its feet.
    pub y: f32,
    vx: f32,
    vy: f32,
    air: bool,
    /// What it stands on, and in the air what it means to come down on (a fall: whatever comes first).
    pub on: Place,
    aim: Option<Place>,
    /// Where it could leap to from here: the place, where it comes down there and where it leaps off; how long until it
    /// looks again.
    ways: Vec<(Place, f32, f32)>,
    look_in: f32,
    /// The jump under way was meant (not a fall): the way it leans while it rises.
    left: bool,
    pose: Pose,
    steps: VecDeque<Step>,
    /// Seconds into the drawing shown, and into the present step.
    t: f32,
    into: f32,
    /// A step has just begun: a drawing that plays once starts over, though it is the one shown.
    fresh: bool,
    strip: &'static str,
    back: bool,
    pub held: Option<(f32, f32)>,
    pub ball: Option<Ball>,
    pub bowl: Option<Bowl>,
    pub cushion: Option<(f32, f32, f32)>,
    pub light: Option<(f32, f32, f32)>,
    /// How far beside the light it plays, where several are after it.
    pub aside: f32,
    pub puffs: Vec<Puff>,
    /// 1 rested, 0 worn out: a tired cat sleeps.
    pub rest: f32,
    /// Purring for this long still, and the stroking felt so far.
    purr: f32,
    felt: f32,
    puff_in: f32,
    mouse: Option<(f32, f32)>,
    /// Clicked so many times in a row, how long since the last, the last thing it did at one, and how long it is still
    /// about it (the mouse doesn't stroke it meanwhile).
    pokes: u32,
    since: f32,
    did: usize,
    busy: f32,
    /// The menu is open over it: it stays where it is and looks up.
    pub asked: bool,
    /// Where the others are or are going: it makes its own way to somewhere clear of them.
    others: Vec<(Place, f32)>,
    seed: u32,
    lasts: Lasts,
}

impl Cat {
    pub fn new(x: f32, ground: &Ground, seed: u32, lasts: Lasts) -> Self {
        let x = ground.stay(x);
        Self {
            kind: 0,
            x,
            y: ground.at(x),
            vx: 0.,
            vy: 0.,
            air: false,
            on: None,
            aim: None,
            ways: Vec::new(),
            look_in: 0.,
            left: false,
            pose: Pose::Up,
            steps: VecDeque::new(),
            t: 0.,
            into: 0.,
            fresh: true,
            strip: "sit",
            back: false,
            held: None,
            ball: None,
            bowl: None,
            cushion: None,
            light: None,
            aside: 0.,
            puffs: Vec::new(),
            rest: 0.9,
            purr: 0.,
            felt: 0.,
            puff_in: 0.,
            mouse: None,
            pokes: 0,
            since: 9.,
            did: usize::MAX,
            busy: 0.,
            asked: false,
            others: Vec::new(),
            seed: seed | 1,
            lasts,
        }
    }

    /// Where it is going to stop, or stands.
    fn end(&self) -> f32 {
        self.goes().1
    }

    /// And on what.
    fn goes(&self) -> (Place, f32) {
        let on = self.aim.unwrap_or(self.on);
        let to = self.steps.iter().rev().find_map(|s| match s {
            Step::Go(to, _) => Some((None, *to)),
            Step::Leap(place, to) => Some((Some(*place), *to)),
            _ => None,
        });
        let leaps = self.steps.iter().rev().find_map(|s| if let Step::Leap(place, _) = s { Some(*place) } else { None });
        to.map_or((on, self.x), |(place, to)| (place.or(leaps).unwrap_or(on), to))
    }

    /// How far `x` is from the nearest of the others on the same ground.
    fn alone(&self, x: f32) -> f32 {
        self.others.iter().filter(|o| o.0 == self.on).map(|o| (o.1 - x).abs()).fold(f32::MAX, f32::min)
    }

    /// The place to stay nearest to `x` with `room` between it and the others (the clearest there is, where none has).
    fn clear(&self, x: f32, room: f32, ground: &Ground) -> f32 {
        let mut best = ground.stay(x);
        for i in 0..160 {
            let to = ground.stay(x + (i / 2) as f32 * if i % 2 == 0 { 12. } else { -12. });
            if self.alone(to) >= room {
                return to;
            }
            if self.alone(to) > self.alone(best) {
                best = to;
            }
        }
        best
    }

    fn rnd(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed % 10_000) as f32 / 10_000.
    }

    pub fn look(&self) -> Look {
        let strip = if self.held.is_some() {
            "held"
        } else if self.air {
            if self.vy < 0. { "up" } else { "down" }
        } else {
            self.strip
        };
        Look { strip, at: self.t, back: self.back && !self.air && self.held.is_none(), left: self.left }
    }

    /// Whether a point is on the cat (as it lies or stands).
    pub fn hit(&self, x: f32, y: f32) -> bool {
        let (tall, half) = if self.pose == Pose::Lying && self.held.is_none() { (TALL * 0.55, HALF * 1.05) } else { (TALL, HALF * 0.9) };
        (x - self.x).abs() < half && y < self.y + 2. && y > self.y - tall
    }

    pub fn asleep(&self) -> bool {
        self.strip == "sleep" && !self.air && self.held.is_none()
    }

    /// It moves across the window (else only its drawing changes, a few times a second).
    pub fn on_the_move(&self) -> bool {
        self.air || self.held.is_some() || self.light.is_some() || matches!(self.steps.front(), Some(Step::Go(..) | Step::Leap(..) | Step::Chase | Step::Bring)) || self.ball.is_some_and(|b| b.how != Hold::Free || b.vx != 0. || b.vy != 0.) || self.bowl.is_some_and(|b| b.fade < 1.)
    }

    /// The only way a drawing comes to be shown. (Nothing else starts `t` over while it stands: the drawing before
    /// would show its first frame once more, or none, for a moment.)
    fn show(&mut self, strip: &'static str, back: bool) {
        if self.strip != strip || self.back != back || (self.fresh && !ROUND.contains(&strip)) {
            (self.strip, self.back, self.t) = (strip, back, 0.);
        }
        self.fresh = false;
    }

    /// The next step begins.
    fn next(&mut self) {
        (self.into, self.fresh) = (0., true);
    }

    fn drop_plans(&mut self) {
        self.steps.clear();
        self.next();
        if let Some(b) = self.ball.as_mut().filter(|b| b.how == Hold::Mouth) {
            b.how = Hold::Free;
            (b.vx, b.vy) = (0., 0.);
        }
    }

    fn plan(&mut self, steps: impl IntoIterator<Item = Step>) {
        self.steps.extend(steps);
    }

    fn puff(&mut self, what: &'static str) {
        let (side, lean) = (self.rnd() - 0.5, self.rnd() - 0.5);
        // (Over its head, wherever that is: lying, it is low and well ahead.)
        let (up, ahead) = if self.pose == Pose::Lying { (TALL * 0.8, 20.) } else { (TALL * 0.95, 10.) };
        let ahead = if self.left { -ahead } else { ahead };
        self.puffs.push(Puff { what, x: self.x + ahead + side * 18., y: self.y - up, age: 0., lean, way: Way::Rise });
    }

    /// Several fly out from it, upward and to its sides, the kinds of `what` in turn.
    fn burst(&mut self, what: &[&'static str], n: usize) {
        let tall = if self.pose == Pose::Lying { TALL * 0.35 } else { TALL * 0.55 };
        for i in 0..n {
            let part = (i as f32 + 0.2 + 0.6 * self.rnd()) / n as f32;
            let (at, fast) = (std::f32::consts::PI * (1.04 + 0.92 * part), 250. + 110. * self.rnd());
            let lean = self.rnd() - 0.5;
            let way = Way::Out(at.cos() * fast * 1.15, at.sin() * fast * 0.85);
            self.puffs.push(Puff { what: what[i % what.len()], x: self.x + at.cos() * 16., y: self.y - tall + at.sin() * 12., age: 0., lean, way });
        }
    }

    // ── What the person does ─────────────────────────────────────────────────────────────────────────────────────

    /// The mouse went to a point; `stroking` when it did so over the cat with no button down.
    pub fn mouse_at(&mut self, at: Option<(f32, f32)>) {
        if let (Some(a), Some(b)) = (self.mouse, at)
            && self.held.is_none()
            && !self.air
            && self.busy <= 0.
            && self.hit(b.0, b.1)
        {
            self.felt += (a.0 - b.0).abs() + (a.1 - b.1).abs() * 0.5;
            if self.felt > 70. {
                self.felt = 40.;
                self.stroke();
            }
        }
        self.mouse = at;
        if let (Some(l), Some(m)) = (self.light.as_mut(), at) {
            (l.0, l.1) = m;
        }
        if let (Some(b), Some(m)) = (self.ball.as_mut().filter(|b| b.how == Hold::Hand), at) {
            (b.x, b.y) = m;
        }
        if let (Some(h), Some(m)) = (self.held.as_mut(), at) {
            *h = m;
        }
    }

    /// Stroked, it leaves what it does for it (asleep, or with its mouth full, it only has its hearts).
    fn purrs(&self) -> bool {
        self.strip != "sleep" && !matches!(self.strip, "eat" | "carry")
    }

    fn stroke(&mut self) {
        let was = self.purr > 0.;
        self.purr = 1.3;
        self.rest = (self.rest + 0.01).min(1.);
        if !was && self.purrs() {
            self.drop_plans();
        }
    }

    /// Stroked for a good while (asked for from its menu).
    pub fn pat(&mut self) {
        if self.asleep() {
            self.drop_plans();
            self.show("lie", true);
        }
        self.wake();
        self.stroke();
        self.purr = 3.4;
    }

    /// Lifted by the scruff.
    pub fn lift(&mut self, at: (f32, f32)) {
        self.drop_plans();
        self.wake();
        self.pose = Pose::Up;
        self.purr = 0.;
        self.held = Some(at);
        self.t = 0.;
    }

    /// Let go, with the hand's speed.
    pub fn let_go(&mut self, speed: (f32, f32)) {
        if self.held.take().is_some() {
            (self.vx, self.vy) = (speed.0.clamp(-900., 900.) * 0.6, speed.1.clamp(-700., 700.) * 0.6);
            self.air = true;
            self.aim = None;
            self.t = 0.;
        }
    }

    pub fn feed(&mut self, ground: &Ground) {
        self.wake();
        self.drop_plans();
        // (Ahead of it on the same ground, or behind where there is no room.)
        let way = if self.left { -1. } else { 1. };
        let fits = |x: f32| ground.keep(x) == x && ground.at(x) == ground.at(self.x) && ground.at(x + 14.) == ground.at(x - 14.);
        let x = [way * 95., -way * 95., way * 60., -way * 60., 0.].into_iter().map(|d| self.x + d).find(|x| fits(*x)).unwrap_or_else(|| ground.keep(self.x));
        self.bowl = Some(Bowl { x, y: ground.at(x), full: true, fade: 1. });
        let side = if x > self.x || x == self.x { -1. } else { 1. };
        let stand = ground.keep(x + side * 25.);
        self.get_up();
        self.plan([Step::Go(stand, true), Step::Face(x), Step::Play("eat", 4.6, false), Step::Emptied, Step::Play("lick", 0., false), Step::Into(Pose::Sitting), Step::Play("sit", 4., false)]);
    }

    /// A ball in the person's hand; the cat waits for it to be thrown.
    pub fn give_ball(&mut self, at: (f32, f32)) {
        self.light = None;
        self.wake();
        self.drop_plans();
        self.ball = Some(Ball { x: at.0, y: at.1, vx: 0., vy: 0., turn: 0., how: Hold::Hand, left: BALL_STAYS });
        self.get_up();
        self.plan([Step::Face(at.0), Step::Play("stare", 60., false)]);
    }

    /// Whether a point is on a ball lying about.
    pub fn on_ball(&self, x: f32, y: f32) -> bool {
        self.ball.is_some_and(|b| b.how == Hold::Free && (b.x - x).hypot(b.y - y) < BALL + 7.)
    }

    pub fn throw(&mut self, speed: (f32, f32)) {
        let Some(b) = self.ball.as_mut().filter(|b| b.how == Hold::Hand) else { return };
        b.how = Hold::Free;
        b.left = BALL_STAYS;
        (b.vx, b.vy) = (speed.0.clamp(-1300., 1300.), speed.1.clamp(-1100., 900.));
        self.steps.clear();
        self.plan([Step::Chase]);
    }

    pub fn take_ball_away(&mut self) {
        self.ball = None;
        self.drop_plans();
    }

    pub fn shine(&mut self, at: (f32, f32)) {
        self.wake();
        self.drop_plans();
        self.ball = None;
        self.light = Some((at.0, at.1, LIGHT_RUNS));
        self.get_up();
        self.plan([Step::Chase]);
    }

    pub fn light_out(&mut self) {
        if self.light.take().is_some() {
            self.drop_plans();
            self.plan([Step::Play("lookup", 1.6, false)]);
        }
    }

    pub fn to_bed(&mut self, ground: &Ground) {
        self.drop_plans();
        (self.light, self.ball) = (None, None);
        // (The nearest place the cushion lies flat.)
        let flat = |x: f32| ground.keep(x) == x && ground.at(x - 30.) == ground.at(x) && ground.at(x + 30.) == ground.at(x);
        let x = (0..60).flat_map(|i| [i as f32 * 12., i as f32 * -12.]).map(|d| self.x + d).find(|x| flat(*x)).unwrap_or(self.x);
        self.cushion = Some((x, ground.at(x), 0.));
        if self.asleep() {
            return;
        }
        self.get_up();
        self.plan([Step::Go(x, false), Step::Play("yawn", 0., false), Step::Into(Pose::Lying), Step::Play("sleep", 240., false), Step::Slept]);
    }

    /// Something good happened in the app (a Roblox window came up).
    pub fn cheer(&mut self) {
        if self.held.is_none() && !self.asleep() && self.bowl.is_none() && self.ball.is_none() && self.light.is_none() && !self.asked {
            self.drop_plans();
            self.get_up();
            self.puff("mark");
            self.plan([Step::Play("pounce", 0., false), Step::Play("lookup", 1.4, false)]);
        }
    }

    /// Clicked: it answers at once, each time another way; clicked again and again, its head spins.
    pub fn called(&mut self) {
        self.asked = true;
        self.pokes = if self.since < 0.9 { self.pokes + 1 } else { 1 };
        self.since = 0.;
        if self.held.is_some() {
            return;
        }
        // (Its mouth full, or its feet off the ground, it only shows it.)
        if self.air || matches!(self.strip, "eat") {
            return self.burst(&["heart"], 4);
        }
        if self.puffs.iter().any(|p| matches!(p.way, Way::Round(_))) {
            return self.burst(&["star"], 3);
        }
        self.purr = 0.;
        if self.pose == Pose::Lying {
            self.drop_plans();
            self.cushion = None;
            self.rest = self.rest.max(0.35);
            self.puff("mark");
            self.get_up();
            return;
        }
        if self.pokes >= 6 {
            return self.dizzy();
        }
        // (Its own way first, then any but the last.)
        let n = if self.did == usize::MAX { self.kind % 3 } else { (self.did + 1 + (self.rnd() * (ANSWERS - 1) as f32) as usize % (ANSWERS - 1)) % ANSWERS };
        self.answer(n);
    }

    /// Its head spins, stars going round it.
    pub fn dizzy(&mut self) {
        self.drop_plans();
        (self.pokes, self.busy) = (0, DIZZY);
        self.plan([Step::Into(Pose::Sitting), Step::Play("purr", DIZZY, false)]);
        for i in 0..4 {
            self.puffs.push(Puff { what: "star", x: self.x, y: self.y, age: 0., lean: 0., way: Way::Round(i as f32 / 4.) });
        }
    }

    /// One of its answers to a click: a hop, a paw at the mouse, twice round itself, both paws up, a start.
    pub fn answer(&mut self, n: usize) {
        self.drop_plans();
        (self.did, self.busy, self.pose) = (n, 1.1, Pose::Up);
        let at = self.mouse.map_or(self.x, |m| m.0);
        let up = match n {
            0 => {
                self.burst(&["heart"], 6);
                250.
            }
            1 => {
                self.burst(&["star"], 6);
                self.plan([Step::Face(at), Step::Play("bat", 0., false)]);
                130.
            }
            2 => {
                self.burst(&["note"], 5);
                self.plan([Step::Turn, Step::Turn, Step::Turn, Step::Turn]);
                130.
            }
            3 => {
                self.burst(&["paw", "heart"], 6);
                self.plan([Step::Into(Pose::Sitting), Step::Play("beg", 1.4, false)]);
                130.
            }
            _ => {
                self.puff("mark");
                // (Clear of its head at the top of the hop.)
                if let Some(p) = self.puffs.last_mut() {
                    p.y -= 34.;
                }
                self.burst(&["paw"], 6);
                310.
            }
        };
        self.aim = Some(self.on);
        (self.air, self.vx, self.vy, self.t) = (true, 0., -up, 0.);
    }

    fn wake(&mut self) {
        self.rest = self.rest.max(0.35);
        self.cushion = None;
    }

    fn get_up(&mut self) {
        self.plan([Step::Into(Pose::Up)]);
    }

    // ── Time ─────────────────────────────────────────────────────────────────────────────────────────────────────

    /// `ground`: what it stands on, or in the air what is under it; `floor`: what is under its ball.
    fn tick(&mut self, dt: f32, ground: &Ground, floor: &Ground) {
        let dt = dt.clamp(0., 0.05);
        self.t += dt;
        self.into += dt;
        for p in &mut self.puffs {
            p.age += dt;
        }
        self.puffs.retain(|p| p.age < p.way.lasts());
        self.since += dt;
        self.busy = (self.busy - dt).max(0.);
        self.felt = (self.felt - dt * 40.).max(0.);
        self.things(dt, ground, floor);
        if let Some((x, y)) = self.held {
            // (Hung by the scruff: the feet a cat's height below the hand, swinging after it.)
            let to = (x, y + TALL * 0.78);
            let k = 1. - (-dt * 18.).exp();
            self.x += (to.0 - self.x) * k;
            self.y += (to.1 - self.y) * k;
            return;
        }
        let mut dt = dt;
        if self.air {
            self.fly(dt, ground);
            if self.air {
                return;
            }
            // (Down: what it does next shows at once.)
            dt = 0.;
        }
        self.x = ground.keep(self.x);
        // (The ground went, a pill having left or the window grown: it falls; it rose: it is put on top.)
        let under = ground.at(self.x);
        if under > self.y + 1.5 {
            (self.air, self.vx, self.vy) = (true, 0., 0.);
            self.aim = Some(self.on);
            return;
        }
        self.y = under;
        self.purr = (self.purr - dt).max(0.);
        if self.purr > 0. {
            self.puff_in -= dt;
            if self.puff_in <= 0. {
                self.puff_in = 0.42;
                self.puff("heart");
            }
            if self.purrs() {
                // (Drawn sitting: from its feet or its side it comes to that first.)
                if self.pose == Pose::Sitting || self.do_step(Step::Into(Pose::Sitting), dt, ground) {
                    self.show("purr", false);
                }
                return;
            }
        }
        if self.asleep() {
            self.rest = (self.rest + dt / 150.).min(1.);
            self.puff_in -= dt;
            if self.puff_in <= 0. {
                self.puff_in = 2.6;
                self.puff("zz");
            }
        }
        // (A step done, the next begins in the same moment: what is shown always belongs to a step under way.)
        for _ in 0..12 {
            if self.asked && self.steps.is_empty() {
                if self.pose == Pose::Up && !self.sat() {
                    return;
                }
                return self.show("lookup", false);
            }
            let Some(s) = self.steps.front().copied() else {
                self.make_plans(ground);
                continue;
            };
            if !self.do_step(s, dt, ground) {
                return;
            }
            self.steps.pop_front();
            self.next();
            dt = 0.;
        }
    }

    fn things(&mut self, dt: f32, ground: &Ground, under: &Ground) {
        if let Some(b) = self.bowl.as_mut()
            && !b.full
        {
            b.fade -= dt / 2.5;
            if b.fade <= 0. {
                self.bowl = None;
            }
        }
        if let Some(c) = self.cushion.as_mut() {
            c.2 = (c.2 + dt * 4.).min(1.);
            c.1 = ground.at(c.0);
        }
        if let Some(l) = self.light.as_mut() {
            l.2 -= dt;
            if l.2 <= 0. {
                self.light_out();
            }
        }
        let mouth = (self.x + if self.left { -20. } else { 20. }, self.y - TALL * 0.5);
        if let Some(b) = self.ball.as_mut() {
            match b.how {
                Hold::Mouth => (b.x, b.y) = mouth,
                Hold::Hand => {}
                Hold::Free => {
                    b.left -= dt;
                    let floor = under.at(b.x) - BALL;
                    if b.y < floor - 0.5 || b.vy < 0. {
                        b.vy += PULL * dt;
                        b.y += b.vy * dt;
                        if b.y >= floor && b.vy > 0. {
                            b.y = floor;
                            b.vy = if b.vy > 130. { -b.vy * 0.52 } else { 0. };
                        }
                    } else {
                        // (Down a pill's side, never through it.)
                        b.y = floor;
                        b.vy = if b.vy > 130. { -b.vy * 0.52 } else { 0. };
                        b.vx -= b.vx.signum() * (190. * dt).min(b.vx.abs());
                    }
                    let to = b.x + b.vx * dt;
                    if under.at(to) - BALL < b.y - 6. || to < under.x0 + BALL || to > under.x1 - BALL {
                        b.vx = -b.vx * 0.5;
                    } else {
                        b.x = to;
                    }
                    b.turn += b.vx * dt / BALL;
                    if b.left <= 0. {
                        self.ball = None;
                    }
                }
            }
        }
    }

    fn fly(&mut self, dt: f32, ground: &Ground) {
        let rose = self.vy < 0.;
        self.vy += PULL * dt;
        if rose && self.vy >= 0. {
            self.t = 0.;
        }
        self.y += self.vy * dt;
        // (Beside a pill it isn't over yet, it goes on up along its side.)
        let to = ground.keep(self.x + self.vx * dt);
        if self.vy >= 0. || ground.at(to) >= self.y {
            self.x = to;
        }
        let floor = ground.at(self.x);
        if self.vy > 0. && self.y >= floor {
            let hard = self.vy > 420.;
            (self.y, self.air, self.vx, self.vy) = (floor, false, 0., 0.);
            // (Its drawing in the air was not `strip`: whichever comes now starts.)
            self.strip = "";
            self.next();
            if hard || self.steps.is_empty() {
                self.steps.push_front(Step::Play("land", 0., false));
            }
        }
    }

    /// Off the ground so that it comes down at `to`.
    fn jump(&mut self, to: f32, ground: &Ground) {
        let (rise, apex) = (self.y - ground.at(to), 26f32);
        let up = rise.max(0.) + apex;
        self.vy = -(2. * PULL * up).sqrt();
        let time = -self.vy / PULL + (2. * (up - rise) / PULL).sqrt();
        self.vx = (to - self.x) / time;
        self.left = self.vx < 0.;
        (self.air, self.t) = (true, 0.);
        self.aim = Some(self.on);
    }

    /// On foot toward `to`; true once there.
    fn walk(&mut self, to: f32, run: bool, strip: &'static str, dt: f32, ground: &Ground) -> bool {
        let to = ground.keep(to);
        let far = to - self.x;
        // (A step or two away: there already, not a blink of walking.)
        if far.abs() < if self.strip == strip { 1.5 } else { 1.5 + 0.06 * if run { RUN } else { WALK } } {
            return true;
        }
        let left = far < 0.;
        if left != self.left {
            // (It turns round first.)
            self.show("turn", false);
            if self.t < (self.lasts)(self.kind, "turn") {
                return false;
            }
            self.left = left;
        }
        let v = if run { RUN } else { WALK } * far.signum();
        // (Before the ground steps, a jump over the edge; from a little further, not a blink of walking to it.)
        let off = if run { 34. } else { 20. } + if self.strip == strip { 0. } else { v.abs() * 0.05 };
        if let Some(e) = ground.step(self.x, to)
            && (e - self.x).abs() < off
        {
            self.jump(ground.keep(e + far.signum() * HALF * 0.8), ground);
            return false;
        }
        self.show(strip, false);
        self.x += (v * dt).clamp(-far.abs(), far.abs());
        self.rest = (self.rest - dt / if run { 70. } else { 260. }).max(0.);
        false
    }

    /// It sits down; true once it does.
    fn sat(&mut self) -> bool {
        self.show("sitdown", false);
        if self.t < (self.lasts)(self.kind, "sitdown") {
            return false;
        }
        self.pose = Pose::Sitting;
        self.next();
        true
    }

    fn do_step(&mut self, s: Step, dt: f32, ground: &Ground) -> bool {
        match s {
            // (It gathers itself; off it goes in `live`, which knows how high the place lies.)
            Step::Leap(..) => {
                self.show("crouch", false);
                false
            }
            Step::Go(to, run) => self.walk(to, run, if run { "run" } else { "walk" }, dt, ground),
            Step::Face(x) => {
                if (x - self.x).abs() < 2. || (x < self.x) == self.left {
                    return true;
                }
                self.show("turn", false);
                if self.t < (self.lasts)(self.kind, "turn") {
                    return false;
                }
                self.left = x < self.x;
                true
            }
            // (Drawn sitting: it sits down to it.)
            Step::Play("sit" | "lookup" | "groom" | "yawn", ..) if self.pose == Pose::Up && !self.sat() => false,
            Step::Play(strip, long, back) => {
                self.show(strip, back);
                self.into >= if long > 0. { long } else { (self.lasts)(self.kind, strip) }
            }
            Step::Into(to) => {
                let (strip, back, then) = match (self.pose, to) {
                    (a, b) if a == b => return true,
                    (Pose::Up, _) => ("sitdown", false, Pose::Sitting),
                    (Pose::Sitting, Pose::Up) => ("sitdown", true, Pose::Up),
                    (Pose::Sitting, _) => ("lie", false, Pose::Lying),
                    (Pose::Lying, Pose::Sitting) => ("lie", true, Pose::Sitting),
                    (Pose::Lying, _) => ("wake", false, Pose::Up),
                };
                self.show(strip, back);
                if self.t < (self.lasts)(self.kind, strip) {
                    return false;
                }
                self.pose = then;
                self.next();
                then == to || self.do_step(s, 0., ground)
            }
            Step::Chase => {
                if let Some((x, y, _)) = self.light {
                    let x = ground.keep(x + self.aside);
                    if (x - self.x).abs() > 26. {
                        self.walk(x, true, "run", dt, ground);
                    } else if y < self.y - TALL * 1.1 && y > self.y - 190. {
                        self.show("beg", false);
                    } else {
                        self.show("bat", false);
                    }
                    return false;
                }
                let Some(b) = self.ball.filter(|b| b.how == Hold::Free) else { return true };
                let far = b.x - self.x;
                if far.abs() > 26. {
                    self.walk(b.x, true, "run", dt, ground);
                    return false;
                }
                if b.vy != 0. || b.y < self.y - TALL * 0.6 || b.y > self.y + 12. {
                    self.show("stare", false);
                    return false;
                }
                // (A paw first, now and then, then the leap on it; it comes back with it.)
                let bat = self.rnd() < 0.35 && b.vx.abs() < 60.;
                if bat {
                    if let Some(b) = self.ball.as_mut() {
                        b.vx = if self.left { -240. } else { 240. };
                        b.vy = -150.;
                    }
                    self.steps.extend([Step::Play("bat", 0., false), Step::Chase]);
                } else {
                    if let Some(b) = self.ball.as_mut() {
                        b.vx = 0.;
                    }
                    self.steps.extend([Step::Play("pounce", 0., false), Step::Take, Step::Bring, Step::Play("dropball", 0., false), Step::Put, Step::Play("lookup", 3., false)]);
                }
                true
            }
            Step::Take => {
                if let Some(b) = self.ball.as_mut() {
                    b.how = Hold::Mouth;
                    b.left = BALL_STAYS;
                }
                true
            }
            Step::Bring => {
                let to = self.mouse.map_or(self.x, |m| m.0);
                let near = ground.keep(to + if to > self.x { -40. } else { 40. });
                (near - self.x).abs() < 6. || self.into > 9. || self.walk(near, false, "carry", dt * 1.7, ground)
            }
            Step::Put => {
                let ahead = if self.left { -22. } else { 22. };
                if let Some(b) = self.ball.as_mut() {
                    b.how = Hold::Free;
                    b.x = ground.keep(self.x + ahead);
                    b.y = ground.at(b.x) - BALL;
                    (b.vx, b.vy) = (0., 0.);
                }
                true
            }
            Step::Emptied => {
                if let Some(b) = self.bowl.as_mut() {
                    b.full = false;
                }
                self.rest = (self.rest + 0.25).min(1.);
                true
            }
            Step::Slept => {
                self.cushion = None;
                true
            }
            Step::Glad => {
                self.puff("heart");
                true
            }
            Step::Turn => {
                self.show("turn", false);
                if self.t < (self.lasts)(self.kind, "turn") {
                    return false;
                }
                self.left = !self.left;
                true
            }
        }
    }

    /// Nothing asked of it: what a cat does by itself.
    fn make_plans(&mut self, ground: &Ground) {
        if self.rest < 0.18 {
            return self.plan([Step::Into(Pose::Sitting), Step::Play("yawn", 0., false), Step::Into(Pose::Lying), Step::Play("sleep", 95., false), Step::Slept, Step::Into(Pose::Up)]);
        }
        // (Where it stands it hides words: a step aside first.)
        if !ground.rests.is_empty() && (ground.stay(self.x) - self.x).abs() > ASIDE {
            return self.plan([Step::Into(Pose::Up), Step::Go(ground.stay(self.x), false)]);
        }
        if !self.ways.is_empty() && self.rnd() < 0.45 {
            let ways: Vec<_> = self.ways.iter().copied().filter(|w| !self.others.iter().any(|o| o.0 == w.0 && (o.1 - w.1).abs() < BESIDE)).collect();
            if !ways.is_empty() {
                let (place, to, from) = ways[(self.rnd() * ways.len() as f32) as usize % ways.len()];
                let long = self.rnd();
                return self.plan([Step::Into(Pose::Up), Step::Go(from, false), Step::Face(to), Step::Leap(place, to), Step::Into(Pose::Sitting), Step::Play("sit", 5. + 9. * long, false)]);
            }
        }
        let (r, far, long) = (self.rnd(), self.rnd(), self.rnd());
        let somewhere = self.clear(ground.x0 + (ground.x1 - ground.x0) * far, ROOMY, ground);
        // (Left beside another, by a game or a nap: it goes its own way.)
        if self.alone(self.x) < ROOMY * 0.75 && self.alone(somewhere) > self.alone(self.x) + 20. && r < 0.8 {
            return self.plan([Step::Into(Pose::Up), Step::Go(somewhere, false), Step::Into(Pose::Sitting), Step::Play("sit", 4. + 9. * long, false)]);
        }
        // (The mouse resting close by is worth a look.)
        if let Some((mx, my)) = self.mouse
            && (mx - self.x).abs() < 130.
            && (my - self.y).abs() < 150.
            && r < 0.35
        {
            return self.plan([Step::Into(Pose::Up), Step::Face(mx), Step::Into(Pose::Sitting), Step::Play("lookup", 2.2, false), Step::Play("sit", 2. + 3. * long, false)]);
        }
        match (r * 100.) as u32 {
            0..=33 => self.plan([Step::Into(Pose::Up), Step::Go(somewhere, false), Step::Into(Pose::Sitting), Step::Play("sit", 4. + 9. * long, false)]),
            34..=47 => self.plan([Step::Into(Pose::Up), Step::Play("crouch", 1.1, false), Step::Go(somewhere, true), Step::Play("sit", 0.01, false), Step::Into(Pose::Sitting), Step::Play("sit", 3. + 5. * long, false)]),
            48..=68 => self.plan([Step::Into(Pose::Sitting), Step::Play("sit", 6. + 10. * long, false)]),
            69..=82 => self.plan([Step::Into(Pose::Sitting), Step::Play("groom", 3.6, false), Step::Play("sit", 3. + 4. * long, false)]),
            83..=90 => self.plan([Step::Into(Pose::Sitting), Step::Play("yawn", 0., false), Step::Play("sit", 4., false)]),
            _ => self.plan([Step::Into(Pose::Sitting), Step::Into(Pose::Lying), Step::Play("sleep", 22. + 25. * long, false), Step::Slept, Step::Into(Pose::Up)]),
        }
    }

    /// The window's shape changed (or the app came back): everything stands on the ground it has now.
    pub fn settle(&mut self, ground: &Ground) {
        self.x = ground.keep(self.x);
        if let Some(b) = self.bowl.as_mut() {
            b.x = ground.keep(b.x);
            b.y = ground.at(b.x);
        }
    }
}

// ── Several of them ─────────────────────────────────────────────────────────────────────────────────────────────────
/// How near two of them stand to each other when they mean to (a sitting one reaches about 34 px before its middle and 42
/// behind it), and how near is too near.
const BESIDE: f32 = 86.;
const CROWDED: f32 = 78.;
/// How far from the others each makes its own way.
const ROOMY: f32 = 200.;
/// How long they keep to themselves between two games, from and to.
const ALONE: (f32, f32) = (45., 110.);

impl Cat {
    /// Nobody asks anything of it, it is up or sitting, and what it shows has not only just begun: it may be drawn into
    /// a game.
    fn free(&self) -> bool {
        self.t > 0.2 && self.held.is_none() && !self.air && !self.asked && self.purr <= 0. && self.ball.is_none() && self.light.is_none() && self.bowl.is_none() && self.cushion.is_none() && self.pose != Pose::Lying
    }

    fn going(&self) -> bool {
        matches!(self.steps.front(), Some(Step::Go(..) | Step::Leap(..) | Step::Chase | Step::Bring))
    }

    /// What it was about is dropped for `steps`.
    fn begin(&mut self, steps: impl IntoIterator<Item = Step>) {
        self.drop_plans();
        self.get_up();
        self.plan(steps);
    }
}

/// What the pets do with each other while nobody asks anything of them: greet, race, nap side by side, make off with a
/// ball left lying; and none stands in another.
pub struct Company {
    wait: f32,
    look: f32,
    /// How long a ball has lain there (looked at once a second).
    lying: f32,
}

impl Default for Company {
    fn default() -> Self {
        Self { wait: 20., look: 1., lying: 0. }
    }
}

impl Company {
    pub fn tick(&mut self, cats: &mut [Cat], dt: f32, world: &World) {
        if cats.len() < 2 {
            return;
        }
        self.look -= dt;
        if self.look <= 0. {
            self.look = 1.;
            for i in 0..cats.len() {
                cats[i].others = (0..cats.len()).filter(|j| *j != i).map(|j| cats[j].goes()).collect();
            }
            apart(cats, world);
            self.lying = if cats.iter().any(left_lying) { self.lying + 1. } else { 0. };
            if self.lying > 5. && steal(cats, world) {
                self.lying = 0.;
                self.wait = self.wait.max(8.);
            }
        }
        self.wait -= dt;
        if self.wait > 0. {
            return;
        }
        self.wait = ALONE.0 + (ALONE.1 - ALONE.0) * cats[0].rnd();
        let free: Vec<usize> = (0..cats.len()).filter(|i| cats[*i].free()).collect();
        if free.len() < 2 {
            return;
        }
        let one = (cats[0].rnd() * free.len() as f32) as usize;
        // (With one on the same ground; none there: soon again.)
        let near: Vec<usize> = (0..free.len()).filter(|i| *i != one && cats[free[*i]].on == cats[free[one]].on).collect();
        if near.is_empty() {
            self.wait = 12.;
            return;
        }
        let other = near[(cats[0].rnd() * near.len() as f32) as usize % near.len()];
        let game = cats[0].rnd();
        let ground = &world.level(cats[free[one]].on);
        let Ok([a, b]) = cats.get_disjoint_mut([free[one], free[other]]) else { return };
        match game {
            g if g < 0.35 => greet(a, b, ground),
            g if g < 0.85 => race(a, b, ground),
            _ => nap(a, b, ground),
        }
    }
}

/// The place beside `b` on `a`'s side of it, or on the other where there is no room.
fn beside(a: &Cat, b: &Cat, ground: &Ground) -> f32 {
    let side = if a.x < b.x { -BESIDE } else { BESIDE };
    let x = ground.stay(b.x + side);
    let to = if (x - b.x).abs() < CROWDED { ground.stay(b.x - side) } else { x };
    // (A third one there: as near as there is room.)
    a.clear(to, BESIDE, ground)
}

/// About how long `a` is on its way to `x`.
fn way(a: &Cat, x: f32, run: bool) -> f32 {
    (a.x - x).abs() / if run { RUN } else { WALK } + 1.8
}

fn greet(a: &mut Cat, b: &mut Cat, ground: &Ground) {
    let to = beside(a, b, ground);
    let run = (a.x - to).abs() > 260.;
    let (ax, bx) = (a.x, b.x);
    b.begin([Step::Face(ax), Step::Into(Pose::Sitting), Step::Play("lookup", way(a, to, run), false), Step::Face(to), Step::Glad, Step::Play("sit", 4., false)]);
    a.begin([Step::Go(to, run), Step::Face(bx), Step::Glad, Step::Play("lookup", 2.4, false), Step::Into(Pose::Sitting), Step::Play("sit", 5., false)]);
}

fn race(a: &mut Cat, b: &mut Cat, ground: &Ground) {
    // (Away from the one behind it, or past it where the window ends.)
    let (left, right) = (ground.x0 + HALF, ground.x1 - HALF);
    let to = if (b.x >= a.x && right - b.x > 220.) || b.x - left < 220. { right } else { left };
    let to = ground.stay(b.x + (to - b.x) * (0.6 + 0.4 * b.rnd()));
    let ax = a.x;
    let behind = to - (to - b.x).signum() * BESIDE;
    let bx = b.x;
    b.begin([Step::Face(ax), Step::Play("stare", 0.9, false), Step::Go(to, true), Step::Face(bx), Step::Play("lookup", 2., false), Step::Into(Pose::Sitting), Step::Play("sit", 4., false)]);
    a.begin([Step::Face(bx), Step::Play("crouch", 1.1, false), Step::Go(behind, true), Step::Face(to), Step::Play("pounce", 0., false), Step::Into(Pose::Sitting), Step::Play("sit", 4., false)]);
}

fn nap(a: &mut Cat, b: &mut Cat, ground: &Ground) {
    let to = beside(a, b, ground);
    let sleep = |long| [Step::Into(Pose::Sitting), Step::Play("yawn", 0., false), Step::Into(Pose::Lying), Step::Play("sleep", long, false), Step::Slept, Step::Into(Pose::Up)];
    b.begin(sleep(34.));
    a.begin(std::iter::once(Step::Go(to, false)).chain(sleep(26.)));
}

/// Its ball lies still and nobody is about to take it.
fn left_lying(c: &Cat) -> bool {
    c.ball.is_some_and(|b| b.how == Hold::Free && b.vx == 0. && b.vy == 0. && b.left > 8.) && !c.asked && c.held.is_none() && !c.air && !c.steps.iter().any(|s| matches!(s, Step::Chase | Step::Take))
}

/// A ball lying still is made off with by one that has none, and the one it was with goes after it.
fn steal(cats: &mut [Cat], world: &World) -> bool {
    let Some(from) = cats.iter().position(left_lying) else { return false };
    let Some(thief) = (0..cats.len()).filter(|i| *i != from && cats[*i].free() && cats[*i].on == cats[from].on).min_by(|a, b| (cats[*a].x - cats[from].x).abs().total_cmp(&(cats[*b].x - cats[from].x).abs())) else { return false };
    // (Only where they stand: one lying elsewhere is left to the one it is with.)
    if cats[from].ball.is_some_and(|b| world.under(b.x, b.y) != cats[from].on) {
        return false;
    }
    let ground = &world.level(cats[from].on);
    let Some(ball) = cats[from].ball.take() else { return false };
    let far = if ball.x - ground.x0 > ground.x1 - ball.x { ground.x0 + 80. } else { ground.x1 - 80. };
    let c = &mut cats[thief];
    let wait = way(c, ball.x, true);
    c.begin([Step::Go(ball.x, true), Step::Play("pounce", 0., false), Step::Take, Step::Go(far, true), Step::Play("dropball", 0., false), Step::Put, Step::Into(Pose::Sitting), Step::Play("sit", 5., false)]);
    c.ball = Some(ball);
    let near = far + if far > ball.x { -BESIDE } else { BESIDE };
    cats[from].begin([Step::Face(ball.x), Step::Play("stare", wait, false), Step::Go(near, true), Step::Face(far), Step::Play("lookup", 3., false)]);
    true
}

/// Two that came to rest in the same place, or are about to: the one that can goes where there is room.
fn apart(cats: &mut [Cat], world: &World) {
    for i in 0..cats.len() {
        let (a, x) = (&cats[i], cats[i].end());
        if !a.free() || a.going() || a.alone(x) >= CROWDED {
            continue;
        }
        let to = a.clear(x, BESIDE, &world.level(a.on));
        // (No room anywhere, a narrow window: it stays.)
        if a.alone(to) < a.alone(x) + 6. {
            continue;
        }
        cats[i].begin([Step::Go(to, false), Step::Into(Pose::Sitting), Step::Play("sit", 5., false)]);
        // (The next one sees where this one goes.)
        for j in (0..cats.len()).filter(|j| *j != i) {
            let others = (0..cats.len()).filter(|k| *k != j).map(|k| cats[k].goes()).collect();
            cats[j].others = others;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn lasts(_: usize, _: &str) -> f32 {
        0.7
    }

    fn ground() -> Ground {
        Ground { x0: 74., x1: 1400., foot: 872., pills: vec![Ledge { x0: 92., x1: 495., y: 829. }, Ledge { x0: 1062., x1: 1387., y: 829. }], rests: Vec::new() }
    }

    fn run(c: &mut Cat, g: &Ground, secs: f32, mut each: impl FnMut(&Cat)) {
        for _ in 0..(secs * 60.) as u32 {
            c.live(1. / 60., &World::flat(g));
            each(c);
        }
    }

    #[test]
    fn hours_alone_it_never_leaves_the_ground_or_the_window() {
        let g = ground();
        for seed in 1..12 {
            let mut c = Cat::new(700., &g, seed * 7919, lasts);
            let (mut slept, mut walked, mut on_pill) = (false, false, false);
            run(&mut c, &g, 1800., |c| {
                assert!(c.x >= g.x0 && c.x <= g.x1, "x {}", c.x);
                assert!(c.y <= g.at(c.x) + 0.01, "under the ground at {}: {} > {}", c.x, c.y, g.at(c.x));
                assert!(c.air || (c.y - g.at(c.x)).abs() < 1.6);
                slept |= c.asleep();
                walked |= c.look().strip == "walk";
                on_pill |= !c.air && c.y < 850.;
            });
            assert!(slept && walked && on_pill, "seed {seed}: {slept} {walked} {on_pill}");
        }
    }

    #[test]
    fn it_brings_a_thrown_ball_back_to_the_mouse() {
        let g = ground();
        let mut c = Cat::new(700., &g, 5, lasts);
        c.mouse_at(Some((640., 600.)));
        c.give_ball((640., 600.));
        run(&mut c, &g, 2., |_| {});
        assert_eq!(c.look().strip, "stare");
        c.throw((900., -300.));
        let mut had = false;
        run(&mut c, &g, 30., |c| had |= c.ball.is_some_and(|b| b.how == Hold::Mouth));
        let b = c.ball.expect("the ball is still there");
        assert!(had && b.how == Hold::Free && (b.x - 640.).abs() < 120., "{b:?} {had}");
    }

    #[test]
    fn it_eats_what_it_is_given_wherever_it_stands() {
        let g = ground();
        for x in [110., 300., 480., 520., 700., 1050., 1070., 1390.] {
            let mut c = Cat::new(x, &g, 9, lasts);
            c.feed(&g);
            let mut ate = false;
            run(&mut c, &g, 25., |c| ate |= c.look().strip == "eat");
            assert!(ate && c.bowl.is_none(), "from {x}");
        }
    }

    #[test]
    fn dropped_from_anywhere_it_lands_on_its_feet() {
        let g = ground();
        for x in [80., 300., 500., 700., 1060., 1395.] {
            let mut c = Cat::new(700., &g, 3, lasts);
            c.lift((x, 200.));
            c.mouse_at(Some((x, 210.)));
            run(&mut c, &g, 1., |_| {});
            c.let_go((300., -200.));
            run(&mut c, &g, 3., |_| {});
            assert!(c.held.is_none() && !c.air && (c.y - g.at(c.x)).abs() < 0.1);
        }
    }

    #[test]
    fn stroked_it_purrs_and_stops_after() {
        let g = ground();
        let mut c = Cat::new(700., &g, 3, lasts);
        for i in 0..60 {
            c.mouse_at(Some((700. + if i % 2 == 0 { 12. } else { -12. }, 850.)));
            c.live(1. / 60., &World::flat(&g));
        }
        assert_eq!(c.look().strip, "purr");
        assert!(!c.puffs.is_empty());
        run(&mut c, &g, 3., |_| {});
        assert_ne!(c.look().strip, "purr");
    }

    #[test]
    fn it_runs_after_the_light_until_that_is_out() {
        let g = ground();
        let mut c = Cat::new(300., &g, 3, lasts);
        c.shine((900., 860.));
        run(&mut c, &g, 8., |_| {});
        assert!((c.x - 900.).abs() < 40., "{}", c.x);
        run(&mut c, &g, 20., |_| {});
        assert!(c.light.is_none());
    }

    #[test]
    fn put_to_bed_it_sleeps_on_its_cushion_and_wakes_when_called() {
        let g = ground();
        for x in [100., 495., 700., 1390.] {
            let mut c = Cat::new(x, &g, 3, lasts);
            c.to_bed(&g);
            run(&mut c, &g, 14., |_| {});
            assert!(c.asleep() && c.cushion.is_some_and(|b| (b.0 - c.x).abs() < 5.), "from {x}");
            c.called();
            assert!(c.cushion.is_none());
            run(&mut c, &g, 3., |_| {});
            assert_eq!(c.look().strip, "lookup");
        }
    }

    #[test]
    fn clicked_it_answers_and_then_looks_up() {
        let g = ground();
        for n in 0..ANSWERS {
            let mut c = Cat::new(700., &g, 9, lasts);
            run(&mut c, &g, 2., |_| {});
            let x = c.x;
            c.asked = true;
            c.answer(n);
            assert!(c.air && c.puffs.len() >= 5);
            run(&mut c, &g, 6., |_| {});
            assert_eq!((c.look().strip, c.x, c.y), ("lookup", x, g.at(x)), "answer {n}");
            assert!(c.puffs.is_empty());
        }
    }

    #[test]
    fn clicked_again_and_again_it_never_answers_twice_alike_and_its_head_spins() {
        let g = ground();
        let mut c = Cat::new(700., &g, 5, lasts);
        run(&mut c, &g, 2., |_| {});
        let mut last = usize::MAX;
        for i in 0..5 {
            c.called();
            assert!(c.did < ANSWERS && c.did != last, "click {i}: {} after {last}", c.did);
            last = c.did;
            run(&mut c, &g, 0.6, |_| {});
        }
        c.called();
        assert_eq!(c.puffs.iter().filter(|p| matches!(p.way, Way::Round(_))).count(), 4);
        c.asked = false;
        run(&mut c, &g, 5., |_| {});
        assert!(!c.puffs.iter().any(|p| matches!(p.way, Way::Round(_))));
    }

    #[test]
    fn no_place_to_stay_hides_a_pills_end() {
        let g = ground();
        for x in 74..1400 {
            let to = g.stay(x as f32);
            assert!(to >= g.x0 && to <= g.x1 && g.stay(to) == to, "{x} -> {to}");
            if g.at(to) == g.foot {
                assert!(g.pills.iter().all(|p| to + REACH <= p.x0 || to - REACH >= p.x1), "{x} -> {to}");
            }
        }
    }

    #[test]
    fn a_window_grown_small_keeps_it_inside() {
        let g = ground();
        let mut c = Cat::new(1300., &g, 3, lasts);
        let small = Ground { x0: 74., x1: 520., foot: 480., pills: vec![Ledge { x0: 92., x1: 510., y: 440. }], rests: Vec::new() };
        c.settle(&small);
        run(&mut c, &small, 60., |c| assert!(c.x <= 520. && c.y <= 480.));
    }

    fn several(xs: &[f32], g: &Ground, seed: u32) -> Vec<Cat> {
        xs.iter().enumerate().map(|(i, x)| Cat { kind: i, ..Cat::new(*x, g, seed * 7919 + i as u32 * 104_729, lasts) }).collect()
    }

    fn run_all(cats: &mut [Cat], g: &Ground, secs: f32, mut each: impl FnMut(&[Cat])) {
        let mut company = Company::default();
        let w = World::flat(g);
        for _ in 0..(secs * 60.) as u32 {
            cats.iter_mut().for_each(|c| c.live(1. / 60., &World::flat(g)));
            company.tick(cats, 1. / 60., &w);
            each(cats);
        }
    }

    #[test]
    fn together_for_an_hour_they_play_and_stay_in_the_window() {
        let g = ground();
        let mut cats = several(&[300., 700., 720., 900., 1000., 1200., 1380.], &g, 3);
        let (mut met, mut both_ran, mut crowded, mut longest) = (false, false, 0f32, 0f32);
        run_all(&mut cats, &g, 3600., |cats| {
            for c in cats {
                assert!(c.x >= g.x0 && c.x <= g.x1 && c.y <= g.at(c.x) + 0.01, "{} at {} {}", c.kind, c.x, c.y);
            }
            met |= cats.iter().filter(|c| c.puffs.iter().any(|p| p.what == "heart")).count() >= 2;
            both_ran |= cats.iter().filter(|c| c.look().strip == "run").count() >= 2;
            let still = |c: &Cat| !c.going() && !c.air;
            let close = (0..cats.len()).any(|i| (0..i).any(|j| still(&cats[i]) && still(&cats[j]) && (cats[i].x - cats[j].x).abs() < CROWDED - 2.));
            crowded = if close { crowded + 1. / 60. } else { 0. };
            longest = longest.max(crowded);
        });
        assert!(met && both_ran, "{met} {both_ran}");
        assert!(longest < 8., "one stood in another for {longest} s");
    }

    #[test]
    fn they_keep_to_themselves_more_than_together() {
        for (width, most) in [(1400., 0.15), (900., 0.25)] {
            let g = Ground { x1: width, pills: Vec::new(), ..ground() };
            let (mut near, mut all) = (0u32, 0u32);
            for seed in 1..5 {
                let mut cats = several(&[300., 500., 700.], &g, seed);
                run_all(&mut cats, &g, 3600., |cats| {
                    all += 1;
                    // (Going by each other is not being together.)
                    near += (0..3).any(|i| (0..i).any(|j| !cats[i].going() && !cats[j].going() && (cats[i].x - cats[j].x).abs() < BESIDE + 14.)) as u32;
                });
            }
            assert!((near as f32) < all as f32 * most, "close together {:.0} % of the time, {width} wide", near as f32 / all as f32 * 100.);
        }
    }

    /// (Shown for one frame only, a picture is a blink: the drawing before starting over, or none at all.)
    #[test]
    fn no_drawing_is_shown_for_a_blink() {
        let g = ground();
        let mut seen = std::collections::HashSet::new();
        for seed in 1..5 {
            let mut cats = several(&[300., 700., 1000.], &g, seed);
            let mut runs: Vec<Vec<(&str, bool, bool, u32)>> = vec![Vec::new(); 3];
            let mut n = 0;
            run_all(&mut cats, &g, 1800., |cats| {
                n += 1;
                for (c, runs) in cats.iter().zip(&mut runs) {
                    let l = c.look();
                    seen.insert(l.strip);
                    assert!(!l.strip.is_empty(), "nothing shown at {n}");
                    match runs.last_mut() {
                        Some(r) if (r.0, r.1, r.2) == (l.strip, l.back, l.left) => r.3 += 1,
                        _ => runs.push((l.strip, l.back, l.left, 1)),
                    }
                }
            });
            for w in runs.iter().flat_map(|r| r.windows(3)) {
                assert!(w[1].3 > 2 || matches!(w[1].0, "up" | "down"), "a blink: {w:?}");
            }
        }
        assert!(seen.len() > 12, "{seen:?}");
    }

    /// Whatever the person does to it, whatever it was about.
    #[test]
    fn nothing_asked_of_it_makes_it_blink() {
        let g = ground();
        let asks: [fn(&mut Cat, &Ground); 9] = [
            |c, _| c.pat(),
            |c, g| c.feed(g),
            |c, _| c.give_ball((600., 700.)),
            |c, _| c.shine((900., 860.)),
            |c, g| c.to_bed(g),
            |c, _| c.called(),
            |c, _| c.cheer(),
            |c, _| c.lift((c.x, 700.)),
            |c, _| c.dizzy(),
        ];
        for (i, ask) in asks.iter().enumerate() {
            for after in 0..60 {
                let mut c = Cat::new(700., &g, 77 + after, lasts);
                run(&mut c, &g, after as f32 * 1.7, |_| {});
                ask(&mut c, &g);
                let (mut last, mut shown) = (c.look(), 9);
                run(&mut c, &g, 8., |c| {
                    let l = c.look();
                    assert!(!l.strip.is_empty(), "nothing, ask {i} after {after}");
                    if (l.strip, l.back, l.left) == (last.strip, last.back, last.left) {
                        assert!(l.at >= last.at || ROUND.contains(&l.strip) || shown > 4, "{} starts over, ask {i} after {after}", l.strip);
                        shown += 1;
                    } else {
                        assert!(shown > 2 || matches!(last.strip, "up" | "down"), "a blink of {last:?} before {l:?}, ask {i} after {after}");
                        shown = 1;
                    }
                    last = l;
                });
            }
        }
    }

    #[test]
    fn a_ball_left_lying_is_made_off_with() {
        let g = ground();
        let mut cats = several(&[700., 900.], &g, 5);
        cats[0].mouse_at(Some((640., 600.)));
        cats[0].give_ball((640., 600.));
        cats[0].throw((300., -200.));
        let mut stolen = false;
        run_all(&mut cats, &g, 45., |cats| {
            assert!(cats.iter().filter(|c| c.ball.is_some()).count() <= 1);
            stolen |= cats[1].ball.is_some_and(|b| b.how == Hold::Mouth);
        });
        assert!(stolen);
    }

    #[test]
    fn a_game_never_takes_one_the_person_is_busy_with() {
        let g = ground();
        let mut cats = several(&[700., 800., 900.], &g, 11);
        cats[0].called();
        cats[1].to_bed(&g);
        let x = cats[0].x;
        run_all(&mut cats, &g, 120., |cats| {
            assert_eq!(cats[0].x, x);
            assert!(cats[1].cushion.is_some());
        });
    }
}
