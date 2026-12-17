//! Banner themes, batch 3: Music, Garden, Sky, Candy.
use super::rings_c::{bee, cloud, daisy, note, NOTE, RAIN, SPRK};
use super::themes_a::{branch, butterfly};
use super::themes_b::gull;
use super::{art::*, Pen};

// ======================= Music =======================
pub(crate) fn record(p: &mut Pen, x: f32, y: f32, s: f32, t: f32, ow: f32) {
    ring_dot(p, x, y, s, 0x1d1a24, ow, 1.);
    for k in [0.9f32, 0.78, 0.66, 0.54] {
        p.circle(x, y, s * k, (s * 0.012).max(1.0), 0x3a3447, 1.);
    }
    let a0 = t * 2.2;
    p.line(&arc(s * 0.82, a0, a0 + 0.7, 10, x, y), s * 0.05, 0xffffff, 0.18);
    p.line(&arc(s * 0.82, a0 + PI, a0 + PI + 0.7, 10, x, y), s * 0.05, 0xffffff, 0.18);
    ring_dot(p, x, y, s * 0.34, 0xff5a8a, ow * 0.8, 1.);
    p.dot(x + a0.cos() * s * 0.18, y + a0.sin() * s * 0.18, s * 0.06, 0xffd166, 1.);
    p.dot(x, y, s * 0.05, RIM, 1.);
}

pub(crate) fn th_music(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    if p.scene {
        p.grad(0., 0., w, hgt, 180., (0x1a1040, 0.8), (0x3a1660, 0.6));
        for (i, &c) in [0xff5a8au32, 0x4fc3f7, 0xb57bff].iter().enumerate() {
            let fi = i as f32;
            let a = -PI / 2. + (t * 0.6 + fi * 2.1).sin() * 0.5;
            p.ray(w * (0.35 + 0.25 * fi), hgt + 10. * k, a, hgt * 1.4, 0.18, c, 0.1);
        }
    }
    // a staff of five lines waving across, notes riding it to the left
    let base = hgt * 0.36;
    let wave = |x: f32| base + (x / w * TAU * 1.2 + t * 0.8).sin() * 14. * k;
    for j in 0..5 {
        let off = (j as f32 - 2.) * 9. * k;
        let pts: Vec<P> = (0..41).map(|i| {
            let x = w * i as f32 / 40.;
            (x, wave(x) + off)
        }).collect();
        p.line(&pts, 1.4 * k, 0xd9c9ff, 0.35);
    }
    for i in 0..9u32 {
        let x = (h(i + 3) * w - t * 60. * k).rem_euclid(w + 80. * k) - 40. * k;
        let y = wave(x) + (h(i + 9) * 4. - 2.) * 9. * k + 10. * k;
        note(p, x, y, (32. + 6. * (i % 2) as f32) * k, i % 2, NOTE[i as usize % 5], ow, 0.95);
    }
    if p.scene {
        // the equaliser along the foot
        let n = (w / (14. * k)) as u32;
        for i in 0..n {
            let fi = i as f32;
            let x = fi * 14. * k + 7. * k;
            let hh = (10. + 60. * (t * (2.2 + h(i) * 2.5) + fi * 0.7).sin().abs() * (0.5 + 0.5 * (fi * 0.21 + t * 0.5).sin())) * k;
            let c = NOTE[(i / 6) as usize % 5];
            p.rect(x - 5. * k, hgt - hh, 10. * k, hh, c, 0.85);
            p.rect(x - 5. * k, hgt - hh, 10. * k, 3. * k, 0xffffff, 0.5);
        }
        record(p, w - 300. * k, 140. * k, 90. * k, t, ow);
        // the tone arm resting on it
        let arm = [(w - 190. * k, 60. * k), (w - 200. * k, 170. * k), (w - 255. * k, 190. * k)];
        p.line(&arm, 9. * k, RIM, 1.);
        p.line(&arm, 5. * k, 0xc9ced8, 1.);
        ring_dot(p, w - 190. * k, 60. * k, 12. * k, 0x8a93a4, ow, 1.);
    }
    for i in 0..14u32 {
        let a = (t * 2.2 + i as f32 * 1.9).sin().max(0.);
        p.twinkle(h(i + 300) * w, h(i + 400) * hgt * 0.6, (3. + 5. * a) * k, 0xfff4c8, a);
    }
}

