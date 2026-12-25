//! Scenes the graphics card works out anew at every frame instead of playing drawn ones: the water of the painted themes
//! (waves with their own perspective, mirroring the picture above the shore), the northern lights' curtain, and the
//! galaxy (shaders.hlsl › Living). Each is made from one picture: for water, the theme's painting at half size with the
//! water filled in under what stands in it, and where the water is in its alpha (scenes/water/<id>.webp); for the
//! galaxy, its disc as drawn face on.
//!
//! They lie over the theme's still picture, under its living parts, its veil and the page.
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::*;

/// A theme's living scene.
struct Scene {
    /// The theme, as in its picture's name (scene-<id>).
    id: &'static str,
    picture: &'static [u8],
    look: LivingLook,
    /// Parts of its painting it stands in for (their files): not played.
    instead: &'static [&'static str],
}

/// Nothing alive in it yet: what every scene starts from.
const STILL: LivingLook = LivingLook {
    origin: [0., 0.],
    unit: 0.,
    opacity: 1.,
    kind: 0.,
    soft: 0.,
    time: 0.,
    wide: 1.6,
    shore: 0.,
    level: 0.,
    scale: 6.,
    drift: 0.05,
    height: 1.,
    mirror: 1.,
    painted: 0.45,
    blur: 4.5,
    curtain: 0.,
    bright: 1.,
    reach: 1.,
    above: 0.,
    deep: [0.02, 0.07, 0.09],
    flow: 0.,
    glow: [1., 1., 1.],
    pad: 0.,
    light: [0.5, 0.1, 0.06, 0.],
    wind: WindAt { at: [0.; 4], map: [0.; 4], size: [0.; 2], time: 0., strength: 0. },
};

/// The galaxy: seen from space, the whole window its own.
const GALAXY: &str = "galaxy";

