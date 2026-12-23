// Find items: the things every account's kept bag holds (game_stats::items), searched across the accounts and the
// games. Typing lists the items, accounts and games it matches; an item opens on who carries it, how many each, their
// variants, how fresh each bag is, and who played the game with no bag kept (so nobody reads "has none" from it).
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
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
    view: View,
    /// The graph's centres, the first where it started; the last is shown.
    trail: Vec<Node>,
    /// The node picked in the graph (None: its centre).
    sel: Option<Node>,
    /// The graph's size (None: fit to the room).
    zoom: Option<f32>,
    /// Where the graph is moved to in its frame, for the centre it was moved round (another centre starts centred).
    pan: Option<(Node, (f32, f32))>,
    /// A drag over the graph: where the mouse went down and the graph stood then; and whether it moved enough to be
    /// a drag (the click that ends it picks nothing).
    drag: Option<(Point<Pixels>, (f32, f32))>,
    dragged: bool,
    /// Where the graph's frame stood in the window at the last paint: the wheel zooms round the mouse in it.
    board_at: std::rc::Rc<std::cell::Cell<Option<Point<Pixels>>>>,
    /// How many of a centre's nodes are shown, after "+N more" was pressed for it (None: the first `MOST`).
    wide: Option<(Node, usize)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    List,
    Grid,
    Graph,
}

/// A node of the graph.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Node {
    /// A game's key and a kind of thing in it.
    Item(String, String),
    Account(i64),
    Game(String),
    /// A game's key and a group its things are sorted in (Pets, Gear…).
    Group(String, String),
    /// The ones past the most a branch shows (a game's key, when they are its things).
    More(String, usize),
    /// Every game with bags: the start when the list isn't narrowed to one.
    All,
}

impl Default for Data {
    fn default() -> Self {
        Self { q: None, game: None, game_open: false, game_closed: None, fresh: false, picked: None, page: 0, scroll: ScrollHandle::new(), view: View::List, trail: Vec::new(), sel: None, zoom: None, pan: None, drag: None, dragged: false, board_at: Default::default(), wide: None }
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
    /// By game key: how many things each account's kept bag holds (read once a frame, the bags not copied).
    sizes: HashMap<String, BTreeMap<i64, usize>>,
}

/// The items one view shows: borrowed from the kept list, copied only where "new data only" trims their owners.
type Items<'a> = [Cow<'a, Held>];

fn known(root: &Root, all: &[Held]) -> Known {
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
        let mut sizes = HashMap::new();
        for key in store.games.keys().map(String::as_str).chain(all.iter().map(|h| h.game.as_str())) {
            if !sizes.contains_key(key) {
                sizes.insert(key.to_owned(), game_stats::items::bag_sizes(key));
            }
        }
        Known { games, names, players, playing, universes, sizes }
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

    /// How many things an account's kept bag in a game holds; None: no bag kept.
    fn size(&self, game: &str, user: i64) -> Option<usize> {
        self.sizes.get(game).and_then(|m| m.get(&user)).copied()
    }

    /// Accounts with a bag kept in a game.
    fn bagged(&self, game: &str) -> usize {
        self.sizes.get(game).map_or(0, BTreeMap::len)
    }

    /// Under a game: how many accounts have a bag kept there.
    fn bagged_words(&self, root: &Root, game: &str) -> String {
        match self.bagged(game) {
            0 => root.tr("find.noBagYet"),
            1 => root.tr("home.accN1"),
            n => root.i18n.tv("home.accN", &[("n", &n.to_string())]),
        }
    }

    /// Things in a game's kept bags.
    fn things(&self, game: &str) -> usize {
        self.sizes.get(game).map_or(0, |m| m.values().sum())
    }
}

/// A grade's colour, by the word most games use for it, so Rare looks the same in every game. A word of a game's own
/// ("Tier 3") stays plain: its place in the game's order isn't known from what is held.
fn grade_tone(word: &str) -> u32 {
    match word.trim().to_lowercase().as_str() {
        "uncommon" => OK,
        "rare" => ONLINE,
        "epic" | "super rare" | "ultra rare" | "very rare" => {
            if crate::theme::contrast(rgb(0xb98aff).into(), c(RAISED)) >= 4. { 0xb98aff } else { 0x6f35c9 }
        }
        "legendary" => WARN,
        "mythic" | "mythical" | "godly" | "divine" | "secret" => BAD,
        _ => MUTED,
    }
}

/// The items as the filters leave them: the game picked, the words typed, fresh bags only.
fn filtered<'a>(root: &Root, all: &'a [Held], q: &str, now: i64) -> Vec<Cow<'a, Held>> {
    all.iter()
        .filter(|h| root.find.game.as_ref().is_none_or(|g| *g == h.game))
        .filter(|h| q.is_empty() || h.kind.to_lowercase().contains(q) || kind_words(&h.kind).to_lowercase().contains(q))
        .filter_map(|h| {
            if !root.find.fresh {
                return Some(Cow::Borrowed(h));
            }
            if h.owners.iter().all(|o| now - o.at <= FRESH) {
                return Some(Cow::Borrowed(h));
            }
            let mut h = h.clone();
            h.owners.retain(|o| now - o.at <= FRESH);
            h.count = h.owners.iter().map(|o| o.count).sum();
            (!h.owners.is_empty()).then_some(Cow::Owned(h))
        })
        .collect()
}

/// A thing's picture: the game's, else the one everyone shares, skipping one that failed to load.
fn pic_of(h: &Held, urls: &HashMap<i64, String>, shared: &HashMap<String, String>, size: f32, cx: &mut Context<Root>) -> Option<ImageSource> {
    [urls.get(&h.icon), shared.get(&h.kind)].into_iter().flatten().find(|u| !images::failed(u, cx)).and_then(|u| images::pic_sq(u, size, cx))
}

