// The desktop widgets' glass (widgets.rs): the wallpaper behind a widget, bent at its round edge, blurred in its body,
// tinted, and lit along the rim. Drawn here into one picture the size of the widgets' window, once for each wallpaper and
// place: nothing of it runs while the widgets stand still, and the wallpaper itself is let go as soon as it is drawn from.
use std::path::{Path, PathBuf};

use image::RgbImage;

/// One piece of glass in the widgets' window, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Its corners.
pub const RADIUS: f32 = 34.;
/// How far in from the rim the glass bends what is behind it, and how strongly.
const BAND: f32 = 25.;
const BEND: f32 = 46.;
const BLUR: f32 = 17.;
/// The shadow's reach; the window leaves this much room around the pieces.
pub const ROOM: f32 = 28.;
const DROP: f32 = 6.;
/// How much of the wallpaper past the window is read: what the bent rim and the blur reach for.
const REACH: f32 = BEND * 1.07 + BLUR * 2.;

/// The least contrast every word on the glass keeps, whatever the wallpaper.
const WORDS: f32 = 4.5;

/// How Windows lays the wallpaper on the screen (Settings › Personalization › Background).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lay {
    Center,
    Tile,
    Stretch,
    Fit,
    Fill,
    Span,
}

/// What stands behind the widgets, and where on it: enough to say whether it changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Behind {
    /// None: a plain colour.
    pub file: Option<PathBuf>,
    pub written: Option<std::time::SystemTime>,
    pub lay: Lay,
    pub colour: [u8; 3],
    /// The screen the picture is laid on (every screen together, for Span), in the desktop's pixels: x, y, w, h.
    pub screen: (i32, i32, i32, i32),
}

/// A drawn glass: BGRA with plain (not premultiplied) alpha.
pub struct Glass {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
    /// Light words on a dark glass, else dark ones on a light glass.
    pub dark: bool,
    /// The least contrast its words have on it, measured.
    pub contrast: f32,
}

/// Where a picture of `iw`×`ih` lies on a screen of `sw`×`sh`: x, y, w, h (Tile: one tile's).
fn laid(lay: Lay, iw: f32, ih: f32, sw: f32, sh: f32) -> (f32, f32, f32, f32) {
    let by = |k: f32| (((sw - iw * k) / 2.), ((sh - ih * k) / 2.), iw * k, ih * k);
    match lay {
        Lay::Stretch => (0., 0., sw, sh),
        Lay::Fill | Lay::Span => by((sw / iw).max(sh / ih)),
        Lay::Fit => by((sw / iw).min(sh / ih)),
        Lay::Center => by(1.),
        Lay::Tile => (0., 0., iw, ih),
    }
}

/// The wallpaper as it lies on the desktop at `at` (x, y in the desktop's pixels) for `w`×`h` pixels. Past the screen's
/// edge its last pixels go on.
fn read(behind: &Behind, at: (i32, i32), w: usize, h: usize) -> RgbImage {
    let plain = || RgbImage::from_pixel(w as u32, h as u32, image::Rgb(behind.colour));
    let Some(pic) = behind.file.as_deref().and_then(open) else { return plain() };
    let (iw, ih) = (pic.width() as f32, pic.height() as f32);
    let (sx, sy, sw, sh) = behind.screen;
    let (dx, dy, dw, dh) = laid(behind.lay, iw, ih, sw as f32, sh as f32);
    let (kx, ky) = (iw / dw, ih / dh);
    // (A picture bigger than the screen: each pixel is the mean of those that fall on it.)
    let n = kx.max(ky).ceil().clamp(1., 4.) as usize;
    let mut out = plain();
    let rows = h.div_ceil(cores()).max(1);
    let one = |px: i32, py: i32| {
        let x = (at.0 - sx + px).clamp(0, sw - 1) as f32;
        let y = (at.1 - sy + py).clamp(0, sh - 1) as f32;
        let mut sum = [0u32; 3];
        for j in 0..n {
            for i in 0..n {
                let mut u = (x + (i as f32 + 0.5) / n as f32 - dx) * kx;
                let mut v = (y + (j as f32 + 0.5) / n as f32 - dy) * ky;
                if behind.lay == Lay::Tile {
                    (u, v) = (u.rem_euclid(iw), v.rem_euclid(ih));
                }
                let p = if u < 0. || v < 0. || u >= iw || v >= ih { behind.colour } else { pic.get_pixel(u as u32, v as u32).0 };
                for c in 0..3 {
                    sum[c] += p[c] as u32;
                }
            }
        }
        let n2 = (n * n) as u32;
        sum.map(|s| ((s + n2 / 2) / n2) as u8)
    };
    crate::threads::scope(|t| {
        for (part, to) in out.as_flat_samples_mut().samples.chunks_mut(rows * w * 3).enumerate() {
            let one = &one;
            t.spawn(move || {
                for (i, to) in to.chunks_exact_mut(3).enumerate() {
                    to.copy_from_slice(&one((i % w) as i32, (part * rows + i / w) as i32));
                }
            });
        }
    });
    out
}

