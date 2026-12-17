//! Banner themes, batch 1: drawn whole from t (no kept state), each one fn of (p, t, w, hgt, k).
//! The picture sits at the banner's bottom left, so what stands on the ground stands right of it.
#![allow(dead_code)]
use super::{art::*, Pen};
use super::rings_a::{blossom, envelope, heart_full, moon, pumpkin, spider, bat};
use super::rings_b::{flake, petal, planet, rocket, round_lantern, sakura};

pub(crate) const XMAS_BULBS: [u32; 5] = [0xff4d5e, 0xffd166, 0x3ddc84, 0x4db8ff, 0xff8ad8];

/// A string of outlined bulbs swinging along the banner's top.
pub(crate) fn xmas_lights(p: &mut Pen, t: f32, w: f32, k: f32) {
    let (span, sag) = (150. * k, 20. * k);
    let mut i = 0usize;
    let mut x0 = -20. * k;
    while x0 < w {
        let x1 = x0 + span;
        let at = |u: f32| -> P {
            ((1. - u).powi(2) * x0 + 2. * u * (1. - u) * (x0 + x1) / 2. + u * u * x1, -2. + 2. * u * (1. - u) * sag * 2.)
        };
        let pts: Vec<P> = (0..13).map(|j| at(j as f32 / 12.)).collect();
        p.line(&pts, 2.2 * k, 0x1d3b27, 1.);
        for j in 1..5 {
            let (x, y) = at(j as f32 / 5.);
            let hx = XMAS_BULBS[i % 5];
            let b = 0.35 + 0.65 * (t * 3.2 - i as f32 * 0.9).sin().max(0.);
            i += 1;
            p.rect(x - 2.6 * k, y, 5.2 * k, 5. * k, 0x2b2f36, 1.);
            p.glow(x, y + 11. * k, 16. * k, hx, 0.8 * b);
            p.pill(x, y + 11. * k, 11. * k, 16. * k, RIM, 1.);
            p.pill(x, y + 11. * k, 8. * k, 13. * k, hx, 0.55 + 0.45 * b);
            p.pill(x - 1.6 * k, y + 8.5 * k, 2.4 * k, 5. * k, 0xffffff, 0.5 * b);
        }
        x0 = x1;
    }
}

// ======================= Christmas =======================
pub(crate) const PINE: u32 = 0x2f7d4f;
pub(crate) const PINE_D: u32 = 0x1e5a38;
pub(crate) const SNOWC: u32 = 0xffffff;

pub(crate) fn pine(p: &mut Pen, x: f32, base: f32, s: f32, t: f32, ow: f32, seed: u32) {
    p.rect(x - 0.09 * s, base - 0.25 * s, 0.18 * s, 0.27 * s, 0x6b4a2a, 1.);
    for (y0, wd) in [(-0.25f32, 0.62f32), (-0.62, 0.48), (-0.95, 0.34)] {
        let top = base + (y0 - 0.55) * s;
        let foot = base + y0 * s;
        blob(p, &[(x - wd * s, foot), (x + wd * s, foot), (x, top)], PINE, ow, 1.);
        p.shape(&[(x + 0.04 * s, top + 0.08 * s), (x + wd * s * 0.9, foot - 0.02 * s), (x + wd * s * 0.25, foot - 0.02 * s)], PINE_D, 1.);
        // snow on each tier's top
        let mut cap = vec![(x, top)];
        for u in [0.35f32, 0.5] {
            cap.push((x + wd * s * u, top + (foot - top) * u + 0.04 * s * (u * 9.).sin()));
        }
        cap.push((x + wd * s * 0.42, top + (foot - top) * 0.5 + 0.1 * s));
        cap.push((x - wd * s * 0.42, top + (foot - top) * 0.5 + 0.1 * s));
        for u in [0.5f32, 0.35] {
            cap.push((x - wd * s * u, top + (foot - top) * u));
        }
        p.shape(&cap, SNOWC, 0.95);
    }
    for j in 0..5u32 {
        let (u, v) = (h(seed * 9 + j), h(seed * 9 + j + 40));
        let y = base - 0.2 * s - v * 1.0 * s;
        let half = (0.62 - 0.3 * v) * s * 0.8;
        let bx = x + (u * 2. - 1.) * half;
        let b = 0.4 + 0.6 * (t * 2.5 + j as f32 * 1.7 + seed as f32).sin().max(0.);
        let c = XMAS_BULBS[((j + seed) % 5) as usize];
        p.glow(bx, y, 7., c, 0.6 * b);
        p.dot(bx, y, 2.6, c, 0.6 + 0.4 * b);
    }
    let star: Vec<P> = (0..10)
        .map(|i| {
            let a = -PI / 2. + i as f32 * TAU / 10.;
            let r = if i % 2 == 0 { 0.16 * s } else { 0.07 * s };
            (x + a.cos() * r, base - 1.52 * s + a.sin() * r)
        })
        .collect();
    if seed == 1 {
        p.glow(x, base - 1.52 * s, 0.5 * s, 0xffd166, 0.4 + 0.2 * (t * 2.).sin());
        blob(p, &star, 0xffd166, ow, 1.);
    }
}