fn pictures(shown: &[&Held], k: &Known, cx: &mut Context<Root>) -> (HashMap<i64, String>, HashMap<String, String>) {
    let urls = game_stats::icons(&shown.iter().map(|h| h.icon).filter(|i| *i != 0).collect::<Vec<_>>());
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
    farm::watch(root, cx);
    let now = crate::time::now_secs();
    let all = game_stats::items::held();
    let k = known(root, &all);
    let bag_users: HashSet<i64> = all.iter().flat_map(|h| h.owners.iter().map(|o| o.user)).collect();
    let bag_games: HashSet<&str> = all.iter().map(|h| h.game.as_str()).collect();
    let sub = root.i18n.tv("find.sub", &[("n", &bag_users.len().to_string()), ("g", &bag_games.len().to_string())]);
    let inner_w = w - 2. * PAGE_X;

    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(div().text_size(px(T_TITLE)).line_height(px(38.)).font_weight(FontWeight::BOLD).child(root.tr("find.title")))
        .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(sub));
    let this = cx.entity().downgrade();
    let current = match root.find.view {
        View::List => "l",
        View::Grid => "g",
        View::Graph => "s",
    };
    let switch = Segmented::new("find-view", current).item("l", root.tr("find.viewList")).item("g", root.tr("find.viewGrid")).item("s", root.tr("find.viewGraph")).on_select(move |v, _, cx| {
        let view = match v.as_ref() {
            "g" => View::Grid,
            "s" => View::Graph,
            _ => View::List,
        };
        let _ = this.update(cx, |r, cx| {
            // (From one thing's own page, List and Grid lead back to all of them: both showed that same page.)
            if view != View::Graph && r.find.view != View::Graph {
                r.find.picked = None;
            }
            r.find.view = view;
            r.find.page = 0;
            r.find.scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        });
    });
    let head = div().flex().items_center().gap(px(12.)).child(words).when(!all.is_empty(), |d| d.child(switch));

    let body: AnyElement = if all.is_empty() {
        div()
            .pt(px(72.))
            .flex()
            .justify_center()
            .child(note_ground(div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(div().mb(px(6.)).child(mark_chip("search", FACE, 48.)))
            .child(div().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).child(root.tr("find.emptyTitle")))
            .child(div().max_w(px(460.)).text_size(px(T_M)).line_height(px(19.)).text_color(c(MUTED)).text_center().child(root.tr("find.emptyText")))))
            .into_any_element()
    } else {
        let q = root.find.q.as_ref().map(|e| input_text(e, cx).trim().to_lowercase()).unwrap_or_default();
        let picked = root.find.picked.clone().and_then(|(g, kind)| filtered(root, &all, "", now).into_iter().find(|h| h.game == g && h.kind == kind));
        let filters = filter_row(root, &k, cx);
        let view = root.find.view;
        let main = match picked {
            _ if view == View::Graph && q.is_empty() => graph_view(root, &k, &filtered(root, &all, "", now), inner_w, now, cx).into_any_element(),
            Some(h) if view != View::Graph => item_view(root, &k, &h, inner_w, now, cx).into_any_element(),
            _ => results(root, &k, filtered(root, &all, &q, now), &q, &bag_users, view == View::Grid, inner_w, cx).into_any_element(),
        };
        div().flex().flex_col().gap(px(14.)).child(filters).child(main).into_any_element()
    };

    let scroll = root.find.scroll.clone();
    let inner = div().px(px(PAGE_X)).pt(px(22.)).pb(px(32.)).flex().flex_col().gap(px(16.)).child(head).child(body);
    div().size_full().rounded(px(R_PANEL)).bg(c(PANEL)).overflow_hidden().flex().flex_col().child(crate::scrolled::with_bar("find-body", &scroll, div().id("find-body").size_full().overflow_y_scroll().track_scroll(&scroll).child(inner)))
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
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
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
                        restart_graph(r);
                        cx.notify();
                    })),
            );
        }
        game = game.child(popup(PopAt::BelowRight(40.), "find-game-pop", open, menu));
    }
    let fresh_on = root.find.fresh;
    let turn = |r: &mut Root, cx: &mut Context<Root>| {
        r.find.fresh = !r.find.fresh;
        r.find.page = 0;
        cx.notify();
    };
    let this = cx.entity().downgrade();
    let fresh = div()
        .h(px(H_L))
        .px(px(6.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .child(Switch::new("find-fresh", fresh_on).small().on_toggle(move |_, _, cx| {
            let _ = this.update(cx, turn);
        }))
        .child(
            div()
                .id("find-fresh-words")
                .cursor_pointer()
                .text_size(px(T_M))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(if fresh_on { TEXT } else { TEXT_2 }))
                .child(root.tr("find.fresh"))
                .on_click(cx.listener(move |r, _, _, cx| turn(r, cx))),
        );
    let any = root.find.game.is_some() || root.find.fresh || root.find.q.as_ref().is_some_and(|e| !input_text(e, cx).trim().is_empty());
    let clear = any.then(|| tool("find-clear", Some("x"), false).child(root.tr("find.clear")).on_click(cx.listener(|r, _, window, cx| clear_all(r, window, cx))));
    div().flex().flex_wrap().items_center().gap(px(8.)).children(search).child(game).child(fresh).children(clear)
}

/// Every filter off, the words typed emptied.
fn clear_all(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    r.find.game = None;
    r.find.fresh = false;
    r.find.picked = None;
    r.find.page = 0;
    restart_graph(r);
    if let Some(e) = r.find.q.clone() {
        e.update(cx, |s, cx| s.set_value("", window, cx));
    }
    cx.notify();
}

/// Nothing fits the filters: said in the middle, with the way back to everything.
fn no_match(root: &Root, cx: &mut Context<Root>) -> Div {
    div().py(px(56.)).flex().justify_center().child(note_ground(
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(14.))
            .child(crate::pages::release_notes::tile("search", TEXT_2, 48.))
            .child(div().max_w(px(420.)).text_center().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(root.tr("find.noMatch")))
            .child(Button::new("find-clear-none", root.tr("find.clear")).small().on_click(cx.listener(|r, _, window, cx| clear_all(r, window, cx)))),
    ))
}

