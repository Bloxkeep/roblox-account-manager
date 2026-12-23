// The mini window's face: one bar of smoked glass that says how the accounts are. Pressed, it grows to its sides and the
// words slide out from behind the faces that stand in it, one after another: a name, its game. With many accounts it grows
// no wider than with a few: faces alone, rolled on with the wheel, and the words of the one under the mouse. What is asked before everything is closed is
// asked in the bar as well. Only the drawing is here; what it does is mini.rs's.
use std::rc::Rc;

use gpui_kit::{prelude::*, *};

use crate::pages::stats::oklch;
use crate::{kit::*, theme::*};

pub const BAR: f32 = 54.;
/// Room round the bar for its shadow; a click there is still the bar's.
pub const ROOM: f32 = 14.;
const FACE: f32 = 28.;
const PAD: f32 = 16.;
const WORDS: f32 = 132.;
/// Between two faces at rest.
const NEAR: f32 = 8.;
/// More than this many accounts: faces alone, in the room these many take, and the words of one of them.
pub const FEW: usize = 4;
/// One face's room in a row of many, the words' beside it, and "1–12 / 30".
const MANY: f32 = 40.;
const NAMED: f32 = 164.;
const TALLY: f32 = 76.;
const KNOB: f32 = 36.;
const KNOBS: f32 = KNOB * 3.;
/// Where the memory stands in the open bar, and the name of the button under the mouse.
const SLOT: f32 = 112.;
/// The window's width goes in steps, so that an account more doesn't size it again.
const STEP: f32 = 320.;
/// The "RAM" mark before the memory.
const TAG: f32 = 38.;
/// A game's icon on its player's face.
const GAME: f32 = 15.;
/// How much further the icon reaches when it stands beside the face.
const BESIDE: f32 = 23.;
const PLAYING: u32 = 0x3ddc84;
const MEMORY: u32 = 0xb388ff;

pub struct Who {
    pub id: String,
    pub face: Option<ImageSource>,
    /// Its game's.
    pub icon: Option<ImageSource>,
    /// That game's hue.
    pub hue: f32,
    pub name: String,
    pub note: String,
    pub ram: String,
    /// Dropped from its game.
    pub bad: bool,
    /// Being closed.
    pub off: bool,
    /// How much of its face is there (it pops up as it comes).
    pub pop: f32,
}

/// What the mouse is on.
#[derive(Clone, PartialEq)]
pub enum Over {
    Who(String),
    Home,
    Off,
    Hide,
}

pub enum Did {
    /// The bar itself pressed.
    Press,
    Over(Over, bool),
    Show(String),
    Close(String),
    /// The wheel: this many faces on (or back).
    Roll(f32),
    Home,
    Off,
    Hide,
    Remember,
    No,
    Yes,
}
pub type Tell = Rc<dyn Fn(Did, &mut Window, &mut App)>;

pub struct Ask {
    pub title: String,
    pub more: String,
    pub again: String,
    pub no: String,
    pub yes: String,
    pub remember: bool,
}

pub struct Bar {
    pub who: Vec<Who>,
    /// With no account to show: an icon in the faces' place.
    pub lead: &'static str,
    /// "3 playing", and the memory they take.
    pub head: String,
    pub ram: String,
    pub open: bool,
    pub asking: bool,
    pub ask: Ask,
    pub over: Option<Over>,
    /// With many accounts: the one whose words are shown, and the first one seen.
    pub named: Option<String>,
    pub from: usize,
    /// The drop of glass: which one it is, and what it is (or was last) on.
    pub drop: Option<(usize, Over)>,
    pub can_close: bool,
    /// The names of the three buttons at its end.
    pub names: [String; 3],
    /// How far the screen goes to the left and right of the bar's middle at rest.
    pub reach: (f32, f32),
    /// Its window put somewhere else under it: how often, and where the bar's middle stood in it then.
    pub moves: (usize, f32),
    /// How far it has come, and how it is carried.
    pub now: super::life::Now,
}

