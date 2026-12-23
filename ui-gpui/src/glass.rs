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
    for (px, py, to) in out.enumerate_pixels_mut() {
        let x = (at.0 - sx + px as i32).clamp(0, sw - 1) as f32;
        let y = (at.1 - sy + py as i32).clamp(0, sh - 1) as f32;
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
        to.0 = sum.map(|s| ((s + n2 / 2) / n2) as u8);
    }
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
    let l = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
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

/// A pixel of a piece before its tint: where it is, how near the rim (0 in the body, 1 at the rim), what of it is covered,
/// the light on it, and the wallpaper seen through it.
struct Seen {
    at: usize,
    near: f32,
    cover: f32,
    light: f32,
    /// Far enough in for words to stand on it.
    words: bool,
    colour: [f32; 3],
}

/// The glass of `pieces` in a window of `size` logical pixels whose top left corner is at `at` on the desktop.
pub fn draw(behind: &Behind, at: (i32, i32), size: (f32, f32), scale: f32, pieces: &[Piece]) -> Glass {
    let (w, h) = ((size.0 * scale).round().max(1.) as usize, (size.1 * scale).round().max(1.) as usize);
    let m = (REACH * scale).ceil() as i32;
    let around = read(behind, (at.0 - m, at.1 - m), w + 2 * m as usize, h + 2 * m as usize);
    let soft = Soft::of(&around, BLUR * scale);
    let (aw, ah) = (around.width() as usize, around.height() as usize);
    let raw = around.as_raw();
    let m = m as f32;

    let mut seen: Vec<Seen> = Vec::new();
    let mut shade = vec![0f32; w * h];
    for p in pieces {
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
                // A round edge: it bends most at the rim, each colour a little apart there.
                let near = (1. + d / (BAND * scale)).clamp(0., 1.);
                let lens = 1. - (1. - near * near).max(0.).sqrt();
                let clear = (near * 1.25 - 0.15).clamp(0., 1.).powf(1.6);
                let mut colour = [0f32; 3];
                for (c, to) in colour.iter_mut().enumerate() {
                    let pull = -BEND * scale * lens * [1.07, 1., 0.93][c];
                    let (u, v) = (x as f32 + 0.5 + m + gx * pull, y as f32 + 0.5 + m + gy * pull);
                    let body = soft.at(u, v, c);
                    *to = if clear > 0. { body * (1. - clear) + between(aw, ah, u, v, |i| raw[i * 3 + c] as f32 / 255.) * clear } else { body };
                }
                // Light from the upper left, leaving at the lower right.
                let px = d / scale * 1.5;
                let lit = gx * -0.62 + gy * -0.78;
                let rim = (-((px + 1.3) / 1.25).powi(2)).exp() * (lit.max(0.).powf(1.5) * 0.95 + (-lit).max(0.).powi(2) * 0.6 + 0.14);
                let inner = (-((px + 7.) / 6.).powi(2)).exp() * lit.max(0.).powi(2) * 0.10;
                seen.push(Seen { at: i, near, cover, light: (rim + inner).clamp(0., 1.), words: d < -13. * scale, colour });
            }
        }
    }

    // A dark glass over a dark wallpaper, a light one over a light one; as strong a tint as its words need, no more.
    let (sum, n) = seen.iter().step_by(7).fold((0f32, 0f32), |(s, n), p| (s + p.colour[0] * 0.3 + p.colour[1] * 0.59 + p.colour[2] * 0.11, n + 1.));
    let dark = sum < n * 0.55;
    let (ink, tint, base, edge) = if dark { (&ON_DARK, [0.085, 0.05, 0.11], 0.50, 0.60) } else { (&ON_LIGHT, [1., 1., 1.], 0.40, 0.60) };
    let tinted = |p: &Seen, strength: f32| {
        let a = strength * (1. - edge * p.near * p.near);
        [0, 1, 2].map(|c| p.colour[c] * (1. - a) + tint[c] * a)
    };
    let least = |strength: f32| seen.iter().filter(|p| p.words).step_by(5).map(|p| words_on(tinted(p, strength), ink)).fold(f32::MAX, f32::min);
    let mut strength = base;
    let mut worst = least(strength);
    while worst < WORDS && strength < 0.94 {
        strength += 0.03;
        worst = least(strength);
    }

    let mut bgra = vec![0u8; w * h * 4];
    let depth = if dark { 0.34 } else { 0.18 };
    for (to, s) in bgra.chunks_exact_mut(4).zip(&shade) {
        to[3] = (s * depth * 255. + 0.5) as u8;
    }
    for p in &seen {
        let g = tinted(p, strength).map(|v| v + (1. - v) * p.light);
        let to = &mut bgra[p.at * 4..p.at * 4 + 4];
        let under = to[3] as f32 / 255. * (1. - p.cover);
        let a = p.cover + under;
        for c in 0..3 {
            to[2 - c] = (g[c] * p.cover / a * 255. + 0.5).clamp(0., 255.) as u8;
        }
        to[3] = (a * 255. + 0.5) as u8;
    }
    Glass { w: w as u32, h: h as u32, bgra, dark, contrast: worst }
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
    fn wallpaper_lies_as_windows_lays_it() {
        // A 4:3 picture on a 16:9 screen.
        assert_eq!(laid(Lay::Fill, 400., 300., 1600., 900.), (0., -150., 1600., 1200.));
        assert_eq!(laid(Lay::Fit, 400., 300., 1600., 900.), (200., 0., 1200., 900.));
        assert_eq!(laid(Lay::Stretch, 400., 300., 1600., 900.), (0., 0., 1600., 900.));
        assert_eq!(laid(Lay::Center, 400., 300., 1600., 900.), (600., 300., 400., 300.));
    }
}
