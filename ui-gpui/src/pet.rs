//! The pets that live in the app: small ones that walk about along the window's foot and over the status bar's pills
//! (never outside the window), and can be stroked, lifted, fed, thrown a ball of yarn, teased with a light and put to
//! bed, and that play with each other. What they do is worked out in brain.rs; their pictures and how they are put on the screen are here; the window's
//! side of it (the ground, the mouse, its menu) is shell/pet.rs. Off until it is asked for in Settings › Appearance.
pub mod brain;

use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    rc::Rc,
    sync::LazyLock,
    time::{Duration, Instant},
};

use bk_base::packs;
use gpui_kit::*;
use image::{RgbaImage, imageops};
use serde_json::{Value, json};

use crate::effect::Sprite;
use brain::{Cat, Company, Ground, Hold, Way};

const ON: &str = "pet";
const OUT: &str = "petsOut";
const NAMES: &str = "petNames";
/// The longest name one takes.
pub const NAME_LEN: usize = 20;

/// The pets there are: the folder of each one's drawings, and the name it comes with. (One whose drawings are not in
/// the pack is not offered.)
pub const KINDS: [(&str, &str); 3] = [("mochi", "Mochi"), ("ginger", "Mango"), ("fluff", "Misty")];

pub fn on() -> bool {
    crate::prefs::get(ON).and_then(|v| v.as_bool()).unwrap_or(false)
}

pub fn set_on(on: bool) {
    crate::prefs::set(ON, json!(on));
}

/// The kinds with drawings, by their place in KINDS.
pub fn kinds() -> impl Iterator<Item = usize> {
    (0..KINDS.len()).filter(|k| !SHEETS[*k].strips.is_empty())
}

/// Those that are out (all of them until some are put away).
pub fn out() -> Vec<usize> {
    let v = crate::prefs::get(OUT);
    let asked: Vec<usize> = v.as_ref().and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| KINDS.iter().position(|k| Some(k.0) == v.as_str())).collect();
    kinds().filter(|k| asked.is_empty() || asked.contains(k)).collect()
}

/// One comes out or is put away; with the last of them the pets are off.
pub fn set_out(kind: usize, on: bool) {
    let mut now = out();
    now.retain(|k| *k != kind);
    if on {
        now.push(kind);
    }
    if now.is_empty() {
        set_on(false);
    }
    crate::prefs::set(OUT, json!(now.iter().map(|k| KINDS[*k].0).collect::<Vec<_>>()));
}

pub fn name(kind: usize) -> String {
    let (id, first) = KINDS[kind];
    crate::prefs::get(NAMES).and_then(|v| v[id].as_str().map(str::to_owned)).filter(|n| !n.is_empty()).unwrap_or_else(|| first.into())
}

/// (Empty: its first name again.)
pub fn set_name(kind: usize, name: &str) {
    let mut v = crate::prefs::get(NAMES).filter(|v| v.is_object()).unwrap_or_else(|| json!({}));
    v[KINDS[kind].0] = json!(name.trim().chars().take(NAME_LEN).collect::<String>());
    crate::prefs::set(NAMES, v);
}

// ── Its pictures ────────────────────────────────────────────────────────────────────────────────────────────────────
/// assets/pet/pets.bin (scripts/pack-pet.mjs): a folder for each kind with its pet.json and its strips (one drawing's
/// frames side by side), and things/, which they share.
static PACK: &[u8] = include_bytes!("../assets/pet/pets.bin");
/// How large a pixel of the things shows, in the window's px.
const THINGS: f32 = 0.4;

struct Strip {
    file: String,
    frames: u32,
    fps: f32,
    looped: bool,
}

struct Sheet {
    cell: (u32, u32),
    /// Where the ground lies in a cell, from its top.
    ground: f32,
    /// How large a cell's pixel shows, in the window's px.
    unit: f32,
    strips: HashMap<String, Strip>,
}

static FILES: LazyLock<HashMap<String, &'static [u8]>> = LazyLock::new(|| packs::files(PACK).unwrap_or_default().into_iter().collect());

static SHEETS: LazyLock<Vec<Sheet>> = LazyLock::new(|| KINDS.iter().map(|k| sheet(k.0)).collect());

