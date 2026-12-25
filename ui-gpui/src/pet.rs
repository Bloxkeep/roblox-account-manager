//! The pets that live in the app: small ones that walk about along the window's foot and over the status bar's pills
//! (never outside the window), and can be stroked, lifted, fed, thrown a ball of yarn, teased with a light and put to
//! bed, and that play with each other. What they do is worked out in brain.rs; their pictures and how they are put on the screen are here; the window's
//! side of it (the ground, the mouse, its menu) is shell/pet.rs. Off until it is asked for in Settings › Appearance.
pub mod brain;

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, LazyLock, Mutex, OnceLock,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

use bk_base::packs;
use gpui_kit::*;
use image::{RgbaImage, imageops};
use serde_json::{Value, json};

use crate::{
    effect::{Sprite, between},
    threads::Hold as _,
};
use brain::{Cat, Company, Found, Ground, Hold, Look, Way, World};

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
/// scenes/pet/pets.bin (scripts/pack-pet.mjs): a folder for each kind with its pet.json and its strips (one drawing's
/// frames side by side), and things/, which they share.
static PACK: &[u8] = include_bytes!("../scenes/pet/pets.bin");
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

// Reading one is a good many milliseconds, so the window never waits for it: a thread of the pool takes what is asked for
// one after another (each is some megabytes until it is cut), what shows now before what may follow.
/// A strip or a thing to be read: a pixel of it `unit` px large on a screen of `scale`, for whoever listens at `to`.
struct Wanted {
    file: &'static str,
    frames: u32,
    looped: bool,
    unit: f32,
    scale: f32,
    to: Sender<Read>,
}

struct Read {
    file: &'static str,
    scale: f32,
    sprite: Option<Arc<Sprite>>,
}

enum Job {
    Read(Wanted),
    /// Its frames show as drawn until the ways between them are found.
    Ways(Arc<Sprite>, bool),
}

/// What is to be done, and whether a thread is at it.
static JOBS: Mutex<(VecDeque<Job>, bool)> = Mutex::new((VecDeque::new(), false));

fn ask(job: Job, first: bool) {
    let mut jobs = JOBS.hold();
    if first {
        jobs.0.push_front(job);
    } else {
        jobs.0.push_back(job);
    }
    if !std::mem::replace(&mut jobs.1, true) {
        crate::threads::run(work);
    }
}

fn work() {
    loop {
        let job = {
            let mut jobs = JOBS.hold();
            let Some(job) = jobs.0.pop_front() else {
                jobs.1 = false;
                return;
            };
            job
        };
        match job {
            Job::Read(w) => {
                let sprite = catch_unwind(AssertUnwindSafe(|| read(&w))).ok().flatten().map(Arc::new);
                if let Some(s) = sprite.as_ref().filter(|_| w.frames > 1) {
                    ask(Job::Ways(s.clone(), w.looped), true);
                }
                let _ = w.to.send(Read { file: w.file, scale: w.scale, sprite });
            }
            Job::Ways(s, looped) => {
                let _ = catch_unwind(AssertUnwindSafe(|| s.find_ways(looped)));
            }
        }
    }
}

fn read(w: &Wanted) -> Option<Sprite> {
    let p = image::load_from_memory(FILES.get(w.file)?).ok()?.to_rgba8();
    let (n, k) = (w.frames.max(1), w.unit * w.scale);
    let (cw, ch) = (p.width() / n, p.height());
    let size = |v: u32| (v as f32 * k).round().max(1.) as u32;
    let mut small = RgbaImage::new(size(cw) * n, size(ch));
    for i in 0..n {
        // (A frame at a time: the whole strip at once, its numbers alone would take tens of megabytes.)
        let one = fitted(&imageops::crop_imm(&p, i * cw, 0, cw, ch).to_image(), size(cw), size(ch));
        imageops::replace(&mut small, &one, (i * size(cw)) as i64, 0);
    }
    Some(if w.file.ends_with("yarn.png") { Sprite::plain(&turned(&small), TURNS) } else { Sprite::plain(&small, n) })
}

struct Kept {
    /// (Nothing: it couldn't be read, or isn't yet.)
    sprite: Option<Arc<Sprite>>,
    /// The screen's scale it was made for, and the one it is being read for.
    scale: f32,
    reading: Option<f32>,
    /// When it was last shown.
    seen: Instant,
}

/// The strips and things read.
struct Shelf {
    kept: HashMap<&'static str, Kept>,
    to: Sender<Read>,
    from: Receiver<Read>,
}