// ======================= Garden =======================
pub(crate) fn tulip(p: &mut Pen, x: f32, base: f32, s: f32, t: f32, ow: f32, col: u32) {
    let sw = (t * 1.4 + x * 0.01).sin() * 0.08;
    let top = (x + sw.sin() * s, base - s);
    p.line(&[(x, base), top], ow * 2.2, RIM, 1.);
    p.line(&[(x, base), top], ow * 1.1, 0x3fae6a, 1.);
    let (l0, l1) = ((x, base - 0.1 * s), (x + 0.2 * s, base - 0.6 * s));
    let mut lf = vec![l0];
    lf.extend(quad(l0, (x + 0.35 * s, base - 0.4 * s), l1, 5));
    let back = quad(l1, (x + 0.05 * s, base - 0.35 * s), l0, 5);
    lf.extend_from_slice(&back[..back.len() - 1]);
    blob(p, &lf, 0x4fbf7a, ow * 0.8, 1.);
    let (tx, ty) = top;
    let (c0, c1, c2) = ((tx - 0.2 * s, ty - 0.28 * s), (tx + 0.2 * s, ty - 0.28 * s), (tx, ty + 0.04 * s));
    let mut cup = vec![c0, (tx - 0.1 * s, ty - 0.16 * s), (tx, ty - 0.3 * s), (tx + 0.1 * s, ty - 0.16 * s), c1];
    cup.extend(quad(c1, (tx + 0.22 * s, ty + 0.05 * s), c2, 5));
    let back = quad(c2, (tx - 0.22 * s, ty + 0.05 * s), c0, 5);
    cup.extend_from_slice(&back[..back.len() - 1]);
    blob(p, &cup, col, ow, 1.);
}

pub(crate) fn hive(p: &mut Pen, x: f32, y: f32, s: f32, ow: f32) {
    p.line(&[(x, y - 1.1 * s), (x, y - 0.75 * s)], ow * 1.2, RIM, 1.);
    for (j, &(dy, rw)) in [(-0.55f32, 0.45f32), (-0.2, 0.68), (0.15, 0.72), (0.48, 0.55), (0.74, 0.3)].iter().enumerate() {
        blob(p, &ell(x, y + dy * s, rw * s, 0.22 * s, 22, 0.), if j % 2 == 1 { 0xf5b02e } else { 0xf9c74f }, ow, 1.);
    }
    ring_dot(p, x, y + 0.25 * s, 0.13 * s, 0x3a2a14, ow * 0.6, 1.);
}

pub(crate) fn th_garden(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    if p.scene {
        p.grad(0., 0., w, hgt, 180., (0x7fd0ff, 0.75), (0xd8f5c8, 0.7));
        p.glow(w * 0.5, -20. * k, w * 0.3, 0xfff3b0, 0.4);
        p.hills(w, hgt - 70. * k, 14. * k, 1.3, 0.5, hgt, 0x8fd16a, 0.9);
        p.hills(w, hgt - 38. * k, 9. * k, 2.1, 2.2, hgt, 0x5fb84f, 1.);
        let cols = [0xff5a8a, 0xf5c933, 0xb57bff, 0xff7a3d, 0xffffff];
        for i in 0..16u32 {
            let fi = i as f32;
            let x = w * (0.2 + 0.8 * fi / 15.) + h(i) * 20. * k;
            let base = hill_y(x, w, hgt - 38. * k, 9. * k, 2.1, 2.2) + 8. * k;
            if i % 3 == 0 {
                daisy(p, x, base - 34. * k, 20. * k, t * 0.2 + fi, ow, [0xffffff, 0xffb3cf][i as usize % 2], 0xf5b02e);
            } else {
                tulip(p, x, base, (60. + 22. * h(i + 5)) * k, t, ow, cols[i as usize % 5]);
            }
        }
    }
    let main = [(w + 10. * k, 10. * k), (w - 150. * k, 34. * k), (w - 360. * k, 30. * k)];
    branch(p, &main, t, k, 7.);
    let (hx, hy) = (w - 290. * k, 96. * k + (t * 0.8).sin() * 2. * k);
    hive(p, hx, hy, 44. * k, ow);
    for i in 0..5 {
        let fi = i as f32;
        let u = t * (0.5 + 0.12 * fi) + fi * 1.3;
        let (rx, ry) = ((90. + 40. * fi) * k, (40. + 12. * fi) * k);
        let x = hx - rx * 0.6 + u.cos() * rx;
        let y = hy + 20. * k + (u * 1.7).sin() * ry;
        let dx = -u.sin() * rx;
        bee(p, x, y, 26. * k, t + fi, 0.15 * (u * 1.7).cos(), dx < 0., ow * 0.8);
    }
    for (i, &cc) in [(0xff9f43u32, 0xff5a5fu32), (0xb57bff, 0x7c5ce0)].iter().enumerate() {
        let fi = i as f32;
        let x = w * (0.4 + 0.25 * (t * 0.21 + fi * 3.).sin());
        let y = hgt * (0.35 + 0.15 * (t * 0.47 + fi * 5.).sin());
        butterfly(p, x, y, 34. * k, t + fi * 0.3, ow * 0.8, cc);
    }
}

