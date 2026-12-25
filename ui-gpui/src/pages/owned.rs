// The inventory, inside Games (its header's switch): what the accounts have, a shelf at a time.
//
// Private servers come first and are every account's together: Roblox shows them one account at a time (Inventory ›
// Private Servers); the app asks each account with its own sign-in ("ownedServers") and puts the answers together: what
// they cost a month in all, which renews next, and under each game its servers with the account that owns each. A
// game opens its Servers tab, where its server is joined. Renewing and cancelling stay on Roblox.
//
// The other shelves are the account's whose tab is shown, as Roblox's inventory has them: accessories, clothing, body
// parts, animations, emotes (the avatar editor's own groups, roblox::SHELVES) and badges, fifty at a time, newest
// first. A thing opens its page on Roblox.
use bk_base::reply::{OwnedServerRow, OwnedServers};
use bk_base::cmd::Cmd;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use gpui_kit::{prelude::*, *};
use serde_json::json;
use crate::ask::reply;

use crate::{
    kit::*,
    pages::games,
    roblox,
    shell::Root,
    theme::*,
};

/// The page that wasn't asking for its list this long is looked at anew when it asks again (pages ask each second while
/// they are seen): the private servers are read again then, never on a timer (Roblox pushes nothing of them; one bought
/// or changed here is read at once, `refresh`). The account's items are read again when Roblox's live feed pushes that
/// they changed (items_changed).
const LOOK_GAP: Duration = Duration::from_secs(3);

#[derive(Default)]
pub struct Data {
    /// What the app answered ({ servers, asked, failed }; None while the first answer is on its way), when, and
    /// whether an asking is under way.
    got: Option<Result<OwnedServers, String>>,
    at: Option<Instant>,
    loading: bool,
    /// The ended ones are shown (else the running ones).
    ended: bool,
    /// The games' pictures by universe, and the universes asked for already.
    icons: HashMap<i64, String>,
    asked: Vec<i64>,
    /// The shelf shown: 0 the private servers, then roblox::SHELVES in their order, then the badges.
    shelf: usize,
    /// The things on the shelves read so far, by (the Roblox user, the shelf).
    things: HashMap<(i64, usize), Shelf>,
    /// The list is asked again, fresh, next time it is shown (a server was bought or changed here).
    refresh: bool,
    /// The private server whose settings are open under its line (Roblox's Configure page).
    edit: Option<Edit>,
    /// When the page last asked for its list (a look after a while away reads it again).
    looked: Option<Instant>,
    /// The bundle being put on.
    wearing: Option<i64>,
}

/// A private server's settings: the server, the account that owns it and its sign-in (None while asked), what Roblox
/// says of it (None while asked), a change on its way.
struct Edit {
    id: i64,
    account: String,
    cookie: Option<String>,
    info: Option<Result<roblox::PsInfo, String>>,
    busy: bool,
}

impl Data {
    /// The list is read again, fresh, when it is next shown.
    pub fn forget(&mut self) {
        self.at = None;
        self.refresh = true;
    }
}

/// Opens a server's settings (or closes them, clicked again): its owner's sign-in, then what Roblox says of it.
fn open_edit(r: &mut Root, id: i64, account: String, name: String, window: &mut Window, cx: &mut Context<Root>) {
    if r.owned.edit.as_ref().is_some_and(|e| e.id == id) {
        r.owned.edit = None;
        cx.notify();
        return;
    }
    let Some(link) = r.link.clone() else { return };
    r.owned.edit = Some(Edit { id, account: account.clone(), cookie: None, info: None, busy: false });
    r.ps_name.update(cx, |s, cx| s.set_value(name, window, cx));
    cx.notify();
    let rx = link.typed::<bk_base::reply::RobloxSession>(Cmd::RobloxSignIn { id: Some(account.to_string()) });
    crate::ask::answer(rx, cx, move |r, got, cx| {
        let cookie = got.ok().and_then(Result::ok).and_then(|v| v.cookie).unwrap_or_default();
        let unsigned = r.tr("ps.noSign");
        let Some(e) = r.owned.edit.as_mut().filter(|e| e.id == id) else { return };
        if cookie.is_empty() && !cfg!(feature = "shot") {
            e.info = Some(Err(unsigned));
            cx.notify();
            return;
        }
        e.cookie = Some(cookie.clone());
        let rx = crate::requests::ps_details(cookie, id);
        reply(rx, cx, move |r, got, cx| {
            if let Some(e) = r.owned.edit.as_mut().filter(|e| e.id == id) {
                e.info = Some(got);
                cx.notify();
            }
        });
    });
}

/// A change to the open server: its name, whether it runs, a new invite link, or its renewal.
#[derive(Clone)]
enum Change {
    Name(String),
    Active(bool),
    NewLink,
    Renew(bool),
}

