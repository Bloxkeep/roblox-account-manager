// Statistics › Game stats: the numbers each account's own script sends from inside its game (game_stats.rs), as a
// dashboard laid out after three references the owner picked together: 21st.dev's KPI Card Row (a card per total,
// its change and an area chart with the period before as a dashed line), Leads Data Table (a row per account, its
// face, a state pill, figures and a trend line) and Spark Table (every row's trend line shares one crosshair: moving
// along any of them shows every account's value at that moment).
use std::cell::Cell;
use std::time::Duration;

use gpui_kit::{prelude::*, *};
use crate::shell::AccountDto;

use crate::game_stats::{self, Account, Kind, automatic, setup::Agg};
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
/// Points along the big chart.
const BIG_N: usize = 96;

thread_local! {
    /// Where the trend column was drawn (left, width): every row's is the same.
    static AREA: Cell<(f32, f32)> = const { Cell::new((0., 0.)) };
    #[cfg(feature = "shot")]
    static SEEDED: Cell<bool> = const { Cell::new(false) };
}

/// What the page is showing, kept in Root (`Root::farm`).
pub struct Data {
    /// The game's numbers (0) or what its accounts carry (1).
    tab: usize,
    span: usize,
    /// The game shown (its key), when there are several.
    game: Option<String>,
    /// The stat whose trend line the rows show (and that they are sorted by).
    pick: Option<String>,
    /// The moment under the mouse along the trend lines: 0 the span's start, 1 now.
    hover: Option<f32>,
    page: usize,
    /// Whose bag is shown (Roblox user id; 0 the first).
    bag_user: i64,
    /// The bag's page.
    bag_page: usize,
    /// The bag shows only things with this attribute's value (a switch's value is "").
    bag_split: Option<(String, String)>,
    /// The stats left out of the table (the Columns menu), by name.
    hidden: std::collections::HashSet<String>,
    cols_open: bool,
    /// When a click outside the open menu closed it: the same click on its button then only closes it.
    cols_closed: Option<std::time::Instant>,
    rank_open: bool,
    /// When the Ranked by menu was closed by a press outside it (that press on its button doesn't open it again).
    rank_closed: Option<std::time::Instant>,
    /// The inventory's open sorting menu (by its place in the bar), and when a press outside closed one.
    split_open: Option<usize>,
    split_closed: Option<std::time::Instant>,
    /// Each game's stats in the places their tiles took (by the game's key), kept while the app runs: a stat an account
    /// stops sending for a moment, or sends as words, keeps its tile where it was, and a new one comes after the rest.
    /// Without them the tiles moved round as the stats came and went, and the whole block jumped.
    slots: std::cell::RefCell<std::collections::HashMap<String, Vec<(String, Kind)>>>,
    /// The page's own scroll (a game's setup keeps the list's place while one number is open in its stead).
    scroll: ScrollHandle,
    /// The page is being redrawn as numbers come in (`watch`).
    watching: Cell<bool>,
}

impl Default for Data {
    fn default() -> Self {
        // (BLOXKEEP_SHOT_BAG: a shot opens on the bag, shown once its made-up things are there.)
        let tab = usize::from(cfg!(feature = "shot") && std::env::var("BLOXKEEP_SHOT_BAG").is_ok());
        Self {
            tab,
            span: 0,
            game: None,
            pick: None,
            hover: None,
            page: 0,
            bag_user: 0,
            bag_page: 0,
            bag_split: None,
            hidden: Default::default(),
            cols_open: false,
            cols_closed: None,
            rank_open: false,
            rank_closed: None,
            split_open: None,
            split_closed: None,
            slots: Default::default(),
            scroll: ScrollHandle::new(),
            watching: Cell::new(false),
        }
    }
}

pub(crate) fn user_of(a: &AccountDto) -> i64 {
    a.user_id
}

/// A figure in a small place: 12,500 then 125K, 3.4M.
pub(crate) fn short(v: f64) -> String {
    let a = v.abs();
    let l = crate::lang::cur();
    if a < 100_000. && v.fract() == 0. {
        return thousands(v as i64);
    }
    l.decimal(&game_stats::number::compact(v))
}

/// A time left as games say it: 49s, 3m 49s, 1h 02m.
fn time_left(secs: f64) -> String {
    let s = secs.max(0.).round() as i64;
    let (us, um, uh) = crate::lang::cur().units;
    match s {
        0..60 => format!("{s}{us}"),
        60..3600 if s % 60 == 0 => format!("{}{um}", s / 60),
        60..3600 => format!("{}{um} {}{us}", s / 60, s % 60),
        _ => format!("{}{uh} {:02}{um}", s / 3600, s / 60 % 60),
    }
}

/// A number as its kind shows it: a time left as a time, progress toward a goal as "34 / 50".
pub(crate) fn as_kind(v: f64, kind: Kind, max: f64) -> String {
    match kind {
        Kind::Time => time_left(v),
        Kind::Progress if max > 0. => format!("{} / {}", short(v), short(max)),
        _ => short(v),
    }
}

pub(crate) fn signed(v: f64) -> String {
    if v > 0. { format!("+{}", short(v)) } else { short(v) }
}

/// A rate measured per hour, in the game's own time: "+7.8B/s". One too slow to show in that time ("+0/s") is said in
/// the next longer one.
fn rate_words(root: &Root, per: game_stats::Per, per_hour: f64) -> String {
    let steps = [(per_hour / 3600., "gs.perSec"), (per_hour / 60., "gs.perMin"), (per_hour, "gs.perHour")];
    let from = match per {
        game_stats::Per::Sec => 0,
        game_stats::Per::Min => 1,
        game_stats::Per::Hour => 2,
    };
    let (v, key) = steps[from..].iter().copied().find(|(v, _)| v.abs() >= 0.01).unwrap_or(steps[from]);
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
pub(crate) struct Game {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) icon: Option<String>,
    pub(crate) accounts: usize,
    /// Accounts in it now.
    pub(crate) playing: usize,
    /// Not tracked (game_stats::set_tracked).
    pub(crate) muted: bool,
    pub(crate) hidden: bool,
    /// Where an account plays it now, for a game no report has come from yet (0 for the others).
    pub(crate) place: i64,
}

/// No accounts heard from: a game played now that nothing has been read from yet.
static NO_ACCOUNTS: std::collections::BTreeMap<i64, Account> = std::collections::BTreeMap::new();

/// Opens a game's page on an account's bag (Find items' "Open bag").
pub(crate) fn open_bag(r: &mut Root, key: &str, user: i64) {
    r.farm.game = Some(key.to_owned());
    r.farm.tab = 1;
    r.farm.bag_user = user;
    r.farm.bag_page = 0;
    r.farm.bag_split = None;
    crate::pages::farm_hub::go(r, crate::pages::farm_hub::View::Stats);
    r.go(crate::pages::Page::Farm);
}

pub(crate) fn games(root: &Root, store: &game_stats::Store) -> Vec<Game> {
    let mut out: Vec<Game> = Vec::new();
    for (key, accounts) in &store.games {
        // (The account heard from last names the game.)
        let Some(a) = accounts.values().max_by_key(|a| a.at) else { continue };
        let ours = (a.place > 0).then(|| root.accounts().iter().find(|x| acc::game_place(x) == Some(a.place))).flatten();
        // (An account that joined later may have come without the game's name: the newest one heard with it.)
        let named = accounts.values().filter(|x| !x.game.is_empty()).max_by_key(|x| x.at).map(|x| x.game.clone());
        let name = ours
            .and_then(acc::game_name)
            .or(named)
            .unwrap_or_else(|| if a.place > 0 { root.i18n.tv("gs.place", &[("id", &a.place.to_string())]) } else { root.tr("gs.someGame") });
        // (Playing: an account of the vault in this game's place now.)
        let playing = accounts
            .iter()
            .filter(|(user, x)| x.place > 0 && root.accounts().iter().any(|v| user_of(v) == **user && acc::in_game(v) && store.same_game(acc::game_place(v), x.place)))
            .count();
        out.push(Game { key: key.clone(), name, icon: ours.and_then(acc::game_icon).or_else(|| (!a.icon.is_empty()).then(|| a.icon.clone())), accounts: accounts.len(), playing, muted: store.muted.contains(key), hidden: store.hidden.contains(key), place: 0 });
    }
    // A game an account of the vault plays now is on the list from the start, before anything is read from it (a game
    // whose numbers can't be read had no place on it at all: there was nothing to turn tracking on or off for).
    for v in root.accounts().iter().filter(|v| acc::in_game(v)) {
        let Some(place) = acc::game_place(v).filter(|p| *p > 0) else { continue };
        let heard = store.games.values().any(|accounts| accounts.values().any(|x| store.same_game(Some(place), x.place)));
        if heard {
            continue;
        }
        if let Some(g) = out.iter_mut().find(|g| g.place > 0 && store.same_game(Some(place), g.place)) {
            g.accounts += 1;
            g.playing += 1;
            continue;
        }
        let key = game_stats::game_key(place, "");
        let name = acc::game_name(v).unwrap_or_else(|| root.i18n.tv("gs.place", &[("id", &place.to_string())]));
        out.push(Game { muted: store.muted.contains(&key), hidden: store.hidden.contains(&key), key, name, icon: acc::game_icon(v), accounts: 1, playing: 1, place });
    }
    // The games being tracked now (an account playing them, tracking on) at the top; the rest keep their order.
    out.sort_by_key(|g| !(g.playing > 0 && !g.muted));
    out
}

/// The stats of a game's accounts, each name once, in the order they first came.
fn stat_names(rows: &[(i64, &Account)]) -> Vec<(String, Kind)> {
    let mut out: Vec<(String, Kind)> = Vec::new();
    for (_, a) in rows {
        for s in &a.stats {
            if let Some((_, kind)) = out.iter_mut().find(|(n, _)| *n == s.name) {
                // One stale text report must not hide the chart for other accounts.
                if *kind == Kind::Text && s.numeric() {
                    *kind = s.kind;
                }
            } else {
                out.push((s.name.clone(), s.kind));
            }
        }
    }
    out
}

