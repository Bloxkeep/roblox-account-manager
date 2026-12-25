//! The painted rooms: a still picture of a room (room.json's `w` × `h`, back.webp) and the small parts of it that live
//! (a fire, rain on a pane, land passing a window), each its own strip of frames with its own pace. They come in packs
//! as the effects do, and share their frames' pictures, their list and their keeping (effect.rs). A theme's painting is
//! made the same way (theme.json); its still is drawn by scene.rs, which the glass over it is made from, and only its
//! parts are played here.
use super::*;

/// The pixels of its other end a sliding picture has past each end.
const JOIN: u32 = 2;

/// A picture that slides end to end, its ends each carrying on into the other: where two meet, the pixels are mixed
/// with those that follow, not with a clear edge.
fn joined(strip: &image::RgbaImage, frames: u32) -> image::RgbaImage {
    let (w, h) = (strip.width() / frames, strip.height());
    let wide = w + 2 * JOIN;
    image::RgbaImage::from_fn(wide * frames, h, |x, y| *strip.get_pixel(x / wide * w + (x % wide + w - JOIN % w) % w, y))
}

pub struct Room {
    w: f32,
    h: f32,
    /// The still picture: none for a theme's painting.
    back: Option<Arc<RenderImage>>,
    sprites: Vec<Sprite>,
    /// In the order they are painted.
    parts: Vec<Part>,
    /// The sprites live.rs moves about itself (the koi), and how much larger than their files they show.
    swimmers: Vec<(usize, f32)>,
    /// How far each bit of the painting gives in the wind (wind.png: red boughs, green leaves, blue what bows from its
    /// root), and how strong the wind is.
    wind: Option<(Arc<RenderImage>, f32)>,
    /// How often it is drawn: sixty times a second while anything in it moves.
    step: Duration,
}

struct Part {
    sprite: usize,
    /// Its own pace: a strip several parts play may go slower in one than in another.
    fps: f32,
    /// Its top left corner in the room's picture, and how much larger than its file it shows.
    x: f32,
    y: f32,
    scale: f32,
    /// It plays without a break from `delay` on, or once every so many seconds (hidden between).
    every: Option<f32>,
    delay: f32,
    opacity: f32,
    /// How far it slides in a second (left below 0), its picture end to end; and the only box it is seen in.
    scroll: f32,
    clip: Option<[f32; 4]>,
    /// It goes slowly from its corner and size to another, and starts over: a sky lantern, up and away.
    climb: Option<Climb>,
    /// The part whose turn is right after this one's, and how far along what they show goes between them: a move drawn in
    /// a file a frame.
    next: Option<(usize, f32)>,
    /// Another play of a strip takes over right where and when this one ends (a walk drawn a step at a time): it goes on
    /// into that one, and does not go out.
    on: Option<On>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum On {
    /// The same strip over again: its last frame goes on into its first.
    Again,
    /// Another strip: the last frame stands until that one is there.
    Another,
}

impl Part {
    /// Its corner and size at `t`.
    fn at(&self, t: f32) -> (f32, f32, f32) {
        self.climb.map_or((self.x, self.y, self.scale), |c| c.at(t, (self.x, self.y, self.scale)))
    }
}

#[derive(Clone, Copy)]
struct Climb {
    /// How long the whole way takes, and the share of it behind it when the clock starts.
    seconds: f32,
    gone: f32,
    /// Its top left corner and its size at the end.
    x: f32,
    y: f32,
    scale: f32,
}

impl Climb {
    /// The corner and size `t` seconds on, gone from `(x, y, scale)`.
    fn at(&self, t: f32, (x, y, scale): (f32, f32, f32)) -> (f32, f32, f32) {
        let u = (t / self.seconds + self.gone).rem_euclid(1.);
        (x + (self.x - x) * u, y + (self.y - y) * u, scale + (self.scale - scale) * u)
    }
}

/// Lets each of the map's three fall away round what gives no steeper than `far` (how far it goes at 255, in the map's
/// pixels) can follow: were it steeper, a blade's edge would be seen where it was and where it is, both.
fn slope(map: &mut image::RgbaImage, far: [f32; 3]) {
    let (w, h) = (map.width() as usize, map.height() as usize);
    for (c, far) in far.into_iter().enumerate() {
        let step = 255. * 0.7 / far.max(0.1);
        if step >= 255. {
            continue;
        }
        let mut v: Vec<f32> = map.pixels().map(|p| p.0[c] as f32).collect();
        // (There and back over the map, each from its neighbours already done.)
        for back in [false, true] {
            for k in 0..w * h {
                let k = if back { w * h - 1 - k } else { k };
                let (x, y) = ((k % w) as i32, (k / w) as i32);
                let s = if back { 1 } else { -1 };
                for (dx, dy, d) in [(s, 0, 1.), (0, s, 1.), (s, s, 1.414), (-s, s, 1.414)] {
                    let (x, y) = (x + dx, y + dy);
                    if x >= 0 && y >= 0 && x < w as i32 && y < h as i32 {
                        v[k] = v[k].max(v[y as usize * w + x as usize] - step * d);
                    }
                }
            }
        }
        for (p, v) in map.pixels_mut().zip(v) {
            p.0[c] = v as u8;
        }
    }
}

/// The most a part is enlarged. Soft light is kept small and shown large (a lighthouse's beam 14 times, a firework's
/// light on the sky 35): held to less, it is short of its place and turns about the wrong spot.
const MOST: f32 = 64.;

impl Room {
    pub(super) fn holds(&self, lost: &[ImageId]) -> bool {
        self.back.as_ref().is_some_and(|b| lost.contains(&b.id))
    }