fn change(r: &mut Root, what: Change, cx: &mut Context<Root>) {
    let Some(e) = r.owned.edit.as_mut().filter(|e| !e.busy) else { return };
    let Some(cookie) = e.cookie.clone() else { return };
    let id = e.id;
    e.busy = true;
    cx.notify();
    let w = what.clone();
    let rx = roblox::run(move || match w {
        Change::Name(n) => roblox::ps_update(&cookie, id, json!({ "name": n })).map(Some),
        Change::Active(on) => roblox::ps_update(&cookie, id, json!({ "active": on })).map(Some),
        Change::NewLink => roblox::ps_update(&cookie, id, json!({ "newJoinCode": true })).map(Some),
        Change::Renew(on) => roblox::ps_renew(&cookie, id, on).map(|_| None),
    });
    reply(rx, cx, move |r, got, cx| {
        let Some(e) = r.owned.edit.as_mut().filter(|e| e.id == id) else { return };
        e.busy = false;
        match got {
            Ok(info) => {
                if let Some(Ok(old)) = e.info.as_mut() {
                    match (info, &what) {
                        (Some(new), _) => *old = new,
                        (None, Change::Renew(on)) => old.renews = *on,
                        _ => {}
                    }
                }
                r.toast = Some((r.tr(match what {
                    Change::Name(_) => "ps.renamed",
                    Change::Active(true) => "ps.started",
                    Change::Active(false) => "ps.stopped",
                    Change::NewLink => "ps.newLinkDone",
                    Change::Renew(true) => "ps.renewOn",
                    Change::Renew(false) => "ps.renewOff",
                }), "ok".into()));
                // The list (names, running or ended, renewing) read again.
                r.owned.forget();
                load(r, true, cx);
            }
            Err(why) => r.toast = Some((r.i18n.tv("blk.failed", &[("why", crate::net::why_words(&r.i18n, &why).as_str())]), "bad".into())),
        }
        cx.notify();
    });
}

