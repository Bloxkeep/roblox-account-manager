//! The small pieces every drawn decoration is made of: a filled shape with the dark line round it, outlined dots,
//! ellipses, turned and moved points, curves. Everything is drawn anew each frame with the Pen's paths: no picture is
//! kept, so a decoration costs no memory while it plays and stays sharp at any size.
use super::Pen;
pub(crate) use std::f32::consts::{PI, TAU};

pub(crate) type P = (f32, f32);

/// The dark outline every drawn thing has.
pub(crate) const RIM: u32 = 0x15181e;

/// A filled shape with the dark outline round it.
pub(crate) fn blob(p: &mut Pen, pts: &[P], fill: u32, ow: f32, a: f32) {
    p.shape(pts, fill, a);
    if ow > 0. && pts.len() > 2 {
        let mut q = pts.to_vec();
        q.push(pts[0]);
        q.push(pts[1]);
        p.line(&q, ow, RIM, a);
    }
}

/// A filled round with the dark outline (two dots).
pub(crate) fn ring_dot(p: &mut Pen, x: f32, y: f32, r: f32, fill: u32, ow: f32, a: f32) {
    p.dot(x, y, r + ow / 2., RIM, a);
    p.dot(x, y, r - ow / 2., fill, a);
}

/// An ellipse of `n` points, turned by `rot`.
pub(crate) fn ell(cx: f32, cy: f32, rx: f32, ry: f32, n: usize, rot: f32) -> Vec<P> {
    let (s, c) = rot.sin_cos();
    (0..n).map(|i| {
        let (si, ci) = (TAU * i as f32 / n as f32).sin_cos();
        (cx + rx * ci * c - ry * si * s, cy + rx * ci * s + ry * si * c)
    }).collect()
}

/// Points turned by `a` round `ox`, `oy`.
pub(crate) fn rotp(pts: &[P], a: f32, ox: f32, oy: f32) -> Vec<P> {
    let (s, c) = a.sin_cos();
    pts.iter().map(|&(x, y)| (ox + (x - ox) * c - (y - oy) * s, oy + (x - ox) * s + (y - oy) * c)).collect()
}

/// Points scaled by `k` (mirrored left to right when `flip`) and moved to `dx`, `dy`.
pub(crate) fn tr(pts: &[P], dx: f32, dy: f32, k: f32, flip: bool) -> Vec<P> {
    pts.iter().map(|&(x, y)| (dx + if flip { -x } else { x } * k, dy + y * k)).collect()
}

pub(crate) fn lerp(a: P, b: P, t: f32) -> P {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// A curve from `a` toward `c` to `b`, in `n` steps (`a` itself left out).
pub(crate) fn quad(a: P, c: P, b: P, n: usize) -> Vec<P> {
    (1..=n).map(|i| {
        let t = i as f32 / n as f32;
        let u = 1. - t;
        (u * u * a.0 + 2. * u * t * c.0 + t * t * b.0, u * u * a.1 + 2. * u * t * c.1 + t * t * b.1)
    }).collect()
}

/// A piece of a circle, from `a0` to `a1`, `n` steps (both ends kept).
pub(crate) fn arc(r: f32, a0: f32, a1: f32, n: usize, cx: f32, cy: f32) -> Vec<P> {
    (0..=n).map(|i| {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        (cx + r * a.cos(), cy + r * a.sin())
    }).collect()
}

/// A ring's band: a dark line with the colour inside it and a lit stroke on its top left.
pub(crate) fn band(p: &mut Pen, r: f32, hex: u32, light: u32, _ow: f32) {
    p.circle(0., 0., r * 1.06, r * 0.11, RIM, 1.);
    p.circle(0., 0., r * 1.06, r * 0.055, hex, 1.);
    p.line(&arc(r * 1.06, 196f32.to_radians(), 258f32.to_radians(), 20, 0., 0.), r * 0.022, light, 1.);
}

/// A number from 0 to 1 that always comes out the same for `n`.
pub(crate) fn hash01(n: u32) -> f32 {
    let mut n = n.wrapping_mul(0x9E37_79B1);
    n ^= n >> 15;
    n = n.wrapping_mul(0x85EB_CA77);
    n ^= n >> 13;
    (n & 0xff_ffff) as f32 / 0xff_ffff as f32
}

/// Same as `hash01` (the themes' short name for it).
pub(crate) fn h(n: u32) -> f32 {
    hash01(n)
}

/// Where the i-th of many falling things is at `t`: its own speed and start, round again past the foot.
pub(crate) fn fall(i: u32, t: f32, w: f32, hgt: f32, v: f32, drift: f32, pad: f32) -> P {
    let sp = v * (0.7 + 0.6 * h(i + 11));
    let y = (h(i + 31) * (hgt + 2. * pad) + t * sp).rem_euclid(hgt + 2. * pad) - pad;
    let x = (h(i + 71) * w + t * drift * sp).rem_euclid(w + 2. * pad) - pad;
    (x, y)
}

/// Like `fall`, rising.
pub(crate) fn rise(i: u32, t: f32, w: f32, hgt: f32, v: f32, pad: f32) -> P {
    let (x, y) = fall(i, t, w, hgt, v, 0., pad);
    (x, hgt - y)
}

/// The top of `Pen::hills`' ground at `x`.
pub(crate) fn hill_y(x: f32, w: f32, y: f32, amp: f32, waves: f32, phase: f32) -> f32 {
    let u = x / w.max(1.) * TAU * waves + phase;
    y + u.sin() * amp + (u * 2.3 + phase * 0.7).sin() * amp * 0.35
}
