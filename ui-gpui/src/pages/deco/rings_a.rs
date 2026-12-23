//! Rings, batch 1 (front/back like ring_part). r = the picture's radius; t = seconds.
use super::{art::*, Pen};

pub(crate) const YE: u32 = 0xf5c933;
pub(crate) const YE_D: u32 = 0xd99a17;
pub(crate) const YE_L: u32 = 0xf9dc6e;

/// How a flower on its stalk leans now: a little to each side, each at its own pace, never round.
pub(crate) fn sway(t: f32, i: usize) -> f32 {
    let f = i as f32;
    0.1 * (t * (1.1 + 0.13 * (f % 3.)) + f * 1.7).sin()
}

/// Points with the first two again on the end, so a line round them closes.
fn shut(q: &[P]) -> Vec<P> {
    q.iter().chain(q.iter().take(2)).copied().collect()
}

// ======================= Bats =======================
pub(crate) const BAT: u32 = 0x5640a0;
pub(crate) const BAT_D: u32 = 0x2b2150;
pub(crate) const BAT_L: u32 = 0x7a64c8;

pub(crate) fn wing_pts(phase: f32) -> (Vec<P>, Vec<P>, [Vec<P>; 3]) {
    let (s, w, t, f2, f3, b) = ((0.14, -0.06), (0.56, -0.40), (1.0, -0.16), (0.80, 0.14), (0.55, 0.22), (0.16, 0.16));
    let lead = [s, (0.34, -0.30), w, (0.80, -0.34), t];
    let trail = [
        quad(t, lerp(lerp(t, f2, 0.5), w, 0.28), f2, 4),
        quad(f2, lerp(lerp(f2, f3, 0.5), w, 0.26), f3, 4),
        quad(f3, lerp(lerp(f3, b, 0.5), w, 0.2), b, 4),
    ]
    .concat();
    let band_ = [s, (0.34, -0.30), w, (0.80, -0.34), t, lerp(t, w, 0.14), (w.0 + 0.02, w.1 + 0.10), (0.33, -0.20), (s.0, s.1 + 0.06)];
    let a = 0.62 * (TAU * phase).sin();
    let k = 0.78 + 0.22 * (TAU * phase).cos().powi(2);
    let f = |pts: &[P]| rotp(&pts.iter().map(|&(x, y)| (s.0 + (x - s.0) * k, y)).collect::<Vec<_>>(), a, s.0, s.1);
    let sh: Vec<P> = lead.iter().copied().chain(trail).collect();
    (f(&sh), f(&band_), [f(&[w, t]), f(&[w, f2]), f(&[w, f3])])
}

pub(crate) fn bat(p: &mut Pen, x: f32, y: f32, s: f32, phase: f32, ow: f32, look: f32) {
    let yb = y - 0.07 * (TAU * phase).sin() * s;
    for flip in [false, true] {
        let (sh, bd, fg) = wing_pts(phase);
        p.shape(&tr(&sh, x, yb, s, flip), BAT, 1.);
        p.shape(&tr(&bd, x, yb, s, flip), BAT_L, 1.);
        for seg in &fg {
            p.line(&tr(seg, x, yb, s, flip), ow * 0.55, BAT_D, 1.);
        }
        p.line(&shut(&tr(&sh, x, yb, s, flip)), ow, RIM, 1.);
    }
    for flip in [false, true] {
        blob(p, &tr(&[(0.04, -0.34), (0.15, -0.56), (0.19, -0.30)], x, yb, s, flip), BAT_D, ow, 1.);
    }
    blob(p, &tr(&ell(0., 0.06, 0.2, 0.27, 20, 0.), x, yb, s, false), BAT_D, ow, 1.);
    p.shape(&tr(&ell(0., 0.12, 0.11, 0.15, 14, 0.), x, yb, s, false), BAT, 1.);
    blob(p, &tr(&ell(0., -0.24, 0.2, 0.17, 20, 0.), x, yb, s, false), BAT_D, ow, 1.);
    for sx in [1., -1.] {
        let (ex, ey) = (x + (0.085 * sx + look) * s, yb - 0.25 * s);
        p.dot(ex, ey, 0.062 * s, YE, 1.);
        p.dot(ex + look * 0.4 * s, ey + 0.01 * s, 0.03 * s, RIM, 1.);
    }
}