/// A private server's settings, as Roblox's Configure page has them: its name, its invite link (copy, or a new one
/// that stops the old), whether it runs, and whether its subscription renews.
fn edit_panel(root: &Root, e: &Edit, cx: &mut Context<Root>) -> Div {
    let shell = div().px(px(12.)).py(px(12.)).border_t_1().border_color(c(LINE)).bg(ca(WHITE, 0.03)).flex().flex_col().gap(px(10.)).text_size(px(T_M));
    let info = match &e.info {
        None => return shell.child(div().text_color(c(MUTED)).child(root.tr("av.reading"))),
        Some(Err(why)) => return shell.child(div().text_color(c(BAD)).child(root.i18n.tv("ps.readFailed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]))),
        Some(Ok(i)) => i,
    };
    let row = |label: String, body: AnyElement| div().flex().items_center().gap(px(10.)).min_h(px(32.)).child(div().w(px(96.)).flex_none().text_color(c(MUTED)).child(label)).child(div().flex_1().min_w_0().flex().items_center().gap(px(8.)).child(body));
    let link = info.link.clone();
    let renew_note = if info.expires.is_empty() || days_to(&info.expires).is_some_and(|d| d > 365 * 20) {
        String::new()
    } else {
        root.i18n.tv(if info.renews { "own.renewsOn" } else { "own.endsOn" }, &[("d", &day(&info.expires))])
    };
    let (active, renews) = (info.active, info.renews);
    shell
        .child(row(root.tr("ps.name"), div().flex_1().flex().items_center().gap(px(8.))
            .child(div().flex_1().min_w_0().child(field(&root.ps_name, None)))
            .child(Button::new("ps-save-name", root.tr("rs.save")).small().disabled(e.busy).on_click(cx.listener(|r, _, _, cx| {
                let n = r.ps_name.read(cx).value().trim().to_string();
                if !n.is_empty() {
                    change(r, Change::Name(n), cx);
                }
            }))).into_any_element()))
        .child(row(root.tr("ps.link"), div().flex_1().min_w_0().flex().items_center().gap(px(8.))
            .child(div().flex_1().min_w_0().truncate().text_color(if link.is_empty() { c(MUTED) } else { c(TEXT_2) }).child(if link.is_empty() { root.tr("ps.noLink") } else { link.clone() }))
            .when(!link.is_empty(), |d| d.child(Button::new("ps-copy", root.tr("ps.copy")).small().quiet().icon("copy").on_click(cx.listener(move |r, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                r.toast = Some((r.tr("ps.copied"), "ok".into()));
                cx.notify();
            }))))
            .child(Button::new("ps-new-link", root.tr(if info.link.is_empty() { "ps.makeLink" } else { "ps.newLink" })).small().quiet().icon("refresh").disabled(e.busy).tip(root.tr("ps.newLinkTip")).on_click(cx.listener(|r, _, _, cx| change(r, Change::NewLink, cx)))).into_any_element()))
        .child(row(root.tr("ps.active"), div().flex().items_center().gap(px(10.))
            .child(Switch::new("ps-active", active).disabled(e.busy).on_toggle(cx.listener(|r, on: &bool, _, cx| change(r, Change::Active(*on), cx))))
            .child(div().text_color(c(MUTED)).child(root.tr(if active { "ps.activeOn" } else { "ps.activeOff" }))).into_any_element()))
        .child(row(root.tr("ps.renew"), div().flex().items_center().gap(px(10.))
            .child(Switch::new("ps-renew", renews).disabled(e.busy).on_toggle(cx.listener(|r, on: &bool, _, cx| change(r, Change::Renew(*on), cx))))
            .child(div().text_color(c(MUTED)).child(renew_note)).into_any_element()))
}

/// A shelf of one account's: its things so far, the mark for the next page (empty: no more), whether a page is on its
/// way, and why the last one failed.
#[derive(Default)]
struct Shelf {
    list: Vec<roblox::Owned>,
    next: String,
    reading: bool,
    failed: Option<String>,
    asked: bool,
}

/// The shelves after the private servers, as Roblox's inventory has them: the avatar's (roblox::SHELVES), badges,
/// bundles, game passes, then roblox::LIBRARY's (classic faces and heads, audio, decals, models, plugins, meshes,
/// videos). Each a name's key and where it is read from.
#[derive(Clone, Copy, PartialEq)]
enum From {
    Kinds(&'static str),
    /// A creator's things (roblox::LIBRARY): read the same way, opened on Roblox's store.
    Library(&'static str),
    Badges,
    Bundles,
    Passes,
}

fn shelves() -> Vec<(&'static str, From)> {
    let avatar = ["inv.acc", "inv.clothes", "inv.body", "inv.anim", "inv.emote"].into_iter().zip(roblox::SHELVES).map(|(k, (_, kinds))| (k, From::Kinds(kinds)));
    let rest = [("inv.badges", From::Badges), ("inv.bundles", From::Bundles), ("inv.passes", From::Passes)];
    avatar.chain(rest).chain(roblox::LIBRARY.into_iter().map(|(k, kinds)| (k, if k == "inv.faces" { From::Kinds(kinds) } else { From::Library(kinds) }))).collect()
}

/// Where a shelf's thing opens on Roblox (openRobloxPage's kind).
fn page_kind(shelf: usize) -> &'static str {
    match shelves().get(shelf.wrapping_sub(1)).map(|s| s.1) {
        Some(From::Badges) => "badge",
        Some(From::Bundles) => "bundle",
        Some(From::Passes) => "pass",
        Some(From::Library(_)) => "library",
        _ => "catalog",
    }
}

pub fn want(r: &mut Root, link: &crate::link::Link, cx: &mut Context<Root>) {
    // BLOXKEEP_SHOT_OWNED's second word picks the shelf of a hidden shot ("file.json,2").
    let anew = r.owned.looked.is_none_or(|t| t.elapsed() > LOOK_GAP);
    r.owned.looked = Some(Instant::now());
    if r.owned.shelf == 0 {
        if r.owned.loading || (r.owned.at.is_some() && !anew && !r.owned.refresh) {
            return;
        }
        let fresh = std::mem::take(&mut r.owned.refresh);
        load(r, fresh, cx);
        return;
    }
    crate::pages::friends::want_sign(r, link, cx);
    let Some((_, user, _)) = crate::pages::friends::signed(r) else { return };
    let key = (user, r.owned.shelf);
    if !r.owned.things.get(&key).is_some_and(|s| s.asked) {
        shelf_page(r, cx);
    }
}

/// Roblox pushed that the account looked through got or lost avatar items: its shelves of them are read again (the one
/// shown at once, the others when they are shown). Badges and passes aren't avatar items.
pub fn items_changed(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, _)) = crate::pages::friends::signed(r) else { return };
    let list = shelves();
    let before = r.owned.things.len();
    r.owned.things.retain(|(u, shelf), _| *u != user || matches!(list.get(shelf.wrapping_sub(1)).map(|s| s.1), Some(From::Badges | From::Passes) | None));
    if r.owned.things.len() != before {
        cx.notify();
    }
}

/// The shown shelf's next page (its first, when nothing of it was asked yet) for the account whose tab is shown.
fn shelf_page(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = crate::pages::friends::signed(r) else { return };
    let shelf = r.owned.shelf;
    if shelf == 0 {
        return;
    }
    let key = (user, shelf);
    let have = r.owned.things.entry(key).or_default();
    if have.reading {
        return;
    }
    let cursor = have.next.clone();
    have.reading = true;
    have.asked = true;
    have.failed = None;
    let Some((_, from)) = shelves().get(shelf - 1).copied() else { return };
    let rx = roblox::run(move || match from {
        From::Kinds(kinds) | From::Library(kinds) => roblox::inventory(&cookie, user, kinds, &cursor),
        From::Badges => roblox::badges_page(&cookie, user, &cursor),
        From::Bundles => roblox::bundles_page(&cookie, user, &cursor),
        From::Passes => roblox::passes_page(&cookie, user, &cursor),
    });
    reply(rx, cx, move |r, got, cx| {
        let Some(have) = r.owned.things.get_mut(&key) else { return };
        have.reading = false;
        match got {
            Ok((page, next)) => {
                have.list.extend(page);
                have.next = next;
            }
            Err(why) => have.failed = Some(if why.is_empty() { "Roblox".into() } else { why }),
        }
        cx.notify();
    });
}

fn load(r: &mut Root, fresh: bool, cx: &mut Context<Root>) {
    // BLOXKEEP_SHOT_OWNED=file.json: a hidden shot's answer, since only signed-in accounts get one.
    #[cfg(feature = "shot")]
    if let Ok(path) = std::env::var("BLOXKEEP_SHOT_OWNED") {
        r.owned.got = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<OwnedServers>(&t).ok()).map(Ok);
        r.owned.at = Some(Instant::now());
        // BLOXKEEP_SHOT_PS=1: the first server's settings open under it.
        if std::env::var("BLOXKEEP_SHOT_PS").is_ok() {
            let first = match &r.owned.got {
                Some(Ok(v)) => v.servers.first().map(|x| (x.id, x.account_id.clone())),
                _ => None,
            };
            if let Some((id, account)) = first {
                r.owned.edit = Some(Edit { id, account, cookie: Some(String::new()), info: roblox::ps_details("", id).ok().map(Ok), busy: false });
            }
        }
        pictures(r, cx);
        return;
    }
    let Some(link) = r.link.clone() else { return };
    r.owned.loading = true;
    let rx = link.typed::<OwnedServers>(Cmd::OwnedServers { fresh });
    cx.spawn(async move |this, cx| {
        let got = match rx.await {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => Err(e.to_string()),
            Err(_) => Err(String::new()),
        };
        let _ = this.update(cx, |r, cx| {
            r.owned.loading = false;
            r.owned.at = Some(Instant::now());
            // A later asking that fails leaves what is shown.
            if got.is_ok() || !matches!(r.owned.got, Some(Ok(_))) {
                r.owned.got = Some(got);
            }
            pictures(r, cx);
            cx.notify();
        });
    })
    .detach();
}

