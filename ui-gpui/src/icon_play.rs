//! Icons that move when something happens, and stand still otherwise: the bell swings when a notice comes in, the
//! chart's arrow flies along its line when a game starts to be tracked, the tick is written as a notice says it is
//! done. Each has a movement of its own, made of what the icon shows; none loops.
//!
//! What happened is noted by name (`start`), and the icon that shows it asks how long ago that was at every frame the
//! window draws (motion::here): it asks for the next frame only while it moves, so at rest it costs no frame. Not
//! on screen then, or the window behind: that one is missed, not kept for later. With motion turned down in Windows
//! the icons stand as they are.
//!
//! A movement is worked out apart from how it is drawn (`bits`): the parts of the icon with their poses at a time, on
//! the icons' own 24 × 24 grid.
use std::{cell::RefCell, collections::HashMap, time::Instant};

use gpui_kit::*;

/// The movements, each made for its icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// The tick, written: the short stroke down, the long one up.
    Tick,
    /// The warning's mark hops in its triangle.
    Warn,
    /// The triangle, knocked, rocks on its two feet.
    Fail,
    /// The i throws its dot up and catches it.
    Info,
    /// Roblox's square turns onto its next side.
    Square,
    /// The second person walks in; the first makes room.
    Join,
    /// The two arrows chase each other half round.
    Chase,
    /// The hands run on.
    Clock,
    /// The arrow flies along the chart's line, drawing it.
    Chart,
    /// The light goes over the stone's face, and it sparkles.
    Gem,
    /// The pad is played: one button, the other, then the cross.
    Pad,
    /// The screen lights up from its middle line.
    Screen,
    /// The bell swings, its clapper late.
    Bell,
    /// The inner star turns out of the outer one.
    Star,
    /// The same for the star that is filled whole.
    StarFill,
    /// The sheets are pressed together and spring apart.
    Sheets,
    /// The thumb winds back and goes up; its cuff stays.
    Like,
    /// The same, upside down.
    Dislike,
}

impl Move {
    /// How long it moves, in seconds.
    pub fn length(self) -> f32 {
        match self {
            Move::Tick => 0.46,
            Move::Info => 0.56,
            Move::Star | Move::StarFill => 0.62,
            Move::Warn => 0.66,
            Move::Like | Move::Dislike => 0.72,
            Move::Fail | Move::Square => 0.8,
            Move::Join | Move::Sheets => 0.84,
            Move::Chase => 0.9,
            Move::Pad => 0.8,
            Move::Screen | Move::Gem => 1.0,
            Move::Chart => 1.22,
            Move::Clock => 1.25,
            Move::Bell => 1.35,
        }
    }
}

/// A part's turn (degrees, clockwise, about `at`), size and shift.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    at: (f32, f32),
    turn: f32,
    size: (f32, f32),
    by: (f32, f32),
}

const REST: Pose = Pose { at: (12., 12.), turn: 0., size: (1., 1.), by: (0., 0.) };

fn turned(at: (f32, f32), turn: f32) -> Pose {
    Pose { at, turn, ..REST }
}
fn moved(x: f32, y: f32) -> Pose {
    Pose { by: (x, y), ..REST }
}
fn sized(at: (f32, f32), x: f32, y: f32) -> Pose {
    Pose { at, size: (x, y), ..REST }
}

