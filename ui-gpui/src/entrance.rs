//! The app's opening, from the window's first frame (the core's start cover is only the ground before it): bricks fall
//! and stack into the logo, the dark tile first in a wave from the left, then the slate block, then the yellow face;
//! the gaps close, the face is drawn in, and the finished logo squashes and hops once. From there it stands still at
//! BIG in the middle of the page (where the lock screen's logo takes over, lock.rs `opening`), or fades out as the
//! other pages come in (shell.rs `start_layer`).
//!
//! The bricks are the pieces of logo.svg itself (its 64-unit box: the tile 4×4, the slate block and the face 2×2 each,
//! the two blocks tilted −8° as there), drawn as paths at each frame; once whole, the logo's own picture (crisp.rs)
//! takes their place, December's with the hat and the snow, coming in over them.
use gpui_kit::*;

use crate::theme::TOP;

/// The logo's size while it is built and while it hops: the lock screen's bounce size (72 × 1.5).
pub const BIG: f32 = 108.;
/// Bricks in, joined, hopped: from here the logo stands still at BIG.
pub const ASSEMBLED_MS: f32 = 2000.;

const U: f32 = BIG / 64.;
const FALL: f32 = 360.;
const BOUNCE: f32 = 140.;
/// The height a brick falls from, in px.
const DROP: f32 = 260.;
const MERGE_FROM: f32 = 1150.;
const MERGE_MS: f32 = 180.;
const FACE_FROM: f32 = 1170.;
const FACE_MS: f32 = 160.;
/// The logo's own picture comes in over the bricks from here (December's adds the hat, the snow and the tree).
const PICTURE_FROM: f32 = MERGE_FROM + MERGE_MS;
const PICTURE_MS: f32 = 250.;
const HOP_FROM: f32 = 1380.;
const HOP_MS: f32 = 620.;
const TILT: f32 = -8.;

#[derive(Clone, Copy, PartialEq)]
enum Block {
    Tile,
    Slate,
    Face,
}

struct Brick {
    block: Block,
    /// Its column and row in its block, and how many each way.
    c: u8,
    r: u8,
    n: u8,
    x: f32,
    y: f32,
    side: f32,
    at: f32,
}

/// The bricks in the order they are drawn (the tile under the blocks), each with the moment it starts to fall.
fn bricks() -> Vec<Brick> {
    let mut list = Vec::new();
    for c in 0..4u8 {
        for r in (0..4u8).rev() {
            list.push(Brick { block: Block::Tile, c, r, n: 4, x: c as f32 * 16., y: r as f32 * 16., side: 16., at: 60. + c as f32 * 70. + (3 - r) as f32 * 30. });
        }
    }
    for (i, (c, r)) in [(0u8, 1u8), (1, 1), (0, 0), (1, 0)].into_iter().enumerate() {
        list.push(Brick { block: Block::Slate, c, r, n: 2, x: 25. + c as f32 * 14., y: 10. + r as f32 * 14., side: 14., at: 560. + i as f32 * 55. });
    }
    for (i, (c, r)) in [(0u8, 1u8), (1, 1), (0, 0), (1, 0)].into_iter().enumerate() {
        list.push(Brick { block: Block::Face, c, r, n: 2, x: 12. + c as f32 * 16., y: 20. + r as f32 * 16., side: 16., at: 760. + i as f32 * 55. });
    }
    list
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0., 1.)
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn in_out_cubic(t: f32) -> f32 {
    if t < 0.5 { 4. * t * t * t } else { 1. - (-2. * t + 2.).powi(3) / 2. }
}

/// A brick at `t`: how far above its place (px), its width and height scale (a squash as it lands), how seen.
fn fall(at: f32, t: f32) -> Option<(f32, f32, f32, f32)> {
    let k = (t - at) / FALL;
    if k < 0. {
        return None;
    }
    if k < 1. {
        return Some((-DROP * (1. - k * k), 1., 1., clamp01(k * 3.)));
    }
    let j = (t - at - FALL) / BOUNCE;
    if j < 1. {
        // A squash as it lands, then a small bounce.
        if j < 0.2 {
            return Some((0., 1. + 0.14 * (1. - j), 1. - 0.14 * (1. - j), 1.));
        }
        return Some((-6. * (j * std::f32::consts::PI).sin(), 1., 1., 1.));
    }
    Some((0., 1., 1., 1.))
}

/// The finished logo's hop at `t`: lift (px), width and height scale, standing on its bottom edge.
fn hop(t: f32) -> (f32, f32, f32) {
    let k = clamp01((t - HOP_FROM) / HOP_MS);
    if k <= 0. || k >= 1. {
        return (0., 1., 1.);
    }
    const K: [(f32, f32, f32, f32); 6] = [(0., 0., 1., 1.), (0.15, 0., 1.12, 0.86), (0.45, 34., 0.94, 1.08), (0.7, 0., 1.1, 0.88), (0.85, 6., 0.98, 1.02), (1., 0., 1., 1.)];
    let i = K.iter().rposition(|q| q.0 <= k).unwrap_or(0).min(K.len() - 2);
    let (a, b) = (K[i], K[i + 1]);
    let u = in_out_cubic((k - a.0) / (b.0 - a.0));
    (lerp(a.1, b.1, u), lerp(a.2, b.2, u), lerp(a.3, b.3, u))
}

