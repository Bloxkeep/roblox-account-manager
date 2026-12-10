// Game stats as a hub (farm.rs draws the numbers): the games tracked and the Community down the left, each game
// opening its own page; a game's own setup, listed as Airtable lists the fields a table could show ("Hide fields": a
// switch on each, its name and type beside it); and the Community, setups players share, listed as Modrinth lists
// mods (picture, title "by" its maker, a line about it, its tags, and on the right how often it was taken and liked
// and how recent it is).
use std::cell::{Cell, RefCell};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{prelude::*, *};

use crate::game_stats::{hub, setup};
use crate::{ask::reply, images, kit::*, shell::Root, theme::*};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Stats,
    Edit,
    Hub,
}

/// Rows of a game's setup list a page.
const EDIT_ROWS: usize = 40;

type HubGames = Vec<(hub::HubGame, Option<String>)>;

#[derive(Default)]
struct HubState {
    /// The games in the Community (with their pictures), asked once a visit.
    games: Option<Result<HubGames, String>>,
    games_busy: bool,
    /// The game picked (None: all games), and newest first rather than most used.
    place: Option<i64>,
    newest: bool,
    list: Option<(Option<i64>, bool, Result<Vec<hub::Shared>, String>)>,
    list_busy: bool,
    /// A setup being taken, liked, reported…
    busy: Option<i64>,
}

type Boxed = RefCell<Option<Entity<InputState>>>;

thread_local! {
    static VIEW: Cell<View> = const { Cell::new(View::Stats) };
    static SEARCH: Boxed = const { RefCell::new(None) };
    static NAME: Boxed = const { RefCell::new(None) };
    /// The stat being renamed (its path) and the game it's in.
    static RENAMING: RefCell<Option<(i64, String)>> = const { RefCell::new(None) };
    static TITLE: Boxed = const { RefCell::new(None) };
    static AUTHOR: Boxed = const { RefCell::new(None) };
    static NOTE: Boxed = const { RefCell::new(None) };
    static SHARING: Cell<bool> = const { Cell::new(false) };
    static SHARE_BUSY: Cell<bool> = const { Cell::new(false) };
    static EDIT_PAGE: Cell<usize> = const { Cell::new(0) };
    static HUB: RefCell<HubState> = RefCell::new(HubState::default());
}

fn entity(cell: &'static std::thread::LocalKey<Boxed>) -> Option<Entity<InputState>> {
    cell.with(|c| c.borrow().clone())
}

pub fn view() -> View {
    // (A shot opens on the view it names, once.)
    #[cfg(feature = "shot")]
    {
        thread_local!(static SHOT: Cell<bool> = const { Cell::new(false) });
        if !SHOT.with(|s| s.replace(true)) {
            match std::env::var("BLOXKEEP_SHOT_GS_VIEW").as_deref() {
                Ok("edit") => VIEW.with(|x| x.set(View::Edit)),
                Ok("hub") => VIEW.with(|x| x.set(View::Hub)),
                Ok("share") => {
                    VIEW.with(|x| x.set(View::Edit));
                    SHARING.with(|x| x.set(true));
                }
                _ => {}
            }
        }
    }
    VIEW.with(Cell::get)
}

pub fn go(v: View) {
    VIEW.with(|x| x.set(v));
    EDIT_PAGE.with(|p| p.set(0));
    SHARING.with(|s| s.set(false));
    RENAMING.with(|r| r.borrow_mut().take());
}

/// The boxes the page types in, made the first time it is shown.
pub fn settle(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if r.page != crate::pages::Page::Farm || SEARCH.with(|s| s.borrow().is_some()) {
        return;
    }
    let search = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("gs.findNumber")));
    cx.subscribe(&search, |_: &mut Root, _, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::Change) {
            EDIT_PAGE.with(|p| p.set(0));
            cx.notify();
        }
    })
    .detach();
    SEARCH.with(|s| *s.borrow_mut() = Some(search));
    let name = cx.new(|cx| InputState::new(window, cx));
    cx.subscribe(&name, |r: &mut Root, e, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
            let words = e.read(cx).value().trim().to_string();
            finish_rename(r, words, cx);
        }
    })
    .detach();
    NAME.with(|s| *s.borrow_mut() = Some(name));
    let title = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("gs.shareTitleHint")));
    TITLE.with(|s| *s.borrow_mut() = Some(title));
    // (The name it's on the alts board under, to start with.)
    let board = r.state.get("boardName").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
    let author = cx.new(|cx| {
        let mut st = InputState::new(window, cx).placeholder(r.tr("gs.shareAuthorHint"));
        st.set_value(board, window, cx);
        st
    });
    AUTHOR.with(|s| *s.borrow_mut() = Some(author));
    let note = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("gs.shareNoteHint")));
    NOTE.with(|s| *s.borrow_mut() = Some(note));
}

