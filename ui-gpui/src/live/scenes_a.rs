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

/// The sun still stands on the ridge, so the sky is too bright for stars: only clouds and birds move in it.
fn sunset(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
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

/// The lower edge of the curtain in scene-aurora.svg (its #aur-a-edge), and of the fold behind it (#aur-b-edge), as
/// their cubic pieces: the motion has to start where the still picture's edge is.
const AU_EDGE: [[P; 4]; 4] = [
    [(-60., 560.), (100., 520.), (400., 450.), (620., 405.)],
    [(620., 405.), (760., 377.), (860., 330.), (940., 280.)],
    [(940., 280.), (990., 250.), (1040., 240.), (1120., 232.)],
    [(1120., 232.), (1300., 215.), (1500., 190.), (1680., 170.)],
];
const AU_FOLD: [[P; 4]; 2] = [
    [(860., 300.), (930., 330.), (1020., 352.), (1110., 350.)],
    [(1110., 350.), (1200., 348.), (1300., 320.), (1420., 290.)],
];

/// Points along cubic pieces, in picture units.
fn au_points(pieces: &[[P; 4]]) -> Vec<P> {
    let mut out = Vec::with_capacity(pieces.len() * 16 + 1);
    for (n, c) in pieces.iter().enumerate() {
        for s in usize::from(n > 0)..=16 {
            let u = s as f32 / 16.;
            let v = 1. - u;
            let (a, b, cc, d) = (v * v * v, 3. * v * v * u, 3. * v * u * u, u * u * u);
            out.push((a * c[0].0 + b * c[1].0 + cc * c[2].0 + d * c[3].0, a * c[0].1 + b * c[1].1 + cc * c[2].1 + d * c[3].1));
        }
    }
    out
}

/// The y of a line through points (x rising) at `x`, or None past its ends.
fn au_at(pts: &[P], x: f32) -> Option<f32> {
    let i = pts.windows(2).position(|s| x >= s[0].0 && x <= s[1].0)?;
    let (a, b) = (pts[i], pts[i + 1]);
    Some(a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0).max(0.001))
}

/// The aurora moving: rays that brighten in waves running along the curtain (an aurora's rays drift sideways and
/// flare in seconds), the lower edge flickering, the stars above the ridge only scintillating a little, the lake's
/// ripples catching the curtain, and now and then a meteor: a short-lived streak with a bright head and a tail that
/// thins, which flares and burns out in well under a second.
fn aurora(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let sea = hgt * AU_SEA;
    // Stars: only above the mountains (their peaks stand at picture y 440 and lower), a gentle scintillation.
    for i in 0..34u32 {
        let (x, y) = (h(5 + i) * 1600., h(5 + i + 41) * 400.);
        let a = 0.55 * (0.7 + 0.3 * (t * (1.3 + h(i + 88) * 2.2) + i as f32 * 2.3).sin()) * (1. - 0.4 * y / 400.);
        p.dot(x * k, y * k, (0.8 + 0.9 * h(i + 127)) * k, 0xf6f2e4, a);
    }
    let edge = au_points(&AU_EDGE);
    let fold = au_points(&AU_FOLD);
    // Brightness waves along the curtain: two trains at different speeds, their sum flaring where they meet.
    let wave = |x: f32, s: f32| {
        let a = (x * 0.011 - t * (0.9 + 0.2 * s)).sin();
        let b = (x * 0.027 + t * 0.55 + s * 3.1).sin();
        (0.5 + 0.35 * a + 0.25 * b).clamp(0., 1.)
    };
    for (pts, n, seed, top) in [(&edge, 70u32, 300u32, 230.), (&fold, 26, 400, 150.)] {
        let (x0, x1) = (pts[0].0.max(-20.), pts[pts.len() - 1].0.min(1620.));
        for i in 0..n {
            let fi = i as f32;
            // Each ray drifts along the curtain and comes round again at the other end.
            let drift = (8. + 14. * h(i + seed + 1)) * if i % 3 == 0 { -1. } else { 1. };
            let x = x0 + (h(i + seed) * (x1 - x0) + t * drift).rem_euclid(x1 - x0);
            let Some(y) = au_at(pts, x) else { continue };
            let ln = top * (0.5 + 0.8 * h(i + seed + 2));
            let flare = wave(x, fi).powi(2) * (0.6 + 0.4 * (t * (1.7 + 2. * h(i + seed + 4)) + fi).sin().abs());
            let a = (0.06 + 0.16 * h(i + seed + 3)) * flare;
            let wd = (1.5 + 4.5 * h(i + seed + 5)) * k;
            // Brightest just above the edge, fading upward; nothing under the edge.
            p.grad(x * k - wd / 2., (y - ln) * k, wd, (ln - 2.) * k, 180., (0x9cf7b4, 0.), (0xc9ffd8, a));
        }
    }
    // The lower edge flickering: short pieces of it brightening as the waves run past.
    for s in edge.windows(2).step_by(2) {
        let mx = (s[0].0 + s[1].0) / 2.;
        let a = 0.22 * wave(mx, 0.).powi(3);
        if a > 0.01 {
            p.line(&[(s[0].0 * k, (s[0].1 - 3.) * k), (s[1].0 * k, (s[1].1 - 3.) * k)], 2.2 * k, 0xd8ffe2, a);
        }
    }
    // Ripples on the lake catching the curtain: the whole sky glows, so they are spread across the water.
    glints(p, t, 26, w * 0.12, w * 0.9, sea + 6. * k, hgt * 0.95, w * 0.55, 520. * k, k, 0x8fe6b0, 0.22, 100);
    au_meteor(p, t, k);
}