/// The bar's widths, and where its middle stands (from the window's) as it is now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    pub rest: f32,
    pub full: f32,
    pub ask: f32,
    pub now: f32,
    pub dx: f32,
    /// The window that holds it in every state.
    pub window: f32,
    head: f32,
    faces: f32,
    cells: f32,
    /// How wide the words beside a face are (narrower on a small screen).
    words: f32,
    /// How many faces are seen at once, when they are many.
    pub seen: usize,
}

fn wide(window: &Window, text: &str, size: f32, weight: FontWeight) -> f32 {
    if text.is_empty() {
        return 0.;
    }
    let mut font = crate::theme::ui_font();
    font.weight = weight;
    font.features = tnum();
    let run = TextRun { len: text.len(), font, color: on_glass(1.), background_color: None, underline: None, strikethrough: None };
    f32::from(window.text_system().shape_line(SharedString::from(text.to_string()), px(size), &[run], None).width).ceil()
}

/// How far the bar's middle moves so that a bar this wide stays on the screen.
fn aside(width: f32, reach: (f32, f32), most: f32) -> f32 {
    let (from, to) = (reach.0 + 8. + width / 2., reach.1 - 8. - width / 2.);
    if from > to { 0. } else { 0f32.clamp(from, to).clamp(-most, most) }
}

impl Bar {
    fn few(&self) -> bool {
        self.who.len() <= FEW
    }

    pub fn sizes(&self, window: &Window) -> Sizes {
        let n = self.who.len();
        let bad = self.who.iter().filter(|w| w.bad).count();
        let faces = if n == 0 { 18. + 4. } else { n.min(FEW) as f32 * (FACE + NEAR) };
        let head = wide(window, &self.head, T_SEC, FontWeight::NORMAL) + if bad > 0 { 34. + 9. * bad.to_string().len() as f32 } else { 0. };
        let ram = wide(window, &self.ram, T_M, FontWeight::NORMAL);
        let rest = PAD * 2. + faces + 8. + head + if ram > 0. { 30. + ram } else { 0. } + if ram > 0. { TAG } else { 0. } + 8.;
        let ends = 18. + SLOT + 10. + KNOBS + PAD - 6.;
        let most = (self.reach.1 - self.reach.0 - 32.).max(480.);
        let cells = |n: usize| n as f32 * (FACE + 32. + WORDS) - 10.;
        let room = cells(FEW).min(most - PAD - ends);
        // (Never wider than a few accounts with their words: what doesn't fit is rolled to.)
        let (had, words_w, seen) = if n == 0 {
            (faces + 8. + head, 0., 0)
        } else if self.few() {
            let had = cells(n).min(room);
            (had, WORDS - (cells(n) - had) / n as f32, n)
        } else {
            let all = n as f32 * MANY + NAMED;
            if all <= room { (all, 0., n) } else { (room, 0., (((room - NAMED - TALLY) / MANY) as usize).clamp(1, n)) }
        };
        let full = PAD + had + ends;
        let words = wide(window, &self.ask.title, T_M, FontWeight::SEMIBOLD).max(wide(window, &self.ask.more, T_S, FontWeight::NORMAL));
        let ask = PAD + 8. + words + 28. + 26. + wide(window, &self.ask.again, T_M, FontWeight::NORMAL) + 24. + self.pill_w(window, &self.ask.no) + 8. + self.pill_w(window, &self.ask.yes) + 10.;
        let now = if self.asking { ask } else if self.open { full } else { rest };
        let widest = full.max(ask).max(PAD + cells(FEW) + ends);
        let holds = ((widest * 2. - rest.min(200.) + ROOM * 2.) / STEP).ceil() * STEP;
        Sizes { rest, full, ask, now, dx: aside(now, self.reach, (holds - now) / 2. - ROOM), window: holds, head, faces, cells: had, words: words_w, seen }
    }

    fn pill_w(&self, window: &Window, text: &str) -> f32 {
        wide(window, text, T_M, FontWeight::MEDIUM) + 30.
    }
}

fn quiet() -> Hsla {
    on_glass(0.6)
}

fn red() -> Hsla {
    rgb(0xff8d86).into()
}

