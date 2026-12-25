//! What happens to the logo on the lock card, a scene of its own for every season: a cat slaps it round, a reindeer's
//! sleigh drops it a present, a bird sits on it… Each plays as soon as the card is there, then now and again.
//!
//! A scene is only a function of the time, so it can be drawn at any moment: its pieces behind the logo (`behind`) and
//! before it (`before`), and how the logo itself stands (`logo`). Where nothing plays, the season's own creature is
//! at rest in its place.
use super::{Card, DrawnOut, Put, string, swing};
use crate::pages::deco::rings_a;
use gpui_kit::{Bounds, px, size};
use std::f32::consts::{PI, TAU};

/// The scenes come round this often, each starting so far into its round.
const ROUND: f32 = 18.;
const FIRST: f32 = 5.;
/// The time a card just shown starts at: its first scene is next (whoever only types a password sees it too).
pub(super) const START: f32 = FIRST - 0.7;

/// How long one pose takes to go over into the next.
const TURNING: f32 = 0.15;

/// The logo's middle and its half on the card (456 wide): its slot is 72 across, 40 under the card's top.
const MID: (f32, f32) = (228., 76.);
const HALF: f32 = 36.;
/// The tops of the title's letters, where what lands beside the logo stands.
const FLOOR: f32 = 138.;

/// A pose's picture, where it is held and by what of it, its scale, and whether it looks the other way.
type Stand = (&'static str, (f32, f32), (f32, f32), f32, bool);

/// How the logo stands: turned, moved, and drawn out across and up (its foot stays where it is).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Logo {
    pub turn: f32,
    pub x: f32,
    pub y: f32,
    pub wide: f32,
    pub tall: f32,
}

impl Default for Logo {
    fn default() -> Self {
        Logo { turn: 0., x: 0., y: 0., wide: 1., tall: 1. }
    }
}

impl Logo {
    /// Pressed down by `k` (its foot stays): as much wider as it is lower.
    fn pressed(k: f32) -> Logo {
        Logo { wide: 1. + 0.6 * k, tall: 1. - k, ..Logo::default() }
    }
}

/// The seconds since the scene's start (negative before it).
fn since(t: f32) -> f32 {
    t.rem_euclid(ROUND) - FIRST
}

/// How far a scene has taken the logo over from its own bobbing, 0..1.
pub(super) fn plays(t: f32) -> f32 {
    // (Before the first one it stands where the opening left it.)
    if t <= FIRST {
        return 1.;
    }
    let u = since(t);
    smooth(part(u, -0.8, 0.)) * (1. - smooth(part(u, 7.5, 8.5)))
}

/// How far through `from`..`to` the moment `u` is, 0..1.
fn part(u: f32, from: f32, to: f32) -> f32 {
    ((u - from) / (to - from)).clamp(0., 1.)
}

fn smooth(k: f32) -> f32 {
    k * k * (3. - 2. * k)
}

/// The poses change at each of `at`: while one goes over into the next, the moment the old one stood at and how far
/// that has got.
fn turning(u: f32, at: &[f32]) -> Option<(f32, f32)> {
    at.iter().find(|&&b| (0. ..TURNING).contains(&(u - b))).map(|&b| (b - 1e-3, (u - b) / TURNING))
}

/// Something that comes flying out of the distance for `comes` seconds, and is off into it from `goes` to `gone`: how
/// large it is, and how solid. (It ended in the open sky at its full size: in a wide window that was in plain sight.)
fn distance(u: f32, comes: f32, goes: f32, gone: f32) -> (f32, f32) {
    let (near, off) = (part(u, 0., comes), part(u, goes, gone));
    ((0.22 + 0.78 * smooth(near)) * (1. - 0.82 * smooth(off)), smooth(part(near, 0., 0.55)) * (1. - smooth(part(off, 0.45, 1.))))
}

fn mix(a: (f32, f32), b: (f32, f32), k: f32) -> (f32, f32) {
    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
}

/// Thrown from `a` to `b`, `high` over the line between them at its middle.
fn arc(a: (f32, f32), b: (f32, f32), high: f32, k: f32) -> (f32, f32) {
    let (x, y) = mix(a, b, k);
    (x, y - high * 4. * k * (1. - k))
}

/// Something struck at `at`: 1 there, swinging to and fro as it dies away.
fn ring(u: f32, at: f32, fast: f32, dies: f32) -> f32 {
    let q = u - at;
    if q < 0. { 0. } else { (-dies * q).exp() * (fast * q).cos() }
}

/// A number 0..1 for the `i`th of many, the same each time.
fn chance(i: usize, s: f32) -> f32 {
    ((i as f32 * 12.9898 + s * 78.233).sin() * 43_758.547).fract().abs()
}

/// (`y`: how far under the window's top edge the card is.)
pub(super) fn logo(key: &str, t: f32, y: f32) -> Logo {
    let u = since(t);
    if key == "midautumn" {
        return lantern_logo(t, y);
    }
    if u < 0. {
        return Logo::default();
    }
    match key {
        "halloween" => cat_logo(u),
        "xmas" => present_logo(u),
        "winter" => snow_logo(u),
        "party" => rocket_logo(u, clears(y)),
        "tet" => lion_logo(u),
        "valentine" => cupid_logo(u),
        "sakura" => bird_logo(u),
        "summer" => ball_logo(u),
        "autumn" => hedgehog_logo(u),
        _ => Logo::default(),
    }
}

impl Card<'_> {
    /// The season's scene, what of it lies behind the logo.
    pub(super) fn behind(&mut self, key: &str) {
        self.scene(key, false);
    }

    /// And what lies before it.
    pub(super) fn before(&mut self, key: &str) {
        self.scene(key, true);
    }

    fn scene(&mut self, key: &str, front: bool) {
        let u = since(self.t);
        match key {
            "halloween" => self.cat(u, front),
            "xmas" => self.sleigh(u, front),
            "winter" => self.penguin(u, front),
            "party" => self.rocket(u, front),
            "tet" => self.lion(u, front),
            "valentine" => self.cupid(u, front),
            "sakura" => self.bird(u, front),
            "summer" => self.heading(u, front),
            "autumn" => self.hedgehog(u, front),
            "midautumn" => {
                if front {
                    self.lantern_string();
                }
                self.carp(u, front);
                if !front {
                    self.lantern();
                }
            }
            _ => {}
        }
    }

    /// What `draw` paints of a creature at the moment `u`: its old pose goes over into the new at each of `at`. Both
    /// are drawn out to the same height on the same foot on the way, so it stretches or crouches from one into the
    /// other, and is not seen twice. `stands`: the pose's picture as `act` takes it.
    fn posed(&mut self, u: f32, at: &[f32], stands: impl Fn(&Card, f32) -> Stand, draw: impl Fn(&mut Card, f32)) {
        let Some((before, k)) = turning(u, at) else { return draw(self, u) };
        let (Some(old), Some(new)) = (self.stood(stands(self, before)), self.stood(stands(self, u))) else { return draw(self, u) };
        let far = smooth(k);
        let (to, tall) = (mix(old.0, new.0, far), old.1 + (new.1 - old.1) * far);
        // (Both are seen for a third of the way only: longer, and it has two heads.)
        for (u, (foot, high), a) in [(before, old, 1. - part(k, 0.5, 0.66)), (u, new, part(k, 0.34, 0.5))] {
            self.drawn_out = DrawnOut { foot, to, tall: tall / high };
            self.faded(smooth(a), |c| draw(c, u));
        }
        self.drawn_out = DrawnOut::default();
    }

    /// The middle of a pose's foot, and how high it is.
    fn stood(&self, (name, at, by, k, flip): Stand) -> Option<((f32, f32), f32)> {
        let p = self.set.get(&(name, flip))?;
        let (wide, high) = (p.of * k, p.of * k * p.h / p.w);
        let side = if flip { -1. } else { 1. };
        (high > 0.).then_some(((at.0 + side * (0.5 - by.0) * wide, at.1 + (1. - by.1) * high), high))
    }

    /// A piece drawn `k` card units to a pixel of its drawing, held by `by` at `at`.
    fn act(&mut self, name: &'static str, at: (f32, f32), by: (f32, f32), k: f32, turn: f32, flip: bool) {
        let Some(of) = self.set.get(&(name, flip)).map(|p| p.of) else { return };
        self.put(name, Put { at, by, wide: of * k, turn, flip });
    }

    /// A piece as `act` draws it, unturned and `thin` of its width: seen as it turns round.
    fn thin(&mut self, name: &'static str, at: (f32, f32), by: (f32, f32), k: f32, thin: f32, flip: bool) {
        let Some(piece) = self.set.get(&(name, flip)) else { return };
        let k = piece.of * k / piece.w;
        let across = if flip { 1. - by.0 } else { by.0 };
        let (x, y) = (at.0 + (0.5 - across) * piece.w * k * thin, at.1 + (0.5 - by.1) * piece.h * k);
        let (wide, tall) = (piece.side * k * thin, piece.side * k);
        let bounds = Bounds::new(self.p.at(x - wide / 2., y - tall / 2.), size(px(wide), px(tall)));
        // (A turn too small to see keeps it off the pixel grid.)
        let _ = self.p.w.paint_turned_image(bounds, 1e-4, piece.pic.clone(), 0);
    }

    /// Where the point `on` of a piece (shares of its drawing) is, the piece drawn as `act` would.
    fn spot(&self, name: &'static str, at: (f32, f32), by: (f32, f32), k: f32, turn: f32, flip: bool, on: (f32, f32)) -> (f32, f32) {
        let Some(p) = self.set.get(&(name, flip)) else { return at };
        let side = if flip { -1. } else { 1. };
        let (dx, dy) = (side * (on.0 - by.0) * p.of * k, (on.1 - by.1) * p.of * p.h / p.w * k);
        let (sin, cos) = turn.sin_cos();
        (at.0 + dx * cos - dy * sin, at.1 + dx * sin + dy * cos)
    }

    /// Bits thrown out from `at`, `q` seconds after (gone after `life`): they fly, slow down and fall.
    fn burst(&mut self, at: (f32, f32), q: f32, life: f32, n: usize, reach: f32, hues: &[u32], paint: fn(&mut Self, (f32, f32), f32, f32, u32, f32)) {
        if !(0. ..life).contains(&q) {
            return;
        }
        let k = q / life;
        // (Each hit has a throw of its own, by the moment it came at.)
        let hit = ((since(self.t) - q) * 10.).round() as usize * 31;
        for i in hit..hit + n {
            let angle = TAU * ((i - hit) as f32 + 1.4 * chance(i, 1.)) / n as f32;
            let far = reach * (0.3 + 0.7 * chance(i, 2.)) * (1. - (1. - k).powi(3));
            let (x, y) = (at.0 + angle.cos() * far, at.1 + angle.sin() * far + reach * 0.9 * k * k);
            let a = ((1. - k) * 3.).min(1.);
            paint(self, (x, y), 2. + 2.6 * chance(i, 3.), k * 7. * (chance(i, 4.) - 0.5) + (i - hit) as f32, hues[i % hues.len()], a);
        }
    }

    /// A small five-pointed star.
    fn star(&mut self, (x, y): (f32, f32), r: f32, turn: f32, hue: u32, a: f32) {
        let pts: Vec<_> = (0..10)
            .map(|i| {
                let (r, v) = (if i % 2 == 0 { r * 1.7 } else { r * 0.75 }, turn + PI * i as f32 / 5.);
                (x + r * v.sin(), y - r * v.cos())
            })
            .collect();
        self.p.shape(&pts, hue, a);
    }

    fn flake(&mut self, (x, y): (f32, f32), r: f32, _: f32, hue: u32, a: f32) {
        self.p.dot(x, y, r * 0.8, hue, a);
    }

    fn heart(&mut self, (x, y): (f32, f32), r: f32, _: f32, hue: u32, a: f32) {
        rings_a::heart_full(&mut self.p, x, y, r * 2. * a, 0., (hue, 0xffa0b6, 0xffedec), a);
    }

    fn bit(&mut self, at: (f32, f32), r: f32, turn: f32, hue: u32, a: f32) {
        self.paper(at, turn, turn * 2.3 + r, hue, a);
    }

    /// A petal of the season's own.
    fn blown(&mut self, name: &'static str, at: (f32, f32), wide: f32, turn: f32) {
        self.put(name, Put { at, by: (0.5, 0.5), wide, turn, flip: false });
    }
}

