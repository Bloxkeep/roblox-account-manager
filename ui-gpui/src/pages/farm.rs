// Statistics › Game stats: the numbers each account's own script sends from inside its game (game_stats.rs), as a
// dashboard laid out after three references the owner picked together: 21st.dev's KPI Card Row (a card per total,
// its change and an area chart with the period before as a dashed line), Leads Data Table (a row per account, its
// face, a state pill, figures and a trend line) and Spark Table (every row's trend line shares one crosshair: moving
// along any of them shows every account's value at that moment).
use std::cell::{Cell, RefCell};
use std::time::Duration;

use gpui_kit::{prelude::*, *};
use serde_json::Value;

use crate::game_stats::{self, Account, Kind, automatic};
use crate::pages::accounts as acc;
use crate::{images, kit::*, shell::Root, theme::*};

/// The spans offered (seconds) and their words.
const SPANS: [(i64, &str); 3] = [(86_400, "gs.d1"), (7 * 86_400, "gs.d7"), (30 * 86_400, "gs.d30")];
/// An account still in its game but quiet this long: its script stopped (the game closed it, the executor did).
const SILENT: i64 = 180;
/// Rows a page.
const ROWS: usize = 24;
/// Points along a row's trend line and a card's chart.
const LINE_N: usize = 72;
const CARD_N: usize = 60;

thread_local! {
    static SPAN: Cell<usize> = const { Cell::new(0) };
    /// The game shown (its key), when there are several.
    static GAME: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The stat whose trend line the rows show (and that they are sorted by).
    static PICK: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The moment under the mouse along the trend lines: 0 the span's start, 1 now.
    static HOVER: Cell<Option<f32>> = const { Cell::new(None) };
    /// Where the trend column was drawn (left, width): every row's is the same.
    static AREA: Cell<(f32, f32)> = const { Cell::new((0., 0.)) };
    static PAGE: Cell<usize> = const { Cell::new(0) };
    /// The game's numbers (0) or what its accounts carry (1).
    static TAB: Cell<usize> = const { Cell::new(0) };
    /// Whose bag is shown (Roblox user id; 0 the first).
    static BAG_USER: Cell<i64> = const { Cell::new(0) };
    /// The bag's page.
    static BAG_PAGE: Cell<usize> = const { Cell::new(0) };
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    #[cfg(feature = "shot")]
    static SEEDED: Cell<bool> = const { Cell::new(false) };
}

fn user_of(a: &Value) -> i64 {
    match a.get("userId") {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(t)) => t.parse().unwrap_or(0),
        _ => 0,
    }
}

/// A figure in a small place: 12,500 then 125K, 3.4M.
fn short(v: f64) -> String {
    let a = v.abs();
    let l = crate::lang::cur();
    if a < 100_000. && v.fract() == 0. {
        return thousands(v as i64);
    }
    l.decimal(&game_stats::number::compact(v))
}

fn signed(v: f64) -> String {
    if v > 0. { format!("+{}", short(v)) } else { short(v) }
}

/// A rate measured per hour, in the game's own time: "+7.8B/s".
fn rate_words(root: &Root, per: game_stats::Per, per_hour: f64) -> String {
    let (v, key) = match per {
        game_stats::Per::Sec => (per_hour / 3600., "gs.perSec"),
        game_stats::Per::Min => (per_hour / 60., "gs.perMin"),
        game_stats::Per::Hour => (per_hour, "gs.perHour"),
    };
    root.i18n.tv(key, &[("n", &signed(v))])
}

/// A moment as the crosshair names it: 14:05, or with its day over a week or a month.
fn moment(t: i64, span: i64) -> String {
    let local = t + crate::time::utc_offset_secs();
    let hm = format!("{:02}:{:02}", local.div_euclid(3600).rem_euclid(24), local.div_euclid(60).rem_euclid(60));
    if span <= 86_400 {
        return hm;
    }
    let (_, m, d) = crate::time::civil(local.div_euclid(86_400));
    format!("{d}/{m} {hm}")
}

/// A game's key, its words and its picture: the place the script sent (named from an account of the vault playing
/// it), else the game's name it sent.
struct Game {
    key: String,
    name: String,
    icon: Option<String>,
    accounts: usize,
    /// Not tracked (game_stats::set_tracked).
    muted: bool,
}

fn games(root: &Root, store: &game_stats::Store) -> Vec<Game> {
    let mut out: Vec<Game> = Vec::new();
    for (key, accounts) in &store.games {
        // (The account heard from last names the game.)
        let Some(a) = accounts.values().max_by_key(|a| a.at) else { continue };
        let ours = (a.place > 0).then(|| root.accounts().iter().find(|x| acc::game_place(x) == Some(a.place))).flatten();
        let name = ours
            .and_then(acc::game_name)
            .or_else(|| (!a.game.is_empty()).then(|| a.game.clone()))
            .unwrap_or_else(|| if a.place > 0 { root.i18n.tv("gs.place", &[("id", &a.place.to_string())]) } else { root.tr("gs.someGame") });
        out.push(Game { key: key.clone(), name, icon: ours.and_then(acc::game_icon).or_else(|| (!a.icon.is_empty()).then(|| a.icon.clone())), accounts: accounts.len(), muted: store.muted.contains(key) });
    }
    out
}

/// The stats of a game's accounts, each name once, in the order they first came.
fn stat_names(rows: &[(i64, &Account)]) -> Vec<(String, Kind)> {
    let mut out: Vec<(String, Kind)> = Vec::new();
    for (_, a) in rows {
        for s in &a.stats {
            if !out.iter().any(|(n, _)| *n == s.name) {
                out.push((s.name.clone(), s.kind));
            }
        }
    }
    out
}

/// A stat over the accounts, at `n` moments from `from` to `to`: summed (the most for progress); None where no
/// account had a number yet.
fn total_line(rows: &[(i64, &Account)], name: &str, kind: Kind, from: i64, to: i64, n: usize) -> Vec<Option<f64>> {
    let line = sum_line(rows, name, kind, from, to, n);
    if kind != Kind::Progress {
        return line;
    }
    // Progress starts again each match (a wave, a round): its card draws the best reached so far.
    let mut best: Option<f64> = None;
    line.into_iter()
        .map(|v| {
            if let Some(v) = v {
                best = Some(best.map_or(v, |b| b.max(v)));
            }
            best
        })
        .collect()
}