    /// `theme`: the theme it is the painting of (nothing: a room).
    pub(super) fn read(of: &str, files: &[(String, &[u8])]) -> Option<Room> {
        let file = |name: &str| files.iter().find(|f| f.0 == name).map(|f| f.1);
        let theme = file("theme.json");
        let json: Value = serde_json::from_slice(theme.or_else(|| file("room.json"))?).ok()?;
        let num = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_f64()).map(|x| x as f32);
        let back = match theme {
            Some(_) => None,
            None => {
                let mut back = image::load_from_memory(file("back.webp")?).ok()?.to_rgba8();
                for p in back.pixels_mut() {
                    p.0.swap(0, 2);
                }
                let back = RenderImage::new(vec![image::Frame::new(back)]).discard_after_upload();
                gpui_kit::label_picture(back.id, "painted room");
                Some(Arc::new(back))
            }
        };
        let (mut sprites, mut names) = (Vec::new(), Vec::new());
        let (mut parts, mut swimmers) = (Vec::new(), Vec::new());
        for v in json.get("parts")?.as_array()? {
            let name = v.get("file")?.as_str()?;
            // (Worked out by the graphics card instead: living.rs.)
            if crate::living::instead(of, name) {
                continue;
            }
            let scroll = num(v, "scroll").unwrap_or(0.);
            // (A strip several parts play is kept once.)
            let sprite = match names.iter().position(|n| *n == (name, scroll != 0.)) {
                Some(i) => i,
                None => {
                    let mut png = image::load_from_memory(file(name)?).ok()?.to_rgba8();
                    let frames = v.get("frames").and_then(|f| f.as_u64()).unwrap_or(1).max(1) as u32;
                    if scroll != 0. {
                        png = joined(&png, frames);
                    }
                    sprites.push(Sprite::mixed(&png, frames, 1, 0., num(v, "fps").unwrap_or(10.).clamp(0.5, 30.)));
                    names.push((name, scroll != 0.));
                    names.len() - 1
                }
            };
            if v.get("swim").and_then(|s| s.as_bool()) == Some(true) {
                sprites[sprite].pair_up(crate::live::STROKE);
                swimmers.push((sprite, num(v, "scale").unwrap_or(1.).clamp(0.1, MOST)));
                continue;
            }
            let clip = v.get("clip").and_then(|c| c.as_array()).filter(|c| c.len() == 4).map(|c| [0, 1, 2, 3].map(|i| c[i].as_f64().unwrap_or(0.) as f32));
            parts.push(Part {
                sprite,
                fps: num(v, "fps").unwrap_or(10.).clamp(0.5, 30.),
                x: num(v, "x")?,
                y: num(v, "y")?,
                scale: num(v, "scale").unwrap_or(1.).clamp(0.1, MOST),
                every: num(v, "every").map(|e| e.max(0.1)),
                delay: num(v, "delay").unwrap_or(0.),
                opacity: num(v, "opacity").unwrap_or(1.).clamp(0., 1.),
                scroll,
                clip,
                climb: v.get("climb").and_then(|c| {
                    let [seconds, x, y, scale] = ["seconds", "x", "y", "scale"].map(|k| num(c, k));
                    Some(Climb { seconds: seconds?.max(1.), gone: num(c, "gone").unwrap_or(0.), x: x?, y: y?, scale: scale?.clamp(0.1, MOST) })
                }),
                next: None,
                on: None,
            });
        }
        let links: Vec<_> = (0..parts.len()).map(|i| follows(&parts, &sprites, i)).collect();
        for (i, next) in links.into_iter().enumerate() {
            parts[i].next = next.and_then(|j| {
                let (p, q) = (&parts[i], &parts[j]);
                let way = between::gone(&sprites[p.sprite], &sprites[q.sprite], ((q.x - p.x) / p.scale, (q.y - p.y) / p.scale))?;
                Some((j, way * p.scale))
            });
        }
        let on: Vec<_> = (0..parts.len()).map(|i| goes_on(&parts, &sprites, i)).collect();
        for (p, on) in parts.iter_mut().zip(on) {
            p.on = on;
        }
        let wind = file("wind.png").and_then(|png| {
            let mut map = image::load_from_memory(png).ok()?.to_rgba8();
            let strength = num(&json, "wind").unwrap_or(1.).clamp(0., 3.);
            if strength == 0. {
                return None;
            }
            // (The furthest each goes at its strongest, in the map's pixels: shaders.hlsl, wind_way.)
            let k = strength * map.width() as f32 / num(&json, "w").unwrap_or(2560.).max(1.);
            slope(&mut map, [18. * k, 5. * k, 27. * k]);
            for p in map.pixels_mut() {
                p.0 = [p.0[2], p.0[1], p.0[0], 255];
            }
            let map = RenderImage::new(vec![image::Frame::new(map)]);
            gpui_kit::label_picture(map.id, "painting's wind");
            Some((Arc::new(map), strength))
        });
        let quickest = if parts.iter().any(|p| p.scroll != 0. || p.climb.is_some() || p.next.is_some() || sprites[p.sprite].frames.len() > 1) { 60. } else { 1. };
        Some(Room { w: num(&json, "w")?.max(2.), h: num(&json, "h")?.max(2.), back, sprites, parts, swimmers, wind, step: Duration::from_secs_f32(1. / quickest) })
    }