static SCENES: &[Scene] = &[
    Scene { id: GALAXY, picture: include_bytes!("../scenes/water/galaxy-disc.webp"), look: LivingLook { kind: 1., ..STILL }, instead: &[] },
    Scene {
        id: "aurora",
        picture: include_bytes!("../scenes/water/aurora.webp"),
        look: LivingLook { shore: 0.544, level: 0.5315, curtain: 1., bright: 1.4, reach: 1.5, glow: [0.35, 0.9, 0.62], light: [0.8, 0.1, 0.06, 0.], ..STILL },
        instead: &["pulse.png", "pulse-water.png", "glint.png"],
    },
    Scene {
        id: "autumn",
        picture: include_bytes!("../scenes/water/autumn.webp"),
        look: LivingLook { shore: 0.544, level: 0.49, scale: 5., drift: 0., flow: -0.35, height: 0.4, mirror: 0.35, painted: 0.95, blur: 1.6, deep: [0.25, 0.17, 0.25], glow: [1., 0.85, 0.6], light: [0.296, 0.347, 0.07, 0.5], ..STILL },
        instead: &["glit.png"],
    },
    Scene {
        id: "campfire",
        picture: include_bytes!("../scenes/water/campfire.webp"),
        look: LivingLook { shore: 0.566, level: 0.553, mirror: 0.95, painted: 0.5, bright: 1.3, deep: [0.01, 0.05, 0.1], glow: [0.55, 0.75, 1.], ..STILL },
        instead: &["glit.png"],
    },
    Scene {
        id: "castle",
        picture: include_bytes!("../scenes/water/castle.webp"),
        look: LivingLook { shore: 0.585, level: 0.572, painted: 0.55, reach: 2., deep: [0.02, 0.12, 0.2], glow: [0.75, 0.9, 1.], light: [0.464, 0.22, 0.08, 0.9], ..STILL },
        instead: &["swell.png", "glit.png"],
    },
    Scene {
        id: "city",
        picture: include_bytes!("../scenes/water/city.webp"),
        look: LivingLook { shore: 0.6365, level: 0.622, mirror: 0.55, painted: 0.92, blur: 2.6, bright: 1., reach: 1., scale: 9., height: 0.6, deep: [0.05, 0.05, 0.14], glow: [0.9, 0.55, 0.3], light: [0.13, 0.58, 0.05, 0.4], ..STILL },
        instead: &[],
    },
    Scene {
        id: "dalat",
        picture: include_bytes!("../scenes/water/dalat.webp"),
        look: LivingLook { shore: 0.595, level: 0.58, height: 0.4, mirror: 0.68, painted: 0.8, reach: 1.2, deep: [0.25, 0.48, 0.48], glow: [1., 0.98, 0.85], light: [0.27, 0.22, 0.09, 0.05], ..STILL },
        instead: &["glitter.png"],
    },
    Scene {
        id: "fireflies",
        picture: include_bytes!("../scenes/water/fireflies.webp"),
        look: LivingLook { shore: 0.644, level: 0.55, scale: 5., drift: 0., flow: -0.35, height: 0.6, mirror: 0.4, painted: 0.88, blur: 1.6, deep: [0.02, 0.12, 0.11], glow: [0.5, 0.95, 0.8], ..STILL },
        instead: &["glint.png"],
    },
    Scene {
        id: "fuji",
        picture: include_bytes!("../scenes/water/fuji.webp"),
        look: LivingLook { shore: 0.535, level: 0.52, height: 0.5, mirror: 0.9, painted: 0.6, reach: 1.1, deep: [0.36, 0.28, 0.5], ..STILL },
        instead: &["glitter.png"],
    },
    Scene {
        id: "halong",
        picture: include_bytes!("../scenes/water/halong.webp"),
        look: LivingLook { shore: 0.6785, level: 0.6765, mirror: 0.35, painted: 0.88, deep: [0.05, 0.25, 0.25], glow: [1., 0.9, 0.65], light: [0.184, 0.59, 0.05, 0.6], ..STILL },
        instead: &["sunpath.png"],
    },
    Scene {
        id: "hoian",
        picture: include_bytes!("../scenes/water/hoian.webp"),
        look: LivingLook { shore: 0.568, level: 0.55, height: 0.8, mirror: 0.45, painted: 1., blur: 2.5, bright: 1.2, deep: [0.04, 0.03, 0.1], glow: [1., 0.92, 0.8], light: [0.785, 0.187, 0.05, 0.6], ..STILL },
        instead: &["warmglit.png", "moonglit.png"],
    },
    Scene {
        id: "jungle",
        picture: include_bytes!("../scenes/water/jungle.webp"),
        look: LivingLook { shore: 0.653, level: 0.61, height: 0.6, mirror: 0.45, painted: 0.88, blur: 2.5, deep: [0.04, 0.16, 0.13], glow: [1., 1., 0.85], light: [0.26, 0.42, 0.07, 0.12], ..STILL },
        instead: &[],
    },
    Scene {
        id: "koipond",
        picture: include_bytes!("../scenes/water/koipond.webp"),
        look: LivingLook { flow: 0.03, blur: 1., above: 1., glow: [0.55, 0.95, 0.95], ..STILL },
        instead: &[],
    },
    Scene {
        id: "meadow",
        picture: include_bytes!("../scenes/water/meadow.webp"),
        look: LivingLook { shore: 0.545, level: 0.49, scale: 5., drift: 0., flow: -0.35, height: 0.6, mirror: 0.5, painted: 0.8, blur: 1.6, deep: [0.08, 0.25, 0.45], ..STILL },
        instead: &["glit.png"],
    },
    Scene {
        id: "midautumn",
        picture: include_bytes!("../scenes/water/midautumn.webp"),
        look: LivingLook { shore: 0.5675, level: 0.5625, height: 0.55, mirror: 0.4, painted: 0.9, blur: 3.5, scale: 14., reach: 1., deep: [0.05, 0.05, 0.16], glow: [0.88, 0.9, 1.], light: [0.609, 0.206, 0.05, 0.6], ..STILL },
        instead: &["moonglit.png"],
    },
    Scene {
        id: "mist",
        picture: include_bytes!("../scenes/water/mist.webp"),
        look: LivingLook { shore: 0.69, level: 0.59, scale: 5., drift: 0., flow: -0.35, height: 0.5, mirror: 0.4, painted: 0.88, blur: 1.6, deep: [0.46, 0.6, 0.55], ..STILL },
        instead: &["stream.png"],
    },
    Scene {
        id: "newyear",
        picture: include_bytes!("../scenes/water/newyear.webp"),
        look: LivingLook { shore: 0.645, level: 0.63, mirror: 0.55, painted: 1., blur: 2.5, bright: 1.5, reach: 2.6, deep: [0.05, 0.03, 0.12], ..STILL },
        instead: &["road.png", "boatlight.png"],
    },
    Scene {
        id: "nightbeach",
        picture: include_bytes!("../scenes/water/nightbeach.webp"),
        look: LivingLook { shore: 0.552, level: 0.538, painted: 0.5, reach: 1.6, deep: [0.05, 0.05, 0.16], glow: [0.8, 0.8, 1.], light: [0.641, 0.2325, 0.07, 0.9], ..STILL },
        instead: &["moonpath.png"],
    },
    Scene {
        id: "peachfall",
        picture: include_bytes!("../scenes/water/peachfall.webp"),
        look: LivingLook { shore: 0.6, level: 0.585, height: 0.35, mirror: 0.5, painted: 0.85, blur: 2.5, reach: 0.8, deep: [0.55, 0.42, 0.6], glow: [1., 0.95, 0.8], light: [0.287, 0.432, 0.05, 0.4], ..STILL },
        instead: &["path.png"],
    },
    Scene {
        id: "phongnha",
        picture: include_bytes!("../scenes/water/phongnha.webp"),
        look: LivingLook { shore: 0.636, level: 0.618, height: 0.45, mirror: 0.75, painted: 0.85, blur: 3.2, deep: [0.05, 0.2, 0.2], glow: [1., 0.98, 0.85], light: [0.34, 0.4, 0.12, 0.12], ..STILL },
        instead: &[],
    },
    Scene {
        id: "savanna",
        picture: include_bytes!("../scenes/water/savanna.webp"),
        look: LivingLook { shore: 0.8035, level: 0.66, height: 0.35, mirror: 0.35, painted: 0.88, blur: 1.5, deep: [0.5, 0.3, 0.15], glow: [1., 0.9, 0.55], light: [0.89, 0.72, 0.07, 0.3], ..STILL },
        instead: &["glint.png"],
    },
    Scene {
        id: "seastorm",
        picture: include_bytes!("../scenes/water/seastorm.webp"),
        look: LivingLook { shore: 0.56, level: 0.545, scale: 3.4, drift: 0.12, flow: 0.12, height: 2., painted: 0.6, deep: [0.01, 0.12, 0.16], glow: [1., 0.8, 0.5], ..STILL },
        instead: &["shine.png"],
    },
    Scene {
        id: "skylanterns",
        picture: include_bytes!("../scenes/water/skylanterns.webp"),
        look: LivingLook { shore: 0.6295, level: 0.6155, scale: 6., drift: 0.05, height: 0.5, mirror: 0.85, painted: 0.8, blur: 2., reach: 1.33, deep: [0.05, 0.05, 0.16], glow: [1., 0.7, 0.45], light: [0.432, 0.53, 0.06, 0.5], ..STILL },
        instead: &[],
    },
    Scene {
        id: "snow",
        picture: include_bytes!("../scenes/water/snow.webp"),
        look: LivingLook { shore: 0.59, level: 0.5875, scale: 5., drift: 0., flow: -0.35, height: 0.6, mirror: 0.4, painted: 0.88, blur: 1.6, deep: [0.05, 0.15, 0.28], ..STILL },
        instead: &["glint.png"],
    },
    Scene {
        id: "summer",
        picture: include_bytes!("../scenes/water/summer.webp"),
        look: LivingLook { shore: 0.503, level: 0.488, height: 0.4, mirror: 0.35, painted: 0.95, deep: [0.03, 0.35, 0.45], glow: [1., 1., 0.92], light: [0.735, 0.155, 0.05, 0.7], ..STILL },
        instead: &["sunpath.png", "shallows.png"],
    },
    Scene {
        id: "sunset",
        picture: include_bytes!("../scenes/water/sunset.webp"),
        look: LivingLook { shore: 0.73, level: 0.714, height: 0.5, deep: [0.12, 0.05, 0.16], glow: [1., 0.72, 0.45], light: [0.573, 0.59, 0.06, 0.8], ..STILL },
        instead: &["glint.png"],
    },
    Scene {
        id: "valentine",
        picture: include_bytes!("../scenes/water/valentine.webp"),
        look: LivingLook { shore: 0.51, level: 0.497, height: 0.4, mirror: 0.8, painted: 0.7, blur: 3., deep: [0.2, 0.06, 0.2], glow: [1., 0.8, 0.55], light: [0.8516, 0.4975, 0.05, 0.5], ..STILL },
        instead: &["glint.png"],
    },
    Scene {
        id: "volcano",
        picture: include_bytes!("../scenes/water/volcano.webp"),
        look: LivingLook { shore: 0.565, level: 0.55, height: 1.1, painted: 0.7, deep: [0.01, 0.08, 0.11], glow: [1., 0.5, 0.15], light: [0.79, 0.55, 0.1, 0.3], ..STILL },
        instead: &["glint.png", "crest.png"],
    },
];

