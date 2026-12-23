// The mini window: the accounts running now, each with its state, game, RAM, Show and Close; Close all (asked first,
// as the main page asks) and Open Bloxkeep at the foot (MiniView.tsx, app.css .pn.mini, part for part). The core sends
// the list every two seconds ("mini"); rows keep their account.
use bk_base::page_msg::MiniAct;
use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{prelude::*, *};
use bk_base::events::{MiniView, MiniRow};

use super::{Body, ToolPage, drag_row, mb, title_icon};
use crate::{kit::*, theme::*};

/// No click this soon after a row appeared or moved: it was meant for what was there before.
const SETTLE: Duration = Duration::from_millis(500);
/// After Close, its buttons stay off this long; Roblox normally ends well within it, and the row with it.
const CLOSE_WAIT: Duration = Duration::from_secs(10);

pub struct Mini {
    data: MiniView,
    asking: bool,
    remember: bool,
    closing: HashMap<String, Instant>,
    /// Where each row was last drawn, and since when.
    places: HashMap<String, (usize, Instant)>,
    from: Rc<Cell<Option<Point<Pixels>>>>,
    scroll: ScrollHandle,
}

impl Mini {
    pub fn new(data: MiniView) -> Mini {
        let mut m = Mini { data: MiniView::default(), asking: false, remember: false, closing: HashMap::new(), places: HashMap::new(), from: Rc::new(Cell::new(None)), scroll: ScrollHandle::new() };
        m.set(data);
        m
    }

    pub fn set(&mut self, data: MiniView) {
        self.data = data;
        let now = Instant::now();
        let ids: Vec<String> = self.clients().iter().map(|c| c.id.clone()).collect();
        for (i, id) in ids.iter().enumerate() {
            if self.places.get(id).is_none_or(|(at, _)| *at != i) {
                self.places.insert(id.clone(), (i, now));
            }
        }
        self.places.retain(|id, _| ids.contains(id));
        self.closing.retain(|id, at| at.elapsed() < CLOSE_WAIT && ids.contains(id));
    }

    fn clients(&self) -> &[MiniRow] { &self.data.clients }
    fn settled(&self, id: &str) -> bool {
        self.places.get(id).is_none_or(|(_, since)| since.elapsed() >= SETTLE)
    }
    fn can_close_all(&self) -> bool {
        self.data.unlocked && (!self.clients().is_empty() || self.data.roblox_count as i64 > 0)
    }
}


fn mini(t: &mut ToolPage) -> Option<&mut Mini> {
    match &mut t.body {
        Body::Mini(m) => Some(m),
        _ => None,
    }
}

/// Esc hides the window, or first takes back the question.
pub fn key(t: &mut ToolPage, key: &str, cx: &mut Context<ToolPage>) -> bool {
    if key != "escape" {
        return false;
    }
    let link = t.link;
    if let Some(m) = mini(t) {
        if m.asking {
            m.asking = false;
            cx.notify();
        } else {
            link.act(MiniAct::Hide);
        }
    }
    true
}

fn close_all(t: &mut ToolPage, cx: &mut Context<ToolPage>) {
    let link = t.link;
    let Some(m) = mini(t) else { return };
    if !m.can_close_all() {
        return;
    }
    if m.data.ask_close_all {
        m.remember = false;
        m.asking = true;
        cx.notify();
    } else {
        link.act(MiniAct::CloseAll { remember: false });
    }
}