/// The pictures of the games not asked for yet.
fn pictures(r: &mut Root, cx: &mut Context<Root>) {
    let Some(Ok(v)) = &r.owned.got else { return };
    let mut ids: Vec<i64> = v.servers.iter().map(|x| x.universe_id).filter(|u| *u > 0 && !r.owned.asked.contains(u)).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return;
    }
    r.owned.asked.extend(&ids);
    let rx = crate::requests::icons(ids);
    cx.spawn(async move |this, cx| {
        let Ok(got) = rx.await else { return };
        let _ = this.update(cx, |r, cx| {
            r.owned.icons.extend(got);
            cx.notify();
        });
    })
    .detach();
}

/// 2026-12-08T… as "8 Dec" ("8/12" in Vietnamese); with the year when it isn't this one.
fn day(iso: &str) -> String {
    let d: Vec<i64> = iso.get(..10).unwrap_or_default().split('-').filter_map(|p| p.parse().ok()).collect();
    let [y, m, dd] = d[..] else { return String::new() };
    let this_year = crate::time::iso(crate::time::now_secs()).get(..4).and_then(|t| t.parse::<i64>().ok()) == Some(y);
    let l = crate::lang::cur();
    let year = (!this_year).then_some(y);
    match l.code {
        "vi" => if this_year { format!("{dd}/{m}") } else { format!("{dd}/{m}/{y}") },
        // (English as it was: "8 Dec".)
        "en" => format!("{dd} {}{}", l.months_short[(m - 1).clamp(0, 11) as usize], year.map(|y| format!(" {y}")).unwrap_or_default()),
        _ => l.date_short(dd, m, year),
    }
}

/// Days from today to that date (negative: past); None when Roblox gave none.
fn days_to(iso: &str) -> Option<i64> {
    Some((crate::time::iso_secs(iso)? - crate::time::now_secs()).div_euclid(86_400))
}

/// A figure of the summary: its mark, its name small over its value.
fn figure(mark: &str, tone: u32, name: String, value: impl IntoElement) -> Div {
    div().flex().items_center().gap(px(12.)).child(crate::pages::release_notes::tile(mark, tone, 38.)).child(div().flex().flex_col().gap(px(4.)).child(div().text_size(px(T_S)).text_color(c(MUTED)).child(name)).child(div().flex().items_center().gap(px(6.)).text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(value)))
}

/// Between two shelves' names.
const SHELF_GAP: f32 = 4.;

