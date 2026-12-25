// Game stats as a hub (farm.rs draws the numbers): the games tracked and the Community down the left, each game
// opening its own page; a game's own setup, listed as Airtable lists the fields a table could show ("Hide fields": a
// switch on each, its name and type beside it); and the Community, setups players share, listed as Modrinth lists
// mods (picture, title "by" its maker, a line about it, its tags, and on the right how often it was taken and liked
// and how recent it is).

use bk_base::cmd::Cmd;
use gpui_kit::component::dialog::DialogEntrance;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::WindowExt as _;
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
    /// The search box's hint as last set: another language chosen since, every box's hint is set again.
    hint: String,
    /// The games' column's search.
    game_q: Boxed,
    search: Boxed,
    name: Boxed,
    /// The stat being renamed (its path) and the game it's in.
    renaming: Option<(i64, String)>,
    title: Boxed,
    author: Boxed,
    note: Boxed,
    share_busy: bool,
    edit_page: usize,
    /// The tracked number open on the right (its path), or the Add list there.
    chosen: Option<String>,
    side: Side,
    /// The Add list's tab (0 suggested, 1 all, 2 hidden) and where its numbers come from (0 any, see `SOURCES`).
    add_tab: u8,
    add_src: u8,
    /// On a narrow window: the right side shown in the list's stead, and where the list was scrolled.
    alone: bool,
    list_at: Option<Point<Pixels>>,
    /// The menus of the setup's head, and when one was last closed by a click outside.
    more_open: bool,
    more_closed: Option<std::time::Instant>,
    scope_open: bool,
    scope_closed: Option<std::time::Instant>,
    /// Where the collector reads the open number, shown.
    source_open: bool,
    drag: Option<Drag>,
    hub: HubState,
    /// The ban warning was shown this run (it shows on the first visit of each run, till "Don't show again").
    warned: bool,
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
            hint: String::new(),
            game_q: None,
            search: None,
            name: None,
            renaming: None,
            title: None,
            author: None,
            note: None,
            share_busy: false,
            edit_page: 0,
            chosen: None,
            side: Side::Props,
            add_tab: 0,
            add_src: 0,
            alone: false,
            list_at: None,
            more_open: false,
            more_closed: None,
            scope_open: false,
            scope_closed: None,
            source_open: false,
            drag: None,
            hub: HubState::default(),
            warned: false,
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
    r.farm_hub.alone = false;
    r.farm_hub.list_at = None;
    r.farm_hub.drag = None;
    // (The editor opens on a number's properties; the Add list is asked for with its button.)
    r.farm_hub.side = Side::Props;
}

/// The boxes the page types in, made the first time it is shown.
pub fn settle(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    warn_ban(r, window, cx);
    if r.page != crate::pages::Page::Farm {
        return;
    }
    if r.farm_hub.search.is_some() {
        let hint = r.tr("gs.findNumber");
        if hint != r.farm_hub.hint {
            r.farm_hub.hint = hint;
            let h = &r.farm_hub;
            for (cell, key) in [(&h.search, "gs.findNumber"), (&h.game_q, "gs.findGame"), (&h.title, "gs.shareTitleHint"), (&h.author, "gs.shareAuthorHint"), (&h.note, "gs.shareNoteHint")] {
                let words = r.tr(key);
                if let Some(e) = cell {
                    e.update(cx, |st, cx| st.set_placeholder(words, window, cx));
                }
            }
        }
        return;
    }
    r.farm_hub.hint = r.tr("gs.findNumber");
    let search = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("gs.findNumber")));
    cx.subscribe(&search, |r: &mut Root, _, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::Change) {
            r.farm_hub.edit_page = 0;
            cx.notify();
        }
    })
    .detach();
    r.farm_hub.search = Some(search);
    let game_q = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("gs.findGame")));
    cx.subscribe(&game_q, |_: &mut Root, _, ev: &InputEvent, cx| {
        if matches!(ev, InputEvent::Change) {
            cx.notify();
        }
    })
    .detach();
    r.farm_hub.game_q = Some(game_q);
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
    let board = r.state.board_name.as_deref().unwrap_or_default().to_owned();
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
    /// Left off the list: shown only to a name typed (or while it is the game open).
    pub hidden: bool,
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
        .gap(px(12.))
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
    // (Many games: a name typed narrows the column to the ones it's in.)
    let q = entity(&root.farm_hub.game_q).map(|e| input_text(&e, cx).trim().to_lowercase()).unwrap_or_default();
    let search = (items.len() > 6 || !q.is_empty()).then(|| entity(&root.farm_hub.game_q).map(|e| div().pb(px(8.)).child(field(&e, Some("search"))))).flatten();
    let glass = side && crate::theme::glass_blocks();
    let mut list = div().id("gs-rail-list").flex().flex_col().gap(px(2.));
    if side {
        list = list.min_h_0().overflow_y_scroll();
        if !glass {
            list = list.flex_1();
        }
    }
    let mut shown = 0;
    let mut tucked = 0;
    for (i, g) in items.iter().enumerate() {
        if !q.is_empty() && !g.name.to_lowercase().contains(&q) && picked != Some(g.key.as_str()) {
            continue;
        }
        if g.hidden && q.is_empty() && picked != Some(g.key.as_str()) {
            tucked += 1;
            continue;
        }
        shown += 1;
        let on = v != View::Hub && picked == Some(g.key.as_str());
        let key = g.key.clone();
        let set = set_game.clone();
        let pic = g.icon.as_deref().and_then(|u| images::pic_sq(u, 36., cx));
        // (Under the mouse: leave it off the list, or put a hidden one back.)
        let group = SharedString::from(format!("gs-rail-g{i}"));
        let (hide_key, hide) = (g.key.clone(), !g.hidden);
        let toggle = div().absolute().top(px(0.)).bottom(px(0.)).right(px(6.)).flex().items_center().opacity(0.).group_hover(group.clone(), |s| s.opacity(1.)).child(
            IconButton::new(("gs-rail-hide", i), if hide { "eyeOff" } else { "eye" }).size(H_S).round().tip(root.tr(if hide { "gs.hideGame" } else { "gs.showGame" })).on_click(cx.listener(move |_, _, _, cx| {
                cx.stop_propagation();
                crate::game_stats::set_hidden(&hide_key, hide);
                cx.notify();
            })),
        );
        // (No room for both on one line: the second goes under the first, whole.)
        let under = div()
            .flex()
            .flex_wrap()
            .gap_x(px(8.))
            .overflow_hidden()
            .child(div().flex_none().child(root.i18n.tv("gs.accountsN", &[("n", &g.accounts.to_string())])))
            .when(g.playing > 0, |d| d.child(div().flex_none().text_color(c(OK)).child(root.i18n.tv("gs.playingN", &[("n", &g.playing.to_string())]))));
        list = list.child(
            rail_item(("gs-rail", i), on)
                .group(group)
                .relative()
                .when(g.muted || g.hidden, |d| d.opacity(0.55))
                .child(match pic {
                    Some(p) => img(p).size(px(36.)).flex_none().rounded(px(R_S)).object_fit(ObjectFit::Cover).into_any_element(),
                    None => mark_chip("trendUp", MUTED, 36.).into_any_element(),
                })
                .child(rail_words(g.name.clone(), under))
                .child(toggle)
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
    } else if shown == 0 && tucked == 0 {
        list = list.child(div().px(px(10.)).py(px(6.)).text_size(px(T_S)).text_color(c(DIM)).child(root.tr("gs.noMatch")));
    }
    if tucked > 0 {
        list = list.child(div().px(px(10.)).py(px(6.)).text_size(px(T_XS)).line_height(px(15.)).text_color(c(DIM)).child(root.i18n.tv("gs.hiddenN", &[("n", &tucked.to_string())])));
    }
    let hub_on = v == View::Hub;
    let community = rail_item("gs-rail-hub", hub_on)
        .child(div().size(px(36.)).flex_none().rounded(px(R_S)).bg(c(RAISED)).flex().items_center().justify_center().child(icon("globe", 18., if hub_on { c(FACE) } else { c(TEXT_2) })))
        .child(rail_words(root.tr("gs.community"), div().truncate().child(root.tr("gs.communityShort"))))
        .on_click(cx.listener(|r, _, _, cx| {
            go(r, View::Hub);
            load_hub(r, false, cx);
            cx.notify();
        }));
    let label = div().px(px(10.)).pt(px(4.)).pb(px(6.)).text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(root.tr("gs.games"));
    if !side {
        return div().w_full().flex().flex_col().gap(px(2.)).children(search).child(label).child(list).child(div().mt(px(6.)).child(community));
    }
    let title = div().px(px(10.)).pb(px(14.)).text_size(px(T_FIG)).line_height(px(24.)).font_weight(FontWeight::BOLD).child(root.tr("gs.title"));
    let column = div().w(px(RAIL_W)).flex_none().h_full().px(px(14.)).pt(px(22.)).pb(px(14. + crate::scrolled::foot())).flex().flex_col().child(title).children(search);
    // With glass on the blocks only the column's words would sit on the bare picture: the games are a block of glass
    // of their own, as tall as the list and no more (Settings' list of parts does the same).
    if glass {
        let block = crate::kit::block_of(R_L, ca(GROUND, 0.34))
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .p(px(6.))
            .child(div().pt(px(4.)).child(label))
            .child(list)
            .child(div().mt(px(6.)).pt(px(6.)).border_t_1().border_color(c(LINE)).child(community));
        return column.child(block);
    }
    column.border_r_1().border_color(c(LINE)).child(label).child(list).child(div().mt(px(8.)).pt(px(8.)).border_t_1().border_color(c(LINE)).child(community))
}

