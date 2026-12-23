//! Where an effect is cut: something large that is there in one frame and gone in the next, or jumps, or a strip whose
//! last frame doesn't lead back to its first. Each effect is played through the app's own `paint`, into small pictures.
//!
//! By hand: `BLOXKEEP_PACKS=<folder> BLOXKEEP_CUTS=<file> cargo test … cuts -- --ignored` (BLOXKEEP_CUTS_PART=1/4: a
//! quarter of them, to run four at once).

use super::*;
use std::fmt::Write as _;

/// One sprite asked for at one moment.
#[derive(Clone)]
pub(super) struct Put {
    sprite: *const Sprite,
    frame: usize,
    along: f32,
    flip: bool,
    c: (f32, f32),
    dh: f32,
    alpha: f32,
}

thread_local! {
    pub(super) static PUTS: RefCell<Option<Vec<Put>>> = const { RefCell::new(None) };
}

/// Notes a sprite instead of drawing it, while effects are looked through.
pub(super) fn note(sp: &Sprite, frame: usize, along: Option<f32>, flip: bool, c: (f32, f32), dh: f32, alpha: f32) -> bool {
    PUTS.with(|p| {
        p.borrow_mut().as_mut().is_some_and(|p| {
            p.push(Put { sprite: sp, frame, along: along.unwrap_or(0.), flip, c, dh, alpha });
            true
        })
    })
}

/// Notes the two of a way from one layer into the next: mixed, or (carried along their ways) the nearer of them.
pub(super) fn note_both(a: between::Seen, (ca, ha): ((f32, f32), f32), b: between::Seen, (cb, hb): ((f32, f32), f32), how: &between::Pass, along: f32, alpha: f32) -> bool {
    let share = if how.mixed || std::env::var_os("BLOXKEEP_CUTS_SOFT").is_some() { along } else if along < 0.5 { 0. } else { 1. };
    note(a.0, a.1, None, a.2, ca, ha, alpha * (1. - share)) && note(b.0, b.1, None, b.2, cb, hb, alpha * share)
}

/// (How a frame goes on into the next isn't worked out then: a plain mix stands for it.)
pub(super) fn looking() -> bool {
    PUTS.with(|p| p.borrow().is_some())
}

const W: usize = 324;
const H: usize = 72;
const FPS: f32 = 30.;

/// Lays `put` over the picture (its colours times their alpha); how much of the box it covers.
fn lay(put: &Put, over: &mut [[f32; 4]]) {
    if put.dh < 0.5 || put.alpha <= 0. {
        return;
    }
    // SAFETY: the effect the sprite belongs to outlives the frame being made.
    let sp = unsafe { &*put.sprite };
    let k = put.dh / sp.fh as f32 * sp.scale as f32;
    let mut one = |frame: usize, share: f32| {
        let cel = &sp.frames[frame];
        if cel.w == 0 || share <= 0. {
            return;
        }
        let fw = sp.fw as f32 / sp.scale as f32;
        let left = if put.flip { fw - (cel.x + cel.w) as f32 } else { cel.x as f32 };
        let (x0, y0) = (put.c.0 - fw * k / 2. + left * k, put.c.1 - put.dh / 2. + cel.y as f32 * k);
        let (x1, y1) = (x0 + cel.w as f32 * k, y0 + cel.h as f32 * k);
        for y in (y0.floor().max(0.) as usize)..(y1.ceil().clamp(0., H as f32) as usize) {
            let v = ((y as f32 + 0.5 - y0) / k) as i32;
            if v < 0 || v >= cel.h as i32 {
                continue;
            }
            for x in (x0.floor().max(0.) as usize)..(x1.ceil().clamp(0., W as f32) as usize) {
                let mut u = ((x as f32 + 0.5 - x0) / k) as i32;
                if u < 0 || u >= cel.w as i32 {
                    continue;
                }
                if put.flip {
                    u = cel.w as i32 - 1 - u;
                }
                let at = (v as u32 * cel.w + u as u32) as usize;
                let c = if sp.palette.is_empty() { [cel.px[at * 4], cel.px[at * 4 + 1], cel.px[at * 4 + 2], cel.px[at * 4 + 3]] } else { sp.palette[cel.px[at] as usize] };
                let a = c[3] as f32 / 255. * put.alpha * share;
                let p = &mut over[y * W + x];
                for i in 0..3 {
                    p[i] = c[i] as f32 / 255. * a + p[i] * (1. - a);
                }
                p[3] = a + p[3] * (1. - a);
            }
        }
    };
    one(put.frame, 1. - put.along * 0.999);
    if put.along > 0. {
        one((put.frame + 1) % sp.frames.len(), put.along);
    }
}

