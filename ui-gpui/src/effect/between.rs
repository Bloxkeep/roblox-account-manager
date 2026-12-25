//! What goes on between two drawn frames of a strip, so it moves at the screen's own pace and not at the few frames a
//! second it was drawn at. Frames that mostly lie over each other (a light, a flame, smoke) are mixed, the first going
//! into the second. In frames that don't (birds, falling petals), each thing drawn is found in the next frame, and is
//! carried along the way between its two places as it is mixed.
use super::Sprite;
use super::flow::{self, Flow, Plane};

/// Frames are looked at in squares of this many pixels; things closer than one are one thing.
const CELL: u32 = 4;
/// How much of two frames must lie over each other for them to be mixed whole.
const LIES_OVER: f32 = 0.5;
/// More things than this in a frame are a texture (heavy rain): mixed whole too.
const MOST: usize = 200;

/// A box in a frame's own pixels: left, top, width, height.
pub type Box4 = [f32; 4];

pub enum Between {
    /// The whole of one into the whole of the other, each bit along its way when that is known: a net of ways over a box.
    Whole(Option<(Box4, Flow)>),
    /// Thing by thing.
    Things(Vec<Thing>),
}

/// Where a thing is in the one frame and in the other (it comes or goes where it has only one place), and the way it goes
/// between them; and whether it is drawn so differently in the two (a wing up, a wing down) that both seen at once would be
/// two of it.
pub type Thing = (Option<Box4>, Option<Box4>, (f32, f32), bool);

/// How unlike the two drawings of a thing are, a pixel drawn, from where on they are never seen at once.
const TWO: f32 = 0.55;
/// Things smaller than this (pixels across) fade, whatever they look like; so do all in a strip slower than `QUICK` frames a
/// second: there a change in a moment is seen as a jump.
const SEEN: f32 = 20.;
const QUICK: f32 = 5.;

/// Of frame `i`: whether the pixel at `x`, `y` of the whole frame is drawn, 0 to 255.
fn alpha(s: &Sprite, i: usize, x: u32, y: u32) -> u8 {
    let c = &s.frames[i];
    if x < c.x || y < c.y || x >= c.x + c.w || y >= c.y + c.h {
        return 0;
    }
    let k = ((y - c.y) * c.w + x - c.x) as usize;
    if s.palette.is_empty() { c.px[k * 4 + 3] } else { s.palette[c.px[k] as usize][3] }
}

/// How far along the screen what is drawn in `b`'s first frame has gone from where it is in `a`'s, `b` lying `off` further
/// on: the way that lays the one over the other best, in their own pixels. None when they are two things: another size, or
/// far from each other.
pub fn gone(a: &Sprite, b: &Sprite, off: (f32, f32)) -> Option<f32> {
    let (ca, cb) = (&a.frames[0], &b.frames[0]);
    if ca.w == 0 || cb.w == 0 {
        return None;
    }
    let alike = |p: u32, q: u32| p * 2 > q && q * 2 > p;
    let (dx, dy) = (cb.x as f32 + off.0 - ca.x as f32, cb.y as f32 + off.1 - ca.y as f32);
    if !alike(ca.w, cb.w) || !alike(ca.h, cb.h) || dx.abs() > 30. || dy.abs() > 30. {
        return None;
    }
    let pixel = |s: &Sprite, x: i32, y: i32| -> [i32; 4] {
        let c = &s.frames[0];
        let (x, y) = (x - c.x as i32, y - c.y as i32);
        if x < 0 || y < 0 || x >= c.w as i32 || y >= c.h as i32 {
            return [0; 4];
        }
        let k = y as usize * c.w as usize + x as usize;
        let p = if s.palette.is_empty() { [c.px[k * 4], c.px[k * 4 + 1], c.px[k * 4 + 2], c.px[k * 4 + 3]] } else { s.palette[c.px[k] as usize] };
        let al = p[3] as i32;
        [p[0] as i32 * al / 255, p[1] as i32 * al / 255, p[2] as i32 * al / 255, al]
    };
    let step = (((ca.w * ca.h) as f32 / 2500.).sqrt() as usize).max(1);
    let mut held = Vec::new();
    for y in (ca.y as i32..(ca.y + ca.h) as i32).step_by(step) {
        for x in (ca.x as i32..(ca.x + ca.w) as i32).step_by(step) {
            held.push((x, y, pixel(a, x, y)));
        }
    }
    let (ox, oy) = (off.0.round() as i32, off.1.round() as i32);
    let apart = |dx: i32, dy: i32| -> i64 {
        held.iter().map(|(x, y, p)| {
            let q = pixel(b, x + dx - ox, y + dy - oy);
            (0..4).map(|i| (p[i] - q[i]).abs() as i64).sum::<i64>()
        }).sum()
    };
    let near = |(cx, cy): (i32, i32), by: i32| {
        let ways = (-6..=6).flat_map(|j| (-6..=6).map(move |i| (cx + i * by, cy + j * by)));
        ways.min_by_key(|w| (apart(w.0, w.1), w.0.abs() + w.1.abs())).unwrap_or((cx, cy))
    };
    Some(near(near((0, 0), 4), 1).0 as f32)
}

