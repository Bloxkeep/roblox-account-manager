//! Banner themes, batch 2: Autumn, Summer, Mid-Autumn, Party, Ocean.
#![allow(dead_code)]
use super::rings_b::{CONF, LV, leaf, round_lantern, star_lantern};
use super::{Pen, art::*};

// A copy of rings_a's FISH, so this file stands alone.
const FISH: [(u32, u32); 3] = [(0xf5c933, 0xd99a17), (0xff7a59, 0xd9502f), (0x7ad7c8, 0x3fa89a)];

pub(crate) fn fish2(p: &mut Pen, x: f32, y: f32, s: f32, heading: f32, wag: f32, col: (u32, u32), ow: f32, flip: bool) {
    let (c, d) = col;
    let mut body = vec![(0.55, 0.)];
    body.extend(quad((0.55, 0.), (0.15, -0.55), (-0.45, -0.05), 8));
    let lower = quad((-0.45, 0.05), (0.15, 0.55), (0.55, 0.), 8);
    body.extend_from_slice(&lower[..lower.len() - 1]);
    let tail = [(-0.38, 0.), (-0.75, -0.32 + wag * 0.12), (-0.66, 0. + wag * 0.05), (-0.75, 0.32 + wag * 0.12)];
    let fin = [(0.05, -0.22), (-0.15, -0.48), (-0.22, -0.2)];
    let r_ = |pts: &[P]| rotp(&tr(pts, x, y, s, flip), heading, x, y);
    blob(p, &r_(&tail), d, ow, 1.);
    blob(p, &r_(&fin), d, ow, 1.);
    blob(p, &r_(&body), c, ow, 1.);
    p.shape(&r_(&[(0.05, -0.30), (0.18, -0.28), (0.18, 0.28), (0.05, 0.30)]), 0xffffff, 0.85);
    if let [(ex, ey)] = r_(&[(0.32, -0.08)])[..] {
        p.dot(ex, ey, s * 0.08, RIM, 1.);
        p.dot(ex, ey - s * 0.02, s * 0.025, 0xffffff, 1.);
    }
}

// ======================= Autumn =======================
pub(crate) const CANOPY: [u32; 4] = [0xe8731a, 0xd8343f, 0xf5b02e, 0xc4501b];

pub(crate) fn th_autumn(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    if p.scene {
        p.grad(0., 0., w, hgt, 180., (0xffb347, 0.18), (0xc4501b, 0.5));
        for i in 0..5 {
            let i = i as f32;
            p.ray(-20. * k, -30. * k, 0.42 + i * 0.13 + (t * 0.2 + i).sin() * 0.02, w * 0.95, 0.06, 0xffd58a, 0.06 + 0.03 * (t * 0.6 + i * 1.4).sin());
        }
        p.hills(w, hgt - 46. * k, 10. * k, 1.2, 0.3, hgt, 0xb8611f, 0.55);
        let gy = hgt - 22. * k;
        p.hills(w, gy, 5. * k, 3., 0.3, hgt, 0x7a3410, 0.95);
        // a tree at the right: a bent trunk and a crown of round clumps that sway
        let tx = w * 0.83;
        let base = hill_y(tx, w, gy, 5. * k, 3., 0.3) + 4. * k;
        let trunk = [(tx, base), (tx + 6. * k, base - 50. * k), (tx - 4. * k, base - 100. * k)];
        p.line(&trunk, 22. * k, RIM, 1.);
        p.line(&trunk, 17. * k, 0x6b3a1e, 1.);
        for (a, b) in [((tx + 2. * k, base - 70. * k), (tx + 40. * k, base - 112. * k)), ((tx - 2. * k, base - 80. * k), (tx - 44. * k, base - 118. * k))] {
            p.line(&[a, b], 11. * k, RIM, 1.);
            p.line(&[a, b], 7. * k, 0x6b3a1e, 1.);
        }
        let sw = (t * 0.9).sin() * 3. * k;
        let clumps: [(f32, f32, f32); 7] = [(-70., -120., 40.), (-20., -150., 46.), (40., -140., 44.), (80., -110., 36.), (0., -105., 40.), (-60., -88., 30.), (55., -86., 32.)];
        for &(dx, dy, r) in &clumps {
            p.dot(tx + dx * k + sw, base + dy * k, r * k + ow / 2., RIM, 1.);
        }
        for (i, &(dx, dy, r)) in clumps.iter().enumerate() {
            p.dot(tx + dx * k + sw, base + dy * k, r * k - ow / 2., CANOPY[i % 4], 1.);
        }
        for &(dx, dy, r) in &clumps {
            p.dot(tx + dx * k + sw - r * k * 0.3, base + dy * k - r * k * 0.35, r * k * 0.35, 0xffc46b, 0.35);
        }
        // a pile of leaves on the ground left of the tree
        for i in 0..14u32 {
            let x = w * (0.55 + 0.22 * h(i + 5));
            let y = hill_y(x, w, gy, 5. * k, 3., 0.3) + (2. + 6. * h(i + 9)) * k;
            leaf(p, x, y, (10. + 5. * h(i + 2)) * k, (h(i + 3) - 0.5) * 2.4, 1., LV[(i % 3) as usize], ow * 0.8, 1.);
        }
    }
    for i in 0..(22. * w / 1220.) as u32 {
        let fi = i as f32;
        let (mut x, y) = fall(i, t, w, hgt, 32. * k, 0.3, 30.);
        x += (t * 0.9 + fi).sin() * 26. * k;
        let fl = (t * 1.8 + fi).cos();
        let flip = if fl.abs() > 0.2 { fl } else { 0.2 };
        leaf(p, x, y, (12. + 8. * h(i + 20)) * k, t * (h(i + 7) - 0.5) * 2.8 + fi, flip, LV[(i % 3) as usize], ow * 0.8, 1.);
    }
}

