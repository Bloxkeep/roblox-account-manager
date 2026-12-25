//! The first run, before Home: a welcome, the look, the master password (the lock screen's own form, lock.rs), the
//! first account by the phone's code (quick.rs), and that account with a game to try. Each step is the whole window,
//! over the theme's own scene. Where it is, is kept (`firstRun`), so closing Bloxkeep half way goes on from there; left
//! with no account, Home asks the rest (home.rs, `setup`).
use bk_base::cmd::Cmd;
use gpui_kit::{prelude::*, *};
use serde_json::json;

use super::{home, quick, settings::appearance};
use crate::{ask::answer, images, kit::*, shell::Root, theme::*};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    Hello,
    Look,
    Password,
    Account,
    Ready,
}

#[derive(Default)]
pub struct Data {
    /// Every theme shows, not only the seven.
    all: bool,
    /// The game picked on the last step (none: the first).
    game: Option<i64>,
    /// An account came by the code and the state with it is on its way: no new code is asked for.
    pub got: bool,
    /// The first account's whole picture: whose, and where it is once Roblox said.
    body: Option<(i64, Option<String>)>,
}

const KEPT: &str = "firstRun";
/// Left on the account step with no account: nothing more is asked until one is added.
const LATER: &str = "later";

/// What the step depends on.
struct Now<'a> {
    /// The vault picker or the form for one more vault is up.
    other: bool,
    vault: bool,
    locked: bool,
    accounts: bool,
    /// Multi-Roblox alone is on, with no vault.
    multi_only: bool,
    kept: Option<&'a str>,
}

fn which(n: Now) -> Option<Stage> {
    if n.other {
        return None;
    }
    if !n.vault {
        return match n.kept {
            // (Been through, and the vault taken off this PC since: the plain form.)
            Some("done" | LATER | "ready") => None,
            Some("look") => Some(Stage::Look),
            Some("password") => Some(Stage::Password),
            None if n.multi_only => Some(Stage::Password),
            _ => Some(Stage::Hello),
        };
    }
    // Left without an account: the last step came with the first one (`settle`).
    if n.kept == Some("ready") {
        return (n.accounts && !n.locked).then_some(Stage::Ready);
    }
    // (Only after a vault made here: one restored, or from before these steps, never comes by.)
    if n.locked || n.kept != Some("account") {
        return None;
    }
    Some(if n.accounts { Stage::Ready } else { Stage::Account })
}

/// The step shown, or None: the first run isn't on.
pub fn stage(r: &Root) -> Option<Stage> {
    if !r.has_state() {
        return None;
    }
    // BLOXKEEP_SHOT_FIRST=hello|look|password|account|ready|none: a hidden shot of that step.
    #[cfg(feature = "shot")]
    if let Ok(s) = std::env::var("BLOXKEEP_SHOT_FIRST") {
        return match s.as_str() {
            "hello" => Some(Stage::Hello),
            "look" => Some(Stage::Look),
            "password" => Some(Stage::Password),
            "account" => Some(Stage::Account),
            "ready" => Some(Stage::Ready),
            _ => None,
        };
    }
    let kept = crate::prefs::get(KEPT);
    which(Now {
        other: r.state.vaults.pick || r.state.vaults.adding,
        vault: r.state.vault_exists,
        locked: r.locked(),
        accounts: !r.accounts().is_empty(),
        multi_only: r.state.multi_at_start,
        kept: kept.as_ref().and_then(|v| v.as_str()),
    })
}

/// A step fills the window (an update taking the lock screen goes first).
pub fn up(r: &Root) -> bool {
    r.lock.updating != Some(true) && stage(r).is_some()
}

/// The password box may take the keyboard: it is on the page.
pub fn has_password(r: &Root) -> bool {
    matches!(stage(r), None | Some(Stage::Password))
}

/// The look was picked in these steps: Home's own question about it isn't asked again.
pub fn look_picked() -> bool {
    crate::prefs::get(KEPT).is_some()
}

fn go(to: &'static str) {
    crate::prefs::set(KEPT, json!(to));
}

/// The vault was made on the password step.
pub fn vault_made() {
    go("account");
    note("vault made");
}

fn note(what: &str) {
    #[cfg(feature = "core")]
    crate::core::log::note_file(&format!("First run: {what}"));
    #[cfg(not(feature = "core"))]
    let _ = what;
}

