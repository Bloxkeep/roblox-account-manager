//! Rings drawn as pictures, and the drawn things that dance to a profile's song (song.rs): each is a set of drawn pieces
//! (assets/drawn, one sheet each, and drawn/parts.rs, made from
//! the drawings by dev/pack_drawn.py), moved here as cut-out puppets are: turned about a joint, stretched, sent round the
//! ring, one pose for another. Read off the main thread, at about the size they are shown at; gone 45 s after they were
//! last drawn.
mod moves;
mod parts;

use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc, time::Instant};

use gpui_kit::*;

/// A piece on its page (1200 units a side, the profile's picture a circle of 300 round its middle): the middle of what
/// is drawn, the side of the square it can turn in, and where it lies in the ring's sheet.
struct Part {
    name: &'static str,
    x: f32,
    y: f32,
    side: f32,
    sheet: [u32; 4],
}

/// The middle of the page, and the picture's radius on it; and in the sheets.
const MID: f32 = 600.;
const R: f32 = 300.;
const SHEET_R: f32 = 200.;
/// The radii (device pixels) the pieces are made for.
const SIZES: [u32; 5] = [40, 72, 110, 150, 200];

/// The pieces that also look the other way (a snail turning back).
const BOTH_WAYS: &str = "snail-";

/// By name, and whether it is the one looking the other way.
type Set = HashMap<(&'static str, bool), Arc<RenderImage>>;

#[derive(Default)]
struct Kept {
    sets: HashMap<(&'static str, u32), (Rc<Set>, Instant)>,
    reading: Vec<(&'static str, u32)>,
}

thread_local! {
    static KEPT: RefCell<Kept> = RefCell::default();
}

fn ring_of(id: &str) -> Option<&'static (&'static str, &'static [u8], &'static [Part])> {
    parts::RINGS.iter().find(|r| r.0 == id)
}

/// Whether this ring is one of these.
pub(super) fn is(id: &str) -> bool {
    ring_of(id).is_some()
}

/// The ring's pieces for a picture of radius `size`, in the picture card's own order of colours.
fn read(sheet: &[u8], parts: &[Part], size: u32) -> Vec<((&'static str, bool), RenderImage)> {
    let Ok(sheet) = image::load_from_memory(sheet) else { return Vec::new() };
    let mut sheet = sheet.into_rgba8();
    // (Shrunk with its colours weighed by how solid they are, or a dark line comes round every piece.)
    for p in sheet.pixels_mut() {
        let a = p.0[3] as u32;
        for c in &mut p.0[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    let k = size as f32 / SHEET_R;
    parts
        .iter()
        .flat_map(|part| {
            let [x, y, w, h] = part.sheet;
            let piece = image::imageops::crop_imm(&sheet, x, y, w, h).to_image();
            let (sw, sh) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
            let piece = if (sw, sh) == (w, h) { piece } else { image::imageops::resize(&piece, sw, sh, image::imageops::FilterType::CatmullRom) };
            let side = ((part.side * size as f32 / R).ceil() as u32).max(sw).max(sh);
            let mut square = image::RgbaImage::new(side, side);
            image::imageops::replace(&mut square, &piece, ((side - sw) / 2) as i64, ((side - sh) / 2) as i64);
            for p in square.pixels_mut() {
                let a = p.0[3] as u32;
                if a > 0 {
                    for c in &mut p.0[..3] {
                        *c = (*c as u32 * 255 / a).min(255) as u8;
                    }
                }
                p.0.swap(0, 2);
            }
            let other = part.name.starts_with(BOTH_WAYS).then(|| ((part.name, true), image::imageops::flip_horizontal(&square)));
            [Some(((part.name, false), square)), other].into_iter().flatten().map(|(n, p)| (n, RenderImage::new(vec![image::Frame::new(p)])))
        })
        .collect()
}

/// The ring's pieces for this size; another size's, or none, while they are read.
fn set(id: &'static str, radius: f32, cx: &mut App) -> Option<Rc<Set>> {
    let size = SIZES.into_iter().find(|&s| s as f32 >= radius * 0.85).unwrap_or(SIZES[SIZES.len() - 1]);
    let key = (id, size);
    let (found, lost, read_now) = KEPT.with(|k| {
        let mut k = k.borrow_mut();
        // (Wanted in a window that hasn't their pixels: made again.)
        let lost = k.sets.get(&key).is_some_and(|s| s.0.values().any(crate::images::made_lost)).then(|| k.sets.remove(&key)).flatten();
        if let Some((set, at)) = k.sets.get_mut(&key) {
            *at = Instant::now();
            return (Some(set.clone()), lost, false);
        }
        let read_now = !k.reading.contains(&key);
        if read_now {
            k.reading.push(key);
        }
        (k.sets.iter().filter(|s| s.0.0 == id).max_by_key(|s| s.0.1).map(|s| s.1.0.clone()), lost, read_now)
    });
    if let Some((old, _)) = lost {
        cx.defer(move |cx| old.values().for_each(|p| cx.drop_image(p.clone(), None)));
    }
    if read_now {
        let &(_, sheet, parts) = ring_of(id)?;
        let task = cx.background_executor().spawn(async move { read(sheet, parts, size) });
        cx.spawn(async move |cx| {
            let set: Set = task.await.into_iter().map(|(n, p)| (n, crate::images::made("ring", p))).collect();
            KEPT.with(|k| {
                let mut k = k.borrow_mut();
                k.reading.retain(|r| *r != key);
                k.sets.insert(key, (Rc::new(set), Instant::now()));
            });
            cx.update(|cx| cx.refresh_windows());
        })
        .detach();
    }
    found
}

/// Lets go of the rings not drawn for 45 s.
pub(super) fn sweep(cx: &mut App) {
    let gone: Vec<Rc<Set>> = KEPT.with(|k| {
        let mut k = k.borrow_mut();
        let old: Vec<_> = k.sets.iter().filter(|s| s.1.1.elapsed().as_secs() >= 45).map(|s| *s.0).collect();
        old.iter().filter_map(|key| k.sets.remove(key)).map(|s| s.0).collect()
    });
    for set in gone {
        set.values().for_each(|p| cx.drop_image(p.clone(), None));
    }
}

/// How a piece is held: turned about a point of the page, stretched from it, and moved.
#[derive(Clone, Copy)]
pub(super) struct Hold {
    pub about: (f32, f32),
    pub turn: f32,
    pub stretch: (f32, f32),
    pub shift: (f32, f32),
}

const STILL: Hold = Hold { about: (MID, MID), turn: 0., stretch: (1., 1.), shift: (0., 0.) };

/// Turned about a point.
pub(super) fn turned(about: (f32, f32), turn: f32) -> Hold {
    Hold { about, turn, ..STILL }
}

/// Stretched from a point (its foot).
pub(super) fn stretched(about: (f32, f32), x: f32, y: f32) -> Hold {
    Hold { about, stretch: (x, y), ..STILL }
}

fn moved(x: f32, y: f32) -> Hold {
    Hold { shift: (x, y), ..STILL }
}

/// Sent round the ring, facing its way.
fn round(turn: f32) -> Hold {
    turned((MID, MID), turn)
}

/// The pieces' stage: the ring's middle in the window, how long a page unit is there, and the moment.
pub(super) struct Stage<'a> {
    w: &'a mut Window,
    mid: Point<Pixels>,
    k: f32,
    set: &'a Set,
    parts: &'static [Part],
    t: f32,
}

impl Stage<'_> {
    /// A piece as it is held: the first of `holds` its own joint, then what that hangs on.
    pub(super) fn put(&mut self, name: &str, holds: &[Hold], alpha: f32) {
        let Some(part) = self.parts.iter().find(|p| p.name == name) else { return };
        self.lay(part, (part.x, part.y), holds, alpha);
    }

    /// A loose bit, with its middle at a place of the page.
    pub(super) fn loose(&mut self, name: &str, at: (f32, f32), turn: f32, big: f32, alpha: f32) {
        let Some(part) = self.parts.iter().find(|p| p.name == name) else { return };
        self.lay(part, at, &[Hold { about: at, turn, stretch: (big, big), shift: (0., 0.) }], alpha);
    }

    /// A piece grown about its own middle, then held.
    pub(super) fn grow(&mut self, name: &str, big: f32, holds: &[Hold]) {
        self.fade_grow(name, big, 1., holds);
    }

    pub(super) fn fade_grow(&mut self, name: &str, big: f32, alpha: f32, holds: &[Hold]) {
        self.own(name, |mid| stretched(mid, big, big), alpha, holds);
    }

    /// A piece turned about its own middle, then held.
    pub(super) fn spin(&mut self, name: &str, turn: f32, holds: &[Hold]) {
        self.own(name, |mid| turned(mid, turn), 1., holds);
    }

    fn own(&mut self, name: &str, hold: impl Fn((f32, f32)) -> Hold, alpha: f32, holds: &[Hold]) {
        let Some(part) = self.parts.iter().find(|p| p.name == name) else { return };
        let all: Vec<Hold> = std::iter::once(hold((part.x, part.y))).chain(holds.iter().copied()).collect();
        self.lay(part, (part.x, part.y), &all, alpha);
    }

    fn lay(&mut self, part: &Part, at: (f32, f32), holds: &[Hold], alpha: f32) {
        let (at, turn, big) = held(at, holds);
        let Some(pic) = self.set.get(&(part.name, big.0 < 0.)).cloned() else { return };
        if alpha <= 0.01 {
            return;
        }
        let (w, h) = (part.side * big.0.abs() * self.k, part.side * big.1 * self.k);
        if w < 0.5 || h < 0.5 {
            return;
        }
        let mid = point(self.mid.x + px((at.0 - MID) * self.k), self.mid.y + px((at.1 - MID) * self.k));
        let b = Bounds::new(point(mid.x - px(w / 2.), mid.y - px(h / 2.)), size(px(w), px(h)));
        self.w.with_element_opacity(Some(alpha.min(1.)), |w| {
            let _ = w.paint_turned_image(b, turn, pic, 0);
        });
    }
}

/// Where a piece's middle comes to under its holds, how far it is turned, and how it is stretched (across: less than
/// nothing is looking the other way).
fn held(mut at: (f32, f32), holds: &[Hold]) -> ((f32, f32), f32, (f32, f32)) {
    let (mut turn, mut big) = (0., (1., 1.));
    for h in holds {
        let (dx, dy) = ((at.0 - h.about.0) * h.stretch.0, (at.1 - h.about.1) * h.stretch.1);
        let (c, s) = (h.turn.cos(), h.turn.sin());
        at = (h.about.0 + dx * c - dy * s + h.shift.0, h.about.1 + dx * s + dy * c + h.shift.1);
        turn = turn * h.stretch.0.signum() + h.turn;
        big = (big.0 * h.stretch.0, big.1 * h.stretch.1);
    }
    (at, turn, big)
}

/// Draws the ring's pieces behind the picture, or those before it.
pub(super) fn ring(id: &'static str, mid: Point<Pixels>, t: f32, r: f32, front: bool, w: &mut Window, cx: &mut App) {
    let Some(set) = set(id, r * w.scale_factor(), cx) else { return };
    let Some(&(_, _, parts)) = ring_of(id) else { return };
    moves::ring(id, &mut Stage { w, mid, k: r / R, set: &set, parts, t }, front);
}

/// Shows a drawn thing: `page`, a point of its page, stands at `at` in the box whose corner is `corner`; `unit` is how long a
/// page unit is there.
pub(super) fn stage(id: &'static str, w: &mut Window, corner: Point<Pixels>, at: (f32, f32), page: (f32, f32), unit: f32, cx: &mut App, show: impl FnOnce(&mut Stage)) {
    let Some(set) = set(id, R * unit * w.scale_factor(), cx) else { return };
    let Some(&(_, _, parts)) = ring_of(id) else { return };
    let mid = point(corner.x + px(at.0 + (MID - page.0) * unit), corner.y + px(at.1 + (MID - page.1) * unit));
    show(&mut Stage { w, mid, k: unit, set: &set, parts, t: 0. });
}

/// Where an arm of the crowd is rooted on its page: they lie in two rows of three.
pub(super) fn foot_of(arm: &str) -> (f32, f32) {
    let n = arm.bytes().last().map_or(0, |b| b.saturating_sub(b'1')) as usize;
    (200. + 400. * (n % 3) as f32, if n < 3 { 580. } else { 1180. })
}

#[cfg(test)]
mod tests {
    use super::{Hold, MID, STILL, held, parts, read, round, turned};

    #[test]
    fn a_piece_goes_round_and_turns_back() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let quarter = std::f32::consts::FRAC_PI_2;
        let (at, turn, _) = held((MID, 280.), &[round(quarter)]);
        assert!(near(at.0, 920.) && near(at.1, MID) && near(turn, quarter));
        // Leaned to the right, then looking the other way: leaned to the left.
        let (at, turn, big) = held((MID, 200.), &[turned((MID, 300.), 0.2), Hold { about: (MID, 300.), stretch: (-1., 1.), ..STILL }]);
        assert!(at.0 < MID && near(turn, -0.2) && near(big.0, -1.));
    }

    /// Every piece the moves name is in its ring's sheet, and every sheet can be read at every size.
    #[test]
    fn every_ring_has_its_pieces() {
        let moves = concat!(include_str!("drawn/moves.rs"), include_str!("song.rs"));
        for (id, sheet, list) in parts::RINGS {
            let made = read(sheet, list, 72);
            assert!(made.len() >= list.len() && list.len() >= 5, "{id}");
            for part in *list {
                assert!(moves.contains(&format!("\"{}\"", part.name)), "{id}: {} is never shown", part.name);
            }
        }
        let known: Vec<_> = parts::RINGS.iter().flat_map(|r| r.2).map(|p| p.name).collect();
        for call in moves.split(".put(\"").skip(1).chain(moves.split(".loose(\"").skip(1)) {
            let name = call.split('"').next().unwrap();
            assert!(known.contains(&name), "no piece {name}");
        }
    }
}
