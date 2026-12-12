//! What moves over the redrawn theme pictures, batch F (music, garden, skies, candies): drawn from the time alone, in
//! the picture's 1600 × 1000 space scaled by `k`, over the theme's scene-*.svg. Ported one call for one call from the
//! design script's `<id>_move` functions (scenes_f.py, where `sky` is skies and `candy` is candies).
use std::f32::consts::{PI, TAU};

use crate::pages::deco::{
    Pen,
    art::{P, arc, ell, fall, h, hill_y, lerp, quad, rotp},
};

use super::scenes::{birds, cloud_soft};

/// The redrawn pictures of batch F that move.
pub(super) const IDS: [&str; 5] = ["music", "garden", "skies", "candies", "pixelocean"];

pub(super) fn of(id: &str) -> Option<super::scenes::Move> {
    Some(match id {
        "music" => music,
        "garden" => garden,
        "skies" => skies,
        "candies" => candies,
        "pixelocean" => pixelocean,
        _ => return None,
    })
}

/// A colour mixed toward another, `u` of the way (the design script's `mix`, rounding half to even like Python).
fn mix(a: u32, b: u32, u: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xff) as f32, ((b >> s) & 0xff) as f32);
        ((x + (y - x) * u).round_ties_even() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// A falling petal: a four-pointed leaf shape turned by `rot` (scenes_d's).
fn petal_shape(x: f32, y: f32, s: f32, rot: f32) -> [P; 4] {
    [
        (x + rot.cos() * s, y + rot.sin() * s),
        (x + (rot + 2.2).cos() * s * 0.5, y + (rot + 2.2).sin() * s * 0.5),
        (x - rot.cos() * s * 0.7, y - rot.sin() * s * 0.7),
        (x + (rot - 2.2).cos() * s * 0.5, y + (rot - 2.2).sin() * s * 0.5),
    ]
}

/// A diamond kite on its string from the child's hand, its tail of bows waving (scenes_d's).
fn kite(p: &mut Pen, t: f32, i: u32, w: f32, hgt: f32, k: f32, kx: f32, ky: f32, ca: u32, cb: u32, ax: f32, ay: f32) {
    let fi = i as f32;
    let x = w * kx + (t * 0.37 + fi * 1.9).sin() * 34. * k + (t * 0.9 + fi).sin() * 8. * k;
    let y = hgt * ky + (t * 0.51 + fi * 1.3).sin() * 20. * k;
    let ang = (t * 0.7 + fi * 2.3).sin() * 0.16 + 0.08;
    let s = (44. + 12. * h(i + 3)) * k * if i < 4 { 1.0 } else { 0.8 };
    let hand = if ay < 1.0 {
        (w * ax + 14. * k * (0.6 + 0.5 * (ay - 0.78) / 0.1), hgt * ay - 55. * k * (0.6 + 0.5 * (ay - 0.78) / 0.1))
    } else {
        (w * ax, hgt * ay)
    };
    let tie = rotp(&[(x, y + s * 0.15)], ang, x, y)[0];
    let mid = lerp(hand, tie, 0.5);
    let mut string = vec![hand];
    string.extend(quad(hand, (mid.0 + 20. * k, mid.1 + 60. * k + (t * 0.6 + fi).sin() * 10. * k), tie, 14));
    p.line(&string, 1.3 * k, 0x4a5a5a, 0.5);
    let body = rotp(&[(x, y - s), (x + s * 0.68, y - s * 0.28), (x, y + s * 1.05), (x - s * 0.68, y - s * 0.28)], ang, x, y);
    let &[top, rt, bot, lt] = body.as_slice() else {
        return;
    };
    p.shape(&[top, rt, bot], cb, 1.);
    p.shape(&[top, bot, lt], ca, 1.);
    p.shape(&[top, lerp(lt, rt, 0.5), lt], mix(ca, 0x000000, 0.12), 1.);
    p.line(&[top, bot], 2. * k, 0x5a3a2a, 0.6);
    p.line(&[lt, rt], 2. * k, 0x5a3a2a, 0.6);
    let mut tail = vec![bot];
    for j in 1..11 {
        let fj = j as f32;
        tail.push((bot.0 + (t * 2.2 + fi - fj * 0.55).sin() * fj * 2.4 * k - fj * 3. * k, bot.1 + fj * 13. * k));
    }
    p.line(&tail, 1.6 * k, 0x5a4a4a, 0.6);
    for j in [3, 6, 9] {
        let (bx, by) = tail[j];
        p.shape(&[(bx - 8. * k, by - 5. * k), (bx, by), (bx - 8. * k, by + 5. * k)], ca, 0.95);
        p.shape(&[(bx + 8. * k, by - 5. * k), (bx, by), (bx + 8. * k, by + 5. * k)], cb, 0.95);
    }
}

// ───────────────────────── Music: a listening room at night ─────────────────────────

/// The window's inner edges: x0, y0, x1, y1.
const MU_WIN: (f32, f32, f32, f32) = (0.08, 0.10, 0.535, 0.64);
/// The middle of the lamp's shade.
const MU_LAMP: (f32, f32) = (0.615, 0.585);
/// The platter's middle.
const MU_REC: (f32, f32) = (0.745, 0.699);

/// The city's roofs seen through the window, row `li` (0 far .. 2 near): (x0, x1, top), already cut to the window.
fn mu_blocks(w: f32, hgt: f32, k: f32, li: u32) -> Vec<(f32, f32, f32)> {
    let (x0, x1, y1) = (w * MU_WIN.0, w * MU_WIN.2, hgt * MU_WIN.3);
    let mut out = Vec::new();
    let mut x = x0 - 30. * k;
    let mut j = 0u32;
    let (lo, hi, bw) = [(150., 290., 46.), (90., 200., 58.), (36., 110., 72.)][li as usize];
    while x < x1 {
        let wd = (bw * (0.6 + 0.8 * h(li * 97 + j))) * k;
        let top = y1 - (lo + (hi - lo) * h(li * 53 + j + 7).powf(1.4)) * k;
        out.push((x0.max(x), x1.min(x + wd), top));
        x += wd + (4. + 10. * h(li * 31 + j)) * k * if li < 2 { 1. } else { 0. };
        j += 1;
    }
    out
}

/// Lit windows on row `li` (1 or 2): (x, y, ww, wh), a stable list.
fn mu_windows(w: f32, hgt: f32, k: f32, li: u32) -> Vec<(f32, f32, f32, f32)> {
    let mut out = Vec::new();
    for (j, (a, b, top)) in mu_blocks(w, hgt, k, li).into_iter().enumerate() {
        let j = j as u32;
        let cols = (((b - a) / (14. * k)) as i32 - 1).max(1) as u32;
        for r in 0..6u32 {
            for c in 0..cols {
                if h(li * 1000 + j * 40 + r * 7 + c) < [0.30, 0.22][li as usize - 1] {
                    let (x, y) = (a + 8. * k + c as f32 * 14. * k, top + 10. * k + r as f32 * 18. * k);
                    if x + 6. * k < b && y + 9. * k < hgt * MU_WIN.3 {
                        out.push((x, y, 6. * k, 9. * k));
                    }
                }
            }
        }
    }
    out
}

/// A music note: an oval head, a stem, a flag (kind 0) or a beamed pair (kind 1).
fn note_shape(p: &mut Pen, x: f32, y: f32, s: f32, hex: u32, a: f32, kind: u32) {
    p.shape(&ell(x, y, 0.34 * s, 0.24 * s, 14, -0.45), hex, a);
    p.line(&[(x + 0.3 * s, y - 0.08 * s), (x + 0.3 * s, y - 1.15 * s)], 0.09 * s, hex, a);
    if kind == 0 {
        let mut flag = vec![(x + 0.26 * s, y - 1.18 * s)];
        flag.extend(quad((x + 0.26 * s, y - 1.18 * s), (x + 0.75 * s, y - 0.95 * s), (x + 0.62 * s, y - 0.45 * s), 5));
        flag.push((x + 0.6 * s, y - 0.62 * s));
        flag.extend(quad((x + 0.6 * s, y - 0.62 * s), (x + 0.55 * s, y - 0.85 * s), (x + 0.3 * s, y - 0.92 * s), 4));
        p.shape(&flag, hex, a);
    } else {
        let x2 = x + 0.9 * s;
        p.shape(&ell(x2, y - 0.12 * s, 0.34 * s, 0.24 * s, 14, -0.45), hex, a);
        p.line(&[(x2 + 0.3 * s, y - 0.2 * s), (x2 + 0.3 * s, y - 1.27 * s)], 0.09 * s, hex, a);
        p.shape(&[(x + 0.25 * s, y - 1.17 * s), (x2 + 0.35 * s, y - 1.3 * s), (x2 + 0.35 * s, y - 1.1 * s), (x + 0.25 * s, y - 0.97 * s)], hex, a);
    }
}

fn music(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let (lx, ly) = (w * MU_LAMP.0, hgt * MU_LAMP.1);
    // Two searchlights over the city, slow and faint.
    for (i, (bx, by, c)) in [(0.21f32, 0.47f32, 0xffd9a0u32), (0.41, 0.49, 0xf2b0b8)].into_iter().enumerate() {
        let ang = -PI / 2. + (t * 0.23 + i as f32 * 2.4).sin() * 0.32;
        p.ray(w * bx, hgt * by, ang, hgt * 0.34, 0.06, c, 0.05);
        p.ray(w * bx, hgt * by, ang, hgt * 0.30, 0.025, c, 0.05);
    }
    // A few windows in the city switching on and off.
    let wins = mu_windows(w, hgt, k, 2);
    if !wins.is_empty() {
        for i in 0..10u32 {
            let (x, y, ww, wh) = wins[((h(i + 500) * wins.len() as f32) as usize).min(wins.len() - 1)];
            let a = (t * 0.25 + i as f32 * 2.3).sin().max(0.);
            p.rect(x, y, ww, wh, 0x1b1636, a);
        }
    }
    // The lamp breathes a little.
    p.glow(lx, ly, 200. * k, 0xffc27a, 0.08 + 0.04 * (t * 0.9).sin());
    // The record turning: two sheen arcs and the label's mark go round the ellipse.
    let (rx, ry) = (w * MU_REC.0, hgt * MU_REC.1 - 2. * k);
    let a0 = t * 3.5;
    for d in [0.0, PI] {
        let pts: Vec<P> = (0..9)
            .map(|i| {
                let a = a0 + d + i as f32 * 0.08;
                (rx + a.cos() * 70. * k, ry + a.sin() * 9. * k)
            })
            .collect();
        p.line(&pts, 3. * k, 0xffffff, 0.18);
        let pts: Vec<P> = (0..7)
            .map(|i| {
                let a = a0 + d + 0.3 + i as f32 * 0.08;
                (rx + a.cos() * 50. * k, ry + a.sin() * 6.5 * k)
            })
            .collect();
        p.line(&pts, 2. * k, 0xffffff, 0.10);
    }
    p.dot(rx + (a0 * 1.0).cos() * 15. * k, ry + a0.sin() * 2. * k, 2.6 * k, 0xffe0b0, 1.);
    // The equaliser on the amplifier's display.
    let ax0 = w * 0.58 + 396. * k;
    let (dx0, dy1) = (ax0 + 18. * k, hgt * 0.74 + 66. * k);
    for i in 0..16u32 {
        let fi = i as f32;
        let lv = (t * (1.6 + h(i + 700) * 1.8) + fi * 0.9).sin().abs() * (0.45 + 0.55 * (t * 0.4 + fi * 0.35).sin().abs());
        let hh = (4. + 28. * lv) * k;
        p.rect(dx0 + fi * 7.2 * k, dy1 - hh, 5. * k, hh, if lv < 0.8 { 0xf2a65a } else { 0xffd9a0 }, 0.85);
    }
    // The speaker's cone pushes.
    let (sx, cy) = ((w * 0.885 + w * 0.955) / 2. + 3. * k, hgt * 0.585 + 112. * k);
    let pump = (t * 4.2).sin().abs() * (0.5 + 0.5 * (t * 0.7).sin());
    p.dot(sx, cy, (14. + 4. * pump) * k, 0x2a1c34, 1.);
    p.dot(sx, cy, 6. * k, 0x3e2e4a, 1.);
    // Notes drift up from the record toward the window and fade.
    for i in 0..6u32 {
        let fi = i as f32;
        let u = (t * 0.05 + fi / 6.).rem_euclid(1.);
        let x = rx - u * w * 0.26 + (t * 0.8 + fi * 1.9).sin() * 22. * k;
        let y = ry - 30. * k - u * hgt * 0.42;
        let a = (u / 0.12).min(1.) * ((1. - u) / 0.35).min(1.) * 0.55;
        note_shape(p, x, y, (22. + 8. * h(i + 600)) * k, [0xf6dcb0, 0xf2b8a8, 0xe8d0f0][i as usize % 3], a, i % 2);
    }
}

// ───────────────────────── Garden: tulips on a sunny morning ─────────────────────────

const GA_HIVE: (f32, f32) = (0.705, 0.245);

/// A near tulip (no outline): a stem, a long leaf, a cup lit on its left.
fn tulip_fg(p: &mut Pen, x: f32, base: f32, s: f32, c: u32, sway: f32, seed: u32) {
    let top = (x + sway * s, base - s);
    p.line(&[(x, base), (x + sway * s * 0.4, base - s * 0.5), top], 0.06 * s, 0x3f8a36, 1.);
    let side = if h(seed) < 0.5 { 1. } else { -1. };
    let tip = (x + side * 0.1 * s + sway * 0.3 * s, base - 0.72 * s);
    let mut lf = vec![(x, base)];
    lf.extend(quad((x, base), (x + side * 0.32 * s, base - 0.35 * s), tip, 6));
    lf.extend(quad(tip, (x + side * 0.05 * s, base - 0.3 * s), (x, base - 0.02 * s), 6));
    p.shape(&lf, 0x4f9e40, 1.);
    let (tx, ty) = top;
    let mut cup = vec![(tx - 0.17 * s, ty - 0.26 * s), (tx - 0.06 * s, ty - 0.16 * s), (tx, ty - 0.3 * s), (tx + 0.06 * s, ty - 0.16 * s), (tx + 0.17 * s, ty - 0.26 * s)];
    cup.extend(quad((tx + 0.17 * s, ty - 0.26 * s), (tx + 0.19 * s, ty + 0.04 * s), (tx, ty + 0.04 * s), 5));
    let back = quad((tx, ty + 0.04 * s), (tx - 0.19 * s, ty + 0.04 * s), (tx - 0.17 * s, ty - 0.26 * s), 5);
    cup.extend_from_slice(&back[..back.len() - 1]);
    p.shape(&cup, c, 1.);
    let mut lit = vec![(tx - 0.17 * s, ty - 0.26 * s), (tx - 0.06 * s, ty - 0.16 * s), (tx - 0.03 * s, ty + 0.0 * s)];
    lit.extend(quad((tx - 0.03 * s, ty), (tx - 0.17 * s, ty + 0.02 * s), (tx - 0.17 * s, ty - 0.26 * s), 4));
    p.shape(&lit, mix(c, 0xffffff, 0.35), 0.8);
}

/// The near tulips: (x, foot, size, colour) as fractions of the picture (size in `k`).
fn fg_tulips() -> impl Iterator<Item = (f32, f32, f32, u32)> {
    let left = (0..6u32).map(|i| {
        (0.02 + 0.03 * i as f32 + 0.02 * h(i + 40), 0.955 + 0.04 * h(i + 50), 100. + 60. * h(i + 60), [0xe2473f, 0xf4c43c, 0xf8f2e6, 0xf08cab][i as usize % 4])
    });
    let right = (0..4u32).map(|i| {
        (0.72 + 0.035 * i as f32 + 0.02 * h(i + 70), 0.965 + 0.03 * h(i + 80), 80. + 50. * h(i + 90), [0xf08cab, 0xe2473f, 0xf8f2e6, 0xa77bd6][i as usize % 4])
    });
    left.chain(right)
}

/// A bee: two beating wings, a striped body, a head facing `face` (1 right, -1 left).
fn bee_shape(p: &mut Pen, x: f32, y: f32, s: f32, t: f32, i: u32, face: f32) {
    let f = (t * 22. + i as f32).sin().abs();
    p.dot(x - 0.1 * s * face, y - 0.42 * s, 0.3 * s * (0.6 + 0.4 * f), 0xffffff, 0.75);
    p.dot(x + 0.15 * s * face, y - 0.40 * s, 0.26 * s * (0.6 + 0.4 * f), 0xffffff, 0.6);
    p.pill(x, y, 1.0 * s, 0.62 * s, 0xf2c03a, 1.);
    p.rect(x - 0.1 * s, y - 0.3 * s, 0.14 * s, 0.6 * s, 0x3a2a14, 0.9);
    p.dot(x + 0.46 * s * face, y, 0.22 * s, 0x3a2a14, 1.);
}

fn garden(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    // Clouds hang in the open sky left of the tree, swaying a little rather than crossing it.
    for (i, (cx, cy, s)) in [(0.07f32, 0.10f32, 34f32), (0.34, 0.20, 44.), (0.50, 0.07, 30.)].into_iter().enumerate() {
        let fi = i as f32;
        cloud_soft(p, w * cx + (t * 0.05 + fi * 2.1).sin() * 50. * k, hgt * cy, s * k, 0xffffff, 0.88 - 0.08 * fi);
    }
    birds(p, t * 0.5, w * 0.30, hgt * 0.30, 3, 7. * k, 0x4a6a5a, 0.5, 61);
    // Bees looping round the hive, one or two wandering off to the field and back.
    let (hx, hy) = (w * GA_HIVE.0, hgt * GA_HIVE.1 + 20. * k);
    for i in 0..6u32 {
        let fi = i as f32;
        let u = t * (0.45 + 0.1 * fi) + fi * 1.7;
        let (rx, ry) = ((70. + 45. * fi) * k, (30. + 18. * fi) * k);
        let x = hx + u.cos() * rx;
        let y = hy + 40. * k + (u * 1.6).sin() * ry + (if i > 3 { 1. } else { 0. }) * (u * 0.5).sin() * 80. * k;
        let face = if u.sin() > 0. { -1. } else { 1. };
        bee_shape(p, x, y, 16. * k, t, i, face);
    }
    // Two butterflies over the tulips.
    for (i, (ca, cb)) in [(0xf29a3au32, 0xf6c060u32), (0xfaf6ea, 0xe8dcc0)].into_iter().enumerate() {
        let fi = i as f32;
        let x = w * (0.45 + 0.2 * h(i as u32 + 5)) + (t * 0.27 + fi * 2.).sin() * 140. * k + (t * 0.9 + fi).sin() * 20. * k;
        let y = hgt * (0.62 + 0.08 * fi) + (t * 0.5 + fi * 2.).sin() * 40. * k;
        let f = (t * 6. + fi).sin().abs() * 0.8 + 0.2;
        let s = 13. * k;
        p.shape(&[(x, y), (x - s * f, y - s * 1.1), (x - s * 1.2 * f, y - s * 0.2)], ca, 0.95);
        p.shape(&[(x, y), (x + s * f, y - s * 1.1), (x + s * 1.2 * f, y - s * 0.2)], ca, 0.95);
        p.shape(&[(x, y), (x - s * 0.8 * f, y + s * 0.7), (x - s * 0.2 * f, y + s * 0.5)], cb, 0.95);
        p.shape(&[(x, y), (x + s * 0.8 * f, y + s * 0.7), (x + s * 0.2 * f, y + s * 0.5)], cb, 0.95);
    }
    // Petals on the breeze.
    for i in 0..14u32 {
        let fi = i as f32;
        let sp = 26. * k * (0.7 + 0.6 * h(i + 211));
        let span = w * 0.9;
        let v = (h(i + 231) * span + t * sp).rem_euclid(span);
        let x = v * 1.1 - w * 0.05 + (t * 0.9 + fi * 1.7).sin() * 20. * k;
        let y = hgt * (0.55 + 0.3 * h(i + 271)) + v * 0.12 + (t * 1.3 + fi).sin() * 14. * k;
        let a = 0.85 * ((span - v) / (span * 0.1)).min(v / (span * 0.05)).min(1.);
        p.shape(&petal_shape(x, y, 5. * k, t * (1.1 + h(i + 9)) + fi), [0xf6b4c6, 0xfde0a0, 0xffffff][i as usize % 3], a);
    }
    // The near tulips nod.
    for (i, (u, v, s, c)) in fg_tulips().enumerate() {
        let x = w * u;
        let sw = (t * 1.1 + x * 0.01).sin() * 0.06 + (t * 0.5 - x / w * 4.).sin() * 0.05;
        tulip_fg(p, x, hgt * v + 20. * k, s * k, c, sw, i as u32);
    }
}

// ───────────────────────── Skies: clouds, a rainbow, a balloon and a kite ─────────────────────────

const SK_HAZE: u32 = 0xe8f5fd;

/// A hot-air balloon's envelope: the heights its outline is drawn at, and its half width at a height.
fn balloon_env(y: f32, r: f32) -> (Vec<f32>, impl Fn(f32) -> f32) {
    let hw = move |yy: f32| {
        let d = (yy - y) / r;
        if d < 0.6 { r * (1. - d * d).max(0.).sqrt() } else { r * (0.8 + (0.17 - 0.8) * ((d - 0.6) / 0.78).min(1.)) }
    };
    let mut ys: Vec<f32> = (0..15).map(|i| y - r + 2. * r * (i as f32 / 14.).powf(1.5) * 0.8).collect();
    ys.extend((1..9).map(|i| y + r * (0.6 + 0.78 * i as f32 / 8.)));
    (ys, hw)
}

/// A hot-air balloon in two colours (gores), its basket hung below; pushed toward `haze` by `hz` when given.
fn balloon(p: &mut Pen, x: f32, y: f32, r: f32, cols: (u32, u32), a: f32, haze: Option<u32>, hz: f32) {
    let col = |c: u32| match haze {
        Some(hc) => mix(c, hc, hz),
        None => c,
    };
    let (ys, hw) = balloon_env(y, r);
    let band = |f0: f32, f1: f32| -> Vec<P> {
        let mut pts: Vec<P> = ys.iter().map(|&yy| (x + f0.sin() * hw(yy), yy)).collect();
        pts.extend(ys.iter().rev().map(|&yy| (x + f1.sin() * hw(yy), yy)));
        pts
    };
    p.shape(&band(-PI / 2., PI / 2.), col(cols.0), a);
    for j in 0..8 {
        if j % 2 == 1 {
            let fj = j as f32;
            p.shape(&band(-PI / 2. + PI * fj / 8., -PI / 2. + PI * (fj + 1.) / 8.), col(cols.1), a);
        }
    }
    p.shape(&band(-PI / 2., -0.75), col(0x2a3a5a), 0.16 * a);
    p.shape(&band(0.35, 0.95), col(0xffffff), 0.22 * a);
    let by = y + r * 1.38;
    for dx in [-0.15, -0.05, 0.05, 0.15] {
        p.line(&[(x + dx * r, by), (x + dx * r * 1.4, by + 0.32 * r)], (0.025 * r).max(1.0), col(0x5a4a3a), 0.8 * a);
    }
    p.rect(x - 0.17 * r, by + 0.32 * r, 0.34 * r, 0.26 * r, col(0x9a6a3a), a);
    p.rect(x + 0.05 * r, by + 0.32 * r, 0.12 * r, 0.26 * r, col(0xb88a52), a);
    p.rect(x - 0.19 * r, by + 0.30 * r, 0.38 * r, 0.05 * r, col(0x7a5030), a);
}

/// Where the kite flyer stands on the near hill: x in the picture, y as a fraction of its height.
fn sk_kid(w: f32, hgt: f32, k: f32) -> (f32, f32) {
    let x = w * 0.24;
    (x, (hill_y(x, w, hgt * 0.94, 14. * k, 1.1, 5.1) + 24. * k) / hgt)
}

fn skies(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..3u32 {
        let fi = i as f32;
        let x = (h(i + 41) * w * 1.4 + t * (5. + 3. * fi) * k).rem_euclid(w + 600. * k) - 300. * k;
        cloud_soft(p, x, hgt * (0.10 + 0.09 * fi), (30. + 16. * h(i + 49)) * k, 0xffffff, 0.85 - 0.1 * fi);
    }
    // A far balloon rising out of the haze, again and again.
    let u = (t * 0.01 + 0.35).rem_euclid(1.);
    let fa = (u / 0.15).min((1. - u) / 0.12).min(1.);
    balloon(p, w * (0.47 + 0.05 * u) + (t * 0.3).sin() * 8. * k, hgt * (0.66 - 0.62 * u), 20. * k, (0x6aa8d8, 0xf4ecd8), 0.9 * fa, Some(SK_HAZE), 0.35);
    // The main balloon, slowly up and down on the warm air, drifting a little.
    let bx = w * 0.66 + (t * 0.11).sin() * 40. * k;
    let by = hgt * (0.33 - 0.06 * (t * 0.05).sin()) + (t * 0.6).sin() * 5. * k;
    balloon(p, bx, by, 62. * k, (0xe8584a, 0xf6e4c4), 1.0, None, 0.0);
    // The kite, dancing at the end of its string.
    let (kx, ky) = sk_kid(w, hgt, k);
    kite(p, t, 0, w, hgt, k, 0.33, 0.30, 0xf2a03a, 0xd9483b, kx / w, ky);
    birds(p, t * 0.5, w * 0.50, hgt * 0.52, 4, 8. * k, 0x4a6a7a, 0.55, 71);
}

// ───────────────────────── Candies: candy land ─────────────────────────

const CA_HAZE: u32 = 0xfff0f0;
/// The hill rows' (foot, amplitude, waves, phase), as `hill_y` takes them.
const CA_ROWS: [(f32, f32, f32, f32); 4] = [(0.58, 20., 1.3, 0.7), (0.665, 22., 1.0, 2.3), (0.765, 22., 0.85, 3.9), (0.885, 16., 1.1, 5.2)];
/// The lollipops: (x, the hill row they stand in, radius, colour, swirl colour).
const LOLLIES: [(f32, usize, f32, u32, u32); 3] = [(0.115, 3, 112., 0xf0689c, 0xfff6f0), (0.335, 2, 64., 0x72cfb2, 0xfffaf2), (0.585, 1, 38., 0xf6cf5a, 0xf28ab0)];

fn ca_y(x: f32, w: f32, hgt: f32, k: f32, li: usize) -> f32 {
    let (yb, amp, wv, ph) = CA_ROWS[li];
    hill_y(x, w, hgt * yb, amp * k, wv, ph)
}

/// A lollipop's x, foot, the middle of its sweet, and its radius.
fn lolly_pos(w: f32, hgt: f32, k: f32, i: usize) -> (f32, f32, f32, f32) {
    let (u, li, r, _, _) = LOLLIES[i];
    let x = w * u;
    let base = ca_y(x, w, hgt, k, li) + r * 0.25 * k;
    (x, base, base - r * k * 2.6, r * k)
}

/// A spiral out from (cx, cy) to radius `r`, turned by `rot`.
fn swirl(cx: f32, cy: f32, r: f32, rot: f32, turns: f32, n: usize) -> Vec<P> {
    (1..=n)
        .map(|i| {
            let a = turns * TAU * i as f32 / n as f32;
            (cx + (rot + a).cos() * r * a / (turns * TAU), cy + (rot + a).sin() * r * a / (turns * TAU))
        })
        .collect()
}

/// A wrapped sweet: a round middle, twisted ends, a stripe of light.
fn sweet(p: &mut Pen, x: f32, y: f32, s: f32, rot: f32, c: u32, a: f32) {
    let turn = |pts: &[P]| -> Vec<P> {
        let moved: Vec<P> = pts.iter().map(|&(u, v)| (x + u * s, y + v * s)).collect();
        rotp(&moved, rot, x, y)
    };
    for sx in [-1f32, 1.] {
        p.shape(&turn(&[(sx * 0.42, 0.), (sx * 0.95, -0.36), (sx * 0.82, 0.), (sx * 0.95, 0.36)]), mix(c, 0xffffff, 0.2), a);
    }
    p.shape(&turn(&ell(0., 0., 0.52, 0.36, 18, 0.)), c, a);
    p.shape(&turn(&ell(0.08, -0.12, 0.3, 0.1, 12, 0.)), 0xffffff, 0.45 * a);
}

fn candies(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..3u32 {
        let fi = i as f32;
        let x = (h(i + 41) * w * 1.4 + t * (5. + 3. * fi) * k).rem_euclid(w + 600. * k) - 300. * k;
        let iu = i as usize;
        cloud_soft(p, x, hgt * [0.07, 0.31, 0.40][iu], (32. + 16. * h(i + 49)) * k, [0xfff6fa, 0xffe6f0, 0xfff6fa][iu], 0.9 - 0.1 * fi);
    }
    // The lollipops' swirls turn; a lick of light on the sun's side.
    for (i, &(_, lrow, _, _, sc)) in LOLLIES.iter().enumerate() {
        let (x, _, cy, rr) = lolly_pos(w, hgt, k, i);
        let hz = 0.25 * (3 - lrow) as f32 / 2.;
        p.line(&swirl(x, cy, rr * 0.9, -t * 0.6 * if i % 2 == 1 { 1. } else { -1. }, 2.6, 44), rr * 0.17, mix(sc, CA_HAZE, hz), 1.);
        p.line(&arc(rr * 0.8, -1.1, -0.2, 10, x, cy), rr * 0.08, 0xffffff, 0.55);
    }
    // A soft glint here and there.
    let (x, _, cy, rr) = lolly_pos(w, hgt, k, 0);
    let glints = [(x + rr * 0.55, cy - rr * 0.6), (w * 0.855 + 0.08 * 120. * k, hgt * 0.965 - 1.86 * 120. * k), (w * 0.40, ca_y(w * 0.40, w, hgt, k, 3) + 30. * k)];
    for (i, (gx, gy)) in glints.into_iter().enumerate() {
        let a = (t * 0.9 + i as f32 * 2.2).sin().max(0.).powi(3);
        p.twinkle(gx, gy, (7. + 5. * a) * k, 0xffffff, 0.85 * a);
    }
    // Sweets and sprinkles drifting down.
    const COLS: [u32; 5] = [0xf0689c, 0x7ac6ea, 0xf6c04a, 0x8ad08a, 0xa58ae6];
    for i in 0..4u32 {
        let fi = i as f32;
        let (mut x, y) = fall(i, t, w, hgt, 26. * k, 0.15, 40. * k);
        x += (t * 0.7 + fi).sin() * 16. * k;
        sweet(p, x, y, (22. + 8. * h(i + 7)) * k, t * (h(i + 3) - 0.5) * 1.2 + fi, COLS[i as usize % 5], 0.95);
    }
    for i in 0..16u32 {
        let (x, y) = fall(i + 200, t, w, hgt, 36. * k, 0.1, 30.);
        let rot = t * (1.5 + h(i + 5)) + i as f32;
        p.line(&[(x - rot.cos() * 4.5 * k, y - rot.sin() * 4.5 * k), (x + rot.cos() * 4.5 * k, y + rot.sin() * 4.5 * k)], 3. * k, COLS[i as usize % 5], 0.85);
    }
}

// ───────────────────────── Pixel sea (ansimuz's Ocean View, night) ─────────────────────────

/// Sky cells of the picture's 384 × 240 where a star blinks: clear sky two cells round each (read off the picture).
const PX_STARS: [(u16, u16); 28] = [
    (4, 22), (8, 13), (77, 4), (79, 7), (91, 4), (98, 5), (106, 18), (113, 4), (135, 3), (186, 5), (218, 42), (224, 5), (241, 4), (254, 11),
    (262, 4), (265, 3), (267, 6), (274, 25), (279, 3), (279, 29), (290, 3), (290, 28), (301, 25), (304, 30), (312, 11), (320, 7), (327, 15), (334, 11),
];

/// What moves over the pixel sea, in the picture's own cells (each `w / 384` across) so it stays pixel art: stars
/// blinking, glints on the far water, the surf's foam running along, bubbles rising from the sand.
fn pixelocean(p: &mut Pen, t: f32, w: f32, _hgt: f32, _k: f32) {
    let c = w / 384.;
    let mut cell = |x: f32, y: f32, n: f32, hex: u32, a: f32| p.rect(x.floor() * c, y.floor() * c, n.max(1.) * c, c, hex, a);
    for (i, &(x, y)) in PX_STARS.iter().enumerate() {
        let a = ((t * (0.5 + 0.9 * h(i as u32 + 300)) + i as f32 * 2.1).sin() * 0.5 + 0.5).powi(2);
        let (x, y) = (x as f32, y as f32);
        cell(x, y, 1., 0xe6f6ff, 0.2 + 0.8 * a);
        if i % 3 == 0 && a > 0.75 {
            for (dx, dy) in [(-1., 0.), (1., 0.), (0., -1.), (0., 1.)] {
                cell(x + dx, y + dy, 1., 0x9fdcf0, (a - 0.75) * 4.);
            }
        }
    }
    // Each of these comes back somewhere new each round: `round` picks where.
    let round = |i: u32, period: f32, lag: f32| {
        let u = (t + lag) / period;
        (u.rem_euclid(1.), i.wrapping_mul(97).wrapping_add(u.floor() as u32 * 131))
    };
    for i in 0..26u32 {
        let (life, seed) = round(i, 2.5 + 3. * h(i + 400), i as f32 * 0.77);
        let y = 76. + (h(seed + 1) * 28.).floor();
        let len = 1. + ((y - 76.) / 28. * 4. * h(seed + 2)).round();
        cell(h(seed) * 380., y, len, 0x41bde1, (life * PI).sin() * 0.85);
    }
    for i in 0..16u32 {
        let x = (h(i + 500) * 400. + t * (3. + 3. * h(i + 510))).rem_euclid(400.) - 10.;
        let y = 125. + (h(i + 520) * 5.).floor();
        let a = 0.55 + 0.45 * (t * 1.7 + i as f32 * 1.3).sin();
        cell(x, y, 2. + (h(i + 530) * 5.).floor(), 0xf2fcfc, a);
    }
    for i in 0..12u32 {
        let (life, seed) = round(i + 40, 8. + 6. * h(i + 600), i as f32 * 1.9);
        let x = 8. + h(seed) * 368. + (t * 1.4 + i as f32).sin().round();
        let y = 204. - life * 74.;
        let a = (life * 8.).min(1.) * ((1. - life) * 5.).min(1.) * 0.75;
        cell(x, y, 1., if h(seed + 3) > 0.6 { 0x9fe4f4 } else { 0x41bde1 }, a);
    }
}
