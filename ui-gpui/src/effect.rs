//! The profile effects (scenes/effects/<id>/): each is a few hand-drawn sprite strips and an effect.json that says how
//! they move, so one effect fits a box of any shape and costs the memory of its sprites, not of a video.
//!
//! An effect has an `intro` (played once when it appears) and a `loop` (after it, for as long as it is shown). A layer
//! is either particles (`count` of them, each with its own start, life, path and frame, all worked out from the time
//! alone: nothing is kept between frames) or a hand-timed sprite (`keys`). Sprites are enlarged at the start (pixel
//! style: nearest, 4×, as the pixel rooms are) so the drawn sizes never blur.
use std::{cell::RefCell, collections::HashMap, sync::Arc};

use gpui_kit::*;
use serde_json::Value;

include!(concat!(env!("OUT_DIR"), "/effects.rs"));

/// Pixel sprites are enlarged this much at the start (the box shows one sprite pixel as 1/180 of its height).
const PIXEL_SCALE: u32 = 4;
/// How many sprite pixels fill a pixel box's height, and how tall a smooth box is drawn for (its sprites are 2× that).
const PIXEL_ROWS: f32 = 180.;
const SMOOTH_ROWS: f32 = 360.;
/// Seconds into its intro that a still effect (not picked, not under the mouse) stands at: the intro mostly played.
const STILL_AT: f32 = 0.7;

/// The ids of the effects built in, in order.
pub fn ids() -> impl Iterator<Item = &'static str> {
    EFFECTS.iter().map(|e| e.0)
}

pub fn is_effect(id: &str) -> bool {
    EFFECTS.iter().any(|e| e.0 == id)
}

/// The effect's name in `lang` ("vi" for Vietnamese, else English), from its own file.
pub fn name(id: &str, vi: bool) -> Option<String> {
    let file = EFFECTS.iter().find(|e| e.0 == id)?.1.iter().find(|f| f.0 == "effect.json")?.1;
    let v: Value = serde_json::from_slice(file).ok()?;
    let names = v.get("name")?;
    names.get(if vi { "vi" } else { "en" }).or_else(|| names.get("en")).and_then(|s| s.as_str()).map(str::to_owned)
}

struct Sprite {
    frames: Vec<Arc<RenderImage>>,
    flipped: Vec<Arc<RenderImage>>,
    /// One frame's size as drawn at the start (after the pixel enlarging), and its height as a share of the box height.
    fw: u32,
    fh: u32,
    nat_h: f32,
    fps: f32,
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

#[derive(Default)]
struct Loaded(HashMap<&'static str, Option<Arc<Effect>>>);
impl Global for Loaded {}

thread_local! {
    /// When (on the shared clock) each shown effect began, by its key.
    static BEGAN: RefCell<HashMap<String, f32>> = RefCell::new(HashMap::new());
    /// When each read effect was last drawn.
    static DRAWN: RefCell<HashMap<&'static str, std::time::Instant>> = RefCell::new(HashMap::new());
    /// Each effect's still, read once.
    static THUMBS: RefCell<HashMap<String, Arc<Image>>> = RefCell::new(HashMap::new());
}

fn effect(id: &str, cx: &mut App) -> Option<Arc<Effect>> {
    let (id, files) = EFFECTS.iter().find(|e| e.0 == id).copied()?;
    if let Some(kept) = cx.default_global::<Loaded>().0.get(id) {
        return kept.clone();
    }
    cx.default_global::<Loaded>().0.insert(id, None);
    let task = cx.background_executor().spawn(async move { read(files) });
    cx.spawn(async move |cx| {
        let Some(read) = task.await else { return };
        let _ = cx.update(|cx| {
            cx.default_global::<Loaded>().0.insert(id, Some(Arc::new(read)));
            cx.refresh_windows();
        });
    })
    .detach();
    None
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
        fade: v.get("fade").and_then(|s| s.as_bool()).unwrap_or(true),
        flip: v.get("flip").and_then(|s| s.as_bool()).unwrap_or(false),
        z: v.get("z").and_then(|s| s.as_i64()).unwrap_or(0) as i32,
        key_loop: v.get("loop").and_then(|s| s.as_bool()).unwrap_or(false),
        fill: v.get("fill").and_then(|s| s.as_bool()).unwrap_or(false),
        opacity: v.get("opacity").and_then(|s| s.as_f64()).unwrap_or(1.).clamp(0., 1.) as f32,
        pace: v.get("pace").and_then(|s| s.as_f64()).map(|x| x as f32),
        // (A fill with no keys stands centred, whole.)
        keys: keys.filter(|k| !k.is_empty()).or_else(|| (v.get("fill").and_then(|s| s.as_bool()) == Some(true)).then(|| vec![[0., 0.5, 0.5, 1., 0.]])),
    })
}

fn bgra(img: &image::RgbaImage) -> Arc<RenderImage> {
    let mut out = img.clone();
    for p in out.pixels_mut() {
        p.0.swap(0, 2);
    }
    let pic = Arc::new(RenderImage::new(vec![image::Frame::new(out)]));
    gpui_kit::label_picture(pic.id, "effect");
    pic
}

