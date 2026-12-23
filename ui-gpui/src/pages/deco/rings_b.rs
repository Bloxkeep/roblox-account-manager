//! Rings, batch 2: frost, orbit, petals, leaves, mid-autumn, party.
use super::{art::*, rings_a::sway, Pen};

// The yellows of batch 1 (rings_a), kept here so this file stands alone.

// ======================= Frost =======================
pub(crate) const ICE: u32 = 0x9fd8ff;
pub(crate) const ICE_D: u32 = 0x5aa9e6;
pub(crate) const ICE_L: u32 = 0xe3f5ff;
pub(crate) const SNOW: u32 = 0xffffff;
pub(crate) const SNOW_D: u32 = 0xcfe3f2;

/// A snowflake: white with a dark rim, or in `plain` colour alone (on a white card, where the white would be lost and
/// only the rim's scraps seen).
pub(crate) fn flake(p: &mut Pen, x: f32, y: f32, s: f32, rot: f32, plain: Option<u32>, a: f32) {
    if a <= 0.01 || s <= 0. { return; }
    // Disconnected strokes of equal width and colour share a path. Three
    // paths per snowflake, rather than one allocation and draw per branch.
    use gpui_kit::{PathBuilder, px};
    let mut rim = PathBuilder::stroke(px(s * 0.22));
    let mut arms = PathBuilder::stroke(px(s * 0.11));
    let mut tips = PathBuilder::stroke(px(s * 0.09));
    for k in 0..6 {
        let ang = rot + k as f32 * TAU / 6.;
        let (dy, dx) = ang.sin_cos();
        let end = p.at(x + dx * s, y + dy * s);
        for path in [&mut rim, &mut arms] {
            path.move_to(p.at(x, y));
            path.line_to(end);
        }
        let m = (x + dx * s * 0.58, y + dy * s * 0.58);
        for side in [-1., 1.] {
            let (sy, sx) = (ang + side * 0.7).sin_cos();
            tips.move_to(p.at(m.0, m.1));
            tips.line_to(p.at(m.0 + sx * s * 0.3, m.1 + sy * s * 0.3));
        }
    }
    let snow = plain.unwrap_or(SNOW);
    for (stroke, colour) in [(rim, RIM), (arms, snow), (tips, snow)].into_iter().skip(plain.is_some() as usize) {
        if let Ok(path) = stroke.build() {
            p.w.paint_path(path, super::col(colour, a));
        }
    }
    p.dot(x, y, s * 0.16, ICE, a);
}

pub(crate) fn ring_frost(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    if !front {
        p.glow(0., 0., r * 2.0, 0xbfe6ff, 0.22);
        return;
    }
    band(p, r, ICE_D, ICE_L, ow);
    // icicles along the bottom; one drop that forms, falls and starts again
    for i in 0..9u32 {
        let a = (40. + i as f32 * 12.5).to_radians();
        let ln = r * (0.12 + 0.13 * hash01(i + 3));
        let (x0, y0) = (a.cos() * r * 1.06, a.sin() * r * 1.06);
        let w = r * 0.045;
        blob(p, &[(x0 - w, y0), (x0 + w, y0), (x0, y0 + ln)], ICE_L, ow * 0.7, 1.);
        p.line(&[(x0 - w * 0.3, y0 + ln * 0.1), (x0 - w * 0.05, y0 + ln * 0.7)], ow * 0.6, 0xffffff, 0.9);
        if i == 4 {
            let u = (t * 0.5).rem_euclid(1.);
            if u < 0.6 {
                p.dot(x0, y0 + ln + r * 0.02, r * 0.025 * u / 0.6, ICE, 1.);
            } else {
                let yy = y0 + ln + r * 0.02 + (u - 0.6) / 0.4 * r * 0.5;
                p.dot(x0, yy, r * 0.03, RIM, 1. - (u - 0.6) / 0.4);
                p.dot(x0, yy, r * 0.02, ICE, 1. - (u - 0.6) / 0.4);
            }
        }
    }
    // a cap of snow on the top left: soft bumps, thin at both ends
    let n = 24;
    let inner = (0..=n).map(|i| {
        let a = (180. + i as f32 * 100. / n as f32).to_radians();
        (a.cos() * r, a.sin() * r)
    });
    let outer: Vec<P> = (0..=n).map(|i| {
        let u = i as f32 / n as f32;
        let a = (280. - u * 100.).to_radians();
        // max(0): f32 sin(PI) comes out a hair below 0, and powf would give NaN
        let h = (u * PI).sin().max(0.).powf(0.7) * (0.13 + 0.035 * (u * PI * 4.).sin().abs());
        (a.cos() * r * (1.06 + h), a.sin() * r * (1.06 + h))
    }).collect();
    let cap: Vec<P> = inner.chain(outer.iter().copied()).collect();
    blob(p, &cap, SNOW, ow, 1.);
    p.line(&outer[4..14], ow * 0.9, SNOW_D, 1.);
    // flakes falling past on both sides
    for (i, (x, s, pace)) in [(-1.3f32, 0.15f32, 0.13f32), (1.28, 0.17, 0.1), (1.5, 0.11, 0.16), (-1.5, 0.1, 0.11)].into_iter().enumerate() {
        let f = i as f32;
        let u = (t * pace + f * 0.29).rem_euclid(1.);
        let x = r * (x + 0.07 * (t * 0.9 + f * 2.).sin());
        flake(p, x, r * (-1.5 + u * 2.8), r * s, 0.5 * (t * 0.7 + f).sin(), None, 1f32.min(u * 6.).min((1. - u) * 4.));
    }
}

