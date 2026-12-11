// Game stats as a hub (farm.rs draws the numbers): the games tracked and the Community down the left, each game
// opening its own page; a game's own setup, listed as Airtable lists the fields a table could show ("Hide fields": a
// switch on each, its name and type beside it); and the Community, setups players share, listed as Modrinth lists
// mods (picture, title "by" its maker, a line about it, its tags, and on the right how often it was taken and liked
// and how recent it is).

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
const EDIT_ROWS: usize = 20;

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

type Boxed = Option<Entity<InputState>>;

/// What the page is showing, kept in Root (`Root::farm_hub`).
pub struct Data {
    view: View,
    sharing: bool,
    search: Boxed,
    name: Boxed,
    /// The stat being renamed (its path) and the game it's in.
    renaming: Option<(i64, String)>,
    title: Boxed,
    author: Boxed,
    note: Boxed,
    share_busy: bool,
    edit_page: usize,
    /// The tracked number whose kind menu is open (its path), and when one was last closed by a click outside.
    kind_open: Option<String>,
    kind_closed: Option<std::time::Instant>,
    /// "Everything else" shows: 0 all, 1 what's saved with the account, 2 what's on the game's screens.
    group: u8,
    hub: HubState,
}

impl Default for Data {
    fn default() -> Self {
        // (A shot opens on the view it names.)
        #[cfg(feature = "shot")]
        let (view, sharing) = match std::env::var("BLOXKEEP_SHOT_GS_VIEW").as_deref() {
            Ok("edit") => (View::Edit, false),
            Ok("hub") => (View::Hub, false),
            Ok("share") => (View::Edit, true),
            _ => (View::Stats, false),
        };
        #[cfg(not(feature = "shot"))]
        let (view, sharing) = (View::Stats, false);
        Self {
            view,
            sharing,
            search: None,
            name: None,
            renaming: None,
            title: None,
            author: None,
            note: None,
            share_busy: false,
            edit_page: 0,
            kind_open: None,
            kind_closed: None,
            group: 0,
            hub: HubState::default(),
        }
    }
}

fn entity(cell: &Boxed) -> Option<Entity<InputState>> {
    cell.clone()
}

pub fn view(root: &Root) -> View {
    root.farm_hub.view
}

pub fn go(r: &mut Root, v: View) {
    r.farm_hub.view = v;
    r.farm_hub.edit_page = 0;
    r.farm_hub.sharing = false;
    r.farm_hub.renaming.take();
}