pub(crate) fn hanging_bat(p: &mut Pen, ax: f32, ay: f32, s: f32, sway: f32, blink: bool, ow: f32) {
    let pp = |pts: &[P]| rotp(&tr(pts, ax, ay, s, false), sway, ax, ay);
    for fx in [-0.07, 0.07] {
        p.line(&pp(&[(fx - 0.04, -0.02), (fx, 0.02), (fx, 0.16)]), ow * 0.8, RIM, 1.);
    }
    let mut cl = vec![(0., 0.10)];
    cl.extend(quad((0., 0.10), (0.42, 0.30), (0.30, 0.70), 6));
    cl.extend(quad((0.30, 0.70), (0.24, 0.86), (0., 0.84), 4));
    let back: Vec<P> = cl[1..cl.len() - 1].iter().rev().map(|&(x, y)| (-x, y)).collect();
    cl.extend(back);
    blob(p, &pp(&cl), BAT, ow, 1.);
    p.shape(&pp(&[(0.02, 0.14), (0.30, 0.36), (0.26, 0.66), (0.10, 0.74), (0.12, 0.40)]), BAT_L, 1.);
    p.line(&pp(&[(0.0, 0.18), (0.06, 0.5), (0.0, 0.80)]), ow * 0.6, BAT_D, 1.);
    for flip in [false, true] {
        blob(p, &pp(&tr(&[(0.05, 1.04), (0.17, 1.24), (0.19, 0.98)], 0., 0., 1., flip)), BAT_D, ow, 1.);
    }
    blob(p, &pp(&ell(0., 0.95, 0.2, 0.17, 20, 0.)), BAT_D, ow, 1.);
    for sx in [1., -1.] {
        if blink {
            p.line(&pp(&[(0.085 * sx - 0.05, 0.965), (0.085 * sx + 0.05, 0.965)]), ow * 0.7, YE, 1.);
        } else {
            let (ex, ey) = pp(&[(0.085 * sx, 0.96)])[0];
            p.dot(ex, ey, 0.062 * s, YE, 1.);
            let (qx, qy) = pp(&[(0.085 * sx, 0.95)])[0];
            p.dot(qx, qy, 0.03 * s, RIM, 1.);
        }
    }
}

pub(crate) fn spider(p: &mut Pen, ax: f32, ay: f32, drop: f32, s: f32, wig: f32, ow: f32) {
    p.line(&[(ax, ay), (ax, ay + drop)], (ow * 0.4).max(1.0), 0xcfc6e6, 0.9);
    let (bx, by) = (ax, ay + drop + 0.6 * s);
    for sx in [1., -1.] {
        let legs = [(-0.95, -1.35, 1.0, 1.35), (-0.55, -0.35, 1.25, 1.75), (0.05, 0.55, 1.25, 1.75), (0.35, 1.25, 1.0, 1.35)];
        for (i, (ky, fy, kx, fx)) in legs.into_iter().enumerate() {
            let w = wig * if i % 2 == 0 { 0.15 } else { -0.15 };
            let pts = [(bx + sx * 0.45 * s, by + (-0.2 + i as f32 * 0.15) * s), (bx + sx * kx * s, by + (ky + w) * s), (bx + sx * fx * s, by + (fy + w) * s)];
            p.line(&pts, ow * 0.7, RIM, 1.);
        }
    }
    ring_dot(p, bx, by, 0.72 * s, BAT_D, ow, 1.);
    p.dot(bx - 0.25 * s, by - 0.28 * s, 0.2 * s, BAT_L, 1.);
    ring_dot(p, bx, by - 0.78 * s, 0.42 * s, BAT_D, ow, 1.);
    for sx in [1., -1.] {
        p.dot(bx + sx * 0.17 * s, by - 0.82 * s, 0.12 * s, YE, 1.);
    }
}