pub(crate) fn snowman(p: &mut Pen, x: f32, base: f32, s: f32, t: f32, ow: f32) {
    let wave = (t * 3.2).sin();
    p.line(&[(x - 0.42 * s, base - 1.15 * s), (x - 0.85 * s, base - 1.4 * s), (x - 0.98 * s, base - 1.38 * s)], ow * 1.3, 0x6b4a2a, 1.);
    let arm = rotp(&[(x + 0.42 * s, base - 1.15 * s), (x + 0.85 * s, base - 1.5 * s), (x + 0.97 * s, base - 1.6 * s)], -0.25 * wave, x + 0.42 * s, base - 1.15 * s);
    p.line(&arm, ow * 1.3, 0x6b4a2a, 1.);
    ring_dot(p, x, base - 0.5 * s, 0.55 * s, 0xf4f8ff, ow, 1.);
    p.shape(&ell(x + 0.18 * s, base - 0.42 * s, 0.3 * s, 0.38 * s, 18, 0.), 0xd6e2f2, 0.8);
    ring_dot(p, x, base - 1.2 * s, 0.42 * s, 0xf4f8ff, ow, 1.);
    p.shape(&ell(x + 0.15 * s, base - 1.13 * s, 0.22 * s, 0.28 * s, 18, 0.), 0xd6e2f2, 0.8);
    for j in 0..3 {
        p.dot(x, base - 1.05 * s - j as f32 * -0.17 * s + 0.1 * s, 0.05 * s, RIM, 1.);
    }
    ring_dot(p, x, base - 1.72 * s, 0.32 * s, 0xf4f8ff, ow, 1.);
    let blink = t.rem_euclid(3.5) > 3.35;
    for sx in [-1f32, 1.] {
        if blink {
            p.line(&[(x + sx * 0.12 * s - 0.05 * s, base - 1.77 * s), (x + sx * 0.12 * s + 0.05 * s, base - 1.77 * s)], ow * 0.8, RIM, 1.);
        } else {
            p.dot(x + sx * 0.12 * s, base - 1.78 * s, 0.045 * s, RIM, 1.);
        }
    }
    blob(p, &[(x, base - 1.72 * s), (x + 0.34 * s, base - 1.66 * s), (x, base - 1.64 * s)], 0xff8a2b, ow * 0.7, 1.);
    // scarf, its loose end flapping
    p.pill(x, base - 1.46 * s, 0.62 * s, 0.14 * s, RIM, 1.);
    p.pill(x, base - 1.46 * s, 0.58 * s, 0.1 * s, 0xd8343f, 1.);
    let end = [
        (x + 0.15 * s, base - 1.46 * s),
        (x + 0.22 * s + 0.05 * s * wave, base - 1.1 * s),
        (x + 0.36 * s + 0.06 * s * wave, base - 1.12 * s),
        (x + 0.28 * s, base - 1.46 * s),
    ];
    blob(p, &end, 0xd8343f, ow * 0.8, 1.);
    // hat
    blob(p, &[(x - 0.36 * s, base - 1.98 * s), (x + 0.36 * s, base - 1.98 * s), (x + 0.36 * s, base - 1.92 * s), (x - 0.36 * s, base - 1.92 * s)], 0x2b2f36, ow, 1.);
    blob(p, &[(x - 0.22 * s, base - 1.98 * s), (x + 0.22 * s, base - 1.98 * s), (x + 0.2 * s, base - 2.36 * s), (x - 0.2 * s, base - 2.36 * s)], 0x2b2f36, ow, 1.);
    p.rect(x - 0.21 * s, base - 2.08 * s, 0.42 * s, 0.07 * s, 0xd8343f, 1.);
}

