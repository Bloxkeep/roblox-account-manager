// Find items: the things every account's kept bag holds (game_stats::items), searched across the accounts and the
// games. Typing lists the items, accounts and games it matches; an item opens on who carries it, how many each, their
// variants, how fresh each bag is, and who played the game with no bag kept (so nobody reads "has none" from it).
use std::collections::{HashMap, HashSet};
use std::time::Instant;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{prelude::*, *};

use crate::game_stats::{self, items::Held};
use crate::pages::{Page, accounts as acc, farm};
use crate::{images, kit::*, shell::Root, theme::*};

/// A bag read longer ago than this is marked old.
const OLD: i64 = 86_400;
/// "Only new data": bags read within this.
const FRESH: i64 = 3_600;
/// Item rows a page.
const ROWS: usize = 24;
/// The detail beside the table from this width; under it, below.
const SIDE_FROM: f32 = 900.;
const SIDE_W: f32 = 320.;

/// What the page is showing, kept in Root (`Root::find`).
pub struct Data {
    q: Option<Entity<InputState>>,
    /// The game the list is narrowed to (its key).
    game: Option<String>,
    game_open: bool,
    game_closed: Option<Instant>,
    fresh: bool,
    /// The item open: its game's key and its kind.
    picked: Option<(String, String)>,
    page: usize,
    scroll: ScrollHandle,
}

impl Default for Data {
    fn default() -> Self {
        Self { q: None, game: None, game_open: false, game_closed: None, fresh: false, picked: None, page: 0, scroll: ScrollHandle::new() }
    }
}

/// The search box, made the first time the page is shown.
pub fn settle(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if r.page != Page::Find || r.find.q.is_some() {
        return;
    }
    let q = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("find.search")));
    cx.subscribe(&q, |r: &mut Root, _, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::Change) {
            r.find.page = 0;
            r.find.picked = None;
            cx.notify();
        }
    })
    .detach();
    r.find.q = Some(q);
}

impl Root {
    /// The page's search box, once made (Ctrl+F).
    pub fn find_box(&self) -> Option<Entity<InputState>> {
        self.find.q.clone()
    }
}

/// What the page knows of the games and accounts, read once a frame.
struct Known {
    games: Vec<farm::Game>,
    /// By Roblox user id: its name.
    names: HashMap<i64, String>,
    /// By game key: every account heard from in it.
    players: HashMap<String, Vec<i64>>,
    /// (game key, user) in the game now.
    playing: HashSet<(String, i64)>,
    /// By game key: its universe, for the pictures shared through the bot.
    universes: HashMap<String, i64>,
}

fn known(root: &Root) -> Known {
    game_stats::with(|store| {
        let games = farm::games(root, store);
        let mut names = HashMap::new();
        let mut players = HashMap::new();
        let mut playing = HashSet::new();
        let mut universes = HashMap::new();
        for (key, accounts) in &store.games {
            let universe = key
                .strip_prefix('u')
                .and_then(|u| u.parse::<i64>().ok())
                .or_else(|| key.strip_prefix('p').and_then(|p| p.parse::<i64>().ok()).and_then(|p| store.universes.get(&p).copied()))
                .unwrap_or(0);
            universes.insert(key.clone(), universe);
            players.insert(key.clone(), accounts.keys().copied().collect::<Vec<_>>());
            for (user, a) in accounts {
                if !a.name.is_empty() {
                    names.entry(*user).or_insert_with(|| a.name.clone());
                }
                let now_in = a.place > 0 && root.accounts().iter().any(|v| farm::user_of(v) == *user && acc::in_game(v) && store.same_game(acc::game_place(v), a.place));
                if now_in {
                    playing.insert((key.clone(), *user));
                }
            }
        }
        // (The vault's own name over the one the script sent.)
        for v in root.accounts() {
            let u = farm::user_of(v);
            if u > 0 {
                names.insert(u, acc::label(v));
            }
        }
        Known { games, names, players, playing, universes }
    })
}

impl Known {
    fn name(&self, user: i64) -> String {
        self.names.get(&user).cloned().unwrap_or_else(|| user.to_string())
    }

    fn game(&self, key: &str) -> Option<&farm::Game> {
        self.games.iter().find(|g| g.key == key)
    }