fn scene(id: &str) -> Option<&'static Scene> {
    SCENES.iter().find(|s| s.id == id)
}

/// The living scene that is the whole of the picture `file` (no painting under it): the galaxy.
pub fn whole(file: &str) -> Option<&'static str> {
    (file.strip_prefix("scene-")?.split('.').next()? == GALAXY).then_some(GALAXY)
}

/// Whether part `file` of theme `id`'s painting is drawn by its living scene instead.
pub fn instead(id: &str, file: &str) -> bool {
    scene(id).is_some_and(|s| s.instead.contains(&file))
}

enum Read {
    Coming,
    Here(Arc<LiquidPicture>),
    Failed,
}

thread_local! {
    /// The scenes' pictures, and when each was last painted (`sweep`).
    static PICTURES: RefCell<HashMap<&'static str, (Read, Instant)>> = RefCell::new(HashMap::new());
    /// The themes' own time: it stands while the window rests, and goes on from there.
    static TIME: Cell<(f32, Option<Instant>)> = Cell::new((begins(), None));
}

/// Where the themes' time starts (a shot may start later, to see what comes on once in a while).
fn begins() -> f32 {
    #[cfg(feature = "shot")]
    if let Some(t) = std::env::var("BLOXKEEP_SHOT_TIME").ok().and_then(|t| t.parse().ok()) {
        return t;
    }
    1.
}