fn sum_line(rows: &[(i64, &Account)], name: &str, kind: Kind, from: i64, to: i64, n: usize) -> Vec<Option<f64>> {
    (0..n)
        .map(|i| {
            let t = from + (to - from) * i as i64 / (n as i64 - 1).max(1);
            let vals: Vec<f64> = rows.iter().filter_map(|(_, a)| a.stat(name)?.at(t)).collect();
            if vals.is_empty() {
                None
            } else if kind == Kind::Progress {
                Some(vals.iter().cloned().fold(f64::MIN, f64::max))
            } else {
                Some(vals.iter().sum())
            }
        })
        .collect()
}

fn total_now(rows: &[(i64, &Account)], name: &str, kind: Kind) -> Option<f64> {
    let vals: Vec<f64> = rows.iter().filter_map(|(_, a)| a.stat(name).filter(|s| s.numeric()).map(|s| s.value)).collect();
    if vals.is_empty() {
        None
    } else if kind == Kind::Progress {
        Some(vals.iter().cloned().fold(f64::MIN, f64::max))
    } else {
        Some(vals.iter().sum())
    }
}

/// Redraws the page while it is shown: when numbers come in, and every 15 s for the "updated … ago" words.
fn watch(cx: &mut Context<Root>) {
    if WATCHING.with(Cell::get) {
        return;
    }
    WATCHING.with(|w| w.set(true));
    cx.spawn(async move |this, cx| {
        let mut seen = 0u64;
        let mut collector = (automatic::status(), automatic::seen());
        let mut ticks = 0u32;
        loop {
            let shown = this.update(cx, |r, _| r.page == crate::pages::Page::Farm && !r.locked());
            if !matches!(shown, Ok(true)) {
                WATCHING.with(|w| w.set(false));
                return;
            }
            let v = game_stats::version();
            let next_collector = (automatic::status(), automatic::seen());
            ticks += 1;
            if v != seen || next_collector != collector || ticks % 15 == 0 {
                seen = v;
                collector = next_collector;
                let _ = this.update(cx, |_, cx| cx.notify());
            }
            cx.background_executor().timer(Duration::from_secs(1)).await;
        }
    })
    .detach();
}

fn copy_script(r: &mut Root, cx: &mut Context<Root>) {
    cx.write_to_clipboard(ClipboardItem::new_string(game_stats::script()));
    let words = r.tr("gs.copied");
    r.ok(words);
    cx.notify();
}

fn tracking_controls(root: &Root, cx: &mut Context<Root>) -> Div {
    use automatic::Status;
    let running = automatic::status() == Status::Running;
    let track = if running {
        Button::new("gs-track", root.tr("gs.stopTracking")).icon("stop")
    } else {
        Button::new("gs-track", root.tr("gs.startTracking")).icon("play").primary()
    };
    div().flex().flex_wrap().justify_center().items_center().gap(px(8.))
        .child(track.on_click(cx.listener(move |r, _, _, cx| {
            let result = automatic::turn(!running);
            if let Err(error) = result {
                let key = match error {
                    automatic::Error::Missing => "gs.collectorMissing",
                    automatic::Error::Launch => "gs.collectorLaunchFailed",
                    automatic::Error::Stop => "gs.collectorStopFailed",
                };
                r.say(r.tr(key), "bad");
            }
            cx.notify();
        })))
        .child(Button::new("gs-copy", root.tr("gs.copy")).icon("copy")
            .on_click(cx.listener(|r, _, _, cx| copy_script(r, cx))))
        .children(running.then(|| collector_state(root)))
}

/// What tracking is doing, from what the collector last said: looking for Roblox, receiving, nothing new for a
/// while, or not able to read a game (its reason in the tip). "Receiving" only once a report was taken.
fn collector_state(root: &Root) -> AnyElement {
    let now = crate::time::now_secs();
    let seen = automatic::seen();
    let fresh = seen.iter().filter(|s| s.sent_at.is_some_and(|t| now - t <= 90)).count();
    let last = seen.iter().filter_map(|s| s.sent_at).max();
    let failing = seen.iter().find(|s| s.error.is_some() && !s.sent_at.is_some_and(|t| now - t <= 90));
    let (words, tone) = if fresh > 0 {
        (root.i18n.tv("gs.receiving", &[("n", &fresh.to_string())]), OK)
    } else if let Some(t) = last {
        (root.i18n.tv("gs.noNewSince", &[("t", &crate::time::ago(now - t, &root.i18n))]), WARN)
    } else if failing.is_some() {
        (root.tr("gs.cantRead"), WARN)
    } else if !seen.is_empty() {
        // (Roblox found; its game being read for the first time.)
        (root.tr("gs.readingGame"), MUTED)
    } else {
        (root.tr("gs.lookingRoblox"), MUTED)
    };
    let pill = tint_pill(words, tone);
    match failing.and_then(|s| s.error.clone()) {
        Some(why) => div().id("gs-collector").child(pill).tooltip(move |_, cx| cx.new(|_| Tip(why.clone().into())).into()).into_any_element(),
        None => pill.into_any_element(),
    }
}

thread_local! {
    static SCROLL: ScrollHandle = ScrollHandle::new();
}

