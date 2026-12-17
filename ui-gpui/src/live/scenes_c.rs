//! What moves over the redrawn theme pictures, batch C (2026-12): Hoi An, Fuji, jungle, Phong Nha, underwater,
//! sky islands. Drawn from the time alone, in the picture's 1600 × 1000 space scaled by `k` (the pen's origin at the
//! picture's corner), the still picture being the theme's scene-*.svg. Ported call for call from scenes_c.py's moves.
use std::f32::consts::PI;

use crate::pages::deco::{
    Pen,
    art::{P, ell, fall, h, rise},
};

/// The redrawn pictures of this batch that move.
pub(super) const IDS: [&str; 6] = ["hoian", "fuji", "jungle", "phongnha", "underwater", "skyislands"];

pub(super) fn of(id: &str) -> Option<super::scenes::Move> {
    Some(match id {
        "hoian" => hoian,
        "fuji" => fuji,
        "jungle" => jungle,
        "phongnha" => phongnha,
        "underwater" => underwater,
        "skyislands" => skyislands,
        _ => return None,
    })
}

/// A colour mixed toward another, `u` of the way (rounding half to even, as Python's `round`).
fn mix(a: u32, b: u32, u: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xff) as f32, ((b >> s) & 0xff) as f32);
        ((x + (y - x) * u).round_ties_even() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// A pointed leaf from (x, y) along `ang`, drooping by `droop` (a share of its length) at the tip.
fn leaf(p: &mut Pen, x: f32, y: f32, ln: f32, wd: f32, ang: f32, hex: u32, a: f32, rib: Option<u32>, droop: f32, n: usize) {
    let (c, s) = (ang.cos(), ang.sin());
    let mut l: Vec<P> = Vec::with_capacity(2 * n + 2);
    let mut r: Vec<P> = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let u = i as f32 / n as f32;
        // f32's sin(PI) is a hair below 0 (f64's a hair above): clamped so the tip's width is 0, not NaN.
        let hw = wd * (PI * (u * 1.05).min(1.)).sin().max(0.).powf(0.8) * (1. - 0.3 * u);
        let (ax, ay) = (x + c * ln * u, y + s * ln * u + droop * ln * u * u);
        l.push((ax - s * hw, ay + c * hw));
        r.push((ax + s * hw, ay - c * hw));
    }
    l.extend(r.iter().rev());
    p.shape(&l, hex, a);
    if let Some(rib) = rib {
        let pts: Vec<P> = [0., 0.3, 0.6, 0.9].iter().map(|&u| (x + c * ln * u, y + s * ln * u + droop * ln * u * u)).collect();
        p.line(&pts, (wd * 0.07).max(1.0), rib, a * 0.6);
    }
}

/// A small fish facing d (+1 right, -1 left); wig bends the tail.
fn fish(p: &mut Pen, x: f32, y: f32, s: f32, d: f32, hex: u32, a: f32, wig: f32) {
    let pts = [
        (x + s * d, y),
        (x + 0.2 * s * d, y - 0.38 * s),
        (x - 0.55 * s * d, y - 0.12 * s),
        (x - 1.05 * s * d, y - 0.36 * s + wig * s),
        (x - 0.9 * s * d, y + wig * s * 0.5),
        (x - 1.05 * s * d, y + 0.36 * s + wig * s),
        (x - 0.55 * s * d, y + 0.12 * s),
        (x + 0.2 * s * d, y + 0.34 * s),
    ];
    p.shape(&pts, hex, a);
}

/// A round tree: trunk, four crown dots, a shade and a light (scenes1.py's `tree_round`).
fn tree_round(p: &mut Pen, x: f32, base: f32, s: f32, hex: u32, trunk: u32) {
    p.rect(x - 0.07 * s, base - 0.7 * s, 0.14 * s, 0.7 * s, trunk, 1.);
    for (bx, by, br) in [(0., -1.15, 0.55), (-0.38, -0.85, 0.4), (0.38, -0.88, 0.42), (0., -0.7, 0.4)] {
        p.dot(x + bx * s, base + by * s, br * s, hex, 1.);
    }
    p.dot(x + 0.15 * s, base - 0.62 * s, 0.42 * s, mix(hex, 0x3a1810, 0.25), 0.5);
    p.dot(x - 0.18 * s, base - 1.3 * s, 0.28 * s, mix(hex, 0xfff0c8, 0.25), 0.75);
}

