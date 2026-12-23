// ───────────────────────── Emoji for a text box ─────────────────────────
// The picker beside a text box (the profile's thought bubble, a chat's message box), as the approved mock-up has it
// (emoji-mart's layout): the groups' tabs along its top, a search box, the emoji in rows of nine under each group's
// name (Recently used first), and at its foot the emoji under the mouse with its name, and the skin tone. A pick goes
// in where the box's cursor stands. One picker for the app: open at one box at a time.
use super::*;
use crate::emoji_data::{EMOJI, GROUPS, TONES};
use gpui_kit::component::input::{InputState, TextareaState};

const COLS: usize = 9;
const CELL: f32 = 36.;
/// Rows the list shows at once.
const SHOWN: f32 = 7.;
const RECENT_KEY: &str = "emojiRecent";
const TONE_KEY: &str = "emojiTone";
const RECENT_MAX: usize = 18;
/// The tabs' icons: Recently used, then GROUPS in order.
const TAB_ICONS: [&str; 9] = ["clock", "smile", "leaf", "food", "gamepad", "car", "bulb", "hash", "flag"];
/// The skin tone button's colours: none (the yellow emoji), then light to dark.
const TONE_COLOURS: [u32; 6] = [0xfbbf24, 0xf7dcb4, 0xe0bb95, 0xbf8f68, 0x9b643d, 0x594539];

/// The box a pick goes into: one line, or several (About me).
#[derive(Clone)]
pub(crate) enum Target {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>),
}

impl From<&Entity<InputState>> for Target {
    fn from(e: &Entity<InputState>) -> Self {
        Target::Line(e.clone())
    }
}

impl From<&Entity<TextareaState>> for Target {
    fn from(e: &Entity<TextareaState>) -> Self {
        Target::Area(e.clone())
    }
}

pub struct Picker {
    pub(super) open: bool,
    /// Which box it is open at (its button's and its hanging's name for it), and that box.
    place: &'static str,
    target: Option<Target>,
    /// When a click outside last shut it (so the click on its button that shut it doesn't open it again).
    closed: Option<std::time::Instant>,
    /// The emoji under the mouse (as it goes in, tone and all) and its name.
    hover: Option<(String, &'static str)>,
    /// The tones' row shown in the foot in place of the name.
    tones_open: bool,
    scroll: UniformListScrollHandle,
}

impl Default for Picker {
    fn default() -> Self {
        Self {
            // (A shot of the picker open: BLOXKEEP_SHOT_EMOJI, its search typed in BLOXKEEP_SHOT_EMOJI_FIND.)
            #[cfg(feature = "shot")]
            open: std::env::var("BLOXKEEP_SHOT_EMOJI").is_ok(),
            #[cfg(not(feature = "shot"))]
            open: false,
            // (BLOXKEEP_SHOT_EMOJI=chat, about, shout or note: open at that box.)
            #[cfg(feature = "shot")]
            place: match std::env::var("BLOXKEEP_SHOT_EMOJI").as_deref() {
                Ok("chat") => "chat",
                Ok("about") => "about",
                Ok("shout") => "shout",
                Ok("note") => "note",
                _ => "bubble",
            },
            #[cfg(not(feature = "shot"))]
            place: "bubble",
            target: None,
            closed: None,
            hover: None,
            tones_open: false,
            scroll: UniformListScrollHandle::new(),
        }
    }
}

/// One row of the list: a group's name, or up to nine emoji (each with its name).
enum Row {
    Head(SharedString),
    Cells(Vec<(String, &'static str)>),
}

fn tone() -> usize {
    crate::prefs::get(TONE_KEY).and_then(|v| v.as_u64()).map_or(0, |t| (t as usize).min(5))
}

/// The emoji as it goes in: in the chosen skin tone when it has them.
fn toned(e: &'static str, row: u16, tone: usize) -> String {
    match TONES.get(row as usize) {
        Some(t) if tone > 0 => t[tone - 1].to_string(),
        _ => e.to_string(),
    }
}

fn recent() -> Vec<String> {
    crate::prefs::get(RECENT_KEY)
        .and_then(|v| v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()))
        .unwrap_or_default()
}

/// A name for an emoji as it is kept (a recent one may carry a skin tone).
fn name_of(e: &str) -> &'static str {
    EMOJI
        .iter()
        .find(|(_, x, _, row)| *x == e || TONES.get(*row as usize).is_some_and(|t| t.contains(&e)))
        .map_or("", |(_, _, n, _)| *n)
}

/// The list's rows, and the row each tab's group starts at (None for a group that has no row: Recently used while
/// nothing was picked yet). A search shows only what matches, under no name.
fn rows(root: &Root, find: &str) -> (Vec<Row>, [Option<usize>; 9]) {
    let tone = tone();
    let mut rows = Vec::new();
    let mut starts = [None; 9];
    let put = |rows: &mut Vec<Row>, cells: Vec<(String, &'static str)>| {
        for chunk in cells.chunks(COLS) {
            rows.push(Row::Cells(chunk.to_vec()));
        }
    };
    if !find.is_empty() {
        let words: Vec<String> = find.to_lowercase().split_whitespace().map(str::to_string).collect();
        let hits = EMOJI
            .iter()
            .filter(|(_, _, n, _)| words.iter().all(|w| n.split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(w.as_str()))))
            .map(|(_, e, n, row)| (toned(e, *row, tone), *n))
            .collect();
        put(&mut rows, hits);
        return (rows, starts);
    }
    let kept = recent();
    if !kept.is_empty() {
        starts[0] = Some(rows.len());
        rows.push(Row::Head(root.tr("pf.emoji.recent").into()));
        put(&mut rows, kept.into_iter().map(|e| {
            let n = name_of(&e);
            (e, n)
        }).collect());
    }
    for (g, _) in GROUPS.iter().enumerate() {
        starts[g + 1] = Some(rows.len());
        rows.push(Row::Head(root.tr(&format!("pf.emoji.g{g}")).into()));
        put(&mut rows, EMOJI.iter().filter(|(eg, ..)| *eg as usize == g).map(|(_, e, n, row)| (toned(e, *row, tone), *n)).collect());
    }
    (rows, starts)
}