/// The padding beside each shelf's name and how wide their lines may be, for names this wide in a page `inner` wide:
/// one line while they fit it (closer together before a second one starts), else lines of about one length: the last
/// one held two names alone.
fn shelf_lines(names: &[f32], inner: f32) -> (f32, f32) {
    let all = |pad: f32| names.iter().map(|w| w + 2. * pad + SHELF_GAP).sum::<f32>() - SHELF_GAP;
    if let Some(pad) = [10., 9., 8., 7.].into_iter().find(|pad| all(*pad) <= inner) {
        return (pad, inner);
    }
    let lines_at = |room: f32| {
        let (mut lines, mut x) = (1, 0.);
        for w in names.iter().map(|w| w + 20.) {
            if x > 0. && x + w > room {
                lines += 1;
                x = 0.;
            }
            x += w + SHELF_GAP;
        }
        lines
    };
    // The narrowest room that takes no more lines than the whole width does.
    let (most, mut room) = (lines_at(inner), inner);
    while room > 200. && lines_at(room - 8.) == most {
        room -= 8.;
    }
    (10., room)
}

/// A shelf on its way: the tiles it will have.
fn waiting(inner: f32) -> AnyElement {
    let (cols, w) = grid_fit(inner, 124., GRID_GAP);
    waiting_tiles(cols, w, GRID_GAP)
}

pub fn page(root: &Root, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let o = &root.owned;
    let inner = (width - 48.).max(320.);
    let top = div().flex_none().px(px(PAGE_X)).pt(px(22.)).pb(px(16.)).flex().items_center().gap(px(10.)).child(games::brand(root)).relative().child(games::island(root, cx)).child(div().flex_1());
    let reading = if o.shelf == 0 {
        o.loading
    } else {
        crate::pages::friends::signed(root).is_some_and(|(_, user, _)| o.things.get(&(user, o.shelf)).is_some_and(|s| s.reading))
    };
    let refresh = IconButton::new("own-refresh", "refresh").size(H_M).tip(root.tr("own.refresh")).disabled(reading).on_click(cx.listener(|r, _, _, cx| {
        if r.owned.shelf == 0 {
            load(r, true, cx);
        } else if let Some((_, user, _)) = crate::pages::friends::signed(r) {
            r.owned.things.remove(&(user, r.owned.shelf));
            shelf_page(r, cx);
        }
        cx.notify();
    }));
    let head = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(T_FIG)).font_weight(FontWeight::SEMIBOLD).child(root.tr("inv.title")))
                .child(div().text_size(px(T_M)).text_color(c(MUTED)).truncate().child(root.tr(if o.shelf == 0 { "own.sub" } else { "inv.sub" }))),
        )
        .child(refresh);
    // The shelves: the private servers (every account's), then the things of the account whose tab is shown.
    let keys: Vec<&'static str> = std::iter::once("own.title").chain(shelves().into_iter().map(|s| s.0)).collect();
    let widths: Vec<f32> = keys.iter().map(|k| text_w(cx, &root.tr(k), T_M, true)).collect();
    let (pad, line_w) = shelf_lines(&widths, inner);
    let shelves = div().relative().max_w(px(line_w)).flex().flex_wrap().gap_x(px(SHELF_GAP)).gap_y(px(6.)).child(flow_from("inv-shelves")).children(keys.into_iter().enumerate().map(|(i, key)| {
        chip(("inv-shelf", i), o.shelf == i).px(px(pad)).child(root.tr(key)).on_click(cx.listener(move |r, _, _, cx| {
            r.owned.shelf = i;
            cx.notify();
        }))
    })).child(flow_to());
    let body = if root.accounts().is_empty() {
        div().h(px(360.)).flex().flex_col().child(crate::pages::friends::need_account(root, "inv-add-acc", "inv.noAccount", "bookmark", cx)).into_any_element()
    } else if o.shelf == 0 { servers(root, inner, cx) } else { things(root, inner, cx) };
    let content = div().w_full().px(px(PAGE_X)).pb(px(28.)).flex().flex_col().gap(px(18.)).child(head).child(shelves).child(body);
    div().id("owned").relative().size_full().rounded(px(R_PANEL)).bg(c(PANEL)).overflow_hidden().flex().flex_col().child(top).child(crate::scrolled::body("owned-body", content))
}

/// The account shown puts on a bundle it owns, every piece of it.
fn wear_bundle(r: &mut Root, bundle: i64, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = crate::pages::friends::signed(r) else { return };
    if r.owned.wearing.is_some() {
        return;
    }
    r.owned.wearing = Some(bundle);
    cx.notify();
    let rx = roblox::run(move || roblox::put_on_bundle(&cookie, user, bundle));
    reply(rx, cx, move |r, done, cx| {
        r.owned.wearing = None;
        r.toast = Some(match done {
            Ok(()) => (r.tr("inv.wearDone"), "ok".into()),
            Err(why) if why == "!notWearable" => (r.tr("inv.wearNot"), "bad".into()),
            Err(why) => (r.i18n.tv("rs.failed", &[("why", &why)]), "bad".into()),
        });
        cx.notify();
    });
}