/// A stat over the accounts, at `n` moments from `from` to `to`, put together as its setup says (summed, the most for
/// progress, by Auto); None where no account had a number yet.
fn total_line(rows: &[(i64, &Account)], name: &str, kind: Kind, agg: Agg, from: i64, to: i64, n: usize) -> Vec<Option<f64>> {
    let line = sum_line(rows, name, kind, agg, from, to, n);
    if kind != Kind::Progress || agg != Agg::Auto {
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

fn sum_line(rows: &[(i64, &Account)], name: &str, kind: Kind, agg: Agg, from: i64, to: i64, n: usize) -> Vec<Option<f64>> {
    (0..n)
        .map(|i| {
            let t = from + (to - from) * i as i64 / (n as i64 - 1).max(1);
            // (An account not read yet at `t` counts from its first number, so the line doesn't climb from nothing when it
            // comes in.)
            let vals: Vec<f64> = rows.iter().filter_map(|(_, a)| a.stat(name)?.start_in(t)).collect();
            game_stats::combine(&vals, agg, kind)
        })
        .collect()
}

/// A stat over the accounts now, as Auto puts it together (the highest progress, the soonest time left, else summed).
pub(crate) fn total_now(rows: &[(i64, &Account)], name: &str, kind: Kind) -> Option<f64> {
    total_with(rows, name, kind, Agg::Auto)
}

/// A stat over the accounts now, put together as `agg` says, from the accounts that have it.
pub(crate) fn total_with(rows: &[(i64, &Account)], name: &str, kind: Kind, agg: Agg) -> Option<f64> {
    let vals: Vec<f64> = rows.iter().filter_map(|(_, a)| a.stat(name).filter(|s| s.numeric()).map(|s| s.live())).collect();
    game_stats::combine(&vals, agg, kind)
}

/// How the player's setup has each stat shown, by its name: put together how, and left off the tiles or the table.
#[derive(Default)]
pub(crate) struct Shapes(std::collections::HashMap<String, game_stats::setup::Pick>);

impl Shapes {
    pub(crate) fn of(place: i64) -> Self {
        if place <= 0 {
            return Self::default();
        }
        Self(game_stats::setup::load(place).stats.into_iter().map(|p| (p.name.clone(), p)).collect())
    }
    pub(crate) fn agg(&self, name: &str) -> Agg {
        self.0.get(name).map_or(Agg::Auto, |p| p.agg)
    }
    /// On the tiles: not left off them, and with a total to show.
    fn card(&self, name: &str) -> bool {
        self.0.get(name).is_none_or(|p| !p.no_card && p.agg != Agg::Each)
    }
    fn column(&self, name: &str) -> bool {
        self.0.get(name).is_none_or(|p| !p.no_column)
    }
}

/// Redraws the page while it is shown (this one or Find items): when numbers or bags come in, each second a game's
/// timer turns (on the turn, `game_stats::next_turn`), and every 15 s for the "updated … ago" words. Numbers coming in
/// are looked for every 200 ms.
pub(crate) fn watch(root: &Root, cx: &mut Context<Root>) {
    if root.farm.watching.replace(true) {
        return;
    }
    cx.spawn(async move |this, cx| {
        let mut seen = 0u64;
        let mut collector = (automatic::status(), automatic::seen());
        let mut quiet = std::time::Instant::now();
        let mut turn: Option<std::time::Instant> = None;
        loop {
            let shown = this.update(cx, |r, _| {
                let shown = matches!(r.page, crate::pages::Page::Farm | crate::pages::Page::Find) && !r.locked();
                if !shown {
                    r.farm.watching.set(false);
                }
                shown
            });
            if !matches!(shown, Ok(true)) {
                return;
            }
            let v = game_stats::version();
            let next_collector = (automatic::status(), automatic::seen());
            let now = std::time::Instant::now();
            let turned = turn.is_some_and(|t| now >= t);
            if v != seen || next_collector != collector || turned || now - quiet >= Duration::from_secs(15) {
                seen = v;
                collector = next_collector;
                quiet = now;
                let _ = this.update(cx, |_, cx| cx.notify());
                turn = game_stats::next_turn();
            }
            // (To the next turn of a timer when it comes before the next look; a few ms after it, so the second has turned.)
            let wait = turn.map_or(Duration::from_millis(200), |t| (t + Duration::from_millis(8)).saturating_duration_since(std::time::Instant::now()).min(Duration::from_millis(200)));
            cx.background_executor().timer(wait).await;
        }
    })
    .detach();
}

/// Nothing to track yet: no account, and tracking off. (On, it reads whatever Roblox is open.)
pub(crate) fn no_account(root: &Root) -> bool {
    root.accounts().is_empty() && automatic::status() != automatic::Status::Running
}

pub(crate) fn tracking_controls(root: &Root, cx: &mut Context<Root>) -> Div {
    use automatic::Status;
    // (Tracking before there is an account to play with gave nothing, however long one waited.)
    if no_account(root) {
        return crate::pages::accounts::start::first_account(root, false, cx).justify_center();
    }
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
        .children(running.then(|| collector_state(root, None)))
}

/// What tracking is doing, from what the collector last said: looking for Roblox, receiving, nothing new for a
/// while, or not able to read a game (its reason in the tip). "Receiving" only once a report was taken. On a game's
/// page (`game`: the store and its place) only the Roblox windows in that game count: another game that couldn't be
/// read said "Can't read" on every game's page.
fn collector_state(root: &Root, game: Option<(&game_stats::Store, i64)>) -> AnyElement {
    let now = crate::time::now_secs();
    let mine = game.filter(|(_, place)| *place > 0);
    let seen = match mine {
        Some((store, place)) => seen_in(root, store, place),
        None => automatic::seen(),
    };
    let playing = mine.is_some_and(|(store, place)| !players_in(root, store, place).is_empty());
    // (A window whose last read failed isn't receiving, whatever it sent before it.)
    let fresh = seen.iter().filter(|s| s.error.is_none() && s.sent_at.is_some_and(|t| now - t <= 90)).count();
    let last = seen.iter().filter_map(|s| s.sent_at).max();
    let failing = seen.iter().find(|s| s.error.is_some());
    // (The collector's word for a game that keeps none of its numbers where they can be read: not "yet".)
    let none_there = failing.and_then(|s| s.error.as_deref()).is_some_and(|e| e.starts_with("No readable"));
    let (words, tone) = if fresh > 0 {
        (root.i18n.tv("gs.receiving", &[("n", &fresh.to_string())]), OK)
    } else if let Some(t) = last {
        (root.i18n.tv("gs.noNewSince", &[("t", &crate::time::ago(now - t, &root.i18n))]), WARN)
    } else if none_there {
        (root.tr("gs.noNumbers"), WARN)
    } else if failing.is_some() {
        (root.tr("gs.cantRead"), WARN)
    } else if !seen.is_empty() || playing {
        // (Roblox found; its game being read for the first time.)
        (root.tr("gs.readingGame"), MUTED)
    } else if mine.is_some() {
        (root.tr("gs.notOpen"), MUTED)
    } else {
        (root.tr("gs.lookingRoblox"), MUTED)
    };
    let said = div().min_w_0().truncate().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(tone)).child(words);
    match failing.and_then(|s| s.error.clone()) {
        Some(why) => div().id("gs-collector").min_w_0().child(said).tooltip(move |_, cx| cx.new(|_| Tip(why.clone().into())).into()).into_any_element(),
        None => said.into_any_element(),
    }
}

/// The Roblox user ids of the vault's accounts in a game now.
fn players_in(root: &Root, store: &game_stats::Store, place: i64) -> Vec<i64> {
    root.accounts().iter().filter(|v| acc::in_game(v) && store.same_game(acc::game_place(v), place)).map(user_of).collect()
}

/// What the collector says of the Roblox windows in a game: by the place it read, or by the account (a window it
/// couldn't read may come without its place).
fn seen_in(root: &Root, store: &game_stats::Store, place: i64) -> Vec<automatic::Seen> {
    let players = players_in(root, store, place);
    let mut seen = automatic::seen();
    seen.retain(|s| s.place == place || store.same_game(Some(s.place), place) || (s.place <= 0 && players.contains(&s.user)));
    seen
}

/// A game's page with nothing read from it: why, in place of an empty table.
fn nothing_read(root: &Root, store: &game_stats::Store, place: i64) -> Div {
    let none_there = place > 0 && seen_in(root, store, place).iter().any(|s| s.error.as_deref().is_some_and(|e| e.starts_with("No readable")));
    // (Not tracking at all, nothing will come however long one waits: said so; the button that starts it is in the page's head.)
    let off = automatic::status() != automatic::Status::Running;
    let (title, text) = if off {
        ("gs.offTitle", "gs.emptyText")
    } else if none_there {
        ("gs.noNumbersTitle", "gs.noNumbersText")
    } else {
        ("gs.nothingYetTitle", "gs.nothingYetText")
    };
    let none_there = none_there && !off;
    div()
        .pt(px(56.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .child(div().mb(px(6.)).child(mark_chip("trendUp", if none_there { WARN } else { FACE }, 48.)))
        .child(div().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).child(root.tr(title)))
        .child(div().max_w(px(480.)).text_size(px(T_M)).line_height(px(19.)).text_color(c(MUTED)).text_center().child(root.tr(text)))
}

/// The page's own scroll (a game's setup keeps the list's place while one number is open in its stead).
pub(crate) fn body_scroll(root: &Root) -> ScrollHandle {
    root.farm.scroll.clone()
}

/// One stat as the game's page would show it under a way of putting it together: its total (None when it has none:
/// no account has it, or Each), how many accounts made it, and each account's own number (None: has none, left out).
pub(crate) struct Preview {
    pub total: Option<String>,
    pub from: usize,
    pub each: Vec<(String, Option<String>)>,
}

pub(crate) fn preview(root: &Root, rows: &[(i64, &Account)], name: &str, kind: Kind, agg: Agg) -> Preview {
    let hide = root.state.hide_names;
    let max = rows.iter().filter_map(|(_, a)| a.stat(name)).map(|s| s.max).fold(0., f64::max);
    let mut each: Vec<(f64, String, Option<String>)> = rows
        .iter()
        .map(|(user, a)| {
            let who = match root.accounts().iter().find(|v| user_of(v) == *user) {
                Some(v) => acc::label(v),
                None if hide || a.name.is_empty() => root.tr("gs.other"),
                None => a.name.clone(),
            };
            let st = a.stat(name);
            let said = st.map(|s| if s.kind == Kind::Text || kind == Kind::Text { s.text.clone() } else { as_kind(s.live(), kind, s.max) });
            (st.filter(|s| s.numeric()).map_or(f64::MIN, |s| s.value), who, said)
        })
        .collect();
    // (Highest first, the ones without a number last.)
    each.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let from = rows.iter().filter(|(_, a)| a.stat(name).is_some_and(|s| s.numeric())).count();
    let total = if kind == Kind::Text { None } else { total_with(rows, name, kind, agg).map(|v| as_kind(v, kind, max)) };
    Preview { total, from, each: each.into_iter().map(|(_, w, v)| (w, v)).collect() }
}

/// BLOXKEEP_SHOT_FARM: made-up numbers for a shot's accounts.
#[cfg(feature = "shot")]
pub(crate) fn seed_shot(root: &Root) {
    if std::env::var("BLOXKEEP_SHOT_FARM").is_err() || SEEDED.with(Cell::get) {
        return;
    }
    let users: Vec<(i64, String)> = root.accounts().iter().filter(|a| user_of(a) > 0).take(8).map(|a| (user_of(a), acc::label(a))).collect();
    // (The accounts come a moment after the first frame.)
    if !users.is_empty() {
        SEEDED.with(|x| x.set(true));
        let place = root.accounts().iter().find_map(acc::game_place).unwrap_or(0);
        game_stats::seed_demo(&users, place);
        game_stats::setup::seed_demo(if place > 0 { place } else { 1 });
        let ids: Vec<i64> = users.iter().map(|(u, _)| *u).collect();
        game_stats::items::seed_demo(&game_stats::game_key(place, ""), &ids);
    }
}

/// One of a game's numbers in short, for the desktop widgets.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Figure {
    pub key: String,
    pub stat: String,
    pub game: String,
    pub icon: String,
    pub label: String,
    pub value: String,
    /// What it moved by over the last day, and whether that is up; None while there is nothing to compare with.
    pub change: Option<(String, bool)>,
    /// The same number as a day ago.
    pub still: bool,
    /// Its line over the last day, or since it was first read: 0 its lowest, 1 its highest.
    pub line: Vec<f32>,
}

/// Points along a widget's line.
const FIGURE_N: usize = 48;

/// What the player picked last on this page: the game and its number.
pub(crate) fn picked(root: &Root) -> (Option<&str>, Option<&str>) {
    (root.farm.game.as_deref(), root.farm.pick.as_deref())
}

/// Opens a game's page on a number.
pub(crate) fn open_stat(r: &mut Root, key: &str, stat: &str) {
    r.farm.game = Some(key.to_owned());
    r.farm.pick = Some(stat.to_owned());
    r.farm.tab = 0;
    r.farm.page = 0;
    r.farm.hover = None;
    crate::pages::farm_hub::go(r, crate::pages::farm_hub::View::Stats);
    r.go(crate::pages::Page::Farm);
}

/// The number a widget shows: the one picked on this page, else `kept` (game, number), else the first money of the first
/// game that has numbers. None when no game has any.
pub(crate) fn figure(root: &Root, kept: Option<(&str, &str)>) -> Option<Figure> {
    let (game, stat) = picked(root);
    let game = game.or(kept.map(|k| k.0));
    game_stats::with(|store| {
        let mut games = games(root, store);
        games.retain(|g| Some(g.key.as_str()) == game || !(g.hidden || g.muted));
        // (A stable sort: the picked one first, the rest as the page lists them.)
        games.sort_by_key(|g| Some(g.key.as_str()) != game);
        games.iter().find_map(|g| {
            let rows: Vec<(i64, &Account)> = store.games.get(&g.key)?.iter().map(|(u, a)| (*u, a)).collect();
            let place = page_place(store.games.get(&g.key)?);
            let shapes = Shapes::of(place);
            // (A time left runs down each second: no number for a widget.)
            let mut names: Vec<(String, Kind)> = stat_names(&rows).into_iter().filter(|(n, k)| !matches!(k, Kind::Text | Kind::Time) && shapes.card(n)).collect();
            let order = crate::pages::farm_hub::page_order(place);
            names.sort_by_key(|(n, _)| order.iter().position(|o| o == n).unwrap_or(usize::MAX));
            let named = |want: Option<&str>| want.and_then(|w| names.iter().find(|(n, _)| n == w));
            let (name, kind) = named(stat)
                .or_else(|| named(kept.filter(|k| k.0 == g.key).map(|k| k.1)))
                .or_else(|| names.iter().find(|(_, k)| *k == Kind::Currency))
                .or(names.first())?;
            let agg = shapes.agg(name);
            let now = crate::time::now_secs();
            let of = || rows.iter().filter_map(|(_, a)| a.stat(name)).filter(|s| s.numeric());
            let first = of().filter_map(|s| s.points.first().map(|p| p.0)).min().unwrap_or(now);
            let line = total_line(&rows, name, *kind, agg, first.max(now - 86_400), now, FIGURE_N);
            let best = *kind == Kind::Progress && agg == Agg::Auto;
            let value = if best { line.iter().rev().flatten().next().copied() } else { None }.or_else(|| total_with(&rows, name, *kind, agg))?;
            let start = if best { line.iter().flatten().next().copied() } else { game_stats::span_start(of(), now - 86_400, agg, *kind) };
            let moved = start.filter(|_| of().any(|s| s.points.len() > 1)).map(|s| value - s);
            let (lo, hi) = line.iter().flatten().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
            let max = of().map(|s| s.max).fold(0., f64::max);
            Some(Figure {
                key: g.key.clone(),
                stat: name.clone(),
                game: crate::pages::home::clean(&g.name),
                icon: g.icon.clone().unwrap_or_default(),
                label: total_label(root, name, *kind, agg),
                value: as_kind(value, *kind, max),
                change: moved.filter(|d| d.abs() >= 1e-9).map(|d| (signed(d), d > 0.)),
                still: moved.is_some_and(|d| d.abs() < 1e-9),
                line: line.iter().flatten().map(|v| if hi - lo < 1e-9 { 0.5 } else { ((v - lo) / (hi - lo)) as f32 }).collect(),
            })
        })
    })
}

/// The place on the rail: the games' column at the left (its title over it) and the game's page beside it, which
/// scrolls; on a narrow window the column is a list over the page.
pub fn page(root: &Root, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let this = cx.entity().downgrade();
    cx.defer(move |cx| {
        let _ = this.update(cx, |r, cx| watch(r, cx));
    });
    #[cfg(feature = "shot")]
    seed_shot(root);

    const SIDE_X: f32 = 28.;
    let side = width >= 860.;
    let scroll = root.farm.scroll.clone();
    game_stats::with(|store| {
        use crate::pages::farm_hub::{self as hub, View};
        let games = games(root, store);
        let picked = root.farm.game.clone().filter(|k| games.iter().any(|g| g.key == *k)).or_else(|| games.first().map(|g| g.key.clone()));
        let items: Vec<hub::Item> = games.iter().map(|g| hub::Item { key: g.key.clone(), name: g.name.clone(), icon: g.icon.clone(), accounts: g.accounts, playing: g.playing, muted: g.muted, hidden: g.hidden }).collect();
        let rail = hub::rail(root, &items, picked.as_deref(), side, |r: &mut Root, key: &str| {
            r.farm.game = Some(key.to_owned());
            r.farm.page = 0;
            r.farm.bag_user = 0;
            r.farm.bag_page = 0;
            r.farm.hover = None;
            r.farm.cols_open = false;
            r.farm.rank_open = false;
        }, cx);
        let main_w = if side { width - hub::RAIL_W - 2. * SIDE_X } else { width - 2. * PAGE_X };
        // (On a narrow window a game's setup has the page to itself: the games over it took its first half, and its
        // own way back leads to them.)
        let mut alone = false;
        let main: AnyElement = match (hub::view(root), picked.as_ref()) {
            (View::Hub, _) => hub::community(root, main_w, cx).into_any_element(),
            (_, None) => empty(root, cx).into_any_element(),
            (v, Some(picked)) => {
                let game = games.iter().find(|g| g.key == *picked).expect("picked is one of them");
                let accounts = store.games.get(picked).unwrap_or(&NO_ACCOUNTS);
                let place = Some(page_place(accounts)).filter(|p| *p > 0).unwrap_or(game.place);
                if v == View::Edit && place > 0 {
                    alone = !side;
                    let rows: Vec<(i64, &Account)> = accounts.iter().map(|(u, a)| (*u, a)).collect();
                    hub::editor(root, place, &game.name, game.icon.as_deref(), &rows, main_w, cx).into_any_element()
                } else {
                    stats_page(root, store, game, place, main_w, cx).into_any_element()
                }
            }
        };
        let (column, inner) = if side {
            (Some(rail), div().px(px(SIDE_X)).pt(px(22.)).pb(px(32.)).child(main))
        } else {
            (None, div().px(px(PAGE_X)).pt(px(18.)).pb(px(32.)).flex().flex_col().gap(px(16.)).children((!alone).then_some(rail)).child(main))
        };
        let body = crate::scrolled::with_bar("farm-body", &scroll, div().id("farm-body").size_full().pb(px(crate::scrolled::foot())).overflow_y_scroll().track_scroll(&scroll).child(inner));
        let frame = div().id("farm").size_full().rounded(px(R_PANEL)).bg(c(PANEL)).overflow_hidden().relative().flex();
        match column {
            Some(column) => frame.child(column).child(div().flex_1().min_w_0().h_full().child(body)).into_any_element(),
            None => frame.flex_col().child(body).into_any_element(),
        }
    })
}

/// A label can have several different values across accounts. Keep each value with
/// its own count, and only borrow pictures from a matching item of that account.
#[derive(Debug, PartialEq)]
struct ProfileValue<'a> {
    name: &'a str,
    value: &'a str,
    accounts: usize,
    icon: Option<i64>,
}