fn colour(hex: u32, a: f32) -> Hsla {
    let mut c: Hsla = rgb(hex).into();
    c.a = a;
    c
}

/// A rounded rectangle as points (each corner its own radius: top-left, top-right, bottom-right, bottom-left).
fn rounded(x: f32, y: f32, w: f32, h: f32, r: [f32; 4]) -> Vec<(f32, f32)> {
    let lim = w.min(h) / 2.;
    let r = r.map(|v| v.clamp(0., lim));
    let corners = [(x + r[0], y + r[0], 180f32), (x + w - r[1], y + r[1], 270.), (x + w - r[2], y + h - r[2], 0.), (x + r[3], y + h - r[3], 90.)];
    let mut pts = Vec::with_capacity(28);
    for (i, (cx, cy, from)) in corners.into_iter().enumerate() {
        let rad = r[i];
        if rad <= 0.01 {
            let (dx, dy) = [(0., 0.), (w, 0.), (w, h), (0., h)][i];
            pts.push((x + dx, y + dy));
            continue;
        }
        for s in 0..=6 {
            let a = (from + 90. * s as f32 / 6.).to_radians();
            pts.push((cx + rad * a.cos(), cy + rad * a.sin()));
        }
    }
    pts
}

/// The logo's place on screen: its middle, and its hop (lift, width and height scale) around its bottom edge.
#[derive(Clone, Copy)]
struct Place {
    cx: f32,
    cy: f32,
    lift: f32,
    sx: f32,
    sy: f32,
}

impl Place {
    /// A point of the logo's 64-unit box (tilted −8° about its middle when `tilted`) on screen.
    fn at(&self, (ux, uy): (f32, f32), tilted: bool) -> Point<Pixels> {
        let (ux, uy) = if tilted {
            let (s, c) = TILT.to_radians().sin_cos();
            let (dx, dy) = (ux - 32., uy - 32.);
            (32. + dx * c - dy * s, 32. + dx * s + dy * c)
        } else {
            (ux, uy)
        };
        let x = (ux - 32.) * U * self.sx;
        let y = (uy - 64.) * U * self.sy;
        point(px(self.cx + x), px(self.cy + 32. * U - self.lift + y))
    }
}

fn fill(window: &mut Window, place: &Place, pts: &[(f32, f32)], tilted: bool, c: Hsla) {
    if c.a <= 0.01 || pts.len() < 3 {
        return;
    }
    let mut b = PathBuilder::fill();
    let pts: Vec<_> = pts.iter().map(|&q| place.at(q, tilted)).collect();
    b.add_polygon(&pts, true);
    if let Ok(path) = b.build() {
        window.paint_path(path, c);
    }
}

/// The bricks and the face as they are at `t`, painted.
fn paint_bricks(window: &mut Window, place: Place, t: f32, alpha: f32, december: bool) {
    let merged = clamp01((t - MERGE_FROM) / MERGE_MS);
    let gap = 1.2 * (1. - merged);
    let tile_colour = if december { 0x13233b } else { 0x15181e };
    let slate_colour = if december { 0x2e8a57 } else { 0x3b4250 };
    for b in bricks() {
        let Some((dy, sx, sy, a)) = fall(b.at, t) else { continue };
        let (hex, block_radius, tilted) = match b.block {
            Block::Tile => (tile_colour, 15., false),
            Block::Slate => (slate_colour, 6., true),
            Block::Face => (0xf5c933, 7., true),
        };
        // A brick's corners are its own; as the gaps close, those on the block's edge become the block's, the others
        // square.
        let own = lerp(2.2, 0., merged);
        let edge = lerp(2.2, block_radius, merged);
        let last = b.n - 1;
        let corner = |at_edge: bool| if at_edge { edge } else { own };
        let radii = [corner(b.c == 0 && b.r == 0), corner(b.c == last && b.r == 0), corner(b.c == last && b.r == last), corner(b.c == 0 && b.r == last)];
        let (bw, bh) = (b.side - gap, b.side - gap);
        let (bx, by) = (b.x + gap / 2., b.y + gap / 2.);
        // Squashed about its bottom middle, lifted by its fall (in the block's tilted frame, as it falls).
        let (mx, bottom) = (bx + bw / 2., by + bh + dy / U);
        let squash = |pts: Vec<(f32, f32)>| -> Vec<(f32, f32)> { pts.into_iter().map(|(x, y)| (mx + (x - mx) * sx, bottom + (y - (by + bh)) * sy)).collect() };
        fill(window, &place, &squash(rounded(bx, by, bw, bh, radii)), tilted, colour(hex, a * alpha));
        // A lighter top edge: a brick, not a flat square; gone as they join.
        let shine = 0.14 * (1. - merged);
        if shine > 0.01 {
            fill(window, &place, &squash(rounded(bx, by, bw, 1.6, [1.; 4])), tilted, colour(0xffffff, shine * a * alpha));
        }
    }
    // The face, drawn in as the yellow bricks join: the eyes grow up from their bottoms, the smile from its left end.
    let f = clamp01((t - FACE_FROM) / FACE_MS);
    if f > 0. {
        let ink = colour(0x15181e, f * alpha);
        fill(window, &place, &rounded(19.5, 30. + 6.5 * (1. - f), 4.2, 6.5 * f, [2.1; 4]), true, ink);
        fill(window, &place, &rounded(32.3, 30. + 6.5 * (1. - f), 4.2, 6.5 * f, [2.1; 4]), true, ink);
        let smile: Vec<_> = (0..=((16. * f).ceil() as usize))
            .map(|i| {
                let s = (i as f32 / 16.).min(f);
                let m = 1. - s;
                // logo.svg's smile: from (20.5, 41.5) through (25.1, 45.7) and (30.9, 45.7) to (35.5, 41.5).
                let x = m * m * m * 20.5 + 3. * m * m * s * 25.1 + 3. * m * s * s * 30.9 + s * s * s * 35.5;
                let y = m * m * m * 41.5 + 3. * m * m * s * 45.7 + 3. * m * s * s * 45.7 + s * s * s * 41.5;
                place.at((x, y), true)
            })
            .collect();
        if smile.len() >= 2 {
            let mut b = PathBuilder::stroke(px(2.6 * U * place.sx));
            b.add_polygon(&smile, false);
            if let Ok(path) = b.build() {
                window.paint_path(path, ink);
            }
        }
    }
}