/// How much of frames `a` and `b` lies over each other: 0 (apart) to 1 (alike).
fn over(s: &Sprite, a: usize, b: usize) -> f32 {
    let (ca, cb) = (&s.frames[a], &s.frames[b]);
    if ca.w == 0 || cb.w == 0 {
        return 0.;
    }
    let (x0, y0) = (ca.x.min(cb.x), ca.y.min(cb.y));
    let (x1, y1) = ((ca.x + ca.w).max(cb.x + cb.w), (ca.y + ca.h).max(cb.y + cb.h));
    // (A large frame by a part of its pixels.)
    let step = (((x1 - x0) as f32 * (y1 - y0) as f32 / 60_000.).sqrt().ceil() as u32).max(1);
    let (mut both, mut any) = (0u64, 0u64);
    for y in (y0..y1).step_by(step as usize) {
        for x in (x0..x1).step_by(step as usize) {
            let (p, q) = (alpha(s, a, x, y), alpha(s, b, x, y));
            both += p.min(q) as u64;
            any += p.max(q) as u64;
        }
    }
    if any == 0 { 0. } else { both as f32 / any as f32 }
}

/// The things drawn in frame `i`, each by its box; None when there are too many to tell apart.
fn things(s: &Sprite, i: usize) -> Option<Vec<Box4>> {
    let c = &s.frames[i];
    if c.w == 0 {
        return Some(Vec::new());
    }
    let (gw, gh) = (c.w.div_ceil(CELL) as usize, c.h.div_ceil(CELL) as usize);
    let mut drawn = vec![false; gw * gh];
    for y in 0..c.h {
        for x in 0..c.w {
            let k = (y * c.w + x) as usize;
            let a = if s.palette.is_empty() { c.px[k * 4 + 3] } else { s.palette[c.px[k] as usize][3] };
            if a > 6 {
                drawn[(y / CELL) as usize * gw + (x / CELL) as usize] = true;
            }
        }
    }
    let mut found: Vec<[usize; 4]> = Vec::new();
    let mut next = Vec::new();
    for start in 0..drawn.len() {
        if !drawn[start] {
            continue;
        }
        drawn[start] = false;
        next.push(start);
        let (sx, sy) = (start % gw, start / gw);
        let mut b = [sx, sy, sx + 1, sy + 1];
        while let Some(k) = next.pop() {
            let (x, y) = (k % gw, k / gw);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            for ny in y.saturating_sub(1)..(y + 2).min(gh) {
                for nx in x.saturating_sub(1)..(x + 2).min(gw) {
                    if drawn[ny * gw + nx] {
                        drawn[ny * gw + nx] = false;
                        next.push(ny * gw + nx);
                    }
                }
            }
        }
        found.push(b);
        if found.len() > MOST * 4 {
            return None;
        }
    }
    // Boxes that reach into each other are one thing: cut out alone, each would bring a piece of the other.
    let mut i = 0;
    while i < found.len() {
        let mut joined = false;
        let mut j = i + 1;
        while j < found.len() {
            let (a, b) = (found[i], found[j]);
            if a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3] {
                found[i] = [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
                found.swap_remove(j);
                joined = true;
            } else {
                j += 1;
            }
        }
        // (Larger now, it may reach others, and those before it reach it.)
        i = if joined { 0 } else { i + 1 };
    }
    if found.len() > MOST {
        return None;
    }
    let cell = CELL as f32;
    Some(
        found
            .into_iter()
            .map(|b| {
                let (x0, y0) = (b[0] as f32 * cell, b[1] as f32 * cell);
                [c.x as f32 + x0, c.y as f32 + y0, (b[2] as f32 * cell).min(c.w as f32) - x0, (b[3] as f32 * cell).min(c.h as f32) - y0]
            })
            .collect(),
    )
}

