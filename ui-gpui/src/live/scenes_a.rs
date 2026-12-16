//! What moves over the redrawn theme pictures, batch A (sunset, aurora, city, space, moon, mist): drawn from the time
//! alone, in the picture's 1600 × 1000 space scaled by `k` (the pen's origin at the picture's corner), the still
//! picture being the theme's scene-*.svg. Ported call for call from the design script scenes_a.py.
//! Needs from scenes.rs, made `pub(super)` there: `birds`.
use std::f32::consts::PI;

use crate::pages::deco::{
    Pen,
    art::{P, fall, h, rotp},
};

/// The redrawn pictures that move.
pub(super) const IDS: [&str; 6] = ["sunset", "aurora", "city", "space", "moon", "mist"];

pub(super) fn of(id: &str) -> Option<super::scenes::Move> {
    Some(match id {
        "sunset" => sunset,
        "aurora" => aurora,
        "city" => city,
        "space" => space,
        "moon" => moon,
        "mist" => mist,
        _ => return None,
    })
}

// ───────────────────────── shared helpers ─────────────────────────

/// The colour `u` of the way from `a` to `b` (rounding halves to even, as Python's `round`).
fn mix(a: u32, b: u32, u: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        (x + (y - x) * u).round_ties_even() as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

/// Stars that brighten and fade, fainter toward `y1`.
fn twinkles(p: &mut Pen, t: f32, w: f32, y1: f32, n: u32, seed: u32, k: f32, hex: u32, amax: f32) {
    for i in 0..n {
        let fi = i as f32;
        let (x, y) = (h(seed + i) * w, h(seed + i + 41) * y1);
        let a = amax * (0.2 + 0.8 * (t * (0.5 + h(seed + i + 83) * 1.1) + fi * 2.3).sin().max(0.)) * (1. - 0.5 * y / y1);
        p.dot(x, y, (0.9 + 1.3 * h(seed + i + 127)) * k, hex, a);
    }
}

/// Short strokes on water that swell and fade, gathered under the light at `cx`.
fn glints(p: &mut Pen, t: f32, n: u32, x0: f32, x1: f32, y0: f32, y1: f32, cx: f32, spread: f32, k: f32, hex: u32, amax: f32, seed: u32) {
    for i in 0..n {
        let fi = i as f32;
        let y = y0 + (y1 - y0) * h(i + seed).powf(1.5);
        let sp = spread * (0.25 + 0.75 * (y - y0) / (y1 - y0).max(1.));
        let x = if i % 3 != 0 { cx + (h(i + seed + 50) - 0.5) * 2. * sp } else { x0 + (x1 - x0) * h(i + seed + 90) };
        let near = (-((x - cx) / sp.max(1.)).powi(2)).exp();
        let a = (t * (0.7 + h(i + seed + 20)) + fi * 2.1).sin().max(0.) * amax * (0.25 + 0.75 * near);
        let ln = (8. + 24. * h(i + seed + 30)) * k * (0.6 + 0.8 * (y - y0) / (y1 - y0).max(1.));
        p.pill(x + (t * 0.3 + fi).sin() * 6. * k, y, ln, 2. * k, hex, a);
    }
}

/// A long dusk cloud: a soft body, its underside lit by the low sun.
fn stratus(p: &mut Pen, x: f32, y: f32, l: f32, k: f32, body: u32, rim: u32, a: f32) {
    p.pill(x, y, l, 18. * k, body, a);
    for (bx, br) in [(-0.22, 0.07), (0.0, 0.1), (0.2, 0.075)] {
        p.dot(x + bx * l, y - br * l * 0.55, br * l, body, a);
    }
    p.pill(x + l * 0.04, y + 7. * k, l * 0.8, 5. * k, rim, a);
}

// ───────────────────────── Sunset ─────────────────────────

const SU_SUN: (f32, f32) = (0.57, 0.60);
/// The far shore: where the lake's water begins.
const SU_SEA: f32 = 0.73;

fn sunset(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    twinkles(p, t, w, hgt * 0.3, 26, 7, k, 0xf6f2e4, 0.7);
    for i in 0..5u32 {
        let fi = i as f32;
        let l = (150. + 150. * h(i + 60)) * k;
        let x = (h(i + 61) * (w + l) + t * (3. + 2.5 * h(i + 62)) * k).rem_euclid(w + l) - l / 2.;
        let y = hgt * (0.12 + 0.075 * fi);
        let warm = fi / 4.;
        stratus(p, x, y, l, k, mix(0x5c2c5e, 0xa85068, warm), mix(0xc87080, 0xf5a87c, warm), 0.75);
    }
    super::scenes::birds(p, t * 0.5, w * 0.30, hgt * 0.36, 4, 8. * k, 0x2a1536, 0.7, 21);
}

/// What lights a picture's water, drawn over its moving rows (water.rs), or over the still water.
pub(super) fn on_water(id: &str) -> Option<super::scenes::Move> {
    match id {
        "sunset" => Some(sunset_light),
        _ => None,
    }
}

/// The low sun's glitter on the lake: specks catching it for a moment each, in a path under the sun that widens toward
/// us, crowded far away and fewer near. Each lights up, fades and comes back elsewhere; far ones short and thin,
/// near ones longer (seen across the water, each speck is a ripple's lit face, wider than tall).
fn sunset_light(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    // The water from the far shore (picture y 730) to the nearest seen (958).
    let (sx, far, near) = (w * SU_SUN.0, hgt * SU_SEA, hgt * 0.958);
    for i in 0..90u32 {
        let fi = i as f32;
        let life = 0.45 + 0.9 * h(i + 700);
        let u = t / life + h(i + 701);
        let (round, ph) = (u.floor() as u32, u.fract());
        let r = |n: u32| h(i.wrapping_mul(131).wrapping_add(round.wrapping_mul(7919)).wrapping_add(n));
        let v = r(3).powf(1.7);
        let y = far + (near - far) * v;
        let half = (12. + 150. * v) * k;
        let x = sx + (r(5) + r(7) - 1.) * half;
        let middle = 1. - ((x - sx) / half).abs();
        let a = (ph * PI).sin().powi(2) * (0.35 + 0.65 * middle) * (0.55 + 0.45 * (fi * 1.7 + t * 0.3).sin().abs());
        let len = (1.6 + 10. * v) * (0.5 + r(9)) * k;
        p.pill(x, y, len, (0.9 + 1.1 * v) * k, if r(11) < 0.3 { 0xfff6e2 } else { 0xffdcae }, 0.9 * a);
    }
}

// ───────────────────────── Aurora ─────────────────────────

const AU_SEA: f32 = 0.70;

/// The foot of the aurora's curtain at `x`.
fn au_curve(x: f32, w: f32, hgt: f32, ph: f32, j: f32) -> f32 {
    let u = x / w;
    hgt * (0.33 + 0.06 * (u * 4.2 + 1.1 + ph + j).sin() + 0.03 * (u * 9.7 + 2.3 + ph * 1.6).sin())
}

fn aurora(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let sea = hgt * AU_SEA;
    let ph = (t * 0.11).sin() * 0.6 + t * 0.05;
    twinkles(p, t, w, hgt * 0.55, 30, 5, k, 0xf6f2e4, 0.8);
    // The moving bright foot of the curtain.
    let foot: Vec<P> = (-1..50)
        .map(|i| {
            let x = w * i as f32 / 48.;
            (x, au_curve(x, w, hgt, ph, 0.))
        })
        .collect();
    p.line(&foot, 2.5 * k, 0xbdf0cf, 0.16);
    let lifted: Vec<P> = foot.iter().map(|&(x, y)| (x, y - 6. * k)).collect();
    p.line(&lifted, 12. * k, 0x6cc897, 0.06);
    // Rays: thin columns rising from the foot, drifting along it, brightening and fading.
    for i in 0..40u32 {
        let fi = i as f32;
        let dir = if i % 2 != 0 { 1. } else { -1. };
        let x = (h(i + 300) * w + t * (6. + 10. * h(i + 301)) * k * dir).rem_euclid(w + 40. * k) - 20. * k;
        let yb = au_curve(x, w, hgt, ph, 0.);
        let ln = (120. + 220. * h(i + 302)) * k;
        let a = (0.08 + 0.14 * h(i + 303)) * (0.35 + 0.65 * (t * (0.35 + 0.4 * h(i + 304)) + fi * 1.7).sin().max(0.));
        let wd = (3. + 7. * h(i + 305)) * k;
        p.grad(x - wd / 2., yb - ln, wd, ln + 6. * k, 180., (0x6cc897, 0.), (0x8fdcb0, a));
    }
    // Small ripples catching the light.
    glints(p, t, 30, w * 0.2, w * 0.8, sea + 6. * k, hgt * 0.98, w * 0.5, 360. * k, k, 0x9fe0c0, 0.35, 100);
    let u = (t * 0.035).rem_euclid(1.5);
    if u < 0.1 {
        let (sx, sy) = (w * (0.15 + 0.6 * h((t * 0.035) as u32 + 9)), hgt * 0.06);
        let v = u / 0.1;
        p.line(&[(sx + v * 260. * k, sy + v * 90. * k), (sx + v * 260. * k - 70. * k, sy + v * 90. * k - 24. * k)], 1.6 * k, 0xf4f1e6, 0.8 * (1. - v));
    }
}

// ───────────────────────── City at night ─────────────────────────

const CI_SEA: f32 = 0.80;
const CI_ROWS: [u32; 3] = [0x2a2c58, 0x1a1b3e, 0x0f1028];

/// The buildings of one row: (x, width, top y, kind). Stateless, so still and move agree.
fn ci_blocks(w: f32, hgt: f32, k: f32, li: u32) -> Vec<(f32, f32, f32, u32)> {
    let base = hgt * CI_SEA;
    let mut out = Vec::new();
    if k <= 0. {
        return out; // no width to step by
    }
    let (lo, hi, wlo, whi) = match li {
        0 => (120., 330., 50., 110.),
        1 => (150., 430., 55., 120.),
        _ => (110., 470., 70., 150.),
    };
    let mut x = -30. * k;
    let mut i = 0u32;
    while x < w + 30. * k {
        let s = li * 1000 + i;
        let wd = (wlo + (whi - wlo) * h(s + 1)) * k;
        let mut tall = h(s + 2).powf(1.4);
        let mid = (x + wd / 2.) / w;
        if li == 2 && 0.42 < mid && mid < 0.58 {
            tall *= 0.35; // leave the moon a gap
        }
        out.push((x, wd, base - (lo + (hi - lo) * tall) * k, (h(s + 3) * 5.) as u32));
        x += wd + (2. + 14. * h(s + 4)) * k * if li == 2 { 1. } else { 0. };
        i += 1;
    }
    out
}

/// Window cells: (x, y, cw, ch, hash) for rows 1 and 2.
fn ci_windows(w: f32, hgt: f32, k: f32, li: u32) -> Vec<(f32, f32, f32, f32, f32)> {
    let mut out = Vec::new();
    for (bi, (x, wd, top, _kind)) in ci_blocks(w, hgt, k, li).into_iter().enumerate() {
        let (cw, ch) = if li == 1 { (5. * k, 8. * k) } else { (7. * k, 10. * k) };
        let (gx, gy) = if li == 1 { (12. * k, 17. * k) } else { (15. * k, 21. * k) };
        let ncol = ((wd - 10. * k) / gx) as u32;
        let nrow = ((hgt * CI_SEA - top - 30. * k) / gy) as u32;
        let x0 = x + (wd - (ncol as f32 - 1.) * gx) / 2.;
        for c in 0..ncol {
            for r in 0..nrow {
                out.push((x0 + c as f32 * gx, top + 22. * k + r as f32 * gy, cw, ch, h(li * 77777 + bi as u32 * 911 + c * 37 + r)));
            }
        }
    }
    out
}

/// The design's `int(u*1e6)` for a window's hash `u`, worked in f64 as Python has it (the hash's own 24-bit integer
/// recovered from the f32 first), so each window keeps the design's blink seed.
fn win_seed(u: f32) -> u32 {
    let m = (u as f64 * 16_777_215.).round();
    (m / 16_777_215. * 1e6) as u32
}

fn city(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let sea = hgt * CI_SEA;
    twinkles(p, t, w, hgt * 0.4, 18, 61, k, 0xf6f2e4, 0.6);
    // Windows: a few of the lit ones go dark for a while, a few dark ones light up.
    for li in [1u32, 2] {
        for (x, y, cw, ch, u) in ci_windows(w, hgt, k, li) {
            if u < 0.16 {
                if (t * 0.13 * (0.6 + h(win_seed(u) + 3)) + u * 900.).sin() > 0.93 {
                    p.rect(x - cw / 2., y, cw, ch, CI_ROWS[li as usize], 1.);
                }
            } else if u < 0.21 && (t * 0.11 * (0.6 + h(win_seed(u) + 5)) + u * 700.).sin() > 0.55 {
                p.rect(x - cw / 2., y, cw, ch, if u < 0.195 { 0xffd58a } else { 0xcfdcff }, if li == 2 { 0.85 } else { 0.6 });
            }
        }
    }
    // Red warning lights on the tallest towers.
    let mut tall = ci_blocks(w, hgt, k, 2);
    tall.sort_by(|a, b| a.2.total_cmp(&b.2));
    for (j, &(x, wd, top, kind)) in tall.iter().take(3).enumerate() {
        let up = match kind {
            0 => 80.,
            2 => 60.,
            1 => wd * 0.45,
            _ => 0.,
        };
        let y = top - up * k;
        let b = (t * 2.0 + j as f32 * 2.1).sin().max(0.).powi(4);
        let lx = x + wd * if kind != 1 { 0.5 } else { 0.95 };
        p.glow(lx, y, 14. * k, 0xff5a4a, 0.5 * b);
        p.dot(lx, y, 2.4 * k, 0xff6a5a, 0.3 + 0.7 * b);
    }
    // A plane, high and slow.
    let u = (t * 0.012).rem_euclid(1.6);
    if u < 1.0 {
        let (px, py) = (-40. * k + (w + 80. * k) * u, hgt * (0.12 + 0.04 * u));
        p.dot(px, py, 1.8 * k, 0xe8ecff, 0.8);
        p.dot(px - 6. * k, py, 1.6 * k, 0xff5a4a, (t * 5.).sin().max(0.).powi(6));
    }
    glints(p, t, 40, 0., w, sea + 12. * k, hgt * 0.99, w * 0.5, 160. * k, k, 0xf2e2b8, 0.5, 600);
}

// ───────────────────────── Deep space ─────────────────────────

const SP_P: (f32, f32, f32) = (0.70, 0.58, 150.);
const SP_SQ: f32 = 0.30;
const SP_ROT: f32 = -0.32;

/// The dark part of a lit sphere: the far half rim and back along the terminator (s: -1 crescent .. 1 none).
fn terminator(cx: f32, cy: f32, r: f32, ang: f32, s: f32, n: usize) -> Vec<P> {
    let nf = n as f32;
    let mut pts: Vec<P> = (0..=n)
        .map(|i| {
            let a = -PI / 2. + PI * i as f32 / nf;
            (r * a.cos(), r * a.sin())
        })
        .collect();
    pts.extend((1..n).map(|i| {
        let a = PI / 2. - PI * i as f32 / nf;
        (s * r * a.cos(), r * a.sin())
    }));
    rotp(&pts, ang, 0., 0.).into_iter().map(|(x, y)| (cx + x, cy + y)).collect()
}

fn space(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    twinkles(p, t, w, hgt, 70, 71, k, 0xf6f2e4, 0.9);
    let (cx, cy, r) = (w * SP_P.0, hgt * SP_P.1, SP_P.2 * k);
    // A small moon on a slow orbit in the ring plane; hidden while it is behind the planet.
    let a = t * 0.045 + 1.0;
    let (ox, oy) = (a.cos() * r * 2.7, a.sin() * r * 2.7 * SP_SQ);
    let (mut mx, mut my) = rotp(&[(ox, oy)], SP_ROT, 0., 0.)[0];
    mx += cx;
    my += cy;
    let behind = a.sin() < 0.;
    if !(behind && (mx - cx).hypot(my - cy) < r + 14. * k) {
        let mr = 14. * k;
        p.dot(mx, my, mr, 0xb8b0a8, 1.);
        p.shape(&terminator(mx, my, mr, 0.55, 0.1, 20), 0x15100f, 0.85);
    }
    // A comet, now and then, far off.
    let u = (t * 0.02).rem_euclid(2.0);
    if u < 1.0 {
        let (x, y) = (w * (0.05 + 0.4 * u), hgt * (0.12 + 0.1 * u));
        let fade = (u * PI).sin();
        for (n, (ln, a)) in [(120., 0.12), (70., 0.2), (30., 0.35)].into_iter().enumerate() {
            p.line(&[(x, y), (x - ln * k, y - ln * 0.24 * k)], (2.6 - n as f32 * 0.6) * k, 0xdfe6f2, a * fade);
        }
        p.dot(x, y, 2.2 * k, 0xf2f6ff, 0.9 * fade);
    }
}

// ───────────────────────── The moon ─────────────────────────

const MO_E: (f32, f32, f32) = (0.72, 0.26, 92.);

fn moon(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    twinkles(p, t, w, hgt * 0.6, 50, 91, k, 0xf6f2e4, 0.8);
    let (ex, ey, er) = (w * MO_E.0, hgt * MO_E.1, MO_E.2 * k);
    // Weather on earth: a few cloud streaks sliding east, fading at the rim and into the night side.
    for i in 0..6u32 {
        let cy = (h(i + 20) - 0.5) * 1.5;
        let half = (1. - cy * cy).max(0.).sqrt();
        let u = (h(i + 21) + t * 0.006 * (0.7 + 0.6 * h(i + 22))).rem_euclid(1.0) * 2. - 1.;
        let x = u * half * 0.85;
        let fade = (1. - u.abs()).powf(0.7) * ((0.55 - x) * 2.).min(1.).max(0.);
        let l = er * half * (0.25 + 0.3 * h(i + 23)) * (1. - 0.6 * u.abs());
        p.pill(ex + x * er, ey + cy * er, l, 3.5 * k, 0xf2f6ff, 0.4 * fade);
    }
    // A satellite crossing, its light pulsing.
    let u = (t * 0.018).rem_euclid(1.4);
    if u < 1.0 {
        let (sx, sy) = (w * (-0.02 + 1.04 * u), hgt * (0.42 - 0.22 * u));
        p.dot(sx, sy, 1.8 * k, 0xe8ecf4, 0.9);
        p.dot(sx, sy, 1.4 * k, 0xff6050, (t * 4.).sin().max(0.).powi(8));
    }
    // The lander's beacon.
    let (lx, lb) = (w * 0.24, hgt * 0.80);
    let b = (t * 1.6).sin().max(0.).powi(6);
    p.glow(lx + 0.1 * 70. * k, lb - 1.6 * 70. * k, 12. * k, 0x9ae0ff, 0.6 * b);
    p.dot(lx + 0.1 * 70. * k, lb - 1.6 * 70. * k, 2.2 * k, 0xcff2ff, 0.4 + 0.6 * b);
}

// ───────────────────────── Misty pine forest ─────────────────────────

fn mist(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    // Banks of mist sliding through the rows, each at its own pace.
    for (b, (yb, sp, a)) in [(0.47, 5., 0.32), (0.57, -4., 0.30), (0.66, 7., 0.28), (0.77, -6., 0.24)].into_iter().enumerate() {
        let b = b as u32;
        for i in 0..8u32 {
            let fi = i as f32;
            let r = (150. + 90. * h(b * 20 + i)) * k;
            let x = (h(b * 20 + i + 7) * w * 1.6 + t * sp * k * (0.8 + 0.4 * h(b * 20 + i + 9))).rem_euclid(w + 2. * r * 1.2) - r * 1.2;
            let y = hgt * yb + (h(b * 20 + i + 11) - 0.5) * 50. * k + (t * 0.2 + fi).sin() * 6. * k;
            p.glow(x, y, r, 0xeef2ec, a);
        }
    }
    super::scenes::birds(p, t * 0.45, w * 0.55, hgt * 0.2, 4, 9. * k, 0x4c6a60, 0.6, 31);
    // Motes in the low sunlight drifting down.
    for i in 0..14u32 {
        let fi = i as f32;
        let (mut x, y) = fall(i, t, w * 0.5, hgt * 0.7, 8. * k, 0.6, 10. * k);
        x += w * 0.08 + (t * 0.6 + fi).sin() * 14. * k;
        p.dot(x, y + hgt * 0.1, 1.6 * k, 0xfbf8ee, 0.35 * (t * 0.5 + fi * 1.3).sin().max(0.));
    }
}