// ======================= Summer =======================
pub(crate) fn palm(p: &mut Pen, x: f32, base: f32, s: f32, t: f32, ow: f32) {
    let sp: Vec<P> = (0..11).map(|i| {
        let u = i as f32 / 10.;
        (x + (u * 1.4).sin() * 0.35 * s * u, base - u * 1.9 * s)
    }).collect();
    for i in 0..10 {
        let (a, b) = (sp[i], sp[i + 1]);
        let w0 = (0.16 - 0.05 * i as f32 / 10.) * s;
        p.line(&[a, b], w0 + ow * 2., RIM, 1.);
        p.line(&[a, b], w0, if i % 2 == 1 { 0xb07a45 } else { 0x9a6638 }, 1.);
    }
    let top = sp[10];
    for (j, &ang0) in [-2.9f32, -2.35, -1.75, -1.15, -0.55, -0.05].iter().enumerate() {
        let ang = ang0 + (t * 1.3 + j as f32).sin() * 0.05;
        let (sa, ca) = ang.sin_cos();
        let tip = (top.0 + ca * 1.15 * s, top.1 + sa * 0.6 * s + 0.55 * s);
        let mid = (top.0 + ca * 0.6 * s, top.1 + sa * 0.6 * s - 0.05 * s);
        let up = quad(top, mid, tip, 8);
        let m = |i: usize| (i as f32 / 8. * PI).sin();
        let nx: Vec<P> = up.iter().enumerate().map(|(i, q)| (q.0 + sa * 0.14 * s * m(i), q.1 - ca * 0.14 * s * m(i))).collect();
        let nx2: Vec<P> = up.iter().enumerate().map(|(i, q)| (q.0 - sa * 0.14 * s * m(i), q.1 + ca * 0.14 * s * m(i))).collect();
        let mut frond = vec![top];
        frond.extend(nx);
        frond.extend(nx2.iter().rev());
        blob(p, &frond, if j % 2 == 1 { 0x3fae6a } else { 0x2f9a5a }, ow, 1.);
        let mut rib = vec![top];
        rib.extend(up);
        p.line(&rib, ow * 0.6, 0x1e6a3d, 1.);
    }
    for dx in [-0.1f32, 0.08] {
        ring_dot(p, top.0 + dx * s, top.1 + 0.12 * s, 0.1 * s, 0x6b4a2a, ow, 1.);
    }
}