/// The boxes the page types in, made the first time it is shown.
pub fn settle(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if r.page != crate::pages::Page::Farm || r.farm_hub.search.is_some() {
        return;
    }
    let search = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("gs.findNumber")));
    cx.subscribe(&search, |r: &mut Root, _, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::Change) {
            r.farm_hub.edit_page = 0;
            cx.notify();
        }
    })
    .detach();
    r.farm_hub.search = Some(search);
    let name = cx.new(|cx| InputState::new(window, cx));
    cx.subscribe(&name, |r: &mut Root, e, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
            let words = e.read(cx).value().trim().to_string();
            finish_rename(r, words, cx);
        }
    })
    .detach();
    r.farm_hub.name = Some(name);
    let title = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("gs.shareTitleHint")));
    r.farm_hub.title = Some(title);
    // (The name it's on the alts board under, to start with.)
    let board = r.state.get("boardName").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned();
    let author = cx.new(|cx| {
        let mut st = InputState::new(window, cx).placeholder(r.tr("gs.shareAuthorHint"));
        st.set_value(board, window, cx);
        st
    });
    r.farm_hub.author = Some(author);
    let note = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("gs.shareNoteHint")));
    r.farm_hub.note = Some(note);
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
        .tones(if on { c(RAISED_2) } else { ca(WHITE, 0.) }, if on { c(RAISED_2) } else { ca(WHITE, 0.06) })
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
pub fn rail(root: &Root, items: &[Item], picked: Option<&str>, side: bool, set_game: impl Fn(&mut Root, &str) + Clone + 'static, cx: &mut Context<Root>) -> Div {
    let v = view(root);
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
                .on_click(cx.listener(move |r, _, _, cx| {
                    set(r, &key);
                    if r.farm_hub.view != View::Stats {
                        go(r, View::Stats);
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
            go(r, View::Hub);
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

fn start_rename(r: &mut Root, place: i64, path: String, now: String, window: &mut Window, cx: &mut Context<Root>) {
    let Some(e) = entity(&r.farm_hub.name) else { return };
    r.farm_hub.renaming = Some((place, path));
    e.update(cx, |st, cx| {
        st.set_value(now, window, cx);
        st.focus(window, cx);
    });
    cx.notify();
}

fn finish_rename(r: &mut Root, words: String, cx: &mut Context<Root>) {
    let Some((place, path)) = r.farm_hub.renaming.take() else { return };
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
    div().flex().items_center().gap(px(8.)).child(Button::new("gs-customize", root.tr("gs.customize")).icon("sliders").on_click(cx.listener(|r, _, _, cx| {
        go(r, View::Edit);
        cx.notify();
    })))
    .child(Button::new("gs-share-open", root.tr("gs.share")).icon("link").on_click(cx.listener(|r, _, _, cx| {
        go(r, View::Edit);
        r.farm_hub.sharing = true;
        cx.notify();
    })))
}

/// Where a number sits, in the player's words: the game's leaderboard, saved with the account, or on a screen (named
/// by the screen's own name, "PetPowerLeaderboard" as "Pet Power Leaderboard"). The path itself was programmer's talk.
fn place_words(root: &Root, x: &setup::Seen) -> String {
    if x.path.starts_with("Player/leaderstats/") {
        return root.tr("gs.whereBoard");
    }
    if let Some(rest) = x.path.strip_prefix("Player/PlayerGui/") {
        let screen = rest.split('/').next().unwrap_or_default().replace("~1", "/").replace("~0", "~");
        return root.i18n.tv("gs.whereScreen", &[("name", &spaced(&screen))]);
    }
    if x.from == "value" {
        return root.tr("gs.whereSaved");
    }
    root.tr("gs.whereGame")
}

/// "PetPowerLeaderboard" "Pet Power Leaderboard", "pet_power" "pet power".
fn spaced(name: &str) -> String {
    let mut out = String::new();
    let mut lower_before = false;
    for ch in name.chars() {
        if ch == '_' || ch == '-' {
            out.push(' ');
            lower_before = false;
            continue;
        }
        if ch.is_uppercase() && lower_before {
            out.push(' ');
        }
        lower_before = ch.is_lowercase() || ch.is_ascii_digit();
        out.push(ch);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "Not this": a suggestion the player turned down stays down.
fn dismiss(place: i64, path: String, r: &mut Root, cx: &mut Context<Root>) {
    change(
        place,
        r,
        |s| {
            if !s.hide.contains(&path) {
                s.hide.push(path);
            }
        },
        cx,
    );
}

/// A tracked number's kind, as a button that opens the four kinds.
fn kind_menu(root: &Root, i: usize, place: i64, x: &setup::Seen, kind: &str, cx: &mut Context<Root>) -> Div {
    let open = root.farm_hub.kind_open.as_deref() == Some(x.path.as_str());
    let words = KIND_WORDS.iter().find(|(k, _)| *k == kind).map_or_else(|| root.tr("gs.kindNumber"), |(_, w)| root.tr(w));
    let path = x.path.clone();
    let mut wrap = div().relative().flex_none().child(
        tool(("gs-kind", i), None, open).child(tool_words(None, words)).child(tool_chev()).on_click(cx.listener(move |r, _, _, cx| {
            let just = r.farm_hub.kind_closed.is_some_and(|at| at.elapsed().as_millis() < 300);
            r.farm_hub.kind_closed = None;
            {
                let k = &mut r.farm_hub.kind_open;
                *k = if just || k.as_deref() == Some(path.as_str()) { None } else { Some(path.clone()) };
            }
            cx.notify();
        })),
    );
    let key = format!("gs-kind-{i}");
    if crate::pages::accounts::pop_alive(&key, open) {
        let mut menu = div()
            .id(("gs-kind-menu", i))
            .occlude()
            .min_w(px(160.))
            .p(px(4.))
            .rounded(px(R_M))
            .bg(c(RAISED))
            .border_1()
            .border_color(c(LINE))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(|r, _, _, cx| {
                if r.farm_hub.kind_open.is_some() {
                    r.farm_hub.kind_open = None;
                    r.farm_hub.kind_closed = Some(std::time::Instant::now());
                    cx.notify();
                }
            }));
        for (j, (k, w)) in KIND_WORDS.iter().enumerate() {
            let on = *k == kind;
            let seen = x.clone();
            menu = menu.child(
                menu_row(("gs-kind-pick", i * 8 + j))
                    .gap(px(8.))
                    .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                    .child(div().flex_1().child(root.tr(w)))
                    .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        r.farm_hub.kind_open = None;
                        set_kind(place, seen.clone(), (*k).to_owned(), r, cx);
                        cx.notify();
                    })),
            );
        }
        wrap = wrap.child(popup(PopAt::BelowRight(36.), key, open, menu));
    }
    wrap
}

/// A group's heading: its name, and a word on it beside.
fn group_title(name: String, note: String) -> Div {
    div()
        .px(px(10.))
        .pb(px(4.))
        .flex()
        .flex_wrap()
        .items_baseline()
        .gap_x(px(10.))
        .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(name))
        .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(note))
}

/// A game's setup in three parts: the numbers its page shows (each with its name, kind and value as the page shows
/// it), the ones Bloxkeep found and suggests, and everything else the collector sees, to search and add from.
pub fn editor(root: &Root, place: i64, game: &str, accounts: &[(i64, &crate::game_stats::Account)], w: f32, cx: &mut Context<Root>) -> Div {
    let s = setup::load(place);
    let seen = setup::seen(place);
    let back = Button::new("gs-edit-back", root.tr("gs.backToStats")).icon("chevronLeft").quiet().on_click(cx.listener(|r, _, _, cx| {
        go(r, View::Stats);
        cx.notify();
    }));
    let auto = div().flex().items_center().gap(px(8.)).text_size(px(T_S)).text_color(c(TEXT_2)).child(root.tr("gs.keepFound")).child(Switch::new("gs-auto", s.auto).on_toggle({
        let this = cx.entity().downgrade();
        move |on, _, cx| {
            let on = *on;
            let _ = this.update(cx, |r, cx| change(place, r, |s| s.auto = on, cx));
        }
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
        .child(auto)
        .when(s != setup::fresh(place), |d| {
            d.child(Button::new("gs-edit-reset", root.tr("gs.resetSetup")).quiet().icon("history").on_click(cx.listener(move |r, _, _, cx| {
                if let Err(e) = setup::save(&setup::fresh(place)) {
                    r.say(e, "bad");
                }
                cx.notify();
            })))
        })
        .child(Button::new("gs-edit-share", root.tr("gs.share")).icon("link").on_click(cx.listener(|r, _, _, cx| {
            r.farm_hub.sharing = !r.farm_hub.sharing;
            cx.notify();
        })));
    let mut page = div().flex().flex_col().gap(px(16.)).child(head);
    if root.farm_hub.sharing {
        page = page.child(share_form(root, place, game, &s, cx));
    }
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
    let all = seen.stats;

    // The page's numbers: the player's picks in their order, then Bloxkeep's own finds it tracks by itself.
    let mut on: Vec<setup::Seen> = Vec::new();
    for p in &s.stats {
        let x = all.iter().find(|x| x.path == p.path).cloned().unwrap_or_else(|| setup::Seen {
            path: p.path.clone(),
            name: p.name.clone(),
            from: if p.path.starts_with("Player/PlayerGui/") { "screen".into() } else { "value".into() },
            ..Default::default()
        });
        on.push(x);
    }
    on.extend(all.iter().filter(|x| s.pick(&x.path).is_none() && is_on(&s, x)).cloned());
    // (Other players' rows of a leaderboard, a shop's items: never suggested, and listed only when searched for.)
    let list_rows = setup::list_rows(&all);
    let suggested: Vec<setup::Seen> = all.iter().filter(|x| x.auto && !is_on(&s, x) && !s.hide.contains(&x.path) && !list_rows.contains(&x.path)).cloned().collect();
    let name_of = |x: &setup::Seen| s.pick(&x.path).map(|p| p.name.clone()).unwrap_or_else(|| setup::name_for(x));
    let on_names: Vec<String> = on.iter().chain(suggested.iter()).map(name_of).collect();
    let look = crate::pages::farm::edit_look(accounts, &on_names);
    let renaming = root.farm_hub.renaming.clone();

    let mut shown = div().flex().flex_col().gap(px(2.)).child(group_title(root.tr("gs.onPage"), root.i18n.tv("gs.onPageNote", &[("n", &on.len().to_string())])));
    if on.is_empty() {
        shown = shown.child(div().px(px(10.)).py(px(14.)).text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gs.onPageNone")));
    }
    for (i, x) in on.iter().enumerate() {
        let pick = s.pick(&x.path).cloned();
        let name = name_of(x);
        let kind = pick.as_ref().and_then(|p| p.kind.clone()).or_else(|| x.found.clone()).unwrap_or_else(|| kind_guess(x).to_owned());
        let value = look.value(&name).map(str::to_owned).unwrap_or_else(|| x.text.clone());
        let editing = renaming.as_ref().is_some_and(|(p, path)| *p == place && *path == x.path);
        let name_cell: AnyElement = if editing {
            entity(&root.farm_hub.name).map(|e| div().w(px(220.)).child(field(&e, None)).into_any_element()).unwrap_or_else(|| div().into_any_element())
        } else {
            let (path, now) = (x.path.clone(), name.clone());
            div()
                .id(("gs-name", i))
                .flex()
                .items_center()
                .gap(px(6.))
                .min_w_0()
                .cursor_pointer()
                .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(crate::game_stats::label(&name)))
                .child(icon("edit", 13., c(DIM)))
                .on_click(cx.listener(move |r, _, window, cx| start_rename(r, place, path.clone(), now.clone(), window, cx)))
                .into_any_element()
        };
        let hide = {
            let seen = x.clone();
            tool(("gs-hide", i), Some("eye"), false).on_click(cx.listener(move |r, _, _, cx| toggle(place, seen.clone(), false, r, cx)))
        };
        shown = shown.child(
            div()
                .min_h(px(52.))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(R_M))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(look.mark(&name, 28., cx))
                .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(name_cell).when(!editing, |d| d.child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(place_words(root, x)))))
                .child(kind_menu(root, i, place, x, &kind, cx))
                .child(div().w(px(110.)).flex_none().truncate().text_right().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).text_color(c(TEXT)).child(value))
                .child(hide),
        );
    }

    let mut left = div().flex().flex_col().gap(px(22.)).min_w_0().child(shown);
    if !suggested.is_empty() {
        let mut box_ = div().flex().flex_col().gap(px(6.)).child(group_title(root.tr("gs.suggests"), root.tr("gs.suggestsNote")));
        for (i, x) in suggested.iter().enumerate() {
            let name = name_of(x);
            let value = look.value(&name).map(str::to_owned).unwrap_or_else(|| x.text.clone());
            let (add, no) = (x.clone(), x.path.clone());
            box_ = box_.child(
                div()
                    .min_h(px(56.))
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(R_M))
                    .border_1()
                    .border_dashed()
                    .border_color(ca(FACE, 0.35))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(look.mark(&name, 28., cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(crate::game_stats::label(&name)))
                            .child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(place_words(root, x))),
                    )
                    .child(div().w(px(110.)).flex_none().truncate().text_right().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).text_color(c(TEXT)).child(value))
                    .child(Button::new(("gs-add", i), root.tr("gs.addIt")).primary().small().on_click(cx.listener(move |r, _, _, cx| toggle(place, add.clone(), true, r, cx))))
                    .child(Button::new(("gs-no", i), root.tr("gs.notThis")).quiet().small().on_click(cx.listener(move |r, _, _, cx| dismiss(place, no.clone(), r, cx)))),
            );
        }
        left = left.child(box_);
    }

    // Everything else: search finds any (a shop's price, a menu's count, kept out of the list otherwise).
    let q = entity(&root.farm_hub.search).map(|e| input_text(&e, cx).to_lowercase()).unwrap_or_default();
    let group = root.farm_hub.group;
    let rest: Vec<&setup::Seen> = all.iter().filter(|x| !is_on(&s, x) && !suggested.iter().any(|y| y.path == x.path)).collect();
    let listed: Vec<&setup::Seen> = rest.iter().copied().filter(|x| !q.is_empty() || (x.visible != Some(false) && !list_rows.contains(&x.path))).collect();
    let (saved_n, screen_n) = (listed.iter().filter(|x| x.from == "value").count(), listed.iter().filter(|x| x.from != "value").count());
    let rows: Vec<&setup::Seen> = listed
        .iter()
        .copied()
        .filter(|x| match group {
            1 => x.from == "value",
            2 => x.from != "value",
            _ => true,
        })
        .filter(|x| q.is_empty() || x.path.to_lowercase().contains(&q) || x.text.to_lowercase().contains(&q) || setup::name_for(x).to_lowercase().contains(&q))
        .collect();
    let total = rows.len();
    let at = root.farm_hub.edit_page.min(total.saturating_sub(1) / EDIT_ROWS);
    let chips = [(0u8, root.i18n.tv("gs.allN", &[("n", &listed.len().to_string())]), listed.len()), (1, root.tr("gs.whereSaved"), saved_n), (2, root.tr("gs.groupScreen"), screen_n)];
    let mut chip_row = div().flex().flex_wrap().gap(px(6.));
    for (g, words, n) in chips {
        let picked = g == group;
        chip_row = chip_row.child(
            chip(("gs-group", g as usize), picked)
                .child(words)
                .when(g != 0, |d| d.child(chip_count(n, picked)))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.farm_hub.group = g;
                    r.farm_hub.edit_page = 0;
                    cx.notify();
                })),
        );
    }
    let mut pool = div().flex().flex_col().gap(px(2.));
    if total == 0 {
        pool = pool.child(div().py(px(24.)).text_center().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gs.noMatch")));
    }
    for (i, x) in rows.into_iter().skip(at * EDIT_ROWS).take(EDIT_ROWS).enumerate() {
        let add = x.clone();
        pool = pool.child(
            div()
                .min_h(px(44.))
                .px(px(8.))
                .py(px(4.))
                .flex()
                .items_center()
                .gap(px(10.))
                .border_t_1()
                .border_color(c(LINE))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT)).child(crate::game_stats::label(&setup::name_for(x))))
                        .child(div().truncate().text_size(px(T_XS)).text_color(c(MUTED)).child(place_words(root, x))),
                )
                .child(div().max_w(px(140.)).flex_none().truncate().text_size(px(T_S)).font_features(tnum()).text_color(c(TEXT_2)).child(x.text.clone()))
                .child(tool(("gs-track", i), Some("plus"), false).on_click(cx.listener(move |r, _, _, cx| toggle(place, add.clone(), true, r, cx)))),
        );
    }
    let mut right = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .min_w_0()
        .child(group_title(root.tr("gs.everythingElse"), root.i18n.tv("gs.valuesN", &[("n", &rest.len().to_string())])))
        .children(entity(&root.farm_hub.search).map(|e| field(&e, Some("search"))))
        .child(chip_row)
        .child(pool);
    if let Some(p) = crate::pages::pager(
        root,
        "gs-edit-pager",
        at,
        EDIT_ROWS,
        total,
        false,
        false,
        |r, n, cx| {
            r.farm_hub.edit_page = n;
            cx.notify();
        },
        cx,
    ) {
        right = right.child(p);
    }
    if q.is_empty() {
        right = right.child(div().px(px(8.)).text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("gs.hiddenOut")));
    }
    let two = w >= 980.;
    let body = if two {
        div()
            .flex()
            .items_start()
            .gap(px(20.))
            .child(div().flex_grow(1.).flex_basis(relative(0.58)).min_w_0().child(left))
            .child(div().flex_grow(1.).flex_basis(relative(0.42)).min_w_0().p(px(16.)).rounded(px(R_L)).bg(ca(WHITE, 0.03)).border_1().border_color(c(LINE)).child(right))
    } else {
        div().flex().flex_col().gap(px(22.)).child(left).child(div().p(px(16.)).rounded(px(R_L)).bg(ca(WHITE, 0.03)).border_1().border_color(c(LINE)).child(right))
    };
    page.child(body)
}