    fn game_name(&self, key: &str) -> String {
        self.game(key).map(|g| g.name.clone()).unwrap_or_else(|| key.to_owned())
    }
}

/// The items as the filters leave them: the game picked, the words typed, fresh bags only.
fn filtered(root: &Root, all: Vec<Held>, q: &str, now: i64) -> Vec<Held> {
    all.into_iter()
        .filter(|h| root.find.game.as_ref().is_none_or(|g| *g == h.game))
        .filter(|h| q.is_empty() || h.kind.to_lowercase().contains(q))
        .filter_map(|mut h| {
            if root.find.fresh {
                h.owners.retain(|o| now - o.at <= FRESH);
                h.count = h.owners.iter().map(|o| o.count).sum();
            }
            (!h.owners.is_empty()).then_some(h)
        })
        .collect()
}

/// A thing's picture: the game's, else the one everyone shares, skipping one that failed to load.
fn pic_of(h: &Held, urls: &HashMap<i64, String>, shared: &HashMap<String, String>, size: f32, cx: &mut Context<Root>) -> Option<ImageSource> {
    [urls.get(&h.icon), shared.get(&h.kind)].into_iter().flatten().find(|u| !images::failed(u, cx)).and_then(|u| images::pic_sq(u, size, cx))
}

fn pictures(shown: &[&Held], k: &Known, cx: &mut Context<Root>) -> (HashMap<i64, String>, HashMap<String, String>) {
    let urls = game_stats::icons(&shown.iter().map(|h| h.icon).filter(|i| *i > 0).collect::<Vec<_>>());
    let mut shared = HashMap::new();
    let mut by_game: HashMap<&str, Vec<&str>> = HashMap::new();
    for h in shown {
        if urls.get(&h.icon).is_none_or(|u| images::failed(u, cx)) {
            by_game.entry(h.game.as_str()).or_default().push(h.kind.as_str());
        }
    }
    for (game, bare) in by_game {
        let universe = k.universes.get(game).copied().unwrap_or(0);
        shared.extend(game_stats::shared_pics::pictures(universe, &k.game_name(game), &bare));
    }
    (urls, shared)
}

fn thing_pic(pic: Option<ImageSource>, size: f32, lit: bool) -> Div {
    let pad = (size * 0.09).round();
    div()
        .size(px(size))
        .flex_none()
        .p(px(pad))
        .rounded(px((size * 0.22).round()))
        .bg(if lit { ca(FACE, 0.12) } else { ca(WHITE, 0.06) })
        .when(lit, |d| d.border_1().border_color(ca(FACE, 0.35)))
        .flex()
        .items_center()
        .justify_center()
        .child(match pic {
            Some(p) => img(p).size_full().object_fit(ObjectFit::Contain).into_any_element(),
            None => icon("tag", (size * 0.5).round(), c(MUTED)).into_any_element(),
        })
}

fn game_pic(g: Option<&farm::Game>, size: f32, cx: &mut Context<Root>) -> AnyElement {
    match g.and_then(|g| g.icon.as_deref()).and_then(|u| images::pic_sq(u, size, cx)) {
        Some(p) => img(p).size(px(size)).flex_none().rounded(px((size * 0.27).round())).object_fit(ObjectFit::Cover).into_any_element(),
        None => mark_chip("trendUp", MUTED, size).into_any_element(),
    }
}

fn variants_words(v: &[(String, u32)]) -> String {
    v.iter().map(|(w, n)| if *n > 1 { format!("{w} ×{n}") } else { w.clone() }).collect::<Vec<_>>().join(", ")
}