// Halloween: the cat on the card's top edge leaps down beside the logo, slaps it round, and leaps back.

const CAT: f32 = 0.38;
const LEAPS: f32 = 0.55;
const LANDS: f32 = LEAPS + 0.5;
const RISES: f32 = LANDS + 0.28;
const SLAPS: f32 = RISES + 0.75;
/// The paw meets the logo, which then goes round once.
const HITS: f32 = SLAPS + 0.1;
const SPINS: f32 = 1.15;
const TURNS: f32 = HITS + 1.9;
const BACK: f32 = TURNS + 0.4;
const HOME: f32 = BACK + 0.55;
const SITS: f32 = HOME + 0.25;

/// A pose's picture, where it is held, and its tail's joint and lean.
#[derive(Clone, Copy)]
struct Pose {
    name: &'static str,
    hold: (f32, f32),
    tail: (f32, f32),
    tail_turn: f32,
}
/// (Each as it was drawn: the tail behind it, its lean from hanging straight down.)
const SIT: Pose = Pose { name: "cat-body", hold: (0.6, 1.), tail: (0.88, 0.935), tail_turn: -0.05 };
const CROUCH: Pose = Pose { name: "cat-crouch", hold: (0.548, 0.989), tail: (0.95, 0.619), tail_turn: -2.0 };
const LEAP: Pose = Pose { name: "cat-leap", hold: (0.557, 0.539), tail: (0.774, 0.383), tail_turn: -2.36 };
const SWAT: Pose = Pose { name: "cat-swat", hold: (0.635, 0.993), tail: (0.896, 0.909), tail_turn: -1.83 };
/// The arm's shoulder on the slapping pose, and where the arm is held.
const SHOULDER: (f32, f32) = (0.631, 0.648);
const ARM: (f32, f32) = (0.883, 0.486);

fn cat_logo(u: f32) -> Logo {
    let k = (u - HITS) / SPINS;
    if !(0. ..1.).contains(&k) {
        return Logo::default();
    }
    // Slapped down on its right side: round once, fast at first, a little past upright and back.
    let round = 1. - (1. - k).powi(3) * (1. + 1.1 * k * (TAU * 0.75 * k).cos());
    Logo { turn: TAU * round, x: -7. * (-5. * k).exp() * (k * 14.).cos(), ..Logo::default() }
}

impl Card<'_> {
    fn cat(&mut self, u: f32, front: bool) {
        let g = self.grown(1);
        let small = self.room();
        let (seat, floor) = ((self.w - 70., 6.), (MID.0 + HALF + 55. * small, FLOOR));
        // Through the air: leaning the way it goes, held by its middle.
        let air = |from: (f32, f32), to: (f32, f32), k: f32, high: f32, side: f32| {
            let (x, y) = arc(from, to, high * small, k);
            // (Down: its nose sinks; back up: it rises, and levels out.)
            let lean = if side > 0. { (0.42 - k) * 1.1 } else { -0.7 * (1. - k) - 0.32 * k };
            (LEAP, (x, y - 34. * small), lean, side < 0.)
        };
        let sits = (SIT, seat, 0.012 * swing(self.t, 1.), false);
        let stands = |u: f32| match u {
            u if u < 0. => sits,
            u if u < LEAPS => (CROUCH, (seat.0 - 6., seat.1 + 2.5 * (part(u, 0., LEAPS) * TAU).sin().abs()), 0., false),
            u if u < LANDS => air(seat, floor, part(u, LEAPS, LANDS), 46., 1.),
            u if u < RISES => (CROUCH, (floor.0, floor.1 + 4. * (1. - part(u, LANDS, RISES))), 0., false),
            u if u < TURNS => {
                // Leaning back before the slap, into it, and up again.
                let lean = 0.08 * part(u, RISES, SLAPS) - 0.2 * part(u, SLAPS, HITS) + 0.12 * part(u, HITS + 0.2, HITS + 0.8);
                (SWAT, floor, lean, false)
            }
            u if u < BACK => (CROUCH, (floor.0, floor.1 + 2.5 * (part(u, TURNS, BACK) * PI).sin()), 0., true),
            u if u < HOME => air(floor, seat, part(u, BACK, HOME), 62., -1.),
            u if u < SITS => (CROUCH, (seat.0 - 6., seat.1 + 3. * (1. - part(u, HOME, SITS))), 0., true),
            _ => sits,
        };
        let k = CAT * g * small;
        if front {
            if (RISES..TURNS + TURNING).contains(&u) {
                let solid = smooth(part(u, RISES, RISES + TURNING)) * (1. - smooth(part(u, TURNS, TURNS + TURNING)));
                let (pose, at, turn, back) = stands(u.min(TURNS - 1e-3));
                // The arm goes up, comes down on the logo, stays on a moment, and rests.
                let up = 1.25 * smooth(part(u, RISES, SLAPS - 0.15));
                let down = 1.3 * part(u, SLAPS, HITS).powi(2);
                let arm = up - down - 0.4 * smooth(part(u, HITS, HITS + 0.35));
                let shoulder = self.spot(pose.name, at, pose.hold, k, turn, back, SHOULDER);
                self.faded(solid, |c| c.act("cat-arm", shoulder, ARM, k, turn + arm, false));
                self.burst((MID.0 + HALF - 6., MID.1 - 16.), u - HITS, 0.5, 7, 30., &[0xffe27a, 0xffffff], Self::star);
            }
            return;
        }
        self.posed(u, &[0., LEAPS, LANDS, RISES, TURNS, BACK, HOME, SITS], |_, u| {
            let (pose, at, _, back) = stands(u);
            (pose.name, at, pose.hold, k, back)
        }, |c, u| {
            let (pose, at, turn, back) = stands(u);
            let side = if back { -1. } else { 1. };
            let wag = 0.2 * swing(c.t * if pose.name == "cat-swat" { 2.6 } else { 1.3 }, 0.);
            let joint = c.spot(pose.name, at, pose.hold, k, turn, back, pose.tail);
            c.act("cat-tail", joint, (0.265, 0.063), k * 0.94, side * (pose.tail_turn + wag) + turn, back);
            c.act(pose.name, at, pose.hold, k, turn, back);
        });
    }
}