/// What a step needs, asked when Root changes: the phone's code while its step is up, the pictures of the last one.
pub fn settle(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    use gpui_kit::component::WindowExt as _;
    if !r.accounts().is_empty() && !r.locked() && !window.has_active_dialog(cx) && crate::prefs::get(KEPT).as_ref().and_then(|v| v.as_str()) == Some(LATER) {
        // The first account, added after all: the last step (a game to try, what to turn on) shows now. Not over what
        // the account was added for: a game's page about to be played, a preset being made.
        go(if matches!(r.page, super::Page::Home | super::Page::Accounts) { "ready" } else { "done" });
        note("first account, after Later");
    }
    let at = if up(r) { stage(r) } else { None };
    if !r.accounts().is_empty() {
        r.first.got = false;
    }
    if at == Some(Stage::Account) && !quick::is_open(r) && !r.first.got {
        quick::open_page(r, window, cx);
    } else if at != Some(Stage::Account) && quick::on_page(r) {
        quick::leave_page(r);
    }
    if at != Some(Stage::Ready) {
        return;
    }
    let places: Vec<i64> = games(r).into_iter().map(|g| g.0).collect();
    r.want_looks(places, cx);
    let Some(user) = r.accounts().first().map(|a| a.user_id).filter(|u| *u > 0) else { return };
    if r.first.body.as_ref().is_some_and(|b| b.0 == user) {
        return;
    }
    r.first.body = Some((user, None));
    // (A hidden shot's made-up accounts: BLOXKEEP_SHOT_BODY is the picture.)
    #[cfg(feature = "shot")]
    if let Ok(file) = std::env::var("BLOXKEEP_SHOT_BODY") {
        r.first.body = Some((user, Some(file)));
        return;
    }
    let rx = crate::roblox::run(move || Some(crate::roblox::bodies_large(&[user])));
    answer(rx, cx, move |r, got, cx| {
        let url = got.ok().flatten().and_then(|mut m| m.remove(&user)).filter(|u| !u.is_empty());
        if r.first.body.as_ref().is_some_and(|b| b.0 == user) {
            r.first.body = Some((user, url));
            cx.notify();
        }
    });
}

// ───────────────────────── What every step has ─────────────────────────

/// A window too narrow for words beside a card, and one too low for a card with its words over it.
const WIDE: f32 = 1040.;
const LOW: f32 = 640.;
/// The steps' own margin, inside the page's.
const SIDE: f32 = 40.;

fn view(window: &Window) -> (f32, f32) {
    let v = window.viewport_size();
    (f32::from(v.width), f32::from(v.height))
}

fn wide(window: &Window) -> bool {
    view(window).0 >= WIDE
}

fn low(window: &Window) -> bool {
    view(window).1 < LOW
}

/// The password card has its words beside it: there is the width for them, or no height for them in it.
pub fn words_beside(window: &Window) -> bool {
    wide(window) || low(window)
}

/// Behind words that stand on the scene itself: the theme's ground, soft at every edge. Nothing on a plain theme.
fn shade() -> Div {
    let d = div().absolute().inset_0().rounded(px(80.));
    if crate::theme::backdrop().is_none() {
        return d;
    }
    // (No further out than the page goes, SIDE past the words: cut there, it showed its edge.)
    let ground = Hsla { a: if crate::theme::light() { 0.72 } else { 0.5 }, ..c(GROUND) };
    d.shadow(vec![BoxShadow { color: ground, offset: point(px(0.), px(0.)), blur_radius: px(38.), spread_radius: px(0.), inset: false }])
}

fn on_scene(words: Div) -> Div {
    div().relative().child(shade()).child(words.relative())
}