// ======================= Sky =======================
pub(crate) fn kite(p: &mut Pen, x: f32, y: f32, s: f32, t: f32, ow: f32, ax: f32, ay: f32) {
    let sw = (t * 1.3).sin() * 0.15;
    let pk = |pts: &[P]| rotp(&pts.iter().map(|&(a, b)| (x + a * s, y + b * s)).collect::<Vec<P>>(), sw, x, y);
    let knot = pk(&[(0., 0.9)])[0];
    let mut string = vec![knot];
    string.extend(quad(knot, (x - s * 1.5, y + s * 3.), (ax, ay), 10));
    p.line(&string, 1.2, RIM, 0.8);
    let t0 = pk(&[(0., 1.0)])[0];
    let mut tail = vec![t0];
    for j in 1..9 {
        let fj = j as f32;
        tail.push((t0.0 - fj * 6. * s / 30. + (t * 4. + fj).sin() * 4. * s / 30., t0.1 + fj * 7. * s / 30.));
    }
    p.line(&tail, 1.6, RIM, 1.);
    for j in [2usize, 4, 6, 8] {
        let q = tail[j];
        p.shape(&[(q.0 - 4., q.1 - 3.), (q.0 + 4., q.1 + 3.), (q.0 + 4., q.1 - 3.), (q.0 - 4., q.1 + 3.)], [0xff5a5f, 0xf5c933, 0x4fc3f7, 0x7ad35b][j / 2 - 1], 1.);
    }
    let kp = pk(&[(0., -1.0), (0.65, 0.), (0., 1.0), (-0.65, 0.)]);
    blob(p, &kp, 0xff5a5f, ow, 1.);
    let mid = pk(&[(0., 0.)])[0];
    p.shape(&[kp[0], kp[1], mid], 0xf5c933, 1.);
    p.shape(&[kp[2], kp[3], mid], 0xf5c933, 1.);
    p.line(&[kp[0], kp[2]], ow * 0.6, RIM, 1.);
    p.line(&[kp[1], kp[3]], ow * 0.6, RIM, 1.);
}

pub(crate) fn balloon(p: &mut Pen, x: f32, y: f32, s: f32, ow: f32) {
    let (e0, e1, e2) = ((x, y + 0.95 * s), (x - 0.7 * s, y - 0.5 * s), (x + 0.7 * s, y - 0.5 * s));
    let mut env = vec![e0];
    env.extend(quad(e0, (x - 1.05 * s, y + 0.2 * s), e1, 6));
    env.extend(quad(e1, (x, y - 1.25 * s), e2, 8));
    let back = quad(e2, (x + 1.05 * s, y + 0.2 * s), e0, 6);
    env.extend_from_slice(&back[..back.len() - 1]);
    blob(p, &env, 0xff7a3d, ow, 1.);
    for dx in [-0.4f32, 0.4] {
        let st0 = (x + dx * 0.35 * s, y + 0.9 * s);
        let mut st = vec![st0];
        st.extend(quad(st0, (x + dx * 1.5 * s, y - 0.1 * s), (x + dx * 0.4 * s, y - 1.1 * s), 8));
        p.line(&st, s * 0.22, 0xf5c933, 1.);
    }
    let mut rim = env.clone();
    rim.extend([env[0], env[1]]);
    p.line(&rim, ow, RIM, 1.);
    for dx in [-0.22f32, 0.22] {
        p.line(&[(x + dx * s, y + 0.95 * s), (x + dx * s * 0.8, y + 1.3 * s)], ow * 0.6, RIM, 1.);
    }
    blob(p, &[(x - 0.24 * s, y + 1.3 * s), (x + 0.24 * s, y + 1.3 * s), (x + 0.2 * s, y + 1.6 * s), (x - 0.2 * s, y + 1.6 * s)], 0xa0703c, ow, 1.);
    p.pill(x - 0.4 * s, y - 0.5 * s, 0.18 * s, 0.5 * s, 0xffffff, 0.45);
}