// ───────────────────────── the column on the left ─────────────────────────

/// A game in the column: its key, its words, its picture, how many accounts and how many play it now, not tracked.
pub struct Item {
    pub key: String,
    pub name: String,
    pub icon: Option<String>,
    pub accounts: usize,
    pub playing: usize,
    pub muted: bool,
}

/// The column's width, beside the page (its padding inside).
pub const RAIL_W: f32 = 248.;

/// A line in the column (Umami's / Tremor's left column): its picture, its name on up to two lines and a line under
/// it; the one shown on the theme's raised ground.
fn rail_item(id: impl Into<ElementId>, on: bool) -> Hot {
    hot(id)
        .w_full()
        .px(px(10.))
        .py(px(8.))
        .rounded(px(R_M))
        .flex()
        .items_center()
        .gap(px(11.))
        .cursor_pointer()
        .tones(if on { c(RAISED_2) } else { ca(WHITE, 0.) }, if on { c(RAISED_2) } else { c(RAISED) })
}

/// A line's words: its name (two lines at most) and what is under it.
fn rail_words(name: String, under: Div) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(1.))
        .child(div().text_size(px(T_M)).line_height(px(17.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).line_clamp(2).child(name))
        .child(under.text_size(px(T_S)).line_height(px(16.)).text_color(c(MUTED)))
}

/// The games tracked, then the Community. `side`: the column beside the page (its title over it, the list scrolling,
/// the Community at its foot); else a plain list over the page. `picked`: the game shown; `set_game` picks another.
pub fn rail(root: &Root, items: &[Item], picked: Option<&str>, side: bool, set_game: impl Fn(&str) + Clone + 'static, cx: &mut Context<Root>) -> Div {
    let v = view();
    let mut list = div().id("gs-rail-list").flex().flex_col().gap(px(2.));
    if side {
        list = list.flex_1().min_h_0().overflow_y_scroll();
    }
    for (i, g) in items.iter().enumerate() {
        let on = v != View::Hub && picked == Some(g.key.as_str());
        let key = g.key.clone();
        let set = set_game.clone();
        let pic = g.icon.as_deref().and_then(|u| images::pic_sq(u, 36., cx));
        let under = div()
            .flex()
            .gap(px(8.))
            .overflow_hidden()
            .child(div().flex_none().child(root.i18n.tv("gs.accountsN", &[("n", &g.accounts.to_string())])))
            .when(g.playing > 0, |d| d.child(div().flex_none().text_color(c(OK)).child(root.i18n.tv("gs.playingN", &[("n", &g.playing.to_string())]))));
        list = list.child(
            rail_item(("gs-rail", i), on)
                .when(g.muted, |d| d.opacity(0.55))
                .child(match pic {
                    Some(p) => img(p).size(px(36.)).flex_none().rounded(px(9.)).object_fit(ObjectFit::Cover).into_any_element(),
                    None => mark_chip("trendUp", MUTED, 36.).into_any_element(),
                })
                .child(rail_words(g.name.clone(), under))
                .on_click(cx.listener(move |_, _, _, cx| {
                    set(&key);
                    if view() != View::Stats {
                        go(View::Stats);
                    }
                    cx.notify();
                })),
        );
    }
    if items.is_empty() {
        list = list.child(div().px(px(10.)).py(px(6.)).text_size(px(T_S)).text_color(c(DIM)).child(root.tr("gs.noGamesYet")));
    }
    let hub_on = v == View::Hub;
    let community = rail_item("gs-rail-hub", hub_on)
        .child(div().size(px(36.)).flex_none().rounded(px(9.)).bg(c(RAISED)).flex().items_center().justify_center().child(icon("globe", 18., if hub_on { c(FACE) } else { c(TEXT_2) })))
        .child(rail_words(root.tr("gs.community"), div().truncate().child(root.tr("gs.communityShort"))))
        .on_click(cx.listener(|r, _, _, cx| {
            go(View::Hub);
            load_hub(r, false, cx);
            cx.notify();
        }));
    let label = div().px(px(10.)).pt(px(4.)).pb(px(6.)).text_size(px(T_XS)).font_weight(FontWeight::SEMIBOLD).text_color(c(DIM)).child(root.tr("gs.games").to_uppercase());
    if !side {
        return div().w_full().flex().flex_col().gap(px(2.)).child(label).child(list).child(div().mt(px(6.)).child(community));
    }
    div()
        .w(px(RAIL_W))
        .flex_none()
        .h_full()
        .px(px(14.))
        .pt(px(22.))
        .pb(px(14.))
        .border_r_1()
        .border_color(c(LINE))
        .flex()
        .flex_col()
        .child(div().px(px(10.)).pb(px(14.)).text_size(px(20.)).line_height(px(24.)).font_weight(FontWeight::BOLD).child(root.tr("gs.title")))
        .child(label)
        .child(list)
        .child(div().mt(px(8.)).pt(px(8.)).border_t_1().border_color(c(LINE)).child(community))
}