type Bags = std::collections::BTreeMap<i64, game_stats::items::Bag>;

fn profile_values<'a>(rows: &[(i64, &'a Account)], names: &'a [(String, Kind)], shapes: &Shapes, bags: &Bags) -> Vec<ProfileValue<'a>> {
    let mut out = Vec::new();
    for (name, _) in names {
        if !shapes.card(name) {
            continue;
        }
        let mut groups = std::collections::BTreeMap::new();
        for (user, account) in rows {
            let Some(stat) = account.stat(name).filter(|s| s.kind == Kind::Text && !s.text.trim().is_empty()) else { continue };
            let value = stat.text.trim();
            let (count, icons) = groups.entry(value).or_insert_with(|| (0, std::collections::BTreeSet::new()));
            *count += 1;
            if stat.icon != 0 {
                icons.insert(stat.icon);
            } else if let Some(bag) = bags.get(user) {
                icons.extend(bag.things.iter().filter(|t| t.icon != 0 && t.name.trim() == value).map(|t| t.icon));
            }
        }
        let start = out.len();
        for (value, (accounts, icons)) in groups {
            let icon = icons.first().copied().filter(|_| icons.len() == 1);
            out.push(ProfileValue { name, value, accounts, icon });
        }
        out[start..].sort_by_key(|v| std::cmp::Reverse(v.accounts));
    }
    out
}

/// The words the accounts have (a map, a class), a card for each stat: its value big when every account has the same,
/// else a thick bar in pieces, a value each by how many accounts have it, and the values under it.
fn profile_strip(values: &[ProfileValue<'_>], pics: &Pics, multi: bool, w: f32, cx: &mut Context<Root>) -> Div {
    const TONES: [u32; 6] = [ONLINE, OK, VIOLET, WARN, TEAL, BAD];
    let urls = game_stats::icons(&values.iter().filter_map(|v| v.icon).collect::<Vec<_>>());
    let groups: Vec<&[ProfileValue<'_>]> = values.chunk_by(|a, b| a.name == b.name).collect();
    let (cols, _) = grid_fit(w, 280., GRID_GAP);
    let cols = cols.min(groups.len().max(1));
    let card_w = ((w - GRID_GAP * (cols as f32 - 1.)) / cols as f32).floor();
    let mut strip = grid(GRID_GAP).items_stretch();
    for (g, group) in groups.into_iter().enumerate() {
        let name = group[0].name;
        let mut pic = |v: &ProfileValue<'_>, size: f32| {
            let url = v.icon.and_then(|id| urls.get(&id))?;
            Some(img(images::pic_sq(url, size, cx)?).size(px(size)).flex_none().object_fit(ObjectFit::Contain).into_any_element())
        };
        let card = surface().w(px(card_w)).p(px(16.)).flex().flex_col().gap(px(12.));
        if let [only] = group {
            let mark = pic(only, 40.).unwrap_or_else(|| local_mark(pics, name, 40., true));
            strip = strip.child(
                card.flex_row().items_center().child(mark).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div().flex().gap(px(8.)).text_size(px(T_S)).text_color(c(MUTED)).child(div().min_w_0().truncate().child(name.to_owned())).when(multi, |d| d.child(div().flex_none().font_features(tnum()).child(format!("×{}", only.accounts)))),
                        )
                        .child(div().line_clamp(2).text_size(px(T_SEC)).line_height(px(21.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(only.value.to_owned())),
                ),
            );
            continue;
        }
        let mut pieces = div().w_full().h(px(10.)).flex().gap(px(3.));
        let mut said = div().id(("gs-profile", g)).max_h(px(150.)).overflow_y_scroll().flex().flex_wrap().gap_x(px(16.)).gap_y(px(8.));
        for (i, v) in group.iter().enumerate() {
            let tone = if group.len() > TONES.len() && i >= TONES.len() { MUTED } else { TONES[i % TONES.len()] };
            pieces = pieces.child(div().h_full().min_w(px(4.)).flex_basis(px(0.)).rounded_full().bg(c(tone)).map(|mut d| {
                d.style().flex_grow = Some(v.accounts as f32);
                d
            }));
            said = said.child(
                div()
                    .max_w_full()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(T_M))
                    .child(pic(v, 18.).unwrap_or_else(|| div().w(px(4.)).h(px(14.)).flex_none().rounded_full().bg(c(tone)).into_any_element()))
                    .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).text_color(c(TEXT)).child(v.value.to_owned()))
                    .child(div().flex_none().text_color(c(MUTED)).font_features(tnum()).child(format!("×{}", v.accounts))),
            );
        }
        strip = strip.child(
            card.child(
                div().flex().items_center().gap(px(8.)).child(local_mark(pics, name, 24., true)).child(div().min_w_0().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(name.to_owned())),
            )
            .child(pieces)
            .child(said),
        );
    }
    strip
}

/// The place whose setup a game's page goes by (its order of numbers, their shapes, Customize): one for the game while
/// its accounts are in several of its places (a lobby, a match), the one set up by the player, else the one most of its
/// accounts are in, else the lowest. Taken from the account that reported last, it changed with every report of
/// accounts in two places, and the page's numbers jumped round each time.
fn page_place<'a>(accounts: impl IntoIterator<Item = (&'a i64, &'a Account)>) -> i64 {
    let mut places: std::collections::BTreeMap<i64, usize> = Default::default();
    for (_, a) in accounts {
        if a.place > 0 {
            *places.entry(a.place).or_default() += 1;
        }
    }
    places
        .into_iter()
        .max_by_key(|(p, n)| (!game_stats::setup::load(*p).stats.is_empty(), *n, std::cmp::Reverse(*p)))
        .map_or(0, |(p, _)| p)
}

/// A game's page: its picture and name with its setup's buttons, then its numbers.
fn stats_page(root: &Root, store: &game_stats::Store, game: &Game, place: i64, w: f32, cx: &mut Context<Root>) -> Div {
    let picked = game.key.clone();
    let rows: Vec<(i64, &Account)> = store.games.get(&picked).unwrap_or(&NO_ACCOUNTS).iter().map(|(u, a)| (*u, a)).collect();
    // In the order the game's setup lists them (Customize), the ones it doesn't list after, as they came.
    let names = {
        let mut slots = root.farm.slots.borrow_mut();
        let kept = slots.entry(picked.clone()).or_default();
        for (n, k) in stat_names(&rows) {
            match kept.iter_mut().find(|(x, _)| *x == n) {
                // (Once a number, its tile stays one: words now and then don't take it away.)
                Some(slot) if k != Kind::Text => slot.1 = k,
                Some(_) => {}
                None => kept.push((n, k)),
            }
        }
        kept.clone()
    };
    let mut names = names;
    let order = crate::pages::farm_hub::page_order(place);
    names.sort_by_key(|(n, _)| order.iter().position(|o| o == n).unwrap_or(usize::MAX));
    // Each stat's picture from the game (the script found it in the game's screens), by the stat's name.
    let pics = Pics { urls: stat_icon_urls(&rows, &names), own: own_marks(&names) };
    let numeric: Vec<&(String, Kind)> = names.iter().filter(|(_, k)| *k != Kind::Text).collect();
    let shapes = Shapes::of(place);
    let cards: Vec<&(String, Kind)> = numeric.iter().copied().filter(|(n, _)| shapes.card(n)).collect();
    let trend = root.farm.pick.clone()
        .filter(|p| numeric.iter().any(|(n, _)| n == p))
        .or_else(|| numeric.iter().find(|(_, k)| *k == Kind::Currency).or(numeric.first()).map(|(n, _)| n.clone()));
    let span_i = root.farm.span.min(SPANS.len() - 1);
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
    let has_text = rows.iter().any(|(_, a)| a.stats.iter().any(|s| s.kind == Kind::Text));
    let updated = rows.iter().map(|(_, a)| a.at).max();
    let mut page = div().flex().flex_col().gap(px(GRID_GAP)).child(game_head(root, game, place, updated, now, cx));
    {
        let tab = root.farm.tab.min(1);
        let this = cx.entity().downgrade();
        let tabs = div().flex().flex_none().child(Segmented::new("gs-tab", tab.to_string()).item("0", root.tr("gs.tabStats")).item("1", root.tr("gs.tabBag")).on_select(move |v, _, cx| {
            let tab = if v == "1" { 1 } else { 0 };
            let _ = this.update(cx, |r, cx| {
                r.farm.tab = tab;
                cx.notify();
            });
        }));
        if tab == 0 {
            // (One row of controls where the page is wide enough for both.)
            let tools = toolbar(root, store, place, &picked, span_i, muted, cx);
            page = if w >= 960. { page.child(div().flex().items_center().gap(px(20.)).child(tabs).child(tools.flex_1().min_w_0())) } else { page.child(tabs).child(tools) };
        } else {
            page = page.child(tabs);
            let bags = game_stats::items::bags(&picked);
            if bags.is_empty() {
                return page.child(surface().p(px(18.)).text_color(c(MUTED)).child(root.tr("find.noBagYet")));
            }
            // (The game's universe, for the pictures shared through the bot.)
            let universe = picked.strip_prefix('u').and_then(|u| u.parse::<i64>().ok())
                .or_else(|| picked.strip_prefix('p').and_then(|p| p.parse::<i64>().ok()).and_then(|p| store.universes.get(&p).copied()))
                .unwrap_or(0);
            return page.child(bag_view(root, &rows, &bags, universe, &game.name, w, cx));
        }
    }
    if muted {
        page = page.child(div().text_size(px(T_S)).text_color(c(WARN)).child(root.tr("gs.notTrackedNote")));
    }
    if rows.is_empty() && !muted {
        return page.child(nothing_read(root, store, place));
    }
    if has_text {
        let profile = game_stats::items::with_bags(&picked, |bags| profile_values(&rows, &names, &shapes, bags));
        if !profile.is_empty() {
            page = page.child(profile_strip(&profile, &pics, rows.len() > 1, w, cx));
        }
    }
    if let Some(top) = overview(root, &rows, &cards, &shapes, &pics, trend.as_deref(), per, span, now, w, cx) {
        page = page.child(top);
    }
    let in_table: Vec<(String, Kind)> = names.iter().filter(|(n, _)| shapes.column(n) || Some(n.as_str()) == trend.as_deref()).cloned().collect();
    page.child(table(root, store, &rows, &in_table, &pics, trend.as_deref(), span, now, w, cx))
}

/// One kind of thing in a bag: how many, whether one is in the hands, its picture.
struct Pile<'a> {
    first: &'a game_stats::items::Thing,
    count: usize,
    held: bool,
    /// How many of them a game screen lists among a few (its first such screen).
    listed: usize,
    screen: Option<&'a str>,
}