/// A pick: in where the box's cursor stands, the box keeping the typing; first in Recently used.
fn pick(r: &mut Root, e: String, window: &mut Window, cx: &mut Context<Root>) {
    match r.profile.emoji.target.clone().unwrap_or_else(|| Target::Line(r.pf_bubble.clone())) {
        Target::Line(t) => t.update(cx, |s, cx| {
            s.focus(window, cx);
            s.insert(e.clone(), window, cx);
        }),
        Target::Area(t) => t.update(cx, |s, cx| {
            s.focus(window, cx);
            s.insert(e.clone(), window, cx);
        }),
    }
    let mut kept = recent();
    kept.retain(|x| *x != e);
    kept.insert(0, e);
    kept.truncate(RECENT_MAX);
    crate::prefs::set(RECENT_KEY, json!(kept));
    cx.notify();
}

/// Enter in the search box: the first emoji found goes in.
pub fn pick_first(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let find = crate::kit::input_text(&r.pf_emoji_find, cx);
    if find.is_empty() {
        return;
    }
    let (rows, _) = rows(r, &find);
    if let Some(Row::Cells(cells)) = rows.into_iter().next() {
        if let Some((e, _)) = cells.into_iter().next() {
            pick(r, e, window, cx);
        }
    }
}

pub(crate) fn close(r: &mut Root) {
    r.profile.emoji.open = false;
    r.profile.emoji.tones_open = false;
}

/// The smile button in a text box (`place` names the box; `input` is it).
pub(crate) fn button(root: &Root, place: &'static str, input: impl Into<Target>, cx: &mut Context<Root>) -> AnyElement {
    let open = root.profile.emoji.open && root.profile.emoji.place == place;
    let input: Target = input.into();
    div()
        .child(IconButton::new(SharedString::from(format!("emoji-{place}")), "smile").size(24.).on(open).tip(root.tr("pf.emoji.tip")).on_click(cx.listener(move |r, _, window, cx| {
            if r.profile.emoji.closed.is_some_and(|t| t.elapsed().as_millis() < 300) {
                return;
            }
            r.profile.emoji.open = !(r.profile.emoji.open && r.profile.emoji.place == place);
            r.profile.emoji.place = place;
            r.profile.emoji.target = Some(input.clone());
            r.profile.emoji.tones_open = false;
            if r.profile.emoji.open {
                r.pf_emoji_find.update(cx, |s, cx| s.set_value("", window, cx));
                r.profile.emoji.scroll.scroll_to_item(0, ScrollStrategy::Top);
            }
            cx.notify();
        })))
        .into_any_element()
}

/// The smile button with its picker hung from it (opening above it when `above`: a box at the window's foot), lined up
/// with the button's right edge. (Hung from the button, not the box: a box flush with its panel's clipped edge hid it.)
pub(crate) fn corner(root: &Root, place: &'static str, input: impl Into<Target>, above: bool, cx: &mut Context<Root>) -> AnyElement {
    let at = if above { PopAt::AboveRight(32.) } else { PopAt::BelowRight(32.) };
    div().relative().flex_none().child(button(root, place, input, cx)).child(hanging(root, place, at, cx)).into_any_element()
}

