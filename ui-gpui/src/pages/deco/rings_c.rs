//! Rings, batch 3: music, bee, rainbow, donut.
use super::{art::*, Pen};

// ======================= Music =======================
pub(crate) const NOTE: [u32; 5] = [0xff5a8a, 0x4fc3f7, 0xf5c933, 0x7ad35b, 0xb57bff];

/// A note: kind 0 a quaver (one flag), 1 two quavers beamed.
pub(crate) fn note(p: &mut Pen, x: f32, y: f32, s: f32, kind: u32, col: u32, ow: f32, a: f32) {
    if kind == 0 {
        blob(p, &ell(x, y, s * 0.34, s * 0.25, 18, -0.4), col, ow, a);
        p.line(&[(x + s * 0.3, y - s * 0.05), (x + s * 0.3, y - s * 1.05)], ow * 1.6, RIM, a);
        let top = (x + s * 0.3, y - s * 1.05);
        let mut flag = vec![top];
        flag.extend(quad(top, (x + s * 0.75, y - s * 0.75), (x + s * 0.62, y - s * 0.35), 5));
        p.line(&flag, ow * 1.6, RIM, a);
    } else {
        for dx in [0f32, 0.8] {
            let dy = if dx != 0. { 0.1 } else { 0. };
            blob(p, &ell(x + dx * s, y + dy * s, s * 0.3, s * 0.22, 18, -0.4), col, ow, a);
        }
        p.line(&[(x + s * 0.27, y - s * 0.05), (x + s * 0.27, y - s * 1.0)], ow * 1.6, RIM, a);
        p.line(&[(x + s * 1.07, y + s * 0.05), (x + s * 1.07, y - s * 0.9)], ow * 1.6, RIM, a);
        blob(p, &[(x + s * 0.27, y - s * 1.0), (x + s * 1.07, y - s * 0.9), (x + s * 1.07, y - s * 0.74), (x + s * 0.27, y - s * 0.84)], RIM, 0., a);
    }
}

pub(crate) fn ring_music(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    if !front {
        p.glow(0., 0., r * 2.0, 0xb57bff, 0.22);
        return;
    }
    // the band is a record's edge: dark with grooves, its label colour turning round it
    p.circle(0., 0., r * 1.08, r * 0.16, RIM, 1.);
    p.circle(0., 0., r * 1.08, r * 0.12, 0x2a2533, 1.);
    for k in [-0.035f32, 0., 0.035] {
        p.circle(0., 0., r * (1.08 + k), r * 0.006, 0x4a4357, 1.);
    }
    let a0 = t * 1.2;
    p.line(&arc(r * 1.08, a0, a0 + 0.9, 14, 0., 0.), r * 0.03, 0xb57bff, 0.9);
    p.line(&arc(r * 1.08, a0 + PI, a0 + PI + 0.9, 14, 0., 0.), r * 0.03, 0xff5a8a, 0.9);
    // an equaliser of bars standing on the lower right of the ring, bouncing
    for i in 0..9usize {
        let fi = i as f32;
        let ang = (20. + fi * 9.).to_radians();
        let hgt = r * (0.08 + 0.22 * (t * (3. + fi * 0.7) + fi * 1.3).sin().abs());
        let a = (ang.cos() * r * 1.17, ang.sin() * r * 1.17);
        let b = (ang.cos() * (r * 1.17 + hgt), ang.sin() * (r * 1.17 + hgt));
        p.line(&[a, b], r * 0.075, RIM, 1.);
        p.line(&[lerp(a, b, 0.0), lerp(b, a, 0.06)], r * 0.045, NOTE[i % 5], 1.);
    }
    // notes rising from the top left, swaying, fading
    for i in 0..5u32 {
        let fi = i as f32;
        let u = (t * 0.28 + fi / 5.).rem_euclid(1.);
        let x = -r * 0.9 - (t * 1.5 + fi).sin() * r * 0.15 - u * r * 0.2;
        let y = -r * 0.6 - u * r * 0.9;
        note(p, x, y, r * (0.3 + 0.05 * (i % 2) as f32), i % 2, NOTE[i as usize], ow * 0.8, 1f32.min((1. - u) * 3.).min(u * 6.));
    }
}

// ======================= Bee =======================
pub(crate) const BEE: u32 = 0xf5c933;