// ───────────────────────── Hoi An ─────────────────────────

/// The foot of the houses (the street), as a share of the height.
const HA_Y0: f32 = 0.60;

/// The old shophouses along the far bank: (x, width, height, index) — the fields the lanterns need.
fn hoian_houses(w: f32, k: f32) -> Vec<(f32, f32, f32, u32)> {
    let mut out = Vec::new();
    let mut x = -40. * k;
    let mut i = 0u32;
    while x < w + 20. * k {
        let wd = (150. + 110. * h(i + 400)) * k;
        let ht = if h(i + 415) > 0.2 { (150. + 110. * h(i + 410)) * k } else { 110. * k };
        out.push((x, wd, ht, i));
        x += wd + (2. + 16. * h(i + 430)) * k;
        i += 1;
    }
    out
}

/// Where each silk lantern hangs: (x, y of its hook, size, colour, string length).
fn hoian_lanterns(w: f32, hgt: f32, k: f32) -> Vec<(f32, f32, f32, u32, f32)> {
    const COLS: [u32; 5] = [0xc23a2e, 0xd5642f, 0xe09a3a, 0xa92b34, 0xcc4b2e];
    let mut out = Vec::new();
    let y0 = hgt * HA_Y0;
    for (x, wd, ht, i) in hoian_houses(w, k) {
        let gf = if ht < 120. * k { ht.min(110. * k) * 0.82 } else { ht * 0.46 };
        let eave = y0 - gf + 14. * k;
        let n = if wd < 190. * k { 1u32 } else { 2 };
        for j in 0..n {
            let lx = x + wd * (j as f32 + 0.5 + 0.3 * (h(i * 9 + j + 3) - 0.5)) / n as f32;
            let col = COLS[((h(i * 5 + j + 7) * 5.) as usize).min(4)];
            out.push((lx, eave, (14. + 6. * h(i * 9 + j)) * k, col, (6. + 16. * h(i * 3 + j)) * k));
        }
    }
    out
}

/// A silk lantern: its glow, the body, a lit side, the cap and the tassel.
fn silk_lantern(p: &mut Pen, x: f32, y: f32, s: f32, c: u32, a: f32, tall: bool) {
    let rx = s * if tall { 0.62 } else { 0.8 };
    p.glow(x, y, s * 3.4, 0xffa04a, 0.26 * a);
    p.shape(&ell(x, y, rx, s, 18, 0.), c, a);
    p.shape(&ell(x - rx * 0.15, y - s * 0.05, rx * 0.5, s * 0.72, 14, 0.), mix(c, 0xffdc96, 0.55), 0.6 * a);
    p.rect(x - rx * 0.42, y - s * 1.08, rx * 0.84, s * 0.17, 0x2e1c14, a);
    p.line(&[(x, y + s), (x, y + s * 1.6)], s * 0.12, mix(c, 0x401810, 0.3), 0.85 * a);
}