fn title(text: String, window: &Window) -> Div {
    let size = if wide(window) { T_SHOW } else { T_TITLE };
    div().text_size(px(size)).line_height(px(size * 1.22)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(text)
}

fn sub(text: String) -> Div {
    div().text_size(px(T_SEC)).line_height(px(24.)).text_color(ca(TEXT, 0.86)).child(text)
}

/// A lesser act: on a picture it is glass, as every button on one (a light picture: the theme's own ground).
fn link(id: &'static str, label: String) -> Button {
    let b = Button::new(id, label);
    match crate::theme::backdrop() {
        None => b.quiet(),
        Some(_) if crate::theme::light() => b,
        Some(_) => b.smoke(),
    }
}

/// A step's foot: back at the left, on at the right.
fn foot(back: Option<Button>, right: Vec<AnyElement>) -> Div {
    div()
        .flex_none()
        .w_full()
        .h(px(72.))
        .px(px(SIDE))
        .flex()
        .items_center()
        .justify_between()
        .child(div().flex().children(back))
        .child(div().flex().items_center().gap(px(14.)).children(right))
}

fn back(root: &Root, to: &'static str, cx: &mut Context<Root>) -> Button {
    link("first-back", root.tr("setup.back")).icon("chevronLeft").on_click(cx.listener(move |_, _, _, cx| {
        go(to);
        cx.notify();
    }))
}

/// The way on.
fn main_button(id: &'static str, label: String, mark: Option<&'static str>, end: Option<&'static str>) -> Button {
    let mut b = Button::new(id, label).primary().big();
    if let Some(m) = mark {
        b = b.icon(m);
    }
    if let Some(m) = end {
        b = b.icon_end(m);
    }
    b
}

thread_local! {
    /// Where the welcome's logo stands (its middle and size), for the window's start logo to go to.
    static HELLO_LOGO: std::cell::Cell<Option<(f32, f32, f32)>> = const { std::cell::Cell::new(None) };
}

/// The logo these screens show, for the start logo to become: the welcome's own, the top bar's on the later ones.
pub fn logo_place(r: &Root) -> Option<(f32, f32, f32)> {
    if !up(r) {
        return None;
    }
    match stage(r)? {
        Stage::Hello => HELLO_LOGO.with(|l| l.get()),
        _ => Some((GAP + 4. + SIDE - 22. + 15., TOP / 2., 30.)),
    }
}

/// Over the top bar, from the second screen on: whose window this is and how far along.
pub fn head(r: &Root, window: &mut Window, cx: &App) -> Option<Div> {
    if !up(r) {
        return None;
    }
    let n = match stage(r)? {
        Stage::Hello => return None,
        Stage::Look => 1,
        Stage::Password => 2,
        Stage::Account => 3,
        Stage::Ready => 4,
    };
    // (On a picture too light along its top for them, on the ground the window's buttons have there.)
    let ground = !crate::scene::top_reads(cx);
    let steps = div().flex().gap(px(6.)).children((1..=4).map(|i| div().w(px(40.)).h(px(4.)).rounded_full().bg(if i <= n { c(FACE) } else { ca(TEXT, 0.28) })));
    Some(
        div()
            .absolute()
            .inset_0()
            .child(
                div().absolute().left(px(SIDE - 22.)).top_0().bottom_0().flex().items_center().child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .when(ground, |d| d.pr(px(12.)).rounded(px(R_M)).bg(c(RAISED)))
                        .child(img(crate::crisp::logo(30., window)).size(px(30.)))
                        .child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child("Bloxkeep")),
                ),
            )
            .child(div().absolute().inset_0().flex().items_center().justify_center().child(steps.when(ground, |d| d.px(px(10.)).py(px(8.)).rounded_full().bg(c(RAISED))))),
    )
}

/// The steps but the password (lock.rs draws that one, with `beside`).
pub fn page(root: &Root, at: Stage, window: &mut Window, cx: &mut Context<Root>) -> AnyElement {
    let body = match at {
        Stage::Hello => hello(root, window, cx),
        Stage::Look => look(root, window, cx),
        Stage::Account => account(root, window, cx),
        Stage::Ready => ready(root, window, cx),
        Stage::Password => div(),
    };
    step_in(format!("first-{at:?}"), 1., body.size_full()).into_any_element()
}

// ───────────────────────── The welcome ─────────────────────────