fn group_label(text: String) -> Div {
    div().px(px(10.)).pt(px(8.)).pb(px(4.)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(text)
}

fn result_row(id: impl Into<ElementId>) -> Hot {
    hot(id).h(px(52.)).px(px(10.)).rounded(px(R_M)).flex().items_center().gap(px(12.)).cursor_pointer().tones(ca(WHITE, 0.), ca(WHITE, 0.06))
}

/// The items the filters leave, a page at a time; with words typed, the accounts and games they name too.
/// Opens an item: its owners in the list and the grid, the centre of the graph (the words typed then emptied).
fn open_item(r: &mut Root, key: (String, String), window: &mut Window, cx: &mut Context<Root>) {
    r.find.scroll.set_offset(point(px(0.), px(0.)));
    if r.find.view == View::Graph {
        r.find.trail.push(Node::Item(key.0, key.1));
        r.find.sel = None;
        if let Some(e) = r.find.q.clone() {
            e.update(cx, |s, cx| s.set_value("", window, cx));
        }
    } else {
        r.find.picked = Some(key);
    }
    cx.notify();
}

#[allow(clippy::too_many_arguments)]
fn results(root: &Root, k: &Known, items: Vec<Cow<Held>>, q: &str, bag_users: &HashSet<i64>, grid: bool, w: f32, cx: &mut Context<Root>) -> Div {
    let mut list = block_of(R_L, c(RAISED)).p(px(6.)).flex().flex_col();
    let mut tiles: Option<Div> = None;
    let mut in_list = false;
    // As the game's own Inventory: a tile each, its picture over its name, a page whole rows of them.
    const GAP: f32 = 12.;
    let cols = ((w + GAP) / (150. + GAP)).floor().max(2.);
    let per = if grid { cols as usize * ROWS.div_ceil(cols as usize) } else { ROWS };
    let pages = items.len().div_ceil(per).max(1);
    let page = root.find.page.min(pages - 1);
    let shown: Vec<&Held> = items.iter().skip(page * per).take(per).map(|h| &**h).collect();
    let (urls, shared) = pictures(&shown, k, cx);
    let mut any = false;
    if grid && !shown.is_empty() {
        let tile_w = ((w - GAP * (cols - 1.)) / cols).floor();
        let mut wrap = div().flex().flex_wrap().gap(px(GAP));
        for (i, h) in shown.iter().enumerate() {
            let pic = pic_of(h, &urls, &shared, 72., cx);
            let g = k.game(&h.game);
            let key = (h.game.clone(), h.kind.clone());
            wrap = wrap.child(
                card(("find-tile", i))
                    .w(px(tile_w))
                    .p(px(12.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .child(thing_pic(pic, 72., false))
                    .child(div().w_full().text_center().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).truncate().child(kind_words(&h.kind)))
                    .child(div().text_size(px(T_S)).text_color(c(TEXT_2)).font_features(tnum()).child(root.i18n.tv("find.countLine", &[("k", &thousands(h.count as i64)), ("n", &h.owners.len().to_string())])))
                    .child(div().max_w_full().flex().items_center().gap(px(5.)).text_size(px(T_XS)).text_color(c(MUTED)).child(game_pic(g, 14., cx)).child(div().min_w_0().truncate().child(k.game_name(&h.game))))
                    .children(h.grade.as_ref().map(|(g, _)| tint_pill(g.clone(), grade_tone(g))))
                    .on_click(cx.listener(move |r, _, window, cx| open_item(r, key.clone(), window, cx))),
            );
        }
        tiles = Some(wrap);
        any = true;
    } else if !shown.is_empty() {
        any = true;
        in_list = true;
        list = list.child(group_label(root.tr("find.items")));
        // (The same name in two games: the game under each tells them apart.)
        // The columns: the thing, its kinds, who carries it, how many. A narrow page drops the kinds, then the faces.
        const FACES: usize = 5;
        let (kinds_w, faces_w) = (if w >= 900. { (w * 0.26).min(340.) } else { 0. }, if w >= 620. { 150. } else { 0. });
        let vault: HashMap<i64, &crate::shell::AccountDto> = if faces_w > 0. { root.accounts().iter().map(|v| (farm::user_of(v), v)).collect() } else { HashMap::new() };
        for (i, h) in shown.iter().enumerate() {
            let pic = pic_of(h, &urls, &shared, 40., cx);
            let g = k.game(&h.game);
            let game_line = div().flex().items_center().gap(px(5.)).text_size(px(T_S)).text_color(c(MUTED)).child(game_pic(g, 14., cx)).child(div().min_w_0().truncate().child(k.game_name(&h.game)));
            let key = (h.game.clone(), h.kind.clone());
            let kinds = (kinds_w > 0.).then(|| div().w(px(kinds_w)).flex_none().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(variants_words(&all_variants(h))));
            let faces = (faces_w > 0.).then(|| {
                let mine: Vec<&&crate::shell::AccountDto> = h.owners.iter().filter_map(|o| vault.get(&o.user)).take(FACES).collect();
                let more = h.owners.len() - mine.len();
                div()
                    .w(px(faces_w))
                    .flex_none()
                    .flex()
                    .items_center()
                    .children(mine.into_iter().enumerate().map(|(n, v)| div().when(n > 0, |d| d.ml(px(-8.))).child(acc::stacked(v, 26., RAISED, cx))).collect::<Vec<_>>())
                    .when(more > 0, |d| d.child(div().ml(px(6.)).text_size(px(T_S)).font_weight(FontWeight::MEDIUM).text_color(c(MUTED)).font_features(tnum()).child(format!("+{more}"))))
            });
            list = list.child(
                result_row(("find-item", i))
                    .h(px(60.))
                    .child(thing_pic(pic, 40., false))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(div().min_w_0().truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(kind_words(&h.kind)))
                                    .children(h.grade.as_ref().map(|(g, _)| tint_pill(g.clone(), grade_tone(g)).h(px(20.)))),
                            )
                            .child(game_line),
                    )
                    .children(kinds)
                    .children(faces)
                    .child(
                        div()
                            .w(px(130.))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(1.))
                            .child(div().text_size(px(T_SEC)).line_height(px(21.)).font_weight(FontWeight::BOLD).font_features(tnum()).child(thousands(h.count as i64)))
                            .child(div().max_w_full().truncate().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(root.i18n.tv("gs.accountsN", &[("n", &h.owners.len().to_string())]))),
                    )
                    .on_click(cx.listener(move |r, _, window, cx| open_item(r, key.clone(), window, cx))),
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
            let first = !in_list;
            in_list = true;
            list = list.child(group_label(root.tr("find.accounts")).when(!first, |d| d.mt(px(4.)).border_t_1().border_color(c(LINE))));
            for (i, (u, name)) in users.into_iter().enumerate() {
                let games: Vec<String> = k.players.iter().filter(|(_, us)| us.contains(&u)).map(|(g, _)| g.clone()).collect();
                let with_bag = games.iter().filter(|g| k.size(g, u).is_some()).count();
                let face = root.accounts().iter().find(|v| farm::user_of(v) == u).map(|v| acc::stacked(v, 36., RAISED, cx).into_any_element()).unwrap_or_else(|| mark_chip("users", MUTED, 36.).into_any_element());
                let first = games.iter().find(|g| k.size(g, u).is_some()).cloned();
                list = list.child(
                    result_row(("find-user", i))
                        // (No bag to open: nothing to press.)
                        .when(first.is_none(), |d| d.cursor_default().tones(ca(WHITE, 0.), ca(WHITE, 0.)))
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
            let first = !in_list;
            in_list = true;
            list = list.child(group_label(root.tr("find.games")).when(!first, |d| d.mt(px(4.)).border_t_1().border_color(c(LINE))));
            for (i, g) in games.into_iter().enumerate() {
                let bagged = k.bagged(&g.key);
                let line = if bagged > 0 { root.i18n.tv("find.countLine", &[("k", &thousands(k.things(&g.key) as i64)), ("n", &bagged.to_string())]) } else { root.i18n.tv("find.noBagGame", &[("n", &g.accounts.to_string())]) };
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
        return no_match(root, cx);
    }
    let pager = crate::pages::pager(root, "find-pager", page, per, items.len(), false, false, |r: &mut Root, p, cx| {
        r.find.page = p;
        r.find.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }, cx);
    if grid {
        div().flex().flex_col().gap(px(8.)).children(tiles).children(pager).when(in_list, |d| d.child(list))
    } else {
        div().flex().flex_col().gap(px(8.)).when(in_list, |d| d.child(list)).children(pager)
    }
}


/// One item: who carries it and how many, beside its detail.
fn item_view(root: &Root, k: &Known, h: &Held, w: f32, now: i64, cx: &mut Context<Root>) -> Div {
    let side = w >= SIDE_FROM;
    let (urls, shared) = pictures(&[h], k, cx);
    let game_name = k.game_name(&h.game);
    let small = pic_of(h, &urls, &shared, 18., cx);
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
        .child(div().text_color(c(TEXT)).font_weight(FontWeight::SEMIBOLD).child(kind_words(&h.kind)));

    let totals = div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .gap_x(px(12.))
        .gap_y(px(4.))
        .child(div().text_size(px(T_FIG)).font_weight(FontWeight::BOLD).font_features(tnum()).child(root.i18n.tv("find.nItems", &[("n", &thousands(h.count as i64))])))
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
        // (The state under the time: side by side the column cut the pill.)
        let when = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(3.))
            .text_size(px(T_S))
            .child(div().max_w_full().truncate().child(crate::time::ago(now - o.at, &root.i18n)))
            .when(playing, |d| d.child(tint_pill(root.tr("find.playing"), OK)))
            .when(!playing && now - o.at > OLD, |d| d.child(tint_pill(root.tr("find.old"), WARN)));
        table = table.child(
            div()
                .h(px(60.))
                .flex()
                .items_center()
                .border_t_1()
                .border_color(c(LINE))
                .when(i == 0, |d| d.bg(ca(WHITE, 0.035)))
                .child(col(c_acc).flex().items_center().gap(px(10.)).child(face).child(div().min_w_0().truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(k.name(u))))
                .child(col(c_n).flex().justify_end().text_size(px(T_H)).font_weight(FontWeight::BOLD).font_features(tnum()).child(thousands(o.count as i64)))
                .when(!narrow, |d| d.child(col(c_var).truncate().text_size(px(T_S)).text_color(c(TEXT_2)).child(variants_words(&o.variants))))
                .child(col(c_at).child(when))
                .child(col(c_btn).flex().justify_end().child(Button::new(("find-open", i), root.tr("find.openBag")).small().on_click(cx.listener(move |r, _, _, cx| {
                    farm::open_bag(r, &key, u);
                    cx.notify();
                })))),
        );
    }
    // Who played the game with no bag kept: nothing is known of their things.
    let bagged: HashSet<i64> = k.sizes.get(&h.game).map(|m| m.keys().copied().collect()).unwrap_or_default();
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

    // (On a block of its own like every page's: words laid straight on a theme's picture are lost in it.)
    let left = block_of(R_L, c(RAISED)).flex_1().min_w_0().p(px(18.)).flex().flex_col().gap(px(12.)).child(crumbs).child(totals).child(table).children(note);

    // (How many and in how many accounts is said over the table beside it.)
    let detail = item_detail(root, k, h, now, false, cx);

    if side {
        div().flex().gap(px(20.)).items_start().child(left).child(block_of(R_L, c(RAISED)).w(px(SIDE_W)).flex_none().p(px(18.)).child(detail))
    } else {
        div().flex().flex_col().gap(px(16.)).child(block_of(R_L, c(RAISED)).p(px(16.)).child(detail)).child(left)
    }
}

/// An item's detail: its picture, grade, figures, variants, and the oldest bag counted.
fn item_detail(root: &Root, k: &Known, h: &Held, now: i64, figures: bool, cx: &mut Context<Root>) -> Div {
    let (urls, shared) = pictures(&[h], k, cx);
    let big = pic_of(h, &urls, &shared, 64., cx);
    let game_name = k.game_name(&h.game);
    let g = k.game(&h.game);
    let total_var = all_variants(h);
    let tile = |label: String, value: String| div().flex_1().px(px(12.)).py(px(10.)).rounded(px(R_M)).bg(ca(WHITE, 0.05)).flex().flex_col().gap(px(2.)).child(div().text_size(px(T_XS)).text_color(c(MUTED)).child(label)).child(div().text_size(px(T_GROUP)).font_weight(FontWeight::BOLD).font_features(tnum()).child(value));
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
                        .child(div().text_size(px(T_H)).font_weight(FontWeight::BOLD).child(kind_words(&h.kind)))
                        .child(div().flex().items_center().gap(px(5.)).text_size(px(T_S)).text_color(c(MUTED)).child(game_pic(g, 14., cx)).child(root.i18n.tv("find.inGame", &[("game", &game_name)])))
                        .children(h.grade.as_ref().map(|(gr, _)| div().flex().child(tint_pill(gr.clone(), grade_tone(gr))))),
                ),
        )
        .when(figures, |d| d.child(div().flex().gap(px(8.)).child(tile(root.tr("find.tileCount"), thousands(h.count as i64))).child(tile(root.tr("find.tileAccounts"), h.owners.len().to_string()))));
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
    detail
}