impl Default for Shelf {
    fn default() -> Self {
        let (to, from) = channel();
        Shelf { kept: HashMap::new(), to, from }
    }
}

impl Shelf {
    fn put(&mut self, r: Read) {
        if let Some(k) = self.kept.get_mut(r.file).filter(|k| k.reading == Some(r.scale)) {
            (k.sprite, k.scale, k.reading) = (r.sprite, r.scale, None);
        }
    }

    /// `file` if it is here, with the scale it was made for (another than asked for shows until the right one is read),
    /// and whether it is still being read; asked for when it isn't. `ahead`: it may be wanted soon.
    fn get(&mut self, file: &'static str, frames: u32, looped: bool, unit: f32, scale: f32, ahead: bool, now: Instant) -> (Option<(Arc<Sprite>, f32)>, bool) {
        while let Ok(r) = self.from.try_recv() {
            self.put(r);
        }
        let k = self.kept.entry(file).or_insert(Kept { sprite: None, scale: 0., reading: None, seen: now });
        k.seen = now;
        if k.scale != scale && k.reading != Some(scale) {
            k.reading = Some(scale);
            ask(Job::Read(Wanted { file, frames, looped, unit, scale, to: self.to.clone() }), !ahead);
        } else if k.reading.is_some() && !ahead {
            // (Asked for ahead and wanted now: it goes before the rest.)
            let mut jobs = JOBS.hold();
            if let Some(at) = jobs.0.iter().skip(1).position(|j| matches!(j, Job::Read(w) if w.file == file && w.scale == scale))
                && let Some(job) = jobs.0.remove(at + 1)
            {
                jobs.0.push_front(job);
            }
        }
        (k.sprite.clone().map(|s| (s, k.scale)), k.reading.is_some())
    }

    /// Lets go of what hasn't shown for a while, but for what `shows` now (a window that stands behind isn't drawn).
    fn let_go(&mut self, now: Instant, shows: &[&str]) {
        self.kept.retain(|file, k| now.saturating_duration_since(k.seen) < KEPT || shows.contains(file));
    }
}

thread_local! {
    static SHELF: RefCell<Shelf> = RefCell::default();
    /// What each kind that is out shows.
    static STAGES: RefCell<HashMap<usize, Stage>> = RefCell::default();
    /// Something to be shown wasn't there yet.
    static WAITS: Cell<bool> = const { Cell::new(false) };
}

fn got(file: &'static str, frames: u32, looped: bool, unit: f32, scale: f32, ahead: bool) -> Option<(Arc<Sprite>, f32)> {
    let (sprite, reading) = SHELF.with(|s| s.borrow_mut().get(file, frames, looped, unit, scale, ahead, Instant::now()));
    if reading && !ahead {
        WAITS.set(true);
    }
    sprite
}

fn strip(kind: usize, name: &str, scale: f32, ahead: bool) -> Option<(Arc<Sprite>, f32)> {
    let sheet = &SHEETS[kind];
    let s = sheet.strips.get(name)?;
    got(&s.file, s.frames, s.looped, sheet.unit, scale, ahead)
}

/// Everything let go of (it was sent away).
pub fn forget() {
    JOBS.hold().0.clear();
    SHELF.with(|s| *s.borrow_mut() = Shelf::default());
    STAGES.with(|s| s.borrow_mut().clear());
}

/// What hasn't shown for a while is let go of (asked for a few times a second, whether they are drawn or not).
pub fn let_go(now: Instant) {
    let shows: Vec<&str> = STAGES.with(|s| {
        s.borrow().iter().flat_map(|(kind, s)| s.shown.iter().flat_map(|m| [m.from.strip, m.to.strip]).filter_map(|n| Some(SHEETS[*kind].strips.get(n)?.file.as_str())).collect::<Vec<_>>()).collect()
    });
    SHELF.with(|s| s.borrow_mut().let_go(now, &shows));
}

// ── What of a strip shows ───────────────────────────────────────────────────────────────────────────────────────────
/// About how long one strip takes to go over into another.
const EASE: f32 = 0.09;
/// Those that are quick themselves are gone into in half that.
const QUICK: [&str; 2] = ["turn", "land"];
/// What usually comes next, read as they come out.
const SOON: [&str; 5] = ["sit", "walk", "turn", "sitdown", "lookup"];
/// How far up it lies on its cushion, and how fast it gets there.
const ON_CUSHION: f32 = 9.;
const CLIMB: f32 = 90.;

/// One frame as it is seen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Still {
    strip: &'static str,
    i: usize,
    left: bool,
}