// ───────────────────────── a game's own setup ─────────────────────────

fn kind_guess(seen: &setup::Seen) -> &'static str {
    let lower = setup::name_for(seen).to_lowercase();
    if seen.value.is_none() {
        "text"
    } else if ["level", "wave", "stage", "rank", "rebirth"].iter().any(|w| lower.contains(w)) {
        "progress"
    } else if !lower.contains("/s") && (seen.text.contains('$') || ["money", "cash", "coin", "gem", "gold", "token"].iter().any(|w| lower.contains(w))) {
        "currency"
    } else {
        "number"
    }
}

/// On: tracked (Bloxkeep's own find not hidden, or the player's pick).
fn is_on(s: &setup::Setup, seen: &setup::Seen) -> bool {
    s.pick(&seen.path).is_some() || (seen.auto && s.auto && !s.hide.contains(&seen.path))
}

fn change(place: i64, r: &mut Root, f: impl FnOnce(&mut setup::Setup), cx: &mut Context<Root>) {
    let mut s = setup::load(place);
    let before = s.clone();
    f(&mut s);
    if s == before {
        return;
    }
    // A taken setup the player changes is theirs now.
    s.from = None;
    if s.stats.len() > setup::MOST_STATS {
        r.say(r.i18n.tv("gs.tooMany", &[("n", &setup::MOST_STATS.to_string())]), "bad");
        return;
    }
    if let Err(e) = setup::save(&s) {
        r.say(e, "bad");
    }
    cx.notify();
}

fn toggle(place: i64, seen: setup::Seen, on: bool, r: &mut Root, cx: &mut Context<Root>) {
    change(
        place,
        r,
        |s| {
            if on {
                s.hide.retain(|p| *p != seen.path);
                if !(seen.auto && s.auto) && s.pick(&seen.path).is_none() {
                    s.stats.push(setup::Pick { path: seen.path.clone(), name: setup::name_for(&seen), kind: Some(kind_guess(&seen).into()) });
                }
            } else {
                s.stats.retain(|p| p.path != seen.path);
                if seen.auto && !s.hide.contains(&seen.path) {
                    s.hide.push(seen.path.clone());
                }
            }
        },
        cx,
    );
}

fn set_kind(place: i64, seen: setup::Seen, kind: String, r: &mut Root, cx: &mut Context<Root>) {
    change(
        place,
        r,
        |s| match s.stats.iter_mut().find(|p| p.path == seen.path) {
            Some(p) => p.kind = Some(kind),
            None => s.stats.push(setup::Pick { path: seen.path.clone(), name: setup::name_for(&seen), kind: Some(kind) }),
        },
        cx,
    );
}

fn start_rename(place: i64, path: String, now: String, window: &mut Window, cx: &mut Context<Root>) {
    let Some(e) = entity(&NAME) else { return };
    RENAMING.with(|x| *x.borrow_mut() = Some((place, path)));
    e.update(cx, |st, cx| {
        st.set_value(now, window, cx);
        st.focus(window, cx);
    });
    cx.notify();
}

fn finish_rename(r: &mut Root, words: String, cx: &mut Context<Root>) {
    let Some((place, path)) = RENAMING.with(|x| x.borrow_mut().take()) else { return };
    let words: String = words.chars().take(setup::MOST_NAME).collect();
    if words.is_empty() {
        cx.notify();
        return;
    }
    let seen = setup::seen(place).and_then(|s| s.stats.into_iter().find(|x| x.path == path));
    change(
        place,
        r,
        |s| match s.stats.iter_mut().find(|p| p.path == path) {
            Some(p) => p.name = words,
            None => s.stats.push(setup::Pick { path: path.clone(), name: words, kind: seen.as_ref().map(|x| kind_guess(x).to_owned()) }),
        },
        cx,
    );
    cx.notify();
}

const KIND_WORDS: [(&str, &str); 4] = [("number", "gs.kindNumber"), ("currency", "gs.kindMoney"), ("progress", "gs.kindProgress"), ("text", "gs.kindText")];

/// The buttons on a game's page: its setup, and sharing it.
pub fn game_buttons(root: &Root, cx: &mut Context<Root>) -> Div {
    div().flex().items_center().gap(px(8.)).child(Button::new("gs-customize", root.tr("gs.customize")).icon("sliders").on_click(cx.listener(|_, _, _, cx| {
        go(View::Edit);
        cx.notify();
    })))
    .child(Button::new("gs-share-open", root.tr("gs.share")).icon("link").on_click(cx.listener(|_, _, _, cx| {
        go(View::Edit);
        SHARING.with(|x| x.set(true));
        cx.notify();
    })))
}