// Christmas: a reindeer's sleigh flies over and drops the logo a present.

const DROPS: f32 = 1.55;
const KNOCKS: f32 = DROPS + 0.5;
const SETTLES: f32 = KNOCKS + 0.55;
const OPENS: f32 = SETTLES + 0.55;
const PACKED: f32 = OPENS + 2.6;
const SLEIGH: f32 = 0.42;
/// The sleigh turns for the horizon, and is a speck there.
const HEADS_OFF: f32 = 2.1;
const SPECK: f32 = 4.;
const REINS_SLEIGH: (f32, f32) = (0.082, 0.622);
const REINS_DEER: (f32, f32) = (0.824, 0.651);
/// The far legs first, each with where in the gallop it is.
const DEER_LEGS: [((f32, f32), f32); 4] = [((0.770, 0.866), 0.9), ((0.567, 0.877), 3.3), ((0.838, 0.866), 0.), ((0.499, 0.877), 2.4)];
const DEER_LEG: (f32, f32) = (0.505, 0.156);
const LID_ON_BOX: (f32, f32) = (0.5, 0.39);

fn present_logo(u: f32) -> Logo {
    let knock = 0.24 * ring(u, KNOCKS, 15., 5.).max(-0.08);
    // It hops for joy when the lid flies.
    let q = part(u, OPENS + 0.15, OPENS + 1.25);
    let hop = if q > 0. && q < 1. { (q * TAU).sin().abs() } else { 0. };
    Logo { y: -11. * hop, turn: 0., ..Logo::pressed(knock) }
}

impl Card<'_> {
    fn sleigh(&mut self, u: f32, front: bool) {
        if !(0. ..PACKED).contains(&u) || !front {
            return;
        }
        let (w, room) = (self.w, self.room());
        let from = self.comes_in(w + 190., 109. * room);
        let (near, solid) = distance(u, 1.2, HEADS_OFF, SPECK);
        let k = SLEIGH * room * near;
        let path = |u: f32| {
            let q = u / 3.1;
            // (From nearer in a narrow window, and at the same place by the time it drops the present.)
            let nearer = (w + 190. - from) * (1. - u / DROPS).clamp(0., 1.);
            (w + 190. - (w + 520.) * q - nearer, -34. * room - 40. * (2. * room - 1.).max(0.) * (q.min(1.) * PI).sin() - 60. * room * (1. - part(u, 0., 1.2)).powi(2) - 150. * room * part(u, HEADS_OFF, SPECK).powi(2))
        };
        if u >= DROPS {
            self.present(u, path(DROPS));
        }
        if u < SPECK {
            self.faded(solid, |c| {
                let (at, next) = (path(u), path(u + 0.05));
                let lean = ((next.1 - at.1) / (next.0 - at.0)).atan() + 0.03 * (u * 9.).sin();
                // The deer runs a little ahead, the reins between them.
                let (sin, cos) = lean.sin_cos();
                let deer = (at.0 - 34. * k * 2. * cos, at.1 - 34. * k * 2. * sin + 1.5 * (u * 11.).sin());
                let (from, to) = ((at.0, at.1), deer);
                c.p.line(&[from, (0.5 * (from.0 + to.0), 0.5 * (from.1 + to.1) + 3. * near), to], 1.4 * near, 0x8a4a22, 1.);
                for (joint, phase) in DEER_LEGS {
                    let hip = c.spot("reindeer", deer, REINS_DEER, k, lean, false, joint);
                    c.act("reindeer-leg", hip, DEER_LEG, k, lean + 0.5 * (u * 11. + phase).sin(), false);
                }
                c.act("reindeer", deer, REINS_DEER, k, lean, false);
                c.act("sleigh", at, REINS_SLEIGH, k, lean + 0.03 * (u * 7.).sin(), false);
                // Sparkles trail behind it.
                for i in 0..16 {
                    let ago = i as f32 * 0.045 + 0.24;
                    if u > ago {
                        let (x, y) = path(u - ago);
                        let a = (1. - i as f32 / 16.) * (0.6 + 0.4 * (u * 17. + i as f32 * 2.).sin());
                        c.star((x + 9. * near * (chance(i, 5.) - 0.5), y + 14. * near * (chance(i, 6.) - 0.3) + 10. * ago), 1.7 * near.max(0.5), u * 2. + i as f32, 0xffe9a8, a);
                    }
                }
            });
        }
    }

    /// The present, let go of behind the sleigh: down on the logo's head, off it, and beside it.
    fn present(&mut self, u: f32, drop: (f32, f32)) {
        let box_ = 0.4;
        let hit = (MID.0 + 8., MID.1 - HALF + 3.);
        let rest = (MID.0 + HALF + 30., FLOOR - 6.);
        let (at, turn) = if u < KNOCKS {
            let q = part(u, DROPS, KNOCKS);
            ((drop.0 + 60. * self.room() + (hit.0 - drop.0 - 60. * self.room()) * q, drop.1 + (hit.1 - drop.1) * q * q), -0.5 * (1. - q))
        } else {
            let q = part(u, KNOCKS, SETTLES);
            let hop = 5. * (part(u, SETTLES, SETTLES + 0.25) * PI).sin();
            let (x, y) = arc(hit, rest, 34., q);
            ((x, y - hop), 0.5 * (q * PI).sin())
        };
        let fade = 1. - smooth(part(u, PACKED - 0.55, PACKED));
        let shut = u < OPENS;
        let rattle = if shut { 0.09 * (u * 40.).sin() * part(u, SETTLES + 0.25, OPENS) } else { 0. };
        self.faded((fade * 2.).min(1.), |c| c.act("present-box", at, (0.5, 1.), box_ * (0.4 + 0.6 * fade), turn + rattle, false));
        let lid = self.spot("present-box", at, (0.5, 1.), box_ * fade, turn + rattle, false, LID_ON_BOX);
        if shut {
            self.act("present-lid", lid, (0.5, 1.), box_, turn + rattle, false);
        } else {
            let q = part(u, OPENS, OPENS + 0.9);
            let (x, y) = arc(lid, (lid.0 + 62., lid.1 + 18.), 62., q);
            self.faded(1. - smooth(part(q, 0.6, 1.)), |c| c.act("present-lid", (x, y), (0.5, 1.), box_ * (1. - 0.4 * part(q, 0.6, 1.)), 1.1 * q, false));
            self.p.glow(lid.0, lid.1, 44., 0xffe08a, 0.8 * (1. - part(u, OPENS, OPENS + 1.4)));
            self.burst(lid, u - OPENS, 1.5, 18, 74., &[0xffd257, 0xff6f7c, 0x7fe8b0, 0xffffff], Self::star);
        }
    }
}

// Winter: the penguin slides over on its belly, throws a snowball, and the logo shakes itself free of the snow.

const PENGUIN: f32 = 0.31;
const STOPS: f32 = 1.05;
const AIMS: f32 = STOPS + 0.85;
const THROWS: f32 = AIMS + 0.14;
const SPLATS: f32 = THROWS + 0.34;
const SHAKES: f32 = SPLATS + 1.25;
const CLEAN: f32 = SHAKES + 0.45;
const LEAVES: f32 = CLEAN + 1.5;
const RESTS: f32 = LEAVES + 1.;
const PENGUIN_FEET: (f32, f32) = (0.52, 0.99);
const FLIPPER_ON: (f32, f32) = (0.793, 0.699);
const FLIPPER: (f32, f32) = (0.32, 0.17);

/// The penguin's flipper: back and up, over its head as it throws, down in front; then it claps.
fn flipper(u: f32, t: f32) -> f32 {
    match u {
        u if (STOPS + 0.25..AIMS).contains(&u) => -2.3 * smooth(part(u, STOPS + 0.25, AIMS - 0.15)),
        u if (AIMS..SPLATS).contains(&u) => -2.3 - 2.2 * part(u, AIMS, THROWS + 0.12),
        u if (SPLATS..CLEAN).contains(&u) => 1.78 - 1.6 * smooth(part(u, SPLATS + 0.2, SPLATS + 0.6)),
        u if (CLEAN..LEAVES).contains(&u) => 1.3 + 0.27 * (u * 24.).sin(),
        _ => 0.12 + 0.1 * swing(t, 1.),
    }
}

fn snow_logo(u: f32) -> Logo {
    let knock = 7. * ring(u, SPLATS, 17., 6.);
    // It shivers under the snow, then shakes it off hard.
    let cold = if (SPLATS + 0.35..SHAKES).contains(&u) { 1.1 * (u * 74.).sin() } else { 0. };
    let q = part(u, SHAKES, CLEAN + 0.2);
    let hard = if q > 0. && q < 1. { (q * PI).sin() * (u * 46.).sin() } else { 0. };
    Logo { x: -knock + cold + 3.5 * hard, turn: 0.16 * hard - 0.05 * ring(u, SPLATS, 17., 6.), ..Logo::default() }
}