/// A line whose figures stand out and whose other words stand back.
fn figures(text: String, rest: f32, tone: Hsla) -> Div {
    let digit = |ch: char| ch.is_ascii_digit() || matches!(ch, ',' | '.');
    let from = text.find(|ch: char| ch.is_ascii_digit()).unwrap_or(0);
    let to = text[from..].find(|ch: char| !digit(ch)).map_or(text.len(), |n| from + n);
    let part = |words: &str, tone: Hsla| (!words.is_empty()).then(|| div().flex_none().whitespace_nowrap().text_color(tone).child(words.to_string()));
    div().flex().flex_none().children(part(&text[..from], on_glass(rest))).children(part(&text[from..to], tone)).children(part(&text[to..], on_glass(rest)))
}

fn portrait(w: &Who, size: f32) -> AnyElement {
    let dim = w.bad || w.off;
    match w.face.clone() {
        Some(pic) => img(pic).size(px(size)).flex_none().rounded_full().object_fit(ObjectFit::Cover).when(dim, |d| d.opacity(0.45)).into_any_element(),
        // (The glass is dark in every theme, and so is the ground of a face without its picture.)
        None => face(&w.name, None, size).rounded_full().bg(rgb(0x3b3b40)).text_color(on_glass(0.85)).when(dim, |d| d.opacity(0.45)).into_any_element(),
    }
}

/// Its game's colour: as a ground under white words, and as a mark. Red is only for one dropped from its game.
fn ground(w: &Who) -> Hsla {
    oklch(0.54, 0.15, w.hue, 1.)
}
fn mark(w: &Who) -> Hsla {
    if w.bad {
        return rgb(0xff4d46).into();
    }
    oklch(0.75, 0.16, w.hue, 1.)
}

/// The face with its game's icon: on its corner, and as the bar opens (`k`) grown and moved out beside it.
fn player(w: &Who, k: f32) -> Div {
    let to = |a: f32, b: f32| a + (b - a) * k;
    let icon = w.icon.clone().filter(|_| !w.bad && !w.off);
    if w.pop < 0.999 || w.pop > 1.001 {
        // (On its way it is its face alone, about its own middle; the icon comes on it at the end.)
        let size = FACE * w.pop;
        let ring = !w.off && !w.bad;
        return div()
            .relative()
            .flex_none()
            .h(px(FACE))
            .w(px(if icon.is_some() { to(FACE, FACE + BESIDE) } else { FACE }))
            .opacity((w.pop * 1.6).min(1.))
            .child(
                div()
                    .absolute()
                    .left(px((FACE - size) / 2.))
                    .top(px((FACE - size) / 2.))
                    .size(px(size))
                    .when(ring, |d| d.child(div().absolute().inset(px(-2.5)).rounded_full().border_2().border_color(mark(w))))
                    .child(portrait(w, size)),
            )
            .children(icon.map(|pic| gamed(pic, k, ((w.pop - 0.4) / 0.6).max(0.))));
    }
    div().relative().flex_none().h(px(FACE)).w(px(if icon.is_some() { to(FACE, FACE + BESIDE) } else { FACE })).when(!w.off && !w.bad, |d| d.child(div().absolute().left(px(-2.5)).top(px(-2.5)).size(px(FACE + 5.)).rounded_full().border_2().border_color(mark(w)))).child(portrait(w, FACE)).children(icon.map(|pic| gamed(pic, k, 1.)))
}

/// The game's icon on its player's face; `pop`: how much of it is there.
fn gamed(pic: ImageSource, k: f32, pop: f32) -> Div {
    let to = |a: f32, b: f32| a + (b - a) * k;
    let whole = to(GAME, FACE) + 3.;
    let (size, room) = (to(GAME, FACE) * pop, whole * pop);
    div()
        .absolute()
        .left(px(to(14., BESIDE - 1.5) + (whole - room) / 2.))
        .top(px(to(13., -1.5) + (whole - room) / 2.))
        .size(px(room))
        .rounded(px(size * 0.28 + 1.5))
        .bg(rgb(0x121214))
        .flex()
        .items_center()
        .justify_center()
        .child(img(pic).size(px(size)).rounded(px(size * 0.28)).object_fit(ObjectFit::Cover))
}