/// A piece of a frame.
#[derive(Clone, Debug, PartialEq)]
enum Bit {
    /// A drawing: its colour (the accent's or the base's), its poses (the outer one first), how much of it shows, and
    /// between which columns.
    Part { file: &'static str, accent: bool, pose: [Pose; 2], alpha: f32, from: f32, to: f32 },
    /// The round end of a line being drawn.
    Tip { x: f32, y: f32, r: f32 },
    /// A lit box, in the accent.
    Light { x: f32, y: f32, w: f32, h: f32, alpha: f32 },
}

const ALL: (f32, f32) = (-12., 36.);

fn part(file: &'static str, accent: bool, pose: Pose) -> Bit {
    Bit::Part { file, accent, pose: [REST, pose], alpha: 1., from: ALL.0, to: ALL.1 }
}
impl Bit {
    fn faded(mut self, k: f32) -> Self {
        if let Bit::Part { alpha, .. } = &mut self {
            *alpha = k.clamp(0., 1.);
        }
        self
    }
    fn within(mut self, a: f32, b: f32) -> Self {
        if let Bit::Part { from, to, .. } = &mut self {
            (*from, *to) = (a, b);
        }
        self
    }
    /// Carried by `outer`.
    fn on(mut self, outer: Pose) -> Self {
        if let Bit::Part { pose, .. } = &mut self {
            pose[0] = outer;
        }
        self
    }
}

/// How far `t` is from `a` to `b`, 0 to 1.
fn seg(t: f32, a: f32, b: f32) -> f32 {
    ((t - a) / (b - a)).clamp(0., 1.)
}
fn smooth(k: f32) -> f32 {
    k * k * (3. - 2. * k)
}
fn out(k: f32) -> f32 {
    1. - (1. - k).powi(3)
}
/// Past its end and back to it.
fn over(k: f32) -> f32 {
    1. + 2.7 * (k - 1.).powi(3) + 1.7 * (k - 1.).powi(2)
}
/// Up and back, softly at both ends.
fn bump(t: f32, a: f32, b: f32) -> f32 {
    let k = seg(t, a, b);
    if k >= 1. { 0. } else { (std::f32::consts::PI * k).sin().powi(2) }
}
/// A thing thrown `h` up at `a`, down at `b`.
fn hop(t: f32, a: f32, b: f32, h: f32) -> f32 {
    let k = seg(t, a, b);
    -4. * h * k * (1. - k)
}
/// The value at `t` between keys (time, value), resting a moment at each.
fn keys(t: f32, list: &[(f32, f32)]) -> f32 {
    let Some(next) = list.iter().position(|k| t < k.0) else { return list.last().map_or(0., |k| k.1) };
    if next == 0 {
        return list[0].1;
    }
    let (a, b) = (list[next - 1], list[next]);
    a.1 + (b.1 - a.1) * smooth(seg(t, a.0, b.0))
}
/// A swing dying away over `length`: `every` seconds there and back.
fn swing(t: f32, every: f32, fade: f32, length: f32) -> f32 {
    if t <= 0. {
        return 0.;
    }
    (std::f32::consts::TAU * t / every).sin() * (-fade * t).exp() * (1. - smooth(seg(t, length * 0.7, length)))
}

/// The chart's line, corner by corner.
const LINE: [(f32, f32); 4] = [(3.5, 17.5), (9.5, 11.5), (13., 15.), (19.5, 8.5)];

/// Where the chart's line is after `k` of its length, and how far its arrow is turned there (it rounds the corners).
fn along(k: f32) -> ((f32, f32), f32) {
    let long = |i: usize| ((LINE[i + 1].0 - LINE[i].0).powi(2) + (LINE[i + 1].1 - LINE[i].1).powi(2)).sqrt();
    let (one, two) = (long(0), long(1));
    let all = one + two + long(2);
    let gone = k.clamp(0., 1.) * all;
    let turn = 90. * (smooth(seg(gone, one - 2.4, one + 2.4)) - smooth(seg(gone, one + two - 2.4, one + two + 2.4)));
    let (i, k) = if gone < one { (0, gone / one) } else if gone < one + two { (1, (gone - one) / two) } else { (2, (gone - one - two) / (all - one - two)) };
    let (a, b) = (LINE[i], LINE[i + 1]);
    ((a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k), turn)
}

/// The icon as it stands (`t` None), or `t` seconds into its movement, from the back to the front.
fn bits(m: Move, t: Option<f32>) -> Vec<Bit> {
    let t = t.unwrap_or(m.length()).clamp(0., m.length());
    let rest = t >= m.length();
    match m {
        Move::Tick => {
            let tick = part("icons/check.svg", false, REST);
            if rest {
                return vec![tick];
            }
            let (a, b) = (seg(t, 0.09, 0.2).powf(1.4), out(seg(t, 0.2, 0.44)));
            if a <= 0. {
                return Vec::new();
            }
            let (x, y) = if b > 0. { (9. + 11. * b, 17. - 11. * b) } else { (4. + 5. * a, 12. + 5. * a) };
            vec![tick.within(ALL.0, x), Bit::Tip { x, y, r: 0.9 }]
        }
        Move::Warn => {
            let up = hop(t, 0.08, 0.32, 2.2) + hop(t, 0.38, 0.54, 0.8);
            let flat = 0.2 * bump(t, 0., 0.12) + 0.24 * bump(t, 0.3, 0.42) + 0.1 * bump(t, 0.52, 0.64);
            let dip = 0.5 * bump(t, 0.3, 0.44);
            vec![
                part("icons/duo/alert.svg", false, moved(0., dip)),
                part("icons/duo/alert.a.svg", true, Pose { by: (0., up), ..sized((12., 17.4), 1. + flat * 0.7, 1. - flat) }).on(moved(0., dip)),
            ]
        }
        Move::Fail => {
            // (Tipped to the right it stands on its right foot, to the left on its left one.)
            let rock = |t: f32| {
                let a = 14. * swing(t, 0.36, 4.2, 0.76);
                turned((if a > 0. { 19.8 } else { 4.2 }, 20.), a)
            };
            vec![part("icons/duo/alert.svg", false, rock(t)), part("icons/duo/alert.a.svg", true, turned((12., 9.), if rest { 0. } else { 0.7 * (rock(t - 0.05).turn - rock(t).turn) })).on(rock(t))]
        }
        Move::Info => {
            let y = 3.4 * (1. - out(seg(t, 0., 0.1))) + hop(t, 0.04, 0.32, 1.9) + hop(t, 0.35, 0.49, 0.6);
            vec![part("icons/duo/info.svg", false, REST), part("icons/duo/info.a.svg", true, moved(0., y))]
        }
        Move::Square => {
            let turn = keys(t, &[(0., 0.), (0.15, -11.), (0.52, 98.), (0.7, 88.5), (0.8, 90.)]);
            let k = 1. - 0.1 * bump(t, 0.12, 0.5);
            vec![part("icons/roblox.svg", false, Pose { turn, ..sized((12., 12.), k, k) })]
        }
        Move::Join => {
            // (Gone in a breath, then in from the right on two steps.)
            let walk = out(seg(t, 0.16, 0.66));
            let (x, seen) = if t < 0.15 { (1.6 * seg(t, 0., 0.14), 1. - smooth(seg(t, 0., 0.12))) } else { (6. * (1. - walk), smooth(seg(t, 0.16, 0.3))) };
            let step = -1.1 * (std::f32::consts::TAU * walk).sin().abs() * (1. - walk).sqrt();
            let room = bump(t, 0.24, 0.8);
            vec![
                part("icons/duo/users.svg", false, Pose { by: (-0.7 * room, 0.), ..turned((7.5, 20.), -3.5 * room) }),
                part("icons/duo/users.a.svg", true, moved(x, step)).faded(seen),
            ]
        }
        Move::Chase => {
            let turn = keys(t, &[(0., 0.), (0.16, -15.), (0.62, 189.), (0.78, 178.), (0.9, 180.)]);
            vec![part("icons/duo/repeat.svg", false, turned((12., 12.), turn)), part("icons/duo/repeat.a.svg", true, turned((12., 12.), turn))]
        }
        Move::Clock => {
            let run = smooth(smooth(seg(t, 0., 1.05)));
            let tock = 10. * bump(t, 0.98, 1.24);
            vec![
                part("icons/duo/clock.svg", false, REST),
                part("icons/play/clock.short.svg", true, turned((12., 12.), if rest { 0. } else { 360. * run })),
                part("icons/play/clock.long.svg", true, turned((12., 12.), if rest { 0. } else { 720. * run + tock })),
            ]
        }
        Move::Chart => {
            let (line, head) = ("icons/duo/trendUp.svg", "icons/duo/trendUp.a.svg");
            // (The old line runs out after its arrow; the new one starts before it is gone: none at all blinked.)
            let k = seg(t, 0., 0.19).powi(2);
            let mut all = if t >= 0.19 { Vec::new() } else { vec![part(line, false, REST).within(2. + 20. * k, ALL.1), part(head, true, moved(4. * k, -4. * k)).faded(1. - k * 1.1)] };
            if t < 0.11 {
                return all;
            }
            // (Half steady, half eased: all eased, it took the corners too fast to see the arrow turn.)
            let gone = seg(t, 0.11, 0.92);
            let ((x, y), turn) = along((gone + smooth(gone)) / 2.);
            // (The arrow rides the line on its own middle; as drawn it stands a little over the line's end, which it
            // comes to on the last stretch.)
            let (nose, land) = ((LINE[3].0 - 1., LINE[3].1 - 1.), smooth(seg(gone, 0.72, 1.)));
            let past = 1.3 * bump(t, 0.9, 1.2);
            let new = smooth(seg(t, 0.11, 0.21));
            all.push(part(line, false, REST).within(ALL.0, if t < 0.92 { x } else { ALL.1 }));
            if t < 0.92 {
                all.push(Bit::Tip { x, y, r: 0.9 });
            }
            all.push(part(head, true, Pose { by: (x - nose.0 - land + past, y - nose.1 - land - past), ..Pose { turn, ..sized(nose, 0.6 + 0.4 * new, 0.6 + 0.4 * new) } }).faded(new));
            all
        }
        Move::Gem => {
            // (The light goes over its face from left to right: out behind it, back in after it.)
            let pose = Pose { by: (0., -1.1 * bump(t, 0.04, 0.5)), ..turned((12., 20.), 7. * swing(t, 0.62, 2.6, 0.9)) };
            let face = |a: f32, b: f32| part("icons/duo/gem.a.svg", true, REST).within(8. + 8. * a, 8. + 8. * b);
            let mut all = vec![part("icons/duo/gem.svg", false, REST)];
            let (gone, back) = (smooth(seg(t, 0.06, 0.3)), smooth(seg(t, 0.34, 0.66)));
            if rest || t <= 0.06 || back >= 1. {
                all.push(part("icons/duo/gem.a.svg", true, REST));
            } else if back > 0. {
                all.push(face(0., back));
            } else {
                all.push(face(gone, 1.));
            }
            let mut all: Vec<Bit> = all.into_iter().map(|b| if rest { b } else { b.on(pose) }).collect();
            let k = bump(t, 0.36, 0.92);
            if k > 0. {
                all.push(part("icons/play/spark.svg", true, Pose { by: (9.4, -9.6), turn: 45. * smooth(seg(t, 0.36, 0.92)), ..sized((12., 12.), 0.46 * k, 0.46 * k) }));
            }
            all
        }
        Move::Pad => {
            let (one, two, cross) = (bump(t, 0.02, 0.24), bump(t, 0.2, 0.44), bump(t, 0.42, 0.74));
            let pad = Pose { by: (0., 0.7 * (one + two + cross)), ..turned((12., 12.2), 7. * one + 10. * two - 9. * cross) };
            let press = |at, k: f32| sized(at, 1. - 0.5 * k, 1. - 0.5 * k);
            vec![
                part("icons/duo/gamepad.svg", false, pad),
                part("icons/play/pad.1.svg", true, press((15.05, 11.05), one)).on(pad),
                part("icons/play/pad.2.svg", true, press((17.75, 13.55), two)).on(pad),
            ]
        }
        Move::Screen => {
            let mut all = vec![part("icons/duo/monitor.svg", false, REST), part("icons/duo/monitor.a.svg", true, REST)];
            let (wide, high) = (out(seg(t, 0., 0.16)), out(seg(t, 0.13, 0.36)));
            let alpha = 0.9 * seg(t, 0., 0.04) * (1. - 0.35 * high) * (1. - smooth(seg(t, 0.46, 1.)));
            if alpha > 0. {
                let (w, h) = (1. + 14. * wide, 1. + 7.2 * high);
                all.insert(0, Bit::Light { x: 12. - w / 2., y: 10. - h / 2., w, h, alpha });
            }
            all
        }
        Move::Bell => {
            let a = |t: f32| 18. * swing(t, 0.44, 2.4, 1.3);
            vec![
                part("icons/duo/bell.svg", false, turned((12., 4.6), a(t))),
                part("icons/duo/bell.a.svg", true, turned((12., 4.6), if rest { 0. } else { 1.35 * a(t - 0.075) })),
            ]
        }
        Move::Star => {
            let k = over(seg(t, 0.06, 0.52));
            let give = keys(t, &[(0., 1.), (0.12, 0.86), (0.32, 1.1), (0.48, 0.98), (0.6, 1.)]);
            let grow = 0.1 + 0.9 * k;
            vec![
                part("icons/duo/star.svg", false, sized((12., 12.3), give, give)),
                part("icons/duo/star.a.svg", true, Pose { turn: -72. * (1. - k), ..sized((12., 12.6), grow, grow) }).faded(seg(t, 0.04, 0.1)).on(sized((12., 12.3), give, give)),
            ]
        }
        Move::StarFill => {
            let full = part("icons/starFill.svg", false, REST);
            if rest {
                return vec![full];
            }
            let k = over(seg(t, 0.06, 0.52));
            let give = keys(t, &[(0., 1.), (0.12, 0.86), (0.32, 1.1), (0.48, 0.98), (0.6, 1.)]);
            let grow = 0.1 + 0.9 * k;
            vec![
                part("icons/duo/star.svg", false, sized((12., 12.3), give, give)).faded(1. - seg(t, 0.44, 0.6)),
                part("icons/starFill.svg", false, Pose { turn: -72. * (1. - k), ..sized((12., 12.6), grow, grow) }).faded(seg(t, 0.04, 0.1)).on(sized((12., 12.3), give, give)),
            ]
        }
        Move::Sheets => {
            let top = moved(0., keys(t, &[(0., 0.), (0.14, 0.7), (0.32, -1.4), (0.5, 0.3), (0.64, 0.)]));
            let mid = moved(0., keys(t, &[(0., 0.), (0.15, -2.2), (0.38, 0.7), (0.56, -0.2), (0.7, 0.)]));
            let low = moved(0., keys(t, &[(0., 0.), (0.16, -4.4), (0.44, 1.4), (0.64, -0.4), (0.82, 0.)]));
            vec![
                part("icons/play/sheet.low.svg", false, low),
                part("icons/play/sheet.mid.svg", false, mid),
                part("icons/play/sheet.top.svg", false, top),
                part("icons/duo/layers.a.svg", true, top),
            ]
        }
        Move::Like | Move::Dislike => {
            let turn = keys(t, &[(0., 0.), (0.13, 11.), (0.32, -9.), (0.5, 3.), (0.68, 0.)]);
            let up = keys(t, &[(0., 0.), (0.13, 0.8), (0.32, -2.6), (0.5, 0.3), (0.68, 0.)]);
            let whole = if m == Move::Dislike { turned((12., 12.), 180.) } else { REST };
            vec![
                part("icons/duo/like.svg", false, Pose { by: (bump(t, 0.16, 0.5), up), ..turned((8., 19.), turn) }).on(whole),
                part("icons/duo/like.a.svg", true, REST).on(whole),
            ]
        }
    }
}

thread_local! {
    /// When each named thing last happened.
    static HAPPENED: RefCell<HashMap<SharedString, Instant>> = RefCell::default();
}

/// How long after one start of a name another is passed over: ten accounts opening one after another don't keep an
/// icon twitching.
const APART: f32 = 3.;

/// `name` happened: the icon named so moves (once, from the next frame drawn). Passed over while it moves, or has just
/// moved.
pub fn start(name: impl Into<SharedString>) {
    let name = name.into();
    HAPPENED.with(|h| {
        let mut h = h.borrow_mut();
        if h.get(&name).is_none_or(|at| at.elapsed().as_secs_f32() >= APART) {
            h.retain(|_, at| at.elapsed().as_secs_f32() < APART);
            h.insert(name, Instant::now());
        }
    });
}

/// The same, always from its beginning: a new notice, a press.
pub fn again(name: impl Into<SharedString>) {
    HAPPENED.with(|h| h.borrow_mut().insert(name.into(), Instant::now()));
}

fn since(name: &SharedString) -> Option<f32> {
    #[cfg(feature = "shot")]
    if let Some(t) = shown(name) {
        return Some(t);
    }
    HAPPENED.with(|h| h.borrow().get(name).map(|at| at.elapsed().as_secs_f32()))
}

/// How far into its movement (`length` seconds) the icon named so is, or `None` at rest. While motion `stands` (the
/// window behind, Windows' animations off) what happened is let go of, so nobody comes back to half a movement.
fn along_in(name: &SharedString, length: f32, stands: bool) -> Option<f32> {
    if stands {
        HAPPENED.with(|h| h.borrow_mut().remove(name));
        return None;
    }
    since(name).filter(|t| *t < length)
}

#[cfg(feature = "shot")]
static CLIP: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// A clip begins (shot.rs): what BLOXKEEP_SHOT_PLAY starts is counted from here.
#[cfg(feature = "shot")]
pub fn clip_starts() {
    CLIP.get_or_init(Instant::now);
}

/// BLOXKEEP_SHOT_PLAY="name:ms name:ms": a clip's icons, each started so long after the clip began (below 0 before).
#[cfg(feature = "shot")]
fn shown(name: &str) -> Option<f32> {
    static LIST: std::sync::LazyLock<Vec<(String, f32)>> = std::sync::LazyLock::new(|| {
        std::env::var("BLOXKEEP_SHOT_PLAY").unwrap_or_default().split_whitespace().filter_map(|w| w.rsplit_once(':').and_then(|(n, ms)| Some((n.to_string(), ms.parse::<f32>().ok()? / 1000.)))).collect()
    });
    let at = LIST.iter().find(|(n, _)| n == name)?.1;
    Some(CLIP.get().map_or(-1., |from| from.elapsed().as_secs_f32() - at))
}

/// The icon of a movement, `size` wide, its body in `base` and its detail in `accent`: it moves when `name` happens.
pub fn icon(name: impl Into<SharedString>, m: Move, size: f32, base: Hsla, accent: Hsla) -> Div {
    let name = name.into();
    div().size(px(size)).flex_none().child(
        crate::motion::here(move |b, seen, window, cx| {
            let t = along_in(&name, m.length(), crate::motion::clock(cx).is_none()).filter(|_| seen);
            // BLOXKEEP_SHOT_PLAYED=1: each moving frame is told, to see that none is drawn where motion stands.
            #[cfg(feature = "shot")]
            if t.is_some_and(|t| t >= 0.) && std::env::var_os("BLOXKEEP_SHOT_PLAYED").is_some() {
                eprintln!("shot: moving {name}");
            }
            for bit in bits(m, t.filter(|t| *t >= 0.)) {
                paint(&bit, b, base, accent, window, cx);
            }
            t.is_some()
        })
        .size_full(),
    )
}

fn paint(bit: &Bit, b: Bounds<Pixels>, base: Hsla, accent: Hsla, window: &mut Window, cx: &mut App) {
    let unit = f32::from(b.size.width) / 24.;
    let at = |x: f32, y: f32| point(b.origin.x + px(x * unit), b.origin.y + px(y * unit));
    match bit {
        Bit::Part { file, accent: detail, pose, alpha, from, to } => {
            if *alpha <= 0. {
                return;
            }
            let color = if *detail { accent } else { base }.opacity(*alpha);
            let k = window.scale_factor();
            let m = pose.iter().filter(|p| **p != REST).fold(TransformationMatrix::unit(), |m, p| {
                let middle = at(p.at.0, p.at.1);
                m.translate(point(middle.x + px(p.by.0 * unit), middle.y + px(p.by.1 * unit)).scale(k))
                    .rotate(radians(p.turn.to_radians()))
                    .scale(size(p.size.0, p.size.1))
                    .translate(middle.scale(-k))
            });
            let mut draw = |window: &mut Window| {
                let _ = window.paint_svg(b, SharedString::from(*file), None, m, color, cx);
            };
            if (*from, *to) == ALL {
                draw(window);
            } else {
                let mask = Bounds::from_corners(at(*from, ALL.0), at(*to, ALL.1));
                window.with_content_mask(Some(ContentMask { bounds: mask }), draw);
            }
        }
        Bit::Tip { x, y, r } => crate::motion::fill_round(window, Bounds::from_corners(at(x - r, y - r), at(x + r, y + r)), r * unit, base),
        Bit::Light { x, y, w, h, alpha } => crate::motion::fill_round(window, Bounds::from_corners(at(*x, *y), at(x + w, y + h)), 1.3_f32.min(h / 2.) * unit, accent.opacity(*alpha)),
    }
}

/// What the app's state says that an icon tells of: read from each state, held against the one before.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub accounts: usize,
    /// Accounts with a Roblox window here.
    pub open: usize,
    /// Presets and macros under way.
    pub runs: usize,
    pub multi: bool,
    pub pcs: Option<i64>,
    pub alts: Option<i64>,
    pub news: i64,
    /// The games whose numbers come in now.
    pub tracked: Vec<i64>,
    /// How often an account came by a thing it did not carry (game_stats::items::fresh).
    pub fresh: u64,
}