pub(crate) fn gull(p: &mut Pen, x: f32, y: f32, s: f32, t: f32, ow: f32) {
    let f = (t * 7.).sin() * 0.35;
    p.line(&[(x - s, y - 0.1 * s + f * s * 0.6), (x - 0.45 * s, y - 0.35 * s), (x, y)], ow * 1.2, 0x2b2f36, 1.);
    p.line(&[(x + s, y - 0.1 * s + f * s * 0.6), (x + 0.45 * s, y - 0.35 * s), (x, y)], ow * 1.2, 0x2b2f36, 1.);
}

pub(crate) fn th_summer(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    p.grad(0., 0., w, hgt, 180., (0x2f9be8, 0.9), (0xbdeeff, 0.85));
    let (sx, sy) = (w - 150. * k, 64. * k);
    for i in 0..12 {
        p.ray(sx, sy, t * 0.08 + i as f32 * TAU / 12., 300. * k, 0.1, 0xfff2a8, 0.1);
    }
    p.glow(sx, sy, 130. * k, 0xffd65a, 0.35);
    for i in 0..10 {
        let a = t * 0.3 + i as f32 * TAU / 10.;
        p.shape(&[
            (sx + (a - 0.12).cos() * 46. * k, sy + (a - 0.12).sin() * 46. * k),
            (sx + a.cos() * 66. * k, sy + a.sin() * 66. * k),
            (sx + (a + 0.12).cos() * 46. * k, sy + (a + 0.12).sin() * 46. * k),
        ], 0xffd23f, 1.);
    }
    ring_dot(p, sx, sy, 40. * k, 0xffd23f, ow, 1.);
    p.dot(sx + 8. * k, sy + 8. * k, 28. * k, 0xffc21a, 1.);
    p.dot(sx - 14. * k, sy - 14. * k, 9. * k, 0xfff1a8, 0.9);
    for i in 0..3u32 {
        let fi = i as f32;
        let cx = (h(i + 3) * w + t * 12. * k * (1. + fi * 0.3)).rem_euclid(w + 300. * k) - 150. * k;
        let cy = (30. + 24. * fi) * k;
        for (dx, dy, r) in [(-30f32, 6f32, 20f32), (0., -6., 28.), (30., 6., 20.), (0., 10., 22.)] {
            p.dot(cx + dx * k, cy + dy * k, r * k, 0xffffff, 0.75);
        }
    }
    let hz = hgt - 70. * k;
    p.hills(w, hz, 3. * k, 2., t * 0.8, hgt, 0x1e88e5, 0.7);
    // a sail far out
    let bx = (t * 14. * k + w * 0.4).rem_euclid(w + 200. * k) - 100. * k;
    let by = hz + 4. * k;
    blob(p, &[(bx - 16. * k, by), (bx + 16. * k, by), (bx + 11. * k, by + 7. * k), (bx - 11. * k, by + 7. * k)], 0xd8343f, ow * 0.8, 1.);
    blob(p, &[(bx, by - 2. * k), (bx, by - 34. * k), (bx + 15. * k, by - 4. * k)], 0xffffff, ow * 0.8, 1.);
    for i in 0..3 {
        let fi = i as f32;
        let u = (t * 0.11 + fi * 0.33).rem_euclid(1.);
        let gx = w * (1.1 - u * 1.3);
        let gy = hgt * (0.22 + 0.1 * fi) + (t + fi).sin() * 8. * k;
        gull(p, gx, gy, (12. + 3. * fi) * k, t + fi * 0.7, ow);
    }
    // a fish leaping out and back, now and then
    for j in 0..2u32 {
        let tj = t + j as f32 * 2.3;
        let q = tj.rem_euclid(4.6) / 1.4;
        if q < 1. {
            let n = (tj.div_euclid(4.6) as u32).wrapping_mul(3).wrapping_add(j);
            let x0 = w * (0.35 + 0.4 * h(n));
            let x = x0 + q * 120. * k;
            let y = hgt - 52. * k - (q * PI).sin() * 90. * k;
            let hd = (-(q * PI).cos() * 90. * PI).atan2(120.);
            fish2(p, x, y, 34. * k, hd, (t * 14.).sin(), FISH[(n % 3) as usize], ow, false);
        }
    }
    p.hills(w, hgt - 50. * k, 4. * k, 3., 1. - t * 1.1, hgt, 0x4fc3f7, 0.75);
    p.hills(w, hgt - 24. * k, 3. * k, 2.2, 0.5, hgt, 0xf2d49b, 1.);
    palm(p, w * 0.9, hgt - 14. * k, 80. * k, t, ow);
    for i in 0..(18. * w / 1220.) as u32 {
        let (x, y) = rise(i, t, w, hgt, 24. * k, 30.);
        if y < hgt - 60. * k {
            continue;
        }
        let r = (2.5 + 4. * h(i)) * k;
        p.circle(x + (t * 1.5 + i as f32).sin() * 6. * k, y, r, 1.2 * k, 0xdcf5ff, 0.7);
    }
}

