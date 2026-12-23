//! How an effect's layers take over from each other. A creature that does several things is a strip for each, one layer
//! after another in the same place; drawn as they are, the last pose of one is gone and the first of the next is there
//! from one frame of the screen to the next. Here each layer's turns are found (from when to when it shows), which layer
//! takes over at the end of each, and the way from the one's last frame into the other's first, as `between` finds it
//! for two frames of a strip. What nothing takes over from comes and goes softly, unless its strip or its size does that.
use std::{collections::HashMap, sync::Arc};

use super::{BANNER_WIDE, Layer, Sprite, along, between};

/// Two layers meet when the one starts this soon after the other's end (seconds).
const MEETS: f32 = 0.021;
/// A size going from nothing to something in less than this is a layer switched on, not one growing.
const SWITCHED: f32 = 0.04;
/// The longest and the shortest a way from one layer into the next takes.
const LONGEST: f32 = 0.25;
const SHORTEST: f32 = 0.1;
/// How long what has no way takes to come or go (a quarter of its turn at most).
const SOFT: f32 = 0.4;
/// How much of the two must lie over each other for the one to take over from the other.
const SAME_PLACE: f32 = 0.3;
/// Two pictures this much alike pass for one.
const LOOKS_SAME: f32 = 0.6;
/// More of the box than this is a piece of the scene, not a creature in it.
const LARGE: f32 = 0.2;

/// One stretch a layer shows for, on its own clock (`Layer::late` taken off, a turn's start for one that takes turns).
pub(super) struct Turn {
    pub from: f32,
    /// Its end: when what takes over from it starts, where something does (a few thousandths of a second lie between the
    /// two in the files, which a fast screen shows as a blink).
    pub to: f32,
    /// The last moment it is itself seen, and its frame then.
    pub still: f32,
    pub last: usize,
    pub next: Option<Next>,
    pub soft_in: f32,
    pub soft_out: f32,
    /// It goes by ducking behind what stands before it, not by fading (`Layer::dives`).
    dives: bool,
}

/// What takes over at the end of a turn: which layer, at what time on its own clock, and its frame then.
pub(super) struct Next {
    pub layer: usize,
    pub at: f32,
    pub frame: usize,
    /// How long before the end the way there begins.
    pub before: f32,
    pub how: Arc<between::Pass>,
}

/// How much of a coming or a going that takes `whole` is done `gone` into it, slowly at both ends (all, when it takes no
/// time).
fn part(gone: f32, whole: f32) -> f32 {
    let u = if whole > 0. { (gone / whole).clamp(0., 1.) } else { 1. };
    u * u * (3. - 2. * u)
}

impl Turn {
    /// How much of it shows at `at`, for its coming and its going.
    pub fn shows(&self, at: f32) -> f32 {
        part(at - self.from, self.soft_in) * if self.dives { 1. } else { part(self.to - at, self.soft_out) }
    }

    /// How far down behind what stands before it one that dives has gone at `at`: 0 to 1.
    pub fn down(&self, at: f32) -> f32 {
        if self.dives { 1. - part(self.to - at, self.soft_out) } else { 0. }
    }
}

fn frame(sp: &Sprite, at: f32) -> usize {
    (at * sp.fps).max(0.) as usize % sp.frames.len()
}

/// Where a keyed layer's picture stands at `at` in a box `w` by `h`: its middle, and how tall it is.
pub(super) fn place(l: &Layer, keys: &[[f32; 5]], sp: &Sprite, scene: bool, at: f32, w: f32, h: f32) -> (f32, f32, f32) {
    let last = keys.last().map_or(0., |k| k[0]).max(0.001);
    // (A walker moves on its drawn frames: between two of them its planted foot would slide.)
    let at = if l.pace.is_some() { (at * sp.fps).floor() / sp.fps } else { at };
    let k = if l.key_loop { at % last } else { at.min(last) };
    let lerp = |i: usize| along(keys, k, i);
    // (A fill covers the box: its height is the box's, or more when the box is wider than the sprite.)
    let cover = (1f32).max(w / h * sp.fh as f32 / sp.fw as f32);
    let share = if l.fill { cover } else { l.size.map_or(sp.nat_h, |s| s[0]) } * lerp(3);
    let x = match l.pace {
        Some(from) => from * w + (lerp(1) - from) * BANNER_WIDE * h,
        None if scene && !l.fill => 0.5 * w + (lerp(1) - 0.5) * BANNER_WIDE * h,
        None => lerp(1) * w,
    };
    (x, lerp(2) * h, share * h)
}