/// Reading a game's numbers means reading Roblox while it runs, which Roblox's rules don't allow: said once each run
/// as Game stats opens, till its "Don't show again" is ticked.
fn warn_ban(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    #[cfg(feature = "shot")]
    if std::env::var_os("BLOXKEEP_SHOT_BAN_WARNING").is_none() { return; }
    {
        // (Not while the app is still coming in: a dialog over the start's opening. Said once it is over.)
        if r.page != crate::pages::Page::Farm || r.farm_hub.warned || r.locked() || !r.entered {
            return;
        }
        r.farm_hub.warned = true;
        let skipped = r.state.skip_confirm.iter().any(|v| v == BAN_KEY);
        if skipped {
            return;
        }
        let (title, text, ok, again, close) = (r.tr("gs.banTitle"), r.tr("gs.banText"), r.tr("gs.banOk"), r.tr("gs.banAgain"), r.tr("common.close"));
        let feature = r.tr("gs.title");
        let this = cx.weak_entity();
        let tick = std::rc::Rc::new(std::cell::Cell::new(false));
        cx.defer_in(window, move |_, window, cx| {
            window.open_dialog(cx, move |dialog, _, _| {
                let (this, tick, ticked) = (this.clone(), tick.clone(), tick.clone());
                let moving = motion_allowed();
                // Keep the risk and the title visible together, with the same warning icon and close action.
                let emblem = div().size(px(50.)).rounded_full().bg(ca(WARN,0.10)).border_1().border_color(ca(WARN,0.24))
                    .flex().items_center().justify_center().child(icon("alert", 26., c(WARN)))
                    .with_animation("gs-alert-mark", Animation::new(std::time::Duration::from_millis(340)), move |d,t| {
                        if !moving { return d; }
                        let k = ((t - 0.18) / 0.82).clamp(0.,1.);
                        let rest = (1. - k).powi(3);
                        d.relative().top(px(9.*rest)).opacity(1.-rest)
                    });
                let heading = div().w_full().flex().items_center().gap(px(14.)).pl(px(23.)).pr(px(14.)).pt(px(20.)).pb(px(16.))
                    .bg(ca(WARN,0.07)).rounded_t(px(R_HERO)).border_b_1().border_color(ca(WARN,0.17))
                    .child(div().flex_none().child(emblem))
                    .child(div().flex_1().min_w_0().flex().flex_col().gap(px(4.))
                        .child(div().text_size(px(T_S)).text_color(c(WARN)).font_weight(FontWeight::SEMIBOLD).child(feature.clone()))
                        .child(div().text_size(px(T_GROUP)).line_height(px(25.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(title.clone())))
                    .child(div().flex_none().self_start().child(dialog_x(close.clone(), |_, w, cx| w.close_dialog(cx))));
                let body = div().w_full().flex().flex_col().gap(px(16.)).pt(px(3.))
                    .child(div().w_full().text_size(px(T_M)).line_height(px(22.)).text_color(c(TEXT_2)).child(text.clone()));
                let again = div().flex_1().min_w_0().flex().child(Check::new("gs-ban-again", ticked.get()).label(again.clone()).on_toggle(move |on, w, _| {
                        ticked.set(*on);
                        w.refresh();
                    }));
                dialog.close_button(false).rounded(px(R_HERO)).p_0().gap_0().title(heading)
                    .w(px(520.))
                    .centered()
                    .entrance(DialogEntrance::FadeSlide)
                    .child(crate::kit::dialog_body(body))
                    .footer(crate::kit::dialog_foot().flex_wrap().child(again).child(Button::new("gs-ban-ok", ok.clone()).primary().on_click(move |_, w, cx| {
                        w.close_dialog(cx);
                        if tick.get() {
                            let _ = this.update(cx, |r, _| r.send(Cmd::SkipConfirm { key: BAN_KEY.to_string() }));
                        }
                    })))
            });
        });
    }
}

/// The ban warning's key in the answers kept ("Don't show again").
const BAN_KEY: &str = "gsBan";

// ───────────────────────── a game's own setup ─────────────────────────

/// What the right side of a game's setup shows: the number picked, or the list to add one from.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum Side {
    #[default]
    Props,
    Add,
}

/// A row being dragged to a new place: its path, and the list's order as it moves.
struct Drag {
    path: String,
    order: Vec<String>,
}

/// One column at most this wide; under it the list and the number open one at a time.
const TWO_AT: f32 = 900.;

fn kind_guess(seen: &setup::Seen) -> &'static str {
    let lower = setup::name_for(seen).to_lowercase();
    // (A value kept as words that read as a number, "20.72B", is that number.)
    if seen.value.is_none() && crate::game_stats::number_in(&seen.text).is_none() {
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

/// Turned off by the player: kept aside with how it was shown, or one of Bloxkeep's finds said no to.
fn is_hidden(s: &setup::Setup, path: &str) -> bool {
    s.pick(path).is_none() && (s.parked.iter().any(|p| p.path == path) || s.hide.iter().any(|p| p == path))
}

/// The page's numbers in their order: the player's picks, then Bloxkeep's own finds it tracks by itself. A pick the
/// collector hasn't seen this time is still listed (its value then unknown).
fn tracked(s: &setup::Setup, all: &[setup::Seen]) -> Vec<setup::Seen> {
    let mut on: Vec<setup::Seen> = s
        .stats
        .iter()
        .map(|p| {
            all.iter().find(|x| x.path == p.path).cloned().unwrap_or_else(|| setup::Seen {
                path: p.path.clone(),
                name: p.name.clone(),
                from: if p.path.starts_with("Player/PlayerGui/") { "screen".into() } else { "value".into() },
                ..Default::default()
            })
        })
        .collect();
    on.extend(all.iter().filter(|x| s.pick(&x.path).is_none() && is_on(s, x)).cloned());
    on
}

/// The names of a place's tracked numbers in the order its setup lists them (the order the game's page shows them in).
pub(crate) fn page_order(place: i64) -> Vec<String> {
    if place <= 0 {
        return Vec::new();
    }
    let s = setup::load(place);
    let all = setup::seen(place).map(|x| x.stats).unwrap_or_default();
    tracked(&s, &all).iter().map(|x| s.pick(&x.path).map(|p| p.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| setup::name_for(x))).collect()
}

/// A number's pick, made from what the collector saw when it has none yet (one Bloxkeep tracks by itself), with the
/// ones over it in the list made picks too, so the list keeps its order.
/// `want`, or with what it belongs to before it when another tracked number already has that name ("Sword Level" beside
/// Level), else a number after it (the page keeps numbers by name: two of one name would show as one).
fn free_name(s: &setup::Setup, want: String, path: &str) -> String {
    let all = setup::seen(s.place_id).map(|x| x.stats).unwrap_or_default();
    let taken: Vec<String> = tracked(s, &all).iter().filter(|x| x.path != path).map(|x| s.pick(&x.path).map(|p| p.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| setup::name_for(x))).collect();
    if !taken.contains(&want) {
        return want;
    }
    let owned = format!("{} {want}", spaced(&belongs_to(path))).trim().to_owned();
    if owned != want && !taken.contains(&owned) {
        return owned;
    }
    (2..).map(|n| format!("{want} {n}")).find(|n| !taken.contains(n)).expect("a free name")
}

fn pick_of<'a>(s: &'a mut setup::Setup, path: &str, list: &[setup::Seen]) -> &'a mut setup::Pick {
    if s.pick(path).is_none() {
        let upto = list.iter().position(|x| x.path == path).map_or(0, |i| i + 1);
        for x in &list[..upto] {
            if s.pick(&x.path).is_none() {
                let kind = x.found.clone().unwrap_or_else(|| kind_guess(x).to_owned());
                let pick = s.unpark(&x.path).unwrap_or_else(|| setup::Pick::new(x.path.clone(), setup::name_for(x), Some(kind)));
                s.stats.push(pick);
            }
        }
        if s.pick(path).is_none() {
            s.stats.push(setup::Pick::new(path, String::new(), None));
        }
    }
    s.stats.iter_mut().find(|p| p.path == path).expect("made above")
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

/// Changes how one tracked number is shown (its pick made first when it is one of Bloxkeep's own finds).
fn edit(place: i64, path: &str, r: &mut Root, f: impl FnOnce(&mut setup::Pick), cx: &mut Context<Root>) {
    let all = setup::seen(place).map(|x| x.stats).unwrap_or_default();
    change(
        place,
        r,
        |s| {
            let list = tracked(s, &all);
            f(pick_of(s, path, &list));
        },
        cx,
    );
}

fn toggle(place: i64, seen: setup::Seen, on: bool, r: &mut Root, cx: &mut Context<Root>) {
    change(
        place,
        r,
        |s| {
            if on {
                s.hide.retain(|p| *p != seen.path);
                // (One turned off before comes back as it was: its name, kind, total and place in the list.)
                if s.pick(&seen.path).is_none() {
                    if let Some(pick) = s.unpark(&seen.path) {
                        s.put_back(pick);
                    } else if !(seen.auto && s.auto) {
                        let name = free_name(s, setup::name_for(&seen), &seen.path);
                        s.stats.push(setup::Pick::new(seen.path.clone(), name, Some(kind_guess(&seen).into())));
                    }
                }
            } else {
                s.park(&seen.path);
                if seen.auto && !s.hide.contains(&seen.path) {
                    s.hide.push(seen.path.clone());
                }
            }
        },
        cx,
    );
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

/// The list in a new order (a row dragged): the rows down to the last one that moved become picks in that order.
fn reorder(place: i64, order: Vec<String>, r: &mut Root, cx: &mut Context<Root>) {
    let all = setup::seen(place).map(|x| x.stats).unwrap_or_default();
    change(
        place,
        r,
        |s| {
            let list = tracked(s, &all);
            let old: Vec<&str> = list.iter().map(|x| x.path.as_str()).collect();
            let Some(last) = (0..order.len()).rev().find(|&i| old.get(i).copied() != Some(order[i].as_str())) else { return };
            for p in &order[..=last] {
                pick_of(s, p, &list);
            }
            let mut front: Vec<setup::Pick> = Vec::new();
            for p in &order[..=last] {
                if let Some(i) = s.stats.iter().position(|x| x.path == *p) {
                    front.push(s.stats.remove(i));
                }
            }
            front.append(&mut s.stats);
            s.stats = front;
        },
        cx,
    );
}

/// The name box holds the name of the number shown: put there when another is picked (the one typed before kept
/// first, so a box that loses its focus later can't give the old words to the new number).
fn show_name(r: &mut Root, place: i64, path: &str, name: &str, window: &mut Window, cx: &mut Context<Root>) {
    let Some(e) = entity(&r.farm_hub.name) else { return };
    if r.farm_hub.renaming.as_ref().is_some_and(|(p, x)| *p == place && x == path) {
        return;
    }
    let typed = e.read(cx).value().trim().to_string();
    finish_rename(r, typed, cx);
    r.farm_hub.renaming = Some((place, path.to_owned()));
    let name = name.to_owned();
    e.update(cx, |st, cx| st.set_value(name, window, cx));
}

/// The same, from where no window is at hand (the first number shown, picked by the page itself).
fn fill_name(r: &mut Root, place: i64, path: String, name: String, cx: &mut Context<Root>) {
    let Some(e) = entity(&r.farm_hub.name) else { return };
    r.farm_hub.renaming = Some((place, path));
    let Some(h) = cx.windows().first().copied() else { return };
    cx.spawn(async move |_, cx| {
        let _ = cx.update_window(h, |_, window, cx| e.update(cx, |st, cx| st.set_value(name, window, cx)));
    })
    .detach();
}

fn finish_rename(r: &mut Root, words: String, cx: &mut Context<Root>) {
    let Some((place, path)) = r.farm_hub.renaming.clone() else { return };
    let words: String = words.trim().chars().take(setup::MOST_NAME).collect::<String>().trim().to_owned();
    if words.is_empty() {
        return;
    }
    let all = setup::seen(place).map(|s| s.stats).unwrap_or_default();
    let now = setup::load(place);
    let Some(x) = tracked(&now, &all).into_iter().find(|x| x.path == path) else { return };
    if now.pick(&path).map_or_else(|| setup::name_for(&x), |p| p.name.clone()) == words {
        return;
    }
    // (Two numbers of one name would reach the page as one and a stray: said here, and the old name stays.)
    let shown = all.iter().filter(|x| x.auto && now.auto).map(|x| (x.path.as_str(), setup::name_for(x)));
    if now.name_taken(&path, &words, shown) {
        r.say(r.i18n.tv("gs.nameTaken", &[("name", &words)]), "bad");
        cx.notify();
        return;
    }
    edit(place, &path, r, |p| p.name = words, cx);
}

const KIND_WORDS: [(&str, &str); 4] = [("number", "gs.kindNumber"), ("currency", "gs.kindMoney"), ("progress", "gs.kindProgress"), ("text", "gs.kindText")];

fn agg_words(a: setup::Agg) -> &'static str {
    match a {
        setup::Agg::Auto => "gs.agg.auto",
        setup::Agg::Sum => "gs.agg.sum",
        setup::Agg::Avg => "gs.agg.avg",
        setup::Agg::Max => "gs.agg.max",
        setup::Agg::Min => "gs.agg.min",
        setup::Agg::Each => "gs.agg.each",
    }
}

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

/// A number's path less its own name: what it belongs to.
fn parent_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(up, _)| up)
}