/// The middle of what is drawn of thing `b` of frame `i`, each pixel by how much of it is drawn. Its box goes by whole
/// squares: by that, a snowflake of two pixels went up to a square too far or too short, and was seen twice.
fn heart(s: &Sprite, i: usize, b: Box4) -> (f32, f32) {
    let (mut x, mut y, mut all) = (0f32, 0f32, 0f32);
    for py in b[1] as u32..(b[1] + b[3]) as u32 {
        for px in b[0] as u32..(b[0] + b[2]) as u32 {
            let a = alpha(s, i, px, py) as f32;
            (x, y, all) = (x + a * (px as f32 + 0.5), y + a * (py as f32 + 0.5), all + a);
        }
    }
    if all > 0. { (x / all, y / all) } else { middle(b) }
}

fn middle(b: Box4) -> (f32, f32) {
    (b[0] + b[2] / 2., b[1] + b[3] / 2.)
}

fn size(b: Box4) -> f32 {
    (b[2] * b[3]).sqrt()
}

/// Which thing of `b` each of `a` is, by the way it went before (`went`) or the way most of them go: its place there.
fn follow(a: &[Box4], b: &[Box4], went: &[Option<(f32, f32)>]) -> Vec<Option<usize>> {
    let way = |p: Box4, q: Box4| {
        let ((ax, ay), (bx, by)) = (middle(p), middle(q));
        (bx - ax, by - ay)
    };
    let alike = |p: Box4, q: Box4| {
        let k = size(p) / size(q).max(0.1);
        k > 0.4 && k < 2.5
    };
    // The way most go: the one the most pairs agree on. Of two alike, the shorter.
    let mut ways: Vec<(f32, f32)> = Vec::new();
    for &p in a {
        // (A small thing far off in the next frame is another one: it goes, and that comes.)
        let far = (size(p) * 6. + 40.).min(260.);
        ways.extend(b.iter().filter(|q| alike(p, **q)).map(|&q| way(p, q)).filter(|w| w.0.hypot(w.1) < far));
    }
    let most = ways
        .iter()
        .step_by((ways.len() / 600).max(1))
        .map(|w| {
            let agree = ways.iter().filter(|v| (v.0 - w.0).hypot(v.1 - w.1) < 7.).count() as f32;
            (agree / (1. + w.0.hypot(w.1) / 160.), *w)
        })
        .max_by(|p, q| p.0.total_cmp(&q.0))
        .map_or((0., 0.), |w| w.1);
    let mut pairs = Vec::new();
    for (i, &p) in a.iter().enumerate() {
        let to = went.get(i).copied().flatten().unwrap_or(most);
        let reach = (size(p) * 1.2).max(to.0.hypot(to.1) * 0.7).clamp(14., 120.);
        for (j, &q) in b.iter().enumerate() {
            let w = way(p, q);
            let off = (w.0 - to.0).hypot(w.1 - to.1);
            if alike(p, q) && off < reach {
                pairs.push((off / reach + (size(p) / size(q)).ln().abs() * 0.5, i, j));
            }
        }
    }
    pairs.sort_by(|p, q| p.0.total_cmp(&q.0));
    let (mut to, mut taken) = (vec![None; a.len()], vec![false; b.len()]);
    for (_, i, j) in pairs {
        if to[i].is_none() && !taken[j] {
            to[i] = Some(j);
            taken[j] = true;
        }
    }
    to
}

/// Things at least this large (pixels across) are laid over each other by what is drawn of them.
const DRAWN: f32 = 40.;