/// Crescent outline: outer arc, then the inner arc back.
pub(crate) fn crescent(x: f32, y: f32, r: f32) -> (Vec<P>, (f32, f32, f32)) {
    let (cx2, cy2, r2) = (x - 0.42 * r, y - 0.30 * r, 0.86 * r);
    // intersections of the two circles
    let d = (x - cx2).hypot(y - cy2);
    let a = (r * r - r2 * r2 + d * d) / (2. * d);
    let h = (r * r - a * a).max(0.).sqrt();
    let (ux, uy) = ((cx2 - x) / d, (cy2 - y) / d);
    let (px_, py_) = (x + a * ux, y + a * uy);
    let (i1, i2) = ((px_ + h * uy, py_ - h * ux), (px_ - h * uy, py_ + h * ux));
    let ang = |q: P, cx: f32, cy: f32| (q.1 - cy).atan2(q.0 - cx);
    let (a1, a2) = (ang(i1, x, y), ang(i2, x, y));
    // outer arc the long way round, away from the second circle
    let mid_away = (y - cy2).atan2(x - cx2);
    let span = |a_from: f32, a_to: f32, through: f32| {
        let d1 = (a_to - a_from).rem_euclid(TAU);
        if (through - a_from).rem_euclid(TAU) > d1 { d1 - TAU } else { d1 }
    };
    let s_o = span(a1, a2, mid_away);
    let outer = (0..41).map(|i| {
        let u = a1 + s_o * i as f32 / 40.;
        (x + r * u.cos(), y + r * u.sin())
    });
    let (b1, b2) = (ang(i2, cx2, cy2), ang(i1, cx2, cy2));
    let toward = (y - cy2).atan2(x - cx2);
    let s_i = span(b1, b2, toward);
    let inner = (1..30).map(|i| {
        let u = b1 + s_i * i as f32 / 30.;
        (cx2 + r2 * u.cos(), cy2 + r2 * u.sin())
    });
    (outer.chain(inner).collect(), (cx2, cy2, r2))
}

pub(crate) fn moon(p: &mut Pen, x: f32, y: f32, r: f32, ow: f32) {
    let (pts, (cx2, cy2, r2)) = crescent(x, y, r);
    p.shape(&pts, YE, 1.);
    // the shade: the inner edge band
    let inner = &pts[41..];
    let shade: Vec<P> = inner
        .iter()
        .map(|q| {
            let u = (q.1 - cy2).atan2(q.0 - cx2);
            (cx2 + (r2 + 0.16 * r) * u.cos(), cy2 + (r2 + 0.16 * r) * u.sin())
        })
        .filter(|q| (q.0 - x).powi(2) + (q.1 - y).powi(2) < (r * 0.97).powi(2))
        .collect();
    if shade.len() > 2 {
        let band_: Vec<P> = shade.iter().chain(inner.iter().rev()).copied().collect();
        p.shape(&band_, YE_D, 1.);
    }
    for (u, v, rr) in [(0.62, 0.30, 0.13), (0.30, 0.66, 0.09), (0.70, -0.18, 0.08)] {
        p.dot(x + u * r, y + v * r, rr * r, YE_D, 1.);
    }
    p.line(&arc(r * 0.9, (-70f32).to_radians(), (-8f32).to_radians(), 10, x, y), ow, YE_L, 1.);
    p.line(&shut(&pts), ow, RIM, 1.);
}

pub(crate) fn ring_bats(p: &mut Pen, t: f32, r: f32, front: bool) {
    if !front {
        return;
    }
    let (ow, ph) = (r * 0.03, t / 2.);
    band(p, r, 0x7c5ce0, 0xa990f2, ow);
    let a = 122f32.to_radians();
    hanging_bat(p, a.cos() * r * 1.06, a.sin() * r * 1.06 - r * 0.04, r * 0.52, 9f32.to_radians() * (TAU * ph).sin(), t.rem_euclid(4.0) > 3.75, ow);
    let a = 38f32.to_radians();
    spider(p, a.cos() * r * 1.06 + r * 0.02, a.sin() * r * 1.06 + r * 0.05, r * (0.24 + 0.11 * (TAU * ph + 1.).sin()), r * 0.12, (2. * TAU * ph).sin(), ow);
    moon(p, r * 0.80, -r * 0.86, r * 0.40, ow);
    bat(p, -r * 1.04 + r * 0.06 * (TAU * ph).sin(), -r * 0.98 + r * 0.05 * (2. * TAU * ph).sin(), r * 0.46, (4. * ph).rem_euclid(1.), ow, 0.02);
    bat(p, -r * 1.16 + r * 0.04 * (TAU * ph + 2.).sin(), r * 0.22 + r * 0.06 * (2. * TAU * ph + 1.).sin(), r * 0.33, (5. * ph + 0.4).rem_euclid(1.), ow, -0.02);
}

// ======================= Pumpkin =======================
pub(crate) const OR: u32 = 0xf08a24;
pub(crate) const OR_D: u32 = 0xc0601a;
pub(crate) const OR_L: u32 = 0xffb25a;
pub(crate) const LEAF: u32 = 0x4f9a3c;
pub(crate) const LEAF_D: u32 = 0x2f6b2a;