/// The effect read from its files: sprites cut into frames (and mirrored ones for layers that flip), layers parsed.
fn read(files: &'static [(&'static str, &'static [u8])]) -> Option<Effect> {
    let json: Value = serde_json::from_slice(files.iter().find(|f| f.0 == "effect.json")?.1).ok()?;
    let pixel = json.get("style").and_then(|s| s.as_str()) == Some("pixel");
    let layers = |k: &str| -> Vec<Layer> { json.get(k).and_then(|l| l.as_array()).map(|l| l.iter().filter_map(layer).collect()).unwrap_or_default() };
    let (intro, looped) = (layers("intro"), layers("loop"));
    let flipped_names: Vec<&str> = intro.iter().chain(&looped).filter(|l| l.flip).map(|l| l.sprite.as_str()).collect();
    let mut sprites = HashMap::new();
    for (name, def) in json.get("sprites")?.as_object()? {
        let file = def.get("file")?.as_str()?;
        let frames = def.get("frames").and_then(|f| f.as_u64()).unwrap_or(1).max(1) as u32;
        let png = image::load_from_memory(files.iter().find(|f| f.0 == file)?.1).ok()?.to_rgba8();
        let (sw, sh) = png.dimensions();
        let fw0 = sw / frames;
        let scale = if pixel { PIXEL_SCALE } else { 1 };
        let (mut list, mut mirrored) = (Vec::new(), Vec::new());
        for i in 0..frames {
            let cut = image::imageops::crop_imm(&png, i * fw0, 0, fw0, sh).to_image();
            let big = if scale > 1 { image::imageops::resize(&cut, fw0 * scale, sh * scale, image::imageops::FilterType::Nearest) } else { cut };
            if flipped_names.contains(&name.as_str()) {
                mirrored.push(bgra(&image::imageops::flip_horizontal(&big)));
            }
            list.push(bgra(&big));
        }
        let nat_h = if pixel { sh as f32 / PIXEL_ROWS } else { sh as f32 / 2. / SMOOTH_ROWS };
        sprites.insert(
            name.clone(),
            Sprite { frames: list, flipped: mirrored, fw: fw0 * scale, fh: sh * scale, nat_h, fps: def.get("fps").and_then(|f| f.as_f64()).unwrap_or(8.) as f32 },
        );
    }
    let end = |ls: &[Layer]| ls.iter().map(|l| l.keys.as_ref().map_or(l.delay[1] + l.life[1], |k| k.last().map_or(0., |k| k[0]))).fold(0., f32::max);
    let intro_end = end(&intro);
    let (mut intro, mut looped) = (intro, looped);
    intro.sort_by_key(|l| l.z);
    looped.sort_by_key(|l| l.z);
    let num = |k: &str| json.get(k).and_then(|x| x.as_f64()).map(|x| x as f32);
    let rest = num("rest").unwrap_or(0.).clamp(0., 60.);
    let play = num("play").unwrap_or_else(|| end(&looped)).max(0.2);
    Some(Effect { sprites, intro, looped, intro_end, play, rest })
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
/// `bounds`: the box the effect is laid out in; `clip`: the part of it that shows.
fn paint(e: &Effect, t: f32, layer_seed: u64, bounds: Bounds<Pixels>, clip: Bounds<Pixels>, window: &mut Window) {
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let (set, at) = if t < e.intro_end { (&e.intro, t) } else {
        match e.after_intro(t) {
            Ok(at) => (&e.looped, at),
            Err(_) => return,
        }
    };
    for (li, l) in set.iter().enumerate() {
        let Some(sp) = e.sprites.get(&l.sprite) else { continue };
        let seed = layer_seed ^ ((li as u64 + 1) << 20);
        if let Some(keys) = &l.keys {
            let last = keys.last().map_or(0., |k| k[0]).max(0.001);
            // (A walker moves on its drawn frames: between two of them its planted foot would slide.)
            let at_key = if l.pace.is_some() { (at * sp.fps).floor() / sp.fps } else { at };
            let k = if l.key_loop { at_key % last } else { at_key.min(last) };
            let lerp = |i: usize| along(keys, k, i);
            let alpha = l.opacity * if l.fade && !l.key_loop { (at / 0.25).min((last - at + 0.25) / 0.25).clamp(0., 1.) } else { 1. };
            // (A fill covers the box: its height is the box's, or more when the box is wider than the sprite.)
            let cover = (1f32).max(w / h * sp.fh as f32 / sp.fw as f32);
            let share = if l.fill { cover } else { l.size.map_or(sp.nat_h, |s| s[0]) } * lerp(3);
            let frame = (at * sp.fps) as usize % sp.frames.len();
            let x = match l.pace {
                Some(from) => from * w + (lerp(1) - from) * BANNER_WIDE * h,
                None => lerp(1) * w,
            };
            put(window, sp, frame, l.flip, (ox + x, oy + lerp(2) * h), share * h, alpha, clip);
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
            put(window, sp, frame, flip, (ox + x * w, oy + y * h), share * scale * h, alpha, clip);
        }
    }
}

/// One sprite frame, centred at `c`, `dh` tall, kept inside the box.
fn put(window: &mut Window, sp: &Sprite, frame: usize, flip: bool, c: (f32, f32), dh: f32, alpha: f32, clip: Bounds<Pixels>) {
    if dh < 1. || alpha <= 0. {
        return;
    }
    let dw = dh * sp.fw as f32 / sp.fh as f32;
    let pic = if flip && !sp.flipped.is_empty() { &sp.flipped[frame] } else { &sp.frames[frame] };
    let b = Bounds::new(point(px(c.0 - dw / 2.), px(c.1 - dh / 2.)), size(px(dw), px(dh)));
    window.with_element_opacity(Some(alpha), |win| {
        let _ = win.paint_image(clip, b, Corners::default(), pic.clone(), 0, false);
    });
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

#[cfg(feature = "shot")]
fn paint_at(e: &Effect, t: f32, seed: u64, bounds: Bounds<Pixels>, wide: Option<(f32, f32)>, round: f32, window: &mut Window) {
    let place = laid_out(bounds, wide);
    let radii = Corners { top_left: px(round), top_right: px(round), bottom_right: px(0.), bottom_left: px(0.) };
    let shown = place.intersect(&bounds);
    window.with_rounded_content_mask(Some(ContentMask { bounds: shown }), radii, |win| paint(e, t, seed, place, shown, win));
}

/// The effect's still (thumb.png), as the picker shows it: no sprites are read for it.
pub fn thumb(id: &str) -> Option<AnyElement> {
    let bytes = EFFECTS.iter().find(|e| e.0 == id)?.1.iter().find(|f| f.0 == "thumb.png")?.1;
    let pic = THUMBS.with(|t| t.borrow_mut().entry(id.to_owned()).or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))).clone());
    Some(img(pic).absolute().inset_0().size_full().object_fit(ObjectFit::Cover).into_any_element())
}