impl Card<'_> {
    fn penguin(&mut self, u: f32, front: bool) {
        let g = self.grown(1);
        let k = PENGUIN * self.room() * g;
        let (seat, near) = ((self.w - 74., 4.), (MID.0 + HALF + 58., 4.));
        if front {
            // In the flipper, till it is over the head.
            let hand = |u: f32| {
                let (x, y) = self.spot("penguin", near, PENGUIN_FEET, k, 0., false, FLIPPER_ON);
                let turn = flipper(u, self.t);
                (x - 66. * k * turn.sin(), y + 66. * k * turn.cos())
            };
            let hit = (MID.0 + 12., MID.1 - HALF + 1.);
            if (STOPS + 0.25..SPLATS).contains(&u) {
                let at = if u < THROWS { hand(u) } else { arc(hand(THROWS), hit, 14., part(u, THROWS, SPLATS)) };
                self.act("snowball", at, (0.5, 0.5), 0.42 * part(u, STOPS + 0.25, STOPS + 0.5), u * 9., false);
            }
            self.burst(hit, u - SPLATS, 0.7, 16, 46., &[0xffffff, 0xdcecff], Self::flake);
            // The snow on the logo's head: it sits there until it is shaken off.
            if (SPLATS..CLEAN).contains(&u) {
                let l = logo("winter", self.t, 0.);
                let pop = 1. + 0.18 * ring(u, SPLATS, 20., 9.);
                let off = part(u, SHAKES, CLEAN);
                self.act("snow-cap", (MID.0 + l.x - 46. * off, MID.1 - HALF + l.y + 70. * off * off), (0.5, 0.526), 0.37 * pop * (1. - part(off, 0.6, 1.)), l.turn - 0.7 * off, false);
            }
            self.burst((MID.0, MID.1 - HALF), u - SHAKES - 0.12, 1., 26, 78., &[0xffffff, 0xdcecff, 0xf4f9ff], Self::flake);
            return;
        }
        let sliding = |q: f32, from: f32, to: f32| from + (to - from) * (1. - (1. - q).powi(3));
        let goes = |u: f32| match u {
            u if (0.25..STOPS).contains(&u) => (sliding(part(u, 0.25, STOPS), seat.0, near.0), true, false),
            u if (STOPS..LEAVES).contains(&u) => (near.0, false, false),
            u if (LEAVES..RESTS).contains(&u) => (sliding(part(u, LEAVES, RESTS), near.0, seat.0), true, true),
            _ => (seat.0, false, false),
        };
        self.posed(u, &[0.25, STOPS, LEAVES, RESTS], |_, u| {
            let (x, slides, back) = goes(u);
            if slides { ("penguin-slide", (x, seat.1), (0.51, 0.98), k, back) } else { ("penguin", (x, seat.1), PENGUIN_FEET, k, false) }
        }, |c, u| {
            let clap = (CLEAN..LEAVES).contains(&u);
            let (x, slides, back) = goes(u);
            if slides {
                c.act("penguin-slide", (x, seat.1), (0.51, 0.98), k, 0.03 * (u * 21.).sin(), back);
                return;
            }
            let hop = if clap { 6. * (u * 8.).sin().abs() } else { 0. };
            let lean = if (AIMS..SPLATS).contains(&u) { -0.14 * part(u, AIMS, THROWS) } else { 0.03 * swing(c.t, 0.) } + 0.08 * (part(u, STOPS + 0.3, AIMS) * PI).sin();
            let at = (x, seat.1 - hop);
            c.act("penguin", at, PENGUIN_FEET, k, lean, false);
            let joint = c.spot("penguin", at, PENGUIN_FEET, k, lean, false, FLIPPER_ON);
            c.act("penguin-flipper", joint, FLIPPER, k, lean + flipper(u, c.t), false);
        });
    }
}

// New Year: the logo gathers itself, goes up as a rocket, bursts into fireworks, and comes down again.

const LIFTS: f32 = 1.1;
const GONE: f32 = LIFTS + 0.55;
const BOOM: f32 = GONE + 0.25;
const FALLS: f32 = BOOM + 1.35;
const DOWN: f32 = FALLS + 0.55;

/// How high the logo goes to be out of the window with its flame, the card `y` under the window's top edge.
fn clears(y: f32) -> f32 {
    (y + 250.).max(330.)
}

fn rocket_logo(u: f32, high: f32) -> Logo {
    match u {
        u if u < LIFTS => {
            let q = part(u, 0., LIFTS);
            let press = 0.2 * smooth(part(u, 0.25, LIFTS - 0.12)) - 0.3 * part(u, LIFTS - 0.12, LIFTS);
            Logo { x: 1.8 * q * (u * 80.).sin(), ..Logo::pressed(press) }
        }
        u if u < GONE => Logo { y: -high * part(u, LIFTS, GONE).powi(2), ..Logo::pressed(-0.12) },
        u if u < FALLS => Logo { y: -high * 4., ..Logo::default() },
        u if u < DOWN => Logo { y: -high * (1. - part(u, FALLS, DOWN).powi(2)), ..Logo::pressed(-0.08) },
        // Down it bounces, lower each time, pressed flat as it lands.
        u => {
            let mut q = u - DOWN;
            let (mut high, mut long) = (34., 0.44);
            for _ in 0..3 {
                if q < long {
                    let k = q / long;
                    let flat = 0.26 * (high / 34.) * (1. - (k * 7.).min(1.));
                    return Logo { y: -high * 4. * k * (1. - k), ..Logo::pressed(flat) };
                }
                q -= long;
                high *= 0.36;
                long *= 0.62;
            }
            Logo::pressed(0.06 * (-9. * q).exp() * (q * 30.).cos())
        }
    }
}

impl Card<'_> {
    fn rocket(&mut self, u: f32, front: bool) {
        if !(0. ..DOWN + 1.).contains(&u) {
            return;
        }
        let foot = MID.1 + HALF;
        if !front {
            // Its flame, from the first sparks to the trail it leaves.
            if u < GONE {
                let l = rocket_logo(u, clears(f32::from(self.p.o.y)));
                let (y, power) = (foot + l.y, if u < LIFTS { 0.35 * part(u, 0.2, LIFTS) } else { 1. });
                let flick = 0.85 + 0.15 * (u * 61.).sin();
                self.p.glow(MID.0, y + 14. * power, 60. * power + 16., 0xff9a3c, 0.75 * power);
                for (wide, long, hue) in [(15., 74., 0xff7a2cu32), (10., 52., 0xffc24a), (5., 30., 0xfff3c4)] {
                    // A tongue: round under the logo, drawn out to its tip, which licks about.
                    let (wide, long) = (wide * (0.5 + 0.5 * power), long * power * flick);
                    let half = |v: f32, side: f32| {
                        let lick = 5. * power * v * v * (u * 47. + long).sin();
                        (MID.0 + side * wide * (1. - v).powf(0.8) * (1. + 1.1 * v) * (v * 9.).min(1.).sqrt() + lick, y - 4. + v * long)
                    };
                    let edge: Vec<_> = (0..=12).map(|i| half(i as f32 / 12., -1.)).chain((0..12).rev().map(|i| half(i as f32 / 12., 1.))).collect();
                    self.p.shape(&edge, hue, 0.95);
                }
                for i in 0..18 {
                    let q = (u * 2.6 + chance(i, 1.)).fract();
                    let a = (1. - q) * (0.3 + 0.7 * power);
                    self.p.dot(MID.0 + (chance(i, 2.) - 0.5) * (26. + 70. * q), y + 6. + 46. * q, 2.2 * (1. - q) + 0.6, 0xffd98a, a);
                }
            }
            // The smoke it stood on rolls away.
            let q = u - LIFTS + 0.1;
            if (0. ..1.1).contains(&q) {
                for i in 0..10 {
                    let side = if i % 2 == 0 { -1. } else { 1. };
                    let far = (14. + 58. * chance(i, 7.)) * (1. - (1. - q / 1.1).powi(3));
                    self.p.glow(MID.0 + side * far, foot + 1. - 9. * q * chance(i, 8.), 16. + 22. * q, 0xe9dff5, 0.5 * (1. - q / 1.1));
                }
            }
            return;
        }
        // High over the card it bursts, thrice.
        let top = -46. * self.room();
        for (i, (x, y, after, r, hue)) in [(0., top, 0., 128., 0xffd257u32), (-92., top + 34., 0.28, 84., 0xff7aa8), (96., top + 28., 0.46, 92., 0x7cc8ff)].into_iter().enumerate() {
            let q = (u - BOOM - after) / 1.5;
            if (0. ..1.).contains(&q) {
                self.firework((MID.0 + x, y), q, r, hue, i as f32 * 1.7);
            }
        }
        if u > DOWN {
            for side in [-1., 1.] {
                self.burst((MID.0 + side * 26., foot), u - DOWN, 0.55, 6, 26., &[0xe9dff5], Self::flake);
            }
        }
    }
}

// Lunar New Year: a festival lion trots along the card's edge and snaps up the red envelope the logo throws it.

const LION: f32 = 0.267;
const ARRIVES: f32 = 1.9;
const TOSSES: f32 = ARRIVES + 0.55;
const SNAPS: f32 = TOSSES + 0.5;
const TROTS: f32 = SNAPS + 1.7;
const PASSED: f32 = TROTS + 2.1;
const CLIMBS: f32 = 0.5;
const LION_HEAD: (f32, f32) = (0.717, 0.742);
const LION_HINGE: (f32, f32) = (0.676, 0.804);
const LION_JAW: (f32, f32) = (0.921, 0.214);
const LION_LIDS: (f32, f32) = (0.404, 0.543);
const LION_BODY: (f32, f32) = (0.398, 1.);
const LION_NECK: (f32, f32) = (0.184, 0.513);
/// The far legs first, each with where in the trot it is.
const LION_LEGS: [((f32, f32), f32); 4] = [((0.643, 0.703), 0.), ((0.269, 0.703), PI), ((0.530, 0.703), PI), ((0.150, 0.703), 0.)];
const LION_LEG: (f32, f32) = (0.599, 0.186);

