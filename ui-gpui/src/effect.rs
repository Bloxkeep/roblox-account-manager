//! The profile effects (scenes/effects.json): each is a few hand-drawn sprite strips and an effect.json that says how
//! they move, so one effect fits a box of any shape and costs the memory of its sprites, not of a video.
//!
//! The app carries each effect's names and still picture; the drawings come as one file when someone picks the effect,
//! and stay on this PC (bk_base::packs). Until they are here `view_in` draws nothing moving, and `stand` says why.
//!
//! An effect has an `intro` (played once when it appears) and a `loop` (after it, for as long as it is shown). A layer
//! is either particles (`count` of them, each with its own start, life, path and frame, all worked out from the time
//! alone: nothing is kept between frames) or a hand-timed sprite (`keys`). Pixel sprites are enlarged (nearest, 4×, as
//! the pixel rooms are) so the drawn sizes never blur.
//!
//! Memory: an effect holds up to 8 million sprite pixels, 30 MB as pictures. It is kept as one byte a pixel, without the
//! empty edges (`Cel`); a frame becomes a picture when it is about to show and is let go LINGER after it last did, so
//! only the few frames in use stand on the graphics card, and none while the effect rests.
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use bk_base::packs::{self, Stand, Want};
use gpui_kit::*;
use serde_json::Value;

pub(crate) mod between;
mod flow;
mod hung;
mod room;
mod turns;
#[cfg(all(test, feature = "shot"))]
mod cuts_test;
pub use room::{Swimmer, behind, room, swim, swimmers};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Effect,
    Room,
    /// A theme's painting, by its picture: `themehoian` for scene-hoian.svg.
    Theme,
}

/// An effect, a painted room or a theme's painting the app knows: its names, the file its drawings come in, and its still (a WebP, as the
/// picker shows it).
pub struct Fx {
    id: &'static str,
    kind: Kind,
    en: &'static str,
    vi: &'static str,
    pack: Want,
    still: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/effects.rs"));

/// Pixel sprites are enlarged this much at the start (the box shows one sprite pixel as 1/180 of its height).
const PIXEL_SCALE: u32 = 4;
/// How many sprite pixels fill a pixel box's height, and how tall a smooth box is drawn for (its sprites are 2× that).
const PIXEL_ROWS: f32 = 180.;
const SMOOTH_ROWS: f32 = 360.;
/// Seconds into its intro that a still effect (not picked, not under the mouse) stands at: the intro mostly played.
const STILL_AT: f32 = 0.7;

/// The ids of the effects, in order.
pub fn ids() -> impl Iterator<Item = &'static str> {
    FX.iter().filter(|e| e.kind == Kind::Effect).map(|e| e.id)
}

/// The ids of the painted rooms, in order.
pub fn rooms() -> impl Iterator<Item = &'static str> {
    FX.iter().filter(|e| e.kind == Kind::Room).map(|e| e.id)
}

pub fn is_room(id: &str) -> bool {
    fx(id).is_some_and(|e| e.kind == Kind::Room)
}

/// Whether its drawings come in a pack (an effect or a painted room).
pub fn is_packed(id: &str) -> bool {
    fx(id).is_some()
}

fn fx(id: &str) -> Option<&'static Fx> {
    FX.iter().find(|e| e.id == id)
}

pub fn is_effect(id: &str) -> bool {
    fx(id).is_some_and(|e| e.kind == Kind::Effect)
}

/// The painting of the theme whose picture is `file`, when it has one: the picture shows until it is here.
pub fn painting(file: &str) -> Option<&'static str> {
    let of = file.strip_prefix("scene-")?.strip_suffix(".svg")?;
    FX.iter().find(|e| e.kind == Kind::Theme && e.id.strip_prefix("theme") == Some(of)).map(|e| e.id)
}

/// A painting's still picture, small (a theme's tile).
pub fn still(id: &str) -> Option<&'static [u8]> {
    fx(id).map(|e| e.still)
}

/// A painting's still picture, whole, from this PC: the one the app knows, else an older drawing of it. Reads the disk.
pub fn whole_still(id: &str) -> Option<Vec<u8>> {
    #[cfg(feature = "shot")]
    if let Some(d) = std::env::var_os("BLOXKEEP_SHOT_ART")
        && let Ok(b) = std::fs::read(std::path::PathBuf::from(d).join(id).join("back.webp"))
    {
        return Some(b);
    }
    let e = fx(id)?;
    let back = |pack: Vec<u8>| packs::files(&pack)?.into_iter().find(|f| f.0 == "back.webp").map(|f| f.1.to_vec());
    // (The theme a new PC opens with has its picture in the app: its pack is still on its way then.)
    let first = || (e.id == "themesunset").then(|| include_bytes!("../scenes/first.webp").to_vec());
    packs::read(&e.pack).and_then(back).or_else(|| packs::older(e.id, &e.pack).and_then(back)).or_else(first)
}

/// The effect's name in `lang` ("vi" for Vietnamese, else English), from the list.
pub fn name(id: &str, vi: bool) -> Option<String> {
    fx(id).map(|e| if vi { e.vi } else { e.en }.to_owned())
}

/// Where the effect's drawings stand on this PC.
pub fn stand(id: &str) -> Stand {
    fx(id).map_or(Stand::Away, |e| packs::stand(&e.pack))
}

/// The effect's size to get, in bytes.
pub fn weight(id: &str) -> u64 {
    fx(id).map_or(0, |e| e.pack.size)
}

/// The effect is worn: its drawings are got when they aren't here (again now and then after a failure).
pub fn wear(id: &str) {
    if let Some(e) = fx(id) {
        packs::fetch(&e.pack, false);
        if packs::stand(&e.pack) != Stand::Here {
            WORN.with(|w| w.borrow_mut().insert(e.id));
        }
    }
}

/// The effect was picked, or Try again pressed: its drawings are got now.
pub fn get_now(id: &str) {
    if let Some(e) = fx(id) {
        packs::fetch(&e.pack, true);
    }
}

/// As the app starts: every worn effect is got, so it is there when its profile opens (an effect that came with the app
/// before, or was drawn again since), and old files are cleared.
pub fn at_start() {
    for id in crate::pages::deco::worn() {
        wear(id);
    }
    crate::threads::run(|| packs::tidy(&FX.iter().map(|e| e.pack.name).collect::<Vec<_>>()));
}

/// How long a frame's picture is kept after it last showed: longer than a turn of most strips, so one that goes round
/// is not made again at every turn.
const LINGER: Duration = Duration::from_millis(1500);
/// How long an effect is kept after it last showed: longer than its rest between two plays.
const KEPT: Duration = Duration::from_secs(20);

/// The clear pixels left round a frame's picture, so its outermost ones fade out as softly as the rest.
const EDGE: u32 = 2;

/// One frame's pixels inside the smallest box that holds all of them (`x`, `y`, `w`, `h` in the frame).
struct Cel {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    /// One byte a pixel (its colour in the sprite's palette), or four (BGRA) when the sprite has no palette.
    px: Vec<u8>,
    /// In place of `px` for a drawing of flat colours (`Sprite::plain`): how many pixels on from the last are of a colour,
    /// and which. A quarter of the bytes or less.
    runs: Vec<(u8, [u8; 4])>,
}

impl Cel {
    /// Its pixels, unpacked when they are kept as runs.
    fn open(&self) -> std::borrow::Cow<'_, [u8]> {
        if self.runs.is_empty() {
            return (&self.px[..]).into();
        }
        let mut px = Vec::with_capacity((self.w * self.h * 4) as usize);
        for (n, c) in &self.runs {
            (0..*n).for_each(|_| px.extend_from_slice(c));
        }
        px.into()
    }

    fn pack(&mut self) {
        let mut runs: Vec<(u8, [u8; 4])> = Vec::new();
        for c in self.px.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]) {
            match runs.last_mut() {
                Some((n, last)) if *last == c && *n < u8::MAX => *n += 1,
                _ => runs.push((1, c)),
            }
        }
        if runs.len() * 5 < self.px.len() {
            runs.shrink_to_fit();
            (self.px, self.runs) = (Vec::new(), runs);
        }
    }
}

pub(crate) struct Sprite {
    /// Its pictures' key (`PICS`).
    id: u64,
    frames: Vec<Cel>,
    /// Its colours (BGRA), at most 256; empty when it has more.
    palette: Vec<[u8; 4]>,
    /// How many times a frame is enlarged as a picture.
    scale: u32,
    /// One frame's size as a picture (after the pixel enlarging), and its height as a share of the box height.
    fw: u32,
    fh: u32,
    nat_h: f32,
    fps: f32,
    /// What goes on after each frame; empty for a strip whose frames are shown one after the other as drawn (pixels).
    between: Vec<between::Between>,
    /// The ways between frames that do not simply follow each other (`pair_up`).
    pairs: HashMap<(usize, usize), (between::Box4, flow::Flow)>,
    /// How each frame goes on into the next in a drawing with thin lines (`find_ways`), once that is found.
    passes: std::sync::OnceLock<Vec<between::Pass>>,
}