pub(crate) fn th_xmas(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    if p.scene {
        p.grad(0., 0., w, hgt, 180., (0x0b1d45, 0.75), (0x23407a, 0.55));
        for i in 0..7 {
            let f = i as f32;
            let x = w * (0.08 + 0.14 * f) + (t * 0.13 + f * 1.7).sin() * 30. * k;
            let y = hgt * (0.4 + 0.22 * (t * 0.09 + f * 2.3).sin());
            p.glow(x, y, (44. + 16. * (f * 1.3).sin()) * k, XMAS_BULBS[i % 5], 0.14 + 0.06 * (t * 0.8 + f).sin());
        }
        p.hills(w, hgt - 58. * k, 10. * k, 1.6, 0.4, hgt, 0xa9c4e6, 0.55);
        for (j, (u, s)) in [(0.62f32, 54f32), (0.70, 72.), (0.80, 50.), (0.90, 80.), (0.97, 58.)].into_iter().enumerate() {
            let x = u * w;
            pine(p, x, hill_y(x, w, hgt - 40. * k, 7. * k, 2.3, 2.1) + 6. * k, s * k, t, ow, j as u32);
        }
        p.hills(w, hgt - 34. * k, 7. * k, 2.3, 2.1, hgt, 0xffffff, 0.97);
        let sx = 0.46 * w;
        snowman(p, sx, hill_y(sx, w, hgt - 34. * k, 7. * k, 2.3, 2.1) + 12. * k, 52. * k, t, ow);
    }
    xmas_lights(p, t, w, k);
    for i in 0..(90. * w / 1220.) as u32 {
        let (mut x, y) = fall(i, t, w, hgt, 26. * k, 0.25, 30.);
        x += (t * 1.1 + i as f32).sin() * 10. * k;
        let r = (0.9 + 1.8 * h(i + 5)) * k;
        p.dot(x, y, r, 0xffffff, 0.55 + 0.35 * h(i + 5));
    }
    for i in 0..7u32 {
        let (x, y) = fall(i + 500, t, w, hgt, 22. * k, 0.2, 40.);
        let dir = if i % 2 == 1 { 1. } else { -1. };
        flake(p, x + (t + i as f32).sin() * 14. * k, y, (9. + 5. * h(i + 9)) * k, t * 0.6 * dir + i as f32, ow * 0.8, 0.95);
    }
}

// ======================= Halloween =======================
pub(crate) const GHOST: u32 = 0xf2eefc;
pub(crate) const GHOST_D: u32 = 0xc9c0e6;

pub(crate) fn ghost(p: &mut Pen, x: f32, y: f32, s: f32, t: f32, ow: f32, a: f32) {
    let mut pts = vec![(x - 0.5 * s, y)];
    pts.extend(quad((x - 0.5 * s, y), (x - 0.5 * s, y - 0.95 * s), (x, y - 0.95 * s), 8));
    pts.extend(quad((x, y - 0.95 * s), (x + 0.5 * s, y - 0.95 * s), (x + 0.5 * s, y), 8));
    for j in 0..13 {
        let u = j as f32 / 12.;
        pts.push((x + 0.5 * s - u * s, y + 0.45 * s + 0.1 * s * (u * TAU * 2. + t * 6.).sin()));
    }
    blob(p, &pts, GHOST, ow, a);
    p.shape(&[(x + 0.25 * s, y - 0.6 * s), (x + 0.45 * s, y - 0.3 * s), (x + 0.45 * s, y + 0.4 * s), (x + 0.3 * s, y + 0.45 * s)], GHOST_D, a * 0.8);
    for sx in [-1f32, 1.] {
        p.pill(x + sx * 0.16 * s, y - 0.42 * s, 0.11 * s, 0.17 * s, RIM, a);
    }
    // the height reads 0.15 + (0.07*s*...), as tuned
    p.pill(x, y - 0.16 * s, 0.12 * s, 0.15 + 0.07 * s * (1. + (t * 3.).sin()), RIM, a);
    p.pill(x - 0.32 * s, y - 0.27 * s, 0.1 * s, 0.06 * s, 0xff9ec0, a * 0.7);
    p.pill(x + 0.32 * s, y - 0.27 * s, 0.1 * s, 0.06 * s, 0xff9ec0, a * 0.7);
}

pub(crate) fn web(p: &mut Pen, x: f32, y: f32, s: f32, ow: f32) {
    let lw = (ow * 0.45).max(1.);
    for j in 0..7 {
        let a = PI * 0.5 + j as f32 * PI / 6.;
        p.line(&[(x, y), (x + a.cos() * s, y + a.sin() * s)], lw, 0xe6e0f5, 0.55);
    }
    for rr in [0.3f32, 0.55, 0.8] {
        let mut pts = Vec::new();
        for j in 0..7 {
            let a = PI * 0.5 + j as f32 * PI / 6.;
            pts.push((x + a.cos() * s * rr, y + a.sin() * s * rr));
            if j < 6 {
                let am = a + PI / 12.;
                pts.push((x + am.cos() * s * rr * 0.9, y + am.sin() * s * rr * 0.9));
            }
        }
        p.line(&pts, lw, 0xe6e0f5, 0.55);
    }
}