fn hello(root: &Root, window: &mut Window, cx: &mut Context<Root>) -> Div {
    let (_, h) = view(window);
    let lang = root.i18n.lang.to_string();
    // (Above the middle: the scene is the rest of the page.)
    let top = ((h - TOP - 330.) * 0.12).max(4.);
    let size = if wide(window) { T_SHOW } else { T_TITLE };
    let words = div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .relative()
                .size(px(88.))
                .child(img(crate::crisp::logo(88., window)).size(px(88.)))
                .child(canvas(|b, _, _| HELLO_LOGO.with(|l| l.set(Some((f32::from(b.center().x), f32::from(b.center().y), f32::from(b.size.width))))), |_, _, _, _| {}).absolute().inset_0()),
        )
        .child(div().mt(px(26.)).max_w(px(820.)).text_size(px(size)).line_height(px(size * 1.2)).font_weight(FontWeight::BOLD).text_center().text_color(c(TEXT)).child(root.tr("first.hello")))
        .child(sub(root.tr("first.helloSub")).mt(px(10.)).max_w(px(620.)).text_center());
    div()
        .relative()
        .child(
            div().id("first-hello").size_full().overflow_y_scroll().flex().flex_col().items_center().pt(px(top)).pb(px(56.)).child(on_scene(words)).child(
                div()
                    .mt(px(30.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .child(main_button("first-start", root.tr("lock.create"), None, Some("chevronRight")).hero().on_click(cx.listener(move |r, _, _, cx| {
                        // (The language on the screen is the one chosen.)
                        r.send(Cmd::SetLanguage { language: lang.clone() });
                        go("look");
                        cx.notify();
                    })))
                    .child(link("first-restore", root.tr("lock.restore")).on_click(cx.listener(|r, _, _, cx| super::lock::run(r, Cmd::RestoreBackup, cx)))),
            ),
        )
        .child(div().absolute().right(px(16.)).bottom(px(18.)).child(super::settings::chips(root, cx, "first-lang", crate::lang::picker_items(), &root.i18n.lang, |r, v, cx| {
            r.send(Cmd::TryLanguage { language: v.to_string() });
            cx.notify();
        })))
}

// ───────────────────────── The look ─────────────────────────

const SHELF: [&str; 7] = ["sunset", "galaxy", "aurora", "campfire", "koipond", "fuji", "city"];

fn look(root: &Root, window: &mut Window, cx: &mut Context<Root>) -> Div {
    let (w, h) = view(window);
    let cur = appearance::current(root);
    let room = w - (GAP + 4.) - GAP - 2. * SIDE;
    let all = root.first.all;
    const BETWEEN: f32 = 12.;
    let picks: AnyElement = if all {
        let ids = crate::theme::all_ids().into_iter().filter(|id| *id != "custom");
        let n = ((room - 32. + 14.) / (150. + 14.)).floor().max(1.);
        let tile = (room - 32. - 14. * (n - 1.)) / n;
        let mut grid = div().flex().flex_wrap().gap(px(14.));
        for (i, id) in ids.enumerate() {
            grid = grid.child(appearance::tile(root, id, i, id == cur, None, tile, cx));
        }
        div()
            .id("first-themes")
            .w_full()
            .max_h(px((h * 0.52).max(200.)))
            .overflow_y_scroll()
            .p(px(16.))
            .rounded(px(R_PANEL))
            .map(|d| glass_ground(d, R_PANEL))
            .child(grid)
            .into_any_element()
    } else {
        let n = ((room + BETWEEN) / (138. + BETWEEN)).floor().clamp(3., SHELF.len() as f32) as usize;
        let tile = (room - BETWEEN * (n as f32 - 1.)) / n as f32;
        let mut ids: Vec<&'static str> = SHELF.into_iter().take(n).collect();
        // (One picked among all of them, or further along than fits, stands last.)
        if !ids.contains(&cur.as_str())
            && let Some(id) = crate::theme::all_ids().into_iter().find(|id| *id == cur && *id != "custom")
        {
            ids[n - 1] = id;
        }
        div().w_full().flex().gap(px(BETWEEN)).children(ids.into_iter().enumerate().map(|(i, id)| scene_tile(root, id, i, id == cur, tile, cx)).collect::<Vec<_>>()).into_any_element()
    };
    let words = div().flex().flex_col().gap(px(8.)).max_w(px(560.)).child(title(root.tr("first.look"), window)).child(sub(root.tr("first.lookSub")));
    div()
        .flex()
        .flex_col()
        .child(div().px(px(SIDE)).pt(px(((h - 500.) * 0.12).clamp(8., 44.))).flex().child(on_scene(words)))
        .child(div().flex_1().min_h(px(12.)))
        .child(div().px(px(SIDE)).child(picks))
        .child(foot(
            Some(back(root, "hello", cx)),
            vec![
                link("first-all", root.tr(if all { "first.fewer" } else { "home.all" }))
                    .on_click(cx.listener(|r, _, _, cx| {
                        r.first.all = !r.first.all;
                        cx.notify();
                    }))
                    .into_any_element(),
                main_button("first-look-go", root.tr("lock.langGo"), None, Some("chevronRight"))
                    .on_click(cx.listener(|_, _, _, cx| {
                        go("password");
                        cx.notify();
                    }))
                    .into_any_element(),
            ],
        ))
}

/// A scene to pick: its picture (a plain theme: a little window of it) with its name on it.
fn scene_tile(root: &Root, id: &'static str, i: usize, on: bool, w: f32, cx: &mut Context<Root>) -> impl IntoElement + use<> {
    let h = (w * 0.625).round();
    let p = palette_of(id);
    let scale = screen_scale();
    let size = ((w * scale).round() as u32, (h * scale).round() as u32);
    let pic = p.backdrop.as_ref().and_then(|b| crate::scene::thumb(&b.file, b.under, b.veil, size.0, size.1, cx));
    let plain = p.backdrop.is_none().then(|| appearance::mini(&p, false, size, cx));
    hot(("first-scene", i))
        .relative()
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded(px(R_L))
        .overflow_hidden()
        .tones(p.get(GROUND), p.get(GROUND))
        .lift(3.)
        .cursor_pointer()
        .when_some(pic, |d, pic| d.child(img(ImageSource::Render(pic)).absolute().inset_0().size_full().rounded(px(R_L)).object_fit(ObjectFit::Cover)))
        .children(plain)
        .child(picked_edge(on))
        .when(on, |d| d.child(tick_mark(20.).absolute().top(px(8.)).right(px(8.))))
        .child(
            div().absolute().left(px(8.)).right(px(8.)).bottom(px(8.)).flex().child(
                div().min_w_0().truncate().px(px(8.)).py(px(3.)).rounded(px(R_S)).bg(hsla(0., 0., 0., 0.5)).text_size(px(T_S)).line_height(px(17.)).font_weight(FontWeight::SEMIBOLD).text_color(hsla(0., 0., 1., 1.)).child(root.tr(&format!("theme.{id}"))),
            ),
        )
        .on_click(cx.listener(move |r, _, _, cx| appearance::pick(r, id, cx)))
}

/// The edge of a picture to pick: the accent's round the one picked.
fn picked_edge(on: bool) -> Div {
    div().absolute().inset_0().rounded(px(R_L)).map(|d| if on { d.border_2().border_color(c(FACE)) } else { d.border_1().border_color(ca(TEXT, 0.22)) })
}

// ───────────────────────── The password ─────────────────────────

/// A mark, a line and what it means, one under another.
fn facts_list(rows: Vec<(&'static str, String, String)>) -> Div {
    div().flex().flex_col().gap(px(24.)).children(rows.into_iter().map(|(mark, head, text)| {
        div()
            .flex()
            .items_start()
            .gap(px(16.))
            .child(div().size(px(44.)).flex_none().rounded(px(R_L)).bg(ca(TEXT, 0.1)).flex().items_center().justify_center().child(icon(mark, 20., c(FACE))))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(T_SEC)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(head))
                    .child(div().text_size(px(T_L)).line_height(px(20.)).text_color(ca(TEXT, 0.82)).child(text)),
            )
    }))
}