/// The place on the rail: its title and what it holds over the dashboard, which scrolls (Statistics' frame).
pub fn page(root: &Root, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let side = PAGE_X;
    let header = div()
        .flex_none()
        .px(px(side))
        .pt(px(22.))
        .pb(px(16.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(div().text_size(px(T_TITLE)).line_height(px(38.)).font_weight(FontWeight::BOLD).child(root.tr("gs.title")))
        .child(div().truncate().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gs.note")));
    let scroll = SCROLL.with(Clone::clone);
    let body = view(root, width - 2. * side, cx);
    div()
        .id("farm")
        .size_full()
        .rounded(px(R_PANEL))
        .bg(c(PANEL))
        .overflow_hidden()
        .relative()
        .flex()
        .flex_col()
        .child(header)
        .child(crate::scrolled::with_bar("farm-body", &scroll, div().id("farm-body").size_full().overflow_y_scroll().track_scroll(&scroll).child(div().px(px(side)).pt(px(4.)).pb(px(32.)).child(body))))
        .into_any_element()
}

pub fn view(root: &Root, w: f32, cx: &mut Context<Root>) -> AnyElement {
    let this = cx.entity().downgrade();
    cx.defer(move |cx| {
        let _ = this.update(cx, |_, cx| watch(cx));
    });
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_FARM").is_ok() && !SEEDED.with(Cell::get) {
        let users: Vec<(i64, String)> = root.accounts().iter().filter(|a| user_of(a) > 0).take(8).map(|a| (user_of(a), acc::label(a))).collect();
        // (The accounts come a moment after the first frame.)
        if !users.is_empty() {
            SEEDED.with(|x| x.set(true));
            let place = root.accounts().iter().find_map(acc::game_place).unwrap_or(0);
            game_stats::seed_demo(&users, place);
            game_stats::setup::seed_demo(if place > 0 { place } else { 1 });
            let ids: Vec<i64> = users.iter().map(|(u, _)| *u).collect();
            game_stats::items::seed_demo(&game_stats::game_key(place, ""), &ids);
            if std::env::var("BLOXKEEP_SHOT_BAG").is_ok() {
                TAB.with(|t| t.set(1));
            }
        }
    }

    game_stats::with(|store| {
        use crate::pages::farm_hub::{self as hub, View};
        let games = games(root, store);
        let picked = GAME.with(|g| g.borrow().clone()).filter(|k| games.iter().any(|g| g.key == *k)).or_else(|| games.first().map(|g| g.key.clone()));
        let items: Vec<hub::Item> = games.iter().map(|g| hub::Item { key: g.key.clone(), name: g.name.clone(), icon: g.icon.clone(), accounts: g.accounts, muted: g.muted }).collect();
        let rail = hub::rail(root, &items, picked.as_deref(), |key: &str| {
            GAME.with(|x| *x.borrow_mut() = Some(key.to_owned()));
            PAGE.with(|p| p.set(0));
            BAG_USER.with(|u| u.set(0));
            BAG_PAGE.with(|p| p.set(0));
            HOVER.with(|h| h.set(None));
        }, cx);
        // Side by side when there's room; the column above the page on a narrow window.
        let side = w >= 860.;
        let main_w = if side { w - hub::RAIL_W - 28. } else { w };
        let main: AnyElement = match (hub::view(), picked.as_ref()) {
            (View::Hub, _) => hub::community(root, main_w, cx).into_any_element(),
            (_, None) => empty(root, cx).into_any_element(),
            (v, Some(picked)) => {
                let game = games.iter().find(|g| g.key == *picked).expect("picked is one of them");
                let place = store.games[picked].values().max_by_key(|a| a.at).map(|a| a.place).unwrap_or(0);
                if v == View::Edit && place > 0 {
                    hub::editor(root, place, &game.name, main_w, cx).into_any_element()
                } else {
                    stats_page(root, store, game, place, main_w, cx).into_any_element()
                }
            }
        };
        if side {
            div().flex().items_start().gap(px(28.)).child(rail).child(div().flex_1().min_w_0().child(main)).into_any_element()
        } else {
            div().flex().flex_col().gap(px(16.)).child(rail.w_full()).child(main).into_any_element()
        }
    })
}

/// A game's page: its picture and name with its setup's buttons, then its numbers.
fn stats_page(root: &Root, store: &game_stats::Store, game: &Game, place: i64, w: f32, cx: &mut Context<Root>) -> Div {
    let picked = game.key.clone();
    let rows: Vec<(i64, &Account)> = store.games[&picked].iter().map(|(u, a)| (*u, a)).collect();
    let names = stat_names(&rows);
    // Each stat's picture from the game (the script found it in the game's screens), by the stat's name.
    let ids: Vec<(String, i64)> = names.iter().filter_map(|(n, _)| Some((n.clone(), rows.iter().find_map(|(_, a)| a.stat(n).map(|s| s.icon).filter(|i| *i > 0))?))).collect();
    let urls = game_stats::icons(&ids.iter().map(|(_, i)| *i).collect::<Vec<_>>());
    let pics = Pics { urls: ids.into_iter().filter_map(|(n, i)| Some((n, urls.get(&i)?.clone()))).collect(), own: own_marks(&names) };
    let numeric: Vec<&(String, Kind)> = names.iter().filter(|(_, k)| *k != Kind::Text).collect();
    let trend = PICK.with(|p| p.borrow().clone())
        .filter(|p| numeric.iter().any(|(n, _)| n == p))
        .or_else(|| numeric.iter().find(|(_, k)| *k == Kind::Currency).or(numeric.first()).map(|(n, _)| n.clone()));
    let span_i = SPAN.with(Cell::get).min(SPANS.len() - 1);
    let span = SPANS[span_i].0;
    let now = crate::time::now_secs();
    // The time its rates are shown in: from its stats' names and what the collector saw on its screens.
    let seen = (place > 0).then(|| game_stats::setup::seen(place)).flatten();
    let fastest = numeric
        .iter()
        .filter(|(_, k)| *k == Kind::Currency)
        .map(|(n, _)| rows.iter().filter_map(|(_, a)| a.stat(n)?.per_hour(now)).sum::<f64>().abs())
        .fold(0., f64::max);
    let words = names.iter().map(|(n, _)| n.as_str()).chain(seen.iter().flat_map(|s| s.stats.iter().flat_map(|x| [x.text.as_str(), x.name.as_str()])));
    let per = game_stats::per_of(words, fastest);

    let muted = store.muted.contains(&picked);
    let bags = game_stats::items::bags(&picked);
    let mut page = div().flex().flex_col().gap(px(GRID_GAP)).child(game_head(root, game, place, cx));
    if !bags.is_empty() {
        let tab = TAB.with(Cell::get).min(1);
        let this = cx.entity().downgrade();
        page = page.child(div().flex().child(Segmented::new("gs-tab", tab.to_string()).item("0", root.tr("gs.tabStats")).item("1", root.tr("gs.tabBag")).on_select(move |v, _, cx| {
            TAB.with(|t| t.set(if v == "1" { 1 } else { 0 }));
            let _ = this.update(cx, |_, cx| cx.notify());
        })));
        if tab == 1 {
            return page.child(bag_view(root, &rows, &bags, w, cx));
        }
    }
    page = page.child(toolbar(root, &picked, span_i, muted, cx));
    if muted {
        page = page.child(div().text_size(px(T_S)).text_color(c(WARN)).child(root.tr("gs.notTrackedNote")));
    }
    if let Some(cards) = cards(root, &rows, &numeric, &pics, per, span, now, w, cx) {
        page = page.child(cards);
    }
    page.child(table(root, &rows, &names, &pics, trend.as_deref(), per, span, now, w, cx))
}

/// One kind of thing in a bag: how many, whether one is in the hands, its picture.
struct Pile<'a> {
    first: &'a game_stats::items::Thing,
    count: usize,
    held: bool,
}

/// What an account carries: its accounts to pick from, then its things as tiles (the Inventory's tiles), the same
/// things as one tile with their count, the ones in its hands first.
fn bag_view(root: &Root, rows: &[(i64, &Account)], bags: &std::collections::BTreeMap<i64, game_stats::items::Bag>, w: f32, cx: &mut Context<Root>) -> Div {
    let users: Vec<i64> = bags.keys().copied().collect();
    let user = Some(BAG_USER.with(Cell::get)).filter(|u| bags.contains_key(u)).unwrap_or(users[0]);
    let name_of = |u: i64| rows.iter().find(|(id, _)| *id == u).map(|(_, a)| a.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| u.to_string());
    let bag = &bags[&user];
    let mut piles: Vec<Pile> = Vec::new();
    for t in &bag.things {
        match piles.iter_mut().find(|p| p.first.name == t.name) {
            Some(p) => {
                p.count += 1;
                p.held |= t.equipped;
            }
            None => piles.push(Pile { first: t, count: 1, held: t.equipped }),
        }
    }
    piles.sort_by(|a, b| b.held.cmp(&a.held).then(b.count.cmp(&a.count)).then_with(|| a.first.name.cmp(&b.first.name)));
    let urls = game_stats::icons(&piles.iter().map(|p| p.first.icon).filter(|i| *i > 0).collect::<Vec<_>>());

    let mut out = div().flex().flex_col().gap(px(16.));
    if users.len() > 1 {
        out = out.child(div().flex().flex_wrap().gap(px(6.)).children(users.iter().enumerate().map(|(i, u)| {
            let u = *u;
            chip(("gs-bag-user", i), u == user).child(name_of(u)).on_click(cx.listener(move |_, _, _, cx| {
                BAG_USER.with(|b| b.set(u));
                BAG_PAGE.with(|p| p.set(0));
                cx.notify();
            }))
        })));
    }
    let now = crate::time::now_secs();
    out = out.child(
        div()
            .text_size(px(T_S))
            .text_color(c(MUTED))
            .child(root.i18n.tv("gs.bagSummary", &[("n", &crate::kit::thousands(bag.things.len() as i64)), ("k", &piles.len().to_string()), ("t", &crate::time::ago(now - bag.at, &root.i18n))])),
    );
    let per = 48;
    let page = BAG_PAGE.with(Cell::get).min(piles.len().saturating_sub(1) / per);
    let (_, tile_w) = grid_fit(w, 124., GRID_GAP);
    let side = tile_w - 18.;
    let tiles: Vec<AnyElement> = piles
        .iter()
        .skip(page * per)
        .take(per)
        .enumerate()
        .map(|(i, p)| {
            let pic = urls.get(&p.first.icon).and_then(|u| images::pic_pair(u, side, side, cx));
            let mut sub: Vec<AnyElement> = Vec::new();
            if p.count > 1 {
                sub.push(div().font_features(tnum()).child(format!("×{}", crate::kit::thousands(p.count as i64))).into_any_element());
            }
            if p.held {
                sub.push(div().text_color(c(OK)).child(root.tr("gs.inHand")).into_any_element());
            }
            div()
                .id(("gs-bag-thing", i))
                .w(px(tile_w))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().w(px(tile_w)).h(px(tile_w)).rounded(px(R_L)).bg(c(RAISED)).border_1().border_color(c(LINE)).flex().items_center().justify_center().map(|d| match pic {
                    Some((src, key)) => d.child(fade_in(img(src).size(px(side)).object_fit(ObjectFit::Contain), &key)),
                    None => d.child(icon("image", 20., c(DIM))),
                }))
                .child(div().text_size(px(T_S)).line_height(px(16.)).text_color(c(TEXT_2)).line_clamp(2).child(p.first.name.clone()))
                .when(!sub.is_empty(), |d| d.child(div().flex().gap(px(10.)).text_size(px(T_S)).text_color(c(MUTED)).children(sub)))
                .into_any_element()
        })
        .collect();
    out = out.child(grid(GRID_GAP).children(tiles));
    let pages = crate::pages::pager(root, "gs-bag-pages", page, per, piles.len(), false, false, |_, p, cx| {
        BAG_PAGE.with(|b| b.set(p));
        cx.notify();
    }, cx);
    out.children(pages)
}