fn hoian(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let y0 = hgt * HA_Y0;
    let yw = y0 + 20. * k;
    // Silk lanterns swing a little on their strings; their light breaks on the water below.
    for (n, (ax, ay, s, c, ln)) in hoian_lanterns(w, hgt, k).into_iter().enumerate() {
        let fn_ = n as f32;
        let an = (t * 0.9 + fn_ * 1.3).sin() * 0.07 + (t * 0.37 + fn_).sin() * 0.03;
        let l = ln + s;
        let (x, y) = (ax + an.sin() * l, ay + an.cos() * l);
        p.line(&[(ax, ay), (x, y - s)], 1.2 * k, 0x2a1c22, 0.9);
        silk_lantern(p, x, y, s, c, 1.0, h(n as u32 + 60) > 0.6);
        let ry = yw + (y0 - y) + 40. * k;
        let sh = 0.5 + 0.5 * (t * 1.7 + fn_ * 2.1).sin();
        p.pill(x + (t * 1.1 + fn_).sin() * 4. * k, ry, (10. + 16. * sh) * k, 3. * k, mix(c, 0xffc070, 0.4), 0.25 + 0.35 * sh);
        p.pill(x - (t * 1.3 + fn_).sin() * 5. * k, ry + 14. * k, (6. + 12. * (1. - sh)) * k, 2.4 * k, mix(c, 0xffc070, 0.4), 0.15 + 0.25 * (1. - sh));
    }
    // Glints of the shop light on the river.
    for i in 0..22u32 {
        let fi = i as f32;
        let x = h(i + 100) * w;
        let y = yw + 20. * k + (hgt * 0.3) * h(i + 110).powf(1.3);
        let a = (t * (0.7 + 0.6 * h(i + 120)) + fi * 2.3).sin().max(0.) * 0.4;
        p.pill(x + (t * 0.4 + fi).sin() * 6. * k, y, (12. + 24. * h(i + 130)) * k, 2. * k, 0xf0b868, a);
    }
    // Paper flower lanterns (hoa dang) drifting downstream.
    const FLOWER: [u32; 3] = [0xd8483a, 0xe8b45a, 0xe07a8a];
    for i in 0..6u32 {
        let fi = i as f32;
        let sp = (5. + 3. * h(i + 150)) * k;
        let x = (h(i + 140) * (w + 200. * k) + t * sp).rem_euclid(w + 200. * k) - 100. * k;
        let y = hgt * (0.76 + 0.2 * h(i + 160)) + (t * 0.6 + fi).sin() * 2. * k;
        let s = (7. + 4. * (y - hgt * 0.76) / (hgt * 0.2)) * k;
        let fl = 0.8 + 0.2 * (t * 5. + fi * 3.).sin();
        p.glow(x, y - s * 0.4, s * 5., 0xffa848, 0.3 * fl);
        p.pill(x, y + s * 2.2, s * 2.2, s * 0.5, 0xf0a850, 0.35 * fl);
        p.shape(
            &[
                (x - s * 1.3, y - s * 0.4),
                (x - s * 0.6, y + s * 0.5),
                (x + s * 0.6, y + s * 0.5),
                (x + s * 1.3, y - s * 0.4),
                (x + s * 0.4, y - s * 0.1),
                (x, y - s * 0.9),
                (x - s * 0.4, y - s * 0.1),
            ],
            FLOWER[i as usize % 3],
            0.95,
        );
        p.dot(x, y - s * 0.5, s * 0.3, 0xfff0c0, fl);
    }
    // A sampan rowed slowly across by a woman in a non la, a lantern on its bow.
    let x = (w * 0.3 + t * 7. * k).rem_euclid(w + 400. * k) - 200. * k;
    let y = hgt * 0.84 + (t * 0.8).sin() * 1.5 * k;
    let s = 50. * k;
    let hull = [(x - 1.5 * s, y - 0.25 * s), (x + 1.5 * s, y - 0.3 * s), (x + 1.1 * s, y + 0.12 * s), (x - 1.1 * s, y + 0.12 * s)];
    let mirror: Vec<P> = hull.iter().map(|q| (q.0, 2. * (y + 0.12 * s) - q.1)).collect();
    p.shape(&mirror, 0x0d0a1e, 0.45);
    p.shape(&hull, 0x1a1426, 1.);
    p.shape(&[(x - 0.5 * s, y - 0.25 * s), (x + 0.4 * s, y - 0.27 * s), (x + 0.3 * s, y - 0.62 * s), (x - 0.4 * s, y - 0.6 * s)], 0x241c30, 1.);
    let rx = x - 1.0 * s;
    let ph = (t * 0.9).sin() * 0.25;
    p.line(&[(rx, y - 0.3 * s), (rx + 0.05 * s, y - 1.0 * s)], 0.16 * s, 0x1a1426, 1.);
    p.shape(&[(rx - 0.38 * s, y - 0.98 * s), (rx + 0.05 * s, y - 1.28 * s), (rx + 0.48 * s, y - 0.98 * s)], 0x2a2236, 1.);
    p.line(&[(rx + 0.05 * s, y - 0.75 * s), (rx + 0.5 * s + ph * s, y + 0.15 * s)], 0.06 * s, 0x1a1426, 1.);
    silk_lantern(p, x + 1.25 * s, y - 0.62 * s, 0.2 * s, 0xd9622e, 1.0, false);
}

// ───────────────────────── Mt Fuji in spring ─────────────────────────