/// The variants of every owner, put together, most first.
fn all_variants(h: &Held) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    for o in &h.owners {
        for (w, n) in &o.variants {
            match out.iter_mut().find(|(x, _)| x == w) {
                Some((_, m)) => *m += n,
                None => out.push((w.clone(), *n)),
            }
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

pub fn page(root: &Root, w: f32, cx: &mut Context<Root>) -> Div {
    farm::watch(cx);
    let now = crate::time::now_secs();
    let k = known(root);
    let all = game_stats::items::held();
    let bag_users: HashSet<i64> = all.iter().flat_map(|h| h.owners.iter().map(|o| o.user)).collect();
    let bag_games: HashSet<&str> = all.iter().map(|h| h.game.as_str()).collect();
    let sub = root.i18n.tv("find.sub", &[("n", &bag_users.len().to_string()), ("g", &bag_games.len().to_string())]);
    let inner_w = w - 2. * PAGE_X;

    let head = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(div().text_size(px(20.)).line_height(px(24.)).font_weight(FontWeight::BOLD).child(root.tr("find.title")))
        .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(sub));

    let body: AnyElement = if all.is_empty() {
        div()
            .pt(px(72.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(div().mb(px(6.)).child(mark_chip("search", FACE, 48.)))
            .child(div().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).child(root.tr("find.emptyTitle")))
            .child(div().max_w(px(460.)).text_size(px(T_M)).line_height(px(19.)).text_color(c(MUTED)).text_center().child(root.tr("find.emptyText")))
            .into_any_element()
    } else {
        let q = root.find.q.as_ref().map(|e| input_text(e, cx).trim().to_lowercase()).unwrap_or_default();
        let picked = root.find.picked.clone().and_then(|(g, kind)| filtered(root, all.clone(), "", now).into_iter().find(|h| h.game == g && h.kind == kind));
        let filters = filter_row(root, &k, cx);
        let main = match picked {
            Some(h) => item_view(root, &k, &h, inner_w, now, cx).into_any_element(),
            None => results(root, &k, filtered(root, all, &q, now), &q, &bag_users, cx).into_any_element(),
        };
        div().flex().flex_col().gap(px(14.)).child(filters).child(main).into_any_element()
    };

    let scroll = root.find.scroll.clone();
    let inner = div().px(px(PAGE_X)).pt(px(22.)).pb(px(32.)).flex().flex_col().gap(px(16.)).child(head).child(body);
    div().size_full().flex().flex_col().child(crate::scrolled::with_bar("find-body", &scroll, div().id("find-body").size_full().overflow_y_scroll().track_scroll(&scroll).child(inner)))
}

/// The search box, the game, fresh bags only, and clearing them.
fn filter_row(root: &Root, k: &Known, cx: &mut Context<Root>) -> Div {
    let search = root.find.q.as_ref().map(|e| div().flex_1().min_w(px(240.)).child(field(e, Some("search"))));
    let open = root.find.game_open;
    let words = root.find.game.as_deref().map(|g| k.game_name(g)).unwrap_or_else(|| root.tr("find.allGames"));
    let pic = root.find.game.as_deref().and_then(|g| k.game(g)).map(|g| game_pic(Some(g), 20., cx));
    let mut game = div().relative().flex_none().child(
        tool("find-game", None, open || root.find.game.is_some())
            .children(pic)
            .child(tool_words(None, words))
            .child(tool_chev())
            .on_click(cx.listener(|r, _, _, cx| {
                let just = r.find.game_closed.is_some_and(|at| at.elapsed().as_millis() < 300);
                r.find.game_closed = None;
                r.find.game_open = !just && !r.find.game_open;
                cx.notify();
            })),
    );
    if acc::pop_alive("find-game", open) {
        let mut menu = div()
            .id("find-game-menu")
            .occlude()
            .min_w(px(240.))
            .max_h(px(360.))
            .overflow_y_scroll()
            .p(px(4.))
            .rounded(px(R_M))
            .bg(c(RAISED))
            .border_1()
            .border_color(c(LINE))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(|r, _, _, cx| {
                if r.find.game_open {
                    r.find.game_open = false;
                    r.find.game_closed = Some(Instant::now());
                    cx.notify();
                }
            }));
        let mut choices: Vec<(Option<String>, String)> = vec![(None, root.tr("find.allGames"))];
        choices.extend(k.games.iter().map(|g| (Some(g.key.clone()), g.name.clone())));
        for (i, (key, name)) in choices.into_iter().enumerate() {
            let on = root.find.game == key;
            menu = menu.child(
                menu_row(("find-game-pick", i))
                    .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        r.find.game = key.clone();
                        r.find.game_open = false;
                        r.find.page = 0;
                        r.find.picked = None;
                        cx.notify();
                    })),
            );
        }
        game = game.child(popup(PopAt::BelowRight(40.), "find-game-pop", open, menu));
    }
    let fresh_on = root.find.fresh;
    let fresh = tool("find-fresh", None, fresh_on)
        .child(div().relative().w(px(30.)).h(px(18.)).flex_none().rounded_full().bg(if fresh_on { c(FACE) } else { c(RAISED_2) }).child(
            div().absolute().top(px(3.)).left(px(if fresh_on { 15. } else { 3. })).size(px(12.)).rounded_full().bg(c(WHITE)),
        ))
        .child(root.tr("find.fresh"))
        .on_click(cx.listener(|r, _, _, cx| {
            r.find.fresh = !r.find.fresh;
            r.find.page = 0;
            cx.notify();
        }));
    let any = root.find.game.is_some() || root.find.fresh || root.find.q.as_ref().is_some_and(|e| !input_text(e, cx).trim().is_empty());
    let clear = any.then(|| {
        tool("find-clear", None, false).child(root.tr("find.clear")).on_click(cx.listener(|r, _, window, cx| {
            r.find.game = None;
            r.find.fresh = false;
            r.find.picked = None;
            r.find.page = 0;
            if let Some(e) = r.find.q.clone() {
                e.update(cx, |s, cx| s.set_value("", window, cx));
            }
            cx.notify();
        }))
    });
    div().flex().flex_wrap().items_center().gap(px(8.)).children(search).child(game).child(fresh).children(clear)
}

