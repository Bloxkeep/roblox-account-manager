//! What moves over the redrawn theme pictures (2026-12): drawn from the time alone, in the picture's 1600 × 1000
//! space scaled by `k` (the pen's origin at the picture's corner), the still picture being the theme's scene-*.svg.
//! Designed beside the stills in the same Pen calls (the design scripts' scenes*.py), so each call is theirs.
use std::f32::consts::PI;

use crate::pages::deco::{
    Pen,
    art::{P, fall, h, lerp, quad},
};

/// A scene's motion: (pen, t, w, h, k).
pub(super) type Move = fn(&mut Pen, f32, f32, f32, f32);

/// The redrawn pictures that move.
pub(super) const IDS: [&str; 3] = ["halong", "nightbeach", "autumn"];

pub(super) fn of(id: &str) -> Option<Move> {
    Some(match id {
        "halong" => halong,
        "nightbeach" => nightbeach,
        "autumn" => autumn,
        _ => return super::scenes_a::of(id).or_else(|| super::scenes_b::of(id)).or_else(|| super::scenes_c::of(id)).or_else(|| super::scenes_d::of(id)).or_else(|| super::scenes_e::of(id)).or_else(|| super::scenes_f::of(id)).or_else(|| super::scenes_g::of(id)),
    })
}

/// Every redrawn picture that moves.
pub(super) fn all() -> impl Iterator<Item = &'static str> {
    IDS.into_iter().chain(super::scenes_a::IDS).chain(super::scenes_b::IDS).chain(super::scenes_c::IDS).chain(super::scenes_d::IDS).chain(super::scenes_e::IDS).chain(super::scenes_f::IDS).chain(super::scenes_g::IDS)
}

/// A drifting cumulus: one outline (the lobes' upper edge over a flat base), so no lobe shows through
/// another, and a darker underside where the cloud shades itself.
pub(super) fn cloud_soft(p: &mut Pen, x: f32, y: f32, s: f32, hex: u32, a: f32) {
    const LOBES: [(f32, f32, f32); 5] = [(-0.9, 0.15, 0.42), (-0.4, -0.12, 0.6), (0.2, -0.22, 0.7), (0.8, 0.0, 0.5), (1.25, 0.2, 0.32)];
    const N: usize = 28;
    let base = y + 0.5 * s;
    let (x0, x1) = (x - 1.32 * s, x + 1.57 * s);
    let mut outline: Vec<P> = Vec::with_capacity(N + 3);
    for i in 0..=N {
        let u = x0 + (x1 - x0) * i as f32 / N as f32;
        let top = LOBES
            .iter()
            .filter_map(|&(bx, by, br)| {
                let (dx, r) = (u - (x + bx * s), br * s);
                (dx.abs() < r).then(|| y + by * s - (r * r - dx * dx).sqrt())
            })
            .fold(base, f32::min);
        outline.push((u, top));
    }
    let under: Vec<P> = outline.iter().map(|&(u, top)| (u, top.max(base - 0.22 * s))).chain([(x1, base), (x0, base)]).collect();
    outline.extend([(x1, base), (x0, base)]);
    p.shape(&outline, hex, a);
    p.shape(&under, mix(hex, 0x7a8aa8, 0.28), a * 0.55);
}