pub(crate) fn stone(p: &mut Pen, x: f32, base: f32, s: f32, ow: f32) {
    let mut pts = vec![(x - 0.5 * s, base), (x - 0.5 * s, base - 0.85 * s)];
    pts.extend(quad((x - 0.5 * s, base - 0.85 * s), (x, base - 1.45 * s), (x + 0.5 * s, base - 0.85 * s), 8));
    pts.push((x + 0.5 * s, base));
    blob(p, &pts, 0x5b5170, ow, 1.);
    p.shape(&[(x + 0.2 * s, base), (x + 0.2 * s, base - 1.0 * s), (x + 0.5 * s, base - 0.85 * s), (x + 0.5 * s, base)], 0x463d59, 1.);
    p.line(&[(x, base - 0.95 * s), (x, base - 0.45 * s)], ow, 0x3a3149, 1.);
    p.line(&[(x - 0.17 * s, base - 0.78 * s), (x + 0.17 * s, base - 0.78 * s)], ow, 0x3a3149, 1.);
}

pub(crate) fn th_halloween(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    if p.scene {
        p.grad(0., 0., w, hgt, 180., (0x1d0f33, 0.7), (0x5a2a6e, 0.6));
        p.glow(w * 0.62, hgt + 20. * k, w * 0.35, 0xff7a1f, 0.3);
        let (mx, my) = (w * 0.40, 66. * k);
        p.glow(mx, my, 110. * k, 0xfff1b0, 0.3);
        moon(p, mx, my, 40. * k, ow);
        for i in 0..6u32 {
            let dir = if i % 2 == 1 { 1. } else { -1. };
            let x = (h(i + 3) * w + t * (10. + 12. * h(i)) * k * dir).rem_euclid(w + 300. * k) - 150. * k;
            p.glow(x, hgt - (20. + 40. * h(i + 8)) * k, (140. + 100. * h(i + 4)) * k, 0x966ed2, 0.22);
        }
        let (gy, ga, gw, gp) = (hgt - 30. * k, 9. * k, 0.8, 1.1);
        p.hills(w, gy, ga, gw, gp, hgt, 0x1a1029, 1.);
        let tx = w * 0.33;
        let ty = hill_y(tx, w, gy, ga, gw, gp) + 3. * k;
        let ink = 0x1a1029;
        p.line(&[(tx, ty), (tx + 5. * k, ty - 46. * k), (tx - 3. * k, ty - 86. * k)], 8. * k, ink, 1.);
        p.line(&[(tx + 4. * k, ty - 50. * k), (tx + 30. * k, ty - 72. * k), (tx + 46. * k, ty - 70. * k)], 4. * k, ink, 1.);
        p.line(&[(tx, ty - 66. * k), (tx - 26. * k, ty - 94. * k), (tx - 36. * k, ty - 92. * k)], 3.4 * k, ink, 1.);
        p.line(&[(tx - 1. * k, ty - 82. * k), (tx + 12. * k, ty - 106. * k)], 2.6 * k, ink, 1.);
        let sw = (t * 1.6).sin() * 0.12;
        p.line(&[(tx + 30. * k, ty - 72. * k), (tx + 30. * k - sw.sin() * 30. * k, ty - 72. * k + 30. * k)], 1.4 * k, 0xcfc6e6, 0.8);
        for (u, s) in [(0.47f32, 30f32), (0.53, 24.), (0.585, 34.), (0.65, 26.)] {
            let x = u * w;
            stone(p, x, hill_y(x, w, gy, ga, gw, gp) + 8. * k, s * k, ow);
        }
        let fl = 0.75 + 0.25 * (t * 13.).sin() * (t * 7.3).sin();
        for (x, s, face) in [(w * 0.80, 30. * k, true), (w * 0.865, 20. * k, true), (w * 0.75, 15. * k, false)] {
            let base = hill_y(x, w, gy, ga, gw, gp) + 6. * k;
            if face {
                p.glow(x, base - s * 0.7, s * 2.6, 0xff8c28, 0.4 * fl);
            }
            pumpkin(p, x, base - s * 0.78, s, fl, 0., ow, face);
        }
    }
    web(p, w, 0., 120. * k, ow);
    let drop = (70. + 26. * (t * 0.9).sin()) * k;
    spider(p, w - 70. * k, 0., drop, 13. * k, (t * 6.).sin(), ow);
    for i in 0..2 {
        let f = i as f32;
        let u = (t * 0.05 + f * 0.5).rem_euclid(1.);
        let x = w * (1.1 - u * 1.25);
        let y = hgt * (0.42 + 0.1 * f) + (t * 1.2 + f * 2.).sin() * 12. * k;
        ghost(p, x, y, 46. * k, t + f, ow, 0.6 + 0.3 * (t * 1.4 + f).sin());
    }
    for i in 0..4u32 {
        let f = i as f32;
        let u = (t * (0.07 + 0.02 * f) + h(i + 20)).rem_euclid(1.);
        let x = w * (1.08 - u * 1.2);
        let y = hgt * (0.14 + 0.12 * f) + (t * 1.8 + f).sin() * 14. * k;
        bat(p, x, y, (36. + 10. * h(i)) * k, (t * 2.6 + f * 0.3).rem_euclid(1.), ow, -0.03);
    }
}