pub fn render(t: &ToolPage, _window: &mut Window, cx: &mut Context<ToolPage>) -> AnyElement {
    let Body::Mini(m) = &t.body else { return div().into_any_element() };
    let unlocked = m.data.unlocked;
    let clients = m.clients();
    let n = clients.len() as i64;
    let link = t.link;

    let title = drag_row(div().id("mini-title"), link, m.from.clone())
        .h(px(44.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(9.))
        .pl(px(14.))
        .pr(px(8.))
        .child(div().size(px(20.)).flex_none().child(crate::crisp::mark(20.)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_baseline()
                .gap(px(7.))
                .child(div().min_w_0().truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child("Bloxkeep"))
                .when(unlocked && n > 0, |d| d.child(div().flex_none().text_size(px(T_M)).text_color(c(MUTED)).font_features(tnum()).child(n.to_string()))),
        )
        .child(title_icon("mini-x", "x", t.t("mini.hide")).on_click(move |_, _, _| link.act(MiniAct::Hide)));

    let empty = |icon_name: &'static str, words: String, more: Option<String>| {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .px(px(20.))
            .py(px(32.))
            .text_center()
            .text_color(c(TEXT_2))
            .child(icon(icon_name, 22., c(MUTED)))
            .child(div().text_size(px(T_M)).child(words))
            .children(more.map(|m| div().text_size(px(T_S)).text_color(c(MUTED)).child(m)))
    };
    let mut list = div().id("mini-list").flex_1().min_h_0().overflow_y_scroll().track_scroll(&m.scroll).px(px(10.)).pb(px(10.)).flex().flex_col();
    if !unlocked {
        list = list.child(empty("lock", t.t("mini.locked"), None));
    } else if n == 0 {
        let count = m.data.roblox_count as i64;
        list = list.child(empty("screens", t.t("mini.none"), (count > 0).then(|| t.tn("tray.openCount", count))));
    } else {
        // (All of them in one card, a line between two.)
        let mut card = div().flex_none().rounded(px(R_L)).bg(block_ground()).flex().flex_col();
        for (i, cl) in clients.iter().enumerate() {
            let id = cl.id.clone();
            let state = cl.state.clone();
            let off = m.closing.contains_key(&id);
            let (tone, words) = match state.as_str() {
                "game" => (c(OK), "mini.inGame"),
                "menu" => (c(ONLINE), "mini.inMenu"),
                _ => (c(BAD), "mini.dropped"),
            };
            let ram_mb = cl.ram_mb;
            let (show_id, close_id) = (id.clone(), id.clone());
            let tip: SharedString = format!("PID {}, {}", cl.pid, t.t(words)).into();
            let picture = cl.avatar_url.as_deref().filter(|_| cx.has_global::<crate::images::Images>()).and_then(|url| crate::images::pic(url, cx));
            card = card.child(
                div()
                    .id(("mini-row", i))
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .h(px(56.))
                    .mx(px(10.))
                    .when(i > 0, |d| d.border_t_1().border_color(c(LINE)))
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                    // (Its state at its face's corner, in a ring of the card's own ground.)
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .child(face(&cl.name, picture, 34.))
                            .child(div().absolute().right(px(-3.)).bottom(px(-3.)).size(px(13.)).rounded_full().bg(block_ground()).flex().items_center().justify_center().child(div().size(px(9.)).rounded_full().bg(tone))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().truncate().text_size(px(T_M)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).child(cl.name.clone()))
                            .child(
                                div()
                                    .flex()
                                    .min_w_0()
                                    .text_size(px(T_S))
                                    .line_height(px(16.))
                                    .text_color(c(TEXT_2))
                                    .child(div().min_w_0().truncate().child(if off { t.t("mini.closing") } else { cl.game.clone() }))
                                    .when(ram_mb > 0 && !off, |d| d.child(div().flex_none().w(px(10.))).child(div().flex_none().child(mb(ram_mb)))),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap(px(4.))
                            .child(IconButton::new(("mini-show", i), "eye").size(30.).round().filled().tip(t.t("tray.show")).disabled(off).on_click(cx.listener(move |t, _, _, _| {
                                let link = t.link;
                                if mini(t).is_some_and(|m| m.settled(&show_id)) {
                                    link.act(MiniAct::Show { id: show_id.to_string() });
                                }
                            })))
                            .child(IconButton::new(("mini-close", i), "power").size(30.).round().filled().tip(t.t(if off { "mini.closing" } else { "tray.close" })).disabled(off).on_click(cx.listener(move |t, _, _, cx| {
                                let link = t.link;
                                let Some(m) = mini(t) else { return };
                                if !m.settled(&close_id) || m.closing.contains_key(&close_id) {
                                    return;
                                }
                                m.closing.insert(close_id.clone(), Instant::now());
                                link.act(MiniAct::Close { id: close_id.to_string() });
                                cx.notify();
                                // A close that didn't take (Roblox asked something, or hung): its buttons come back.
                                cx.spawn(async move |this, cx| {
                                    cx.background_executor().timer(CLOSE_WAIT).await;
                                    let _ = this.update(cx, |t, cx| {
                                        if let Some(m) = mini(t) {
                                            m.closing.retain(|_, at| at.elapsed() < CLOSE_WAIT);
                                        }
                                        cx.notify();
                                    });
                                })
                                .detach();
                            }))),
                    ),
            );
        }
        list = list.child(card);
    }

    let can = m.can_close_all();
    let foot = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .px(px(10.))
        .pt(px(9.))
        .pb(px(11.))
        .bg(ca(TEXT, 0.035))
        .child(
            Button::new("mini-close-all", t.t("sys.closeAll"))
                .small()
                .quiet()
                .danger()
                .tip(if can { String::new() } else { t.t(if unlocked { "mini.none" } else { "mini.locked" }) })
                .on_click(cx.listener(|t, _, _, cx| close_all(t, cx))),
        )
        .child(Button::new("mini-open", t.t("tray.open")).small().on_click(move |_, _, _| link.act(MiniAct::Open)));

    let grip = div()
        .id("mini-grip")
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .cursor(CursorStyle::ResizeUpDown)
        .group("mini-grip")
        .child(div().w(px(28.)).h(px(2.)).rounded(px(1.)).bg(c(LINE)).group_hover("mini-grip", |d| d.bg(c(TEXT_2))))
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            cx.stop_propagation();
            link.resize();
        });

    let ask = m.asking.then(|| {
        let remember = m.remember;
        div()
            .id("mini-ask")
            .absolute()
            .left(px(8.))
            .right(px(8.))
            .bottom(px(8.))
            .occlude()
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(14.))
            .rounded(px(R_L))
            .child(menu_glass(R_L))
            .child(div().text_size(px(T_M)).line_height(px(19.)).child(t.t("t.closeAllQ")))
            .child(div().flex().child(Check::new("mini-remember", remember).label(t.t("common.dontAsk")).on_toggle(cx.listener(|t, on: &bool, _, cx| {
                if let Some(m) = mini(t) {
                    m.remember = *on;
                }
                cx.notify();
            }))))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(Button::new("mini-ask-no", t.t("common.cancel")).small().quiet().on_click(cx.listener(|t, _, _, cx| {
                        if let Some(m) = mini(t) {
                            m.asking = false;
                        }
                        cx.notify();
                    })))
                    .child(Button::new("mini-ask-yes", t.t("t.closeAllOk")).small().danger().on_click(cx.listener(|t, _, _, cx| {
                        let link = t.link;
                        if let Some(m) = mini(t) {
                            m.asking = false;
                            link.act(MiniAct::CloseAll { remember: m.remember });
                        }
                        cx.notify();
                    }))),
            )
    });

    div().size_full().relative().flex().flex_col().child(title).child(list).child(foot).child(grip).children(ask).into_any_element()
}
