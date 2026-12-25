//! The lock card's decorations by season, each its own: blossom branches in spring, palms in summer, maple in autumn,
//! lanterns at Mid-Autumn, balloons on Valentine's… Winter and Christmas wear the string of lights (garland.rs).
//!
//! Drawn pieces (scenes/seasons/card), one picture each, turned about where they are held (a branch about its foot, a
//! lantern about its string), so they sway at the screen's pace without a strip of frames. They lie at the card's
//! corners and beside it, never under its words. Read when the card first shows, let go with it.
//!
//! Now and again each season plays a scene with the logo (season_card/scene.rs).
mod scene;

use crate::pages::deco::{Pen, rings_a};
use gpui_kit::{prelude::*, *};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    f32::consts::TAU,
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};

/// A piece's file, and the size of what is drawn in it: a square with the drawing in its middle, clear of the circle
/// that touches it, so it can be turned. `of` is how wide it was drawn: the poses of one creature share a scale.
struct File {
    name: &'static str,
    w: f32,
    h: f32,
    of: f32,
    data: &'static [u8],
}

macro_rules! files {
    ($(($name:literal, $w:literal, $h:literal, $of:literal)),* $(,)?) => {
        const FILES: &[File] = &[$(File { name: $name, w: $w, h: $h, of: $of, data: include_bytes!(concat!("../../../scenes/seasons/card/", $name, ".webp")) }),*];
    };
}

files![
    ("sakura-bough", 474., 225., 560.),
    ("sakura-spray", 179., 251., 300.),
    ("sakura-bunch", 134., 133., 190.),
    ("petal-1", 24., 35., 48.),
    ("petal-2", 24., 17., 48.),
    ("bow", 70., 51., 120.),
    ("tet-bough", 429., 254., 560.),
    ("tet-bunch", 134., 127., 190.),
    ("tet-lantern", 118., 239., 170.),
    ("tet-crackers", 80., 204., 110.),
    ("envelope", 54., 64., 90.),
    ("gold-petal", 24., 25., 44.),
    ("lantern-star", 211., 288., 300.),
    ("lantern-carp", 250., 207., 340.),
    ("lantern-rabbit", 138., 221., 250.),
    ("lantern-lotus", 144., 184., 260.),
    ("maple-bough", 419., 260., 560.),
    ("maple-bunch", 141., 149., 190.),
    ("leaf-maple", 54., 53., 90.),
    ("leaf-oak", 34., 62., 80.),
    ("leaf-ginkgo", 43., 46., 80.),
    ("acorn", 24., 41., 60.),
    ("mushrooms", 170., 120., 170.),
    ("hedgehog", 147., 98., 200.),
    ("cat-body", 141., 221., 200.),
    ("cat-tail", 43., 122., 70.),
    ("bat-body", 40., 52., 90.),
    ("bat-wing", 61., 51., 130.),
    ("spider", 48., 53., 90.),
    ("ghost", 112., 118., 130.),
    ("hibiscus", 157., 136., 260.),
    ("crab-body", 74., 77., 170.),
    ("crab-claw", 34., 48., 80.),
    ("crab-legs", 83., 36., 190.),
    ("beach-ball", 118., 118., 180.),
    ("ball-light", 118., 118., 180.),
    ("starfish", 83., 82., 110.),
    ("sand", 272., 63., 320.),
    ("sand-low", 198., 58., 220.),
    ("popper", 147., 166., 190.),
    ("streamer", 30., 64., 60.),
    ("logo-loop", 37., 33., 72.),
    ("lantern-stick", 357., 50., 620.),
    ("rabbit-paw", 38., 72., 65.),
    ("cat-crouch", 177., 123., 291.),
    ("cat-leap", 229., 168., 377.),
    ("cat-swat", 156., 196., 256.),
    ("cat-arm", 106., 33., 175.),
    ("hedgehog-sneeze", 161., 109., 219.),
    ("hedgehog-tuck", 109., 85., 148.),
    ("hedgehog-ball", 86., 86., 117.),
    ("hedgehog-dizzy", 144., 104., 196.),
    ("bird-stand", 75., 65., 130.),
    ("bird-sing", 75., 65., 130.),
    ("bird-fly", 88., 45., 152.),
    ("bird-wing", 47., 44., 82.),
    ("cupid", 120., 147., 220.),
    ("cupid-wing", 66., 64., 121.),
    ("arrow", 85., 31., 130.),
    ("carp-free", 214., 160., 291.),
    ("carp-tail", 73., 114., 99.),
    ("lion-head", 111., 122., 260.),
    ("lion-jaw", 80., 57., 188.),
    ("lion-lids", 52., 28., 121.),
    ("lion-body", 134., 140., 313.),
    ("lion-leg", 27., 52., 63.),
    ("sleigh", 175., 153., 260.),
    ("reindeer", 160., 128., 238.),
    ("reindeer-leg", 35., 63., 52.),
    ("present-box", 58., 68., 90.),
    ("present-lid", 64., 44., 100.),
    ("penguin", 84., 120., 170.),
    ("penguin-slide", 114., 82., 230.),
    ("penguin-flipper", 24., 44., 41.),
    ("snowball", 27., 28., 40.),
    ("snow-cap", 136., 56., 230.),
    ("heart-red", 151., 166., 189.),
    ("heart-pink", 151., 153., 189.),
    ("heart-cream", 134., 159., 167.),
    ("pumpkin-a", 260., 211., 302.),
    ("pumpkin-b", 138., 153., 160.),
    ("web", 286., 278., 286.),
    ("palm-back", 187., 312., 234.),
    ("palm-mid", 313., 291., 391.),
    ("palm-front", 130., 258., 162.),
];