/// A picture file by what is in it, not by its name (Windows' own copy, TranscodedWallpaper, has no extension).
fn open(file: &Path) -> Option<RgbImage> {
    let read = image::ImageReader::open(file).ok()?.with_guessed_format().ok()?.decode();
    match read {
        Ok(p) => Some(p.into_rgb8()),
        Err(e) => {
            bk_base::hooks::note_file(&format!("Widgets: the wallpaper {} can't be read: {e}", file.display()));
            None
        }
    }
}

/// Three colours a pixel, as 0..1.
struct Soft {
    w: usize,
    h: usize,
    px: Vec<[f32; 3]>,
}

/// How much smaller the blurred copy is.
const SMALL: usize = 4;

impl Soft {
    /// `from` made SMALL times smaller, blurred by `sigma` (of `from`'s pixels) and richer in colour: the glass's body.
    fn of(from: &RgbImage, sigma: f32) -> Self {
        let (fw, fh) = (from.width() as usize, from.height() as usize);
        let (w, h) = (fw.div_ceil(SMALL), fh.div_ceil(SMALL));
        let mut px = vec![[0f32; 3]; w * h];
        for (y, row) in px.chunks_exact_mut(w).enumerate() {
            for (x, to) in row.iter_mut().enumerate() {
                let (x1, y1) = (((x + 1) * SMALL).min(fw), ((y + 1) * SMALL).min(fh));
                let mut n = 0.;
                for v in y * SMALL..y1 {
                    for u in x * SMALL..x1 {
                        let p = from.get_pixel(u as u32, v as u32).0;
                        for c in 0..3 {
                            to[c] += p[c] as f32;
                        }
                        n += 1.;
                    }
                }
                *to = to.map(|v| v / (n * 255.));
            }
        }
        let mut me = Soft { w, h, px };
        // (Three box blurs come out as a Gaussian.)
        let sigma = sigma / SMALL as f32;
        let r = (((4. * sigma * sigma + 1.).sqrt() - 1.) / 2.).round().max(1.) as usize;
        for _ in 0..3 {
            me.blur(r, true);
            me.blur(r, false);
        }
        for p in &mut me.px {
            let l = p[0] * 0.3 + p[1] * 0.59 + p[2] * 0.11;
            *p = p.map(|v| (l + (v - l) * 1.45).clamp(0., 1.));
        }
        me
    }

    fn blur(&mut self, r: usize, across: bool) {
        let (len, lines) = if across { (self.w, self.h) } else { (self.h, self.w) };
        let w = self.w;
        let at = |line: usize, i: usize| if across { line * w + i } else { i * w + line };
        let mut line_in = vec![[0f32; 3]; len];
        for line in 0..lines {
            for (i, p) in line_in.iter_mut().enumerate() {
                *p = self.px[at(line, i)];
            }
            let get = |i: isize| line_in[i.clamp(0, len as isize - 1) as usize];
            let mut sum = [0f32; 3];
            for i in -(r as isize)..=r as isize {
                let p = get(i);
                (0..3).for_each(|c| sum[c] += p[c]);
            }
            let n = (2 * r + 1) as f32;
            for i in 0..len {
                self.px[at(line, i)] = sum.map(|v| v / n);
                let (out, new) = (get(i as isize - r as isize), get(i as isize + r as isize + 1));
                (0..3).for_each(|c| sum[c] += new[c] - out[c]);
            }
        }
    }

    /// All three at once.
    fn all(&self, x: f32, y: f32) -> [f32; 3] {
        let (x, y) = ((x / SMALL as f32 - 0.5).clamp(0., (self.w - 1) as f32), (y / SMALL as f32 - 0.5).clamp(0., (self.h - 1) as f32));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let (a, b, c, d) = (self.px[y0 * self.w + x0], self.px[y0 * self.w + x1], self.px[y1 * self.w + x0], self.px[y1 * self.w + x1]);
        [0, 1, 2].map(|i| (a[i] * (1. - fx) + b[i] * fx) * (1. - fy) + (c[i] * (1. - fx) + d[i] * fx) * fy)
    }

