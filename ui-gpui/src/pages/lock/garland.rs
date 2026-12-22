//! Paint only in the card's padding. No hitbox, timer per bulb or decoded frames.
use crate::pages::deco::{Pen, rings_a, rings_b, season};
use gpui_kit::{prelude::*, *};
use std::{
    f32::consts::{FRAC_PI_2, TAU},
    rc::Rc,
    time::Duration,
};

pub(super) fn layer(progress: f32) -> impl IntoElement {
    let event = season::today().lock;
    let light = crate::theme::light();
    canvas(
        |_, _, _| (),
        move |b, _, window, cx| {
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            if progress <= 0. || w < 90. || h < 90. {
                return;
            }
            // The card owns this geometry. GPUI replays its two strokes with the
            // static paint, without rebuilding or binning the cable on each tick.
            let wire = cable(
                &mut Pen {
                    w: window,
                    o: b.origin,
                    scene: false,
                },
                w,
                h,
                event,
                progress,
                light,
            );
            window.paint_live(
                Rc::new(move |window, cx| {
                    let t = crate::motion::clock(cx);
                    let mut p = Pen {
                        w: window,
                        o: b.origin,
                        scene: false,
                    };
                    paint(
                        &mut p,
                        w,
                        h,
                        &wire,
                        event,
                        progress,
                        t.unwrap_or_default(),
                        light,
                    );
                    if t.is_some()
                        && progress >= 1.
                        && (window.is_visible() || cfg!(feature = "shot"))
                    {
                        crate::motion::ask_after(window, Duration::from_millis(33), cx);
                    }
                }),
                cx,
            );
        },
    )
    .absolute()
    .inset_0()
}

fn edge(w: f32, h: f32, side: usize, u: f32) -> (f32, f32) {
    let f = (u * 3.).fract();
    let sag = 4. * f * (1. - f);
    let x = 24. + u * (w - 48.);
    let y = 24. + u * (h - 48.);
    match side {
        0 => (x, 2. + sag * 8.),
        1 => (w - 2. - sag * 3., y),
        2 => (w - x, h - 2. - sag * 4.),
        _ => (2. + sag * 3., h - y),
    }
}

fn festive(key: &str) -> bool {
    matches!(
        key,
        "xmas" | "tet" | "midautumn" | "party" | "valentine" | "halloween"
    )
}

fn cable(p: &mut Pen, w: f32, h: f32, key: &str, progress: f32, light: bool) -> Vec<(f32, f32)> {
    let mut wire = Vec::with_capacity(4 * (37 + 9));
    for (i, (cx, cy)) in [
        (w - 24., 24.),
        (w - 24., h - 24.),
        (24., h - 24.),
        (24., 24.),
    ]
    .into_iter()
    .enumerate()
    {
        wire.extend((0..=36).map(|j| edge(w, h, i, j as f32 / 36.)));
        for j in 1..=9 {
            let a = (i as f32 - 1. + j as f32 / 9.) * FRAC_PI_2;
            wire.push((cx + 22. * a.cos(), cy + 22. * a.sin()));
        }
    }
    let alpha = if festive(key) { 1. } else { 0.66 };
    p.line(&wire, 1.65, 0x182433, progress * alpha * 0.8);
    p.line(
        &wire,
        0.8,
        if light { 0x806846 } else { 0xffdb97 },
        progress * alpha * 0.58,
    );
    wire
}