/// What a group of numbers belongs to, as its name: the nearest part of their path that says something
/// ("Stats/Demon Fruit" is "Demon Fruit"; a screen's Main/Frame/Holder are skipped); the leaderboard as such.
fn group_title(root: &Root, x: &setup::Seen) -> String {
    if x.path.starts_with("Player/leaderstats/") {
        return root.tr("gs.whereBoard");
    }
    spaced(&belongs_to(&x.path))
}

/// The nearest part of a number's path above it that says something: "Stats/Demon Fruit/Level" "Demon Fruit".
fn belongs_to(path: &str) -> String {
    const PLAIN: [&str; 12] = ["main", "frame", "bg", "v", "value", "holder", "inner", "container", "content", "contents", "background", "values"];
    parent_of(path)
        .rsplit('/')
        .map(|p| p.replace("~1", "/").replace("~0", "~"))
        .find(|p| p.chars().count() > 1 && !PLAIN.contains(&p.to_ascii_lowercase().as_str()))
        .unwrap_or_default()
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

/// Where a number comes from, as the Add list's filter sorts them: 1 saved with the account, 2 the leaderboard, 3 on
/// a screen, 4 a shop's or a menu's (other players' rows, a shop's items, numbers in a closed menu).
fn source_of(x: &setup::Seen, rows: &std::collections::HashSet<String>) -> u8 {
    if rows.contains(&x.path) || x.visible == Some(false) {
        4
    } else if x.path.starts_with("Player/leaderstats/") {
        2
    } else if x.from == "value" {
        1
    } else {
        3
    }
}

const SOURCES: [(u8, &str); 5] = [(0, "gs.cust.srcAny"), (1, "gs.whereSaved"), (2, "gs.cust.srcBoard"), (3, "gs.groupScreen"), (4, "gs.cust.srcShop")];

/// A popup's frame (the page's menus), on `popup`'s glass: it closes when a click lands outside it.
fn menu_frame(id: &'static str, close: impl Fn(&mut Root, &mut Context<Root>) + 'static, cx: &mut Context<Root>) -> Stateful<Div> {
    div().id(id).occlude().min_w(px(220.)).p(px(4.)).rounded(px(R_L)).border_1().border_color(ca(WHITE, 0.)).flex().flex_col().on_mouse_down_out(cx.listener(move |r, _, _, cx| close(r, cx)))
}

/// A choice in a menu, with a line under it and a tick when it's the one.
fn menu_choice(id: impl Into<ElementId>, words: String, note: Option<String>, on: bool) -> Hot {
    // (A choice with a note under it is two lines: the row grows to hold them, not the menu row's one-line height.)
    let two = note.is_some();
    menu_row(id)
        .when(two, |d| d.h_auto().py(px(7.)))
        .gap(px(10.))
        .text_color(if on { c(TEXT) } else { c(TEXT_2) })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().line_height(px(18.)).child(words))
                .when_some(note, |d, n| d.child(div().text_size(px(T_XS)).line_height(px(15.)).text_color(glass_quiet()).child(n))),
        )
        .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
}

/// A row of choices that wraps when it has no room (a Segmented's look).
fn choices(id: &'static str, items: Vec<(String, String)>, picked: &str, off: bool, pick: impl Fn(&mut Root, &str, &mut Context<Root>) + Clone + 'static, cx: &mut Context<Root>) -> Div {
    let mut row = div().relative().flex().flex_wrap().gap(px(2.)).p(px(3.)).rounded(px(R_M)).bg(c(INSET)).border_1().border_color(c(LINE)).when(off, |d| d.opacity(0.45)).child(flow_from(id));
    for (i, (value, words)) in items.into_iter().enumerate() {
        let on = value == picked;
        let pick = pick.clone();
        row = row.child(segment((id, i), on).h(px(H_S)).px(px(12.)).text_size(px(T_S)).child(words).when(!off && !on, |d| {
            d.on_click(cx.listener(move |r, _, _, cx| {
                pick(r, &value, cx);
                cx.notify();
            }))
        }));
    }
    row.child(flow_to())
}

/// A property's line: its label on the left (over it on a narrow pane), what sets it beside.
fn prop(label: String, narrow: bool, body: impl IntoElement) -> Div {
    let head = div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2));
    if narrow {
        div().flex().flex_col().gap(px(8.)).child(head.child(label)).child(body)
    } else {
        div().flex().items_start().gap(px(16.)).child(head.w(px(132.)).flex_none().pt(px(7.)).child(label)).child(div().flex_1().min_w_0().child(body))
    }
}

/// What the page knows of the setup while it is drawn.
struct Ctx<'a> {
    place: i64,
    s: &'a setup::Setup,
    all: &'a [setup::Seen],
    list: &'a [setup::Seen],
    accounts: &'a [(i64, &'a crate::game_stats::Account)],
    look: &'a crate::pages::farm::EditLook,
}