/// What an account carries: its accounts to pick from, then its things as tiles (the Inventory's tiles), the same
/// things as one tile with their count, the ones in its hands first.
fn bag_view(root: &Root, rows: &[(i64, &Account)], bags: &std::collections::BTreeMap<i64, game_stats::items::Bag>, universe: i64, game_name: &str, w: f32, cx: &mut Context<Root>) -> Div {
    let users: Vec<i64> = bags.keys().copied().collect();
    let user = Some(root.farm.bag_user).filter(|u| bags.contains_key(u)).unwrap_or(users[0]);
    let name_of = |u: i64| rows.iter().find(|(id, _)| *id == u).map(|(_, a)| a.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| u.to_string());
    let bag = &bags[&user];
    let splits = game_stats::items::splits(&bag.things);
    // (A pick another account's bag doesn't sort by is dropped.)
    let picked = root.farm.bag_split.clone().filter(|(a, v)| splits.iter().any(|s| s.attribute == *a && s.values.iter().any(|x| x.0 == *v)));
    let mut piles: Vec<Pile> = Vec::new();
    for t in bag.things.iter().filter(|t| picked.as_ref().is_none_or(|(a, v)| game_stats::items::is_in(t, a, v))) {
        // (A thing a game keeps as a name with how many, "Royal Jelly" = 3, counts as that many.)
        let many = game_stats::items::amount(t);
        match piles.iter_mut().find(|p| p.first.name == t.name) {
            Some(p) => {
                p.count += many;
                p.held |= t.equipped;
                if let Some(s) = t.screens.first() {
                    p.listed += 1;
                    p.screen.get_or_insert(s);
                }
            }
            None => piles.push(Pile { first: t, count: many, held: t.equipped, listed: usize::from(!t.screens.is_empty()), screen: t.screens.first().map(String::as_str) }),
        }
    }
    piles.sort_by(|a, b| b.held.cmp(&a.held).then((b.listed > 0).cmp(&(a.listed > 0))).then(b.count.cmp(&a.count)).then_with(|| a.first.name.cmp(&b.first.name)));
    // (A picture that is one part of a sheet is cut to that part.)
    let pic_of = |t: &game_stats::items::Thing| (t.icon, t.icon_rect.map(|r| r.map(|v| v.max(0.) as u32)));
    let urls = game_stats::icon_urls(&piles.iter().map(|p| pic_of(p.first)).filter(|(i, _)| *i != 0).collect::<Vec<_>>());
    // Things the game gave no picture Roblox shows (none, or a private one): the picture everyone shares, by name.
    // (A picture of the game's that failed to load counts as none.)
    let bare: Vec<&str> = piles.iter().filter(|p| urls.get(&pic_of(p.first)).is_none_or(|u| images::failed(u, cx))).map(|p| p.first.name.as_str()).collect();
    let shared = game_stats::shared_pics::pictures(universe, game_name, &bare);

    let mut out = div().flex().flex_col().gap(px(16.));
    if users.len() > 1 {
        out = out.child(div().relative().flex().flex_wrap().gap(px(6.)).child(flow_from("gs-bag-users")).children(users.iter().enumerate().map(|(i, u)| {
            let u = *u;
            chip(("gs-bag-user", i), u == user).child(name_of(u)).on_click(cx.listener(move |r, _, _, cx| {
                r.farm.bag_user = u;
                r.farm.bag_page = 0;
                cx.notify();
            }))
        })).child(flow_to()));
    }
    let now = crate::time::now_secs();
    let kinds = bag.things.iter().map(|t| t.name.as_str()).collect::<std::collections::BTreeSet<_>>().len();
    let gained = bag.gained_all();
    let summary = div()
            .flex()
            .flex_wrap()
            .gap_x(px(14.))
            .gap_y(px(2.))
            .text_size(px(T_M))
            .font_weight(FontWeight::MEDIUM)
            .text_color(c(TEXT_2))
            .child(root.i18n.tv("gs.bagSummary", &[("n", &crate::kit::thousands(bag.things.len() as i64)), ("k", &kinds.to_string()), ("t", &crate::time::ago(now - bag.at, &root.i18n))]))
            // (This play session: how many came in, and the last one.)
            .when(gained > 0, |d| d.child(div().text_color(c(OK)).font_features(tnum()).child(root.i18n.tv("gs.newSession", &[("n", &crate::kit::thousands(gained as i64))]))))
            .when(!bag.newest.is_empty() && bag.newest_at >= bag.since, |d| {
                d.child(div().flex_none().child(root.i18n.tv("gs.newestThing", &[("name", &bag.newest), ("t", &crate::time::ago(now - bag.newest_at, &root.i18n))])))
            });
    out = out.child(div().flex().flex_col().gap(px(3.)).child(summary).child(small_note(root.tr("gs.bagScope"))));
    // The game's own sorting, in one bar: a menu button per way it sorts ("Rarity", "Bag"), naming the value picked;
    // a switch ("Favorite") is a button of its own. One pick at a time; Clear drops it.
    if !splits.is_empty() {
        let mut bar = div().flex().flex_wrap().items_center().gap(px(8.));
        for (r, split) in splits.iter().enumerate() {
            let words = game_stats::items::screen_words(&split.attribute);
            let mine = picked.as_ref().filter(|(a, _)| *a == split.attribute);
            if split.values.iter().all(|v| v.0.is_empty()) {
                let on = mine.is_some();
                let pick = (split.attribute.clone(), String::new());
                let n = split.values.first().map_or(0, |v| v.1);
                bar = bar.child(
                    chip(("gs-split-on", r), on)
                        .child(div().flex().gap(px(6.)).child(words).child(div().font_features(tnum()).text_color(c(if on { TEXT_2 } else { DIM })).child(crate::kit::thousands(n as i64))))
                        .on_click(cx.listener(move |r, _, _, cx| {
                            let s = &mut r.farm.bag_split;
                            *s = if s.as_ref() == Some(&pick) { None } else { Some(pick.clone()) };
                            r.farm.bag_page = 0;
                            r.farm.split_open = None;
                            cx.notify();
                        })),
                );
                continue;
            }
            let open = root.farm.split_open == Some(r);
            let shown = match mine {
                Some((_, v)) => format!("{words}: {v}"),
                None => words.clone(),
            };
            let mut button = Button::new(("gs-split-btn", r), shown).icon_end("chevronDown").on_click(cx.listener(move |rt, _, _, cx| {
                let just = rt.farm.split_closed.is_some_and(|at| at.elapsed().as_millis() < 300);
                rt.farm.split_closed = None;
                rt.farm.split_open = if just || rt.farm.split_open == Some(r) { None } else { Some(r) };
                cx.notify();
            }));
            if mine.is_some() {
                button = button.primary();
            }
            let mut wrap = div().relative().flex_none().child(button);
            let key = format!("gs-split-{r}");
            if acc::pop_alive(&key, open) {
                let mut menu = div()
                    .id(("gs-split-menu", r))
                    .occlude()
                    .min_w(px(220.))
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .p(px(4.))
                    .rounded(px(R_L))
                    .border_1()
                    .border_color(ca(WHITE, 0.))
                    .flex()
                    .flex_col()
                    .on_mouse_down_out(cx.listener(move |rt, _, _, cx| {
                        if rt.farm.split_open == Some(r) {
                            rt.farm.split_open = None;
                            rt.farm.split_closed = Some(std::time::Instant::now());
                            cx.notify();
                        }
                    }));
                for (i, (value, count)) in split.values.iter().enumerate() {
                    let on = mine.is_some_and(|(_, v)| v == value);
                    let pick = (split.attribute.clone(), value.clone());
                    menu = menu.child(
                        menu_row(("gs-split-pick", r * 1000 + i))
                            .gap(px(8.))
                            .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                            .child(div().min_w_0().flex_1().truncate().child(value.clone()))
                            .child(div().flex_none().font_features(tnum()).text_color(glass_quiet()).child(crate::kit::thousands(*count as i64)))
                            .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
                            .on_click(cx.listener(move |rt, _, _, cx| {
                                let s = &mut rt.farm.bag_split;
                                *s = if s.as_ref() == Some(&pick) { None } else { Some(pick.clone()) };
                                rt.farm.bag_page = 0;
                                rt.farm.split_open = None;
                                cx.notify();
                            })),
                    );
                }
                wrap = wrap.child(popup(PopAt::BelowLeft(40.), key, open, menu));
            }
            bar = bar.child(wrap);
        }
        if picked.is_some() {
            bar = bar.child(Button::new("gs-split-clear", root.tr("gs.clearPick")).quiet().on_click(cx.listener(|r, _, _, cx| {
                r.farm.bag_split = None;
                r.farm.bag_page = 0;
                cx.notify();
            })));
        }
        out = out.child(bar);
    }
    let per = 48;
    let page = root.farm.bag_page.min(piles.len().saturating_sub(1) / per);
    let (_, tile_w) = grid_fit(w, 124., GRID_GAP);
    // (On a picture theme with glass on the blocks only, the words stand on the tile too: on the clear panel the
    // picture ran through them.)
    let solid = crate::theme::glass_blocks();
    let pad = if solid { 7. } else { 0. };
    let art = tile_w - 2. * pad;
    let side = art - 18.;
    let tiles: Vec<AnyElement> = piles
        .iter()
        .skip(page * per)
        .take(per)
        .enumerate()
        .map(|(i, p)| {
            // (The game's picture, else the shared one, skipping one that failed to load; till one is in, a stand-in.)
            let pic = [urls.get(&pic_of(p.first)), shared.get(&p.first.name)].into_iter().flatten().find(|u| !images::failed(u, cx)).and_then(|u| images::pic_pair(u, side, side, cx));
            let mut sub: Vec<AnyElement> = Vec::new();
            if p.count > 1 {
                sub.push(div().flex_none().font_features(tnum()).child(format!("×{}", crate::kit::thousands(p.count as i64))).into_any_element());
            }
            if p.held {
                sub.push(div().flex_none().text_color(c(OK)).child(root.tr("gs.inHand")).into_any_element());
            }
            // (How many of it came in this session.)
            let came = bag.gained(&p.first.name);
            if came > 0 {
                sub.push(div().flex_none().font_features(tnum()).text_color(c(OK)).child(root.i18n.tv("gs.newN", &[("n", &crate::kit::thousands(came as i64))])).into_any_element());
            }
            // (The game's own screen that lists them, by its name: "2 in Active Pets".)
            if let Some(screen) = p.screen {
                let screen = game_stats::items::screen_words(screen);
                let words = if p.count > 1 { root.i18n.tv("gs.onScreenN", &[("n", &p.listed.to_string()), ("screen", &screen)]) } else { root.i18n.tv("gs.onScreen", &[("screen", &screen)]) };
                sub.push(div().min_w_0().truncate().text_color(c(OK)).child(words).into_any_element());
            }
            div()
                .id(("gs-bag-thing", i))
                .w(px(tile_w))
                .flex()
                .flex_col()
                .gap(px(6.))
                .when(solid, |d| d.p(px(pad)).rounded(px(R_L)).bg(c(RAISED)))
                .child(div().w(px(art)).h(px(art)).rounded(px(R_L)).when(!solid, |d| d.bg(c(RAISED)).border_1().border_color(c(LINE))).flex().items_center().justify_center().map(|d| match pic {
                    Some((src, key)) => d.child(fade_in(img(src).size(px(side)).object_fit(ObjectFit::Contain), &key)),
                    None => d.child(stand_in(&p.first.name, side)),
                }))
                // (Every tile as tall as the next: two lines for the name, one for what it is up to, so a row's names and
                // lines sit level whatever the name's length.)
                .child(div().h(px(32.)).text_size(px(T_S)).line_height(px(16.)).text_color(c(TEXT_2)).line_clamp(2).child(p.first.name.clone()))
                .child(div().h(px(16.)).flex().items_center().gap_x(px(10.)).overflow_hidden().whitespace_nowrap().text_size(px(T_S)).line_height(px(16.)).text_color(c(MUTED)).children(sub))
                .into_any_element()
        })
        .collect();
    out = out.child(grid(GRID_GAP).children(tiles));
    let pages = crate::pages::pager(root, "gs-bag-pages", page, per, piles.len(), false, false, |r, p, cx| {
        r.farm.bag_page = p;
        cx.notify();
    }, cx);
    out.children(pages)
}

/// A thing's stand-in till its picture is in (or when it has none): the first letters of its name's first two words
/// on a ground of a colour the name always gets, drawn here, so a bag shows at once with no network.
fn stand_in(name: &str, side: f32) -> AnyElement {
    let shown = game_stats::shared_pics::bare(name);
    let letters: String = shown.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(2).filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).collect();
    if letters.is_empty() {
        return icon("image", 20., c(DIM)).into_any_element();
    }
    let hue = crate::pages::stats::hue_of(&game_stats::shared_pics::key(name));
    let size = side * 0.72;
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(R_L))
        .bg(crate::pages::stats::oklch(0.34, 0.06, hue, 1.))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px((size * 0.36).clamp(14., 30.)))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(crate::pages::stats::oklch(0.88, 0.07, hue, 1.))
        .child(letters)
        .into_any_element()
}

/// The game's picture and name, its accounts, and its setup's buttons (a game the collector reads, by its place).
/// The game's head: its picture, its name, how many accounts, how many play it now and when it last sent; its setup's
/// buttons at the right.
fn game_head(root: &Root, g: &Game, place: i64, updated: Option<i64>, now: i64, cx: &mut Context<Root>) -> Div {
    let pic = g.icon.as_deref().and_then(|u| images::pic_sq(u, 48., cx));
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(14.))
        .child(match pic {
            Some(p) => img(p).size(px(48.)).flex_none().rounded(px(R_L)).object_fit(ObjectFit::Cover).into_any_element(),
            None => mark_chip("trendUp", FACE, 48.).into_any_element(),
        })
        .child(
            div()
                .flex_1()
                .min_w(px(200.))
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(div().truncate().text_size(px(T_FIG)).line_height(px(29.)).font_weight(FontWeight::BOLD).child(g.name.clone()))
                .child(
                    div()
                        .flex()
                        .gap(px(14.))
                        .overflow_hidden()
                        .text_size(px(T_M))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(MUTED))
                        .child(div().flex_none().child(root.i18n.tv("gs.accountsN", &[("n", &g.accounts.to_string())])))
                        .when(g.playing > 0, |d| d.child(div().flex_none().text_color(c(OK)).child(root.i18n.tv("gs.playingN", &[("n", &g.playing.to_string())]))))
                        .when_some(updated, |d, at| d.child(div().flex_none().font_features(tnum()).child(root.i18n.tv("gs.updatedAgo", &[("t", &crate::time::ago(now - at, &root.i18n))])))),
                ),
        )
        .when(place > 0, |d| d.child(crate::pages::farm_hub::game_buttons(root, cx)))
}

fn empty(root: &Root, cx: &mut Context<Root>) -> Div {
    let (title, text) = match automatic::status() {
        automatic::Status::Running => ("gs.waitingTitle", "gs.waitingText"),
        _ if no_account(root) => ("gs.emptyTitle", "gs.needAcc"),
        automatic::Status::Stopped | automatic::Status::Exited => ("gs.emptyTitle", "gs.emptyText"),
    };
    // (Stopped by itself: said over the shapes, where the button that starts it again is.)
    let after = div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .when(automatic::status() == automatic::Status::Exited, |d| d.child(div().text_size(px(T_M)).text_color(c(WARN)).child(root.tr("gs.collectorExited"))))
        .child(crate::pages::ghost::stats());
    crate::pages::auto::start_sheet(root.tr(title), root.tr(text), Some(tracking_controls(root, cx).into_any_element()), Vec::new(), Some(after.into_any_element()))
}

/// The row under the head (Umami's Filter … Last 24 hours row): tracking this game and what the collector is doing at
/// the left; starting or stopping it, the script and the span at the right.
fn toolbar(root: &Root, store: &game_stats::Store, place: i64, picked: &str, span_i: usize, muted: bool, cx: &mut Context<Root>) -> Div {
    use automatic::Status;
    let running = automatic::status() == Status::Running;
    let track = if running {
        Button::new("gs-track", root.tr("gs.stopAll")).icon("stop")
    } else {
        Button::new("gs-track", root.tr("gs.startTracking")).icon("play").primary()
    };
    let mut spans = div().relative().flex().flex_none().p(px(3.)).gap(px(2.)).rounded(px(R_M)).bg(c(INSET)).border_1().border_color(c(LINE)).child(flow_from("gs-spans"));
    for (i, (_, key)) in SPANS.iter().enumerate() {
        let on = i == span_i;
        spans = spans.child(
            segment(("gs-span", i), on)
                .h(px(H_L - 8.))
                .px(px(12.))
                .child(root.tr(key))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.farm.span = i;
                    r.farm.hover = None;
                    cx.notify();
                })),
        );
    }
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(10.))
        .child(
            div().flex().flex_none().items_center().gap(px(10.)).child(Switch::new("gs-track-game", !muted).on_toggle({
                let key = picked.to_owned();
                let this = cx.entity().downgrade();
                move |on, _, cx| {
                    game_stats::set_tracked(&key, *on);
                    let _ = this.update(cx, |_, cx| cx.notify());
                }
            }))
            .child(div().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT_2)).child(root.tr("gs.trackGame"))),
        )
        .children(running.then(|| div().ml(px(8.)).min_w_0().child(collector_state(root, Some((store, place))))))
        .child(div().flex_1())
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .child(track.on_click(cx.listener(move |r, _, _, cx| {
                    if let Err(error) = automatic::turn(!running) {
                        let key = match error {
                            automatic::Error::Missing => "gs.collectorMissing",
                            automatic::Error::Launch => "gs.collectorLaunchFailed",
                            automatic::Error::Stop => "gs.collectorStopFailed",
                        };
                        r.say(r.tr(key), "bad");
                    }
                    cx.notify();
                })))
                .child(spans.child(flow_to())),
        )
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