/// A game's setup: everything the collector sees in it, each with a switch, its name (the player's, or found) and kind.
pub fn editor(root: &Root, place: i64, game: &str, w: f32, cx: &mut Context<Root>) -> Div {
    let s = setup::load(place);
    let seen = setup::seen(place);
    let back = Button::new("gs-edit-back", root.tr("gs.backToStats")).icon("chevronLeft").quiet().on_click(cx.listener(|_, _, _, cx| {
        go(View::Stats);
        cx.notify();
    }));
    let head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .child(back)
        .child(
            div()
                .flex_1()
                .min_w(px(200.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(root.i18n.tv("gs.editTitle", &[("game", game)])))
                .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("gs.editNote"))),
        )
        .when(s.from.is_some(), |d| d.child(tint_pill(root.tr("gs.fromCommunity"), OK)))
        .child(Button::new("gs-edit-share", root.tr("gs.share")).icon("link").on_click(cx.listener(|_, _, _, cx| {
            SHARING.with(|x| x.set(!x.get()));
            cx.notify();
        })));
    let mut page = div().flex().flex_col().gap(px(14.)).child(head);
    if SHARING.with(Cell::get) {
        page = page.child(share_form(root, place, game, &s, cx));
    }
    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .children(entity(&SEARCH).map(|e| div().w(px(300.)).child(field(&e, Some("search")))))
        .child(div().flex_1())
        .when(!s.is_plain(), |d| {
            d.child(Button::new("gs-edit-reset", root.tr("gs.resetSetup")).quiet().icon("history").on_click(cx.listener(move |r, _, _, cx| {
                if let Err(e) = setup::save(&setup::Setup::new(place)) {
                    r.say(e, "bad");
                }
                cx.notify();
            })))
        })
        .child(div().flex().items_center().gap(px(8.)).text_size(px(T_S)).text_color(c(TEXT_2)).child(root.tr("gs.keepFound")).child(Switch::new("gs-auto", s.auto).on_toggle({
            let this = cx.entity().downgrade();
            move |on, _, cx| {
                let on = *on;
                let _ = this.update(cx, |r, cx| change(place, r, |s| s.auto = on, cx));
            }
        })));
    page = page.child(controls);
    let Some(seen) = seen else {
        return page.child(
            div()
                .py(px(40.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .child(mark_chip("search", MUTED, 40.))
                .child(div().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).child(root.tr("gs.seenNoneTitle")))
                .child(div().max_w(px(460.)).text_center().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gs.seenNoneText"))),
        );
    };
    let q = entity(&SEARCH).map(|e| input_text(&e, cx).to_lowercase()).unwrap_or_default();
    let mut rows: Vec<setup::Seen> = seen
        .stats
        .into_iter()
        .filter(|x| x.visible != Some(false) || is_on(&s, x))
        .filter(|x| q.is_empty() || x.path.to_lowercase().contains(&q) || x.text.to_lowercase().contains(&q) || s.pick(&x.path).is_some_and(|p| p.name.to_lowercase().contains(&q)))
        .collect();
    // Tracked first, then values under the player, then what's on the screens.
    rows.sort_by_key(|x| (!is_on(&s, x), x.from != "value"));
    let total = rows.len();
    let at = EDIT_PAGE.with(Cell::get).min(total.saturating_sub(1) / EDIT_ROWS);
    let on_n = rows.iter().filter(|x| is_on(&s, x)).count();
    let (kind_w, now_w) = (if w > 900. { 330. } else { 0. }, 170.);
    let mut list = div().flex().flex_col().rounded(px(R_L)).border_1().border_color(c(LINE)).overflow_hidden().child(
        div()
            .h(px(34.))
            .px(px(14.))
            .flex()
            .items_center()
            .gap(px(12.))
            .bg(ca(WHITE, 0.03))
            .text_size(px(T_S))
            .text_color(c(MUTED))
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().w(px(44.)).child(root.i18n.tv("gs.onCount", &[("n", &on_n.to_string())])))
            .child(div().flex_1().min_w_0().child(root.tr("gs.colName")))
            .when(kind_w > 0., |d| d.child(div().w(px(kind_w)).child(root.tr("gs.colKind"))))
            .child(div().w(px(now_w)).child(root.tr("gs.colNow"))),
    );
    if total == 0 {
        list = list.child(div().py(px(24.)).text_center().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gs.noMatch")));
    }
    let renaming = RENAMING.with(|x| x.borrow().clone());
    for (i, x) in rows.into_iter().skip(at * EDIT_ROWS).take(EDIT_ROWS).enumerate() {
        let on = is_on(&s, &x);
        let pick = s.pick(&x.path).cloned();
        let name = pick.as_ref().map(|p| p.name.clone()).unwrap_or_else(|| setup::name_for(&x));
        let kind = pick.as_ref().and_then(|p| p.kind.clone()).or_else(|| x.found.clone()).unwrap_or_else(|| kind_guess(&x).to_owned());
        let editing = renaming.as_ref().is_some_and(|(p, path)| *p == place && *path == x.path);
        let name_cell: AnyElement = if editing {
            entity(&NAME).map(|e| field(&e, None).into_any_element()).unwrap_or_else(|| div().into_any_element())
        } else {
            let (path, now) = (x.path.clone(), name.clone());
            div()
                .id(("gs-name", i))
                .flex()
                .items_center()
                .gap(px(6.))
                .min_w_0()
                .cursor_pointer()
                .child(div().truncate().text_color(c(if on { TEXT } else { TEXT_2 })).font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).child(crate::game_stats::label(&name)))
                .when(x.from == "value", |d| d.child(div().flex_none().text_size(px(T_XS)).text_color(c(DIM)).child(root.tr("gs.fromValue"))))
                .child(icon("edit", 13., c(DIM)))
                .on_click(cx.listener(move |_, _, window, cx| start_rename(place, path.clone(), now.clone(), window, cx)))
                .into_any_element()
        };
        let kinds = KIND_WORDS
            .iter()
            .fold(Segmented::new(("gs-kind", i), kind.clone()), |seg, (k, w)| seg.item(*k, root.tr(w)))
            .on_select({
                let this = cx.entity().downgrade();
                let seen = x.clone();
                move |v, _, cx| {
                    let (v, seen) = (v.to_string(), seen.clone());
                    let _ = this.update(cx, |r, cx| set_kind(place, seen, v, r, cx));
                }
            });
        let switch = Switch::new(("gs-on", i), on).on_toggle({
            let this = cx.entity().downgrade();
            let seen = x.clone();
            move |v, _, cx| {
                let (v, seen) = (*v, seen.clone());
                let _ = this.update(cx, |r, cx| toggle(place, seen, v, r, cx));
            }
        });
        list = list.child(
            div()
                .min_h(px(46.))
                .px(px(14.))
                .py(px(6.))
                .flex()
                .items_center()
                .gap(px(12.))
                .border_t_1()
                .border_color(c(LINE))
                .text_size(px(T_M))
                .child(div().w(px(44.)).child(switch))
                .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(name_cell).when(!editing, |d| d.child(div().truncate().text_size(px(T_XS)).text_color(c(MUTED)).child(setup::where_words(&x.path)))))
                .when(kind_w > 0., |d| d.child(div().w(px(kind_w)).when(on, |d| d.child(kinds))))
                .child(div().w(px(now_w)).truncate().font_family("Cascadia Mono").text_size(px(T_S)).text_color(c(TEXT_2)).child(x.text.clone())),
        );
    }
    page = page.child(list);
    if let Some(p) = crate::pages::pager(
        root,
        "gs-edit-pager",
        at,
        EDIT_ROWS,
        total,
        false,
        false,
        |_, n, cx| {
            EDIT_PAGE.with(|p| p.set(n));
            cx.notify();
        },
        cx,
    ) {
        page = page.child(p);
    }
    page
}