/// The game's picture and name, its accounts, and its setup's buttons (a game the collector reads, by its place).
fn game_head(root: &Root, g: &Game, place: i64, cx: &mut Context<Root>) -> Div {
    let pic = g.icon.as_deref().and_then(|u| images::pic_sq(u, 44., cx));
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(14.))
        .child(match pic {
            Some(p) => img(p).size(px(44.)).flex_none().rounded(px(R_M)).object_fit(ObjectFit::Cover).into_any_element(),
            None => mark_chip("trendUp", FACE, 44.).into_any_element(),
        })
        .child(
            div()
                .flex_1()
                .min_w(px(180.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().truncate().text_size(px(T_SEC)).font_weight(FontWeight::BOLD).child(g.name.clone()))
                .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.i18n.tv("gs.accountsN", &[("n", &g.accounts.to_string())]))),
        )
        .when(place > 0, |d| d.child(crate::pages::farm_hub::game_buttons(root, cx)))
}

fn empty(root: &Root, cx: &mut Context<Root>) -> Div {
    let (title, text) = match automatic::status() {
        automatic::Status::Running => ("gs.waitingTitle", "gs.waitingText"),
        automatic::Status::Stopped | automatic::Status::Exited => ("gs.emptyTitle", "gs.emptyText"),
    };
    div()
        .pt(px(72.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .child(div().mb(px(6.)).child(mark_chip("trendUp", FACE, 48.)))
        .child(div().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).child(root.tr(title)))
        .child(div().max_w(px(460.)).text_size(px(T_M)).line_height(px(19.)).text_color(c(MUTED)).text_center().child(root.tr(text)))
        .child(div().mt(px(10.)).child(tracking_controls(root, cx)))
        .when(automatic::status() == automatic::Status::Exited, |d| d.child(
            div().text_size(px(T_S)).text_color(c(WARN)).child(root.tr("gs.collectorExited"))
        ))
}

fn toolbar(root: &Root, picked: &str, span_i: usize, muted: bool, cx: &mut Context<Root>) -> Div {
    let spans = SPANS.iter().enumerate().fold(Segmented::new("gs-span", span_i.to_string()), |seg, (i, (_, key))| seg.item(i.to_string(), root.tr(key))).on_select({
        let this = cx.entity().downgrade();
        move |v, _, cx| {
            let i: usize = v.parse().unwrap_or(0);
            SPAN.with(|s| s.set(i));
            HOVER.with(|h| h.set(None));
            let _ = this.update(cx, |_, cx| cx.notify());
        }
    });
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .child(
            div().flex().items_center().gap(px(8.)).text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("gs.trackGame")).child(Switch::new("gs-track-game", !muted).on_toggle({
                let key = picked.to_owned();
                let this = cx.entity().downgrade();
                move |on, _, cx| {
                    game_stats::set_tracked(&key, *on);
                    let _ = this.update(cx, |_, cx| cx.notify());
                }
            })),
        )
        .child(spans)
        .child(div().flex_1())
        .child(tracking_controls(root, cx))
}