fn lion_logo(u: f32) -> Logo {
    // It bobs with the drum, ducks, and throws.
    let drum = if u < PASSED { 1.8 * (u * 6.4).sin().abs() } else { 0. };
    let press = 0.16 * smooth(part(u, TOSSES - 0.3, TOSSES - 0.06)) * (1. - part(u, TOSSES - 0.06, TOSSES + 0.04)) - 0.1 * ring(u, TOSSES, 16., 7.);
    Logo { y: -drum * (1. - part(u, TROTS, PASSED)), ..Logo::pressed(press) }
}

/// How far the envelope is on its way when it passes the lion's lips: from there it is behind the upper jaw.
const INTO: f32 = 0.74;

impl Card<'_> {
    fn tossed(&mut self, at: (f32, f32), q: f32) {
        self.put("envelope", Put { at, by: (0.5, 0.5), wide: 27. - 5. * q, turn: 5.4 * q, flip: false });
    }

    fn lion(&mut self, u: f32, front: bool) {
        if !(0. ..PASSED).contains(&u) {
            return;
        }
        // It climbs over the card's top edge at one end, and goes down behind it at the other.
        let (from, to) = (self.w - 62., 62.);
        let climbs = part(u, 0., CLIMBS);
        let under = 150. * self.room() * (1. - (1. + 2.2 * (climbs - 1.).powi(3) + 1.2 * (climbs - 1.).powi(2)) + smooth(part(u, PASSED - CLIMBS, PASSED)));
        let k = LION * self.room();
        let stands = MID.0 + 86. * self.room();
        let (x, trots) = match u {
            u if u < ARRIVES => (from + (stands - from) * (1. - (1. - part(u, CLIMBS * 0.7, ARRIVES)).powf(1.4)), u < ARRIVES - 0.1),
            u if u < TROTS => (stands, false),
            u => (stands - (stands - to) * smooth(part(u, TROTS, PASSED - CLIMBS * 0.7)), true),
        };
        let step = u * 13.;
        let bob = if trots { 2.4 * step.sin().abs() } else { 0. };
        let (foot, bowl) = ((x, 4. - bob + under), smooth(part(u, ARRIVES, TOSSES)) * (1. - smooth(part(u, SNAPS + 0.05, SNAPS + 0.4))));
        let shake = if (SNAPS + 0.5..SNAPS + 1.2).contains(&u) { 0.13 * (u * 27.).sin() } else { 0. };
        let lean = if trots { 0.05 * step.sin() } else { 0. };
        let head_turn = -0.3 * bowl + shake + 0.07 * (u * 6.4).sin() + lean;
        let neck = self.spot("lion-body", foot, LION_BODY, k, 0., false, LION_NECK);
        let neck = (neck.0 - 4. * bowl, neck.1 + 9. * bowl);
        let open = 0.5 * part(u, ARRIVES + 0.1, TOSSES) * (1. - part(u, SNAPS - 0.06, SNAPS + 0.02)) + if u > SNAPS + 0.15 && u < SNAPS + 0.9 { 0.16 * (u * 19.).sin().max(0.) } else { 0. };
        let hinge = self.spot("lion-head", neck, LION_HEAD, k, head_turn, false, LION_HINGE);
        let tossed = if u < SNAPS { part(u, TOSSES - 0.05, SNAPS) } else { 0. };
        let envelope = arc((MID.0, MID.1 - HALF - 4.), (hinge.0 - 24. * self.room(), hinge.1 + 11. * self.room()), 26., tossed);
        if !front {
            let draw = |c: &mut Card| {
                for (joint, phase) in LION_LEGS {
                    let hip = c.spot("lion-body", foot, LION_BODY, k, 0., false, joint);
                    c.act("lion-leg", hip, LION_LEG, k, if trots { 0.3 * (step + phase).sin() } else { 0. }, false);
                }
                c.act("lion-body", foot, LION_BODY, k, lean * 0.5, false);
                c.act("lion-jaw", hinge, LION_JAW, k, head_turn - open, false);
                // The envelope goes in between its jaws.
                if tossed >= INTO {
                    c.tossed(envelope, tossed);
                }
                c.act("lion-head", neck, LION_HEAD, k, head_turn, false);
                let blink = u > SNAPS + 0.2 && (part(u, SNAPS + 0.2, SNAPS + 0.34) < 1. || (SNAPS + 0.5..SNAPS + 0.64).contains(&u)) || (0.9..1.02).contains(&u);
                if blink {
                    let lids = c.spot("lion-head", neck, LION_HEAD, k, head_turn, false, LION_LIDS);
                    c.act("lion-lids", lids, (0.5, 0.5), k, head_turn, false);
                }
            };
            if under > 0.5 { self.over_the_edge(draw) } else { draw(self) }
        }
        if front && tossed > 0. && tossed < INTO {
            self.tossed(envelope, tossed);
        }
        if front {
            self.burst((hinge.0 - 28. * self.room(), hinge.1), u - SNAPS, 1.1, 14, 58., &[0xffd257, 0xff4a3c, 0xffe9a8], Self::bit);
        }
    }
}

// Valentine's: a cupid hovers in, shoots, and the logo's heart beats out loud.

const CUPID: f32 = 0.34;
const HOVERS: f32 = 1.4;
const DRAWN: f32 = HOVERS + 0.75;
const STRUCK: f32 = DRAWN + 0.26;
const FLIES: f32 = STRUCK + 2.5;
const AWAY: f32 = FLIES + 1.2;
const CUPID_BODY: (f32, f32) = (0.59, 0.57);
const WING_ON: (f32, f32) = (0.752, 0.484);
const WING: (f32, f32) = (0.133, 0.805);
const BOW_TIPS: [(f32, f32); 2] = [(0.221, 0.177), (0.221, 0.755)];
const BOW_HAND: (f32, f32) = (0.464, 0.457);

fn cupid_logo(u: f32) -> Logo {
    let q = u - STRUCK;
    if !(0. ..2.6).contains(&q) {
        return Logo::default();
    }
    // Two beats and a rest, thrice.
    let beat = |at: f32| (-(q - at - 0.1).powi(2) * 160.).exp();
    let k = 0.17 * (0..3).map(|i| beat(0.35 + i as f32 * 0.72) + 0.7 * beat(0.57 + i as f32 * 0.72)).sum::<f32>();
    let swoon = 0.09 * (q * 5.).sin() * part(q, 0.3, 0.7) * (1. - part(q, 1.9, 2.5));
    Logo { x: -8. * ring(q, 0., 15., 5.), turn: swoon, wide: 1. + k, tall: 1. + k, y: HALF * k }
}

impl Card<'_> {
    fn cupid(&mut self, u: f32, front: bool) {
        if !(0. ..AWAY).contains(&u) || !front {
            return;
        }
        let (near, solid) = distance(u, HOVERS * 0.85, FLIES, AWAY);
        self.faded(solid, |c| c.cupid_at(u, near));
        for i in 0..3 {
            let after = u - STRUCK - 0.42 - i as f32 * 0.72;
            self.burst(MID, after, 1.25, 11, 92., &[0xff4574, 0xff8ea3, 0xffc2d0], Self::heart);
        }
    }

    fn cupid_at(&mut self, u: f32, near: f32) {
        let k = CUPID * self.room() * near;
        let post = (MID.0 + 152., 66.);
        let (at, lean) = match u {
            u if u < HOVERS => (arc((self.w + 170., -90.), post, -34., smooth(part(u, 0., HOVERS))), 0.2 * (1. - part(u, 0.6, HOVERS))),
            u if u < FLIES => (post, 0.),
            u => (arc(post, (-150., -150.), 30., part(u, FLIES, AWAY).powf(1.5)), 0.25 * part(u, FLIES, AWAY)),
        };
        let kick = 5. * ring(u, DRAWN, 12., 6.);
        let at = (at.0 + kick, at.1 + 5. * (u * 3.6).sin());
        let flap = (u * 21.).sin();
        let root = self.spot("cupid", at, CUPID_BODY, k, lean, false, WING_ON);
        self.act("cupid-wing", (root.0 + 3., root.1 - 1.), WING, k * 0.92, lean - 0.25 + 0.45 * flap, false);
        self.act("cupid-wing", root, WING, k, lean + 0.4 * flap, false);
        self.act("cupid", at, CUPID_BODY, k, lean, false);
        // The string, drawn with the arrow on it, then let go.
        let tips = BOW_TIPS.map(|p| self.spot("cupid", at, CUPID_BODY, k, lean, false, p));
        let hand = self.spot("cupid", at, CUPID_BODY, k, lean, false, BOW_HAND);
        let rest = mix(tips[0], tips[1], 0.5);
        let pull = if u < DRAWN { smooth(part(u, HOVERS, DRAWN - 0.2)) } else { 0.12 * ring(u, DRAWN, 60., 12.) };
        let nock = mix(rest, hand, pull);
        self.p.line(&[tips[0], nock, tips[1]], 1.1 * near, 0xfff3e0, 1.);
        let mark = (MID.0 + HALF - 8., MID.1 - 2.);
        let long = 0.41 * self.room();
        if (HOVERS..DRAWN).contains(&u) {
            let aim = (mark.1 - nock.1).atan2(mark.0 - nock.0) - PI;
            self.act("arrow", nock, (1., 0.5), long * part(u, HOVERS, HOVERS + 0.2), aim, false);
        } else if (DRAWN..FLIES).contains(&u) {
            // It flies, sticks in, quivers, and goes with the last beat.
            let from = (post.0 - 20., post.1 + 2.);
            let aim = (mark.1 - from.1).atan2(mark.0 - from.0) - PI;
            let l = cupid_logo(u);
            let q = part(u, DRAWN, STRUCK);
            let stuck = (mark.0 + 40. * self.room().max(0.8) + l.x, mark.1 - 40. * self.room().max(0.8) * aim.tan().abs().min(0.4));
            let tail = mix(from, stuck, q);
            let quiver = 0.16 * ring(u, STRUCK, 58., 7.);
            let gone = smooth(part(u, STRUCK + 1.8, STRUCK + 2.3));
            self.faded(1. - gone, |c| c.act("arrow", tail, (1., 0.5), long * (1. - 0.3 * gone), aim + quiver, false));
        }
    }
}