/// A turn before what follows it is known: whether it is switched on, and off.
struct Bare {
    from: f32,
    to: f32,
    hard_in: bool,
    hard_out: bool,
}

/// Whether a layer is put away at this key: no size to speak of, or far out of the box (each effect's file has its own
/// way of it).
fn away(k: &[f32; 5]) -> bool {
    k[3] <= 0.02 || !(-1.9..=2.4).contains(&k[2]) || !(-2.5..=3.5).contains(&k[1])
}

/// When `l` shows. `end`: when the layers it is among stop playing; none for those that go on for ever.
fn shown(l: &Layer, end: Option<f32>) -> Vec<Bare> {
    let Some(keys) = &l.keys else { return Vec::new() };
    if l.key_loop {
        // (Always there, or seen by turns while it goes round.)
        return match l.seen {
            Some([from, to, round]) if to - from < round - MEETS => vec![Bare { from: 0., to: to - from, hard_in: true, hard_out: true }],
            _ => Vec::new(),
        };
    }
    let end = match l.seen {
        Some([from, to, _]) => Some(to - from),
        None => end.map(|e| e - l.late),
    };
    let start = if l.seen.is_some() { 0. } else { -l.late };
    let mut all = Vec::new();
    let mut open = (!away(&keys[0])).then_some((start, true));
    for k in keys.windows(2) {
        let quick = k[1][0] - k[0][0] < SWITCHED;
        if away(&k[0]) && !away(&k[1]) {
            open = Some(if quick { (k[1][0], true) } else { (k[0][0], false) });
        } else if !away(&k[0]) && away(&k[1]) {
            if let Some((from, hard_in)) = open.take() {
                all.push(Bare { from, to: if quick { k[0][0] } else { k[1][0] }, hard_in, hard_out: quick });
            }
        }
    }
    if let (Some((from, hard_in)), Some(to)) = (open, end) {
        all.push(Bare { from, to, hard_in, hard_out: true });
    }
    let end = end.unwrap_or(f32::MAX);
    all.retain_mut(|t| {
        t.hard_out |= t.to > end;
        t.to = t.to.min(end);
        t.to - t.from > 0.01
    });
    all
}

/// The box what is drawn of a frame lies in: left, top, right, bottom.
fn lies(sp: &Sprite, i: usize, flip: bool, (cx, cy, dh): (f32, f32, f32)) -> Option<[f32; 4]> {
    let c = &sp.frames[i];
    let own = sp.scale as f32;
    let k = dh / sp.fh as f32 * own;
    let left = if flip { sp.fw as f32 / own - (c.x + c.w) as f32 } else { c.x as f32 };
    let (x, y) = (cx - sp.fw as f32 / own * k / 2. + left * k, cy - dh / 2. + c.y as f32 * k);
    (c.w > 0 && dh > 0.).then_some([x, y, x + c.w as f32 * k, y + c.h as f32 * k])
}

/// How much of two boxes lies over each other: 0 to 1.
fn over(a: [f32; 4], b: [f32; 4]) -> f32 {
    let size = |b: [f32; 4]| (b[2] - b[0]).max(0.) * (b[3] - b[1]).max(0.);
    let both = size([a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]);
    both / (size(a) + size(b) - both).max(1e-6)
}

/// A frame of a strip as it is drawn: which, whether mirrored, and where (`place`).
type Drawn<'a> = (&'a Sprite, usize, bool, (f32, f32, f32));