/// The themes' time now, in seconds, going on while `moves`. (The shared clock runs on while the window is behind: with
/// it, everything jumped each time the window was left and come back to.)
pub fn time(moves: bool) -> f32 {
    TIME.with(|c| {
        let (t, last) = c.get();
        let now = Instant::now();
        let on = if moves { last.map_or(0., |l| now.duration_since(l).as_secs_f32().min(0.1)) } else { 0. };
        c.set((t + on, moves.then_some(now)));
        t + on
    })
}

/// How long a scene's picture is kept after it was last painted.
const KEPT: Duration = Duration::from_secs(20);

/// Lets go of the pictures not painted for a while (another theme picked, the window hidden).
pub fn sweep() {
    let now = Instant::now();
    PICTURES.with(|p| p.borrow_mut().retain(|_, (read, at)| matches!(read, Read::Coming) || now.duration_since(*at) < KEPT));
}

fn picture(s: &'static Scene, cx: &mut App) -> Option<Arc<LiquidPicture>> {
    let now = Instant::now();
    let asked = PICTURES.with(|p| {
        let mut p = p.borrow_mut();
        match p.get_mut(s.id) {
            Some((read, at)) => {
                *at = now;
                Some(if let Read::Here(pic) = read { Some(pic.clone()) } else { None })
            }
            None => {
                p.insert(s.id, (Read::Coming, now));
                None
            }
        }
    });
    if let Some(pic) = asked {
        return pic;
    }
    let task = cx.background_executor().spawn(async move { decode(s) });
    cx.spawn(async move |cx| {
        let read = task.await.map_or(Read::Failed, |p| Read::Here(Arc::new(p)));
        PICTURES.with(|p| p.borrow_mut().insert(s.id, (read, Instant::now())));
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
    None
}

fn decode(s: &Scene) -> Option<LiquidPicture> {
    let mut pic = image::load_from_memory(s.picture).ok()?.to_rgba8();
    for p in pic.pixels_mut() {
        p.0.swap(0, 2);
    }
    let (w, h) = pic.dimensions();
    if s.look.kind > 0.5 {
        clouds(&mut pic);
    }
    Some(LiquidPicture::new(w, h, pic.into_raw().into_boxed_slice()))
}

/// Cells of the coarsest noise across one tile of `clouds`, and a tile's pixels.
const CELLS: u32 = 32;
const TILE: u32 = 512;

/// Smooth noise in a picture's alpha, for the galaxy's gas: tiles of `TILE` pixels that go on into each other, three
/// sizes of it in one. (Looked up, it costs the card one reading where working it out took a hundred steps.)
fn clouds(pic: &mut image::RgbaImage) {
    let at = |x: u32, y: u32, o: u32| {
        let mut h = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263)).wrapping_add(o.wrapping_mul(974_634_777));
        h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
        ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.
    };
    let noise = |x: u32, y: u32, o: u32| {
        let cells = CELLS << o;
        let side = (TILE / cells) as f32;
        let (fx, fy) = ((x as f32 + 0.5) / side, (y as f32 + 0.5) / side);
        let (ix, iy) = (fx as u32, fy as u32);
        let soft = |v: f32| v * v * (3. - 2. * v);
        let (u, v) = (soft(fx.fract()), soft(fy.fract()));
        let (jx, jy) = ((ix + 1) % cells, (iy + 1) % cells);
        let mix = |a: f32, b: f32, k: f32| a + (b - a) * k;
        mix(mix(at(ix, iy, o), at(jx, iy, o), u), mix(at(ix, jy, o), at(jx, jy, o), u), v)
    };
    let mut tile = vec![0u8; (TILE * TILE) as usize];
    for y in 0..TILE {
        for x in 0..TILE {
            tile[(y * TILE + x) as usize] = ((noise(x, y, 0) * 0.53 + noise(x, y, 1) * 0.29 + noise(x, y, 2) * 0.18) * 255.).round() as u8;
        }
    }
    for (x, y, p) in pic.enumerate_pixels_mut() {
        p.0[3] = tile[(y % TILE * TILE + x % TILE) as usize];
    }
}