fn paint(
    p: &mut Pen,
    w: f32,
    h: f32,
    wire: &[(f32, f32)],
    key: &str,
    progress: f32,
    t: f32,
    light: bool,
) {
    let palette = match key {
        "tet" => [0xff5143, 0xffcf48, 0xff7a38, 0xffdf66],
        "midautumn" => [0xffc047, 0xff7046, 0xffe796, 0xffaa4b],
        "party" => [0xffde74, 0xbe91ff, 0xffad45, 0xfff1af],
        "halloween" => [0xff8b16, 0xb087ff, 0xffbc3c, 0xcd8dff],
        "valentine" => [0xff6388, 0xffb4d1, 0xff7276, 0xffe2bc],
        "sakura" => [0xff88a8, 0xffdfbe, 0xffadd9, 0x90edbe],
        "summer" => [0x31e2e1, 0xffca48, 0xff9752, 0x81ebff],
        "autumn" => [0xf89342, 0xffc943, 0xff7551, 0xffdf85],
        "winter" => [0x6dc9ff, 0xebfbff, 0x77e7dd, 0xd7c7ff],
        _ => [0xff554c, 0xffcf51, 0x38e69d, 0x73cfff],
    };
    let festive = festive(key);
    around_logo(p, w * 0.5, key, t, progress, light, palette);
    for side in 0..4 {
        let count = if side % 2 == 0 {
            9
        } else {
            ((h - 48.) / 47.).round().clamp(4., 14.) as usize
        };
        let (dx, dy) = [(0., 1.), (-1., 0.), (0., -1.), (1., 0.)][side];
        for j in 0..count {
            let u = (j as f32 + 0.5) / count as f32;
            let (ax, ay) = edge(w, h, side, u);
            let i = side * 17 + j;
            let phase = i as f32 * 2.39;
            let along = (side as f32 + u) * 0.25;
            let crest = (0.5 + 0.5 * ((t / 6.4 - along) * TAU * 2.).cos()).powi(5);
            let wave = (t * TAU / 3.2 + phase).sin();
            let lit = (progress * 3. - (side as f32 + u) * 0.5).clamp(0., 1.);
            let a = lit * (0.44 + 0.12 * wave + 0.68 * crest).min(1.);
            let hue = palette[i % 4];
            let (x, y) = (ax + dx * 7., ay + dy * 7.);
            if key != "xmas" && j % 3 == 1 {
                ornament(p, x, y, key, (i / 3) % 2 == 0, wave, lit, hue);
            } else if festive {
                p.glow(x, y, 27. + 9. * crest, hue, a);
                p.glow(x, y, 11., hue, a);
                let capsule = |p: &mut Pen, d: f32, r: f32, l: f32, c, a| {
                    p.pill(
                        ax + dx * d,
                        ay + dy * d,
                        r + dx.abs() * l,
                        r + dy.abs() * l,
                        c,
                        a,
                    )
                };
                capsule(p, 1.7, 4., 1., 0x34424a, lit);
                capsule(p, 3.2, 4., 0., 0xb08d55, lit);
                capsule(p, 7., 6.2, 3., hue, a);
                capsule(p, 7.2, 3.3, 2.3, 0xfffadd, a * (0.36 + 0.50 * crest));
                p.dot(x - 0.75, y - 0.8, 1.05, 0xffffff, a);
            } else {
                p.glow(ax, ay, 16., hue, 0.68 * a);
                p.dot(ax, ay, 2.1, hue, a);
                p.dot(ax, ay, 1.1, 0xffffff, 0.8 * a);
            }
        }
    }
    chase(p, wire, t, progress, palette);
}

fn ornament(p: &mut Pen, x: f32, y: f32, key: &str, even: bool, wave: f32, a: f32, hue: u32) {
    let s = 8. * a;
    if s < 0.5 {
        return;
    }
    let rot = 0.15 * wave;
    p.glow(x, y, 22., hue, a * (0.61 + rot));
    match key {
        "tet" if even => rings_b::round_lantern(p, x, y - s * 1.4, s * 1.5, rot, 0.9, a),
        "tet" => rings_a::blossom(p, x, y, s, rot, 0.9),
        "midautumn" if even => rings_b::star_lantern(p, x, y, s * 1.32, rot, 0.9, a),
        "midautumn" => {
            p.dot(x, y, s, 0xffbf55, a);
            p.dot(x - 0.6, y - 0.8, s * 0.9, 0xffeba2, a);
            p.dot(x + 2., y + 2., 1.7, 0xf5c570, a);
            p.dot(x - 2., y - 3., 1.2, 0xf5c570, a);
        }
        "valentine" => rings_a::heart_full(p, x, y, s, 0.8, (0xff4574, 0xff8ea3, 0xffedec), a),
        "halloween" => rings_a::pumpkin(p, x, y, s * 1.16, a, wave, 0.85, true),
        "sakura" => rings_b::sakura(p, x, y, s, rot, 0.8),
        "autumn" => rings_b::leaf(
            p,
            x,
            y,
            s * 1.25,
            rot + if even { -0.6 } else { 0.6 },
            1.,
            (hue, 0xaa4321),
            0.75,
            a,
        ),
        "winter" => rings_b::flake(p, x, y, s, rot, 0.7, a),
        _ => {
            let sun = key == "summer";
            for j in 0..8 {
                let ang = TAU * j as f32 / 8. + rot;
                let at = |r: f32| (x + ang.cos() * s * r, y + ang.sin() * s * r);
                p.line(
                    &[
                        at(if sun { 0.75 } else { 0.35 }),
                        at(if sun { 1.05 } else { 1.1 + rot }),
                    ],
                    1.5,
                    if sun { 0xffbf32 } else { hue },
                    a,
                );
            }
            p.dot(x, y, if sun { s * 0.6 } else { s * 0.25 }, 0xffd552, a);
        }
    }
}

// Keep the logo at its native resolution. Only the painted position moves,
// never the password field or the card's layout. The lights own the clock.
pub(super) fn mascot(logo: ImageSource, side: f32) -> AnyElement {
    let ImageSource::Render(pic) = logo else {
        return img(logo).size(px(side)).into_any_element();
    };
    canvas(
        |_, _, _| (),
        move |b, _, window, cx| {
            let pic = pic.clone();
            window.paint_live(
                Rc::new(move |window, cx| {
                    let mut at = b;
                    let time = crate::motion::clock(cx).unwrap_or_default();
                    let dy = -3.2 * (TAU * time / 3.2).sin();
                    let scale = window.scale_factor();
                    at.origin.y = px(((f32::from(b.origin.y) + dy) * scale).round() / scale);
                    let _ = window.paint_image(at, at, Corners::all(px(0.)), pic.clone(), 0, false);
                }),
                cx,
            );
        },
    )
    .size(px(side))
    .flex_none()
    .into_any_element()
}

