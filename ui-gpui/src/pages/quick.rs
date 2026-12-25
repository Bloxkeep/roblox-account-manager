// Sign in with your phone (ui/src/QuickLogin.tsx; app.js's quickLogin): Roblox's own way of adding an account from a
// signed-in phone. Bloxkeep shows Roblox's code with its QR ("quickLoginStart": { code, qr, seconds }), the phone
// confirms, the account comes in ("quickLoginPoll": waiting, linked, adding, added, cancelled, expired), then a new code
// for the next account. Roblox VNG accounts confirm in the Roblox VNG app. Closing forgets the code
// ("quickLoginCancel") and leaves what was added picked.
use bk_base::reply::{QuickLoginShown, QuickLoginState};
use bk_base::cmd::Cmd;
use std::time::{Duration, Instant};

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogEntrance;
use gpui_kit::{prelude::*, *};

use crate::{images, kit::*, shell::Root, theme::*};

#[derive(Clone, Copy, PartialEq, Default)]
enum Phase {
    #[default]
    Getting,
    Waiting,
    Linked,
    Adding,
    Cancelled,
    Expired,
    Failed,
}

#[derive(Default)]
pub struct Data {
    open: bool,
    /// Which code this is: a newer one, or a closing, ends the older one's asking.
    code_n: u64,
    vng: bool,
    code: String,
    qr: String,
    phase: Phase,
    error: String,
    /// Who entered the code on the phone, and their picture when Roblox gave one.
    linked: String,
    linked_pic: String,
    until: Option<Instant>,
    /// How long the code lasts in all (seconds).
    lasts: u64,
    /// The accounts added so far (their ids and names).
    added: Vec<(String, String)>,
    /// Codes that ran out one after another: renewed quietly a few times, then it stops asking Roblox.
    expired_row: u32,
    /// Signing a signed-out account in again: its name, at the top.
    for_name: String,
    /// And its Roblox username, put in the password sign-in's first box.
    for_user: String,
    /// And its id: only that account's sign-in ends it.
    for_id: String,
    /// The phone signed another account in instead: its name.
    other: String,
    /// Which opening this is: the countdown loop of one closed and opened again at once stops (two ran side by side).
    opened: u64,
    /// Shown on the first run's page (`card`), not in the box: it stops with the first account.
    page: bool,
}

/// A code that is gone can't be used any more: it goes, so nobody types it in.
fn clear(r: &mut Root) {
    r.quick.code.clear();
    r.quick.qr.clear();
    r.quick.until = None;
}

/// A new code (and its QR), then the asking whether the phone has confirmed.
fn start(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    r.quick.code_n += 1;
    let mine = r.quick.code_n;
    clear(r);
    r.quick.phase = Phase::Getting;
    window.refresh();
    let realm = if r.quick.vng { "vng" } else { "" };
    let rx = link.typed::<Option<QuickLoginShown>>(Cmd::QuickLoginStart { realm: realm.to_string() });
    cx.spawn_in(window, async move |this, cx| {
        let answer = rx.await;
        let go = this.update_in(cx, |r, window, _| {
            if !r.quick.open || r.quick.code_n != mine {
                return false;
            }
            let ok = match answer {
                Ok(Ok(v)) => {
                    let Some(v) = v else {
                        r.quick.phase = Phase::Failed;
                        window.refresh();
                        return false;
                    };
                    r.quick.code = v.code;
                    r.quick.qr = v.qr.unwrap_or_default();
                    r.quick.lasts = v.seconds.unwrap_or(120).max(1);
                    r.quick.until = Some(Instant::now() + Duration::from_secs(r.quick.lasts));
                    r.quick.phase = Phase::Waiting;
                    true
                }
                Ok(Err(e)) => {
                    r.quick.error = e.to_string();
                    r.quick.phase = Phase::Failed;
                    false
                }
                _ => {
                    r.quick.phase = Phase::Failed;
                    false
                }
            };
            window.refresh();
            ok
        });
        if !matches!(go, Ok(true)) {
            return;
        }
        // Has the phone confirmed? Asked every two and a half seconds while this code is the one shown.
        loop {
            cx.background_executor().timer(Duration::from_millis(2500)).await;
            if !matches!(this.update_in(cx, |r, _, _| r.quick.open && r.quick.code_n == mine), Ok(true)) {
                break;
            }
            let answer = link.typed::<QuickLoginState>(Cmd::QuickLoginPoll).await;
            if !matches!(this.update_in(cx, |r, window, cx| heard(r, mine, answer, window, cx)), Ok(true)) {
                break;
            }
        }
    })
    .detach();
}