/// Lets go of the sprites of effects not drawn for a while (one picked stays: it is drawn), so looking through the
/// picker doesn't keep every effect's pictures.
fn sweep(window: &mut Window, cx: &mut App) {
    let now = std::time::Instant::now();
    let old: Vec<&'static str> = DRAWN.with(|d| d.borrow().iter().filter(|(_, at)| now.duration_since(**at).as_secs() >= 8).map(|(id, _)| *id).collect());
    for id in old {
        DRAWN.with(|d| d.borrow_mut().remove(id));
        if let Some(Some(e)) = cx.default_global::<Loaded>().0.remove(id) {
            for sp in e.sprites.values() {
                for pic in sp.frames.iter().chain(&sp.flipped) {
                    let _ = window.drop_image(pic.clone());
                }
            }
        }
    }
}

/// The effect `id` drawn over the box it is given (the whole of it, from its top left). `moving`: it plays; else it
/// stands still part-way through its intro. Nothing is drawn until it is read.
pub fn view(key: &str, id: &'static str, moving: bool) -> AnyElement {
    view_in(key, id, moving, 0., None)
}

/// As `view`, its top corners rounded `round`. `wide`: (how many times as wide as high, how much of the box's height)
/// the effect is laid out as a banner of that shape and that height, across the middle of the box, the middle of it
/// showing: a box of another shape shows the effect as the banner would.
pub fn view_in(key: &str, id: &'static str, moving: bool, round: f32, wide: Option<(f32, f32)>) -> AnyElement {
    if !moving {
        if let Some(still) = thumb(id) {
            return still;
        }
    }
    let key = key.to_owned();
    let seed = key.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3));
    {
        crate::motion::here(move |bounds, _, window, cx| {
            let Some(e) = effect(id, cx) else { return false };
            DRAWN.with(|d| d.borrow_mut().insert(id, std::time::Instant::now()));
            sweep(window, cx);
            let clock = if moving { crate::motion::clock(cx) } else { None };
            // (A shot stands an effect at a set moment: the middle of its intro, or of a play of its loop.)
            #[cfg(feature = "shot")]
            let clock = match std::env::var("BLOXKEEP_SHOT_FX").as_deref() {
                Ok("intro") => return { paint_at(&e, e.intro_end * 0.6, seed, bounds, wide, round, window); false },
                Ok("loop") => return { paint_at(&e, e.intro_end + e.rest + e.play * 0.5, seed, bounds, wide, round, window); false },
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
            let place = laid_out(bounds, wide);
            let radii = Corners { top_left: px(round), top_right: px(round), bottom_right: px(0.), bottom_left: px(0.) };
            // (Only the banner-shaped band shows, as the banner would.)
            let shown = place.intersect(&bounds);
            window.with_rounded_content_mask(Some(ContentMask { bounds: shown }), radii, |win| paint(&e, t, seed, place, shown, win));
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