// ───────────────────────── the graph ─────────────────────────
// A centre and one ring round it, laid out in columns (no moving simulation): an item between its game and the
// accounts carrying it; an account before the games it played; a game before its things. A branch past `MOST` nodes
// ends in one "+N more"; any node can be made the centre, the way back kept as a trail.

/// The most nodes one branch shows.
const MOST: usize = 12;
const NODE_H: f32 = 52.;
const ROW: f32 = 80.;
const COL_GAP: f32 = 120.;
const PAD: f32 = 24.;
/// The window's height the graph doesn't get: the title bar, the page's head, its filters, the path and the buttons.
const GRAPH_CHROME: f32 = 392.;
const ZOOM_MIN: f32 = 0.25;
const ZOOM_MAX: f32 = 2.5;
/// The graph's block's padding.
const GRAPH_PAD: f32 = 16.;

/// A line from the centre to a node, with its words.
struct Link {
    node: Node,
    label: String,
}

/// A node's width: its picture and its words as wide as they are drawn (none cut), between the usual and the most.
fn node_w(n: &Node, words: &HashMap<Node, (String, String, u32)>, cx: &App) -> f32 {
    let least = match n {
        Node::Account(_) => 210.,
        Node::More(..) => 150.,
        _ => 170.,
    };
    let Some((title, under, _)) = words.get(n) else { return least };
    let text = text_w(cx, title, T_M, true).max(text_w(cx, under, T_XS, false));
    // (Side padding 12 each, the picture 32, the gap 10, and a little room.)
    (24. + 32. + 10. + text + 6.).clamp(least, NODE_MOST_W)
}

/// The widest a node gets: longer words than this are cut.
const NODE_MOST_W: f32 = 340.;

/// How wide `s` is drawn in the page's font at `size`.
fn text_w(cx: &App, s: &str, size: f32, bold: bool) -> f32 {
    if s.is_empty() {
        return 0.;
    }
    let mut f = gpui_kit::font(crate::theme::font_name());
    if bold {
        f.weight = FontWeight::BOLD;
    }
    let ts = cx.text_system();
    let id = ts.resolve_font(&f);
    s.chars().map(|ch| f32::from(ts.layout_width(id, px(size), ch))).sum::<f32>().ceil()
}

/// Where the graph starts: the item open, else the game the list is narrowed to, else every game (the one game when
/// there is only one).
fn start(root: &Root, all: &Items) -> Option<Node> {
    if let Some((g, kind)) = root.find.picked.clone() {
        return Some(Node::Item(g, kind));
    }
    if let Some(g) = root.find.game.clone() {
        return Some(Node::Game(g));
    }
    let first = all.first()?;
    Some(if all.iter().any(|h| h.game != first.game) { Node::All } else { Node::Game(first.game.clone()) })
}

fn centre(root: &Root, all: &Items) -> Option<Node> {
    root.find.trail.last().cloned().or_else(|| start(root, all))
}

/// The graph from its start again (the game picked or cleared): no centres walked, nothing picked or moved.
fn restart_graph(r: &mut Root) {
    r.find.trail.clear();
    r.find.sel = None;
    r.find.pan = None;
    r.find.wide = None;
}