/// One meteor every half-minute or so, at a time and place each period picks.
fn au_meteor(p: &mut Pen, t: f32, k: f32) {
    const PERIOD: f32 = 34.;
    let c = (t / PERIOD).floor();
    let n = c as i64 as u32;
    let life = 0.45 + 0.4 * h(n.wrapping_add(910));
    let start = h(n.wrapping_add(911)) * (PERIOD - 1.);
    let v = (t - c * PERIOD - start) / life;
    if !(0. ..1.).contains(&v) {
        return;
    }
    // Where it starts and where it goes: high in the sky, slanting down, ending well above the ridge.
    let (sx, sy) = (200. + 1100. * h(n.wrapping_add(912)), 40. + 150. * h(n.wrapping_add(913)));
    let ang = (0.25 + 0.45 * h(n.wrapping_add(914))) * if h(n.wrapping_add(915)) < 0.5 { 1. } else { -1. };
    let run = 260. + 160. * h(n.wrapping_add(916));
    let (dx, dy) = (ang.signum() * ang.abs().cos(), ang.abs().sin());
    let head = (sx + dx * run * v, sy + dy * run * v);
    // Flares quickly, then burns out.
    let bright = if v < 0.25 { v / 0.25 } else { 1. - ((v - 0.25) / 0.75).powf(1.6) };
    let tail = 90. * (0.3 + 0.7 * v.min(0.6) / 0.6);
    for s in 0..6 {
        let (u0, u1) = (s as f32 / 6., (s + 1) as f32 / 6.);
        let a0 = (head.0 - dx * tail * u0, head.1 - dy * tail * u0);
        let a1 = (head.0 - dx * tail * u1, head.1 - dy * tail * u1);
        let fade = (1. - u0).powi(2);
        p.line(&[(a0.0 * k, a0.1 * k), (a1.0 * k, a1.1 * k)], (1.8 - 1.3 * u0) * k, 0xf2fbff, 0.85 * bright * fade);
    }
    p.dot(head.0 * k, head.1 * k, 1.6 * k, 0xffffff, 0.95 * bright);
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
    // Under a full moon and the city's glow only the brightest few stars show, high up.
    twinkles(p, t, w, hgt * 0.16, 5, 61, k, 0xf6f2e4, 0.5);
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
    // The ground is in full sun, so the eye catches only a handful of the brightest stars.
    twinkles(p, t, w, hgt * 0.3, 6, 91, k, 0xf6f2e4, 0.5);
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