/// The way thing `p` of frame `i` goes to be thing `q` of frame `j`: from middle to middle; or, of one that comes up from
/// behind something or stretches, the way that lays an edge on the same edge, when they match better so. Laid middle on
/// middle, a head coming up would be seen twice, one above the other. And how unlike they are then.
fn way_over(s: &Sprite, (i, p): (usize, Box4), (j, q): (usize, Box4)) -> ((f32, f32), f32) {
    const SPOTS: usize = 28;
    let small = size(p).max(size(q)) < SEEN;
    let ((ax, ay), (bx, by)) = if small { (heart(s, i, p), heart(s, j, q)) } else { (middle(p), middle(q)) };
    let mid = (bx - ax, by - ay);
    let pixel = |i: usize, b: Box4, x: f32, y: f32| -> [f32; 4] {
        let c = &s.frames[i];
        if x < b[0] || y < b[1] || x >= b[0] + b[2] || y >= b[1] + b[3] {
            return [0.; 4];
        }
        let (x, y) = (x as u32 - c.x, y as u32 - c.y);
        if x >= c.w || y >= c.h {
            return [0.; 4];
        }
        let k = (y * c.w + x) as usize;
        let p = if s.palette.is_empty() { [c.px[k * 4], c.px[k * 4 + 1], c.px[k * 4 + 2], c.px[k * 4 + 3]] } else { s.palette[c.px[k] as usize] };
        let al = p[3] as f32 / 255.;
        [p[0] as f32 * al, p[1] as f32 * al, p[2] as f32 * al, p[3] as f32]
    };
    // (How unlike they are, a pixel drawn, the first carried along `way`.)
    let unlike = |way: (f32, f32)| {
        let (x0, y0) = ((p[0] + way.0).min(q[0]), (p[1] + way.1).min(q[1]));
        let (w, h) = ((p[0] + p[2] + way.0).max(q[0] + q[2]) - x0, (p[1] + p[3] + way.1).max(q[1] + q[3]) - y0);
        let (mut off, mut drawn) = (0., 0.);
        for n in 0..SPOTS * SPOTS {
            let (x, y) = (x0 + w * ((n % SPOTS) as f32 + 0.5) / SPOTS as f32, y0 + h * ((n / SPOTS) as f32 + 0.5) / SPOTS as f32);
            let (a, b) = (pixel(i, p, x - way.0, y - way.1), pixel(j, q, x, y));
            off += (0..4).map(|c| (a[c] - b[c]).abs()).sum::<f32>();
            drawn += a[3].max(b[3]);
        }
        off / drawn.max(1.)
    };
    if size(p).min(size(q)) < DRAWN || ((p[2] - q[2]).abs() < 4. && (p[3] - q[3]).abs() < 4.) {
        return (mid, unlike(mid));
    }
    let (dx, dy) = ([mid.0, q[0] - p[0], q[0] + q[2] - p[0] - p[2]], [mid.1, q[1] - p[1], q[1] + q[3] - p[1] - p[3]]);
    let best = dx.iter().flat_map(|x| dy.map(|y| (unlike((*x, y)), (*x, y)))).min_by(|a, b| a.0.total_cmp(&b.0));
    let own = unlike(mid);
    best.filter(|b| b.0 < own * 0.85).map_or((mid, own), |b| (b.1, b.0))
}

/// What goes on after each frame of `s`, the last going on into the first.
pub fn of(s: &Sprite) -> Vec<Between> {
    let n = s.frames.len();
    if n < 2 {
        return Vec::new();
    }
    let mut seen: Vec<Option<Option<Vec<Box4>>>> = (0..n).map(|_| None).collect();
    let mut went: Vec<Option<(f32, f32)>> = Vec::new();
    let mut all: Vec<Between> = (0..n)
        .map(|i| {
            let j = (i + 1) % n;
            if over(s, i, j) >= LIES_OVER {
                went.clear();
                return Between::Whole(None);
            }
            for k in [i, j] {
                if seen[k].is_none() {
                    seen[k] = Some(things(s, k));
                }
            }
            let (Some(Some(a)), Some(Some(b))) = (&seen[i], &seen[j]) else {
                went.clear();
                return Between::Whole(None);
            };
            let to = follow(a, b, &went);
            let shown = |b: Box4| s.fps >= QUICK && size(b) >= SEEN;
            let mut list: Vec<Thing> = a
                .iter()
                .zip(&to)
                .map(|(p, q)| match q.map(|q| b[q]) {
                    Some(q) => {
                        let (way, unlike) = way_over(s, (i, *p), (j, q));
                        (Some(*p), Some(q), way, unlike > TWO && shown(*p))
                    }
                    None => (Some(*p), None, (0., 0.), shown(*p)),
                })
                .collect();
            list.extend(b.iter().enumerate().filter(|(j, _)| !to.contains(&Some(*j))).map(|(_, q)| (None, Some(*q), (0., 0.), shown(*q))));
            // (By the next frame's own order, for the step after this one.)
            went = vec![None; b.len()];
            for (p, q) in a.iter().zip(&to) {
                if let Some(q) = q {
                    let ((ax, ay), (bx, by)) = (middle(*p), middle(b[*q]));
                    went[*q] = Some((bx - ax, by - ay));
                }
            }
            Between::Things(list)
        })
        .collect();
    // (Looked for by a few threads: it is most of the work of reading a pack.)
    let wide = all.len().div_ceil(4);
    crate::threads::scope(|scope| {
        for (k, some) in all.chunks_mut(wide).enumerate() {
            scope.spawn(move || {
                for (i, b) in some.iter_mut().enumerate() {
                    let i = k * wide + i;
                    if let Between::Whole(ways) = b {
                        *ways = follow_bits(s, i, (i + 1) % n);
                    }
                }
            });
        }
    });
    all
}