/// How alike what is drawn of two frames is where they lie, by a grid of spots over `on`: 0 to 1.
fn alike(a: Drawn, b: Drawn, on: [f32; 4]) -> f32 {
    const SPOTS: usize = 32;
    let spot = |&(s, i, flip, (cx, cy, dh)): &Drawn, x: f32, y: f32| -> [f32; 4] {
        let (c, k) = (&s.frames[i], dh / s.fh as f32);
        let (u, v) = ((x - cx) / k + s.fw as f32 / 2., (y - cy) / k + s.fh as f32 / 2.);
        let u = if flip { s.fw as f32 - u } else { u };
        let (u, v) = (u.floor() as i32 - c.x as i32, v.floor() as i32 - c.y as i32);
        if u < 0 || v < 0 || u >= c.w as i32 || v >= c.h as i32 {
            return [0.; 4];
        }
        let n = v as usize * c.w as usize + u as usize;
        let p = if s.palette.is_empty() { [c.px[n * 4], c.px[n * 4 + 1], c.px[n * 4 + 2], c.px[n * 4 + 3]] } else { s.palette[c.px[n] as usize] };
        let al = p[3] as f32 / 255.;
        [p[0] as f32 / 255. * al, p[1] as f32 / 255. * al, p[2] as f32 / 255. * al, al]
    };
    let (mut off, mut drawn) = (0., 0.);
    for n in 0..SPOTS * SPOTS {
        let part = |from: f32, to: f32, n: usize| from + (to - from) * (n as f32 + 0.5) / SPOTS as f32;
        let (x, y) = (part(on[0], on[2], n % SPOTS), part(on[1], on[3], n / SPOTS));
        let (p, q) = (spot(&a, x, y), spot(&b, x, y));
        off += (0..4).map(|c| (p[c] - q[c]).abs()).sum::<f32>();
        drawn += p[3].max(q[3]);
    }
    (1. - off / (drawn * 4.).max(1e-3)).clamp(0., 1.)
}