/// How an effect moves with a song.
#[derive(Clone, Copy, Default)]
pub struct Dance {
    /// How far the room behind it is moved now: what stands in it goes along (never up, off the banner's foot).
    pub shift: (f32, f32),
    /// How much taller all of it stands now, from its foot up (0.05: a twentieth).
    pub up: f32,
}

thread_local! {
    /// While an effect that dances is painted: the height its foot is at, and how much taller it is drawn from there up.
    static STRETCH: Cell<Option<(f32, f32)>> = const { Cell::new(None) };
}

/// A height on the screen, and a length up it, as the dance has them.
fn stretched(y: f32, h: f32) -> (f32, f32) {
    STRETCH.with(|s| s.get()).map_or((y, h), |(foot, k)| (foot - (foot - y) * k, h * k))
}

/// The pieces of a drawing and its net of ways, as the dance has them.
fn dancing(pieces: &mut [MixPiece], net: &mut Option<gpui::MixNet>) {
    if STRETCH.with(|s| s.get()).is_none() {
        return;
    }
    for at in pieces.iter_mut().flat_map(|p| [&mut p.from_at, &mut p.to_at]) {
        (at[1], at[3]) = stretched(at[1], at[3]);
    }
    if let Some(n) = net {
        (n.at[1], n.at[3]) = stretched(n.at[1], n.at[3]);
        n.unit[1] = stretched(0., n.unit[1]).1;
    }
}