// ───────────────────────── the cards (KPI Card Row) ─────────────────────────

/// Each stat's mark, by its name: the game's own picture (its address, found by the script or the collector in the
/// game's screens), else Bloxkeep's icon and colour for what the name says.
struct Pics {
    urls: std::collections::HashMap<String, String>,
    own: std::collections::HashMap<String, (&'static str, u32)>,
}

/// Two more colours for stats' marks, beside the theme's.
const VIOLET: u32 = 0xa98bff;
const TEAL: u32 = 0x45cfd6;

/// The icon and colour a stat's name calls for, checked in this order: "Money/s" is a rate before it is money.
const CALLS: [(&[&str], &str, u32); 15] = [
    (&["/s", "/sec", "persec", "persecond", "/min", "permin", "/h", "perhour", "income", "rate", "cps"], "trendUp", OK),
    (&["money", "cash", "coin", "gold", "dollar", "buck", "credit", "robux", "$", "token"], "coins", FACE),
    (&["gem", "diamond", "crystal", "pearl", "jewel", "shard", "ruby", "emerald", "sapphire"], "gem", TEAL),
    (&["speed", "fast", "walk", "agility"], "zap", WARN),
    (&["wave", "stage", "round", "floor", "zone", "world", "area", "map", "island", "chapter"], "flag", ONLINE),
    (&["level", "lvl", "xp", "exp", "rank", "prestige", "star"], "star", FACE),
    (&["win", "trophy", "victor", "champion"], "trophy", FACE),
    (&["kill", "damage", "dmg", "attack", "slay", "sword", "defeat"], "sword", BAD),
    (&["health", "hp", "heart", "lives", "life"], "heart", BAD),
    (&["egg", "hatch", "pet"], "egg", VIOLET),
    (&["strength", "power", "muscle", "str"], "dumbbell", WARN),
    (&["rebirth", "reroll", "reset", "respawn", "reborn", "ascend"], "repeat", VIOLET),
    (&["time", "playtime", "minute", "hour", "day"], "clock", ONLINE),
    (&["gift", "reward", "crate", "chest", "box", "spin", "loot"], "gift", VIOLET),
    (&["key"], "key", WARN),
];
/// For a name that calls for none, or whose icon another stat on the page took: the next not taken.
const SPARE: [(&str, u32); 8] = [("gauge", ONLINE), ("activity", OK), ("layers", VIOLET), ("tag", TEAL), ("chip", WARN), ("bookmark", BAD), ("star", FACE), ("gift", VIOLET)];

/// The page's stats each with an icon no other stat on it has.
fn own_marks(names: &[(String, Kind)]) -> std::collections::HashMap<String, (&'static str, u32)> {
    let mut taken: Vec<&'static str> = Vec::new();
    let mut out = std::collections::HashMap::new();
    for (name, _) in names {
        let plain: String = name.to_lowercase().chars().filter(|c| !c.is_whitespace() && *c != '_' && *c != '-').collect();
        let called = CALLS.iter().find(|(words, _, _)| words.iter().any(|w| plain.contains(w))).map(|(_, i, t)| (*i, *t)).filter(|(i, _)| !taken.contains(i));
        let mark = called.or_else(|| SPARE.iter().copied().find(|(i, _)| !taken.contains(i))).unwrap_or(("gauge", MUTED));
        taken.push(mark.0);
        out.insert(name.clone(), mark);
    }
    out
}

/// A stat's mark: the game's own picture for it, else its icon on a ground of its colour (`chip`), or the icon alone.
fn stat_mark(pics: &Pics, name: &str, size: f32, chip: bool, cx: &mut Context<Root>) -> AnyElement {
    if let Some(p) = pics.urls.get(name).and_then(|u| images::pic_sq(u, size, cx)) {
        return img(p).size(px(size)).flex_none().object_fit(ObjectFit::Contain).into_any_element();
    }
    let (name, tone) = pics.own.get(name).copied().unwrap_or(("gauge", MUTED));
    if chip { mark_chip(name, tone, size).into_any_element() } else { icon2(name, size, c(TEXT_2), c(tone)).into_any_element() }
}

#[allow(clippy::too_many_arguments)]
fn cards(root: &Root, rows: &[(i64, &Account)], numeric: &[&(String, Kind)], pics: &Pics, per: game_stats::Per, span: i64, now: i64, w: f32, cx: &mut Context<Root>) -> Option<Div> {
    // Money first (what is farmed), then plain numbers, then progress; four at the most.
    let mut picked: Vec<&(String, Kind)> = Vec::new();
    for want in [Kind::Currency, Kind::Number, Kind::Progress] {
        picked.extend(numeric.iter().filter(|(_, k)| *k == want).copied());
    }
    let per_row = if w >= 1100. { 4 } else if w >= 760. { 3 } else { 2 };
    picked.truncate(per_row.max(2));
    if picked.is_empty() {
        return None;
    }
    let mut row = div().flex().gap(px(GRID_GAP));
    for (i, (name, kind)) in picked.into_iter().enumerate() {
        let now_line = total_line(rows, name, *kind, now - span, now, CARD_N);
        let before = total_line(rows, name, *kind, now - 2 * span, now - span, CARD_N);
        // (Progress: the best reached in the span, as its line draws it.)
        let value = if *kind == Kind::Progress { now_line.iter().rev().flatten().next().copied().unwrap_or(0.) } else { total_now(rows, name, *kind).unwrap_or(0.) };
        let start = now_line.iter().flatten().next().copied();
        let money = *kind == Kind::Currency;
        // Money is spent as it is farmed: earned and spent in the span say more than a change from its start.
        let flows = money.then(|| {
            rows.iter().filter_map(|(_, a)| a.stat(name)?.flows(now - span, now)).fold(None, |sum: Option<(f64, f64)>, (u, d)| {
                let (su, sd) = sum.unwrap_or_default();
                Some((su + u, sd + d))
            })
        }).flatten();
        let change = if money { None } else { start.filter(|s| s.abs() > 1e-9).map(|s| (value - s) / s.abs() * 100.) };
        let rate: Option<f64> = (*kind == Kind::Currency).then(|| rows.iter().filter_map(|(_, a)| a.stat(name)?.per_hour(now)).sum());
        let tone = match change {
            _ if money => if flows.is_some_and(|(u, _)| u > 0.) { OK } else { MUTED },
            Some(p) if p > 0.05 => OK,
            Some(p) if p < -0.05 => BAD,
            _ => MUTED,
        };
        // One sample so far (no change to show yet): said, rather than a line from nothing.
        let one = rows.iter().filter_map(|(_, a)| a.stat(name)).all(|s| s.points.len() <= 1);
        let sub = match (rate, start) {
            _ if one => root.tr("gs.oneSample"),
            (Some(r), _) => rate_words(root, per, r),
            (None, Some(s)) => root.i18n.tv("gs.since", &[("n", &short(s))]),
            _ => String::new(),
        };
        let label = if *kind == Kind::Progress { root.i18n.tv("gs.highest", &[("name", name)]) } else { name.clone() };
        let pct = change.map(|p| format!("{}{}%", if p > 0. { "+" } else { "" }, crate::lang::cur().decimal(&format!("{p:.1}"))));
        let line_col = if tone == MUTED { TEXT_2 } else { tone };
        row = row.child(
            surface()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(px(16.))
                        .pt(px(14.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().h(px(28.)).flex().items_center().gap(px(10.)).text_size(px(T_M)).text_color(c(MUTED)).child(stat_mark(pics, name, 28., true, cx)).child(div().truncate().child(label)))
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap(px(8.))
                                .child(div().text_size(px(T_FIG)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).text_color(c(TEXT)).child(short(value)))
                                .when_some(pct, |d, p| d.child(div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).text_color(c(tone)).child(p))),
                        )
                        .child(div().h(px(16.)).text_size(px(T_S)).text_color(c(if rate.is_some_and(|r| r < 0.) { BAD } else { MUTED })).font_features(tnum()).child(sub))
                        .when_some(flows.filter(|_| !one), |d, (up, down)| {
                            d.child(
                                div()
                                    .h(px(16.))
                                    .flex()
                                    .gap(px(14.))
                                    .text_size(px(T_S))
                                    .font_features(tnum())
                                    .overflow_hidden()
                                    .child(div().flex_none().text_color(c(OK)).child(root.i18n.tv("gs.earned", &[("n", &format!("+{}", short(up)))])))
                                    .child(div().flex_none().text_color(c(MUTED)).child(root.i18n.tv("gs.spent", &[("n", &short(down))]))),
                            )
                        }),
                )
                .child(div().mt(px(8.)).h(px(64.)).w_full().child(area_chart(("gs-card", i), now_line, before, c(line_col)))),
        );
    }
    Some(row)
}