    /// One colour at a place in the picture it was made from.
    fn at(&self, x: f32, y: f32, c: usize) -> f32 {
        between(self.w, self.h, x / SMALL as f32, y / SMALL as f32, |i| self.px[i][c])
    }
}

/// A value between four pixels' centres.
fn between(w: usize, h: usize, x: f32, y: f32, get: impl Fn(usize) -> f32) -> f32 {
    let (x, y) = ((x - 0.5).clamp(0., (w - 1) as f32), (y - 0.5).clamp(0., (h - 1) as f32));
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let top = get(y0 * w + x0) * (1. - fx) + get(y0 * w + x1) * fx;
    let low = get(y1 * w + x0) * (1. - fx) + get(y1 * w + x1) * fx;
    top * (1. - fy) + low * fy
}

/// How far a point (from the middle) is outside a rounded box of half size `hw`×`hh`; below 0 inside.
fn outside(x: f32, y: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let (qx, qy) = (x.abs() - (hw - r), y.abs() - (hh - r));
    qx.max(0.).hypot(qy.max(0.)) - r + qx.max(qy).min(0.)
}

fn luminance(p: [f32; 3]) -> f32 {
    // (Looked up: it is asked some hundred thousand times for each picture of a glass that is carried.)
    static LIGHT: std::sync::LazyLock<Vec<f32>> = std::sync::LazyLock::new(|| {
        (0..=4096).map(|i| i as f32 / 4096.).map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }).collect()
    });
    let light = &**LIGHT;
    let l = |v: f32| light[(v.clamp(0., 1.) * 4096. + 0.5) as usize];
    0.2126 * l(p[0]) + 0.7152 * l(p[1]) + 0.0722 * l(p[2])
}

fn contrast(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The words' colours on a glass (widgets.rs draws with them): the words, the quieter ones (and how solid they are),
/// the main button, its words, what went wrong and what went up.
pub struct Ink {
    pub words: u32,
    pub quiet: f32,
    pub button: u32,
    pub on_button: u32,
    pub bad: u32,
    pub good: u32,
}

pub const ON_DARK: Ink = Ink { words: 0xffffff, quiet: 0.84, button: 0xffa45c, on_button: 0x2d1003, bad: 0xff9ba6, good: 0x7fe3ad };
pub const ON_LIGHT: Ink = Ink { words: 0x17131c, quiet: 0.72, button: 0xc9540a, on_button: 0xffffff, bad: 0xa80f28, good: 0x0b5f38 };

fn rgb(c: u32) -> [f32; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8].map(|v| v as f32 / 255.)
}

/// The least contrast the quiet words and the coloured ones have on `p`.
fn words_on(p: [f32; 3], ink: &Ink) -> f32 {
    let words = rgb(ink.words);
    let quiet = [0, 1, 2].map(|c| p[c] * (1. - ink.quiet) + words[c] * ink.quiet);
    let ground = luminance(p);
    [quiet, rgb(ink.bad), rgb(ink.good)].map(|w| contrast(luminance(w), ground)).into_iter().fold(f32::MAX, f32::min)
}

/// A pixel of a piece, whatever lies behind it: where it is and in which piece, how near the rim (0 in the body, 1 at the
/// rim) and how clear it is there, what of it is covered, the light on it, and where from the wallpaper is seen in it.
struct Spot {
    at: u32,
    piece: u8,
    near: f32,
    clear: f32,
    cover: f32,
    light: f32,
    pull: (f32, f32),
    /// Far enough in for words to stand on it.
    words: bool,
}