/// The ways between each two frames of `list`, both to and fro; those not worth following are left out.
pub fn pairs(s: &Sprite, list: &[(usize, usize)]) -> std::collections::HashMap<(usize, usize), (Box4, Flow)> {
    let found: Vec<_> = crate::threads::scope(|scope| {
        let some: Vec<_> = list
            .chunks(list.len().div_ceil(4).max(1))
            .map(|some| scope.spawn(move || some.iter().filter_map(|&(i, j)| Some(((i, j), follow_bits(s, i, j)?))).collect::<Vec<_>>()))
            .collect();
        some.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    });
    let mut all = std::collections::HashMap::new();
    for ((i, j), (b, flow)) in found {
        let back = Flow { ways: flow.ways.iter().map(|w| [-w[0], -w[1]]).collect(), ..flow.clone() };
        all.insert((j, i), (b, back));
        all.insert((i, j), (b, flow));
    }
    all
}

/// The ways the bits of frame `i` go to be frame `j`, over the box both lie in.
fn follow_bits(s: &Sprite, i: usize, j: usize) -> Option<(Box4, Flow)> {
    let (a, b) = (&s.frames[i], &s.frames[j]);
    if a.w == 0 || b.w == 0 {
        return None;
    }
    let (x0, y0) = (a.x.min(b.x), a.y.min(b.y));
    let (w, h) = ((a.x + a.w).max(b.x + b.w) - x0, (a.y + a.h).max(b.y + b.h) - y0);
    let on = [x0, y0, w, h];
    Some(([x0 as f32, y0 as f32, w as f32, h as f32], flow::between(&plane((s, i, false), on), &plane((s, j, false), on))?))
}

/// A frame as it is seen: its strip, which one, and mirrored or not.
pub(crate) type Seen<'a> = (&'a Sprite, usize, bool);

/// How far from the left a frame's drawing lies, as it is seen.
fn left((s, i, flip): Seen) -> u32 {
    let c = &s.frames[i];
    if flip { s.fw - c.x - c.w } else { c.x }
}

/// How light each pixel of the box `on` (left, top, width, height) is, and that something is drawn there at all.
fn plane(seen: Seen, on: [u32; 4]) -> Plane {
    plane_off(seen, on.map(|v| v as i32), [0, 0])
}

/// As `plane`, the frame lying `off` further on.
fn plane_off(seen: Seen, on: [i32; 4], off: [i32; 2]) -> Plane {
    let ((s, i, flip), [x0, y0, w, h]) = (seen, on);
    let (w, h) = (w as u32, h as u32);
    let c = &s.frames[i];
    let (x, y) = ((left(seen) as i32 + off[0] - x0) as u32, (c.y as i32 + off[1] - y0) as u32);
    let own = c.open();
    let mut px = vec![0u8; (w * h) as usize];
    for cy in 0..c.h {
        for cx in 0..c.w {
            let k = (cy * c.w + cx) as usize;
            let p = if s.palette.is_empty() { [own[k * 4], own[k * 4 + 1], own[k * 4 + 2], own[k * 4 + 3]] } else { s.palette[own[k] as usize] };
            let light = (p[0] as u32 * 11 + p[1] as u32 * 59 + p[2] as u32 * 30) / 100;
            let to = x + if flip { c.w - 1 - cx } else { cx };
            px[((y + cy) * w + to) as usize] = ((light * 3 + 255 * 2) * p[3] as u32 / (255 * 5)) as u8;
        }
    }
    Plane { w: w as usize, h: h as usize, pad: 0, px }
}