/// The icon and colour a stat's name calls for, checked in this order ("Money/s" is a rate before it is money). Each
/// is a whole word of the name, or the word without its plural ("Trophies", "Boxes", "KOs"): "Vote start" isn't a star
/// and "Crates" isn't a rate.
const CALLS: [(&[&str], &str, u32); 19] = [
    (&["income", "rate", "cps", "dps", "persec", "persecond", "permin", "perminute", "perhour"], "trendUp", OK),
    (&["money", "cash", "coin", "gold", "dollar", "buck", "credit", "robux", "token", "beli", "yen", "currency", "bux"], "coins", FACE),
    (&["gem", "diamond", "crystal", "pearl", "jewel", "shard", "ruby", "emerald", "sapphire", "fragment"], "gem", TEAL),
    (&["speed", "fast", "walk", "walkspeed", "agility", "energy", "stamina", "mana"], "zap", WARN),
    (&["click", "tap", "clicks", "taps"], "mouse", ONLINE),
    (&["wave", "stage", "round", "floor", "zone", "world", "area", "map", "island", "chapter", "progress", "checkpoint"], "flag", ONLINE),
    (&["level", "lvl", "xp", "exp", "experience", "rank", "prestige", "star", "mastery", "tier"], "star", FACE),
    (&["win", "trophy", "victory", "champion", "score", "point", "medal"], "trophy", FACE),
    (&["kill", "damage", "dmg", "attack", "slay", "sword", "defeat", "ko", "headshot", "bounty", "melee", "gun", "assist"], "sword", BAD),
    (&["defense", "defence", "armor", "armour", "shield", "block"], "shield", TEAL),
    (&["health", "hp", "heart", "live", "life"], "heart", BAD),
    (&["egg", "hatch", "pet"], "egg", VIOLET),
    (&["strength", "power", "muscle", "str"], "dumbbell", WARN),
    (&["rebirth", "reroll", "reset", "respawn", "reborn", "ascend", "ascension"], "repeat", VIOLET),
    (&["time", "playtime", "minute", "hour", "day", "timer", "until", "cooldown"], "clock", ONLINE),
    (&["gift", "reward", "crate", "chest", "box", "spin", "loot", "pity"], "gift", VIOLET),
    (&["key"], "key", WARN),
    (&["ping", "fps"], "activity", OK),
    (&["unit", "card", "collection", "inventory", "item"], "layers", VIOLET),
];

/// A name's words, lowercase: split at spaces, marks and a small letter followed by a capital ("SessionKills",
/// "gem_amount", "Coins/s" → "coins", "s"), with "per sec" said as one ("persec").
fn name_words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut now = String::new();
    let mut prev_lower = false;
    for ch in name.chars() {
        if !ch.is_alphanumeric() {
            if !now.is_empty() {
                words.push(std::mem::take(&mut now));
            }
            if ch == '/' {
                words.push("per".into());
            }
            prev_lower = false;
            continue;
        }
        if ch.is_uppercase() && prev_lower && !now.is_empty() {
            words.push(std::mem::take(&mut now));
        }
        prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
        now.extend(ch.to_lowercase());
    }
    if !now.is_empty() {
        words.push(now);
    }
    // ("per" with a span after it is one word: "Coins/s", "Gems per Second".)
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if words[i] == "per" && let Some(next) = words.get(i + 1) {
            let span = match next.as_str() {
                "s" | "sec" | "second" | "seconds" => Some("persec"),
                "m" | "min" | "minute" | "minutes" => Some("permin"),
                "h" | "hr" | "hour" | "hours" => Some("perhour"),
                _ => None,
            };
            if let Some(span) = span {
                out.push(span.to_string());
                i += 2;
                continue;
            }
        }
        out.push(words[i].clone());
        i += 1;
    }
    out
}

/// The icon and colour a stat's name calls for (CALLS), if any of its words does.
fn called_mark(name: &str) -> Option<(&'static str, u32)> {
    let words = name_words(name);
    let forms = |w: &str| -> Vec<String> {
        let mut f = vec![w.to_string()];
        if let Some(b) = w.strip_suffix("ies") {
            f.push(format!("{b}y"));
        }
        if let Some(b) = w.strip_suffix("es") {
            f.push(b.to_string());
        }
        if let Some(b) = w.strip_suffix('s') {
            f.push(b.to_string());
        }
        f
    };
    let all: Vec<String> = words.iter().flat_map(|w| forms(w)).collect();
    // (Joined too, for a name written as one word of two: "WalkSpeed" is split, "walkspeed" isn't.)
    let joined: String = words.concat();
    CALLS.iter().find(|(keys, _, _)| keys.iter().any(|k| all.iter().any(|w| w == k) || joined == *k)).map(|(_, i, t)| (*i, *t))
}

/// For a name that calls for none, or whose icon another stat on the page took: the next not taken.
const SPARE: [(&str, u32); 8] = [("gauge", ONLINE), ("activity", OK), ("layers", VIOLET), ("tag", TEAL), ("chip", WARN), ("bookmark", BAD), ("star", FACE), ("gift", VIOLET)];

/// The page's stats each with an icon no other stat on it has.
fn own_marks(names: &[(String, Kind)]) -> std::collections::HashMap<String, (&'static str, u32)> {
    let mut taken: Vec<&'static str> = Vec::new();
    let mut out = std::collections::HashMap::new();
    for (name, kind) in names {
        let called = called_mark(name).filter(|(i, _)| !taken.contains(i));
        // Unknown languages and made-up names still have a useful type.
        let by_kind = match kind {
            Kind::Currency => Some(("coins", FACE)),
            Kind::Progress => Some(("star", FACE)),
            Kind::Time => Some(("clock", ONLINE)),
            Kind::Text => Some(("tag", TEAL)),
            Kind::Number => None,
        };
        let mark = called.or(by_kind.filter(|(i, _)| !taken.contains(i))).or_else(|| SPARE.iter().copied().find(|(i, _)| !taken.contains(i))).unwrap_or(("gauge", MUTED));
        taken.push(mark.0);
        out.insert(name.clone(), mark);
    }
    out
}

/// What a game's setup shows beside its numbers, as the game's page shows them: each one's mark, and its value over
/// all the accounts (the setup's own "seen" values are one account's, and read as wrong beside the page).
pub(crate) struct EditLook {
    pics: Pics,
    values: std::collections::HashMap<String, String>,
}

impl EditLook {
    pub(crate) fn mark(&self, name: &str, size: f32, cx: &mut Context<Root>) -> AnyElement {
        stat_mark(&self.pics, name, size, true, cx)
    }

    pub(crate) fn value(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }
}

/// Each stat's picture from the game (the collector found it in the game's screens), by the stat's name: the part of
/// it the game shows when that is one part of a sheet of many.
fn stat_icon_urls(rows: &[(i64, &Account)], names: &[(String, Kind)]) -> std::collections::HashMap<String, String> {
    let ids: Vec<(String, (i64, Option<[u32; 4]>))> = names
        .iter()
        .filter_map(|(n, _)| Some((n.clone(), rows.iter().find_map(|(_, a)| a.stat(n).filter(|s| s.icon != 0).map(|s| (s.icon, s.icon_rect)))?)))
        .collect();
    let urls = game_stats::icon_urls(&ids.iter().map(|(_, i)| *i).collect::<Vec<_>>());
    ids.into_iter().filter_map(|(n, i)| Some((n, urls.get(&i)?.clone()))).collect()
}

/// `more`: the setup's names the page has no numbers for yet (each still gets a mark of its own).
pub(crate) fn edit_look(rows: &[(i64, &Account)], more: &[String], shapes: &Shapes) -> EditLook {
    let page = stat_names(rows);
    let mut names = page.clone();
    for n in more {
        if !names.iter().any(|(x, _)| x == n) {
            names.push((n.clone(), Kind::Number));
        }
    }
    let pics = Pics { urls: stat_icon_urls(rows, &page), own: own_marks(&names) };
    let mut values = std::collections::HashMap::new();
    for (n, k) in &page {
        let said = if *k == Kind::Text {
            rows.iter().filter_map(|(_, a)| a.stat(n)).max_by_key(|s| s.points.last().map_or(0, |p| p.0)).map(|s| s.text.clone())
        } else {
            let max = rows.iter().filter_map(|(_, a)| a.stat(n)).map(|s| s.max).fold(0., f64::max);
            total_with(rows, n, *k, shapes.agg(n)).map(|v| as_kind(v, *k, max))
        };
        if let Some(s) = said {
            values.insert(n.clone(), s);
        }
    }
    EditLook { pics, values }
}

/// A stat's mark: the game's own picture for it, else its icon on a ground of its colour (`chip`), or the icon alone.
fn stat_mark(pics: &Pics, name: &str, size: f32, chip: bool, cx: &mut Context<Root>) -> AnyElement {
    if let Some(p) = pics.urls.get(name).and_then(|u| images::pic_sq(u, size, cx)) {
        // (A game draws its icons for its own dark screens, many of them white: a light theme gives them a slate ground.)
        if crate::theme::light() {
            let pic = (size * 0.8).round();
            return div()
                .size(px(size))
                .flex_none()
                .rounded(px(if size < 24. { R_XS } else { R_S }))
                .bg(ca(TEXT, 0.5))
                .flex()
                .items_center()
                .justify_center()
                .child(img(p).size(px(pic)).object_fit(ObjectFit::Contain))
                .into_any_element();
        }
        return img(p).size(px(size)).flex_none().object_fit(ObjectFit::Contain).into_any_element();
    }
    local_mark(pics, name, size, chip)
}

fn local_mark(pics: &Pics, name: &str, size: f32, chip: bool) -> AnyElement {
    let (name, tone) = pics.own.get(name).copied().unwrap_or(("gauge", MUTED));
    if chip { mark_chip(name, tone, size).into_any_element() } else { icon2(name, size, c(TEXT_2), c(tone)).into_any_element() }
}

/// A change in its colour (Umami's and Tremor's badges): green up, red down, quiet when nothing moved.
fn change_badge(words: String, tone: u32) -> Div {
    div().flex_none().h(px(22.)).px(px(8.)).flex().items_center().rounded(px(R_XS)).bg(ca(tone, 0.14)).text_color(c(tone)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(words)
}

/// What a stat's tile says: its words, its value now, its change over the span (in its colour) and the line under it.
struct Tile {
    label: String,
    /// The value as its kind shows it.
    text: String,
    change: Option<(String, u32)>,
    sub: String,
    sub_bad: bool,
}

#[allow(clippy::too_many_arguments)]
fn tile_of(root: &Root, rows: &[(i64, &Account)], name: &str, kind: Kind, agg: Agg, per: game_stats::Per, span: i64, now: i64) -> Tile {
    // (A stat no account sends as a number this moment keeps its place, with no number rather than a made-up 0.)
    if !rows.iter().any(|(_, a)| a.stat(name).is_some_and(|s| s.numeric())) {
        return Tile { label: total_label(root, name, kind, agg), text: "\u{2014}".into(), change: None, sub: String::new(), sub_bad: false };
    }
    let line = total_line(rows, name, kind, agg, now - span, now, CARD_N);
    // (Progress: the best reached in the span, as its line draws it.)
    let value = if kind == Kind::Progress && agg == Agg::Auto { line.iter().rev().flatten().next().copied().unwrap_or(0.) } else { total_with(rows, name, kind, agg).unwrap_or(0.) };
    // Where the span started: each account from its own first number in it, so an account first read part-way through
    // (or joined late) adds its own start, not a jump from nothing ("+29Qa from 0"). Progress: the line's best so far.
    let start = if kind == Kind::Progress && agg == Agg::Auto {
        line.iter().flatten().next().copied()
    } else {
        game_stats::span_start(rows.iter().filter_map(|(_, a)| a.stat(name)), now - span, agg, kind)
    };
    // One sample so far (no change to show yet): said, rather than a change from nothing.
    let one = rows.iter().filter_map(|(_, a)| a.stat(name)).all(|s| s.points.len() <= 1);
    let money = kind == Kind::Currency;
    // (Nothing moved over the span: said in words, not a grey "0" on money and "0.0%" on the rest, over "from" the
    // same number.)
    let still = !one && start.is_some_and(|s| (value - s).abs() < 1e-9);
    let change = start.filter(|_| !one && !still).map(|s| {
        let d = value - s;
        let tone = if d > 0. { OK } else if d < 0. { BAD } else { MUTED };
        // Money moves by amounts (earned and spent); other numbers by how much of themselves.
        let words = if money || s.abs() < 1e-9 {
            signed(d)
        } else {
            let p = d / s.abs() * 100.;
            format!("{}{}%", if p > 0. { "+" } else { "" }, crate::lang::cur().decimal(&format!("{p:.1}")))
        };
        (words, tone)
    });
    // (No account with a rate, as when nobody has played for a day: no rate said, not a made-up 0/h.)
    // (A rate goes with a sum or an average; the highest or lowest account's has no rate of the whole.)
    let rated = money && matches!(agg, Agg::Auto | Agg::Sum | Agg::Avg);
    let rates: Vec<f64> = if rated { rows.iter().filter_map(|(_, a)| a.stat(name)?.per_hour(now)).collect() } else { Vec::new() };
    let rate: Option<f64> = (!rates.is_empty()).then(|| rates.iter().sum::<f64>() / if agg == Agg::Avg { rates.len() as f64 } else { 1. });
    let sub = match (rate, start) {
        _ if one => root.tr("gs.oneSample"),
        (Some(r), _) if r.abs() > 1e-9 || !still => rate_words(root, per, r),
        _ if still => root.tr("stats.noChange"),
        (Some(r), _) => rate_words(root, per, r),
        (None, Some(s)) => root.i18n.tv("gs.since", &[("n", &short(s))]),
        _ => String::new(),
    };
    let label = total_label(root, name, kind, agg);
    let max = rows.iter().filter_map(|(_, a)| a.stat(name)).map(|s| s.max).fold(0., f64::max);
    // (A time left has no change or rate worth saying: it runs down and starts again.)
    if kind == Kind::Time {
        return Tile { label, text: as_kind(value, kind, max), change: None, sub: String::new(), sub_bad: false };
    }
    Tile { label, text: as_kind(value, kind, max), change, sub, sub_bad: rate.is_some_and(|r| r < 0.) }
}

/// A tile's words for its stat: its name, and how the accounts' numbers make it when that isn't a plain sum.
pub(crate) fn total_label(root: &Root, name: &str, kind: Kind, agg: Agg) -> String {
    let n = game_stats::label(name);
    match (agg, kind) {
        (Agg::Auto, Kind::Progress) | (Agg::Max, _) => root.i18n.tv("gs.highest", &[("name", &n)]),
        (Agg::Avg, _) => root.i18n.tv("gs.averageOf", &[("name", &n)]),
        (Agg::Min, _) => root.i18n.tv("gs.lowestOf", &[("name", &n)]),
        _ => n,
    }
}

/// The game's stats in one block (Plausible's top block): a strip of tiles, one a stat summed over the accounts with
/// its change, the picked one raised; under it the picked stat over the span as a big line, the span before dashed.
#[allow(clippy::too_many_arguments)]
fn overview(root: &Root, rows: &[(i64, &Account)], numeric: &[&(String, Kind)], shapes: &Shapes, pics: &Pics, picked: Option<&str>, per: game_stats::Per, span: i64, now: i64, w: f32, cx: &mut Context<Root>) -> Option<Div> {
    // Every stat that has a tile, in the setup's order, as many to a row as the width holds (Customize turns a tile
    // off).
    let per_row = if w >= 1100. { 5 } else if w >= 860. { 4 } else if w >= 620. { 3 } else { 2 };
    let shown: Vec<&(String, Kind)> = numeric.to_vec();
    if shown.is_empty() {
        return None;
    }
    let mut rows_of: Vec<Div> = Vec::new();
    let mut strip = div().flex().p(px(8.));
    for (i, (name, kind)) in shown.iter().enumerate() {
        let col = i % per_row;
        if i > 0 && col == 0 {
            rows_of.push(std::mem::replace(&mut strip, div().flex().px(px(8.)).pb(px(8.))));
        }
        let on = Some(name.as_str()) == picked;
        let after_on = col > 0 && Some(shown[i - 1].0.as_str()) == picked;
        let tile = tile_of(root, rows, name, *kind, shapes.agg(name), per, span, now);
        let pick = name.clone();
        strip = strip.child(
            hot(("gs-tile", i))
                .flex_1()
                .min_w_0()
                .relative()
                .px(px(14.))
                .pt(px(12.))
                .pb(px(14.))
                .rounded(px(R_M))
                .flex()
                .flex_col()
                .tones(if on { c(RAISED_2) } else { ca(WHITE, 0.) }, if on { c(RAISED_2) } else { c(RAISED) })
                .when(!on, |d| d.cursor_pointer())
                // (The hairline between two tiles, not beside the raised one.)
                .when(col > 0 && !on && !after_on, |d| d.child(div().absolute().left_0().top(px(14.)).bottom(px(14.)).w(px(1.)).bg(c(LINE))))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(stat_mark(pics, name, 24., true, cx))
                        .child(div().min_w_0().line_clamp(2).text_size(px(T_S)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(tile.label)),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x(px(8.))
                        .gap_y(px(4.))
                        // (The number whole: its change goes under it when the tile is narrow.)
                        .child(div().flex_none().text_size(px(T_FIG)).line_height(px(29.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(steady_number(tile.text.clone(), T_FIG, FontWeight::BOLD, cx)))
                        .when_some(tile.change, |d, (words, tone)| d.child(change_badge(words, tone))),
                )
                .child(div().mt(px(5.)).truncate().text_size(px(T_S)).font_features(tnum()).text_color(c(if tile.sub_bad { BAD } else { MUTED })).child(tile.sub))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.farm.pick = Some(pick.clone());
                    r.farm.hover = None;
                    r.farm.page = 0;
                    cx.notify();
                })),
        );
    }
    // (A last row short of tiles keeps each tile the width of the rows above.)
    for _ in 0..(per_row - shown.len() % per_row) % per_row {
        strip = strip.child(div().flex_1().min_w_0().px(px(14.)));
    }
    rows_of.push(strip);
    let mut block = surface().flex().flex_col().children(rows_of);
    if let Some((name, kind)) = picked.and_then(|p| numeric.iter().find(|(n, _)| n == p)) {
        let label = total_label(root, name, *kind, shapes.agg(name));
        let swatch = |tone: Hsla| div().w(px(10.)).h(px(3.)).rounded(px(2.)).bg(tone);
        let legend = |tone: Hsla, words: String| div().flex().flex_none().items_center().gap(px(6.)).child(swatch(tone)).child(words);
        block = block.child(
            div()
                .px(px(22.))
                .pb(px(16.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .pt(px(6.))
                        .flex()
                        .items_center()
                        .gap(px(18.))
                        .text_size(px(T_S))
                        .text_color(c(MUTED))
                        .child(div().flex_1().min_w_0().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(root.i18n.tv("gs.chartAll", &[("name", &label)])))
                        .child(legend(c(FACE), root.tr("gs.colNow")))
                        .child(legend(c(DIM), root.tr("gs.before"))),
                )
                .child(big_chart(root, rows, name, *kind, shapes.agg(name), span, now)),
        );
    }
    Some(block)
}

/// Where the lines of a chart from `lo` to `hi` go: about four round steps, from a step at or under `lo` to one at or
/// over `hi`.
fn ticks(lo: f64, hi: f64) -> Vec<f64> {
    // (A flat line gets room around it in step with its size: a fixed 1 either side is lost to rounding once the
    // number is past about 10^16, which left no steps and the line drawn far off the chart.)
    let (lo, hi) = if hi - lo <= lo.abs().max(hi.abs()) * 1e-9 {
        let pad = (lo.abs().max(hi.abs()) * 0.05).max(1.);
        (lo - pad, hi + pad)
    } else {
        (lo, hi)
    };
    let raw = (hi - lo) / 3.;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1., 2., 2.5, 5., 10.].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(10. * mag);
    let first = (lo / step).floor() * step;
    if !(step.is_finite() && step > 0. && first.is_finite()) {
        return vec![lo, hi];
    }
    let mut out = Vec::new();
    let mut v = first;
    while v < hi + step * 0.999 && out.len() < 8 {
        out.push(v);
        v += step;
    }
    out
}