/// The pieces' shape in a window of `w`×`h` pixels, and their shadow.
fn shape(w: usize, h: usize, scale: f32, pieces: &[Piece]) -> (Vec<Spot>, Vec<f32>) {
    let mut spots = Vec::new();
    let mut shade = vec![0f32; w * h];
    for (piece, p) in pieces.iter().enumerate() {
        let (hw, hh, r) = (p.w * scale / 2., p.h * scale / 2., RADIUS.min(p.w / 2.).min(p.h / 2.) * scale);
        let (cx, cy) = (p.x * scale + hw, p.y * scale + hh);
        let room = (ROOM + DROP) * scale;
        let span = |c: f32, half: f32, most: usize| ((c - half - room).max(0.) as usize, ((c + half + room).ceil().max(0.) as usize).min(most));
        let ((x0, x1), (y0, y1)) = (span(cx, hw, w), span(cy, hh, h));
        for y in y0..y1 {
            for x in x0..x1 {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let i = y * w + x;
                // The shadow under it, gone by the window's edge.
                let far = outside(dx, dy - DROP * scale, hw, hh, r).max(0.) / ((ROOM - DROP) * scale);
                shade[i] = shade[i].max((1. - far).max(0.).powi(2));
                let d = outside(dx, dy, hw, hh, r);
                let cover = (0.5 - d).clamp(0., 1.);
                if cover <= 0. {
                    continue;
                }
                // Which way is out, from a rounder box: it turns gently along the straight sides' ends.
                let rr = (r * 1.35).min(hw).min(hh);
                let gx = outside(dx + 1., dy, hw, hh, rr) - outside(dx - 1., dy, hw, hh, rr);
                let gy = outside(dx, dy + 1., hw, hh, rr) - outside(dx, dy - 1., hw, hh, rr);
                let n = gx.hypot(gy) + 1e-5;
                let (gx, gy) = (gx / n, gy / n);
                // A round edge: it bends most at the rim.
                let near = (1. + d / (BAND * scale)).clamp(0., 1.);
                let lens = 1. - (1. - near * near).max(0.).sqrt();
                let clear = (near * 1.25 - 0.15).clamp(0., 1.).powf(1.6);
                let pull = -BEND * scale * lens;
                // Light from the upper left, leaving at the lower right.
                let px = d / scale * 1.5;
                let lit = gx * -0.62 + gy * -0.78;
                let rim = (-((px + 1.3) / 1.25).powi(2)).exp() * (lit.max(0.).powf(1.5) * 0.95 + (-lit).max(0.).powi(2) * 0.6 + 0.14);
                let inner = (-((px + 7.) / 6.).powi(2)).exp() * lit.max(0.).powi(2) * 0.10;
                spots.push(Spot { at: i as u32, piece: piece as u8, near, clear, cover, light: (rim + inner).clamp(0., 1.), pull: (gx * pull, gy * pull), words: d < -13. * scale });
            }
        }
    }
    // (In the picture's own order: it is painted in bands.)
    spots.sort_unstable_by_key(|s| s.at);
    (spots, shade)
}

/// The wallpaper, sharp and blurred: what a glass is drawn from.
struct Under {
    sharp: RgbImage,
    soft: Soft,
}

impl Under {
    fn new(sharp: RgbImage, scale: f32) -> Under {
        Under { soft: Soft::of(&sharp, BLUR * scale), sharp }
    }

    /// What is seen in a pixel that lies at (x, y) of it: each colour bent a little apart from the others.
    fn seen(&self, s: &Spot, x: f32, y: f32) -> [f32; 3] {
        let (w, h) = (self.sharp.width() as usize, self.sharp.height() as usize);
        if s.near <= 0. {
            return self.soft.all(x, y);
        }
        let raw = self.sharp.as_raw();
        let mut colour = [0f32; 3];
        for (c, to) in colour.iter_mut().enumerate() {
            let k = [1.07, 1., 0.93][c];
            let (u, v) = (x + s.pull.0 * k, y + s.pull.1 * k);
            let body = self.soft.at(u, v, c);
            *to = if s.clear > 0. { body * (1. - s.clear) + between(w, h, u, v, |i| raw[i * 3 + c] as f32 / 255.) * s.clear } else { body };
        }
        colour
    }
}

/// How a glass is tinted, dark (0) to light (1), and how strongly.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tint {
    day: f32,
    strength: f32,
}

const BASE: [f32; 2] = [0.50, 0.40];
const STEP: f32 = 0.03;
const MOST: f32 = 0.94;

impl Tint {
    fn on(&self, near: f32, p: [f32; 3]) -> [f32; 3] {
        let a = self.strength * (1. - 0.60 * near * near);
        let dark = [0.085, 0.05, 0.11];
        [0, 1, 2].map(|c| p[c] * (1. - a) + (dark[c] + (1. - dark[c]) * self.day) * a)
    }
    fn depth(&self) -> f32 {
        0.34 + (0.18 - 0.34) * self.day
    }
}

fn wants_dark(spots: &[Spot], seen: &[[f32; 3]]) -> bool {
    let (sum, n) = spots.iter().zip(seen).step_by(7).fold((0f32, 0f32), |(s, n), (_, p)| (s + p[0] * 0.3 + p[1] * 0.59 + p[2] * 0.11, n + 1.));
    sum < n * 0.55
}