/// The pieces a season's card wears: a name, and whether it is wanted looking the other way.
fn pieces(key: &str) -> &'static [(&'static str, bool)] {
    match key {
        "sakura" => &[
            ("sakura-bough", false),
            ("sakura-spray", false),
            ("sakura-spray", true),
            ("sakura-bunch", false),
            ("sakura-bunch", true),
            ("petal-1", false),
            ("petal-2", false),
            ("bird-stand", false),
            ("bird-sing", false),
            ("bird-fly", false),
            ("bird-wing", false),
        ],
        "tet" => &[
            ("tet-bough", false),
            ("tet-bough", true),
            ("tet-bunch", false),
            ("tet-bunch", true),
            ("tet-lantern", false),
            ("tet-crackers", false),
            ("envelope", false),
            ("gold-petal", false),
            ("lion-head", false),
            ("lion-jaw", false),
            ("lion-lids", false),
            ("lion-body", false),
            ("lion-leg", false),
        ],
        "midautumn" => &[("lantern-star", false), ("lantern-carp", false), ("lantern-rabbit", false), ("lantern-lotus", false), ("carp-free", false), ("carp-free", true), ("carp-tail", false), ("carp-tail", true), ("logo-loop", false), ("lantern-stick", false), ("rabbit-paw", false)],
        "autumn" => &[
            ("maple-bough", false),
            ("maple-bunch", false),
            ("leaf-maple", false),
            ("leaf-oak", false),
            ("leaf-ginkgo", false),
            ("acorn", false),
            ("mushrooms", false),
            ("hedgehog", false),
            ("hedgehog-sneeze", false),
            ("hedgehog-tuck", false),
            ("hedgehog-ball", false),
            ("hedgehog-dizzy", false),
        ],
        "valentine" => &[("heart-red", false), ("heart-pink", false), ("heart-cream", false), ("bow", false), ("cupid", false), ("cupid-wing", false), ("arrow", false)],
        "halloween" => &[
            ("pumpkin-a", false),
            ("pumpkin-b", false),
            ("web", false),
            ("cat-body", false),
            ("cat-tail", false),
            ("cat-tail", true),
            ("cat-crouch", false),
            ("cat-crouch", true),
            ("cat-leap", false),
            ("cat-leap", true),
            ("cat-swat", false),
            ("cat-arm", false),
            ("bat-body", false),
            ("bat-wing", false),
            ("bat-wing", true),
            ("spider", false),
            ("ghost", false),
        ],
        "summer" => &[
            ("palm-back", false),
            ("palm-mid", false),
            ("palm-front", false),
            ("palm-back", true),
            ("palm-mid", true),
            ("palm-front", true),
            ("hibiscus", false),
            ("crab-body", false),
            ("crab-claw", false),
            ("crab-claw", true),
            ("crab-legs", false),
            ("beach-ball", false),
            ("ball-light", false),
            ("starfish", false),
            ("sand", false),
            ("sand-low", false),
        ],
        "party" => &[("popper", false), ("popper", true), ("streamer", false), ("streamer", true)],
        "xmas" => &[("sleigh", false), ("reindeer", false), ("reindeer-leg", false), ("present-box", false), ("present-lid", false)],
        "winter" => &[("penguin", false), ("penguin-slide", false), ("penguin-slide", true), ("penguin-flipper", false), ("snowball", false), ("snow-cap", false)],
        _ => &[],
    }
}

struct Piece {
    /// What is drawn, and the side of the square it lies in, in the file's pixels.
    w: f32,
    h: f32,
    side: f32,
    of: f32,
    pic: Arc<RenderImage>,
}