// ======================= Mid-Autumn =======================
pub(crate) const CARP: [(u32, u32); 2] = [(0xff6b3d, 0xd8343f), (0xffb52e, 0xe07b12)];

pub(crate) fn th_midautumn(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    if p.scene {
        p.grad(0., 0., w, hgt, 180., (0x0d1640, 0.8), (0x2a2a6b, 0.55));
        for i in 0..(70. * w / 1220.) as u32 {
            let (x, y) = (h(i + 1) * w, h(i + 600) * hgt * 0.8);
            let a = 0.3 + 0.6 * (t * (0.8 + 1.5 * h(i)) + i as f32).sin().abs();
            p.dot(x, y, (0.6 + 1.1 * h(i + 40)) * k, 0xfff4d6, a);
        }
        let (mx, my) = (w * 0.56, 112. * k);
        p.glow(mx, my, 230. * k, 0xfff1b0, 0.35);
        ring_dot(p, mx, my, 76. * k, 0xfff0b8, ow, 1.);
        for (u, v, rr) in [(0.32f32, -0.2f32, 0.18f32), (-0.3, 0.25, 0.14), (0.2, 0.36, 0.1), (-0.35, -0.3, 0.08)] {
            p.dot(mx + u * 76. * k, my + v * 76. * k, rr * 76. * k, 0xf2dd96, 1.);
        }
        // the banyan and Cuội's tree on the moon, as a dim shape
        p.line(&[(mx - 8. * k, my + 40. * k), (mx - 6. * k, my + 8. * k)], 5. * k, 0xd9c070, 1.);
        for (dx, dy, r) in [(-20f32, 0f32, 14f32), (0., -10., 16.), (12., 2., 12.)] {
            p.dot(mx - 6. * k + dx * k, my + dy * k, r * k, 0xd9c070, 1.);
        }
        // clouds drifting across, soft
        for i in 0..4u32 {
            let fi = i as f32;
            let cx = (h(i + 20) * w + t * (8. + 4. * fi) * k).rem_euclid(w + 400. * k) - 200. * k;
            let cy = (60. + 46. * fi) * k;
            for (dx, dy, r) in [(-50f32, 8f32, 22f32), (-16., -6., 32.), (24., -2., 26.), (54., 10., 18.), (0., 12., 24.)] {
                p.dot(cx + dx * k, cy + dy * k, r * k, 0x8c8fcf, 0.28);
            }
        }
    }
    // star lanterns and carp lanterns hanging from the top, swinging, lit
    let gl = 0.75 + 0.25 * (t * 3.).sin() * (t * 1.7).sin();
    let hung: [(f32, f32, &str); 5] = [(0.30, 46., "star"), (0.40, 86., "carp"), (0.74, 60., "star"), (0.84, 100., "round"), (0.93, 40., "carp")];
    for (i, &(u, ln, kind)) in hung.iter().enumerate() {
        let fi = i as f32;
        let x = u * w;
        let sw = (t * 1.2 + fi * 1.3).sin() * 0.12;
        let (ex, ey) = (x - sw.sin() * ln * k, sw.cos() * ln * k);
        p.line(&[(x, 0.), (ex, ey)], 1.4 * k, 0xc9a24a, 1.);
        match kind {
            "star" => star_lantern(p, ex, ey + 30. * k, 32. * k, sw + 0.1 * (t * 0.7 + fi).sin(), ow, gl),
            "round" => round_lantern(p, ex, ey, 42. * k, sw, ow, gl),
            _ => {
                p.glow(ex, ey + 22. * k, 60. * k, 0xff8c28, 0.3 * gl);
                fish2(p, ex, ey + 24. * k, 50. * k, -PI / 2. + sw, (t * 3. + fi).sin(), CARP[i % 2], ow, false);
            }
        }
    }
    if p.scene {
        // a row of children's lanterns far off on the ground, bobbing
        p.hills(w, hgt - 22. * k, 5. * k, 2.2, 1.3, hgt, 0x10163a, 1.);
        for i in 0..8 {
            let fi = i as f32;
            let x = w * (0.28 + 0.09 * fi) + (t * 0.3 + fi).sin() * 6. * k;
            let y = hill_y(x, w, hgt - 22. * k, 5. * k, 2.2, 1.3) - 22. * k + (t * 2. + fi).sin() * 3. * k;
            p.glow(x, y, 22. * k, 0xffb43d, 0.5 * gl);
            p.dot(x, y, 4. * k, 0xffd166, 0.9);
        }
    }
}