fn group_label(text: String) -> Div {
    div().px(px(10.)).pt(px(8.)).pb(px(4.)).text_size(px(T_XS)).font_weight(FontWeight::SEMIBOLD).text_color(c(DIM)).child(text)
}

fn result_row(id: impl Into<ElementId>) -> Hot {
    hot(id).h(px(52.)).px(px(10.)).rounded(px(R_M)).flex().items_center().gap(px(12.)).cursor_pointer().tones(ca(WHITE, 0.), ca(WHITE, 0.06))
}

/// The items the filters leave, a page at a time; with words typed, the accounts and games they name too.
fn results(root: &Root, k: &Known, items: Vec<Held>, q: &str, bag_users: &HashSet<i64>, cx: &mut Context<Root>) -> Div {
    let mut list = block_of(R_L, c(RAISED)).p(px(6.)).flex().flex_col();
    let pages = items.len().div_ceil(ROWS).max(1);
    let page = root.find.page.min(pages - 1);
    let shown: Vec<&Held> = items.iter().skip(page * ROWS).take(ROWS).collect();
    let (urls, shared) = pictures(&shown, k, cx);
    let mut any = false;
    if !shown.is_empty() {
        any = true;
        list = list.child(group_label(root.tr("find.items")));
        // (The same name in two games: the game under each tells them apart.)
        for (i, h) in shown.iter().enumerate() {
            let pic = pic_of(h, &urls, &shared, 36., cx);
            let g = k.game(&h.game);
            let game_line = div().flex().items_center().gap(px(5.)).text_size(px(T_XS)).text_color(c(MUTED)).child(game_pic(g, 14., cx)).child(div().truncate().child(k.game_name(&h.game)));
            let key = (h.game.clone(), h.kind.clone());
            list = list.child(
                result_row(("find-item", i))
                    .child(thing_pic(pic, 36., false))
                    .child(div().flex_1().min_w_0().flex().flex_col().gap(px(1.)).child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).truncate().child(h.kind.clone())).child(game_line))
                    .children(h.grade.as_ref().map(|(g, _)| tint_pill(g.clone(), FACE)))
                    .child(div().flex_none().text_size(px(T_S)).text_color(c(TEXT_2)).font_features(tnum()).child(root.i18n.tv("find.countLine", &[("k", &thousands(h.count as i64)), ("n", &h.owners.len().to_string())])))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        r.find.picked = Some(key.clone());
                        r.find.scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    })),
            );
        }
    }
    if !q.is_empty() {
        // Accounts whose name has the words: their bags open in Game stats.
        let mut users: Vec<(i64, String)> = k.names.iter().filter(|(_, n)| n.to_lowercase().contains(q)).map(|(u, n)| (*u, n.clone())).collect();
        users.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
        users.truncate(8);
        if !users.is_empty() {
            any = true;
            list = list.child(group_label(root.tr("find.accounts")).mt(px(4.)).border_t_1().border_color(c(LINE)));
            for (i, (u, name)) in users.into_iter().enumerate() {
                let games: Vec<String> = k.players.iter().filter(|(_, us)| us.contains(&u)).map(|(g, _)| g.clone()).collect();
                let with_bag = games.iter().filter(|g| game_stats::items::bags(g).contains_key(&u)).count();
                let face = root.accounts().iter().find(|v| farm::user_of(v) == u).map(|v| acc::stacked(v, 36., RAISED, cx).into_any_element()).unwrap_or_else(|| mark_chip("users", MUTED, 36.).into_any_element());
                let first = games.iter().find(|g| game_stats::items::bags(g).contains_key(&u)).cloned();
                list = list.child(
                    result_row(("find-user", i))
                        .child(face)
                        .child(div().flex_1().min_w_0().flex().flex_col().gap(px(1.)).child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).truncate().child(name)).child(
                            div().text_size(px(T_XS)).text_color(c(MUTED)).child(if bag_users.contains(&u) { root.i18n.tv("find.bagsIn", &[("n", &with_bag.to_string())]) } else { root.tr("find.noBagYet") }),
                        ))
                        .when_some(first, |d, g| {
                            d.on_click(cx.listener(move |r, _, _, cx| {
                                farm::open_bag(r, &g, u);
                                cx.notify();
                            }))
                        }),
                );
            }
        }
        // Games whose name has the words: the list narrowed to them.
        let games: Vec<&farm::Game> = k.games.iter().filter(|g| g.name.to_lowercase().contains(q)).take(8).collect();
        if !games.is_empty() {
            any = true;
            list = list.child(group_label(root.tr("find.games")).mt(px(4.)).border_t_1().border_color(c(LINE)));
            for (i, g) in games.into_iter().enumerate() {
                let bagged = game_stats::items::bags(&g.key).len();
                let line = if bagged > 0 { root.i18n.tv("find.countLine", &[("k", &thousands(all_count(&g.key) as i64)), ("n", &bagged.to_string())]) } else { root.i18n.tv("find.noBagGame", &[("n", &g.accounts.to_string())]) };
                let key = g.key.clone();
                list = list.child(
                    result_row(("find-gm", i))
                        .child(game_pic(Some(g), 36., cx))
                        .child(div().flex_1().min_w_0().flex().flex_col().gap(px(1.)).child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).truncate().child(g.name.clone())).child(div().text_size(px(T_XS)).text_color(c(MUTED)).child(line)))
                        .on_click(cx.listener(move |r, _, window, cx| {
                            r.find.game = Some(key.clone());
                            r.find.page = 0;
                            if let Some(e) = r.find.q.clone() {
                                e.update(cx, |s, cx| s.set_value("", window, cx));
                            }
                            cx.notify();
                        })),
                );
            }
        }
    }
    if !any {
        list = list.child(div().px(px(10.)).py(px(14.)).text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("find.noMatch")));
    }
    let pager = crate::pages::pager(root, "find-pager", page, ROWS, items.len(), false, false, |r: &mut Root, p, cx| {
        r.find.page = p;
        r.find.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }, cx);
    div().flex().flex_col().gap(px(8.)).child(list).children(pager)
}