impl Ctx<'_> {
    fn name(&self, x: &setup::Seen) -> String {
        self.s.pick(&x.path).map(|p| p.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| setup::name_for(x))
    }
    fn kind(&self, x: &setup::Seen) -> String {
        self.s.pick(&x.path).and_then(|p| p.kind.clone()).or_else(|| x.found.clone()).unwrap_or_else(|| kind_guess(x).to_owned())
    }
    fn pick(&self, x: &setup::Seen) -> setup::Pick {
        self.s.pick(&x.path).cloned().unwrap_or_default()
    }
    /// Another tracked number has its name: the page keeps numbers by name, so only one of them shows.
    fn same_name(&self, x: &setup::Seen) -> bool {
        let name = self.name(x);
        self.list.iter().any(|y| y.path != x.path && self.name(y) == name)
    }
    /// Seen by the collector this time (else its value isn't known).
    fn seen_now(&self, x: &setup::Seen) -> bool {
        self.all.iter().any(|y| y.path == x.path)
    }
}

/// A game's setup (Metabase's table settings: the fields listed on the left, the one picked open on the right): the
/// numbers it tracks in their order, each with how it's shown, and on the right the one picked, or the list to add
/// one from (suggestions, everything the collector sees, what was hidden).
pub fn editor(root: &Root, place: i64, game: &str, game_icon: Option<&str>, accounts: &[(i64, &crate::game_stats::Account)], w: f32, cx: &mut Context<Root>) -> Div {
    let s = setup::load(place);
    let two = w >= TWO_AT;
    let mut page = div().flex().flex_col().gap(px(18.)).child(top_bar(root, place, game, game_icon, &s, w, two, setup::seen(place).is_some(), cx));
    if root.farm_hub.sharing {
        page = page.child(share_form(root, place, game, &s, cx));
    }
    let Some(seen) = setup::seen(place) else {
        return page.child(
            div()
                .py(px(40.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .child(crate::pages::release_notes::tile("search", TEXT_2, 48.))
                .child(div().mt(px(6.)).text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).child(root.tr("gs.seenNoneTitle")))
                .child(div().max_w(px(460.)).text_center().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gs.seenNoneText")))
                .when(crate::game_stats::automatic::status() != crate::game_stats::automatic::Status::Running, |d| d.child(div().mt(px(10.)).child(crate::pages::farm::tracking_controls(root, cx)))),
        );
    };
    let all = seen.stats;
    let mut list = tracked(&s, &all);
    // (While a row is dragged the list shows the order it is being moved to.)
    if let Some(d) = &root.farm_hub.drag {
        list.sort_by_key(|x| d.order.iter().position(|p| *p == x.path).unwrap_or(usize::MAX));
    }
    let rows = setup::list_rows(&all);
    let suggested: Vec<setup::Seen> = all.iter().filter(|x| x.auto && !is_on(&s, x) && !s.hide.contains(&x.path) && !rows.contains(&x.path)).cloned().collect();
    let names: Vec<String> = list.iter().chain(suggested.iter()).map(|x| s.pick(&x.path).map(|p| p.name.clone()).unwrap_or_else(|| setup::name_for(x))).collect();
    let shapes = crate::pages::farm::Shapes::of(place);
    let look = crate::pages::farm::edit_look(accounts, &names, &shapes);
    let k = Ctx { place, s: &s, all: &all, list: &list, accounts, look: &look };

    // The number shown on the right: the one picked, else the first; none tracked opens the Add list.
    let chosen = root.farm_hub.chosen.as_ref().and_then(|p| list.iter().find(|x| x.path == *p)).or(list.first()).cloned();
    let side = if chosen.is_none() { Side::Add } else { root.farm_hub.side };
    if let Some(x) = chosen.as_ref().filter(|_| side == Side::Props)
        && !root.farm_hub.renaming.as_ref().is_some_and(|(p, path)| *p == place && *path == x.path)
    {
        let (path, name) = (x.path.clone(), k.name(x));
        let this = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = this.update(cx, |r, cx| fill_name(r, place, path, name, cx));
        });
    }
    let right_w = if two { (w - left_width(w) - 20.).max(300.) } else { w };
    let right: AnyElement = match (side, chosen.as_ref()) {
        (Side::Props, Some(x)) => props(root, &k, x, right_w, cx).into_any_element(),
        _ => add_pane(root, &k, &suggested, &rows, two, cx).into_any_element(),
    };
    let left = list_pane(root, &k, chosen.as_ref().map(|x| x.path.as_str()), &suggested, two, cx);
    if two {
        return page.child(
            div()
                .flex()
                .items_start()
                .gap(px(20.))
                .child(div().w(px(left_width(w))).flex_none().min_w_0().child(left))
                .child(crate::kit::block_of(R_L, crate::kit::block_ground()).flex_1().min_w_0().p(px(20.)).child(right)),
        );
    }
    // One column: the list, or the number (or the Add list) in its stead with a way back.
    if root.farm_hub.alone {
        return page.child(crate::kit::block_of(R_L, crate::kit::block_ground()).p(px(16.)).child(right));
    }
    page.child(left)
}

fn left_width(w: f32) -> f32 {
    (w * 0.5).clamp(360., 560.)
}

/// On a narrow window (not `two` columns), opens the right side in the list's stead (where the list was scrolled kept
/// for the way back).
fn open_alone(r: &mut Root, two: bool) {
    if two || r.farm_hub.alone {
        return;
    }
    let scroll = crate::pages::farm::body_scroll(r);
    r.farm_hub.list_at = Some(scroll.offset());
    r.farm_hub.alone = true;
    scroll.set_offset(point(px(0.), px(0.)));
}

/// The setup's head: back to the numbers, the game and what this is, whether it's for the whole game, that it's
/// saved, Add, and the rest (share, Bloxkeep adding its finds by itself, reset) behind one button.
#[allow(clippy::too_many_arguments)]
fn top_bar(root: &Root, place: i64, game: &str, game_icon: Option<&str>, s: &setup::Setup, w: f32, two: bool, listed: bool, cx: &mut Context<Root>) -> Div {
    // (One way back at a time: from a number opened in the list's stead to the list, from the list to the numbers.)
    let back = if !two && listed && root.farm_hub.alone {
        Button::new("gs-cust-list", root.tr("gs.cust.backList")).icon("chevronLeft").quiet().on_click(cx.listener(|r, _, _, cx| {
            r.farm_hub.alone = false;
            if let Some(at) = r.farm_hub.list_at.take() {
                crate::pages::farm::body_scroll(r).set_offset(at);
            }
            cx.notify();
        }))
    } else {
        Button::new("gs-edit-back", root.tr("gs.backToStats")).icon("chevronLeft").quiet().on_click(cx.listener(|r, _, _, cx| {
            go(r, View::Stats);
            cx.notify();
        }))
    };
    let pic = game_icon.and_then(|u| images::pic_sq(u, 36., cx));
    let title = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_w_0()
        .child(match pic {
            Some(p) => img(p).size(px(36.)).flex_none().rounded(px(R_S)).object_fit(ObjectFit::Cover).into_any_element(),
            None => mark_chip("sliders", MUTED, 36.).into_any_element(),
        })
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().truncate().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(root.tr("gs.cust.title")))
                .child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(game.to_owned())),
        );
    let saved = div().flex().flex_none().items_center().gap(px(6.)).text_size(px(T_S)).text_color(c(MUTED)).child(icon("check", 13., c(OK))).child(root.tr("gs.cust.saved"));
    let add = Button::new("gs-cust-add", root.tr("gs.cust.add")).icon("plus").primary().on_click(cx.listener(move |r, _, window, cx| {
        r.farm_hub.side = Side::Add;
        r.farm_hub.edit_page = 0;
        open_alone(r, two);
        // (Asked for with the Add list open already: the press goes to its search, so it never looks dead.)
        if let Some(e) = entity(&r.farm_hub.search) {
            e.update(cx, |st, cx| st.focus(window, cx));
        }
        cx.notify();
    }));
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(12.))
        .gap_y(px(10.))
        .child(back)
        .child(div().flex_1().min_w(px(if w >= 700. { 220. } else { 160. })).child(title))
        .when(s.from.is_some(), |d| d.child(tint_pill(root.tr("gs.fromCommunity"), OK)))
        .children(setup::universe_of(place).map(|_| scope_menu(root, place, s, cx)))
        .child(saved)
        .child(add)
        .child(more_menu(root, place, s, cx))
}

/// For the whole game or this place alone, as a button that opens the two.
fn scope_menu(root: &Root, place: i64, s: &setup::Setup, cx: &mut Context<Root>) -> Div {
    let open = root.farm_hub.scope_open;
    let words = root.tr(if s.whole { "gs.cust.scopeGame" } else { "gs.cust.scopePlace" });
    let mut wrap = div().relative().flex_none().child(tool("gs-scope", Some("globe"), open).child(tool_words(None, words)).child(tool_chev()).on_click(cx.listener(|r, _, _, cx| {
        let just = r.farm_hub.scope_closed.is_some_and(|at| at.elapsed().as_millis() < 300);
        r.farm_hub.scope_closed = None;
        r.farm_hub.scope_open = !just && !r.farm_hub.scope_open;
        cx.notify();
    })));
    if crate::pages::accounts::pop_alive("gs-scope", open) {
        let mut menu = menu_frame(
            "gs-scope-menu",
            |r, cx| {
                if r.farm_hub.scope_open {
                    r.farm_hub.scope_open = false;
                    r.farm_hub.scope_closed = Some(std::time::Instant::now());
                    cx.notify();
                }
            },
            cx,
        )
        .min_w(px(280.));
        for (i, whole) in [true, false].into_iter().enumerate() {
            let (w, n) = if whole { ("gs.cust.scopeGame", "gs.cust.scopeGameNote") } else { ("gs.cust.scopePlace", "gs.cust.scopePlaceNote") };
            menu = menu.child(menu_choice(("gs-scope-pick", i), root.tr(w), Some(root.tr(n)), s.whole == whole).on_click(cx.listener(move |r, _, _, cx| {
                r.farm_hub.scope_open = false;
                // (Where it applies isn't a change of what it tracks: a setup taken from the Community stays so.)
                let mut s = setup::load(place);
                if s.whole != whole {
                    s.whole = whole;
                    if let Err(e) = setup::save(&s) {
                        r.say(e, "bad");
                    }
                }
                cx.notify();
            })));
        }
        wrap = wrap.child(popup(PopAt::BelowRight(H_M + 4.), "gs-scope-pop", open, menu));
    }
    wrap
}