/// What Roblox said about the code; whether to go on asking about it.
fn heard(r: &mut Root, mine: u64, answer: Result<Result<QuickLoginState, String>, futures::channel::oneshot::Canceled>, window: &mut Window, cx: &mut Context<Root>) -> bool {
    if !r.quick.open || r.quick.code_n != mine {
        return false;
    }
    let v = match answer {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => {
            // That code is spent: it goes with the error, as it does when it is declined or runs out.
            clear(r);
            r.quick.error = e.to_string();
            r.quick.phase = Phase::Failed;
            window.refresh();
            return false;
        }
        // The line to the app went: said, not left waiting on a code that can't be heard about.
        Err(_) => {
            clear(r);
            r.quick.error = r.tr("ui.lost");
            r.quick.phase = Phase::Failed;
            window.refresh();
            return false;
        }
    };
    let go_on = match v {
        QuickLoginState::Added { added } if !r.quick.for_id.is_empty() => {
            let id = added.id.to_string();
            r.quick.expired_row = 0;
            if id == r.quick.for_id {
                r.toast = Some((r.i18n.tv("ql.back", &[("name", &added.label)]), "ok".into()));
                r.launch_signed(&id);
                close(r, window, cx);
            } else {
                // (Kept all the same: it is one of theirs. The one asked for is still signed out, so a new code.)
                r.quick.other = added.label;
                start(r, window, cx);
            }
            false
        }
        QuickLoginState::Added { added } => {
            let key = if added.merged { "t.merged" } else { "t.added" };
            r.toast = Some((r.i18n.tv(key, &[("name", &added.label)]), "ok".into()));
            r.quick.added.push((added.id.to_string(), added.label));
            r.quick.expired_row = 0;
            if r.quick.page {
                // (On the first run's page: one is enough to go on with.)
                leave_page(r);
            } else {
                // (The next account's code.)
                start(r, window, cx);
            }
            false
        }
        QuickLoginState::Linked { name, picture } => {
            r.quick.expired_row = 0;
            r.quick.linked = name.unwrap_or_default();
            r.quick.linked_pic = picture.unwrap_or_default();
            r.quick.phase = Phase::Linked;
            true
        }
        QuickLoginState::Adding => {
            r.quick.phase = Phase::Adding;
            true
        }
        QuickLoginState::Cancelled => {
            clear(r);
            r.quick.phase = Phase::Cancelled;
            false
        }
        QuickLoginState::Expired | QuickLoginState::None => {
            // Renewed quietly a few times; after that it stops asking Roblox until the person comes back.
            r.quick.expired_row += 1;
            if r.quick.expired_row <= 3 {
                start(r, window, cx);
            } else {
                clear(r);
                r.quick.phase = Phase::Expired;
            }
            false
        }
        QuickLoginState::Waiting { seconds } => {
            if let Some(secs) = seconds {
                r.quick.until = Some(Instant::now() + Duration::from_secs(secs));
            }
            r.quick.phase = Phase::Waiting;
            true
        }
    };
    window.refresh();
    cx.notify();
    go_on
}

fn close(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    r.quick.open = false;
    r.quick.code_n += 1;
    r.send(Cmd::QuickLoginCancel);
    // What was added is picked, ready to play.
    if !r.quick.added.is_empty() {
        r.selected = r.quick.added.iter().map(|(id, _)| id.clone()).filter(|id| !id.is_empty()).collect();
    }
    window.close_dialog(cx);
    cx.notify();
}

pub fn open(r: &mut Root, vng: bool, window: &mut Window, cx: &mut Context<Root>) {
    show(r, Data { vng, ..Default::default() }, window, cx)
}

/// "Sign in again" on a signed-out account: its realm, its name at the top, and only its own sign-in ends the box.
pub fn open_for(r: &mut Root, id: &str, window: &mut Window, cx: &mut Context<Root>) {
    let Some(a) = r.accounts().iter().find(|a| a.id == id).cloned() else { return };
    let name = crate::pages::accounts::label(&a);
    // (Its @name too when it goes by another here: that is the one the phone shows.)
    let at = a.username.as_str();
    let for_name = if at.is_empty() || at == name || r.state.hide_names { name } else { format!("{name} (@{at})") };
    show(r, Data { vng: a.realm.as_str() == "vng", for_name, for_user: at.to_string(), for_id: id.to_string(), ..Default::default() }, window, cx)
}