// ======================= Orbit =======================
/// A ringed planet; part "back" = the ring's far half, "body", "front" = near half.
pub(crate) fn planet(p: &mut Pen, x: f32, y: f32, s: f32, ow: f32, part: &str) {
    let ring_pts = |a0: f32, a1: f32| -> Vec<P> {
        (0..21).map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / 20.;
            (x + a.cos() * s * 1.75, y + a.sin() * s * 0.5)
        }).collect()
    };
    let rr = |pts: &[P]| rotp(pts, -0.35, x, y);
    match part {
        "back" => {
            p.line(&rr(&ring_pts(PI, TAU)), s * 0.32, RIM, 1.);
            p.line(&rr(&ring_pts(PI, TAU)), s * 0.18, 0xf2c37a, 1.);
        }
        "body" => {
            ring_dot(p, x, y, s, 0xf08a4b, ow, 1.);
            p.shape(&rr(&[(x - s * 0.95, y - s * 0.25), (x + s * 0.95, y - s * 0.25), (x + s * 0.95, y - s * 0.05), (x - s * 0.95, y - s * 0.05)]), 0xd96a35, 1.);
            p.shape(&rr(&[(x - s * 0.9, y + s * 0.3), (x + s * 0.9, y + s * 0.3), (x + s * 0.85, y + s * 0.45), (x - s * 0.85, y + s * 0.45)]), 0xd96a35, 1.);
            p.dot(x - s * 0.35, y - s * 0.45, s * 0.18, 0xffb07a, 1.);
        }
        _ => {
            p.line(&rr(&ring_pts(0., PI)), s * 0.32, RIM, 1.);
            p.line(&rr(&ring_pts(0., PI)), s * 0.18, 0xf2c37a, 1.);
        }
    }
}

