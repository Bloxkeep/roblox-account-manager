// The profile's decorations (own profile, kept in Bloxkeep only): a theme playing over the banner (snow and a snowman at
// Christmas, bats and a ghost at Halloween, fireworks and lanterns at Tết…) and a ring round the picture, picked in a
// small panel from the banner's buttons, or following the season by itself.
//
// The banners are painted ones, got from their packs (effect.rs), but for two pixel scenes (deco/pixel.rs). The rings are
// drawn here: shapes with a dark outline, lines, dots and soft shadows for the glows, anew at each frame from the time
// alone (art.rs, rings_a/b/c.rs). No picture is made or kept for them, so a ring costs no memory while it plays and
// stays sharp at any size. All move at 60 frames a second at most, only while the window is in front (kit::looping),
// else they stand still.
//
// Each box is painted where it lies (motion::here), under the banner's buttons and the picture it rings, anew at each
// frame while the page is kept as drawn: its frames draw the window again, not the page (the profile's page was made
// and laid out over again 60 times a second while a theme played).
use std::{cell::RefCell, f32::consts::{PI, TAU}, time::Instant};

use gpui_kit::{prelude::*, *};
use serde_json::json;

pub(crate) mod art;
mod pixel;
pub(crate) mod season;
pub(crate) mod rings_a;
pub(crate) mod rings_b;
mod rings_c;

/// The themes: their name, and the ring a pick of the theme brings with it.
pub const THEMES: [(&str, &str); 23] = [
    ("none", "none"),
    ("xmas", "lights"),
    ("halloween", "bats"),
    ("tet", "mai"),
    ("valentine", "hearts"),
    ("space", "orbit"),
    ("sakura", "petals"),
    ("autumn", "leaves"),
    ("summer", "sun"),
    ("midautumn", "midautumn"),
    ("party", "party"),
    ("ocean", "ocean"),
    ("music", "music"),
    ("garden", "bee"),
    ("sky", "rainbow"),
    ("candy", "donut"),
    ("aurora", "aurora"),
    ("neon", "neon"),
    ("storm", "electric"),
    ("fireflies", "fireflies"),
    ("embers", "fire"),
    ("rain", "cat"),
    ("lighthouse", "ocean"),
];
/// "roblox" is the profile frame they wear on Roblox (Roblox Plus), drawn into their picture by Roblox: offered only
/// to an account that wears one, and nothing is drawn round it here.
pub const RINGS: [&str; 27] = [
    "none", "roblox", "classic", "lights", "frost", "bats", "pumpkin", "cat", "mai", "midautumn", "hearts", "party", "orbit", "petals", "leaves", "ocean", "music", "bee", "rainbow", "donut",
    "sun", "aurora", "neon", "electric", "fireflies", "fire", "glitch",
];

/// The rooms: a picture of a room behind the profile, in the banner's place: the moving pixel ones
/// (scenes/pixel/room-<id>.png, pixel_room.rs); the painted ones aren't listed here (`room_ids`). "roblox" is the avatar
/// background they put on in Roblox (Roblox's, seen everywhere): offered only to an account that has one.
pub const ROOMS: [&str; 7] = ["none", "roblox", "attic", "cabin", "arcade", "space", "aquarium"];

/// The themes that are a whole place (a sky, a sea, a stage) with nothing that moves in front of one: worn instead of
/// a room, not over it.
pub const PLACE_ONLY: [&str; 7] = ["space", "summer", "ocean", "sky", "aurora", "neon", "storm"];

/// Whether the theme has things to play over a room (snow, leaves, lanterns, fireflies…).
pub fn over_room(theme: &str) -> bool {
    theme != "none" && !PLACE_ONLY.contains(&theme)
}

/// How strongly the profile moves with its song: off, or light to strong (kept per account; medium until set).
pub const PULSES: [&str; 4] = ["off", "light", "medium", "strong"];

pub fn pulse(user: i64) -> &'static str {
    #[cfg(feature = "shot")]
    if let Ok(v) = std::env::var("BLOXKEEP_SHOT_PULSE") {
        return known(&PULSES, Some(&v)).unwrap_or("medium");
    }
    known(&PULSES, crate::prefs::get(&format!("profilePulse:{user}")).as_ref().and_then(|v| v.as_str())).unwrap_or("medium")
}

pub fn keep_pulse(user: i64, v: &str) {
    crate::prefs::set(&format!("profilePulse:{user}"), json!(v));
}

/// The pulse's strength, 0 when off.
pub fn power(pulse: &str) -> f32 {
    match pulse {
        "light" => 0.45,
        "medium" => 0.75,
        "strong" => 1.,
        _ => 0.,
    }
}

/// What the account picked: the theme, the ring, the room, and whether the season picks for it on its days.
#[derive(Clone, Copy, PartialEq)]
pub struct Pick {
    pub theme: &'static str,
    pub ring: &'static str,
    pub room: &'static str,
    pub season: bool,
}

fn known(list: &[&'static str], v: Option<&str>) -> Option<&'static str> {
    v.and_then(|v| list.iter().copied().find(|t| *t == v))
}

/// Every room id: these, then the painted rooms (effect/room.rs).
pub fn room_ids() -> Vec<&'static str> {
    ROOMS.iter().copied().chain(crate::effect::rooms()).collect()
}

/// Every theme id: the themes (most of them drawn in a pack of the same id), then the effects (scenes/effects).
pub fn theme_ids() -> Vec<&'static str> {
    THEMES.iter().map(|t| t.0).chain(crate::effect::ids().filter(|id| !THEMES.iter().any(|t| t.0 == *id))).collect()
}

pub fn pick(user: i64) -> Pick {
    #[cfg(feature = "shot")]
    if let Ok(v) = std::env::var("BLOXKEEP_SHOT_DECO") {
        let mut it = v.split('|');
        let theme = known(&theme_ids(), it.next()).unwrap_or("none");
        let ring = known(&RINGS, it.next()).unwrap_or("none");
        let room = known(&room_ids(), it.next()).unwrap_or("none");
        return Pick { theme, ring, room, season: false };
    }
    let kept = crate::prefs::get(&format!("profileDeco:{user}"));
    // (Before the panel there was one ring, on or off: on is the classic one.)
    let old_ring = crate::prefs::get(&format!("profileRing:{user}")).and_then(|v| v.as_bool()).unwrap_or(false);
    let Some(kept) = kept else { return Pick { theme: "none", ring: if old_ring { "classic" } else { "none" }, room: "none", season: false } };
    Pick {
        theme: known(&theme_ids(), kept.get("theme").and_then(|v| v.as_str())).unwrap_or("none"),
        ring: known(&RINGS, kept.get("ring").and_then(|v| v.as_str())).unwrap_or("none"),
        room: known(&room_ids(), kept.get("room").and_then(|v| v.as_str())).unwrap_or("none"),
        season: kept.get("season").and_then(|v| v.as_bool()).unwrap_or(false),
    }
}

