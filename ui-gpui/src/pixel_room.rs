//! The profile's pixel rooms (scenes/pixel/room-<id>.png): small looping pictures drawn by hand at 480×180, kept as
//! an animated PNG of a few kilobytes.
//!
//! Each is read once and kept as one picture of its first frame, plus, for each frame after it, only the small
//! pieces that differ from that first one (rain on a window, a mug's steam, a cat's tail). The pieces are cut on an
//! 8-pixel grid and merged into a few boxes. Each is enlarged 4× pixel for pixel (nearest, no smoothing): GPUI draws
//! pictures smoothed, which blurs pixel art enlarged from its own size. Showing a frame draws the first one, then
//! that frame's pieces over it. The box asks to be drawn again only when the next frame is due (motion::here_every),
//! not at every step of the app's clock, and stands still on its first frame where the app's motion stands.
use std::{collections::HashMap, io::Cursor, sync::Arc, time::Duration};

use gpui_kit::*;
use image::{AnimationDecoder, RgbaImage};

use crate::shell::Root;

/// The rooms drawn in pixels, by id, and their files.
const FILES: [(&str, &[u8]); 5] = [
    ("attic", include_bytes!("../scenes/pixel/room-attic.png")),
    ("cabin", include_bytes!("../scenes/pixel/room-cabin.png")),
    ("arcade", include_bytes!("../scenes/pixel/room-arcade.png")),
    ("space", include_bytes!("../scenes/pixel/room-space.png")),
    ("aquarium", include_bytes!("../scenes/pixel/room-aquarium.png")),
];

/// How much a room's pixels are enlarged when it is read (480×180 → 1920×720, the size the drawn rooms are made at).
const SCALE: u32 = 4;
/// The grid the changed pieces are cut on, in the room's own pixels.
const CELL: u32 = 8;

/// Whether `id` is a pixel room.
#[cfg(test)]
pub fn is_pixel(id: &str) -> bool {
    FILES.iter().any(|f| f.0 == id)
}

/// A room read and enlarged: its first frame whole, and the pieces each frame changes.
pub struct Room {
    /// The room's own size, before it is enlarged.
    w: u32,
    h: u32,
    base: Arc<RenderImage>,
    /// Each frame's pieces (the first frame's none): where each lies in the room's own pixels, and its picture.
    frames: Vec<Vec<(u32, u32, u32, u32, Arc<RenderImage>)>>,
    step: Duration,
}