/// The opening at `t` ms from the window's first frame, over the whole window; `alpha` fades all of it (as the pages
/// come in). Asks for the next frame while anything of it moves.
pub fn layer(t: f32, alpha: f32, window: &mut Window) -> AnyElement {
    if t < ASSEMBLED_MS || alpha < 1. {
        window.request_animation_frame();
    }
    let december = crate::crisp::in_december();
    let (lift, sx, sy) = hop(t);
    let picture = clamp01((t - PICTURE_FROM) / PICTURE_MS);
    let view = window.viewport_size();
    let (vw, vh) = (f32::from(view.width), f32::from(view.height));
    // The middle of the page under the top bar: where the lock screen's logo stands.
    let (cx, cy) = (vw / 2., TOP + (vh - TOP) / 2.);
    let bricks = (picture < 1.).then(|| {
        canvas(|_, _, _| (), move |bounds, _, window, _| {
            let o = bounds.origin;
            let place = Place { cx: f32::from(o.x) + cx, cy: f32::from(o.y) + cy, lift, sx, sy };
            paint_bricks(window, place, t, alpha, december);
        })
        .absolute()
        .inset_0()
    });
    let logo = (picture > 0.).then(|| {
        let (w, h) = (BIG * sx, BIG * sy);
        let bottom = cy + BIG / 2. - lift;
        img(crate::crisp::logo(BIG * 1.2, window)).absolute().left(px(cx - w / 2.)).top(px(bottom - h)).w(px(w)).h(px(h)).object_fit(ObjectFit::Fill).opacity(picture * alpha)
    });
    div().absolute().inset_0().children(bricks).children(logo).into_any_element()
}

/// How long the logo takes to go to its place when the app opens past no password (after an update, an open vault).
pub const LEAVE_MS: f32 = 700.;

/// The finished logo going from the page's middle to `to` (its middle and size: the rail's logo) as the pages come in,
/// `k` of the way (0–1): up and smaller, a little past and back, then it gives way to the rail's own mark. With no
/// place to go (no rail) it fades where it stands.
pub fn leave(k: f32, to: Option<(f32, f32, f32)>, window: &mut Window) -> AnyElement {
    window.request_animation_frame();
    let view = window.viewport_size();
    let (vw, vh) = (f32::from(view.width), f32::from(view.height));
    let (cx, cy) = (vw / 2., TOP + (vh - TOP) / 2.);
    let k = clamp01(k);
    let (x, y, side, a) = match to {
        Some((tx, ty, ts)) => {
            let p = 1. + 2.7 * (k - 1.).powi(3) + 1.7 * (k - 1.).powi(2); // out-back: a little past, then back
            let s = lerp(BIG, ts, clamp01(p));
            (lerp(cx, tx, p), lerp(cy, ty, p), s, 1. - clamp01((k - 0.7) / 0.3))
        }
        None => (cx, cy, BIG, 1. - in_out_cubic(k)),
    };
    div()
        .absolute()
        .inset_0()
        .child(img(crate::crisp::logo(BIG * 1.2, window)).absolute().left(px(x - side / 2.)).top(px(y - side / 2.)).w(px(side)).h(px(side)).object_fit(ObjectFit::Fill).opacity(a))
        .into_any_element()
}