/// The picked stat over the span (Plausible's chart): its line over a soft fill, the span before as a dashed line,
/// the values' steps at the left and the times under it.
#[allow(clippy::too_many_arguments)]
fn big_chart(root: &Root, rows: &[(i64, &Account)], name: &str, kind: Kind, agg: Agg, span: i64, now: i64) -> Div {
    const H: f32 = 190.;
    const LEFT: f32 = 48.;
    const TOP: f32 = 8.;
    const FOOT: f32 = 22.;
    let now_line = total_line(rows, name, kind, agg, now - span, now, BIG_N);
    let before = total_line(rows, name, kind, agg, now - 2 * span, now - span, BIG_N);
    let all: Vec<f64> = now_line.iter().chain(before.iter()).flatten().copied().collect();
    let (lo, hi) = all.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
    let steps = if all.is_empty() { Vec::new() } else { ticks(lo, hi) };
    let (bottom, top) = (steps.first().copied().unwrap_or(0.), steps.last().copied().unwrap_or(1.));
    let range = (top - bottom).max(1e-9);
    let plot_h = H - TOP - FOOT;
    let y_at = move |v: f64| TOP + plot_h * (1. - ((v - bottom) / range) as f32);
    let mut chart = div().relative().h(px(H)).w_full();
    for v in &steps {
        chart = chart.child(div().absolute().left_0().w(px(LEFT - 8.)).top(px(y_at(*v) - 8.)).h(px(16.)).flex().items_center().justify_end().text_size(px(T_XS)).font_features(tnum()).text_color(c(DIM)).child(short(*v)));
    }
    let lines = steps.iter().map(|v| y_at(*v) - TOP).collect::<Vec<f32>>();
    let plot = canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (x0, y0, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
            for y in &lines {
                window.paint_quad(fill(Bounds::new(point(px(x0), px(y0 + y)), size(px(w), px(1.))), c(LINE).opacity(0.6)));
            }
            let n = now_line.len().max(2);
            let x_of = |i: usize| x0 + w * i as f32 / (n - 1) as f32;
            let y_of = |v: f64| y0 + h * (1. - ((v - bottom) / range) as f32);
            // The span before: a dashed line.
            let mut dash = PathBuilder::stroke(px(1.5));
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
                window.paint_path(p, c(DIM));
            }
            let pts: Vec<Point<Pixels>> = now_line.iter().enumerate().filter_map(|(i, v)| v.map(|v| point(px(x_of(i)), px(y_of(v))))).collect();
            if pts.len() < 2 {
                return;
            }
            let mut area = PathBuilder::fill();
            let mut poly = pts.clone();
            poly.push(point(pts[pts.len() - 1].x, px(y0 + h)));
            poly.push(point(pts[0].x, px(y0 + h)));
            area.add_polygon(&poly, true);
            if let Ok(p) = area.build() {
                window.paint_path(p, c(FACE).opacity(0.14));
            }
            let mut line = PathBuilder::stroke(px(2.2));
            for (i, p) in pts.iter().enumerate() {
                if i == 0 { line.move_to(*p) } else { line.line_to(*p) }
            }
            if let Ok(p) = line.build() {
                window.paint_path(p, c(FACE));
            }
        },
    )
    .size_full();
    chart = chart.child(div().absolute().left(px(LEFT)).right_0().top(px(TOP)).h(px(plot_h)).child(plot));
    // The times under it: the span's start, five between and now.
    const MARKS: usize = 7;
    let mut times = div().absolute().left(px(LEFT)).right_0().bottom_0().h(px(16.)).flex().justify_between().text_size(px(T_XS)).font_features(tnum()).text_color(c(DIM));
    for i in 0..MARKS {
        let words = if i + 1 == MARKS { root.tr("gs.colNow") } else { moment(now - span + span * i as i64 / (MARKS as i64 - 1), span) };
        times = times.child(div().flex_none().child(words));
    }
    chart.child(times)
}

// ───────────────────────── the table (Leads Data Table + Spark Table) ─────────────────────────

/// A state as a badge in its colour (Tremor's table): square-cornered as the change badges are.
fn badge(words: String, tone: u32) -> Div {
    div().h(px(22.)).max_w_full().min_w_0().px(px(8.)).flex().flex_none().items_center().rounded(px(R_XS)).bg(ca(tone, 0.14)).text_color(c(tone)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).child(div().min_w_0().truncate().child(words))
}

/// A row's state: quiet too long (its script stopped), playing and for how long, or not playing. With the collector
/// tracking, an account it no longer reads has left the game (its Roblox closed): not playing, not quiet. `vault`: the
/// account as it plays here (None when it plays elsewhere or not at all); `ours`: whether it is in the vault at all (one
/// that isn't can't be seen playing, so its numbers going quiet is all there is to go by).
fn state_pill(root: &Root, vault: Option<&crate::shell::AccountDto>, ours: bool, user: i64, place: i64, at: i64, now: i64) -> Div {
    let playing = vault.is_some_and(acc::in_game);
    let collector = automatic::status() == automatic::Status::Running;
    // (Read in this game: the same account's numbers from another game say nothing of this row.)
    let read = !collector || automatic::seen().iter().any(|s| s.user == user && (place <= 0 || s.place == place) && s.error.is_none() && s.sent_at.is_some_and(|t| now - t <= 90));
    if now - at > SILENT && (playing || (!ours && read)) {
        return badge(root.i18n.tv("gs.silent", &[("t", &crate::time::span(now - at))]), WARN);
    }
    if let Some(a) = vault.filter(|a| acc::in_game(a)) {
        let since = a.since();
        return match since {
            Some(t) => badge(root.i18n.tv("gs.playing", &[("t", &crate::time::span(now - t))]), OK),
            None => badge(root.tr("gs.playingNow"), OK),
        };
    }
    if now - at <= SILENT && read {
        return badge(root.tr("gs.sending"), OK);
    }
    badge(root.tr("gs.notPlaying"), MUTED)
}

/// A column's head (Tremor's): its whole name, on a second line rather than cut short.
fn head(text: String) -> Div {
    div().min_w_0().line_clamp(2).text_size(px(T_S)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(text)
}

/// "Ranked by" with the picked stat's mark: a menu of the stats with numbers, the one picked ranks the accounts (the
/// podium and the rows), as a press on a column's name does.
fn rank_menu(root: &Root, names: &[(String, Kind)], trend: &str, pics: &Pics, cx: &mut Context<Root>) -> Div {
    let open = root.farm.rank_open;
    let words = root.i18n.tv("gs.rankedBy", &[("name", &game_stats::label(trend))]);
    let mut wrap = div().relative().flex_none().child(
        Button::new("gs-rank", words).lead(stat_mark(pics, trend, 16., false, cx)).icon_end("chevronDown").on_click(cx.listener(|r, _, _, cx| {
            let just = r.farm.rank_closed.is_some_and(|at| at.elapsed().as_millis() < 300);
            r.farm.rank_closed = None;
            r.farm.rank_open = !just && !r.farm.rank_open;
            r.farm.cols_open = false;
            cx.notify();
        })),
    );
    if acc::pop_alive("gs-rank", open) {
        let mut menu = div()
            .id("gs-rank-menu")
            .occlude()
            .min_w(px(220.))
            .max_h(px(360.))
            .overflow_y_scroll()
            .p(px(4.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(|r, _, _, cx| {
                if r.farm.rank_open {
                    r.farm.rank_open = false;
                    r.farm.rank_closed = Some(std::time::Instant::now());
                    cx.notify();
                }
            }));
        for (i, (name, _)) in names.iter().filter(|(_, k)| *k != Kind::Text).enumerate() {
            let on = name == trend;
            let pick = name.clone();
            menu = menu.child(
                menu_row(("gs-rank-pick", i))
                    .gap(px(8.))
                    .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                    .child(div().flex_none().child(stat_mark(pics, name, 16., false, cx)))
                    .child(div().min_w_0().flex_1().truncate().child(game_stats::label(name)))
                    .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        r.farm.pick = Some(pick.clone());
                        r.farm.page = 0;
                        r.farm.hover = None;
                        r.farm.rank_open = false;
                        cx.notify();
                    })),
            );
        }
        wrap = wrap.child(popup(PopAt::BelowRight(40.), "gs-rank-pop", open, menu));
    }
    wrap
}

/// The Columns button and its menu: every stat of the game with a tick when the table shows it.
fn columns_menu(root: &Root, names: &[(String, Kind)], cx: &mut Context<Root>) -> Div {
    let open = root.farm.cols_open;
    let mut wrap = div().relative().flex_none().child(Button::new("gs-cols", root.tr("gs.columns")).icon("rows").on_click(cx.listener(|r, _, _, cx| {
        let just = r.farm.cols_closed.is_some_and(|at| at.elapsed().as_millis() < 300);
        r.farm.cols_closed = None;
        r.farm.cols_open = !just && !r.farm.cols_open;
        r.farm.rank_open = false;
        cx.notify();
    })));
    if acc::pop_alive("gs-cols", open) {
        let mut menu = div()
            .id("gs-cols-menu")
            .occlude()
            .min_w(px(220.))
            .max_h(px(360.))
            .overflow_y_scroll()
            .p(px(4.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(|r, _, _, cx| {
                if r.farm.cols_open {
                    r.farm.cols_open = false;
                    r.farm.cols_closed = Some(std::time::Instant::now());
                    cx.notify();
                }
            }));
        for (i, (name, _)) in names.iter().enumerate() {
            let on = !root.farm.hidden.contains(name);
            let flip = name.clone();
            menu = menu.child(
                menu_row(("gs-col-pick", i))
                    .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                    .child(div().min_w_0().flex_1().truncate().child(game_stats::label(name)))
                    .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        {
                            let h = &mut r.farm.hidden;
                            if !h.remove(&flip) {
                                h.insert(flip.clone());
                            }
                        }
                        cx.notify();
                    })),
            );
        }
        wrap = wrap.child(popup(PopAt::BelowRight(40.), "gs-cols-pop", open, menu));
    }
    wrap
}