#[derive(Default)]
struct Rooms(HashMap<&'static str, Option<Arc<Room>>>);
impl Global for Rooms {}

/// The room `id` once read (None while it is read, and for one that isn't a pixel room).
fn room(id: &str, cx: &mut Context<Root>) -> Option<Arc<Room>> {
    let (id, bytes) = FILES.iter().find(|f| f.0 == id).copied()?;
    if let Some(kept) = cx.default_global::<Rooms>().0.get(id) {
        return kept.clone();
    }
    cx.default_global::<Rooms>().0.insert(id, None);
    let task = cx.background_executor().spawn(async move { read(bytes) });
    cx.spawn(async move |this, cx| {
        let Some(read) = task.await else { return };
        let _ = this.update(cx, |_, cx| {
            cx.default_global::<Rooms>().0.insert(id, Some(Arc::new(read)));
            cx.notify();
        });
    })
    .detach();
    None
}

/// The room's picture, filling its box as a picture set to cover it (centred, cut where it overflows). `moving`: its
/// frames play (the room picked, a tile under the mouse); else its first frame stands.
pub fn view(id: &str, moving: bool, cx: &mut Context<Root>) -> Option<AnyElement> {
    let room = room(id, cx)?;
    let step = room.step;
    Some(
        crate::motion::here_every(step, move |bounds, seen, window, cx| {
            let t = if moving && seen { crate::motion::clock(cx) } else { None };
            let frame = t.map_or(0, |t| (t / room.step.as_secs_f32()) as usize % room.frames.len().max(1));
            paint(&room, frame, bounds, window);
            t.is_some()
        })
        .absolute()
        .inset_0()
        .size_full()
        .into_any_element(),
    )
}

fn paint(room: &Room, frame: usize, bounds: Bounds<Pixels>, window: &mut Window) {
    let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let k = (bw / room.w as f32).max(bh / room.h as f32);
    let (x0, y0) = (f32::from(bounds.origin.x) + (bw - room.w as f32 * k) / 2., f32::from(bounds.origin.y) + (bh - room.h as f32 * k) / 2.);
    let at = |x: u32, y: u32, w: u32, h: u32| Bounds::new(point(px(x0 + x as f32 * k), px(y0 + y as f32 * k)), size(px(w as f32 * k), px(h as f32 * k)));
    let _ = window.paint_image(bounds, at(0, 0, room.w, room.h), Corners::default(), room.base.clone(), 0, false);
    for (x, y, w, h, pic) in room.frames.get(frame).into_iter().flatten() {
        let _ = window.paint_image(bounds, at(*x, *y, *w, *h), Corners::default(), pic.clone(), 0, false);
    }
}

/// The room read from its file: its frames, the first enlarged whole, the others cut to what they change.
fn read(bytes: &[u8]) -> Option<Room> {
    let decoder = image::codecs::png::PngDecoder::new(Cursor::new(bytes)).ok()?;
    let frames = decoder.apng().ok()?.into_frames().collect_frames().ok()?;
    let first = frames.first()?;
    let step = {
        let (n, d) = first.delay().numer_denom_ms();
        Duration::from_millis((n / d.max(1)).clamp(40, 1000) as u64)
    };
    let base_px = first.buffer();
    let (w, h) = base_px.dimensions();
    let base = picture(base_px, 0, 0, w, h);
    let pieces = frames.iter().map(|f| if std::ptr::eq(f, first) { Vec::new() } else { changed(base_px, f.buffer()).into_iter().map(|(x, y, pw, ph)| (x, y, pw, ph, picture(f.buffer(), x, y, pw, ph))).collect() }).collect();
    Some(Room { w, h, base, frames: pieces, step })
}

/// The boxes where `now` differs from `first`: the grid's changed cells, joined along each row, then rows with the same
/// span joined downward.
fn changed(first: &RgbaImage, now: &RgbaImage) -> Vec<(u32, u32, u32, u32)> {
    let (w, h) = first.dimensions();
    let (cols, rows) = (w.div_ceil(CELL), h.div_ceil(CELL));
    let differs = |cx: u32, cy: u32| {
        (cy * CELL..((cy + 1) * CELL).min(h)).any(|y| (cx * CELL..((cx + 1) * CELL).min(w)).any(|x| first.get_pixel(x, y) != now.get_pixel(x, y)))
    };
    // Per row of cells, its runs of changed cells (first column, columns).
    let mut boxes: Vec<(u32, u32, u32, u32)> = Vec::new();
    for cy in 0..rows {
        let mut cx = 0;
        while cx < cols {
            if !differs(cx, cy) {
                cx += 1;
                continue;
            }
            let start = cx;
            while cx < cols && differs(cx, cy) {
                cx += 1;
            }
            // (The same span in the row above: that box grows down by a row.)
            match boxes.iter_mut().find(|b| b.0 == start && b.2 == cx - start && b.1 + b.3 == cy) {
                Some(b) => b.3 += 1,
                None => boxes.push((start, cy, cx - start, 1)),
            }
        }
    }
    boxes.into_iter().map(|(x, y, bw, bh)| (x * CELL, y * CELL, (bw * CELL).min(w - x * CELL), (bh * CELL).min(h - y * CELL))).collect()
}

/// The part of `src` at (x, y), w × h, enlarged SCALE× pixel for pixel, as GPUI keeps pictures (blue, green, red).
fn picture(src: &RgbaImage, x: u32, y: u32, w: u32, h: u32) -> Arc<RenderImage> {
    let mut out = RgbaImage::new(w * SCALE, h * SCALE);
    for (ox, oy, p) in out.enumerate_pixels_mut() {
        let [r, g, b, a] = src.get_pixel(x + ox / SCALE, y + oy / SCALE).0;
        *p = image::Rgba([b, g, r, a]);
    }
    let pic = Arc::new(RenderImage::new(vec![image::Frame::new(out)]));
    gpui_kit::label_picture(pic.id, "pixel room");
    pic
}