    /// The room `t` seconds on the shared clock, covering `bounds` (centred, cut where it overflows).
    /// `living`: the theme whose water and light go under its parts.
    fn paint(&self, t: f32, living: Option<&str>, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) -> bool {
        let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        // (A pixel over: the picture's outer half pixel, enlarged, mixes with the one next to it on the graphics card.)
        // A theme's parts lie as scene.rs lays its still.
        let over = if self.back.is_some() { 1. } else { 0. };
        let k = (bw / (self.w - over)).max(bh / (self.h - over));
        let (x0, y0) = (f32::from(bounds.origin.x) + (bw - self.w * k) / 2., f32::from(bounds.origin.y) + (bh - self.h * k) / 2.);
        let at = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(px(x0 + x * k), px(y0 + y * k)), size(px(w * k), px(h * k)));
        if let Some(back) = &self.back {
            let _ = window.paint_image(bounds, at(0., 0., self.w, self.h), Corners::default(), back.clone(), 0, false);
        }
        let whole = at(0., 0., self.w, self.h);
        let wind = self.wind.as_ref().filter(|_| crate::living::winds()).map(|(map, strength)| Wind { map: map.clone(), at: whole, size: [self.w, self.h], time: t, strength: *strength });
        // Its plants in the wind, over themselves in the still.
        if let Some(wind) = &wind {
            let still = match &self.back {
                Some(back) => Some((back.clone(), whole)),
                None => crate::scene::still(cx).map(|p| {
                    let size = p.size(0);
                    let fit = ObjectFit::Cover.get_bounds(bounds, size);
                    (p, fit)
                }),
            };
            if let Some((still, lies)) = still {
                let _ = window.paint_in_wind(bounds, lies, &still, wind, false);
            }
        }
        let alive = living.is_some_and(|id| crate::living::paint(id, t, whole, bounds, wind.as_ref(), window, cx));
        for p in &self.parts {
            let sp = &self.sprites[p.sprite];
            let n = sp.frames.len();
            let Some((i, along)) = frame_at(t, p.fps, n, p.every, p.delay) else { continue };
            let clip = p.clip.map_or(bounds, |[x, y, w, h]| at(x, y, w, h).intersect(&bounds));
            let (x, y, s) = p.at(t);
            if p.scroll == 0. {
                let lie = Lie { x: x0 + x * k, y: y0 + y * k, k: s * k };
                if let Some((next, way)) = p.next {
                    let q = &self.parts[next];
                    let to = Lie { x: x0 + q.x * k, y: y0 + q.y * k, k: q.scale * k };
                    sp.pass(&self.sprites[q.sprite], window, along, way * k, lie, to, x0, p.opacity, clip);
                    continue;
                }
                // (Played now and then, it goes out with its last frame, unless another play takes over there; one frame
                // alone stands.)
                let ends = p.every.is_some() && i + 1 == n && p.on != Some(On::Again);
                let along = if n == 1 || (ends && p.on.is_some()) { 0. } else { along };
                // One that stands before what moves behind it, a tree before the mist: in the same wind.
                if n == 1
                    && let Some(wind) = &wind
                    && p.every.is_none()
                    && p.climb.is_none()
                    && let Some(pic) = (sp.frames[i].w > 0).then(|| sp.picture(i, false, window)).flatten()
                {
                    let (ax, ay, aw, ah) = sp.area(i, false);
                    let lies = at(p.x + ax as f32 * p.scale, p.y + ay as f32 * p.scale, aw as f32 * p.scale, ah as f32 * p.scale);
                    window.with_element_opacity(Some(p.opacity), |win| {
                        let _ = win.paint_in_wind(clip, lies, &pic, wind, true);
                    });
                    continue;
                }
                sp.show(window, i, along, n == 1 || ends, false, lie, p.opacity, clip);
                continue;
            }
            // Its picture end to end over the box it is seen in, from one at the left for the way it slides: each between
            // its own two ends alone, so they meet without a gap or a doubled line. (Not moved onto whole pixels: slow
            // clouds would go by in jumps.)
            let Some(pic) = (sp.frames[i].w > 0).then(|| sp.picture(i, false, window)).flatten() else { continue };
            let (ax, ay, aw, ah) = sp.area(i, false);
            let wide = (sp.fw - 2 * JOIN) as f32;
            let (from, to) = ((ax as f32).max(JOIN as f32), ((ax + aw as i32) as f32).min(JOIN as f32 + wide));
            let ends = p.clip.map_or(self.w, |c| c[0] + c[2]);
            let mut left = p.x + (p.scroll * t).rem_euclid(wide * s) - wide * s;
            let mut pieces = Vec::new();
            while left < ends && to > from {
                pieces.push(MixPiece {
                    from_at: [x0 + (left + (from - JOIN as f32) * s) * k, y0 + (p.y + ay as f32 * s) * k, (to - from) * s * k, ah as f32 * s * k],
                    from_cut: [from - ax as f32, 0., to - from, ah as f32],
                    ..Default::default()
                });
                left += wide * s;
            }
            window.with_element_opacity(Some(p.opacity), |win| {
                let _ = win.paint_mixed(clip, Some(&pic), None, pieces, 0., None, None);
            });
        }
        alive || wind.is_some()
    }
}