// ======================= Tết =======================
pub(crate) const WOOD: u32 = 0x4a2c2a;

/// How far a branch's point `u` along it has swung down at `t` (the sway `branch` draws with).
pub(crate) fn sway(t: f32, k: f32, u: f32) -> f32 {
    (t * 0.8).sin() * 3. * k * u
}

/// A swaying branch through `pts`, thinning to its tip: first the outline, then the wood.
pub(crate) fn branch(p: &mut Pen, pts: &[P], t: f32, k: f32, wd: f32) {
    let n = pts.len().saturating_sub(1);
    for (width, hex) in [(2.2 * k, RIM), (0., WOOD)] {
        for i in 0..n {
            let u = i as f32 / n as f32;
            let a = (pts[i].0, pts[i].1 + sway(t, k, u));
            let b = (pts[i + 1].0, pts[i + 1].1 + sway(t, k, u + 0.25));
            p.line(&[a, b], (wd - 1.2 * i as f32) * k + width, hex, 1.);
        }
    }
}

pub(crate) const FIRE: [u32; 4] = [0xffd166, 0xff5a5f, 0xff9de2, 0xfff3b0];

pub(crate) fn fireworks(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32, slots: u32, period: f32) {
    for j in 0..slots {
        let tt = t + j as f32 * period / slots as f32;
        let age = tt.rem_euclid(period);
        // wraps like the Python's 32-bit hash input
        let n = (tt.div_euclid(period) as i32 * 7 + j as i32) as u32;
        if age > 1.7 {
            continue;
        }
        let (cx, cy) = ((0.3 + 0.65 * h(n)) * w, (0.12 + 0.3 * h(n + 1)) * hgt);
        let (c1, c2) = (FIRE[(n % 4) as usize], FIRE[((n + 1) % 4) as usize]);
        if age < 0.2 {
            p.glow(cx, cy, 70. * k, c1, 0.5 * (1. - age / 0.2));
        }
        let a = (1. - age / 1.7).max(0.);
        for i in 0..48 {
            let ang = i as f32 / 48. * TAU;
            let v = if i % 2 == 0 { 115. } else { 60. } * k;
            let d = v * (1. - (-age * 2.2).exp()) / 2.2 * 2.;
            let x = cx + ang.cos() * d;
            let y = cy + ang.sin() * d + 22. * k * age * age;
            let hx = if i % 2 == 0 { c1 } else { c2 };
            let tail = 0.15 * v * (-age * 2.2).exp();
            p.line(&[(x - ang.cos() * tail * 0.1, y - ang.sin() * tail * 0.1), (x, y)], 1.4 * k, hx, a * 0.6);
            let tw = if a < 0.4 { (t * 30. + i as f32).sin().abs() } else { 1. };
            p.dot(x, y, 1.8 * k, hx, a * tw);
        }
    }
}

/// The twigs off a main branch: each from `main[fr]`, reaching `to` (in k), outline then wood.
fn twigs(p: &mut Pen, main: &[P], list: &[(usize, (f32, f32))], t: f32, k: f32) {
    for &(fr, to) in list {
        let (x, y) = main[fr];
        let u = fr as f32 / 4.;
        let seg = [(x, y + sway(t, k, u)), (x + to.0 * k, y + to.1 * k + sway(t, k, u + 0.2))];
        p.line(&seg, 4.6 * k, RIM, 1.);
        p.line(&seg, 2.6 * k, WOOD, 1.);
    }
}