fn mix(a: u32, b: u32, u: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xff) as f32, ((b >> s) & 0xff) as f32);
        ((x + (y - x) * u).round_ties_even() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// A few far birds, wings beating.
pub(super) fn birds(p: &mut Pen, t: f32, x: f32, y: f32, n: u32, s: f32, hex: u32, a: f32, seed: u32) {
    for i in 0..n {
        let fi = i as f32;
        let bx = x + (h(i + seed) - 0.5) * s * 14. + t * s * 1.2;
        let by = y + (h(i + seed + 50) - 0.5) * s * 5. + (t * 0.9 + fi).sin() * s * 0.4;
        let f = (t * 6. + fi * 1.7).sin() * 0.45 * s;
        p.line(&[(bx - s, by - f), (bx, by), (bx + s, by - f)], s * 0.16, hex, a);
    }
}

// ───────────────────────── Ha Long Bay ─────────────────────────

/// A junk with three battened sails, bobbing.
fn junk(p: &mut Pen, x: f32, y: f32, s: f32, t: f32) {
    let b = (t * 1.3).sin() * s * 0.03;
    let hull = [(x - 1.1 * s, y - 0.15 * s + b), (x + 1.2 * s, y - 0.25 * s + b), (x + 0.9 * s, y + 0.18 * s + b), (x - 0.8 * s, y + 0.18 * s + b)];
    p.shape(&hull, 0x4a2e22, 1.);
    p.shape(&[(x - 1.1 * s, y - 0.15 * s + b), (x + 1.2 * s, y - 0.25 * s + b), (x + 1.15 * s, y - 0.12 * s + b), (x - 1.05 * s, y - 0.04 * s + b)], 0x7a4a2f, 1.);
    for (mx, mh, mw) in [(-0.55, 1.25, 0.55), (0.1, 1.7, 0.7), (0.7, 1.2, 0.5)] {
        let top = y - 0.2 * s - mh * s + b;
        p.line(&[(x + mx * s, y - 0.15 * s + b), (x + mx * s, top)], s * 0.05, 0x3a2418, 1.);
        let sail = [(x + mx * s, top), (x + (mx + mw) * s, top + 0.12 * s), (x + (mx + mw * 0.92) * s, y - 0.3 * s + b), (x + mx * s, y - 0.28 * s + b)];
        p.shape(&sail, 0xc9643a, 1.);
        for j in 1..5 {
            let v = j as f32 / 5.;
            p.line(&[lerp(sail[0], sail[3], v), lerp(sail[1], sail[2], v)], s * 0.025, 0x8f3f22, 0.8);
        }
    }
    let water = y + 0.18 * s + b;
    let mirror: Vec<P> = hull.iter().map(|q| (q.0, 2. * water - q.1)).collect();
    p.shape(&mirror, 0x2e5a50, 0.35);
}

fn halong(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let sea = hgt * 0.60;
    for i in 0..4u32 {
        let fi = i as f32;
        let x = (h(i + 5) * w * 1.4 + t * (6. + 3. * fi) * k).rem_euclid(w + 600. * k) - 300. * k;
        cloud_soft(p, x, hgt * (0.10 + 0.08 * fi), (40. + 18. * h(i + 9)) * k, 0xffffff, 0.75 - 0.1 * fi);
    }
    // Glints on the water: short strokes that swell and fade, more under the sun.
    for i in 0..70u32 {
        let fi = i as f32;
        let x = w * h(i + 100);
        let y = sea + 12. * k + (hgt * 0.32) * h(i + 200).powf(1.6);
        let near = (-((x - w * 0.70) / (220. * k + 0.35 * (y - sea))).powi(2)).exp();
        let a = (t * (0.8 + h(i + 300)) + fi * 2.1).sin().max(0.) * (0.15 + 0.55 * near);
        let ln = (10. + 30. * h(i + 400)) * k * (0.6 + (y - sea) / (hgt * 0.4));
        p.pill(x + (t * 0.3 + fi).sin() * 8. * k, y, ln, 2.2 * k, 0xfffaf0, a);
    }
    junk(p, (w * 0.25 + t * 9. * k).rem_euclid(w + 400. * k) - 200. * k, sea + 120. * k, 60. * k, t);
    birds(p, t * 0.6, w * 0.2, hgt * 0.2, 5, 9. * k, 0x3d5a55, 0.7, 3);
}

// ───────────────────────── Night beach ─────────────────────────

/// A palm's silhouette, its fronds swaying.
fn palm(p: &mut Pen, x: f32, base: f32, s: f32, lean: f32, t: f32, hex: u32) {
    let sw = (t * 0.9 + x * 0.01).sin() * 0.04;
    let top = (x + lean * s + sw * s * 2., base - 3.2 * s);
    let mut trunk = vec![(x - 0.12 * s, base)];
    trunk.extend(quad((x - 0.12 * s, base), (x + lean * 0.2 * s, base - 1.6 * s), (top.0 - 0.06 * s, top.1), 8));
    trunk.push((top.0 + 0.06 * s, top.1));
    trunk.extend(quad((top.0 + 0.06 * s, top.1), (x + lean * 0.2 * s + 0.2 * s, base - 1.6 * s), (x + 0.14 * s, base), 8));
    p.shape(&trunk, hex, 1.);
    for j in 0..7u32 {
        let fj = j as f32;
        let a = -PI / 2. + (fj - 3.) * 0.5 + (t * 1.3 + fj).sin() * 0.06;
        let ln = s * (1.5 + 0.3 * h(j + x as u32));
        let tip = (top.0 + a.cos() * ln, top.1 + a.sin() * ln * 0.5 + ln * 0.45);
        let ctrl = (top.0 + a.cos() * ln * 0.6, top.1 + a.sin() * ln * 0.6 - 0.25 * s);
        let mut frond = quad(top, (ctrl.0, ctrl.1 - 0.18 * s), tip, 8);
        frond.extend(quad(tip, (ctrl.0, ctrl.1 + 0.1 * s), top, 8));
        p.shape(&frond, hex, 1.);
    }
}

fn nightbeach(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..90u32 {
        let fi = i as f32;
        let a = 0.25 + 0.6 * (t * (0.6 + h(i + 27) * 1.2) + fi).sin().max(0.);
        p.dot(h(i + 7) * w, h(i + 17) * hgt * 0.55, (0.8 + 1.4 * h(i + 37)) * k, 0xf4f1e6, a);
    }
    // Now and then a shooting star.
    let u = (t * 0.04).rem_euclid(1.4);
    if u < 0.12 {
        let (sx, sy) = (w * (0.1 + 0.6 * h((t * 0.04) as u32 + 5)), hgt * 0.08);
        let v = u / 0.12;
        p.line(&[(sx + v * 300. * k, sy + v * 120. * k), (sx + v * 300. * k - 60. * k, sy + v * 120. * k - 24. * k)], 2. * k, 0xffffff, 1. - v);
    }
    let (mx, sea) = (w * 0.62, hgt * 0.62);
    for i in 0..45u32 {
        let fi = i as f32;
        let y = sea + 10. * k + (hgt * 0.2) * h(i + 50);
        let spread = 24. * k + (y - sea) * 0.55;
        let x = mx + (h(i + 60) - 0.5) * 2. * spread;
        let a = (t * (1.0 + h(i + 70)) + fi * 1.9).sin().max(0.) * 0.7;
        p.pill(x, y, (14. + 26. * h(i + 80)) * k, 2.2 * k, 0xf4ecd0, a);
    }
    // The foam: the sea's edge on the sand runs up and back.
    for j in 0..2 {
        let fj = j as f32;
        let ph = t * 0.5 + fj * PI;
        let reach = (ph.sin() * 0.5 + 0.5) * 22. * k;
        let edge: Vec<P> = (0..=60)
            .map(|i| {
                let x = w * i as f32 / 60.;
                (x, hgt * 0.84 + (x / w * 3.1 + 0.4).sin() * 22. * k - 26. * k + reach + fj * 6. * k + (x * 0.02 + t + fj).sin() * 3. * k)
            })
            .collect();
        p.line(&edge, 3. * k, 0xdfe8f5, 0.35 + 0.25 * (ph + 1.).sin());
    }
    palm(p, w * 0.08, hgt * 0.86, 90. * k, 0.9, t, 0x0a1224);
    palm(p, w * 0.15, hgt * 0.88, 70. * k, 0.6, t + 1., 0x0a1224);
    palm(p, w * 0.93, hgt * 0.88, 85. * k, -0.8, t + 2., 0x0a1224);
}

// ───────────────────────── Autumn hills ─────────────────────────

fn autumn(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..2u32 {
        let fi = i as f32;
        let x = (h(i + 3) * w + t * (8. + 4. * fi) * k).rem_euclid(w + 700. * k) - 350. * k;
        p.glow(x, hgt * (0.5 + 0.08 * fi), 260. * k, 0xfff4e0, 0.18);
    }
    birds(p, t * 0.5, w * 0.5, hgt * 0.18, 6, 10. * k, 0x6a3a28, 0.6, 11);
    const LEAF: [u32; 4] = [0xd2552c, 0xe0862c, 0xb8402a, 0xf0b040];
    for i in 0..36u32 {
        let fi = i as f32;
        let (mut x, y) = fall(i, t, w, hgt, 40. * k, 0.5, 30. * k);
        x += (t * 1.1 + fi * 1.7).sin() * 30. * k;
        let rot = t * (1.2 + h(i + 9)) + fi;
        let s = (7. + 5. * h(i + 19)) * k;
        let leaf = [
            (x + rot.cos() * s, y + rot.sin() * s),
            (x + (rot + 1.9).cos() * s * 0.45, y + (rot + 1.9).sin() * s * 0.45),
            (x - rot.cos() * s, y - rot.sin() * s),
            (x + (rot - 1.9).cos() * s * 0.45, y + (rot - 1.9).sin() * s * 0.45),
        ];
        p.shape(&leaf, LEAF[i as usize % 4], 0.95);
    }
}