/// The memory after its mark, as the app's status bar shows it.
fn memory(text: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(7.))
        .child(div().flex_none().h(px(17.)).px(px(5.)).rounded(px(5.)).flex().items_center().text_size(px(10.)).font_weight(FontWeight::BOLD).bg(Hsla::from(rgb(MEMORY)).opacity(0.24)).text_color(rgb(MEMORY)).child("RAM"))
        .child(figures(text, 0.6, on_glass(1.)))
}

/// Tells of a click on something in the bar, and not of the bar's own.
fn press(d: Stateful<Div>, tell: &Tell, did: impl Fn() -> Did + 'static) -> Stateful<Div> {
    let tell = tell.clone();
    d.cursor_pointer().on_click(move |_, window, cx| {
        cx.stop_propagation();
        tell(did(), window, cx);
    })
}

fn hover(d: Stateful<Div>, tell: &Tell, what: Over) -> Stateful<Div> {
    let tell = tell.clone();
    d.on_hover(move |on, window, cx| tell(Did::Over(what.clone(), *on), window, cx))
}

/// The name of an account and what it is doing.
fn words(w: &Who, width: f32, end: f32, grounded: bool) -> Div {
    div()
        .w(px(width))
        .flex_none()
        .pr(px(end))
        .flex()
        .flex_col()
        .child(div().truncate().text_size(px(T_M)).line_height(px(17.)).font_weight(FontWeight::MEDIUM).text_color(on_glass(1.)).child(w.name.clone()))
        .child(div().truncate().text_size(px(T_XS)).line_height(px(15.)).text_color(if grounded { on_glass(0.82) } else if w.bad { red() } else { quiet() }).child(w.note.clone()))
}

fn part(name: &str, id: &str) -> ElementId {
    ElementId::from(SharedString::from(format!("{name}-{id}")))
}

/// One of a few accounts, its words beside its face; `p`: how far the bar has opened, `width`: its words'.
fn cell(i: usize, w: Who, open: bool, over: &Option<Over>, p: f32, width: f32, tell: &Tell) -> impl IntoElement + use<> {
    let on = open && p > 0.9 && matches!(over, Some(Over::Who(id)) if *id == w.id);
    // (One after another, each a little behind the one before it.)
    let late = i as f32 * 0.07;
    let k = ((p - late) / (1. - late)).clamp(0., 1.);
    let flat = p.clamp(0., 1.);
    let id = w.id.clone();
    let out = if w.icon.is_some() && !w.bad && !w.off { BESIDE } else { 0. };
    hover(div().id(part("strip-who", &w.id)), tell, Over::Who(w.id.clone()))
        .when(open, |d| press(d, tell, move || Did::Show(id.clone())))
        .relative()
        .h(px(FACE + 12.))
        .flex_none()
        .when(w.pop < 1., |d| d.opacity(w.pop))
        .px(px(NEAR / 2. + 2. * flat))
        .when(i > 0, |d| d.ml(px(10. * flat)))
        .rounded_full()
        .when(k > 0., |d| d.child(div().absolute().inset_0().rounded_full().map(|d| if w.bad { d.bg(rgb(0x2a1113)).border_2().border_color(mark(&w)) } else { d.bg(ground(&w)) }).opacity(k)))
        .flex()
        .items_center()
        .child(player(&w, k))
        .child(div().overflow_hidden().flex_none().h_full().flex().items_center().w(px((width + 10. - out) * k)).opacity(k * k).child(words(&w, width + 10. - out, if on { 30. } else { 0. }, !w.bad).pl(px(9.))))
}

/// Where the drop of glass lies over something in the open bar (`w` wide): its middle and half its width.
fn spot(over: &Over, who: &[Who], s: &Sizes, few: bool, from: usize, w: f32) -> Option<(f32, f32)> {
    let knob = |n: f32| Some((w - (PAD - 6.) - KNOB * (n + 0.5), KNOB / 2. + 3.));
    match over {
        Over::Hide => knob(0.),
        Over::Off => knob(1.),
        Over::Home => knob(2.),
        Over::Who(id) => {
            let i = who.iter().position(|w| w.id == *id)?;
            let start = PAD - NEAR / 2.;
            if few {
                let step = FACE + 32. + s.words;
                Some((start + i as f32 * step + (step - 10.) / 2., (step - 10.) / 2. + 4.))
            } else {
                (from..from + s.seen).contains(&i).then(|| (start + ((i - from) as f32 + 0.5) * MANY, 22.))
            }
        }
    }
}