/// What is left between two frames in a place this many pixels wide says whether they can be mixed there.
const PLACE: usize = 12;
/// At most this much left there (0 to 255, a pixel) is a line getting softer; more is a thing seen twice: an eye open and
/// shut at once, a paw in two places.
const SOFT: f32 = 12.;
/// Up to this much left all over (a pixel drawn) every bit goes its own way; from so much on, nearly all of them as one.
const ALIKE: f32 = 9.;
const UNLIKE: f32 = 15.;
/// How much of its own way a bit then keeps.
const OWN: f32 = 0.3;

/// How one frame of a drawing with thin lines goes on into another: each bit along its way, and whether the two are mixed
/// meanwhile or the one is shown up to the middle and the other from there on.
pub(crate) struct Pass {
    pub ways: Option<(Box4, Flow)>,
    pub mixed: bool,
}

impl Pass {
    /// `along` of the way: how much of the second is mixed in, and how many times as long the ways are for it (see
    /// `Sprite::pour`).
    pub fn at(&self, along: f32) -> (f32, f32) {
        const NEXT_TO_NOTHING: f32 = 1. / 1024.;
        match self.mixed {
            true => (along, 1.),
            false if along < 0.5 => (NEXT_TO_NOTHING, along / NEXT_TO_NOTHING),
            false => (1. - NEXT_TO_NOTHING, (1. - along) / NEXT_TO_NOTHING),
        }
    }
}

/// The way from `a` into `b`, both frames as large and as they are seen.
pub(crate) fn pass(a: Seen, b: Seen) -> Pass {
    pass_off(a, b, [0, 0])
}

/// The way from `a` into `b`, a frame of another strip whose corner lies `off` from `a`'s, in the pixels both are drawn
/// in. Two that have no way are mixed as they are.
pub(super) fn onto(a: Seen, b: Seen, off: [i32; 2]) -> Pass {
    let how = pass_off(a, b, off);
    if how.ways.is_none() { Pass { ways: None, mixed: true } } else { how }
}

fn pass_off(a: Seen, b: Seen, off: [i32; 2]) -> Pass {
    let (p, q) = (&a.0.frames[a.1], &b.0.frames[b.1]);
    if p.w == 0 || q.w == 0 {
        return Pass { ways: None, mixed: false };
    }
    let (ax, ay, bx, by) = (left(a) as i32, p.y as i32, left(b) as i32 + off[0], q.y as i32 + off[1]);
    let (x0, y0) = (ax.min(bx), ay.min(by));
    let on = [x0, y0, (ax + p.w as i32).max(bx + q.w as i32) - x0, (ay + p.h as i32).max(by + q.h as i32) - y0];
    let (from, to) = (plane_off(a, on, [0, 0]), plane_off(b, on, off));
    let mut flow = flow::close(&from, &to);
    let (mut all, mut most) = left_between(&from, &to, flow.as_ref());
    if let Some(f) = flow.as_mut().filter(|_| all > ALIKE) {
        *f = f.calm(&from, &to, 1. - (1. - OWN) * ((all - ALIKE) / (UNLIKE - ALIKE)).min(1.));
        (all, most) = left_between(&from, &to, Some(f));
    }
    Pass { ways: flow.map(|f| (on.map(|v| v as f32), f)), mixed: most <= SOFT && all <= ALIKE }
}