fn fuji(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let lake = hgt * 0.60;
    for i in 0..3u32 {
        let fi = i as f32;
        let x = (h(i + 5) * w * 1.4 + t * (5. + 2. * fi) * k).rem_euclid(w + 600. * k) - 300. * k;
        super::scenes::cloud_soft(p, x, hgt * (0.08 + 0.09 * fi), (34. + 16. * h(i + 9)) * k, 0xf0c2cc, 0.35 - 0.08 * fi);
    }
    for i in 0..36u32 {
        let fi = i as f32;
        let x = w * h(i + 100);
        let y = lake + 10. * k + (hgt * 0.24) * h(i + 200).powf(1.6);
        let near = (-((x - w * 0.74) / (160. * k + 0.4 * (y - lake))).powi(2)).exp();
        let a = (t * (0.7 + h(i + 300)) + fi * 2.1).sin().max(0.) * (0.12 + 0.5 * near);
        p.pill(x + (t * 0.3 + fi).sin() * 6. * k, y, (10. + 24. * h(i + 400)) * k, 2. * k, 0xfffaf4, a);
    }
    super::scenes::birds(p, t * 0.5, w * 0.6, hgt * 0.16, 4, 8. * k, 0x7a6070, 0.6, 21);
    // Petals falling from the cherry trees, more on the left.
    const PETAL: [u32; 3] = [0xf6c4d0, 0xf0a8bc, 0xfbe0e6];
    for i in 0..44u32 {
        let fi = i as f32;
        let (mut x, y) = fall(i, t, w, hgt, 34. * k, 0.6, 30. * k);
        if i % 2 == 1 {
            x *= 0.45;
        }
        x += (t * 1.2 + fi * 1.9).sin() * 26. * k;
        let rot = t * (1.0 + h(i + 9)) + fi;
        let s = (5. + 3. * h(i + 19)) * k;
        let pet = [
            (x + rot.cos() * s, y + rot.sin() * s),
            (x + (rot + 1.7).cos() * s * 0.55, y + (rot + 1.7).sin() * s * 0.55),
            (x - rot.cos() * s * 0.8, y - rot.sin() * s * 0.8),
            (x + (rot - 1.7).cos() * s * 0.55, y + (rot - 1.7).sin() * s * 0.55),
        ];
        p.shape(&pet, PETAL[i as usize % 3], 0.9);
    }
}

// ───────────────────────── Rainforest waterfall ─────────────────────────

const JG_FX: f32 = 0.5;
const JG_TOP: f32 = 0.20;
const JG_POOL: f32 = 0.66;

/// The fall's left and right edge at height `y`: it widens as it drops.
fn jungle_fall_edges(w: f32, hgt: f32, k: f32, y: f32) -> (f32, f32) {
    let u = (y - hgt * JG_TOP) / (hgt * (JG_POOL - JG_TOP));
    let hw = (46. + 30. * u) * k;
    (w * JG_FX - hw, w * JG_FX + hw)
}

fn jungle(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let (ft, pool) = (hgt * JG_TOP, hgt * JG_POOL);
    let span = pool - ft;
    // Water streaks running down the fall.
    for i in 0..34u32 {
        let u = h(i + 10);
        let sp = (150. + 90. * h(i + 20)) * k;
        let y = ft + (h(i + 30) * span + t * sp).rem_euclid(span);
        let (x0, x1) = jungle_fall_edges(w, hgt, k, y);
        let x = x0 + (x1 - x0) * (0.08 + 0.84 * u);
        let ln = (30. + 40. * h(i + 40)) * k;
        let a = (PI * (y - ft) / span).sin() * 0.7;
        p.pill(x, y, 3.2 * k, ln, if i % 3 != 0 { 0xffffff } else { 0x9ccfbe }, a);
    }
    // Spray and foam at the foot.
    for i in 0..14u32 {
        let ph = (t * 0.5 + h(i + 50)).rem_euclid(1.);
        let x = w * 0.5 + (h(i + 60) - 0.5) * 220. * k;
        let y = pool + 6. * k - ph * 50. * k;
        p.dot(x, y, (6. + 10. * ph) * k, 0xf4faf6, 0.5 * (1. - ph));
    }
    for i in 0..3u32 {
        let fi = i as f32;
        let x = w * 0.5 + (t * 0.15 + fi * 2.1).sin() * 160. * k;
        p.glow(x, pool - 20. * k - fi * 30. * k, (180. + 40. * fi) * k, 0xeef6ec, 0.22);
    }
    // Ripples on the stream.
    for i in 0..14u32 {
        let fi = i as f32;
        let y = pool + 40. * k + (hgt - pool - 40. * k) * h(i + 70);
        let x = w * 0.5 + (h(i + 80) - 0.5) * (240. * k + (y - pool) * 1.2);
        let a = (t * (0.8 + h(i + 90)) + fi * 2.0).sin().max(0.) * 0.4;
        p.pill(x + (t * 0.5 + fi).sin() * 6. * k, y, (14. + 20. * h(i + 95)) * k, 2.4 * k, 0xdcefe4, a);
    }
    // Vines hanging from the canopy, swaying.
    for (j, (vx, vl)) in [(0.10f32, 0.42f32), (0.16, 0.30), (0.87, 0.38), (0.93, 0.48)].into_iter().enumerate() {
        let fj = j as f32;
        let (x0, y0) = (w * vx, hgt * 0.02);
        let pts: Vec<P> = (0..11)
            .map(|q| {
                let u = q as f32 / 10.;
                let sw = (t * 0.7 + fj * 1.7).sin() * 22. * k * u * u;
                (x0 + sw + (u * 5. + fj).sin() * 6. * k, y0 + hgt * vl * u)
            })
            .collect();
        p.line(&pts, 3. * k, 0x123c2a, 1.);
        for q in (2..11).step_by(2) {
            let (x, y) = pts[q];
            let d = if q % 4 != 0 { 1. } else { -1. };
            leaf(p, x, y, 22. * k, 7. * k, PI / 2. - d * 0.9, 0x1d5038, 1., None, 0., 5);
        }
    }
    // A few leaves drifting down through the light.
    const DRIFT: [u32; 3] = [0x6a9a52, 0x8aa84a, 0x4f8a4c];
    for i in 0..5u32 {
        let fi = i as f32;
        let (mut x, y) = fall(i + 200, t, w * 0.5, hgt * 0.8, 26. * k, 0.4, 30. * k);
        x += w * 0.25 + (t * 0.9 + fi * 2.).sin() * 40. * k;
        leaf(p, x, y, 16. * k, 6. * k, t * 0.8 + fi, DRIFT[i as usize % 3], 0.9, None, 0., 5);
    }
}