/// A pumpkin of three lobes, s = its half width; glow 0..1 the candle inside.
pub(crate) fn pumpkin(p: &mut Pen, x: f32, y: f32, s: f32, glow: f32, squash: f32, ow: f32, face: bool) {
    let (sy, sx) = (1. - 0.06 * squash, 1. + 0.05 * squash);
    let cy = y + s * 0.06 * squash;
    for (lx, ly, rx, ry) in [(-0.52, 0.0, 0.56, 0.78), (0.52, 0.0, 0.56, 0.78), (0., 0.0, 0.6, 0.84)] {
        blob(p, &ell(x + lx * s * sx, cy + ly * s, rx * s * sx, ry * s * sy, 26, 0.), OR, ow, 1.);
    }
    // shade on the right lobe, light stripe on the left one
    p.shape(&ell(x + 0.66 * s * sx, cy + 0.05 * s, 0.30 * s * sx, 0.62 * s * sy, 18, 0.), OR_D, 1.);
    p.shape(&ell(x - 0.62 * s * sx, cy - 0.22 * s, 0.10 * s * sx, 0.34 * s * sy, 14, -0.25), OR_L, 1.);
    p.line(&[(x - 0.2 * s, cy - 0.72 * s * sy), (x - 0.24 * s, cy + 0.75 * s * sy)], ow * 0.6, OR_D, 1.);
    p.line(&[(x + 0.2 * s, cy - 0.72 * s * sy), (x + 0.24 * s, cy + 0.75 * s * sy)], ow * 0.6, OR_D, 1.);
    // stem and a leaf
    blob(p, &[(x - 0.08 * s, cy - 0.80 * s * sy), (x - 0.04 * s, cy - 1.12 * s * sy), (x + 0.14 * s, cy - 1.18 * s * sy), (x + 0.10 * s, cy - 0.80 * s * sy)], 0x6b4a2a, ow, 1.);
    let (l0, l1) = ((x + 0.08 * s, cy - 0.92 * s * sy), (x + 0.62 * s, cy - 0.90 * s * sy));
    let mut leaf = vec![l0];
    leaf.extend(quad(l0, (x + 0.45 * s, cy - 1.25 * s * sy), l1, 5));
    leaf.extend(quad(l1, (x + 0.35 * s, cy - 0.82 * s * sy), l0, 5).into_iter().take(4));
    blob(p, &leaf, LEAF, ow, 1.);
    if face {
        let (fc, fa) = (0xffd23f, 0.55 + 0.45 * glow);
        for sxn in [-1., 1.] {
            blob(p, &[(x + sxn * 0.42 * s, cy - 0.05 * s), (x + sxn * 0.22 * s, cy - 0.38 * s), (x + sxn * 0.06 * s, cy - 0.05 * s)], fc, ow * 0.8, fa);
        }
        let m = [
            (x - 0.48 * s, cy + 0.16 * s), (x - 0.3 * s, cy + 0.30 * s), (x - 0.16 * s, cy + 0.20 * s), (x, cy + 0.34 * s), (x + 0.16 * s, cy + 0.20 * s), (x + 0.3 * s, cy + 0.30 * s),
            (x + 0.48 * s, cy + 0.16 * s), (x + 0.34 * s, cy + 0.50 * s), (x, cy + 0.58 * s), (x - 0.34 * s, cy + 0.50 * s),
        ];
        blob(p, &m, fc, ow * 0.8, fa);
    }
}

pub(crate) fn vine(r: f32, t: f32) -> Vec<P> {
    (0..=120)
        .map(|i| {
            let a = i as f32 / 120. * TAU;
            let rr = r * 1.06 + (a * 9. + t * 0.6).sin() * r * 0.035;
            (a.cos() * rr, a.sin() * rr)
        })
        .collect()
}

pub(crate) fn ring_pumpkin(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    let fl = 0.5 + 0.5 * (t * 11.).sin() * (t * 6.3).sin();
    if !front {
        p.glow(r * 0.80, r * 0.80, r * 0.8, 0xff8c28, 0.30 + 0.15 * fl);
        return;
    }
    band(p, r, 0xe8731a, 0xffa860, ow);
    p.line(&vine(r, 0.), r * 0.03, LEAF_D, 1.);
    for i in 0..6 {
        let a = i as f32 / 6. * TAU + 0.5;
        let (lx, ly) = (a.cos() * r * 1.13, a.sin() * r * 1.13);
        let rot = a + PI / 2. + 0.25 * (t * 1.3 + i as f32).sin();
        let mut leaf = vec![(lx, ly)];
        leaf.extend(quad((lx, ly), (lx + r * 0.12, ly - r * 0.12), (lx + r * 0.2, ly), 4));
        leaf.extend(quad((lx + r * 0.2, ly), (lx + r * 0.1, ly + r * 0.06), (lx, ly), 4).into_iter().take(3));
        blob(p, &rotp(&leaf, rot, lx, ly), LEAF, ow * 0.8, 1.);
    }
    pumpkin(p, r * 0.82, r * 0.86, r * 0.36, fl, (t * 3.2).sin().max(0.).powi(4), ow, true);
    pumpkin(p, -r * 0.96, -r * 0.74, r * 0.21, fl, (t * 3.2 + 1.6).sin().max(0.).powi(4), ow, false);
}