/// The part that comes on as part `i`, one frame shown now and then, goes: the next frame of the same move.
fn follows(parts: &[Part], sprites: &[Sprite], i: usize) -> Option<usize> {
    let alone = |p: &Part| p.scroll == 0. && p.climb.is_none() && p.clip.is_none() && sprites[p.sprite].frames.len() == 1;
    let p = &parts[i];
    let every = p.every.filter(|_| alone(p))?;
    let end = p.delay + 1. / p.fps;
    let meets = |q: &Part| {
        let off = (q.delay - end).rem_euclid(every);
        off.min(every - off) < 0.02
    };
    parts.iter().enumerate().position(|(j, q)| j != i && alone(q) && q.every == p.every && q.scale == p.scale && meets(q))
}

/// Whether another play goes on right where and when part `i`, a strip played now and then, ends.
fn goes_on(parts: &[Part], sprites: &[Sprite], i: usize) -> Option<On> {
    let plays = |p: &Part| p.scroll == 0. && sprites[p.sprite].frames.len() > 1;
    let p = &parts[i];
    let every = p.every.filter(|_| plays(p))?;
    let last = sprites[p.sprite].frames.len() - 1;
    let end = p.delay + (last + 1) as f32 / p.fps;
    // Where what is drawn in a frame stands (its middle, its foot), and how large it is.
    let stands = |p: &Part, i: usize, t: f32| {
        let (x, y, s) = p.at(t);
        let c = &sprites[p.sprite].frames[i];
        (c.w > 0).then(|| [x + (c.x as f32 + c.w as f32 / 2.) * s, y + (c.y as f32 + c.h as f32) * s, c.w as f32 * s, c.h as f32 * s])
    };
    let from = stands(p, last, end)?;
    let meets = |q: &Part| {
        let off = (q.delay - end).rem_euclid(every);
        let there = plays(q) && q.every == p.every && off.min(every - off) < 0.02;
        there && stands(q, 0, q.delay).is_some_and(|to| {
            let near = |k: usize, by: f32| (from[k] - to[k]).abs() < by * from[3].max(8.);
            near(0, 0.25) && near(1, 0.1) && near(2, 0.35) && near(3, 0.15)
        })
    };
    let on: Vec<_> = parts.iter().filter(|q| meets(q)).collect();
    if on.iter().any(|q| q.sprite == p.sprite) { Some(On::Again) } else { (!on.is_empty()).then_some(On::Another) }
}