/// The rest of the setup's buttons in one menu: share, Bloxkeep adding its finds by itself, reset.
fn more_menu(root: &Root, place: i64, s: &setup::Setup, cx: &mut Context<Root>) -> Div {
    let open = root.farm_hub.more_open;
    let mut wrap = div().relative().flex_none().child(IconButton::new("gs-cust-more", "more").tip(root.tr("gs.cust.more")).on(open).on_click(cx.listener(|r, _, _, cx| {
        let just = r.farm_hub.more_closed.is_some_and(|at| at.elapsed().as_millis() < 300);
        r.farm_hub.more_closed = None;
        r.farm_hub.more_open = !just && !r.farm_hub.more_open;
        cx.notify();
    })));
    if crate::pages::accounts::pop_alive("gs-cust-more", open) {
        let close = |r: &mut Root| {
            r.farm_hub.more_open = false;
            r.farm_hub.more_closed = Some(std::time::Instant::now());
        };
        let auto = s.auto;
        let changed = *s != setup::fresh(place);
        let menu = menu_frame(
            "gs-cust-more-menu",
            move |r, cx| {
                if r.farm_hub.more_open {
                    close(r);
                    cx.notify();
                }
            },
            cx,
        )
        .min_w(px(260.))
        .child(menu_row("gs-more-share").gap(px(10.)).child(icon("link", 14., c(TEXT_2))).child(div().flex_1().child(root.tr("gs.share"))).on_click(cx.listener(move |r, _, _, cx| {
            close(r);
            r.farm_hub.sharing = !r.farm_hub.sharing;
            cx.notify();
        })))
        .child(menu_row("gs-more-auto").gap(px(10.)).child(icon("star", 14., c(TEXT_2))).child(div().flex_1().child(root.tr("gs.keepFound"))).child(div().w(px(14.)).flex_none().when(auto, |d| d.child(icon("check", 14., c(TEXT))))).on_click(cx.listener(move |r, _, _, cx| {
            close(r);
            change(place, r, |s| s.auto = !auto, cx);
            cx.notify();
        })))
        .when(changed, |m| {
            m.child(menu_row("gs-more-reset").gap(px(10.)).child(icon("history", 14., c(TEXT_2))).child(div().flex_1().child(root.tr("gs.resetSetup"))).on_click(cx.listener(move |r, _, _, cx| {
                close(r);
                let fresh = setup::Setup { whole: setup::load(place).whole, ..setup::fresh(place) };
                if let Err(e) = setup::save(&fresh) {
                    r.say(e, "bad");
                }
                r.farm_hub.renaming = None;
                cx.notify();
            })))
        });
        wrap = wrap.child(popup(PopAt::BelowRight(40.), "gs-cust-more-pop", open, menu));
    }
    wrap
}

/// What a tracked number's row says under its name: how it's put together, where it shows, or that the collector
/// didn't see it this time.
/// (`unread`: nothing of the game is read now and the list's head says so, so the row says what it is all the same.)
fn row_note(root: &Root, k: &Ctx, x: &setup::Seen, unread: bool) -> String {
    if k.same_name(x) {
        return root.tr("gs.cust.sameName");
    }
    if !unread && !k.seen_now(x) {
        return root.tr("gs.cust.notSeen");
    }
    let p = k.pick(x);
    match (p.no_card || p.agg == setup::Agg::Each, p.no_column) {
        (true, true) => return root.tr("gs.cust.nowhere"),
        (true, false) if p.no_card => return root.tr("gs.cust.onlyTable"),
        (false, true) => return root.tr("gs.cust.onlyCard"),
        _ => {}
    }
    // (Unread, its kind, when that is known: a guess of "text" from no value at all isn't.)
    if unread {
        let kind = k.kind(x);
        let known = k.s.pick(&x.path).is_some_and(|p| p.kind.is_some()) || x.found.is_some() || kind != "text";
        if let Some((_, w)) = KIND_WORDS.iter().find(|(v, _)| known && *v == kind) {
            return root.tr(w);
        }
    }
    // (What the number is and where it comes from, not its kind: "Sword Level, saved with the account"; just where,
    // when the shown name already says what.)
    let place = place_words(root, x);
    if x.from != "value" {
        return place;
    }
    const HOLDERS: [&str; 7] = ["data", "stats", "player", "profile", "save", "saves", "leaderstats"];
    let own = spaced(&x.path.rsplit('/').next().unwrap_or_default().replace("~1", "/").replace("~0", "~"));
    let up = belongs_to(&x.path);
    let what = if up.is_empty() || HOLDERS.contains(&up.to_ascii_lowercase().as_str()) { own } else { format!("{} {own}", spaced(&up)) };
    if what.is_empty() || crate::game_stats::label(&k.name(x)).eq_ignore_ascii_case(&what) {
        return place;
    }
    let mut chars = place.chars();
    let place = chars.next().map(|ch| ch.to_lowercase().collect::<String>() + chars.as_str()).unwrap_or_default();
    root.i18n.tv("gs.cust.fromWhere", &[("what", &what), ("where", &place)])
}

