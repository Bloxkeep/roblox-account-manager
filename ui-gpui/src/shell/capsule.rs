// What the status bar's pills hold when they are open (fly.rs moves them): the windows and the PC's figures in the left
// one, the song in the middle one, Roblox's and Bloxkeep's versions in the right one. Also the bar's own rolling
// figures, and where each pill stands.
use bk_base::cmd::{Cmd, SettingsPatch};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use super::fly::{mix, sm};
use super::*;

/// One of the bar's pills.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pill {
    Left,
    Music,
    Right,
}

impl Pill {
    pub const ALL: [Pill; 3] = [Pill::Left, Pill::Music, Pill::Right];

    pub fn key(self) -> &'static str {
        match self {
            Pill::Left => "bar-left",
            Pill::Music => "bar-music",
            Pill::Right => "bar-right",
        }
    }
}

/// The song's small round picture in its pill: its size, and how far in it stands (inside the ring).
const SONG_IN: f32 = BAR_RING - 4.;
const SONG_AT: f32 = BAR_RING_IN + 2.;
/// How far inside the card's edge its large cover lies: the width of the glass's bright rim.
const SONG_RIM: f32 = 2.;

/// Each form's size (the windows' own grows with its windows, `left_form_size`).
const LEFT_W: f32 = 560.;
pub(super) const MUSIC: (f32, f32) = (520., 220.);
pub(super) const RIGHT: (f32, f32) = (440., 384.);
/// The small cards they open as where they stand: up to CARD_ROWS windows in the left one, which is narrower with none.
pub(super) const MUSIC_CARD: (f32, f32) = (420., 236.);
pub(super) const RIGHT_CARD: (f32, f32) = (380., 316.);
const LEFT_CARD_W: f32 = 520.;
const LEFT_CARD_NONE: f32 = 420.;
const CARD_HEAD: f32 = 94.;
const CARD_FOOT: f32 = 60.;
const CARD_ROW: f32 = 58.;
const CARD_ROWS: usize = 4;
const LEFT_HEAD: f32 = 98.;
const LEFT_FOOT: f32 = 66.;
const ROW_H: f32 = 76.;
const ROW_GAP: f32 = 8.;
const MORE_H: f32 = 34.;
/// A sparkline's samples: one a metrics tick (1.5 s), about the last minute.
const SPARK_N: usize = 40;

thread_local! {
    /// Where each pill was drawn last frame, in the window.
    static PILL_AT: RefCell<HashMap<&'static str, Bounds<Pixels>>> = RefCell::new(HashMap::new());
    /// Each open window's RAM over the last minute, for its sparkline (account id → when last taken, the samples).
    static RAM_HISTORY: RefCell<HashMap<String, (Instant, VecDeque<f32>)>> = RefCell::new(HashMap::new());
    /// When the song's card is drawn again.
    static TICK_ASKED: Cell<Option<Instant>> = const { Cell::new(None) };
    static ROLLS: RefCell<HashMap<&'static str, Roll>> = RefCell::new(HashMap::new());
}

/// Where a pill's place in the bar was drawn last.
pub(super) fn pill_at(p: Pill) -> Option<Bounds<Pixels>> {
    PILL_AT.with(|m| m.borrow().get(p.key()).copied())
}

/// What `note_at` noted under a key of another part's.
pub(super) fn noted(id: &'static str) -> Option<Bounds<Pixels>> {
    PILL_AT.with(|m| m.borrow().get(id).copied())
}