/// `along` of the way (0 to 1) from one frame into another.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Moment {
    from: Still,
    to: Still,
    along: f32,
}

/// The frames on the way at `look.at`: a looped strip goes round its end into its first, the others stay at their last.
fn moment(s: &Strip, look: &Look) -> Moment {
    let (n, p) = (s.frames as usize, (look.at * s.fps).max(0.));
    let still = |i: usize| Still { strip: look.strip, i: if look.back { n - 1 - i } else { i }, left: look.left };
    let i = p as usize;
    if s.looped {
        return Moment { from: still(i % n), to: still((i + 1) % n), along: p.fract() };
    }
    if i + 1 >= n {
        return Moment { from: still(n - 1), to: still(n - 1), along: 0. };
    }
    Moment { from: still(i), to: still(i + 1), along: p.fract() }
}

/// On its way from the last thing shown into another strip: into the frame that one has come to at `until`, so it goes
/// on from there without a step.
struct Ease {
    from: Still,
    to: Still,
    since: f32,
    until: f32,
    /// Found on a thread; until it is, the last thing shown stands.
    way: Option<Arc<OnceLock<between::Pass>>>,
}

impl Ease {
    fn new(from: Still, s: &Strip, look: &Look) -> Option<Ease> {
        let last = if s.looped { f32::MAX } else { (s.frames - 1) as f32 };
        let long = if QUICK.contains(&look.strip) { EASE / 2. } else { EASE };
        let goal = ((look.at + long) * s.fps).round().max((look.at * s.fps).floor() + 1.).min(last);
        let to = moment(s, &Look { at: (goal + 0.01) / s.fps, ..*look }).from;
        // (Come upon at its very end: there is no more of it to go into.)
        let until = (goal / s.fps).max(look.at + long / 2.);
        (from != to).then_some(Ease { from, to, since: look.at, until, way: None })
    }
}

/// What one of them shows from one drawing of the window to the next.
#[derive(Default)]
struct Stage {
    /// The strip that shows and how far it is, and what was last seen of it.
    look: Option<Look>,
    shown: Option<Moment>,
    ease: Option<Ease>,
    /// How far the strip showing had come when another was asked for that isn't read yet.
    waits: Option<f32>,
    /// How far up it lies, and when that was.
    up: f32,
    then: Option<Instant>,
}