// ───────────────────────── Phong Nha cave mouth ─────────────────────────

const PN_CX: f32 = 0.5;

fn phongnha(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let (cx, wl) = (w * PN_CX, hgt * 0.64);
    // Mist breathing in the cave mouth.
    for i in 0..4u32 {
        let fi = i as f32;
        let x = cx + (t * 0.08 + fi * 1.6).sin() * w * 0.12;
        let y = wl - (20. + 40. * fi) * k + (t * 0.13 + fi).sin() * 8. * k;
        p.glow(x, y, (160. + 50. * h(i + 3)) * k, 0xeef4e6, 0.14 + 0.04 * (t * 0.3 + fi).sin());
    }
    // Light on the river.
    for i in 0..30u32 {
        let fi = i as f32;
        let y = wl + 12. * k + (hgt - wl) * h(i + 20).powf(1.4);
        let spread = w * 0.08 + (y - wl) * 0.5;
        let x = cx + (h(i + 30) - 0.5) * 2. * spread;
        let a = (t * (0.7 + h(i + 40)) + fi * 1.9).sin().max(0.) * 0.5 * (1. - (y - wl) / (hgt - wl) * 0.6);
        p.pill(x + (t * 0.4 + fi).sin() * 6. * k, y, (14. + 30. * h(i + 50)) * k, 2.4 * k, 0xd8ecd4, a);
    }
    // The boat drifting slowly out and back: a rower in a non la, his oar dipping.
    let u = 0.5 + 0.5 * (t * 0.035).sin();
    let x = w * (0.40 + 0.16 * u);
    let y = hgt * 0.72 + (t * 0.9).sin() * 1.5 * k;
    let s = 40. * k;
    let hull = [(x - 1.6 * s, y - 0.32 * s), (x + 1.6 * s, y - 0.32 * s), (x + 1.2 * s, y + 0.1 * s), (x - 1.2 * s, y + 0.1 * s)];
    let mirror: Vec<P> = hull.iter().map(|q| (q.0, 2. * (y + 0.1 * s) - q.1)).collect();
    p.shape(&mirror, 0x061012, 0.5);
    p.shape(&hull, 0x081416, 1.);
    p.line(&[(x - 1.2 * s, y - 0.32 * s), (x + 1.2 * s, y - 0.32 * s)], 0.06 * s, 0x6f9a86, 0.5);
    for (bx, hh) in [(-0.6f32, 0.55f32), (0.3, 0.5)] {
        p.dot(x + bx * s, y - 0.32 * s - hh * s * 0.6, 0.18 * s, 0x081416, 1.);
        p.rect(x + bx * s - 0.16 * s, y - 0.32 * s - hh * s * 0.6, 0.32 * s, hh * s * 0.6, 0x081416, 1.);
        p.shape(
            &[
                (x + bx * s - 0.38 * s, y - 0.32 * s - hh * s * 0.6 - 0.1 * s),
                (x + bx * s, y - 0.32 * s - hh * s - 0.2 * s),
                (x + bx * s + 0.38 * s, y - 0.32 * s - hh * s * 0.6 - 0.1 * s),
            ],
            0x142624,
            1.,
        );
    }
    let ph = (t * 1.1).sin();
    p.line(&[(x + 0.35 * s, y - 0.6 * s), (x + 1.0 * s + ph * 0.25 * s, y + 0.35 * s)], 0.07 * s, 0x081416, 1.);
    p.pill(x + 1.05 * s + ph * 0.25 * s, y + 0.4 * s, (0.4 + 0.2 * ph.abs()) * s, 0.06 * s, 0xd8ecd4, 0.4);
    // A drip now and then from the stalactites.
    for i in 0..4u32 {
        let per = 3. + 2. * h(i + 60);
        let v = (t + h(i + 70) * per).rem_euclid(per) / per;
        let dx = w * (0.32 + 0.36 * h(i + 80));
        let dy = hgt * (0.14 + 0.14 * h(i + 90));
        if v < 0.4 {
            p.dot(dx, dy + v / 0.4 * (wl - dy) * 0.9, 2.2 * k, 0x9fc2b0, 0.6);
        } else {
            let r = (v - 0.4) * 60. * k;
            p.circle(dx, dy + (wl - dy) * 0.9 + 0.3 * (hgt - wl), r, 1.5 * k, 0x9fc2b0, 0.4 * (1. - v));
        }
    }
    super::scenes::birds(p, t * 0.4, w * 0.5, hgt * 0.30, 3, 5. * k, 0x4f6f5e, 0.6, 41);
}