// ======================= Party =======================
pub(crate) fn th_party(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    if p.scene {
        p.grad(0., 0., w, hgt, 180., (0x2a1145, 0.7), (0x5a2a8a, 0.5));
        for (i, &c) in [0xffd166u32, 0xff5a8a, 0x4fc3f7, 0x7ad35b].iter().enumerate() {
            let fi = i as f32;
            let a = -PI / 2. + (t * 0.7 + fi * 1.6).sin() * 0.55;
            p.ray(w * (0.3 + 0.2 * fi), hgt + 10. * k, a, hgt * 1.4, 0.16, c, 0.1);
        }
    }
    // bunting along the top: each string its own sag and sway
    for (row, &(y0, sag, n)) in [(-4f32, 30f32, 14usize), (-6., 44., 11)].iter().enumerate() {
        let fr = row as f32;
        let sw = (t * 1.1 + fr).sin() * 3. * k;
        // the second string starts a quarter of the way in
        let at = |u: f32| -> P {
            let x = if row == 1 { w * 0.25 + u * w * 0.75 } else { u * w };
            (x, y0 * k + 4. * sag * k * u * (1. - u) + sw * (u * PI).sin())
        };
        let string: Vec<P> = (0..25).map(|j| at(j as f32 / 24.)).collect();
        p.line(&string, 1.8 * k, RIM, 1.);
        for j in 0..n {
            let (fj, nf) = (j as f32, n as f32);
            let (u0, u1) = ((fj + 0.15) / nf, (fj + 0.85) / nf);
            let (a, b) = (at(u0), at(u1));
            let um = (u0 + u1) / 2.;
            let m = at(um);
            let flap = (t * 3. + fj + fr).sin() * 3. * k;
            let tri = [a, b, (m.0 + flap, m.1 + 26. * k)];
            blob(p, &tri, CONF[(j + row * 2) % 5], ow * 0.8, 1.);
        }
    }
    // balloons rising and a few tied at the right
    for i in 0..(7. * w / 1220.) as u32 {
        let fi = i as f32;
        let (mut x, y) = rise(i, t, w, hgt, 26. * k, 80.);
        x += (t * 0.9 + fi).sin() * 14. * k;
        let c = CONF[(i % 5) as usize];
        let s = (20. + 8. * h(i + 3)) * k;
        let mut cord = vec![(x, y + s * 1.25)];
        cord.extend((1..7).map(|j| {
            let fj = j as f32;
            (x + (fj * 1.2 + t * 3.).sin() * 4. * k, y + s * 1.25 + fj * 8. * k)
        }));
        p.line(&cord, 1.2 * k, RIM, 0.9);
        blob(p, &ell(x, y, s, s * 1.22, 24, 0.), c, ow, 1.);
        blob(p, &[(x - s * 0.18, y + s * 1.3), (x + s * 0.18, y + s * 1.3), (x, y + s * 1.16)], c, ow * 0.7, 1.);
        p.pill(x - s * 0.4, y - s * 0.45, s * 0.3, s * 0.55, 0xffffff, 0.55);
    }
    for i in 0..(60. * w / 1220.) as u32 {
        let fi = i as f32;
        let (mut x, y) = fall(i, t, w, hgt, 40. * k, 0.15, 30.);
        x += (t * 2. + fi).sin() * 8. * k;
        let turn = (t * 5. + fi).cos();
        let (wd, ht) = (9. * k * turn.abs().max(0.2), 5. * k);
        let pts = rotp(&[(x - wd / 2., y - ht / 2.), (x + wd / 2., y - ht / 2.), (x + wd / 2., y + ht / 2.), (x - wd / 2., y + ht / 2.)], t * 2. + fi, x, y);
        p.shape(&pts, CONF[(i % 5) as usize], 0.95);
    }
    for i in 0..12u32 {
        let a = (t * 2.4 + i as f32 * 1.7).sin().max(0.);
        p.twinkle(h(i + 700) * w, h(i + 800) * hgt * 0.7, (3. + 6. * a) * k, 0xfff4c8, a);
    }
}