/// The centre's ring: the node before it and those after it.
fn ring(root: &Root, k: &Known, all: &Items, centre: &Node) -> (Option<Link>, Vec<Link>) {
    let items = |n: u32| root.i18n.tv("find.nItems", &[("n", &thousands(n as i64))]);
    let (left, mut right): (Option<Link>, Vec<Link>) = match centre {
        Node::Item(g, kind) => {
            let h = all.iter().find(|h| h.game == *g && h.kind == *kind);
            let owners = h.map(|h| h.owners.iter().map(|o| Link { node: Node::Account(o.user), label: items(o.count) }).collect()).unwrap_or_default();
            let up = match h.and_then(|h| h.group.clone()) {
                Some(grp) => Node::Group(g.clone(), grp),
                None => Node::Game(g.clone()),
            };
            (Some(Link { node: up, label: root.tr("find.edgeHas") }), owners)
        }
        Node::Account(u) => {
            let mut games: Vec<(String, Option<usize>)> = k.players.iter().filter(|(_, us)| us.contains(u)).map(|(g, _)| (g.clone(), k.size(g, *u))).collect();
            games.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            (None, games.into_iter().map(|(g, n)| Link { node: Node::Game(g), label: n.map_or_else(|| root.tr("find.edgePlayed"), |n| items(n as u32)) }).collect())
        }
        Node::Game(g) => {
            // (A game's groups first, the most carried first; then its things in no group.)
            let mut groups: Vec<(String, u32)> = Vec::new();
            for h in all.iter().filter(|h| h.game == *g) {
                if let Some(grp) = &h.group {
                    match groups.iter_mut().find(|(x, _)| x == grp) {
                        Some((_, n)) => *n += h.count,
                        None => groups.push((grp.clone(), h.count)),
                    }
                }
            }
            groups.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let loose = all.iter().filter(|h| h.game == *g && h.group.is_none()).map(|h| Link { node: Node::Item(h.game.clone(), h.kind.clone()), label: items(h.count) });
            (None, groups.into_iter().map(|(grp, n)| Link { node: Node::Group(g.clone(), grp), label: items(n) }).chain(loose).collect())
        }
        Node::Group(g, grp) => (
            Some(Link { node: Node::Game(g.clone()), label: root.tr("find.edgeHas") }),
            all.iter().filter(|h| h.game == *g && h.group.as_ref() == Some(grp)).map(|h| Link { node: Node::Item(h.game.clone(), h.kind.clone()), label: items(h.count) }).collect(),
        ),
        Node::All => {
            // (Each game with what its bags hold, the most first.)
            let mut games: Vec<(String, u32)> = Vec::new();
            for h in all.iter() {
                match games.iter_mut().find(|(g, _)| *g == h.game) {
                    Some((_, n)) => *n += h.count,
                    None => games.push((h.game.clone(), h.count)),
                }
            }
            games.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            (None, games.into_iter().map(|(g, n)| Link { node: Node::Game(g), label: items(n) }).collect())
        }
        Node::More(..) => (None, Vec::new()),
    };
    let most = root.find.wide.as_ref().filter(|(n, _)| n == centre).map_or(MOST, |(_, n)| *n);
    if right.len() > most {
        let more = right.len() - most;
        right.truncate(most);
        let key = if let Node::Game(g) = centre { g.clone() } else { String::new() };
        right.push(Link { node: Node::More(key, more), label: String::new() });
    }
    (left, right)
}

/// A node's words, the line under them and its colour.
// (The centre and the one picked are told by their frames: the line under each says what it holds, the same wherever.)
fn node_words(root: &Root, k: &Known, all: &Items, n: &Node, _is_centre: bool, _picked: bool, now: i64, centre: &Node) -> (String, String, u32) {
    let role: Option<String> = None;
    match n {
        Node::Item(g, kind) => {
            let grade = all.iter().find(|h| h.game == *g && h.kind == *kind).and_then(|h| h.grade.as_ref().map(|(w, _)| w.clone()));
            (kind_words(kind), grade.unwrap_or_else(|| root.tr("find.itemWord")), MUTED)
        }
        Node::Game(g) => (k.game_name(g), k.bagged_words(root, g), MUTED),
        Node::Group(_, grp) => (grp.clone(), root.tr("find.groupWord"), MUTED),
        Node::More(_, m) => (root.i18n.tv("find.moreN", &[("n", &m.to_string())]), String::new(), MUTED),
        Node::All => (root.tr("find.allGames"), games_words(root, all.iter().map(|h| h.game.as_str()).collect::<HashSet<_>>().len()), MUTED),
        Node::Account(u) => {
            // (Beside an item: how fresh that bag is; else whether it plays now.)
            let game = match centre {
                Node::Item(g, _) | Node::Game(g) | Node::Group(g, _) => Some(g.clone()),
                _ => None,
            };
            let at = game.as_ref().and_then(|g| all.iter().filter(|h| h.game == *g).flat_map(|h| h.owners.iter()).find(|o| o.user == *u).map(|o| o.at));
            let playing = game.as_ref().is_some_and(|g| k.playing.contains(&(g.clone(), *u))) || (game.is_none() && k.playing.iter().any(|(_, x)| x == u));
            if let Some(r) = role {
                (k.name(*u), r, MUTED)
            } else if playing {
                (k.name(*u), root.tr("find.playing"), OK)
            } else if let Some(at) = at {
                let old = now - at > OLD;
                let words = crate::time::ago(now - at, &root.i18n);
                (k.name(*u), if old { format!("{words}, {}", root.tr("find.old").to_lowercase()) } else { words }, if old { WARN } else { MUTED })
            } else {
                (k.name(*u), root.tr("find.accountWord"), MUTED)
            }
        }
    }
}

fn line(x: f32, y: f32, w: f32, h: f32) -> Div {
    div().absolute().left(px(x)).top(px(y)).w(px(w.max(2.))).h(px(h.max(2.))).bg(ca(TEXT_2, 0.38))
}

fn edge_label(text: String, x: f32, y: f32, w: f32, z: f32) -> Div {
    div().absolute().left(px(x)).top(px(y)).w(px(w)).text_center().text_size(px(T_S * z)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).truncate().child(text)
}