/// A bee facing right (left when `flip`), tilted by `heading`.
pub(crate) fn bee(p: &mut Pen, x: f32, y: f32, s: f32, t: f32, heading: f32, flip: bool, ow: f32) {
    let f = 0.4 + 0.6 * (t * 28.).sin().abs();
    let r_ = |pts: &[P]| rotp(&tr(pts, x, y, s, flip), heading, x, y);
    for sx in [-1f32, 1.] {
        blob(p, &r_(&ell(-0.1, -0.45 * f, 0.32, 0.42 * f, 16, 0.4 * sx)), 0xe6f6ff, ow * 0.7, 0.85);
    }
    blob(p, &r_(&ell(0., 0., 0.6, 0.42, 24, 0.)), BEE, ow, 1.);
    for dx in [-0.12f32, 0.16] {
        p.shape(&r_(&[(dx, -0.42), (dx + 0.14, -0.4), (dx + 0.14, 0.4), (dx, 0.42)]), RIM, 1.);
    }
    blob(p, &r_(&[(-0.6, -0.06), (-0.82, 0.), (-0.6, 0.06)]), RIM, ow * 0.5, 1.);
    if let [(ex, ey)] = r_(&[(0.38, -0.1)])[..] {
        p.dot(ex, ey, 0.08 * s, RIM, 1.);
        p.dot(ex, ey - 0.03 * s, 0.03 * s, 0xffffff, 1.);
    }
    for sx in [-1f32, 1.] {
        p.line(&r_(&[(0.45, -0.3), (0.62 + sx * 0.05, -0.62)]), ow * 0.6, RIM, 1.);
    }
}

pub(crate) fn daisy(p: &mut Pen, x: f32, y: f32, s: f32, rot: f32, ow: f32, col: u32, mid: u32) {
    for k in 0..8 {
        let a = rot + k as f32 * TAU / 8.;
        blob(p, &ell(x + a.cos() * s * 0.55, y + a.sin() * s * 0.55, s * 0.42, s * 0.2, 14, a), col, ow * 0.6, 1.);
    }
    ring_dot(p, x, y, s * 0.3, mid, ow * 0.6, 1.);
}

pub(crate) fn honeycomb(p: &mut Pen, x: f32, y: f32, s: f32, ow: f32) {
    let pts: Vec<P> = (0..6).map(|k| {
        let a = PI / 6. + k as f32 * TAU / 6.;
        (x + a.cos() * s, y + a.sin() * s)
    }).collect();
    blob(p, &pts, 0xf5b02e, ow, 1.);
    let inner: Vec<P> = pts.iter().map(|q| (x + (q.0 - x) * 0.6, y + (q.1 - y) * 0.6)).collect();
    p.shape(&inner, 0xffd166, 1.);
}

pub(crate) fn ring_bee(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    if !front {
        p.glow(0., 0., r * 2.0, 0xffd166, 0.22);
        return;
    }
    band(p, r, 0x7ad35b, 0xb8ee96, ow);
    // leaves and daisies along the lower left
    for ang in [120f32, 140., 160., 182., 205.] {
        let a = ang.to_radians();
        let (x, y) = (a.cos() * r * 1.1, a.sin() * r * 1.1);
        let tip = (x + a.cos() * r * 0.3, y + a.sin() * r * 0.3);
        let mut lf = vec![(x, y)];
        lf.extend(quad((x, y), (x + (a + 0.6).cos() * r * 0.25, y + (a + 0.6).sin() * r * 0.25), tip, 5));
        let back = quad(tip, (x + (a - 0.6).cos() * r * 0.25, y + (a - 0.6).sin() * r * 0.25), (x, y), 5);
        lf.extend_from_slice(&back[..back.len() - 1]);
        blob(p, &lf, 0x3fae6a, ow * 0.8, 1.);
    }
    for (i, &(ang, s)) in [(130f32, 0.2f32), (170., 0.24), (200., 0.16)].iter().enumerate() {
        let a = ang.to_radians();
        daisy(p, a.cos() * r * 1.12, a.sin() * r * 1.12, r * s, t * 0.2 + i as f32, ow, [0xffffff, 0xffb3cf, 0xffffff][i], 0xf5b02e);
    }
    honeycomb(p, r * 0.84, -r * 0.82, r * 0.16, ow);
    honeycomb(p, r * 1.1, -r * 0.66, r * 0.13, ow);
    // two bees looping round the ring on a figure of eight, facing the way they fly
    for i in 0..2 {
        let fi = i as f32;
        let u = t * 0.6 + fi * PI;
        let x = u.cos() * r * 1.32;
        let y = (u * 2.).sin() * r * 0.35 + u.sin() * r * 0.9;
        let dx = -u.sin() * 1.32;
        let dy = (u * 2.).cos() * 0.7 + u.cos() * 0.9;
        let flip = dx < 0.;
        let tilt = dy.atan2(dx.abs()) * 0.4;
        bee(p, x, y, r * 0.3, t + fi, if flip { -tilt } else { tilt }, flip, ow);
    }
}

// ======================= Rainbow =======================
pub(crate) const RAIN: [u32; 6] = [0xff5a5f, 0xff9f43, 0xf5c933, 0x7ad35b, 0x4fc3f7, 0xb57bff];