/// The tracked numbers in their order (a grip on each to drag it), the picked one on a raised ground; under them what
/// Bloxkeep suggests and what was hidden, each opening the Add list there.
fn list_pane(root: &Root, k: &Ctx, chosen: Option<&str>, suggested: &[setup::Seen], two: bool, cx: &mut Context<Root>) -> Div {
    let place = k.place;
    let side = root.farm_hub.side;
    let head = div()
        .px(px(10.))
        .pb(px(6.))
        .flex()
        .items_baseline()
        .gap(px(10.))
        .child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).child(root.tr("gs.cust.tracking")))
        .child(div().text_size(px(T_M)).text_color(c(MUTED)).font_features(tnum()).child(format!("{} / {}", k.list.len(), setup::MOST_STATS)))
        .child(div().flex_1())
        .when(k.list.len() > 1, |d| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("gs.cust.dragHint"))));
    // Nothing of the game read now: said once over the list, and each row says what kind of number it is instead.
    let unread = !k.list.is_empty() && k.list.iter().all(|x| !k.seen_now(x));
    let head = div().flex().flex_col().child(head).when(unread, |d| {
        d.child(div().px(px(10.)).pb(px(10.)).flex().items_center().gap(px(8.)).text_size(px(T_S)).text_color(c(MUTED)).child(icon("info", 14., c(MUTED))).child(div().flex_1().min_w_0().child(root.tr("gs.cust.notSeen"))))
    });
    // (A drag ends where the button is let go, on the list or off it.)
    let end_drag = move |r: &mut Root, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Root>| {
        if let Some(d) = r.farm_hub.drag.take() {
            reorder(place, d.order, r, cx);
            cx.notify();
        }
    };
    let mut rows = div().flex().flex_col().gap(px(2.)).on_mouse_up(MouseButton::Left, cx.listener(end_drag)).on_mouse_up_out(MouseButton::Left, cx.listener(end_drag));
    if k.list.is_empty() {
        rows = rows.child(div().px(px(10.)).py(px(14.)).text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gs.onPageNone")));
    }
    let dragging = root.farm_hub.drag.as_ref().map(|d| d.path.clone());
    for (i, x) in k.list.iter().enumerate() {
        let name = k.name(x);
        // (Marked only while its properties stand beside the list.)
        let on = two && side == Side::Props && chosen == Some(x.path.as_str());
        let held = dragging.as_deref() == Some(x.path.as_str());
        let seen_now = k.seen_now(x);
        let value = if seen_now { k.look.value(&name).map(str::to_owned).unwrap_or_else(|| x.text.clone()) } else { k.look.value(&name).map(str::to_owned).unwrap_or_else(|| if unread { String::new() } else { "—".into() }) };
        let note = row_note(root, k, x, unread);
        let grip = {
            let path = x.path.clone();
            let order: Vec<String> = k.list.iter().map(|y| y.path.clone()).collect();
            div()
                .id(("gs-grip", i))
                .w(px(18.))
                .h(px(36.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_grab()
                .child(icon("grip", 14., if held { c(TEXT) } else { c(DIM) }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |r, _, _, cx| {
                        r.farm_hub.drag = Some(Drag { path: path.clone(), order: order.clone() });
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };
        let path = x.path.clone();
        let (pick_path, pick_name) = (x.path.clone(), name.clone());
        let row = hot(("gs-row", i))
            .h(px(52.))
            .px(px(8.))
            .rounded(px(R_M))
            .flex()
            .items_center()
            .gap(px(10.))
            .cursor_pointer()
            .tones(if on || held { c(RAISED_2) } else { ca(WHITE, 0.) }, if on || held { c(RAISED_2) } else { ca(WHITE, 0.05) })
            .when(k.list.len() > 1, |d| d.child(grip))
            .child(div().when(!seen_now && !unread, |d| d.opacity(0.5)).child(k.look.mark(&name, 28., cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(crate::game_stats::label(&name)))
                    .child(div().truncate().text_size(px(T_S)).text_color(if k.same_name(x) { c(WARN) } else { c(MUTED) }).child(note)),
            )
            .child(div().max_w(px(130.)).flex_none().overflow_hidden().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(if seen_now { c(TEXT) } else { c(TEXT_2) }).child(crate::kit::steady_number(value, T_M, FontWeight::SEMIBOLD, cx)))
            .child(icon("chevronRight", 14., c(DIM)))
            .on_mouse_move(cx.listener(move |r, ev: &MouseMoveEvent, _, cx| {
                let Some(d) = r.farm_hub.drag.as_mut() else { return };
                if ev.pressed_button != Some(MouseButton::Left) {
                    let d = r.farm_hub.drag.take().expect("dragging");
                    reorder(place, d.order, r, cx);
                    return;
                }
                let (Some(from), Some(to)) = (d.order.iter().position(|p| *p == d.path), d.order.iter().position(|p| *p == path)) else { return };
                if from != to {
                    let moved = d.order.remove(from);
                    d.order.insert(to, moved);
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |r, _, window, cx| {
                r.farm_hub.chosen = Some(pick_path.clone());
                r.farm_hub.side = Side::Props;
                r.farm_hub.source_open = false;
                show_name(r, place, &pick_path, &pick_name, window, cx);
                open_alone(r, two);
                cx.notify();
            }));
        rows = rows.child(row);
    }
    let hidden = hidden_list(k).len();
    let mut foot = div().pt(px(10.)).flex().flex_wrap().gap(px(8.));
    if !suggested.is_empty() {
        let names = suggested.iter().map(|x| crate::game_stats::label(&setup::name_for(x))).collect::<Vec<_>>().join(", ");
        foot = foot.child(
            hot("gs-foot-suggest")
                .flex_1()
                .min_w(px(220.))
                .h(px(H_L))
                .px(px(12.))
                .rounded(px(R_M))
                .border_1()
                .border_dashed()
                .border_color(ca(FACE, 0.4))
                .flex()
                .items_center()
                .gap(px(10.))
                .cursor_pointer()
                .tones(ca(WHITE, 0.), ca(WHITE, 0.04))
                .child(icon("plus", 14., c(FACE)))
                .child(div().flex_none().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(root.i18n.tv("gs.cust.suggestN", &[("n", &suggested.len().to_string())])))
                .child(div().flex_1().min_w_0().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(names))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.farm_hub.side = Side::Add;
                    r.farm_hub.add_tab = 0;
                    r.farm_hub.edit_page = 0;
                    open_alone(r, two);
                    cx.notify();
                })),
        );
    }
    if hidden > 0 {
        foot = foot.child(Button::new("gs-foot-hidden", root.i18n.tv("gs.cust.hiddenN", &[("n", &hidden.to_string())])).icon("eyeOff").quiet().on_click(cx.listener(move |r, _, _, cx| {
            r.farm_hub.side = Side::Add;
            r.farm_hub.add_tab = 2;
            r.farm_hub.edit_page = 0;
            open_alone(r, two);
            cx.notify();
        })));
    }
    let pane = div().flex().flex_col().min_w_0().child(head).child(rows).child(foot);
    // (With glass on the blocks only, the list is a block of its own, not words on the bare picture.)
    if crate::theme::glass_blocks() { crate::kit::block_of(R_L, crate::kit::block_ground()).p(px(10.)).child(pane) } else { pane }
}

/// The picked number's properties: its name, kind, how the accounts' numbers make one, where the page shows it, a
/// preview of that, and where the collector reads it.
fn props(root: &Root, k: &Ctx, x: &setup::Seen, w: f32, cx: &mut Context<Root>) -> Div {
    use crate::game_stats::Kind;
    let place = k.place;
    let narrow = w < 560.;
    let name = k.name(x);
    let kind = k.kind(x);
    let p = k.pick(x);
    let text = kind == "text";
    let path = x.path.clone();

    let stop = {
        let seen = x.clone();
        Button::new("gs-prop-stop", root.tr("gs.cust.stop")).icon("eyeOff").quiet().small().on_click(cx.listener(move |r, _, _, cx| {
            r.farm_hub.renaming = None;
            toggle(place, seen.clone(), false, r, cx);
            cx.notify();
        }))
    };
    let head = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .pb(px(16.))
        .border_b_1()
        .border_color(c(LINE))
        .child(k.look.mark(&name, 36., cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(crate::game_stats::label(&name)))
                .child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(place_words(root, x))),
        )
        .child(stop);

    // The name: typed in its box, kept on Enter or when the box is left; its length and a name another has, said.
    let name_box = entity(&root.farm_hub.name).map(|e| {
        let typed = input_text(&e, cx);
        let n = typed.trim().chars().count();
        let shown = k.all.iter().filter(|y| y.auto && k.s.auto).map(|y| (y.path.as_str(), setup::name_for(y)));
        let taken = n > 0 && typed.trim() != name && k.s.name_taken(&x.path, typed.trim(), shown);
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(field(&e, None).child(div().flex_none().text_size(px(T_XS)).font_features(tnum()).text_color(if n > setup::MOST_NAME { c(BAD) } else { c(DIM) }).child(format!("{n} / {}", setup::MOST_NAME))))
            .when(taken, |d| d.child(div().text_size(px(T_S)).text_color(c(BAD)).child(root.i18n.tv("gs.nameTaken", &[("name", typed.trim())]))))
    });

    let kinds = KIND_WORDS.iter().map(|(v, w)| ((*v).to_owned(), root.tr(w))).collect();
    let kind_row = choices("gs-prop-kind", kinds, &kind, false, {
        let path = path.clone();
        move |r, v, cx| {
            let v = v.to_owned();
            edit(place, &path, r, |p| p.kind = Some(v), cx);
        }
    }, cx);

    // (What the kind picked changes, in a line: the four words alone say nothing to a player.)
    let kind_note = root.tr(&format!("gs.cust.kindNote.{kind}"));
    let kind_body = div().flex().flex_col().gap(px(8.)).child(kind_row).child(div().text_size(px(T_S)).text_color(c(MUTED)).child(kind_note));

    let aggs = setup::Agg::ALL.iter().map(|a| (a.key().to_owned(), root.tr(agg_words(*a)))).collect();
    let agg_row = choices("gs-prop-agg", aggs, p.agg.key(), text, {
        let path = path.clone();
        move |r, v, cx| {
            let a = setup::Agg::ALL.into_iter().find(|a| a.key() == v).unwrap_or_default();
            edit(place, &path, r, |p| p.agg = a, cx);
        }
    }, cx);
    let agg_body = div().flex().flex_col().gap(px(8.)).child(agg_row).child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr(if text { "gs.cust.aggText" } else { "gs.cust.aggNote" })));

    let no_total = p.agg == setup::Agg::Each;
    let this = cx.entity().downgrade();
    let switch_row = |id: &'static str, words: String, note: Option<String>, on: bool, off: bool, set: fn(&mut setup::Pick, bool)| {
        let this = this.clone();
        let path = path.clone();
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .min_h(px(34.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(T_M)).text_color(if off { c(DIM) } else { c(TEXT) }).child(words))
                    .when_some(note, |d, n| d.child(div().text_size(px(T_XS)).text_color(c(MUTED)).child(n))),
            )
            .child(Switch::new(id, on).disabled(off).on_toggle(move |v, _, cx| {
                let v = *v;
                let path = path.clone();
                let _ = this.update(cx, |r, cx| edit(place, &path, r, |p| set(p, v), cx));
            }))
    };
    let where_body = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(switch_row("gs-prop-card", root.tr("gs.cust.card"), no_total.then(|| root.tr("gs.cust.cardEach")), !p.no_card && !no_total, no_total, |p, v| p.no_card = !v))
        .child(switch_row("gs-prop-col", root.tr("gs.cust.column"), None, !p.no_column, false, |p, v| p.no_column = !v));

    // The preview: the tile as the page would show it, then each account's own number.
    let k_kind = match kind.as_str() {
        "currency" => Kind::Currency,
        "progress" => Kind::Progress,
        "text" => Kind::Text,
        _ => k.accounts.iter().find_map(|(_, a)| a.stat(&name).map(|s| s.kind)).unwrap_or(Kind::Number),
    };
    let pv = crate::pages::farm::preview(root, k.accounts, &name, k_kind, p.agg);
    let agg_for = if text { setup::Agg::Each } else { p.agg };
    let of_n = match (agg_for, k_kind) {
        (setup::Agg::Each, _) => root.tr("gs.cust.ofN.each"),
        (setup::Agg::Auto, Kind::Progress) | (setup::Agg::Max, _) => root.i18n.tv("gs.cust.ofN.max", &[("n", &pv.from.to_string())]),
        (setup::Agg::Auto, Kind::Time) | (setup::Agg::Min, _) => root.i18n.tv("gs.cust.ofN.min", &[("n", &pv.from.to_string())]),
        (setup::Agg::Avg, _) => root.i18n.tv("gs.cust.ofN.avg", &[("n", &pv.from.to_string())]),
        _ => root.i18n.tv("gs.cust.ofN.sum", &[("n", &pv.from.to_string())]),
    };
    let tile = div()
        .p(px(14.))
        .rounded(px(R_M))
        .bg(c(RAISED))
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(div().flex().items_center().gap(px(8.)).child(k.look.mark(&name, 18., cx)).child(div().min_w_0().truncate().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(crate::game_stats::label(&name))))
        .child(div().text_size(px(T_FIG)).line_height(px(29.)).font_weight(FontWeight::BOLD).text_color(if pv.total.is_some() { c(TEXT) } else { c(DIM) }).child(crate::kit::steady_number(pv.total.clone().unwrap_or_else(|| "—".into()), T_FIG, FontWeight::BOLD, cx)))
        .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(of_n));
    const EACH_N: usize = 6;
    let mut each = div().flex().flex_col();
    if pv.each.is_empty() {
        each = each.child(div().py(px(8.)).text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("gs.cust.noAccounts")));
    }
    for (who, v) in pv.each.iter().take(EACH_N) {
        each = each.child(
            div()
                .h(px(30.))
                .flex()
                .items_center()
                .gap(px(10.))
                .border_b_1()
                .border_color(c(LINE))
                .child(div().flex_1().min_w_0().truncate().text_size(px(T_S)).text_color(c(TEXT_2)).child(who.clone()))
                .child(match v {
                    Some(v) => div().flex_none().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).text_color(c(TEXT)).child(v.clone()),
                    None => div().flex_none().text_size(px(T_S)).text_color(c(DIM)).child(root.tr("gs.cust.noNumber")),
                }),
        );
    }
    if pv.each.len() > EACH_N {
        each = each.child(div().pt(px(6.)).text_size(px(T_S)).text_color(c(MUTED)).child(root.i18n.tv("gs.cust.moreAccounts", &[("n", &(pv.each.len() - EACH_N).to_string())])));
    }
    let preview = if narrow {
        div().flex().flex_col().gap(px(10.)).child(tile).child(each)
    } else {
        div().flex().items_start().gap(px(16.)).child(div().w(px(200.)).flex_none().child(tile)).child(div().flex_1().min_w_0().child(each))
    };

    let src_open = root.farm_hub.source_open;
    let source = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .pt(px(12.))
        .border_t_1()
        .border_color(c(LINE))
        .child(
            hot("gs-prop-source")
                .h(px(H_M))
                .px(px(6.))
                .rounded(px(R_S))
                .flex()
                .items_center()
                .gap(px(10.))
                .cursor_pointer()
                .tones(ca(WHITE, 0.), ca(WHITE, 0.05))
                .child(icon(if src_open { "chevronDown" } else { "chevronRight" }, 13., c(MUTED)))
                .child(div().flex_none().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(root.tr("gs.cust.source")))
                .child(div().flex_1().min_w_0().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(place_words(root, x)))
                .on_click(cx.listener(|r, _, _, cx| {
                    r.farm_hub.source_open = !r.farm_hub.source_open;
                    cx.notify();
                })),
        )
        .when(src_open, |d| d.child(div().px(px(10.)).py(px(8.)).rounded(px(R_M)).bg(c(INSET)).text_size(px(T_S)).font_family("Consolas").text_color(c(TEXT_2)).child(x.path.clone())));

    div()
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(head)
        .children(name_box.map(|b| prop(root.tr("gs.cust.name"), narrow, b)))
        .child(prop(root.tr("gs.cust.kind"), narrow, kind_body))
        .child(prop(root.tr("gs.cust.agg"), narrow, agg_body))
        .child(prop(root.tr("gs.cust.where"), narrow, where_body))
        .child(prop(root.tr("gs.cust.preview"), narrow, preview))
        .child(source)
}