/// Where a sprite's frame lies on the screen: its top left corner and how large one of its pixels shows.
#[derive(Clone, Copy)]
struct Lie {
    x: f32,
    y: f32,
    k: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum From {
    Top,
    Bottom,
    Left,
    Right,
    Edges,
    Area,
    Corner(bool, bool),
    Center,
    Ground,
}

#[derive(Clone, Copy, PartialEq)]
enum Move {
    Fall,
    Rise,
    DriftLeft,
    DriftRight,
    Float,
    Orbit,
    Pop,
    Walk,
    Still,
}

struct Layer {
    sprite: String,
    count: usize,
    from: From,
    mv: Move,
    speed: [f32; 2],
    size: Option<[f32; 2]>,
    life: [f32; 2],
    delay: [f32; 2],
    sway: f32,
    fade: bool,
    flip: bool,
    z: i32,
    /// [time, x, y, scale, rotation] by hand; None for particles.
    keys: Option<Vec<[f32; 5]>>,
    key_loop: bool,
    /// Scaled to cover the whole box (times the key's scale), for a full-card atmosphere or scene.
    fill: bool,
    opacity: f32,
    /// A walker's keys: x is measured from this x as on a banner BANNER_WIDE times as wide as high, whatever the box's
    /// width, so the distance it covers keeps to its height (its drawn stride) and a planted foot stands still. Layers
    /// that mark its steps share the same x. It moves on its own drawn frames.
    pace: Option<f32>,
    /// It shows only for a part of every round: (from, to, how long a round is), its strip and its keys starting over as it
    /// comes. A creature that rests and then acts is two of these, each taking over from the other.
    seen: Option<[f32; 3]>,
    /// It hangs in the scene's sky (`SKY`): left out where the scene plays over a room. The ground stays, with what
    /// stands on it: without it every creature would be gone from the room, or in the air.
    sky: bool,
    /// A creature that goes by ducking behind what stands before it (`DIVES`), where its strip ends with it still up.
    dives: bool,
    /// How far on in its strip it is beside the effect's clock (seconds): a copy of something loose keeps its own time.
    ahead: f32,
    /// How long after its keys' own times it plays, strip and keys (seconds): one of several set off together.
    late: f32,
    /// When it shows, and what takes over from it (turns.rs).
    turns: Vec<turns::Turn>,
}

/// The loose things an effect shows several of (rocks, leaves, sparks, birds), by effect: each copy starts at its own
/// frame of the strip. On the one clock they all turned, flickered and flapped as one. Only what stands alone and whose
/// strip runs round: not pieces drawn to meet (a bamboo's joints, a wave and its foam, a light and its reflection), nor
/// strips handed on from one to the next.
const LOOSE: &[(&str, &[&str])] = &[
    ("arcade", &["rock", "shard", "flame", "drone_b"]),
    ("bigwave", &["wall"]),
    ("blade", &["leag", "leay"]),
    ("clockwork", &["key", "hand"]),
    ("deepsea", &["school", "jelly", "prey"]),
    ("dragon", &["crane"]),
    ("ember", &["coal", "splint", "spark", "bird"]),
    ("fallgust", &["clump1", "clump2", "clump3", "leaf1", "leaf2", "leaf3", "leaf4", "leaf5", "leaf6", "leaf7", "leaf8"]),
    ("fossil", &["rock", "femur", "ammonite", "ptero"]),
    ("galaxy", &["star"]),
    ("ghosttrain", &["tree"]),
    ("glitch", &["knob", "tube"]),
    ("jazz", &["note1", "note2", "note3"]),
    ("kaiju", &["chunk", "pigeon"]),
    ("marshlights", &["spark", "swarm", "seed", "glint"]),
    ("mecha", &["nut", "debris", "drone"]),
    ("moth", &["leaf", "leaf2"]),
    ("pirate", &["gull"]),
    ("plush", &["squig"]),
    ("retro90", &["block", "block_b", "marble", "marble_b", "ball", "plane", "yoyo"]),
    ("saturn", &["iceA", "iceB", "iceC"]),
    ("stainedglass", &["shard-a", "shard-b", "shard-c", "finch"]),
    ("supercell", &["leaf"]),
    ("terraces", &["bamboo"]),
    ("thunder", &["crow", "leaf"]),
    ("volcano", &["steam", "ash"]),
    ("waterfall", &["fern", "vine"]),
];

/// What hangs in a scene's sky (and its light on the water), by effect: a room has no sky.
const SKY: &[(&str, &[&str])] = &[("midautumn", &["moon", "cloud", "glint"])];

/// Who ducks behind what stands before them as their strip ends, by effect.
const DIVES: &[(&str, &[&str])] = &[("autumn", &["puff"])];

/// What bursts out in several places at once, by effect: one after another, a few frames apart.
const BURSTS: &[(&str, &[&str])] = &[("ember", &["flare"]), ("ninetails", &["burst", "slab"])];

/// Gives each copy of the effect's loose things its own time, and marks what hangs in its sky.
fn loosen(id: &str, layers: &mut [Layer], sprites: &HashMap<String, Sprite>) {
    let of = |list: &'static [(&str, &[&str])]| list.iter().find(|e| e.0 == id).map_or(&[][..], |e| e.1);
    for l in layers.iter_mut() {
        l.sky = of(SKY).contains(&l.sprite.as_str());
        l.dives = of(DIVES).contains(&l.sprite.as_str());
    }
    for name in of(LOOSE) {
        let Some(sp) = sprites.get(*name) else { continue };
        for (i, l) in layers.iter_mut().filter(|l| l.sprite == *name && l.keys.is_some()).enumerate() {
            l.ahead = ((i as f32 * 0.618_034).fract() * sp.frames.len() as f32).floor() / sp.fps;
        }
    }
    for name in of(BURSTS) {
        let Some(sp) = sprites.get(*name) else { continue };
        let mut set_off: HashMap<i32, usize> = HashMap::new();
        for l in layers.iter_mut().filter(|l| l.sprite == *name) {
            let Some(seen) = l.keys.as_ref().and_then(|k| k.windows(2).find(|w| w[0][3].max(w[1][3]) > 0.02)).map(|w| w[0][0]) else { continue };
            let n = set_off.entry((seen * 20.).round() as i32).or_default();
            l.late = [0., 2., 3.5, 1., 2.7][*n % 5] / sp.fps;
            *n += 1;
        }
    }
}

pub struct Effect {
    sprites: HashMap<String, Sprite>,
    intro: Vec<Layer>,
    looped: Vec<Layer>,
    intro_end: f32,
    /// How long one play of the loop lasts, and the rest before each play (nothing shows then). A rest of 0: the
    /// loop runs on without a break.
    play: f32,
    rest: f32,
    /// One scene drawn as a whole: its keyed layers are measured from the banner's middle as on one BANNER_WIDE times as
    /// wide as high, whatever its width, so what stands on its ground stays there. A wider banner shows more of its ends.
    scene: bool,
    /// A whole place, this many times as wide as high: it covers the banner, cut where it overflows, as a room does.
    cover: Option<f32>,
}

impl Effect {
    /// Where the loop stands at `t` (past the intro): Ok(seconds into this play), or Err(seconds left of a rest).
    fn after_intro(&self, t: f32) -> Result<f32, f32> {
        let lt = t - self.intro_end;
        if self.rest <= 0. {
            return Ok(lt);
        }
        let c = lt % (self.rest + self.play);
        if c < self.rest { Err(self.rest - c) } else { Ok(c - self.rest) }
    }
}

/// An effect asked for: being read, or what reading gave (nothing when it isn't on this PC). `whole`: the file this app
/// knows was read, so there is nothing more to read; else an older drawing stands in until that file is here.
enum Got {
    Reading,
    Read { effect: Option<Arc<Drawn>>, whole: bool },
}

/// What a pack holds.
enum Drawn {
    Effect(Effect),
    Room(room::Room),
}

#[derive(Default)]
struct Loaded(HashMap<&'static str, Got>);
impl Global for Loaded {}

thread_local! {
    /// When (on the shared clock) each shown effect began, by its key.
    static BEGAN: RefCell<HashMap<String, f32>> = RefCell::new(HashMap::new());
    /// When each read effect was last drawn.
    static DRAWN: RefCell<HashMap<&'static str, Instant>> = RefCell::new(HashMap::new());
    /// The frames showing now as pictures, and when each last did: by window (each has its own atlas), sprite, frame and
    /// whether it is mirrored.
    static PICS: RefCell<HashMap<(WindowId, u64, usize, bool), (Arc<RenderImage>, Instant)>> = RefCell::new(HashMap::new());
    /// The files' stands last seen (packs::changes), for `sweep`.
    static SEEN: RefCell<u64> = const { RefCell::new(0) };
    /// The worn effects not here yet (`sweep` asks for them again).
    static WORN: RefCell<HashSet<&'static str>> = RefCell::new(HashSet::new());
    /// Each effect's still, read once.
    static THUMBS: RefCell<HashMap<String, Arc<Image>>> = RefCell::new(HashMap::new());
}

fn loaded(id: &str, cx: &mut App) -> Option<Arc<Drawn>> {
    let e = fx(id)?;
    let here = packs::stand(&e.pack) == Stand::Here;
    match cx.default_global::<Loaded>().0.get(e.id) {
        Some(Got::Reading) => return None,
        Some(Got::Read { effect, whole }) if *whole || !here => return effect.clone(),
        _ => {}
    }
    // (An older drawing plays on while the new one is read.)
    let standing = match cx.default_global::<Loaded>().0.insert(e.id, Got::Reading) {
        Some(Got::Read { effect, .. }) => effect,
        _ => None,
    };
    let task = cx.background_executor().spawn(async move {
        #[cfg(feature = "shot")]
        if let Some(d) = drawn_at_hand(e.id) {
            return (Some(Arc::new(d)), true);
        }
        let bytes = if here { packs::read(&e.pack) } else { None };
        let whole = bytes.is_some();
        (bytes.and_then(|b| read(e.id, &b)).or_else(|| packs::older(e.id, &e.pack).and_then(|b| read(e.id, &b))).map(Arc::new), whole)
    });
    let kept = standing.clone();
    cx.spawn(async move |cx| {
        let (effect, whole) = task.await;
        cx.update(|cx| {
            cx.default_global::<Loaded>().0.insert(e.id, Got::Read { effect: effect.or(kept), whole });
            cx.refresh_windows();
        });
    })
    .detach();
    standing
}

/// BLOXKEEP_SHOT_ART=<folder>: a hidden shot's drawings straight from their folder, before they are packed.
#[cfg(feature = "shot")]
fn drawn_at_hand(id: &str) -> Option<Drawn> {
    let dir = std::path::PathBuf::from(std::env::var_os("BLOXKEEP_SHOT_ART")?).join(id);
    let files: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir).ok()?.flatten().filter_map(|f| Some((f.file_name().into_string().ok()?, std::fs::read(f.path()).ok()?))).collect();
    let files: Vec<(String, &[u8])> = files.iter().map(|(n, b)| (n.clone(), b.as_slice())).collect();
    let id = id.strip_prefix("theme").unwrap_or("");
    if files.iter().any(|f| f.0 == "room.json" || f.0 == "theme.json") { room::Room::read(id, &files).map(Drawn::Room) } else { read_effect(id, &files).map(Drawn::Effect) }
}

/// The effect can play now: its drawings, or an older drawing of it, are read.
pub fn plays(id: &str, cx: &App) -> bool {
    cx.try_global::<Loaded>().is_some_and(|l| matches!(l.0.get(id), Some(Got::Read { effect: Some(_), .. })))
}

fn pair(v: Option<&Value>, d: [f32; 2]) -> [f32; 2] {
    match v {
        Some(Value::Array(a)) if a.len() >= 2 => [a[0].as_f64().unwrap_or(d[0] as f64) as f32, a[1].as_f64().unwrap_or(d[1] as f64) as f32],
        // (One value: that size, always.)
        Some(Value::Array(a)) if a.len() == 1 => [a[0].as_f64().unwrap_or(d[0] as f64) as f32; 2],
        Some(Value::Number(n)) => [n.as_f64().unwrap_or(0.) as f32; 2],
        _ => d,
    }
}

fn layer(v: &Value) -> Option<Layer> {
    let sprite = v.get("sprite")?.as_str()?.to_owned();
    let from = match v.get("from").and_then(|s| s.as_str()).unwrap_or("area") {
        "top" => From::Top,
        "bottom" => From::Bottom,
        "left" => From::Left,
        "right" => From::Right,
        "edges" => From::Edges,
        "corner-tl" => From::Corner(false, false),
        "corner-tr" => From::Corner(true, false),
        "corner-bl" => From::Corner(false, true),
        "corner-br" => From::Corner(true, true),
        "center" => From::Center,
        "ground" => From::Ground,
        _ => From::Area,
    };
    let mv = match v.get("move").and_then(|s| s.as_str()).unwrap_or("float") {
        "fall" => Move::Fall,
        "rise" => Move::Rise,
        "drift-left" => Move::DriftLeft,
        "drift-right" => Move::DriftRight,
        "orbit" => Move::Orbit,
        "pop" => Move::Pop,
        "walk" => Move::Walk,
        "still" => Move::Still,
        _ => Move::Float,
    };
    let keys = v.get("keys").and_then(|k| k.as_array()).map(|ks| {
        ks.iter()
            .filter_map(|k| {
                let a = k.as_array()?;
                let n = |i: usize, d: f64| a.get(i).and_then(|x| x.as_f64()).unwrap_or(d) as f32;
                Some([n(0, 0.), n(1, 0.5), n(2, 0.5), n(3, 1.), n(4, 0.)])
            })
            .collect::<Vec<_>>()
    });
    Some(Layer {
        sprite,
        count: v.get("count").and_then(|c| c.as_u64()).unwrap_or(1).min(64) as usize,
        from,
        mv,
        speed: pair(v.get("speed"), [0.1, 0.2]),
        size: v.get("size").map(|s| pair(Some(s), [0.1, 0.1])),
        life: pair(v.get("life"), [3., 5.]),
        delay: pair(v.get("delay"), [0., 0.]),
        sway: v.get("sway").and_then(|s| s.as_f64()).unwrap_or(0.) as f32,
        // (One that comes and goes by turns is there at once: what it takes over from is gone.)
        fade: v.get("fade").and_then(|s| s.as_bool()).unwrap_or(v.get("seen").is_none()),
        flip: v.get("flip").and_then(|s| s.as_bool()).unwrap_or(false),
        z: v.get("z").and_then(|s| s.as_i64()).unwrap_or(0) as i32,
        key_loop: v.get("loop").and_then(|s| s.as_bool()).unwrap_or(false),
        fill: v.get("fill").and_then(|s| s.as_bool()).unwrap_or(false),
        opacity: v.get("opacity").and_then(|s| s.as_f64()).unwrap_or(1.).clamp(0., 1.) as f32,
        pace: v.get("pace").and_then(|s| s.as_f64()).map(|x| x as f32),
        seen: v.get("seen").and_then(|s| s.as_array()).filter(|s| s.len() == 3).map(|s| [0, 1, 2].map(|i| s[i].as_f64().unwrap_or(0.) as f32)).filter(|s| s[2] > 0.),
        sky: false,
        dives: false,
        ahead: 0.,
        late: 0.,
        turns: Vec::new(),
        // (A fill with no keys stands centred, whole.)
        keys: keys.filter(|k| !k.is_empty()).or_else(|| (v.get("fill").and_then(|s| s.as_bool()) == Some(true)).then(|| vec![[0., 0.5, 0.5, 1., 0.]])),
    })
}

impl Sprite {
    /// A strip of `frames` frames side by side, kept small.
    fn cut(strip: &image::RgbaImage, frames: u32, scale: u32, nat_h: f32, fps: f32) -> Sprite {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let (sw, sh) = strip.dimensions();
        let (fw, raw) = (sw / frames, strip.as_raw());
        let at = |x: u32, y: u32| -> [u8; 4] {
            let i = (y as usize * sw as usize + x as usize) * 4;
            // (What can't be seen is one colour: an empty pixel's colour is anything in a file.)
            if raw[i + 3] == 0 { [0; 4] } else { [raw[i + 2], raw[i + 1], raw[i], raw[i + 3]] }
        };
        let mut palette: Vec<[u8; 4]> = Vec::new();
        let mut places: HashMap<[u8; 4], u8> = HashMap::new();
        let mut last = None;
        'colours: for y in 0..sh {
            for x in 0..fw * frames {
                let c = at(x, y);
                if last == Some(c) {
                    continue;
                }
                last = Some(c);
                if !places.contains_key(&c) {
                    if palette.len() == 256 {
                        palette.clear();
                        break 'colours;
                    }
                    places.insert(c, palette.len() as u8);
                    palette.push(c);
                }
            }
        }
        let cels = (0..frames)
            .map(|f| {
                let left = f * fw;
                let (mut x0, mut y0, mut x1, mut y1) = (fw, sh, 0, 0);
                for y in 0..sh {
                    for x in 0..fw {
                        if at(left + x, y)[3] != 0 {
                            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                        }
                    }
                }
                if x1 == 0 {
                    return Cel { x: 0, y: 0, w: 0, h: 0, px: Vec::new(), runs: Vec::new() };
                }
                let (w, h) = (x1 - x0, y1 - y0);
                let mut px = Vec::with_capacity(w as usize * h as usize * if palette.is_empty() { 4 } else { 1 });
                let mut last = ([0; 4], places.get(&[0; 4]).copied());
                for y in y0..y1 {
                    for x in x0..x1 {
                        let c = at(left + x, y);
                        if palette.is_empty() {
                            px.extend_from_slice(&c);
                            continue;
                        }
                        if last.0 != c || last.1.is_none() {
                            last = (c, places.get(&c).copied());
                        }
                        px.push(last.1.unwrap_or(0));
                    }
                }
                Cel { x: x0, y: y0, w, h, px, runs: Vec::new() }
            })
            .collect();
        Sprite { id: NEXT.fetch_add(1, Ordering::Relaxed), frames: cels, palette, scale, fw: fw * scale, fh: sh * scale, nat_h, fps, between: Vec::new(), pairs: HashMap::new(), passes: Default::default() }
    }