pub(crate) fn rocket(p: &mut Pen, x: f32, y: f32, s: f32, heading: f32, t: f32, ow: f32) {
    let rr = |pts: &[P]| rotp(&tr(pts, x, y, s, false), heading, x, y);
    let fl = 0.8 + 0.2 * (t * 30.).sin();
    p.shape(&rr(&[(-0.18, 0.55), (0., 0.55 + 0.55 * fl), (0.18, 0.55)]), 0xff7a1f, 1.);
    p.shape(&rr(&[(-0.09, 0.55), (0., 0.55 + 0.3 * fl), (0.09, 0.55)]), 0xffd23f, 1.);
    blob(p, &rr(&[(-0.22, 0.3), (-0.42, 0.6), (-0.18, 0.55)]), 0xd8343f, ow, 1.);
    blob(p, &rr(&[(0.22, 0.3), (0.42, 0.6), (0.18, 0.55)]), 0xd8343f, ow, 1.);
    let mut body = vec![(0., -0.75)];
    body.extend(quad((0., -0.75), (0.3, -0.45), (0.22, 0.55), 6));
    body.push((-0.22, 0.55));
    let back = quad((-0.22, 0.55), (-0.3, -0.45), (0., -0.75), 6);
    body.extend_from_slice(&back[..back.len() - 1]);
    blob(p, &rr(&body), 0xeef1f5, ow, 1.);
    p.shape(&rr(&[(-0.08, -0.6), (0.08, -0.6), (0.2, -0.38), (-0.2, -0.38)]), 0xd8343f, 1.);
    let (wx, wy) = rr(&[(0., -0.08)])[0];
    ring_dot(p, wx, wy, s * 0.13, 0x7cc7ff, ow * 0.8, 1.);
}

pub(crate) fn ring_orbit(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    let (sa, ca) = (-0.35f32).sin_cos();
    let tilt = |x: f32, y: f32| (x * ca - y * sa, x * sa + y * ca);
    let path: Vec<P> = (0..41).map(|i| {
        let a = if front { i as f32 / 40. * PI } else { PI + i as f32 / 40. * PI };
        tilt(a.cos() * r * 1.5, a.sin() * r * 0.42)
    }).collect();
    p.line(&path, r * 0.02, 0xffffff, 0.35);
    // dots of the path, moving along it
    for i in 0..10 {
        let a = t * 0.6 + i as f32 * TAU / 10.;
        if (a.sin() > 0.) == front {
            let (x, y) = tilt(a.cos() * r * 1.5, a.sin() * r * 0.42);
            p.dot(x, y, r * 0.018, 0xffffff, if front { 0.8 } else { 0.5 });
        }
    }
    let (px_, py_) = (-r * 0.9, -r * 0.85);
    if front {
        band(p, r, 0x3554a8, 0x7c9be8, ow);
    }
    if !front {
        p.glow(0., 0., r * 2.0, 0x8fb6ff, 0.18);
        planet(p, px_, py_, r * 0.26, ow, "back");
    } else {
        // a little moon going round the planet: behind it on the far half of its way
        let a = t * 1.2;
        let (mx, my) = (px_ + a.cos() * r * 0.5, py_ + a.sin() * r * 0.18);
        let far = a.sin() < 0.;
        if far {
            ring_dot(p, mx, my, r * 0.052, 0xb9bfcc, ow * 0.8, 1.);
        }
        planet(p, px_, py_, r * 0.26, ow, "body");
        planet(p, px_, py_, r * 0.26, ow, "front");
        if !far {
            ring_dot(p, mx, my, r * 0.06, 0xd7dbe4, ow * 0.8, 1.);
        }
    }
    let rk = t * 0.6 + PI * 0.5;
    if (rk.sin() > 0.) == front {
        let (x, y) = tilt(rk.cos() * r * 1.5, rk.sin() * r * 0.42);
        let (dx, dy) = tilt(-rk.sin() * r * 1.5, rk.cos() * r * 0.42);
        let heading = dy.atan2(dx) + PI / 2.;
        rocket(p, x, y, r * if front { 0.3 } else { 0.22 }, heading, t, ow);
    }
    if front {
        for (i, (ang, s)) in [(20f32, 0.05), (330., 0.035), (120., 0.04)].into_iter().enumerate() {
            let tw = 0.5 + 0.5 * (t * 2. + i as f32 * 2.).sin();
            let a = ang.to_radians();
            p.dot(a.cos() * r * 1.3, a.sin() * r * 1.3, r * s * (0.7 + 0.3 * tw), 0xfff4c8, 0.5 + 0.5 * tw);
        }
    }
}

// ======================= Petals (sakura) =======================
pub(crate) const PK: u32 = 0xffb3cf;
pub(crate) const PK_D: u32 = 0xf07aa6;

