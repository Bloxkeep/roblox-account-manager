//! What moves over the redrawn theme pictures, batch B (snow, desert, meadow, savanna, terraces, Da Lat): drawn
//! from the time alone, in the picture's 1600 × 1000 space scaled by `k`, over the theme's scene-*.svg.
//! Ported one call for one call from the design script's `<id>_move` functions (scenes_b.py).
use std::f32::consts::PI;

use crate::pages::deco::{
    Pen,
    art::{fall, h, hill_y},
};

use super::scenes::{birds, cloud_soft};

/// The redrawn pictures of batch B that move.
pub(super) const IDS: [&str; 6] = ["snow", "desert", "meadow", "savanna", "terraces", "dalat"];

pub(super) fn of(id: &str) -> Option<super::scenes::Move> {
    Some(match id {
        "snow" => snow,
        "desert" => desert,
        "meadow" => meadow,
        "savanna" => savanna,
        "terraces" => terraces,
        "dalat" => dalat,
        _ => return None,
    })
}

// ───────────────────────── Snowy mountains ─────────────────────────

fn snow(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    // A thin cloud or two crossing the high sky.
    for i in 0..2u32 {
        let fi = i as f32;
        let x = (h(i + 41) * w + t * (5. + 3. * fi) * k).rem_euclid(w + 700. * k) - 350. * k;
        cloud_soft(p, x, hgt * (0.12 + 0.1 * fi), (34. + 10. * fi) * k, 0xffffff, 0.55);
    }
    // Powder lifting off the middle peak's crest, carried right.
    let (px, py) = (w * 0.49, hgt * 0.71 - 210. * k);
    for i in 0..18u32 {
        let a = (t * 0.22 + h(i + 60)).rem_euclid(1.);
        let x = px + a * (120. + 80. * h(i + 61)) * k;
        let y = py + a * a * 40. * k - (a * PI).sin() * 10. * k + (h(i + 62) - 0.5) * 14. * k;
        p.dot(x, y, (1.2 + 1.6 * h(i + 63)) * k, 0xffffff, (a * PI).sin() * 0.55);
    }
    // Snow: small far flakes slow, bigger near ones quicker, each swaying.
    for i in 0..120u32 {
        let fi = i as f32;
        let near = h(i + 300);
        let (mut x, y) = fall(i, t, w, hgt, (22. + 40. * near) * k, 0.25, 20. * k);
        x += (t * (0.5 + h(i + 310)) + fi).sin() * 14. * k;
        p.dot(x, y, (1.1 + 2.6 * near.powi(2)) * k, 0xffffff, 0.55 + 0.4 * near);
    }
}

// ───────────────────────── Desert dunes ─────────────────────────

/// A dune's crest: x (fraction of w), height, left run, right run.
type Crest = (f32, f32, f32, f32);

/// Each layer: foot (fraction of h), lit colour, shade colour, and its crests.
const DS_LAYERS: [(f32, u32, u32, &[Crest]); 4] = [
    (0.60, 0xf3d1a4, 0xe8bd8f, &[(0.08, 40., 260., 150.), (0.42, 66., 360., 170.), (0.80, 50., 300., 160.), (1.05, 44., 220., 140.)]),
    (0.70, 0xedbd86, 0xdca06b, &[(0.22, 86., 420., 200.), (0.63, 70., 380., 190.), (0.98, 92., 360., 220.)]),
    (0.82, 0xe2a56b, 0xc9834f, &[(0.02, 92., 300., 260.), (0.47, 128., 520., 240.), (0.90, 110., 420., 260.)]),
    (0.97, 0xd59257, 0xb46a3c, &[(0.28, 170., 640., 320.), (0.86, 140., 460., 300.)]),
];

fn dune_bump(x: f32, c: Crest, w: f32, k: f32) -> f32 {
    let (px, ph, wl, wr) = (w * c.0, c.1 * k, c.2 * k * 1.35, c.3 * k * 1.25);
    if px - wl <= x && x <= px {
        let u = (x - (px - wl)) / wl;
        return ph * ((3. * u * u - 2. * u.powi(3)) * 0.78 + u * 0.22);
    }
    if px < x && x <= px + wr {
        return ph * (1. - (x - px) / wr).powf(1.7);
    }
    0.
}