fn sheet(id: &str) -> Sheet {
    let v: Value = FILES.get(&format!("{id}/pet.json")).and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
    let n = |v: &Value, or: f32| v.as_f64().map_or(or, |n| n as f32);
    let strips = v["strips"].as_object().into_iter().flatten().map(|(k, s)| {
        (k.clone(), Strip { file: format!("{id}/{}", s["file"].as_str().unwrap_or_default()), frames: s["frames"].as_u64().unwrap_or(1).max(1) as u32, fps: n(&s["fps"], 10.), looped: s["loop"].as_bool().unwrap_or(false) })
    });
    Sheet { cell: (v["cell"][0].as_u64().unwrap_or(288) as u32, v["cell"][1].as_u64().unwrap_or(256) as u32), ground: n(&v["ground"], 236.), unit: n(&v["unit"], THINGS), strips: strips.collect() }
}

/// How long a strip of a kind takes once through.
fn lasts(kind: usize, strip: &str) -> f32 {
    SHEETS[kind].strips.get(strip).map_or(0.1, |s| s.frames as f32 / s.fps)
}

/// How long a strip not shown stays read.
const KEPT: Duration = Duration::from_secs(60);
/// The ways a ball of yarn is seen as it rolls.
const TURNS: u32 = 16;

thread_local! {
    /// The strips and things read, at the screen's scale they were made for, and when each was last shown.
    static READ: RefCell<HashMap<(String, u32), (Option<Rc<Sprite>>, Instant)>> = RefCell::new(HashMap::new());
}

/// A picture made as large as it shows on this screen, once and with care: scaled down as it is drawn, its lines would
/// flicker.
fn fitted(pic: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    let mut p = image::Rgba32FImage::from_fn(pic.width(), pic.height(), |x, y| {
        let c = pic.get_pixel(x, y).0;
        let a = c[3] as f32 / 255.;
        image::Rgba([c[0] as f32 / 255. * a, c[1] as f32 / 255. * a, c[2] as f32 / 255. * a, a])
    });
    p = imageops::resize(&p, w, h, imageops::FilterType::CatmullRom);
    RgbaImage::from_fn(w, h, |x, y| {
        let c = p.get_pixel(x, y).0;
        let a = c[3].clamp(0., 1.);
        let of = |v: f32| if a > 0. { (v / a * 255.).round().clamp(0., 255.) as u8 } else { 0 };
        image::Rgba([of(c[0]), of(c[1]), of(c[2]), (a * 255.).round() as u8])
    })
}

/// `pic` seen turned `TURNS` ways, side by side.
fn turned(pic: &RgbaImage) -> RgbaImage {
    let (w, h) = pic.dimensions();
    RgbaImage::from_fn(w * TURNS, h, |x, y| {
        let turn = -((x / w) as f32) * std::f32::consts::TAU / TURNS as f32;
        let (px, py) = ((x % w) as f32 + 0.5 - w as f32 / 2., y as f32 + 0.5 - h as f32 / 2.);
        let (sx, sy) = (px * turn.cos() - py * turn.sin() + w as f32 / 2. - 0.5, px * turn.sin() + py * turn.cos() + h as f32 / 2. - 0.5);
        let mut sum = [0f32; 4];
        for (ix, iy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (cx, cy) = (sx.floor() + ix as f32, sy.floor() + iy as f32);
            let part = (1. - (sx - cx).abs()).max(0.) * (1. - (sy - cy).abs()).max(0.);
            if part > 0. && cx >= 0. && cy >= 0. && cx < w as f32 && cy < h as f32 {
                let c = pic.get_pixel(cx as u32, cy as u32).0;
                let a = c[3] as f32 * part;
                (0..3).for_each(|i| sum[i] += c[i] as f32 * a);
                sum[3] += a;
            }
        }
        if sum[3] < 0.5 { image::Rgba([0; 4]) } else { image::Rgba([(sum[0] / sum[3]) as u8, (sum[1] / sum[3]) as u8, (sum[2] / sum[3]) as u8, sum[3] as u8]) }
    })
}

/// The strip or thing `file` with its frames, a pixel of it `unit` px large, on a screen of `scale`.
fn read(file: &str, frames: u32, unit: f32, scale: f32) -> Option<Rc<Sprite>> {
    let key = (file.to_owned(), scale.to_bits());
    let now = Instant::now();
    READ.with(|r| {
        let mut r = r.borrow_mut();
        if !r.contains_key(&key) {
            r.retain(|k, (_, at)| k.1 == key.1 && now.duration_since(*at) < KEPT);
            let got = FILES.get(file).and_then(|b| image::load_from_memory(b).ok()).map(|p| {
                let (p, frames) = (p.to_rgba8(), frames.max(1));
                let k = unit * scale;
                let (w, h) = (((p.width() / frames) as f32 * k).round().max(1.) as u32, (p.height() as f32 * k).round().max(1.) as u32);
                let small = fitted(&p, w * frames, h);
                if file.ends_with("yarn.png") { Rc::new(Sprite::plain(&turned(&small), TURNS)) } else { Rc::new(Sprite::plain(&small, frames)) }
            });
            r.insert(key.clone(), (got, now));
        }
        let e = r.get_mut(&key)?;
        e.1 = now;
        e.0.clone()
    })
}

