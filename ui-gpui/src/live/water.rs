//! A picture drawn split (scene/parts.rs): over its still, each frame, the water cut into rows each slid its own way
//! (ripples coming toward us break the reflections up, more the nearer they are), the light on the water and what
//! stands in front of the water laid back over the rows (`under`, before the scene's own motion, so its boats and
//! lights stay on the water); then the grass and flowers bent by the wind and the ground over their roots (`over`).
//! A picture not split (still being drawn, or blurred) gets only the light on its water.
use gpui_kit::*;

use super::{Cv, H, W, scenes_a};
use crate::scene::{Layers, Look, Part};

/// The water's rows, in device pixels: a row of one pixel, its own slide, reads as water; two are as good and half the
/// work. A pond seen from above, whose bands are a dozen rows at the least, takes three.
const ROW: f32 = 2.;
const ROW_ABOVE: f32 = 3.;

/// The water, its light and what stands in front of it.
pub(super) fn under(c: &mut Cv, l: Option<&Layers>, id: &str, t: f32) {
    if let Some(l) = l {
        water(c, l, t);
    }
    if let Some(light) = scenes_a::on_water(id) {
        let (o, f) = (c.p.o, c.f);
        c.p.o = point(o.x + px(f.ox), o.y + px(f.oy));
        light(c.p, t, W * f.s, H * f.s, f.s);
        c.p.o = o;
    }
    if let Some(l) = l {
        lay(c, &l.front, &l.front.at, 0.);
    }
}

/// The grass and the ground over its roots.
pub(super) fn over(c: &mut Cv, l: Option<&Layers>, t: f32) {
    let Some(l) = l else { return };
    if let Some(g) = &l.sway {
        for r in &l.tiles {
            let (x, y) = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
            lay(c, g, r, bend(x, l.root(x) - y, t));
        }
    }
    if let Some(g) = &l.ground {
        lay(c, g, &g.at, 0.);
    }
}

/// Where a box of the picture is in the window.
fn place(c: &Cv, r: &[f32; 4], dx: f32) -> Bounds<Pixels> {
    let f = c.f;
    c.p.bx(f.ox + (r[0] + dx) * f.s, f.oy + r[1] * f.s, r[2] * f.s, r[3] * f.s)
}

/// The part of `part` inside the box `r` of the picture, its picture moved `dx` picture px across.
fn lay(c: &mut Cv, part: &Part, r: &[f32; 4], dx: f32) {
    let (shown, whole) = (place(c, r, 0.), place(c, &part.at, dx));
    let _ = c.p.w.paint_image(shown, whole, Corners::default(), part.pic.clone(), 0, false);
}

/// How far the water's row `v` of the way from the far shore (0) to us (1) is slid at `t` (picture px), on water
/// `high` picture px from the far shore to us whose waves are `swell` high (1 for a lake seen from its shore).
///
/// Ripples run toward us in rows level with the shore, each wave as long on the water wherever it is: seen in
/// perspective, a wave near us spans many rows and far away less than one. A wave of length `l` (picture px where
/// the water meets us) has gone `K / l` turns by row `v`, K = 2π·`high`·(1+C)² and the way down counted as
/// 1/C − 1/(v+C) (the integral of one over a wavelength shrinking as (v+C)² toward the far shore). Where a wave gets
/// shorter than a row or two it stops being a wave and is let go (`fade`); what is left there is a slow shimmer, each
/// row swinging on its own a pixel or so, as far water does.
pub(crate) fn ripple(v: f32, t: f32, high: f32, swell: f32) -> f32 {
    const C: f32 = 0.08;
    let down = 1. / C - 1. / (v + C);
    let turns = |l: f32| std::f32::consts::TAU * high * (1. + C) * (1. + C) / l;
    // How fast a wave of length `l` turns from one row to the next at `v` (radians a picture px): past one, rows
    // sample it at random; gone by about one and a half.
    let fade = |l: f32| (1.6 - turns(l) / ((v + C) * (v + C) * high)).clamp(0., 1.);
    let wave = |l: f32, speed: f32, at: f32| fade(l) * (turns(l) * down - speed * t + at).sin();
    // Calmer and rougher bands, long, coming in with the waves.
    let rough = 0.5 + 0.5 * wave(70., 0.6, 0.).max(-1.);
    let near = 7. * swell * v.powf(1.3) * (0.35 + 0.65 * rough);
    let shimmer = 0.9 * swell.sqrt() * v.powf(0.6) * (turns(2.5) * down - 1.1 * t).sin();
    near * (0.6 * wave(16., 1.9, 0.) + 0.4 * wave(6.5, 2.7, 0.7)) + shimmer
}

/// How far the water's row at picture `y`, `v` of the way down its `high` picture px, is slid at `t`, as it is seen.
pub(crate) fn slide(look: Look, y: f32, v: f32, t: f32, high: f32, swell: f32) -> f32 {
    match look {
        Look::Shore => ripple(v, t, high, swell),
        Look::Above { slant } => waver(y, v, t, swell, slant),
    }
}

/// A pond seen from above: its surface wavers, and what lies under it (stones, weed, the sky and trees it gives back)
/// sways a pixel or two side to side in bands that run along, a few overlapping swells. Seen at a `slant`, the swells
/// nearer us (`v` toward 1) are longer and higher, as on a lake.
pub(crate) fn waver(y: f32, v: f32, t: f32, swell: f32, slant: f32) -> f32 {
    use std::f32::consts::TAU;
    let near = 1. + slant * 1.2 * (v - 0.5);
    let band = |l: f32, speed: f32, at: f32| (TAU * y / (l * near) - speed * t + at).sin();
    swell * near * (1.1 * band(46., 1.3, 0.) + 0.7 * band(19., -2.1, 0.8) + 0.4 * band(97., 0.7, 2.3))
}

fn water(c: &mut Cv, l: &Layers, t: f32) {
    let part = &l.water;
    let sf = c.p.w.scale_factor();
    let all = place(c, &part.at, 0.);
    let (top, foot) = ((f32::from(all.origin.y) * sf).round(), (f32::from(all.origin.y + all.size.height) * sf).round());
    let to_pic = |y: f32| (y / sf - f32::from(c.p.o.y) - c.f.oy) / c.f.s;
    let mut y = top;
    while y < foot {
        let next = (y + if matches!(l.look, Look::Above { .. }) { ROW_ABOVE } else { ROW }).min(foot);
        let v = ((to_pic((y + next) / 2.) - part.at[1]) / part.at[3]).clamp(0., 1.);
        let row = Bounds::new(point(all.origin.x, px(y / sf)), size(all.size.width, px((next - y) / sf)));
        let _ = c.p.w.paint_image(row, place(c, &part.at, slide(l.look, part.at[1] + v * part.at[3], v, t, part.at[3], l.swell)), Corners::default(), part.pic.clone(), 0, false);
        y = next;
    }
}

/// How far the plants at `x`, `above` picture px over their ground, are bent at `t` (picture px). The wind comes from
/// the left, as the clouds go: gusts run across the field left to right and lean everything on their way, and the
/// stems flutter less in between. Bending grows faster than height, as a stem's tip swings most.
pub(crate) fn bend(x: f32, above: f32, t: f32) -> f32 {
    let gust = 0.5 + 0.5 * (t * 0.55 - x * 0.0045).sin();
    let flutter = 0.6 * (t * 2.1 + x * 0.013).sin() + 0.4 * (t * 3.4 + x * 0.009 + 1.1).sin();
    // (At most REACH: 7 + 2.2.)
    crate::scene::tall(above) * (7. * gust * gust + 2.2 * flutter)
}