// Spring: a little bird sits on the logo, sings, and is off.

const BIRD: f32 = 0.36;
const PERCHES: f32 = 1.5;
const SINGS: f32 = PERCHES + 1.1;
const QUIET: f32 = SINGS + 1.3;
const HOPS: f32 = QUIET + 0.35;
const TAKES_OFF: f32 = HOPS + 0.7;
const OFF: f32 = TAKES_OFF + 1.5;
const BIRD_BODY: (f32, f32) = (0.43, 0.52);
const BIRD_WING_ON: (f32, f32) = (0.43, 0.43);
const BIRD_WING: (f32, f32) = (0.139, 0.797);

/// Where on the logo's top the bird stands, from its middle: it hops from one side to the other.
fn perch(u: f32) -> f32 {
    20. - 38. * smooth(part(u, HOPS, HOPS + 0.24))
}

fn bird_logo(u: f32) -> Logo {
    if !(PERCHES..OFF).contains(&u) {
        return Logo::default();
    }
    if u < TAKES_OFF {
        // It leans under the bird, wherever that stands.
        let settles = 1. - ring(u, PERCHES, 13., 4.5);
        let turn = 0.0062 * perch(u) * settles + 0.05 * ring(u, HOPS + 0.24, 15., 5.);
        return Logo { turn, y: 3. * settles, ..Logo::default() };
    }
    Logo { turn: -0.11 * ring(u, TAKES_OFF, 11., 3.4), y: 3. * ring(u, TAKES_OFF, 14., 5.), ..Logo::default() }
}

impl Card<'_> {
    fn bird(&mut self, u: f32, front: bool) {
        if !(0. ..OFF).contains(&u) || !front {
            return;
        }
        self.posed(u, &[PERCHES, TAKES_OFF], |_, u| {
            let l = bird_logo(u);
            let x = perch(u);
            let (sin, cos) = l.turn.sin_cos();
            let on = (MID.0 + x * cos + HALF * sin, MID.1 + l.y + x * sin - HALF * cos + 1.);
            if (PERCHES..TAKES_OFF).contains(&u) { ("bird-stand", on, (0.476, 0.978), BIRD, false) } else { ("bird-fly", (on.0, on.1 - 15.), BIRD_BODY, BIRD, false) }
        }, |c, u| {
            let (near, solid) = distance(u, PERCHES * 0.8, TAKES_OFF + 0.2, OFF);
            c.faded(solid, |c| c.bird_at(u, near));
        });
    }

    fn bird_at(&mut self, u: f32, near: f32) {
        let k = BIRD * near;
        let l = bird_logo(u);
        // The place on the logo's top, turning with it about its middle.
        let stand = |x: f32| {
            let (sin, cos) = l.turn.sin_cos();
            (MID.0 + x * cos + HALF * sin, MID.1 + l.y + x * sin - HALF * cos + 1.)
        };
        if (PERCHES..TAKES_OFF).contains(&u) {
            let sings = (SINGS..QUIET).contains(&u) && ((u - SINGS) * 2.6).fract() < 0.62;
            let hop = 9. * (part(u, HOPS, HOPS + 0.24) * PI).sin();
            let peck = if (PERCHES + 0.45..PERCHES + 0.85).contains(&u) { 0.35 * ((u - PERCHES - 0.45) * 15.7).sin().max(0.) } else { 0. };
            let (x, y) = stand(perch(u));
            self.act(if sings { "bird-sing" } else { "bird-stand" }, (x, y - hop), (0.476, 0.978), k, l.turn * 0.5 - peck, false);
            if (SINGS..QUIET + 0.5).contains(&u) {
                for i in 0..5 {
                    let q = (u - SINGS - i as f32 * 0.26) / 1.1;
                    if (0. ..1.).contains(&q) {
                        let wide = 9. * (q * 5.).min(1.) * (1. - part(q, 0.7, 1.));
                        self.blown(["petal-1", "petal-2"][i % 2], (x - 20. - 34. * q, y - 28. - 26. * q + 6. * (q * 9. + i as f32).sin()), wide, q * 5. + i as f32);
                    }
                }
            }
            return;
        }
        // In the air: down to the logo, and away over the left corner.
        let w = self.w;
        let path = |u: f32| {
            if u < PERCHES {
                let q = part(u, 0., PERCHES);
                arc((w + 150., -70.), (stand(20.).0, stand(20.).1 - 15.), -26. * (1. - q), 1. - (1. - q).powf(1.6))
            } else {
                let q = part(u, TAKES_OFF, OFF);
                arc((stand(-18.).0, stand(-18.).1 - 15.), (-190., -150.), 26., q.powf(1.35))
            }
        };
        let at = path(u);
        let lean = if u < PERCHES { 0.35 * part(u, PERCHES - 0.4, PERCHES) - 0.12 } else { 0.3 };
        let flap = 0.75 * (u * 30.).sin();
        let root = self.spot("bird-fly", at, BIRD_BODY, k, lean, false, BIRD_WING_ON);
        self.act("bird-wing", (root.0 - 1.5, root.1 - 1.5), BIRD_WING, k * 0.9, lean + flap * 0.8, false);
        self.act("bird-fly", at, BIRD_BODY, k, lean, false);
        self.act("bird-wing", root, BIRD_WING, k, lean + flap, false);
        // Petals are drawn along behind it.
        if u > TAKES_OFF {
            for i in 0..12 {
                let ago = 0.12 + i as f32 * 0.07;
                if u - ago > TAKES_OFF {
                    let (x, y) = path(u - ago);
                    let away = part(u, OFF - 0.4, OFF);
                    self.blown(["petal-1", "petal-2"][i % 2], (x + 16. * (chance(i, 1.) - 0.5), y + 18. * chance(i, 2.) + 20. * ago), 9.5 * (1. - 0.6 * away), u * 5. + i as f32);
                }
            }
        }
    }
}

// Summer: the beach ball comes up for a header, three times, and goes back to its place; the crab claps.

const UP: f32 = 0.3;
const HEADS: f32 = UP + 0.95;
const EACH: f32 = 0.74;
const RETURNS: f32 = HEADS + 3. * EACH;
const BALL: f32 = RETURNS + 0.95;
/// The ball's half as it lies at the card's foot, and up at the logo.
const BIG: f32 = 37.;
const SMALL: f32 = 22.;

/// Whether the ball has left the card's foot.
pub(super) fn ball_away(t: f32) -> bool {
    (0. ..BALL).contains(&since(t))
}

/// How far the crab has gone aside for the ball, 0..1: it claps there.
pub(super) fn crab_aside(t: f32) -> f32 {
    let u = since(t);
    smooth(part(u, -0.5, HEADS - 0.35)) * (1. - smooth(part(u, BALL + 0.4, BALL + 1.8)))
}

fn ball_logo(u: f32) -> Logo {
    // It ducks before each header and jumps into it.
    let mut l = Logo::default();
    for i in 0..4 {
        let at = HEADS + i as f32 * EACH;
        let duck = 0.15 * smooth(part(u, at - 0.24, at - 0.1)) * (1. - part(u, at - 0.1, at));
        let push = (part(u, at - 0.1, at + 0.2) * PI).sin();
        if duck > 0. || push > 0.001 {
            l = Logo { y: -9. * push, turn: 0.05 * push * if i % 2 == 0 { 1. } else { -1. }, ..Logo::pressed(duck) };
        }
    }
    if u > BALL {
        l.y = -8. * ((part(u, BALL, BALL + 0.5) * TAU).sin().abs());
    }
    l
}