// ======================= Hearts =======================
pub(crate) const RED: u32 = 0xff4d6d;
pub(crate) const RED_D: u32 = 0xc9284b;
pub(crate) const RED_L: u32 = 0xff9db0;

pub(crate) fn heart(x: f32, y: f32, s: f32, n: usize) -> Vec<P> {
    (0..n)
        .map(|i| {
            let u = TAU * i as f32 / n as f32;
            let hx = 16. * u.sin().powi(3);
            let hy = -(13. * u.cos() - 5. * (2. * u).cos() - 2. * (3. * u).cos() - (4. * u).cos());
            (x + hx / 17. * s, y + hy / 17. * s)
        })
        .collect()
}

pub(crate) fn heart_full(p: &mut Pen, x: f32, y: f32, s: f32, ow: f32, col: (u32, u32, u32), a: f32) {
    blob(p, &heart(x, y, s, 28), col.0, ow, a);
    p.shape(&heart(x + s * 0.18, y + s * 0.12, s * 0.62, 20), col.1, a);
    p.pill(x - s * 0.45, y - s * 0.38, s * 0.22, s * 0.34, col.2, a);
}

pub(crate) fn ring_hearts(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    let beat = 1. + 0.06 * (t * 4.2).sin().max(0.).powi(8);
    if !front {
        p.glow(0., 0., r * 2.2 * beat, 0xff5a8a, 0.22);
        return;
    }
    band(p, r * beat, 0xff5a8a, 0xffa3bd, ow);
    // hearts that leave the ring and float up, fading
    for i in 0..7 {
        let fi = i as f32;
        let u = (t * 0.25 + fi / 7.).rem_euclid(1.);
        let a = (-90f32).to_radians() + (fi - 3.) * 0.42;
        let x = a.cos() * r * 1.12 + (t * 2. + fi).sin() * r * 0.05;
        let y = a.sin() * r * 1.12 - u * r * 0.45;
        let s = r * (0.06 + 0.03 * (i % 2) as f32);
        heart_full(p, x, y, s, ow * 0.6, (0xff7a95, RED, 0xffd0da), 1. - u);
    }
    for (i, (ang, s)) in [(200f32, 0.13), (160., 0.10), (20., 0.11), (330., 0.09)].into_iter().enumerate() {
        let a = ang.to_radians() + 0.05 * (t * 1.5 + i as f32).sin();
        heart_full(p, a.cos() * r * 1.1, a.sin() * r * 1.1, r * s, ow, (RED, RED_D, RED_L), 1.);
    }
    let pump = 1. + 0.14 * (t * 4.2).sin().max(0.).powi(8);
    heart_full(p, r * 0.80, r * 0.80, r * 0.26 * pump, ow, (RED, RED_D, RED_L), 1.);
}

// ======================= Mai (Tết) =======================
pub(crate) const MAI: u32 = 0xffd43b;
pub(crate) const MAI_D: u32 = 0xe0a91c;
pub(crate) const MAI_C: u32 = 0xe8731a;

pub(crate) fn blossom(p: &mut Pen, x: f32, y: f32, s: f32, rot: f32, ow: f32) {
    for k in 0..5 {
        let a = rot + k as f32 * TAU / 5.;
        let (px_, py_) = (x + a.cos() * s * 0.55, y + a.sin() * s * 0.55);
        blob(p, &ell(px_, py_, s * 0.5, s * 0.38, 16, a), MAI, ow * 0.7, 1.);
    }
    for k in 0..5 {
        let a = rot + k as f32 * TAU / 5.;
        p.dot(x + a.cos() * s * 0.62, y + a.sin() * s * 0.62, s * 0.16, MAI_D, 1.);
    }
    ring_dot(p, x, y, s * 0.24, MAI_C, ow * 0.6, 1.);
    for k in 0..6 {
        let a = rot * 0.5 + k as f32 * TAU / 6.;
        p.dot(x + a.cos() * s * 0.34, y + a.sin() * s * 0.34, s * 0.05, 0x8a3a12, 1.);
    }
}