fn share_form(root: &Root, place: i64, game: &str, s: &setup::Setup, cx: &mut Context<Root>) -> Div {
    let busy = SHARE_BUSY.with(Cell::get);
    let empty = s.stats.is_empty() && s.hide.is_empty();
    let game = game.to_owned();
    let box_of = |cell: &'static std::thread::LocalKey<Boxed>, label: String| {
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .flex_1()
            .min_w(px(220.))
            .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(label))
            .children(entity(cell).map(|e| field(&e, None)))
    };
    surface()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(div().text_size(px(T_M)).text_color(if empty { c(WARN) } else { c(TEXT_2) }).child(root.tr(if empty { "gs.shareNothing" } else { "gs.shareNote" })))
        .child(div().flex().flex_wrap().gap(px(12.)).child(box_of(&TITLE, root.tr("gs.shareTitle"))).child(box_of(&AUTHOR, root.tr("gs.shareAuthor"))))
        .child(box_of(&NOTE, root.tr("gs.shareNoteLabel")))
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(Button::new("gs-share-cancel", root.tr("gs.cancel")).quiet().on_click(cx.listener(|_, _, _, cx| {
                    SHARING.with(|x| x.set(false));
                    cx.notify();
                })))
                .child(Button::new("gs-share-go", root.tr(if busy { "gs.sharing" } else { "gs.shareGo" })).primary().icon("link").on_click(cx.listener(move |r, _, _, cx| {
                    if SHARE_BUSY.with(Cell::get) {
                        return;
                    }
                    let text = |cell: &'static std::thread::LocalKey<Boxed>| entity(cell).map(|e| input_text(&e, cx)).unwrap_or_default();
                    let (title, author, note) = (text(&TITLE), text(&AUTHOR), text(&NOTE));
                    let s = setup::load(place);
                    if s.stats.is_empty() && s.hide.is_empty() {
                        r.say(r.tr("gs.shareNothing"), "bad");
                        return;
                    }
                    if !(3..=60).contains(&title.chars().count()) {
                        r.say(r.tr("gs.shareBadTitle"), "bad");
                        return;
                    }
                    if !(2..=20).contains(&author.chars().count()) {
                        r.say(r.tr("gs.shareBadAuthor"), "bad");
                        return;
                    }
                    SHARE_BUSY.with(|x| x.set(true));
                    let game = game.clone();
                    let rx = crate::roblox::run(move || hub::share(&s, &game, &title, &note, &author));
                    reply(rx, cx, |r, got, cx| {
                        SHARE_BUSY.with(|x| x.set(false));
                        match got {
                            Ok(_) => {
                                SHARING.with(|x| x.set(false));
                                r.ok(r.tr("gs.shared"));
                                HUB.with(|h| h.borrow_mut().list = None);
                            }
                            Err(e) => r.say(share_error(r, &e), "bad"),
                        }
                        cx.notify();
                    });
                    cx.notify();
                }))),
        )
}