/// The ball in the scene: where its middle is, its half, and how far it has turned. None while it lies at the foot.
fn ball(t: f32, rest: (f32, f32), turn: f32) -> Option<((f32, f32), f32, f32)> {
    let u = since(t);
    let head = |i: usize| (MID.0 + [2., -7., 6., 0.][i], MID.1 - HALF - 8. - SMALL);
    match u {
        u if !(0. ..BALL).contains(&u) => None,
        // Pressed down, it springs up.
        u if u < UP => Some(((rest.0, rest.1 + 5. * (part(u, 0., UP) * PI).sin()), BIG, turn)),
        u if u < HEADS => {
            let q = part(u, UP, HEADS);
            Some((arc(rest, head(0), 90., q), BIG + (SMALL - BIG) * smooth(q), turn - 5. * q))
        }
        u if u < RETURNS => {
            let n = ((u - HEADS) / EACH) as usize;
            let q = ((u - HEADS) / EACH).fract();
            Some((arc(head(n.min(3)), head((n + 1).min(3)), 52., q), SMALL, turn - 5. - 2.2 * (n as f32 + q)))
        }
        u => {
            let q = part(u, RETURNS, BALL);
            Some((arc(head(3), rest, 70., q), SMALL + (BIG - SMALL) * smooth(q), turn - 11.6 + 11.6 * smooth(q)))
        }
    }
}

impl Card<'_> {
    fn heading(&mut self, u: f32, front: bool) {
        if !front {
            return;
        }
        let (rest, turn) = self.ball_rest();
        if let Some((at, half, turn)) = ball(self.t, rest, turn) {
            self.beach_ball(at, half, turn);
        }
        for i in 0..4 {
            let at = HEADS + i as f32 * EACH;
            self.burst((MID.0, MID.1 - HALF - 8.), u - at, 0.45, 8, 34., &[0xffffff, 0xffe27a], Self::star);
        }
    }
}

// Autumn: the hedgehog sneezes, rolls up, rolls off onto the logo's head, and is thrown back up.

const HOG: f32 = 0.46;
const SNEEZES: f32 = 0.75;
const TUCKS: f32 = SNEEZES + 0.55;
const ROLLS: f32 = TUCKS + 0.25;
const TIPS: f32 = ROLLS + 0.95;
const BUMPS: f32 = TIPS + 0.3;
const TOP: f32 = BUMPS + 0.6;
const SEAT: f32 = TOP + 0.55;
const DIZZY: f32 = SEAT + 2.3;

/// The hedgehog's picture, where along its foot it is held, and its lean.
fn hedgehog_pose(u: f32, t: f32) -> (&'static str, f32, f32) {
    match u {
        u if (0. ..SNEEZES - 0.06).contains(&u) => ("hedgehog", 0.5, 0.1 * smooth(part(u, 0.1, SNEEZES - 0.06))),
        u if (0. ..SNEEZES + 0.4).contains(&u) => ("hedgehog-sneeze", 0.5, -0.09 + 0.05 * ring(u, SNEEZES, 26., 6.)),
        u if (0. ..TUCKS).contains(&u) => ("hedgehog", 0.5, 0.),
        u if (0. ..ROLLS).contains(&u) => ("hedgehog-tuck", 0.54, -0.06),
        u if (0. ..SEAT).contains(&u) => ("hedgehog-ball", 0.5, 0.),
        u if (0. ..DIZZY).contains(&u) => ("hedgehog-dizzy", 0.43, 0.07 * (u * 5.).sin()),
        _ => ("hedgehog", 0.5, 0.022 * (t * 0.9).sin().max(0.) * (t * 9.).sin()),
    }
}

fn hedgehog_logo(u: f32) -> Logo {
    if !(BUMPS..DIZZY).contains(&u) {
        return Logo::default();
    }
    let press = 0.3 * (1. - part(u, BUMPS, BUMPS + 0.12)) - 0.13 * ring(u, BUMPS + 0.12, 17., 5.);
    Logo { turn: 0.07 * ring(u, BUMPS + 0.1, 13., 4.), ..Logo::pressed(press) }
}

impl Card<'_> {
    fn hedgehog(&mut self, u: f32, front: bool) {
        let g = self.grown(2);
        let k = HOG * g;
        let seat = (self.w - 70., 3.);
        let half = self.set.get(&("hedgehog-ball", false)).map_or(24., |p| p.of * k * 0.5);
        // The logo's head is in front of it only while it is up there.
        if front != (TIPS..TOP).contains(&u) {
            if !front {
                return;
            }
            if (SEAT..DIZZY).contains(&u) {
                let a = part(u, SEAT, SEAT + 0.2) * (1. - part(u, DIZZY - 0.3, DIZZY));
                for i in 0..4 {
                    let v = u * 4.4 + TAU * i as f32 / 4.;
                    self.star((seat.0 - 18. + 22. * v.cos(), seat.1 - 62. + 6. * v.sin()), 2.9 + 0.9 * v.sin(), v, 0xffdf6b, a);
                }
            }
            if u > 0. {
                let nose = (seat.0 - 46., seat.1 - 17.);
                self.burst(nose, u - SNEEZES, 0.5, 9, 26., &[0xffffff], Self::flake);
                let q = (u - SNEEZES) / 1.6;
                if (0. ..1.).contains(&q) {
                    let out = 1. - (1. - q).powi(3);
                    self.blown("leaf-ginkgo", (nose.0 - 6. - 150. * out, nose.1 - 40. * (out * PI).sin() + 46. * q * q), 22. * (1. - part(q, 0.75, 1.)), -9. * out);
                }
                let hit = (MID.0 + 6., MID.1 - HALF);
                self.burst(hit, u - BUMPS, 0.55, 9, 42., &[0xffd45a, 0xff8a42, 0xffffff], Self::star);
            }
            return;
        }
        self.posed(u, &[SNEEZES + 0.4, TUCKS, ROLLS, SEAT, DIZZY], |c, u| {
            let (name, hold, _) = hedgehog_pose(u, c.t);
            // (It rolls off from where it sits, and stops there.)
            if name == "hedgehog-ball" { (name, (seat.0, seat.1 - half + 3.), (0.5, 0.5), k, false) } else { (name, seat, (hold, 1.), k, false) }
        }, |c, u| c.hedgehog_at(u, k, seat, half));
    }

    fn hedgehog_at(&mut self, u: f32, k: f32, seat: (f32, f32), half: f32) {
        if !(ROLLS..SEAT).contains(&u) {
            let (name, hold, turn) = hedgehog_pose(u, self.t);
            self.act(name, seat, (hold, 1.), k, turn, false);
            return;
        }
        // Rolling: it turns as far as it goes.
        let edge = |x: f32| (x, seat.1 - half + 3.);
        let brink = MID.0 + 8.;
        let head = (MID.0 + 6., MID.1 - HALF - half + 5.);
        let (at, spun) = match u {
            u if u < TIPS => {
                let x = seat.0 + (brink - seat.0) * part(u, ROLLS, TIPS).powf(1.5);
                (edge(x), (x - seat.0) / half)
            }
            u if u < BUMPS => {
                let q = part(u, TIPS, BUMPS);
                (mix(edge(brink), head, q * q), (brink - seat.0) / half - 0.9 * q)
            }
            u if u < TOP => {
                let q = part(u, BUMPS, TOP);
                (arc(head, edge(brink + 62.), 58. * self.room(), q), (brink - seat.0) / half - 0.9 + 6. * q)
            }
            u => {
                let from = brink + 62.;
                let x = from + (seat.0 - from) * (1. - (1. - part(u, TOP, SEAT)).powi(2));
                (edge(x), (x - seat.0) / half)
            }
        };
        self.act("hedgehog-ball", at, (0.5, 0.5), k, spun, false);
    }
}

// Mid-Autumn: the carp slips off its string, swims behind the logo and back before it, and hangs itself up again.

const SLIPS: f32 = 0.8;
const BEHIND: f32 = SLIPS + 2.;
const BEFORE: f32 = BEHIND + 0.35;
const HUNG: f32 = BEFORE + 2.1;
const CARP_TAIL_ON: (f32, f32) = (0.938, 0.371);
const CARP_TAIL: (f32, f32) = (0.08, 0.765);
/// The string's top end over the free carp's picture (shares of it).
const CARP_STRING: (f32, f32) = (0.595, -0.292);

/// Whether the carp is off its string.
pub(super) fn swims(t: f32) -> bool {
    (SLIPS..HUNG).contains(&since(t))
}

/// How far the carp has left its place, 0..1.
pub(super) fn swum(t: f32) -> f32 {
    let u = since(t);
    smooth(part(u, SLIPS, SLIPS + 0.4)) * (1. - smooth(part(u, HUNG - 0.4, HUNG)))
}

/// How far the carp's string shakes before it slips.
pub(super) fn tugs(t: f32) -> f32 {
    let u = since(t);
    0.16 * (part(u, 0., SLIPS) * PI).sin() * (u * 23.).sin()
}

/// The stick's tip at rest, and how far under it the logo's middle hangs.
const HOOK: (f32, f32) = (MID.0, -5.);
const HANGS: f32 = MID.1 - HOOK.1;
/// Where the rabbit lantern's string ends at rest: over the card's edge, lower where the window leaves less room there.
pub(super) fn rabbit(y: f32) -> (f32, f32) {
    (424., -88. - 34. * part(y, 64., 120.))
}
/// How wide and tall the rabbit is, where the string holds it and where its paw is.
/// (Its drawing's width, which its paw is drawn to.)
const RABBIT_OF: f32 = 250.;
const RABBIT_SIZE: (f32, f32) = (92., 147.);
const RABBIT_HELD: (f32, f32) = (0.54, 0.004);
const PAW: (f32, f32) = (0.29, 0.727);
const PAW_MIDDLE: (f32, f32) = (0.475, 0.67);
/// The stick: its tip's hook and the middle of its grip.
const STICK_HOOK: (f32, f32) = (0.027, 0.91);
const STICK_GRIP: (f32, f32) = (0.823, 0.204);
/// The golden cap on the logo's top edge: where the edge lies in it, and the ring the string is tied to.
const LOOP: f32 = 0.32;
const LOOP_EDGE: (f32, f32) = (0.5, 0.72);
const LOOP_RING: (f32, f32) = (0.5, 0.1);