// ======================= Ocean =======================
pub(crate) fn jelly(p: &mut Pen, x: f32, y: f32, s: f32, t: f32, ow: f32) {
    let pu = 0.5 + 0.5 * (t * 2.2).sin();
    let (sx, sy) = (1. + 0.12 * pu, 1. - 0.1 * pu);
    for j in 0..5 {
        let fj = j as f32;
        let u = (fj - 2.) / 2.;
        let pts: Vec<P> = (0..8).map(|q| {
            let q = q as f32;
            (x + u * 0.5 * s * sx + (t * 3. + fj + q * 0.8).sin() * 0.08 * s * q, y + 0.1 * s + q * 0.22 * s)
        }).collect();
        p.line(&pts, ow * 1.0, 0xc9a7ff, 0.85);
    }
    let mut dome = vec![(x - 0.7 * s * sx, y + 0.1 * s)];
    dome.extend(quad((x - 0.7 * s * sx, y + 0.1 * s), (x - 0.7 * s * sx, y - 0.85 * s * sy), (x, y - 0.85 * s * sy), 8));
    dome.extend(quad((x, y - 0.85 * s * sy), (x + 0.7 * s * sx, y - 0.85 * s * sy), (x + 0.7 * s * sx, y + 0.1 * s), 8));
    dome.extend((1..6).map(|i| (x + 0.7 * s * sx - i as f32 * 0.28 * s * sx, y + 0.1 * s + if i % 2 == 1 { 0.08 * s } else { 0. })));
    blob(p, &dome, 0xb48cff, ow, 1.);
    p.pill(x - 0.32 * s, y - 0.42 * s, 0.16 * s, 0.3 * s, 0xffffff, 0.5);
}

pub(crate) fn coral(p: &mut Pen, x: f32, base: f32, s: f32, ow: f32, c: u32) {
    const BR: [(P, P); 5] = [((0., 0.), (0., -0.6)), ((0., -0.35), (-0.35, -0.75)), ((0., -0.45), (0.3, -0.9)), ((-0.2, -0.55), (-0.25, -1.0)), ((0.15, -0.65), (0.45, -0.7))];
    for &(a, b) in &BR {
        p.line(&[(x + a.0 * s, base + a.1 * s), (x + b.0 * s, base + b.1 * s)], 0.16 * s + ow * 2., RIM, 1.);
    }
    for &(a, b) in &BR {
        p.line(&[(x + a.0 * s, base + a.1 * s), (x + b.0 * s, base + b.1 * s)], 0.16 * s, c, 1.);
        p.dot(x + b.0 * s, base + b.1 * s, 0.08 * s, c, 1.);
    }
}