fn dune_y(x: f32, li: usize, w: f32, hgt: f32, k: f32) -> f32 {
    let (foot, _, _, crests) = DS_LAYERS[li];
    let fl = li as f32;
    let top = crests.iter().map(|&c| dune_bump(x, c, w, k)).fold(f32::NEG_INFINITY, f32::max);
    hgt * foot - top - (10. + 4. * fl) * k * ((x / w * 5.3 + fl * 1.7).sin() + 0.5 * (x / w * 11. + fl).sin())
}

fn desert(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    // Heat shimmer over the far sand.
    for i in 0..16u32 {
        let fi = i as f32;
        let x = h(i + 5) * w + (t * 0.5 + fi).sin() * 22. * k;
        let y = hgt * (0.575 + 0.04 * h(i + 6));
        p.pill(x, y, (60. + 110. * h(i + 7)) * k, 2.2 * k, 0xfff4e2, 0.22 * (0.5 + 0.5 * (t * 1.7 + fi * 2.3).sin()));
    }
    // Sand blowing off the crests over their lee faces.
    let mut n = 0u32;
    for li in [1usize, 2, 3] {
        for &c in DS_LAYERS[li].3 {
            let px = w * c.0;
            if !(-0.05 * w < px && px < 1.02 * w) {
                continue;
            }
            let cy = dune_y(px, li, w, hgt, k);
            let sc = 0.6 + 0.25 * li as f32;
            for i in 0..13u32 {
                let a = (t * (0.25 + 0.1 * h(i + n * 20)) + h(i + n * 20 + 1)).rem_euclid(1.);
                let x = px + a * (90. + 80. * h(i + n * 20 + 2)) * k * sc;
                let y = cy + a * a * 36. * k * sc - (a * PI).sin() * 12. * k * sc + (h(i + n * 20 + 3) - 0.5) * 8. * k;
                p.dot(x, y, (0.9 + 1.2 * h(i + n * 20 + 4)) * k * sc, 0xfff0d8, (a * PI).sin() * 0.6);
            }
            n += 1;
        }
    }
    birds(p, t * 0.4, w * 0.62, hgt * 0.24, 2, 10. * k, 0x8a5a3a, 0.55, 21);
}

// ───────────────────────── Meadow ─────────────────────────

/// The stream's course in the still (dev/scenes/meadow.py), drawn through these points as a Catmull-Rom curve.
const MD_STREAM: [(f32, f32); 10] = [(560., 470.), (520., 520.), (600., 560.), (560., 610.), (430., 650.), (380., 700.), (460., 760.), (360., 810.), (160., 850.), (-30., 900.)];

/// A point `u` (0–1) along the stream, in the picture's space.
fn md_stream_at(u: f32) -> (f32, f32) {
    let n = MD_STREAM.len() - 1;
    let f = (u.clamp(0., 1.) * n as f32).min(n as f32 - 0.0001);
    let i = f as usize;
    let s = f - i as f32;
    let q = |j: isize| MD_STREAM[j.clamp(0, n as isize) as usize];
    let (p0, p1, p2, p3) = (q(i as isize - 1), q(i as isize), q(i as isize + 1), q(i as isize + 2));
    let c = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2. * b + (c - a) * s + (2. * a - 5. * b + 4. * c - d) * s * s + (3. * b - a - 3. * c + d) * s * s * s);
    (c(p0.0, p1.0, p2.0, p3.0), c(p0.1, p1.1, p2.1, p3.1))
}