impl Stage {
    /// What to show for `look`: the strip it asks for if that is read (`have`), eased into from what was there; until then
    /// the one that was there goes on. None only before anything was ever read.
    fn show(&mut self, strips: &HashMap<String, Strip>, look: Look, mut have: impl FnMut(&'static str) -> bool) -> Option<Moment> {
        let look = match strips.get(look.strip) {
            Some(_) if have(look.strip) => {
                self.waits = None;
                look
            }
            _ => {
                let was = self.look?;
                let at = *self.waits.get_or_insert(was.at);
                Look { at: (at + look.at).max(was.at), ..was }
            }
        };
        let s = strips.get(look.strip)?;
        let another = self.look.is_none_or(|was| (was.strip, was.back, was.left) != (look.strip, look.back, look.left) || look.at < was.at - 0.001);
        if another {
            self.ease = self.shown.and_then(|m| Ease::new(if m.along < 0.5 { m.from } else { m.to }, s, &look));
        }
        self.look = Some(look);
        if self.ease.as_ref().is_some_and(|e| look.at >= e.until) {
            self.ease = None;
        }
        let m = match &self.ease {
            Some(e) => Moment { from: e.from, to: e.to, along: ((look.at - e.since) / (e.until - e.since)).clamp(0., 1.) },
            None => moment(s, &look),
        };
        self.shown = Some(m);
        Some(m)
    }

    /// How far up it lies now, on its way to `to`.
    fn lies(&mut self, to: f32, now: Instant) -> f32 {
        let far = self.then.replace(now).map_or(f32::MAX, |t| now.saturating_duration_since(t).as_secs_f32() * CLIMB);
        self.up += (to - self.up).clamp(-far, far);
        self.up
    }
}

/// The thing `file` standing with its foot (or its middle, `mid`) at `at`.
fn thing(window: &mut Window, file: &str, frame: usize, at: (f32, f32), mid: bool, alpha: f32) {
    sized(window, file, frame, at, mid, 1., alpha);
}

/// The same, `k` times as large.
fn sized(window: &mut Window, file: &str, frame: usize, at: (f32, f32), mid: bool, k: f32, alpha: f32) {
    let Some((file, _)) = FILES.get_key_value(&format!("things/{file}")) else { return };
    let Some((sp, scale)) = got(file, 1, false, THINGS, window.scale_factor(), false) else { return };
    let (w, h) = sp.whole();
    let (w, h) = (w as f32 * k / scale, h as f32 * k / scale);
    sp.put(window, frame, false, (at.0 - w / 2., at.1 - if mid { h / 2. } else { h }), k / scale, alpha);
}

/// Where a kind's whole frame begins when its feet are at `at`.
fn corner(kind: usize, at: (f32, f32)) -> (f32, f32) {
    let sheet = &SHEETS[kind];
    (at.0 - sheet.cell.0 as f32 * sheet.unit / 2., at.1 - sheet.ground * sheet.unit)
}

/// One of them, its feet at `at`.
fn body(window: &mut Window, cat: &Cat, at: (f32, f32)) {
    let (kind, scale) = (cat.kind, window.scale_factor());
    STAGES.with(|stages| {
        let mut stages = stages.borrow_mut();
        let stage = stages.entry(kind).or_insert_with(|| {
            SOON.iter().for_each(|s| drop(strip(kind, s, scale, true)));
            Stage::default()
        });
        let Some(m) = stage.show(&SHEETS[kind].strips, cat.look(), |s| strip(kind, s, scale, false).is_some()) else { return };
        // (Asleep on its cushion, a little up on it.)
        let up = stage.lies(if m.to.strip == "sleep" && cat.cushion.is_some() { ON_CUSHION } else { 0. }, Instant::now());
        let at = corner(kind, (at.0, at.1 - up));
        let (Some((a, a_scale)), Some((b, b_scale))) = (strip(kind, m.from.strip, scale, false), strip(kind, m.to.strip, scale, false)) else { return };
        if a_scale != b_scale {
            // (The screen's scale changed, and only one is read anew.)
            let (one, still, scale) = if m.along < 0.5 { (a, m.from, a_scale) } else { (b, m.to, b_scale) };
            return one.put(window, still.i, still.left, at, 1. / scale, 1.);
        }
        let (from, to, k) = ((&*a, m.from.i, m.from.left), (&*b, m.to.i, m.to.left), 1. / a_scale);
        let Some(ease) = &mut stage.ease else {
            // (Played backwards, it goes the ways there are the other way.)
            let next = (m.from.i + 1) % SHEETS[kind].strips[m.from.strip].frames as usize == m.to.i;
            return if next { Sprite::pour(window, from, to, a.way_on(m.from.i), m.from.left, m.along, at, k) } else { Sprite::pour(window, to, from, a.way_on(m.to.i), m.from.left, 1. - m.along, at, k) };
        };
        let way = ease.way.get_or_insert_with(|| {
            let way = Arc::new(OnceLock::new());
            let (found, a, b, m) = (way.clone(), a.clone(), b.clone(), m);
            crate::threads::run(move || drop(found.set(between::pass((&a, m.from.i, m.from.left), (&b, m.to.i, m.to.left)))));
            way
        });
        Sprite::pour(window, from, to, way.get(), false, m.along, at, k);
    });
}

/// A kind sitting in the middle of a box, for its button in the settings.
pub fn portrait(kind: usize, b: Bounds<Pixels>, window: &mut Window) {
    let scale = window.scale_factor();
    let whole = |v: f32| (v * scale).round() / scale;
    let waited = WAITS.replace(false);
    if let Some((sit, made)) = strip(kind, "sit", scale, false) {
        sit.put(window, 0, false, corner(kind, (whole(f32::from(b.center().x)), whole(f32::from(b.bottom()) - 4.))), 1. / made, 1.);
    }
    // (Not read yet: the page it stands on is drawn again until it is, a frame or a few.)
    if WAITS.replace(waited) {
        window.on_next_frame(|window, _| window.refresh());
    }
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
    WAITS.set(false);
    STAGES.with(|s| s.borrow_mut().retain(|kind, _| cats.iter().any(|c| c.kind == *kind)));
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
        // (Standing, on whole pixels, so its lines are sharp; on the move wherever it is, so it doesn't go in steps.)
        let (x, y) = if cat.on_the_move() { (cat.x, cat.y) } else { (whole(cat.x), whole(cat.y)) };
        round(cat, false, window);
        body(window, cat, (x, y));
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
    // (Drawn again as soon as what is missing is read, whether or not anything else moves.)
    if WAITS.replace(false) {
        window.on_next_frame(|window, _| window.redraw());
    }
}

// ── Their life in the window ──────────────────────────────────────────────────────────────────────────────────────────
/// What the button went down on.
#[derive(Clone, Copy, PartialEq)]
pub enum Press {
    Cat { from: (f32, f32), lifted: bool },
    Ball,
}

/// How often one that stays where it is is drawn: often enough for its frames to flow (what moves in them goes less than
/// a pixel each time), and seldom while it does next to nothing.
const CALM: Duration = Duration::from_nanos(1_000_000_000 / 30);
const LAZY: Duration = Duration::from_nanos(1_000_000_000 / 15);
/// A strip drawn at this many frames a second or more has the whole body thrown about (sitting down, turning, a leap):
/// drawn at every step while it lasts.
const BRISK: f32 = 16.;

/// How long one of them can be left as it is drawn (0: until the next step of the shared clock).
fn pace(c: &Cat) -> Duration {
    if c.on_the_move() || c.puffs.iter().any(|p| p.way != Way::Rise) {
        return Duration::ZERO;
    }
    let look = c.look();
    match SHEETS[c.kind].strips.get(look.strip) {
        Some(s) if s.fps >= BRISK && look.at < s.frames as f32 / s.fps => Duration::ZERO,
        _ if !c.puffs.is_empty() => CALM,
        Some(s) if look.strip == "sleep" || (!s.looped && look.at * s.fps > s.frames as f32) => LAZY,
        _ => CALM,
    }
}

#[derive(Default)]
pub struct Pet {
    pub cats: Vec<Cat>,
    company: Company,
    pub world: World,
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
        if self.world.base != ground {
            self.cats.iter_mut().filter(|c| c.on.is_none()).for_each(|c| c.settle(&ground));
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
        self.world.base = ground;
    }