type Set = HashMap<(&'static str, bool), Piece>;

/// The season's pieces; `light`: for a light card, where the white web is drawn in ink.
fn read(key: &str, light: bool) -> Set {
    let mut set = Set::new();
    for &(name, flip) in pieces(key) {
        let Some(file) = FILES.iter().find(|f| f.name == name) else { continue };
        let Ok(pic) = image::load_from_memory(file.data) else { continue };
        let mut pic = pic.into_rgba8();
        // (GPUI takes blue first.)
        for p in pic.pixels_mut() {
            p.0.swap(0, 2);
            if light && name == "web" {
                (p.0[0], p.0[1], p.0[2]) = (0x7a, 0x54, 0x5c);
            }
        }
        if flip {
            image::imageops::flip_horizontal_in_place(&mut pic);
        }
        let side = pic.width() as f32;
        let pic = RenderImage::new(vec![image::Frame::new(pic)]);
        gpui_kit::label_picture(pic.id, "season card");
        set.insert((name, flip), Piece { w: file.w, h: file.h, side, of: file.of, pic: Arc::new(pic) });
    }
    set
}

thread_local! {
    /// The pieces as the card on screen holds them: they go when it does.
    static WORN: RefCell<((&'static str, bool), Weak<Set>)> = const { RefCell::new((("", false), Weak::new())) };
    /// Just read, until the card takes them.
    static FRESH: RefCell<Option<Rc<Set>>> = const { RefCell::new(None) };
    static READING: Cell<bool> = const { Cell::new(false) };
}

/// The season's pieces, or None while they are read (off this thread; the window is drawn again with them).
fn set(key: &'static str, cx: &mut App) -> Option<Rc<Set>> {
    if pieces(key).is_empty() {
        return Some(Rc::default());
    }
    let worn = (key, crate::theme::light());
    if let Some(set) = WORN.with(|w| w.borrow().1.upgrade().filter(|_| w.borrow().0 == worn)) {
        return Some(set);
    }
    if READING.replace(true) {
        return None;
    }
    // (A card just shown: its decorations begin at the beginning.)
    SHOWN.set((scene::START, 0., true));
    OUT.set(false);
    let task = cx.background_executor().spawn(async move { read(worn.0, worn.1) });
    cx.spawn(async move |cx| {
        let set = Rc::new(task.await);
        WORN.with(|w| *w.borrow_mut() = (worn, Rc::downgrade(&set)));
        FRESH.with(|f| *f.borrow_mut() = Some(set));
        READING.set(false);
        cx.update(|cx| cx.refresh_windows());
        // (The card has them by then; or it went meanwhile, and they go too.)
        cx.background_executor().timer(Duration::from_secs(2)).await;
        FRESH.with(|f| f.borrow_mut().take());
    })
    .detach();
    None
}

thread_local! {
    /// How tall the card is, for what comes up from its foot to the logo.
    static CARD_FOOT: Cell<f32> = const { Cell::new(0.) };
    /// The time last shown, how far behind the motion's clock it runs, and whether motion stood then.
    static SHOWN: Cell<(f32, f32, bool)> = const { Cell::new((scene::START, 0., true)) };
    /// The decorations of the card shown have come out.
    static OUT: Cell<bool> = const { Cell::new(false) };
}

/// The decorations' own time: it stands while motion does (the window behind another), and goes on from there, so
/// nothing jumps to another place. The flag says whether it runs.
pub(super) fn time(cx: &App) -> (f32, bool) {
    #[cfg(feature = "shot")]
    if let Some(at) = std::env::var("BLOXKEEP_SHOT_SEASON_AT").ok().and_then(|v| v.parse().ok()) {
        return (at, false);
    }
    let (last, behind, stood) = SHOWN.get();
    let Some(now) = crate::motion::clock(cx) else {
        SHOWN.set((last, behind, true));
        return (last, false);
    };
    let behind = if stood { now - last } else { behind };
    SHOWN.set((now - behind, behind, false));
    (now - behind, true)
}

/// How far the decorations of a card just shown have come out, 0..1 (0 while their pictures are read): they grow out
/// one after another however the card came. The page is drawn again until they are.
pub(super) fn coming(key: &'static str, window: &Window, cx: &App) -> f32 {
    if !WORN.with(|w| w.borrow().0 == (key, crate::theme::light()) && w.borrow().1.strong_count() > 0) {
        return 0.;
    }
    if OUT.get() {
        return 1.;
    }
    let (t, runs) = time(cx);
    let k = (t - scene::START) / 0.8;
    if !runs || k >= 1. {
        OUT.set(true);
        return 1.;
    }
    window.request_animation_frame();
    k.max(0.001)
}

pub(super) fn layer(key: &'static str, progress: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, cx| {
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            // (Read before they are due, so they are there in time.)
            let set = set(key, cx);
            if progress <= 0. || w < 90. || h < 90. {
                return;
            }
            let Some(set) = set else { return };
            let progress = if set.is_empty() { progress } else { progress.min(coming(key, window, cx)) };
            window.paint_live(
                Rc::new(move |window, cx| {
                    let (t, runs) = time(cx);
                    window.past_the_clip(|window| {
                        let p = Pen { w: window, o: b.origin };
                        Card { set: &set, w, h, grown: progress, t, drawn_out: DrawnOut::default(), p }.paint(key);
                    });
                    if runs && progress >= 1. && (window.is_visible() || cfg!(feature = "shot")) {
                        crate::motion::ask_after(window, crate::motion::step(), cx);
                    }
                }),
                cx,
            );
        },
    )
    .absolute()
    .inset_0()
}

/// A string from the window's top edge (`y` over the card's), its end at `at` at rest: that edge, its lean, its end now.
fn string(t: f32, y: f32, i: usize, at: (f32, f32)) -> (f32, f32, (f32, f32)) {
    let top = -y - 6.;
    let long = (at.1 - top).max(1.);
    let a = 0.05 * (t * TAU / (2.6 + long / 90.) + i as f32 * 1.9).sin();
    (top, a, (at.0 + long * a.sin(), top + long * a.cos()))
}

fn swing(t: f32, phase: f32) -> f32 {
    (t * 0.95 + phase).sin() * 0.74 + (t * 1.9 + phase * 2.3).sin() * 0.26
}

/// How the logo stands now (`turn`, then where its middle goes and how it is drawn out), from its slot.
pub(super) fn logo(key: &str, t: f32, slot: Bounds<Pixels>) -> (f32, Bounds<f32>) {
    let side = f32::from(slot.size.width);
    let k = side / 72.;
    let l = scene::logo(key, t, f32::from(slot.origin.y) - 40.);
    // It bobs by itself, but not while a scene plays with it.
    let bobs = if key == "midautumn" { 0. } else { 1. - scene::plays(t) };
    let y = l.y - 3.2 * (TAU * t / 3.2).sin() * bobs;
    let (wide, tall) = (side * l.wide, side * l.tall);
    (l.turn, Bounds::new(point((side - wide) / 2. + l.x * k, side - tall + y * k), size(wide, tall)))
}

/// What of the season's scene lies before the logo, whose slot is `slot`.
pub(super) fn before_logo(key: &'static str, t: f32, slot: Bounds<Pixels>, window: &mut Window) {
    let Some(set) = WORN.with(|w| w.borrow().1.upgrade().filter(|_| w.borrow().0.0 == key)) else { return };
    // (The card is 456 wide, the logo's slot 72 in its middle, 40 down.)
    let o = point(slot.origin.x - px(456. / 2. - 36.), slot.origin.y - px(40.));
    window.past_the_clip(|window| {
        Card { set: &set, w: 456., h: 0., grown: 1., t, drawn_out: DrawnOut::default(), p: Pen { w: window, o } }.before(key);
    });
}

struct Card<'a> {
    set: &'a Set,
    w: f32,
    h: f32,
    /// How far the decorations have come out (the opening), 0..1.
    grown: f32,
    t: f32,
    /// How what is drawn is drawn out, as one pose goes over into the next.
    drawn_out: DrawnOut,
    p: Pen<'a>,
}

/// What stands on `foot` is drawn on `to` instead, `tall` times as high.
#[derive(Clone, Copy)]
struct DrawnOut {
    foot: (f32, f32),
    to: (f32, f32),
    tall: f32,
}

impl Default for DrawnOut {
    fn default() -> Self {
        DrawnOut { foot: (0., 0.), to: (0., 0.), tall: 1. }
    }
}

/// Where a piece goes: held at `at` by the point `by` of it (shares of its drawing), `wide` across, turned `turn`.
struct Put {
    at: (f32, f32),
    by: (f32, f32),
    wide: f32,
    turn: f32,
    flip: bool,
}