fn share_error(r: &Root, e: &str) -> String {
    match e {
        "words" => r.tr("gs.errWords"),
        "author" => r.tr("gs.shareBadAuthor"),
        "length" => r.tr("gs.shareBadTitle"),
        "many" => r.tr("gs.errMany"),
        "data" | "bad" => r.tr("gs.errData"),
        "rate" => r.tr("gs.errRate"),
        "gone" => r.tr("gs.errGone"),
        // (The bot's "not found" is an address it doesn't serve: its Community isn't there.)
        "" | "not found" => r.tr("gs.errNetPlain"),
        other => r.i18n.tv("gs.errNet", &[("why", other)]),
    }
}

// ───────────────────────── the Community ─────────────────────────

/// Asks for the Community's games and the list shown (again with `fresh`).
pub fn load_hub(r: &mut Root, fresh: bool, cx: &mut Context<Root>) {
    let _ = r;
    let (want_games, want_list, place, newest) = HUB.with(|h| {
        let mut h = h.borrow_mut();
        if fresh {
            h.games = None;
            h.list = None;
        }
        let want_games = h.games.is_none() && !h.games_busy;
        let want_list = !h.list_busy && h.list.as_ref().is_none_or(|(p, n, _)| *p != h.place || *n != h.newest);
        h.games_busy |= want_games;
        h.list_busy |= want_list;
        (want_games, want_list, h.place, h.newest)
    });
    if want_games {
        let rx = crate::roblox::run(move || {
            hub::games().map(|games| {
                // Each game's picture, from its universe.
                let universes: Vec<(i64, i64)> = games.iter().filter_map(|g| Some((g.place, crate::roblox::universe_of(g.place)?))).collect();
                let icons = crate::roblox::icons(&universes.iter().map(|(_, u)| *u).collect::<Vec<_>>());
                games
                    .into_iter()
                    .map(|g| {
                        let pic = universes.iter().find(|(p, _)| *p == g.place).and_then(|(_, u)| icons.get(u).cloned());
                        (g, pic)
                    })
                    .collect::<HubGames>()
            })
        });
        reply(rx, cx, |_, got, cx| {
            HUB.with(|h| {
                let mut h = h.borrow_mut();
                h.games_busy = false;
                h.games = Some(got);
            });
            cx.notify();
        });
    }
    if want_list {
        let rx = crate::roblox::run(move || hub::list(place, newest));
        reply(rx, cx, move |r, got, cx| {
            HUB.with(|h| {
                let mut h = h.borrow_mut();
                h.list_busy = false;
                h.list = Some((place, newest, got));
            });
            // (Another game was picked meanwhile: that one's list.)
            load_hub(r, false, cx);
            cx.notify();
        });
    }
}

fn act(id: i64, what: &'static str, cx: &mut Context<Root>) {
    if HUB.with(|h| h.borrow().busy.is_some()) {
        return;
    }
    HUB.with(|h| h.borrow_mut().busy = Some(id));
    let rx = crate::roblox::run(move || if what == "take" { hub::take(id).and_then(|s| setup::save(&s)) } else { hub::mark(id, what) });
    reply(rx, cx, move |r, got, cx| {
        HUB.with(|h| h.borrow_mut().busy = None);
        match got {
            Ok(()) => {
                match what {
                    "take" => r.ok(r.tr("gs.taken")),
                    "report" => r.ok(r.tr("gs.reported")),
                    "remove" => r.ok(r.tr("gs.removed")),
                    _ => {}
                }
                HUB.with(|h| h.borrow_mut().list = None);
                load_hub(r, false, cx);
            }
            Err(e) => r.say(share_error(r, &e), "bad"),
        }
        cx.notify();
    });
    cx.notify();
}

