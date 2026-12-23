//! What moves in the banner with the profile's song: a figure behind the banner's effect (bars, bricks, waves…) and
//! something loose in the air before it (sparks, confetti…), each picked for itself, or changing by itself as the song
//! goes on. Most of it is plain shapes, in the cover's colour and those beside it on the wheel or in a party's; the
//! loudspeakers, the record, the crowd, the boombox and the notes are drawn (drawn.rs). Each kind has a step (its
//! own small state, moved on by the time gone) and a painting of that state, so a tile standing still shows it as it is
//! a moment into a song.
use std::collections::HashMap;

use super::*;
use crate::beat::Beat;

/// What can be behind; "auto" goes through all but itself and "none".
pub const BACKS: [&str; 18] = [
    "auto", "disco", "speakers", "floor", "crowd", "piano", "boombox", "bars", "vinyl", "lasers", "bricks", "beams", "balls", "waves", "strings", "rings", "trace", "none",
];
/// What can fly in the air.
pub const AIRS: [&str; 9] = ["auto", "shoot", "notes", "confetti", "fireworks", "sparks", "bubbles", "stars", "none"];

/// A party's colours, for what has colours of its own whatever the cover's are.
const PARTY: [u32; 6] = [0xff4b93, 0xffb52e, 0x52dc6a, 0x2fc9f2, 0x6a77ff, 0xc05cff];
/// The notes drawn for the air.
const NOTES: [&str; 9] = ["note-1", "note-2", "note-3", "heart-1", "note-4", "note-5", "note-6", "heart-2", "pick"];

/// A song that picks for itself changes after this many beats, or as a loud part begins once half of them are gone.
const CHANGES: u32 = 32;
/// How far on in its list each change goes (no number that divides the list's length: every kind has its turn).
const BACK_STEP: usize = 5;
const AIR_STEP: usize = 1;
/// How long one kind takes to go, and the next to come (seconds).
const TURN: f32 = 0.35;