impl Card<'_> {
    /// The `i`th decoration's share of its size as it comes out: one after another, a little past it and back.
    fn grown(&self, i: usize) -> f32 {
        let k = (self.grown * 1.6 - i as f32 * 0.12).clamp(0., 1.);
        if k >= 1. { 1. } else { 1. + 2.4 * (k - 1.).powi(3) + 1.4 * (k - 1.).powi(2) }
    }

    /// How large what goes over the card's top edge may be: smaller where the window leaves less room above it.
    fn room(&self) -> f32 {
        (f32::from(self.p.o.y) / 120.).clamp(0.52, 1.)
    }

    /// Where something `past` wide beyond its hold may come in from on the right: `from`, or nearer where the window
    /// is narrow, so it never crosses the window's buttons and the language under them.
    fn comes_in(&self, from: f32, past: f32) -> f32 {
        from.min(f32::from(self.p.w.viewport_size().width - self.p.o.x) - 160. - past)
    }

    /// What `draw` paints, `a` solid.
    fn faded(&mut self, a: f32, draw: impl FnOnce(&mut Card)) {
        if a >= 1. {
            return draw(self);
        }
        if a <= 0.004 {
            return;
        }
        let (set, w, h, grown, t, drawn_out, o) = (self.set, self.w, self.h, self.grown, self.t, self.drawn_out, self.p.o);
        self.p.w.with_element_opacity(Some(a), |window| draw(&mut Card { set, w, h, grown, t, drawn_out, p: Pen { w: window, o } }));
    }

    /// What `draw` paints of it over the card's top edge: the rest is behind the card.
    fn over_the_edge(&mut self, draw: impl FnOnce(&mut Card)) {
        let (set, w, h, grown, t, drawn_out, o) = (self.set, self.w, self.h, self.grown, self.t, self.drawn_out, self.p.o);
        let view = self.p.w.viewport_size();
        let mask = ContentMask { bounds: Bounds::new(point(px(0.), px(0.)), size(view.width, (o.y + px(1.)).max(px(0.)))) };
        self.p.w.with_content_mask(Some(mask), |window| draw(&mut Card { set, w, h, grown, t, drawn_out, p: Pen { w: window, o } }));
    }

    fn put(&mut self, name: &'static str, put: Put) {
        let Some(piece) = self.set.get(&(name, put.flip)) else { return };
        let k = put.wide / piece.w;
        if k <= 0.01 {
            return;
        }
        let across = if put.flip { 1. - put.by.0 } else { put.by.0 };
        let (dx, dy) = ((0.5 - across) * piece.w * k, (0.5 - put.by.1) * piece.h * k);
        let (sin, cos) = put.turn.sin_cos();
        let (x, y) = (put.at.0 + dx * cos - dy * sin, put.at.1 + dx * sin + dy * cos);
        let (side, d) = (piece.side * k, self.drawn_out);
        let (x, y, high) = (d.to.0 + x - d.foot.0, d.to.1 + (y - d.foot.1) * d.tall, side * d.tall);
        let bounds = Bounds::new(self.p.at(x - side / 2., y - high / 2.), size(px(side), px(high)));
        let pic = piece.pic.clone();
        let _ = self.p.w.paint_turned_image(bounds, put.turn, pic, 0);
    }

    /// A branch held at its foot, swaying.
    fn branch(&mut self, i: usize, name: &'static str, flip: bool, at: (f32, f32), by: (f32, f32), wide: f32, sway: f32) {
        let turn = sway * swing(self.t, i as f32 * 1.7);
        let wide = wide * self.grown(i);
        self.put(name, Put { at, by, wide, turn, flip });
    }

    /// Something hung from the window's top edge by a string, swinging: the longer the slower. `at` is where the
    /// string's end hangs at rest, `across` the share of the drawing it holds.
    fn hung(&mut self, i: usize, name: &'static str, at: (f32, f32), across: f32, wide: f32) {
        let tug = if name == "lantern-carp" { scene::tugs(self.t) } else { 0. };
        let (top, a, (x, y)) = self.string(i, at);
        let g = self.grown(i);
        self.p.line(&[(at.0, top), (x, y + 2.)], 1.3, 0xc08a3e, 0.9 * self.grown);
        if name == "lantern-carp" && scene::swims(self.t) {
            return;
        }
        self.put(name, Put { at: (x, y), by: (across, 0.004), wide: wide * g, turn: tug - a * 1.5, flip: false });
    }

    /// The `i`th string from the window's top edge: that edge, how it leans, and where its end is now.
    fn string(&self, i: usize, at: (f32, f32)) -> (f32, f32, (f32, f32)) {
        string(self.t, f32::from(self.p.o.y), i, at)
    }

    /// The end of the carp's string now, and how the carp hangs on it.
    fn carp_string(&self) -> ((f32, f32), f32) {
        let (_, a, end) = self.string(1, (self.w + 104., 110.));
        (end, -a * 1.5)
    }

    /// Something light, turning as it comes down beside the card: `each` is a name and how wide it is.
    fn drifting(&mut self, n: usize, fall: f32, each: &[(&'static str, f32)]) {
        for i in 0..n {
            let (x, y, u, a) = self.falling(i, fall + (i % 3) as f32 * 1.6);
            let (name, wide) = each[i % each.len()];
            let turn = i as f32 * 1.3 + u * 5. + (u * 11. + i as f32).sin() * 0.8;
            self.put(name, Put { at: (x, y), by: (0.5, 0.5), wide: wide * a, turn, flip: false });
        }
    }

    fn paint(&mut self, key: &str) {
        match key {
            "sakura" => self.sakura(),
            "tet" => self.tet(),
            "midautumn" => self.midautumn(),
            "autumn" => self.autumn(),
            "valentine" => self.valentine(),
            "halloween" => self.halloween(),
            "summer" => self.summer(),
            "party" => self.party(),
            _ => {}
        }
        self.behind(key);
    }

    /// Things falling on both sides of the card, clear of its words: the `i`th's place, how far down it is (0..1) and
    /// how solid (coming in at the top, going at the foot).
    fn falling(&self, i: usize, fall: f32) -> (f32, f32, f32, f32) {
        // (`fall` sets the seasons apart: no two have their bits at the same places.)
        let k = i as f32 + (fall * 7.31).fract() * 40.;
        let u = (self.t / fall + k * 0.618).fract();
        let side = (k * 0.381).fract();
        let x = if i % 2 == 0 { 18. - side * 108. } else { self.w - 18. + side * 108. };
        let x = x + 20. * (u * TAU * 1.2 + k).sin();
        let a = (u * 7.).min((1. - u) * 5.).clamp(0., 1.) * self.grown;
        (x, -30. + u * (self.h + 50.), u, a)
    }

    fn sakura(&mut self) {
        let w = self.w;
        // One bough each side of the corner, their cut ends under a bunch of flowers.
        self.branch(0, "sakura-bough", false, (w + 32., -14.), (0.997, 0.127), 232., 0.02);
        self.branch(1, "sakura-spray", false, (w + 22., -18.), (0.183, 0.005), 112., 0.045);
        self.branch(2, "sakura-bunch", false, (w + 24., -12.), (0.5, 0.5), 84., 0.03);
        self.branch(3, "sakura-spray", true, (-8., -18.), (0.183, 0.005), 92., 0.05);
        self.branch(4, "sakura-bunch", true, (-8., -14.), (0.5, 0.5), 66., 0.035);
        self.drifting(13, 9., &[("petal-1", 11.), ("petal-2", 13.), ("petal-1", 9.)]);
    }

    fn tet(&mut self) {
        let w = self.w;
        // What hangs from the boughs goes behind them.
        for (i, (name, x, y, wide)) in [("tet-lantern", w + 44., 10., 72.), ("tet-crackers", -30., 4., 48.), ("envelope", w - 30., 38., 30.)].into_iter().enumerate() {
            let turn = 0.08 * swing(self.t, i as f32 * 2.) + if name == "envelope" { 0.06 } else { 0. };
            let g = self.grown(2 + i);
            if name == "envelope" {
                self.p.line(&[(x, y - 34.), (x, y + 3.)], 1.3, 0xe0a83c, self.grown);
            } else if name == "tet-lantern" {
                let breath = 0.85 + 0.15 * (self.t * 2.1).sin();
                self.p.glow(x, y + wide * 0.62, wide * 1.1, 0xff7a3c, 0.3 * breath * g);
            }
            self.put(name, Put { at: (x, y), by: (0.5, 0.01), wide: wide * g, turn, flip: false });
        }
        self.branch(0, "tet-bough", false, (w + 54., -28.), (1., 0.23), 246., 0.018);
        self.branch(1, "tet-bough", true, (-36., -18.), (1., 0.23), 176., 0.024);
        self.branch(5, "tet-bunch", false, (w + 50., -28.), (0.5, 0.5), 84., 0.03);
        self.branch(6, "tet-bunch", true, (-32., -18.), (0.5, 0.5), 60., 0.035);
        self.drifting(11, 10.6, &[("gold-petal", 14.), ("gold-petal", 11.)]);
    }

    fn midautumn(&mut self) {
        let w = self.w;
        let (rx, ry) = scene::rabbit(f32::from(self.p.o.y));
        for (i, (name, x, y, across, wide, hue)) in [
            ("lantern-star", -96., 66., 0.5, 128., 0xffa53cu32),
            ("lantern-carp", w + 104., 110., 0.51, 156., 0xff7a3c),
            ("lantern-rabbit", rx, ry, 0.54, 92., 0xffe2b0),
            ("lantern-lotus", -4., -56., 0.5, 92., 0xff9ab4),
        ]
        .into_iter()
        .enumerate()
        {
            let g = self.grown(i);
            let breath = 0.85 + 0.15 * (self.t * 2.1 + i as f32).sin();
            let middle = if name == "lantern-rabbit" { 0.95 } else { 0.55 };
            // (The carp takes its light along.)
            let home = if name == "lantern-carp" { 1. - scene::swum(self.t) } else { 1. };
            self.p.glow(x, y + wide * middle, wide * 0.95, hue, 0.3 * breath * g * home);
            self.hung(i, name, (x, y), across, wide);
        }
        // Fireflies round them.
        for i in 0..9 {
            let k = i as f32;
            let side = if i % 2 == 0 { -58. } else { w + 58. };
            let x = side + 58. * (self.t * (0.21 + 0.03 * (k % 3.)) + k * 2.1).sin();
            let y = self.h * (0.42 + 0.06 * k) + 26. * (self.t * 0.4 + k * 1.3).cos();
            let a = (0.5 + 0.5 * (self.t * 1.5 + k * 2.4).sin()).powi(2) * self.grown;
            self.p.glow(x, y, 13., 0xffd75e, 0.8 * a);
            self.p.dot(x, y, 1.6, 0xfff3b8, a);
        }
    }

    fn autumn(&mut self) {
        let (w, h) = (self.w, self.h);
        self.branch(0, "maple-bough", false, (-46., -18.), (0., 0.42), 216., 0.02);
        self.branch(1, "maple-bunch", false, (-42., -18.), (0.5, 0.46), 84., 0.03);
        let g = self.grown(3);
        self.put("mushrooms", Put { at: (w - 8., h + 2.), by: (0.5, 0.99), wide: 108. * g, turn: 0., flip: false });
        // Fallen leaves, heaped at the card's foot.
        for i in 0..24 {
            let k = i as f32;
            let out = (k * 0.618).fract();
            let x = if i % 2 == 0 { -26. + out * 96. } else { w + 30. - out * 86. };
            let heap = 1. - (out - 0.32).abs() * 1.35;
            let y = h + 5. - heap.max(0.) * if i % 2 == 0 { 30. } else { 12. } * (k * 0.271).fract();
            let (name, wide) = [("leaf-maple", 34.), ("leaf-oak", 21.), ("leaf-ginkgo", 27.), ("leaf-maple", 29.)][i % 4];
            self.put(name, Put { at: (x, y), by: (0.5, 0.5), wide: wide * self.grown(3 + i / 6), turn: k * 2.4, flip: false });
        }
        for (x, turn) in [(12., 0.5), (-16., -0.9)] {
            let g = self.grown(5);
            self.put("acorn", Put { at: (x, h + 4.), by: (0.5, 0.5), wide: 15. * g, turn, flip: false });
        }
        self.drifting(9, 8., &[("leaf-maple", 27.), ("leaf-ginkgo", 21.), ("leaf-oak", 17.)]);
    }

    fn valentine(&mut self) {
        let (w, h) = (self.w, self.h);
        for (i, (name, x, y, wide, side)) in [
            ("heart-cream", -112., 142., 72., 0.),
            ("heart-pink", -26., 118., 84., 0.),
            ("heart-red", -76., 214., 98., 0.),
            ("heart-pink", w + 104., 176., 74., 1.),
            ("heart-red", w + 40., 124., 90., 1.),
        ]
        .into_iter()
        .enumerate()
        {
            let k = i as f32;
            let g = self.grown(i);
            let drift = swing(self.t * 0.8, k * 1.9);
            let (x, y) = (x + 6. * drift, y + 7. * (self.t * 1.05 + k * 1.4).sin() + (1. - g) * 120.);
            // Its string, slack, down to the knot at the card's side.
            let (tx, ty) = (side * w, h * 0.7);
            let slack = if side == 0. { -14. } else { 14. } + 5. * drift;
            let string: Vec<_> = (0..=18)
                .map(|j| {
                    let u = j as f32 / 18.;
                    let curl = (u * TAU).sin() * 5. * (1. - u);
                    (x + (tx - x) * u * u + slack * 4. * u * (1. - u) + curl, y + (ty - y) * u)
                })
                .collect();
            self.p.line(&string, 1.3, 0xffd9e2, 0.8 * g);
            self.put(name, Put { at: (x, y), by: (0.5, 0.985), wide: wide * g, turn: 0.07 * drift, flip: false });
        }
        for x in [0., w] {
            let turn = 0.06 * swing(self.t * 0.8, x);
            self.put("bow", Put { at: (x, h * 0.7), by: (0.507, 0.366), wide: 44. * self.grown, turn, flip: false });
        }
        for i in 0..8 {
            let (x, y, _, a) = self.falling(i, 10.);
            rings_a::heart_full(&mut self.p, x, self.h - y, (3.6 + (i % 3) as f32) * a, 0., (0xff5c86, 0xffa0b6, 0xffedec), 0.85 * a);
        }
    }

    fn halloween(&mut self) {
        let (w, h) = (self.w, self.h);
        let g = self.grown(0);
        self.put("web", Put { at: (5., 5.), by: (0., 0.), wide: 126. * g, turn: 0., flip: false });
        // The spider on its thread, letting itself down from a knot of the web and climbing up again.
        let long = (28. + 14. * swing(self.t * 0.7, 0.)) * g;
        let a = 0.09 * (self.t * 1.7).sin();
        let (x, y) = (75.6 + long * a.sin(), 62. + long * a.cos());
        self.p.line(&[(75.6, 62.), (x, y + 2.)], 1., if crate::theme::light() { 0x5c547a } else { 0xd9d2e8 }, 0.8 * self.grown);
        self.put("spider", Put { at: (x, y), by: (0.5, 0.015), wide: 32. * g, turn: -a, flip: false });
        for (i, (name, x, wide)) in [("pumpkin-a", w + 12., 136.), ("pumpkin-b", -8., 80.)].into_iter().enumerate() {
            let g = self.grown(2 + i);
            let k = i as f32 * 2.;
            let flame = 0.8 + 0.13 * (self.t * 7.3 + k).sin() + 0.07 * (self.t * 17. + k).sin();
            self.p.glow(x, h - wide * 0.3, wide * 1.15, 0xff8a1e, 0.42 * flame * g);
            self.put(name, Put { at: (x, h + 12.), by: (0.5, 1.), wide: wide * g, turn: 0., flip: false });
            self.p.glow(x, h + 12. - wide * 0.3, wide * 0.4, 0xffd04a, 0.38 * flame * g);
        }
        let (gx, gy) = (w + 92. + 16. * swing(self.t * 0.5, 0.), h * 0.52 + 13. * (self.t * 1.1).sin());
        let g = self.grown(4);
        self.put("ghost", Put { at: (gx, gy), by: (0.5, 0.5), wide: 70. * g, turn: 0.08 * swing(self.t * 0.7, 2.), flip: false });
        for (i, (x, y, reach, wide)) in [(-104., 150., 46., 25.), (w + 104., 92., 44., 21.), (-60., 300., 40., 18.)].into_iter().enumerate() {
            let k = i as f32;
            let v = self.t * (0.42 + 0.06 * k) + k * 1.9;
            self.bat((x + reach * v.cos(), y + 34. * (v * 1.6).sin()), wide * self.grown(2 + i), k, 0.16 * -v.sin());
        }
    }

    /// A bat, its body `wide` across, leaning `lean`: it beats its wings, faster down than up, and bobs with them.
    fn bat(&mut self, at: (f32, f32), wide: f32, phase: f32, lean: f32) {
        let beat = (self.t * 2.3 + phase * 0.37).fract();
        let beat = if beat < 0.38 { (beat / 0.38 * TAU / 2.).cos() } else { -((beat - 0.38) / 0.62 * TAU / 2.).cos() };
        let (x, y) = (at.0, at.1 - wide * 0.14 * -beat);
        let (sin, cos) = lean.sin_cos();
        for (side, flip) in [(-1., false), (1., true)] {
            let (dx, dy) = (side * wide * 0.31, wide * 0.03);
            let shoulder = (x + dx * cos - dy * sin, y + dx * sin + dy * cos);
            // (Up is clockwise for the left wing.)
            let turn = lean - side * (0.08 + 0.5 * beat);
            self.put("bat-wing", Put { at: shoulder, by: (0.894, 0.643), wide: wide * 1.45, turn, flip });
        }
        self.put("bat-body", Put { at: (x, y), by: (0.5, 0.6), wide, turn: lean, flip: false });
    }

    fn summer(&mut self) {
        let (w, h) = (self.w, self.h);
        CARD_FOOT.set(h);
        for (n, (flip, x, y, k)) in [(false, w + 34., -30., 0.47), (true, -30., -26., 0.4)].into_iter().enumerate() {
            let i = n * 3;
            self.branch(i, "palm-back", flip, (x, y), (0.934, 0.047), 234. * k, 0.03);
            self.branch(i + 1, "palm-mid", flip, (x, y), (0.944, 0.135), 391. * k, 0.026);
            self.branch(i + 2, "palm-front", flip, (x, y), (0.578, 0.068), 162. * k, 0.045);
        }
        for (i, (x, y, wide, turn)) in [(w + 22., -20., 98., 0.1), (-24., -18., 74., -0.5)].into_iter().enumerate() {
            let turn = turn + 0.02 * swing(self.t, i as f32);
            self.put("hibiscus", Put { at: (x, y), by: (0.4, 0.52), wide: wide * self.grown(1 + i * 3), turn, flip: false });
        }
        self.crab();
        // A heap of sand at each foot of the card: the ball lies in the hollow of one, the starfish on the other.
        self.put("sand", Put { at: (w + 34., h - 3.), by: (0.497, 0.13), wide: 170. * self.grown(4), turn: 0., flip: false });
        self.put("sand-low", Put { at: (-20., h + 12.), by: (0.42, 1.), wide: 124. * self.grown(5), turn: 0., flip: false });
        if !scene::ball_away(self.t) {
            let (at, turn) = self.ball_rest();
            self.beach_ball(at, 37. * self.grown(4), turn);
        }
        self.put("starfish", Put { at: (-2., h - 11.), by: (0.5, 0.5), wide: 52. * self.grown(5), turn: -0.2, flip: false });
    }

    /// The ball in its hollow, rocked by the breeze: it turns as far as it goes, and rises a little to each side.
    fn ball_rest(&self) -> ((f32, f32), f32) {
        let off = 5. * swing(self.t * 0.55, 0.);
        ((self.w + 34. + off, CARD_FOOT.get() - 37. - 0.05 * off * off), off / 37.)
    }

    fn beach_ball(&mut self, at: (f32, f32), half: f32, turn: f32) {
        self.put("beach-ball", Put { at, by: (0.5, 0.5), wide: 2. * half, turn, flip: false });
        self.put("ball-light", Put { at, by: (0.5, 0.5), wide: 2. * half, turn: 0., flip: false });
    }

    /// The crab goes along the card's top edge and stops now and then to wave its claws.
    fn crab(&mut self) {
        let u = (self.t / 9.).fract();
        let ease = |u: f32| u * u * (3. - 2. * u);
        let (along, walks) = match u {
            u if u < 0.28 => (ease(u / 0.28), true),
            u if u < 0.5 => (1., false),
            u if u < 0.78 => (1. - ease((u - 0.5) / 0.28), true),
            _ => (0., false),
        };
        let (step, g) = (self.t * 13., self.grown(3));
        // (It makes room for the ball, and claps from the side.)
        let aside = scene::crab_aside(self.t);
        let (step, walks) = (step + 6. * aside, walks && aside == 0. || aside > 0. && aside < 1.);
        let x = self.w * 0.5 + (along - 0.5) * 82. * (1. - aside) - 104. * aside;
        let (bob, lean) = if walks { (1.3 * step.sin().abs(), 0.05 * step.sin()) } else { (0.5 * (self.t * 2.2).sin(), 0.) };
        let wide = 46. * g;
        // (Its shell's middle; the feet stay on the edge while the shell bobs.)
        let (cx, cy) = (x, 3. - wide * 0.571 - bob);
        self.put("crab-legs", Put { at: (cx, cy + bob + wide * 0.327), by: (0.5, 0.5), wide: wide * 1.118, turn: -lean * 1.4, flip: false });
        for (side, flip, k) in [(-1., false, 0.), (1., true, 1.6)] {
            let wave = if walks { 0.1 * (step * 0.5 + k).sin() } else { 0.2 * (self.t * 6. + k).sin() + 0.24 * aside * (self.t * 21.).sin() };
            let at = (cx + side * wide * 0.447, cy + wide * 0.052);
            self.put("crab-claw", Put { at, by: (0.896, 0.882), wide: wide * 0.455, turn: lean + wave, flip });
        }
        self.put("crab-body", Put { at: (cx, cy), by: (0.5, 0.65), wide, turn: lean, flip: false });
    }

    /// A bit of coloured paper, tumbling.
    fn paper(&mut self, (x, y): (f32, f32), turn: f32, tumble: f32, hue: u32, a: f32) {
        let (sin, cos) = turn.sin_cos();
        let flat = 0.25 + 0.75 * tumble.cos().abs();
        let at = |dx: f32, dy: f32| (x + dx * cos - dy * flat * sin, y + dx * sin + dy * flat * cos);
        self.p.shape(&[at(-4., -2.6), at(4., -2.6), at(4., 2.6), at(-4., 2.6)], hue, 0.92 * a);
    }

    /// A firework, `q` of its life after it opens, `reach` wide each way.
    fn firework(&mut self, (x, y): (f32, f32), q: f32, reach: f32, hue: u32, seed: f32) {
        let open = 1. - (1. - q).powi(4);
        let a = (1. - q).powf(1.3) * self.grown;
        let grow = reach / 78.;
        self.p.glow(x, y, reach * 1.7, hue, 0.5 * (1. - q).powi(2) * self.grown);
        self.p.glow(x, y, 26. * grow, 0xfff6d8, (1. - q * 3.).max(0.) * self.grown);
        // Each spark draws a tail that thins behind it and hangs as it falls. (The tails' pieces of one strength are one
        // shape: a line each, some thousand of them, cost more to draw than all the rest of the screen.)
        for (count, far, c, fat) in [(26, 1., hue, 2.6), (18, 0.7, 0xfff0c4, 2.1), (11, 0.4, hue, 1.9)] {
            let mut tails: [Vec<[(f32, f32); 4]>; 4] = Default::default();
            let mut heads = Vec::with_capacity(count);
            for j in 0..count {
                // (No two sparks as long, nor as far apart.)
                let r = |s: f32| ((j as f32 * 12.9898 + seed * 78.233 + far * 37.7 + s).sin() * 43_758.547).fract().abs();
                let ang = TAU * (j as f32 + 0.5 * far + 0.7 * (r(1.) - 0.5)) / count as f32 + seed;
                let long = far * (0.7 + 0.3 * r(2.));
                let at = |e: f32| {
                    let e = e.max(0.);
                    (x + ang.cos() * reach * long * e, y + ang.sin() * reach * long * e + 34. * q * q * e)
                };
                let tail = 0.5 * (1. - 0.6 * q);
                for (k, piece) in tails.iter_mut().enumerate() {
                    let (from, to) = (at(open - tail * k as f32 / 4.), at(open - tail * (k + 1) as f32 / 4.));
                    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                    let long = dx.hypot(dy);
                    if long > 0.05 {
                        // Half its width to each side, thinner at the tail's end.
                        let side = |k: usize| 0.5 * fat * (0.35 + 0.65 * (1. - k as f32 / 4.)) / long;
                        let (a, b) = (side(k), side(k + 1));
                        piece.push([(from.0 - dy * a, from.1 + dx * a), (from.0 + dy * a, from.1 - dx * a), (to.0 + dy * b, to.1 - dx * b), (to.0 - dy * b, to.1 + dx * b)]);
                    }
                }
                let (sx, sy) = at(open);
                let blink = 0.65 + 0.35 * (self.t * 14. + j as f32 * 2.).sin();
                heads.push((sx, sy, blink));
            }
            for (k, piece) in tails.iter().enumerate() {
                self.p.quads(piece, c, a * (1. - k as f32 / 4.));
            }
            for (x, y, blink) in heads {
                self.p.dot(x, y, fat * 0.85, 0xffffff, a * blink);
            }
        }
    }

    fn party(&mut self) {
        let (w, h) = (self.w, self.h);
        const HUES: [u32; 5] = [0xffd257, 0xff6f9c, 0x74c8ff, 0xb48cff, 0x7fe8b0];
        for i in 0..6 {
            let k = i as f32;
            let every = 4.2;
            let n = (self.t / every + k * 0.29).floor();
            let u = (self.t / every + k * 0.29).fract();
            let r = |s: f32| ((n * 12.9898 + k * 78.233 + s).sin() * 43_758.547).fract().abs();
            let side = if i % 2 == 0 { -1. } else { 1. };
            let x = w * 0.5 + side * (w * 0.5 + 40. + 60. * r(1.));
            let y = h * (0.06 + 0.4 * r(2.));
            let hue = HUES[(r(3.) * 5.) as usize % 5];
            // It goes up, then opens.
            if u < 0.18 {
                let up = u / 0.18;
                let at = |q: f32| (x, h + 30. + (y - h - 30.) * (1. - (1. - q).powi(2)));
                for q in 0..6 {
                    let far = q as f32 * 0.035;
                    self.p.line(&[at((up - far - 0.035).max(0.)), at((up - far).max(0.))], 2.6 - 0.35 * q as f32, 0xffe0a0, (0.9 - 0.15 * q as f32) * self.grown);
                }
                let (hx, hy) = at(up);
                self.p.glow(hx, hy, 12., 0xffd98a, 0.8 * self.grown);
                continue;
            }
            let q = (u - 0.18) / 0.82;
            self.firework((x, y), q, 62. + 34. * r(4.), hue, r(5.) * 6.);
        }
        // The poppers at the card's foot: they jump as they go off, throwing paper up beside the card.
        for (i, (x, side, flip)) in [(8., -1., true), (w - 8., 1., false)].into_iter().enumerate() {
            let every = 3.8;
            let u = ((self.t + i as f32 * 1.9) / every).fract() * every;
            let n = ((self.t + i as f32 * 1.9) / every).floor();
            let kick = if u < 0.5 { (-u * 9.).exp() } else { 0. };
            let g = self.grown(i);
            let foot = (x - side * 6. * kick, h - 12. + 5. * kick);
            let mouth = (foot.0 + side * 29. * g, foot.1 - 55. * g);
            for j in 0..16 {
                let r = |s: f32| ((n * 7.77 + j as f32 * 37.3 + i as f32 * 11. + s).sin() * 43_758.547).fract().abs();
                let age = u / (1.5 + 0.9 * r(1.));
                if age >= 1. {
                    continue;
                }
                // Thrown hard, then held by the air, then down.
                let push = 1. - (1. - age).powi(4);
                let (dx, dy) = (side * (4. + 70. * r(2.)) * push, -(120. + 190. * r(3.)) * push + 130. * age * age);
                let a = (1. - age).min(0.3) / 0.3 * g;
                let (px, py) = (mouth.0 + dx + 5. * (age * 9. + r(4.) * 6.).sin(), mouth.1 + dy);
                if j < 3 {
                    let turn = age * 4. * (r(5.) - 0.5) + r(6.) * 1.6 - 0.8;
                    self.put("streamer", Put { at: (px, py), by: (0.5, 0.5), wide: 19. * a, turn, flip: j == 1 });
                    continue;
                }
                self.paper((px, py), age * 9. + r(4.) * 6., age * 23. + r(5.) * 6., HUES[j % 5], a);
            }
            if u < 0.3 {
                self.p.glow(mouth.0, mouth.1, 46., 0xffe9a8, (1. - u / 0.3).powi(2) * 0.9 * g);
            }
            self.put("popper", Put { at: foot, by: (0.108, 0.785), wide: 92. * g, turn: 0.04 * swing(self.t, i as f32) - side * (0.25 + 0.16 * kick), flip });
        }
        // Paper bits coming down.
        for i in 0..18 {
            let (x, y, u, a) = self.falling(i, 7. + (i % 4) as f32);
            self.paper((x, y), u * 9. + i as f32, u * 23. + i as f32, HUES[i % 5], a);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_season_reads_its_pieces() {
        for key in ["sakura", "tet", "midautumn", "autumn", "valentine", "halloween", "summer", "party", "xmas", "winter"] {
            let set = super::read(key, false);
            assert_eq!(set.len(), super::pieces(key).len(), "{key}");
            for ((name, _), piece) in &set {
                assert!(piece.w <= piece.side && piece.h <= piece.side, "{name}");
            }
        }
    }
}