/// The drop of glass over what the mouse is on. Its front runs ahead and its back follows, so on its way it is long and
/// thin, and it gathers where it stops.
fn lens(which: usize, (at, half): (f32, f32), there: bool) -> impl IntoElement {
    const HALF: f32 = 23.;
    let layer = || div().absolute().inset_0();
    let quick = || SpringAnimation::new(SpringConfig::new(520., 34., 1.));
    let slow = SpringAnimation::new(SpringConfig::new(230., 23., 1.));
    let shown = SpringAnimation::new(SpringConfig::new(380., 26., 1.));
    layer().id(("strip-lens", which)).with_spring("front", quick().to(at), move |d, front| {
        d.child(layer().with_spring("back", slow.to(at), move |d, back| {
            d.child(layer().with_spring("half", quick().to(half), move |d, half| {
                d.child(layer().with_spring("there", shown.to(if there { 1f32 } else { 0. }).from(0.), move |d, there| {
                    let there = there.max(0.);
                    d.child(
                        canvas(|_, _, _| {}, move |b, _, window, _| {
                            // BLOXKEEP_SHOT_STRIP_FLOW: on its way, its back this far behind.
                            #[cfg(feature = "shot")]
                            let back = back - std::env::var("BLOXKEEP_SHOT_STRIP_FLOW").ok().and_then(|v| v.parse().ok()).unwrap_or(0f32);
                            let grown = 0.72 + 0.28 * there;
                            let (from, to) = (front.min(back) - half * grown, front.max(back) + half * grown);
                            let tall = HALF * grown * (1. - ((front - back).abs() / 260.).min(0.24));
                            let middle = f32::from(b.center().y);
                            paint_lens(Bounds::new(point(b.origin.x + px(from), px(middle - tall)), size(px(to - from), px(tall * 2.))), there, window);
                        })
                        .size_full(),
                    )
                }))
            }))
        }))
    })
}

/// Closes the account under the mouse.
fn cross(id: &str, size: f32, mark: f32, tell: &Tell) -> Stateful<Div> {
    let who = id.to_string();
    press(div().id(part("strip-x", id)), tell, move || Did::Close(who.clone())).absolute().size(px(size)).rounded_full().flex().items_center().justify_center().child(icon("x", mark, on_glass(0.85)))
}

/// One of many: its face alone, `at` from where the faces begin.
fn dot(w: &Who, open: bool, on: bool, named: bool, at: f32, seen: f32, tell: &Tell) -> impl IntoElement + use<> {
    let id = w.id.clone();
    hover(div().id(part("strip-who", &w.id)), tell, Over::Who(w.id.clone()))
        .when(open, |d| press(d, tell, move || Did::Show(id.clone())))
        .absolute()
        .left(px(at))
        .top(px((BAR - MANY) / 2.))
        .size(px(MANY))
        .opacity(seen)
        .flex()
        .items_center()
        .justify_center()
        // (The one whose words stand at the end of the row.)
        .when(named, |d| d.child(div().absolute().inset(px((MANY - FACE) / 2. - 3.)).rounded_full().border_2().border_color(on_glass(if on { 0.9 } else { 0.45 }))))
        .child(player(w, 0.))
}