/// Words at the left and a card at the right in the middle of the window's height; the card alone where it is narrow.
fn halves(words: Div, card: Div, window: &Window) -> Stateful<Div> {
    let (w, _) = view(window);
    let (gap, right) = if w >= 1240. { (56., 110.) } else if w >= WIDE { (56., 76.) } else { (28., 24.) };
    // (The card keeps room at its right for what the season hangs beside it.)
    div().id("first-halves").flex_1().min_h_0().w_full().overflow_y_scroll().flex().flex_col().child(
        div()
            .flex_none()
            .my_auto()
            .w_full()
            .py(px(if low(window) { 6. } else { 16. }))
            .px(px(SIDE))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(gap))
            .child(div().flex_1().min_w_0().max_w(px(540.)).child(on_scene(words)))
            .child(card.flex_none().mr(px(right))),
    )
}

/// The password step round the lock screen's card.
pub fn beside(root: &Root, card: Div, window: &mut Window, cx: &mut Context<Root>) -> AnyElement {
    let back = back(root, "look", cx);
    let body = div().relative().flex().flex_col();
    let body = if words_beside(window) {
        let mut facts = vec![("alert", root.tr("first.pwLost"), root.tr("first.pwLostSub"))];
        if wide(window) {
            facts.insert(0, ("monitor", root.tr("first.pwHere"), root.tr("first.pwHereSub")));
            facts.insert(0, ("lock", root.tr("first.pwLock"), root.tr("first.pwLockSub")));
        }
        let words = div().flex().flex_col().gap(px(if low(window) { 24. } else { 36. })).child(title(root.tr("first.pw"), window)).child(facts_list(facts));
        body.child(halves(words, card, window))
    } else {
        body.child(div().id("first-halves").flex_1().min_h_0().w_full().overflow_y_scroll().flex().flex_col().items_center().child(div().flex_none().my_auto().py(px(12.)).child(card)))
    };
    // (A low window has the card the whole of its height, the way back beside its foot.)
    let body = if low(window) { body.child(div().absolute().left(px(SIDE)).bottom(px(14.)).child(back)) } else { body.child(foot(Some(back), Vec::new())) };
    step_in("first-Password", 1., body.size_full()).into_any_element()
}