fn show(r: &mut Root, data: Data, window: &mut Window, cx: &mut Context<Root>) {
    let opened = r.quick.opened.wrapping_add(1);
    r.quick = Data { open: true, code_n: r.quick.code_n, opened, ..data };
    r.help_open = true;
    start(r, window, cx);
    count_down(opened, window, cx);
    dialog(window, cx);
}

/// The first run's page shows a code (`card`).
pub fn on_page(r: &Root) -> bool {
    r.quick.open && r.quick.page
}

pub fn is_open(r: &Root) -> bool {
    r.quick.open
}

pub fn open_page(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let opened = r.quick.opened.wrapping_add(1);
    r.quick = Data { open: true, page: true, vng: r.quick.vng, code_n: r.quick.code_n, opened, ..Default::default() };
    start(r, window, cx);
    count_down(opened, window, cx);
}

pub fn leave_page(r: &mut Root) {
    r.quick.open = false;
    r.quick.page = false;
    r.quick.code_n += 1;
    r.send(Cmd::QuickLoginCancel);
    if !r.quick.added.is_empty() {
        r.selected = r.quick.added.iter().map(|(id, _)| id.clone()).filter(|id| !id.is_empty()).collect();
    }
}

pub fn is_vng(r: &Root) -> bool {
    r.quick.vng
}

/// The code on the first run's page: whose app it is for, its QR (`side` across) and letters, and where it stands; `low`: those beside the
/// QR, in a window with no height for them under it.
pub fn card(root: &Root, side: f32, low: bool, cx: &mut Context<Root>) -> Div {
    let q = &root.quick;
    let qr = Some(q.qr.clone()).filter(|q| !q.is_empty()).and_then(|q| images::pic(&q, cx));
    let linked_pic = Some(q.linked_pic.clone()).filter(|q| !q.is_empty()).and_then(|q| images::pic(&q, cx));
    let dead = matches!(q.phase, Phase::Cancelled | Phase::Expired | Phase::Failed);
    let sunk = ca(SHADE, if light() { 0.07 } else { 0.28 });
    let mut realm = div().w_full().flex().gap(px(2.)).p(px(3.)).rounded(px(R_M)).bg(sunk);
    for (label, vng) in [("Roblox", false), ("Roblox VNG", true)] {
        realm = realm.child(segment(("first-realm", vng as usize), q.vng == vng).flex_1().h(px(28.)).justify_center().text_size(px(T_M)).cursor_pointer().child(label).on_click(cx.listener(move |r, _, w, cx| {
            if r.quick.vng != vng {
                r.quick.vng = vng;
                r.quick.expired_row = 0;
                start(r, w, cx);
                cx.notify();
            }
        })));
    }
    let has_qr = qr.is_some() && !dead;
    let square = div()
        .size(px(side))
        .flex_none()
        .rounded(px(R_PANEL))
        .bg(if has_qr { c(WHITE) } else { sunk })
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .map(|d| match qr {
            _ if dead => d.child(icon("qr", side * 0.32, ca(MUTED, 0.45))),
            Some(pic) => d.child(img(pic).size(px(side * 0.86))),
            // (No picture of it from Roblox, but its letters: those alone.)
            None if !q.code.is_empty() => d.child(icon("qr", side * 0.32, c(MUTED))),
            None => d.child(spinner(24., c(MUTED))).child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("ql.getting"))),
        });
    // (In two halves, as one reads it off to type it.)
    let half = q.code.chars().count().div_ceil(2);
    let code: String = if q.code.is_empty() { "··· ···".into() } else { q.code.chars().take(half).chain([' ']).chain(q.code.chars().skip(half)).collect() };
    let again = Button::new("first-ql-new", root.tr("ql.newCode")).small().on_click(cx.listener(|r, _, w, cx| {
        r.quick.expired_row = 0;
        start(r, w, cx);
        cx.notify();
    }));
    let hide = root.state.hide_names;
    let row = || div().w_full().min_h(px(34.)).flex().items_center().justify_center().gap(px(10.)).text_size(px(T_L)).line_height(px(20.)).text_color(c(TEXT_2));
    let words = |t: String| div().min_w_0().text_center().child(t);
    let status = match q.phase {
        // (Its square says so already.)
        Phase::Getting => row(),
        Phase::Waiting => {
            let left = q.until.map_or(0, |t| t.saturating_duration_since(Instant::now()).as_secs());
            let part = (left as f32 / q.lasts.max(1) as f32).min(1.);
            row().flex_col().gap(px(10.)).child(words(root.tr("first.waiting"))).child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().flex_1().h(px(4.)).rounded_full().bg(ca(TEXT, 0.16)).child(div().h_full().w(relative(part)).rounded_full().bg(c(FACE))))
                    .child(div().text_size(px(T_M)).font_features(tnum()).child(format!("{}:{:02}", left / 60, left % 60))),
            )
        }
        Phase::Linked => row()
            .child(match linked_pic.filter(|_| !hide) {
                Some(pic) => img(pic).size(px(28.)).rounded_full().flex_none().into_any_element(),
                None => icon("user", 18., c(OK)).into_any_element(),
            })
            .child(words(if hide { root.tr("ql.linkedHidden") } else { root.i18n.tv("ql.linked", &[("name", &q.linked)]) })),
        Phase::Adding => row().child(spinner(16., c(TEXT_2))).child(words(root.tr("ql.adding"))),
        Phase::Cancelled => row().child(words(root.tr("ql.cancelled"))).child(again),
        Phase::Expired => row().child(words(root.tr("ql.expired"))).child(again),
        Phase::Failed => row().child(words(q.error.clone())).child(again),
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(14.))
        .child(realm)
        .map(|d| {
            let code = div().when(dead, |d| d.opacity(0.3)).text_size(px(T_TITLE)).line_height(px(38.)).font_family("Consolas").font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(code);
            if low {
                d.child(div().w_full().flex().items_center().gap(px(24.)).child(square).child(div().flex_1().min_w_0().flex().flex_col().items_center().gap(px(14.)).child(code).child(status)))
            } else {
                d.child(square).child(code).child(status)
            }
        })
}