impl Told {
    /// The names of what happened between `was` and now.
    pub fn since(&self, was: &Told) -> Vec<&'static str> {
        let more = |a: Option<i64>, b: Option<i64>| matches!((a, b), (Some(a), Some(b)) if b > a);
        [
            ("nav-accounts", self.accounts > was.accounts),
            // (A window closed: its time went into the statistics.)
            ("nav-stats", self.open < was.open),
            ("nav-auto", self.runs > was.runs),
            ("nav-games", self.news > was.news),
            ("nav-farm", self.tracked.iter().any(|g| !was.tracked.contains(g))),
            ("nav-find", self.fresh > was.fresh),
            ("multi", self.multi && !was.multi),
            ("home-pcs", more(was.pcs, self.pcs)),
            ("home-alts", more(was.alts, self.alts)),
        ]
        .into_iter()
        .filter(|(_, now)| *now)
        .map(|(name, _)| name)
        .collect()
    }
}

/// How long after a vault opens what comes in is only what there was already (windows found again, a count read for the
/// first time).
const SETTLING: f32 = 5.;

/// The states' watch: nothing is told of the first state, nor while locked.
#[derive(Default)]
pub struct Watch {
    was: Option<(Told, Instant)>,
}

impl Watch {
    pub fn locked(&mut self) {
        self.was = None;
    }
    /// Notes what happened since the state before; whether anything did (a frame is wanted then).
    pub fn see(&mut self, now: Told) -> bool {
        let Some((was, from)) = &mut self.was else {
            self.was = Some((now, Instant::now()));
            return false;
        };
        let told = if from.elapsed().as_secs_f32() < SETTLING { Vec::new() } else { now.since(was) };
        *was = now;
        for name in &told {
            start(*name);
        }
        !told.is_empty()
    }
}