/// Everything let go of (it was sent away).
pub fn forget() {
    READ.with(|r| r.borrow_mut().clear());
}

/// The thing `file` standing with its foot (or its middle, `mid`) at `at`.
fn thing(window: &mut Window, file: &str, frame: usize, at: (f32, f32), mid: bool, alpha: f32) {
    sized(window, file, frame, at, mid, 1., alpha);
}

/// The same, `k` times as large.
fn sized(window: &mut Window, file: &str, frame: usize, at: (f32, f32), mid: bool, k: f32, alpha: f32) {
    let scale = window.scale_factor();
    let Some(sp) = read(&format!("things/{file}"), 1, THINGS, scale) else { return };
    let (w, h) = sp.whole();
    let (w, h) = (w as f32 * k / scale, h as f32 * k / scale);
    sp.put(window, frame, false, (at.0 - w / 2., at.1 - if mid { h / 2. } else { h }), k / scale, alpha);
}

/// The frame `i` of a kind's strip, its feet at `at`.
fn body(window: &mut Window, kind: usize, strip: &str, i: impl FnOnce(&Strip) -> usize, left: bool, at: (f32, f32)) {
    let (scale, sheet) = (window.scale_factor(), &SHEETS[kind]);
    let Some(s) = sheet.strips.get(strip) else { return };
    let Some(sp) = read(&s.file, s.frames, sheet.unit, scale) else { return };
    sp.put(window, i(s), left, (at.0 - sheet.cell.0 as f32 * sheet.unit / 2., at.1 - sheet.ground * sheet.unit), 1. / scale, 1.);
}

/// A kind sitting in the middle of a box, for its button in the settings.
pub fn portrait(kind: usize, b: Bounds<Pixels>, window: &mut Window) {
    let scale = window.scale_factor();
    let whole = |v: f32| (v * scale).round() / scale;
    body(window, kind, "sit", |_| 0, false, (whole(f32::from(b.center().x)), whole(f32::from(b.bottom()) - 4.)));
}

/// Those going round its head that are behind it now, or before it.
fn round(cat: &Cat, before: bool, window: &mut Window) {
    for p in &cat.puffs {
        let Way::Round(from) = p.way else { continue };
        let at = (from + p.age * 0.85) * std::f32::consts::TAU;
        if (at.sin() >= 0.) != before {
            continue;
        }
        let alpha = (p.age / 0.15).min(1.) * ((p.way.lasts() - p.age) / 0.35).clamp(0., 1.);
        let ahead = if cat.look().left { -6. } else { 6. };
        sized(window, &format!("{}.png", p.what), 0, (cat.x + ahead + at.cos() * 30., cat.y - brain::TALL - 5. + at.sin() * 8.), true, 1. + 0.18 * at.sin(), alpha);
    }
}