/// How much of a living scene this graphics card can do.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Pace {
    /// As often as the person chose (`rate`).
    Full,
    /// 30 a second.
    Half,
    /// Too heavy for it: the theme's still picture shows.
    Still,
}

/// The pace for a card that takes `micros` over one picture of it. (At 60 a second a frame has 16.7 ms, the page's own
/// drawing and any game's included.)
fn pace_for(micros: u64) -> Pace {
    match micros {
        0..=5_000 => Pace::Full,
        5_001..=8_000 => Pace::Half,
        _ => Pace::Still,
    }
}

/// How many times a second a scene is drawn at `pace`, when the person chose `fps` and the card takes `micros` over one
/// picture of it (0: not known yet): above 60 only on a card with as much of each shorter frame to spare.
fn rate(pace: Pace, fps: u32, micros: u64) -> u32 {
    let most = match pace {
        Pace::Half | Pace::Still => 30,
        Pace::Full if (1..=2_500).contains(&micros) => 120,
        Pace::Full => 60,
    };
    fps.min(most)
}

thread_local! {
    static PACE: Cell<Pace> = const { Cell::new(Pace::Full) };
    /// How long the card last took over one picture (µs; 0: not known yet).
    static TOOK: Cell<u64> = const { Cell::new(0) };
    /// Counts in a row that asked for a slower pace, and the least time among them.
    static SLOW: Cell<(u32, u64)> = const { Cell::new((0, u64::MAX)) };
}

/// Counts in a row that must ask for a slower pace. (A card at rest runs at a fraction of its speed for a moment: a
/// third longer in the first second, measured.)
const SURE: u32 = 3;

/// Takes in how long the card has been taking; it only ever goes slower, until the next start.
fn weigh() {
    let Some(took) = gpui_kit::living_took(45) else { return };
    // (BLOXKEEP_SHOT_CARD=<times>: as on a card that many times slower.)
    #[cfg(feature = "shot")]
    let took = {
        let slower = std::env::var("BLOXKEEP_SHOT_CARD").ok().and_then(|v| v.parse::<f32>().ok());
        if slower.is_some() {
            eprintln!("[living] the card took {took} us");
        }
        (took as f32 * slower.unwrap_or(1.)) as u64
    };
    TOOK.set(took);
    let now = PACE.get();
    if pace_for(took) as u8 <= now as u8 {
        SLOW.set((0, u64::MAX));
        return;
    }
    let (n, least) = SLOW.get();
    let (n, took) = (n + 1, least.min(took));
    SLOW.set((n, took));
    if n >= SURE {
        SLOW.set((0, u64::MAX));
        let new = pace_for(took);
        PACE.set(new);
        bk_base::hooks::note_file(&format!("The theme's living scene takes this graphics card {:.1} ms: {}", took as f32 / 1000., if new == Pace::Half { "drawn 30 times a second" } else { "its still picture shows" }));
    }
}