pub(crate) fn sakura(p: &mut Pen, x: f32, y: f32, s: f32, rot: f32, ow: f32) {
    for k in 0..5 {
        let a = rot + k as f32 * TAU / 5.;
        let (cx_, cy_) = (x + a.cos() * s * 0.55, y + a.sin() * s * 0.55);
        let pet = ell(cx_, cy_, s * 0.5, s * 0.36, 16, a);
        // the notch at the tip
        let tip = (x + a.cos() * s * 1.05, y + a.sin() * s * 1.05);
        let cut: Vec<P> = pet.iter().copied().filter(|q| (q.0 - tip.0).hypot(q.1 - tip.1) > s * 0.16).collect();
        blob(p, if cut.is_empty() { &pet } else { &cut }, PK, ow * 0.7, 1.);
    }
    for k in 0..5 {
        let a = rot + k as f32 * TAU / 5. + TAU / 10.;
        p.line(&[(x, y), (x + a.cos() * s * 0.4, y + a.sin() * s * 0.4)], ow * 0.5, PK_D, 1.);
    }
    p.dot(x, y, s * 0.16, 0xffd23f, 1.);
}

pub(crate) fn petal(p: &mut Pen, x: f32, y: f32, s: f32, turn: f32, rot: f32, a: f32) {
    let pts = ell(x, y, s * turn.abs().max(0.25), s * 0.6, 12, rot);
    blob(p, &pts, PK, s * 0.22, a);
}

pub(crate) fn ring_petals(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    if !front {
        p.glow(0., 0., r * 2.0, 0xff9ec0, 0.22);
        return;
    }
    band(p, r, 0xf07aa6, 0xffc1d6, ow);
    let br = arc(r * 1.17, (-40f32).to_radians(), 60f32.to_radians(), 16, 0., 0.);
    p.line(&br, r * 0.055, RIM, 1.);
    p.line(&br, r * 0.03, 0x6b3a2e, 1.);
    let a10 = 10f32.to_radians();
    let twig = [(a10.cos() * r * 1.17, a10.sin() * r * 1.17), (r * 1.42, r * 0.02)];
    p.line(&twig, r * 0.04, RIM, 1.);
    p.line(&twig, r * 0.018, 0x6b3a2e, 1.);
    for (i, ang) in [-30f32, -5., 22., 48.].into_iter().enumerate() {
        let a = ang.to_radians();
        sakura(p, a.cos() * r * 1.17, a.sin() * r * 1.17, r * if i % 2 == 0 { 0.2 } else { 0.16 }, sway(t, i) + i as f32, ow);
    }
    sakura(p, r * 1.42, r * 0.02, r * 0.11, 0.4 + sway(t, 5), ow);
    for (i, ang) in [200f32, 235.].into_iter().enumerate() {
        let a = ang.to_radians();
        sakura(p, a.cos() * r * 1.08, a.sin() * r * 1.08, r * 0.12, sway(t, i + 6) + i as f32, ow);
    }
    for i in 0..8 {
        let fi = i as f32;
        let u = (t * 0.18 + fi / 8.).rem_euclid(1.);
        let a = (-30. + fi * 12.).to_radians();
        let x = a.cos() * r * 1.2 - u * r * 0.9 + (t * 1.8 + fi).sin() * r * 0.08;
        let y = a.sin() * r * 1.2 + u * r * 1.1;
        petal(p, x, y, r * 0.085, (t * 3. + fi).cos(), t * 1.5 + fi, (1. - u) * 0.95);
    }
}

// ======================= Leaves (autumn) =======================
pub(crate) const LV: [(u32, u32); 3] = [(0xe8731a, 0xb84f10), (0xd8343f, 0x9e1f2a), (0xf5b02e, 0xc98512)];
pub(crate) const MAPLE_R: [P; 13] = [
    (0., -1.0), (0.13, -0.70), (0.30, -0.80), (0.26, -0.48), (0.60, -0.64), (0.52, -0.36), (0.90, -0.32), (0.70, -0.12),
    (0.82, 0.08), (0.44, 0.04), (0.50, 0.30), (0.14, 0.20), (0.04, 0.42),
];