/// The pets and their things: what stands on the ground first, then they, then what flies.
pub fn draw(cats: &[Cat], window: &mut Window) {
    let scale = window.scale_factor();
    let whole = |v: f32| (v * scale).round() / scale;
    for (x, y, t) in cats.iter().filter_map(|c| c.cushion) {
        thing(window, "cushion.png", 0, (whole(x), whole(y + 3.)), false, t);
    }
    // (Out from behind it, never over its face: fast, then slower and slower, swelling as they come, sinking as they go.)
    for p in cats.iter().flat_map(|c| &c.puffs) {
        let Way::Out(vx, vy) = p.way else { continue };
        let (t, far) = (p.age / p.way.lasts(), (1. - (-6. * p.age).exp()) / 6.);
        let k = if p.age < 0.14 { 0.35 + 0.8 * p.age / 0.14 } else { 1.15 - 0.15 * ((p.age - 0.14) / 0.12).min(1.) };
        let k = k * (0.95 + 0.3 * p.lean) * (1. - 0.45 * ((t - 0.65) / 0.35).clamp(0., 1.));
        sized(window, &format!("{}.png", p.what), 0, (p.x + vx * far, p.y + vy * far + 34. * p.age * p.age), true, k, ((1. - t) / 0.3).clamp(0., 1.));
    }
    // (The one in the hand over the others.)
    for cat in cats.iter().filter(|c| c.held.is_none()).chain(cats.iter().filter(|c| c.held.is_some())) {
        let look = cat.look();
        let frame = |s: &Strip| {
            let n = s.frames as usize;
            let i = (look.at * s.fps) as usize;
            let i = if s.looped { i % n } else { i.min(n - 1) };
            if look.back { n - 1 - i } else { i }
        };
        // (Standing, on whole pixels, so its lines are sharp; on the move wherever it is, so it doesn't go in steps.)
        let (x, y) = if cat.on_the_move() { (cat.x, cat.y) } else { (whole(cat.x), whole(cat.y)) };
        // (Asleep on its cushion, a little up on it.)
        let y = if cat.asleep() && cat.cushion.is_some() { y - 9. } else { y };
        round(cat, false, window);
        body(window, cat.kind, look.strip, frame, look.left, (x, y));
        round(cat, true, window);
    }
    for b in cats.iter().filter_map(|c| c.bowl) {
        thing(window, if b.full { "bowl-full.png" } else { "bowl-empty.png" }, 0, (whole(b.x), whole(b.y + 2.)), false, b.fade.clamp(0., 1.));
    }
    for (cat, b) in cats.iter().filter_map(|c| Some((c, c.ball?))) {
        if b.how != Hold::Mouth || !matches!(cat.look().strip, "carry" | "dropball") {
            let turn = (b.turn / std::f32::consts::TAU * TURNS as f32).round().rem_euclid(TURNS as f32) as usize;
            thing(window, "yarn.png", turn, (b.x, b.y), true, 1.);
        }
    }
    for p in cats.iter().flat_map(|c| &c.puffs) {
        let t = p.age / p.way.lasts();
        if p.way != Way::Rise {
            continue;
        }
        let alpha = (t / 0.12).min(1.) * ((1. - t) / 0.35).clamp(0., 1.);
        let sway = (p.age * 4. + p.lean * 6.).sin() * 2.5;
        thing(window, &format!("{}.png", p.what), 0, (p.x + p.lean * 14. * t + sway, p.y - 24. * t), true, alpha);
    }
    // (They all run after the one light.)
    if let Some((x, y, left)) = cats.iter().find_map(|c| c.light) {
        let a = (left / 0.4).min(1.);
        for (r, a) in [(8., 0.22 * a), (3.6, a)] {
            crate::motion::fill_round(window, Bounds::new(point(px(x - r), px(y - r)), size(px(2. * r), px(2. * r))), r, Hsla { a, ..rgb(0xff3b30).into() });
        }
    }
}

// ── Their life in the window ──────────────────────────────────────────────────────────────────────────────────────────
/// What the button went down on.
#[derive(Clone, Copy, PartialEq)]
pub enum Press {
    Cat { from: (f32, f32), lifted: bool },
    Ball,
}

#[derive(Default)]
pub struct Pet {
    pub cats: Vec<Cat>,
    company: Company,
    pub ground: Ground,
    last: Option<Instant>,
    /// (And whose it is.)
    pub press: Option<(usize, Press)>,
    /// Where the mouse was lately, for how fast a hand lets go.
    trail: VecDeque<(f32, f32, Instant)>,
    /// The mouse is on one of them.
    pub over: bool,
    /// How many Roblox windows were open when last looked.
    pub open: Option<usize>,
}