pub(crate) fn th_ocean(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    p.grad(0., 0., w, hgt, 180., (0x2bb3c8, 0.5), (0x0b2e66, 0.75));
    for i in 0..6 {
        let fi = i as f32;
        let a = PI / 2. + 0.25 + (t * 0.3 + fi).sin() * 0.05;
        p.ray(w * (0.1 + 0.17 * fi) + (t * 0.2 + fi).sin() * 30. * k, -10. * k, a, hgt * 1.3, 0.12, 0xdff8ff, 0.07 + 0.03 * (t * 0.9 + fi * 1.3).sin());
    }
    p.hills(w, hgt - 26. * k, 6. * k, 2.4, 0.7, hgt, 0xe0c98f, 1.);
    p.hills(w, hgt - 14. * k, 4. * k, 3.4, 2.2, hgt, 0xcbb07a, 1.);
    for i in 0..9u32 {
        let fi = i as f32;
        let x = w * (0.25 + 0.085 * fi) + h(i) * 20. * k;
        let base = hill_y(x, w, hgt - 26. * k, 6. * k, 2.4, 0.7) + 6. * k;
        let ln = (40. + 40. * h(i + 5)) * k;
        let pts: Vec<P> = (0..11).map(|j| {
            let u = j as f32 / 10.;
            (x + (t * 1.4 + u * 3. + fi).sin() * 10. * k * u, base - u * ln)
        }).collect();
        p.line(&pts, 9. * k + ow * 2., RIM, 1.);
        p.line(&pts, 9. * k, if i % 2 == 1 { 0x3fae6a } else { 0x2f8f58 }, 1.);
    }
    for (u, c) in [(0.36f32, 0xff7aa8u32), (0.62, 0xff9f43), (0.79, 0xb57bff)] {
        let x = u * w;
        coral(p, x, hill_y(x, w, hgt - 26. * k, 6. * k, 2.4, 0.7) + 6. * k, 50. * k, ow, c);
    }
    for i in 0..3u32 {
        let fi = i as f32;
        let u = (t * 0.04 + fi * 0.33).rem_euclid(1.);
        jelly(p, w * (0.45 + 0.4 * h(i + 3)) + (t * 0.5 + fi).sin() * 30. * k, hgt * (1.1 - u * 1.4), 26. * k, t + fi, ow);
    }
    // a school swimming left, one big fish swimming right
    for i in 0..6u32 {
        let fi = i as f32;
        let u = (t * 0.06 + h(i + 40) * 0.2).rem_euclid(1.);
        let x = w * (1.1 - u * 1.3) + (i % 3) as f32 * 26. * k;
        let y = hgt * 0.32 + (i / 3) as f32 * 24. * k + (i % 3) as f32 * 8. * k + (t * 2. + fi).sin() * 4. * k;
        fish2(p, x, y, 22. * k, 0., (t * 10. + fi).sin(), FISH[2], ow * 0.8, true);
    }
    for i in 0..2usize {
        let fi = i as f32;
        let u = (t * 0.05 + fi * 0.5).rem_euclid(1.);
        let x = w * (-0.1 + u * 1.25);
        let y = hgt * (0.5 + 0.18 * fi) + (t * 1.3 + fi).sin() * 10. * k;
        fish2(p, x, y, 44. * k, 0.06 * (t * 1.3 + fi).cos(), (t * 8. + fi).sin(), FISH[i % 2], ow, false);
    }
    for i in 0..(30. * w / 1220.) as u32 {
        let (mut x, y) = rise(i, t, w, hgt, 30. * k, 30.);
        let r = (2. + 5. * h(i)) * k;
        x += (t * 1.5 + i as f32).sin() * 6. * k;
        p.circle(x, y, r, 1.3 * k, 0xe8fbff, 0.7);
        p.dot(x - r * 0.35, y - r * 0.35, r * 0.25, 0xffffff, 0.8);
    }
}

/// Draws the banner theme `id`; false when there is none by that name.
pub(crate) fn theme(id: &str, p: &mut Pen, t: f32, w: f32, h: f32, k: f32) -> bool {
    match id {
        "autumn" => th_autumn(p, t, w, h, k),
        "summer" => th_summer(p, t, w, h, k),
        "midautumn" => th_midautumn(p, t, w, h, k),
        "party" => th_party(p, t, w, h, k),
        "ocean" => th_ocean(p, t, w, h, k),
        _ => return false,
    }
    true
}