/// The least contrast words have on it with this tint, by one in `every` of its pixels.
fn least(spots: &[Spot], seen: &[[f32; 3]], tint: Tint, ink: &Ink, every: usize) -> f32 {
    spots.iter().zip(seen).filter(|(s, _)| s.words).step_by(every).map(|(s, p)| words_on(tint.on(s.near, *p), ink)).fold(f32::MAX, f32::min)
}

fn ink(dark: bool) -> &'static Ink {
    if dark { &ON_DARK } else { &ON_LIGHT }
}

/// The picture of it all: BGRA with plain alpha.
fn paint(w: usize, h: usize, spots: &[Spot], shade: &[f32], seen: &[[f32; 3]], tint: Tint) -> Vec<u8> {
    let mut bgra = vec![0u8; w * h * 4];
    let depth = tint.depth();
    let part = spots.len().div_ceil(cores()).max(1);
    crate::threads::scope(|t| {
        let (mut rest, mut from) = (&mut bgra[..], 0);
        for (i, (some, seen)) in spots.chunks(part).zip(seen.chunks(part)).enumerate() {
            // (A band ends where the next one's first pixel is, the last at the picture's end.)
            let to = spots.get((i + 1) * part).map_or(w * h, |s| s.at as usize);
            let (band, after) = std::mem::take(&mut rest).split_at_mut((to - from) * 4);
            let (start, shade) = (from, &shade[from..to]);
            (rest, from) = (after, to);
            t.spawn(move || band_of(band, start, some, shade, seen, tint, depth));
        }
        // (No glass at all: only the shadow.)
        if from == 0 {
            band_of(rest, 0, &[], shade, &[], tint, depth);
        }
    });
    bgra
}

fn band_of(band: &mut [u8], start: usize, spots: &[Spot], shade: &[f32], seen: &[[f32; 3]], tint: Tint, depth: f32) {
    for (to, s) in band.chunks_exact_mut(4).zip(shade) {
        to[3] = (s * depth * 255. + 0.5) as u8;
    }
    for (s, p) in spots.iter().zip(seen) {
        let g = tint.on(s.near, *p).map(|v| v + (1. - v) * s.light);
        let i = (s.at as usize - start) * 4;
        let to = &mut band[i..i + 4];
        let under = to[3] as f32 / 255. * (1. - s.cover);
        let a = s.cover + under;
        for c in 0..3 {
            to[2 - c] = (g[c] * s.cover / a * 255. + 0.5) as u8;
        }
        to[3] = (a * 255. + 0.5) as u8;
    }
}

fn pixels(size: (f32, f32), scale: f32) -> (usize, usize) {
    ((size.0 * scale).round().max(1.) as usize, (size.1 * scale).round().max(1.) as usize)
}

/// The glass of `pieces` in a window of `size` logical pixels whose top left corner is at `at` on the desktop.
pub fn draw(behind: &Behind, at: (i32, i32), size: (f32, f32), scale: f32, pieces: &[Piece]) -> Glass {
    let (w, h) = pixels(size, scale);
    let m = (REACH * scale).ceil() as i32;
    let under = Under::new(read(behind, (at.0 - m, at.1 - m), w + 2 * m as usize, h + 2 * m as usize), scale);
    let (spots, shade) = shape(w, h, scale, pieces);
    let seen: Vec<[f32; 3]> = spots.iter().map(|s| under.seen(s, (s.at as usize % w) as f32 + 0.5 + m as f32, (s.at as usize / w) as f32 + 0.5 + m as f32)).collect();

    // A dark glass over a dark wallpaper, a light one over a light one; as strong a tint as its words need, no more.
    let dark = wants_dark(&spots, &seen);
    let mut tint = Tint { day: if dark { 0. } else { 1. }, strength: BASE[!dark as usize] };
    let mut worst = least(&spots, &seen, tint, ink(dark), 5);
    while worst < WORDS && tint.strength < MOST {
        tint.strength += STEP;
        worst = least(&spots, &seen, tint, ink(dark), 5);
    }
    Glass { w: w as u32, h: h as u32, bgra: paint(w, h, &spots, &shade, &seen, tint), dark, contrast: worst }
}