/// How often a living scene is drawn.
pub fn step() -> Duration {
    Duration::from_secs_f32(1. / rate(PACE.get(), crate::motion::fps() as u32, TOOK.get()) as f32)
}

/// Whether the card is quick enough for a painting's plants to move in the wind.
pub fn winds() -> bool {
    weigh();
    PACE.get() != Pace::Still
}

/// Paints theme `id`'s living scene over `whole` (where its picture lies), as it is at `time`; whether there is one.
/// `wind`: what moves what stands in its water.
pub fn paint(id: &str, time: f32, whole: Bounds<Pixels>, clip: Bounds<Pixels>, wind: Option<&Wind>, window: &mut Window, cx: &mut App) -> bool {
    let Some(s) = scene(id) else { return false };
    weigh();
    if PACE.get() == Pace::Still {
        return false;
    }
    let Some(pic) = picture(s, cx) else { return false };
    window.paint_living(clip, whole, Corners::default(), pic, LivingLook { time, ..s.look }, wind);
    true
}

/// Where a scene lies that covers `window` whole: in its picture's shape, centred, as its still is laid.
pub fn cover(window: Bounds<Pixels>) -> Bounds<Pixels> {
    let h = window.size.height.max(window.size.width / STILL.wide);
    let size = size(h * STILL.wide, h);
    Bounds::new(point(window.center().x - size.width / 2., window.center().y - size.height / 2.), size)
}

/// The living scene `id` over its still picture, filling the window: alive while the window is in use.
pub fn behind(id: &'static str) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            window.paint_live(
                std::rc::Rc::new(move |window, cx| {
                    let moves = crate::live::running(window) && crate::motion::clock(cx).is_some();
                    // (Its picture still being read, or the card too slow for it: nothing moves to draw again for.)
                    if paint(id, time(moves), cover(bounds), bounds, None, window, cx) && moves {
                        crate::motion::ask_after(window, step(), cx);
                    }
                }),
                cx,
            );
        },
    )
    .absolute()
    .inset_0()
    .size_full()
    .into_any_element()
}

/// The same scene through a frosted panel over `bounds`, where the window is `whole`; false when its picture isn't read
/// (the still's frosted copy shows).
pub fn frosted(id: &'static str, bounds: Bounds<Pixels>, whole: Bounds<Pixels>, radii: Corners<Pixels>, window: &mut Window, cx: &mut App) -> bool {
    let Some(s) = scene(id).filter(|_| PACE.get() != Pace::Still) else { return false };
    let Some(pic) = picture(s, cx) else { return false };
    let t = TIME.with(|c| c.get().0);
    window.paint_living(bounds, whole, radii, pic, LivingLook { time: t, soft: 1., ..s.look }, None);
    true
}

#[cfg(test)]
mod tests {
    use super::{Pace, SCENES, decode, pace_for, rate};

    #[test]
    fn a_slow_card_draws_them_less_often_or_not_at_all() {
        assert_eq!([800, 5_000, 5_001, 8_000, 8_001].map(pace_for), [Pace::Full, Pace::Full, Pace::Half, Pace::Half, Pace::Still]);
    }

    #[test]
    fn as_often_as_chosen_if_the_card_can() {
        let of = |pace, micros| [30, 60, 120].map(|fps| rate(pace, fps, micros));
        assert_eq!(of(Pace::Full, 0), [30, 60, 60], "not timed yet");
        assert_eq!(of(Pace::Full, 800), [30, 60, 120]);
        assert_eq!(of(Pace::Full, 4_000), [30, 60, 60]);
        assert_eq!(of(Pace::Half, 6_000), [30, 30, 30]);
    }

    #[test]
    fn every_scene_is_read_and_stands_for_a_theme() {
        for s in SCENES {
            let pic = decode(s).unwrap_or_else(|| panic!("{}: its picture", s.id));
            assert!(pic.width >= 512 && pic.height >= 512, "{}: {}x{}", s.id, pic.width, pic.height);
            let of = format!("scene-{}.", s.id);
            assert!(crate::theme_table::LOOKS.iter().any(|l| l.scene.is_some_and(|f| f.starts_with(&of))), "{}: no theme", s.id);
        }
    }
}