/// The time left on the code counts down, while the code opened `opened`th is the one shown.
fn count_down(opened: u64, window: &mut Window, cx: &mut Context<Root>) {
    cx.spawn_in(window, async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let going = this.update_in(cx, |r, window, _| {
                if r.quick.open && r.quick.phase == Phase::Waiting {
                    window.refresh();
                }
                r.quick.open && r.quick.opened == opened
            });
            if !matches!(going, Ok(true)) {
                break;
            }
        }
    })
    .detach();
}

fn dialog(window: &mut Window, cx: &mut Context<Root>) {
    let this = cx.weak_entity();
    window.open_dialog(cx, move |dialog, _, cx| {
        let Some(root) = this.upgrade() else { return dialog };
        let qr = Some(root.read(cx).quick.qr.clone()).filter(|q| !q.is_empty()).and_then(|q| images::pic(&q, cx));
        let linked_pic = Some(root.read(cx).quick.linked_pic.clone()).filter(|q| !q.is_empty()).and_then(|q| images::pic(&q, cx));
        let r = root.read(cx);
        let q = &r.quick;
        let dead = matches!(q.phase, Phase::Cancelled | Phase::Expired | Phase::Failed);
        // Roblox's accounts, or Roblox VNG's (each confirms in its own app).
        let mut realm = div().relative().flex().gap(px(2.)).p(px(3.)).rounded(px(R_M)).bg(c(INSET)).child(flow_from("quick-realm"));
        for (label, vng) in [("Roblox", false), ("Roblox VNG", true)] {
            let this = this.clone();
            realm = realm.child(segment(label, q.vng == vng).flex_1().h(px(H_L - 6.)).justify_center().text_size(px(T_M)).cursor_pointer().child(label).on_click(move |_, w, cx| {
                let _ = this.update(cx, |r, cx| {
                    if r.quick.vng != vng {
                        r.quick.vng = vng;
                        r.quick.expired_row = 0;
                        start(r, w, cx);
                    }
                });
            }));
        }
        let realm = realm.child(flow_to());
        let again_for = !q.for_id.is_empty();
        let step = |n: usize, key: &str| {
            div()
                .flex()
                .gap(px(8.))
                .text_size(px(T_M))
                .line_height(px(19.))
                .text_color(c(TEXT_2))
                .child(div().w(px(16.)).flex_none().text_color(c(MUTED)).font_features(tnum()).child(format!("{n}.")))
                .child(div().min_w_0().flex_1().child(r.tr(key)))
        };
        // (app.css .ql-code: Roblox's code in a fixed-width face, easy to read off and type.)
        let code = if q.code.is_empty() { "······".to_string() } else { q.code.chars().map(|ch| ch.to_string()).collect::<Vec<_>>().join(" ") };
        // The QR keeps its white margin so phones can read it; with no QR it is a dim square, not a white block.
        let has_qr = qr.is_some() && !dead;
        let main = div()
            .flex()
            .items_center()
            .gap(px(22.))
            .child(
                div()
                    .size(px(172.))
                    .flex_none()
                    .rounded(px(R_L))
                    .bg(if has_qr { c(WHITE) } else { c(RAISED_2) })
                    .flex()
                    .items_center()
                    .justify_center()
                    // (A code that is gone: its picture and letters go dim and its steps go, so nobody scans or types it.)
                    .when(dead, |d| d.child(icon("qr", 56., ca(MUTED, 0.45))))
                    .when(!dead, |d| match qr {
                        Some(pic) => d.child(img(pic).size(px(148.))),
                        // (No QR yet: a quiet "Getting a code…" in the square, not an empty dark box.)
                        None => d.flex_col().gap(px(10.)).child(spinner(20., c(MUTED))).child(div().px(px(12.)).text_center().text_size(px(T_S)).text_color(c(MUTED)).child(r.tr("ql.getting"))),
                    }),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(div().when(dead, |d| d.opacity(0.3)).text_size(px(T_STAGE)).font_family("Consolas").font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(code))
                    .when(!dead, |d| d.child(div().flex().flex_col().gap(px(6.)).child(step(1, match (again_for, q.vng) {
                        (true, true) => "ql.step1AgainVng",
                        (true, false) => "ql.step1Again",
                        (false, true) => "ql.step1Vng",
                        (false, false) => "ql.step1",
                    })).child(step(2, "ql.step2")).child(step(3, "ql.step3")))),
            );
        let again = {
            let this = this.clone();
            Button::new("ql-new", r.tr("ql.newCode")).small().on_click(move |_, w, cx| {
                let _ = this.update(cx, |r, cx| {
                    r.quick.expired_row = 0;
                    start(r, w, cx);
                });
            })
        };
        // Where it stands, in a strip of its own (app.css .ql-status): a turning mark while it waits, the person who
        // entered the code once they have, and each way it can end with its own mark and colour.
        let line = |tone: Option<u32>| {
            div()
                .min_h(px(H_M + 14.))
                .pl(px(12.))
                .pr(px(6.))
                .py(px(6.))
                .rounded(px(R_M))
                .border_1()
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(px(T_M))
                .line_height(px(19.))
                .map(|d| match tone {
                    Some(t) => d.bg(ca(t, 0.1)).border_color(ca(t, 0.32)).text_color(mix(c(t), c(WHITE), 0.3)),
                    None => d.bg(ca(WHITE, 0.025)).border_color(c(LINE)).text_color(c(TEXT_2)),
                })
        };
        let wait = |text: String| line(None).child(spinner(15., c(TEXT_2))).child(div().min_w_0().flex_1().child(text));
        let ended = |tone: Option<u32>, mark: &'static str, text: String, again: Button| {
            line(tone).child(icon(mark, 16., tone.map_or(c(MUTED), c))).child(div().min_w_0().flex_1().child(text)).child(again)
        };
        let hide = r.state.hide_names;
        // (Roblox gives the name it goes by there: its username or its display name.)
        let elsewhere = again_for && !q.linked.is_empty() && r.accounts().iter().find(|a| a.id == q.for_id).is_some_and(|a| {
            let real = a.real.as_deref();
            let names = [a.username.as_str(), a.display_name.as_str(), real.map_or("", |n| n.username.as_str()), real.map_or("", |n| n.display_name.as_str())];
            names.iter().any(|n| !n.is_empty()) && !names.iter().any(|n| n.eq_ignore_ascii_case(q.linked.trim_start_matches('@')))
        });
        let status = match q.phase {
            Phase::Getting => wait(r.tr("ql.getting")),
            Phase::Waiting => {
                let left = q.until.map_or(0, |t| t.saturating_duration_since(Instant::now()).as_secs());
                wait(r.i18n.tv("ql.waiting", &[("time", &format!("{}:{:02}", left / 60, left % 60))]))
            }
            // Signing one back in, and the phone is on another: said while it can still be turned down there.
            Phase::Linked if elsewhere => line(Some(WARN))
                .child(icon("alert", 16., c(WARN)))
                .child(div().min_w_0().flex_1().child(if hide { r.i18n.tv("ql.otherHidden", &[("who", &q.for_name)]) } else { r.i18n.tv("ql.other", &[("name", &q.linked), ("who", &q.for_name)]) })),
            // (Names hidden in Settings: the phone's account isn't named, or shown, either.)
            Phase::Linked => line(Some(OK))
                .child(match linked_pic.filter(|_| !hide) {
                    Some(pic) => img(pic).size(px(24.)).rounded_full().flex_none().into_any_element(),
                    None => div().size(px(24.)).flex_none().rounded_full().bg(ca(OK, 0.18)).flex().items_center().justify_center().child(icon("user", 14., c(OK))).into_any_element(),
                })
                .child(div().min_w_0().flex_1().child(if hide { r.tr("ql.linkedHidden") } else { r.i18n.tv("ql.linked", &[("name", &q.linked)]) }))
                .child(spinner(15., c(OK))),
            Phase::Adding => wait(r.tr("ql.adding")),
            Phase::Cancelled => ended(Some(BAD), "x", r.tr("ql.cancelled"), again),
            Phase::Expired => ended(None, "clock", r.tr("ql.expired"), again),
            Phase::Failed => ended(Some(BAD), "alert", q.error.clone(), again),
        };
        let mut body = div().flex().flex_col().gap(px(16.));
        if !q.for_name.is_empty() {
            // "Signing in again to <b>name</b>.": the name in bold, where the words put it.
            let words = r.i18n.tv("ql.for", &[("name", "\u{0}")]);
            let mut parts = words.split('\u{0}');
            let before = parts.next().unwrap_or_default().to_string();
            let after = parts.next().unwrap_or_default().to_string();
            body = body.child(
                div()
                    .flex()
                    .flex_wrap()
                    .text_size(px(T_M))
                    .text_color(c(TEXT_2))
                    .child(before)
                    .child(div().font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(q.for_name.clone()))
                    .child(after),
            );
        }
        // (An account signed in again is of one Roblox: nothing to choose.)
        body = body.when(!again_for, |d| d.child(realm)).child(main);
        if !q.other.is_empty() {
            let text = r.i18n.tv("ql.otherAdded", &[("name", &q.other), ("who", &q.for_name)]);
            body = body.child(line(Some(WARN)).child(icon("alert", 16., c(WARN))).child(div().min_w_0().flex_1().child(text)));
        }
        body = body.child(status);
        if !q.added.is_empty() {
            let names = q.added.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>().join(", ");
            body = body.child(div().text_size(px(T_M)).line_height(px(17.)).text_color(c(OK)).child(r.i18n.tv("ql.addedList", &[("names", &names)])));
        }
        let (browser, done, shut, pw) = (this.clone(), this.clone(), this.clone(), this.clone());
        let (pw_vng, pw_user) = (q.vng, q.for_user.clone());
        let foot = dialog_foot()
            .flex_wrap()
            // (Signing in again: the username and password too, as adding an account offers; it needs no roblox.com
            // page, which some networks can't open.)
            .when(!q.for_name.is_empty(), |d| {
                d.child(Button::new("ql-pw", r.tr("ql.pw")).on_click(move |_, w, cx| {
                    let user = pw_user.clone();
                    let _ = pw.update(cx, |r, cx| {
                        close(r, w, cx);
                        crate::pages::password::open_as(r, pw_vng, &user, w, cx);
                    });
                }))
            })
            // (Roblox VNG has no roblox.com sign-in.)
            .when(!q.vng, |d| {
                d.child(Button::new("ql-browser", r.tr("ql.browser")).on_click(move |_, w, cx| {
                    let _ = browser.update(cx, |r, cx| {
                        close(r, w, cx);
                        r.add_browser(cx);
                    });
                }))
            })
            .child(Button::new("ql-done", r.tr("common.done")).primary().on_click(move |_, w, cx| {
                let _ = done.update(cx, |r, cx| close(r, w, cx));
            }));
        let esc = shut.clone();
        esc_closes(framed(dialog, r.tr("ql.title"), r.tr("common.close"), move |_, w, cx| {
            let _ = shut.update(cx, |r, cx| close(r, w, cx));
        }), move |w, cx| {
            let _ = esc.update(cx, |r, cx| close(r, w, cx));
        })
        .w(px(DIALOG_W))
        .centered()
        // (Only its buttons, Esc and the × close it, so the code is always forgotten on the way out.)
        .overlay_closable(false)
        .entrance(DialogEntrance::FadeSlide)
        .child(dialog_body(body))
        .footer(foot)
    });
}