pub(crate) fn cloud(p: &mut Pen, x: f32, y: f32, s: f32, ow: f32, col: u32) {
    const BUMPS: [(f32, f32, f32); 4] = [(-0.55, 0.12, 0.38), (-0.18, -0.12, 0.5), (0.3, -0.05, 0.42), (0.65, 0.15, 0.3)];
    for &(bx, by, br) in &BUMPS {
        p.dot(x + bx * s, y + by * s, br * s + ow / 2., RIM, 1.);
    }
    p.pill(x + 0.05 * s, y + 0.3 * s, 1.6 * s + ow, 0.5 * s + ow, RIM, 1.);
    for &(bx, by, br) in &BUMPS {
        p.dot(x + bx * s, y + by * s, br * s - ow / 2., col, 1.);
    }
    p.pill(x + 0.05 * s, y + 0.3 * s, 1.6 * s - ow, 0.5 * s - ow, col, 1.);
    p.pill(x + 0.1 * s, y + 0.42 * s, 1.3 * s, 0.16 * s, 0xd6e2f2, 1.);
}

pub(crate) fn ring_rainbow(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    if !front {
        p.glow(0., 0., r * 2.0, 0xffffff, 0.18);
        return;
    }
    // six bands round the picture, a light running round them
    p.circle(0., 0., r * 1.1, r * 0.2, RIM, 1.);
    for j in 0..6usize {
        p.circle(0., 0., r * (1.02 + j as f32 * 0.032), r * 0.034, RAIN[5 - j], 1.);
    }
    let a0 = t * 0.9;
    p.line(&arc(r * 1.1, a0, a0 + 0.5, 10, 0., 0.), r * 0.18, 0xffffff, 0.25);
    // clouds at both ends of an arch over the top, the arch's colours drawn on
    let sw = (t * 1.2).sin() * r * 0.03;
    cloud(p, -r * 1.0, -r * 0.66 + sw, r * 0.36, ow, 0xffffff);
    cloud(p, r * 1.02, r * 0.62 - sw, r * 0.38, ow, 0xffffff);
    for i in 0..3 {
        let fi = i as f32;
        let u = (t * 0.5 + fi / 3.).rem_euclid(1.);
        let x = r * 1.02 + (fi - 1.) * r * 0.12;
        let y = r * 0.8 + u * r * 0.5;
        p.line(&[(x, y), (x - r * 0.02, y + r * 0.08)], ow * 0.9, 0x4fc3f7, 1. - u);
    }
    for i in 0..4 {
        let fi = i as f32;
        let tw = (t * 2.5 + fi * 1.6).sin().max(0.);
        let a = (-60. + fi * 25.).to_radians();
        p.twinkle(a.cos() * r * 1.38, a.sin() * r * 1.38, r * 0.08 * tw, 0xfff4c8, tw);
    }
}

// ======================= Donut =======================
pub(crate) const SPRK: [u32; 5] = [0xff5a8a, 0x4fc3f7, 0xf5c933, 0x7ad35b, 0xffffff];

pub(crate) fn ring_donut(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    if !front {
        return;
    }
    // the dough, then the icing with drips, then sprinkles that never move
    p.circle(0., 0., r * 1.14, r * 0.34 + ow * 2., RIM, 1.);
    p.circle(0., 0., r * 1.14, r * 0.34, 0xe0a060, 1.);
    let ice: Vec<P> = (0..145).map(|i| {
        let a = i as f32 / 144. * TAU;
        let drip = (a * 7. + 1.3).sin().max(0.).powi(3) * 0.1 + 0.012 * (a * 13.).sin();
        (a.cos() * r * (1.22 + drip), a.sin() * r * (1.22 + drip))
    }).collect();
    let inner: Vec<P> = (0..73).map(|i| {
        let a = i as f32 / 72. * TAU;
        (a.cos() * r * 1.04, a.sin() * r * 1.04)
    }).collect();
    let mut icing = ice.clone();
    icing.extend(inner.iter().rev());
    p.shape(&icing, 0xff8fb8, 1.);
    p.line(&ice, ow, RIM, 1.);
    p.line(&inner, ow, RIM, 1.);
    p.line(&arc(r * 1.17, 200f32.to_radians(), 250f32.to_radians(), 12, 0., 0.), r * 0.03, 0xffc4d9, 1.);
    for i in 0..28u32 {
        let a = hash01(i + 3) * TAU + t * 0.15;
        let rr = r * (1.07 + 0.13 * hash01(i + 9));
        let rot = hash01(i + 17) * TAU + t * 0.15;
        let (x, y) = (a.cos() * rr, a.sin() * rr);
        let (dx, dy) = (rot.cos() * r * 0.04, rot.sin() * r * 0.04);
        p.line(&[(x - dx, y - dy), (x + dx, y + dy)], r * 0.032, SPRK[i as usize % 5], 1.);
    }
}

/// Draws the ring called `id`; false when there is none by that name.
pub(crate) fn ring(id: &str, p: &mut Pen, t: f32, r: f32, front: bool) -> bool {
    let f: fn(&mut Pen, f32, f32, bool) = match id {
        "music" => ring_music,
        "bee" => ring_bee,
        "rainbow" => ring_rainbow,
        "donut" => ring_donut,
        _ => return false,
    };
    f(p, t, r, front);
    true
}
