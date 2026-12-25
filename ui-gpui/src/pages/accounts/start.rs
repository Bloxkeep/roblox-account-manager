// The start for new users (the web page's StartSteps and AddOptions). With no accounts: the logo, the three steps,
// the ways to add one (the phone first: Roblox asks it for no password and no puzzle) and the other ways under them.
// With accounts none of which Bloxkeep has opened yet: the steps over the cards, each ticked when done, gone for good
// once Bloxkeep has opened Roblox for an account.
use gpui_kit::{prelude::*, *};
use serde_json::Value;

use super::{is_local, launching};
use crate::{kit::*, shell::Root, theme::*};

/// Getting started: add an account, pick a game, select accounts then Play. None once any account has been opened
/// (its "last opened" is set) or is open. `boxed`: in its own box over the cards, with its title.
pub fn steps(root: &Root, boxed: bool) -> Option<Div> {
    let all = root.accounts();
    if all.iter().any(|a| a.last_used.is_some() || is_local(a) || launching(a)) {
        return None;
    }
    // (The game box only counts once there are accounts: a game it holds from before isn't a step done yet.)
    let game = root.game.as_ref().is_some_and(|g| g.get("ok").and_then(Value::as_bool) == Some(true));
    let done = [!all.is_empty(), !all.is_empty() && game, false];
    let now = done.iter().position(|d| !d).unwrap_or(2);
    let mut line = div().flex().flex_wrap().items_center().gap(px(10.));
    for (i, key) in ["guide.add", "guide.game", "guide.play"].into_iter().enumerate() {
        if i > 0 {
            line = line.child(div().w(px(18.)).h(px(2.)).rounded_full().bg(if done[i - 1] { ca(OK, 0.5) } else { c(DIM) }));
        }
        let (is_done, is_now) = (done[i], i == now);
        // Each step a small block: green once done, solid yellow (on its darker base) for the one to do now.
        let mark = div()
            .size(px(24.))
            .flex_none()
            .rounded(px(R_XS))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(T_S))
            .font_weight(FontWeight::BOLD)
            .map(|d| {
                if is_done {
                    d.bg(c(OK)).child(icon("check", 14., c(INK)))
                } else if is_now {
                    // (No step numbers, no numbers anywhere.)
                    d.bg(c(FACE)).child(div().size(px(8.)).rounded_full().bg(c(INK)))
                } else {
                    d.bg(c(INSET)).border_1().border_color(c(DIM))
                }
            });
        line = line.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().flex_none().child(mark))
                .child(
                    div()
                        .text_size(px(T_M))
                        .map(|d| if is_done { d.text_color(c(MUTED)).line_through() } else if is_now { d.text_color(c(TEXT)).font_weight(FontWeight::SEMIBOLD) } else { d.text_color(c(MUTED)) })
                        .child(root.tr(key)),
                ),
        );
    }
    Some(if boxed {
        // A block of its own over the cards, on a dark base like theirs.
        div().relative().pb(px(4.)).child(div().absolute().left_0().right_0().top(px(5.)).bottom(px(0.)).rounded(px(R_L + 1.)).bg(base_dark())).child(
            div()
                .flex()
                .items_center()
                .gap(px(22.))
                .px(px(18.))
                .py(px(14.))
                .rounded(px(R_L))
                .border_1()
                .border_color(c(LINE))
                .bg(c(RAISED))
                .child(div().flex_none().text_size(px(T_H)).font_weight(FontWeight::BOLD).child(root.tr("guide.title")))
                .child(line),
        )
    } else {
        line
    })
}