pub(crate) fn th_tet(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    if p.scene {
        p.grad(0., 0., w, hgt, 180., (0x7a0c12, 0.7), (0xb3261e, 0.5));
        p.glow(w * 0.7, hgt + 10. * k, w * 0.32, 0xffb52e, 0.3);
        fireworks(p, t, w, hgt, k, 3, 2.6);
    }
    let main = [(w + 10. * k, 8. * k), (w - 90. * k, 30. * k), (w - 180. * k, 24. * k), (w - 260. * k, 46. * k), (w - 330. * k, 40. * k)];
    branch(p, &main, t, k, 7.0);
    twigs(p, &main, &[(1, (-34., 44.)), (2, (-22., -16.)), (3, (-28., 32.)), (2, (12., 38.))], t, k);
    for i in 0..12u32 {
        let j = (i % 4 + 1) as usize;
        let (x, y) = main[j];
        let (dx, dy) = ((h(i) - 0.5) * 70. * k, (h(i + 40) - 0.3) * 40. * k);
        blossom(p, x + dx, y + dy + sway(t, k, j as f32 / 4. + 0.2), (8. + 5. * h(i + 80)) * k, h(i + 120) * TAU + t * 0.1, ow * 0.8);
    }
    for (i, u) in [0.50f32, 0.60, 0.70].into_iter().enumerate() {
        let f = i as f32;
        let x = u * w;
        let ln = (20. + (i % 2) as f32 * 28.) * k;
        let sw = (t * 1.3 + f).sin() * 0.12;
        p.line(&[(x, 0.), (x - sw.sin() * ln, sw.cos() * ln)], 1.4 * k, 0xc9a24a, 1.);
        round_lantern(p, x - sw.sin() * ln, sw.cos() * ln, 40. * k, sw, ow, 0.8 + 0.2 * (t * 3. + f).sin());
    }
    for i in 0..(16. * w / 1220.) as u32 {
        let (mut x, y) = fall(i, t, w, hgt, 26. * k, 0.3, 30.);
        x += (t * 0.9 + i as f32).sin() * 16. * k;
        blossom(p, x, y, (8. + 4. * h(i + 3)) * k, t * (1.4 * (h(i + 7) - 0.5)) + i as f32, ow * 0.6);
    }
    for i in 0..2u32 {
        let f = i as f32;
        let u = (t * 0.09 + f * 0.5).rem_euclid(1.);
        let x = w * (0.4 + 0.45 * h(i + 60)) + (t + f).sin() * 20. * k;
        let y = -40. * k + u * (hgt + 80. * k);
        envelope(p, x, y, 32. * k, 0.5 * (t * 1.5 + f).sin(), ow);
    }
}

// ======================= Valentine =======================
pub(crate) const HCOL: [(u32, u32, u32); 3] = [(0xff4d6d, 0xc9184a, 0xffb3c1), (0xff8fab, 0xe05780, 0xffe0e8), (0xffffff, 0xffc2d4, 0xffffff)];

pub(crate) fn th_valentine(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    if p.scene {
        p.grad(0., 0., w, hgt, 180., (0x5a1035, 0.45), (0xff4d8d, 0.4));
        for i in 0..8 {
            let f = i as f32;
            let y = hgt + 40. * k - (t * 10. * k + f * 97.).rem_euclid(hgt + 80. * k);
            let c = if i % 2 == 0 { 0xff7aa8 } else { 0xffb3c8 };
            p.glow(w * (0.08 + 0.12 * f) + (t * 0.3 + f).sin() * 20. * k, y, (34. + 12. * (f * 1.9).sin()) * k, c, 0.2);
        }
    }
    for i in 0..30u32 {
        let a = (t * 2. + i as f32 * 1.3).sin().max(0.);
        p.twinkle(h(i + 200) * w, h(i + 300) * hgt, (2. + 4. * a) * k, 0xffd1e1, a);
    }
    for i in 0..(16. * w / 1220.) as u32 {
        let (mut x, y) = rise(i, t, w, hgt, 30. * k, 30.);
        let s = (10. + 12. * h(i + 9)) * k;
        let top = (y / (hgt * 0.3)).min(1.);
        x += (t * 1.2 + i as f32).sin() * 14. * k;
        heart_full(p, x, y, s * (1. + 0.07 * (t * 6. + i as f32).sin()), ow * 0.9, HCOL[(i % 3) as usize], top);
    }
    // two heart balloons tied together at the right, swaying
    let (bx, by) = (w * 0.86, hgt - 6. * k);
    for (j, (dx, s, c)) in [(-26f32, 30f32, HCOL[0]), (24., 24., HCOL[1])].into_iter().enumerate() {
        let f = j as f32;
        let sw = (t * 1.2 + f * 1.5).sin() * 0.08;
        let tx = bx + dx * k + sw.sin() * 120. * k;
        let ty = by - 130. * k - f * 14. * k + (t * 1.6 + f).cos() * 4. * k;
        let mut string = vec![(bx, by)];
        string.extend(quad((bx, by), (bx + dx * k * 0.3, by - 60. * k), (tx, ty + s * k * 0.9), 6));
        p.line(&string, 1.4 * k, RIM, 1.);
        heart_full(p, tx, ty, s * k, ow, c, 1.);
    }
}