// ───────────────────────── The first account ─────────────────────────

fn account(root: &Root, window: &mut Window, cx: &mut Context<Root>) -> Div {
    let vng = quick::is_vng(root);
    let steps: [(String, String); 3] = if vng {
        [(root.tr("ql.step1Vng"), String::new()), (root.tr("ql.step2"), String::new()), (root.tr("ql.step3"), root.tr("first.step3Sub"))]
    } else {
        [(root.tr("first.step1"), root.tr("first.step1Sub")), (root.tr("ql.step2"), String::new()), (root.tr("ql.step3"), root.tr("first.step3Sub"))]
    };
    let list = div().flex().flex_col().gap(px(20.)).children(steps.into_iter().enumerate().map(|(i, (head, text))| {
        div()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(div().size(px(40.)).flex_none().rounded_full().bg(ca(TEXT, 0.1)).border_1().border_color(ca(TEXT, 0.24)).flex().items_center().justify_center().text_size(px(T_SEC)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).child((i + 1).to_string()))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .child(div().text_size(px(T_SEC)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(head))
                    .when(!text.is_empty(), |d| d.child(div().mt(px(2.)).text_size(px(T_L)).line_height(px(20.)).text_color(ca(TEXT, 0.82)).child(text))),
            )
    }));
    let way = |id: &'static str, mark: &'static str, label: String, tip: String, cx: &mut Context<Root>| {
        Button::new(id, label).icon(mark).wide().tip(tip).on_click(cx.listener(move |r, _, window, cx| {
            match id {
                "first-pw" => super::password::open_as(r, quick::is_vng(r), "", window, cx),
                "first-web" => r.add_browser(cx),
                "first-new" => r.add_browser_as(true, cx),
                _ => super::import_vault::open_ram(r, window, cx),
            }
            cx.notify();
        }))
    };
    let ways = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(root.tr("start.more").trim_end_matches([':', '：']).to_string()))
        .child(
            // (Two by two, one width: the last one stood alone on a line of its own.)
            div()
                .max_w(px(420.))
                .flex()
                .gap(px(10.))
                .child(way("first-pw", "key", root.tr("first.byPw"), root.tr("start.pwSub"), cx))
                // (Roblox VNG has no roblox.com sign-in.)
                .when(!vng, |d| d.child(way("first-web", "globe", root.tr("first.byWeb"), root.tr("start.browserSub"), cx))),
        )
        .child(
            div()
                .max_w(px(420.))
                .flex()
                .gap(px(10.))
                .child(way("first-ram", "download", root.tr("first.byApp"), root.tr("start.ram"), cx))
                // (No Roblox account at all: made here.)
                .when(!vng, |d| d.child(way("first-new", "userPlus", root.tr("pw.create"), root.tr("pw.createTip"), cx))),
        );
    let roomy = wide(window);
    let low = low(window);
    let side = if low { 176. } else if view(window).1 >= 700. { 256. } else { 190. };
    let card = div()
        .w(px(if low && !roomy { 520. } else if low { 440. } else { 392. }))
        .flex_none()
        .p(px(if low { 20. } else { 28. }))
        .rounded(px(R_HERO))
        .relative()
        .map(super::lock::card_ground)
        .border_1()
        .border_color(ca(WHITE, 0.1))
        .shadow(menu_shadow(0.8))
        .child(quick::card(root, side, low, cx).relative());
    let body = if roomy {
        halves(div().flex().flex_col().gap(px(if low { 22. } else { 32. })).child(title(root.tr("first.acc"), window)).child(list).child(ways), card, window)
    } else {
        // (No room beside the card: the title over it, what to do and the other ways under.)
        div().id("first-halves").flex_1().min_h_0().w_full().overflow_y_scroll().flex().flex_col().items_center().gap(px(22.)).px(px(SIDE)).py(px(10.)).child(on_scene(title(root.tr("first.acc"), window).text_center())).child(card).child(on_scene(div().w(px(420.)).flex().flex_col().gap(px(24.)).child(list).child(ways)))
    };
    div().flex().flex_col().child(body).child(foot(
        None,
        vec![
            on_scene(div().text_size(px(T_M)).text_color(ca(TEXT, 0.86)).child(root.tr("first.laterSub"))).into_any_element(),
            link("first-later", root.tr("upd.later"))
                .on_click(cx.listener(|_, _, _, cx| {
                    note("no account yet");
                    // (Home doesn't start asking again in its own steps: this was "later" already.)
                    home::finish_setup();
                    go(LATER);
                    cx.notify();
                }))
                .into_any_element(),
        ],
    ))
}