/// What was hidden, to bring back: numbers turned off (kept with how they were shown), then Bloxkeep's finds said no
/// to that the collector still sees.
fn hidden_list(k: &Ctx) -> Vec<setup::Seen> {
    let mut out: Vec<setup::Seen> = k
        .s
        .parked
        .iter()
        .filter(|p| k.s.pick(&p.path).is_none())
        .map(|p| {
            let mut x = k.all.iter().find(|x| x.path == p.path).cloned().unwrap_or_else(|| setup::Seen { path: p.path.clone(), from: "value".into(), ..Default::default() });
            x.name = p.name.clone();
            x
        })
        .collect();
    for path in &k.s.hide {
        if !out.iter().any(|x| x.path == *path)
            && let Some(x) = k.all.iter().find(|x| x.path == *path)
        {
            out.push(x.clone());
        }
    }
    out
}

/// The list to add a number from (Shopify's "Add column"): searched, in three tabs (what Bloxkeep suggests, all the
/// collector sees, what was hidden) and by where it comes from. Same names are told apart by where they sit and their
/// value; one tracked already says so, one hidden comes back as it was.
fn add_pane(root: &Root, k: &Ctx, suggested: &[setup::Seen], rows: &std::collections::HashSet<String>, two: bool, cx: &mut Context<Root>) -> Div {
    let place = k.place;
    let q = entity(&root.farm_hub.search).map(|e| input_text(&e, cx).to_lowercase()).unwrap_or_default();
    let matches = |x: &setup::Seen| q.is_empty() || x.path.to_lowercase().contains(&q) || x.text.to_lowercase().contains(&q) || setup::name_for(x).to_lowercase().contains(&q) || x.name.to_lowercase().contains(&q);
    let src = root.farm_hub.add_src;
    let by_src = |x: &setup::Seen| src == 0 || source_of(x, rows) == src;
    let hidden = hidden_list(k);
    // (Everything: what a shop or a closed menu shows only when it's searched for or asked for by its source.)
    // (Unless searched for: what has nothing to track is left out, a folder with no value ("leaderstats"), an empty
    // text, a yes/no switch ("Data Loaded false").)
    let trackable = |x: &setup::Seen| {
        let t = x.text.trim();
        x.value.is_some() || !(t.is_empty() || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("false"))
    };
    let everything: Vec<&setup::Seen> = k.all.iter().filter(|x| !q.is_empty() || ((src == 4 || source_of(x, rows) != 4) && trackable(x))).collect();
    let tab = if root.farm_hub.add_tab == 0 && suggested.is_empty() { 1 } else { root.farm_hub.add_tab.min(2) };
    let mut listed: Vec<setup::Seen> = match tab {
        0 => suggested.iter().filter(|x| matches(x) && by_src(x)).cloned().collect(),
        2 => hidden.iter().filter(|x| matches(x) && by_src(x)).cloned().collect(),
        _ => everything.iter().copied().filter(|x| matches(x) && by_src(x)).cloned().collect(),
    };
    // (Numbers of one thing together under its name: Stats/Sword's Level and Exp under "Sword", in the order the
    // first of each came.)
    let mut firsts: Vec<String> = Vec::new();
    for x in &listed {
        let key = parent_of(&x.path).to_owned();
        if !firsts.contains(&key) {
            firsts.push(key);
        }
    }
    listed.sort_by_key(|x| firsts.iter().position(|k| k == parent_of(&x.path)));
    let in_group = |x: &setup::Seen| listed.iter().filter(|y| parent_of(&y.path) == parent_of(&x.path)).count();

    let close = k.list.first().filter(|_| two).map(|_| {
        IconButton::new("gs-add-close", "chevronLeft").size(H_M).tip(root.tr("gs.cust.backList")).on_click(cx.listener(|r, _, _, cx| {
            r.farm_hub.side = Side::Props;
            cx.notify();
        }))
    });
    let head = div().flex().items_center().gap(px(10.)).children(close).child(div().flex_1().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(root.tr("gs.cust.add")));
    let mut tabs = div().relative().flex().flex_wrap().gap(px(6.)).child(flow_from("gs-add-tabs"));
    for (t, words, n) in [(0u8, "gs.cust.tabSuggest", suggested.len()), (1, "gs.cust.tabAll", everything.len()), (2, "gs.cust.tabHidden", hidden.len())] {
        let on = t == tab;
        tabs = tabs.child(chip(("gs-add-tab", t as usize), on).child(root.tr(words)).child(chip_count(n, on)).on_click(cx.listener(move |r, _, _, cx| {
            r.farm_hub.add_tab = t;
            r.farm_hub.edit_page = 0;
            cx.notify();
        })));
    }
    let mut srcs = div().relative().flex().flex_wrap().gap(px(6.)).child(flow_from("gs-add-srcs"));
    for (v, words) in SOURCES {
        let on = v == src;
        srcs = srcs.child(flow_pill(("gs-add-src", v as usize), on, true).text_size(px(T_S)).child(root.tr(words)).on_click(cx.listener(move |r, _, _, cx| {
            r.farm_hub.add_src = v;
            r.farm_hub.edit_page = 0;
            cx.notify();
        })));
    }

    let total = listed.len();
    let at = root.farm_hub.edit_page.min(total.saturating_sub(1) / EDIT_ROWS);
    let mut pool = div().flex().flex_col();
    if total == 0 {
        let none = match tab {
            0 => "gs.cust.noneSuggested",
            2 => "gs.cust.noneHidden",
            _ => "gs.noMatch",
        };
        pool = pool.child(div().py(px(24.)).text_center().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr(none)));
    }
    let mut last_group: Option<&str> = None;
    // A group heads only rows that stand together on this page: one whose kin sit elsewhere in the list (or on
    // another page) stays a plain row that says where it is, not a heading over rows of other places.
    let shown: Vec<_> = listed.iter().skip(at * EDIT_ROWS).take(EDIT_ROWS).collect();
    let kin = |j: usize| -> bool {
        let p = parent_of(&shown[j].path);
        (j > 0 && parent_of(&shown[j - 1].path) == p) || shown.get(j + 1).is_some_and(|n| parent_of(&n.path) == p)
    };
    for (i, x) in shown.iter().copied().enumerate() {
        let grouped = in_group(x) >= 2 && kin(i);
        if grouped && last_group != Some(parent_of(&x.path)) {
            pool = pool.child(
                div()
                    .pt(px(14.))
                    .pb(px(4.))
                    .flex()
                    .items_baseline()
                    .gap(px(8.))
                    .border_t_1()
                    .border_color(c(LINE))
                    .child(div().flex_none().max_w(px(260.)).truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(group_title(root, x)))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(T_XS)).text_color(c(MUTED)).child(place_words(root, x))),
            );
        }
        last_group = Some(parent_of(&x.path));
        let tracked_now = k.list.iter().any(|y| y.path == x.path);
        let was_hidden = !tracked_now && is_hidden(k.s, &x.path);
        let name = if x.name.is_empty() || tab != 2 { setup::name_for(x) } else { x.name.clone() };
        // (A whole number read as one with a decimal point, "999.0", says "999".)
        let sample = match x.text.strip_suffix(".0") {
            Some(whole) if !whole.is_empty() && whole.trim_start_matches('-').bytes().all(|b| b.is_ascii_digit()) => whole.to_string(),
            _ => x.text.clone(),
        };
        let mut end = div().flex().flex_none().items_center().gap(px(6.));
        if tracked_now {
            end = end.child(tint_pill(root.tr("gs.cust.tracking"), OK));
        } else {
            let seen = x.clone();
            let label = if was_hidden { root.tr("gs.cust.restore") } else { root.tr("gs.addIt") };
            let path = x.path.clone();
            let shown_name = name.clone();
            if was_hidden && tab != 2 {
                end = end.child(div().text_size(px(T_XS)).text_color(c(MUTED)).child(root.tr("gs.cust.inHidden")));
            }
            end = end.child(Button::new(("gs-add-go", i), label).icon(if was_hidden { "history" } else { "plus" }).small().on_click(cx.listener(move |r, _, window, cx| {
                toggle(place, seen.clone(), true, r, cx);
                // (Added: it's picked and open, so its name and the rest can be set at once.)
                let now = setup::load(place);
                let name = now.pick(&path).map(|p| p.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| shown_name.clone());
                r.farm_hub.chosen = Some(path.clone());
                r.farm_hub.side = Side::Props;
                show_name(r, place, &path, &name, window, cx);
                cx.notify();
            })));
            if tab == 0 {
                let no = x.path.clone();
                end = end.child(Button::new(("gs-add-no", i), root.tr("gs.notThis")).quiet().small().on_click(cx.listener(move |r, _, _, cx| dismiss(place, no.clone(), r, cx))));
            }
        }
        pool = pool.child(
            div()
                .min_h(px(50.))
                .py(px(6.))
                .flex()
                .items_center()
                .gap(px(12.))
                // (Inside a group: set in under its name, no line between its own numbers.)
                .when(grouped, |d| d.pl(px(16.)))
                .when(!grouped, |d| d.border_t_1().border_color(c(LINE)))
                .child(k.look.mark(&name, 24., cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT)).child(crate::game_stats::label(&name)))
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .overflow_hidden()
                                .text_size(px(T_XS))
                                .when(!grouped, |d| d.child(div().min_w_0().truncate().text_color(c(MUTED)).child(place_words(root, x))))
                                .when(!sample.is_empty(), |d| d.child(div().flex_none().max_w(px(140.)).truncate().font_features(tnum()).text_color(c(TEXT_2)).child(sample.clone()))),
                        ),
                )
                .child(end),
        );
    }
    let mut pane = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(head)
        .children(entity(&root.farm_hub.search).map(|e| field(&e, Some("search"))))
        .child(tabs.child(flow_to()))
        .child(srcs.child(flow_to()))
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
        pane = pane.child(p);
    }
    if tab == 1 && q.is_empty() && src != 4 {
        pane = pane.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("gs.hiddenOut")));
    }
    pane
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
                // A setup of a game the games read don't have (shared since they were read): the games, with their
                // pictures, are read again, once for this list.
                let missing = match (&got, &h.games) {
                    (Ok(rows), Some(Ok(games))) => rows.iter().any(|s| s.place > 0 && !games.iter().any(|(g, _)| g.place == s.place)),
                    _ => false,
                };
                if missing && !h.games_busy {
                    h.games = None;
                }
                h.list = Some((place, newest, got));
            }
            // (Another game was picked meanwhile: that one's list; games missing one: read again.)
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

