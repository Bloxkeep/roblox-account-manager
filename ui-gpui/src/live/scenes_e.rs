//! What moves over the redrawn theme pictures, batch E (school, Mid-Autumn, sky lanterns, Halloween, winter,
//! Christmas, New Year): drawn from the time alone, in the picture's 1600 × 1000 space scaled by `k`, over the
//! theme's scene-*.svg. Ported one call for one call from the design script's `<id>_move` functions (scenes_e.py).
use std::f32::consts::{PI, TAU};

use crate::pages::deco::{
    Pen,
    art::{P, ell, fall, h, hill_y, quad, rotp},
};

/// The redrawn pictures of batch E that move.
pub(super) const IDS: [&str; 7] = ["school", "midautumn", "skylanterns", "halloween", "winter", "christmas", "newyear"];

pub(super) fn of(id: &str) -> Option<super::scenes::Move> {
    Some(match id {
        "school" => school,
        "midautumn" => midautumn,
        "skylanterns" => skylanterns,
        "halloween" => halloween,
        "winter" => winter,
        "christmas" => christmas,
        "newyear" => newyear,
        _ => return None,
    })
}

/// A colour mixed toward another, `u` of the way (the design script's `mix`, rounding half to even like Python).
fn mix(a: u32, b: u32, u: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xff) as f32, ((b >> s) & 0xff) as f32);
        ((x + (y - x) * u).round_ties_even() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

/// An `n`-pointed star's outline, turned by `rot`, its inner points at `inner` of the radius.
fn star_pts(cx: f32, cy: f32, r: f32, rot: f32, inner: f32, n: u32) -> Vec<P> {
    let nf = n as f32;
    (0..2 * n)
        .map(|i| {
            let a = rot - PI / 2. + i as f32 * PI / nf;
            let rr = if i % 2 == 0 { r } else { r * inner };
            (cx + a.cos() * rr, cy + a.sin() * rr)
        })
        .collect()
}

// ───────────────────────── Back to school ─────────────────────────

const BALLOONS: [u32; 6] = [0xe0624c, 0xf0b54a, 0x5ea6d6, 0x7dbf76, 0xe58aa8, 0xf08a4a];

fn school(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..3u32 {
        let fi = i as f32;
        let x = (h(i + 5) * w * 1.4 + t * (5. + 3. * fi) * k).rem_euclid(w + 600. * k) - 300. * k;
        super::scenes::cloud_soft(p, x, hgt * (0.12 + 0.09 * fi), (34. + 16. * h(i + 9)) * k, 0xffffff, 0.85 - 0.15 * fi);
    }
    super::scenes::birds(p, t * 0.5, w * 0.62, hgt * 0.22, 4, 8. * k, 0x4f6c78, 0.6, 7);
    // The flag: a school pennant (no country's flag: the app is in 16 languages), tapering.
    let (fx, fy) = (w * 0.5, hgt * 0.52 - 150. * k);
    let pts: Vec<P> = (0..9)
        .map(|i| {
            let u = i as f32 / 8.;
            (fx + u * 70. * k, fy + (t * 2.4 - u * 4.).sin() * 5. * k * u)
        })
        .collect();
    let mut pennant = pts.clone();
    pennant.extend(pts.iter().rev().map(|&(x, y)| (x, y + 44. * k * (1. - (x - fx) / (72. * k)))));
    p.shape(&pennant, 0xf2b33d, 1.);
    // Balloons: let go one by one from behind the school, rising and swaying, fading high up.
    for i in 0..7u32 {
        let fi = i as f32;
        let per = 22.0;
        let u = ((t + h(i + 40) * per) / per + fi / 7.).rem_euclid(1.);
        let x0 = w * (0.33 + 0.34 * h(i + 50));
        let y = hgt * 0.60 - u * hgt * 0.75;
        let sw = (t * 0.9 + fi * 2.0).sin() * 18. * k * (0.3 + u);
        let x = x0 + sw + u * 60. * k * (h(i + 60) - 0.3);
        let a = (u * 12.).min(1.) * ((1. - u) * 4.).min(1.);
        let r = (19. + 6. * h(i + 70)) * k;
        let c = BALLOONS[i as usize % 6];
        let mut tail = vec![(x, y + r * 1.15)];
        tail.extend((1..6).map(|j| {
            let v = j as f32 / 5.;
            (x + (t * 1.6 + fi + v * 3.).sin() * 6. * k * v - sw * 0.3 * v, y + r * 1.15 + v * 80. * k)
        }));
        p.line(&tail, 1.3 * k, 0x7a7a7a, a * 0.8);
        p.shape(&ell(x, y, r, r * 1.18, 20, 0.), c, a);
        p.shape(&ell(x + r * 0.22, y + r * 0.2, r * 0.72, r * 0.9, 16, 0.), mix(c, 0x40302a, 0.18), a * 0.6);
        p.shape(&[(x - r * 0.18, y + r * 1.12), (x + r * 0.18, y + r * 1.12), (x, y + r * 1.0)], c, a);
        p.dot(x - r * 0.38, y - r * 0.42, r * 0.2, 0xffffff, a * 0.6);
    }
}

// ───────────────────────── Mid-Autumn night ─────────────────────────

/// The lantern string: its two ends and the curve's pull, as fractions of the picture.
const STRING: [P; 3] = [(0.27, 0.60), (0.515, 0.70), (0.76, 0.62)];

/// A five-pointed star lantern, lit from inside, two tassels.
fn star_lantern(p: &mut Pen, x: f32, y: f32, s: f32, rot: f32, flick: f32) {
    p.glow(x, y, s * 3.2, 0xf0a048, 0.28 * flick);
    p.shape(&star_pts(x, y, s, rot, 0.46, 5), 0xd2453a, 1.);
    p.shape(&star_pts(x, y, s * 0.62, rot, 0.46, 5), 0xf2b45a, 0.55 + 0.35 * flick);
    for sd in [-1f32, 1.] {
        let (ax, ay) = (x + (rot + PI / 2. + sd * 0.95).cos() * s * 0.7, y + (rot + PI / 2. + sd * 0.95).sin() * s * 0.7);
        p.line(&[(ax, ay), (ax + sd * s * 0.07, ay + s * 0.9)], s * 0.06, 0xe9c35a, 0.9);
    }
}

/// A carp lantern: body, fanned tail that wags, a fin, lit from inside.
fn carp_lantern(p: &mut Pen, x: f32, y: f32, s: f32, heading: f32, wag: f32, flick: f32) {
    let (c, sn) = (heading.cos(), heading.sin());
    let tt = |u: f32, v: f32| -> P { (x + u * s * c - v * s * sn, y + u * s * sn + v * s * c) };
    p.glow(x, y, s * 2.6, 0xf09040, 0.28 * flick);
    let body: Vec<P> = (0..22)
        .map(|i| {
            let a = i as f32 * TAU / 22.;
            tt(a.cos() * 1.0, a.sin() * 0.42 * if a.cos() > 0. { 1. } else { 0.85 })
        })
        .collect();
    let tail = [tt(-0.85, 0.), tt(-1.55, -0.55 + wag), tt(-1.35, 0. + wag * 0.5), tt(-1.55, 0.55 + wag)];
    p.shape(&tail, 0xe8703a, 1.);
    p.shape(&body, 0xe8823e, 1.);
    p.shape(&[tt(0.9, -0.08), tt(-0.6, -0.25), tt(-0.7, 0.1), tt(0.6, 0.3)], 0xf6c060, 0.45 + 0.35 * flick);
    p.shape(&[tt(0.1, -0.38), tt(-0.35, -0.75), tt(-0.45, -0.35)], 0xd85a32, 1.);
    let eye = tt(0.62, -0.1);
    p.dot(eye.0, eye.1, s * 0.08, 0x2a1810, 1.);
}

fn midautumn(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..40u32 {
        let fi = i as f32;
        let (x, y) = (h(i + 7) * w, h(i + 17) * hgt * 0.5);
        if (x - w * 0.66).abs() < 200. * k && (y - hgt * 0.25).abs() < 200. * k {
            continue;
        }
        p.dot(x, y, (0.8 + 1.2 * h(i + 37)) * k, 0xf4eed8, 0.2 + 0.5 * (t * (0.4 + h(i + 27)) + fi).sin().max(0.));
    }
    // Round lanterns on the string sway.
    let [(ax0, ay0), (cxq, cyq), (bx0, by0)] = STRING;
    for j in 1..8u32 {
        let fj = j as f32;
        let u = fj / 8.;
        let ax = (1. - u).powi(2) * ax0 * w + 2. * u * (1. - u) * cxq * w + u * u * bx0 * w;
        let ay = (1. - u).powi(2) * ay0 * hgt + 2. * u * (1. - u) * cyq * hgt + u * u * by0 * hgt;
        let sw = (t * 1.1 + fj * 0.9).sin() * 0.12;
        let (lx, ly) = (ax + sw.sin() * 26. * k, ay + sw.cos() * 26. * k);
        let fl = 0.8 + 0.2 * (t * 3. + fj * 2.3).sin();
        p.line(&[(ax, ay), (lx, ly - 12. * k)], 1.5 * k, 0x0a1228, 1.);
        p.glow(lx, ly, 60. * k, 0xf0a048, 0.22 * fl);
        let c = [0xc8443a, 0xe08a3a, 0xdcae4a][j as usize % 3];
        p.shape(&ell(lx, ly, 15. * k, 13. * k, 16, sw), c, 1.);
        p.shape(&ell(lx - 3. * k, ly - 2. * k, 8. * k, 8. * k, 12, 0.), 0xffd28a, 0.35 * fl);
        p.rect(lx - 6. * k, ly - 15. * k, 12. * k, 4. * k, 0x3a2418, 1.);
        p.line(&[(lx, ly + 13. * k), (lx, ly + 28. * k)], 2. * k, 0xdcae4a, 0.9);
    }
    // The procession: star and carp lanterns on sticks walk slowly along the street.
    for i in 0..5u32 {
        let fi = i as f32;
        let x = (w * fi / 5. + t * 14. * k).rem_euclid(w + 300. * k) - 150. * k;
        let bob = (t * 2.2 + fi * 1.3).sin() * 5. * k;
        let y = hgt * (0.82 + 0.03 * h(i + 90)) + bob;
        let sway = (t * 1.3 + fi).sin() * 0.1;
        let top = (x + sway.sin() * 60. * k, y);
        p.line(&[(x - sway.sin() * 40. * k, hgt * 1.02), top], 3. * k, 0x4a3020, 1.);
        let fl = 0.8 + 0.2 * (t * 4. + fi * 1.7).sin();
        if i % 2 == 0 {
            star_lantern(p, top.0, top.1 - 28. * k, 38. * k, sway + t * 0.25 * if i % 4 != 0 { 1. } else { -1. }, fl);
        } else {
            carp_lantern(p, top.0 + 10. * k, top.1 - 22. * k, 46. * k, sway * 0.5, (t * 2.5 + fi).sin() * 0.15, fl);
        }
    }
}

// ───────────────────────── Sky lanterns over the lake ─────────────────────────

/// A paper sky lantern, lit at its foot, swaying.
fn sky_lantern(p: &mut Pen, x: f32, y: f32, s: f32, a: f32, sway: f32) {
    p.glow(x, y, s * 3.4, 0xf2a050, 0.3 * a);
    let (top, bot) = (s * 0.62, s * 0.42);
    let body = [(x - top, y - s * 0.9), (x + top, y - s * 0.9), (x + bot, y + s * 0.55), (x - bot, y + s * 0.55)];
    p.shape(&rotp(&body, sway, x, y), 0xeea255, a);
    p.shape(
        &rotp(&[(x - bot * 0.9, y + s * 0.1), (x + bot * 0.9, y + s * 0.1), (x + bot, y + s * 0.55), (x - bot, y + s * 0.55)], sway, x, y),
        0xffd48a,
        a * 0.85,
    );
}

fn skylanterns(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let lake = hgt * 0.66;
    for i in 0..30u32 {
        let fi = i as f32;
        let per = 40.0;
        let u = ((t + h(i + 40) * per) / per).rem_euclid(1.);
        let x0 = w * (0.42 + 0.16 * h(i + 50));
        let x = x0 + (h(i + 60) - 0.5) * w * 1.3 * u + t * 3. * k + (t * 0.7 + fi * 2.1).sin() * 10. * k * (0.3 + u);
        let x = (x + w * 0.1).rem_euclid(w * 1.2) - w * 0.1;
        let y = lake - 12. * k - (hgt * 0.7) * (1. - (1. - u).powf(1.6));
        let s = (20. + 8. * h(i + 70)) * k * (1. - 0.78 * u);
        let a = (u * 20.).min(1.) * ((1. - u) * 3.5).min(1.);
        sky_lantern(p, x, y, s, a, (t * 0.9 + fi).sin() * 0.07);
        let ry = lake + (lake - y) * 0.8;
        if ry < hgt * 0.98 && a > 0.05 {
            p.glow(x, ry, s * 2.4, 0xf2a050, 0.18 * a);
            p.pill(x, ry, s * 0.7, s * 1.6, 0xf6c070, 0.35 * a * (0.7 + 0.3 * (t * 2. + fi).sin()));
        }
    }
    for i in 0..24u32 {
        let fi = i as f32;
        let y = lake + 10. * k + (hgt * 0.3) * h(i + 200).powf(1.5);
        let x = w * 0.5 + (h(i + 210) - 0.5) * (120. * k + (y - lake) * 1.4);
        let a = (t * (0.7 + h(i + 220)) + fi * 2.3).sin().max(0.) * 0.45;
        p.pill(x + (t * 0.3 + fi).sin() * 6. * k, y, (10. + 24. * h(i + 230)) * k, 2. * k, 0xf6c88a, a);
    }
}

// ───────────────────────── Halloween hill ─────────────────────────

/// A bat's silhouette, its wings up by `flap` (-1 to 1).
fn bat_shape(p: &mut Pen, x: f32, y: f32, s: f32, flap: f32, col: u32, a: f32) {
    let up = flap * 0.5 * s;
    let pts = [
        (x, y - 0.1 * s),
        (x + 0.35 * s, y - 0.25 * s - up * 0.6),
        (x + 1.0 * s, y - 0.35 * s - up),
        (x + 0.82 * s, y + 0.02 * s - up * 0.4),
        (x + 0.6 * s, y - 0.02 * s - up * 0.2),
        (x + 0.4 * s, y + 0.12 * s),
        (x, y + 0.22 * s),
        (x - 0.4 * s, y + 0.12 * s),
        (x - 0.6 * s, y - 0.02 * s - up * 0.2),
        (x - 0.82 * s, y + 0.02 * s - up * 0.4),
        (x - 1.0 * s, y - 0.35 * s - up),
        (x - 0.35 * s, y - 0.25 * s - up * 0.6),
    ];
    p.shape(&pts, col, a);
    p.shape(
        &[
            (x - 0.13 * s, y - 0.15 * s),
            (x - 0.1 * s, y - 0.32 * s),
            (x - 0.02 * s, y - 0.18 * s),
            (x + 0.02 * s, y - 0.18 * s),
            (x + 0.1 * s, y - 0.32 * s),
            (x + 0.13 * s, y - 0.15 * s),
            (x, y + 0.05 * s),
        ],
        col,
        a,
    );
}

fn halloween(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    // Low mist drifting past the hills.
    for i in 0..4u32 {
        let fi = i as f32;
        let x = (h(i + 3) * w + t * (7. + 3. * fi) * k).rem_euclid(w + 800. * k) - 400. * k;
        p.glow(x, hgt * (0.8 + 0.04 * fi), 300. * k, 0x8a6a86, 0.16);
    }
    // Bats crossing the moon.
    for i in 0..5u32 {
        let fi = i as f32;
        let per = 26.0;
        let u = ((t + h(i + 80) * per) / per).rem_euclid(1.);
        let x = -80. * k + u * (w + 160. * k);
        let y = hgt * (0.2 + 0.18 * h(i + 90)) + (u * TAU * 2. + fi).sin() * 30. * k;
        let s = (22. + 12. * h(i + 95)) * k;
        bat_shape(p, x, y, s, (t * 9. + fi * 1.7).sin(), 0x150a1c, 1.);
    }
    // A small ghost by the house, bobbing, now and then fading.
    let (gx, gy) = (w * 0.07 + (t * 0.35).sin() * 24. * k, hgt * 0.50 + (t * 1.2).sin() * 8. * k);
    let ga = 0.55 + 0.3 * (t * 0.5).sin();
    let gs = 34. * k;
    let mut pts = vec![(gx - 0.5 * gs, gy)];
    pts.extend(quad((gx - 0.5 * gs, gy), (gx - 0.5 * gs, gy - gs), (gx, gy - gs), 8));
    pts.extend(quad((gx, gy - gs), (gx + 0.5 * gs, gy - gs), (gx + 0.5 * gs, gy), 8));
    for j in 0..9 {
        let u = j as f32 / 8.;
        pts.push((gx + 0.5 * gs - u * gs, gy + 0.35 * gs + 0.08 * gs * (u * TAU * 2. + t * 4.).sin()));
    }
    p.glow(gx, gy - 0.3 * gs, 90. * k, 0xd8d0e8, 0.12 * ga);
    p.shape(&pts, 0xe8e2f0, ga);
    p.pill(gx - 0.15 * gs, gy - 0.45 * gs, 0.1 * gs, 0.16 * gs, 0x2a1630, ga);
    p.pill(gx + 0.15 * gs, gy - 0.45 * gs, 0.1 * gs, 0.16 * gs, 0x2a1630, ga);
    // Jack-o'-lantern faces flicker.
    for (j, (x, s)) in [(w * 0.47, 60f32), (w * 0.54, 44.), (w * 0.78, 52.)].into_iter().enumerate() {
        let fj = j as f32;
        let y = hill_y(x, w, hgt * 0.9, 10. * k, 1.2, 4.0) + 8. * k;
        let s = s * k;
        let fl = 0.75 + 0.25 * (t * 7. + fj * 2.).sin() * (t * 3.1 + fj).sin();
        p.glow(x, y, s * 2.2, 0xf0902a, 0.25 * fl);
        let face = mix(0xf6c050, 0xffe08a, fl - 0.5);
        p.shape(&[(x - 0.3 * s, y - 0.12 * s), (x - 0.12 * s, y - 0.12 * s), (x - 0.21 * s, y - 0.3 * s)], face, fl);
        p.shape(&[(x + 0.3 * s, y - 0.12 * s), (x + 0.12 * s, y - 0.12 * s), (x + 0.21 * s, y - 0.3 * s)], face, fl);
        p.shape(
            &[
                (x - 0.32 * s, y + 0.06 * s),
                (x - 0.16 * s, y + 0.12 * s),
                (x - 0.08 * s, y + 0.06 * s),
                (x, y + 0.14 * s),
                (x + 0.08 * s, y + 0.06 * s),
                (x + 0.16 * s, y + 0.12 * s),
                (x + 0.32 * s, y + 0.06 * s),
                (x + 0.16 * s, y + 0.26 * s),
                (x - 0.16 * s, y + 0.26 * s),
            ],
            face,
            fl,
        );
    }
}

// ───────────────────────── Winter lake ─────────────────────────

fn winter(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..2u32 {
        let fi = i as f32;
        let x = (h(i + 5) * w + t * (6. + 3. * fi) * k).rem_euclid(w + 700. * k) - 350. * k;
        super::scenes::cloud_soft(p, x, hgt * (0.14 + 0.1 * fi), (40. + 14. * fi) * k, 0xffffff, 0.6);
    }
    let lake = hgt * 0.68;
    for i in 0..28u32 {
        let fi = i as f32;
        let y = lake + 8. * k + (hgt * 0.2) * h(i + 200).powf(1.4);
        let x = w * 0.62 + (h(i + 210) - 0.5) * (160. * k + (y - lake) * 1.6);
        let a = (t * (0.7 + h(i + 220)) + fi * 2.3).sin().max(0.) * 0.7;
        p.pill(x, y, (8. + 18. * h(i + 230)) * k, 2. * k, 0xffffff, a);
    }
    for i in 0..70u32 {
        let fi = i as f32;
        let (mut x, y) = fall(i, t, w, hgt, (26. + 20. * h(i + 3)) * k, 0.25, 20. * k);
        x += (t * 0.8 + fi * 1.3).sin() * 14. * k;
        let near = h(i + 7);
        p.dot(x, y, (1.4 + 2.4 * near) * k, 0xffffff, 0.55 + 0.4 * near);
    }
}

// ───────────────────────── Christmas night village ─────────────────────────

/// Where the big tree's lights hang: along each tier's foot, a little up in the middle.
fn tree_lights(w: f32, hgt: f32, k: f32) -> Vec<P> {
    let (tx, tb) = (w * 0.70, hgt * 0.93);
    let mut out = Vec::new();
    for i in 0..5u32 {
        let fi = i as f32;
        let top = tb - 360. * k + fi * 62. * k;
        let bot = top + 110. * k;
        let hw = (50. + 34. * fi) * k;
        let n = 3 + i;
        for j in 0..n {
            let u = (j as f32 + 0.5) / n as f32;
            out.push((tx - hw * 0.85 + u * hw * 1.7, bot - 18. * k - (1. - (u - 0.5).abs() * 2.) * 14. * k));
        }
    }
    out
}

fn christmas(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    for i in 0..36u32 {
        let fi = i as f32;
        let (x, y) = (h(i + 7) * w, h(i + 17) * hgt * 0.45);
        p.dot(x, y, (0.8 + 1.2 * h(i + 37)) * k, 0xf4f1e6, 0.2 + 0.5 * (t * (0.5 + h(i + 27)) + fi).sin().max(0.));
    }
    // Chimney smoke: puffs rising, widening, fading.
    let cbx = w * 0.24;
    let cbb = hill_y(cbx, w, hgt * 0.80, 16. * k, 0.9, 3.2) + 40. * k;
    for i in 0..7u32 {
        let u = (t * 0.1 + i as f32 / 7.).rem_euclid(1.);
        let x = cbx + 75. * k + u * 120. * k + (t * 0.6 + u * 5.).sin() * 14. * k;
        let y = cbb - 215. * k - u * 240. * k;
        p.glow(x, y, (22. + 50. * u) * k, 0xc2cee0, 0.3 * (1. - u) * (u * 6.).min(1.));
    }
    // The tree's lights blink, its star glows.
    const COLS: [u32; 5] = [0xf6d27a, 0xe8604c, 0xfff0d0, 0x8cc47a, 0x9cc0e6];
    for (j, (x, y)) in tree_lights(w, hgt, k).into_iter().enumerate() {
        let b = 0.35 + 0.65 * (t * 1.6 + j as f32 * 2.4).sin().max(0.);
        let c = COLS[j % 5];
        p.glow(x, y, 20. * k, c, 0.35 * b);
        p.dot(x, y, 4.5 * k, c, 0.5 + 0.5 * b);
    }
    let (tx, ty) = (w * 0.70, hgt * 0.93 - 372. * k);
    p.glow(tx, ty, 110. * k, 0xf6d27a, 0.3 + 0.08 * (t * 1.5).sin());
    p.shape(&star_pts(tx, ty, 26. * k, 0., 0.45, 5), 0xf6d27a, 1.);
    p.shape(&star_pts(tx - 2. * k, ty - 2. * k, 13. * k, 0., 0.45, 5), 0xfff2c8, 0.8);
    for i in 0..70u32 {
        let fi = i as f32;
        let (mut x, y) = fall(i, t, w, hgt, (24. + 18. * h(i + 3)) * k, 0.2, 20. * k);
        x += (t * 0.8 + fi * 1.3).sin() * 12. * k;
        let near = h(i + 7);
        p.dot(x, y, (1.3 + 2.3 * near) * k, 0xf2f5fa, 0.5 + 0.45 * near);
    }
}

// ───────────────────────── New Year over the river ─────────────────────────

const FW: [u32; 6] = [0xf6d38a, 0xfff1d6, 0xe8735a, 0xa8d49a, 0xa8c8ec, 0xeea0b0];

fn newyear(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let river = hgt * 0.70;
    for i in 0..30u32 {
        let fi = i as f32;
        let (x, y) = (h(i + 7) * w, h(i + 17) * hgt * 0.4);
        p.dot(x, y, (0.8 + 1.0 * h(i + 37)) * k, 0xf4f1e6, 0.15 + 0.35 * (t * (0.4 + h(i + 27)) + fi).sin().max(0.));
    }
    for f in 0..3u32 {
        let ff = f as f32;
        let per = 5.5 + 1.3 * ff;
        let tt = t + ff * 2.1;
        let cyc = (tt / per).floor() as u32;
        let u = tt.rem_euclid(per) / per;
        if u > 0.62 {
            continue;
        }
        let seed = f * 1000 + cyc;
        let (cx, cy) = (w * (0.15 + 0.7 * h(seed)), hgt * (0.16 + 0.2 * h(seed + 1)));
        let c = FW[(h(seed + 2) * 6.) as usize % 6];
        let r = (110. + 80. * h(seed + 3)) * k;
        if u < 0.16 {
            // The rocket going up.
            let v = u / 0.16;
            let y = river - (river - cy) * (1. - (1. - v).powi(2));
            p.line(&[(cx, y), (cx, y + 40. * k)], 2.4 * k, c, 0.6);
            p.dot(cx, y, 3. * k, 0xfff1d6, 0.9);
            p.dot(cx, river + (river - y) * 0.5, 3. * k, c, 0.3);
            continue;
        }
        let v = (u - 0.16) / 0.46;
        let e = 1. - (1. - v).powi(3);
        let a = (1. - v).powf(1.3);
        p.glow(cx, cy, r * 2.2, c, 0.18 * a);
        let n = 22u32;
        for j in 0..n {
            let ang = j as f32 * TAU / n as f32 + h(seed + 5);
            let rr = r * (0.85 + 0.15 * h(seed * 7 + j));
            let px = cx + ang.cos() * rr * e;
            let py = cy + ang.sin() * rr * e + v * v * 40. * k;
            let qx = cx + ang.cos() * rr * (e - 0.18).max(0.);
            let qy = cy + ang.sin() * rr * (e - 0.18).max(0.) + v * v * 34. * k;
            p.line(&[(qx, qy), (px, py)], 2.2 * k, c, a * 0.85);
            p.dot(px, py, 2.6 * k, 0xfff6e0, a);
        }
        // Its reflection: a soft patch and a few streaks on the water.
        let ry = river + (river - cy) * 0.35;
        p.glow(cx, ry, r * 1.4, c, 0.12 * a);
        for j in 0..5u32 {
            p.pill(cx + (h(seed + j * 3) - 0.5) * r * 1.4, ry + (j as f32 - 2.) * 14. * k, (30. + 50. * h(seed + j * 3 + 1)) * k, 3. * k, c, 0.4 * a);
        }
    }
    for i in 0..20u32 {
        let fi = i as f32;
        let y = river + 12. * k + (hgt * 0.2) * h(i + 200);
        let x = w * h(i + 210);
        let a = (t * (0.7 + h(i + 220)) + fi * 2.3).sin().max(0.) * 0.35;
        p.pill(x + (t * 0.3 + fi).sin() * 6. * k, y, (10. + 20. * h(i + 230)) * k, 2. * k, 0xf2c46a, a);
    }
}