/// The same glass while it is carried across a screen: the whole wallpaper of that screen kept, so that each frame bends
/// what lies behind it there and then. Only kept as long as it moves.
pub struct Carried {
    under: Under,
    /// Its screen's corner on the desktop.
    corner: (i32, i32),
    w: usize,
    h: usize,
    spots: Vec<Spot>,
    shade: Vec<f32>,
    /// How many steps stronger than the least its tint is to be, and the tint on its way there.
    steps: u32,
    tint: Option<Tint>,
    /// Whether its words are light ones, and for how many seconds the ground has asked for the others.
    dark: bool,
    asked: f32,
    settled: bool,
}

/// How many seconds on end the ground asks for the other tone before it gets it: carried over something bright, the glass
/// doesn't flash.
const SURE: f32 = 0.4;

impl Carried {
    /// `screen`: x, y, w, h on the desktop.
    pub fn new(behind: &Behind, screen: (i32, i32, i32, i32), size: (f32, f32), scale: f32, pieces: &[Piece]) -> Carried {
        let (w, h) = pixels(size, scale);
        let (spots, shade) = shape(w, h, scale, pieces);
        Carried { under: Under::new(read(behind, (screen.0, screen.1), screen.2.max(1) as usize, screen.3.max(1) as usize), scale), corner: (screen.0, screen.1), w, h, spots, shade, steps: 0, tint: None, dark: true, asked: 0., settled: false }
    }

    /// Whether its tint is the one its ground asks for (put down, it goes on until then).
    pub fn settled(&self) -> bool {
        self.settled
    }

    /// With the window's corner at `at`, each piece `off` from its place in it (all in pixels), `dt` seconds after the last.
    pub fn draw(&mut self, at: (i32, i32), off: &[(i32, i32)], dt: f32) -> Glass {
        let (dx, dy) = ((at.0 - self.corner.0) as f32 + 0.5, (at.1 - self.corner.1) as f32 + 0.5);
        let (under, w) = (&self.under, self.w);
        let one = |s: &Spot| {
            let o = off.get(s.piece as usize).copied().unwrap_or_default();
            under.seen(s, (s.at as usize % w) as f32 + dx + o.0 as f32, (s.at as usize / w) as f32 + dy + o.1 as f32)
        };
        let part = self.spots.len().div_ceil(cores()).max(1);
        let mut seen = vec![[0f32; 3]; self.spots.len()];
        crate::threads::scope(|t| {
            for (spots, seen) in self.spots.chunks(part).zip(seen.chunks_mut(part)) {
                t.spawn(move || spots.iter().zip(seen).for_each(|(s, to)| *to = one(s)));
            }
        });
        let first = self.tint.is_none();
        let wants = wants_dark(&self.spots, &seen);
        self.asked = if wants == self.dark { 0. } else { self.asked + dt };
        if first || self.asked > SURE {
            (self.dark, self.asked) = (wants, 0.);
        }
        let dark = self.dark;
        let day = if dark { 0. } else { 1. };
        let before = self.steps;
        let to = |steps: u32| Tint { day, strength: BASE[!dark as usize] + STEP * steps as f32 };
        let worst = |steps: u32| least(&self.spots, &seen, to(steps), ink(dark), 23);
        // (One step a frame, and eased: over another part of the wallpaper it turns, it doesn't jump.)
        loop {
            if worst(self.steps) < WORDS && to(self.steps).strength < MOST {
                self.steps += 1;
            } else if self.steps > 0 && worst(self.steps - 1) >= WORDS {
                self.steps -= 1;
                break;
            } else {
                break;
            }
            if !first {
                break;
            }
        }
        let goal = to(self.steps);
        let tint = self.tint.map_or(goal, |t| {
            let part = 1. - (-15. * dt).exp();
            let near = |a: f32, b: f32| if (b - a).abs() < 0.01 { b } else { a + (b - a) * part };
            Tint { day: near(t.day, goal.day), strength: near(t.strength, goal.strength) }
        });
        self.tint = Some(tint);
        self.settled = self.asked == 0. && self.steps == before && (tint.day, tint.strength) == (goal.day, goal.strength);
        Glass { w: self.w as u32, h: self.h as u32, bgra: paint(self.w, self.h, &self.spots, &self.shade, &seen, tint), dark: tint.day < 0.5, contrast: worst(self.steps) }
    }
}

/// How many threads share a picture: half the PC's, a game may want the others.
fn cores() -> usize {
    (std::thread::available_parallelism().map_or(2, |n| n.get()) / 2).clamp(1, 6)
}