/// The Community couldn't be read: why, and the way to ask again.
fn out_of_reach(why: String, root: &Root, cx: &mut Context<Root>) -> Div {
    div()
        .py(px(48.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(14.))
        .child(crate::pages::release_notes::tile("alert", WARN, 48.))
        .child(div().max_w(px(460.)).text_center().text_size(px(T_L)).line_height(px(21.)).text_color(c(TEXT)).child(why))
        .child(Button::new("gs-hub-again", root.tr("fr.retry")).icon("refresh").on_click(cx.listener(|r, _, _, cx| {
            load_hub(r, true, cx);
            cx.notify();
        })))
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
                .child(div().text_size(px(T_FIG)).line_height(px(28.)).font_weight(FontWeight::BOLD).child(root.tr("gs.community")))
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
        .child(IconButton::new("gs-hub-refresh", "refresh").size(H_M).busy(loading).on_click(cx.listener(|r, _, _, cx| {
            load_hub(r, true, cx);
            cx.notify();
        })));
    let mut page = div().flex().flex_col().gap(px(14.)).child(head);
    // The Community out of reach: one line saying so, nothing to filter or list under it.
    if let Some(Err(e)) = &games {
        return page.child(out_of_reach(share_error(root, e), root, cx));
    }
    // The games, as chips: all, then each (its picture, its name, PCs tracking it now, setups shared).
    let mut chips = div().relative().flex().flex_wrap().gap(px(6.)).child(flow_from("gs-hub-games")).child(chip("gs-hub-all", place.is_none()).child(root.tr("gs.allGames")).on_click(cx.listener(|r, _, _, cx| {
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
                        .when_some(img_el, |d, p| d.child(img(p).size(px(18.)).rounded(px(R_XS)).object_fit(ObjectFit::Cover)))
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
        page = page.child(chips.child(flow_to()));
    }
    let rows = match list {
        Some((p, n, Ok(rows))) if p == place && n == newest => rows,
        Some((_, _, Err(e))) => return page.child(out_of_reach(share_error(root, &e), root, cx)),
        // (The cards on their way, as tall as they will be.)
        _ => return page.child(waiting_rows(3, w, 122., 14.)),
    };
    if rows.is_empty() {
        return page.child(
            div()
                .py(px(40.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .child(crate::pages::release_notes::tile("users", ONLINE, 48.))
                .child(div().mt(px(6.)).text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).child(root.tr("gs.hubEmptyTitle")))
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
            tags = tags.child(div().h(px(22.)).px(px(8.)).flex().items_center().rounded(px(R_XS)).bg(ca(WHITE, 0.06)).text_size(px(T_XS)).text_color(c(TEXT_2)).child(t.clone()));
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
            .child(Button::new(("gs-use", i), root.tr(if doing { "gs.taking" } else { "gs.use" })).small().icon("download").on_click(cx.listener(move |r, _, _, cx| act(r, id, "take", cx))))
            .child(if s.mine {
                IconButton::new(("gs-remove", i), "trash").size(H_M).tip(root.tr("gs.removeMine")).on_click(cx.listener(move |r, _, _, cx| act(r, id, "remove", cx)))
            } else {
                IconButton::new(("gs-report", i), "alert").size(H_M).tip(root.tr("gs.report")).on_click(cx.listener(move |r, _, _, cx| act(r, id, "report", cx)))
            });
        let game = s.game.clone().unwrap_or_default();
        // (No picture of the game: its first letter on the ground a picture waits on.)
        let first: String = [game.as_str(), s.title.as_str()].iter().find_map(|n| n.chars().find(|ch| ch.is_alphanumeric())).map(|ch| ch.to_uppercase().collect()).unwrap_or_default();
        let initial = div().size(px(64.)).flex_none().rounded(px(R_M)).bg(c(RAISED_2)).flex().items_center().justify_center().text_size(px(T_FIG)).font_weight(FontWeight::BOLD).text_color(c(TEXT_2)).child(first).into_any_element();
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
                    .child(div().min_w_0().truncate().text_size(px(T_SEC)).font_weight(FontWeight::BOLD).child(s.title.clone()))
                    .child(div().flex_none().text_size(px(T_M)).text_color(c(MUTED)).child(root.i18n.tv("gs.by", &[("name", &s.author)]))),
            )
            .when(!game.is_empty() && place.is_none(), |d| d.child(div().truncate().text_size(px(T_S)).text_color(c(TEXT_2)).child(game)))
            .when_some(s.note.clone().filter(|n| !n.is_empty()), |d, n| d.child(div().text_size(px(T_M)).text_color(c(TEXT_2)).line_height(px(19.)).child(n)))
            .child(tags);
        let mut card = surface().p(px(14.)).flex().gap(px(14.)).child(match pic {
            Some(p) => img(p).size(px(64.)).flex_none().rounded(px(R_M)).object_fit(ObjectFit::Cover).into_any_element(),
            None => initial,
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