/// What one account shows in the list: its name, face, state and when it last sent.
struct Shown<'a> {
    a: &'a Account,
    name: String,
    face: AnyElement,
    state: Div,
    updated: String,
}

/// An account as the list shows it.
#[allow(clippy::too_many_arguments)]
fn shown_of<'a>(root: &Root, store: &game_stats::Store, hide: bool, now: i64, user: i64, a: &'a Account, face_size: f32, cx: &mut Context<Root>) -> Shown<'a> {
    let vault = root.accounts().iter().find(|x| user_of(x) == user);
    // (Playing says so only when the account plays this game: its numbers from another game are its own rows.)
    let playing_here = vault.filter(|v| a.place > 0 && store.same_game(acc::game_place(v), a.place));
    let name = match vault {
        Some(v) => acc::label(v),
        None if hide => root.tr("gs.other"),
        None if !a.name.is_empty() => a.name.clone(),
        None => root.tr("gs.other"),
    };
    let face = match vault {
        Some(v) => acc::face(v, face_size, c(RAISED), cx).into_any_element(),
        None => div().size(px(face_size)).flex_none().rounded_full().bg(c(RAISED_2)).flex().items_center().justify_center().child(icon("user", face_size / 2., c(MUTED))).into_any_element(),
    };
    let state = state_pill(root, playing_here.or(vault.filter(|_| a.place <= 0)), vault.is_some(), user, a.place, a.at, now);
    // (The words for how long ago alone: "Updated" before them left no room for the time itself.)
    let updated = crate::time::ago(now - a.at, &root.i18n);
    Shown { a, name, face, state, updated }
}

/// One of the first three (the picked stat's leaders), as a card: its rank, who, the stat's own mark beside its number,
/// how much it moved this session, its line over the span beside the number (or, when it stood still, words saying
/// so), and up to three more of its numbers under their names and marks, in the same places on every card.
#[allow(clippy::too_many_arguments)]
fn leader_card(pics: &Pics, rank: usize, who: Shown, trend: &str, extras: &[&(String, Kind)], span: i64, now: i64, w: f32, session_word: &str, missing: &str, still: &str, cx: &mut Context<Root>) -> Div {
    let st = who.a.stat(trend);
    let have = st.is_some();
    let words = st.map(|s| if s.kind == Kind::Text { s.text.clone() } else { as_kind(s.live(), s.kind, s.max) }).unwrap_or_else(|| "—".into());
    let gain = st.and_then(|s| s.session_gain());
    let line: Vec<Option<f64>> = match st.filter(|s| s.numeric()) {
        Some(s) => (0..LINE_N).map(|i| s.at(now - span + span * i as i64 / (LINE_N as i64 - 1))).collect(),
        None => Vec::new(),
    };
    // (A line that never moves is a flat rule saying nothing: the words say it instead.)
    let moved = {
        let mut seen = line.iter().flatten();
        seen.next().is_some_and(|f| seen.any(|v| (v - f).abs() > 1e-9))
    };
    let first = rank == 1;
    // (When it last sent stands at the end of the change's line: beside the state it was cut to two letters.)
    let updated = div().flex_none().text_size(px(T_S)).text_color(c(MUTED)).child(who.updated.clone());
    let updated_none = (!have).then(|| div().flex_none().text_size(px(T_S)).text_color(c(MUTED)).child(who.updated.clone()));
    let mut more = div().pt(px(12.)).border_t_1().border_color(c(LINE)).flex().gap(px(12.)).overflow_hidden();
    for (name, _) in extras.iter().take(3) {
        let said = who.a.stat(name).map(|s| if s.kind == Kind::Text { s.text.clone() } else { as_kind(s.live(), s.kind, s.max) }).unwrap_or_else(|| "—".into());
        more = more.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().flex().items_center().gap(px(6.)).child(stat_mark(pics, name, 15., false, cx)).child(div().min_w_0().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(game_stats::label(name))))
                .child(div().truncate().text_size(px(T_H)).font_weight(FontWeight::BOLD).font_features(tnum()).text_color(c(TEXT)).child(said)),
        );
    }
    div()
        .w(px(w))
        .flex_none()
        .min_w_0()
        .rounded(px(R_L))
        .bg(ca(WHITE, 0.05))
        .border_1()
        .border_color(if first { ca(FACE, 0.5) } else { c(LINE) })
        .p(px(16.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .size(px(26.))
                        .flex_none()
                        .rounded(px(R_S))
                        .bg(if first { c(FACE) } else { ca(WHITE, 0.10) })
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(T_M))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if first { c(INK) } else { c(TEXT) })
                        .child(rank.to_string()),
                )
                .child(who.face)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(who.name))
                        .child(div().flex().overflow_hidden().child(who.state)),
                ),
        )
        // (An account the ranked number was never read from says so, instead of a dash over an empty line.)
        .when(!have, |d| d.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().opacity(0.45).child(stat_mark(pics, trend, 34., true, cx)))
                .child(div().flex_1().min_w_0().truncate().text_size(px(T_M)).text_color(c(MUTED)).child(missing.to_owned()))
                .children(updated_none),
        ))
        // The number has the card's whole width: its change and its line go under it, never beside it, where they
        // left a narrow card's number no room at all.
        .when(have, |d| {
            d.child(
                div().flex().items_center().gap(px(10.)).child(stat_mark(pics, trend, 36., true, cx)).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().min_w_0().overflow_hidden().text_size(px(T_STAGE)).line_height(px(32.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(steady_number(words, T_STAGE, FontWeight::BOLD, cx)))
                        .child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(game_stats::label(trend))),
                ),
            )
            // (This session's change, said as such: the tiles above count the span picked, not the session.)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .children(gain.map(|g| change_badge(signed(g), if g > 0. { OK } else { BAD })))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(if gain.is_some() { session_word.to_owned() } else { String::new() }))
                    .child(updated),
            )
            .map(|d| if moved { d.child(div().w_full().h(px(40.)).child(line_canvas(line, None, false))) } else { d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(still.to_owned())) })
        })
        // (Cards of a row are one height: their other numbers line up at the foot.)
        .child(div().flex_1())
        .when(!extras.is_empty(), |d| d.child(more))
}

/// The accounts, ranked by the picked stat: the first three as cards (a podium), the others as rows under them: rank,
/// who (the state and when it last sent under the name), the picked stat with this session's change beside it, the
/// other numbers under their names and marks, the picked stat's line over the span. Its foot says how many and turns
/// the pages.
#[allow(clippy::too_many_arguments)]
fn table(root: &Root, store: &game_stats::Store, rows: &[(i64, &Account)], names: &[(String, Kind)], pics: &Pics, trend: Option<&str>, span: i64, now: i64, w: f32, cx: &mut Context<Root>) -> Div {
    let hide = root.state.hide_names;
    const PAD: f32 = 18.;
    const CELL: f32 = 12.;
    // (Less the block's own edges: a row of cards as wide as the whole of it wrapped into one column.)
    let inner = w - 2. * PAD - 2.;
    let (rank_w, acc_w, trend_w) = (44., if inner >= 980. { 270. } else { 250. }, if inner >= 760. { 140. } else { 0. });
    let room = inner - rank_w - acc_w - trend_w;
    // (The picked stat's column is wider by its change's badge.)
    const LEAD: f32 = 0.7;
    let most = (((room / 96.) - LEAD).floor() as usize).max(1);
    // The picked stat always has its column; then the others the Columns menu leaves in, as many as fit.
    let hidden = root.farm.hidden.clone();
    let mut cols: Vec<&(String, Kind)> = names.iter().filter(|(n, _)| Some(n.as_str()) == trend).collect();
    cols.extend(names.iter().filter(|(n, _)| Some(n.as_str()) != trend && !hidden.contains(n)));
    cols.truncate(most);
    let leads = cols.first().is_some_and(|(n, _)| Some(n.as_str()) == trend);
    let col_w = (room / (cols.len().max(1) as f32 + if leads { LEAD } else { 0. })).floor();
    let width_of = |i: usize| if i == 0 && leads { (col_w * (1. + LEAD)).floor() } else { col_w };
    let hover = root.farm.hover;
    let at_t = hover.map(|f| now - span + (span as f32 * f) as i64);

    // Rows sorted by the picked stat, highest first.
    let mut sorted: Vec<(i64, &Account)> = rows.to_vec();
    if let Some(t) = trend {
        sorted.sort_by(|a, b| {
            let v = |x: &Account| x.stat(t).map(|s| s.value).unwrap_or(f64::MIN);
            v(b.1).partial_cmp(&v(a.1)).unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    let total = sorted.len();
    let page = root.farm.page.min(total.saturating_sub(1) / ROWS);
    let shown = &sorted[page * ROWS..((page + 1) * ROWS).min(total)];
    // The first page's first three stand as cards (with a stat to rank them by).
    let cards = if page == 0 && trend.is_some() { shown.len().min(3) } else { 0 };

    let playing = rows.iter().filter(|(user, a)| root.accounts().iter().any(|v| user_of(v) == *user && acc::in_game(v) && a.place > 0 && store.same_game(acc::game_place(v), a.place))).count();

    let caption = div()
        .px(px(PAD))
        .pt(px(14.))
        .pb(px(12.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(div().truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(root.tr("gs.accounts")))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .text_size(px(T_S))
                        .text_color(c(MUTED))
                        .child(div().flex_none().child(root.i18n.tv("gs.accountsN", &[("n", &total.to_string())])))
                        .when(playing > 0, |d| d.child(div().flex_none().text_color(c(OK)).child(root.i18n.tv("gs.playingN", &[("n", &playing.to_string())])))),
                ),
        )
        .when_some(trend, |d, t| d.child(rank_menu(root, names, t, pics, cx)))
        .child(columns_menu(root, names, cx));

    let mut block = div().rounded(px(R_L)).bg(c(RAISED)).border_1().border_color(c(LINE)).flex().flex_col().child(caption);
    if cards > 0 {
        let trend_name = trend.unwrap_or_default();
        let extras: Vec<&(String, Kind)> = cols.iter().skip(1).copied().collect();
        // Three to a row, each a third however many there are (one or two accounts keep a card's width, not the
        // row's); two, or one, where a third would be narrower than a card's content.
        const GAP: f32 = 12.;
        const LEAST: f32 = 250.;
        // (Fewer accounts than fit a row share the whole row: a card a third wide beside two empty thirds looked unfinished.)
        let per_row = (1..=3).rev().find(|n| (inner - GAP * (*n as f32 - 1.)) / *n as f32 >= LEAST).unwrap_or(1).min(cards.max(1));
        let card_w = ((inner - GAP * (per_row as f32 - 1.)) / per_row as f32).floor();
        // Three where two fit: the first has the top row to itself, the other two share the next.
        let lone = cards == 3 && per_row == 2;
        let mut podium = div().px(px(PAD)).pb(px(PAD)).flex().flex_wrap().gap(px(GAP));
        let still = root.i18n.tv("gs.stillIn", &[("span", &root.tr(SPANS.iter().find(|(s, _)| *s == span).map(|(_, k)| *k).unwrap_or("gs.d1")))]);
        for (i, (user, a)) in shown.iter().take(cards).enumerate() {
            let one = shown_of(root, store, hide, now, *user, a, 40., cx);
            let missing = root.i18n.tv("gs.notReadYet", &[("name", &game_stats::label(trend_name))]);
            podium = podium.child(leader_card(pics, i + 1, one, trend_name, &extras, span, now, if i == 0 && lone { inner.floor() } else { card_w }, &root.tr("gs.thisSession"), &missing, &still, cx));
        }
        block = block.child(podium);
    }

    let rest = &shown[cards..];
    if !rest.is_empty() {
        // The header: the names at their columns' foot with their marks, numbers' at the right.
        let cell = |wd: f32| div().w(px(wd)).flex_none().min_w_0().px(px(CELL));
        let mut header = div().px(px(PAD - CELL)).py(px(10.)).flex().items_end().bg(ca(WHITE, 0.05)).border_t_1().border_b_1().border_color(c(LINE));
        header = header.child(cell(rank_w).child(head("#".into())));
        header = header.child(cell(acc_w).child(head(root.tr("gs.account"))));
        for (i, (name, _)) in cols.iter().enumerate() {
            let on = Some(name.as_str()) == trend;
            let pick = name.clone();
            header = header.child(
                div()
                    .id(("gs-col", i))
                    .w(px(width_of(i)))
                    .flex_none()
                    .min_w_0()
                    .px(px(CELL))
                    .flex()
                    .items_end()
                    .justify_end()
                    .gap(px(6.))
                    .cursor_pointer()
                    .when(on, |d| d.child(div().flex_none().mb(px(2.)).child(icon("chevronDown", 12., c(FACE)))))
                    .child(div().flex_none().child(stat_mark(pics, name, 16., false, cx)))
                    .child(head(game_stats::label(name)).text_right().when(on, |d| d.text_color(c(TEXT))))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        r.farm.pick = Some(pick.clone());
                        r.farm.hover = None;
                        cx.notify();
                    })),
            );
        }
        if trend_w > 0. {
            let words = match (at_t, trend) {
                (Some(t), _) => root.i18n.tv("gs.at", &[("t", &moment(t, span))]),
                (None, Some(name)) => root.i18n.tv("gs.trendOf", &[("name", &game_stats::label(name)), ("span", &root.tr(SPANS.iter().find(|(s, _)| *s == span).map(|(_, k)| *k).unwrap_or("gs.d1")))]),
                _ => root.tr("gs.trend"),
            };
            header = header.child(cell(trend_w).child(head(words).when(at_t.is_some(), |d| d.text_color(c(FACE)))));
        }

        let mut list = div().flex().flex_col();
        let count = rest.len();
        for (ri, (user, a)) in rest.iter().enumerate() {
            let one = shown_of(root, store, hide, now, *user, a, 34., cx);
            let rank = page * ROWS + cards + ri + 1;
            let mut row = div()
                .id(("gs-row", ri))
                .h(px(58.))
                .px(px(PAD - CELL))
                .flex()
                .items_center()
                .when(ri + 1 < count, |d| d.border_b_1().border_color(c(LINE)))
                .hover(|d| d.bg(ca(WHITE, 0.04)))
                .child(cell(rank_w).text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).text_color(c(if rank <= 3 { TEXT } else { MUTED })).child(rank.to_string()))
                .child(
                    cell(acc_w).flex().items_center().gap(px(12.)).child(one.face).child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(one.name))
                            .child(div().flex().items_center().gap(px(8.)).overflow_hidden().child(one.state).child(div().min_w_0().truncate().text_size(px(T_XS)).text_color(c(MUTED)).child(one.updated))),
                    ),
                );
            for (i, (name, _)) in cols.iter().enumerate() {
                let st = one.a.stat(name);
                let on = Some(name.as_str()) == trend;
                let (words, tone): (String, u32) = match st {
                    None => ("—".into(), MUTED),
                    Some(s) if s.kind == Kind::Text => (s.text.clone(), TEXT_2),
                    Some(s) => match at_t.filter(|_| on) {
                        Some(t) => (s.at(t).map(|v| as_kind(v, s.kind, s.max)).unwrap_or_else(|| "—".into()), FACE),
                        None => (as_kind(s.live(), s.kind, s.max), TEXT),
                    },
                };
                // (Beside the picked stat, how much it moved this play session: the stolen, the hatched, the earned.)
                let gain = st.filter(|_| on && at_t.is_none() && i == 0).and_then(|s| s.session_gain());
                row = row.child(
                    cell(width_of(i))
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(8.))
                        .when_some(gain, |d, g| d.child(change_badge(signed(g), if g > 0. { OK } else { BAD })))
                        .child(div().min_w_0().overflow_hidden().text_size(px(if on { T_L } else { T_M })).line_height(px(18.)).font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).text_color(c(tone)).child(steady_number(words, if on { T_L } else { T_M }, if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }, cx))),
                );
            }
            if trend_w > 0. {
                let line: Vec<Option<f64>> = match trend.and_then(|t| one.a.stat(t)).filter(|s| s.numeric()) {
                    Some(s) => (0..LINE_N).map(|i| s.at(now - span + span * i as i64 / (LINE_N as i64 - 1))).collect(),
                    None => Vec::new(),
                };
                row = row.child(cell(trend_w).h(px(26.)).child(spark(ri, line, hover, cx)));
            }
            list = list.child(row);
        }
        block = block.child(header).child(list);
    }

    // The foot: the rows shown and the pages.
    let (from, to) = (page * ROWS + 1, ((page + 1) * ROWS).min(total));
    let n = |v: usize| thousands(v as i64);
    let foot = div()
        .px(px(PAD))
        .py(px(10.))
        .flex()
        .items_center()
        .gap(px(8.))
        .border_t_1()
        .border_color(c(LINE))
        .text_size(px(T_S))
        .text_color(c(MUTED))
        .font_features(tnum())
        .child(div().flex_1().min_w_0().truncate().when(total > 0, |d| d.child(root.i18n.tv("club.showing", &[("a", &n(from)), ("b", &n(to)), ("n", &n(total))]))))
        .child(IconButton::new(("gs-page", 0usize), "chevronLeft").size(H_S).tip(root.tr("rx.prev")).disabled(page == 0).on_click(cx.listener(move |r, _, _, cx| {
            r.farm.page = page.saturating_sub(1);
            cx.notify();
        })))
        .child(IconButton::new(("gs-page", 1usize), "chevronRight").size(H_S).tip(root.tr("rx.next")).disabled(to >= total).on_click(cx.listener(move |r, _, _, cx| {
            r.farm.page = page + 1;
            cx.notify();
        })));
    block.child(foot)
}