/// The frame a part shows at `t`, of its `n`, and how far on it is to the next (0 to 1); None while it is hidden between
/// two plays.
fn frame_at(t: f32, fps: f32, n: usize, every: Option<f32>, delay: f32) -> Option<(usize, f32)> {
    let at = match every {
        Some(every) => (t - delay).rem_euclid(every) * fps,
        None => (t + delay).max(0.) * fps,
    };
    let i = at as usize;
    (every.is_none() || i < n).then_some((i % n, at.fract()))
}

/// The painted room `id` filling its box. `moving`: its parts play (the room worn); else its still, as while its
/// drawings aren't here yet.
pub fn room(id: &'static str, moving: bool) -> Option<AnyElement> {
    let still = thumb(id)?;
    if !moving {
        return Some(still);
    }
    Some(div().absolute().inset_0().child(still).child(parts(id)).into_any_element())
}

/// The living parts of the room `id` over the box, with its still, once they are read.
fn parts(id: &'static str) -> impl IntoElement {
    crate::motion::here_every_as(move |bounds, seen, window, cx| play(id, seen, bounds, window, cx)).absolute().inset_0().size_full()
}

/// One of the theme's own swimmers in a frame: which strip, which frame, the middle of it in the painting, and how far
/// it is turned from facing right, and its size beside its strip's own.
#[derive(Clone, Copy)]
pub struct Swimmer {
    pub strip: usize,
    /// The frames it goes from and to, and how far on it is (0 to 1).
    pub from: usize,
    pub to: usize,
    pub along: f32,
    /// (As shares of the painting's width and height.)
    pub x: f32,
    pub y: f32,
    pub turn: f32,
    pub size: f32,
}

/// How many strips of swimmers the painting `id` brings (0: none, or not read yet).
pub fn swimmers(id: &'static str, cx: &mut App) -> usize {
    match loaded(id, cx).as_deref() {
        Some(Drawn::Room(r)) => r.swimmers.len(),
        _ => 0,
    }
}

/// Paints `list` over the painting `id`, which covers `bounds`.
pub fn swim(id: &'static str, list: &[Swimmer], bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let Some(shown) = loaded(id, cx) else { return };
    let Drawn::Room(r) = &*shown else { return };
    let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let k = (bw / r.w).max(bh / r.h);
    let (x0, y0) = (f32::from(bounds.origin.x) + (bw - r.w * k) / 2., f32::from(bounds.origin.y) + (bh - r.h * k) / 2.);
    for q in list {
        let Some(&(sprite, scale)) = r.swimmers.get(q.strip) else { continue };
        let sp = &r.sprites[sprite];
        if [q.from, q.to].iter().any(|i| sp.frames.get(*i).is_none_or(|c| c.w == 0)) {
            continue;
        }
        sp.show_turned(window, (q.from, q.to), q.along, [x0 + q.x * r.w * k, y0 + q.y * r.h * k], q.turn, scale * q.size * k, bounds);
    }
}