    /// `cut`, with the ways between its frames when they are to be shown going on into each other (not pixels).
    fn mixed(strip: &image::RgbaImage, frames: u32, scale: u32, nat_h: f32, fps: f32) -> Sprite {
        let mut sprite = Self::cut(strip, frames, scale, nat_h, fps);
        #[cfg(all(test, feature = "shot"))]
        if cuts_test::looking() {
            return sprite;
        }
        if scale == 1 {
            sprite.between = between::of(&sprite);
        }
        sprite
    }

    /// A strip already as large as it shows (the pets', pet.rs), its frames shown as drawn until `find_ways` is done.
    pub(crate) fn plain(strip: &image::RgbaImage, frames: u32) -> Sprite {
        let mut sprite = Self::cut(strip, frames, 1, 1., 1.);
        if sprite.palette.is_empty() {
            sprite.frames.iter_mut().for_each(Cel::pack);
        }
        sprite
    }

    /// Finds how each frame goes on into the next, the last (`looped`) into the first.
    pub(crate) fn find_ways(&self, looped: bool) {
        let n = self.frames.len();
        let last = if looped && n > 1 { n } else { n - 1 };
        let _ = self.passes.set((0..last).map(|i| between::pass((self, i, false), (self, (i + 1) % n, false))).collect());
    }

    /// How frame `i` goes on into the next, once found.
    pub(crate) fn way_on(&self, i: usize) -> Option<&between::Pass> {
        self.passes.get()?.get(i)
    }

    /// The bytes it is kept in.
    #[cfg(test)]
    pub(crate) fn weight(&self) -> usize {
        let ways: usize = self.passes.get().into_iter().flatten().filter_map(|p| p.ways.as_ref()).map(|w| w.1.ways.len() * 8).sum();
        self.frames_weight() + ways
    }

    #[cfg(test)]
    pub(crate) fn unpacked_weight(&self) -> usize {
        self.frames.iter().map(|c| c.open().len()).sum::<usize>() + self.palette.len() * 4
    }

    #[cfg(test)]
    pub(crate) fn frames_weight(&self) -> usize {
        self.frames.iter().map(|c| c.px.len() + c.runs.len() * 5).sum::<usize>() + self.palette.len() * 4
    }

    /// One frame's size.
    pub(crate) fn whole(&self) -> (u32, u32) {
        (self.fw, self.fh)
    }

    /// Frame `i` with the whole frame's corner at `at`, each of its pixels `k` wide.
    pub(crate) fn put(&self, window: &mut Window, i: usize, flip: bool, at: (f32, f32), k: f32, alpha: f32) {
        let clip = window.content_mask().bounds;
        self.show(window, i.min(self.frames.len() - 1), 0., true, flip, Lie { x: at.0, y: at.1, k }, alpha, clip);
    }