/// The account's picks: behind, and in the air.
pub fn pick(user: i64) -> (&'static str, &'static str) {
    #[cfg(feature = "shot")]
    if let Ok(v) = std::env::var("BLOXKEEP_SHOT_SONG") {
        let mut v = v.split('|');
        return (known(&BACKS, v.next()).unwrap_or("auto"), known(&AIRS, v.next()).unwrap_or("auto"));
    }
    let kept = |list: &[&'static str], key: &str| known(list, crate::prefs::get(&format!("{key}:{user}")).as_ref().and_then(|v| v.as_str())).unwrap_or("auto");
    (kept(&BACKS, "profileSongBack"), kept(&AIRS, "profileSongAir"))
}

pub fn keep_back(user: i64, v: &str) {
    crate::prefs::set(&format!("profileSongBack:{user}"), json!(v));
}

pub fn keep_air(user: i64, v: &str) {
    crate::prefs::set(&format!("profileSongAir:{user}"), json!(v));
}

/// The box drawn in: its size, how large things are in it, where the figures stand across, and the profile's picture
/// (its middle and radius).
#[derive(Clone, Copy)]
struct Room {
    w: f32,
    h: f32,
    k: f32,
    x0: f32,
    x1: f32,
    from: (f32, f32),
    r: f32,
}

/// One loose thing, or one moving part of a figure.
#[derive(Clone, Copy, Default)]
struct Bit {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    size: f32,
    turn: f32,
    spin: f32,
    age: f32,
    life: f32,
    tone: usize,
}

/// One kind on show and its state; `on` is how much of it is there while kinds change.
#[derive(Default)]
struct Act {
    kind: &'static str,
    on: f32,
    bits: Vec<Bit>,
    /// Bars': the caps' heights and speeds. Strings': how far each swings. Balls': how high each jumps.
    level: Vec<(f32, f32)>,
    /// How far the mirror ball has turned, a wave has run, a string swung, a ball's jump gone (in beats), the trace moved on.
    run: [f32; 3],
    beats: Option<u32>,
}

/// The kinds picked by the song itself, and when they last changed.
#[derive(Default)]
struct Turns {
    n: usize,
    since: Option<u32>,
    loud: bool,
}

#[derive(Default)]
struct Song {
    back: Act,
    air: Act,
    turns: Turns,
    last: (f32, f32),
}

thread_local! {
    static SONGS: RefCell<HashMap<&'static str, Song>> = RefCell::new(HashMap::new());
}

impl Turns {
    fn step(&mut self, b: &Beat) {
        let since = *self.since.get_or_insert(b.beats);
        let gone = b.beats.wrapping_sub(since);
        let loud = b.drop > 0.5;
        if gone >= CHANGES || (loud && !self.loud && gone >= CHANGES / 2) {
            self.n += 1;
            self.since = Some(b.beats);
        }
        self.loud = loud;
    }

    /// The one of `list` ("auto" first, "none" last) whose turn it is, `by` steps on at each change.
    fn of(&self, list: &[&'static str], by: usize) -> &'static str {
        let own = &list[1..list.len() - 1];
        own[(self.n * by) % own.len()]
    }
}

impl Act {
    /// Goes over to `kind` when it is another: the one there goes first.
    fn go(&mut self, kind: &'static str, dt: f32) {
        if self.kind == kind {
            self.on = (self.on + dt / TURN).min(1.);
        } else {
            self.on -= dt / TURN;
            if self.on <= 0. || self.kind.is_empty() {
                *self = Act { kind, beats: self.beats, ..Act::default() };
            }
        }
    }

    /// Whether a beat has come since the last look.
    fn hit(&mut self, b: &Beat) -> bool {
        self.beats.replace(b.beats).is_some_and(|was| was != b.beats)
    }
}

/// The colours: the cover's made light, those beside it on the wheel, and nearly white.
fn tones(hex: u32) -> [u32; 5] {
    let light = |h: u32| mix(h, 0xffffff, 0.3);
    [light(hex), light(turn_hue(hex, 40.)), light(turn_hue(hex, -40.)), light(turn_hue(hex, 100.)), mix(hex, 0xffffff, 0.8)]
}

/// How many of a row `step` wide each (before `k`) stand in the room.
fn row(g: &Room, step: f32, most: usize) -> usize {
    (((g.x1 - g.x0) / (step * g.k)) as usize).clamp(4, most)
}

/// The height of the `i`th of `n` in the song now: its band's, and the two beside it.
fn height(b: &Beat, i: usize, n: usize) -> f32 {
    let at = |i: usize| band_at(b, i as f32 / (n - 1) as f32);
    (at(i.saturating_sub(1)) + at(i) + at((i + 1).min(n - 1))) / 3.
}

const STRINGS: usize = 6;
const BEAMS: usize = 6;
/// How often the trace takes the song's height (seconds), and how wide one of its marks stands (before `k`).
const TRACE: f32 = 0.05;
const MARK: f32 = 11.;

fn step_back(a: &mut Act, b: &Beat, dt: f32, g: &Room, power: f32) {
    let hit = a.hit(b);
    match a.kind {
        "bars" | "bricks" => {
            let n = if a.kind == "bars" { row(g, 20., 44) } else { row(g, 34., 26) };
            a.level.resize(n, (0., 0.));
            for (i, cap) in a.level.iter_mut().enumerate() {
                let v = height(b, i, n);
                cap.1 += 2.6 * dt;
                cap.0 -= cap.1 * dt;
                if cap.0 <= v {
                    *cap = (v, 0.);
                }
            }
        }
        "balls" => {
            // (Its own count of the beat, drawn to the song's: a beat a little early never makes a ball jump.)
            let gap = b.gap.clamp(0.25, 1.);
            let was = a.run[0];
            let off = b.since / gap - was;
            let playing = b.since < gap * 2.5;
            let near = if playing { (off - off.round()) * (dt * 6.).min(1.) } else { 0. };
            a.run[0] = (was + dt / gap + near).max(was);
            let n = row(g, 62., 14);
            a.level.resize(n, (0., 0.));
            for (i, ball) in a.level.iter_mut().enumerate() {
                let half = (i % 2) as f32 * 0.5;
                if (a.run[0] + half).floor() > (was + half).floor() {
                    ball.0 = if playing { (0.22 + 0.95 * height(b, i, n)).min(1.) * power } else { ball.0 * 0.4 };
                }
            }
            a.run[0] -= if a.run[0] > 64. { 64. } else { 0. };
        }
        "waves" => {
            for (i, v) in [b.bass, b.mid, b.high].into_iter().enumerate() {
                a.run[i] = (a.run[i] + dt * (0.35 + 0.25 * i as f32 + 1.1 * b.kick * power)) % 64.;
                a.level.resize(3, (0., 0.));
                let want = ((v - 0.15) / 0.85).max(0.);
                let quick = if want > a.level[i].0 { 14. } else { 4. };
                a.level[i].0 += (want - a.level[i].0) * (dt * quick).min(1.);
            }
        }
        "strings" => {
            a.run[0] = (a.run[0] + dt) % 60.;
            a.level.resize(STRINGS, (0., 0.));
            for (i, s) in a.level.iter_mut().enumerate() {
                let v = band_at(b, i as f32 / (STRINGS - 1) as f32 * 0.8);
                // (Plucked by what is louder than it still swings.)
                s.0 = (s.0 * (-dt * 3.2).exp()).max(v);
            }
        }
        "beams" => {
            a.bits.resize(BEAMS, Bit::default());
            for (i, beam) in a.bits.iter_mut().enumerate() {
                if hit || beam.size == 0. {
                    let side = if (i + b.beats as usize) % 2 == 0 { 1. } else { -1. };
                    (beam.spin, beam.size, beam.tone) = (side * rnd(0.08, 0.5), 1., (i + b.beats as usize) % PARTY.len());
                }
                beam.turn += (beam.spin - beam.turn) * (dt * 7.).min(1.);
            }
        }
        "speakers" | "vinyl" | "crowd" | "boombox" | "lasers" => a.run[0] = (a.run[0] + dt * (1. + 0.6 * b.kick * power)) % 600.,
        "piano" => {
            let n = ((g.w / (KEY * g.k)) as usize).clamp(7, 60);
            a.level.resize(n, (0., 0.));
            // (On the beat a few keys go down, as many as the song is loud, each for a while; on the half beat one or two.)
            let half = b.since >= b.gap * 0.5 && a.run[0] < 0.5 && b.since < b.gap;
            a.run[0] = if hit { 0. } else if half { 1. } else { a.run[0] };
            if hit || half {
                let many = (n as f32 * (0.03 + 0.09 * b.level.min(1.)) * if half { 0.4 } else { 1. }).ceil() as usize;
                for _ in 0..many {
                    let i = (rnd(0., n as f32) as usize).min(n - 1);
                    if a.level[i].1 <= 0. && a.bits.len() < 200 {
                        a.level[i] = (1., rnd(0.3, 1.) * b.gap.clamp(0.25, 1.));
                        a.bits.push(Bit { x: i as f32, tone: i % PARTY.len(), ..Bit::default() });
                    }
                }
            }
            // A bar grows out of its key while that is down, then flies on.
            let up = g.h * 0.42 * dt;
            for s in &mut a.bits {
                s.y += up;
                if s.life == 0. {
                    s.size += up;
                    s.life = if a.level.get(s.x as usize).is_none_or(|l| l.1 <= dt) { 1. } else { 0. };
                }
            }
            a.bits.retain(|s| s.y - s.size < g.h && (s.x as usize) < n);
            for key in &mut a.level {
                key.1 -= dt;
                if key.1 <= 0. {
                    key.0 = (key.0 - dt * 7.).max(0.);
                }
            }
        }
        // (Always turning, a push further at each beat.)
        "disco" => a.run[0] = (a.run[0] + dt * (0.3 + 1.1 * b.kick * power)) % TAU,
        "rings" => {
            if hit {
                a.bits.push(Bit { life: 1.5, size: 0.35 + 0.65 * b.bass.min(1.), tone: b.beats as usize % 4, ..Bit::default() });
            }
            a.bits.iter_mut().for_each(|r| r.age += dt);
            a.bits.retain(|r| r.age < r.life);
        }
        "trace" => {
            let n = row(g, MARK, 110) + 2;
            a.run[0] += dt / TRACE;
            while a.run[0] >= 1. {
                a.run[0] -= 1.;
                let v = (0.55 * b.kick * b.bass + 0.6 * ((b.level - 0.2) / 0.8).max(0.) + 0.15 * b.high).clamp(0.03, 1.);
                a.level.insert(0, (v, 0.));
            }
            a.level.truncate(n);
        }
        _ => {}
    }
}

fn paint_back(p: &mut Pen, a: &Act, b: &Beat, g: &Room, hex: u32, power: f32, cx: &mut App) {
    let tone = tones(hex);
    let on = a.on * a.on * (3. - 2. * a.on);
    let &Room { w, h, k, x0, x1, .. } = g;
    // osu!'s side lights: a fifth of the width, the edge at 0.6; as strong as the bass (from a tenth); both sides at the
    // first beat of each four, or in a loud part one side each beat, in turn. (Not where the figure is lights itself.)
    if !matches!(a.kind, "none" | "beams" | "disco" | "lasers" | "floor") {
        let loud = b.drop > 0.5;
        let div = if loud { (1. - 0.25 * 0.95) / 0.8 } else { (1. - 0.25) / 0.55 };
        let side = (0.1 + (b.bass - 0.25) / div).clamp(0.1, 1.) * beat_light(b) * power * on;
        let (left, right) = if loud { (b.beats % 2 == 0, b.beats % 2 == 1) } else { (b.beats % 4 == 0, b.beats % 4 == 0) };
        let fw = w * 0.2;
        if left {
            p.grad(0., 0., fw, h, 90., (hex, 0.6 * side), (hex, 0.));
        }
        if right {
            p.grad(w - fw, 0., fw, h, 90., (hex, 0.), (hex, 0.6 * side));
        }
    }
    if x1 - x0 < 40. * k {
        return;
    }
    match a.kind {
        // Round at the top; one that is silent isn't there. Over each a cap, thrown up by it and falling ever faster.
        "bars" => {
            let n = a.level.len();
            let step = (x1 - x0) / (n as f32 - 0.3);
            let (bw, tall) = (step * 0.7, h * 0.42 * power * on);
            for (i, cap) in a.level.iter().enumerate() {
                let (x, top, at) = (x0 + i as f32 * step, height(b, i, n) * tall, cap.0 * tall);
                if top >= 2. {
                    // (Its foot is below the banner's: only the top is round.)
                    let r = bw / 2.;
                    let bar = p.bx(x, h - top, bw, top + r);
                    p.w.paint_quad(fill(bar, col(tone[0], 0.92)).corner_radii(px(r)));
                }
                if at >= 4. {
                    let ch = (bw * 0.28).max(2.5 * k);
                    p.pill(x + bw / 2., h - at - ch * 1.6, bw, ch, tone[4], 0.95);
                }
            }
        }
        // Bricks with their two studs, piled as high as the band; the one on top is thrown up and falls back on the pile.
        "bricks" => {
            let n = a.level.len();
            let step = (x1 - x0) / (n as f32 - 0.1);
            let (bw, bh) = (step * 0.9, (step * 0.42).min(18. * k));
            let most = h * 0.55 * power * on;
            let mut brick = |x: f32, y: f32, t: u32| {
                let sw = bw * 0.26;
                for s in [0.14, 0.6] {
                    p.rect(x + bw * s, y - bh * 0.22, sw, bh * 0.24, mix(t, 0xffffff, 0.25), 1.);
                }
                p.rect(x, y, bw, bh - 1.5 * k, t, 1.);
                p.rect(x, y + bh * 0.74, bw, bh * 0.26 - 1.5 * k, mix(t, 0x000000, 0.22), 1.);
            };
            for (i, cap) in a.level.iter().enumerate() {
                let (x, t) = (x0 + i as f32 * step, PARTY[i % PARTY.len()]);
                let pile = (height(b, i, n) * most / bh).floor();
                for r in 0..pile as usize {
                    brick(x, h - (r + 1) as f32 * bh, t);
                }
                let at = (cap.0 * most).max(pile * bh);
                if at >= bh * 0.8 {
                    brick(x, h - at - bh, tone[4]);
                }
            }
        }
        // Balls landing on the beat, every other one half a beat later; flat for a moment as they land.
        "balls" => {
            let n = a.level.len();
            let step = (x1 - x0) / n as f32;
            for (i, ball) in a.level.iter().enumerate() {
                let u = (a.run[0] + (i % 2) as f32 * 0.5).fract();
                let r = (11. + 5. * ((i * 7) % 5) as f32 / 4.) * k * on;
                let high = ball.0 * h * 0.58;
                let up = 4. * u * (1. - u) * high;
                let land = (1. - (u.min(1. - u) / 0.09)).max(0.) * (high / (h * 0.3)).min(1.) * 0.32;
                let (rw, rh) = (r * (1. + land * 0.8), r * (1. - land));
                let (x, y) = (x0 + (i as f32 + 0.5) * step, h - up - rh);
                p.pill(x, y, rw * 2., rh * 2., PARTY[i % PARTY.len()], 1.);
                p.pill(x - rw * 0.32, y - rh * 0.36, rw * 0.5, rh * 0.36, 0xffffff, 0.75);
            }
        }
        // Three waves one before another: the bass's the furthest and the highest, then the middle's and the high's.
        "waves" => {
            const POINTS: usize = 64;
            for (i, lv) in a.level.iter().enumerate() {
                let (far, run) = (2 - i, a.run[i]);
                let rest = h * (0.05 + 0.04 * far as f32) * on;
                let swing = h * (0.05 + (0.16 + 0.04 * far as f32) * lv.0) * power * on;
                let long = TAU / (h * (1.5 - 0.3 * i as f32));
                let top = |x: f32| {
                    let s = (x * long - run * (1.4 + 0.5 * i as f32)).sin() * 0.62 + (x * long * 1.9 + run * 1.1 + i as f32).sin() * 0.38;
                    h - rest - swing * (0.5 + 0.5 * s)
                };
                let crest: Vec<(f32, f32)> = (0..=POINTS).map(|n| w * n as f32 / POINTS as f32).map(|x| (x, top(x))).collect();
                let mut all = crest.clone();
                all.extend([(w, h), (0., h)]);
                p.shape(&all, mix(tone[[0, 0, 1][i]], 0x000000, [0.45, 0.2, 0.][i]), 0.92);
                p.line(&crest, 2.5 * k, tone[4], 0.85);
            }
        }
        // Six strings across, the low ones thick: each swings as far as its band plucks it.
        "strings" => {
            const POINTS: usize = 72;
            for (i, s) in a.level.iter().enumerate() {
                let y = h * (0.42 + 0.48 * (STRINGS - 1 - i) as f32 / (STRINGS - 1) as f32);
                let far = (s.0 * h * 0.07 * power * on).min(h * 0.06);
                let bends = (i + 2) as f32;
                let beat = (a.run[0] * (30. + 7. * i as f32)).sin();
                let pts: Vec<(f32, f32)> = (0..=POINTS)
                    .map(|n| n as f32 / POINTS as f32)
                    .map(|u| (w * u, y + (PI * bends * u).sin() * far * beat))
                    .collect();
                let thick = (5. - 0.55 * i as f32) * k;
                p.line(&pts, thick, tone[i % 4], (0.45 + 0.5 * s.0) * on);
            }
        }
        // Stage lamps along the top, each turned another way at every beat.
        "beams" => {
            for (i, beam) in a.bits.iter().enumerate() {
                let (x, y) = (w * (i as f32 + 0.5) / BEAMS as f32, 7. * k);
                let a = PI / 2. + beam.turn;
                let long = h * 1.3 / beam.turn.cos().max(0.5);
                let bright = (0.16 + 0.2 * b.level + 0.26 * beat_light(b) * b.bass.min(1.)) * (0.6 + 0.4 * power) * on;
                for (spread, share) in [(0.13, 0.6), (0.075, 0.7)] {
                    let (nx, ny) = (-a.sin() * 4. * k, a.cos() * 4. * k);
                    let end = |v: f32| (x + v.cos() * long, y + v.sin() * long);
                    p.shape(&[(x + nx, y + ny), end(a + spread), end(a - spread), (x - nx, y - ny)], PARTY[beam.tone], bright * share);
                }
                let (dx, dy) = (a.cos(), a.sin());
                let (sx, sy) = (-dy * 7. * k, dx * 7. * k);
                let lamp = |v: f32, s: f32| (x + dx * v * k + sx * s, y + dy * v * k + sy * s);
                p.shape(&[lamp(-9., 0.7), lamp(-9., -0.7), lamp(4., -1.), lamp(4., 1.)], 0x55505f, on);
                p.shape(&[lamp(4., 1.), lamp(4., -1.), lamp(6.5, -0.85), lamp(6.5, 0.85)], PARTY[beam.tone], on);
            }
        }
        "disco" => disco(p, a.run[0], b, g, power, on),
        "floor" => floor(p, b, g, power, on),
        "piano" => piano(p, a, g, power, on),
        "lasers" => lasers(p, a.run[0], b, g, power, on),
        "speakers" | "vinyl" | "crowd" | "boombox" => props(p, a, b, g, power, on, cx),
        // A ring thrown out from the picture at every beat, thinner the further it is.
        "rings" => {
            for r in &a.bits {
                let u = r.age / r.life;
                let out = 1. - (1. - u) * (1. - u);
                let wide = (20. * r.size * (1. - u) * (0.5 + 0.5 * power)).max(1.) * k;
                p.circle(g.from.0, g.from.1, g.r + out * (w - g.from.0) * 0.85, wide, tone[r.tone], (1. - u).powf(1.4) * 0.9 * on);
            }
        }
        // The song's own trace, running off to the left: a mark for each moment, as high above its middle as under it.
        "trace" => {
            let step = (x1 - x0) / (a.level.len().max(3) - 2) as f32;
            let (mid, tall) = (h * 0.46, h * 0.6 * power * on);
            for (i, v) in a.level.iter().enumerate() {
                let x = x1 - (i as f32 + a.run[0] - 1.) * step;
                // (Small at both its ends: a mark never appears or goes at once.)
                let end = ((x - x0) / (step * 8.)).min((x1 - x) / (step * 2.)).clamp(0., 1.);
                let high = (v.0 * tall * end).max(step * 0.5 * end);
                if high > 0.5 {
                    p.pill(x, mid, step * 0.55, high, if v.0 > 0.62 { tone[1] } else { tone[0] }, 0.92 * end);
                }
            }
        }
        _ => {}
    }
}

/// A mirror ball let down on its cord, and the spots its mirrors throw on the wall behind, running with it.
fn disco(p: &mut Pen, turn: f32, b: &Beat, g: &Room, power: f32, on: f32) {
    const ROWS: usize = 11;
    let &Room { w, h, k, x0, x1, .. } = g;
    let r = h * 0.2;
    let (cx, cy) = ((x0 + x1) / 2., (h * 0.36 + r * 1.4) * on - r * 1.4);
    let light = (0.4 + 0.3 * b.level + 0.5 * beat_light(b) * power).min(1.) * on;
    // Two lamps on the ball from above, each another colour every four beats.
    let turns = (b.beats / 4) as usize;
    for (n, x) in [(0, cx - h * 1.15), (3, cx + h * 1.15)] {
        let side = if x < cx { -1. } else { 1. };
        let hex = PARTY[(turns + n) % PARTY.len()];
        p.shape(&[(x - 5. * k, 0.), (x + 5. * k, 0.), (cx + side * r * 0.25, cy - r * 0.97), (cx + side * r * 0.8, cy + r * 0.6)], hex, 0.3 * light);
    }
    // The spots: thrown straight on by the mirrors facing the wall, larger and longer the more they come aslant.
    let mut spots: [Vec<[(f32, f32); 4]>; PARTY.len()] = Default::default();
    for i in 0..96usize {
        let (row, some) = (art::h(i as u32 * 13 + 5) * 7., art::h(i as u32 * 7 + 3));
        let side = (i as f32 * 2.399 + turn).sin_cos();
        if side.1 < 0.16 {
            continue;
        }
        let up = (row - 2.6) * 0.2;
        let far = h * 0.62;
        let (x, y) = (cx + far * side.0 / side.1, cy + far * up / side.1);
        let s = (4. + 5. * some) * k * (0.7 + 0.5 / side.1).min(2.6);
        let long = s * (0.8 + 0.35 / side.1).min(2.4);
        let lean = up * side.0 * s;
        if (-long..w + long).contains(&x) && (-s..h + s).contains(&y) {
            spots[(i + turns) % PARTY.len()].push([(x - long, y - s - lean), (x + long, y - s + lean), (x + long, y + s + lean), (x - long, y + s - lean)]);
        }
    }
    for (some, hex) in spots.iter().zip(PARTY) {
        p.quads(some, hex, 0.85 * light);
    }
    p.line(&[(cx, 0.), (cx, cy - r)], 2.5 * k, 0x8a8696, on);
    // The ball: rows of mirrors on a dark round, each as bright as it faces the lamp (from the upper left, before it);
    // some lit up as they pass it, and some with a colour of the room in them.
    const STEEL: [u32; 7] = [0x3f3c4c, 0x5b586b, 0x7b788e, 0x9f9db2, 0xc3c2d2, 0xe2e2ec, 0xffffff];
    p.dot(cx, cy, r, 0x2c2936, on);
    p.pill(cx, cy - r - 1.5 * k, r * 0.34, r * 0.16, 0x8a8696, on);
    let mut mirrors: [Vec<[(f32, f32); 4]>; STEEL.len() + PARTY.len()] = Default::default();
    for row in 0..ROWS {
        let lat = |v: f32| (v / ROWS as f32 - 0.5) * PI;
        let (top, foot) = (lat(row as f32 + 0.07), lat(row as f32 + 0.93));
        let mid = (top + foot) / 2.;
        let n = ((ROWS * 2) as f32 * mid.cos()).round().max(4.) as usize;
        for i in 0..n {
            let (from, wide) = (turn + TAU * i as f32 / n as f32, TAU / n as f32);
            let at = from + wide / 2.;
            if (at.cos() * mid.cos()) < 0.06 {
                continue;
            }
            // (Not past the ball's edge: a mirror half round it shows only its near half.)
            let edge = |a: f32| if a.cos() < 0. { at.sin().signum() } else { a.sin() };
            let (l, r_) = (edge(from + wide * 0.05), edge(from + wide * 0.95));
            let to = |x: f32, lat: f32| (cx + x * lat.cos() * r, cy + lat.sin() * r);
            let faces = -0.5 * at.sin() * mid.cos() - 0.62 * mid.sin() + 0.6 * at.cos() * mid.cos();
            let own = art::h((row * 41 + i) as u32);
            let lit = (at * 3. + own * TAU).sin();
            let shade = if lit > 0.9 - 0.25 * b.punch.min(1.) {
                STEEL.len() - 1
            } else if own > 0.6 && faces > -0.1 {
                STEEL.len() + (row + i + turns) % PARTY.len()
            } else {
                ((0.12 + 0.62 * faces.max(0.) + 0.4 * own) * 6.).clamp(0., 5.) as usize
            };
            mirrors[shade].push([to(l, top), to(r_, top), to(r_, foot), to(l, foot)]);
        }
    }
    for (some, hex) in mirrors.iter().zip(STEEL.into_iter().chain(PARTY)) {
        p.quads(some, hex, on);
    }
}

/// A dance floor running back from the banner's foot, its squares lit anew at each beat.
fn floor(p: &mut Pen, b: &Beat, g: &Room, power: f32, on: f32) {
    const ROWS: usize = 5;
    let &Room { w, h, .. } = g;
    // (Nearer rows are taller, and all lines run to one point over the middle.)
    let (back, foot) = (h * (0.66 + 0.4 * (1. - on)), h * (1.02 + 0.4 * (1. - on)));
    let y = |v: f32| back + (foot - back) * (v / ROWS as f32).powf(1.45);
    let wide = |y: f32| h * 0.36 * (0.5 + 0.5 * (y - back) / (foot - back));
    let half = (w / 2. / wide(back)).ceil() as i32;
    let glow = (0.45 + 0.55 * beat_light(b)) * (0.6 + 0.4 * power);
    p.rect(0., back, w, foot - back, 0x17151f, 0.94);
    let mut lit: [Vec<[(f32, f32); 4]>; PARTY.len()] = Default::default();
    let mut dim: [Vec<[(f32, f32); 4]>; 2] = Default::default();
    for row in 0..ROWS {
        let (top, low) = (y(row as f32 + 0.05), y(row as f32 + 0.95));
        for i in -half..half {
            let x = |v: f32, y: f32| w / 2. + v * wide(y);
            let q = [(x(i as f32 + 0.04, top), top), (x(i as f32 + 0.96, top), top), (x(i as f32 + 0.96, low), low), (x(i as f32 + 0.04, low), low)];
            if q[1].0 < 0. && q[2].0 < 0. || q[0].0 > w && q[3].0 > w {
                continue;
            }
            let (col, beat) = ((i + 64) as usize, b.beats as usize);
            // (A pattern for four bars, then another: squares in turn, stripes running, here and there.)
            let is_lit = match beat / 16 % 3 {
                0 => (col + row + beat) % 2 == 0,
                1 => (col + beat) % 3 == 0,
                _ => art::h((beat * 97 + col * 13 + row * 5) as u32) > 0.55,
            };
            if is_lit { lit[(col + row * 2 + beat) % PARTY.len()].push(q) } else { dim[(col + row) % 2].push(q) }
        }
    }
    p.quads(&dim[0], 0x2b2838, 1.);
    p.quads(&dim[1], 0x332f42, 1.);
    for (some, hex) in lit.iter().zip(PARTY) {
        p.quads(some, mix(0x2b2838, hex, glow), 1.);
    }
}

/// How wide a piano's key stands (before `k`), and which of seven white ones has a black one after it.
const KEY: f32 = 32.;
const BLACK: [bool; 7] = [true, true, false, true, true, true, false];

/// A keyboard along the foot; what it plays goes up from each key as a bar as long as the key was held.
fn piano(p: &mut Pen, a: &Act, g: &Room, power: f32, on: f32) {
    let &Room { w, h, k, .. } = g;
    let n = a.level.len().max(1);
    let wide = w / n as f32;
    let (tall, lower) = (h * 0.24, h * 0.26 * (1. - on));
    let top = h - tall + lower;
    let mut bars: [Vec<[(f32, f32); 4]>; PARTY.len()] = Default::default();
    for s in &a.bits {
        let (x, y) = ((s.x + 0.14) * wide, top - s.y);
        bars[s.tone].push([(x, y), (x + wide * 0.72, y), (x + wide * 0.72, y + s.size), (x, y + s.size)]);
    }
    for (some, hex) in bars.iter().zip(PARTY) {
        p.quads(some, hex, 0.9 * on * (0.6 + 0.4 * power));
    }
    p.rect(0., top - 4. * k, w, 4. * k, 0x9b2743, 1.);
    p.rect(0., top, w, tall, 0x1b1922, 1.);
    for (i, key) in a.level.iter().enumerate() {
        let (x, down) = (i as f32 * wide, key.0 * 5. * k);
        let hex = mix(0xf6f3ee, PARTY[i % PARTY.len()], key.0);
        let b = p.bx(x + 0.8 * k, top + down, wide - 1.6 * k, tall - 7. * k);
        p.w.paint_quad(fill(b, col(hex, 1.)).corner_radii(px(3. * k)));
        p.rect(x + 1.6 * k, top + tall - 11. * k + down, wide - 3.2 * k, 3.5 * k, mix(hex, 0x4a4356, 0.35), 1.);
    }
    for i in (0..n).filter(|i| BLACK[i % 7]) {
        let x = (i as f32 + 1.) * wide - wide * 0.29;
        let b = p.bx(x, top - 1. * k, wide * 0.58, tall * 0.6);
        p.w.paint_quad(fill(b, col(0x24212c, 1.)).corner_radii(px(3. * k)));
        p.rect(x + wide * 0.1, top, wide * 0.38, tall * 0.5, 0x3d394a, 1.);
    }
}

/// Two fans of thin straight beams from the foot's ends, opening and shutting, each another colour at every beat.
fn lasers(p: &mut Pen, run: f32, b: &Beat, g: &Room, power: f32, on: f32) {
    const RAYS: usize = 7;
    let &Room { h, k, x0, x1, .. } = g;
    let long = (x1 - x0) * 1.3 + h;
    for (n, x) in [x0 + 10. * k, x1 - 10. * k].into_iter().enumerate() {
        let side = if n == 0 { 1. } else { -1. };
        let lean = 0.62 + 0.2 * (run * 0.9 + n as f32 * 1.7).sin();
        let open = (0.25 + 0.5 * (0.5 + 0.5 * (run * 1.3 + n as f32).sin())) * (0.6 + 0.6 * b.level.min(1.));
        let hex = PARTY[(b.beats as usize + n * 3) % PARTY.len()];
        let foot = (x, h - 9. * k);
        let (mut core, mut round) = (Vec::new(), Vec::new());
        for i in 0..RAYS {
            let a = lean + (i as f32 / (RAYS - 1) as f32 - 0.5) * open;
            let way = (a.cos() * side, -a.sin());
            let end = (foot.0 + way.0 * long, foot.1 + way.1 * long);
            for (list, wide) in [(&mut core, 0.9 * k), (&mut round, 2.8 * k)] {
                let (nx, ny) = (-way.1 * wide, way.0 * wide);
                list.push([(foot.0 + nx, foot.1 + ny), (end.0 + nx, end.1 + ny), (end.0 - nx, end.1 - ny), (foot.0 - nx, foot.1 - ny)]);
            }
        }
        let bright = (0.35 + 0.65 * beat_light(b)) * (0.55 + 0.45 * power) * on;
        p.quads(&round, hex, 0.45 * bright);
        p.quads(&core, mix(hex, 0xffffff, 0.55), 0.95 * bright);
        p.pill(foot.0, h - 4. * k, 30. * k, 12. * k, 0x4a4656, on);
        p.dot(foot.0, foot.1, 4.5 * k, hex, on);
    }
}

/// The things drawn by hand (drawn.rs): party loudspeakers, a record, the front row of a concert, a boombox.
fn props(p: &mut Pen, a: &Act, b: &Beat, g: &Room, power: f32, on: f32, cx: &mut App) {
    use drawn::{Hold, stretched, turned};
    let &Room { h, k, x0, x1, .. } = g;
    let (kick, light) = (b.kick * (0.5 + 0.5 * power), beat_light(b));
    let bass = kick * (0.4 + 0.6 * b.bass.min(1.));
    let t = a.run[0];
    // (Each comes up from below the foot.)
    let below = (1. - on) * h;
    // From side to side with the beat.
    let side = (PI * (b.beats as f32 % 2. + (b.since / b.gap.max(0.25)).min(1.))).cos();
    match a.kind {
        "speakers" => {
            let n = ((x1 - x0) / (h * 0.62)).floor().clamp(1., 5.) as usize;
            let step = (x1 - x0) / n as f32;
            for i in 0..n {
                let unit = h * if i % 2 == 0 { 0.74 } else { 0.6 } / 1000.;
                let foot = (x0 + step * (i as f32 + 0.5), h + 4. * k + below);
                drawn::stage("speaker", p.w, p.o, foot, (600., 1130.), unit, cx, |s| {
                    let lean = 0.03 * side * if i % 2 == 0 { 1. } else { -1. } * power;
                    let body = Hold { about: (600., 1130.), turn: lean, stretch: (1. + 0.05 * bass, 1. - 0.07 * bass), shift: (0., 0.) };
                    s.put("cabinet", &[body], 1.);
                    s.grow("big-cone", 1. + 0.12 * bass, &[body]);
                    s.grow("small-cone", 1. + 0.1 * kick * b.mid.min(1.), &[body]);
                    s.put("lamps-on", &[body], light);
                    let u = (b.since / 0.32).min(1.);
                    s.fade_grow("wave-big", 0.9 + 0.22 * u, (1. - u) * (b.bass * 1.6).min(1.), &[body]);
                });
            }
        }
        "vinyl" => {
            let unit = h * 0.82 / 450.;
            drawn::stage("vinyl", p.w, p.o, ((x0 + x1) / 2., h * 1.02 + below * 0.9), (560., 640.), unit, cx, |s| {
                let turn = turned((560., 640.), t * TAU * 0.42 % TAU);
                s.put("disc-piece", &[turn], 1.);
                s.put("label", &[turn, stretched((560., 640.), 1. + 0.05 * bass, 1. + 0.05 * bass)], 1.);
                s.put("shine", &[], 1.);
                s.put("spindle", &[], 1.);
                s.put("arm", &[turned((1050., 300.), 0.008 * (t * 2.6).sin() + 0.006 * kick)], 1.);
            });
        }
        "crowd" => {
            const ARMS: [&str; 6] = ["arm-1", "arm-2", "arm-4", "arm-6", "arm-5", "arm-3"];
            // Two rows: the further one smaller, and between the nearer one's.
            for (row, tall) in [(1, 0.5), (0, 0.66)] {
                let step = h * 0.36 * tall / 0.6;
                let n = ((x1 - x0) / step).floor().max(1.) as usize;
                for i in 0..n {
                    let own = art::h((i * 7 + row * 31) as u32);
                    let name = ARMS[(i * 5 + row * 2 + i / 6) % ARMS.len()];
                    let x = x0 + step * (i as f32 + 0.35 + 0.5 * row as f32) + (own - 0.5) * step * 0.3;
                    let up = h * 0.04 * kick * (0.6 + own * 0.8);
                    let unit = h * tall * (0.88 + 0.2 * own) / 480.;
                    let root = drawn::foot_of(name);
                    // (The two arms of the heart stand far apart: they lean less.)
                    let lean = if name == "arm-6" { 0.4 } else { 1. };
                    drawn::stage("crowd", p.w, p.o, (x, h + h * 0.05 - up + below), root, unit, cx, |s| {
                        s.put(name, &[turned(root, 0.2 * side * (0.75 + 0.5 * own) * (0.5 + 0.5 * power) * lean + (own - 0.5) * 0.12 * lean)], 1.);
                    });
                }
            }
        }
        "boombox" => {
            // (Its handle and most of its antenna in sight, and room for the hop.)
            let unit = (h * 0.88 / 850.).min((x1 - x0) * 0.8 / 1000.);
            // (Off the ground after each beat, down for the next.)
            let u = (b.since / b.gap.max(0.25)).min(1.);
            let hop = (PI * ((u - 0.12) / 0.8).clamp(0., 1.)).sin() * h * 0.07 * power * (b.bass * 1.5).min(1.);
            drawn::stage("boombox", p.w, p.o, ((x0 + x1) / 2., h - 2. * k - hop + below), (600., 1000.), unit, cx, |s| {
                let body = Hold { about: (600., 1000.), turn: 0.022 * side * power, stretch: (1. + 0.04 * bass, 1. - 0.06 * bass), shift: (0., 0.) };
                s.put("antenna", &[body], 1.);
                s.put("handle", &[body], 1.);
                s.put("shell-piece", &[body], 1.);
                for name in ["cone-left", "cone-right"] {
                    s.grow(name, 1. + 0.12 * bass, &[body]);
                }
                for name in ["reel-left", "reel-right"] {
                    s.spin(name, -t * 1.9, &[body]);
                }
                s.put("window", &[body], 1.);
                for (i, name) in ["level-1", "level-2", "level-3", "level-4", "level-5"].into_iter().enumerate() {
                    s.put(name, &[body], ((b.level.max(kick * b.bass) * 6. - i as f32) * 1.5).clamp(0., 1.));
                }
                let u = (b.since / 0.34).min(1.);
                for name in ["wave-left", "wave-right"] {
                    s.fade_grow(name, 0.85 + 0.3 * u, (1. - u) * (b.bass * 1.6).min(1.), &[body]);
                }
            });
        }
        _ => {}
    }
}

fn step_air(a: &mut Act, b: &Beat, dt: f32, g: &Room, power: f32) {
    let hit = a.hit(b);
    let &Room { w, h, k, .. } = g;
    match a.kind {
        // Out from the picture and toward the eye (x and depth move together), at the bass's speed, with a small wobble of
        // their own; from the eye's plane one starts again. (`x` its way, `y` how far off that, `age` its depth of 200.)
        "sparks" => {
            let n = ((w * h / 2_400.) as usize).clamp(24, 220);
            let fresh = || Bit { x: rnd(-PI * 0.97, 0.2), y: rnd(10., 120.), age: rnd(0., 200.), vy: rnd(1.1, 1.45), turn: rnd(0., 1.), spin: rnd(0.1, 0.25), size: rnd(0.05, 0.4), tone: usize::from(rnd(0., 1.) < 0.4), ..Bit::default() };
            while a.bits.len() < n {
                a.bits.push(fresh());
            }
            a.bits.truncate(n);
            for s in &mut a.bits {
                s.age += (s.vy * b.punch).max(0.15) * dt * 60.;
                s.turn += s.spin * (0.025 + 0.375 * b.punch) * dt * 60.;
                if s.age > 196. {
                    *s = Bit { age: 0., ..fresh() };
                }
            }
        }
        // Shot up from both ends of the foot at a beat, and fluttering down.
        "confetti" => {
            if hit && a.bits.len() < 170 {
                let n = (6. + 20. * b.bass.min(1.) * power) as usize;
                for i in 0..n {
                    let left = i % 2 == 0;
                    let up = rnd(1.5, 3.) * h;
                    a.bits.push(Bit {
                        x: if left { g.x0 } else { w - 12. * k },
                        y: h + 6. * k,
                        vx: rnd(0.15, 2.3) * h * if left { 1. } else { -1. },
                        vy: -up,
                        size: rnd(4.5, 8.) * k,
                        turn: rnd(0., TAU),
                        spin: rnd(4., 11.) * if rnd(0., 1.) < 0.5 { -1. } else { 1. },
                        life: rnd(1.9, 3.2),
                        tone: i % (PARTY.len() + 1),
                        ..Bit::default()
                    });
                }
            }
            for c in &mut a.bits {
                c.age += dt;
                // (Paper: the air stops it soon, and it sinks at one speed, swaying.)
                c.vy += h * 2.4 * dt;
                let drag = (-dt * 1.9).exp();
                (c.vx, c.vy) = (c.vx * drag, (c.vy * drag).min(h * 0.42));
                c.turn += c.spin * dt;
                c.x += (c.vx + (c.turn * 0.5).sin() * 26. * k) * dt;
                c.y += c.vy * dt;
            }
            a.bits.retain(|c| c.age < c.life && c.y < h + 20. * k);
        }
        // One bursts at every other beat, at every beat of a loud part: out fast, soon slowed by the air, and sinking.
        "fireworks" => {
            if hit && (b.beats % 2 == 0 || b.drop > 0.5) && a.bits.len() < 170 {
                let (x, y, big) = (rnd(0.06, 0.94) * w, rnd(0.14, 0.5) * h, rnd(0.7, 1.15) * (0.6 + 0.4 * power));
                let (tone, n) = (rnd(0., PARTY.len() as f32 - 0.01) as usize, 30);
                for i in 0..n {
                    let (way, far) = (TAU * (i as f32 + rnd(-0.2, 0.2)) / n as f32, if i % 3 == 0 { 0.55 } else { rnd(0.88, 1.) });
                    let v = h * 1.5 * big * far;
                    a.bits.push(Bit { x, y, vx: way.cos() * v, vy: way.sin() * v, size: rnd(1.6, 2.6) * k, life: rnd(0.85, 1.3), tone: if i % 3 == 0 { PARTY.len() } else { tone }, ..Bit::default() });
                }
            }
            for s in &mut a.bits {
                s.age += dt;
                let drag = (-dt * 3.6).exp();
                (s.vx, s.vy) = (s.vx * drag, s.vy * drag + h * 0.55 * dt);
                (s.x, s.y) = (s.x + s.vx * dt, s.y + s.vy * dt);
            }
            a.bits.retain(|s| s.age < s.life);
        }
        // Notes shot out of the picture at each beat, the more the harder it hits: off fast, soon slowed, then sinking slowly.
        "shoot" => {
            if hit {
                let n = (3. + 7. * b.bass.min(1.) * power) as usize;
                for i in 0..n {
                    if a.bits.len() >= 60 {
                        break;
                    }
                    // (Spread over the open side, so that no two leave on one another.)
                    let way = -PI * (0.02 + 0.8 * (i as f32 + rnd(0.1, 0.9)) / n as f32);
                    let v = rnd(2.2, 4.4) * h * (0.65 + 0.35 * power);
                    a.bits.push(Bit {
                        x: g.from.0 + way.cos() * g.r,
                        y: g.from.1 + way.sin() * g.r,
                        vx: way.cos() * v * 1.7,
                        vy: way.sin() * v * 0.8,
                        size: rnd(30., 58.) * k,
                        spin: rnd(-1.3, 1.3),
                        life: rnd(1.5, 2.4),
                        tone: rnd(0., NOTES.len() as f32 - 0.01) as usize,
                        ..Bit::default()
                    });
                }
            }
            for s in &mut a.bits {
                s.age += dt;
                let drag = (-dt * 2.3).exp();
                (s.vx, s.vy) = (s.vx * drag, s.vy * drag + h * 0.35 * dt);
                (s.x, s.y) = (s.x + s.vx * dt, s.y + s.vy * dt);
                s.turn += s.spin * dt;
            }
            a.bits.retain(|s| s.age < s.life && s.x < w + s.size);
        }
        // Up from the picture and the foot at each beat, swaying.
        "notes" => {
            if hit {
                for i in 0..1 + (1.4 * b.bass.min(1.) * power + w / (900. * k)) as usize {
                    if a.bits.len() < 40 {
                        let near = i == 0;
                        a.bits.push(Bit {
                            x: if near { g.from.0 + rnd(0.3, 1.1) * g.r } else { rnd(0.12, 0.98) * w },
                            y: if near { g.from.1 - g.r * 0.9 } else { h + 24. * k },
                            vy: rnd(0.22, 0.36) * h,
                            size: rnd(34., 62.) * k,
                            turn: rnd(0., TAU),
                            spin: rnd(1.6, 2.8),
                            life: rnd(2.4, 3.4),
                            tone: rnd(0., NOTES.len() as f32 - 0.01) as usize,
                            ..Bit::default()
                        });
                    }
                }
            }
            for s in &mut a.bits {
                s.age += dt;
                s.turn += s.spin * dt;
                s.y -= (s.vy + 0.3 * h * b.punch * power) * dt;
                s.x += s.turn.cos() * 20. * k * dt;
            }
            a.bits.retain(|s| s.age < s.life && s.y > -s.size);
        }
        // Rising from the foot; a beat bursts a few of the highest and blows new ones.
        "bubbles" => {
            let n = ((w / (34. * k)) as usize).clamp(8, 34);
            if a.bits.is_empty() {
                a.bits = (0..n).map(|_| bubble(w, h, k, rnd(0.1, 1.))).collect();
            }
            if hit {
                let mut left = 1 + (3. * b.bass.min(1.) * power) as usize;
                for s in a.bits.iter_mut().filter(|s| s.life == 0. && s.y < h * 0.62) {
                    if left > 0 && rnd(0., 1.) < 0.5 {
                        (s.life, s.age, left) = (0.28, 0., left - 1);
                    }
                }
            }
            for s in &mut a.bits {
                if s.life > 0. {
                    s.age += dt;
                } else {
                    s.turn += s.spin * dt;
                    s.y -= (s.vy + 46. * k * b.punch * power) * dt;
                    s.x += s.turn.sin() * 11. * k * dt;
                }
                if s.y < -s.size * 2. || (s.life > 0. && s.age >= s.life) {
                    *s = bubble(w, h, k, 1.);
                }
            }
        }
        // Lit here and there at a beat: quickly large, then slowly gone.
        "stars" => {
            if hit {
                for _ in 0..(3. + 9. * b.bass.min(1.) * power) as usize {
                    a.bits.push(Bit { x: rnd(0.02, 0.98) * w, y: rnd(0.05, 0.72) * h, size: rnd(7., 19.) * k * (0.6 + 0.4 * power), age: -rnd(0., 0.09), life: rnd(0.45, 0.95), tone: [4, 0, 1, 3][rnd(0., 3.99) as usize], spin: rnd(-0.5, 0.5), ..Bit::default() });
                }
            }
            for s in &mut a.bits {
                s.age += dt;
                s.turn += s.spin * dt;
            }
            a.bits.retain(|s| s.age < s.life);
        }
        _ => {}
    }
}

/// A new bubble, `down` of the height down (1: at the foot, about to rise).
fn bubble(w: f32, h: f32, k: f32, down: f32) -> Bit {
    let size = rnd(4., 13.) * k;
    Bit { x: rnd(0., w), y: h * down + if down >= 1. { size + rnd(0., 40.) * k } else { 0. }, vy: rnd(20., 46.) * k, size, turn: rnd(0., TAU), spin: rnd(1., 2.4), tone: rnd(0., 3.99) as usize, ..Bit::default() }
}

fn paint_air(p: &mut Pen, a: &Act, b: &Beat, g: &Room, hex: u32, cx: &mut App) {
    let tone = tones(hex);
    let &Room { w, h, k, from, .. } = g;
    let party = [PARTY[0], PARTY[1], PARTY[2], PARTY[3], PARTY[4], PARTY[5], 0xffffff];
    let hues = if matches!(a.kind, "confetti" | "fireworks") { party } else { [tone[0], tone[1], tone[2], tone[3], tone[4], 0, 0] };
    let mut some: [Vec<[(f32, f32); 4]>; 7] = Default::default();
    match a.kind {
        // Each a streak along its way: thin at its tail, widest near its head; longer the nearer and the faster.
        "sparks" => {
            for s in &a.bits {
                let way = s.x + (TAU * s.turn).sin() * s.size * (0.1 + 0.9 * b.punch) * 0.3;
                let at = |l: f32| {
                    let reach = s.y * k * (l / 200.) * (150. / (200. - l).max(4.));
                    (from.0 + way.cos() * reach * 1.6, from.1 + way.sin() * reach)
                };
                let (head, mut tail) = (at(s.age), at((s.age - 5. - 9. * b.punch).max(0.)));
                let (mut dx, mut dy) = (head.0 - tail.0, head.1 - tail.1);
                let mut len = dx.hypot(dy);
                // (No longer than a dash: close to the eye they would cut across whoever stands in the banner.)
                let most = (7. + 15. * b.punch) * k;
                if len > most {
                    (dx, dy) = (dx * most / len, dy * most / len);
                    (tail, len) = ((head.0 - dx, head.1 - dy), most);
                }
                if len < 0.5 || !(-40. ..=w + 40.).contains(&head.0) || !(-40. ..=h + 40.).contains(&head.1) {
                    continue;
                }
                let wide = (0.4 + 2.2 * (s.age / 200.).powi(2)) * k;
                let (nx, ny) = (-dy / len * wide, dx / len * wide);
                let mid = (tail.0 + dx * 0.75, tail.1 + dy * 0.75);
                some[if s.tone == 0 { 4 } else { 0 }].push([tail, (mid.0 + nx, mid.1 + ny), head, (mid.0 - nx, mid.1 - ny)]);
            }
        }
        // A slip of paper turning over: as wide as it faces the eye.
        "confetti" => {
            for c in &a.bits {
                let face = c.turn.cos();
                let small = ((c.life - c.age) / 0.35).clamp(0., 1.);
                let (hw, hh) = (c.size * small * (0.15 + 0.85 * face.abs()), c.size * small * 0.62);
                let (cs, sn) = ((c.turn * 0.37).cos(), (c.turn * 0.37).sin());
                let at = |x: f32, y: f32| (c.x + x * cs - y * sn, c.y + x * sn + y * cs);
                some[c.tone].push([at(-hw, -hh), at(hw, -hh), at(hw, hh), at(-hw, hh)]);
            }
        }
        // A streak along its way, shorter as it slows, small at its end.
        "fireworks" => {
            for s in &a.bits {
                let left = 1. - s.age / s.life;
                let v = s.vx.hypot(s.vy).max(1.);
                let (dx, dy) = (s.vx / v, s.vy / v);
                let (long, wide) = ((v * 0.05).clamp(2.5 * k, 26. * k), s.size * (left * 2.).min(1.));
                some[s.tone].push([(s.x - dx * long, s.y - dy * long), (s.x - dy * wide, s.y + dx * wide), (s.x + dx * wide, s.y + dy * wide), (s.x + dy * wide, s.y - dx * wide)]);
            }
        }
        "notes" | "shoot" => {
            // (All on one stage, its unit the size of the largest.)
            let unit = 62. * k / 300.;
            drawn::stage("notes", p.w, p.o, (0., 0.), (0., 0.), unit, cx, |st| {
                for s in &a.bits {
                    let (u, big) = (s.age / s.life, s.size / (62. * k));
                    let pop = 1. + 0.12 * b.punch.min(1.);
                    st.loose(NOTES[s.tone], (s.x / unit, s.y / unit), if a.kind == "shoot" { s.turn * 0.5 } else { s.turn.sin() * 0.28 }, big * pop * (u * 9.).min(1.), ((1. - u) * 3.).min(1.) * a.on);
                }
            });
        }
        "bubbles" => {
            for s in &a.bits {
                if s.life > 0. {
                    // (Burst: a few drops flying off its edge.)
                    let u = (s.age / s.life).clamp(0., 1.);
                    for n in 0..6 {
                        let way = TAU * n as f32 / 6. + s.turn;
                        let r = s.size * (1. + 0.9 * u);
                        p.dot(s.x + way.cos() * r, s.y + way.sin() * r, s.size * 0.18 * (1. - u), tone[4], a.on);
                    }
                    continue;
                }
                p.dot(s.x, s.y, s.size, tone[s.tone], 0.16 * a.on);
                p.circle(s.x, s.y, s.size, (1.6 * k).max(1.), tone[4], 0.85 * a.on);
                p.dot(s.x - s.size * 0.38, s.y - s.size * 0.4, s.size * 0.2, 0xffffff, 0.95 * a.on);
            }
        }
        // Four points, each drawn as two thin diamonds across each other.
        "stars" => {
            for s in a.bits.iter().filter(|s| s.age > 0.) {
                let u = s.age / s.life;
                let big = if u < 0.18 { u / 0.18 } else { 1. - ((u - 0.18) / 0.82).powi(2) };
                let (r, thin) = (s.size * big, s.size * big * 0.2);
                let (cs, sn) = (s.turn.cos(), s.turn.sin());
                let at = |x: f32, y: f32| (s.x + x * cs - y * sn, s.y + x * sn + y * cs);
                some[s.tone].push([at(0., -r), at(thin, 0.), at(0., r), at(-thin, 0.)]);
                some[s.tone].push([at(-r * 0.75, 0.), at(0., -thin), at(r * 0.75, 0.), at(0., thin)]);
            }
        }
        _ => {}
    }
    for (some, hue) in some.iter().zip(hues) {
        p.quads(some, hue, 0.95 * a.on);
    }
}

/// How large things are in a box this high.
fn scale(h: f32) -> f32 {
    (h / 290.).clamp(0.55, 1.2)
}

/// The song at the back of the banner, behind its effect, from past the profile's picture (its middle `from` in the
/// banner, `r` its radius) to the right.
pub fn back(user: i64, b: Beat, hex: u32, power: f32, from: (f32, f32), r: f32) -> AnyElement {
    let kind = pick(user).0;
    box_of(move |p, w, h, songs, cx| {
        let k = scale(h);
        let g = Room { w, h, k, x0: from.0 + r + 28. * k, x1: w - 28. * k, from, r };
        let s = songs.entry("banner").or_default();
        let dt = gone(&mut s.last.0);
        s.turns.step(&b);
        s.back.go(if kind == "auto" { s.turns.of(&BACKS, BACK_STEP) } else { kind }, dt);
        step_back(&mut s.back, &b, dt, &g, power);
        paint_back(p, &s.back, &b, &g, hex, power, cx);
    })
}

/// The song in the air over the banner, before its effect.
pub fn air(user: i64, b: Beat, hex: u32, power: f32, from: (f32, f32), r: f32) -> AnyElement {
    let kind = pick(user).1;
    box_of(move |p, w, h, songs, cx| {
        let k = scale(h);
        let g = Room { w, h, k, x0: from.0 + r + 28. * k, x1: w - 28. * k, from, r };
        let s = songs.entry("banner").or_default();
        let dt = gone(&mut s.last.1);
        s.air.go(if kind == "auto" { s.turns.of(&AIRS, AIR_STEP) } else { kind }, dt);
        step_air(&mut s.air, &b, dt, &g, power);
        if s.air.kind != "none" {
            p.glow(from.0, from.1, w * 0.35, hex, 0.3 * b.punch * power);
        }
        paint_air(p, &s.air, &b, &g, hex, cx);
    })
}

fn gone(last: &mut f32) -> f32 {
    let t = now();
    (t - std::mem::replace(last, t)).clamp(0., 0.05)
}

fn box_of(paint: impl Fn(&mut Pen, f32, f32, &mut HashMap<&'static str, Song>, &mut App) + 'static) -> AnyElement {
    canvas(|_, _, _| {}, move |bounds: Bounds<Pixels>, _, window, cx| {
        let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        window.with_content_mask(Some(ContentMask { bounds }), |win| {
            let mut p = Pen { w: win, o: bounds.origin };
            SONGS.with(|s| paint(&mut p, w, h, &mut s.borrow_mut(), cx));
        });
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The colour a tile is shown in.
const SAMPLE: u32 = 0xe8983a;
/// The moment of the sample song a still tile shows, and how long it has played by then.
const STILL: f32 = 3.95;
const PLAYED: f32 = 3.;

/// A kind on its tile, as a sample song would move it: playing, or as it is a moment into it.
pub fn tile(kind: &'static str, behind: bool, moving: bool) -> AnyElement {
    let paint = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
        let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let g = Room { w, h, k: 0.42, x0: 8., x1: w - 8., from: (w * if behind { 0.5 } else { 0.2 }, h * if behind { 0.5 } else { 0.95 }), r: 6. };
        let step = |a: &mut Act, t: f32, dt: f32| {
            let b = crate::beat::sample(t);
            a.go(kind, dt.max(0.001));
            if behind { step_back(a, &b, dt, &g, 1.) } else { step_air(a, &b, dt, &g, 1.) }
            b
        };
        window.with_content_mask(Some(ContentMask { bounds }), |win| {
            let mut p = Pen { w: win, o: bounds.origin };
            let mut show = |a: &Act, b: &Beat| if behind { paint_back(&mut p, a, b, &g, SAMPLE, 1., cx) } else { paint_air(&mut p, a, b, &g, SAMPLE, cx) };
            let warm = |a: &mut Act, t: f32| (0..(PLAYED * 30.) as usize).map(|n| step(a, t - PLAYED + n as f32 / 30., 1. / 30.)).last().unwrap_or_default();
            if moving {
                SONGS.with(|s| {
                    let mut s = s.borrow_mut();
                    let s = s.entry(kind).or_default();
                    let a = if behind { &mut s.back } else { &mut s.air };
                    let t = now();
                    if a.kind.is_empty() {
                        warm(a, t);
                        s.last.0 = t;
                    }
                    let b = step(a, t, (t - std::mem::replace(&mut s.last.0, t)).clamp(0., 0.05));
                    show(a, &b);
                });
            } else {
                let mut a = Act::default();
                let b = warm(&mut a, STILL);
                show(&a, &b);
            }
        });
    };
    if moving {
        crate::motion::here(move |bounds, _, window, cx| {
            paint(bounds, window, cx);
            crate::kit::looping()
        })
        .absolute()
        .inset_0()
        .into_any_element()
    } else {
        canvas(|_, _, _| (), move |bounds, _, window, cx| paint(bounds, window, cx)).absolute().inset_0().into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{AIR_STEP, AIRS, Act, BACK_STEP, BACKS, CHANGES, Room, Turns, step_air, step_back};
    use crate::beat::sample;

    #[test]
    fn a_song_goes_through_every_kind() {
        let mut t = Turns::default();
        let mut seen = std::collections::HashSet::new();
        for beats in 0..CHANGES * 24 {
            t.step(&crate::beat::Beat { beats, ..Default::default() });
            seen.insert(t.of(&BACKS, BACK_STEP));
            seen.insert(t.of(&AIRS, AIR_STEP));
        }
        assert_eq!(seen.len(), BACKS.len() + AIRS.len() - 4);
        assert!(!seen.contains("auto") && !seen.contains("none"));
    }

    #[test]
    fn the_one_there_goes_before_the_next_comes() {
        let mut a = Act::default();
        for _ in 0..30 {
            a.go("bars", 0.02);
        }
        assert_eq!((a.kind, a.on), ("bars", 1.));
        a.go("waves", 0.1);
        assert!(a.kind == "bars" && a.on < 1.);
        for _ in 0..40 {
            a.go("waves", 0.02);
        }
        assert_eq!((a.kind, a.on), ("waves", 1.));
    }

    /// Ten minutes of a song in a wide banner and in a narrow one, and with nothing playing: nothing grows without end or
    /// leaves the numbers.
    #[test]
    fn nothing_piles_up() {
        for (w, h) in [(1500., 290.), (300., 162.)] {
            let g = Room { w, h, k: 1., x0: 230., x1: w - 28., from: (100., 280.), r: 68. };
            for (behind, kind) in BACKS.map(|k| (true, k)).into_iter().chain(AIRS.map(|k| (false, k))) {
                let mut a = Act::default();
                for n in 0..36_000 {
                    let b = if n < 30_000 { sample(n as f32 / 60.) } else { crate::beat::Beat { since: 9., gap: 0.5, ..Default::default() } };
                    a.go(kind, 1. / 60.);
                    if behind { step_back(&mut a, &b, 1. / 60., &g, 1.) } else { step_air(&mut a, &b, 1. / 60., &g, 1.) }
                    assert!(a.bits.len() <= 220 && a.level.len() <= 112, "{kind}");
                }
                assert!(a.bits.iter().all(|b| b.x.is_finite() && b.y.is_finite()) && a.level.iter().all(|l| l.0.is_finite()) && a.run.iter().all(|r| r.is_finite()), "{kind}");
            }
        }
    }
}