/// A shelf of the account whose tab is shown: its things as tiles, and More while Roblox has another page.
fn things(root: &Root, inner: f32, cx: &mut Context<Root>) -> AnyElement {
    let o = &root.owned;
    let Some((_, user, _)) = crate::pages::friends::signed(root) else {
        return if crate::pages::friends::nobody(root) {
            div().h(px(360.)).flex().flex_col().child(crate::pages::friends::need_account(root, "inv-add-acc", "inv.noAccount", "bookmark", cx)).into_any_element()
        } else {
            waiting(inner)
        };
    };
    let Some(have) = o.things.get(&(user, o.shelf)) else { return waiting(inner) };
    if have.list.is_empty() {
        return match (&have.failed, have.reading) {
            (Some(why), _) => games::nothing("alert", root.i18n.tv("own.failed", &[("why", why)]), None).into_any_element(),
            (None, true) => waiting(inner),
            (None, false) => games::nothing("bookmark", root.tr("inv.empty"), None).into_any_element(),
        };
    }
    let kind = page_kind(o.shelf);
    let (_, w) = grid_fit(inner, 124., GRID_GAP);
    let side = w - 18.;
    let tiles: Vec<AnyElement> = have
        .list
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let pic = (!t.pic.is_empty()).then(|| crate::images::pic_pair(&t.pic, side, side, cx)).flatten();
            let id = t.id;
            // (Over a theme's picture its name has the game tiles' backing, as the Marketplace's tiles have.)
            let caption = GameCaption::new();
            caption
                .tile(("inv-thing", i), w, 0.)
                .w(px(w))
                .rounded(px(R_L))
                .flex()
                .flex_col()
                .gap(px(6.))
                .cursor_pointer()
                .child(div().w(px(w)).h(px(w)).rounded(px(R_L)).bg(c(RAISED)).border_1().border_color(c(LINE)).flex().items_center().justify_center().map(|d| match pic {
                    Some((src, key)) => d.child(fade_in(img(src).size(px(side)).object_fit(ObjectFit::Contain), &key)),
                    None => d.child(icon("image", 20., c(DIM))),
                }))
                .child(div().px(px(caption.inset)).when(caption.ground.is_some() && kind != "bundle", |d| d.pb(px(8.))).text_size(px(T_S)).line_height(px(16.)).text_color(c(TEXT_2)).line_clamp(2).child(t.name.clone()))
                // A bundle is worn whole from here, as Roblox's avatar editor does.
                .when(kind == "bundle", |d| {
                    d.child(div().px(px(caption.inset)).when(caption.ground.is_some(), |d| d.pb(px(8.))).child(
                        Button::new(("inv-wear", i), root.tr("inv.wear")).small().quiet().disabled(o.wearing.is_some()).on_click(cx.listener(move |r, _, _, cx| {
                            cx.stop_propagation();
                            wear_bundle(r, id, cx);
                        })),
                    ))
                })
                .on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenRobloxPage { kind: kind.to_string(), id: id.to_string() })))
                .into_any_element()
        })
        .collect();
    let more = (!have.next.is_empty()).then(|| {
        div().flex().justify_center().child(Button::new("inv-more", root.tr(if have.reading { "inv.reading" } else { "mods.more" })).disabled(have.reading).on_click(cx.listener(|r, _, _, cx| {
            shelf_page(r, cx);
            cx.notify();
        })))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(grid(GRID_GAP).children(tiles))
        .children(have.failed.as_ref().map(|why| div().text_size(px(T_S)).text_color(c(WARN)).child(root.i18n.tv("own.failed", &[("why", why)]))))
        .children(more)
        .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("inv.onRoblox")))
        .into_any_element()
}