pub(crate) fn envelope(p: &mut Pen, ax: f32, ay: f32, s: f32, swing: f32, ow: f32) {
    let pp = |pts: &[P]| rotp(&pts.iter().map(|&(x, y)| (ax + x * s, ay + y * s)).collect::<Vec<_>>(), swing, ax, ay);
    p.line(&pp(&[(0., 0.), (0., 0.35)]), ow * 0.6, 0xd8343f, 1.);
    blob(p, &pp(&[(-0.36, 0.35), (0.36, 0.35), (0.36, 1.25), (-0.36, 1.25)]), 0xd8343f, ow, 1.);
    blob(p, &pp(&[(-0.36, 0.35), (0.36, 0.35), (0., 0.62)]), 0xb4232f, ow * 0.8, 1.);
    let (cx, cy) = pp(&[(0., 0.88)])[0];
    ring_dot(p, cx, cy, 0.16 * s, 0xffd43b, ow * 0.6, 1.);
}

pub(crate) fn ring_mai(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    if !front {
        p.glow(0., 0., r * 2.0, 0xf5c542, 0.25);
        return;
    }
    band(p, r, 0xd8343f, 0xff7a7f, ow);
    p.circle(0., 0., r * 1.06, r * 0.018, 0xffd43b, 1.);
    // a branch along the top-left with blossoms, buds that open and close slowly
    let br = arc(r * 1.17, 175f32.to_radians(), 285f32.to_radians(), 16, 0., 0.);
    p.line(&br, r * 0.05, RIM, 1.);
    p.line(&br, r * 0.028, 0x6b3a1e, 1.);
    for (i, ang) in [185f32, 212., 240., 268.].into_iter().enumerate() {
        let a = ang.to_radians();
        blossom(p, a.cos() * r * 1.17, a.sin() * r * 1.17, r * if i % 2 == 0 { 0.17 } else { 0.13 }, sway(t, i) + i as f32, ow);
    }
    for (i, ang) in [40f32, 70., 110.].into_iter().enumerate() {
        let a = ang.to_radians();
        blossom(p, a.cos() * r * 1.1, a.sin() * r * 1.1, r * 0.12, sway(t, i + 4) + i as f32 * 2., ow);
    }
    for (i, ang) in [-20f32, 5.].into_iter().enumerate() {
        let a = ang.to_radians();
        envelope(p, a.cos() * r * 1.1, a.sin() * r * 1.1, r * 0.3, 0.18 * (t * 2. + i as f32 * 1.3).sin(), ow);
    }
    // petals drifting off
    for i in 0..5 {
        let fi = i as f32;
        let u = (t * 0.2 + fi / 5.).rem_euclid(1.);
        let a = (200. + fi * 25.).to_radians();
        let (x, y) = (a.cos() * r * 1.2 + u * r * 0.5, a.sin() * r * 1.2 + u * r * 0.9);
        p.shape(&ell(x, y, r * 0.05, r * 0.03, 10, t * 2. + fi), MAI, 1. - u);
    }
}

// ======================= Cat (new) =======================
pub(crate) const CAT: u32 = 0x3b4250;
pub(crate) const CAT_L: u32 = 0x5b6577;
pub(crate) const PINK: u32 = 0xf29bb0;