/// A card's chart: the span as a line over a soft fill, the span before as a dashed line, edge to edge at the card's
/// foot.
fn area_chart(_id: (&'static str, usize), now_line: Vec<Option<f64>>, before: Vec<Option<f64>>, col: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (x0, y0, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
            let all: Vec<f64> = now_line.iter().chain(before.iter()).flatten().copied().collect();
            if all.is_empty() {
                return;
            }
            let (lo, hi) = all.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
            let range = (hi - lo).max(1e-9);
            let n = now_line.len().max(2);
            let x_of = |i: usize| x0 + w * i as f32 / (n - 1) as f32;
            let y_of = |v: f64| y0 + 4. + (h - 8.) * (1. - ((v - lo) / range) as f32);
            // The span before: a dashed line.
            let mut dash = PathBuilder::stroke(px(1.2));
            let mut any = false;
            for i in 1..before.len() {
                if let (Some(a), Some(z)) = (before[i - 1], before[i])
                    && i % 2 == 0
                {
                    dash.move_to(point(px(x_of(i - 1)), px(y_of(a))));
                    dash.line_to(point(px(x_of(i)), px(y_of(z))));
                    any = true;
                }
            }
            if any && let Ok(p) = dash.build() {
                window.paint_path(p, ca(WHITE, 0.22));
            }
            let pts: Vec<Point<Pixels>> = now_line.iter().enumerate().filter_map(|(i, v)| v.map(|v| point(px(x_of(i)), px(y_of(v))))).collect();
            if pts.len() < 2 {
                return;
            }
            let mut fill_path = PathBuilder::fill();
            let mut poly = pts.clone();
            poly.push(point(pts[pts.len() - 1].x, px(y0 + h)));
            poly.push(point(pts[0].x, px(y0 + h)));
            fill_path.add_polygon(&poly, true);
            if let Ok(p) = fill_path.build() {
                window.paint_path(p, col.opacity(0.12));
            }
            let mut line = PathBuilder::stroke(px(2.));
            for (i, p) in pts.iter().enumerate() {
                if i == 0 { line.move_to(*p) } else { line.line_to(*p) }
            }
            if let Ok(p) = line.build() {
                window.paint_path(p, col);
            }
        },
    )
    .size_full()
}

// ───────────────────────── the table (Leads Data Table + Spark Table) ─────────────────────────

/// A row's state: quiet too long (its script stopped), playing and for how long, or not playing. With the collector
/// tracking, an account it no longer reads has left the game (its Roblox closed): not playing, not quiet.
fn state_pill(root: &Root, vault: Option<&Value>, user: i64, at: i64, now: i64) -> Div {
    let playing = vault.is_some_and(acc::in_game);
    let collector = automatic::status() == automatic::Status::Running;
    let read = !collector || automatic::seen().iter().any(|s| s.user == user && s.sent_at.is_some_and(|t| now - t <= 90));
    if now - at > SILENT && (playing || (vault.is_none() && read)) {
        return tint_pill(root.i18n.tv("gs.silent", &[("t", &crate::time::span(now - at))]), WARN);
    }
    if let Some(a) = vault.filter(|a| acc::in_game(a)) {
        let since = a.pointer("/session/since").and_then(Value::as_str).and_then(crate::time::iso_secs);
        return match since {
            Some(t) => tint_pill(root.i18n.tv("gs.playing", &[("t", &crate::time::span(now - t))]), OK),
            None => tint_pill(root.tr("gs.playingNow"), OK),
        };
    }
    if now - at <= SILENT && read {
        return tint_pill(root.tr("gs.sending"), OK);
    }
    tint_pill(root.tr("gs.notPlaying"), DIM)
}