    /// Paints the moment `along` of the way (0 to 1) from one frame into another (of this strip or of another as large),
    /// their corner at `at`, each of their pixels `k` wide. `how`: the way, found for them as they are seen, or
    /// (`mirrored`) for them the other way round; none: each is shown as drawn, half the time.
    ///
    /// Two that can't be mixed are never seen at once: the first is carried along its ways up to the middle, then the
    /// second along what is left of them. The shader carries a picture as far as it is mixed in, so there the ways are
    /// made that much longer and next to nothing of the other is mixed in.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn pour(window: &mut Window, a: between::Seen, b: between::Seen, how: Option<&between::Pass>, mirrored: bool, along: f32, at: (f32, f32), k: f32) {
        let one = if along < 0.5 { a } else { b };
        let alike = a.0.id == b.0.id && (a.1, a.2) == (b.1, b.2);
        let Some(how) = how.filter(|p| along > 0. && along < 1. && !alike && (p.mixed || p.ways.is_some())) else {
            return one.0.put(window, one.1, one.2, at, k, 1.);
        };
        let (mixed, longer) = how.at(along);
        let placed = |(s, i, flip): between::Seen| {
            let (x, y, w, h) = s.area(i, flip);
            ([at.0 + x as f32 * k, at.1 + y as f32 * k, w as f32 * k, h as f32 * k], [0., 0., w as f32, h as f32])
        };
        let ((from_at, from_cut), (to_at, to_cut)) = (placed(a), placed(b));
        let net = how.ways.as_ref().map(|(b, flow)| {
            let left = if mirrored { a.0.fw as f32 - b[0] - b[2] } else { b[0] };
            let unit = [if mirrored { -k } else { k } * longer, k * longer];
            gpui::MixNet { at: [at.0 + left * k, at.1 + b[1] * k, b[2] * k, b[3] * k], unit, cols: flow.cols as u32, rows: flow.rows as u32, ways: flow.ways.clone() }
        });
        let (from, to) = (a.0.picture(a.1, a.2, window), b.0.picture(b.1, b.2, window));
        let clip = window.content_mask().bounds;
        let _ = window.paint_mixed(clip, from.as_ref(), to.as_ref(), vec![MixPiece { from_at, to_at, from_cut, to_cut, ..Default::default() }], mixed, net, None);
    }

    /// What `pour` paints, worked out here as the shader does it (vendor/gpui_renderer_d3d11, `mix_fragment`), for looking
    /// at and measuring.
    #[cfg(test)]
    pub(crate) fn poured(a: between::Seen, b: between::Seen, how: Option<&between::Pass>, mirrored: bool, along: f32) -> image::RgbaImage {
        let (fw, fh) = (a.0.fw, a.0.fh);
        let whole = |(s, i, flip): between::Seen| {
            let (left, top, w, h) = s.area(i, flip);
            let px = s.pixels(i, flip);
            move |x: f32, y: f32| -> [f32; 4] {
                let (x, y) = (x - left as f32 - 0.5, y - top as f32 - 0.5);
                let (x0, y0) = (x.floor(), y.floor());
                let mut sum = [0f32; 4];
                for (i, j) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
                    let (cx, cy) = (x0 + i, y0 + j);
                    if cx >= 0. && cy >= 0. && cx < w as f32 && cy < h as f32 {
                        let k = (cy as usize * w as usize + cx as usize) * 4;
                        let part = (1. - (x - cx).abs()) * (1. - (y - cy).abs()) * px[k + 3] as f32 / 255.;
                        (0..3).for_each(|c| sum[c] += px[k + 2 - c] as f32 * part);
                        sum[3] += part;
                    }
                }
                sum
            }
        };
        let (from, to) = (whole(a), whole(b));
        let (mixed, longer) = how.map_or((if along < 0.5 { 0. } else { 1. }, 0.), |h| if h.mixed || h.ways.is_some() { h.at(along) } else { (if along < 0.5 { 0. } else { 1. }, 0.) });
        image::RgbaImage::from_fn(fw, fh, |x, y| {
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            let way = how.and_then(|h| h.ways.as_ref()).map_or([0.; 2], |(b, flow)| {
                let u = (if mirrored { fw as f32 - x } else { x } - b[0]) / b[2];
                let w = flow.at(u, (y - b[1]) / b[3]);
                [if mirrored { -w[0] } else { w[0] } * longer, w[1] * longer]
            });
            let (p, q) = (from(x - way[0] * mixed, y - way[1] * mixed), to(x + way[0] * (1. - mixed), y + way[1] * (1. - mixed)));
            let c = [0, 1, 2, 3].map(|i| p[i] * (1. - mixed) + q[i] * mixed);
            if c[3] <= 0.0005 { image::Rgba([0; 4]) } else { image::Rgba([(c[0] / c[3]).min(255.) as u8, (c[1] / c[3]).min(255.) as u8, (c[2] / c[3]).min(255.) as u8, (c[3] * 255.).round() as u8]) }
        })
    }

    /// Paints the moment `along` of the way (0 to 1) from frame `i` into the next one (`last`: into nothing), the frame
    /// lying at `lie` and seen in `clip`.
    #[allow(clippy::too_many_arguments)]
    fn show(&self, window: &mut Window, i: usize, along: f32, last: bool, flip: bool, lie: Lie, alpha: f32, clip: Bounds<Pixels>) {
        use between::Between;
        let to = (i + 1) % self.frames.len();
        let whole = |i: usize| (self.frames[i].w > 0).then(|| {
            let c = &self.frames[i];
            [c.x as f32, c.y as f32, c.w as f32, c.h as f32]
        });
        let list: Vec<between::Thing> = match self.between.get(i) {
            _ if last => vec![(whole(i), None, (0., 0.), false)],
            Some(Between::Things(list)) => list.clone(),
            _ => vec![(whole(i), whole(to), (0., 0.), false)],
        };
        // (Drawn up to the frame's own side, it goes on there in the next part of a wide picture cut in parts.)
        let one = last || matches!(self.between.get(i), Some(Between::Whole(_)) | None);
        let (fw, fh) = (self.fw as f32, self.fh as f32);
        let sides = |b: Option<between::Box4>| b.map(|b| [b[0] <= 0., b[0] + b[2] >= fw, b[1] <= 0., b[1] + b[3] >= fh]);
        let ends = match (sides(whole(i)), sides(whole(to)).filter(|_| !last)) {
            (Some(a), Some(b)) => std::array::from_fn(|k| a[k] && b[k]),
            (Some(a), None) | (None, Some(a)) => a,
            _ => [false; 4],
        };
        let ends = ends.map(|e| e && one);
        // (A clear pixel round each, so its edge stays soft.)
        let placed = |b: between::Box4, i: usize, (dx, dy): (f32, f32)| {
            let (left, top, ..) = self.area(i, flip);
            let x = if flip { self.fw as f32 - b[0] - b[2] } else { b[0] };
            let [l, r, t, f] = ends.map(|e| if e { 0. } else { 1. });
            let (l, r) = if flip { (r, l) } else { (l, r) };
            let (x, y, w, h) = (x - l, b[1] - t, b[2] + l + r, b[3] + t + f);
            let dx = if flip { -dx } else { dx };
            ([lie.x + (x + dx) * lie.k, lie.y + (y + dy) * lie.k, w * lie.k, h * lie.k], [x - left as f32, y - top as f32, w, h])
        };
        let mut pieces = Vec::with_capacity(list.len());
        let flush = ends.iter().zip(if flip { [2, 1, 4, 8] } else { [1, 2, 4, 8] }).map(|(e, k)| *e as u32 * k).sum();
        // (One drawing gives way to the other about the middle, quicker than an eye finds both.)
        let turned = ((along - 0.4) / 0.2).clamp(0., 1.);
        for (a, b, way, two) in list {
            let mut piece = MixPiece { flush, share: two.then_some(turned), ..Default::default() };
            let (mut da, mut db) = ((0., 0.), (0., 0.));
            if a.is_some() && b.is_some() {
                da = (way.0 * along, way.1 * along);
                db = (way.0 * (along - 1.), way.1 * (along - 1.));
            }
            if let Some(p) = a {
                (piece.from_at, piece.from_cut) = placed(p, i, da);
            }
            if let Some(q) = b {
                (piece.to_at, piece.to_cut) = placed(q, to, db);
            }
            pieces.push(piece);
        }
        // (Nothing of it in the box: no picture is made for it.)
        let seen = |at: [f32; 4]| at[2] > 0. && Bounds::new(point(px(at[0]), px(at[1])), size(px(at[2]), px(at[3]))).intersects(&clip);
        pieces.retain(|p| seen(p.from_at) || seen(p.to_at));
        if pieces.is_empty() || alpha <= 0. {
            return;
        }
        let mut net = match self.between.get(i) {
            Some(Between::Whole(Some((b, flow)))) if !last => {
                let left = if flip { self.fw as f32 - b[0] - b[2] } else { b[0] };
                let unit = [if flip { -lie.k } else { lie.k }, lie.k];
                let at = [lie.x + left * lie.k, lie.y + b[1] * lie.k, b[2] * lie.k, b[3] * lie.k];
                Some(gpui::MixNet { at, unit, cols: flow.cols as u32, rows: flow.rows as u32, ways: flow.ways.clone() })
            }
            _ => None,
        };
        dancing(&mut pieces, &mut net);
        // (An empty frame has no picture: the other one is drawn as going there.)
        let from = whole(i).and_then(|_| self.picture(i, flip, window));
        let next = if last { None } else { whole(to).and_then(|_| self.picture(to, flip, window)) };
        window.with_element_opacity(Some(alpha), |win| {
            let _ = win.paint_mixed(clip, from.as_ref(), next.as_ref(), pieces, along, net, None);
        });
    }

    /// Finds the ways a swimmer's frames need: its `stroke` first ones going round, the rest (its bends) from and to each
    /// of all.
    fn pair_up(&mut self, stroke: usize) {
        let n = self.frames.len();
        let list: Vec<_> = (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j))).filter(|&(i, j)| j >= stroke || j == i + 1 || (i, j + 1) == (0, stroke)).collect();
        self.pairs = between::pairs(self, &list);
    }

    /// Paints the moment `along` of the way from frame `i` into frame `j`, its middle at `mid` and turned about it.
    #[allow(clippy::too_many_arguments)]
    fn show_turned(&self, window: &mut Window, (i, j): (usize, usize), along: f32, mid: [f32; 2], turn: f32, k: f32, clip: Bounds<Pixels>) {
        let corner = [mid[0] - self.fw as f32 / 2. * k, mid[1] - self.fh as f32 / 2. * k];
        let on = |x: f32, y: f32, w: f32, h: f32| [corner[0] + x * k, corner[1] + y * k, w * k, h * k];
        let placed = |i: usize| {
            let (x, y, w, h) = self.area(i, false);
            (on(x as f32, y as f32, w as f32, h as f32), [0., 0., w as f32, h as f32])
        };
        let ((from_at, from_cut), (to_at, to_cut)) = (placed(i), placed(j));
        let net = self.pairs.get(&(i, j)).map(|(b, flow)| gpui::MixNet { at: on(b[0], b[1], b[2], b[3]), unit: [k, k], cols: flow.cols as u32, rows: flow.rows as u32, ways: flow.ways.clone() });
        let (from, to) = (self.picture(i, false, window), self.picture(j, false, window));
        let _ = window.paint_mixed(clip, from.as_ref(), to.as_ref(), vec![MixPiece { from_at, to_at, from_cut, to_cut, ..Default::default() }], along, net, Some((turn, mid)));
    }

    /// Paints the moment `along` of the way from this one's first frame into `to`'s, each drawn in a file of its own:
    /// what they show goes by `way` along the screen, its top and its foot from where the one has them to where the other
    /// does. Cut off at `edge` on the left, its first bit there is drawn out as it goes, so no gap opens.
    #[allow(clippy::too_many_arguments)]
    fn pass(&self, to: &Sprite, window: &mut Window, along: f32, way: f32, lie: Lie, to_lie: Lie, edge: f32, alpha: f32, clip: Bounds<Pixels>) {
        // On the screen (left, top, width, height), and in its own picture; a clear pixel round it.
        let own = |s: &Sprite, lie: Lie| {
            let c = &s.frames[0];
            let (left, top, ..) = s.area(0, false);
            let (x, y, w, h) = (c.x as f32 - 1., c.y as f32 - 1., c.w as f32 + 2., c.h as f32 + 2.);
            ([lie.x + x * lie.k, lie.y + y * lie.k, w * lie.k, h * lie.k], [x - left as f32, y - top as f32, w, h])
        };
        let ((a, a_cut), (b, b_cut)) = (own(self, lie), own(to, to_lie));
        let mid = |p: f32, q: f32| p + (q - p) * along;
        let (y, h) = (mid(a[1], b[1]), mid(a[3], b[3]));
        let near = 6. * lie.k;
        let cut_off = a[0] < edge + near && b[0] < edge + near;
        // Where the drawn-out bit ends: on a whole pixel, so the two sides meet.
        let scale = window.scale_factor();
        let split = ((edge + 24. * lie.k) * scale).round() / scale;
        let part = |own: [f32; 4], cut: [f32; 4], by: f32, k: f32, first: bool| {
            let (x0, x1) = (own[0], own[0] + own[2]);
            let (at0, at1, from, to) = match (cut_off, first) {
                (false, _) => (x0 + by, x1 + by, x0, x1),
                (true, true) => (x0, split, x0, split - by),
                (true, false) => (split, x1 + by, split - by, x1),
            };
            if to <= from || at1 <= at0 {
                return ([0.; 4], [0.; 4]);
            }
            ([at0, y, at1 - at0, h], [cut[0] + (from - x0) / k, cut[1], (to - from) / k, cut[3]])
        };
        let pieces = [true, false]
            .into_iter()
            .filter(|first| cut_off || !first)
            .map(|first| {
                let (from_at, from_cut) = part(a, a_cut, way * along, lie.k, first);
                let (to_at, to_cut) = part(b, b_cut, way * (along - 1.), to_lie.k, first);
                MixPiece { from_at, to_at, from_cut, to_cut, ..Default::default() }
            })
            .collect();
        let (from, next) = (self.picture(0, false, window), to.picture(0, false, window));
        window.with_element_opacity(Some(alpha), |win| {
            let _ = win.paint_mixed(clip, from.as_ref(), next.as_ref(), pieces, along, None, None);
        });
    }

    /// Where frame `i`'s picture lies in the whole frame (left, top, width, height, as enlarged): what is drawn of it and
    /// a clear edge round that, which may reach past the frame.
    fn area(&self, i: usize, flip: bool) -> (i32, i32, u32, u32) {
        let c = &self.frames[i];
        let (w, h) = ((c.w + 2 * EDGE) * self.scale, (c.h + 2 * EDGE) * self.scale);
        let left = (c.x as i32 - EDGE as i32) * self.scale as i32;
        (if flip { self.fw as i32 - left - w as i32 } else { left }, (c.y as i32 - EDGE as i32) * self.scale as i32, w, h)
    }

    /// Frame `i`'s `area` as BGRA rows, mirrored when `flip`.
    fn pixels(&self, i: usize, flip: bool) -> Vec<u8> {
        let (_, _, w, h) = self.area(i, flip);
        let (row, scale, edge) = (w as usize * 4, self.scale as usize, EDGE as usize);
        let mut out = vec![0u8; row * h as usize];
        let c = &self.frames[i];
        let px = c.open();
        let cw = c.w as usize;
        for y in 0..c.h as usize {
            let top = (y + edge) * scale * row;
            for x in 0..cw {
                let k = y * cw + x;
                let p = if self.palette.is_empty() { [px[k * 4], px[k * 4 + 1], px[k * 4 + 2], px[k * 4 + 3]] } else { self.palette[px[k] as usize] };
                if p[3] == 0 {
                    continue;
                }
                let left = (edge + if flip { cw - 1 - x } else { x }) * scale;
                for q in 0..scale {
                    let o = top + (left + q) * 4;
                    out[o..o + 4].copy_from_slice(&p);
                }
            }
            for q in 1..scale {
                out.copy_within(top..top + row, top + q * row);
            }
        }
        if scale == 1 {
            tint_clear(&mut out, w as usize);
        }
        out
    }

    /// Frame `i` as a picture of `window`: the one showing, or a new one.
    fn picture(&self, i: usize, flip: bool, window: &Window) -> Option<Arc<RenderImage>> {
        let now = Instant::now();
        PICS.with(|p| {
            let mut p = p.borrow_mut();
            if let Some((pic, at)) = p.get_mut(&(window.window_handle().window_id(), self.id, i, flip)) {
                *at = now;
                return Some(pic.clone());
            }
            let (_, _, w, h) = self.area(i, flip);
            let pic = RenderImage::new(vec![image::Frame::new(image::RgbaImage::from_raw(w, h, self.pixels(i, flip))?)]).discard_after_upload();
            gpui_kit::label_picture(pic.id, "effect");
            let pic = Arc::new(pic);
            p.insert((window.window_handle().window_id(), self.id, i, flip), (pic.clone(), now));
            Some(pic)
        })
    }
}