// ───────────────────────── Under the sea, a reef ─────────────────────────

fn underwater(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    // Light dancing just under the surface.
    for i in 0..16u32 {
        let fi = i as f32;
        let x = h(i + 10) * w;
        let y = hgt * 0.02 + h(i + 20) * hgt * 0.08;
        let a = (t * (0.6 + h(i + 30)) + fi * 2.2).sin().max(0.) * 0.35;
        p.pill(x + (t * 0.5 + fi).sin() * 20. * k, y, (30. + 50. * h(i + 40)) * k, 3. * k, 0xe8fbf6, a);
    }
    // Kelp swaying from the sand at the sides.
    for (j, (kx, kh)) in [(0.03f32, 0.55f32), (0.055, 0.42), (0.20, 0.30), (0.96, 0.50), (0.985, 0.38)].into_iter().enumerate() {
        let fj = j as f32;
        let (x0, y0) = (w * kx, hgt * 0.92);
        let pts: Vec<P> = (0..9)
            .map(|q| {
                let u = q as f32 / 8.;
                let sw = (t * 0.6 + fj * 1.3 - u * 1.5).sin() * 30. * k * u;
                (x0 + sw, y0 - hgt * kh * u)
            })
            .collect();
        p.line(&pts, 7. * k, 0x4f7a3a, 1.);
        for q in (1..9).step_by(2) {
            let (x, y) = pts[q];
            let fq = q as f32;
            let d = if q % 4 == 1 { 1. } else { -1. };
            let hex = if d > 0. { 0x6a8f42 } else { 0x5a8238 };
            leaf(p, x, y, (36. - fq * 2.) * k, 9. * k, -PI / 2. + d * 0.8 + (t * 0.6 + fq).sin() * 0.15, hex, 0.95, None, 0., 5);
        }
    }
    // A school of small silver fish turning slowly through.
    let cxs = w + 600. * k;
    let bx = (t * 22. * k).rem_euclid(cxs) - 300. * k;
    let by = hgt * 0.42 + (t * 0.25).sin() * 40. * k;
    for i in 0..16u32 {
        let fi = i as f32;
        let fx = bx + (h(i + 50) - 0.5) * 220. * k + (t * 0.7 + fi).sin() * 8. * k;
        let fy = by + (h(i + 60) - 0.5) * 110. * k + (t * 0.9 + fi * 1.3).sin() * 6. * k;
        fish(p, fx, fy, (9. + 3. * h(i + 70)) * k, 1., if i % 3 != 0 { 0xbfe0e6 } else { 0x8fc2d0 }, 0.85, (t * 6. + fi).sin() * 0.15);
    }
    // A second school, further and bluer, going the other way.
    let bx = w + 300. * k - (t * 14. * k + w * 0.5).rem_euclid(cxs);
    for i in 0..10u32 {
        let fi = i as f32;
        let fx = bx + (h(i + 80) - 0.5) * 160. * k;
        let fy = hgt * 0.26 + (h(i + 90) - 0.5) * 70. * k + (t * 0.8 + fi).sin() * 5. * k;
        fish(p, fx, fy, 6. * k, -1., 0x5fa8c4, 0.7, (t * 6. + fi).sin() * 0.15);
    }
    // A few reef fish near the coral.
    for (i, (c, y0, sp)) in [(0xe8873au32, 0.74f32, 16f32), (0xe8c547, 0.80, 11.), (0xd96a5a, 0.68, 9.)].into_iter().enumerate() {
        let fi = i as f32;
        let d = if i % 2 == 0 { 1. } else { -1. };
        let x = (h(i as u32 + 100) * w + d * t * sp * k).rem_euclid(w + 200. * k) - 100. * k;
        let y = hgt * y0 + (t * 0.5 + fi * 2.).sin() * 14. * k;
        fish(p, x, y, 16. * k, d, c, 1., (t * 4. + fi).sin() * 0.12);
        p.dot(x + d * 9. * k, y - 2. * k, 2. * k, 0x1a2a30, 1.);
    }
    // Bubbles rising and wobbling.
    for i in 0..20u32 {
        let fi = i as f32;
        let (mut x, y) = rise(i, t, w, hgt * 0.9, 30. * k, 30.);
        x += (t * 1.4 + fi * 2.1).sin() * 6. * k;
        let r = (2.5 + 4. * h(i + 110)) * k;
        p.circle(x, y, r, 1.3 * k, 0xdff6f6, 0.55);
    }
}