fn meadow(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let s = w / 1600.;
    // High wind: thin streaks crossing the sky left to right, each fading in and out on its way.
    for i in 0..5u32 {
        let fi = i as f32;
        let span = w + 900. * k;
        let x0 = (h(i + 501) * span + t * (26. + 14. * h(i + 502)) * k).rem_euclid(span) - 600. * k;
        let y0 = (40. + 150. * h(i + 503)) * s;
        let len = (260. + 260. * h(i + 504)) * k;
        let life = ((x0 + 600. * k) / span * PI).sin();
        let pts: Vec<(f32, f32)> = (0..=12).map(|j| {
            let v = j as f32 / 12.;
            (x0 + v * len, y0 - (v * PI).sin() * 14. * k + v * 18. * k)
        }).collect();
        p.line(&pts, (1.6 + fi * 0.3) * k, 0xffffff, 0.55 * life);
    }
    birds(p, t * 0.45, w * 0.58, hgt * 0.22, 4, 8. * k, 0x2f5f74, 0.5, 31);
    // Glints running down the stream.
    for i in 0..9u32 {
        let u = (h(i + 520) + t * 0.035).rem_euclid(1.);
        let (x, y) = md_stream_at(u);
        let (x2, y2) = md_stream_at((u + 0.012).min(1.));
        let a = (u * PI).sin() * (0.5 + 0.5 * (t * 3. + i as f32 * 1.7).sin());
        p.line(&[(x * s, y * s - 1.5 * k), (x2 * s, y2 * s - 1.5 * k)], 2.2 * k, 0xe8fbff, 0.8 * a);
    }
    // The wild grass in the corner, leaning as gusts pass right to left, and its flowers nodding.
    const LIGHT: [u32; 5] = [0xf2a531, 0xf7cf4b, 0xb9c94a, 0xe8842c, 0x5f9e3a];
    const DEEP: [u32; 5] = [0xd9761f, 0xe0a52a, 0x7ea63a, 0xc45a1c, 0x2f6c2a];
    for i in 0..46u32 {
        let fi = i as f32;
        let bx = 940. + h(i + 540) * 660.;
        let tt = (bx - 900.) / 720.;
        let ln = (130. + 230. * h(i + 541)) * (0.45 + 0.75 * tt) * k;
        let gust = 0.5 + 0.5 * (t * 1.1 + bx / 1600. * 6.).sin();
        let lean = (-30. - 50. * gust + (t * 2.3 + fi).sin() * 6.) * k * (ln / (300. * k));
        let (x, y) = (bx * s, hgt + 4. * k);
        let wd = (4. + 6. * h(i + 542)) * k;
        let c = (x + lean * 0.2, y - ln * 0.5);
        let tip = (x + lean, y - ln);
        let side = |d: f32| -> Vec<(f32, f32)> { (0..=8).map(|j| { let v = j as f32 / 8.; let a = (1. - v) * (1. - v); let b = 2. * (1. - v) * v; let e = v * v; (a * (x + d) + b * (c.0 + d * 0.5) + e * tip.0, a * y + b * c.1 + e * tip.1) }).collect() };
        let mut blade = side(-wd);
        let mut back = side(wd);
        back.reverse();
        blade.extend(back);
        let n = i as usize % 5;
        p.shape(&blade, if i % 2 == 0 { LIGHT[n] } else { DEEP[n] }, 0.95);
    }
    for i in 0..9u32 {
        let fi = i as f32;
        let x = (1010. + h(i + 560) * 580.) * s;
        let ln = (220. + 200. * h(i + 561)) * k;
        let gust = 0.5 + 0.5 * (t * 1.1 + x / w * 6.).sin();
        let sway = (-18. - 26. * gust + (t * 1.7 + fi * 1.3).sin() * 5.) * k;
        let top = (x + sway, hgt - ln);
        p.line(&[(x, hgt), (x + sway * 0.3, hgt - ln * 0.5), top], 2.4 * k, 0x4f8f34, 0.95);
        match i % 3 {
            0 => {
                for j in 0..8 {
                    let a = j as f32 / 8. * 2. * PI + t * 0.2;
                    p.shape(&[top, (top.0 + (a - 0.28).cos() * 14. * k, top.1 + (a - 0.28).sin() * 10. * k), (top.0 + (a + 0.28).cos() * 14. * k, top.1 + (a + 0.28).sin() * 10. * k)], 0x3f6fd6, 1.);
                }
                p.dot(top.0, top.1, 3.6 * k, 0x24357a, 1.);
            }
            1 => {
                p.dot(top.0 - 4.5 * k, top.1, 8. * k, 0xe2401f, 1.);
                p.dot(top.0 + 4.5 * k, top.1, 8. * k, 0xf05a2a, 1.);
                p.dot(top.0, top.1 - 3.5 * k, 7. * k, 0xf46a33, 1.);
                p.dot(top.0, top.1, 2.8 * k, 0x3a1a10, 1.);
            }
            _ => {
                for j in 0..10 {
                    let a = j as f32 / 10. * 2. * PI;
                    p.dot(top.0 + a.cos() * 7. * k, top.1 + a.sin() * 5. * k, 3. * k, 0xffffff, 1.);
                }
                p.dot(top.0, top.1, 3.6 * k, 0xf5c22c, 1.);
            }
        }
    }
}