    /// The page as it is painted now: what of it they can stand on.
    pub fn sees(&mut self, found: Vec<Found>, free: Vec<(f32, f32)>) {
        self.world.free = free;
        self.world.see(found, &mut self.cats);
    }

    /// Nothing moves for now: none is left in the air.
    pub fn set_down(&mut self) {
        self.cats.iter_mut().for_each(|c| c.set_down(&self.world));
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
            self.world.grow(dt);
            self.cats.iter_mut().for_each(|c| c.live(dt, &self.world));
            self.company.tick(&mut self.cats, dt, &self.world);
            left -= 1. / 60.;
        }
        let easing = |c: &Cat| STAGES.with(|s| s.borrow().get(&c.kind).is_some_and(|s| s.ease.is_some() || s.look.is_none_or(|l| l.strip != c.look().strip)));
        self.cats.iter().map(|c| if easing(c) { Duration::ZERO } else { pace(c) }).min().unwrap_or(LAZY)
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
    use super::*;
    use std::prelude::rust_2024::test;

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

    fn look(strip: &'static str, at: f32) -> Look {
        Look { strip, at, back: false, left: false }
    }

    fn still(strip: &'static str, i: usize) -> Still {
        Still { strip, i, left: false }
    }

    fn near(m: Moment, from: Still, to: Still, along: f32) {
        assert!((m.from, m.to) == (from, to) && (m.along - along).abs() < 0.01, "{m:?}");
    }

    #[test]
    fn which_two_frames_and_how_far() {
        let strips = &SHEETS[0].strips;
        let (sit, down) = (&strips["sit"], &strips["sitdown"]);
        near(moment(sit, &look("sit", 2.25 / sit.fps)), still("sit", 2), still("sit", 3), 0.25);
        // Round its end into its first, and round again.
        near(moment(sit, &look("sit", 23.5 / sit.fps)), still("sit", 23), still("sit", 0), 0.5);
        near(moment(sit, &look("sit", 25.5 / sit.fps)), still("sit", 1), still("sit", 2), 0.5);
        // Once through: its last stays.
        near(moment(down, &look("sitdown", 6.5 / down.fps)), still("sitdown", 6), still("sitdown", 7), 0.5);
        near(moment(down, &look("sitdown", 7.5 / down.fps)), still("sitdown", 7), still("sitdown", 7), 0.);
        near(moment(down, &look("sitdown", 9.)), still("sitdown", 7), still("sitdown", 7), 0.);
        // Backwards, from the last to the first.
        let back = |at: f32| Look { back: true, ..look("sitdown", at / down.fps) };
        near(moment(down, &back(0.25)), still("sitdown", 7), still("sitdown", 6), 0.25);
        near(moment(down, &back(12.)), still("sitdown", 0), still("sitdown", 0), 0.);
    }