fn read(id: &str, pack: &[u8]) -> Option<Drawn> {
    let files = packs::files(pack)?;
    if files.iter().any(|f| f.0 == "room.json" || f.0 == "theme.json") { room::Room::read(id.strip_prefix("theme").unwrap_or(""), &files).map(Drawn::Room) } else { read_effect(id, &files).map(Drawn::Effect) }
}

/// The effect read from its pack's files: sprites cut into frames, layers parsed.
fn read_effect(id: &str, files: &[(String, &[u8])]) -> Option<Effect> {
    let json: Value = serde_json::from_slice(files.iter().find(|f| f.0 == "effect.json")?.1).ok()?;
    let pixel = json.get("style").and_then(|s| s.as_str()) == Some("pixel");
    let layers = |k: &str| -> Vec<Layer> { json.get(k).and_then(|l| l.as_array()).map(|l| l.iter().filter_map(layer).collect()).unwrap_or_default() };
    let (intro, looped) = (layers("intro"), layers("loop"));
    let mut sprites = HashMap::new();
    for (name, def) in json.get("sprites")?.as_object()? {
        let file = def.get("file")?.as_str()?;
        let frames = def.get("frames").and_then(|f| f.as_u64()).unwrap_or(1).max(1) as u32;
        let png = image::load_from_memory(files.iter().find(|f| f.0 == file)?.1).ok()?.to_rgba8();
        let sh = png.height() as f32;
        let nat_h = if pixel { sh / PIXEL_ROWS } else { sh / 2. / SMOOTH_ROWS };
        let fps = def.get("fps").and_then(|f| f.as_f64()).unwrap_or(8.) as f32;
        sprites.insert(name.clone(), Sprite::mixed(&png, frames, if pixel { PIXEL_SCALE } else { 1 }, nat_h, fps));
    }
    let end = |ls: &[Layer]| ls.iter().map(|l| l.keys.as_ref().map_or(l.delay[1] + l.life[1], |k| k.last().map_or(0., |k| k[0]))).fold(0., f32::max);
    let intro_end = end(&intro);
    let (mut intro, mut looped) = (intro, looped);
    loosen(id, &mut intro, &sprites);
    loosen(id, &mut looped, &sprites);
    intro.sort_by_key(|l| l.z);
    looped.sort_by_key(|l| l.z);
    let num = |k: &str| json.get(k).and_then(|x| x.as_f64()).map(|x| x as f32);
    let rest = num("rest").unwrap_or(0.).clamp(0., 60.);
    let play = num("play").unwrap_or_else(|| end(&looped)).max(0.2);
    let scene = json.get("scene").and_then(|s| s.as_bool()).unwrap_or(false);
    let cover = num("cover").filter(|c| *c > 0.);
    turns::find(&mut intro, &sprites, scene, Some(intro_end));
    turns::find(&mut looped, &sprites, scene, (rest > 0.).then_some(play));
    Some(Effect { sprites, intro, looped, intro_end, play, rest, scene, cover })
}