/// The living parts of the theme's painting `id`, behind the whole page: they play while the window is in use.
pub fn behind(id: &'static str) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            window.paint_live(
                std::rc::Rc::new(move |window, cx| {
                    let moves = crate::live::running(window);
                    if let Some(step) = play(id, moves, bounds, window, cx) {
                        crate::motion::ask_after(window, step, cx);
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

/// Paints the parts as they are now, and says how soon they change while they move on.
fn play(id: &'static str, moves: bool, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) -> Option<Duration> {
    let shown = loaded(id, cx)?;
    let Drawn::Room(r) = &*shown else { return None };
    DRAWN.with(|d| d.borrow_mut().insert(id, Instant::now()));
    let clock = if moves { crate::motion::clock(cx) } else { None };
    // (A theme's own time stands while the window rests; a room's still is that of its first second.)
    let theme = id.strip_prefix("theme").filter(|_| r.back.is_none());
    let t = if theme.is_some() { crate::living::time(clock.is_some()) } else { clock.unwrap_or(1.) };
    let alive = r.paint(t, theme, bounds, window, cx);
    // (A card slow at the living water draws the whole painting at its pace: each picture of it has the water too.)
    clock.map(|_| if alive { crate::living::step() } else { r.step })
}

#[cfg(test)]
mod tests {
    use super::{frame_at, goes_on, Climb, On, Part, Sprite};

    #[test]
    fn a_climbing_part_goes_up_and_starts_over() {
        let c = Climb { seconds: 100., gone: 0.25, x: 200., y: -300., scale: 0.5 };
        let from = (100., 1700., 1.5);
        assert_eq!(c.at(0., from), (125., 1200., 1.25));
        assert_eq!(c.at(25., from), (150., 700., 1.));
        assert_eq!(c.at(75., from), from);
        assert!(c.at(74., from).1 < -270.);
    }

    #[test]
    fn parts_play_on_or_now_and_then() {
        let frame = |t, fps, n, every, delay| frame_at(t, fps, n, every, delay).map(|f| f.0);
        // (Twelve frames at ten a second go round every 1.2 s.)
        assert_eq!(frame(0.05, 10., 12, None, 0.), Some(0));
        assert_eq!(frame(1.25, 10., 12, None, 0.), Some(0));
        assert_eq!(frame(1.15, 10., 12, None, 0.), Some(11));
        // (Once every nine seconds from the third: hidden before, and after its frames.)
        assert_eq!(frame(3.05, 10., 12, Some(9.), 3.), Some(0));
        assert_eq!(frame(4.25, 10., 12, Some(9.), 3.), None);
        assert_eq!(frame(12.05, 10., 12, Some(9.), 3.), Some(0));
    }

    #[test]
    fn a_play_goes_on_into_the_one_that_takes_over() {
        // Two strips of four frames of 40 by 60, a figure of 16 by 50 in each; the second lies 10 further left in its own.
        let strip = |left: u32| {
            let mut png = image::RgbaImage::new(160, 60);
            for i in 0..4 {
                for (x, y) in (0..16).flat_map(|x| (5..55).map(move |y| (x, y))) {
                    png.put_pixel(i * 40 + left + x, y, image::Rgba([200, 60, 40, 255]));
                }
            }
            Sprite::mixed(&png, 4, 1, 0., 10.)
        };
        let sprites = [strip(12), strip(2)];
        let part = |sprite, x, fps, delay| Part { sprite, fps, x, y: 0., scale: 2., every: Some(20.), delay, opacity: 1., scroll: 0., clip: None, climb: None, next: None, on: None };
        // (0.4 s at 100, on the way to 140 there; then a slower play at 140; then the other strip; nothing after that.)
        let walk = Climb { seconds: 1.6, gone: 0., x: 260., y: 0., scale: 2. };
        let parts = [Part { climb: Some(walk), ..part(0, 100., 10., 0.) }, part(0, 140., 4., 0.4), part(1, 160., 10., 1.4), part(0, 900., 10., 1.8)];
        let on: Vec<_> = (0..4).map(|i| goes_on(&parts, &sprites, i)).collect();
        assert_eq!(on, [Some(On::Again), Some(On::Another), None, None]);
    }

    #[test]
    fn a_wind_falls_away_no_steeper_than_it_goes() {
        let mut map = image::RgbaImage::new(60, 40);
        map.put_pixel(30, 20, image::Rgba([255, 0, 255, 255]));
        super::slope(&mut map, [4.5, 1.25, 6.75]);
        let at = |x, y, c: usize| map.get_pixel(x, y).0[c] as f32;
        assert_eq!((at(30, 20, 0), at(30, 20, 2), at(50, 20, 2)), (255., 255., 0.));
        for c in [0, 2] {
            let far = [4.5, 0., 6.75][c];
            // (What is seen at a place comes from further on the further one looks: never twice.)
            assert!((0..59).all(|x| (at(x + 1, 20, c) - at(x, 20, c)).abs() / 255. * far < 0.75));
        }
    }
}