// ───────────────────────── Savanna ─────────────────────────

fn savanna(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..14u32 {
        let fi = i as f32;
        let x = h(i + 15) * w + (t * 0.45 + fi).sin() * 24. * k;
        let y = hgt * (0.635 + 0.03 * h(i + 16));
        p.pill(x, y, (50. + 110. * h(i + 17)) * k, 2. * k, 0xfff1d8, 0.25 * (0.5 + 0.5 * (t * 1.5 + fi * 2.1).sin()));
    }
    birds(p, t * 0.5, w * 0.4, hgt * 0.32, 6, 9. * k, 0x6a3c22, 0.6, 41);
    // Dry grass tufts on the near ground, leaning as the wind comes through.
    const TUFT: [u32; 3] = [0x8a5428, 0x9e6530, 0x7a4a24];
    for i in 0..40u32 {
        let fi = i as f32;
        let x = h(i + 800) * w;
        let y0 = hill_y(x, w, hgt * 0.84, 12. * k, 0.9, 2.3);
        let y = y0 + 10. * k + h(i + 810).powf(0.8) * (hgt - y0);
        let ln = (16. + 22. * h(i + 820)) * k * (0.6 + 0.7 * (y - y0) / (hgt - y0 + 1.));
        let g = 0.5 + 0.5 * (t * 0.8 - x / w * 4.).sin();
        let c = TUFT[i as usize % 3];
        for j in [-1f32, 0., 1.] {
            let sw = (0.06 + 0.22 * g) * ln + j * 0.12 * ln + (t * 2. + fi).sin() * 0.03 * ln;
            let l2 = ln * (1. - 0.2 * j.abs());
            p.line(&[(x + j * 2. * k, y), (x + sw * 0.3, y - l2 * 0.5), (x + sw, y - l2)], 1.5 * k, c, 0.8);
        }
    }
}

// ───────────────────────── Rice terraces ─────────────────────────

/// A dome: x0, x1, foot, height (fractions), terrace step (px), seed, haze.
type Dome = (f32, f32, f32, f32, f32, f32, f32);

const TR_HILLS: [Dome; 3] =
    [(-0.25, 0.70, 1.02, 0.56, 17., 1., 0.30), (0.38, 1.25, 1.00, 0.44, 20., 2., 0.16), (-0.22, 0.86, 1.12, 0.36, 28., 3., 0.0)];

fn dome_y(x: f32, hill: Dome, w: f32, hgt: f32) -> f32 {
    let (x0, x1, foot, hg, _, seed, _) = hill;
    let u = (x - w * x0) / (w * (x1 - x0));
    if u <= 0. || u >= 1. {
        return hgt * foot;
    }
    hgt * foot - hgt * hg * (PI * u).sin().powf(0.9) * (1. + 0.05 * (u * 7. + seed).sin())
}

/// The terrace edges of a dome: its top line copied downward, a step lower each time (wider toward us).
fn terrace_lines(hill: Dome, _w: f32, hgt: f32, k: f32) -> Vec<(u32, f32)> {
    let (_, _, foot, hg, step, _, _) = hill;
    let top = hgt * foot - hgt * hg;
    let mut out = Vec::new();
    let mut off = 0.;
    let mut j = 0u32;
    // `step * k > 0.` only guards against a frozen loop on a zero-sized picture.
    while top + off < hgt && step * k > 0. {
        out.push((j, off));
        off += step * k * (1. + 0.03 * j as f32);
        j += 1;
    }
    out
}