fn fact(name: &'static str, words: String, tone: Hsla) -> Div {
    div().flex().items_center().gap(px(5.)).child(icon(name, 14., c(MUTED))).child(div().text_color(tone).child(words))
}

/// The Community: the games (how many PCs track each now, how many setups), then the setups for the one picked.
pub fn community(root: &Root, w: f32, cx: &mut Context<Root>) -> Div {
    let this = cx.entity().downgrade();
    cx.defer(move |cx| {
        let _ = this.update(cx, |r, cx| load_hub(r, false, cx));
    });
    let (games, place, newest, list, busy, loading) = HUB.with(|h| {
        let h = h.borrow();
        (h.games.clone(), h.place, h.newest, h.list.clone(), h.busy, h.list_busy || h.games_busy)
    });
    let head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .flex_1()
                .min_w(px(220.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(root.tr("gs.community")))
                .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("gs.communityNote"))),
        )
        .child(Segmented::new("gs-hub-sort", if newest { "new" } else { "top" }).item("top", root.tr("gs.popular")).item("new", root.tr("gs.newest")).on_select({
            let this = cx.entity().downgrade();
            move |v, _, cx| {
                let newest = v.as_ref() == "new";
                HUB.with(|h| h.borrow_mut().newest = newest);
                let _ = this.update(cx, |r, cx| {
                    load_hub(r, false, cx);
                    cx.notify();
                });
            }
        }))
        .child(IconButton::new("gs-hub-refresh", "refresh").size(32.).busy(loading).on_click(cx.listener(|r, _, _, cx| {
            load_hub(r, true, cx);
            cx.notify();
        })));
    let mut page = div().flex().flex_col().gap(px(14.)).child(head);
    // The games, as chips: all, then each (its picture, its name, PCs tracking it now, setups shared).
    let mut chips = div().flex().flex_wrap().gap(px(6.)).child(chip("gs-hub-all", place.is_none()).child(root.tr("gs.allGames")).on_click(cx.listener(|r, _, _, cx| {
        HUB.with(|h| h.borrow_mut().place = None);
        load_hub(r, false, cx);
        cx.notify();
    })));
    let mut pics: std::collections::HashMap<i64, String> = std::collections::HashMap::new();
    match &games {
        Some(Ok(list)) => {
            for (i, (g, pic)) in list.iter().enumerate() {
                if let Some(p) = pic {
                    pics.insert(g.place, p.clone());
                }
                let on = place == Some(g.place);
                let p = g.place;
                let name = g.game.clone().unwrap_or_else(|| root.i18n.tv("gs.place", &[("id", &p.to_string())]));
                let img_el = pic.as_deref().and_then(|u| images::pic_sq(u, 18., cx));
                let tip: SharedString = root.i18n.tv("gs.trackingNow", &[("n", &g.tracking.to_string())]).into();
                chips = chips.child(
                    chip(("gs-hub-game", i), on)
                        .when_some(img_el, |d, p| d.child(img(p).size(px(18.)).rounded(px(5.)).object_fit(ObjectFit::Cover)))
                        .child(div().max_w(px(200.)).truncate().child(name))
                        .when(g.tracking > 0, |d| {
                            d.child(div().id(("gs-hub-tracking", i)).flex().items_center().gap(px(4.)).text_color(c(OK)).child(icon("users", 12., c(OK))).child(g.tracking.to_string()).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
                        })
                        .child(chip_count(g.setups as usize, on))
                        .on_click(cx.listener(move |r, _, _, cx| {
                            HUB.with(|h| h.borrow_mut().place = Some(p));
                            load_hub(r, false, cx);
                            cx.notify();
                        })),
                );
            }
        }
        Some(Err(e)) => page = page.child(div().text_size(px(T_S)).text_color(c(WARN)).child(share_error(root, e))),
        None => {}
    }
    page = page.child(chips);
    let rows = match list {
        Some((p, n, Ok(rows))) if p == place && n == newest => rows,
        Some((_, _, Err(e))) => return page.child(div().py(px(30.)).text_center().text_color(c(WARN)).child(share_error(root, &e))),
        _ => return page.child(div().py(px(30.)).text_center().text_color(c(MUTED)).child(root.tr("gs.loading"))),
    };
    if rows.is_empty() {
        return page.child(
            div()
                .py(px(40.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .child(mark_chip("users", MUTED, 40.))
                .child(div().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).child(root.tr("gs.hubEmptyTitle")))
                .child(div().max_w(px(460.)).text_center().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gs.hubEmptyText"))),
        );
    }
    let now = crate::time::now_secs();
    let wide = w > 760.;
    for (i, s) in rows.into_iter().enumerate() {
        let pic = pics.get(&s.place).and_then(|u| images::pic_sq(u, 64., cx));
        let id = s.id;
        let doing = busy == Some(id);
        let mut tags = div().flex().flex_wrap().gap(px(6.));
        for t in s.stats.iter().take(8) {
            tags = tags.child(div().h(px(22.)).px(px(8.)).flex().items_center().rounded(px(R_S)).bg(ca(WHITE, 0.06)).text_size(px(T_XS)).text_color(c(TEXT_2)).child(t.clone()));
        }
        if s.stats.len() > 8 {
            tags = tags.child(div().h(px(22.)).px(px(4.)).flex().items_center().text_size(px(T_XS)).text_color(c(MUTED)).child(format!("+{}", s.stats.len() - 8)));
        }
        let facts = div()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(6.))
            .flex_none()
            .text_size(px(T_S))
            .text_color(c(TEXT_2))
            .font_features(tnum())
            .child(fact("download", thousands(s.taken), c(TEXT_2)))
            .child(fact("clock", crate::time::ago(now - s.at / 1000, &root.i18n), c(MUTED)))
            .when(s.works > 0, |d| d.child(tint_pill(root.i18n.tv("gs.worksFor", &[("n", &s.works.to_string())]), OK)));
        let (liked, disliked) = (s.liked, s.disliked);
        // Like and dislike side by side, each with its count; pressed again, it's taken back.
        let vote = |key: usize, mark: &'static str, n: i64, on: bool, tip: &str, what: &'static str, undo: &'static str, cx: &mut Context<Root>| {
            let tip: SharedString = root.tr(tip).into();
            chip(("gs-vote", i * 2 + key), on)
                .child(icon(mark, 14., if on { crate::theme::on_text() } else { c(MUTED) }))
                .child(div().font_features(tnum()).child(thousands(n)))
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                .on_click(cx.listener(move |_, _, _, cx| act(id, if on { undo } else { what }, cx)))
        };
        let votes = div()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(vote(0, "like", s.likes, liked, if liked { "gs.unlike" } else { "gs.like" }, "like", "unlike", cx))
            .child(vote(1, "dislike", s.dislikes, disliked, if disliked { "gs.undislike" } else { "gs.dislike" }, "dislike", "undislike", cx));
        let buttons = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(votes)
            .child(Button::new(("gs-use", i), root.tr(if doing { "gs.taking" } else { "gs.use" })).primary().small().icon("download").on_click(cx.listener(move |_, _, _, cx| act(id, "take", cx))))
            .child(if s.mine {
                IconButton::new(("gs-remove", i), "trash").size(30.).tip(root.tr("gs.removeMine")).on_click(cx.listener(move |_, _, _, cx| act(id, "remove", cx)))
            } else {
                IconButton::new(("gs-report", i), "alert").size(30.).tip(root.tr("gs.report")).on_click(cx.listener(move |_, _, _, cx| act(id, "report", cx)))
            });
        let game = s.game.clone().unwrap_or_default();
        let body = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(8.))
                    .min_w_0()
                    .child(div().min_w_0().truncate().text_size(px(T_L)).font_weight(FontWeight::BOLD).child(s.title.clone()))
                    .child(div().flex_none().text_size(px(T_M)).text_color(c(MUTED)).child(root.i18n.tv("gs.by", &[("name", &s.author)]))),
            )
            .when(!game.is_empty() && place.is_none(), |d| d.child(div().truncate().text_size(px(T_S)).text_color(c(TEXT_2)).child(game)))
            .when_some(s.note.clone().filter(|n| !n.is_empty()), |d, n| d.child(div().text_size(px(T_M)).text_color(c(TEXT_2)).line_height(px(19.)).child(n)))
            .child(tags);
        let mut card = surface().p(px(14.)).flex().gap(px(14.)).child(match pic {
            Some(p) => img(p).size(px(64.)).flex_none().rounded(px(R_M)).object_fit(ObjectFit::Cover).into_any_element(),
            None => mark_chip("trendUp", FACE, 64.).into_any_element(),
        });
        if wide {
            card = card.child(body).child(div().flex().flex_col().items_end().justify_between().gap(px(10.)).child(facts).child(buttons));
        } else {
            card = card.child(div().flex_1().min_w_0().flex().flex_col().gap(px(10.)).child(body).child(facts.items_start()).child(buttons));
        }
        page = page.child(card);
    }
    page
}