pub(crate) fn ring_cat(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    if !front {
        return;
    }
    band(p, r, YE, YE_L, ow);
    // head peeking over the top of the ring, ears twitching now and then
    let (hx, hy) = (-r * 0.18, -r * 1.12);
    // a question-mark tail rising behind the head on the right, swishing
    let sw = (t * 1.8).sin();
    let (bx, by) = (hx + 0.30 * r, hy + 0.18 * r);
    let mut spine = vec![(0., 0.)];
    spine.extend(quad((0., 0.), (0.62, 0.08), (0.50, -0.42), 7));
    spine.extend(quad((0.50, -0.42), (0.42, -0.70), (0.20, -0.58), 6));
    let spine = rotp(&spine.iter().map(|&(x, y)| (bx + x * r, by + y * r)).collect::<Vec<_>>(), sw * 0.28, bx, by);
    let (mut left, mut right) = (vec![], vec![]);
    let n = spine.len();
    for (i, &(x, y)) in spine.iter().enumerate() {
        let (j, k) = ((i + 1).min(n - 1), i.saturating_sub(1));
        let (dx, dy) = (spine[j].0 - spine[k].0, spine[j].1 - spine[k].1);
        let l = dx.hypot(dy);
        let l = if l == 0. { 1. } else { l };
        let w = r * (0.075 - 0.035 * i as f32 / (n - 1) as f32);
        left.push((x - dy / l * w, y + dx / l * w));
        right.push((x + dy / l * w, y - dx / l * w));
    }
    let outline: Vec<P> = left.iter().chain(right.iter().rev()).copied().collect();
    blob(p, &outline, CAT, ow, 1.);
    p.line(&left[3..11], ow * 0.9, CAT_L, 1.);
    let tw = if t.rem_euclid(5.0) < 1.3 { (t * 5.0).sin().max(0.).powi(12) } else { 0.0 };
    for (sxn, flick) in [(-1., tw), (1., 0.0)] {
        let ear = [(hx + sxn * 0.20 * r, hy - 0.18 * r), (hx + sxn * (0.36 + 0.04 * flick) * r, hy - (0.52 - 0.08 * flick) * r), (hx + sxn * 0.42 * r, hy - 0.08 * r)];
        blob(p, &ear, CAT, ow, 1.);
        p.shape(&[lerp(ear[0], ear[2], 0.25), lerp(ear[1], ear[2], 0.2), lerp(ear[0], ear[2], 0.75)], PINK, 1.);
    }
    blob(p, &ell(hx, hy, r * 0.44, r * 0.34, 30, 0.), CAT, ow, 1.);
    p.shape(&ell(hx - r * 0.2, hy - r * 0.16, r * 0.12, r * 0.06, 12, -0.4), CAT_L, 1.);
    let blink = t.rem_euclid(3.7) > 3.55;
    for sxn in [-1., 1.] {
        let (ex, ey) = (hx + sxn * 0.17 * r, hy - 0.02 * r);
        if blink {
            p.line(&[(ex - 0.08 * r, ey), (ex + 0.08 * r, ey)], ow * 0.9, YE, 1.);
        } else {
            ring_dot(p, ex, ey, r * 0.085, YE, ow * 0.6, 1.);
            p.pill(ex + r * 0.012 * (t * 0.7).sin(), ey, r * 0.04, r * 0.12, RIM, 1.);
        }
    }
    p.shape(&[(hx - 0.05 * r, hy + 0.10 * r), (hx + 0.05 * r, hy + 0.10 * r), (hx, hy + 0.16 * r)], PINK, 1.);
    p.line(&[(hx - 0.1 * r, hy + 0.2 * r), (hx, hy + 0.16 * r), (hx + 0.1 * r, hy + 0.2 * r)], ow * 0.7, RIM, 1.);
    for sxn in [-1., 1.] {
        for k in [-1., 1.] {
            p.line(&[(hx + sxn * 0.24 * r, hy + (0.13 + 0.03 * k) * r), (hx + sxn * 0.56 * r, hy + (0.10 + 0.08 * k) * r)], ow * 0.5, 0xd0d4dc, 0.9);
        }
    }
    // two paws over the ring
    for px_ in [hx - 0.26 * r, hx + 0.26 * r] {
        blob(p, &ell(px_, hy + 0.40 * r, r * 0.13, r * 0.09, 18, 0.), CAT, ow, 1.);
        for k in [-1., 0., 1.] {
            p.line(&[(px_ + k * 0.045 * r, hy + 0.44 * r), (px_ + k * 0.045 * r, hy + 0.48 * r)], ow * 0.5, RIM, 1.);
        }
    }
}

// ======================= Ocean (new) =======================
pub(crate) const SEA: u32 = 0x2f8fd8;
pub(crate) const SEA_L: u32 = 0x7cc7ff;
pub(crate) const FOAM: u32 = 0xe8f6ff;
pub(crate) const FISH: [(u32, u32); 2] = [(0xff7a59, 0xd9502f), (0xf5c933, 0xd99a17)];