/// The rabbit's paw now, and the stick's tip: it goes a little with the rabbit's swinging.
fn stick(t: f32, y: f32) -> ((f32, f32), (f32, f32)) {
    let paw = |a: f32, end: (f32, f32)| {
        let (dx, dy) = ((PAW.0 - RABBIT_HELD.0) * RABBIT_SIZE.0, (PAW.1 - RABBIT_HELD.1) * RABBIT_SIZE.1);
        let (sin, cos) = (-a * 1.5).sin_cos();
        (end.0 + dx * cos - dy * sin, end.1 + dx * sin + dy * cos)
    };
    let (_, a, end) = string(t, y, 2, rabbit(y));
    let (now, rest) = (paw(a, end), paw(0., rabbit(y)));
    (now, (HOOK.0 + 0.3 * (now.0 - rest.0), HOOK.1 + 0.3 * (now.1 - rest.1)))
}

/// The logo is itself the lantern on the rabbit's stick: it hangs by a string from the tip, and swings, more as the carp goes by.
fn lantern_logo(t: f32, y: f32) -> Logo {
    let u = since(t);
    let by = |at: f32, side: f32| side * ring(u, at, 4.4, 0.9) * part(u, at, at + 0.35);
    let turn = 0.045 * (t * TAU / 2.4).sin() + by(SLIPS + 0.9, -0.16) + by(BEFORE + 0.5, 0.2);
    let (_, hook) = stick(t, y);
    Logo { turn, x: hook.0 - HANGS * turn.sin() - MID.0, y: hook.1 + HANGS * turn.cos() - MID.1, ..Logo::default() }
}

impl Card<'_> {
    /// What makes the logo a lantern: its light, and the stick in the rabbit's paw.
    fn lantern(&mut self) {
        let (y, g) = (f32::from(self.p.o.y), self.grown(3));
        let (paw, hook) = stick(self.t, y);
        let l = lantern_logo(self.t, y);
        let (mx, my) = (MID.0 + l.x, MID.1 + l.y);
        // It lights up as the carp goes by.
        let u = since(self.t);
        let lit = 0.36 + 0.06 * (self.t * 2.1).sin() + 0.3 * (part(u, SLIPS + 0.6, SLIPS + 1.2) * (1. - part(u, HUNG, HUNG + 1.5)));
        self.p.glow(mx, my, 96., 0xffb347, lit * g);
        // The stick from the paw to its tip, whatever the way between them.
        let Some((sw, sh, of)) = self.set.get(&("lantern-stick", false)).map(|p| (p.of, p.of * p.h / p.w, p.of)) else { return };
        let (dx, dy) = ((STICK_HOOK.0 - STICK_GRIP.0) * sw, (STICK_HOOK.1 - STICK_GRIP.1) * sh);
        let (tx, ty) = (hook.0 - paw.0, hook.1 - paw.1);
        let turn = ty.atan2(tx) - dy.atan2(dx);
        self.put("lantern-stick", Put { at: paw, by: STICK_GRIP, wide: of * tx.hypot(ty) / dx.hypot(dy) * g, turn, flip: false });
        let (_, a, _) = self.string(2, rabbit(y));
        self.act("rabbit-paw", paw, PAW_MIDDLE, RABBIT_SIZE.0 / RABBIT_OF * g, -a * 1.5, false);
    }

    /// The string from the stick's tip, tied to the cap on the logo's own top edge.
    fn lantern_string(&mut self) {
        let (y, g) = (f32::from(self.p.o.y), self.grown(3));
        let (_, hook) = stick(self.t, y);
        let l = lantern_logo(self.t, y);
        let (sin, cos) = l.turn.sin_cos();
        let edge = (MID.0 + l.x + HALF * sin, MID.1 + l.y - HALF * cos);
        let ring = self.spot("logo-loop", edge, LOOP_EDGE, LOOP * g, l.turn, false, LOOP_RING);
        self.p.line(&[hook, ring], 1.6, 0xe0aa4c, g);
        self.act("logo-loop", edge, LOOP_EDGE, LOOP * g, l.turn, false);
    }

    fn carp(&mut self, u: f32, front: bool) {
        if !(SLIPS..HUNG).contains(&u) || front != (u >= BEHIND) {
            return;
        }
        let full = 156. / 340.;
        // From where it hangs, round the far side of the logo and back on this side of it.
        let (string, hangs) = self.carp_string();
        let free = self.spot("carp-free", string, CARP_STRING, full, hangs, false, (0.5, 0.5));
        let left = (MID.0 - 122., MID.1 + 2.);
        let path = |u: f32| match u {
            u if u < BEHIND => {
                let q = smooth(part(u, SLIPS, BEHIND));
                let (x, y) = mix(free, left, q);
                (x, y - 34. * (q * PI).sin() + 5. * (u * 5.).sin(), 1. - 0.5 * smooth(part(q, 0.05, 0.7)))
            }
            u if u < BEFORE => (left.0 - 9. * (part(u, BEHIND, BEFORE) * PI).sin(), left.1 + 8. * part(u, BEHIND, BEFORE), 0.5),
            u => {
                let q = smooth(part(u, BEFORE, HUNG - 0.3));
                let (x, y) = mix((left.0, left.1 + 8.), free, q);
                (x, y + 12. * (q * PI).sin() + 5. * (u * 5.).sin() * (1. - q), 0.5 + 0.5 * smooth(part(q, 0.35, 1.)))
            }
        };
        let (x, y, size) = path(u);
        let k = full * size;
        let leans = hangs * (1. - part(u, SLIPS, SLIPS + 0.3) * (1. - part(u, HUNG - 0.3, HUNG)));
        // It turns round at the left end, and once more at home.
        let round = if u < BEHIND { 1. } else if u < BEFORE { (part(u, BEHIND, BEFORE) * PI).cos() } else { -(part(u, HUNG - 0.3, HUNG) * PI).cos() };
        let flip = round < 0.;
        // (Never edge on: a drawing has no thickness to show.)
        let thin = round.abs().max(0.25);
        // Lights in its wake.
        for i in 0..14 {
            let ago = 0.1 + i as f32 * 0.06;
            if u - ago > SLIPS {
                let (wx, wy, _) = path(u - ago);
                let a = (1. - i as f32 / 14.) * (0.6 + 0.4 * (u * 9. + i as f32 * 1.7).sin()) * (1. - part(u, HUNG - 0.4, HUNG));
                let (wx, wy) = (wx + 10. * (chance(i, 1.) - 0.5), wy + 26. * (chance(i, 2.) - 0.5));
                self.p.glow(wx, wy, 11., 0xffb54a, 0.6 * a);
                self.p.dot(wx, wy, 1.7, 0xfff0b8, a);
            }
        }
        self.p.glow(x, y, 70. * size, 0xff8a3c, 0.35 * swum(self.t));
        let beat = 0.42 * (u * 10.).sin();
        let sway = leans + 0.05 * (u * 10. + 1.2).sin() * part(u, SLIPS, SLIPS + 0.3) * (1. - part(u, HUNG - 0.3, HUNG));
        if thin < 0.98 {
            self.thin("carp-tail", self.spot("carp-free", (x, y), (0.5, 0.5), k * thin, 0., flip, CARP_TAIL_ON), CARP_TAIL, k, thin, flip);
            self.thin("carp-free", (x, y), (0.5, 0.5), k, thin, flip);
            return;
        }
        let root = self.spot("carp-free", (x, y), (0.5, 0.5), k, sway, flip, CARP_TAIL_ON);
        self.act("carp-tail", root, CARP_TAIL, k, sway + beat, flip);
        self.act("carp-free", (x, y), (0.5, 0.5), k, sway, flip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_is_itself_when_no_scene_plays() {
        for key in ["halloween", "xmas", "winter", "party", "tet", "valentine", "sakura", "summer", "autumn"] {
            assert_eq!(logo(key, 0., 140.), Logo::default(), "{key}");
            // Every scene is over before the next, and moves without a jump.
            let mut last = logo(key, ROUND - 0.01, 140.);
            assert!(last.turn.rem_euclid(TAU).min(TAU - last.turn.rem_euclid(TAU)) < 0.02 && last.x.abs() < 0.5 && last.y.abs() < 0.5, "{key} {last:?}");
            for i in 0..(ROUND * 120.) as usize {
                let now = logo(key, i as f32 / 120., 140.);
                let turned = (now.turn - last.turn).rem_euclid(TAU);
                assert!(turned.min(TAU - turned) < 0.45, "{key} turns {last:?} {now:?} at {}", i as f32 / 120.);
                assert!((now.y - last.y).abs() < 40. || now.y < -300. || last.y < -300., "{key} jumps at {}", i as f32 / 120.);
                last = now;
            }
        }
    }
}