/// What any account here wears of the themes and rooms, each once: the season's theme too, where one follows it.
pub fn worn() -> Vec<&'static str> {
    let (themes, rooms) = (theme_ids(), room_ids());
    let word = |v: &serde_json::Value, k: &str| v.get(k).and_then(|t| t.as_str()).map(str::to_owned);
    let mut out: Vec<&'static str> = crate::prefs::starting("profileDeco:")
        .iter()
        .flat_map(|v| {
            let season = if v.get("season").and_then(|s| s.as_bool()) == Some(true) { season::today().profile } else { None };
            [season.or_else(|| known(&themes, word(v, "theme").as_deref())), known(&rooms, word(v, "room").as_deref()).filter(|r| crate::effect::is_room(r))]
        })
        .flatten()
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Whether the account ever picked its decorations: until it does, one that wears a Roblox frame shows that.
pub fn chosen(user: i64) -> bool {
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_DECO").is_ok() {
        return true;
    }
    crate::prefs::get(&format!("profileDeco:{user}")).is_some() || crate::prefs::get(&format!("profileRing:{user}")).and_then(|v| v.as_bool()) == Some(true)
}

pub fn keep(user: i64, p: Pick) {
    crate::prefs::set(&format!("profileDeco:{user}"), json!({ "theme": p.theme, "ring": p.ring, "room": p.room, "season": p.season }));
}

/// The theme and ring shown: the season's on its days when they follow it, else theirs.
pub fn shown(user: i64) -> (&'static str, &'static str) {
    let p = pick(user);
    if p.season {
        if let Some(t) = season::today().profile {
            let ring = THEMES.iter().find(|x| x.0 == t).map(|x| x.1).unwrap_or("none");
            return (t, ring);
        }
    }
    (p.theme, p.ring)
}

// ───────────────────────── Kept between frames ─────────────────────────

thread_local! {
    static START: Instant = Instant::now();
    static SEED: std::cell::Cell<u64> = const { std::cell::Cell::new(0x9E37_79B9_7F4A_7C15) };
    static LAST: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// Lets go of the pixel themes' frames 45 s after a theme was last drawn. Called from the app's own timer (images.rs).
pub fn sweep(_cx: &mut App) {
    if LAST.with(|l| l.get()).is_some_and(|t| t.elapsed().as_secs() >= 45) {
        LAST.with(|l| l.set(None));
        pixel::drop_frames();
    }
}

// ───────────────────────── Drawing ─────────────────────────

pub(crate) fn col(hex: u32, a: f32) -> Hsla {
    let mut h: Hsla = rgb(hex).into();
    h.a = a.clamp(0., 1.);
    h
}

fn rnd(a: f32, b: f32) -> f32 {
    SEED.with(|s| {
        let mut x = s.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.set(x);
        a + (x >> 40) as f32 / (1u64 << 24) as f32 * (b - a)
    })
}

fn now() -> f32 {
    START.with(|s| s.elapsed().as_secs_f32())
}

/// Draws into a box: its top-left corner in the window, and the window.
pub(crate) struct Pen<'a> {
    pub(crate) w: &'a mut Window,
    pub(crate) o: Point<Pixels>,
}

impl Pen<'_> {
    pub(crate) fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        point(self.o.x + px(x), self.o.y + px(y))
    }
    pub(crate) fn bx(&self, x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(self.at(x, y), size(px(w.max(0.)), px(h.max(0.))))
    }
    /// A round dot.
    pub(crate) fn dot(&mut self, x: f32, y: f32, r: f32, hex: u32, a: f32) {
        if a > 0.01 && r > 0. {
            let b = self.bx(x - r, y - r, r * 2., r * 2.);
            self.w.paint_quad(fill(b, col(hex, a)).corner_radii(px(r)));
        }
    }
    /// A box with round ends (a bulb, a petal), centred.
    pub(crate) fn pill(&mut self, x: f32, y: f32, w: f32, h: f32, hex: u32, a: f32) {
        if a > 0.01 {
            let b = self.bx(x - w / 2., y - h / 2., w, h);
            self.w.paint_quad(fill(b, col(hex, a)).corner_radii(px(w.min(h) / 2.)));
        }
    }
    pub(crate) fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, hex: u32, a: f32) {
        if a > 0.01 {
            let b = self.bx(x, y, w, h);
            self.w.paint_quad(fill(b, col(hex, a)));
        }
    }
    /// A circle's line.
    pub(crate) fn circle(&mut self, x: f32, y: f32, r: f32, width: f32, hex: u32, a: f32) {
        if a > 0.01 {
            let b = self.bx(x - r - width / 2., y - r - width / 2., r * 2. + width, r * 2. + width);
            self.w.paint_quad(quad(b, px(r + width / 2.), transparent_black(), px(width), col(hex, a), BorderStyle::Solid));
        }
    }
    /// A soft light round a spot (a blurred shadow of a small round box; nothing drawn of the box itself).
    pub(crate) fn glow(&mut self, x: f32, y: f32, r: f32, hex: u32, a: f32) {
        if a > 0.01 && r > 0. {
            let s = r * 0.5;
            let b = self.bx(x - s / 2., y - s / 2., s, s);
            let shadow = BoxShadow { color: col(hex, a), offset: point(px(0.), px(0.)), blur_radius: px(r * 0.9), spread_radius: px(0.), inset: false };
            self.w.paint_drop_shadows(b, Corners::all(px(s / 2.)), &[shadow]);
        }
    }
    /// A light of its own (a lamp, a firefly): full at its middle and gone by a little past `r`, with no edge on the way.
    pub(crate) fn halo(&mut self, x: f32, y: f32, r: f32, hex: u32, a: f32) {
        if a > 0.01 && r > 0. {
            let b = self.bx(x - r / 2., y - r / 2., r, r);
            let shadow = BoxShadow { color: col(hex, a), offset: point(px(0.), px(0.)), blur_radius: px(r * 0.7), spread_radius: px(0.), inset: false };
            self.w.paint_drop_shadows(b, Corners::all(px(r / 2.)), &[shadow]);
        }
    }
    /// A line through points.
    pub(crate) fn line(&mut self, pts: &[(f32, f32)], width: f32, hex: u32, a: f32) {
        if pts.len() < 2 || a <= 0.01 {
            return;
        }
        let mut p = PathBuilder::stroke(px(width));
        p.move_to(self.at(pts[0].0, pts[0].1));
        for &(x, y) in &pts[1..] {
            p.line_to(self.at(x, y));
        }
        if let Ok(path) = p.build() {
            self.w.paint_path(path, col(hex, a));
        }
    }
    /// A filled shape.
    pub(crate) fn shape(&mut self, pts: &[(f32, f32)], hex: u32, a: f32) {
        if pts.len() < 3 || a <= 0.01 {
            return;
        }
        let mut p = PathBuilder::fill();
        p.move_to(self.at(pts[0].0, pts[0].1));
        for &(x, y) in &pts[1..] {
            p.line_to(self.at(x, y));
        }
        p.close();
        if let Ok(path) = p.build() {
            self.w.paint_path(path, col(hex, a));
        }
    }
    /// Many four-cornered shapes as one (a ring of bars: one path, one draw).
    pub(crate) fn quads(&mut self, quads: &[[(f32, f32); 4]], hex: u32, a: f32) {
        if quads.is_empty() || a <= 0.01 {
            return;
        }
        let mut p = PathBuilder::fill();
        for q in quads {
            p.move_to(self.at(q[0].0, q[0].1));
            for &(x, y) in &q[1..] {
                p.line_to(self.at(x, y));
            }
            p.close();
        }
        if let Ok(path) = p.build() {
            self.w.paint_path(path, col(hex, a));
        }
    }
    /// A box shaded from one colour to another (`angle` as CSS has it: 180 runs top to bottom).
    pub(crate) fn grad(&mut self, x: f32, y: f32, w: f32, h: f32, angle: f32, from: (u32, f32), to: (u32, f32)) {
        if from.1 <= 0.01 && to.1 <= 0.01 {
            return;
        }
        let b = self.bx(x, y, w, h);
        self.w.paint_quad(fill(b, linear_gradient(angle, linear_color_stop(col(from.0, from.1), 0.), linear_color_stop(col(to.0, to.1), 1.))));
    }
    /// A soft beam from a point, `len` long at `angle`, `spread` wide (a radian or so at most).
    pub(crate) fn ray(&mut self, x: f32, y: f32, angle: f32, len: f32, spread: f32, hex: u32, a: f32) {
        let (a0, a1) = (angle - spread / 2., angle + spread / 2.);
        self.shape(&[(x, y), (x + a0.cos() * len, y + a0.sin() * len), (x + a1.cos() * len, y + a1.sin() * len)], hex, a);
    }
    /// A small four-pointed twinkle.
    pub(crate) fn twinkle(&mut self, x: f32, y: f32, r: f32, hex: u32, a: f32) {
        let q = r * 0.22;
        self.shape(&[(x, y - r), (x + q, y - q), (x + r, y), (x + q, y + q), (x, y + r), (x - q, y + q), (x - r, y), (x - q, y - q)], hex, a);
    }
}