/// What is behind the widgets on the screen `screen` (x, y, w, h on the desktop) now. Asks Windows and reads files' dates:
/// off the window's thread.
#[cfg(windows)]
pub fn behind(screen: (i32, i32, i32, i32)) -> Behind {
    use windows::Win32::{
        System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::Shell::{DWPOS_CENTER, DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH, DWPOS_TILE, DesktopWallpaper, IDesktopWallpaper},
    };
    let dated = |file: PathBuf| std::fs::metadata(&file).ok().filter(|m| m.len() > 0).map(|m| (file, m.modified().ok()));
    // (A shot's own wallpaper.)
    #[cfg(feature = "shot")]
    if let Some((file, written)) = std::env::var_os("BLOXKEEP_SHOT_WALL").map(PathBuf::from).and_then(dated) {
        return Behind { file: Some(file), written, lay: Lay::Fill, colour: [0; 3], screen };
    }
    // Wallpaper Engine draws over Windows' own wallpaper, filling the screen.
    if let Some((file, written)) = crate::wallpaper_engine::shown_picture().and_then(dated) {
        return Behind { file: Some(file), written, lay: Lay::Fill, colour: [0; 3], screen };
    }
    let mut out = Behind { file: None, written: None, lay: Lay::Fill, colour: [0; 3], screen };
    // SAFETY: plain COM calls; each string Windows hands over is freed after it is read, COM let go when it was joined here.
    unsafe {
        let joined = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        if let Ok(desk) = CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL) {
            let text = |s: windows::core::PWSTR| {
                let t = s.to_string().unwrap_or_default();
                CoTaskMemFree(Some(s.0 as _));
                t
            };
            if let Ok(c) = desk.GetBackgroundColor() {
                out.colour = [c.0 as u8, (c.0 >> 8) as u8, (c.0 >> 16) as u8];
            }
            out.lay = match desk.GetPosition() {
                Ok(DWPOS_CENTER) => Lay::Center,
                Ok(DWPOS_TILE) => Lay::Tile,
                Ok(DWPOS_STRETCH) => Lay::Stretch,
                Ok(DWPOS_FIT) => Lay::Fit,
                Ok(DWPOS_SPAN) => Lay::Span,
                _ => Lay::Fill,
            };
            let count = desk.GetMonitorDevicePathCount().unwrap_or(0);
            let mut all: Option<(i32, i32, i32, i32)> = None;
            for i in 0..count {
                let Ok(id) = desk.GetMonitorDevicePathAt(i) else { continue };
                // (A screen unplugged stays in the list, without a place.)
                if let Ok(r) = desk.GetMonitorRECT(id) {
                    all = Some(all.map_or((r.left, r.top, r.right, r.bottom), |a| (a.0.min(r.left), a.1.min(r.top), a.2.max(r.right), a.3.max(r.bottom))));
                    if (r.left, r.top) == (screen.0, screen.1) {
                        let file = desk.GetWallpaper(id).map(text).unwrap_or_default();
                        if !file.is_empty() {
                            // (The picture moved or deleted since: Windows still shows its own copy.)
                            let copy = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Microsoft/Windows/Themes/TranscodedWallpaper"));
                            if let Some((file, written)) = dated(PathBuf::from(file)).or_else(|| copy.and_then(dated)) {
                                (out.file, out.written) = (Some(file), written);
                            }
                        }
                    }
                }
                text(id);
            }
            if let (Lay::Span, Some(a)) = (out.lay, all) {
                out.screen = (a.0, a.1, a.2 - a.0, a.3 - a.1);
            }
        }
        if joined {
            CoUninitialize();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: [Piece; 1] = [Piece { x: 28., y: 28., w: 356., h: 238. }];

    fn over(colour: [u8; 3]) -> Glass {
        let b = Behind { file: None, written: None, lay: Lay::Fill, colour, screen: (0, 0, 1920, 1080) };
        draw(&b, (1400, 0), (412., 294.), 1., &ONE)
    }

    #[test]
    fn words_stay_readable_on_every_plain_wallpaper() {
        for r in [0u8, 64, 128, 192, 255] {
            for g in [0u8, 64, 128, 192, 255] {
                for b in [0u8, 128, 255] {
                    let got = over([r, g, b]).contrast;
                    assert!(got >= WORDS, "{r},{g},{b}: {got}");
                }
            }
        }
    }

    #[test]
    fn dark_and_light() {
        assert!(over([10, 10, 20]).dark);
        assert!(!over([240, 240, 235]).dark);
    }

    #[test]
    fn nothing_reaches_the_windows_edge() {
        let g = over([200, 60, 40]);
        let alpha = |x: u32, y: u32| g.bgra[((y * g.w + x) * 4 + 3) as usize];
        for x in 0..g.w {
            assert!(alpha(x, 0) <= 2 && alpha(x, g.h - 1) <= 2, "row edge at {x}");
        }
        for y in 0..g.h {
            assert!(alpha(0, y) <= 2 && alpha(g.w - 1, y) <= 2, "column edge at {y}");
        }
        assert_eq!(alpha(g.w / 2, g.h / 2), 255);
    }

    #[test]
    fn carried_it_ends_as_it_is_drawn_standing() {
        // A wallpaper with something to bend: put down, nothing on the glass may change at once.
        let file = std::env::temp_dir().join(format!("bloxkeep-glass-{}.png", std::process::id()));
        image::RgbImage::from_fn(1280, 720, |x, y| image::Rgb([(x / 5) as u8, (y / 3) as u8, if (x / 40 + y / 40) % 2 == 0 { 40 } else { 90 }])).save(&file).unwrap();
        let b = Behind { file: Some(file.clone()), written: None, lay: Lay::Fill, colour: [0; 3], screen: (0, 0, 1280, 720) };
        let mut c = Carried::new(&b, b.screen, (412., 294.), 1., &ONE);
        c.draw((60, 40), &[(0, 0)], 1. / 60.);
        let mut last = c.draw((700, 300), &[(-9, 4)], 1. / 60.);
        for _ in 0..60 {
            last = c.draw((700, 300), &[(0, 0)], 1. / 60.);
        }
        let stands = draw(&b, (700, 300), (412., 294.), 1., &ONE);
        let _ = std::fs::remove_file(&file);
        assert_eq!((last.w, last.h, last.dark), (stands.w, stands.h, stands.dark));
        let most = last.bgra.iter().zip(&stands.bgra).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(most <= 6, "{most} of 255 apart");
        assert!(c.settled());
    }

    #[test]
    fn carried_over_something_bright_it_keeps_its_tone() {
        let file = std::env::temp_dir().join(format!("bloxkeep-glass-tone-{}.png", std::process::id()));
        image::RgbImage::from_fn(1280, 720, |x, _| image::Rgb(if (600..1100).contains(&x) { [250; 3] } else { [12; 3] })).save(&file).unwrap();
        let b = Behind { file: Some(file.clone()), written: None, lay: Lay::Fill, colour: [0; 3], screen: (0, 0, 1280, 720) };
        let mut c = Carried::new(&b, b.screen, (412., 294.), 1., &ONE);
        let _ = std::fs::remove_file(&file);
        assert!(c.draw((0, 0), &[(0, 0)], 1. / 60.).dark);
        assert!((0..15).all(|_| c.draw((640, 0), &[(0, 0)], 1. / 60.).dark), "it flashed");
        assert!((0..15).all(|_| c.draw((0, 0), &[(0, 0)], 1. / 60.).dark));
        assert!((0..90).map(|_| c.draw((640, 0), &[(0, 0)], 1. / 60.).dark).last() == Some(false), "it stays the wrong one");
        assert!(c.settled());
    }

    /// How long a frame takes: `cargo test --release -- --ignored --nocapture frames_carried`.
    #[test]
    #[ignore]
    fn frames_carried() {
        let b = Behind { file: None, written: None, lay: Lay::Fill, colour: [40, 80, 160], screen: (0, 0, 2560, 1440) };
        for scale in [1., 1.5] {
            let t = std::time::Instant::now();
            let mut c = Carried::new(&b, b.screen, (412., 620.), scale, &[Piece { x: 28., y: 28., w: 356., h: 564. }]);
            let made = t.elapsed();
            let t = std::time::Instant::now();
            for i in 0..50 {
                std::hint::black_box(c.draw((i * 8, 40), &[(0, 0)], 1. / 60.));
            }
            println!("scale {scale}: made in {made:?}, a frame {:?}", t.elapsed() / 50);
        }
    }

    #[test]
    fn wallpaper_lies_as_windows_lays_it() {
        // A 4:3 picture on a 16:9 screen.
        assert_eq!(laid(Lay::Fill, 400., 300., 1600., 900.), (0., -150., 1600., 1200.));
        assert_eq!(laid(Lay::Fit, 400., 300., 1600., 900.), (200., 0., 1200., 900.));
        assert_eq!(laid(Lay::Stretch, 400., 300., 1600., 900.), (0., 0., 1600., 900.));
        assert_eq!(laid(Lay::Center, 400., 300., 1600., 900.), (600., 300., 400., 300.));
    }
}