/// Finds the turns of `layers`. `end`: when they stop playing (none: never).
pub(super) fn find(layers: &mut [Layer], sprites: &HashMap<String, Sprite>, scene: bool, end: Option<f32>) {
    let (w, h) = (BANNER_WIDE, 1.);
    let bare: Vec<Vec<Bare>> = layers.iter().map(|l| if sprites.contains_key(&l.sprite) { shown(l, end) } else { Vec::new() }).collect();
    let at = |l: &Layer, sp: &Sprite, t: f32| place(l, l.keys.as_deref().unwrap_or(&[[0., 0.5, 0.5, 1., 0.]]), sp, scene, t, w, h);
    // When on the effect's clock a time of a layer's own is; those that take turns, within their round.
    let clock = |l: &Layer, t: f32| match l.seen {
        Some([from, _, round]) => ((from + t + l.late).rem_euclid(round), round),
        None => (t + l.late, 0.),
    };
    let (mut starts, mut ends) = (Vec::new(), Vec::new());
    for (i, turns) in bare.iter().enumerate() {
        let l = &layers[i];
        let Some(sp) = sprites.get(&l.sprite) else { continue };
        for (n, t) in turns.iter().enumerate() {
            let (first, last) = (frame(sp, t.from + l.ahead + 0.002), frame(sp, t.to + l.ahead - 0.002));
            if let Some(b) = lies(sp, first, l.flip, at(l, sp, t.from + 0.002)).filter(|_| t.hard_in) {
                starts.push((i, n, clock(l, t.from), b, first));
            }
            if let Some(b) = lies(sp, last, l.flip, at(l, sp, t.to - 0.002)).filter(|_| t.hard_out) {
                ends.push((i, n, clock(l, t.to), b, last));
            }
        }
    }
    let mut pairs = Vec::new();
    for (p, a) in ends.iter().enumerate() {
        for (q, b) in starts.iter().enumerate() {
            let ((ta, ra), (tb, rb)) = (a.2, b.2);
            let off = (tb - ta).abs();
            let off = if ra > 0. { off.min(ra - off) } else { off };
            let (la, lb) = (&layers[a.0], &layers[b.0]);
            let (sa, sb) = (&sprites[&la.sprite], &sprites[&lb.sprite]);
            if off > MEETS || (ra - rb).abs() > 0.001 || (la.z - lb.z).abs() > 3 || sa.scale != 1 || sb.scale != 1 {
                continue;
            }
            let share = over(a.3, b.3);
            if share >= SAME_PLACE {
                // (Of several in one place, the one that looks like it: a disc goes into the disc, not into the light round it.)
                let on = [a.3[0].min(b.3[0]), a.3[1].min(b.3[1]), a.3[2].max(b.3[2]), a.3[3].max(b.3[3])];
                let was = (sa, a.4, la.flip, at(la, sa, bare[a.0][a.1].to - 0.002));
                let comes = (sb, b.4, lb.flip, at(lb, sb, bare[b.0][b.1].from + 0.002));
                pairs.push((share + 2. * alike(was, comes, on) - (la.z - lb.z).abs() as f32 * 0.05, p, q));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut turns: Vec<Vec<Turn>> = bare
        .iter()
        .enumerate()
        .map(|(i, all)| {
            let l = &layers[i];
            all.iter()
                .map(|t| {
                    let soft = SOFT.min((t.to - t.from) / 4.);
                    // (A strip that starts small, or ends so, comes and goes by itself.)
                    let whole = |at: f32| {
                        let sp = &sprites[&l.sprite];
                        let size = |c: &super::Cel| c.w * c.h;
                        size(&sp.frames[frame(sp, at + l.ahead)]) as f32 >= 0.35 * sp.frames.iter().map(size).max().unwrap_or(1) as f32
                    };
                    // (So does what slides in from out of sight, or out of it.)
                    let unseen = |edge: f32| {
                        let sp = &sprites[&l.sprite];
                        lies(sp, frame(sp, edge + l.ahead), l.flip, at(l, sp, edge)).is_none_or(|b| b[2] <= 0. || b[0] >= w || b[3] <= 0. || b[1] >= h)
                    };
                    let soft_in = if t.hard_in && whole(t.from + 0.002) && !unseen(t.from + 0.002) { soft } else { 0. };
                    let soft_out = if t.hard_out && whole(t.to - 0.002) && !unseen(t.to - 0.002) { soft } else { 0. };
                    let still = t.to - 0.002;
                    Turn { from: t.from, to: t.to, still, last: frame(&sprites[&l.sprite], still + l.ahead), next: None, soft_in, soft_out, dives: l.dives }
                })
                .collect()
        })
        .collect();
    // (What changes places with something is there at once, whichever of them the way leads to: a disc that comes with the
    // light behind it hides that light from the start.)
    for &(_, p, q) in &pairs {
        turns[ends[p].0][ends[p].1].soft_out = 0.;
        turns[starts[q].0][starts[q].1].soft_in = 0.;
    }
    // (Nor does what looks like something that shows there already, before it comes or after it goes: the change isn't seen.)
    let lies_there = |i: usize, t: f32, own: Drawn, b: [f32; 4]| {
        layers.iter().enumerate().any(|(j, l)| {
            let Some(sp) = sprites.get(&l.sprite).filter(|s| j != i && s.scale == 1) else { return false };
            let t = match l.seen {
                Some([from, _, round]) => (t - l.late - from).rem_euclid(round),
                None => t - l.late,
            };
            if own.0.scale != 1 || !bare[j].iter().any(|u| t >= u.from && t < u.to) {
                return false;
            }
            let (f, p) = (frame(sp, t + l.ahead), at(l, sp, t));
            lies(sp, f, l.flip, p).is_some_and(|c| {
                over(b, c) >= SAME_PLACE && alike(own, (sp, f, l.flip, p), [b[0].min(c[0]), b[1].min(c[1]), b[2].max(c[2]), b[3].max(c[3])]) >= LOOKS_SAME
            })
        })
    };
    for (all, side) in [(&starts, 0.002), (&ends, -0.002)] {
        for &(i, n, (t, _), b, f) in all {
            let (l, turn) = (&layers[i], &mut turns[i][n]);
            let (own, soft) = if side > 0. { (turn.from, &mut turn.soft_in) } else { (turn.to, &mut turn.soft_out) };
            let sp = &sprites[&l.sprite];
            if *soft > 0. && lies_there(i, t - side * 4., (sp, f, l.flip, at(l, sp, own + side)), b) {
                *soft = 0.;
            }
        }
    }
    // The ways, each looked for once: a row of tiles changes from one strip into another in the same way all along.
    let (mut left, mut taken) = (vec![false; ends.len()], vec![false; starts.len()]);
    let mut jobs: Vec<(String, usize, bool, String, usize, bool, [i32; 2], bool, bool)> = Vec::new();
    let mut linked = Vec::new();
    for (_, p, q) in pairs {
        if left[p] || taken[q] {
            continue;
        }
        (left[p], taken[q]) = (true, true);
        let (a, b) = (&ends[p], &starts[q]);
        let (la, lb) = (&layers[a.0], &layers[b.0]);
        let (sa, sb) = (&sprites[&la.sprite], &sprites[&lb.sprite]);
        let (ta, tb) = (bare[a.0][a.1].to, bare[b.0][b.1].from);
        let ((ax, ay, ah), (bx, by, bh)) = (at(la, sa, ta - 0.002), at(lb, sb, tb + 0.002));
        let (ka, kb) = (ah / sa.fh as f32, bh / sb.fh as f32);
        let corner = |x: f32, y: f32, dh: f32, s: &Sprite, k: f32| (x - s.fw as f32 * k / 2., y - dh / 2.);
        let ((alx, aly), (blx, bly)) = (corner(ax, ay, ah, sa, ka), corner(bx, by, bh, sb, kb));
        let same_size = (kb / ka - 1.).abs() < 0.04;
        // (A bank of cloud, a hillside: one goes into the other, however they differ.)
        let large = (a.3[2] - a.3[0]).min(w) * (a.3[3] - a.3[1]).min(h) > LARGE * w * h;
        let job = (la.sprite.clone(), a.4, la.flip, lb.sprite.clone(), b.4, lb.flip, [((blx - alx) / ka).round() as i32, ((bly - aly) / ka).round() as i32], same_size, large);
        let n = jobs.iter().position(|j| *j == job).unwrap_or_else(|| {
            jobs.push(job);
            jobs.len() - 1
        });
        // (As long as the last pose is drawn for; the next one's when it is a single picture.)
        let len = ta - bare[a.0][a.1].from;
        let fps = if sa.frames.len() > 1 { sa.fps } else { sb.fps };
        let before = (1. / fps).clamp(SHORTEST, LONGEST).min(len * 0.5);
        let mut apart = b.2.0 - a.2.0;
        if a.2.1 > 0. {
            apart -= (apart / a.2.1).round() * a.2.1;
        }
        linked.push((a.0, a.1, b.0, (tb + 0.002, apart), b.4, before, n));
    }
    let wide = jobs.len().div_ceil(4).max(1);
    let found: Vec<Arc<between::Pass>> = crate::threads::scope(|scope| {
        let some: Vec<_> = jobs
            .chunks(wide)
            .map(|some| {
                scope.spawn(move || {
                    some.iter()
                        .map(|(a, i, fa, b, j, fb, off, same, large)| {
                            let (a, b) = (&sprites[a], &sprites[b]);
                            let mut how = if *same { between::onto((a, *i, *fa), (b, *j, *fb), *off) } else { between::Pass { ways: None, mixed: true } };
                            how.mixed |= *large;
                            Arc::new(how)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        some.into_iter().flat_map(|t| t.join().unwrap_or_default()).collect()
    });
    for (i, n, j, (tb, apart), first, before, job) in linked {
        let Some(how) = found.get(job) else { continue };
        turns[i][n].next = Some(Next { layer: j, at: tb, frame: first, before, how: how.clone() });
        turns[i][n].to += apart;
    }
    for (l, t) in layers.iter_mut().zip(turns) {
        l.turns = t;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Strips of squares, each `(name, frames, left of the square)` in frames of 100 x 100.
    fn sprites(list: &[(&str, u32, u32)]) -> HashMap<String, Sprite> {
        list.iter()
            .map(|&(name, n, left)| {
                let mut png = image::RgbaImage::new(100 * n, 100);
                for (i, x, y) in (0..n).flat_map(|i| (0..40).flat_map(move |x| (0..40).map(move |y| (i, x, y)))) {
                    png.put_pixel(i * 100 + left + x, 30 + y, image::Rgba([255, 200, 90, 255]));
                }
                (name.to_string(), Sprite::mixed(&png, n, 1, 0.5, 8.))
            })
            .collect()
    }

    fn layers(list: serde_json::Value) -> Vec<Layer> {
        list.as_array().unwrap().iter().map(|v| super::super::layer(v).unwrap()).collect()
    }

    #[test]
    fn one_takes_over_from_the_other() {
        let s = sprites(&[("sit", 4, 30), ("jump", 4, 34)]);
        let mut l = layers(serde_json::json!([
            { "sprite": "sit", "size": 0.5, "seen": [0, 2, 10], "keys": [[0, 0.5, 0.5, 1, 0], [2, 0.5, 0.5, 1, 0]] },
            { "sprite": "jump", "size": 0.5, "seen": [2.01, 4, 10], "keys": [[0, 0.5, 0.5, 1, 0], [1.99, 0.5, 0.5, 1, 0]] },
        ]));
        find(&mut l, &s, false, None);
        let (sit, jump) = (&l[0].turns[0], &l[1].turns[0]);
        let next = sit.next.as_ref().expect("nothing takes over");
        assert_eq!((next.layer, next.frame), (1, 0));
        // (Its strip doesn't start over in the moment between the two, and no gap is left there.)
        assert_eq!(sit.last, 3);
        assert!((sit.to - 2.01).abs() < 0.001 && sit.still < 2.);
        // (Neither fades where they change places; what nothing follows goes softly.)
        assert_eq!((sit.soft_out, jump.soft_in), (0., 0.));
        assert!(jump.next.is_none() && jump.soft_out > 0. && sit.soft_in > 0.);
        assert!(jump.shows(jump.to - 0.01) < 0.01 && jump.shows(1.) == 1.);
    }

    #[test]
    fn what_is_elsewhere_takes_nothing_over() {
        let s = sprites(&[("sit", 4, 30), ("jump", 4, 30)]);
        let mut l = layers(serde_json::json!([
            { "sprite": "sit", "size": 0.5, "seen": [0, 2, 10], "keys": [[0, 0.2, 0.5, 1, 0]] },
            { "sprite": "jump", "size": 0.5, "seen": [2, 4, 10], "keys": [[0, 0.8, 0.5, 1, 0]] },
        ]));
        find(&mut l, &s, false, None);
        assert!(l.iter().all(|l| l.turns[0].next.is_none()));
    }

    #[test]
    fn one_that_dives_goes_down_whole() {
        let s = sprites(&[("puff", 4, 30)]);
        let mut l = layers(serde_json::json!([{ "sprite": "puff", "size": 0.5, "seen": [0, 2, 10], "keys": [[0, 0.5, 0.5, 1, 0]] }]));
        l[0].dives = true;
        find(&mut l, &s, false, None);
        let t = &l[0].turns[0];
        assert_eq!((t.shows(t.to), t.down(1.), t.down(t.to)), (1., 0., 1.));
    }

    #[test]
    fn put_away_by_size_or_out_of_the_box() {
        assert!(away(&[0., 0.5, 0.5, 0., 0.]) && away(&[0., 0.5, 3., 1., 0.]) && away(&[0., 6., 0.5, 1., 0.]));
        assert!(!away(&[0., 0.5, 1.1, 1., 0.]));
    }
}