/// The picker for the box `place` names, at `at` of the box it is put in (that box `.relative()`).
pub(crate) fn hanging(root: &Root, place: &'static str, at: PopAt, cx: &mut Context<Root>) -> AnyElement {
    let open = root.profile.emoji.open && root.profile.emoji.place == place;
    popup(at, SharedString::from(format!("emoji-pop-{place}")), open, if open { panel(root, cx) } else { div().into_any_element() }).into_any_element()
}

fn panel(root: &Root, cx: &mut Context<Root>) -> AnyElement {
    let find = crate::kit::input_text(&root.pf_emoji_find, cx);
    #[cfg(feature = "shot")]
    let find = std::env::var("BLOXKEEP_SHOT_EMOJI_FIND").unwrap_or(find);
    let (rows, starts) = rows(root, &find);
    let line = ca(WHITE, 0.08);
    // The tab whose group is at the list's top (the last one started at or above it).
    let top = {
        let st = root.profile.emoji.scroll.0.borrow();
        st.deferred_scroll_to_item.as_ref().map(|d| d.item_index).unwrap_or_else(|| ((-f32::from(st.base_handle.offset().y)) / CELL + 0.5).max(0.) as usize)
    };
    let active = if find.is_empty() { starts.iter().enumerate().filter_map(|(i, s)| s.filter(|s| *s <= top).map(|_| i)).last() } else { None };
    let tabs = TAB_ICONS.iter().enumerate().map(|(i, &name)| {
        let on = active == Some(i);
        let can = starts[i].is_some();
        let label: SharedString = if i == 0 { root.tr("pf.emoji.recent") } else { root.tr(&format!("pf.emoji.g{}", i - 1)) }.into();
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(3.))
            .child(
                div()
                    .id(("pf-emoji-tab", i))
                    .size(px(H_M))
                    .rounded(px(R_S))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(can, |d| d.cursor_pointer().hover(|d| d.bg(ca(WHITE, 0.06))))
                    .child(icon(name, 18., if on { c(FACE) } else if can { c(MUTED) } else { ca(MUTED, 0.4) }))
                    .tooltip(move |_, cx| cx.new(|_| Tip(label.clone())).into())
                    .on_click(cx.listener(move |r, _, window, cx| {
                        let Some(row) = starts[i] else { return };
                        if !crate::kit::input_text(&r.pf_emoji_find, cx).is_empty() {
                            r.pf_emoji_find.update(cx, |s, cx| s.set_value("", window, cx));
                        }
                        r.profile.emoji.scroll.scroll_to_item(row, ScrollStrategy::Top);
                        cx.notify();
                    })),
            )
            .child(div().w(px(20.)).h(px(2.)).rounded(px(2.)).bg(if on { c(FACE) } else { ca(FACE, 0.) }))
    });
    let search = div()
        .px(px(12.))
        .pt(px(10.))
        .pb(px(6.))
        .child(
            div()
                .h(px(H_L))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(R_M))
                .bg(ca(0x000000, 0.22))
                .border_1()
                .border_color(ca(WHITE, 0.1))
                .child(icon("search", 16., c(MUTED)))
                .child(div().flex_1().min_w_0().text_size(px(T_M)).child(gpui_kit::component::input::Input::new(&root.pf_emoji_find).appearance(false).px_0())),
        );
    let count = rows.len();
    let rows = std::rc::Rc::new(rows);
    let list = if count == 0 {
        div().h(px(CELL * SHOWN)).flex().items_center().justify_center().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("pf.emoji.none")).into_any_element()
    } else {
        let rows = rows.clone();
        let this = cx.weak_entity();
        uniform_list("pf-emoji-rows", count, move |range, _, _cx| {
            range
                .map(|i| match &rows[i] {
                    Row::Head(name) => div()
                        .h(px(CELL))
                        .px(px(2.))
                        .pb(px(4.))
                        .flex()
                        .items_end()
                        .text_size(px(T_S))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(MUTED))
                        .child(name.clone())
                        .into_any_element(),
                    Row::Cells(cells) => div()
                        .h(px(CELL))
                        .flex()
                        .children(cells.iter().enumerate().map(|(j, (e, n))| {
                            let (e, n) = (e.clone(), *n);
                            let shown = e.clone();
                            let hovered = (e.clone(), n);
                            div()
                                .id(("pf-emoji", i * COLS + j))
                                .size(px(CELL))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(R_S))
                                .cursor_pointer()
                                .hover(|d| d.bg(ca(WHITE, 0.1)))
                                .text_size(px(22.))
                                .line_height(px(CELL))
                                .child(shown)
                                .on_hover({
                                    let this = this.clone();
                                    move |on: &bool, _, cx| {
                                        if *on {
                                            let _ = this.update(cx, |r, cx| {
                                                r.profile.emoji.hover = Some(hovered.clone());
                                                cx.notify();
                                            });
                                        }
                                    }
                                })
                                .on_click({
                                    let this = this.clone();
                                    move |_, window, cx| {
                                        let _ = this.update(cx, |r, cx| pick(r, e.clone(), window, cx));
                                    }
                                })
                        }))
                        .into_any_element(),
                })
                .collect::<Vec<_>>()
        })
        .track_scroll(&root.profile.emoji.scroll)
        .h(px(CELL * SHOWN))
        .px(px(12.))
        .into_any_element()
    };
    // The foot: what is under the mouse (else the first emoji, as emoji-mart shows), and the skin tone.
    let tone_now = tone();
    let shown = root.profile.emoji.hover.clone().or_else(|| match rows.first() {
        Some(Row::Cells(c)) => c.first().cloned(),
        _ => rows.get(1).and_then(|r| if let Row::Cells(c) = r { c.first().cloned() } else { None }),
    });
    let dot = |hex: u32| div().size(px(14.)).rounded_full().bg(c(hex));
    let foot_body = if root.profile.emoji.tones_open {
        div()
            .flex_1()
            .flex()
            .items_center()
            .gap(px(6.))
            .children(TONE_COLOURS.iter().enumerate().map(|(t, &hex)| {
                div()
                    .id(("pf-emoji-tone", t))
                    .size(px(H_M))
                    .rounded(px(R_S))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .border_1()
                    .border_color(if t == tone_now { c(FACE) } else { ca(WHITE, 0.) })
                    .hover(|d| d.bg(ca(WHITE, 0.08)))
                    .child(dot(hex))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        crate::prefs::set(TONE_KEY, json!(t));
                        r.profile.emoji.tones_open = false;
                        r.profile.emoji.hover = None;
                        cx.notify();
                    }))
            }))
            .into_any_element()
    } else {
        let (e, n) = shown.unwrap_or_default();
        let mut name = n.to_string();
        if let Some(f) = name.get(..1) {
            name = f.to_uppercase() + &name[1..];
        }
        let code: String = n.to_lowercase().chars().map(|ch| if ch.is_alphanumeric() { ch } else { '_' }).collect();
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().text_size(px(30.)).line_height(px(36.)).child(e))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).truncate().child(name))
                    .when(!code.is_empty(), |d| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).font_family("Cascadia Mono").truncate().child(format!(":{code}:")))),
            )
            .into_any_element()
    };
    let tone_button = div()
        .id("pf-emoji-tones")
        .size(px(H_M))
        .flex_none()
        .rounded(px(R_S))
        .border_1()
        .border_color(ca(WHITE, 0.14))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|d| d.bg(ca(WHITE, 0.06)))
        .child(dot(TONE_COLOURS[tone_now]))
        .tooltip({
            let t: SharedString = root.tr("pf.emoji.tone").into();
            move |_, cx| cx.new(|_| Tip(t.clone())).into()
        })
        .on_click(cx.listener(|r, _, _, cx| {
            r.profile.emoji.tones_open = !r.profile.emoji.tones_open;
            cx.notify();
        }));
    div()
        .id("pf-emoji-panel")
        .occlude()
        .w(px(COLS as f32 * CELL + 28.))
        .rounded(px(R_L))
        .bg(c(RAISED_2))
        .border_1()
        .border_color(ca(WHITE, 0.12))
        .flex()
        .flex_col()
        .overflow_hidden()
        .on_mouse_down_out(cx.listener(|r, _, _, cx| {
            if r.profile.emoji.open {
                close(r);
                r.profile.emoji.closed = Some(std::time::Instant::now());
                cx.notify();
            }
        }))
        .child(div().flex().justify_between().px(px(8.)).pt(px(6.)).border_b_1().border_color(line).children(tabs))
        .child(search)
        .child(list)
        .child(div().flex().items_center().gap(px(12.)).px(px(14.)).py(px(10.)).border_t_1().border_color(line).bg(ca(0x000000, 0.16)).child(foot_body).child(tone_button))
        .into_any_element()
}