// ======================= Space =======================
pub(crate) fn ufo(p: &mut Pen, x: f32, y: f32, s: f32, t: f32, ow: f32) {
    blob(p, &ell(x, y - 0.2 * s, 0.38 * s, 0.36 * s, 24, 0.), 0x9fe3ff, ow, 1.);
    p.pill(x - 0.14 * s, y - 0.36 * s, 0.1 * s, 0.18 * s, 0xffffff, 0.7);
    blob(p, &ell(x, y, 0.9 * s, 0.24 * s, 30, 0.), 0xb7bfcc, ow, 1.);
    p.shape(&ell(x, y + 0.08 * s, 0.8 * s, 0.12 * s, 24, 0.), 0x8a93a4, 1.);
    for i in 0..5 {
        let lx = x + (-0.6 + 0.3 * i as f32) * s;
        let on = ((t * 6.) as i32 + i).rem_euclid(5) < 2;
        p.dot(lx, y + 0.02 * s, 0.07 * s, if on { 0xffd166 } else { 0x5b6577 }, 1.);
    }
}

pub(crate) fn th_space(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    p.grad(0., 0., w, hgt, 180., (0x070b24, 0.8), (0x151a45, 0.55));
    p.glow(w * 0.3 + (t * 0.05).sin() * 40. * k, hgt * 0.45, w * 0.26, 0x7b3fe4, 0.24);
    p.glow(w * 0.56, hgt * 0.72 + (t * 0.07).cos() * 20. * k, w * 0.2, 0x1fb6c9, 0.17);
    for i in 0..(160. * w / 1220.) as u32 {
        let (x, y) = (h(i + 1) * w, h(i + 900) * hgt);
        let r = (0.5 + 1.2 * h(i + 400)) * k;
        let a = 0.35 + 0.6 * (t * (1. + 2. * h(i)) + i as f32).sin().abs();
        p.dot(x, y, r, 0xffffff, a);
        if r > 1.4 * k {
            p.twinkle(x, y, r * 4., 0xdfe8ff, a * 0.7);
        }
    }
    for j in 0..2u32 {
        let tt = t + j as f32 * 1.7;
        let age = tt.rem_euclid(3.4);
        let n = (tt.div_euclid(3.4) as i32 * 3 + j as i32) as u32;
        if age < 0.9 {
            let sx = (0.4 + 0.7 * h(n)) * w - 420. * k * age;
            let sy = (-0.1 + 0.4 * h(n + 1)) * hgt + 170. * k * age;
            let l = 1. - age / 0.9;
            for q in 0..5 {
                let (u0, u1) = (q as f32 / 5., (q + 1) as f32 / 5.);
                p.line(&[(sx + 90. * k * u0, sy - 36. * k * u0), (sx + 90. * k * u1, sy - 36. * k * u1)], 2. * k, 0xffffff, l * (1. - u0));
            }
        }
    }
    let (px_, py_) = (w - 130. * k, 86. * k + (t * 0.7).sin() * 5. * k);
    p.glow(px_, py_, 80. * k, 0xffbe78, 0.2);
    planet(p, px_, py_, 34. * k, ow, "back");
    planet(p, px_, py_, 34. * k, ow, "body");
    planet(p, px_, py_, 34. * k, ow, "front");
    let a = t * 0.9;
    let (mx, my) = (px_ + a.cos() * 70. * k, py_ + a.sin() * 22. * k);
    ring_dot(p, mx, my, 7. * k, 0xd7dbe4, ow * 0.8, 1.);
    // the rocket's pass, a puff trail behind
    let q = t.rem_euclid(9.) / 7.;
    if q < 1. {
        let x = -60. * k + q * (w + 120. * k);
        let y = hgt * 0.52 + (q * TAU * 1.5).sin() * 30. * k;
        let dy = (q * TAU * 1.5).cos() * 30. * k * TAU * 1.5 / (w + 120. * k);
        let hd = dy.atan2(1.) + PI / 2.;
        for j in 0..10 {
            let u = j as f32 / 10.;
            let xx = x - (20. + j as f32 * 14.) * k;
            let yy = hgt * 0.52 + ((q - u * 0.1) * TAU * 1.5).sin() * 30. * k;
            p.dot(xx, yy, (3. + j as f32 * 0.9) * k, 0xdfe3ec, 0.5 * (1. - u));
        }
        rocket(p, x, y, 46. * k, hd, t, ow);
    }
    let u = (t + 3.).rem_euclid(11.) / 8.;
    if u < 1. {
        let x = w * (1.08 - u * 0.9);
        let y = hgt * 0.3 + (u * TAU * 2.).sin() * 12. * k;
        if (u * TAU * 3.).sin() > 0.4 {
            p.shape(&[(x - 10. * k, y + 8. * k), (x + 10. * k, y + 8. * k), (x + 34. * k, hgt), (x - 34. * k, hgt)], 0xaaffc8, 0.08);
        }
        ufo(p, x, y, 50. * k, t, ow);
    }
}