pub(crate) fn maple(x: f32, y: f32, s: f32, rot: f32) -> Vec<P> {
    let (sr, cr) = rot.sin_cos();
    MAPLE_R.iter().copied()
        .chain(MAPLE_R[1..].iter().rev().map(|&(px_, py_)| (-px_, py_)))
        .map(|(px_, py_)| (x + (px_ * cr - py_ * sr) * s, y + (px_ * sr + py_ * cr) * s))
        .collect()
}

pub(crate) fn leaf(p: &mut Pen, x: f32, y: f32, s: f32, rot: f32, flip: f32, col: (u32, u32), ow: f32, a: f32) {
    let (sr, cr) = rot.sin_cos();
    let place = |qx: f32, qy: f32| (x + qx * cr - qy * sr, y + qx * sr + qy * cr);
    let pts: Vec<P> = maple(0., 0., s, 0.).into_iter().map(|(px_, py_)| place(px_ * flip, py_)).collect();
    blob(p, &pts, col.0, ow, a);
    for tipn in [(0., -0.85), (0.72, -0.45), (-0.72, -0.45), (0.62, 0.02), (-0.62, 0.02)] {
        let tip = (tipn.0 * s * flip, tipn.1 * s);
        p.line(&[place(0., s * 0.25), place(tip.0, tip.1)], ow * 0.6, col.1, a);
    }
    p.line(&[place(0., s * 0.3), place(0., s * 0.7)], ow * 0.8, RIM, a);
}

pub(crate) fn ring_leaves(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    if !front {
        p.glow(0., 0., r * 2.0, 0xe8892f, 0.22);
        return;
    }
    band(p, r, 0xb8611f, 0xe8a060, ow);
    for (i, ang) in [200f32, 228., 256., 300., 150.].into_iter().enumerate() {
        let a = ang.to_radians();
        leaf(p, a.cos() * r * 1.12, a.sin() * r * 1.12, r * 0.2, a + PI / 2. + 0.25 * (t * 1.4 + i as f32).sin(), 1., LV[i % 3], ow, 1.);
    }
    // leaves falling, flipping as they sway
    for i in 0..4usize {
        let fi = i as f32;
        let u = (t * 0.16 + fi / 4.).rem_euclid(1.);
        let x = r * (0.6 + 0.25 * fi) + (t * 1.5 + fi * 2.).sin() * r * 0.25;
        let y = -r * 1.0 + u * r * 2.3;
        let flip = (t * 2. + fi).cos();
        let alpha = 1f32.min((1. - u) * 3.).min(u * 6.);
        leaf(p, x, y, r * 0.15, (t * 1.5 + fi * 2.).sin() * 0.6, if flip.abs() > 0.2 { flip } else { 0.2 }, LV[(i + 1) % 3], ow * 0.8, alpha);
    }
}

// ======================= Mid-Autumn =======================
pub(crate) const LRED: u32 = 0xe0393e;
pub(crate) const LRED_D: u32 = 0xa8232a;

pub(crate) fn star_lantern(p: &mut Pen, x: f32, y: f32, s: f32, rot: f32, ow: f32, glow: f32) {
    let pts: Vec<P> = (0..10).map(|k| {
        let a = rot - PI / 2. + k as f32 * TAU / 10.;
        let rr = if k % 2 == 0 { s } else { s * 0.45 };
        (x + a.cos() * rr, y + a.sin() * rr)
    }).collect();
    p.glow(x, y, s * 1.8, 0xffb43d, 0.35 * glow);
    blob(p, &pts, LRED, ow, 1.);
    let inner: Vec<P> = pts.iter().map(|q| (x + (q.0 - x) * 0.55, y + (q.1 - y) * 0.55)).collect();
    p.shape(&inner, 0xffd23f, 0.6 + 0.4 * glow);
    for k in 0..5 {
        let a = rot - PI / 2. + k as f32 * TAU / 5.;
        p.line(&[(x, y), (x + a.cos() * s * 0.9, y + a.sin() * s * 0.9)], ow * 0.5, LRED_D, 1.);
    }
    // tassels
    for k in [2., 3.] {
        let a = rot - PI / 2. + k * TAU / 5.;
        let (tx, ty) = (x + a.cos() * s, y + a.sin() * s);
        p.line(&[(tx, ty), (tx, ty + s * 0.45)], ow * 0.8, 0xffd23f, 1.);
    }
}