/// Notes where a pill is (drawn inside it): it leaves from there, and what floats over the app follows it.
pub(super) fn note_at(id: &'static str) -> impl IntoElement {
    canvas(
        move |b, window, _| {
            if PILL_AT.with(|m| m.borrow_mut().insert(id, b).is_none_or(|old| old != b)) {
                super::parts::over_next_frame(window);
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// How far a form is open as it is drawn, for what comes in with it one after the other.
#[derive(Clone, Copy)]
pub(super) struct Show {
    pub q: f32,
    /// On its way back, or taken hold of: everything goes at once.
    pub gone: bool,
    /// Where the form's words and the pill's stand in the body, as large as it is now.
    pub inset: (f32, f32),
    pub small: (f32, f32),
    /// As they are, between pixels: the glass's own corner, the pill's and the form's words. What moves and grows with
    /// the glass (its picture) is laid by these: by whole pixels, its place and its size each rounded, it shakes in it.
    pub glass: (f32, f32),
    pub small_at: (f32, f32),
    pub inset_at: (f32, f32),
    pub scale: f32,
    /// Its upper corners are straight: it hangs on the window's top edge.
    pub flat: bool,
}

/// The song's picture from the pill to its place in the form: `at`, its corner and size in the body, between pixels.
/// Read from a copy made for `side`, the size it comes to rest at; until that is made, the pill's own small one.
fn song_cover(url: &str, side: f32, at: (f32, f32, f32, f32), round: Corners<Pixels>, cx: &mut App) -> Option<AnyElement> {
    let src = images::pic_at(url, side, side, cx)?;
    Some(
        canvas(
            |_, _, _| {},
            move |b, _, window, cx| {
                let picture = match &src {
                    ImageSource::Custom(load) => load(window, cx).and_then(|p| p.ok()),
                    ImageSource::Image(p) => p.clone().use_render_image(window, cx),
                    _ => None,
                };
                if let Some(p) = picture {
                    let _ = window.paint_placed_image(Bounds::new(point(b.origin.x + px(at.0), b.origin.y + px(at.1)), size(px(at.2), px(at.3))), round, p, 0);
                }
            },
        )
        .absolute()
        .inset_0()
        .into_any_element(),
    )
}

/// The music app's mark in place of a picture there is none of, on its way as the picture is: laid out once, at `big`,
/// and carried and scaled from there.
fn song_mark(s: &crate::media::Playing, big: f32, size_now: f32, middle: (f32, f32)) -> impl IntoElement {
    let scale = size_now / big;
    icon(s.player.icon(), big, c(s.player.colour()))
        .absolute()
        .left_0()
        .top_0()
        .with_transformation(Transformation::scale(size(scale, scale)).with_translation(point(px(middle.0 - big / 2.), px(middle.1 - big / 2.))))
}

impl Show {
    /// A distance as whole screen pixels: what is set further in from `inset` by one is rounded with it.
    pub fn px(&self, v: f32) -> f32 {
        (v * self.scale).round() / self.scale
    }

    /// How much of the `i`th thing shows.
    pub fn part(&self, i: usize) -> f32 {
        if self.gone {
            return sm(0.34, 0.85, self.q);
        }
        let s = i.min(4) as f32 * 0.055;
        sm(0.2 + s, 0.56 + s, self.q)
    }

    /// The `i`th thing in a form: it comes in a little under its place (`el` has no place of its own set).
    pub fn on<E: Styled>(&self, i: usize, el: E) -> E {
        let v = self.part(i);
        let el = el.opacity(v);
        if self.gone || v > 0.999 { el } else { el.relative().top(px((1. - v) * 12.)) }
    }

    /// The button that puts the form away, there last.
    pub fn tuck(&self) -> f32 {
        if self.gone { sm(0.6, 0.95, self.q) } else { sm(0.7, 0.95, self.q) }
    }
}

/// Keeps each open window's RAM for its sparkline (called every frame the bar is drawn; a sample a metrics tick).
pub(super) fn note_ram(metrics: &bk_base::events::Metrics) {
    let list = &metrics.accounts;
    let now = Instant::now();
    RAM_HISTORY.with(|h| {
        let mut h = h.borrow_mut();
        h.retain(|id, _| list.iter().any(|a| a.id == *id));
        for a in list {
            let (id, mb) = (&a.id, a.ram_mb);
            let e = h.entry(id.to_string()).or_insert_with(|| (now - Duration::from_secs(5), VecDeque::new()));
            if now.duration_since(e.0) >= Duration::from_millis(1400) {
                e.0 = now;
                e.1.push_back(mb as f32);
                while e.1.len() > SPARK_N {
                    e.1.pop_front();
                }
            }
        }
    });
}

// ── Rolling figures ───────────────────────────────────────────────────────────────────────────────────────────────
/// A figure changing: each digit that changes slides away and the new one comes up in its place, as Apple's
/// numericText does in Live Activities, not jumping.
struct Roll {
    old: String,
    new: String,
    at: Instant,
    up: bool,
    /// The bar is asked to be drawn again once this roll is over (its figure drawn still).
    end_asked: bool,
}

const ROLL_DUR: f32 = 0.42;
/// How strong a figure's leading zero is drawn ("06%"): there, but not read.
const LEAD_ZERO: f32 = 0.28;

/// The figures' own colours, here and on the bar's tags: CPU, RAM, GPU, then a fourth.
pub(crate) const TONES: [u32; 4] = [0x4db8ff, 0xb388ff, 0x3ddc84, 0xffb547];

/// A light theme's pill of glass where the picture behind it is at its darkest (dark reds and greens under it).
const PILL_LIGHT: u32 = 0xb4adad;

/// Figure `i`'s tag: its colour, faint.
pub(super) fn tag(i: usize) -> Hsla {
    Hsla { a: 0.2, ..c(TONES[i % TONES.len()]) }
}

/// Figure `i`'s colour, dark or light enough for its small name to read on its own tag, whatever the theme.
pub(super) fn tone(i: usize) -> Hsla {
    let under = if crate::theme::light() {
        // (Or the window's own ground through the glass, where that is darker still: Retro's teal.)
        let (glass, own) = (gpui_kit::rgb(PILL_LIGHT).into(), crate::theme::over(gpui_kit::hsla(0., 0., 1., 0.38), Hsla { a: 1., ..c(GROUND) }));
        if crate::theme::lightness(own) < crate::theme::lightness(glass) { own } else { glass }
    } else {
        Hsla { a: 1., ..c(PANEL) }
    };
    crate::kit::readable(Hsla { a: 1., ..tag(i) }, crate::theme::over(tag(i), under))
}

/// `text` drawn with its changed digits rolling (`key` is the figure's own; one row high, `h`). Its digits sit close
/// as the font sets them; whoever draws it keeps the room it stands in the same.
pub(super) fn roll(key: &'static str, text: String, h: f32, window: &mut Window, cx: &mut App) -> Div {
    let now = Instant::now();
    let (old, t, up) = ROLLS.with(|m| {
        let mut m = m.borrow_mut();
        let r = m.entry(key).or_insert_with(|| Roll { old: text.clone(), new: text.clone(), at: now - Duration::from_secs(5), up: true, end_asked: true });
        if r.new != text {
            let num = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>().parse::<i64>().unwrap_or(0);
            r.up = num(&text) >= num(&r.new);
            r.old = std::mem::replace(&mut r.new, text.clone());
            r.at = now;
            r.end_asked = false;
        }
        (r.old.clone(), now.duration_since(r.at).as_secs_f32(), r.up)
    });
    let started = now - Duration::from_secs_f32(t);
    let moving = t < ROLL_DUR * 1.6 && old.chars().count() == text.chars().count() && old != text;
    // One box per character, rolling or still: one run of text is laid out a few pixels narrower (its kerning and
    // sub-pixel places), so going back to it when the roll ended moved everything after the number again (a clip,:
    // 2–3 px at 0.67 s after each change). Rolling or still, every character is laid out on one h line, so nothing
    // about the row changes during a roll.
    // Leading zeros (a figure padded to two digits, "06") are drawn faint: they hold the room a second digit takes, so
    // nothing beside the figure moves as it changes, without reading as part of the number.
    let lead = |s: &str| s.chars().take(s.chars().count().saturating_sub(1)).take_while(|ch| *ch == '0').count();
    let (lead_new, lead_old) = (lead(&text), lead(&old));
    let glyph = |ch: char, faint: bool| div().flex_none().when(faint, |d| d.opacity(LEAD_ZERO)).child(ch.to_string());
    let mut row = div().flex().flex_none().line_height(px(h));
    if !moving {
        for (i, n) in text.chars().enumerate() {
            row = row.child(glyph(n, i < lead_new));
        }
        return row;
    }
    // The roll's frames are drawn by the motion layer over the app (motion.rs), as the music's running words: each of
    // them draws the window again, not the bar. Asking the bar for each frame made it over again 40 times for every
    // change of a figure, about once a second each: the most frames asked of anything while a game played. The bar is drawn again once, when the roll is over, to stand still.
    let end_asked = ROLLS.with(|m| m.borrow_mut().get_mut(key).is_some_and(|r| std::mem::replace(&mut r.end_asked, true)));
    if !end_asked {
        let view = window.current_view();
        let left = Duration::from_secs_f32((ROLL_DUR * 1.6 - t).max(0.) + 0.02);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(left).await;
            let _ = cx.update(|cx| cx.notify(view));
        })
        .detach();
    }
    let dir = if up { 1. } else { -1. };
    for (i, (o, n)) in old.chars().zip(text.chars()).enumerate() {
        if o == n && (i < lead_new) == (i < lead_old) {
            row = row.child(glyph(n, i < lead_new));
            continue;
        }
        let (fn_, fo) = (if i < lead_new { LEAD_ZERO } else { 1. }, if i < lead_old { LEAD_ZERO } else { 1. });
        // The new character stays in place unseen, so the box keeps the still text's size and baseline (the figure row
        // lines the number up with its "%" by baseline: a box whose text moved gave another one, and the whole number
        // sat 4-5 px low until the roll ended); the two that roll are shaped here with the style around them and drawn
        // over it by the layer, clipped to the box.
        let shaped: std::rc::Rc<RefCell<Option<(ShapedLine, ShapedLine, Pixels)>>> = Default::default();
        let into = shaped.clone();
        let shape = canvas(
            move |_, window, _| {
                let style = window.text_style();
                let rem = window.rem_size();
                let size = style.font_size.to_pixels(rem);
                let line = |ch: char| {
                    let words = SharedString::from(ch.to_string());
                    let run = style.to_run(words.len());
                    window.text_system().shape_line(words, size, &[run], None)
                };
                *into.borrow_mut() = Some((line(o), line(n), style.line_height_in_pixels(rem)));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0();
        let moving = crate::motion::place(move |b, clock, window, cx| {
            let Some((old, new, height)) = &*shaped.borrow() else { return };
            // (Its own time since the change; the window behind, or motion turned down: where it ends.)
            let p = if clock.is_some() { apple_spring(started.elapsed().as_secs_f32(), ROLL_DUR, 0.18) } else { 1. };
            let rows = f32::from(*height);
            window.with_element_opacity(Some(p.clamp(0., 1.) * fn_), |window| {
                let _ = new.paint(point(b.origin.x, b.origin.y + px((1. - p) * rows * dir)), *height, TextAlign::Left, None, window, cx);
            });
            window.with_element_opacity(Some((1. - p).clamp(0., 1.) * fo), |window| {
                let _ = old.paint(point(b.origin.x, b.origin.y - px(p * rows * dir)), *height, TextAlign::Left, None, window, cx);
            });
        })
        .absolute()
        .inset_0();
        row = row.child(div().relative().flex_none().overflow_hidden().child(div().opacity(0.).child(n.to_string())).child(shape).child(moving));
    }
    row
}

impl Root {
    /// The button that puts a form away in the bar, at its top right corner.
    pub(super) fn tuck(&self, p: Pill, show: &Show, top: f32, dark: bool, cx: &mut Context<Self>) -> Div {
        div().absolute().right(px(14.)).top(px(top)).opacity(show.tuck()).child(no_pick(super::launch_form::key(
            ("pill-tuck", p as usize),
            Some("chevronDown"),
            "",
            if dark { super::launch_form::Look::Picture } else { super::launch_form::Look::Plain },
            Some(self.tr(if self.fly.hangs(p) { "mon.fold" } else { "pill.tuck" })),
            cx.listener(move |r, _, _, cx| r.pill_home(p, cx)),
        )))
    }

    // ── The windows ───────────────────────────────────────────────────────────────────────────────────────────────
    /// The windows' form: as tall as its windows need, as many of them as the window has room for.
    pub(super) fn left_form_size(&self, view: (f32, f32), cx: &App) -> (f32, f32) {
        let open = self.accounts_in(cx).iter().filter(|a| pages::accounts::is_local(a)).count();
        let shown = left_rows(open, view.1);
        let list = if open == 0 { 46. } else { shown as f32 * (ROW_H + ROW_GAP) + if open > shown { MORE_H } else { 0. } };
        (LEFT_W, LEFT_HEAD + list + LEFT_FOOT)
    }

    /// Roblox's windows and the PC's figures: a ring for each figure, then each window with its game, how long it has
    /// been open, its RAM over the last minute and now, to the front and closed from here. (The Roblox mark at the head
    /// is the pill's own, fly.rs: its place here is left free.)
    pub(super) fn left_form(&self, show: &Show, form: (f32, f32), _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let m = self.metrics(cx);
        let windows = m.roblox_count as i64;
        let gpu = m.gpu_pct.map(f64::from).filter(|_| windows > 0);
        let open: Vec<AccountDto> = self.accounts_in(cx).iter().filter(|a| pages::accounts::is_local(a)).cloned().collect();
        let since = open.iter().filter_map(|a| a.since()).min();
        let ram_of = |id: &str| m.accounts.iter().find(|x| x.id == id).map(|x| x.ram_mb as f64);
        let gauge = |name: &str, pct: f64, tone: Hsla| {
            let col = if pct >= LOAD_FULL { c(BAD) } else if pct >= LOAD_BUSY { c(WARN) } else { tone };
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .child(div().relative().size(px(48.)).child(ring(pct as f32, 48., 4., col)).child(div().absolute().inset_0().flex().items_center().justify_center().text_size(px(13.5)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(format!("{}", pct.round() as i64))))
                .child(div().text_size(px(10.)).line_height(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(super::fly::quiet()).child(name.to_string()))
        };
        let title = if windows > 0 { self.i18n.tn("pill.windows", windows, &[]) } else { self.tr("pill.noWindows") };
        let more = m.fit.as_ref().map(|f| i64::from(f.max) - windows).filter(|n| *n > 0);
        let sub = [
            since.map(|t| self.i18n.tv("pill.openFor", &[("t", &crate::time::clock(crate::time::now_secs() - t))])),
            more.map(|n| self.i18n.tn(if windows > 0 { "pill.room" } else { "pill.fits" }, n, &[])),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ");
        let head = show.on(0, div()).h(px(LEFT_HEAD)).pl(px(75.)).pr(px(64.)).pt(px(8.)).flex().items_center().gap(px(14.)).child(
            div()
                .min_w_0()
                .flex_1()
                .child(div().text_size(px(19.)).line_height(px(23.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).truncate().child(title))
                .when(!sub.is_empty(), |d| d.child(div().mt(px(3.)).text_size(px(12.5)).text_color(super::fly::quiet()).font_features(tnum()).truncate().child(sub))),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .gap(px(14.))
                .mt(px(4.))
                .child(gauge("CPU", m.pc_cpu_pct.unwrap_or(0.), tone(0)))
                .child(gauge("RAM", f64::from(m.used_pct), tone(1)))
                .when_some(gpu, |d, g| d.child(gauge("GPU", g, tone(2)))),
        );
        let rows = left_rows(open.len(), self.fly.view_h());
        let mut list = div().px(px(14.)).flex().flex_col().gap(px(ROW_GAP)).pb(px(ROW_GAP));
        if open.is_empty() {
            list = show.on(1, list).h(px(46.)).pt(px(6.)).text_size(px(T_M)).text_color(super::fly::quiet()).child(self.tr(if self.state_in(cx).roblox_installed { "pill.openOne" } else { "side.noRoblox" }));
        }
        for (i, a) in open.iter().take(rows).enumerate() {
            let game = a.game().map(|g| g.name.as_str()).filter(|g| !g.is_empty()).map(crate::pages::home::clean);
            let up = a.since().map(|t| crate::time::clock(crate::time::now_secs() - t));
            let sub = [game, up].into_iter().flatten().collect::<Vec<_>>().join(", ");
            let place = a.game().map(|g| if g.start_place_id > 0 { g.start_place_id } else { g.place_id }).filter(|p| *p > 0);
            let cover = place.and_then(|p| crate::pages::home::look(self, p, "cover")).map(str::to_string);
            let picture = match &cover {
                Some(u) => images::pic_at(u, 106., 60., cx),
                None => a.game().and_then(|g| g.icon_url.clone()).filter(|u| !u.is_empty()).and_then(|u| images::pic_at(&u, 106., 60., cx)),
            };
            let samples = RAM_HISTORY.with(|h| h.borrow().get(&a.id).map(|(_, s)| s.iter().copied().collect::<Vec<f32>>()).unwrap_or_default());
            let tone = tone(i);
            let ram = ram_of(&a.id).map(pages::accounts::mb_text).unwrap_or_default();
            let (front, close) = (a.id.clone(), a.id.clone());
            list = list.child(
                show.on(i + 1, div())
                    .h(px(ROW_H))
                    .flex_none()
                    .pl(px(8.))
                    .pr(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(13.))
                    .rounded(px(14.))
                    .bg(ca(WHITE, 0.065))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .w(px(106.))
                            .h(px(60.))
                            .child(match picture {
                                Some(p) => div().size_full().rounded(px(9.)).overflow_hidden().child(img(p).size_full().object_fit(ObjectFit::Cover)).into_any_element(),
                                None => div().size_full().rounded(px(9.)).bg(ca(WHITE, 0.07)).flex().items_center().justify_center().child(icon("gamepad", 20., ca(TEXT, 0.6))).into_any_element(),
                            })
                            .child(div().absolute().right(px(-7.)).bottom(px(-5.)).child(pages::accounts::stacked(a, 28., RAISED_2, cx))),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .pl(px(3.))
                            .child(div().text_size(px(15.)).line_height(px(19.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).truncate().child(pages::accounts::label(a)))
                            .child(div().mt(px(2.)).text_size(px(12.5)).text_color(super::fly::quiet()).truncate().font_features(tnum()).child(sub)),
                    )
                    .child(spark(samples, 74., 26., tone))
                    .child(
                        div()
                            .w(px(66.))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .items_end()
                            .child(div().text_size(px(14.5)).line_height(px(18.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).font_features(tnum()).child(ram))
                            .child(div().mt(px(2.)).text_size(px(11.)).text_color(super::fly::quiet()).child("RAM")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap(px(6.))
                            .child(no_pick(IconButton::new(("pill-front", i), "winFront").size(32.).round().filled().tip(self.tr("pill.front")).on_click(cx.listener(move |r, _, _, _| r.send(Cmd::FrontWindow { id: front.clone() })))))
                            .child(no_pick(IconButton::new(("pill-close", i), "power").size(32.).round().filled().tip(self.tr("mon.close")).on_click(cx.listener(move |r, _, _, _| r.send(Cmd::CloseAccounts { force: false, ids: vec![close.clone()] }))))),
                    ),
            );
        }
        if open.len() > rows {
            let words = self.i18n.tn("pill.all", open.len() as i64, &[]);
            list = list.child(show.on(4, div()).h(px(MORE_H - ROW_GAP)).flex_none().flex().justify_center().child(no_pick(Button::new("pill-all", words).small().quiet().icon_end("chevronRight").on_click(cx.listener(|r, _, _, cx| {
                r.pill_led_away(Pill::Left, cx);
                crate::pages::accounts::set_win_view(r, true);
                r.go(Page::Accounts);
                cx.notify();
            })))));
        }
        let foot = show
            .on(4, div())
            .absolute()
            .left(px(16.))
            .right(px(16.))
            .top(px(form.1 - LEFT_FOOT + 16. + (1. - show.part(4)) * 12.))
            .flex()
            .gap(px(8.))
            .child(no_pick(Button::new("pill-stats", self.tr("nav.stats")).icon("gauge").small().pill().on_click(cx.listener(|r, _, _, cx| {
                r.pill_led_away(Pill::Left, cx);
                r.go(Page::Stats);
                cx.notify();
            }))))
            .child(no_pick(Button::new("pill-clean-ram", self.tr("ram.clean")).icon("shield").small().pill().disabled(crate::clean_ram::running()).tip(self.tr("ram.cleanDesc")).on_click(cx.listener(|r, _, w, cx| {
                // (The form goes, as Statistics does: left open, it stayed dimmed behind the panel.)
                r.pill_led_away(Pill::Left, cx);
                crate::clean_ram::open(r, w, cx);
            }))))
            .child(div().flex_1())
            .when(windows > 0, |d| d.child(no_pick(Button::new("pill-close-all", self.tr("sys.closeAll")).icon("power").small().pill().on_click(cx.listener(|r, _, window, cx| r.close_all(false, window, cx))))));
        div().relative().size_full().font_features(tnum()).child(head).child(list).child(foot).child(self.tuck(Pill::Left, show, 14., false, cx)).into_any_element()
    }

    /// The left pill's small card, as tall as its windows need.
    pub(super) fn left_card_size(&self, cx: &App) -> (f32, f32) {
        let rows = self.accounts_in(cx).iter().filter(|a| pages::accounts::is_local(a)).count().min(CARD_ROWS);
        if rows == 0 { (LEFT_CARD_NONE, CARD_HEAD + CARD_FOOT - 14.) } else { (LEFT_CARD_W, CARD_HEAD + rows as f32 * (CARD_ROW + 6.) - 6. + CARD_FOOT) }
    }

    /// How many more Roblox windows this PC has room for, in words (none before it is known, or with no room).
    pub(crate) fn windows_room(&self, cx: &App) -> Option<String> {
        let m = self.metrics(cx);
        let windows = m.roblox_count as i64;
        let more = m.fit.as_ref().map(|f| i64::from(f.max) - windows).filter(|n| *n > 0)?;
        Some(self.i18n.tn(if windows > 0 { "pill.room" } else { "pill.fits" }, more, &[]))
    }

    /// The windows and the PC's figures in short, over the pill's own place: a window's row leads to it in Accounts.
    pub(super) fn left_card(&self, show: &Show, cx: &mut Context<Self>) -> AnyElement {
        let m = self.metrics(cx);
        let windows = m.roblox_count as i64;
        let gpu = m.gpu_pct.map(f64::from).filter(|_| windows > 0);
        let open: Vec<AccountDto> = self.accounts_in(cx).iter().filter(|a| pages::accounts::is_local(a)).cloned().collect();
        let gauge = |name: &str, pct: f64, tone: u32| {
            let col = if pct >= LOAD_FULL { c(BAD) } else if pct >= LOAD_BUSY { c(WARN) } else { c(tone) };
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(3.))
                .child(div().relative().size(px(44.)).child(ring(pct as f32, 44., 4., col)).child(div().absolute().inset_0().flex().items_center().justify_center().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(format!("{pct:.0}"))))
                .child(div().text_size(px(9.5)).line_height(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(super::fly::quiet()).child(name.to_string()))
        };
        let title = if windows > 0 { self.i18n.tn("pill.windows", windows, &[]) } else { self.tr("pill.noWindows") };
        let sub = match open.iter().filter_map(|a| a.since()).min() {
            Some(t) => Some(self.i18n.tv("pill.openFor", &[("t", &crate::time::clock(crate::time::now_secs() - t))])),
            None => m.fit.as_ref().map(|f| i64::from(f.max)).filter(|n| windows == 0 && *n > 0).map(|n| self.i18n.tn("pill.fits", n, &[])),
        };
        let head = show
            .on(0, div())
            .h(px(CARD_HEAD))
            .pl(px(74.))
            .pr(px(18.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .child(div().text_size(px(16.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).truncate().child(title))
                    .children(sub.map(|s| div().mt(px(2.)).text_size(px(T_S)).line_height(px(16.)).text_color(super::fly::quiet()).child(s))),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(12.))
                    .mt(px(4.))
                    .child(gauge("CPU", m.pc_cpu_pct.unwrap_or(0.), TONES[0]))
                    .child(gauge("RAM", f64::from(m.used_pct), TONES[1]))
                    .when_some(gpu, |d, g| d.child(gauge("GPU", g, TONES[2]))),
            );
        let mut list = div().px(px(14.)).flex().flex_col().gap(px(6.));
        for (i, a) in open.iter().take(CARD_ROWS).enumerate() {
            let game = a.game().map(|g| g.name.as_str()).filter(|g| !g.is_empty()).map(crate::pages::home::clean);
            let up = a.since().map(|t| crate::time::clock(crate::time::now_secs() - t));
            let sub = [game, up].into_iter().flatten().collect::<Vec<_>>().join(", ");
            let picture = a.game().and_then(|g| g.icon_url.clone()).filter(|u| !u.is_empty()).and_then(|u| images::pic(&u, cx));
            let samples = RAM_HISTORY.with(|h| h.borrow().get(&a.id).map(|(_, s)| s.iter().copied().collect::<Vec<f32>>()).unwrap_or_default());
            let ram = m.accounts.iter().find(|x| x.id == a.id).map(|x| pages::accounts::mb_text(x.ram_mb as f64)).unwrap_or_default();
            let row = div()
                .id(("pill-win", i))
                .h(px(CARD_ROW))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(14.))
                .bg(ca(WHITE, 0.065))
                .hover(|d| d.bg(ca(WHITE, 0.1)))
                .cursor_pointer()
                .on_click(cx.listener(|r, _, _, cx| {
                    r.pill_led_away(Pill::Left, cx);
                    crate::pages::accounts::set_win_view(r, true);
                    r.go(Page::Accounts);
                    cx.notify();
                }))
                .child(
                    div()
                        .relative()
                        .size(px(42.))
                        .flex_none()
                        .child(match picture {
                            Some(p) => img(p).size(px(42.)).rounded(px(11.)).object_fit(ObjectFit::Cover).into_any_element(),
                            None => div().size(px(42.)).rounded(px(11.)).bg(ca(WHITE, 0.07)).flex().items_center().justify_center().child(icon("gamepad", 18., ca(TEXT, 0.6))).into_any_element(),
                        })
                        .child(div().absolute().right(px(-5.)).bottom(px(-5.)).child(pages::accounts::stacked(a, 22., RAISED_2, cx))),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(div().text_size(px(T_M)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).truncate().child(pages::accounts::label(a)))
                        .child(div().text_size(px(T_S)).line_height(px(16.)).text_color(super::fly::quiet()).truncate().child(sub)),
                )
                .child(spark(samples, 74., 26., c(TONES[i % TONES.len()])))
                .child(div().w(px(62.)).flex_none().flex().justify_end().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(ram));
            list = list.child(show.on(i + 1, div()).child(no_pick(row)));
        }
        let foot = show
            .on(4, div())
            .absolute()
            .left(px(14.))
            .right(px(14.))
            .bottom(px(16. - (1. - show.part(4)) * 12.))
            .flex()
            .gap(px(8.))
            .child(no_pick(Button::new("pill-stats", self.tr("nav.stats")).icon("gauge").small().pill().on_click(cx.listener(|r, _, _, cx| {
                r.pill_led_away(Pill::Left, cx);
                r.go(Page::Stats);
                cx.notify();
            }))))
            .child(no_pick(Button::new("pill-clean-ram", self.tr("ram.clean")).icon("shield").small().pill().disabled(crate::clean_ram::running()).tip(self.tr("ram.cleanDesc")).on_click(cx.listener(|r, _, w, cx| {
                r.pill_led_away(Pill::Left, cx);
                crate::clean_ram::open(r, w, cx);
            }))))
            .child(div().flex_1())
            .when(windows > 0, |d| d.child(no_pick(Button::new("pill-close-all", self.tr("sys.closeAll")).icon("power").small().pill().on_click(cx.listener(|r, _, window, cx| r.close_all(false, window, cx))))));
        div().relative().size_full().font_features(tnum()).child(head).child(list).child(foot).into_any_element()
    }

    // ── The song ──────────────────────────────────────────────────────────────────────────────────────────────────
    /// The song large: its cover filling the form's left end, its title and artist, where it is, and the keys; on its
    /// cover's own colour, dark. Gives the form, its cover (which comes from the pill's small round one) and its ground.
    /// `body`: how large it is drawn now, and its corner.
    pub(super) fn music_form(&mut self, show: &Show, body: (f32, f32, f32), form: (f32, f32), cx: &mut Context<Self>) -> Option<(AnyElement, AnyElement, Hsla)> {
        let s = self.music(cx)?;
        let tone = s.cover.as_deref().and_then(|p| images::tone(p, cx));
        let ground = song_ground(tone);
        let white = |a: f32| hsla(0., 0., 1., a);
        self.song_ticks(&s, cx);
        let at = s.at().filter(|(_, len)| *len > 0);
        let side = MUSIC.1;
        let inner = MUSIC.0 - side - 24. - 22.;

        // The cover: the pill's small round one grown into the form's whole left end, its right corners straight then.
        let (_, h, r) = body;
        let k = sm(0.04, 0.27, show.q);
        // (It lies inside the glass's bright rim, which goes round it as round the rest of the card.)
        let rim = SONG_RIM;
        let (across, tall) = (h.min(side) - rim, (h - rim).min(side) - rim);
        // (With the words under it the card goes on below its foot: its corner there stays within the card's own,
        // touching it, and is square once the card's has gone past.)
        let r = (r - rim).max(0.);
        let foot = (r - (h - 2. * rim - tall)).max(0.);
        let (turn, square) = (sm(0., 0.35, k), sm(0.1, 0.6, k));
        let (from, to) = (SONG_IN / 2., |a: f32, b: f32| px(mix(a, b, turn)));
        let round = Corners { top_left: to(from, r), bottom_left: to(from, foot), top_right: px(from * (1. - square)), bottom_right: px(from * (1. - square)) };
        let place = (mix(show.small_at.0 + SONG_AT, show.glass.0 + rim, k), mix(show.small_at.1 + SONG_AT, show.glass.1 + rim, k), mix(SONG_IN, across, k), mix(SONG_IN, tall, k));
        let cover = s.cover.as_deref().and_then(|p| song_cover(p, side, place, round, cx));
        let picture = div()
            .absolute()
            .inset_0()
            .map(|d| match cover {
                Some(p) => d.child(p),
                None => d
                    .child(div().absolute().left(px(place.0)).top(px(place.1)).w(px(place.2)).h(px(place.3)).bg(white(0.08 * k)).rounded_tl(round.top_left).rounded_bl(round.bottom_left))
                    .child(song_mark(&s, 56., mix(12., 56., k), (place.0 + place.2 / 2., place.1 + place.3 / 2.))),
            })
            .into_any_element();

        let progress = at.map(|at| self.song_bar(at, inner, cx));
        let keys = show.on(4, div()).mt(px(if at.is_some() { 4. } else { 20. })).child(self.song_keys(&s, cx));
        let content = div()
            .absolute()
            .left(px(side + 24.))
            .top(px(22.))
            .w(px(inner))
            .flex()
            .flex_col()
            .child(show.on(0, div()).flex().items_center().gap(px(7.)).h(px(18.)).text_size(px(12.5)).text_color(white(0.7)).child(icon(s.player.icon(), 16., c(s.player.colour()))).child(s.player.name()))
            .child(
                show.on(1, div())
                    .mt(px(9.))
                    .child(div().text_size(px(22.)).line_height(px(27.)).font_weight(FontWeight::BOLD).text_color(white(1.)).truncate().child(s.title.clone()))
                    .child(div().mt(px(3.)).h(px(18.)).text_size(px(T_M)).line_height(px(18.)).text_color(white(0.72)).truncate().child(s.artist.clone())),
            )
            .children(progress.map(|p| show.on(2, div()).mt(px(10.)).child(p)))
            .child(keys);
        let key = self.song_words_key(&s, cx).map(|k| div().absolute().right(px(54.)).top(px(14.)).opacity(show.tuck()).child(k));
        let more = form.1 - side;
        let words = self.song_words(false, MUSIC.0 - 48., more, show, cx).map(|w| div().absolute().left(px(24.)).top(px(side)).child(w));
        Some((div().relative().size_full().font_features(tnum()).child(content).children(words).children(key).child(self.tuck(Pill::Music, show, 14., true, cx)).into_any_element(), picture, ground))
    }

    /// While a song plays, where it is moves on: the forms' part is drawn again each second.
    pub(super) fn song_ticks(&self, s: &crate::media::Playing, cx: &mut Context<Self>) {
        // While it plays, where it is moves on: drawn again as the song's next second starts, while the form is open.
        // (Once a second from whenever it was drawn, the count turned over anywhere in the second, so one second showed
        // for longer and the next for less.) A little after the turn, so the count it reads is past it even with
        // Windows' timers a tick late. Only the forms' part is drawn again (shell/parts.rs): where the song is comes
        // from the clock as it is drawn, nothing of Root's changed.
        // (And as the next line of its words is sung, or while they are looked for.)
        let second = s.playing.then(|| s.at().map_or(1000, |(at, _)| 1000 - at % 1000 + 20));
        let Some(wait) = second.into_iter().chain(self.fly.words.wake()).min() else { return };
        let at = Instant::now() + Duration::from_millis(wait);
        if TICK_ASKED.with(|t| t.get()).is_some_and(|asked| asked <= at) {
            return;
        }
        TICK_ASKED.with(|t| t.set(Some(at)));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(wait)).await;
            // (One asked for later, for sooner, has drawn it.)
            if TICK_ASKED.with(|t| t.get()) == Some(at) {
                TICK_ASKED.with(|t| t.set(None));
                this.update(cx, |r, cx| r.over_changed(cx)).ok();
            }
        })
        .detach();
    }

    /// Where the song is, `inner` wide, to be pressed and dragged.
    pub(super) fn song_bar(&self, (pos, len): (u64, u64), inner: f32, cx: &mut Context<Self>) -> Div {
        let white = |a: f32| hsla(0., 0., 1., a);
        let mmss = |ms: u64| format!("{}:{:02}", ms / 60_000, ms / 1000 % 60);
        use crate::pages::profile_media::{held, music_zones};
        // (A press on the bar goes to that place in the song, a drag carries it along: shown where it is held.)
        let (pos, part, holding) = match held("cap-music") {
            Some(p) => ((len as f32 * p) as u64, p, true),
            None => (pos, (pos as f32 / len as f32).clamp(0., 1.), false),
        };
        div()
            .child(
                // (The press reaches past the thin line, above and below it.)
                no_pick(
                    div()
                        .relative()
                        .w(px(inner))
                        .h(px(17.))
                        .child(div().absolute().left_0().right_0().top(px(6.)).h(px(5.)).rounded(px(3.)).bg(white(0.18)))
                        .child(div().absolute().left_0().top(px(6.)).h(px(5.)).w(px(inner * part)).rounded(px(3.)).bg(white(1.)))
                        .when(holding, |d| d.child(div().absolute().left(px(inner * part - 6.)).top(px(2.5)).size(px(12.)).rounded_full().bg(white(1.))))
                        .child(music_zones("cap-music", cx)),
                ),
            )
            .child(div().flex().justify_between().text_size(px(11.5)).line_height(px(14.)).text_color(white(0.62)).child(mmss(pos)).child(format!("-{}", mmss(len.saturating_sub(pos)))))
    }

    pub(super) fn song_keys(&self, s: &crate::media::Playing, cx: &mut Context<Self>) -> Div {
        let white = |a: f32| hsla(0., 0., 1., a);
        use crate::media::Act;
        let key = |id: &'static str, name: &'static str, tip: &str, act: Act, cx: &mut Context<Self>| {
            let tip: SharedString = self.tr(tip).into();
            no_pick(
                div()
                    .id(id)
                    .size(px(42.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .hover(|d| d.bg(hsla(0., 0., 1., 0.1)))
                    .cursor_pointer()
                    .child(icon(name, 23., hsla(0., 0., 1., 1.)))
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                    .on_click(cx.listener(move |r, _, _, cx| music_go(r, act, cx))),
            )
        };
        div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(24.))
            .child(key("pill-back", "skipBack", "music.back", Act::Back, cx))
            .child(no_pick(
                div()
                    .id("pill-play")
                    .size(px(50.))
                    .rounded_full()
                    .bg(white(0.95))
                    .hover(|d| d.bg(hsla(0., 0., 1., 1.)))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(if s.playing { "pause" } else { "play" }, 22., hsla(0., 0., 0.08, 1.)))
                    .on_click(cx.listener(|r, _, _, cx| music_go(r, Act::Toggle, cx))),
            ))
            .child(key("pill-next", "skipNext", "music.next", Act::Next, cx))
    }

    /// The song over the pill's own place: its cover, title and artist, where it is, and the keys.
    pub(super) fn music_card(&mut self, show: &Show, form: (f32, f32), cx: &mut Context<Self>) -> Option<(AnyElement, AnyElement, Hsla)> {
        let s = self.music(cx)?;
        let tone = s.cover.as_deref().and_then(|p| images::tone(p, cx));
        let ground = song_ground(tone);
        let white = |a: f32| hsla(0., 0., 1., a);
        self.song_ticks(&s, cx);
        let at = s.at().filter(|(_, len)| *len > 0);
        const COVER: f32 = 84.;
        // (The cover comes from the pill's small round one.)
        let k = sm(0.04, 0.6, show.q);
        let side = mix(SONG_IN, COVER, k);
        let round = mix(SONG_IN / 2., 14., k);
        let place = (mix(show.small_at.0 + SONG_AT, show.inset_at.0 + show.px(20.), k), mix(show.small_at.1 + SONG_AT, show.inset_at.1 + show.px(18.), k));
        let cover = s.cover.as_deref().and_then(|p| song_cover(p, COVER, (place.0, place.1, side, side), Corners::all(px(round)), cx));
        let picture = div()
            .absolute()
            .inset_0()
            .map(|d| match cover {
                Some(p) => d.child(p),
                None => d
                    .child(div().absolute().left(px(place.0)).top(px(place.1)).size(px(side)).rounded(px(round)).bg(white(0.08 * k)))
                    .child(song_mark(&s, 30., mix(12., 30., k), (place.0 + side / 2., place.1 + side / 2.))),
            })
            .into_any_element();
        let inner = MUSIC_CARD.0 - 40.;
        let words = show
            .on(0, div())
            .h(px(COVER))
            .pl(px(COVER + 16.))
            .flex()
            .items_center()
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .child(div().text_size(px(18.)).line_height(px(23.)).font_weight(FontWeight::SEMIBOLD).text_color(white(1.)).truncate().child(s.title.clone()))
                    .when(!s.artist.trim().is_empty(), |d| d.child(div().mt(px(2.)).text_size(px(T_M)).text_color(white(0.72)).truncate().child(s.artist.clone())))
                    .child(div().mt(px(9.)).child(playing_bars("pill-eq", s.playing, tone.map_or(c(OK), |t| lift(c(t)))))),
            )
            .child(div().self_start().flex_none().flex().items_center().gap(px(10.)).children(self.song_words_key(&s, cx)).child(icon(s.player.icon(), 20., c(s.player.colour()))));
        let more = form.1 - MUSIC_CARD.1;
        let lines = self.song_words(true, inner, more, show, cx);
        let content = div()
            .relative()
            .size_full()
            .px(px(20.))
            .py(px(18.))
            .flex()
            .flex_col()
            .font_features(tnum())
            .child(words)
            .children(lines.map(|l| div().flex_none().child(l)))
            .children(at.map(|at| show.on(2, div()).mt(px(12.)).child(self.song_bar(at, inner, cx))))
            .child(show.on(4, div()).mt(px(if at.is_some() { 4. } else { 30. })).child(self.song_keys(&s, cx)));
        Some((content.into_any_element(), picture, ground))
    }

    /// Multi-Roblox's tile or key: on (asked first: Roblox's rules), off, or where what is wrong with it is told.
    pub(super) fn multi_pressed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (multi, to_updates, _) = multi_now(&self.state_in(cx));
        if to_updates {
            self.version_pressed(cx);
        } else if !multi {
            self.confirm(self.tr("set.multiConfirmTitle"), self.tr("set.multiConfirm"), self.tr("set.multiOk"), false, Some("multi"), window, cx, |r, _| {
                r.send(Cmd::SetSettings(SettingsPatch { multi_instance: Some(true), ..Default::default() }))
            });
        } else {
            self.multi_off();
        }
        cx.notify();
    }

    /// Multi-Roblox turned off at the bar: at once, and what that means from now on is said (turning it on asks first).
    pub(super) fn multi_off(&mut self) {
        self.send(Cmd::SetSettings(SettingsPatch { multi_instance: Some(false), ..Default::default() }));
        self.toast = Some((self.tr("mh.off"), "info".into()));
    }

    pub(super) fn version_pressed(&mut self, cx: &mut Context<Self>) {
        self.pill_led_away(Pill::Right, cx);
        self.settings.part = pages::settings::Part::Roblox;
        self.go(Page::Settings);
        cx.notify();
    }

    pub(super) fn widgets_pressed(&mut self, window: &Window, cx: &mut Context<Self>) {
        crate::widgets::toggle(self, window, cx);
        self.over_changed(cx);
    }

    /// Bloxkeep's own: what is new, or the update that waits (it restarts the app, asked first).
    pub(super) fn app_pressed(&mut self, cx: &mut Context<Self>) {
        let st = self.state_in(cx);
        let ready = st.update.status.as_str() == "ready" && !st.update.quiet;
        self.pill_led_away(Pill::Right, cx);
        if ready {
            self.ask_typed::<()>(Cmd::ApplyUpdate, cx, |_, _| {});
        } else {
            crate::pages::extras::ask_whats_new(self, cx);
        }
        cx.notify();
    }

    // ── The versions ──────────────────────────────────────────────────────────────────────────────────────────────
    /// Roblox's version, Multi-Roblox, the mini window and the widgets as tiles (the three that turn on are yellow while
    /// on, as Control Center's), and Bloxkeep's own version along the foot.
    pub(super) fn right_form(&self, show: &Show, form: (f32, f32), card: bool, cx: &mut Context<Self>) -> AnyElement {
        let st = self.state_in(cx);
        let (multi, _, multi_warn) = multi_now(&st);
        let mini_open = st.mini_open;
        let widgets = crate::widgets::on();
        let version = st.update.current.as_str().to_string();
        let ready = Some(st.update.status.as_str()) == Some("ready") && !st.update.quiet;
        let no_roblox = !st.roblox_installed;
        let rbx = (!no_roblox).then(|| self.roblox_version_words(&st)).flatten();
        let tile_w = (form.0 - 32. - 10.) / 2.;
        let tile = |id: &'static str, lit: bool| {
            div()
                .id(id)
                .w(px(tile_w))
                .h(px(if card { 104. } else { 108. }))
                .rounded(px(18.))
                .px(px(14.))
                .py(px(13.))
                .flex()
                .flex_col()
                .cursor_pointer()
                .bg(if lit { c(FACE) } else { ca(WHITE, 0.065) })
                .hover(move |d| d.bg(if lit { c(FACE_HI) } else { ca(WHITE, 0.1) }))
                .text_color(if lit { c(INK) } else { c(TEXT) })
        };
        let disc = |lit: bool| div().size(px(30.)).flex_none().rounded_full().bg(if lit { hsla(0., 0., 0., 0.12) } else { ca(WHITE, 0.1) }).flex().items_center().justify_center();
        let mark = |name: &'static str, lit: bool| disc(lit).child(icon(name, 16., if lit { c(INK) } else { c(TEXT) }));
        let name = |s: String| div().mt_auto().text_size(px(15.5)).line_height(px(19.)).font_weight(FontWeight::BOLD).truncate().child(s);
        let sub = |s: String, lit: bool, warn: bool| div().mt(px(1.)).text_size(px(12.)).line_height(px(16.)).truncate().text_color(if warn { c(WARN) } else if lit { ca(INK, 0.72) } else { super::fly::quiet() }).child(s);

        // Roblox's version: up to date, or what is newer (orange); leads to Settings › Roblox version.
        let (words, old) = rbx.as_ref().map_or((if no_roblox { "—".to_string() } else { "…".to_string() }, false), |(v, old, _)| (v.clone(), *old));
        let latest = rbx.is_some() && !old;
        let roblox = tile("pill-rbx", false)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(mark("roblox", false))
                    .when(latest, |d| d.child(div().text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(c(OK)).child(self.tr("pill.latest")))),
            )
            .child(name(words).when(old, |d| d.text_color(c(WARN))))
            .child(sub(self.tr("pill.rbxInUse"), false, false))
            .on_click(cx.listener(|r, _, _, cx| r.version_pressed(cx)));
        // Multi-Roblox: on, off, or needing a look (orange; then it leads to Settings › Roblox updates).
        let lit = multi && !multi_warn;
        let multi_tile = tile("pill-multi", lit)
            .child({
                let ink = if lit { c(INK) } else { c(TEXT) };
                disc(lit).child(crate::icon_play::icon("multi", crate::icon_play::Move::Sheets, 16., ink, ink))
            })
            .child(name(self.tr("multi.title")))
            .child(sub(self.tr(if multi_warn { "pill.check" } else if multi { "pill.on" } else { "pill.off" }), lit, multi_warn))
            .on_click(cx.listener(|r, _, window, cx| r.multi_pressed(window, cx)));
        let mini = tile("pill-mini", mini_open)
            .child(mark("screens", mini_open))
            .child(name(self.tr("sys.mini")))
            .child(sub(self.tr(if mini_open { "pill.on" } else { "pill.off" }), mini_open, false))
            .on_click(cx.listener(|r, _, _, _| r.send(Cmd::ToggleMini)));
        let desk = tile("pill-widgets", widgets)
            .child(mark("grid", widgets))
            .child(name(self.tr("pill.widgets")))
            .child(sub(self.tr(if widgets { "pill.on" } else { "pill.off" }), widgets, false))
            .on_click(cx.listener(|r, _, window, cx| r.widgets_pressed(window, cx)));
        // Bloxkeep's version: What's new; an update in and waiting, Update (it restarts the app, asked first).
        let news = sub(self.tr(if ready { "bar.update" } else { "pill.news" }), false, false).when(ready, |d| d.text_color(c(FACE)));
        let (foot, logo) = if card { (56., 34.) } else { (72., 42.) };
        let app = div()
            .id("pill-app")
            .h(px(foot))
            .rounded(px(18.))
            .px(px(14.))
            .flex()
            .items_center()
            .gap(px(13.))
            .cursor_pointer()
            .bg(ca(WHITE, 0.065))
            .hover(|d| d.bg(ca(WHITE, 0.1)))
            .text_color(c(TEXT))
            .child(div().flex_none().size(px(logo)).child(crate::crisp::mark(logo)))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .child(div().text_size(px(15.5)).line_height(px(19.)).font_weight(FontWeight::BOLD).truncate().child(if version.is_empty() { "Bloxkeep".to_string() } else { format!("Bloxkeep {version}") }))
                    .child(news),
            )
            .child(icon("chevronRight", 16., ca(TEXT, 0.6)))
            .on_click(cx.listener(|r, _, _, cx| r.app_pressed(cx)));
        if card {
            let row = |i: usize, a: Stateful<Div>, b: Stateful<Div>| div().flex().gap(px(10.)).child(show.on(i, div()).child(no_pick(a))).child(show.on(i + 1, div()).child(no_pick(b)));
            return div().size_full().p(px(16.)).flex().flex_col().gap(px(10.)).font_features(tnum()).child(row(0, roblox, multi_tile)).child(row(2, mini, desk)).child(show.on(4, div()).child(no_pick(app))).into_any_element();
        }
        div()
            .relative()
            .size_full()
            .font_features(tnum())
            .child(show.on(0, div()).h(px(60.)).pl(px(20.)).pr(px(60.)).pt(px(20.)).text_size(px(19.)).line_height(px(23.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).truncate().child(self.tr("pill.about")))
            .child(
                div()
                    .px(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().flex().gap(px(10.)).child(show.on(1, div()).child(no_pick(roblox))).child(show.on(2, div()).child(no_pick(multi_tile))))
                    .child(div().flex().gap(px(10.)).child(show.on(3, div()).child(no_pick(mini))).child(show.on(4, div()).child(no_pick(desk))))
                    .child(show.on(4, div()).child(no_pick(app))),
            )
            .child(self.tuck(Pill::Right, show, 14., false, cx))
            .into_any_element()
    }
}

/// Multi-Roblox: whether it is on, whether something of Roblox's own update is behind what is wrong with it, and whether
/// anything is.
pub(super) fn multi_now(st: &CoreState) -> (bool, bool, bool) {
    let (multi, armed) = (st.multi.enabled, st.multi.armed);
    let closed = multi && st.roblox_updates.closed.is_some();
    let check = st.roblox_updates.watch.check.as_deref().unwrap_or_default();
    let watched = multi && armed && !closed && ["changed", "renamed", "gone"].contains(&check) && !st.roblox_updates.watch.worked;
    (multi, closed || watched, closed || watched || (multi && !armed))
}

/// The song's ground: its cover's own colour, dark.
pub(super) fn song_ground(tone: Option<u32>) -> Hsla {
    tone.map_or(hsla(0., 0., 0.13, 1.), |t| {
        let h = c(t);
        hsla(h.h, h.s.min(0.45), 0.16, 1.)
    })
}

/// A colour light enough to read on it.
pub(super) fn lift(h: Hsla) -> Hsla {
    hsla(h.h, h.s.max(0.55), h.l.max(0.62), 1.)
}

/// How many of `open` windows the form lists in a window `view_h` tall.
fn left_rows(open: usize, view_h: f32) -> usize {
    let room = |more: f32| ((view_h - super::launch_form::ROOM - LEFT_HEAD - LEFT_FOOT - more) / (ROW_H + ROW_GAP)).floor().max(1.) as usize;
    if open <= room(0.) { open } else { room(MORE_H) }
}

/// A small line of the last minute's samples, `w` × `h`, its own scale (lowest to highest seen).
fn spark(samples: Vec<f32>, w: f32, h: f32, tone: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            if samples.len() < 2 {
                return;
            }
            let (lo, hi) = samples.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
            let span = (hi - lo).max(hi * 0.05).max(1.);
            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
            let step = w / (SPARK_N - 1) as f32;
            let start = w - step * (samples.len() - 1) as f32;
            let at = |i: usize, v: f32| point(px(x0 + start + step * i as f32), px(y0 + 2. + (h - 4.) * (1. - (v - lo) / span)));
            let mut pb = PathBuilder::stroke(px(1.6));
            pb.move_to(at(0, samples[0]));
            for (i, v) in samples.iter().enumerate().skip(1) {
                pb.line_to(at(i, *v));
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, tone);
            }
        },
    )
    .w(px(w))
    .h(px(h))
    .flex_none()
}