pub(crate) fn th_sky(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    p.grad(0., 0., w, hgt, 180., (0x3fa4f0, 0.9), (0xbfe6ff, 0.85));
    // a rainbow arching up from behind the hills on the right
    let (cx, cy) = (w * 0.78, hgt + 40. * k);
    for (j, &c) in RAIN.iter().enumerate() {
        p.line(&arc(300. * k - j as f32 * 18. * k, PI, TAU, 48, cx, cy), 19. * k, c, 0.75);
    }
    p.hills(w, hgt - 40. * k, 12. * k, 1.5, 0.4, hgt, 0x9be07a, 1.);
    p.hills(w, hgt - 20. * k, 7. * k, 2.4, 1.8, hgt, 0x6cc75a, 1.);
    for i in 0..5u32 {
        let fi = i as f32;
        let x = (h(i + 20) * w + t * (10. + 5. * fi) * k).rem_euclid(w + 300. * k) - 150. * k;
        let y = ((40. + 40. * fi) * k).rem_euclid(hgt * 0.7);
        cloud(p, x, y, (40. + 14. * h(i + 3)) * k, ow, 0xffffff);
    }
    let (ax, ay) = (w * 0.47, hgt - 30. * k);
    kite(p, w * 0.36 + (t * 0.7).sin() * 20. * k, 80. * k + (t * 1.1).sin() * 10. * k, 28. * k, t, ow, ax, ay);
    let u = (t * 0.03).rem_euclid(1.);
    balloon(p, w * 0.6 + (t * 0.4).sin() * 30. * k, hgt + 60. * k - u * (hgt + 160. * k), 40. * k, ow);
    for i in 0..3 {
        let fi = i as f32;
        let v = (t * 0.09 + fi * 0.33).rem_euclid(1.);
        let gx = w * (1.1 - v * 1.3);
        let gy = hgt * (0.18 + 0.08 * fi) + (t + fi).sin() * 8. * k;
        gull(p, gx, gy, (10. + 3. * fi) * k, t + fi * 0.7, ow);
    }
}

// ======================= Candy =======================
pub(crate) fn lolly(p: &mut Pen, x: f32, base: f32, s: f32, t: f32, ow: f32, cols: (u32, u32)) {
    p.line(&[(x, base), (x, base - 1.3 * s)], s * 0.14 + ow * 2., RIM, 1.);
    p.line(&[(x, base), (x, base - 1.3 * s)], s * 0.14, 0xffffff, 1.);
    let cy = base - 1.3 * s - 0.55 * s;
    ring_dot(p, x, cy, 0.55 * s, cols.0, ow, 1.);
    let sp: Vec<P> = (0..41).map(|i| {
        let a = i as f32 / 40. * 4.5 * PI + t * 0.6;
        (x + a.cos() * s * 0.5 * a / (4.5 * PI), cy + a.sin() * s * 0.5 * a / (4.5 * PI))
    }).collect();
    p.line(&sp, s * 0.12, cols.1, 1.);
    p.pill(x - 0.22 * s, cy - 0.25 * s, 0.14 * s, 0.24 * s, 0xffffff, 0.6);
}

pub(crate) fn wrapped(p: &mut Pen, x: f32, y: f32, s: f32, rot: f32, ow: f32, col: u32) {
    let r_ = |pts: &[P]| rotp(&pts.iter().map(|&(a, b)| (x + a * s, y + b * s)).collect::<Vec<P>>(), rot, x, y);
    for sx in [-1f32, 1.] {
        blob(p, &r_(&[(sx * 0.45, 0.), (sx * 0.95, -0.38), (sx * 0.85, 0.), (sx * 0.95, 0.38)]), col, ow * 0.8, 1.);
    }
    blob(p, &r_(&ell(0., 0., 0.55, 0.38, 20, 0.)), col, ow, 1.);
    for dx in [-0.2f32, 0.15] {
        p.line(&r_(&[(dx, -0.36), (dx + 0.12, 0.36)]), ow * 1.4, 0xffffff, 0.7);
    }
}