/// Many accounts: a row of faces that the wheel rolls on, then the words of the one last under the mouse and which of
/// them all are seen. The faces stand still under the mouse; only the words change.
fn many(who: Vec<Who>, s: &Sizes, open: bool, over: &Option<Over>, named: Option<&str>, from: usize, p: f32, tell: &Tell) -> Div {
    let flat = p.clamp(0., 1.);
    let (n, seen) = (who.len(), s.seen);
    let named = who.iter().skip(from).take(seen).position(|w| Some(w.id.as_str()) == named).map_or(from, |i| from + i);
    let row = NEAR + (FACE + NEAR) * FEW as f32 * (1. - flat) + (seen as f32 * MANY - NEAR) * flat;
    let ends = ((p - 0.55) / 0.45).clamp(0., 1.);
    let said = (ends > 0.).then(|| {
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(seen as f32 * MANY + 12.))
            .opacity(ends)
            .flex()
            .items_center()
            .child(words(&who[named], NAMED - 24., 0., false))
            .when(n > seen, |d| {
                d.child(div().w(px(TALLY)).flex_none().text_size(px(T_S)).font_features(tnum()).text_color(quiet()).child(format!("{}–{} / {n}", from + 1, from + seen)))
            })
    });
    let on = open && p > 0.9;
    let (over, tell) = (over.clone(), tell.clone());
    let faces = div().absolute().top_0().bottom_0().left_0().w(px(row)).overflow_hidden().with_spring("strip-roll", SpringAnimation::new(EASE).to(from as f32), move |d, roll| {
        d.children(who.iter().enumerate().filter(|(i, _)| (*i as f32) > roll - 1. && (*i as f32) < roll + seen as f32 + 1.).map(|(i, w)| {
            // (At rest the first few stand there; the others come out from behind the last of them.)
            let shut = i.min(FEW - 1) as f32 * (FACE + NEAR) - (MANY - FACE - NEAR) / 2.;
            let at = shut + ((i as f32 - roll) * MANY - shut) * flat;
            let here = matches!(&over, Some(Over::Who(id)) if *id == w.id);
            dot(w, open, on && here, on && i == named, at, if i < FEW { 1. } else { flat }, &tell)
        }))
    });
    div().absolute().top_0().bottom_0().left(px(PAD - NEAR / 2.)).child(faces).children(said)
}

fn knob(id: &'static str, name: &'static str, what: Over, on: bool, tell: &Tell, did: fn() -> Did) -> impl IntoElement + use<> {
    let d = hover(div().id(id), tell, what).size(px(KNOB)).flex_none().rounded_full().flex().items_center().justify_center();
    if on { press(d, tell, did) } else { d.on_click(|_, _, cx| cx.stop_propagation()).opacity(0.4) }.child(icon(name, 18., match name {
        "home" => rgb(0xf8c53a).into(),
        "power" => rgb(0xff6b63).into(),
        _ => on_glass(0.78),
    }))
}

fn pill(id: &'static str, words: String, tell: &Tell, did: fn() -> Did) -> Stateful<Div> {
    press(div().id(id), tell, did).h(px(34.)).px(px(15.)).flex_none().rounded_full().flex().items_center().whitespace_nowrap().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).text_color(on_glass(1.)).child(words)
}

fn question(a: Ask, tell: &Tell) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .pl(px(PAD + 8.))
        .pr(px(10.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().text_size(px(T_M)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(on_glass(1.)).child(a.title))
                .child(div().truncate().text_size(px(T_S)).line_height(px(16.)).text_color(quiet()).child(a.more)),
        )
        .child(
            press(div().id("strip-again"), tell, || Did::Remember)
                .flex_none()
                .h(px(34.))
                .mr(px(24.))
                .flex()
                .items_center()
                .gap(px(9.))
                .whitespace_nowrap()
                .text_size(px(T_M))
                .text_color(on_glass(0.8))
                .child(
                    div()
                        .size(px(17.))
                        .flex_none()
                        .rounded(px(5.))
                        .border_1()
                        .border_color(on_glass(if a.remember { 0. } else { 0.42 }))
                        .when(a.remember, |d| d.bg(on_glass(0.92)).child(icon("check", 13., hsla(0., 0., 0.08, 1.))))
                        .flex()
                        .items_center()
                        .justify_center(),
                )
                .child(a.again),
        )
        .child(pill("strip-no", a.no, tell, || Did::No).mr(px(8.)).hover(|d| d.bg(on_glass(0.12))))
        .child(pill("strip-yes", a.yes, tell, || Did::Yes).bg(rgb(0xc93b36)).hover(|d| d.bg(rgb(0xd94943))))
}