#[cfg(test)]
mod tests {
    // (By name: gpui_kit's own `test` would take the place of Rust's.)
    use std::time::Instant;

    use super::{ALL, Bit, HAPPENED, Move, Pose, Told, Watch, again, along_in, bits, start};

    const MOVES: [Move; 18] = [
        Move::Tick, Move::Warn, Move::Fail, Move::Info, Move::Square, Move::Join, Move::Chase, Move::Clock, Move::Chart, Move::Gem, Move::Pad, Move::Screen, Move::Bell, Move::Star, Move::StarFill,
        Move::Sheets, Move::Like, Move::Dislike,
    ];

    #[test]
    fn nothing_moves_where_motion_stands() {
        let name = "behind".into();
        again("behind");
        assert!(along_in(&name, 1., false).is_some());
        assert_eq!(along_in(&name, 1., true), None);
        // (Back in front within the second: the rest of it is not played either.)
        assert_eq!(along_in(&name, 1., false), None);
        again("behind");
        assert!(along_in(&name, 1., false).is_some());
    }

    /// Where a point of the grid is after the poses, the inner one first.
    fn put(p: (f32, f32), pose: &[Pose; 2]) -> (f32, f32) {
        pose.iter().rev().fold(p, |p, o| {
            let (x, y) = ((p.0 - o.at.0) * o.size.0, (p.1 - o.at.1) * o.size.1);
            let (s, c) = o.turn.to_radians().sin_cos();
            (o.at.0 + o.by.0 + x * c - y * s, o.at.1 + o.by.1 + x * s + y * c)
        })
    }