// ───────────────────────── Ready ─────────────────────────

/// The games offered: what Bloxkeep's users play now.
fn games(r: &Root) -> Vec<(i64, String, i64)> {
    home::community_games(r).into_iter().take(4).collect()
}

/// The first run is over: what is ticked turns on, and Home comes.
fn done(r: &mut Root, why: &str, cx: &mut Context<Root>) {
    note(why);
    home::apply_setup(r, cx);
    home::finish_setup();
    go("done");
    cx.notify();
}

fn ready(root: &Root, window: &mut Window, cx: &mut Context<Root>) -> Div {
    let (w, h) = view(window);
    let roomy = wide(window);
    let account = root.accounts().first().cloned();
    let name = account.as_ref().map(|a| if a.display_name.is_empty() { a.label.clone() } else { a.display_name.clone() }).filter(|n| !n.is_empty() && !root.state.hide_names);
    let hail = match &name {
        Some(n) => root.i18n.tv("first.ready", &[("name", n)]),
        None => root.tr("first.readyPlain"),
    };
    let list = games(root);
    let picked = root.first.game.filter(|p| list.iter().any(|g| g.0 == *p)).or_else(|| list.first().map(|g| g.0));
    // (A low window has them in one row.)
    let row = if low(window) && !roomy { 4. } else { 2. };
    let tile = if row == 4. { ((w - GAP * 2. - 4. - 2. * SIDE - 3. * 14.) / 4.).floor().min(200.) } else if h >= 740. { 264. } else { 196. };
    let across = tile * row + 14. * (row - 1.);
    let grid = div().flex().flex_wrap().gap_x(px(14.)).gap_y(px(12.)).w(px(across)).children(
        list.iter()
            .enumerate()
            .map(|(i, (place, name, _))| {
                let (place, on) = (*place, Some(*place) == picked);
                let th = (tile * 9. / 16.).round();
                let pic = home::look(root, place, "cover").or_else(|| home::look(root, place, "icon")).map(str::to_string).and_then(|u| images::pic_pair(&u, tile, th, cx));
                div()
                    .w(px(tile))
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .child(
                        hot(("first-game", i))
                            .relative()
                            .w(px(tile))
                            .h(px(th))
                            .rounded(px(R_L))
                            .overflow_hidden()
                            .tones(c(RAISED), c(RAISED_2))
                            .lift(3.)
                            .cursor_pointer()
                            // (Till its picture is here, or where Roblox can't be reached.)
                            .when(pic.is_none(), |d| d.flex().items_center().justify_center().child(icon("gamepad", 30., c(MUTED))))
                            .when_some(pic, |d, (src, orig)| d.child(div().absolute().inset_0().child(fade_in(img(src).size_full().rounded(px(R_L)).object_fit(ObjectFit::Cover), &orig))))
                            .child(picked_edge(on))
                            .when(on, |d| d.child(tick_mark(20.).absolute().top(px(8.)).right(px(8.))))
                            .on_click(cx.listener(move |r, _, _, cx| {
                                r.first.game = Some(place);
                                cx.notify();
                            })),
                    )
                    .child(div().truncate().text_size(px(T_L)).font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).text_color(if on { c(TEXT) } else { c(TEXT_2) }).child(name.clone()))
            })
            .collect::<Vec<_>>(),
    );
    let play = picked.and_then(|p| list.iter().find(|g| g.0 == p)).map(|(place, name, _)| {
        let place = *place;
        let name = &if name.chars().count() > 26 { name.chars().take(25).chain(['…']).collect::<String>() } else { name.clone() };
        main_button("first-play", root.i18n.tv("first.play", &[("game", name)]), Some("play"), None).on_click(cx.listener(move |r, _, _, cx| {
            let ids: Vec<String> = r.accounts().first().map(|a| a.id.clone()).into_iter().collect();
            done(r, "a first game", cx);
            r.play_at(&ids, place.to_string(), cx);
        }))
    });
    let home_label = root.tr("first.home");
    let to_home = cx.listener(|r: &mut Root, _: &ClickEvent, _: &mut Window, cx: &mut Context<Root>| done(r, "done", cx));
    let acts = div().flex().flex_wrap().items_center().gap(px(10.)).map(|d| match play {
        Some(play) => d.child(play).child(link("first-home", home_label).on_click(to_home)),
        // (No games to offer, offline: Home is the way on.)
        None => d.child(main_button("first-home", home_label, None, Some("chevronRight")).on_click(to_home)),
    });
    let words = div()
        .w(px(across))
        .flex()
        .flex_col()
        .child(title(hail, window))
        .when(!list.is_empty(), |d| d.child(sub(root.tr("first.readySub")).mt(px(6.))).child(div().mt(px(20.)).child(grid)))
        .child(div().mt(px(if low(window) { 14. } else { 20. })).child(home::setup_ticks(root, cx)))
        .child(div().mt(px(if low(window) { 14. } else { 20. })).child(acts));
    let body = roomy.then(|| root.first.body.as_ref().and_then(|b| b.1.clone())).flatten().and_then(|u| images::pic(&u, cx));
    // (No whole picture from Roblox: its face, as everywhere.)
    let face = (roomy && body.is_none()).then(|| account.and_then(|a| a.avatar_url)).flatten().and_then(|u| images::pic(&u, cx));
    let tall = (h - TOP - 60.).min(w * 0.46).min(640.);
    div()
        .relative()
        .child(
            div().absolute().top_0().bottom_0().right(px(SIDE)).w(px(w - across - 2. * SIDE - 80.)).flex().items_center().justify_center().map(|d| match (body, face) {
                (Some(pic), _) => d.child(img(pic).size(px(tall)).object_fit(ObjectFit::Contain)),
                (None, Some(pic)) => d.child(img(pic).size(px(220.)).rounded_full()),
                _ => d,
            }),
        )
        .child(div().id("first-ready").relative().size_full().overflow_y_scroll().flex().flex_col().child(div().flex_none().my_auto().px(px(SIDE)).py(px(14.)).flex().map(|d| if roomy { d } else { d.justify_center() }).child(on_scene(words))))
}