pub fn bar(b: Bar, s: Sizes, tell: Tell, carry: impl FnOnce(Stateful<Div>) -> Stateful<Div>) -> impl IntoElement {
    let few = b.few();
    let bad = b.who.iter().filter(|w| w.bad).count();
    let (open, asking) = (b.open && !b.asking, b.asking);
    let empty = b.who.is_empty();
    let (pressed, rolled) = (tell.clone(), tell.clone());
    let (moves, stood) = b.moves;
    let now = b.now;
    let inside = move |d: Stateful<Div>, w: f32, q: f32| {
        let p = if asking { 1. } else { ((w - s.rest) / (s.full - s.rest).max(1.)).clamp(0., 1.1) };
        let flat = p.clamp(0., 1.);
        let line = || div().absolute().top_0().bottom_0().flex().items_center();
        let from = b.from.min(b.who.len() - s.seen);
        let label = match &b.over {
            Some(Over::Who(id)) if open => b.who.iter().find(|w| w.id == *id).filter(|w| !w.ram.is_empty()).map(|w| (w.ram.clone(), true)),
            Some(Over::Home) => Some((b.names[0].clone(), false)),
            Some(Over::Off) => Some((b.names[1].clone(), false)),
            Some(Over::Hide) => Some((b.names[2].clone(), false)),
            _ => None,
        };
        // (As it comes it is drawn out from a drop; what is on it goes with its ends.)
        let high = BAR * now.size;
        let w = (BAR + (w - BAR) * now.drawn) * now.size;
        let head = |a: f32| {
            div().flex().items_center().opacity(a).text_size(px(T_SEC)).child(figures(b.head.clone(), 0.7, if b.lead.is_empty() { rgb(PLAYING).into() } else { on_glass(1.) })).when(bad > 0, |d| {
                d.child(div().flex().flex_none().items_center().ml(px(14.)).gap(px(5.)).text_size(px(T_M)).text_color(red()).child(icon("alert", 15., red())).child(bad.to_string()))
            })
        };
        let late = (1. - now.words) * 12.;
        let calm = if empty { 1. } else { (1. - p * 6.).clamp(0., 1.) } * now.words;
        let slide = if empty { 0. } else { (s.cells - s.faces) * flat };
        let words = (calm > 0.).then(|| line().left(px(PAD + s.faces + 8. + slide - late)).child(head(calm)));
        let mark = empty.then(|| line().left(px(PAD + 4.)).opacity(now.words).child(icon(b.lead, 18., on_glass(0.7))));
        // (The memory keeps standing there, and makes room for the buttons.)
        let ram = line()
            .right(px(PAD + 8. + (KNOBS + 10. - 14.) * flat - late))
            .opacity(now.words)
            .text_size(px(T_M))
            .font_features(tnum())
            .child(match label.filter(|_| flat > 0.9) {
                Some((words, true)) => memory(words).into_any_element(),
                Some((words, false)) => div().max_w(px(SLOT)).truncate().text_color(on_glass(0.85)).child(words).into_any_element(),
                None if b.ram.is_empty() => div().into_any_element(),
                None => memory(b.ram.clone()).into_any_element(),
            });
        let ends = ((p - 0.78) / 0.22).clamp(0., 1.) * now.words;
        let tail = (ends > 0.).then(|| {
            line()
                .right(px(PAD - 6.))
                .opacity(ends)
                .child(knob("strip-home", "home", Over::Home, true, &tell, || Did::Home))
                .child(knob("strip-off", "power", Over::Off, b.can_close, &tell, || Did::Off))
                .child(knob("strip-hide", "x", Over::Hide, true, &tell, || Did::Hide))
        });
        let over = b.over.clone();
        let ready = open && p > 0.9 && now.words > 0.9;
        let glass = b.drop.as_ref().filter(|_| ready).and_then(|(which, what)| Some(lens(*which, spot(what, &b.who, &s, few, from, w)?, over.is_some())));
        // (Over the glass, so that it stays where it is while the glass bends what is under it.)
        let shut = over.as_ref().filter(|_| ready).and_then(|what| {
            let Over::Who(id) = what else { return None };
            let who = b.who.iter().find(|w| w.id == *id && !w.off)?;
            let (at, half) = spot(what, &b.who, &s, few, from, w)?;
            Some(if few {
                cross(&who.id, 26., 14., &tell).left(px(at + half - 4. - 8. - 26.)).top(px((BAR - 26.) / 2.)).hover(|d| d.bg(on_glass(0.18)))
            } else {
                cross(&who.id, 17., 10., &tell).left(px(at + MANY / 2. - 16.)).top(px((BAR - MANY) / 2. - 1.)).bg(rgb(0x2a2a2d)).border_1().border_color(on_glass(0.3)).hover(|d| d.bg(rgb(0xc93b36)))
            })
        });
        let who = if few {
            line().left(px(PAD - NEAR / 2.)).children(b.who.into_iter().enumerate().map(|(i, w)| cell(i, w, open, &over, p, s.words, &tell)))
        } else {
            many(b.who, &s, open, &over, b.named.as_deref(), from, p, &tell)
        };
        let all = (q < 1.).then(|| div().absolute().inset_0().opacity(1. - q).child(who).children(mark).children(words).child(ram).children(tail).children(glass).children(shut));
        d.w(px(w)).h(px(high)).child(smoke_drop(high / 2., now.tail, now.lift * 1.5)).child(div().absolute().inset_0().rounded(px(high / 2.)).overflow_hidden().children(all).children((q > 0.).then(|| question(b.ask, &tell).opacity(q))))
    };
    let glass = carry(div().id("strip"))
        .relative()
        .h(px(BAR))
        .flex_none()
        .occlude()
        .cursor_pointer()
        .on_click(move |_, window, cx| pressed(Did::Press, window, cx))
        .when(open && !few, |d| {
            // (A notch, three lines, is three faces.)
            d.on_scroll(move |e, window, cx| {
                let by = e.delta.pixel_delta(px(MANY));
                let by = if by.y.abs() > by.x.abs() { by.y } else { by.x };
                rolled(Did::Roll(-f32::from(by) / MANY), window, cx)
            })
        })
        .with_spring("strip-wide", SpringAnimation::new(BOUNCE_SOFT).to(s.now), move |d, w| {
            d.child(Asked { asking, w, inside: Some(Box::new(inside)) }).w(px((BAR + (w - BAR) * now.drawn) * now.size)).h(px(BAR * now.size))
        });
    div().absolute().inset_0().flex().items_center().justify_center().child(div().relative().flex_none().child(glass).with_spring(("strip-aside", moves), if moves == 0 { SpringAnimation::new(BOUNCE_SOFT).to(s.dx) } else { SpringAnimation::new(BOUNCE_SOFT).to(s.dx).from(stood) }, move |d, x| d.left(px(x)).top(px(12. * (1. - now.size).max(0.)))))
}