    /// Another strip is gone into from the last frame shown, and goes on where that leaves it, without a step.
    #[test]
    fn a_strip_is_eased_into() {
        for sheet in SHEETS.iter() {
            for (name, s) in &sheet.strips {
                let name: &'static str = Box::leak(name.clone().into_boxed_str());
                for back in [false, true] {
                    let (mut stage, now) = (Stage::default(), |at: f32| Look { back, ..look(name, at) });
                    let from = if name == "sit" { "purr" } else { "sit" };
                    stage.show(&sheet.strips, look(from, 0.02), |_| true);
                    let first = stage.show(&sheet.strips, now(0.), |_| true).unwrap();
                    near(first, still(from, 0), first.to, 0.);
                    let until = stage.ease.as_ref().unwrap().until;
                    assert!((0.045..0.17).contains(&until), "{name}: {until}");
                    near(stage.show(&sheet.strips, now(until * 0.999), |_| true).unwrap(), first.from, first.to, 1.);
                    let on = stage.show(&sheet.strips, now(until + 0.0001), |_| true).unwrap();
                    assert!(stage.ease.is_none());
                    // (Its frame may be reached from either side of the whole number.)
                    let there = if on.along < 0.5 { on.from } else { on.to };
                    assert_eq!(there, first.to, "{name} back {back}: {on:?}");
                    assert!(s.frames > 1);
                }
            }
        }
    }

    /// Until a strip is read the one before goes on, at its own pace; nothing is shown only before the very first.
    #[test]
    fn never_nothing_while_one_is_read() {
        let strips = &SHEETS[0].strips;
        let mut stage = Stage::default();
        assert!(stage.show(strips, look("sit", 0.), |_| false).is_none());
        stage.show(strips, look("walk", 0.4), |_| true).unwrap();
        let fps = strips["walk"].fps;
        for k in 0..30 {
            let at = k as f32 / 60.;
            let m = stage.show(strips, look("sitdown", at), |s| s != "sitdown").unwrap();
            let p = (0.4 + at) * fps;
            near(m, still("walk", p as usize % 12), still("walk", (p as usize + 1) % 12), p.fract());
        }
        let m = stage.show(strips, look("sitdown", 0.5), |_| true).unwrap();
        assert_eq!((m.from.strip, m.to.strip), ("walk", "sitdown"));
        // No strip of that name: the last one goes on too.
        assert_eq!(stage.show(strips, look("", 0.), |_| true).unwrap().to.strip, "sitdown");
    }

    impl Shelf {
        /// Waits for all that was asked for.
        fn settle(&mut self) {
            while self.kept.values().any(|k| k.reading.is_some()) {
                let r = self.from.recv_timeout(Duration::from_secs(600)).unwrap();
                self.put(r);
            }
        }

        fn weight(&self) -> usize {
            self.kept.values().filter_map(|k| k.sprite.as_ref()).map(|s| s.weight()).sum()
        }

        fn strip(&mut self, kind: usize, name: &str, scale: f32, now: Instant) -> Option<Arc<Sprite>> {
            let s = &SHEETS[kind].strips[name];
            self.get(&s.file, s.frames, s.looped, SHEETS[kind].unit, scale, false, now).0.map(|s| s.0)
        }
    }