// ───────────────────────── Sky islands ─────────────────────────

fn skyislands(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..4u32 {
        let fi = i as f32;
        let x = (h(i + 5) * w * 1.4 + t * (5. + 3. * fi) * k).rem_euclid(w + 600. * k) - 300. * k;
        super::scenes::cloud_soft(p, x, hgt * (0.12 + 0.13 * fi), (36. + 20. * h(i + 9)) * k, 0xffffff, 0.8 - 0.12 * fi);
    }
    // Small rocks and a little island bobbing.
    for (i, (x, y, s)) in [(0.60f32, 0.66f32, 70f32), (0.15, 0.70, 46.), (0.66, 0.50, 30.), (0.92, 0.70, 40.), (0.10, 0.40, 26.)].into_iter().enumerate() {
        let bob = (t * 0.5 + i as f32 * 1.7).sin() * 8. * k;
        let (cx, top, wd) = (w * x, hgt * y + bob, s * 2. * k);
        p.shape(&[(cx - wd / 2., top + 4. * k), (cx + wd / 2., top + 4. * k), (cx + wd * 0.15, top + s * 1.3 * k), (cx - wd * 0.1, top + s * 1.0 * k)], 0x7a5e52, 1.);
        p.shape(&[(cx - wd / 2., top + 4. * k), (cx, top + 6. * k), (cx - wd * 0.1, top + s * 1.0 * k)], 0xb08c6c, 0.6);
        p.pill(cx, top + 2. * k, wd * 1.04, 10. * k, 0x7fb35a, 1.);
        p.pill(cx - wd * 0.15, top, wd * 0.5, 4. * k, 0xb6d886, 0.7);
        if i == 0 {
            tree_round(p, cx + 10. * k, top + 2. * k, 56. * k, 0x6aa24e, 0x6a4a3a);
        }
    }
    // The stream's water running down.
    for i in 0..10u32 {
        let y = hgt * 0.51 + (h(i + 40) * hgt * 0.35 + t * 90. * k).rem_euclid(hgt * 0.35);
        p.pill(w * 0.505 + 14. * k, y, 4. * k, 26. * k, 0xffffff, 0.6 * (1. - (y - hgt * 0.51) / (hgt * 0.35)));
    }
    super::scenes::birds(p, t * 0.6, w * 0.55, hgt * 0.2, 5, 8. * k, 0x4a6a80, 0.7, 61);
}