fn apart(a: &[[f32; 4]], b: &[[f32; 4]]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (0..4).map(|i| (a[i] - b[i]).abs()).sum::<f32>()).sum::<f32>() / a.len() as f32
}

#[::core::prelude::v1::test]
#[ignore = "by hand: reads every effect's pack and writes a report"]
fn cuts() {
    let (packs, out) = (std::env::var("BLOXKEEP_PACKS").unwrap(), std::env::var("BLOXKEEP_CUTS").unwrap());
    let part = std::env::var("BLOXKEEP_CUTS_PART").unwrap_or("0/1".into());
    let (part, of) = part.split_once('/').map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())).unwrap();
    let only = std::env::var("BLOXKEEP_CUTS_ONLY").ok();
    let mut cx = ::gpui::TestAppContext::single();
    let window: AnyWindowHandle = cx.add_window(|_, _| Bare).into();
    let mut report = String::new();
    for (_, f) in FX.iter().filter(|f| matches!(f.kind, Kind::Effect) && only.as_deref().is_none_or(|o| o.split(',').any(|o| o == f.id))).enumerate().filter(|(i, _)| i % of == part) {
        let Ok(pack) = std::fs::read(format!("{packs}/{}", f.pack.name)) else {
            let _ = writeln!(report, "{} | no pack {}", f.id, f.pack.name);
            continue;
        };
        PUTS.with(|p| *p.borrow_mut() = Some(Vec::new()));
        let began = Instant::now();
        let Some(Drawn::Effect(e)) = read(f.id, &pack) else { continue };
        // (What comes or goes by fading, with nothing taking its place: a creature among them wants a drawing of its going.)
        for (part, l, t) in [("intro", &e.intro), ("loop", &e.looped)].into_iter().flat_map(|(p, ls)| ls.iter().flat_map(move |l| l.turns.iter().map(move |t| (p, l, t)))) {
            for (how, soft, at) in [("comes", t.soft_in, t.from), ("goes", t.soft_out, t.to)] {
                if soft > 0. && t.next.as_ref().is_none_or(|_| how == "comes") {
                    println!("fade {} {part} {} {how} {:.2} z{}", f.id, l.sprite, at + l.late + l.seen.map_or(0., |s| s[0]), l.z);
                }
            }
        }
        let ways = e.intro.iter().chain(&e.looped).flat_map(|l| &l.turns).filter_map(|t| t.next.as_ref());
        let (links, mixed, carried) = ways.fold((0, 0, 0), |(n, m, c), w| (n + 1, m + usize::from(w.how.mixed), c + usize::from(w.how.ways.is_some())));
        let read_in = began.elapsed().as_millis();
        let round = e.play + e.rest;
        let whole = e.intro_end + if e.rest > 0. { round + 1. } else { (e.play * 2.).clamp(4., 24.) };
        let n = (whole * FPS) as usize;
        let bounds = Bounds::new(point(px(0.), px(0.)), size(px(W as f32), px(H as f32)));
        let (mut frames, mut at): (Vec<Vec<[f32; 4]>>, Vec<f32>) = (Vec::new(), Vec::new());
        for i in 0..n {
            let t = i as f32 / FPS + 0.001;
            PUTS.with(|p| p.borrow_mut().as_mut().unwrap().clear());
            cx.update_window(window, |_, w, _| paint(&e, t, 7, false, bounds, bounds, w)).unwrap();
            let puts = PUTS.with(|p| p.borrow().clone().unwrap());
            let mut pic = vec![[0f32; 4]; W * H];
            puts.iter().for_each(|p| lay(p, &mut pic));
            frames.push(pic);
            at.push(t);
        }
        // (By squares: a creature that changes is a small part of the box.)
        const SIDE: usize = 18;
        let squares = (W / SIDE) * (H / SIDE);
        let d: Vec<Vec<f32>> = frames
            .windows(2)
            .map(|w| {
                (0..squares)
                    .map(|q| {
                        let (x0, y0) = (q % (W / SIDE) * SIDE, q / (W / SIDE) * SIDE);
                        (y0..y0 + SIDE).map(|y| apart(&w[0][y * W + x0..y * W + x0 + SIDE], &w[1][y * W + x0..y * W + x0 + SIDE])).sum::<f32>() / SIDE as f32
                    })
                    .collect()
            })
            .collect();
        let mut found: Vec<(f32, usize, f32)> = Vec::new();
        for i in 0..d.len() {
            let worst = (0..squares)
                .filter_map(|q| {
                    let v = d[i][q];
                    let mut near: Vec<f32> = (i.saturating_sub(12)..(i + 13).min(d.len())).filter(|j| *j != i).map(|j| d[j][q]).collect();
                    near.sort_by(f32::total_cmp);
                    let usual = near[near.len() * 3 / 4];
                    (v > 0.25 && v > usual * 4.).then_some((v, usual))
                })
                .collect::<Vec<_>>();
            if let Some(most) = worst.iter().max_by(|a, b| a.0.total_cmp(&b.0)) {
                // (How many squares of the box: a third of it is a cut of the scene, two are a paw.)
                found.push((most.0 * (worst.len() as f32).sqrt(), i, worst.len() as f32));
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        // (A strip that runs round while it shows: its last frame against its first, beside what a step in it is.)
        let mut strips = String::new();
        let mut ran: Vec<&str> = e.looped.iter().filter(|l| e.sprites.get(&l.sprite).is_some_and(|s| s.frames.len() > 2 && if l.keys.is_none() { l.life[1] > s.frames.len() as f32 / s.fps } else if l.turns.is_empty() { true } else { l.turns.iter().any(|t| (t.from * s.fps + 0.02).floor() as usize / s.frames.len() < (t.to * s.fps - 0.02).max(0.) as usize / s.frames.len() || (t.to - t.from) * s.fps > s.frames.len() as f32) })).map(|l| l.sprite.as_str()).collect();
        ran.sort();
        ran.dedup();
        for name in ran {
            let sp = &e.sprites[name];
            let shot = |f: usize| {
                let mut pic = vec![[0f32; 4]; W * H];
                let dh = (H as f32).min(W as f32 * sp.fh as f32 / sp.fw as f32);
                lay(&Put { sprite: sp, frame: f, along: 0., flip: false, c: (W as f32 / 2., H as f32 / 2.), dh, alpha: 1. }, &mut pic);
                pic
            };
            let all: Vec<_> = (0..sp.frames.len()).map(shot).collect();
            let mut steps: Vec<f32> = all.windows(2).map(|w| apart(&w[0], &w[1])).collect();
            steps.sort_by(f32::total_cmp);
            let (mid, most, back) = (steps[steps.len() / 2], steps[steps.len() - 1], apart(&all[all.len() - 1], &all[0]));
            if back > mid * 1.8 && back > most * 1.15 && back > 0.004 {
                let _ = write!(strips, " {name}:{:.1}x", back / mid.max(0.0001));
            }
        }
        let _ = writeln!(report, "{} | links {links} mixed {mixed} carried {carried} read {read_in}ms | intro {:.2} play {:.2} rest {:.2} | {} at {}{}", f.id, e.intro_end, e.play, e.rest, found.len(),
            found.iter().take(8).map(|(v, i, u)| {
                let t = at[i + 1];
                let c = if t > e.intro_end { (t - e.intro_end) % round.max(0.01) } else { -1. };
                let step = 1.5 / FPS;
                let near = |a: f32| (t - a).abs() < step;
                let kind = if near(e.intro_end) { "INTRO-END" } else if e.rest > 0. && c >= 0. && (c < step || c > round - step) { "PLAY-END" } else if e.rest > 0. && c >= 0. && (c - e.rest).abs() < step { "PLAY-START" } else if e.rest <= 0. && c >= 0. && (c < step || round - c < step) { "LOOP" } else { "mid" };
                format!("{kind}@{t:.2}={v:.2}/{u:.0}")
            }).collect::<Vec<_>>().join(" "),
            if strips.is_empty() { String::new() } else { format!(" | strip{strips}") });
        // (The frames each side of the worst, on grey, for a look.)
        if let Ok(dir) = std::env::var("BLOXKEEP_CUTS_PICS") {
            for (k, (_, i, _)) in found.iter().take(3).enumerate() {
                let mut sheet = image::RgbImage::from_pixel(W as u32 * 2 + 4, H as u32 * 2 + 4, image::Rgb([255, 255, 255]));
                for (q, j) in [i.saturating_sub(1), *i, i + 1, (i + 2).min(frames.len() - 1)].into_iter().enumerate() {
                    for (z, p) in frames[j].iter().enumerate() {
                        let c = [2, 1, 0].map(|b| ((p[b] + 0.16 * (1. - p[3])) * 255.).clamp(0., 255.) as u8);
                        sheet.put_pixel((z % W + q % 2 * (W + 4)) as u32, (z / W + q / 2 * (H + 4)) as u32, image::Rgb(c));
                    }
                }
                let _ = sheet.save(format!("{dir}/{}-{k}.png", f.id));
            }
        }
    }
    PUTS.with(|p| *p.borrow_mut() = None);
    std::fs::write(out, report).unwrap();
}

struct Bare;
impl Render for Bare {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
