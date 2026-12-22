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
    /// How often it is drawn: at its quickest part's pace, or thirty times a second when something slides by.
    step: Duration,
}

struct Part {
    sprite: usize,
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
}

impl Room {
    pub(super) fn holds(&self, lost: &[ImageId]) -> bool {
        self.back.as_ref().is_some_and(|b| lost.contains(&b.id))
    }

    pub(super) fn read(files: &[(String, &[u8])]) -> Option<Room> {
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
                    sprites.push(Sprite::cut(&png, frames, 1, 0., num(v, "fps").unwrap_or(10.).clamp(0.5, 30.)));
                    names.push((name, scroll != 0.));
                    names.len() - 1
                }
            };
            if v.get("swim").and_then(|s| s.as_bool()) == Some(true) {
                swimmers.push((sprite, num(v, "scale").unwrap_or(1.).clamp(0.1, 10.)));
                continue;
            }
            let clip = v.get("clip").and_then(|c| c.as_array()).filter(|c| c.len() == 4).map(|c| [0, 1, 2, 3].map(|i| c[i].as_f64().unwrap_or(0.) as f32));
            parts.push(Part {
                sprite,
                x: num(v, "x")?,
                y: num(v, "y")?,
                scale: num(v, "scale").unwrap_or(1.).clamp(0.1, 10.),
                every: num(v, "every").map(|e| e.max(0.1)),
                delay: num(v, "delay").unwrap_or(0.),
                opacity: num(v, "opacity").unwrap_or(1.).clamp(0., 1.),
                scroll,
                clip,
            });
        }
        let quickest = if parts.iter().any(|p| p.scroll != 0.) { 30. } else { sprites.iter().filter(|s| s.frames.len() > 1).map(|s| s.fps).fold(1., f32::max) };
        Some(Room { w: num(&json, "w")?.max(2.), h: num(&json, "h")?.max(2.), back, sprites, parts, swimmers, step: Duration::from_secs_f32(1. / quickest) })
    }

    /// The room `t` seconds on the shared clock, covering `bounds` (centred, cut where it overflows).
    fn paint(&self, t: f32, bounds: Bounds<Pixels>, window: &mut Window) {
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
        let sf = window.scale_factor();
        for p in &self.parts {
            let sp = &self.sprites[p.sprite];
            let n = sp.frames.len();
            let Some(i) = frame_at(t, sp.fps, n, p.every, p.delay) else { continue };
            if sp.frames[i].w == 0 {
                continue;
            }
            let clip = p.clip.map_or(bounds, |[x, y, w, h]| at(x, y, w, h).intersect(&bounds));
            let (ax, ay, aw, ah) = sp.area(i, false);
            let Some(pic) = sp.picture(i, false, window) else { continue };
            let s = p.scale;
            // (`own`: the screen columns that are its own, of the copies laid end to end.)
            let mut show = |left: f32, own: Option<(Pixels, Pixels)>| {
                let b = at(left + ax as f32 * s, p.y + ay as f32 * s, aw as f32 * s, ah as f32 * s);
                let mut shown = inside(b, s * k, window);
                if let Some((from, to)) = own {
                    shown = Bounds::from_corners(point(shown.left().max(from), shown.top()), point(shown.right().min(to), shown.bottom()));
                }
                let shown = shown.intersect(&clip);
                if shown.size.width > px(0.) && shown.size.height > px(0.) {
                    window.with_element_opacity(Some(p.opacity), |win| {
                        let _ = win.paint_image(shown, b, Corners::default(), pic.clone(), 0, false);
                    });
                }
            };
            if p.scroll == 0. {
                show(p.x, None);
                continue;
            }
            // Its picture end to end over the box it is seen in, from one at the left for the way it slides; each is shown
            // up to the screen pixel the next begins at, so they meet without a gap or a doubled line.
            let wide = (sp.fw - 2 * JOIN) as f32 * s;
            let ends = p.clip.map_or(self.w, |c| c[0] + c[2]);
            let column = |x: f32| px(((x0 + x * k) * sf).round() / sf);
            let mut left = p.x + (p.scroll * t).rem_euclid(wide) - wide;
            while left < ends {
                show(left - JOIN as f32 * s, Some((column(left), column(left + wide))));
                left += wide;
            }
        }
    }
}

/// The frame a part shows at `t`, of its `n`; None while it is hidden between two plays.
fn frame_at(t: f32, fps: f32, n: usize, every: Option<f32>, delay: f32) -> Option<usize> {
    let i = match every {
        Some(every) => {
            let i = ((t - delay).rem_euclid(every) * fps) as usize;
            return (i < n).then_some(i);
        }
        None => ((t + delay).max(0.) * fps) as usize,
    };
    Some(i % n)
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
    pub frame: usize,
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
        if sp.frames.get(q.frame).is_none_or(|c| c.w == 0) {
            continue;
        }
        let (ax, ay, aw, ah) = sp.area(q.frame, false);
        let Some(pic) = sp.picture(q.frame, false, window) else { continue };
        // The frame turns about its own middle, its cut-out about the cut-out's: the way between the two turns with it.
        let s = scale * q.size * k;
        let (dx, dy) = ((ax as f32 + aw as f32 / 2. - sp.fw as f32 / 2.) * s, (ay as f32 + ah as f32 / 2. - sp.fh as f32 / 2.) * s);
        let (sin, cos) = q.turn.sin_cos();
        let (mx, my) = (x0 + q.x * r.w * k + dx * cos - dy * sin, y0 + q.y * r.h * k + dx * sin + dy * cos);
        let (w, h) = (aw as f32 * s, ah as f32 * s);
        let _ = window.paint_turned_image(Bounds::new(point(px(mx - w / 2.), px(my - h / 2.)), size(px(w), px(h))), q.turn, pic, 0);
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
    r.paint(clock.unwrap_or(1.), bounds, window);
    clock.map(|_| r.step)
}

#[cfg(test)]
mod tests {
    use super::frame_at;

    #[test]
    fn parts_play_on_or_now_and_then() {
        // (Twelve frames at ten a second go round every 1.2 s.)
        assert_eq!(frame_at(0.05, 10., 12, None, 0.), Some(0));
        assert_eq!(frame_at(1.25, 10., 12, None, 0.), Some(0));
        assert_eq!(frame_at(1.15, 10., 12, None, 0.), Some(11));
        // (Once every nine seconds from the third: hidden before, and after its frames.)
        assert_eq!(frame_at(3.05, 10., 12, Some(9.), 3.), Some(0));
        assert_eq!(frame_at(4.25, 10., 12, Some(9.), 3.), None);
        assert_eq!(frame_at(12.05, 10., 12, Some(9.), 3.), Some(0));
    }
}