pub(crate) fn fish(p: &mut Pen, x: f32, y: f32, s: f32, heading: f32, wag: f32, col: (u32, u32), ow: f32) {
    let (c, d) = col;
    let mut body = vec![(0.55, 0.)];
    body.extend(quad((0.55, 0.), (0.15, -0.55), (-0.45, -0.05), 8));
    body.extend(quad((-0.45, 0.05), (0.15, 0.55), (0.55, 0.), 8).into_iter().take(7));
    let tail = [(-0.38, 0.), (-0.75, -0.32 + wag * 0.12), (-0.66, 0. + wag * 0.05), (-0.75, 0.32 + wag * 0.12)];
    let fin = [(0.05, -0.22), (-0.15, -0.48), (-0.22, -0.2)];
    // (It rolls over as it turns back, so its belly stays below.)
    let c0 = heading.cos() * 3.;
    let roll = c0.clamp(-1., 1.).abs().max(0.3) * if c0 < 0. { -1. } else { 1. };
    let rr = |pts: &[P]| rotp(&tr(&pts.iter().map(|q| (q.0, q.1 * roll)).collect::<Vec<_>>(), x, y, s, false), heading, x, y);
    blob(p, &rr(&tail), d, ow, 1.);
    blob(p, &rr(&fin), d, ow, 1.);
    blob(p, &rr(&body), c, ow, 1.);
    p.shape(&rr(&[(0.05, -0.30), (0.18, -0.28), (0.18, 0.28), (0.05, 0.30)]), 0xffffff, 0.85);
    let (ex, ey) = rr(&[(0.32, -0.08)])[0];
    p.dot(ex, ey, s * 0.08, RIM, 1.);
    p.dot(ex - s * 0.02, ey - s * 0.02, s * 0.025, 0xffffff, 1.);
}

pub(crate) fn ring_ocean(p: &mut Pen, t: f32, r: f32, front: bool) {
    let ow = r * 0.03;
    if !front {
        return;
    }
    band(p, r, SEA, SEA_L, ow);
    // a wave crest riding the ring's top
    let crest: Vec<P> = (0..81)
        .map(|i| {
            let a = (190. + i as f32 * 2.).to_radians();
            let m = r * 1.06 + r * 0.05 * (a * 6. - t * 2.).sin().max(0.);
            (a.cos() * m, a.sin() * m)
        })
        .collect();
    p.line(&crest, r * 0.035, FOAM, 0.95);
    // seaweed standing on the ring's left shoulder, swaying from its foot
    for (k, (bx, h)) in [(212f32, 0.46f32), (222., 0.34), (203., 0.3)].into_iter().enumerate() {
        let (by, bx) = (bx.to_radians().sin() * r * 1.08, bx.to_radians().cos() * 1.08);
        let pts: Vec<P> = (0..11)
            .map(|i| {
                let u = i as f32 / 10.;
                (bx * r + (t * 1.6 + u * 3. + k as f32).sin() * r * 0.07 * u, by - u * r * h)
            })
            .collect();
        p.line(&pts, r * 0.075, RIM, 1.);
        p.line(&pts, r * 0.075 - ow * 1.6, 0x3fae6a, 1.);
    }
    // bubbles rising from the bottom right
    for i in 0..6 {
        let fi = i as f32;
        let u = (t * 0.35 + fi / 6.).rem_euclid(1.);
        let x = r * 0.75 + (t * 2. + fi * 1.7).sin() * r * 0.06 + fi * r * 0.04;
        let y = r * 1.05 - u * r * 0.9;
        let rr = r * (0.035 + 0.02 * (i % 3) as f32);
        p.circle(x, y, rr, r * 0.014, FOAM, 0.9 * (1. - u * 0.7));
        p.dot(x - rr * 0.35, y - rr * 0.35, rr * 0.25, 0xffffff, 0.9 * (1. - u));
    }
    for (i, (sp, size)) in [(0.42f32, 0.42f32), (0.3, 0.3)].into_iter().enumerate() {
        let a = t * sp + i as f32 * 2.4 + 0.3;
        let rad = r * (1.28 + 0.04 * (t * 1.7 + i as f32).sin());
        fish(p, a.cos() * rad, a.sin() * rad, r * size, a + PI / 2., (t * 8. + i as f32).sin(), FISH[i], ow);
    }
}

/// Draws the ring of that id; false if there is none.
pub(crate) fn ring(id: &str, p: &mut Pen, t: f32, r: f32, front: bool) -> bool {
    let f: fn(&mut Pen, f32, f32, bool) = match id {
        "bats" => ring_bats,
        "pumpkin" => ring_pumpkin,
        "hearts" => ring_hearts,
        "mai" => ring_mai,
        "cat" => ring_cat,
        "ocean" => ring_ocean,
        _ => return false,
    };
    f(p, t, r, front);
    true
}