#[allow(clippy::too_many_arguments)]
fn graph_view(root: &Root, k: &Known, all: &Items, w: f32, now: i64, cx: &mut Context<Root>) -> Div {
    let Some(centre) = centre(root, all) else {
        return no_match(root, cx);
    };
    let side = w >= SIDE_FROM;
    let room = if side { w - SIDE_W - 20. } else { w };
    let (left, right) = ring(root, k, all, &centre);
    let first = start(root, all);
    let sel = root.find.sel.clone().filter(|s| *s == centre || left.as_ref().is_some_and(|l| l.node == *s) || right.iter().any(|l| l.node == *s)).unwrap_or_else(|| centre.clone());

    // Each node's words, which also say how wide it is.
    let words: HashMap<Node, (String, String, u32)> = left
        .iter()
        .map(|l| &l.node)
        .chain(std::iter::once(&centre))
        .chain(right.iter().map(|l| &l.node))
        .map(|n| (n.clone(), node_words(root, k, all, n, *n == centre, *n == sel && *n != centre, now, &centre)))
        .collect();
    // Where everything stands at size 1.
    let lw = left.as_ref().map(|l| node_w(&l.node, &words, cx)).unwrap_or(0.);
    let cw = node_w(&centre, &words, cx);
    let rw = right.iter().map(|l| node_w(&l.node, &words, cx)).fold(0., f32::max);
    let cx0 = PAD + if left.is_some() { lw + COL_GAP } else { 0. };
    let rx0 = cx0 + cw + COL_GAP;
    let rows = right.len().max(1);
    let full_w = if right.is_empty() { cx0 + cw + PAD } else { rx0 + rw + PAD };
    let full_h = 2. * PAD + (rows - 1) as f32 * ROW + NODE_H;
    // Fit: the whole graph in the room, wide and tall (the window less the page's head, filters, path and buttons).
    let tall = (root.window_h.get() - GRAPH_CHROME).max(320.);
    let fit = ((room - 2. * GRAPH_PAD - 2.) / full_w).min(tall / full_h).clamp(ZOOM_MIN, 1.0);
    let z = root.find.zoom.unwrap_or(fit);
    // The frame: the room's width, as tall as the graph fitted (a short graph, a short frame), the window's room at
    // most. The graph inside is moved by a drag, made bigger or smaller by the wheel round the frame's middle.
    let (vw, vh) = (room - 2. * GRAPH_PAD - 2., (full_h * fit).clamp(240., tall));
    let centred = (((vw - full_w * z) / 2.).max(0.), ((vh - full_h * z) / 2.).max(0.));
    let pan = root.find.pan.as_ref().filter(|(n, _)| *n == centre).map(|(_, p)| *p).unwrap_or(centred);
    let cy0 = (full_h - NODE_H) / 2.;
    let ry = |i: usize| if right.len() <= 1 { cy0 } else { PAD + i as f32 * ROW };

    // The pictures of the items shown.
    let shown_items: Vec<&Held> = all.iter().filter(|h| {
        let n = Node::Item(h.game.clone(), h.kind.clone());
        n == centre || left.as_ref().is_some_and(|l| l.node == n) || right.iter().any(|l| l.node == n)
    }).map(|h| &**h).collect();
    let (urls, shared) = pictures(&shown_items, k, cx);

    let mut canvas = div().absolute().left(px(pan.0)).top(px(pan.1)).w(px(full_w * z)).h(px(full_h * z));
    // Lines first, the nodes over them.
    let mid = cy0 + NODE_H / 2.;
    if let Some(l) = &left {
        let (x1, x2) = (PAD + lw, cx0);
        canvas = canvas.child(line(x1 * z, mid * z - 1., (x2 - x1) * z, 2.)).child(edge_label(l.label.clone(), x1 * z, (mid - 22.) * z, (x2 - x1) * z, z));
    }
    if !right.is_empty() {
        let x1 = cx0 + cw;
        let bus = x1 + COL_GAP * 0.35;
        if right.len() == 1 {
            canvas = canvas.child(line(x1 * z, mid * z - 1., (rx0 - x1) * z, 2.));
        } else {
            let (top, bottom) = (ry(0) + NODE_H / 2., ry(right.len() - 1) + NODE_H / 2.);
            canvas = canvas.child(line(x1 * z, mid * z - 1., (bus - x1) * z, 2.)).child(line(bus * z - 1., top * z, 2., (bottom - top) * z));
        }
        for (i, l) in right.iter().enumerate() {
            let y = ry(i) + NODE_H / 2.;
            let from = if right.len() == 1 { x1 } else { bus };
            if right.len() > 1 {
                canvas = canvas.child(line(from * z, y * z - 1., (rx0 - from) * z, 2.));
            }
            if !l.label.is_empty() {
                canvas = canvas.child(edge_label(l.label.clone(), (from + 4.) * z, (y - 22.) * z, (rx0 - from - 8.) * z, z));
            }
        }
    }
    let mut nodes: Vec<(Node, f32, f32)> = Vec::new();
    if let Some(l) = &left {
        nodes.push((l.node.clone(), PAD, cy0));
    }
    nodes.push((centre.clone(), cx0, cy0));
    for (i, l) in right.iter().enumerate() {
        nodes.push((l.node.clone(), rx0, ry(i)));
    }
    for (i, (n, x, y)) in nodes.into_iter().enumerate() {
        let is_centre = n == centre;
        let picked = n == sel && !is_centre;
        let (title, under, tone) = words.get(&n).cloned().unwrap_or_default();
        let pic: AnyElement = match &n {
            Node::Item(g, kind) => {
                let h = all.iter().find(|h| h.game == *g && h.kind == *kind);
                let p = h.and_then(|h| pic_of(h, &urls, &shared, 32. * z, cx));
                div().size(px(32. * z)).flex_none().flex().items_center().justify_center().child(match p {
                    Some(p) => img(p).size_full().object_fit(ObjectFit::Contain).into_any_element(),
                    None => icon("tag", 16. * z, c(MUTED)).into_any_element(),
                }).into_any_element()
            }
            Node::Game(g) => game_pic(k.game(g), 30. * z, cx),
            Node::Account(u) => root.accounts().iter().find(|v| farm::user_of(v) == *u).map(|v| acc::stacked(v, 28. * z, RAISED, cx).into_any_element()).unwrap_or_else(|| mark_chip("users", MUTED, 28. * z).into_any_element()),
            Node::More(..) => mark_chip("more", MUTED, 28. * z).into_any_element(),
            Node::All => mark_chip("grid", MUTED, 28. * z).into_any_element(),
            Node::Group(..) => mark_chip("layers", MUTED, 28. * z).into_any_element(),
        };
        let click = n.clone();
        let from = centre.clone();
        let walk_first = first.clone();
        // (Placed by a frame round it: a Hot sets its own top as it rises under the mouse.)
        let spot = div().absolute().left(px(x * z)).top(px(y * z)).w(px(node_w(&n, &words, cx) * z)).h(px(NODE_H * z));
        let mut el = hot(("find-node", i))
            .size_full()
            .px(px(12. * z))
            .flex()
            .items_center()
            .gap(px(10. * z))
            .rounded(px(R_L))
            .cursor_pointer();
        el = if is_centre {
            el.tones(ca(FACE, 0.16), ca(FACE, 0.22)).border_2().border_color(c(FACE))
        } else if picked {
            el.tones(c(RAISED_2), c(RAISED_2)).border_2().border_color(c(TEXT))
        } else {
            el.tones(c(RAISED), c(RAISED_2)).border_1().border_color(c(LINE))
        };
        canvas = canvas.child(spot.child(
            el.child(pic)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(T_M * z)).line_height(px(16. * z)).font_weight(FontWeight::BOLD).truncate().child(title))
                        .when(!under.is_empty(), |d| d.child(div().text_size(px(T_XS * z)).line_height(px(15. * z)).text_color(c(tone)).truncate().child(under))),
                )
                .on_click(cx.listener(move |r, _, _, cx| {
                    if r.find.dragged {
                        return;
                    }
                    match &click {
                        // (The next nodes of the branch, here on the graph.)
                        Node::More(..) => {
                            let shown = r.find.wide.as_ref().filter(|(n, _)| *n == from).map_or(MOST, |(_, n)| *n);
                            r.find.wide = Some((from.clone(), shown + MOST));
                        }
                        // (The centre: nothing more to open.)
                        n if *n == from => {}
                        // (Any other: opened, as a graph's note opens on a click: it becomes the centre, its
                        // branches round it, and Back returns.)
                        n => walk_to(r, n.clone(), walk_first.clone()),
                    }
                    cx.notify();
                })),
        ));
    }

    // The way here: each centre, a click goes back to it.
    let mut path: Vec<Node> = root.find.trail.clone();
    if path.is_empty() {
        path.push(centre.clone());
    }
    let mut crumbs = div().flex().flex_wrap().items_center().gap(px(6.)).text_size(px(T_S)).text_color(c(MUTED));
    let last = path.len() - 1;
    for (i, n) in path.iter().enumerate() {
        let (title, ..) = node_words(root, k, all, n, false, false, now, n);
        if i > 0 {
            crumbs = crumbs.child(icon("chevronRight", 12., c(MUTED)));
        }
        crumbs = crumbs.child(if i == last {
            div().id(("find-path", i)).text_color(c(TEXT)).font_weight(FontWeight::SEMIBOLD).child(title)
        } else {
            div().id(("find-path", i)).cursor_pointer().hover(|d| d.text_color(c(TEXT))).child(title).on_click(cx.listener(move |r, _, _, cx| {
                r.find.trail.truncate(i + 1);
                r.find.sel = None;
                cx.notify();
            }))
        });
    }

    let count = 1 + usize::from(left.is_some()) + right.len();
    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
        .child(Button::new("find-zoom-out", "−").small().on_click(cx.listener({
            let centre = centre.clone();
            move |r, _, _, cx| {
                zoom_to(r, &centre, z, z / 1.2, pan, (vw / 2., vh / 2.));
                cx.notify();
            }
        })))
        .child(Button::new("find-zoom-in", "+").small().on_click(cx.listener({
            let centre = centre.clone();
            move |r, _, _, cx| {
                zoom_to(r, &centre, z, z * 1.2, pan, (vw / 2., vh / 2.));
                cx.notify();
            }
        })))
        .child(Button::new("find-fit", root.tr("find.fit")).small().on_click(cx.listener(|r, _, _, cx| {
            r.find.zoom = None;
            r.find.pan = None;
            cx.notify();
        })))
        .child(Button::new("find-home", root.tr("find.home")).small().on_click(cx.listener(|r, _, _, cx| {
            r.find.trail.clear();
            r.find.sel = None;
            cx.notify();
        })))
        .when(root.find.trail.len() > 1, |d| {
            d.child(Button::new("find-back", root.tr("find.back")).small().on_click(cx.listener(|r, _, _, cx| {
                r.find.trail.pop();
                r.find.sel = None;
                cx.notify();
            })))
        })
        ;

    // (Its own width, the room beside the detail: a wide graph scrolls sideways in it instead of widening the page.)
    let (wheel_at, down_at) = (centre.clone(), centre.clone());
    let at = root.find.board_at.clone();
    let board = div()
        .id("find-board")
        .relative()
        .w(px(vw))
        .h(px(vh))
        .overflow_hidden()
        .cursor(if root.find.drag.is_some() { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
        .child(canvas)
        .child(gpui::canvas(move |b, _, _| at.set(Some(b.origin)), |_, _, _, _| {}).absolute().inset_0())
        .on_scroll(cx.listener(move |r, ev: &ScrollEvent, _, cx| {
            let dy = f32::from(ev.delta.pixel_delta(px(16.)).y);
            if dy.abs() < 0.01 {
                return;
            }
            cx.stop_propagation();
            // (Round the spot under the mouse, as a map does; the frame's middle when its place isn't known yet.)
            let spot = r.find.board_at.get().map_or((vw / 2., vh / 2.), |o| (f32::from(ev.position.x - o.x), f32::from(ev.position.y - o.y)));
            zoom_to(r, &wheel_at, z, z * (1. + dy * 0.0025).clamp(0.5, 2.), pan, spot);
            cx.notify();
        }))
        .on_mouse_down(MouseButton::Left, cx.listener(move |r, ev: &MouseDownEvent, _, _| {
            r.find.drag = Some((ev.position, pan));
            r.find.dragged = false;
            if r.find.pan.as_ref().is_none_or(|(n, _)| *n != down_at) {
                r.find.pan = Some((down_at.clone(), pan));
            }
        }))
        .on_mouse_move(cx.listener(|r, ev: &MouseMoveEvent, _, cx| {
            let Some((from, at)) = r.find.drag else { return };
            if ev.pressed_button != Some(MouseButton::Left) {
                r.find.drag = None;
                cx.notify();
                return;
            }
            let (dx, dy) = (f32::from(ev.position.x - from.x), f32::from(ev.position.y - from.y));
            if dx.abs() + dy.abs() > 4. {
                r.find.dragged = true;
            }
            if r.find.dragged
                && let Some((_, p)) = r.find.pan.as_mut()
            {
                *p = (at.0 + dx, at.1 + dy);
                cx.notify();
            }
        }))
        .on_mouse_up(MouseButton::Left, cx.listener(|r, _, _, cx| {
            r.find.drag = None;
            cx.notify();
        }))
        .on_mouse_up_out(MouseButton::Left, cx.listener(|r, _, _, cx| {
            r.find.drag = None;
            r.find.dragged = false;
            cx.notify();
        }));
    // (The path, the graph, its buttons and note on one block like every page's: laid straight on a theme's picture
    // the lines and words were lost in it.)
    let left_col = block_of(R_L, c(RAISED)).w(px(room)).flex_none().min_w_0().p(px(GRAPH_PAD)).flex().flex_col().gap(px(12.)).child(crumbs).child(board).child(controls);
    let detail = node_detail(root, k, all, &sel, &centre, now, cx);
    if side {
        div().flex().gap(px(20.)).items_start().child(left_col).child(block_of(R_L, c(RAISED)).w(px(SIDE_W)).flex_none().p(px(18.)).child(detail))
    } else {
        div().flex().flex_col().gap(px(16.)).child(left_col).child(block_of(R_L, c(RAISED)).p(px(16.)).child(detail))
    }
}

/// The graph made `to` big (from `z`), the point `(mx, my)` of the frame staying on the same spot of it.
fn zoom_to(r: &mut Root, centre: &Node, z: f32, to: f32, pan: (f32, f32), (mx, my): (f32, f32)) {
    let to = to.clamp(ZOOM_MIN, ZOOM_MAX);
    let k = to / z;
    r.find.zoom = Some(to);
    r.find.pan = Some((centre.clone(), (mx - (mx - pan.0) * k, my - (my - pan.1) * k)));
}

/// The graph centred on `to`: a step on the way (the start becomes the first one, so Back returns to it).
fn walk_to(r: &mut Root, to: Node, first: Option<Node>) {
    if r.find.trail.is_empty()
        && let Some(s) = first
    {
        r.find.trail.push(s);
    }
    r.find.trail.push(to);
    r.find.sel = None;
}

/// The picked node's detail, with what can be done from it.
fn node_detail(root: &Root, k: &Known, all: &Items, n: &Node, centre: &Node, now: i64, cx: &mut Context<Root>) -> Div {
    let first = start(root, all);
    let make_centre = (n != centre).then(|| {
        let to = n.clone();
        let first = first.clone();
        Button::new("find-make-centre", root.tr("find.makeCenter")).on_click(cx.listener(move |r, _, _, cx| {
            walk_to(r, to.clone(), first.clone());
            cx.notify();
        }))
    });
    let tile = |label: String, value: String| div().flex_1().px(px(12.)).py(px(10.)).rounded(px(R_M)).bg(ca(WHITE, 0.05)).flex().flex_col().gap(px(2.)).child(div().text_size(px(T_XS)).text_color(c(MUTED)).child(label)).child(div().text_size(px(T_GROUP)).font_weight(FontWeight::BOLD).font_features(tnum()).child(value));
    let mut out = div().flex().flex_col().gap(px(16.));
    let mut buttons = div().flex().flex_col().gap(px(8.));
    match n {
        Node::Item(g, kind) => {
            let Some(h) = all.iter().find(|h| h.game == *g && h.kind == *kind) else { return out };
            out = out.child(item_detail(root, k, h, now, true, cx));
            let mut owners = div().flex().flex_col().gap(px(8.)).child(div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(root.tr("find.inBagsOf")));
            for o in h.owners.iter().take(8) {
                let face = root.accounts().iter().find(|v| farm::user_of(v) == o.user).map(|v| acc::stacked(v, 26., RAISED, cx).into_any_element()).unwrap_or_else(|| mark_chip("users", MUTED, 26.).into_any_element());
                owners = owners.child(div().flex().items_center().gap(px(10.)).text_size(px(T_M)).child(face).child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(k.name(o.user))).child(div().flex_none().font_features(tnum()).child(root.i18n.tv("find.nItems", &[("n", &thousands(o.count as i64))]))));
            }
            out = out.child(owners);
            if let Some(o) = h.owners.first() {
                let (key, u) = (h.game.clone(), o.user);
                buttons = buttons.child(Button::new("find-node-open", root.i18n.tv("find.openBagOf", &[("game", &k.game_name(&h.game)), ("name", &k.name(o.user))])).primary().on_click(cx.listener(move |r, _, _, cx| {
                    farm::open_bag(r, &key, u);
                    cx.notify();
                })));
            }
            let key = (h.game.clone(), h.kind.clone());
            buttons = buttons.child(Button::new("find-node-list", root.tr("find.seeHolders")).on_click(cx.listener(move |r, _, _, cx| {
                r.find.picked = Some(key.clone());
                r.find.view = View::List;
                cx.notify();
            })));
        }
        Node::Account(u) => {
            let face = root.accounts().iter().find(|v| farm::user_of(v) == *u).map(|v| acc::stacked(v, 56., RAISED, cx).into_any_element()).unwrap_or_else(|| mark_chip("users", MUTED, 56.).into_any_element());
            let games: Vec<(String, Option<usize>)> = k.players.iter().filter(|(_, us)| us.contains(u)).map(|(g, _)| (g.clone(), k.size(g, *u))).collect();
            let bagged = games.iter().filter(|(_, n)| n.is_some()).count();
            out = out.child(div().flex().items_center().gap(px(12.)).child(face).child(div().min_w_0().flex().flex_col().gap(px(4.)).child(div().text_size(px(T_H)).font_weight(FontWeight::BOLD).truncate().child(k.name(*u)))
                .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(if bagged > 0 { root.i18n.tv("find.bagsIn", &[("n", &bagged.to_string())]) } else { root.tr("find.noBagYet") }))));
            let mut list = div().flex().flex_col().gap(px(8.)).child(div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(root.tr("find.playedGames")));
            for (g, n) in games.iter().take(10) {
                list = list.child(div().flex().items_center().gap(px(10.)).text_size(px(T_M)).child(game_pic(k.game(g), 24., cx)).child(div().flex_1().min_w_0().truncate().child(k.game_name(g))).child(div().flex_none().font_features(tnum()).text_color(c(if n.is_some() { TEXT } else { MUTED })).child(n.map_or_else(|| root.tr("find.edgePlayed"), |n| root.i18n.tv("find.nItems", &[("n", &thousands(n as i64))])))));
            }
            out = out.child(list);
            let target = match centre {
                Node::Item(g, _) | Node::Game(g) | Node::Group(g, _) if games.iter().any(|(x, n)| x == g && n.is_some()) => Some(g.clone()),
                _ => games.iter().find(|(_, n)| n.is_some()).map(|(g, _)| g.clone()),
            };
            if let Some(g) = target {
                let u = *u;
                buttons = buttons.child(Button::new("find-node-open", root.i18n.tv("find.openBagOf", &[("game", &k.game_name(&g)), ("name", &k.name(u))])).primary().on_click(cx.listener(move |r, _, _, cx| {
                    farm::open_bag(r, &g, u);
                    cx.notify();
                })));
            }
        }
        Node::Game(g) => {
            out = out
                .child(div().flex().items_center().gap(px(12.)).child(game_pic(k.game(g), 56., cx)).child(div().min_w_0().flex().flex_col().gap(px(4.)).child(div().text_size(px(T_H)).font_weight(FontWeight::BOLD).truncate().child(k.game_name(g))).child(div().text_size(px(T_S)).text_color(c(MUTED)).child(k.bagged_words(root, g)))))
                .child(div().flex().gap(px(8.)).child(tile(root.tr("find.tileCount"), thousands(k.things(g) as i64))).child(tile(root.tr("find.tileAccounts"), k.bagged(g).to_string())));
            let key = g.clone();
            buttons = buttons.child(Button::new("find-node-filter", root.tr("find.filterGame")).on_click(cx.listener(move |r, _, _, cx| {
                r.find.game = Some(key.clone());
                r.find.view = View::List;
                r.find.page = 0;
                cx.notify();
            })));
        }
        Node::Group(g, grp) => {
            let mine: Vec<&Held> = all.iter().filter(|h| h.game == *g && h.group.as_ref() == Some(grp)).map(|h| &**h).collect();
            let count: u32 = mine.iter().map(|h| h.count).sum();
            out = out
                .child(div().flex().items_center().gap(px(12.)).child(mark_chip("layers", MUTED, 56.)).child(div().min_w_0().flex().flex_col().gap(px(4.)).child(div().text_size(px(T_H)).font_weight(FontWeight::BOLD).truncate().child(grp.clone())).child(div().text_size(px(T_S)).text_color(c(MUTED)).truncate().child(k.game_name(g)))))
                .child(div().flex().gap(px(8.)).child(tile(root.tr("find.tileCount"), thousands(count as i64))).child(tile(root.tr("find.tileKinds"), thousands(mine.len() as i64))));
        }
        Node::All => {
            let total: usize = k.games.iter().map(|g| k.things(&g.key)).sum();
            out = out
                .child(div().flex().items_center().gap(px(12.)).child(mark_chip("grid", MUTED, 56.)).child(div().min_w_0().flex().flex_col().gap(px(4.)).child(div().text_size(px(T_H)).font_weight(FontWeight::BOLD).truncate().child(root.tr("find.allGames"))).child(div().text_size(px(T_S)).text_color(c(MUTED)).child(games_words(root, all.iter().map(|h| h.game.as_str()).collect::<HashSet<_>>().len())))))
                .child(div().flex().gap(px(8.)).child(tile(root.tr("find.tileCount"), thousands(total as i64))));
        }
        Node::More(..) => {}
    }
    out.child(buttons.children(make_centre))
}

/// An item's name as shown (a game's own key "can_haste" as words).
fn kind_words(kind: &str) -> String {
    game_stats::items::kind_shown(kind)
}

fn games_words(root: &Root, n: usize) -> String {
    if n == 1 { root.tr("find.nGames1") } else { root.i18n.tv("find.nGames", &[("n", &n.to_string())]) }
}