#[cfg(test)]
mod tests {
    use super::{Now, Stage, which};

    fn at(vault: bool, locked: bool, accounts: bool, kept: Option<&str>) -> Option<Stage> {
        which(Now { other: false, vault, locked, accounts, multi_only: false, kept })
    }

    #[test]
    fn the_steps_in_order() {
        assert_eq!(at(false, true, false, None), Some(Stage::Hello));
        assert_eq!(at(false, true, false, Some("hello")), Some(Stage::Hello));
        assert_eq!(at(false, true, false, Some("look")), Some(Stage::Look));
        assert_eq!(at(false, true, false, Some("password")), Some(Stage::Password));
        assert_eq!(at(true, false, false, Some("account")), Some(Stage::Account));
        assert_eq!(at(true, false, true, Some("account")), Some(Stage::Ready));
        assert_eq!(at(true, false, true, Some("done")), None);
    }

    #[test]
    fn later_asks_nothing_until_the_first_account() {
        assert_eq!(at(true, false, false, Some("later")), None);
        assert_eq!(at(true, true, false, Some("later")), None);
        // The first account came: the last step, once unlocked; not without one (it was removed again).
        assert_eq!(at(true, false, true, Some("ready")), Some(Stage::Ready));
        assert_eq!(at(true, true, true, Some("ready")), None);
        assert_eq!(at(true, false, false, Some("ready")), None);
        // The vault taken off this PC afterwards.
        assert_eq!(at(false, true, false, Some("later")), None);
        assert_eq!(at(false, true, false, Some("ready")), None);
    }

    #[test]
    fn who_never_sees_them() {
        // A vault from before these steps, with accounts or without; one restored from a backup half way through.
        for kept in [None, Some("hello"), Some("look"), Some("password")] {
            for (locked, accounts) in [(true, false), (false, false), (false, true)] {
                assert_eq!(at(true, locked, accounts, kept), None, "{kept:?}");
            }
        }
        // Closed (or locked by itself) on the account step: the password first, then the step again.
        assert_eq!(at(true, true, false, Some("account")), None);
        // Left for later; and the vault taken off this PC afterwards.
        assert_eq!(at(true, false, false, Some("done")), None);
        assert_eq!(at(false, true, false, Some("done")), None);
        // The vault picker, or one more vault being made.
        for (vault, kept) in [(false, None), (true, Some("account"))] {
            assert_eq!(which(Now { other: true, vault, locked: false, accounts: false, multi_only: false, kept }), None);
        }
    }

    #[test]
    fn multi_roblox_alone_starts_at_the_password() {
        let at = |kept| which(Now { other: false, vault: false, locked: true, accounts: false, multi_only: true, kept });
        assert_eq!(at(None), Some(Stage::Password));
        // (Back from there still goes back.)
        assert_eq!(at(Some("look")), Some(Stage::Look));
    }
}