pub(crate) fn round_lantern(p: &mut Pen, x: f32, y: f32, s: f32, swing: f32, ow: f32, glow: f32) {
    let pp = |pts: &[P]| -> Vec<P> {
        let moved: Vec<P> = pts.iter().map(|&(a, b)| (x + a * s, y + b * s)).collect();
        rotp(&moved, swing, x, y)
    };
    p.line(&pp(&[(0., 0.), (0., 0.4)]), ow * 0.6, RIM, 1.);
    let (cx_, cy_) = pp(&[(0., 1.0)])[0];
    p.glow(cx_, cy_, s * 1.6, 0xff8c28, 0.3 * glow);
    blob(p, &pp(&ell(0., 1.0, 0.62, 0.55, 24, 0.)), LRED, ow, 1.);
    for k in [-0.3f32, 0., 0.3] {
        p.line(&pp(&[(k, 0.48), (k * 1.35, 1.0), (k, 1.52)]), ow * 0.5, LRED_D, 1.);
    }
    blob(p, &pp(&[(-0.3, 0.38), (0.3, 0.38), (0.3, 0.5), (-0.3, 0.5)]), 0xffd23f, ow * 0.6, 1.);
    blob(p, &pp(&[(-0.3, 1.5), (0.3, 1.5), (0.3, 1.62), (-0.3, 1.62)]), 0xffd23f, ow * 0.6, 1.);
    p.line(&pp(&[(0., 1.62), (0., 2.0)]), ow * 0.9, 0xffd23f, 1.);
}

pub(crate) fn ring_midautumn(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    if !front {
        // the full moon behind, top right
        p.glow(r * 0.95, -r * 0.95, r * 1.0, 0xfff1b0, 0.35);
        ring_dot(p, r * 0.95, -r * 0.95, r * 0.5, 0xfff0b8, ow, 1.);
        for (u, v, rr) in [(0.2f32, -0.15f32, 0.12f32), (-0.2, 0.15, 0.09), (0.15, 0.25, 0.07)] {
            p.dot(r * 0.95 + u * r * 0.5 * 2., -r * 0.95 + v * r * 0.5 * 2., rr * r * 0.5 * 2., 0xf2dd96, 1.);
        }
        return;
    }
    band(p, r, LRED, 0xff7f7f, ow);
    p.circle(0., 0., r * 1.06, r * 0.018, 0xffd23f, 1.);
    let glow = 0.7 + 0.3 * (t * 3.).sin() * (t * 1.7).sin();
    // the star lantern hangs from the ring and swings on its cord
    let (hy, hx) = 36f32.to_radians().sin_cos();
    let (hx, hy, swing) = (hx * r * 1.06, hy * r * 1.06, 0.14 * (t * 1.5).sin());
    let (sx, sy) = (hx - swing.sin() * r * 0.42, hy + swing.cos() * r * 0.42);
    p.line(&[(hx, hy), (sx, sy)], ow * 0.6, RIM, 1.);
    star_lantern(p, sx, sy, r * 0.3, swing, ow, glow);
    for (i, ang) in [200f32, 228.].into_iter().enumerate() {
        let a = ang.to_radians();
        round_lantern(p, a.cos() * r * 1.08, a.sin() * r * 1.08, r * 0.28, 0.15 * (t * 1.8 + i as f32 * 1.4).sin(), ow, glow);
    }
}

// ======================= Party =======================
pub(crate) const CONF: [u32; 5] = [0xf5c933, 0xff5a8a, 0x4fc3f7, 0x7ad35b, 0xb57bff];