/// A number in 0..1 from three numbers (splitmix64): a layer's particle, its cycle, and which of its choices.
fn rnd(a: u64, b: u64, c: u64) -> f32 {
    let mut z = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ c.wrapping_mul(0x94D0_49BB_1331_11EB);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

fn between(r: f32, range: [f32; 2]) -> f32 {
    range[0] + (range[1] - range[0]) * r
}

/// The effect for a box: `t` seconds since it began.
/// `bounds`: the box the effect is laid out in; `clip`: the part of it that shows. `on_room`: it plays over a room.
fn paint(e: &Effect, t: f32, layer_seed: u64, on_room: bool, bounds: Bounds<Pixels>, clip: Bounds<Pixels>, window: &mut Window) {
    let bounds = match e.cover {
        Some(wide) => {
            let h = bounds.size.height.max(bounds.size.width / wide);
            Bounds::centered_at(bounds.center(), size(h * wide, h))
        }
        None => bounds,
    };
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let (set, at) = if t < e.intro_end { (&e.intro, t) } else {
        match e.after_intro(t) {
            Ok(at) => (&e.looped, at),
            Err(_) => return,
        }
    };
    for (li, l) in set.iter().enumerate() {
        if l.sky && on_room {
            continue;
        }
        let Some(sp) = e.sprites.get(&l.sprite) else { continue };
        let seed = layer_seed ^ ((li as u64 + 1) << 20);
        if let Some(keys) = &l.keys {
            let last = keys.last().map_or(0., |k| k[0]).max(0.001);
            let mut at = at - l.late;
            if let Some([from, to, round]) = l.seen {
                at = (at - from).rem_euclid(round);
                if at >= to - from {
                    continue;
                }
            }
            let turn = l.turns.iter().find(|t| at >= t.from && at < t.to);
            // (Put away between its turns.)
            if turn.is_none() && !l.turns.is_empty() {
                continue;
            }
            let alpha = turn.map_or(1., |t| t.shows(at)) * l.opacity * if l.fade && !l.key_loop { (at / 0.25).min((last - at + 0.25) / 0.25).clamp(0., 1.) } else { 1. };
            let drawn = (at + l.ahead) * sp.fps;
            let frame = drawn as usize % sp.frames.len();
            let (x, y, dh) = turns::place(l, keys, sp, e.scene, turn.map_or(at, |t| at.min(t.still)), w, h);
            let mid = (ox + x, oy + y + turn.map_or(0., |t| t.down(at)) * dh);
            if let Some((turn, next)) = turn.and_then(|t| Some((t, t.next.as_ref()?))).filter(|(t, n)| t.to - at < n.before) {
                let to = &set[next.layer];
                if let (Some(sq), Some(keys)) = (e.sprites.get(&to.sprite), &to.keys) {
                    let (x, y, to_h) = turns::place(to, keys, sq, e.scene, next.at, w, h);
                    let way = 1. - (turn.to - at) / next.before;
                    let (a, b) = ((sp, turn.last, l.flip), (sq, next.frame, to.flip));
                    hand_on(window, a, (mid, dh), b, ((ox + x, oy + y), to_h), &next.how, way, alpha, clip);
                    continue;
                }
            }
            // (A walker's planted foot would slide between two frames. The last frame of a turn is not on its way back to
            // the first of its strip.)
            let along = if l.pace.is_some() || turn.is_some_and(|t| t.to - at < 1. / sp.fps && frame == t.last) { None } else { Some(drawn.max(0.).fract()) };
            put(window, sp, frame, along, l.flip, mid, dh, alpha, clip);
            continue;
        }
        for i in 0..l.count {
            let id = seed ^ (i as u64 * 0x1_0001);
            let life = between(rnd(id, 0, 1), l.life).max(0.2);
            let delay = between(rnd(id, 0, 2), l.delay);
            if at < delay {
                continue;
            }
            let (cycle, age) = if set.as_ptr() == e.intro.as_ptr() { (0, at - delay) } else { (((at - delay) / life) as u64, (at - delay) % life) };
            if age > life {
                continue;
            }
            let c = id ^ (cycle << 40);
            let u = age / life;
            let share = l.size.map_or(sp.nat_h, |s| between(rnd(c, 1, 3), s));
            let (r1, r2) = (rnd(c, 1, 4), rnd(c, 1, 5));
            let speed = between(rnd(c, 1, 6), l.speed);
            let aspect = h / w;
            let (mut x, mut y) = match l.from {
                From::Top => (r1, -share),
                From::Bottom => (r1, 1. + share),
                From::Left => (-share * aspect, r2),
                From::Right => (1. + share * aspect, r2),
                From::Edges => match (rnd(c, 1, 7) * 4.) as u32 {
                    0 => (r1, -share),
                    1 => (r1, 1. + share),
                    2 => (-share * aspect, r2),
                    _ => (1. + share * aspect, r2),
                },
                From::Area => (r1, r2),
                From::Corner(right, bottom) => (if right { 1. } else { 0. } + (r1 - 0.5) * 0.1, if bottom { 1. } else { 0. } + (r2 - 0.5) * 0.1),
                From::Center => (0.5 + (r1 - 0.5) * 0.1, 0.5 + (r2 - 0.5) * 0.1),
                From::Ground => (r1, 1. - share * 0.5),
            };
            let phase = rnd(c, 1, 8) * std::f32::consts::TAU;
            let flip = l.flip && rnd(c, 1, 9) < 0.5;
            let mut scale = 1.;
            match l.mv {
                Move::Fall => y += speed * age,
                Move::Rise => y -= speed * age,
                Move::DriftLeft => x -= speed * age * aspect,
                Move::DriftRight => x += speed * age * aspect,
                Move::Float => {
                    x += (age * 0.9 + phase).sin() * 0.04 * aspect * (speed * 8.).max(0.3);
                    y += (age * 0.7 + phase * 1.3).cos() * 0.04 * (speed * 8.).max(0.3);
                }
                Move::Orbit => {
                    let r = 0.1 + r1 * 0.2;
                    let a = phase + speed / r * age;
                    x += a.cos() * r * aspect;
                    y += a.sin() * r;
                }
                Move::Pop => scale = (u / 0.2).min((1. - u) / 0.2).clamp(0., 1.),
                Move::Walk => x += if flip { -1. } else { 1. } * speed * age * aspect,
                Move::Still => {}
            }
            if l.sway != 0. {
                x += (age * 2.3 + phase).sin() * l.sway * aspect;
            }
            let alpha = l.opacity * if l.fade { (u / 0.15).min((1. - u) / 0.25).clamp(0., 1.) } else { 1. };
            let frame = ((age + phase) * sp.fps) as usize % sp.frames.len();
            put(window, sp, frame, Some(((age + phase) * sp.fps).fract()), flip, (ox + x * w, oy + y * h), share * scale * h, alpha, clip);
        }
    }
}

/// The moment `along` of the way from frame `a` of one strip into `b` of another, each centred at its own place and as
/// tall as it is there.
#[allow(clippy::too_many_arguments)]
fn hand_on(window: &mut Window, a: between::Seen, (ca, ha): ((f32, f32), f32), b: between::Seen, (cb, hb): ((f32, f32), f32), how: &between::Pass, along: f32, alpha: f32, clip: Bounds<Pixels>) {
    #[cfg(all(test, feature = "shot"))]
    if cuts_test::note_both(a, (ca, ha), b, (cb, hb), how, along, alpha) {
        return;
    }
    if ha < 1. || hb < 1. || alpha <= 0. {
        return;
    }
    let placed = |(s, i, flip): between::Seen, c: (f32, f32), dh: f32| {
        let k = dh / s.fh as f32;
        let (x, y) = (c.0 - s.fw as f32 * k / 2., c.1 - dh / 2.);
        let (l, t, w, h) = s.area(i, flip);
        ([x + l as f32 * k, y + t as f32 * k, w as f32 * k, h as f32 * k], [0., 0., w as f32, h as f32], (x, y, k))
    };
    let ((from_at, from_cut, (x, y, k)), (to_at, to_cut, _)) = (placed(a, ca, ha), placed(b, cb, hb));
    let seen = |at: [f32; 4]| Bounds::new(point(px(at[0]), px(at[1])), size(px(at[2]), px(at[3]))).intersects(&clip);
    if !seen(from_at) && !seen(to_at) {
        return;
    }
    let (mixed, longer) = how.at(along);
    let mut net = how.ways.as_ref().map(|(b, flow)| gpui::MixNet { at: [x + b[0] * k, y + b[1] * k, b[2] * k, b[3] * k], unit: [k * longer, k * longer], cols: flow.cols as u32, rows: flow.rows as u32, ways: flow.ways.clone() });
    let mut pieces = vec![MixPiece { from_at, to_at, from_cut, to_cut, ..Default::default() }];
    dancing(&mut pieces, &mut net);
    let own = |(s, i, flip): between::Seen, window: &Window| (s.frames[i].w > 0).then(|| s.picture(i, flip, window)).flatten();
    let (from, to) = (own(a, window), own(b, window));
    window.with_element_opacity(Some(alpha), |win| {
        let _ = win.paint_mixed(clip, from.as_ref(), to.as_ref(), pieces, mixed, net, None);
    });
}

/// One sprite frame, `along` of the way to the next, centred at `c`, `dh` tall, kept inside the box.
#[allow(clippy::too_many_arguments)]
fn put(window: &mut Window, sp: &Sprite, frame: usize, along: Option<f32>, flip: bool, c: (f32, f32), dh: f32, alpha: f32, clip: Bounds<Pixels>) {
    #[cfg(all(test, feature = "shot"))]
    if cuts_test::note(sp, frame, along, flip, c, dh, alpha) {
        return;
    }
    if dh < 1. || alpha <= 0. {
        return;
    }
    if sp.scale == 1 {
        let k = dh / sp.fh as f32;
        let lie = Lie { x: c.0 - sp.fw as f32 * k / 2., y: c.1 - dh / 2., k };
        let along = if sp.frames.len() > 1 { along } else { None };
        sp.show(window, frame, along.unwrap_or(0.), along.is_none(), flip, lie, alpha, clip);
        return;
    }
    // (An empty frame: no picture is made for it.)
    if sp.frames[frame].w == 0 {
        return;
    }
    let k = dh / sp.fh as f32;
    let (l, t, w, h) = sp.area(frame, flip);
    let (y, tall) = stretched(c.1 - dh / 2. + t as f32 * k, h as f32 * k);
    let b = Bounds::new(point(px(c.0 - sp.fw as f32 * k / 2. + l as f32 * k), px(y)), size(px(w as f32 * k), px(tall)));
    let whole = inside(b, k, window);
    // (Out of the box: none either.)
    if !whole.intersects(&clip) {
        return;
    }
    let Some(pic) = sp.picture(frame, flip, window) else { return };
    window.with_element_opacity(Some(alpha), |win| {
        let _ = win.paint_image(clip.intersect(&whole), b, Corners::default(), pic, 0, false);
    });
}

/// Gives the clear pixels next to a drawn one its colour (still clear). Enlarged, a picture's pixels are mixed with
/// their neighbours, colour apart from alpha: against a clear black one the edges of what is drawn come out dark.
fn tint_clear(px: &mut [u8], w: usize) {
    let h = px.len() / 4 / w;
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) * 4;
            if px[o + 3] != 0 {
                continue;
            }
            // (Only drawn pixels are read and only clear ones written, so the order doesn't matter.)
            let mut near: Option<usize> = None;
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    let n = (ny * w + nx) * 4;
                    if px[n + 3] > near.map_or(0, |b| px[b + 3]) {
                        near = Some(n);
                    }
                }
            }
            if let Some(n) = near {
                px.copy_within(n..n + 3, o);
            }
        }
    }
}

/// What to show of a frame's picture painted over `b`, each of its pixels `k` wide: whole screen pixels inside its clear
/// edge. (A frame's box differs from the next one's, and a box off the screen's pixels is moved onto them, which would
/// shake a part that stands still; and the outer half of its outermost pixels, enlarged, mixes with whatever picture
/// lies next to it on the graphics card.)
fn inside(b: Bounds<Pixels>, k: f32, window: &Window) -> Bounds<Pixels> {
    let (sf, half) = (window.scale_factor(), k / 2.);
    let (up, down) = (|v: Pixels| px(((f32::from(v) + half) * sf).ceil() / sf), |v: Pixels| px(((f32::from(v) - half) * sf).floor() / sf));
    Bounds::from_corners(point(up(b.left()), up(b.top())), point(down(b.right()), down(b.bottom())))
}