impl Pet {
    /// Those that are to be out, each come in at a place of its own; on the ground as it now lies.
    pub fn here(&mut self, ground: Ground, out: &[usize]) {
        self.cats.retain(|c| out.contains(&c.kind));
        if self.press.is_some_and(|p| !out.contains(&p.0)) {
            self.press = None;
        }
        if self.ground != ground {
            self.cats.iter_mut().for_each(|c| c.settle(&ground));
        }
        for (i, kind) in out.iter().enumerate() {
            if self.cat(*kind).is_none() {
                let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.subsec_nanos() ^ d.as_secs() as u32);
                let x = ground.x0 + (ground.x1 - ground.x0) * (i as f32 + 1.) / (out.len() as f32 + 1.);
                let mut c = Cat::new(x, &ground, seed ^ (*kind as u32 + 1).wrapping_mul(0x9e37_79b9), lasts);
                c.kind = *kind;
                self.cats.push(c);
            }
        }
        self.ground = ground;
    }

    pub fn cat(&mut self, kind: usize) -> Option<&mut Cat> {
        self.cats.iter_mut().find(|c| c.kind == kind)
    }

    pub fn gone(&mut self) {
        if !self.cats.is_empty() {
            *self = Pet { open: self.open, ..Pet::default() };
            forget();
        }
    }

    /// Time goes on to now; how long until they are to be drawn again.
    pub fn go_on(&mut self) -> Duration {
        let now = Instant::now();
        let mut left = self.last.replace(now).map_or(0., |t| now.duration_since(t).as_secs_f32()).min(0.25);
        while left > 0. {
            let dt = left.min(1. / 60.);
            self.cats.iter_mut().for_each(|c| c.tick(dt, &self.ground));
            self.company.tick(&mut self.cats, dt, &self.ground);
            left -= 1. / 60.;
        }
        if self.cats.iter().any(|c| c.on_the_move() || c.puffs.iter().any(|p| p.way != Way::Rise)) {
            return Duration::ZERO;
        }
        // (All lying or sitting: as often as a drawing changes, a little oftener while something rises from one.)
        let fps = |c: &Cat| if c.puffs.is_empty() { SHEETS[c.kind].strips.get(c.look().strip).map_or(10., |s| s.fps.clamp(3., 24.)) } else { 30. };
        Duration::from_secs_f32(1. / self.cats.iter().map(fps).fold(1., f32::max))
    }

    pub fn note(&mut self, at: (f32, f32)) {
        let now = Instant::now();
        self.trail.push_back((at.0, at.1, now));
        while self.trail.front().is_some_and(|t| now.duration_since(t.2) > Duration::from_millis(90)) {
            self.trail.pop_front();
        }
    }

    /// How fast the hand moves, px a second (0 once it has rested a moment).
    pub fn speed(&self) -> (f32, f32) {
        match (self.trail.front(), self.trail.back()) {
            (Some(a), Some(b)) if a.2.elapsed() < Duration::from_millis(160) && b.2 > a.2 => {
                let t = b.2.duration_since(a.2).as_secs_f32().max(0.012);
                ((b.0 - a.0) / t, (b.1 - a.1) / t)
            }
            _ => (0., 0.),
        }
    }

    /// The ball in the hand is let go for `kind`: with the hand's speed, or tossed a little way when the hand stood still.
    pub fn throw(&mut self, kind: usize) {
        let v = self.speed();
        if let Some(c) = self.cat(kind) {
            let away = if c.ball.is_some_and(|b| b.x < c.x) { -1. } else { 1. };
            c.throw(if v.0.hypot(v.1) > 120. { v } else { (380. * away, -280.) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FILES, KINDS, RgbaImage, SHEETS, TURNS, fitted, turned};

    /// Every drawing the pets ask for is in the pack, with as many frames as said, each a cell wide and with something
    /// in it.
    #[test]
    fn the_pack_has_every_drawing() {
        let asked = ["walk", "run", "sit", "lookup", "groom", "yawn", "lie", "sleep", "wake", "sitdown", "crouch", "up", "down", "land", "pounce", "purr", "held", "turn", "eat", "lick", "carry", "dropball", "bat", "stare", "beg"];
        for ((id, _), sheet) in KINDS.iter().zip(SHEETS.iter()) {
            for name in asked {
                let s = sheet.strips.get(name).unwrap_or_else(|| panic!("no {name} of {id}"));
                let p = image::load_from_memory(FILES[&s.file]).unwrap().to_rgba8();
                assert_eq!(p.dimensions(), (sheet.cell.0 * s.frames, sheet.cell.1), "{id} {name}");
                for f in 0..s.frames {
                    let x0 = f * sheet.cell.0;
                    assert!((x0..x0 + sheet.cell.0).any(|x| (0..sheet.cell.1).any(|y| p.get_pixel(x, y).0[3] > 200)), "{id} {name} {f} is empty");
                }
            }
        }
        for thing in ["yarn", "bowl-full", "bowl-empty", "cushion", "heart", "zz", "mark", "star", "note", "paw"] {
            assert!(FILES.contains_key(&format!("things/{thing}.png")), "no {thing}");
        }
    }

    /// Made smaller, an edge keeps its colour (no dark rim), and nothing leaves its place.
    #[test]
    fn a_picture_made_smaller_keeps_its_colours() {
        let p = RgbaImage::from_fn(40, 40, |x, _| if x < 20 { image::Rgba([250, 200, 100, 255]) } else { image::Rgba([0; 4]) });
        let s = fitted(&p, 14, 14);
        for c in s.pixels().filter(|c| c.0[3] > 20) {
            assert!(c.0[0] > 240 && c.0[1].abs_diff(200) < 6, "{c:?}");
        }
        let round = turned(&p);
        assert_eq!(round.dimensions(), (40 * TURNS, 40));
        assert_eq!(round.get_pixel(5, 20).0, [250, 200, 100, 255]);
        assert_eq!(round.get_pixel(40 * TURNS / 2 + 34, 20).0[3], 255);
    }
}