/// How many things a game's kept bags hold.
fn all_count(key: &str) -> usize {
    game_stats::items::bags(key).values().map(|b| b.things.len()).sum()
}

/// One item: who carries it and how many, beside its detail.
fn item_view(root: &Root, k: &Known, h: &Held, w: f32, now: i64, cx: &mut Context<Root>) -> Div {
    let side = w >= SIDE_FROM;
    let (urls, shared) = pictures(&[h], k, cx);
    let game_name = k.game_name(&h.game);
    let g = k.game(&h.game);
    let small = pic_of(h, &urls, &shared, 18., cx);
    let big = pic_of(h, &urls, &shared, 64., cx);
    let old = h.owners.iter().filter(|o| now - o.at > OLD).count();
    let live = h.owners.iter().filter(|o| k.playing.contains(&(h.game.clone(), o.user))).count();

    let back_key = h.game.clone();
    let crumbs = div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(T_S))
        .text_color(c(MUTED))
        .child(
            div().id("find-crumb").cursor_pointer().hover(|d| d.text_color(c(TEXT))).child(game_name.clone()).on_click(cx.listener(move |r, _, _, cx| {
                r.find.game = Some(back_key.clone());
                r.find.picked = None;
                r.find.page = 0;
                cx.notify();
            })),
        )
        .child(icon("chevronRight", 12., c(MUTED)))
        .children(small.map(|p| img(p).size(px(18.)).flex_none().object_fit(ObjectFit::Contain)))
        .child(div().text_color(c(TEXT)).font_weight(FontWeight::SEMIBOLD).child(h.kind.clone()));

    let totals = div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .gap_x(px(12.))
        .gap_y(px(4.))
        .child(div().text_size(px(22.)).font_weight(FontWeight::BOLD).font_features(tnum()).child(root.i18n.tv("find.nItems", &[("n", &thousands(h.count as i64))])))
        .child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.i18n.tv("find.inBags", &[("n", &h.owners.len().to_string())])))
        .when(old > 0, |d| d.child(tint_pill(root.i18n.tv("find.oldBags", &[("n", &old.to_string())]), WARN)))
        .child(div().flex_1())
        .when(live > 0, |d| d.child(div().flex().items_center().gap(px(6.)).text_size(px(T_S)).text_color(c(OK)).child(icon("refresh", 14., c(OK))).child(root.i18n.tv("find.liveN", &[("n", &live.to_string())]))));

    // The table: a row per account, the total under them.
    let narrow = w < 640.;
    let col = |share: f32| div().flex_none().w(relative(share)).min_w_0().px(px(10.)).overflow_hidden();
    let (c_acc, c_n, c_var, c_at, c_btn) = if narrow { (0.42, 0.14, 0., 0.24, 0.2) } else { (0.34, 0.11, 0.23, 0.18, 0.14) };
    let head = div()
        .h(px(34.))
        .flex()
        .items_center()
        .text_size(px(T_S))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(MUTED))
        .child(col(c_acc).child(root.tr("find.colAccount")))
        .child(col(c_n).flex().justify_end().child(root.tr("find.colCount")))
        .when(!narrow, |d| d.child(col(c_var).child(root.tr("find.colVariants"))))
        .child(col(c_at).child(root.tr("find.colUpdated")))
        .child(col(c_btn));
    let mut table = div().flex().flex_col().child(head);
    for (i, o) in h.owners.iter().enumerate() {
        let u = o.user;
        let playing = k.playing.contains(&(h.game.clone(), u));
        let face = root.accounts().iter().find(|v| farm::user_of(v) == u).map(|v| acc::stacked(v, 34., RAISED, cx).into_any_element()).unwrap_or_else(|| mark_chip("users", MUTED, 34.).into_any_element());
        let key = h.game.clone();
        let when = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(T_S))
            .child(div().flex_none().child(crate::time::ago(now - o.at, &root.i18n)))
            .when(playing, |d| d.child(tint_pill(root.tr("find.playing"), OK)))
            .when(!playing && now - o.at > OLD, |d| d.child(tint_pill(root.tr("find.old"), WARN)));
        table = table.child(
            div()
                .h(px(56.))
                .flex()
                .items_center()
                .border_t_1()
                .border_color(c(LINE))
                .when(i == 0, |d| d.bg(ca(WHITE, 0.035)))
                .child(col(c_acc).flex().items_center().gap(px(10.)).child(face).child(div().min_w_0().truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(k.name(u))))
                .child(col(c_n).flex().justify_end().text_size(px(15.)).font_weight(FontWeight::BOLD).font_features(tnum()).child(thousands(o.count as i64)))
                .when(!narrow, |d| d.child(col(c_var).truncate().text_size(px(T_S)).text_color(c(TEXT_2)).child(variants_words(&o.variants))))
                .child(col(c_at).child(when))
                .child(col(c_btn).flex().justify_end().child(Button::new(("find-open", i), root.tr("find.openBag")).small().on_click(cx.listener(move |r, _, _, cx| {
                    farm::open_bag(r, &key, u);
                    cx.notify();
                })))),
        );
    }
    let total_var = all_variants(h);
    table = table.child(
        div()
            .h(px(44.))
            .flex()
            .items_center()
            .border_t_1()
            .border_color(c(LINE))
            .child(col(c_acc).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(root.i18n.tv("find.total", &[("n", &h.owners.len().to_string())])))
            .child(col(c_n).flex().justify_end().text_size(px(15.)).font_weight(FontWeight::BOLD).font_features(tnum()).child(thousands(h.count as i64)))
            .when(!narrow, |d| d.child(col(c_var).truncate().text_size(px(T_S)).text_color(c(TEXT_2)).child(variants_words(&total_var))))
            .child(col(c_at))
            .child(col(c_btn)),
    );

    // Who played the game with no bag kept: nothing is known of their things.
    let bagged: HashSet<i64> = game_stats::items::bags(&h.game).keys().copied().collect();
    let unknown = k.players.get(&h.game).map(|us| us.iter().filter(|u| !bagged.contains(u)).count()).unwrap_or(0);
    let note = (unknown > 0).then(|| {
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(14.))
            .py(px(10.))
            .rounded(px(R_M))
            .border_1()
            .border_dashed()
            .border_color(c(LINE))
            .child(icon("info", 18., c(MUTED)))
            .child(div().flex_1().text_size(px(T_S)).line_height(px(17.)).text_color(c(MUTED)).child(root.i18n.tv("find.noBag", &[("n", &unknown.to_string()), ("game", &game_name), ("item", &h.kind)])))
    });

    let left = div().flex_1().min_w_0().flex().flex_col().gap(px(12.)).child(crumbs).child(totals).child(table).children(note);

    // The detail: its picture, grade, figures, variants, and the oldest bag counted.
    let tile = |label: String, value: String| div().flex_1().px(px(12.)).py(px(10.)).rounded(px(R_M)).bg(ca(WHITE, 0.05)).flex().flex_col().gap(px(2.)).child(div().text_size(px(T_XS)).text_color(c(MUTED)).child(label)).child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).font_features(tnum()).child(value));
    let oldest = h.owners.iter().filter(|o| now - o.at > OLD).min_by_key(|o| o.at);
    let mut detail = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(thing_pic(big, 64., true))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().text_size(px(15.)).font_weight(FontWeight::BOLD).child(h.kind.clone()))
                        .child(div().flex().items_center().gap(px(5.)).text_size(px(T_S)).text_color(c(MUTED)).child(game_pic(g, 14., cx)).child(root.i18n.tv("find.inGame", &[("game", &game_name)])))
                        .children(h.grade.as_ref().map(|(gr, _)| div().flex().child(tint_pill(gr.clone(), FACE)))),
                ),
        )
        .child(div().flex().gap(px(8.)).child(tile(root.tr("find.tileCount"), thousands(h.count as i64))).child(tile(root.tr("find.tileAccounts"), h.owners.len().to_string())));
    if !total_var.is_empty() {
        let mut list = div().flex().flex_col().gap(px(8.)).child(div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(root.tr("find.colVariants")));
        for (word, n) in total_var.iter().take(12) {
            list = list.child(div().flex().items_center().justify_between().gap(px(10.)).text_size(px(T_M)).child(div().min_w_0().truncate().child(word.clone())).child(div().flex_none().font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(thousands(*n as i64))));
        }
        detail = detail.child(list);
    }
    if let Some(o) = oldest {
        detail = detail.child(
            div().px(px(12.)).py(px(10.)).rounded(px(R_M)).bg(ca(WARN, 0.12)).text_size(px(T_S)).line_height(px(17.)).text_color(c(WARN)).child(root.i18n.tv("find.oldNote", &[("name", &k.name(o.user)), ("t", &crate::time::ago(now - o.at, &root.i18n))])),
        );
    }

    if side {
        div().flex().gap(px(20.)).items_start().child(left).child(block_of(R_L, c(RAISED)).w(px(SIDE_W)).flex_none().p(px(18.)).child(detail))
    } else {
        div().flex().flex_col().gap(px(16.)).child(block_of(R_L, c(RAISED)).p(px(16.)).child(detail)).child(left)
    }
}