/// A line over the span, drawn: green going up, red going down, a soft fill under it; the crosshair at `hover`, else a
/// dot at its end. `shared`: its place is the one the rows' crosshair is measured in.
fn line_canvas(line: Vec<Option<f64>>, hover: Option<f32>, shared: bool) -> impl IntoElement {
    let first = line.iter().flatten().next().copied();
    let last = line.iter().rev().flatten().next().copied();
    let col = match (first, last) {
        (Some(a), Some(z)) if z > a => c(OK),
        (Some(a), Some(z)) if z < a => c(BAD),
        _ => c(TEXT_2),
    };
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (x0, y0, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
            if shared {
                AREA.with(|a| a.set((x0, w)));
            }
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
            // (Before the first number read, a quiet rule: the line starts where reading did.)
            if let Some((_, p)) = pts.first().filter(|(_, p)| f32::from(p.x) > x0 + 1.) {
                window.paint_quad(fill(Bounds::new(point(px(x0), p.y), size(p.x - px(x0), px(1.))), ca(WHITE, 0.08)));
            }
            // (A level line gets no ground under it: filled, it read as a grey block.)
            if pts.len() >= 2 && hi - lo >= 1e-9 {
                let mut area = PathBuilder::fill();
                let mut poly: Vec<Point<Pixels>> = pts.iter().map(|p| p.1).collect();
                poly.push(point(pts[pts.len() - 1].1.x, px(y0 + h)));
                poly.push(point(pts[0].1.x, px(y0 + h)));
                area.add_polygon(&poly, true);
                if let Ok(p) = area.build() {
                    window.paint_path(p, col.opacity(0.10));
                }
            }
            if pts.len() >= 2 {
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
    .size_full()
}

/// A row's trend line (green going up over the span, red going down), and the shared crosshair: the mouse along any
/// row's line moves it on every row.
fn spark(ri: usize, line: Vec<Option<f64>>, hover: Option<f32>, cx: &mut Context<Root>) -> impl IntoElement {
    let plot = line_canvas(line, hover, true);
    div()
        .id(("gs-spark", ri))
        .size_full()
        .cursor_crosshair()
        .child(plot)
        .on_mouse_move(cx.listener(|r, e: &MouseMoveEvent, _, cx| {
            let (x0, w) = AREA.with(Cell::get);
            if w <= 0. {
                return;
            }
            let f = ((f32::from(e.position.x) - x0) / w).clamp(0., 1.);
            let f = (f * (LINE_N - 1) as f32).round() / (LINE_N - 1) as f32;
            if r.farm.hover != Some(f) {
                r.farm.hover = Some(f);
                cx.notify();
            }
        }))
        .on_hover(cx.listener(|r, over: &bool, _, cx| {
            if !*over && r.farm.hover.is_some() {
                r.farm.hover = None;
                cx.notify();
            }
        }))
}

#[cfg(test)]
mod tests {
    use super::{Account, Bags, CALLS, Kind, SPARE, Shapes, game_stats, own_marks, profile_values, stat_names, ticks, total_now};

    fn words(name: &str, value: &str) -> Account {
        Account { stats: vec![game_stats::Stat { name: name.into(), kind: Kind::Text, text: value.into(), ..Default::default() }], ..Default::default() }
    }

    #[test]
    fn profile_keeps_every_distinct_value_with_its_count_and_respects_customize() {
        let a = words("所属", "雲");
        let b = words("所属", "海");
        let c = words("所属", "   ");
        let rows = [(1, &a), (2, &b), (3, &b), (4, &c)];
        let names = stat_names(&rows);
        let mut shapes = Shapes::default();
        let profile = profile_values(&rows, &names, &shapes, &Bags::new());
        assert_eq!(profile.iter().map(|v| (v.value, v.accounts)).collect::<Vec<_>>(), [("海", 2), ("雲", 1)]);
        shapes.0.entry("所属".into()).or_default().no_card = true;
        assert!(profile_values(&rows, &names, &shapes, &Bags::new()).is_empty());
        assert!(total_now(&rows, "所属", Kind::Text).is_none());
    }

    #[test]
    fn profile_never_uses_another_accounts_item_or_an_ambiguous_match() {
        let a = words("Equipped", "Moon");
        let rows = [(1, &a)];
        let names = stat_names(&rows);
        let mut bags = Bags::new();
        let item = |icon| game_stats::items::Thing { name: "Moon".into(), icon, ..Default::default() };
        let icon = |bags: &Bags| profile_values(&rows, &names, &Shapes::default(), bags)[0].icon;
        bags.entry(2).or_default().things.push(item(9));
        assert_eq!(icon(&bags), None);
        bags.entry(1).or_default().things.push(item(42));
        assert_eq!(icon(&bags), Some(42));
        bags.entry(1).or_default().things.push(item(99));
        assert_eq!(icon(&bags), None);
    }

    #[test]
    fn mixed_accounts_keep_both_number_and_text_in_either_order() {
        let a = words("Charge", "low");
        let b = Account { stats: vec![game_stats::Stat { name: "Charge".into(), value: 44., ..Default::default() }], ..Default::default() };
        for rows in [[(1, &a), (2, &b)], [(2, &b), (1, &a)]] {
            let names = stat_names(&rows);
            assert_eq!(names, [("Charge".to_string(), Kind::Number)]);
            assert_eq!(total_now(&rows, "Charge", Kind::Number), Some(44.));
            let profile = profile_values(&rows, &names, &Shapes::default(), &Bags::new());
            assert_eq!(profile[0].value, "low");
        }
    }

    /// Explicitly opt in to local fixtures. Never initialise the live store or
    /// print paths, account identities, stat names, values or item names.
    #[test]
    #[ignore = "set BLOXKEEP_REPLAY_DIR to a local snapshot directory"]
    fn replay_saved_overviews() {
        use std::{collections::BTreeMap, fs, path::PathBuf};
        let dir = PathBuf::from(std::env::var_os("BLOXKEEP_REPLAY_DIR").expect("missing replay directory"));
        let read = |file| fs::read(dir.join(file)).unwrap();
        let store: game_stats::Store = serde_json::from_slice(&read("game-stats-v2.json")).unwrap();
        #[derive(serde::Deserialize)]
        struct Inventory { bags: BTreeMap<String, Bags> }
        let mut inv: Inventory = serde_json::from_slice(&read("game-items.json")).unwrap();
        let (mut items, mut raw, mut resolved) = (0, 0, 0);
        for bag in inv.bags.values_mut().flat_map(|users| users.values_mut()) {
            raw += bag.things.len();
            bag.restore_items();
            items += bag.things.len();
            resolved += bag.things.iter().filter(|t| t.icon != 0).count();
        }
        let (mut snapshots, mut candidates, mut other_auto, mut unpaired) = (0, 0, 0, 0);
        for entry in fs::read_dir(dir.join("game-stats-setups")).unwrap() {
            let path = entry.unwrap().path();
            if !path.file_name().unwrap().to_string_lossy().starts_with("seen-") || !path.extension().is_some_and(|e| e == "json") {
                continue;
            }
            let seen: game_stats::setup::SeenNow = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            snapshots += 1;
            candidates += seen.stats.len();
            other_auto += seen.stats.iter().filter(|s| s.others && s.auto).count();
            if !store.games.values().any(|accounts| accounts.values().any(|a| a.place == seen.place_id)) {
                unpaired += 1;
            }
        }
        let (mut numbers, mut words, mut matches, mut no_bag) = (0, 0, 0, 0);
        for (game, accounts) in &store.games {
            let rows: Vec<_> = accounts.iter().map(|(&id, a)| (id, a)).collect();
            let names = stat_names(&rows);
            let marks = own_marks(&names);
            let empty = Bags::new();
            let bags = inv.bags.get(game).unwrap_or(&empty);
            no_bag += usize::from(bags.is_empty());
            // Default presentation, before user overrides. Raw saved data can
            // predate startup migrations and belongs to a different time than seen-*.
            let profile = profile_values(&rows, &names, &Shapes::default(), bags);
            for (_, account) in &rows {
                for s in &account.stats {
                    assert!(marks.contains_key(&s.name));
                    if s.numeric() {
                        numbers += 1;
                        assert!(names.iter().any(|(n, k)| n == &s.name && *k != Kind::Text));
                    } else if !s.text.trim().is_empty() {
                        words += 1;
                        assert!(profile.iter().any(|v| v.name == s.name && v.value == s.text.trim()));
                    }
                }
            }
            matches += profile.iter().filter(|v| v.icon.is_some()).count();
        }
        println!("snapshots={snapshots} candidates={candidates} no_current_place_match={unpaired} flagged_peer_auto={other_auto}");
        println!("games={} raw_numbers={numbers} raw_words={words} profile_image_ids={matches} games_without_bag={no_bag}", store.games.len());
        println!("raw_items={raw} named_items={items} image_ids={resolved} missing_ids={}", items - resolved);
        assert!(snapshots > 0 && !store.games.is_empty());
        assert_eq!(other_auto, 0, "automatic picks include known peers");
    }

    #[test]
    fn an_unknown_games_saved_items_can_supply_its_profile_image() {
        let mut bag: game_stats::items::Bag = serde_json::from_value(serde_json::json!({
            "at": 123, "things": [
                {"name":"Tool"},
                {"name":"月","attributes":{"OriginalImage":"http://www.roblox.com/asset/?id=98"}},
                {"name":"星","attributes":{"OwnerId":42}}
            ]
        })).unwrap();
        bag.restore_items();
        assert_eq!(bag.things.len(), 2);
        assert_eq!(bag.things[1].icon, 0);
        let a = words("◆", "月");
        let rows = [(1, &a)];
        let names = stat_names(&rows);
        let profiles = profile_values(&rows, &names, &Shapes::default(), &Bags::from([(1, bag)]));
        assert_eq!(profiles[0].icon, Some(98));
    }

    #[test]
    fn all_default_marks_have_both_svg_layers() {
        for &(_, icon, _) in &CALLS {
            assert!(crate::duo_icons::DUO.contains(&icon));
        }
        for icon in SPARE.iter().map(|p| p.0).chain(CALLS.iter().map(|p| p.1)) {
            for suffix in [".svg", ".a.svg"] {
                assert!(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("assets/icons/duo/{icon}{suffix}")).exists(), "{icon}{suffix}");
            }
        }
    }

    #[test]
    fn a_flat_line_of_any_size_gets_steps_around_it() {
        for v in [0., 7., 58_157., 2.264e22, -3.5e30] {
            let steps = ticks(v, v);
            assert!(steps.len() >= 2, "{v}: {steps:?}");
            assert!(steps.iter().all(|s| s.is_finite()), "{v}: {steps:?}");
            assert!(steps[0] <= v && *steps.last().unwrap() >= v, "{v}: {steps:?}");
        }
    }

    #[test]
    fn a_moving_line_keeps_round_steps() {
        let steps = ticks(2.238e22, 2.264e22);
        assert!(steps.len() >= 3 && steps[0] <= 2.238e22 && *steps.last().unwrap() >= 2.264e22, "{steps:?}");
    }
}

#[cfg(test)]
mod mark_tests {
    use super::called_mark;

    #[test]
    fn a_stats_icon_comes_from_its_whole_words() {
        let icon = |n: &str| called_mark(n).map(|m| m.0);
        assert_eq!(icon("trophies"), Some("trophy"));
        assert_eq!(icon("Vote start"), None);
        assert_eq!(icon("Crates"), Some("gift"));
        assert_eq!(icon("Coins/s"), Some("trendUp"));
        assert_eq!(icon("Gems per Second"), Some("trendUp"));
        assert_eq!(icon("SessionKills"), Some("sword"));
        assert_eq!(icon("gem_amount"), Some("gem"));
        assert_eq!(icon("KOs"), Some("sword"));
        assert_eq!(icon("Boxes"), Some("gift"));
        assert_eq!(icon("Window"), None);
        assert_eq!(icon("Available until"), Some("clock"));
        assert_eq!(icon("Waves Completed"), Some("flag"));
        assert_eq!(icon("WalkSpeed"), Some("zap"));
        assert_eq!(icon("Monkey"), None);
        assert_eq!(icon("Pirates"), None);
    }
}