    /// Each part seen, by its file: four points of it, and how much of it shows.
    fn parts(m: Move, t: Option<f32>) -> Vec<(&'static str, Vec<(f32, f32)>, f32)> {
        bits(m, t)
            .into_iter()
            .filter_map(|b| match b {
                Bit::Part { file, pose, alpha, .. } => Some((file, [(5., 5.), (19., 5.), (19., 19.), (5., 19.)].iter().map(|p| put(*p, &pose)).collect(), alpha)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn every_drawing_is_there() {
        for m in MOVES {
            for i in 0..=60 {
                for b in bits(m, Some(m.length() * i as f32 / 60.)) {
                    if let Bit::Part { file, .. } = b {
                        assert!(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(file).exists(), "{file}");
                    }
                }
            }
        }
    }

    /// At rest an icon stands as it is drawn everywhere else.
    #[test]
    fn at_rest_nothing_is_moved() {
        for m in MOVES {
            for b in bits(m, None) {
                let Bit::Part { pose, alpha, from, to, .. } = b else { panic!("{m:?} rests with something of its movement") };
                assert_eq!((alpha, from, to), (1., ALL.0, ALL.1), "{m:?}");
                assert!(pose[1].by == (0., 0.) && pose[1].size == (1., 1.) && matches!(pose[1].turn as i32, 0 | 90 | 180), "{m:?} {pose:?}");
            }
        }
    }

    /// The last frame of a movement is the icon at rest, and so is the first (a notice's icon comes in with its own).
    #[test]
    fn it_starts_and_ends_at_rest() {
        // (Turned onto the next side of the same shape, the corners change places.)
        let same = |a: &[(f32, f32)], b: &[(f32, f32)]| a.iter().all(|p| b.iter().any(|q| (p.0 - q.0).abs() < 0.12 && (p.1 - q.1).abs() < 0.12));
        for m in MOVES {
            let rest = parts(m, None);
            let mut ends = vec![m.length() - 0.004];
            if !matches!(m, Move::Tick | Move::Info | Move::Star | Move::StarFill) {
                ends.push(0.);
            }
            for t in ends {
                for (file, at, seen) in parts(m, Some(t)).into_iter().filter(|p| p.2 > 0.05) {
                    let Some(r) = rest.iter().find(|r| r.0 == file) else { panic!("{m:?} at {t}: {file} is not in the icon") };
                    assert!(seen > 0.95 && same(&at, &r.1), "{m:?} at {t}: {file} {at:?} {:?}", r.1);
                }
            }
        }
    }

    /// No part jumps from one frame to the next, at 60 a second.
    #[test]
    fn nothing_jumps() {
        for m in MOVES {
            let mut was = parts(m, Some(0.));
            let mut t = 0.;
            while t < m.length() {
                t += 1. / 60.;
                let now = parts(m, Some(t));
                for (file, at, seen) in &now {
                    let apart = |w: &[(f32, f32)]| at.iter().zip(w).map(|(a, b)| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()).fold(0., f32::max);
                    // (The same drawing may be there twice: the chart's arrow leaving and the one coming.)
                    let Some(w) = was.iter().filter(|w| w.0 == *file).min_by(|a, b| apart(&a.1).total_cmp(&apart(&b.1))) else { continue };
                    // (Unseen, or turned right round in the last frame, it may be anywhere.)
                    if *seen < 0.05 || w.2 < 0.05 || t >= m.length() {
                        continue;
                    }
                    let far = apart(&w.1);
                    assert!(far < 6., "{m:?} at {t:.3}: {file} by {far}");
                    assert!((seen - w.2).abs() < 0.45, "{m:?} at {t:.3}: {file} shows {seen} after {}", w.2);
                }
                was = now;
            }
        }
    }

    #[test]
    fn only_what_happened_is_told() {
        let was = Told { accounts: 3, open: 2, runs: 0, multi: false, pcs: Some(70), alts: None, news: 4, tracked: vec![1], fresh: 0 };
        assert!(was.since(&was).is_empty());
        // (Fewer accounts, a count known for the first time, news read, a game no longer tracked, another window open.)
        let now = Told { accounts: 2, open: 3, pcs: Some(69), alts: Some(500), news: 0, tracked: vec![], ..was.clone() };
        assert!(now.since(&was).is_empty(), "{:?}", now.since(&was));
        let now = Told { accounts: 4, open: 1, runs: 1, multi: true, pcs: Some(71), alts: Some(500), news: 5, tracked: vec![1, 2], fresh: 1 };
        assert_eq!(now.since(&was), ["nav-accounts", "nav-stats", "nav-auto", "nav-games", "nav-farm", "nav-find", "multi", "home-pcs"]);
        let more = Told { alts: Some(501), ..now.clone() };
        assert_eq!(more.since(&now), ["home-alts"]);
    }

    /// The first state, and all that comes in just after it, moves nothing; locked, the next one is a first state again.
    #[test]
    fn a_vault_opening_moves_nothing() {
        let mut w = Watch::default();
        let n = |accounts| Told { accounts, ..Default::default() };
        assert!(!w.see(n(5)));
        assert!(!w.see(n(8)));
        let Some((_, from)) = &mut w.was else { panic!() };
        *from = Instant::now() - std::time::Duration::from_secs(9);
        assert!(!w.see(n(8)));
        assert!(w.see(n(9)));
        w.locked();
        assert!(!w.see(n(20)));
    }

    /// Something happening ten times in a row moves its icon once; a press always does.
    #[test]
    fn a_row_of_them_moves_it_once() {
        start("row");
        let first = HAPPENED.with(|h| h.borrow()["row"]);
        std::thread::sleep(std::time::Duration::from_millis(5));
        start("row");
        assert_eq!(first, HAPPENED.with(|h| h.borrow()["row"]));
        again("row");
        assert_ne!(first, HAPPENED.with(|h| h.borrow()["row"]));
    }
}