fn terraces(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..2u32 {
        let fi = i as f32;
        let x = (h(i + 23) * w + t * (6. + 3. * fi) * k).rem_euclid(w + 700. * k) - 350. * k;
        cloud_soft(p, x, hgt * (0.12 + 0.1 * fi), (40. + 10. * fi) * k, 0xfffaf0, 0.7);
    }
    // Mist drifting in the valley below the far ranges.
    for i in 0..3u32 {
        let fi = i as f32;
        let x = (h(i + 33) * w + t * (5. + 2. * fi) * k).rem_euclid(w + 800. * k) - 400. * k;
        p.glow(x, hgt * (0.60 + 0.03 * fi), 220. * k, 0xfff8ea, 0.22);
    }
    // Wind running across the ripe rice: light passing along the near terraces.
    let mut n = 0u32;
    for hi in [1usize, 2] {
        let hill = TR_HILLS[hi];
        for (j, off) in terrace_lines(hill, w, hgt, k).into_iter().skip(1).step_by(2) {
            for m in 0..9u32 {
                let x = w * (hill.0 + (hill.1 - hill.0) * (m as f32 + 0.5 * (j % 2) as f32 + 0.25) / 9.5);
                let y = dome_y(x, hill, w, hgt) + off + 6. * k;
                if y > hgt + 5. || n >= 110 {
                    continue;
                }
                let g = (x / w * 5.0 - t * 0.9 + j as f32 * 0.25).sin();
                if g < 0.3 {
                    continue;
                }
                p.pill(x, y, (36. + 30. * (y / hgt)) * k, 3. * k, 0xfff3c8, (g - 0.3) * 0.5);
                n += 1;
            }
        }
    }
    // Cooking smoke from the stilt house.
    let hx = w * 0.70;
    let hy = dome_y(hx, TR_HILLS[1], w, hgt) + 92. * k - 46. * k * 1.85;
    for i in 0..9u32 {
        let a = (t * 0.12 + i as f32 / 9.).rem_euclid(1.);
        p.dot(
            hx - 10. * k + a * 60. * k + (t * 0.7 + a * 5.).sin() * 8. * k,
            hy - a * 150. * k,
            (5. + 14. * a) * k,
            0xf6efe2,
            0.35 * (1. - a) * (a * 6.).min(1.),
        );
    }
    birds(p, t * 0.5, w * 0.35, hgt * 0.18, 4, 8. * k, 0x6a5232, 0.55, 51);
}

// ───────────────────────── Da Lat lake ─────────────────────────

const DL_SHORE: f32 = 0.635;
const DL_SUN: (f32, f32) = (0.30, 0.26);

fn dalat(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let shore = hgt * DL_SHORE;
    // Mist sliding along the shore and over the water.
    for i in 0..6u32 {
        let x = (h(i + 70) * w * 1.4 + t * (5. + 2. * h(i + 71)) * k).rem_euclid(w + 700. * k) - 350. * k;
        p.glow(x, shore + (-30. + 70. * h(i + 72)) * k, (200. + 80. * h(i + 73)) * k, 0xf7f8f2, 0.30);
    }
    for i in 0..36u32 {
        let fi = i as f32;
        let u = h(i + 100);
        let x = w * u;
        let y = shore + 14. * k + (hgt * 0.3) * h(i + 200).powf(1.5);
        let near = (-((x - w * DL_SUN.0) / (160. * k + 0.4 * (y - shore))).powi(2)).exp();
        let a = (t * (0.7 + h(i + 300)) + fi * 2.1).sin().max(0.) * (0.12 + 0.45 * near);
        p.pill(x + (t * 0.3 + fi).sin() * 6. * k, y, (10. + 24. * h(i + 400)) * k * (0.6 + (y - shore) / (hgt * 0.4)), 2. * k, 0xfffcf2, a);
    }
    // A rowing boat drifting across.
    let bx = (w * 0.42 + t * 5. * k).rem_euclid(w + 300. * k) - 150. * k;
    let by = hgt * 0.80 + (t * 0.9).sin() * 1.5 * k;
    p.shape(&[(bx - 46. * k, by - 8. * k), (bx + 50. * k, by - 10. * k), (bx + 36. * k, by + 4. * k), (bx - 36. * k, by + 4. * k)], 0x5a3e2c, 1.);
    p.pill(bx - 4. * k, by - 22. * k, 12. * k, 26. * k, 0x3e4a44, 1.);
    p.dot(bx - 4. * k, by - 38. * k, 6. * k, 0x3e4a44, 1.);
    let oar = (t * 1.2).sin() * 0.3;
    p.line(&[(bx - 4. * k, by - 20. * k), (bx + 30. * k * oar.cos(), by + 6. * k)], 2. * k, 0x4a3426, 1.);
    p.shape(&[(bx - 46. * k, by + 6. * k), (bx + 50. * k, by + 8. * k), (bx + 36. * k, by + 16. * k), (bx - 36. * k, by + 14. * k)], 0x5d7d70, 0.3);
    birds(p, t * 0.5, w * 0.62, hgt * 0.22, 3, 8. * k, 0x4f625a, 0.55, 61);
}