fn share_form(root: &Root, place: i64, game: &str, s: &setup::Setup, cx: &mut Context<Root>) -> Div {
    let busy = root.farm_hub.share_busy;
    let empty = s.stats.is_empty() && s.hide.is_empty();
    let game = game.to_owned();
    let box_of = |cell: &Boxed, label: String| {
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
        .child(div().flex().flex_wrap().gap(px(12.)).child(box_of(&root.farm_hub.title, root.tr("gs.shareTitle"))).child(box_of(&root.farm_hub.author, root.tr("gs.shareAuthor"))))
        .child(box_of(&root.farm_hub.note, root.tr("gs.shareNoteLabel")))
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(Button::new("gs-share-cancel", root.tr("gs.cancel")).quiet().on_click(cx.listener(|r, _, _, cx| {
                    r.farm_hub.sharing = false;
                    cx.notify();
                })))
                .child(Button::new("gs-share-go", root.tr(if busy { "gs.sharing" } else { "gs.shareGo" })).primary().icon("link").on_click(cx.listener(move |r, _, _, cx| {
                    if r.farm_hub.share_busy {
                        return;
                    }
                    let text = |cell: &Boxed| entity(cell).map(|e| input_text(&e, cx)).unwrap_or_default();
                    let (title, author, note) = (text(&r.farm_hub.title), text(&r.farm_hub.author), text(&r.farm_hub.note));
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
                    r.farm_hub.share_busy = true;
                    let game = game.clone();
                    let rx = crate::roblox::run(move || hub::share(&s, &game, &title, &note, &author));
                    reply(rx, cx, |r, got, cx| {
                        r.farm_hub.share_busy = false;
                        match got {
                            Ok(_) => {
                                r.farm_hub.sharing = false;
                                r.ok(r.tr("gs.shared"));
                                r.farm_hub.hub.list = None;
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
    let (want_games, want_list, place, newest) = {
        let h = &mut r.farm_hub.hub;
        if fresh {
            h.games = None;
            h.list = None;
        }
        let want_games = h.games.is_none() && !h.games_busy;
        let want_list = !h.list_busy && h.list.as_ref().is_none_or(|(p, n, _)| *p != h.place || *n != h.newest);
        h.games_busy |= want_games;
        h.list_busy |= want_list;
        (want_games, want_list, h.place, h.newest)
    };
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
        reply(rx, cx, |r, got, cx| {
            {
                let h = &mut r.farm_hub.hub;
                h.games_busy = false;
                h.games = Some(got);
            }
            cx.notify();
        });
    }
    if want_list {
        let rx = crate::roblox::run(move || hub::list(place, newest));
        reply(rx, cx, move |r, got, cx| {
            {
                let h = &mut r.farm_hub.hub;
                h.list_busy = false;
                h.list = Some((place, newest, got));
            }
            // (Another game was picked meanwhile: that one's list.)
            load_hub(r, false, cx);
            cx.notify();
        });
    }
}

fn act(r: &mut Root, id: i64, what: &'static str, cx: &mut Context<Root>) {
    if r.farm_hub.hub.busy.is_some() {
        return;
    }
    r.farm_hub.hub.busy = Some(id);
    let rx = crate::roblox::run(move || if what == "take" { hub::take(id).and_then(|s| setup::save(&s)) } else { hub::mark(id, what) });
    reply(rx, cx, move |r, got, cx| {
        r.farm_hub.hub.busy = None;
        match got {
            Ok(()) => {
                match what {
                    "take" => r.ok(r.tr("gs.taken")),
                    "report" => r.ok(r.tr("gs.reported")),
                    "remove" => r.ok(r.tr("gs.removed")),
                    _ => {}
                }
                r.farm_hub.hub.list = None;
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
    let (games, place, newest, list, busy, loading) = {
        let h = &root.farm_hub.hub;
        (h.games.clone(), h.place, h.newest, h.list.clone(), h.busy, h.list_busy || h.games_busy)
    };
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
                let _ = this.update(cx, |r, cx| {
                    r.farm_hub.hub.newest = newest;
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
    // The Community out of reach: one line saying so, nothing to filter or list under it.
    if let Some(Err(e)) = &games {
        return page.child(div().py(px(30.)).text_center().text_color(c(WARN)).child(share_error(root, e)));
    }
    // The games, as chips: all, then each (its picture, its name, PCs tracking it now, setups shared).
    let mut chips = div().flex().flex_wrap().gap(px(6.)).child(chip("gs-hub-all", place.is_none()).child(root.tr("gs.allGames")).on_click(cx.listener(|r, _, _, cx| {
        r.farm_hub.hub.place = None;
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
                            r.farm_hub.hub.place = Some(p);
                            load_hub(r, false, cx);
                            cx.notify();
                        })),
                );
            }
        }
        _ => {}
    }
    // Chips only when there are games to pick between.
    if matches!(&games, Some(Ok(list)) if !list.is_empty()) {
        page = page.child(chips);
    }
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
                .on_click(cx.listener(move |r, _, _, cx| act(r, id, if on { undo } else { what }, cx)))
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
            .child(Button::new(("gs-use", i), root.tr(if doing { "gs.taking" } else { "gs.use" })).primary().small().icon("download").on_click(cx.listener(move |r, _, _, cx| act(r, id, "take", cx))))
            .child(if s.mine {
                IconButton::new(("gs-remove", i), "trash").size(30.).tip(root.tr("gs.removeMine")).on_click(cx.listener(move |r, _, _, cx| act(r, id, "remove", cx)))
            } else {
                IconButton::new(("gs-report", i), "alert").size(30.).tip(root.tr("gs.report")).on_click(cx.listener(move |r, _, _, cx| act(r, id, "report", cx)))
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