pub(crate) fn cupcake(p: &mut Pen, x: f32, base: f32, s: f32, t: f32, ow: f32) {
    let cup = [(x - 0.6 * s, base - 0.7 * s), (x + 0.6 * s, base - 0.7 * s), (x + 0.45 * s, base), (x - 0.45 * s, base)];
    blob(p, &cup, 0x4fc3f7, ow, 1.);
    for dx in [-0.3f32, 0., 0.3] {
        p.line(&[(x + dx * s, base - 0.68 * s), (x + dx * 0.8 * s, base - 0.02 * s)], ow * 0.8, 0x2f8fd8, 1.);
    }
    for (j, &(dy, rw)) in [(-0.85f32, 0.72f32), (-1.15, 0.55), (-1.42, 0.36)].iter().enumerate() {
        blob(p, &ell(x, base + dy * s, rw * s, 0.22 * s, 22, 0.), if j % 2 == 0 { 0xffb3cf } else { 0xff8fb8 }, ow, 1.);
    }
    for i in 0..10u32 {
        let a = h(i + 50) * PI;
        let rr = 0.3 + 0.35 * h(i + 60);
        let (sx, sy) = (x + a.cos() * s * rr * 1.4, base - 0.95 * s - a.sin() * s * rr * 0.6);
        p.line(&[(sx - 0.05 * s, sy), (sx + 0.05 * s, sy + 0.03 * s)], s * 0.05, SPRK[i as usize % 4], 1.);
    }
    let bob = (t * 2.).sin() * 0.03 * s;
    ring_dot(p, x, base - 1.72 * s + bob, 0.17 * s, 0xe0393e, ow, 1.);
    p.line(&[(x, base - 1.88 * s + bob), (x + 0.12 * s, base - 2.08 * s + bob)], ow * 1.2, 0x3fae6a, 1.);
}

pub(crate) fn th_candy(p: &mut Pen, t: f32, w: f32, hgt: f32, k: f32) {
    let ow = 2.2 * k;
    if p.scene {
        p.grad(0., 0., w, hgt, 180., (0xffc8e4, 0.8), (0xd6c4ff, 0.7));
        for i in 0..10u32 {
            p.glow(h(i + 5) * w, h(i + 15) * hgt * 0.7, (30. + 20. * h(i)) * k, 0xffffff, 0.25);
        }
        // each ground with a white line of icing along its top
        let crest = |y: f32, amp: f32, waves: f32, phase: f32| -> Vec<P> {
            (0..49).map(|i| {
                let x = w * i as f32 / 48.;
                (x, hill_y(x, w, y, amp, waves, phase))
            }).collect()
        };
        p.hills(w, hgt - 56. * k, 12. * k, 1.4, 0.8, hgt, 0xa8f0d8, 1.);
        p.line(&crest(hgt - 56. * k, 12. * k, 1.4, 0.8), 6. * k, 0xffffff, 0.9);
        p.hills(w, hgt - 28. * k, 8. * k, 2.3, 2.1, hgt, 0xff9ec8, 1.);
        p.line(&crest(hgt - 28. * k, 8. * k, 2.3, 2.1), 6. * k, 0xffffff, 0.9);
        let lollies = [(0.3f32, 44f32, (0xff5a8au32, 0xffffffu32)), (0.52, 56., (0x4fc3f7, 0xffffff)), (0.68, 38., (0xb57bff, 0xffd166))];
        for (i, &(u, s, cc)) in lollies.iter().enumerate() {
            let x = u * w;
            lolly(p, x, hill_y(x, w, hgt - 28. * k, 8. * k, 2.3, 2.1) + 6. * k, s * k, t + i as f32, ow, cc);
        }
        let x = w * 0.86;
        cupcake(p, x, hill_y(x, w, hgt - 28. * k, 8. * k, 2.3, 2.1) + 10. * k, 64. * k, t, ow);
    }
    for i in 0..(12. * w / 1220.) as u32 {
        let fi = i as f32;
        let (mut x, y) = fall(i, t, w, hgt, 30. * k, 0.2, 30.);
        x += (t + fi).sin() * 14. * k;
        let c = [0xff5a8a, 0x4fc3f7, 0xf5c933, 0x7ad35b, 0xb57bff][i as usize % 5];
        wrapped(p, x, y, (24. + 8. * h(i + 7)) * k, t * (h(i + 3) - 0.5) * 3. + fi, ow * 0.8, c);
    }
    for i in 0..(50. * w / 1220.) as u32 {
        let (x, y) = fall(i + 200, t, w, hgt, 40. * k, 0.1, 30.);
        let rot = t * 3. + i as f32;
        let (dx, dy) = (rot.cos() * 4. * k, rot.sin() * 4. * k);
        let c = if i % 5 != 4 { SPRK[i as usize % 5] } else { 0xb57bff };
        p.line(&[(x - dx, y - dy), (x + dx, y + dy)], 3. * k, c, 0.95);
    }
}

/// Draws the banner theme `id`; false when there is none by that name.
pub(crate) fn theme(id: &str, p: &mut Pen, t: f32, w: f32, h: f32, k: f32) -> bool {
    match id {
        "music" => th_music(p, t, w, h, k),
        "garden" => th_garden(p, t, w, h, k),
        "sky" => th_sky(p, t, w, h, k),
        "candy" => th_candy(p, t, w, h, k),
        _ => return false,
    }
    true
}
