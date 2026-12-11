//! What moves over the redrawn theme pictures, seasonal batch (lunar, valentine, spring, flametree, summer, kites,
//! rainy): drawn from the time alone, in the picture's 1600 × 1000 space scaled by `k` (the pen's origin at the
//! picture's corner), the still picture being the theme's scene-*.svg. Ported call for call from scenes_d.py.
//! Needs from scenes.rs, made `pub(super)` there: `cloud_soft`, `birds`.
use std::f32::consts::{PI, TAU};

use crate::pages::deco::{
    Pen,
    art::{P, ell, fall, h, lerp, quad, rotp},
};

/// The redrawn pictures that move.
pub(super) const IDS: [&str; 7] = ["lunar", "valentine", "spring", "flametree", "summer", "kites", "rainy"];

pub(super) fn of(id: &str) -> Option<super::scenes::Move> {
    Some(match id {
        "lunar" => lunar,
        "valentine" => valentine,
        "spring" => spring,
        "flametree" => flametree,
        "summer" => summer,
        "kites" => kites,
        "rainy" => rainy,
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

/// A falling petal: a four-pointed leaf shape turned by `rot`.
fn petal_shape(x: f32, y: f32, s: f32, rot: f32) -> [P; 4] {
    [
        (x + rot.cos() * s, y + rot.sin() * s),
        (x + (rot + 2.2).cos() * s * 0.5, y + (rot + 2.2).sin() * s * 0.5),
        (x - rot.cos() * s * 0.7, y - rot.sin() * s * 0.7),
        (x + (rot - 2.2).cos() * s * 0.5, y + (rot - 2.2).sin() * s * 0.5),
    ]
}

/// A heart of `n` points, `s` its half width, turned by `rot`.
fn heart_pts(cx: f32, cy: f32, s: f32, rot: f32, n: usize) -> Vec<P> {
    let pts: Vec<P> = (0..n)
        .map(|i| {
            let a = TAU * i as f32 / n as f32;
            let x = 16. * a.sin().powi(3);
            let y = -(13. * a.cos() - 5. * (2. * a).cos() - 2. * (3. * a).cos() - (4. * a).cos());
            (cx + x / 16. * s, cy + y / 16. * s)
        })
        .collect();
    rotp(&pts, rot, cx, cy)
}

/// A few soft clouds drifting right.
fn clouds(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32, n: u32, y0: f32, dy: f32, hex: u32, a: f32, speed: f32) {
    for i in 0..n {
        let fi = i as f32;
        let x = (h(i + 41) * w * 1.4 + t * (speed + 3. * fi) * k).rem_euclid(w + 600. * k) - 300. * k;
        super::scenes::cloud_soft(p, x, hgt * (y0 + dy * fi), (34. + 18. * h(i + 49)) * k, hex, a - 0.08 * fi);
    }
}

// ───────────────────────── Lunar New Year (Tet) night ─────────────────────────

/// A box `ww` × `hh` round (cx, cy), turned by `ang`.
fn rrect(cx: f32, cy: f32, ww: f32, hh: f32, ang: f32) -> Vec<P> {
    rotp(&[(cx - ww / 2., cy - hh / 2.), (cx + ww / 2., cy - hh / 2.), (cx + ww / 2., cy + hh / 2.), (cx - ww / 2., cy + hh / 2.)], ang, cx, cy)
}

/// A round red lantern hung by a cord from (x, y), swung by `ang`.
fn lantern(p: &mut Pen, x: f32, y: f32, s: f32, ang: f32, k: f32) {
    let cord = s * 0.7;
    let d = cord + s * 0.62;
    let (cx, cy) = (x + ang.sin() * d, y + ang.cos() * d);
    p.line(&[(x, y), (x + ang.sin() * cord, y + ang.cos() * cord)], 1.6 * k, 0x2a0708, 1.);
    p.glow(cx, cy, s * 2.6, 0xf07a3a, 0.2);
    p.shape(&ell(cx, cy, s * 0.66, s * 0.56, 26, -ang), 0xb81e1a, 1.);
    p.shape(&ell(cx + ang.cos() * s * 0.06, cy + s * 0.02, s * 0.46, s * 0.48, 22, -ang), 0xe0402a, 0.8);
    p.dot(cx - s * 0.12, cy - s * 0.12, s * 0.2, 0xf6a05a, 0.55);
    for v in [-0.35, 0.35] {
        let rib = quad((cx + v * s * 0.5, cy - s * 0.54), (cx + v * s * 0.9, cy), (cx + v * s * 0.5, cy + s * 0.54), 6);
        p.line(&rotp(&rib, -ang, cx, cy), 1.4 * k, 0x8a1212, 0.7);
    }
    let cap = rotp(&[(cx, cy - s * 0.6)], -ang, cx, cy)[0];
    p.shape(&rrect(cap.0, cap.1, s * 0.5, s * 0.14, -ang), 0xd9a441, 1.);
    let bot = rotp(&[(cx, cy + s * 0.6)], -ang, cx, cy)[0];
    p.shape(&rrect(bot.0, bot.1, s * 0.4, s * 0.12, -ang), 0xd9a441, 1.);
    p.line(&[bot, (bot.0 + (ang * 1.6).sin() * s * 0.6, bot.1 + s * 0.6)], 3. * k, 0xd03a24, 0.9);
}

/// One firework slot: a rocket climbs, bursts, its sparks sag and fade, then again somewhere else.
fn firework(p: &mut Pen, t: f32, slot: u32, w: f32, hgt: f32, k: f32) {
    let period = 6.5 + 2.5 * h(slot + 1);
    let ph = t / period + h(slot + 5);
    let n = ph as u32;
    let u = ph - n as f32;
    let seed = slot * 97 + n * 13;
    let x = w * (0.34 + 0.34 * h(seed));
    let y = hgt * (0.12 + 0.24 * h(seed + 1));
    let col = [0xf6c35a, 0xfbe2b8, 0xf08a5a, 0xf4b07a][((h(seed + 2) * 4.) as usize).min(3)];
    let big_r = (90. + 70. * h(seed + 3)) * k;
    if u < 0.14 {
        let v = u / 0.14;
        let yy = hgt * 0.72 + (y - hgt * 0.72) * (1. - (1. - v).powi(2));
        p.line(&[(x, yy), (x, yy + 26. * k)], 2. * k, 0xf6d6a0, 0.6);
        p.dot(x, yy, 2.4 * k, 0xfff0d0, 0.9);
    } else if u < 0.62 {
        let v = (u - 0.14) / 0.48;
        let r = big_r * (1. - (1. - v).powi(3));
        let fade = (1. - v).powf(1.4);
        let sag = v * v * 40. * k;
        if v < 0.3 {
            p.glow(x, y, big_r * 0.9, col, 0.2 * (1. - v / 0.3));
        }
        for j in 0..18u32 {
            let a = TAU * j as f32 / 18. + h(seed + 4);
            let (sa, ca) = a.sin_cos();
            p.line(&[(x + ca * r * 0.72, y + sa * r * 0.72 + sag * 0.7), (x + ca * r, y + sa * r + sag)], 2.2 * k, col, 0.9 * fade);
            if j % 2 == 0 {
                p.dot(x + ca * r * 1.04, y + sa * r * 1.04 + sag * 1.1, 2.4 * k, 0xfff0d0, fade);
            }
        }
    }
}

fn lunar(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..3 {
        firework(p, t, i, w, hgt, k);
    }
    // The lanterns on the still's string, swaying.
    let string = quad((0., hgt * 0.06), (w * 0.16, hgt * 0.14), (w * 0.34, hgt * 0.04), 40);
    for (i, (u, s)) in [(0.05, 46.), (0.135, 56.), (0.225, 48.), (0.31, 40.)].into_iter().enumerate() {
        let x = w * u;
        let y = string.get((u / 0.34 * 39.) as usize).map_or(0., |q| q.1);
        lantern(p, x, y, s * k, (t * 0.8 + i as f32 * 1.3).sin() * 0.07, k);
    }
    // Apricot petals drifting off the branch.
    for i in 0..14u32 {
        let fi = i as f32;
        let sp = 22. * k * (0.7 + 0.6 * h(i + 11));
        let span = hgt * 0.9;
        let v = (h(i + 31) * span + t * sp).rem_euclid(span);
        let x = w * (0.74 + 0.24 * h(i + 71)) - v * 0.35 + (t * 0.9 + fi * 1.7).sin() * 24. * k;
        let y = hgt * 0.12 + v;
        let a = 0.9 * 1f32.min((span - v) / (span * 0.2)).min(v / (span * 0.06));
        p.shape(&petal_shape(x, y, 6. * k, t * (1. + h(i + 9)) + fi), 0xe9aa2e, a);
    }
}

// ───────────────────────── Valentine: dusk by a lake ─────────────────────────

fn valentine(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..26u32 {
        let (x, y) = (h(i + 7) * w, h(i + 17) * hgt * 0.36);
        if (x - w * 0.16).hypot(y - hgt * 0.16) < 90. * k {
            continue;
        }
        let a = 0.2 + 0.5 * (t * (0.5 + h(i + 27)) + i as f32).sin().max(0.);
        p.dot(x, y, (0.9 + 1.2 * h(i + 37)) * k, 0xfbeede, a * (1. - y / (hgt * 0.4)));
    }
    let sea = hgt * 0.67;
    for i in 0..24u32 {
        let y = sea + 8. * k + (hgt * 0.25) * h(i + 50).powf(1.5);
        let spread = 26. * k + (y - sea) * 0.5;
        let x = w * 0.64 + (h(i + 60) - 0.5) * 2. * spread;
        let a = (t * (0.9 + h(i + 70)) + i as f32 * 1.9).sin().max(0.) * 0.55;
        p.pill(x, y, (10. + 22. * h(i + 80)) * k, 2. * k, 0xfde2bc, a);
    }
    // Heart balloons rising slowly, each on its ribbon.
    const COLS: [u32; 4] = [0xc8344c, 0xe0607a, 0xb02a44, 0xe88a96];
    for i in 0..6u32 {
        let fi = i as f32;
        let sp = 16. * k * (0.75 + 0.5 * h(i + 3));
        let span = hgt + 260. * k;
        let v = (h(i + 13) * span + t * sp).rem_euclid(span);
        let y = hgt + 120. * k - v;
        let x = w * (0.08 + 0.84 * h(i + 23)) + (t * 0.5 + fi * 2.1).sin() * 30. * k;
        let s = (24. + 10. * h(i + 33)) * k;
        let rot = (t * 0.7 + fi).sin() * 0.12;
        let fade = 1f32.min(v / (160. * k));
        let mut rib = vec![(x + rot.sin() * s, y + s * 0.95)];
        rib.extend((1..8).map(|j| {
            let fj = j as f32;
            (x + (t * 1.3 + fi + fj * 0.7).sin() * 6. * k, y + s * 0.95 + fj * 14. * k)
        }));
        p.line(&rib, 1.3 * k, 0xf2d0cc, 0.5 * fade);
        p.shape(&heart_pts(x, y, s, rot, 26), COLS[i as usize % 4], 0.95 * fade);
        p.dot(x - s * 0.45, y - s * 0.35, s * 0.2, 0xffe6e0, 0.45 * fade);
    }
    // Petals from the tree, drifting toward the lake.
    for i in 0..22u32 {
        let fi = i as f32;
        let sp = 26. * k * (0.7 + 0.6 * h(i + 111));
        let span = hgt * 0.55;
        let v = (h(i + 131) * span + t * sp).rem_euclid(span);
        let x = w * (0.06 + 0.22 * h(i + 171)) + v * 0.6 + (t * 1.1 + fi * 1.7).sin() * 22. * k;
        let y = hgt * 0.40 + v;
        let a = 0.85 * 1f32.min((span - v) / (span * 0.25)).min(v / (span * 0.08));
        p.shape(&petal_shape(x, y, 5.5 * k, t * (1.1 + h(i + 9)) + fi), 0xf2b2be, a);
    }
}

// ───────────────────────── Spring ─────────────────────────

/// A butterfly wandering over the meadow, wings beating.
fn butterfly(p: &mut Pen, t: f32, i: u32, w: f32, hgt: f32, k: f32) {
    let fi = i as f32;
    let x = w * (0.3 + 0.5 * h(i + 5)) + (t * 0.31 + fi).sin() * 120. * k + (t * 0.9 + fi).sin() * 20. * k;
    let y = hgt * (0.66 + 0.12 * h(i + 6)) + (t * 0.53 + fi * 2.).sin() * 40. * k;
    let f = (t * 7. + fi).sin().abs() * 0.8 + 0.2;
    let s = 9. * k;
    let c = [0xf6d24a, 0xf6f2ea][i as usize % 2];
    p.shape(&[(x, y), (x - s * f, y - s), (x - s * 1.1 * f, y + s * 0.2)], c, 0.95);
    p.shape(&[(x, y), (x + s * f, y - s), (x + s * 1.1 * f, y + s * 0.2)], c, 0.95);
}

fn spring(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    clouds(p, t, w, hgt, k, 3, 0.10, 0.07, 0xffffff, 0.85, 6.);
    super::scenes::birds(p, t * 0.5, w * 0.45, hgt * 0.18, 4, 8. * k, 0x4a6a5a, 0.6, 21);
    for i in 0..2 {
        butterfly(p, t, i, w, hgt, k);
    }
    for i in 0..30u32 {
        let fi = i as f32;
        let sp = 30. * k * (0.7 + 0.6 * h(i + 211));
        let span = hgt * 0.75;
        let v = (h(i + 231) * span + t * sp).rem_euclid(span);
        let x = w * (0.08 + 0.25 * h(i + 271)) + v * 1.2 + (t * 1.0 + fi * 1.7).sin() * 26. * k;
        let y = hgt * 0.52 + v * 0.6;
        let a = 0.9 * 1f32.min((span - v) / (span * 0.2)).min(v / (span * 0.08));
        p.shape(&petal_shape(x, y, 6. * k, t * (1.2 + h(i + 9)) + fi), [0xf6b4c6, 0xfde0e6][i as usize % 2], a);
    }
}

// ───────────────────────── Flame tree ─────────────────────────

fn flametree(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    clouds(p, t, w, hgt, k, 3, 0.08, 0.06, 0xffffff, 0.85, 5.);
    super::scenes::birds(p, t * 0.5, w * 0.70, hgt * 0.16, 4, 8. * k, 0x4a5a66, 0.6, 31);
    let tx = w * 0.34;
    for i in 0..34u32 {
        let fi = i as f32;
        let sp = 32. * k * (0.7 + 0.6 * h(i + 311));
        let span = hgt * 0.55;
        let v = (h(i + 331) * span + t * sp).rem_euclid(span);
        let x = tx + (h(i + 371) - 0.5) * 700. * k + v * 0.5 + (t * 1.2 + fi * 1.7).sin() * 24. * k;
        let y = hgt * 0.50 + v * 0.7;
        let a = 0.95 * 1f32.min((span - v) / (span * 0.15)).min(v / (span * 0.08));
        p.shape(&petal_shape(x, y, 6.5 * k, t * (1.3 + h(i + 9)) + fi), [0xe0482a, 0xf06a30, 0xc8321e][i as usize % 3], a);
    }
}

// ───────────────────────── Summer beach ─────────────────────────

/// A palm in colour, its fronds swaying, lit on their upper side. `seed` stands for the design's int(x).
fn palm2(p: &mut Pen, x: f32, base: f32, s: f32, lean: f32, t: f32, seed: u32) {
    let sw = (t * 0.8 + x * 0.01).sin() * 0.03;
    let top = (x + lean * s + sw * s * 2., base - 3.3 * s);
    let mut trunk = vec![(x - 0.2 * s, base)];
    trunk.extend(quad((x - 0.14 * s, base), (x + lean * 0.2 * s, base - 1.6 * s), (top.0 - 0.06 * s, top.1), 8));
    trunk.push((top.0 + 0.06 * s, top.1));
    trunk.extend(quad((top.0 + 0.06 * s, top.1), (x + lean * 0.2 * s + 0.24 * s, base - 1.6 * s), (x + 0.2 * s, base), 8));
    p.shape(&trunk, 0x8a6a48, 1.);
    for j in 0..8u32 {
        let fj = j as f32;
        let a = -PI / 2. + (fj - 3.5) * 0.46 + (t * 1.1 + fj).sin() * 0.05;
        let ln = s * (1.6 + 0.3 * h(j + seed));
        let tip = (top.0 + a.cos() * ln, top.1 + a.sin() * ln * 0.5 + ln * 0.45);
        let ctrl = (top.0 + a.cos() * ln * 0.6, top.1 + a.sin() * ln * 0.6 - 0.25 * s);
        let mut frond = quad(top, (ctrl.0, ctrl.1 - 0.36 * s), tip, 8);
        frond.extend(quad(tip, (ctrl.0, ctrl.1 + 0.16 * s), top, 8));
        let c = if a.cos() < 0.2 { 0x2f7a46 } else { 0x3f9454 };
        p.shape(&frond, c, 1.);
        p.line(&quad(top, ctrl, tip, 8), 0.05 * s, mix(c, 0xfff8e0, 0.35), 0.6);
    }
    p.dot(top.0, top.1 + 0.12 * s, 0.16 * s, 0x6a4a2e, 1.);
}

fn summer(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    clouds(p, t, w, hgt, k, 3, 0.09, 0.07, 0xffffff, 0.9, 5.);
    super::scenes::birds(p, t * 0.5, w * 0.35, hgt * 0.20, 3, 9. * k, 0x4a6878, 0.6, 41);
    let (sea, shore) = (hgt * 0.55, hgt * 0.74);
    for i in 0..46u32 {
        let fi = i as f32;
        let x = w * h(i + 100);
        let y = sea + 8. * k + (shore - sea - 20. * k) * h(i + 200).powf(1.4);
        let near = (-((x - w * 0.74) / (160. * k + 0.6 * (y - sea))).powi(2)).exp();
        let a = (t * (0.8 + h(i + 300)) + fi * 2.1).sin().max(0.) * (0.2 + 0.6 * near);
        p.pill(x + (t * 0.3 + fi).sin() * 6. * k, y, (10. + 20. * h(i + 400)) * k * (0.6 + (y - sea) / (shore - sea)), 2. * k, 0xffffff, a);
    }
    // The wash: a sheet of water runs up the sand and slides back, its foam edge leading.
    for j in 0..2 {
        let fj = j as f32;
        let ph = t * 0.45 + fj * PI;
        let reach = (ph.sin() * 0.5 + 0.5) * 30. * k;
        let edge: Vec<P> = (0..=40)
            .map(|i| {
                let x = w * i as f32 / 40.;
                (x, shore + (x / w * 4.2 + 0.6).sin() * 10. * k + 8. * k + reach + fj * 10. * k + (x * 0.012 + t * 0.7 + fj * 2.).sin() * 5. * k)
            })
            .collect();
        let mut sheet = edge.clone();
        sheet.push((w, shore - 6. * k));
        sheet.push((0., shore - 6. * k));
        p.shape(&sheet, 0x8adcd6, 0.35);
        p.line(&edge, 4. * k, 0xffffff, 0.45 + 0.3 * (ph + 1.).sin());
    }
    // Seeds 160 and 272: the design's int(x) at 1600 wide.
    palm2(p, w * 0.10, hgt * 0.95, 95. * k, 0.8, t, 160);
    palm2(p, w * 0.17, hgt * 0.98, 72. * k, 0.5, t + 1.3, 272);
}

// ───────────────────────── Kites over a green field ─────────────────────────

/// (x, y, colour a, colour b, (hand x, hand y)): where each kite flies and who holds it.
const KITES: [(f32, f32, u32, u32, (f32, f32)); 5] = [
    (0.30, 0.22, 0xd9483b, 0xf2a03a, (0.16, 0.86)),
    (0.50, 0.14, 0xe8b23a, 0xd9483b, (0.40, 0.83)),
    (0.66, 0.30, 0x3f7cc0, 0xf4efe2, (0.40, 0.83)),
    (0.84, 0.18, 0x4f9a54, 0xf2d24a, (0.78, 0.80)),
    (0.12, 0.36, 0xf08a3a, 0x3f7cc0, (0.02, 1.04)),
];

/// A diamond kite on its string from the child's hand, its tail of bows waving.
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

fn kites(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    clouds(p, t, w, hgt, k, 3, 0.08, 0.10, 0xffffff, 0.85, 7.);
    for (i, &(kx, ky, ca, cb, (ax, ay))) in KITES.iter().enumerate() {
        kite(p, t, i as u32, w, hgt, k, kx, ky, ca, cb, ax, ay);
    }
    super::scenes::birds(p, t * 0.5, w * 0.58, hgt * 0.42, 3, 7. * k, 0x4a6a5a, 0.5, 51);
}

// ───────────────────────── Rainy night street ─────────────────────────

const LAMPS: [(f32, f32); 3] = [(0.24, 0.80), (0.56, 0.80), (0.88, 0.80)];
/// The still's puddles: (x, y, half width).
const PUDDLES: [(f32, f32, f32); 3] = [(0.36, 0.90, 120.), (0.70, 0.94, 160.), (0.12, 0.95, 90.)];

fn rainy(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let street = hgt * 0.80;
    let lamps = LAMPS.map(|(lx, _)| (w * lx + 26. * k, street - 226. * k));
    for i in 0..210u32 {
        let (mut x, y) = fall(i, t, w * 1.1, hgt, 900. * k, 0.12, 40. * k);
        x -= w * 0.05;
        let ln = (16. + 18. * h(i + 5)) * k;
        let near = lamps.iter().map(|&(lx, ly)| (-((x - lx).powi(2) + (y - ly).powi(2)) / (150. * k).powi(2)).exp()).fold(0., f32::max);
        let a = (0.18 + 0.2 * h(i + 9)) + 0.5 * near;
        p.line(&[(x, y), (x - ln * 0.12, y + ln)], 1.3 * k, mix(0x9fb6c8, 0xf6dca0, near), a * if y > street { 0.6 } else { 1. });
    }
    // Ripples: rings that open and fade, flattened by the view.
    for i in 0..14u32 {
        let period = 1.2 + 0.8 * h(i + 3);
        let ph = t / period + h(i + 7);
        let n = ph as u32;
        let u = ph - n as f32;
        let (x, y) = if i < 6 {
            let (px, py, rx) = PUDDLES[i as usize % 3];
            (w * px + (h(i * 31 + n) - 0.5) * rx * 1.4 * k, hgt * py + (h(i * 37 + n) - 0.5) * rx * 0.16 * k)
        } else {
            (w * h(i * 41 + n), street + 20. * k + (hgt - street - 30. * k) * h(i * 43 + n))
        };
        let r = (4. + 26. * u) * k;
        let mut ring = ell(x, y, r, r * 0.25, 16, 0.);
        if let Some(&first) = ring.first() {
            ring.push(first);
        }
        p.line(&ring, 1.4 * k, 0xa8c0d0, 0.6 * (1. - u));
    }
    // Someone under a red umbrella crossing slowly.
    let span = w + 200. * k;
    let x = (t * 22. * k + w * 0.3).rem_euclid(span) - 100. * k;
    let y = street + 50. * k;
    let step = (t * 3.2).sin();
    p.line(&[(x, y - 40. * k), (x - step * 8. * k, y)], 6. * k, 0x0d151d, 1.);
    p.line(&[(x, y - 40. * k), (x + step * 8. * k, y)], 6. * k, 0x0d151d, 1.);
    p.pill(x, y - 62. * k, 22. * k, 50. * k, 0x18222c, 1.);
    p.dot(x, y - 94. * k, 9. * k, 0x18222c, 1.);
    p.line(&[(x + 6. * k, y - 70. * k), (x + 4. * k, y - 122. * k)], 2.5 * k, 0x0d151d, 1.);
    let um: Vec<P> = (0..13)
        .map(|j| {
            let a = PI + PI * j as f32 / 12.;
            (x + 4. * k + a.cos() * 50. * k, y - 118. * k + a.sin() * 26. * k)
        })
        .collect();
    p.shape(&um, 0xa8322c, 1.);
    let mut lit = um[7..].to_vec();
    lit.push((x + 4. * k, y - 118. * k));
    p.shape(&lit, 0xc8483a, 0.8);
    let mirrored: Vec<P> = um.iter().map(|&(xx, yy)| (xx, 2. * street + 220. * k - yy)).collect();
    p.shape(&mirrored, 0xa8322c, 0.18);
}