/// Channel `i` of `keys` at time `t`: a monotone cubic through the keys (Fritsch–Carlson), so a sprite crossing several
/// keys keeps its speed through each of them instead of stopping at every one, never overshoots a key, holds where two
/// keys agree, and eases out of its first key and into its last.
fn along(keys: &[[f32; 5]], t: f32, i: usize) -> f32 {
    let n = keys.len();
    if n == 1 || t <= keys[0][0] {
        return keys[0][i];
    }
    if t >= keys[n - 1][0] {
        return keys[n - 1][i];
    }
    let j = keys.iter().rposition(|k| k[0] <= t).unwrap_or(0).min(n - 2);
    let slope = |a: usize| {
        let dt = keys[a + 1][0] - keys[a][0];
        if dt > 0. { (keys[a + 1][i] - keys[a][i]) / dt } else { 0. }
    };
    let tangent = |a: usize| -> f32 {
        if a == 0 || a == n - 1 {
            return 0.;
        }
        let (l, r) = (slope(a - 1), slope(a));
        if l * r <= 0. {
            return 0.;
        }
        // (The weighted harmonic mean keeps the curve from overshooting either side.)
        let (hl, hr) = (keys[a][0] - keys[a - 1][0], keys[a + 1][0] - keys[a][0]);
        let (w1, w2) = (2. * hr + hl, hr + 2. * hl);
        (w1 + w2) / (w1 / l + w2 / r)
    };
    let h = keys[j + 1][0] - keys[j][0];
    if h <= 0. {
        return keys[j + 1][i];
    }
    let u = (t - keys[j][0]) / h;
    let (u2, u3) = (u * u, u * u * u);
    let (p0, p1) = (keys[j][i], keys[j + 1][i]);
    (2. * u3 - 3. * u2 + 1.) * p0 + (u3 - 2. * u2 + u) * h * tangent(j) + (-2. * u3 + 3. * u2) * p1 + (u3 - u2) * h * tangent(j + 1)
}

/// The box an effect is laid out in for `bounds`: `bounds` itself, or a banner-shaped band across its middle.
fn laid_out(bounds: Bounds<Pixels>, wide: Option<(f32, f32)>) -> Bounds<Pixels> {
    match wide {
        Some((ratio, share)) => {
            let h = bounds.size.height * share.clamp(0.1, 1.);
            let w = (h * ratio).max(bounds.size.width);
            Bounds::new(point(bounds.center().x - w / 2., bounds.center().y - h / 2.), size(w, h))
        }
        None => bounds,
    }
}

/// How many times as wide as high the profile's banner usually is: a box of another shape shows an effect as such a
/// banner would.
pub const BANNER_WIDE: f32 = 4.5;

/// Paints the effect as it is at `t` in `bounds` (`round`: its upper corners), moving with a song when there is one.
#[allow(clippy::too_many_arguments)]
fn paint_at(e: &Effect, t: f32, seed: u64, bounds: Bounds<Pixels>, wide: Option<(f32, f32)>, round: f32, on_room: bool, dance: Option<Dance>, window: &mut Window) {
    let mut place = laid_out(bounds, wide);
    let radii = Corners { top_left: px(round), top_right: px(round), bottom_right: px(0.), bottom_left: px(0.) };
    // (Only the banner-shaped band shows, as the banner would.)
    let shown = place.intersect(&bounds);
    if let Some(d) = dance {
        if on_room {
            place.origin += point(px(d.shift.0), px(d.shift.1.max(0.)));
        }
        STRETCH.with(|s| s.set(Some((f32::from(place.bottom()), 1. + d.up.max(0.)))));
    }
    window.with_rounded_content_mask(Some(ContentMask { bounds: shown }), radii, |win| paint(e, t, seed, on_room, place, shown, win));
    STRETCH.with(|s| s.set(None));
}

/// The effect's still, as the picker shows it: nothing is got or read for it.
pub fn thumb(id: &str) -> Option<AnyElement> {
    let bytes = fx(id)?.still;
    let pic = THUMBS.with(|t| t.borrow_mut().entry(id.to_owned()).or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Webp, bytes.to_vec()))).clone());
    Some(img(pic).absolute().inset_0().size_full().object_fit(ObjectFit::Cover).into_any_element())
}

/// Lets go of the frames that haven't shown for a moment and of the effects that haven't for a while (the window's atlas
/// lets a picture's place go once nothing holds the picture). Asked for a few times a second, whatever is on screen: an
/// effect whose page was left is let go too.
pub fn sweep(cx: &mut App) {
    let now = Instant::now();
    // A file came, or didn't: the pages that show it are drawn with that.
    let changes = packs::changes();
    if SEEN.with(|s| std::mem::replace(&mut *s.borrow_mut(), changes)) != changes {
        cx.refresh_windows();
    }
    // (A worn effect that couldn't be got is asked for again once its wait is over, whether or not a page is drawn.)
    WORN.with(|w| {
        w.borrow_mut().retain(|id| {
            let failed = matches!(stand(id), Stand::Failed(_));
            if failed {
                fx(id).inspect(|e| packs::fetch(&e.pack, false));
            }
            failed || matches!(stand(id), Stand::Coming(_))
        })
    });
    PICS.with(|p| p.borrow_mut().retain(|_, (_, at)| now.duration_since(*at) < LINGER));
    crate::pet::let_go(now);
    DRAWN.with(|d| {
        d.borrow_mut().retain(|id, at| {
            let kept = now.duration_since(*at) < KEPT;
            if !kept {
                cx.default_global::<Loaded>().0.remove(id);
            }
            kept
        })
    });
}

/// Pictures the window's atlas no longer has (the graphics device was made again): made anew when next drawn.
pub fn lost(lost: &[ImageId], cx: &mut App) {
    PICS.with(|p| p.borrow_mut().retain(|_, (pic, _)| !lost.contains(&pic.id)));
    // (A room's still picture is kept on the graphics card alone: the room is read again.)
    cx.default_global::<Loaded>().0.retain(|_, got| !matches!(got, Got::Read { effect: Some(d), .. } if matches!(&**d, Drawn::Room(r) if r.holds(lost))));
}

/// The effect `id` drawn over the box it is given (the whole of it, from its top left). `moving`: it plays; else it
/// stands still part-way through its intro. Nothing is drawn until it is read.
pub fn view(key: &str, id: &'static str, moving: bool) -> AnyElement {
    view_in(key, id, moving, 0., None, false, None)
}

/// As `view`, its top corners rounded `round`. `wide`: (how many times as wide as high, how much of the box's height)
/// the effect is laid out as a banner of that shape and that height, across the middle of the box, the middle of it
/// showing: a box of another shape shows the effect as the banner would. `on_room`: a room lies under it. `dance`: how it
/// moves with a song now.
pub fn view_in(key: &str, id: &'static str, moving: bool, round: f32, wide: Option<(f32, f32)>, on_room: bool, dance: Option<Dance>) -> AnyElement {
    if !moving {
        if let Some(still) = thumb(id) {
            return still;
        }
    }
    let key = key.to_owned();
    let seed = key.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3));
    {
        crate::motion::here(move |bounds, _, window, cx| {
            let Some(shown) = loaded(id, cx) else { return false };
            let Drawn::Effect(e) = &*shown else { return false };
            DRAWN.with(|d| d.borrow_mut().insert(id, Instant::now()));
            let clock = if moving { crate::motion::clock(cx) } else { None };
            // (A shot stands an effect at a set moment: the middle of its intro, or of a play of its loop.)
            #[cfg(feature = "shot")]
            let clock = match std::env::var("BLOXKEEP_SHOT_FX").as_deref() {
                Ok("intro") => return { paint_at(e, e.intro_end * 0.6, seed, bounds, wide, round, on_room, dance, window); false },
                Ok("loop") => return { paint_at(e, e.intro_end + e.rest + e.play * 0.5, seed, bounds, wide, round, on_room, dance, window); false },
                _ => clock,
            };
            let t = match clock {
                Some(now) => {
                    let began = BEGAN.with(|b| *b.borrow_mut().entry(key.clone()).or_insert(now));
                    now - began
                }
                None => {
                    BEGAN.with(|b| b.borrow_mut().remove(&key));
                    STILL_AT.min(e.intro_end.max(0.01))
                }
            };
            paint_at(e, t, seed, bounds, wide, round, on_room, dance, window);
            // (Resting between plays: nothing to draw until the next one, so no frame is asked for until then.)
            if clock.is_some() && t >= e.intro_end {
                if let Err(left) = e.after_intro(t) {
                    crate::motion::ask_after(window, std::time::Duration::from_millis(((left * 20.).ceil() * 50.) as u64), cx);
                    return false;
                }
            }
            clock.is_some()
        })
        .absolute()
        .inset_0()
        .into_any_element()
    }
}