    fn found(s: &Sprite) {
        while s.way_on(0).is_none() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn what_is_not_seen_is_let_go() {
        let (mut shelf, t) = (Shelf::default(), Instant::now());
        assert!(shelf.strip(0, "up", 1., t).is_none());
        shelf.settle();
        shelf.strip(0, "down", 1., t + Duration::from_secs(50));
        shelf.settle();
        assert!(shelf.strip(0, "up", 1., t).is_some() && shelf.weight() > 0);
        // (Another scale: the old picture stands until the new one is read.)
        let small = shelf.strip(0, "down", 1.5, t + Duration::from_secs(50)).unwrap().whole();
        shelf.settle();
        assert!(shelf.strip(0, "down", 1.5, t + Duration::from_secs(50)).unwrap().whole().0 > small.0);
        let up = SHEETS[0].strips["up"].file.as_str();
        shelf.let_go(t + Duration::from_secs(70), &[up]);
        assert_eq!(shelf.kept.len(), 2, "what shows stays");
        shelf.let_go(t + Duration::from_secs(70), &[]);
        assert_eq!(shelf.kept.len(), 1);
        shelf.let_go(t + Duration::from_secs(120), &[]);
        assert_eq!(shelf.weight(), 0);
    }

    /// An eye is never open and shut at once, and legs have their ways.
    #[test]
    fn frames_flow_and_nothing_is_seen_twice() {
        let (mut shelf, t) = (Shelf::default(), Instant::now());
        for name in ["sit", "walk"] {
            shelf.strip(0, name, 1., t);
        }
        shelf.settle();
        let (sit, walk) = (shelf.strip(0, "sit", 1., t).unwrap(), shelf.strip(0, "walk", 1., t).unwrap());
        found(&sit);
        found(&walk);
        assert!(!sit.way_on(16).unwrap().mixed && !sit.way_on(17).unwrap().mixed && sit.way_on(5).unwrap().mixed);
        assert!((0..12).all(|i| walk.way_on(i).unwrap().ways.is_some()));
        // Half way nothing is fainter than it is drawn: each pixel of the body whole.
        for i in 0..12 {
            let p = Sprite::poured((&walk, i, true), (&walk, (i + 1) % 12, true), walk.way_on(i), true, 0.49);
            let whole = p.pixels().filter(|c| c.0[3] > 250).count();
            let drawn = Sprite::poured((&walk, i, true), (&walk, i, true), None, true, 0.).pixels().filter(|c| c.0[3] > 250).count();
            assert!(whole as f32 > drawn as f32 * 0.93, "{i}: {whole} of {drawn}");
        }
    }

    /// The pets left to themselves and played with, sixty times a second for `secs`.
    fn lives(secs: u32, mut seen: impl FnMut(f32, &[Cat])) {
        let ground = Ground { x0: 60., x1: 1240., foot: 740., pills: vec![brain::Ledge { x0: 500., x1: 640., y: 706. }], rests: Vec::new() };
        let world = World::flat(&ground);
        let mut cats: Vec<Cat> = (0..3).map(|k| Cat::new(300. * (k + 1) as f32, &ground, 77 * (k as u32 + 1), lasts)).collect();
        cats.iter_mut().enumerate().for_each(|(k, c)| c.kind = k);
        let mut company = Company::default();
        for f in 0..secs * 60 {
            let (every, n) = (f % (60 * 23) == 60 * 20, (f / (60 * 23)) as usize);
            if every {
                let c = &mut cats[n % 3];
                match n % 9 {
                    0 => c.feed(&ground),
                    1 => c.to_bed(&ground),
                    2 => c.lift((c.x, c.y)),
                    3 => c.answer(n),
                    4 => {
                        c.give_ball((c.x, 500.));
                        c.throw((420., -200.));
                    }
                    5 => c.called(),
                    6 => c.shine((700., 700.)),
                    7 => c.dizzy(),
                    _ => c.cheer(),
                }
            }
            if f % (60 * 23) == 60 * 22 {
                cats.iter_mut().filter(|c| c.held.is_some()).for_each(|c| c.let_go((100., 0.)));
            }
            cats.iter_mut().for_each(|c| c.live(1. / 60., &world));
            company.tick(&mut cats, 1. / 60., &world);
            seen(f as f32 / 60., &cats);
        }
    }

    /// Looked at and measured by hand: `PETS_TO=<folder> cargo test … pet::tests::to_look_at -- --ignored --nocapture`
    /// draws every strip's frames with four moments between each two, and every change of strip there is in an hour.
    #[test]
    #[ignore]
    fn to_look_at() {
        let to = std::path::PathBuf::from(std::env::var("PETS_TO").unwrap());
        let (mut shelf, t, scale) = (Shelf::default(), Instant::now(), 1.5);
        let save = |rows: Vec<Vec<RgbaImage>>, file: String| {
            let (w, h) = rows[0][0].dimensions();
            let mut all = RgbaImage::from_pixel(w * rows[0].len() as u32, h * rows.len() as u32, image::Rgba([70, 80, 110, 255]));
            for (y, row) in rows.iter().enumerate() {
                for (x, p) in row.iter().enumerate() {
                    imageops::overlay(&mut all, p, x as i64 * w as i64, y as i64 * h as i64);
                }
            }
            all.save(to.join(file)).unwrap();
        };
        let mut changes: std::collections::BTreeMap<(usize, String, String, bool, bool), (usize, Still, Still)> = Default::default();
        let mut stages: Vec<Stage> = (0..3).map(|_| Stage::default()).collect();
        lives(3600, |_, cats| {
            for c in cats {
                let was = stages[c.kind].look;
                let m = stages[c.kind].show(&SHEETS[c.kind].strips, c.look(), |_| true).unwrap();
                if let (Some(was), Some(e)) = (was, &stages[c.kind].ease)
                    && e.since == c.look().at
                {
                    changes.entry((c.kind, was.strip.into(), c.look().strip.into(), c.look().back, was.left != c.look().left)).or_insert((0, m.from, m.to)).0 += 1;
                }
            }
        });
        for kind in 0..3 {
            let id = KINDS[kind].0;
            let mut names: Vec<_> = SHEETS[kind].strips.keys().collect();
            names.sort();
            for name in names {
                shelf.strip(kind, name, scale, t);
                shelf.settle();
                let sp = shelf.strip(kind, name, scale, t).unwrap();
                found(&sp);
                let s = &SHEETS[kind].strips[name];
                let pairs = s.frames as usize - if s.looped { 0 } else { 1 };
                let how: Vec<_> = (0..pairs).map(|i| sp.way_on(i).unwrap()).map(|p| if p.mixed { 'm' } else if p.ways.is_some() { 'c' } else { '-' }).collect();
                println!("{id} {name}: {}", how.iter().collect::<String>());
                let rows = (0..pairs).map(|i| [0., 0.2, 0.4, 0.6, 0.8, 1.].map(|k| Sprite::poured((&sp, i, false), (&sp, (i + 1) % s.frames as usize, false), sp.way_on(i), false, k)).to_vec());
                save(rows.collect(), format!("{id}-{name}.png"));
            }
            let of: Vec<_> = changes.iter().filter(|c| c.0.0 == kind).collect();
            let mut rows = Vec::new();
            for ((_, a, b, back, turned), (n, from, to)) in &of {
                let (p, q) = (shelf.strip(kind, a, scale, t).unwrap(), shelf.strip(kind, b, scale, t).unwrap());
                let way = between::pass((&p, from.i, from.left), (&q, to.i, to.left));
                println!("{id} change {}: {a} {} into {b} {}{}{}, {n} times, {}", rows.len(), from.i, to.i, if *back { " back" } else { "" }, if *turned { " turned" } else { "" }, if way.mixed { "mixed" } else if way.ways.is_some() { "carried" } else { "as drawn" });
                rows.push([0., 0.2, 0.4, 0.6, 0.8, 1.].map(|k| Sprite::poured((&p, from.i, from.left), (&q, to.i, to.left), Some(&way), false, k)).to_vec());
            }
            save(rows, format!("{id}-changes.png"));
        }
    }

    /// What is kept in ten minutes (`-- --ignored --nocapture`), now and with a strip let go only as another is read.
    #[test]
    #[ignore]
    fn kept_in_ten_minutes() {
        let (mut shelf, t, scale) = (Shelf::default(), Instant::now(), 1.5);
        let mut stages: Vec<Stage> = (0..3).map(|_| Stage::default()).collect();
        let (mut most, mut sum, mut n) = (0, 0, 0);
        let mut old: HashMap<(usize, &str), f32> = HashMap::new();
        let mut sizes: HashMap<(usize, &str), usize> = HashMap::new();
        let (mut old_most, mut old_sum) = (0, 0);
        for kind in 0..3 {
            for name in SOON {
                shelf.strip(kind, name, scale, t);
            }
        }
        shelf.settle();
        lives(600, |at, cats| {
            let now = t + Duration::from_secs_f32(at);
            for c in cats {
                let m = stages[c.kind].show(&SHEETS[c.kind].strips, c.look(), |_| true).unwrap();
                for s in [m.from.strip, m.to.strip] {
                    if shelf.strip(c.kind, s, scale, now).is_none() {
                        shelf.settle();
                    }
                }
                let key = (c.kind, c.look().strip);
                if !old.contains_key(&key) {
                    old.retain(|_, seen| at - *seen < 60.);
                    let s = shelf.strip(c.kind, key.1, scale, now).unwrap();
                    sizes.insert(key, s.unpacked_weight());
                }
                old.insert(key, at);
            }
            if (at * 60.) as u32 % 30 == 0 {
                shelf.let_go(now, &[]);
                let (w, o) = (shelf.weight(), old.keys().map(|k| sizes[k]).sum::<usize>());
                (most, sum, n, old_most, old_sum) = (most.max(w), sum + w, n + 1, old_most.max(o), old_sum + o);
            }
        });
        let mb = |v: usize| v as f32 / 1048576.;
        println!("now {:.1} MB at the end, {:.1} at most, {:.1} mostly; before {:.1}, {:.1}, {:.1}", mb(shelf.weight()), mb(most), mb(sum / n), mb(old.keys().map(|k| sizes[k]).sum()), mb(old_most), mb(old_sum / n));
    }
}