/// What is left between two frames half way along their ways: for a pixel drawn, and in the place where it is most.
fn left_between(a: &Plane, b: &Plane, flow: Option<&Flow>) -> (f32, f32) {
    let (w, h, half) = (a.w, a.h, PLACE / 2);
    let (cols, rows) = (w.div_ceil(half), h.div_ceil(half));
    let (mut left, mut drawn) = (vec![0f32; cols * rows], 0f32);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32, y as f32);
            let way = flow.map_or([0.; 2], |f| f.at(fx / (w - 1).max(1) as f32, fy / (h - 1).max(1) as f32));
            let (p, q) = (a.between(fx - way[0] / 2., fy - way[1] / 2.), b.between(fx + way[0] / 2., fy + way[1] / 2.));
            left[y / half * cols + x / half] += (p - q).abs();
            drawn += if p.max(q) > 60. { 1. } else { 0. };
        }
    }
    let at = |x: usize, y: usize| if x < cols && y < rows { left[y * cols + x] } else { 0. };
    let most = (0..cols * rows).map(|k| (k % cols, k / cols)).map(|(x, y)| at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1)).fold(0., f32::max);
    (left.iter().sum::<f32>() / drawn.max(1.), most / (PLACE * PLACE) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames of 200 × 100, a square `size` wide at each place of `at`.
    fn strip(at: &[&[(u32, u32)]], size: u32) -> Sprite {
        let (w, h) = (200, 100);
        let mut png = image::RgbaImage::new(w * at.len() as u32, h);
        for (i, places) in at.iter().enumerate() {
            for (x, y) in *places {
                for dy in 0..size {
                    for dx in 0..size {
                        png.put_pixel(i as u32 * w + x + dx, y + dy, image::Rgba([255, 200, 90, 255]));
                    }
                }
            }
        }
        Sprite::mixed(&png, at.len() as u32, 1, 0., 8.)
    }

    #[test]
    fn what_stays_is_mixed_whole() {
        let s = strip(&[&[(20, 20)], &[(22, 20)]], 40);
        assert!(of(&s).iter().all(|b| matches!(b, Between::Whole(_))));
    }

    #[test]
    fn what_flies_is_followed() {
        // Two that go right by 24 together, closer to each other's old places than to their own.
        let s = strip(&[&[(0, 40), (32, 40)], &[(24, 40), (56, 40)], &[(48, 40), (80, 40)]], 8);
        let Between::Things(list) = &of(&s)[1] else { panic!("mixed whole") };
        let mut ways: Vec<f32> = list.iter().filter_map(|(a, b, ..)| Some(b.as_ref()?[0] - a.as_ref()?[0])).collect();
        ways.sort_by(f32::total_cmp);
        assert_eq!(ways, [24., 24.]);
    }

    #[test]
    fn a_snowflake_goes_its_own_small_way() {
        // Flakes of two pixels, 1 to the right and 3 down a frame, wherever they lie in the squares.
        let at = |k: u32| (0..9).map(|i| (10 + i * 19 + k, 5 + i * 9 + k * 3)).collect::<Vec<_>>();
        let (a, b, c) = (at(0), at(1), at(2));
        let s = strip(&[&a, &b, &c], 2);
        for i in 0..2 {
            let Between::Things(list) = &of(&s)[i] else { panic!("mixed whole") };
            assert_eq!(list.len(), 9);
            assert!(list.iter().all(|t| (t.2.0 - 1.).abs() < 0.1 && (t.2.1 - 3.).abs() < 0.1), "{:?}", list.iter().map(|t| t.2).collect::<Vec<_>>());
        }
    }

    #[test]
    fn what_comes_up_is_laid_head_on_head() {
        // A bright head on a dark body, coming up from behind something: 50 of it seen, then all 90 and 40 to the left.
        let mut png = image::RgbaImage::new(400, 100);
        for (i, left, top) in [(0, 100, 50), (1, 40, 10)] {
            for (x, y) in (0..50).flat_map(|x| (0..100 - top).map(move |y| (x, y))) {
                let c = if y < 30 { [255, 200, 90, 255] } else { [40, 20, 60, 255] };
                png.put_pixel(i * 200 + left + x, top + y, image::Rgba(c));
            }
        }
        let s = Sprite::mixed(&png, 2, 1, 0., 8.);
        let Between::Things(list) = &of(&s)[0] else { panic!("mixed whole") };
        assert_eq!((list.len(), list[0].2), (1, (-60., -40.)));
    }

    #[test]
    fn a_file_a_frame_is_followed() {
        // (The second drawn 10 to the right in its own file, which lies 5 further down.)
        let (a, b) = (strip(&[&[(40, 30)]], 30), strip(&[&[(50, 30)]], 30));
        assert_eq!(gone(&a, &b, (0., 5.)), Some(10.));
        assert_eq!(gone(&a, &strip(&[&[(50, 30)]], 8), (0., 5.)), None);
    }

    #[test]
    fn what_comes_and_goes_has_one_place() {
        let s = strip(&[&[(10, 10)], &[(180, 80)]], 8);
        let Between::Things(list) = &of(&s)[0] else { panic!("mixed whole") };
        assert_eq!(list.iter().filter(|(a, b, ..)| a.is_some() && b.is_some()).count(), 0);
        assert_eq!(list.len(), 2);
    }
}