// ======================= Sakura =======================
pub(crate) fn butterfly(p: &mut Pen, x: f32, y: f32, s: f32, t: f32, ow: f32, cols: (u32, u32)) {
    let f = 0.3 + 0.7 * (t * 9.).sin().abs();
    for sx in [-1f32, 1.] {
        let up: Vec<P> = ell(0.42, -0.3, 0.42, 0.32, 18, 0.).iter().map(|q| (x + sx * f * q.0 * s, y + q.1 * s)).collect();
        blob(p, &up, cols.0, ow * 0.8, 1.);
        let lo: Vec<P> = ell(0.3, 0.22, 0.3, 0.24, 16, 0.).iter().map(|q| (x + sx * f * q.0 * s, y + q.1 * s)).collect();
        blob(p, &lo, cols.1, ow * 0.8, 1.);
        p.dot(x + sx * f * 0.45 * s, y - 0.3 * s, 0.1 * s, 0xffffff, 0.8);
    }
    p.line(&[(x, y - 0.4 * s), (x, y + 0.4 * s)], ow * 1.4, RIM, 1.);
    for sx in [-1f32, 1.] {
        p.line(&[(x, y - 0.4 * s), (x + sx * 0.15 * s, y - 0.7 * s)], ow * 0.5, RIM, 1.);
    }
}

pub(crate) fn th_sakura(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    if p.scene {
        p.grad(0., 0., w, hgt, 180., (0xffc1d6, 0.35), (0xff8fb8, 0.15));
        p.hills(w, hgt - 36. * k, 9. * k, 1.4, 0.6, hgt, 0xf2a7c3, 0.35);
        p.hills(w, hgt - 18. * k, 6. * k, 2.1, 2.0, hgt, 0xe58aae, 0.4);
    }
    let main = [(w + 10. * k, 6. * k), (w - 80. * k, 26. * k), (w - 170. * k, 22. * k), (w - 250. * k, 42. * k), (w - 320. * k, 38. * k)];
    branch(p, &main, t, k, 7.0);
    twigs(p, &main, &[(1, (-30., 40.)), (2, (-20., -14.)), (3, (-26., 30.)), (2, (10., 34.))], t, k);
    for i in 0..13u32 {
        let j = (i % 4 + 1) as usize;
        let (x, y) = main[j];
        let (dx, dy) = ((h(i) - 0.5) * 64. * k, (h(i + 40) - 0.3) * 38. * k);
        sakura(p, x + dx, y + dy + sway(t, k, j as f32 / 4. + 0.2), (9. + 6. * h(i + 80)) * k, h(i + 120) * TAU, ow * 0.8);
    }
    for i in 0..(36. * w / 1220.) as u32 {
        let (mut x, y) = fall(i, t, w, hgt, 30. * k, 0.35, 30.);
        x += (t * 0.8 + i as f32).sin() * 18. * k;
        petal(p, x, y, (5. + 3. * h(i + 3)) * k, (t * 2.4 + i as f32).cos(), t * (h(i + 5) - 0.5) * 3. + i as f32, 0.95);
    }
    for (i, cols) in [(0xffd166u32, 0xff9f43u32), (0x9fd8ff, 0x5aa9e6)].into_iter().enumerate() {
        let f = i as f32;
        let x = w * (0.55 + 0.28 * (t * 0.23 + f * 3.).sin());
        let y = hgt * (0.38 + 0.2 * (t * 0.51 + f * 5.).sin());
        butterfly(p, x, y, 30. * k, t + f * 0.3, ow * 0.8, cols);
    }
}

/// Draws the theme `id`; false when there is no such theme here.
pub(crate) fn theme(id: &str, p: &mut Pen, t: f32, w: f32, h: f32, k: f32) -> bool {
    match id {
        "xmas" => th_xmas(p, t, w, h, k),
        "halloween" => th_halloween(p, t, w, h, k),
        "tet" => th_tet(p, t, w, h, k),
        "valentine" => th_valentine(p, t, w, h, k),
        "space" => th_space(p, t, w, h, k),
        "sakura" => th_sakura(p, t, w, h, k),
        _ => return false,
    }
    true
}