/// Adding the first account, wherever one is asked for: the phone's code at once (no password, no puzzle), and every
/// other way behind the second button.
pub fn first_account(root: &Root, big: bool, cx: &mut Context<Root>) -> Div {
    let phone = Button::new("first-by-phone", root.tr("start.phone")).icon("qr").primary();
    let other = Button::new("first-by-other", root.tr("start.more").trim_end_matches([':', '：']).to_string());
    let (phone, other) = if big { (phone.big(), other.big()) } else { (phone, other) };
    div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .child(phone.on_click(cx.listener(|r, _, window, cx| {
            crate::pages::quick::open(r, false, window, cx);
            cx.notify();
        })))
        .child(other.on_click(cx.listener(|r, _, _, cx| r.add_account(cx))))
}

/// No accounts yet, in Home's welcome look (home::empty_stage): a game's picture with the title, a line and the way we
/// would pick first; every other way in one block under it, a cell each, what it does under the mouse.
pub fn empty(root: &Root, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let inner = width - 2. * PAGE_X;
    // (Signing in, then making or bringing accounts, in one order at every width.)
    let ways: [(&'static str, &'static str, String, String); 6] = [
        ("start-pw", "key", root.tr("start.pw"), root.tr("start.pwSub")),
        ("start-browser", "globe", root.tr("start.browser"), root.tr("start.browserSub")),
        ("start-cookie", "cookie", root.tr("start.cookie"), root.tr("am.needCookie")),
        ("start-create", "userPlus", root.tr("pw.create"), root.tr("pw.createTip")),
        ("start-ram", "download", root.tr("m.importRam").trim_end_matches('…').to_string(), root.tr("start.ramSub")),
        ("start-vault", "folder", root.tr("m.importVault").trim_end_matches('…').to_string(), root.tr("start.vaultTip")),
    ];
    let across = if inner >= 860. { 3 } else { 2 };
    let cell = |(key, mark, name, tip): (&'static str, &'static str, String, String), cx: &mut Context<Root>| {
        hot(key)
            .flex_1()
            .min_w_0()
            .h(px(56.))
            .px(px(14.))
            .rounded(px(R_M))
            .flex()
            .items_center()
            .gap(px(12.))
            .cursor_pointer()
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone().into())).into())
            .child(icon(mark, 18., c(FACE)))
            .child(div().flex_1().min_w_0().text_size(px(T_M)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).line_clamp(2).child(name))
            .child(icon("chevronRight", 14., c(MUTED)))
            .on_click(cx.listener(move |r, _, window, cx| {
                match key {
                    "start-pw" => crate::pages::password::open(r, window, cx),
                    "start-browser" => r.add_browser(cx),
                    "start-cookie" => crate::pages::account_form::open(r, None, window, cx),
                    "start-create" => r.add_browser_as(true, cx),
                    "start-ram" => crate::pages::import_vault::open_ram(r, window, cx),
                    _ => crate::pages::import_vault::open(r, window, cx),
                }
                cx.notify();
            }))
    };
    let mut rows = div().flex().flex_col().gap(px(2.));
    let mut left = ways.into_iter().peekable();
    while left.peek().is_some() {
        let row: Vec<_> = left.by_ref().take(across).map(|way| cell(way, cx)).collect();
        rows = rows.child(div().flex().gap(px(2.)).children(row));
    }
    let others = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(root.tr("start.more").trim_end_matches([':', '：']).to_string()))
        .child(block_of(R_L, block_ground()).p(px(8.)).child(rows));
    let main = Button::new("start-phone", root.tr("start.phone")).primary().big().icon("qr").on_click(cx.listener(|r, _, window, cx| {
        crate::pages::quick::open(r, false, window, cx);
        cx.notify();
    }));
    div().flex_1().min_h_0().child(crate::scrolled::body(
        "acc-start",
        div().w_full().px(px(PAGE_X)).pt(px(8.)).pb(px(24.)).child(crate::pages::home::empty_stage(
            root,
            1,
            None,
            root.tr("empty.title"),
            root.tr("start.phoneSub"),
            Some(main.into_any_element()),
            Vec::new(),
            Some(others.into_any_element()),
            inner,
            cx,
        )),
    ))
}