/// The header's words: small, quiet capitals (the references' table heads).
fn head(text: String) -> Div {
    div().truncate().text_size(px(T_XS)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(text.to_uppercase())
}

#[allow(clippy::too_many_arguments)]
fn table(root: &Root, rows: &[(i64, &Account)], names: &[(String, Kind)], pics: &Pics, trend: Option<&str>, per: game_stats::Per, span: i64, now: i64, w: f32, cx: &mut Context<Root>) -> Div {
    let hide = root.state.get("hideNames").and_then(Value::as_bool).unwrap_or(false);
    const PAD: f32 = 16.;
    let inner = w - 2. * PAD;
    let wide = inner >= 980.;
    let (acc_w, state_w, trend_w, upd_w) = (if wide { 210. } else { 170. }, if wide { 200. } else { 0. }, if inner >= 780. { 190. } else { 0. }, 96.);
    let room = inner - acc_w - state_w - trend_w - upd_w;
    let most = ((room / 104.).floor() as usize).max(1);
    // The trend's stat always has its column; then the others in their order, as many as fit.
    let mut cols: Vec<&(String, Kind)> = names.iter().filter(|(n, _)| Some(n.as_str()) == trend).collect();
    cols.extend(names.iter().filter(|(n, _)| Some(n.as_str()) != trend));
    cols.truncate(most);
    let col_w = (room / cols.len().max(1) as f32).floor();
    let hover = HOVER.with(Cell::get);
    let at_t = hover.map(|f| now - span + (span as f32 * f) as i64);

    // Rows sorted by the trend's stat, highest first.
    let mut sorted: Vec<(i64, &Account)> = rows.to_vec();
    if let Some(t) = trend {
        sorted.sort_by(|a, b| {
            let v = |x: &Account| x.stat(t).map(|s| s.value).unwrap_or(f64::MIN);
            v(b.1).partial_cmp(&v(a.1)).unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    let total = sorted.len();
    let page = PAGE.with(Cell::get).min(total.saturating_sub(1) / ROWS);
    let shown = &sorted[page * ROWS..((page + 1) * ROWS).min(total)];

    // The header.
    let mut header = div().h(px(38.)).px(px(PAD)).flex().items_center().border_b_1().border_color(c(LINE));
    header = header.child(div().w(px(acc_w)).flex_none().child(head(root.tr("gs.account"))));
    if state_w > 0. {
        header = header.child(div().w(px(state_w)).flex_none().child(head(root.tr("gs.state"))));
    }
    for (i, (name, _)) in cols.iter().enumerate() {
        let on = Some(name.as_str()) == trend;
        let pick = name.clone();
        let mark = stat_mark(pics, name, 16., false, cx);
        header = header.child(
            div()
                .id(("gs-col", i))
                .w(px(col_w))
                .flex_none()
                .pr(px(10.))
                .flex()
                .items_center()
                .gap(px(6.))
                .cursor_pointer()
                .when(on, |d| d.child(div().size(px(6.)).flex_none().rounded_full().bg(c(FACE))))
                .child(mark)
                .child(head(name.clone()).when(on, |d| d.text_color(c(TEXT))))
                .on_click(cx.listener(move |_, _, _, cx| {
                    PICK.with(|p| *p.borrow_mut() = Some(pick.clone()));
                    HOVER.with(|h| h.set(None));
                    cx.notify();
                })),
        );
    }
    if trend_w > 0. {
        let words = match (at_t, trend) {
            (Some(t), _) => root.i18n.tv("gs.at", &[("t", &moment(t, span))]),
            (None, Some(name)) => root.i18n.tv("gs.trendOf", &[("name", name), ("span", &root.tr(SPANS.iter().find(|(s, _)| *s == span).map(|(_, k)| *k).unwrap_or("gs.d1")))]),
            _ => root.tr("gs.trend"),
        };
        header = header.child(div().w(px(trend_w)).flex_none().pr(px(12.)).child(head(words).when(at_t.is_some(), |d| d.text_color(c(FACE)))));
    }
    header = header.child(div().w(px(upd_w)).flex_none().flex().justify_end().child(head(root.tr("gs.updated"))));

    let mut list = div().flex().flex_col();
    for (ri, (user, a)) in shown.iter().enumerate() {
        let vault = root.accounts().iter().find(|x| user_of(x) == *user);
        // (Playing says so only when the account plays this game: its numbers from another game are its own rows.)
        let playing_here = vault.filter(|v| a.place > 0 && acc::game_place(v) == Some(a.place));
        let name = match vault {
            Some(v) => acc::label(v),
            None if hide => root.tr("gs.other"),
            None if !a.name.is_empty() => a.name.clone(),
            None => root.tr("gs.other"),
        };
        let face = match vault {
            Some(v) => acc::face(v, 32., c(PANEL), cx),
            None => div().size(px(32.)).flex_none().rounded(px(10.)).bg(c(RAISED_2)).flex().items_center().justify_center().child(icon("user", 15., c(MUTED))),
        };
        let mut row = div()
            .id(("gs-row", ri))
            .h(px(58.))
            .px(px(PAD))
            .flex()
            .items_center()
            .when(ri > 0, |d| d.border_t_1().border_color(ca(WHITE, 0.06)))
            .hover(|d| d.bg(ca(WHITE, 0.025)))
            .child(
                div()
                    .w(px(acc_w))
                    .flex_none()
                    .min_w_0()
                    .pr(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(face)
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(name))
                            .when(state_w <= 0., |d| d.child(div().min_w_0().flex().child(state_pill(root, playing_here.or(vault.filter(|_| a.place <= 0)), *user, a.at, now)))),
                    ),
            );
        if state_w > 0. {
            row = row.child(div().w(px(state_w)).flex_none().min_w_0().overflow_hidden().pr(px(10.)).flex().child(state_pill(root, playing_here.or(vault.filter(|_| a.place <= 0)), *user, a.at, now)));
        }
        for (name, kind) in &cols {
            let st = a.stat(name);
            let on = Some(name.as_str()) == trend;
            let (main, sub, sub_col): (String, Option<String>, u32) = match st {
                None => ("—".into(), None, MUTED),
                Some(s) if s.kind == Kind::Text => (s.text.clone(), None, MUTED),
                Some(s) => match at_t.filter(|_| on) {
                    Some(t) => (s.at(t).map(short).unwrap_or_else(|| "—".into()), Some(moment(t, span)), FACE),
                    None => match kind {
                        Kind::Currency => match s.per_hour(now) {
                            Some(r) => (short(s.value), Some(rate_words(root, per, r)), if r < 0. { BAD } else if r > 0. { OK } else { MUTED }),
                            None => (short(s.value), None, MUTED),
                        },
                        Kind::Progress => (short(s.value), Some(root.i18n.tv("gs.best", &[("n", &short(s.best))])), MUTED),
                        _ => (short(s.value), None, MUTED),
                    },
                },
            };
            row = row.child(
                div()
                    .w(px(col_w))
                    .flex_none()
                    .min_w_0()
                    .pr(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(div().truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).text_color(c(TEXT)).child(main))
                    .when_some(sub, |d, t| d.child(div().truncate().text_size(px(T_XS)).font_features(tnum()).text_color(c(sub_col)).child(t))),
            );
        }
        if trend_w > 0. {
            let line: Vec<Option<f64>> = match trend.and_then(|t| a.stat(t)).filter(|s| s.numeric()) {
                Some(s) => (0..LINE_N).map(|i| s.at(now - span + span * i as i64 / (LINE_N as i64 - 1))).collect(),
                None => Vec::new(),
            };
            row = row.child(div().w(px(trend_w)).flex_none().pr(px(12.)).h(px(34.)).child(spark(ri, line, hover, cx)));
        }
        row = row.child(div().w(px(upd_w)).flex_none().flex().justify_end().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(crate::time::ago(now - a.at, &root.i18n)));
        list = list.child(row);
    }
    let card = surface().overflow_hidden().flex().flex_col().child(header).child(list);
    div().flex().flex_col().gap(px(8.)).child(card).children(crate::pages::pager(root, "gs-page", page, ROWS, total, false, false, |_, to, cx| {
        PAGE.with(|p| p.set(to));
        cx.notify();
    }, cx))
}

/// A row's trend line (green going up over the span, red going down), and the shared crosshair: the mouse along any
/// row's line moves it on every row.
fn spark(ri: usize, line: Vec<Option<f64>>, hover: Option<f32>, cx: &mut Context<Root>) -> impl IntoElement {
    let first = line.iter().flatten().next().copied();
    let last = line.iter().rev().flatten().next().copied();
    let col = match (first, last) {
        (Some(a), Some(z)) if z > a => c(OK),
        (Some(a), Some(z)) if z < a => c(BAD),
        _ => c(TEXT_2),
    };
    let plot = canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (x0, y0, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
            AREA.with(|a| a.set((x0, w)));
            let vals: Vec<f64> = line.iter().flatten().copied().collect();
            if vals.is_empty() {
                // Nothing yet: a quiet rule where the line will be.
                window.paint_quad(fill(Bounds::new(point(px(x0), px(y0 + h / 2.)), size(px(w), px(1.))), ca(WHITE, 0.08)));
                return;
            }
            let (lo, hi) = vals.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
            let range = (hi - lo).max(1e-9);
            let n = line.len().max(2);
            let x_of = |i: usize| x0 + w * i as f32 / (n - 1) as f32;
            let y_of = |v: f64| if hi - lo < 1e-9 { y0 + h / 2. } else { y0 + 3. + (h - 6.) * (1. - ((v - lo) / range) as f32) };
            let pts: Vec<(usize, Point<Pixels>)> = line.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, point(px(x_of(i)), px(y_of(v)))))).collect();
            if pts.len() >= 2 {
                let mut area = PathBuilder::fill();
                let mut poly: Vec<Point<Pixels>> = pts.iter().map(|p| p.1).collect();
                poly.push(point(pts[pts.len() - 1].1.x, px(y0 + h)));
                poly.push(point(pts[0].1.x, px(y0 + h)));
                area.add_polygon(&poly, true);
                if let Ok(p) = area.build() {
                    window.paint_path(p, col.opacity(0.10));
                }
                let mut pb = PathBuilder::stroke(px(1.6));
                for (k, (_, p)) in pts.iter().enumerate() {
                    if k == 0 { pb.move_to(*p) } else { pb.line_to(*p) }
                }
                if let Ok(p) = pb.build() {
                    window.paint_path(p, col);
                }
            }
            let dot = |at: Point<Pixels>, ground: Hsla, window: &mut Window| {
                window.paint_quad(fill(Bounds::new(point(at.x - px(3.), at.y - px(3.)), size(px(6.), px(6.))), ground).corner_radii(px(3.)));
            };
            match hover {
                Some(f) => {
                    let x = x0 + w * f;
                    window.paint_quad(fill(Bounds::new(point(px(x), px(y0 - 6.)), size(px(1.), px(h + 12.))), ca(FACE, 0.55)));
                    let i = ((f * (n - 1) as f32).round() as usize).min(n - 1);
                    if let Some(v) = line.get(i).copied().flatten() {
                        dot(point(px(x), px(y_of(v))), c(FACE), window);
                    }
                }
                None => {
                    if let Some((_, p)) = pts.last() {
                        dot(*p, col, window);
                    }
                }
            }
        },
    )
    .size_full();
    div()
        .id(("gs-spark", ri))
        .size_full()
        .cursor_crosshair()
        .child(plot)
        .on_mouse_move(cx.listener(|_, e: &MouseMoveEvent, _, cx| {
            let (x0, w) = AREA.with(Cell::get);
            if w <= 0. {
                return;
            }
            let f = ((f32::from(e.position.x) - x0) / w).clamp(0., 1.);
            let f = (f * (LINE_N - 1) as f32).round() / (LINE_N - 1) as f32;
            if HOVER.with(Cell::get) != Some(f) {
                HOVER.with(|h| h.set(Some(f)));
                cx.notify();
            }
        }))
        .on_hover(cx.listener(|_, over: &bool, _, cx| {
            if !*over && HOVER.with(Cell::get).is_some() {
                HOVER.with(|h| h.set(None));
                cx.notify();
            }
        }))
}