pub(crate) fn ring_party(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    if !front {
        return;
    }
    band(p, r, 0xf5c933, 0xffe58a, ow);
    for i in 0..12 {
        let a = i as f32 / 12. * TAU;
        p.dot(a.cos() * r * 1.06, a.sin() * r * 1.06, r * 0.022, CONF[i % 5], 1.);
    }
    // balloons bobbing at the lower left, their strings tied to one knot on the ring
    let (ky, kx) = 130f32.to_radians().sin_cos();
    let (kx, ky) = (kx * r * 1.1, ky * r * 1.1);
    for (i, (bx, by, col)) in [(-1.12f32, 0.55f32, 0xff5a8au32), (-0.92, 0.78, 0x4fc3f7), (-1.28, 0.86, 0xb57bff)].into_iter().enumerate() {
        let fi = i as f32;
        let x = bx * r + (t * 1.3 + fi * 2.).sin() * r * 0.04;
        let y = by * r + (t * 1.7 + fi).sin() * r * 0.05 - r * 0.25;
        let mut string = vec![(x, y + r * 0.2)];
        string.extend(quad((x, y + r * 0.2), (x + r * 0.04, lerp((x, y), (kx, ky), 0.75).1 + r * 0.06), (kx, ky), 6));
        p.line(&string, ow * 0.5, RIM, 1.);
        blob(p, &ell(x, y, r * 0.15, r * 0.19, 24, 0.), col, ow, 1.);
        blob(p, &[(x - r * 0.03, y + r * 0.2), (x + r * 0.03, y + r * 0.2), (x, y + r * 0.16)], col, ow * 0.6, 1.);
        p.pill(x - r * 0.06, y - r * 0.07, r * 0.05, r * 0.09, 0xffffff, 0.6);
    }
    ring_dot(p, kx, ky, r * 0.035, 0xffffff, ow * 0.7, 1.);
    // a party hat on top, tilted, its pompom bouncing
    let (hx, hy) = (r * 0.42, -r * 1.0);
    let tilt = 0.45 + 0.05 * (t * 3.).sin();
    let hat = rotp(&[(hx - r * 0.2, hy), (hx + r * 0.2, hy), (hx, hy - r * 0.5)], tilt, hx, hy);
    blob(p, &hat, 0x4fc3f7, ow, 1.);
    for k in [0.35, 0.65] {
        let a1 = lerp(hat[0], hat[2], k);
        let b1 = lerp(hat[1], hat[2], k);
        p.line(&[a1, b1], r * 0.05, 0xf5c933, 1.);
    }
    p.line(&[hat[0], hat[1], hat[2], hat[0], hat[1]], ow, RIM, 1.);
    let bounce = (t * 3.).sin().abs() * r * 0.03;
    ring_dot(p, hat[2].0, hat[2].1 - bounce, r * 0.07, 0xff5a8a, ow, 1.);
    // confetti falling round the right side, turning
    for i in 0..18u32 {
        let fi = i as f32;
        let u = (t * 0.3 + hash01(i)).rem_euclid(1.);
        let x = r * (0.7 + 0.6 * hash01(i + 40)) + (t * 2. + fi).sin() * r * 0.05;
        let y = -r * 1.2 + u * r * 2.4;
        if x * x + y * y < (r * 1.12).powi(2) {
            continue;
        }
        let turn = (t * 5. + fi).cos();
        let (w, h) = (r * 0.09 * turn.abs().max(0.2), r * 0.05);
        let ang = t * 2. + fi;
        let pts = rotp(&[(x - w / 2., y - h / 2.), (x + w / 2., y - h / 2.), (x + w / 2., y + h / 2.), (x - w / 2., y + h / 2.)], ang, x, y);
        p.shape(&pts, CONF[i as usize % 5], 1f32.min((1. - u) * 4.));
    }
}

/// Draws the ring called `id`; false when there is none by that name.
pub(crate) fn ring(id: &str, p: &mut Pen, t: f32, r: f32, front: bool) -> bool {
    let f: fn(&mut Pen, f32, f32, bool) = match id {
        "frost" => ring_frost,
        "orbit" => ring_orbit,
        "petals" => ring_petals,
        "leaves" => ring_leaves,
        "midautumn" => ring_midautumn,
        "party" => ring_party,
        _ => return false,
    };
    f(p, t, r, front);
    true
}