/// The private servers of every account: what they come to, then each game with its servers.
fn servers(root: &Root, inner: f32, cx: &mut Context<Root>) -> AnyElement {
    let o = &root.owned;
    let all: Vec<OwnedServerRow> = match &o.got {
        Some(Ok(v)) => v.servers.clone(),
        _ => Vec::new(),
    };
    let (asked, failed) = match &o.got {
        Some(Ok(v)) => (v.asked, v.failed),
        _ => (0, 0),
    };
    let running: Vec<&OwnedServerRow> = all.iter().filter(|x| x.active).collect();
    let ended: Vec<&OwnedServerRow> = all.iter().filter(|x| !x.active).collect();
    let shown: &Vec<&OwnedServerRow> = if o.ended { &ended } else { &running };
    let half = |id: &'static str, key: &str, count: usize, which: bool| {
        segment(id, o.ended == which).h(px(H_S)).px(px(12.)).gap(px(7.)).child(root.tr(key)).child(div().font_features(tnum()).opacity(0.6).child(count.to_string())).on_click(cx.listener(move |r, _, _, cx| {
            r.owned.ended = which;
            cx.notify();
        }))
    };
    let halves = (!all.is_empty()).then(|| div().relative().flex().flex_none().p(px(3.)).gap(px(2.)).rounded(px(R_M)).bg(c(INSET)).border_1().border_color(c(LINE)).child(flow_from("own-halves")).child(half("own-on", "own.running", running.len(), false)).child(half("own-off", "own.ended", ended.len(), true)).child(flow_to()));
    // What they come to: how many renew, what that costs a month, and the next one due.
    let renewing: Vec<&&OwnedServerRow> = running.iter().filter(|x| x.renews && x.price > 0).collect();
    let monthly: i64 = renewing.iter().map(|x| x.price).sum();
    let next = renewing.iter().filter(|x| !x.expires.as_str().is_empty()).min_by_key(|x| x.expires.as_str().to_string());
    let soon = running.iter().filter(|x| !x.renews && days_to(x.expires.as_str()).is_some_and(|d| (0..=7).contains(&d))).count();
    let summary = if o.ended {
        Some(figure("history", MUTED, root.tr("own.ended"), div().font_features(tnum()).child(thousands(ended.len() as i64))))
    } else if running.is_empty() {
        None
    } else {
        Some(div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(40.))
            .gap_y(px(14.))
            .child(figure("server", ONLINE, root.tr("own.f.servers"), {
                let mut line = div().flex().items_center().gap(px(8.)).child(root.i18n.tn("own.nRunning", running.len() as i64, &[]));
                if !renewing.is_empty() {
                    line = line.child(crate::kit::sep()).child(root.i18n.tn("own.nRenew", renewing.len() as i64, &[]));
                }
                if soon > 0 {
                    line = line.child(crate::kit::sep()).child(div().text_color(c(WARN)).child(root.i18n.tn("own.nSoon", soon as i64, &[])));
                }
                line
            }))
            .child(figure("robux", WARN, root.tr("own.f.month"), div().font_features(tnum()).child(thousands(monthly))))
            .when_some(next, |d, x| d.child(figure("calendar", OK, root.tr("own.f.next"), div().flex().items_center().gap(px(8.)).child(day(x.expires.as_str())).child(div().text_color(c(MUTED)).font_weight(FontWeight::NORMAL).child(x.game.as_str().to_string()))))))
    };
    let bar = (!all.is_empty()).then(|| surface().px(px(16.)).py(px(12.)).flex().flex_wrap().items_center().justify_between().gap(px(12.))
        .children(summary).children(halves));

    let body: AnyElement = match &o.got {
        // (Its servers' blocks breathing in their place, as the other lists still on their way: the lone words stood
        // on the bare picture over a theme's sun.)
        None => crate::kit::waiting_rows(2, inner, 150., GRID_GAP),
        Some(Err(why)) => games::nothing("alert", root.i18n.tv("own.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]), None).into_any_element(),
        Some(Ok(_)) if asked == 0 => div().h(px(300.)).flex().flex_col().child(crate::pages::friends::need_account(root, "own-add-acc", "own.noAccount", "key", cx)).into_any_element(),
        Some(Ok(_)) if all.is_empty() => games::nothing("key", root.tr("own.none"), None).into_any_element(),
        Some(Ok(_)) if shown.is_empty() => games::nothing("key", root.tr(if o.ended { "own.noneEnded" } else { "own.noneRunning" }), None).into_any_element(),
        Some(Ok(_)) => {
            // Under each game, its servers, one block a game wherever they stand in the list.
            let mut groups: Vec<(i64, Vec<&OwnedServerRow>)> = Vec::new();
            for x in shown.iter().copied() {
                let u = x.universe_id;
                match groups.iter_mut().find(|g| g.0 == u) {
                    Some((_, rows)) => rows.push(x),
                    None => groups.push((u, vec![x])),
                }
            }
            let (cols, _) = grid_fit(inner, 370., GRID_GAP);
            let cols = cols.min(3).min(groups.len()).max(1);
            let card_w = ((inner - GRID_GAP * (cols - 1) as f32) / cols as f32).floor();
            let mut i = 0;
            let mut columns: Vec<(usize, Vec<AnyElement>)> = (0..cols).map(|_| (0, Vec::new())).collect();
            for (universe, rows) in groups {
                    let first = rows[0];
                    let (place, game) = (first.place_id, first.game.as_str().to_string());
                    let pic = o.icons.get(&universe).filter(|u| !u.is_empty()).and_then(|u| crate::images::pic_sq(u, 44., cx));
                    let (g2, count) = (game.clone(), rows.len());
                    let top = hot(("own-game", universe as usize))
                        .w_full()
                        .p(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .rounded(px(R_M))
                        .cursor_pointer()
                        .tones(ca(WHITE, 0.), ca(WHITE, 0.05))
                        .child(div().size(px(44.)).flex_none().rounded(px(R_S)).overflow_hidden().bg(c(RAISED_2)).flex().items_center().justify_center().map(|d| match pic {
                            Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Cover)),
                            None => d.child(icon("gamepad", 18., c(DIM))),
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).truncate().child(if game.is_empty() { format!("#{place}") } else { game }))
                                .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.i18n.tn("own.nServers", count as i64, &[]))),
                        )
                        .child(icon("chevronRight", 14., c(MUTED)))
                        .on_click(cx.listener(move |r, _, _, cx| {
                            games::open_place(r, place, &g2);
                            r.games.tab = games::Tab::Servers;
                            cx.notify();
                        }));
                    // Its servers, a line each, all one height but the one opened: only the lines in view are made
                    // (crate::near) while none is open.
                    let base = i;
                    i += count;
                    let opened = rows.iter().any(|x| o.edit.as_ref().is_some_and(|e| e.id == x.id && e.account == x.account_id.as_str()));
                    let key = crate::near::sig((universe, count, rows.first().map(|x| x.id)));
                    let from = if opened { usize::MAX } else { crate::near::ROWS_FROM };
                    let lines = crate::near::measured_in(Some(&crate::scrolled::handle("owned-body")), from, crate::near::named("own-ps:", &universe.to_string()), count, key, 57., 0., |k| {
                        let x = rows[k];
                        let i = base + k + 1;
                        let (price, renews, expires) = (x.price, x.renews, x.expires.as_str());
                        let left = days_to(expires);
                        let cost = if price > 0 {
                            div().flex().flex_none().items_center().gap(px(4.)).font_features(tnum()).text_color(c(TEXT)).child(icon("robux", 12., c(TEXT))).child(thousands(price)).child(div().text_color(c(MUTED)).child(root.tr("own.aMonth")))
                        } else {
                            div().flex_none().text_color(c(OK)).child(root.tr("shop.free"))
                        };
                        // A free server's end Roblox writes a century ahead ("Ends 23 Nov 2120"): that's no end.
                        let endless = expires.is_empty() || left.is_some_and(|d| d > 365 * 20);
                        let (when, tone) = match (endless, x.active, renews) {
                            (true, _, _) => (root.tr("own.noEnd"), MUTED),
                            (_, false, _) => (root.i18n.tv("own.endedOn", &[("d", &day(expires))]), MUTED),
                            (_, true, true) => (root.i18n.tv("own.renewsOn", &[("d", &day(expires))]), MUTED),
                            (_, true, false) => (root.i18n.tv("own.endsOn", &[("d", &day(expires))]), if left.is_some_and(|d| d <= 7) { WARN } else { MUTED }),
                        };
                        let name = x.name.as_str();
                        let (sid, owner_app, shown_name) = (x.id, x.account_id.as_str().to_string(), name.to_string());
                        let open = o.edit.as_ref().filter(|e| e.id == sid && e.account == owner_app);
                        let line = div()
                            .id(("own-ps", i as usize))
                            .cursor_pointer()
                            .hover(|d| d.bg(ca(WHITE, 0.04)))
                            .when(open.is_some(), |d| d.bg(ca(WHITE, 0.04)))
                            .on_click(cx.listener(move |r, _, window, cx| open_edit(r, sid, owner_app.clone(), shown_name.clone(), window, cx)))
                            .w_full()
                            .px(px(12.))
                            .py(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .border_t_1()
                            .border_color(c(LINE))
                            .text_size(px(T_M))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(div().text_color(c(TEXT)).truncate().child(if name.is_empty() { format!("#{}", x.id) } else { name.to_string() }))
                                    .child(div().flex().items_center().gap(px(6.)).text_size(px(T_S)).text_color(c(MUTED)).child(icon("user", 11., c(MUTED))).child(div().min_w_0().truncate().child(x.account.as_str().to_string()))),
                            )
                            .child(div().flex().flex_col().flex_none().items_end().gap(px(2.)).child(cost).child(div().text_size(px(T_S)).text_color(c(tone)).child(when)))
                            .child(icon(if open.is_some() { "chevronUp" } else { "chevronDown" }, 14., c(MUTED)));
                        div().w_full().flex().flex_col().child(line).children(open.map(|e| edit_panel(root, e, cx))).into_any_element()
                    });
                    let col = columns.iter_mut().min_by_key(|(height, _)| *height).expect("one column");
                    col.0 += count + 1;
                    col.1.push(surface().w_full().p(px(4.)).flex().flex_col().child(top)
                        .child(lines).into_any_element());
            }
            div().flex().items_start().gap(px(GRID_GAP)).children(columns.into_iter().map(|(_, cards)| {
                div().w(px(card_w)).flex_none().flex().flex_col().gap(px(GRID_GAP)).children(cards)
            })).into_any_element()
        }
    };
    let missed = (failed > 0).then(|| div().text_size(px(T_S)).text_color(c(WARN)).child(root.i18n.tv("own.missed", &[("n", &failed.to_string()), ("of", &asked.to_string())])));
    div().flex().flex_col().gap(px(18.)).children(bar).children(missed).child(body).when(!shown.is_empty(), |d| d.child(div().text_size(px(T_S)).text_color(crate::scene::bare_words(c(MUTED), cx)).child(root.tr("own.onRoblox")))).into_any_element()
}