/// A colour mixed toward another, `u` of the way.
fn mix(a: u32, b: u32, u: f32) -> u32 {
    let u = u.clamp(0., 1.);
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xff) as f32, ((b >> s) & 0xff) as f32);
        ((x + (y - x) * u).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// A number from 0 to 1 that stays the same for the same seed (the lightning's path, a glitch's slices).
fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B1) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65_535.
}

// ───────────────────────── The themes ─────────────────────────

/// The theme playing in a box: a painted one from its pack (effect.rs), a pixel one from its sheet. Over a room (`scene`
/// false) only what moves in front of a place is shown, and nothing of a theme that is all place.
pub fn theme(key: impl Into<SharedString>, theme: &'static str, scene: bool) -> AnyElement {
    if crate::effect::is_effect(theme) {
        return crate::effect::view_in(&key.into(), theme, true, 0., Some((crate::effect::BANNER_WIDE, 1.)), !scene, None);
    }
    crate::motion::here(move |bounds, _, window, _| {
        if !pixel::is(theme) || (!scene && !over_room(theme)) {
            return false;
        }
        LAST.with(|l| l.set(Some(Instant::now())));
        pixel::paint(theme, bounds, now(), window);
        crate::kit::looping()
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

// ───────────────────────── The rings ─────────────────────────

fn wavy(r: f32, amp: f32, waves: f32, turn: f32) -> Vec<(f32, f32)> {
    (0..=120).map(|i| {
        let a = i as f32 / 120. * TAU;
        let rr = r + (a * waves + turn).sin() * amp;
        (a.cos() * rr, a.sin() * rr)
    }).collect()
}

/// A colour along a run of colours, `u` from 0 to 1 and round again.
fn cycle(u: f32, run: &[u32]) -> u32 {
    let n = run.len() as f32;
    let at = u.rem_euclid(1.) * n;
    let i = at.floor() as usize % run.len();
    mix(run[i], run[(i + 1) % run.len()], at.fract())
}

/// The bulbs' colours on the string of lights.
const XMAS_BULBS: [u32; 5] = [0xff4d5e, 0xffd166, 0x3ddc84, 0x4db8ff, 0xff8ad8];

/// A ring's part: behind the picture (`front` false) or over it. Drawn round 0, 0 (the pen's corner is the middle).
fn ring_part(id: &str, p: &mut Pen, t: f32, r: f32, front: bool) {
    // (The drawn ones: rings_a, rings_b, rings_c.)
    if rings_a::ring(id, p, t, r, front) || rings_b::ring(id, p, t, r, front) || rings_c::ring(id, p, t, r, front) {
        return;
    }
    // A soft light of the ring's colour behind the picture.
    let tone = match id {
        "classic" => Some(0xffcf4a),
        "lights" => Some(0xffd166),
        "sun" => Some(0xffc83d),
        "aurora" => Some(0x3dffa8),
        "neon" => Some(0xff2bd6),
        "electric" => Some(0x6fb6ff),
        "fireflies" => Some(0xd9ff6a),
        "fire" => Some(0xff6a1f),
        "glitch" => Some(0x00fff0),
        _ => None,
    };
    if !front && let Some(hex) = tone {
        p.glow(0., 0., r * 2.1, hex, 0.3);
    }
    match id {
        "classic" if front => {
            // A dashed gold circle, turning, with four beads.
            let turn = t * 0.4;
            for i in 0..24 {
                let a0 = turn + i as f32 * TAU / 24.;
                let pts: Vec<(f32, f32)> = (0..=4).map(|j| {
                    let a = a0 + j as f32 / 4. * (TAU / 24. * 0.66);
                    (a.cos() * r * 1.1, a.sin() * r * 1.1)
                }).collect();
                p.line(&pts, r * 0.04, 0xffcf4a, 1.);
            }
            for i in 0..4 {
                let a = turn + i as f32 * TAU / 4.;
                p.dot(a.cos() * r * 1.1, a.sin() * r * 1.1, r * 0.05, 0xffcf4a, 1.);
            }
            p.circle(0., 0., r * 1.03, r * 0.015, 0xffe7a0, 0.7);
            p.circle(0., 0., r * 1.18, r * 0.012, 0xffcf4a, 0.45);
            for i in 0..6 {
                let a = -turn * 0.5 + i as f32 * TAU / 6. + 0.4;
                let tw = (t * 2.2 + i as f32 * 1.9).sin().max(0.);
                p.twinkle(a.cos() * r * 1.18, a.sin() * r * 1.18, r * 0.1 * tw, 0xfff4c8, tw);
            }
        }
        "lights" if front => {
            let wire = wavy(r * 1.1, r * 0.025, 14., 0.);
            p.line(&wire, r * 0.035, 0x1f5a34, 1.);
            // Every bulb hangs down from the wire in its socket, at its own step along it.
            for i in 0..14 {
                let f = i as f32;
                let (wx, wy) = wire[((f + 0.36 * (f * 2.4).sin()) / 14. * 120. + 3.) as usize % 120];
                let br = 0.3 + 0.7 * (t * 3.4 - f * 0.95).sin().max(0.);
                let hex = XMAS_BULBS[i % 5];
                let y = wy + r * 0.125;
                p.glow(wx, y, r * 0.22, hex, 0.8 * br);
                p.pill(wx, wy + r * 0.045, r * 0.05, r * 0.07, 0x143d23, 1.);
                p.pill(wx, y, r * 0.095, r * 0.135, mix(hex, 0x000000, 0.45 * (1. - br)), 1.);
                p.pill(wx - r * 0.018, y - r * 0.02, r * 0.02, r * 0.045, 0xffffff, 0.3 + 0.5 * br);
            }
        }
        "sun" if front => {
            let turn = t * 0.25;
            for i in 0..24 {
                let a = turn + i as f32 * TAU / 24.;
                let l = if i % 2 == 1 { r * 0.1 } else { r * 0.18 };
                p.line(&[(a.cos() * r * 1.08, a.sin() * r * 1.08), (a.cos() * (r * 1.08 + l), a.sin() * (r * 1.08 + l))], r * 0.04, 0xffc83d, 1.);
            }
            p.circle(0., 0., r * 1.06, r * 0.05, 0xffc83d, 1.);
        }
        "sun" => {
            // Behind the picture: soft beams turning slowly.
            for i in 0..12 {
                p.ray(0., 0., -t * 0.12 + i as f32 * TAU / 12., r * 1.75, 0.13, 0xfff0a0, 0.18);
            }
        }
        "aurora" => {
            if !front {
                p.line(&wavy(r * 1.22, r * 0.05, 5., t * 0.8), r * 0.1, 0x30d5ff, 0.22);
                p.line(&wavy(r * 1.3, r * 0.06, 4., -t * 0.6), r * 0.08, 0xa45cff, 0.2);
            } else {
                // A ring whose colour runs round it: green, blue, violet.
                let n = 72;
                for i in 0..n {
                    let (a0, a1) = (i as f32 / n as f32 * TAU, (i + 1) as f32 / n as f32 * TAU + 0.012);
                    let hex = cycle(i as f32 / n as f32 + t * 0.08, &[0x3dffa8, 0x30d5ff, 0xa45cff, 0x30d5ff]);
                    p.line(&[(a0.cos() * r * 1.08, a0.sin() * r * 1.08), (a1.cos() * r * 1.08, a1.sin() * r * 1.08)], r * 0.07, hex, 0.95);
                }
                for i in 0..3 {
                    let a = -t * 0.4 + i as f32 * TAU / 3.;
                    let tw = (t * 2. + i as f32 * 2.1).sin().max(0.);
                    p.twinkle(a.cos() * r * 1.2, a.sin() * r * 1.2, r * 0.12 * tw, 0xeafff6, tw);
                }
            }
        }
        "neon" if front => {
            // A pink tube that flickers now and then, and a dashed blue one turning round it.
            let flick = if hash((t * 8.) as u32) > 0.94 { 0.35 } else { 1. };
            p.circle(0., 0., r * 1.08, r * 0.11, 0xff2bd6, 0.22 * flick);
            p.circle(0., 0., r * 1.08, r * 0.04, 0xff8ae9, flick);
            for i in 0..16 {
                let a0 = t * 0.5 + i as f32 * TAU / 16.;
                let pts: Vec<(f32, f32)> = (0..=4).map(|j| {
                    let a = a0 + j as f32 / 4. * TAU / 16. * 0.55;
                    (a.cos() * r * 1.2, a.sin() * r * 1.2)
                }).collect();
                p.line(&pts, r * 0.07, 0x00e5ff, 0.2);
                p.line(&pts, r * 0.025, 0x9ff6ff, 0.95);
            }
        }
        "electric" if front => {
            p.circle(0., 0., r * 1.08, r * 0.03, 0x6fb6ff, 0.6);
            // Arcs crackling round it, new ones fourteen times a second.
            let seed = (t * 14.) as u32;
            for arc in 0..4u32 {
                let start = hash(seed * 7 + arc) * TAU;
                let span = 0.6 + hash(seed * 13 + arc) * 0.9;
                let pts: Vec<(f32, f32)> = (0..=14u32).map(|j| {
                    let a = start + span * j as f32 / 14.;
                    let off = if j == 0 || j == 14 { 0. } else { (hash(seed * 31 + arc * 17 + j) - 0.5) * r * 0.18 };
                    (a.cos() * (r * 1.08 + off), a.sin() * (r * 1.08 + off))
                }).collect();
                p.line(&pts, r * 0.09, 0x4d9bff, 0.25);
                p.line(&pts, r * 0.025, 0xeaf4ff, 0.95);
            }
            for j in 0..3u32 {
                let a = hash(seed * 3 + j + 90) * TAU;
                p.glow(a.cos() * r * 1.12, a.sin() * r * 1.12, r * 0.25, 0x8fc4ff, 0.5);
                p.dot(a.cos() * r * 1.12, a.sin() * r * 1.12, r * 0.03, 0xffffff, 1.);
            }
        }
        "fireflies" if front => {
            p.circle(0., 0., r * 1.06, r * 0.02, 0x9fd86a, 0.45);
            for i in 0..9 {
                let f = i as f32;
                let a = t * (0.2 + 0.05 * f) * if i % 2 == 0 { 1. } else { -1. } + f * 0.7;
                let rad = r * (1.16 + 0.14 * (t * 0.7 + f * 1.3).sin());
                let (x, y) = (a.cos() * rad, a.sin() * rad * 0.94);
                let pulse = ((t * 2. + f * 1.7).sin() * 0.5 + 0.5).powi(2);
                p.glow(x, y, r * 0.32, 0xd9ff6a, 0.05 + 0.5 * pulse);
                p.dot(x, y, r * 0.04, 0xf4ffb0, 0.35 + 0.65 * pulse);
            }
        }
        "fire" if front => {
            // Tongues of flame licking up round it (long over the top, short under the foot), then the burning line
            // over their feet.
            for i in 0..30 {
                let f = i as f32;
                let a = f / 30. * TAU;
                let flick = 0.55 + 0.45 * ((t * 7. + f * 2.1).sin() * (t * 4.3 + f * 1.3).cos()).abs();
                let (ry, rx) = a.sin_cos();
                let len = r * (0.16 + 0.26 * flick) * (0.6 + 0.55 * hash(i as u32 + 5)) * (0.85 - 0.5 * ry);
                // The way it leans: out from the ring and up along it, with a lick of its own.
                let up = (rx * ry, -1. + ry * ry);
                let lick = (t * 3. + f * 1.9).sin() * 0.22;
                let (dx, dy) = (rx * 0.6 + up.0 * 1.1 + lick, ry * 0.6 + up.1 * 1.1);
                let dl = dx.hypot(dy).max(0.01);
                let (dx, dy) = (dx / dl, dy / dl);
                let base = r * 1.06;
                for (scale, half, hex, al) in [(1f32, 0.11f32, 0xff4d1f, 0.85f32), (0.55, 0.06, 0xffd23f, 0.95)] {
                    let (from, to) = (((a - half).cos() * base, (a - half).sin() * base), ((a + half).cos() * base, (a + half).sin() * base));
                    let tip = (rx * base + dx * len * scale, ry * base + dy * len * scale);
                    let bow = (rx * len * scale * 0.38, ry * len * scale * 0.38);
                    let side = |foot: (f32, f32), u: f32| {
                        let (k, v) = ((foot.0 + bow.0, foot.1 + bow.1), 1. - u);
                        (v * v * foot.0 + 2. * v * u * k.0 + u * u * tip.0, v * v * foot.1 + 2. * v * u * k.1 + u * u * tip.1)
                    };
                    let tongue: Vec<(f32, f32)> = (0..=5).map(|n| side(from, n as f32 / 5.)).chain((0..5).rev().map(|n| side(to, n as f32 / 5.))).collect();
                    p.shape(&tongue, hex, al);
                }
            }
            p.circle(0., 0., r * 1.06, r * 0.06, 0xff7a1f, 1.);
            p.circle(0., 0., r * 1.06, r * 0.02, 0xffe08a, 0.9);
        }
        "glitch" if front => {
            // A white line with a red and a blue copy, torn apart now and then, with slices and loose pixels.
            let seed = (t * 10.) as u32;
            let on = hash(seed) > 0.7;
            let j = if on { (hash(seed * 3 + 1) - 0.5) * r * 0.14 } else { r * 0.015 };
            p.circle(j, 0., r * 1.08, r * 0.04, 0xff004d, 0.85);
            p.circle(-j, j * 0.3, r * 1.08, r * 0.04, 0x00fff0, 0.85);
            p.circle(0., 0., r * 1.08, r * 0.03, 0xffffff, 0.95);
            if on {
                for n in 0..3u32 {
                    let y = (hash(seed * 5 + n) - 0.5) * r * 2.2;
                    let x = -r * 1.3 + hash(seed * 11 + n) * r * 0.5;
                    p.rect(x, y, r * (0.4 + hash(seed * 17 + n) * 1.3), r * (0.03 + 0.04 * hash(seed * 19 + n)), if n % 2 == 0 { 0x00fff0 } else { 0xff004d }, 0.7);
                }
                for n in 0..6u32 {
                    let a = hash(seed * 23 + n) * TAU;
                    let s = r * 0.05;
                    p.rect(a.cos() * r * 1.22 - s / 2., a.sin() * r * 1.22 - s / 2., s, s, if n % 2 == 0 { 0xffffff } else { 0x00fff0 }, 0.85);
                }
            }
        }
        _ => {}
    }
}

/// When a still tile stands: a moment into the theme or the ring, when their things are out.
const STILL_AT: f32 = 6.;

/// The theme standing still in a box (a picker's tile not under the mouse): painted once with the page, not anew at each
/// frame, and the same each time.
pub fn theme_still(theme: &'static str) -> AnyElement {
    if crate::effect::is_effect(theme) {
        return crate::effect::view(&format!("still-{theme}"), theme, false);
    }
    canvas(|_, _, _| (), move |bounds, _, window, _| {
        if pixel::is(theme) {
            pixel::paint(theme, bounds, STILL_AT, window);
        }
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

/// A ring's part round a picture `r` in radius, laid over a box centred on the picture (any size: nothing is cut).
pub fn ring(id: &'static str, r: f32, front: bool) -> AnyElement {
    crate::motion::here(move |bounds, _, window, _| {
        if id == "none" {
            return false;
        }
        let mid = bounds.center();
        let mut pen = Pen { w: window, o: mid };
        ring_part(id, &mut pen, now(), r, front);
        crate::kit::looping()
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The picker's small round: a grey face with the ring round it, both parts.
pub fn ring_tile(id: &'static str) -> AnyElement {
    crate::motion::here(move |bounds, _, window, _| {
        let mid = bounds.center();
        let r = f32::from(bounds.size.width) / 3.4;
        let mut pen = Pen { w: window, o: mid };
        let t = now();
        ring_part(id, &mut pen, t, r, false);
        pen.dot(0., 0., r, 0x4a4352, 1.);
        ring_part(id, &mut pen, t, r, true);
        crate::kit::looping()
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The picker's small round standing still (not under the mouse): painted once with the page.
pub fn ring_tile_still(id: &'static str) -> AnyElement {
    canvas(|_, _, _| (), move |bounds, _, window, _| {
        let mid = bounds.center();
        let r = f32::from(bounds.size.width) / 3.4;
        let mut pen = Pen { w: window, o: mid };
        ring_part(id, &mut pen, STILL_AT, r, false);
        pen.dot(0., 0., r, 0x4a4352, 1.);
        ring_part(id, &mut pen, STILL_AT, r, true);
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

/// Keeps the window drawing 30 times a second while something here moves and the window is in front.
pub fn clock(id: &'static str) -> AnyElement {
    let d = div().absolute().size_0();
    if crate::kit::looping() {
        d.with_animation(id, Animation::new(std::time::Duration::from_secs(1)).repeat().with_max_fps(crate::motion::fps()), |d, _| d).into_any_element()
    } else {
        d.into_any_element()
    }
}

// ───────────────────────── With the music ─────────────────────────
//
// The profile moving with its song (beat.rs reads it), done as the Trap Nation videos do it (and js.nation, the open
// one made after them): round the picture, the bass's curve as filled rings, one over another, each colour a step
// later and reaching further when the bass is strong, so the colours trail behind the white; the picture swells with
// the bass and everything shakes with it; sparks fly out from the picture toward the eye, faster as the bass hits.
// The colours come from the song's cover. With them, from osu!'s main menu (ppy/osu, MIT): thin white bars all round
// the picture, the song's bands read anew every 50 ms a few bars further on (so they run round) and sinking a little
// each frame; light from the banner's sides at the beats; and in a loud part (a chorus, a drop: osu!'s kiai) all of it
// stronger, the sides taking turns at each beat and the picture flashing white. And from the Monstercat videos (the
// open Rainmeter one, marcopixel/Monstercat-Visualizer): a row of bars standing on the banner's foot, each the mean of
// its band and the two beside it, a cap falling after each; it and the lights lie behind the banner's effect, whose
// scene stretches up at each beat as a cartoon's dancers do. All shapes, nothing kept but the last 7 curves, the bars'
// and the caps' heights and the sparks; `power` from 0.45 (light) to 1 (strong).

use std::collections::VecDeque;

/// A loose spark of the beat ring.
#[derive(Clone, Copy, Default)]
struct Pt {
    x: f32,
    y: f32,
    v: f32,
    s: f32,
    vr: f32,
    ph: f32,
    l: f32,
    n: u8,
}

/// The rings' colours, the white one on top, then ever further out: from the cover's colour, turned round the wheel.
fn ring_tones(hex: u32) -> [u32; 7] {
    [0xffffff, mix(hex, 0xffffff, 0.55), hex, turn_hue(hex, 40.), turn_hue(hex, -40.), turn_hue(hex, 85.), mix(turn_hue(hex, 180.), 0x000000, 0.25)]
}

/// How far each ring reaches past the others when the bass is strong, and how much its curve is smoothed.
const REACH: [f32; 7] = [1., 1.12, 1.14, 1.3, 1.33, 1.36, 1.5];
const SMOOTH: [usize; 7] = [0, 2, 2, 3, 3, 3, 5];

/// A colour turned round the colour wheel by `deg`, its lightness and strength kept.
fn turn_hue(hex: u32, deg: f32) -> u32 {
    let mut h: Hsla = rgb(hex).into();
    h.s = h.s.max(0.55);
    h.l = h.l.clamp(0.45, 0.62);
    h.h = (h.h + deg / 360.).rem_euclid(1.);
    let c = Rgba::from(h);
    ((c.r * 255.).round() as u32) << 16 | ((c.g * 255.).round() as u32) << 8 | (c.b * 255.).round() as u32
}

#[derive(Default)]
struct Pulse {
    curves: VecDeque<[f32; crate::beat::LOW]>,
    ring_last: f32,
    sparks: Vec<Pt>,
    banner_last: f32,
    shake: (f32, f32, f32, f32, f32, bool, bool),
    shake_last: f32,
    osu: Vec<f32>,
    osu_read: f32,
    osu_at: usize,
    osu_last: f32,
    /// The caps over the banner's bars: how high each is, how fast it falls.
    caps: Vec<(f32, f32)>,
    caps_last: f32,
}

/// osu!'s ring: 200 bars a round, drawn 3 times round (osu! draws 5), a round 72 degrees on from the last.
const OSU_BARS: usize = 200;
const OSU_ROUNDS: usize = 3;

/// How strongly a beat lights up now: up in a frame (the beat is already a few ms old when it is found), then down
/// over the time between beats, slow first.
fn beat_light(b: &crate::beat::Beat) -> f32 {
    if b.since < 0.016 {
        b.since / 0.016
    } else {
        let u = ((b.since - 0.016) / b.gap.max(0.25)).min(1.);
        1. - u * u
    }
}

/// How much taller the banner's scene stands now: up quickly at a beat and slowly down until the next, as far as a
/// fifteenth with the bass full in a loud part. It ends each beat where it began, so nothing jumps from one to the next.
pub fn hop(b: &crate::beat::Beat, power: f32) -> f32 {
    const RISE: f32 = 0.2;
    let u = (b.since / b.gap.clamp(0.25, 1.)).clamp(0., 1.);
    let ease = |v: f32| (1. - (PI * v).cos()) / 2.;
    let on = if u < RISE { ease(u / RISE) } else { 1. - ease((u - RISE) / (1. - RISE)) };
    on * (0.02 + 0.03 * b.bass.min(1.) + 0.016 * b.drop) * power
}

/// A band's height between the bands (`u` 0 to 1, low to high), made to start from nothing: the bands fill their
/// range (a quiet band is still near 0.25), osu!'s and Monstercat's bars start at silence.
fn band_at(b: &crate::beat::Beat, u: f32) -> f32 {
    use crate::beat::BANDS;
    let x = u.clamp(0., 1.) * (BANDS - 1) as f32;
    let (k, f) = (x.floor() as usize, x.fract());
    let v = b.bands[k] * (1. - f) + b.bands[(k + 1).min(BANDS - 1)] * f;
    ((v - 0.25) / 0.75).max(0.)
}

/// How lit the card's edge is now (0 to 1): the beat's flash, as strong as the bass, over the song's level. (Clear at
/// every strength: Light's `power` 0.45 is 0.75 here, Strong's 1 stays 1.)
fn edge_lit(b: &crate::beat::Beat, power: f32) -> f32 {
    let hit = (0.25 + 0.75 * b.bass).min(1.) * beat_light(b);
    let power = 0.75 + 0.25 * ((power - 0.45) / 0.55).clamp(0., 1.);
    ((0.4 * b.level + 0.6 * hit) * power).min(1.)
}

/// The room the light thrown by `pulse_edges` needs round the card: a page that scrolls cuts it flush at its top, so it
/// leaves this much above the card (square corners and a straight cut otherwise).
pub const EDGE_ROOM: f32 = 36.;

/// The song's light thrown out from the card's edge (`r` its corners), drawn behind it in the card's box: as a
/// phone's edge lighting does with music (Samsung's), the light round the whole edge, the corners followed, a tight
/// bright glow, a wider one in the cover's colour and a faint one thrown furthest, all fading out within EDGE_ROOM.
pub fn pulse_edges(b: crate::beat::Beat, hex: u32, power: f32, r: f32) -> AnyElement {
    canvas(|_, _, _| {}, move |bounds: Bounds<Pixels>, _, window, _| {
        let v = edge_lit(&b, power);
        if v < 0.02 {
            return;
        }
        let wide = BoxShadow { color: col(hex, 0.65 * v), offset: point(px(0.), px(0.)), blur_radius: px(12. + 10. * v), spread_radius: px(1. + 3. * v), inset: false };
        let tight = BoxShadow { color: col(mix(hex, 0xffffff, 0.45), 0.8 * v), offset: point(px(0.), px(0.)), blur_radius: px(4. + 4. * v), spread_radius: px(0.), inset: false };
        // (The light thrown furthest: it fades out within EDGE_ROOM of the card, the room the page leaves above it.)
        let far = BoxShadow { color: col(hex, 0.4 * v), offset: point(px(0.), px(0.)), blur_radius: px(14. + 10. * v), spread_radius: px(2. + 2. * v), inset: false };
        window.paint_drop_shadows(bounds, Corners::all(px(r)), &[far, wide, tight]);
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The card's edge itself lit with the song, over the card (`r` its corners): a thin line, faint between the beats.
pub fn pulse_rim(b: crate::beat::Beat, hex: u32, power: f32, r: f32) -> AnyElement {
    canvas(|_, _, _| {}, move |bounds: Bounds<Pixels>, _, window, _| {
        let v = edge_lit(&b, power);
        let a = (0.25 + 0.75 * v).min(1.);
        if a < 0.02 {
            return;
        }
        window.paint_quad(quad(bounds, px(r), transparent_black(), px(1.5 + v), col(mix(hex, 0xffffff, 0.3 + 0.4 * v), a), BorderStyle::Solid));
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

/// How white the picture flashes now: in a loud part, at each beat, up to a fifth (osu!'s logo in kiai).
pub fn picture_flash(b: crate::beat::Beat, power: f32) -> f32 {
    0.2 * (0.4 + b.level).min(1.) * beat_light(&b) * b.drop * power
}

thread_local! {
    static PULSE: RefCell<Pulse> = RefCell::new(Pulse::default());
}

/// How far everything is shaken now (px across, down): a swing that starts anew, another way and strength, each time it
/// has run an eighth of a turn, as far as 13 px with the bass full and `power` 1.
pub fn shake(punch: f32, power: f32) -> (f32, f32) {
    let t = now();
    PULSE.with(|s| {
        let mut s = s.borrow_mut();
        let dt = (t - s.shake_last).clamp(0., 0.05);
        s.shake_last = t;
        let (mut ph, ax, ay, sx, sy, cx_, cy_) = s.shake;
        ph += PI / 3. * punch * dt * 60.;
        if ph > PI / 8. || ax == 0. {
            ph = 0.;
            let sign = |_: ()| if rnd(0., 1.) < 0.5 { -1. } else { 1. };
            s.shake = (ph, rnd(0.9, 1.6), rnd(0.9, 1.6), rnd(0.9, 1.6) * sign(()), rnd(0.9, 1.6) * sign(()), rnd(0., 1.) < 0.5, rnd(0., 1.) < 0.5);
        } else {
            s.shake = (ph, ax, ay, sx, sy, cx_, cy_);
        }
        let (_, ax, ay, sx, sy, cx_, cy_) = s.shake;
        let trig = |c: bool, v: f32| if c { v.cos() } else { v.sin() };
        (trig(cx_, ph * sx) * 8. * ax * punch * power, trig(cy_, ph * sy) * 8. * ay * punch * power)
    })
}

/// The song round the picture (`r` its radius, already swollen with the bass), laid behind it in a box centred on it.
pub fn pulse_ring(b: crate::beat::Beat, hex: u32, power: f32, r: f32) -> AnyElement {
    use crate::beat::LOW;
    canvas(|_, _, _| {}, move |bounds: Bounds<Pixels>, _, window, _| {
        let mut p = Pen { w: window, o: bounds.center() };
        let t = now();
        PULSE.with(|s| {
            let mut s = s.borrow_mut();
            // (One curve a frame; ring n draws the one n frames old.)
            if t - s.ring_last > 0.012 {
                s.ring_last = t;
                s.curves.push_front(b.low);
                s.curves.truncate(REACH.len());
            }
            let tones = ring_tones(hex);
            p.glow(0., 0., r * (1.8 + 0.6 * b.punch * power), hex, (0.2 + 0.45 * b.punch * power).min(0.65));
            // osu!'s bars: each holds the highest it was given, read every 50 ms (5 bars on each time), and sinks
            // 0.24 % of itself (and a little more) each ms; in a loud part they are read at full height, else half.
            if s.osu.len() != OSU_BARS {
                s.osu = vec![0.; OSU_BARS];
            }
            let ms = (t - s.osu_last).clamp(0., 0.1) * 1000.;
            s.osu_last = t;
            if t - s.osu_read >= 0.05 || t < s.osu_read {
                s.osu_read = t;
                let mult = 0.5 + 0.5 * b.drop;
                let at = s.osu_at;
                for i in 0..OSU_BARS {
                    let v = band_at(&b, ((i + at) % OSU_BARS) as f32 / OSU_BARS as f32) * mult;
                    if v > s.osu[i] {
                        s.osu[i] = v;
                    }
                }
                s.osu_at = (at + 5) % OSU_BARS;
            }
            for a in s.osu.iter_mut() {
                *a = (*a - ms * 0.0024 * (*a + 0.03)).max(0.);
            }
            let half = r * (2. * (1. - (TAU / OSU_BARS as f32).cos())).sqrt() / 2.;
            let mut bars = Vec::with_capacity(OSU_BARS * OSU_ROUNDS);
            for j in 0..OSU_ROUNDS {
                for (i, &a) in s.osu.iter().enumerate() {
                    let len = (r * 2.5 * a * power).min(r * 1.6);
                    if len < 1. {
                        continue;
                    }
                    let th = TAU * (i as f32 / OSU_BARS as f32 + j as f32 / 5.) - PI / 2.;
                    let (c, sn) = (th.cos(), th.sin());
                    let (nx, ny) = (-sn * half, c * half);
                    let (r1, r2) = (r, r + len);
                    bars.push([(c * r1 + nx, sn * r1 + ny), (c * r2 + nx, sn * r2 + ny), (c * r2 - nx, sn * r2 - ny), (c * r1 - nx, sn * r1 - ny)]);
                }
            }
            // (White, stronger than osu!'s fifth: osu! adds its light and Bloxkeep lays it over; the ring at half, up to 0.9
            // at a beat in a loud part.)
            let ring_a = 0.5 + b.drop * ((0.9 * (0.4 + b.level).min(1.)) - 0.5).max(0.) * beat_light(&b);
            p.quads(&bars, 0xffffff, 0.35 * ring_a * (0.5 + 0.5 * power));
            for layer in (0..REACH.len()).rev() {
                let Some(curve) = s.curves.get(layer).or(s.curves.back()) else { continue };
                let m = SMOOTH[layer];
                let reach = |i: usize| {
                    // (A triangle's weights over the neighbours, `m` each side.)
                    let (mut sum, mut wsum) = (0., 0.);
                    for j in i.saturating_sub(m)..=(i + m).min(LOW - 1) {
                        let wgt = (m + 1 - j.abs_diff(i)) as f32;
                        sum += curve[j] * wgt;
                        wsum += wgt;
                    }
                    let v = sum / wsum.max(1.);
                    (r * 0.12 * ((1. + 4. * v).powf(REACH[layer]) - 1.) * power).min(r * (0.32 + 0.1 * layer as f32))
                };
                let pts: Vec<(f32, f32)> = (0..LOW).map(|i| {
                    let a = -PI / 2. + PI * i as f32 / (LOW - 1) as f32;
                    let rad = r + reach(i);
                    (a.cos() * rad, a.sin() * rad)
                }).collect();
                // The right half, then the left one mirrored, back to the top.
                let shape: Vec<(f32, f32)> = pts.iter().copied().chain(pts.iter().rev().map(|&(x, y)| (-x, y))).collect();
                let soft: Vec<(f32, f32)> = shape.iter().map(|&(x, y)| (x * 1.05, y * 1.05)).collect();
                let al = 0.95 - 0.04 * layer as f32;
                p.shape(&soft, tones[layer], 0.22);
                p.shape(&shape, tones[layer], al);
            }
        });
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The song at the back of the banner, behind its effect: lights from the sides at the beats, and a row of bars on its
/// foot, from past the profile's picture (its middle `from` across, `pic_r` its radius) to the right.
pub fn pulse_back(b: crate::beat::Beat, hex: u32, power: f32, from: f32, pic_r: f32) -> AnyElement {
    canvas(|_, _, _| {}, move |bounds: Bounds<Pixels>, _, window, _| {
        let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let k = (h / 290.).clamp(0.55, 1.2);
        let t = now();
        window.with_content_mask(Some(ContentMask { bounds }), |win| {
            let mut p = Pen { w: win, o: bounds.origin };
            // osu!'s side lights: a fifth of the width, the edge at 0.6; as strong as the bass (from a tenth);
            // both sides at the first beat of each four, or in a loud part one side each beat, in turn.
            let loud = b.drop > 0.5;
            let div = if loud { (1. - 0.25 * 0.95) / 0.8 } else { (1. - 0.25) / 0.55 };
            let side = (0.1 + (b.bass - 0.25) / div).clamp(0.1, 1.) * beat_light(&b) * power;
            let (left, right) = if loud { (b.beats % 2 == 0, b.beats % 2 == 1) } else { (b.beats % 4 == 0, b.beats % 4 == 0) };
            let fw = w * 0.2;
            if left {
                p.grad(0., 0., fw, h, 90., (hex, 0.6 * side), (hex, 0.));
            }
            if right {
                p.grad(w - fw, 0., fw, h, 90., (hex, 0.), (hex, 0.6 * side));
            }
            // The bars: round at the top, each the mean of its band and the two beside it. One that is silent isn't
            // there. Over each a cap, thrown up by it and falling back ever faster.
            const BARS: usize = 44;
            let (x0, x1) = (from + pic_r + 28. * k, w - 28. * k);
            if x1 - x0 < 120. {
                return;
            }
            let step = (x1 - x0) / (BARS as f32 - 0.3);
            let bw = step * 0.7;
            let raw: [f32; BARS] = std::array::from_fn(|i| band_at(&b, i as f32 / (BARS - 1) as f32));
            let tall = h * 0.42 * power;
            let (tone, cap_tone) = (mix(hex, 0xffffff, 0.35), mix(hex, 0xffffff, 0.75));
            PULSE.with(|s| {
                let mut s = s.borrow_mut();
                let dt = (t - s.caps_last).clamp(0., 0.05);
                s.caps_last = t;
                s.caps.resize(BARS, (0., 0.));
                for (i, cap) in s.caps.iter_mut().enumerate() {
                    let v = (raw[i.saturating_sub(1)] + raw[i] + raw[(i + 1).min(BARS - 1)]) / 3.;
                    cap.1 += 2.6 * dt;
                    cap.0 -= cap.1 * dt;
                    if cap.0 <= v {
                        *cap = (v, 0.);
                    }
                    let x = x0 + i as f32 * step;
                    let top = v * tall;
                    if top >= 2. {
                        // (Its foot is below the banner's: only the top is round.)
                        let r = bw / 2.;
                        let bar = p.bx(x, h - top, bw, top + r);
                        p.w.paint_quad(fill(bar, col(tone, 0.92)).corner_radii(px(r)));
                    }
                    let at = cap.0 * tall;
                    if at >= 4. {
                        let ch = (bw * 0.28).max(2.5);
                        p.pill(x + bw / 2., h - at - ch * 1.6, bw, ch, cap_tone, 0.95);
                    }
                }
            });
        });
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The song over the banner: sparks flying out from the picture (at `from`, in the banner) toward the eye.
pub fn pulse_banner(b: crate::beat::Beat, hex: u32, power: f32, from: (f32, f32)) -> AnyElement {
    canvas(|_, _, _| {}, move |bounds: Bounds<Pixels>, _, window, _| {
        let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let k = (h / 290.).clamp(0.55, 1.2);
        let t = now();
        window.with_content_mask(Some(ContentMask { bounds }), |win| {
            let mut p = Pen { w: win, o: bounds.origin };
            PULSE.with(|s| {
                let mut s = s.borrow_mut();
                let dt = (t - s.banner_last).clamp(0., 0.05);
                s.banner_last = t;
                let n = ((w * h / 2_400.) as usize).clamp(80, 220);
                let fresh = || Pt { x: rnd(-PI * 0.97, 0.2), y: rnd(10., 120.), l: rnd(0., 200.), v: rnd(1.1, 1.45), ph: rnd(0., 1.), vr: rnd(0.1, 0.25), s: rnd(0.05, 0.4), n: u8::from(rnd(0., 1.) < 0.4), ..Default::default() };
                while s.sparks.len() < n {
                    s.sparks.push(fresh());
                }
                s.sparks.truncate(n);
                p.glow(from.0, from.1, w * 0.35, hex, 0.3 * b.punch * power);
                let light = mix(hex, 0xffffff, 0.6);
                let mut streaks = [Vec::new(), Vec::new()];
                for sp in &mut s.sparks {
                    // Out from the middle and toward the eye (x and depth move together), at the bass's speed, with a
                    // small wobble of its own; from the eye's plane it starts again.
                    let speed = (sp.v * b.punch).max(0.15) * dt * 60.;
                    sp.l += speed;
                    sp.ph += sp.vr * (0.025 + 0.375 * b.punch) * dt * 60.;
                    if sp.l > 196. {
                        *sp = Pt { l: 0., ..fresh() };
                    }
                    // A streak along its way: thin at its tail, widest near its head; longer the nearer and the faster.
                    let a = sp.x + (TAU * sp.ph).sin() * sp.s * (0.1 + 0.9 * b.punch) * 0.3;
                    let at = |l: f32| {
                        let reach = sp.y * k * (l / 200.) * (150. / (200. - l).max(4.));
                        (from.0 + a.cos() * reach * 1.6, from.1 + a.sin() * reach)
                    };
                    let (head, mut tail) = (at(sp.l), at((sp.l - 5. - 9. * b.punch).max(0.)));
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
                    let wide = (0.4 + 2.2 * (sp.l / 200.).powi(2)) * k;
                    let (nx, ny) = (-dy / len * wide, dx / len * wide);
                    let mid = (tail.0 + dx * 0.75, tail.1 + dy * 0.75);
                    streaks[usize::from(sp.n)].push([tail, (mid.0 + nx, mid.1 + ny), head, (mid.0 - nx, mid.1 - ny)]);
                }
                p.quads(&streaks[0], 0xffffff, 0.9);
                p.quads(&streaks[1], light, 0.9);
            });
        });
    })
    .absolute()
    .inset_0()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::hop;

    #[test]
    fn the_scene_ends_a_beat_where_it_began() {
        let at = |since: f32| hop(&crate::beat::Beat { since, gap: 0.5, bass: 1., drop: 1., ..Default::default() }, 1.);
        assert!(at(0.) < 0.0001 && at(0.5) < 0.0001 && at(3.) < 0.0001);
        assert!((at(0.1) - 0.066).abs() < 0.001);
        // (No step of a fast screen moves it by more than a hair.)
        assert!((0..120).all(|i| (at(i as f32 / 240.) - at((i + 1) as f32 / 240.)).abs() < 0.006));
    }
}