/// The bar's inside, with how far the question has come in its place.
#[derive(gpui_kit::IntoElement)]
struct Asked {
    asking: bool,
    w: f32,
    inside: Option<Box<dyn FnOnce(Stateful<Div>, f32, f32) -> Stateful<Div>>>,
}

impl RenderOnce for Asked {
    fn render(mut self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (w, inside) = (self.w, self.inside.take());
        div().id("strip-in").absolute().inset_0().with_spring("strip-ask", SpringAnimation::new(EASE).to(if self.asking { 1f32 } else { 0. }), move |d, q| match inside {
            Some(f) => f(d, w, q.clamp(0., 1.)),
            None => d,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::aside;

    #[test]
    fn a_wide_bar_stays_on_the_screen() {
        // (In the middle of the screen it opens to both sides; near an edge it moves away from it.)
        assert_eq!(aside(900., (-960., 960.), 400.), 0.);
        assert_eq!(aside(900., (-1700., 170.), 400.), 170. - 8. - 450.);
        assert_eq!(aside(900., (-170., 1700.), 400.), -170. + 8. + 450.);
        // (Never past what its window holds; wider than the screen, it stays in its middle.)
        assert_eq!(aside(900., (-9000., -8000.), 400.), -400.);
        assert_eq!(aside(900., (-300., 300.), 400.), 0.);
    }
}