fn gleam(p: &mut Pen, x: f32, y: f32, r: f32, a: f32) {
    if a < 0.03 {
        return;
    }
    let q = 0.21 * r;
    p.shape(
        &[
            (x, y - r),
            (x + q, y - q),
            (x + r * 0.82, y),
            (x + q, y + q),
            (x, y + r),
            (x - q, y + q),
            (x - r * 0.82, y),
            (x - q, y - q),
        ],
        0xfffde8,
        a,
    );
}

// A pair of highlights travel along the actual cable, including its curved corners.
fn chase(p: &mut Pen, wire: &[(f32, f32)], t: f32, fade: f32, colors: [u32; 4]) {
    for head in [0., 0.5] {
        for i in (0..10).rev() {
            let trail = i as f32 / 10.;
            let u = (t / 6.4 + head - trail * 0.041).rem_euclid(1.);
            let index = u * (wire.len() - 1) as f32;
            let k = (index as usize).min(wire.len() - 2);
            let (x0, y0) = wire[k];
            let (x1, y1) = wire[k + 1];
            let (x, y) = (
                x0 + (x1 - x0) * index.fract(),
                y0 + (y1 - y0) * index.fract(),
            );
            let a = (1. - trail) * fade;
            let hue = colors[(u * 4.) as usize % 4];
            if i == 0 {
                p.glow(x, y, 32., hue, a);
                p.glow(x, y, 15., 0xffdf8e, a);
                gleam(p, x, y, 7.5, a);
            } else {
                p.dot(x, y, 0.9 + 1.3 * a, 0xffe69b, a * 0.88);
            }
        }
    }
}

// Two small fields either side of the logo. Particles fade before reaching
// the heading. All positions are functions of time, with no retained emitters.
fn around_logo(
    p: &mut Pen,
    center: f32,
    key: &str,
    t: f32,
    fade: f32,
    light: bool,
    palette: [u32; 4],
) {
    let snow = matches!(key, "xmas" | "winter");
    let down = snow || matches!(key, "autumn" | "sakura");
    let count = if snow { 18 } else { 10 };
    for i in 0..count {
        let k = i as f32;
        let sign = if i % 2 == 0 { -1. } else { 1. };
        let phase = (t / if i % 3 == 0 { 3.2 } else { 6.4 } + k * 0.382).fract();
        let pulse = (phase * FRAC_PI_2 * 2.).sin().max(0.);
        let sway = (phase * TAU + k * 1.73).sin();
        let x = center + sign * (52. + (k * 0.719).fract() * 78. + 7. * sway);
        let y = 26. + (if down { phase } else { 1. - phase }) * 92.;
        let a = fade * pulse;
        let hue = palette[i % 4];
        if a < 0.06 {
            continue;
        }
        let s = if i % 3 == 0 { 6.4 } else { 4.5 };
        match key {
            "xmas" | "winter" => {
                let c = if light { 0x5296cd } else { 0xe3f8ff };
                if i % 4 == 0 {
                    rings_b::flake(p, x, y, 6.2, phase * 2. + k, 0.6, a);
                } else {
                    p.glow(x, y, 10., 0x85d9ff, a * 0.65);
                    p.dot(x, y, if i % 3 == 0 { 2.1 } else { 1.35 }, c, a);
                }
            }
            "tet" if i % 3 == 0 => {
                rings_b::round_lantern(p, x, y - s * a, s * 1.6 * a, sway * 0.27, 0.75, a)
            }
            "valentine" => rings_a::heart_full(p, x, y, s, 0.75, (0xff4975, 0xff96ab, 0xffeee4), a),
            "sakura" => rings_b::petal(p, x, y, s, sway, phase * 4. + k, a),
            "autumn" => rings_b::leaf(
                p,
                x,
                y,
                s * 1.2,
                phase * 3. + k,
                sign,
                (hue, 0xaa4321),
                0.6,
                a,
            ),
            "halloween" if i % 3 == 0 => {
                rings_a::bat(p, x, y, s * 1.35 * a, t * 1.875 + k, 0.7, sign * 0.03)
            }
            "summer" => {
                p.circle(x, y, s, 1.3, 0x56dcff, a);
                p.dot(x - 1.7, y - 1.7, 1.25, 0xe0ffff, a);
            }
            "party" => {
                for j in 0..7 {
                    let angle = TAU * j as f32 / 7.;
                    p.dot(
                        x + angle.cos() * phase * 12.,
                        y + angle.sin() * phase * 12.,
                        1.3,
                        hue,
                        a,
                    );
                }
            }
            _ => {
                p.glow(x, y, 18., hue, a);
                p.dot(x, y, 2., hue, a);
                gleam(p, x, y, s * a, a);
            }
        }
    }
}
