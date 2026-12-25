// Accounts, with the Roblox windows (the old Game monitor) where the accounts are: what needs a look on top, then a
// lane for each game played here with a tile a window (its live picture laid there by the app; Roblox windows not
// opened by Bloxkeep too), then the accounts not open. Any tile or card is a tick box;
// the bar at the foot plays, rejoins or closes those picked. The commands are the app's (launch, closeAccounts,
// hideWindows, showWindows, monitorAct, cancelRejoin, resolveGame, openProfile, openAppeal), as the web page sends them.
use bk_base::cmd::{Cmd, SettingsPatch};
use crate::threads::Hold;
use gpui_kit::{prelude::*, *};
use serde_json::{Value, json};

use crate::{images, kit::*, shell::{AccountDto, Root}, theme::*};

// The list layout, the account menu (its state and the page's other state Root doesn't hold), and the start for new
// users (no accounts yet, or none opened yet).
pub(crate) mod groups;
mod list;
mod load;
pub(crate) mod menu;
pub(crate) mod status;
pub mod start;
mod header;
mod tiles;
mod picked;
mod cards;
mod bar;
pub(crate) use header::*;
use tiles::*;
pub(crate) use picked::*;
use cards::*;
pub(crate) use bar::*;
// (This page's own `card` and `bar`, not the kit's, as when they were written in this file.)
use bar::bar;
use cards::card;

/// The filters over the list, as the web page's chips.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    All,
    Playing,
    Online,
    Offline,
    /// Signed out: they need signing in again.
    Invalid,
    Banned,
    /// Open on this PC (the web page's "On this PC").
    Local,
}

fn conn(a: &AccountDto) -> &str {
    a.conn()
}
thread_local! {
    /// Where each account's card, tile or row was last drawn (window pixels), for `reveal` to scroll to, with the
    /// Accounts frame it was drawn in: only the latest frame's count (a card a filter or the windows view took away
    /// kept its old place, and the arrow keys landed on it).
    static SPOTS: std::cell::RefCell<std::collections::HashMap<String, (u64, Bounds<Pixels>)>> = Default::default();
    /// Counts the Accounts page's frames (one per `accounts` call).
    static FRAME: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The account being revealed (or that the arrow keys are on), as its place among `shown`: a long list draws it
/// wherever it is, so it can be scrolled to.
pub fn revealed_in(root: &Root, shown: &[&AccountDto]) -> Option<usize> {
    let id = root.revealed.as_ref().map(|(id, _)| id.as_str()).or(root.acc_cursor.as_deref())?;
    shown.iter().position(|a| a.id.as_str() == id)
}

/// Where this account was drawn in the latest Accounts frame.
fn spot_now(id: &str) -> Option<Bounds<Pixels>> {
    let now = FRAME.with(std::cell::Cell::get);
    SPOTS.with(|s| s.borrow().get(id).filter(|(f, _)| *f == now).map(|(_, b)| *b))
}

/// How long a revealed account's ring stays.
const FLASH: std::time::Duration = std::time::Duration::from_millis(1600);

/// Laid over an account's card, tile or row: notes where it is drawn, and rings it while it is being revealed (yellow)
/// or while the arrow keys are on it (a thin light ring).
pub fn spot(root: &Root, id: &str, radius: f32) -> impl IntoElement {
    let key = id.to_string();
    let lit = root.revealed.as_ref().is_some_and(|(r, at)| r == id && at.elapsed() < FLASH);
    let cursor = root.acc_cursor.as_deref() == Some(id);
    div()
        .absolute()
        .inset_0()
        .rounded(px(radius))
        .when(cursor && !lit, |d| d.border_2().border_color(ca(WHITE, 0.55)))
        .when(lit, |d| d.border_2().border_color(c(FACE)))
        .child(
            canvas(
                move |b, _, _| {
                    let now = FRAME.with(std::cell::Cell::get);
                    SPOTS.with(|s| s.borrow_mut().insert(key, (now, b)))
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
}

/// The windows view on or off, kept for the next run.
pub fn set_win_view(r: &mut Root, on: bool) {
    r.acc_win = on;
    crate::prefs::set("accWindows", Value::Bool(on));
}

/// A key among the cards.
#[derive(Clone, Copy, PartialEq)]
pub enum CardKey {
    Left,
    Right,
    Up,
    Down,
    First,
    Last,
    /// Space: the card the keys are on picked or let go.
    Pick,
}

/// Scrolls the Accounts body so a noted card is in view (in its middle when it was out of it).
fn scroll_to_spot(spot: Bounds<Pixels>) {
    let h = crate::scrolled::handle("acc-body");
    let (view, off) = (h.bounds(), h.offset());
    if spot.top() < view.top() || spot.bottom() > view.bottom() {
        let y = spot.top() - view.top() - off.y;
        let want = -(y - (view.size.height - spot.size.height).max(px(0.)) / 2.);
        let max = h.max_offset().y;
        h.set_offset(point(off.x, want.min(px(0.)).max(-max)));
    }
}

/// The arrows move among the cards as they are laid out on screen (the nearest one that way), Home and End to the
/// first and the last, Space picks; the first key lands on the first card.
pub fn card_key(r: &mut Root, k: CardKey, cx: &mut Context<Root>) -> bool {
    let shown: Vec<String> = shown_accounts(r, cx).iter().map(|a| a.id.as_str().to_string()).collect();
    let mut cards: Vec<(String, Bounds<Pixels>)> = shown.iter().filter_map(|id| spot_now(id).map(|b| (id.clone(), b))).collect();
    if cards.is_empty() {
        return false;
    }
    // Reading order: by line, then left to right.
    cards.sort_by(|a, b| (f32::from(a.1.top()).round() as i64, f32::from(a.1.left()) as i64).cmp(&(f32::from(b.1.top()).round() as i64, f32::from(b.1.left()) as i64)));
    let at = r.acc_cursor.as_ref().and_then(|id| cards.iter().position(|(c, _)| c == id));
    if k == CardKey::Pick {
        let Some(i) = at else { return false };
        let id = cards[i].0.clone();
        toggle(r, &id, false, cx);
        r.acc_cursor = Some(id);
        cx.notify();
        return true;
    }
    // Home and End in a long list: the first or last account may not be drawn yet (crate::near). The keys' account
    // is always drawn (revealed_in), so it is put there and scrolled to once it has been.
    let end = match k {
        CardKey::First => shown.first(),
        CardKey::Last => shown.last(),
        _ => None,
    };
    if let Some(id) = end.filter(|id| !cards.iter().any(|(c, _)| c == *id)).cloned() {
        r.acc_cursor = Some(id.clone());
        cx.spawn(async move |_, cx| {
            for _ in 0..20 {
                cx.background_executor().timer(std::time::Duration::from_millis(40)).await;
                if let Some(b) = spot_now(&id) {
                    scroll_to_spot(b);
                    let _ = cx.update(|cx| cx.refresh_windows());
                    break;
                }
            }
        })
        .detach();
        cx.notify();
        return true;
    }
    let to = match (at, k) {
        (None, _) | (_, CardKey::First) => 0,
        (_, CardKey::Last) => cards.len() - 1,
        (Some(i), CardKey::Left) => i.saturating_sub(1),
        (Some(i), CardKey::Right) => (i + 1).min(cards.len() - 1),
        (Some(i), _) => {
            let here = cards[i].1;
            let (cx0, cy0) = (f32::from(here.left() + here.right()) / 2., f32::from(here.top() + here.bottom()) / 2.);
            let down = k == CardKey::Down;
            cards
                .iter()
                .enumerate()
                .filter(|(_, (_, b))| {
                    let cy = f32::from(b.top() + b.bottom()) / 2.;
                    if down { cy > cy0 + 4. } else { cy < cy0 - 4. }
                })
                .min_by(|(_, (_, a)), (_, (_, b))| {
                    let d = |b: &Bounds<Pixels>| ((f32::from(b.top() + b.bottom()) / 2. - cy0).abs(), (f32::from(b.left() + b.right()) / 2. - cx0).abs());
                    let (ay, ax) = d(a);
                    let (by, bx) = d(b);
                    // The nearest line first, then the nearest across it.
                    (ay.round() as i64, ax as i64).cmp(&(by.round() as i64, bx as i64))
                })
                .map(|(j, _)| j)
                .unwrap_or(i)
        }
    };
    let (id, b) = cards[to].clone();
    r.acc_cursor = Some(id);
    scroll_to_spot(b);
    cx.notify();
    true
}

/// Brings an account into view on Accounts and rings it a moment, the selection left as it was; a filter, a group or a
/// search that hides it is put aside first (app.js's revealAccount).
pub fn reveal(r: &mut Root, id: &str, window: &mut Window, cx: &mut Context<Root>) {
    r.go(crate::pages::Page::Accounts);
    if !shown_accounts(r, cx).iter().any(|a| a.id.as_str() == id) {
        r.acc_filter = Filter::All;
        r.acc_group = None;
        r.acc_search.update(cx, |st, cx| st.set_value("", window, cx));
    }
    SPOTS.with(|s| s.borrow_mut().clear());
    let at = std::time::Instant::now();
    r.revealed = Some((id.to_string(), at));
    let id = id.to_string();
    cx.spawn(async move |this, cx| {
        // Once the page has been drawn and its cards noted (a few frames at most). Not there in the windows view (an
        // account with no window has no tile in it): the cards come back and it is looked for there.
        for i in 0..20 {
            cx.background_executor().timer(std::time::Duration::from_millis(40)).await;
            let Some(spot) = spot_now(&id) else {
                if i == 9 {
                    let _ = this.update(cx, |r, cx| {
                        if r.acc_win {
                            set_win_view(r, false);
                            cx.notify();
                        }
                    });
                }
                continue;
            };
            let h = crate::scrolled::handle("acc-body");
            let (view, off) = (h.bounds(), h.offset());
            if spot.top() < view.top() || spot.bottom() > view.bottom() {
                // Its place in the scrolled body, then the offset that stands it in the middle of the view.
                let y = spot.top() - view.top() - off.y;
                let want = -(y - (view.size.height - spot.size.height).max(px(0.)) / 2.);
                let max = h.max_offset().y;
                h.set_offset(point(off.x, want.min(px(0.)).max(-max)));
            }
            let _ = this.update(cx, |_, cx| cx.notify());
            break;
        }
        cx.background_executor().timer(FLASH).await;
        let _ = this.update(cx, |r, cx| {
            if r.revealed.as_ref().is_some_and(|(_, t)| *t == at) {
                r.revealed = None;
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

/// How long a window just closed here says "Closing…" at most (while Roblox's status still says online).
pub const CLOSING: std::time::Duration = std::time::Duration::from_secs(60);

/// Its window here closed under a minute ago and Roblox still says it is online (Accounts.tsx's closing): the card
/// says "Closing…" and the game it was in, not "Playing elsewhere".
pub fn closing<'a>(root: &'a Root, a: &AccountDto) -> Option<&'a str> {
    if is_local(a) || launching(a) || a.rejoin.is_some() || !is_online(a) {
        return None;
    }
    root.closed_at.get(&a.id).filter(|(at, _)| at.elapsed() < CLOSING).map(|(_, game)| game.as_str())
}

pub fn is_local(a: &AccountDto) -> bool {
    a.state == "running"
}
/// Its window open but not in a game: back on Roblox's menu after leaving one, or signed out in it. Its session still
/// names the last game it played, which is not where it is (Home said "Playing Thai Anomalies" for hours after they
/// left it).
pub fn in_menu(a: &AccountDto) -> bool {
    is_local(a) && matches!(conn(a), "menu" | "signedout")
}
fn launching(a: &AccountDto) -> bool {
    a.state == "launching"
}
pub fn is_kicked(a: &AccountDto) -> bool {
    is_local(a) && (conn(a) == "disconnected" || a.session.as_ref().is_some_and(|s| s.banned_by_game))
}
pub(crate) fn presence(a: &AccountDto) -> &str {
    a.presence_type()
}
pub(crate) fn in_game(a: &AccountDto) -> bool {
    (is_local(a) && !matches!(conn(a), "disconnected" | "menu" | "signedout")) || presence(a) == "ingame"
}
pub(crate) fn is_online(a: &AccountDto) -> bool {
    is_local(a) || matches!(presence(a), "online" | "ingame" | "studio")
}
fn signed_out(a: &AccountDto) -> bool {
    a.cookie_valid == Some(false)
}
fn banned(a: &AccountDto) -> bool {
    a.banned
}
pub fn label(a: &AccountDto) -> String {
    [&a.label, &a.alias, &a.display_name, &a.username].into_iter().find(|n| !n.is_empty()).cloned().unwrap_or_default()
}
// No numbered tags: the face's dot and the state line say how an account is.

/// An account card's and an open window's tile corner.
const R_CARD: f32 = R_L;

/// Free to join a game: not open, signed in, not banned (as the Accounts bar's Play).
pub fn can_play(a: &AccountDto) -> bool {
    !is_local(a) && can_join_game(a)
}

/// The game page can also switch a Roblox client that is already open to its chosen game.
pub fn can_join_game(a: &AccountDto) -> bool {
    !launching(a) && !signed_out(a) && !banned(a)
}
pub fn id_of(a: &AccountDto) -> String {
    a.id.clone()
}

/// Its names as they really are while names are hidden (shell.rs keeps them in `real`), else as shown: label,
/// username, display name, alias.
pub(crate) fn real(a: &AccountDto) -> [&str; 4] {
    match &a.real {
        Some(r) => [&r.label, &r.username, &r.display_name, &r.alias],
        None => [&a.label, &a.username, &a.display_name, &a.alias],
    }
}

/// The search as app.js's visible(): without accents ("hoang" finds "Hoàng"), "@name" for the username, a user ID
/// whole (or its start from 6 digits on), real names while they are hidden, and the game it plays.
pub fn found(a: &AccountDto, query: &str) -> bool {
    let q = folded(query.trim().trim_start_matches('@'));
    if q.is_empty() {
        return true;
    }
    let id = a.user_id.to_string();
    if q.chars().all(|c| c.is_ascii_digit()) && (id == q || (q.len() >= 6 && id.starts_with(&q))) {
        return true;
    }
    let [_, username, display_name, alias] = real(a);
    [alias, username, display_name, a.label.as_str(), a.group.as_str(), a.note.as_str()]
        .into_iter()
        .chain([a.presence.as_ref().and_then(|p| p.game.as_deref()).unwrap_or_default(), a.game().map_or("", |g| g.name.as_str())])
        .any(|v| folded(v).contains(&q))
}

fn passes(a: &AccountDto, f: Filter, query: &str) -> bool {
    found(a, query) && match f {
        Filter::All => true,
        Filter::Playing => in_game(a),
        Filter::Online => is_online(a),
        Filter::Offline => !is_online(a),
        Filter::Invalid => signed_out(a),
        Filter::Banned => banned(a),
        Filter::Local => is_local(a),
    }
}

/// Text already folded (no accents, no case), compared as the web page's collator did (numeric: "Farm 2" before
/// "Farm 10").
struct Natural(String);
impl PartialEq for Natural {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == std::cmp::Ordering::Equal
    }
}
impl Eq for Natural {}
impl Ord for Natural {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        natural(&self.0, &other.0)
    }
}
impl PartialOrd for Natural {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn natural(x: &str, y: &str) -> std::cmp::Ordering {
    let (mut a, mut b) = (x.chars().peekable(), y.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(c) = a.peek().copied().filter(char::is_ascii_digit) {
                    n.push(c);
                    a.next();
                }
                let mut m = String::new();
                while let Some(d) = b.peek().copied().filter(char::is_ascii_digit) {
                    m.push(d);
                    b.next();
                }
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let o = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                a.next();
                b.next();
            }
        }
    }
}

/// The order picked (the app's "sort" setting, as the web page kept it): by name, by what they are doing, by when
/// they were last opened, or in the launch order; names break ties.
fn sort(root: &Root, list: &mut [AccountDto]) {
    let how = root.state.settings.as_ref().map(|x| x.sort.as_str()).filter(|v| !v.is_empty()).unwrap_or("name").to_string();
    let order: Vec<String> = root.state.settings.as_ref().map(|x| x.launch_order.iter().map(|g| g.to_string()).collect()).unwrap_or_default();
    let place = |a: &AccountDto| order.iter().position(|i| i == a.id.as_str()).unwrap_or(usize::MAX);
    // As app.js's statusRank: open here, opening, playing elsewhere, online or in Studio, offline, then the ones signed
    // out or banned last.
    let rank = |a: &AccountDto| {
        if is_local(a) {
            0
        } else if launching(a) {
            1
        } else if presence(a) == "ingame" {
            2
        } else if matches!(presence(a), "online" | "studio") {
            3
        } else if signed_out(a) || banned(a) {
            5
        } else {
            4
        }
    };
    // Names by their real text even while hidden (hiding doesn't reshuffle the list), then the username.
    fn name_of(a: &AccountDto) -> &str {
        let [label, username, display_name, alias] = real(a);
        [label, alias, display_name, username].into_iter().find(|n| !n.is_empty()).unwrap_or_default()
    }
    // Each account's key made once (its names folded once), not on every compare.
    list.sort_by_cached_key(|a| {
        let (first, last) = match how.as_str() {
            "status" => (rank(a) as u64, std::cmp::Reverse(String::new())),
            "recent" => (0u64, std::cmp::Reverse(a.last_used.map_or(String::new(), |t| t.to_utc().to_iso()))),
            "order" => (place(a) as u64, std::cmp::Reverse(String::new())),
            _ => (0, std::cmp::Reverse(String::new())),
        };
        (first, last, Natural(folded(name_of(a))), Natural(folded(real(a)[1])))
    });
}

/// What a list was made from: the state and windows as sent, the search, filter, group and order.
#[derive(Clone, PartialEq)]
struct ShownKey {
    state: u64,
    windows: u64,
    query: String,
    filter: Option<Filter>,
    group: Option<String>,
    sort: String,
    /// Ordered by group first (the list layout: a part a group).
    grouped: bool,
}

thread_local! {
    /// The cards shown and every account in order (the windows view), made again only when what they come from
    /// changes: with hundreds of accounts, cloning and sorting them every frame cost a lot.
    static SHOWN: std::cell::RefCell<Option<(ShownKey, std::rc::Rc<Vec<AccountDto>>)>> = const { std::cell::RefCell::new(None) };
    static EVERY: std::cell::RefCell<Option<(ShownKey, std::rc::Rc<Vec<AccountDto>>)>> = const { std::cell::RefCell::new(None) };
}

fn shown_key(root: &Root, query: String, filter: Option<Filter>, group: Option<String>, cx: &App) -> ShownKey {
    ShownKey {
        state: root.state_gen,
        windows: root.windows_gen(cx),
        query,
        filter,
        group,
        sort: root.state.settings.as_ref().map(|x| x.sort.as_str()).filter(|v| !v.is_empty()).unwrap_or("name").to_string(),
        grouped: false,
    }
}

fn cached(
    slot: &'static std::thread::LocalKey<std::cell::RefCell<Option<(ShownKey, std::rc::Rc<Vec<AccountDto>>)>>>,
    key: ShownKey,
    make: impl FnOnce() -> Vec<AccountDto>,
) -> std::rc::Rc<Vec<AccountDto>> {
    if let Some(list) = slot.with(|c| c.borrow().as_ref().filter(|(k, _)| *k == key).map(|(_, l)| l.clone())) {
        return list;
    }
    let list = std::rc::Rc::new(make());
    slot.with(|c| *c.borrow_mut() = Some((key, list.clone())));
    list
}

/// Every account sorted, other PCs' windows after: the windows view shows them all, whatever the filter says.
fn every_sorted(root: &Root, cx: &App) -> std::rc::Rc<Vec<AccountDto>> {
    cached(&EVERY, shown_key(root, String::new(), None, None, cx), || {
        let mut every = root.accounts().to_vec();
        sort(root, &mut every);
        every.extend(others(root, cx));
        every
    })
}

/// Why an account dropped, from Roblox's disconnect code (roblox_codes.rs: every code Roblox has).
fn kick_words(root: &Root, code: i64) -> String {
    match crate::roblox_codes::why(code as i32) {
        // Roblox's own box says no more than "an error" for these, and a number it doesn't have says nothing: the code.
        Some(c) if c.key != "error" => root.tr(&format!("kick.{}", c.key)),
        _ => root.tr("kick.code").replace("{code}", &code.to_string()),
    }
}

/// The colour of an account's dot: dropped or opening orange, playing green, online blue, else grey.
fn dot_of(a: &AccountDto) -> u32 {
    if is_kicked(a) || launching(a) {
        WARN
    } else if in_game(a) {
        OK
    } else if is_online(a) {
        ONLINE
    } else {
        DIM
    }
}

pub(crate) fn game_name(a: &AccountDto) -> Option<String> {
    a.game()
        .map(|g| g.name.as_str())
        .filter(|g| !g.is_empty())
        .or_else(|| (presence(a) == "ingame").then(|| a.presence.as_ref().and_then(|p| p.game.as_deref())).flatten())
        .map(crate::pages::home::clean)
}
/// The start place of the game the account is in: where a join with no server goes (a game's other places may take only
/// its own teleports; Roblox refuses a plain join to them, Error Code 524).
pub(crate) fn game_start(a: &AccountDto) -> Option<i64> {
    a.game().map(|g| g.start_place_id).filter(|p| *p > 0).or_else(|| game_place(a))
}
pub(crate) fn game_place(a: &AccountDto) -> Option<i64> {
    a.game().map(|g| g.place_id).or_else(|| a.presence.as_ref().and_then(|p| p.place_id)).filter(|p| *p > 0)
}
pub(crate) fn game_icon(a: &AccountDto) -> Option<String> {
    a.game()
        .and_then(|g| g.icon_url.as_deref())
        .or_else(|| a.presence.as_ref().and_then(|p| p.icon_url.as_deref()))
        .filter(|u| !u.is_empty())
        .map(str::to_string)
}

/// The game an account's line, card and detail show: the one it is in (or opening, or rejoining) now, else the last
/// one it played (the play history's 90 days).
#[derive(Clone)]
pub(crate) struct ShownGame {
    pub place: i64,
    pub name: String,
    pub icon: Option<String>,
    /// In it (or on its way into it) now.
    pub now: bool,
    /// When its last stay ended (ms since 1970), for a game played before.
    pub last: i64,
}

thread_local! {
    /// Each account's last game from the play history, worked out once a history (`played_ver`).
    static LAST_GAMES: std::cell::RefCell<Option<(u64, std::rc::Rc<std::collections::HashMap<String, LastGame>>)>> = const { std::cell::RefCell::new(None) };
}

/// An account's last game in the play history: its place, its name, and when that stay began and ended (ms).
pub(crate) type LastGame = (i64, String, i64, i64);

/// Each account's last game in the play history.
pub(crate) fn last_games(root: &Root) -> std::rc::Rc<std::collections::HashMap<String, LastGame>> {
    let ver = root.played_ver;
    if let Some(kept) = LAST_GAMES.with(|l| l.borrow().as_ref().filter(|(v, _)| *v == ver).map(|(_, m)| m.clone())) {
        return kept;
    }
    let mut out: std::collections::HashMap<String, LastGame> = std::collections::HashMap::new();
    if let Some(raw) = root.games.history.as_ref() {
        for s in raw.sessions.iter().filter(|s| s.place > 0 && !s.account.is_empty()) {
            if out.get(&s.account).is_some_and(|(_, _, at, _)| *at >= s.start) {
                continue;
            }
            let name = Some(crate::pages::home::clean(&s.game)).filter(|n| !n.is_empty())
                .or_else(|| raw.games.get(&s.place).map(|k| crate::pages::home::clean(&k.name)).filter(|n| !n.is_empty()));
            if let Some(name) = name {
                out.insert(s.account.clone(), (s.place, name, s.start, s.end.or(s.seen).unwrap_or(s.start)));
            }
        }
    }
    let out = std::rc::Rc::new(out);
    LAST_GAMES.with(|l| *l.borrow_mut() = Some((ver, out.clone())));
    out
}

pub(crate) fn shown_game(root: &Root, a: &AccountDto) -> Option<ShownGame> {
    let look_icon = |place: i64| crate::pages::home::look(root, place, "icon").map(str::to_string);
    if !in_menu(a) && let Some(name) = game_name(a) {
        let place = game_place(a).unwrap_or(0);
        return Some(ShownGame { place, icon: game_icon(a).or_else(|| look_icon(place)), name, now: true, last: 0 });
    }
    if let Some(g) = rejoin_wait(a).and_then(|r| r.game.as_ref()).filter(|g| !g.name.is_empty()) {
        let place = if g.start_place_id > 0 { g.start_place_id } else { g.place_id };
        let icon = g.icon_url.clone().filter(|u| !u.is_empty()).or_else(|| look_icon(place));
        return Some(ShownGame { place, name: crate::pages::home::clean(&g.name), icon, now: true, last: 0 });
    }
    let (place, name, _, last) = last_games(root).get(&id_of(a)).cloned()?;
    Some(ShownGame { place, icon: look_icon(place), name, now: false, last })
}

/// A game's icon and name on one line (an account's line and card): the game it is in, in full colour, or the last
/// one it played, quieter; "No games yet" for one that never played.
pub(crate) fn game_cell(root: &Root, g: Option<&ShownGame>, size: f32, cx: &mut App) -> Div {
    let Some(g) = g else {
        return div().min_w_0().flex().items_center().text_size(px(T_M)).text_color(c(DIM)).child(div().min_w_0().truncate().child(root.tr("news.noneTitle")));
    };
    let pic = g.icon.as_deref().and_then(|u| crate::images::pic_sq(u, size, cx));
    div()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(match pic {
            Some(p) => img(p).size(px(size)).flex_none().rounded(px((size * 0.26).round())).into_any_element(),
            None => div().size(px(size)).flex_none().rounded(px((size * 0.26).round())).bg(c(INSET)).flex().items_center().justify_center().child(icon("gamepad", (size * 0.55).round(), c(MUTED))).into_any_element(),
        })
        .child(div().min_w_0().truncate().text_size(px(T_M)).font_weight(if g.now { FontWeight::MEDIUM } else { FontWeight::NORMAL }).text_color(c(if g.now { TEXT } else { TEXT_2 })).child(g.name.clone()))
}

fn phase(a: &AccountDto) -> &str {
    a.session.as_ref().and_then(|s| s.phase.as_deref()).unwrap_or_default()
}
/// Held by Roblox's bot check on the way in: the window stays open on its Security page.
fn held(a: &AccountDto) -> bool {
    is_local(a) && phase(a) == "challenged"
}
/// Its window is gone and its rejoin waits for Roblox's bot check to be solved.
fn waits_on_check(a: &AccountDto) -> bool {
    a.check_wait && !is_local(a) && !launching(a)
}
/// Auto-rejoin waiting its turn (longer after several drops in a row), or a preset's restart about to open it again.
fn rejoin_wait(a: &AccountDto) -> Option<&bk_base::state::RejoinDto> {
    a.rejoin.as_ref().filter(|_| !is_local(a))
}
/// Auto-rejoin for the account's client: a preset that opened it may turn it on or off for that client.
fn rejoin_on(a: &AccountDto) -> bool {
    a.session.as_ref().map_or(a.auto_rejoin, |s| s.auto_rejoin)
}
/// A window on an older Roblox than the newest.
fn old_build(a: &AccountDto) -> bool {
    is_local(a) && a.session.as_ref().is_some_and(|s| s.old_build)
}
/// The FPS limit Bloxkeep set when this window opened.
fn fps_limit(a: &AccountDto) -> Option<i64> {
    a.session.as_ref().map(|s| s.fps_limit as i64).filter(|f| *f > 0 && is_local(a))
}
fn pid_of(a: &AccountDto) -> Option<i64> {
    a.pid()
}

/// A countdown in whole minutes, rounded up, then "in a moment" for the last one (a rejoin waiting its turn).
fn until(root: &Root, at: i64, tpl: &str, soon: &str) -> String {
    let left = at - crate::time::now_secs();
    if left < 60 { root.tr(soon) } else { root.i18n.tv(tpl, &[("n", &((left + 59) / 60).to_string())]) }
}

/// What Bloxkeep does next with a window here (the app's session.next), in a few words: "rejoining in 8 s", "waits
/// for the other device to leave", "asking Roblox".
fn next_words(root: &Root, a: &AccountDto) -> Option<String> {
    use bk_base::state::NextDto;
    let next = a.session.as_ref().and_then(|s| s.next.as_ref())?;
    Some(match next {
        NextDto::Rejoin { at } => {
            let left = at.unix_secs() - crate::time::now_secs();
            if left > 0 { root.i18n.tv("next.rejoinIn", &[("t", &root.i18n.tv("next.sec", &[("n", &left.to_string())]))]) } else { root.tr("next.rejoinNow") }
        }
        NextDto::WaitDevice => root.tr("next.waitDevice"),
        NextDto::Checking => root.tr("next.checking"),
    })
}

/// Whether a card counts something down now (the page is then drawn again each second).
pub fn counting(a: &AccountDto) -> bool {
    a.rejoin.is_some() || a.session.as_ref().is_some_and(|s| s.next.is_some())
}

/// What it does now, in a few words, its colour, and whether the game's name goes after it. A window here says how its
/// join goes (the web page's Activity): teleporting, waiting for a server, a full server and its place in line, held
/// by Roblox's bot check, didn't get in, dropped and why.
pub fn state_of(root: &Root, a: &AccountDto) -> (String, u32, bool) {
    let now = crate::time::now_secs();
    if launching(a) {
        return (root.tr("act.opening"), WARN, false);
    }
    if let Some(rj) = rejoin_wait(a) {
        // (Under a minute: the seconds, counted down; the page is drawn again each second while a card counts.)
        let left = rj.at.unix_secs() - now;
        let mut text = if rj.restart {
            root.tr("rj.rowRestart")
        } else if (1..60).contains(&left) {
            root.i18n.tv("rj.rowSec", &[("n", &left.to_string())])
        } else {
            until(root, rj.at.unix_secs(), "rj.rowMin", "rj.rowSoon")
        };
        if let Some(g) = rj.game.as_ref().map(|g| g.name.as_str()).filter(|g| !g.is_empty()) {
            text = format!("{text}, {}", crate::pages::home::clean(g));
        }
        return (text, WARN, false);
    }
    if is_local(a) {
        // The game's own words when it gave any ("Banned by the game: cheating").
        let session = a.session.as_ref();
        let said = |why: String| match session.and_then(|s| s.kick_message.as_deref()).filter(|m| !m.is_empty()) {
            Some(m) => format!("{why}: {m}"),
            None => why,
        };
        if session.is_some_and(|s| s.banned_by_game) {
            return (said(root.tr("act.bannedByGame")), BAD, true);
        }
        if conn(a) == "disconnected" {
            let why = session.and_then(|s| s.reason).map(|code| kick_words(root, code as i64)).unwrap_or_else(|| root.tr("row.kickedUnknown"));
            // …and what comes next: "Lost connection · rejoining in 8 s".
            return match next_words(root, a) {
                Some(next) => (format!("{}, {next}", said(why)), WARN, false),
                None => (said(why), WARN, true),
            };
        }
        return match (conn(a), phase(a)) {
            // Left before any server took it (a join error's Leave, or a wait given up).
            ("menu", "joinFailed") => (root.tr("act.joinFailed"), WARN, true),
            ("menu", _) => (root.tr("act.menuHere"), TEXT_2, false),
            ("signedout", _) => (root.tr("act.signedOutHere"), BAD, false),
            ("joining", "challenged") => (root.tr("act.botCheck"), WARN, true),
            ("joining", "full") => {
                let line = session.and_then(|s| s.queue_position).filter(|n| *n > 0);
                let text = match line {
                    Some(n) => format!("{}, {}", root.tr("row.full"), root.i18n.tv("act.inLine", &[("n", &n.to_string())])),
                    None => root.tr("act.serverFull"),
                };
                (text, WARN, true)
            }
            (_, "teleporting") => match next_words(root, a) {
                // (Under way too long: Roblox is being asked whether the account is still in a game.)
                Some(next) => (format!("{}, {next}", root.tr("act.teleporting")), WARN, false),
                None => (root.tr("act.teleporting"), OK, true),
            },
            ("joining", "waiting") => (root.tr("act.waitServer"), OK, true),
            ("ingame", _) => (root.tr("act.playingHere"), OK, true),
            _ => (root.tr("act.joiningHere"), OK, true),
        };
    }
    if waits_on_check(a) {
        return (root.tr("act.botCheck"), WARN, false);
    }
    if let Some(game) = closing(root, a) {
        let words = if game.is_empty() { root.tr("card.closing") } else { format!("{}, {}", root.tr("card.closing"), crate::pages::home::clean(game)) };
        (words, MUTED, false)
    } else if presence(a) == "ingame" {
        (root.tr("row.elsewhere"), TEXT_2, true)
    } else if presence(a) == "online" {
        // Roblox's own blue for online (as Friends shows it): grey words made a dot hardly seen.
        (root.tr("act.online"), ONLINE, false)
    } else if presence(a) == "studio" {
        (root.tr("act.studio"), TEXT_2, false)
    } else if banned(a) {
        (root.tr("card.banned"), MUTED, false)
    } else if signed_out(a) {
        (root.tr("card.expired"), BAD, false)
    } else if let Some(t) = a.presence.as_ref().and_then(|p| p.last_online).map(|t| t.unix_secs()) {
        // Roblox's own "last online" when it says (Accounts.tsx's card), else when it was last opened here.
        (root.i18n.tv("act.lastOnline", &[("t", &crate::time::ago(now - t, &root.i18n))]), MUTED, false)
    } else {
        let last = a.last_used.map(|t| t.unix_secs());
        (
            match last {
                Some(t) => root.i18n.tv("card.opened", &[("t", &crate::time::ago(now - t, &root.i18n))]),
                None => root.tr("card.never"),
            },
            MUTED,
            false,
        )
    }
}

/// What it does now without the game it is in or going to (said beside it by a line's game column, a card's game
/// line and the detail's game block).
pub(crate) fn state_word(root: &Root, a: &AccountDto) -> String {
    let (state, _, _) = state_of(root, a);
    match rejoin_wait(a).and_then(|r| r.game.as_ref()).map(|g| g.name.as_str()).filter(|g| !g.is_empty()) {
        Some(g) => state.strip_suffix(&format!(", {}", crate::pages::home::clean(g))).map(str::to_string).unwrap_or(state),
        None => state,
    }
}

/// What it does now with the game after it, as one line (a card's, a list row's); a window here whose game Roblox
/// hasn't named yet says it is loading it.
fn line_of(root: &Root, a: &AccountDto) -> (String, u32) {
    let (state, tone, with_game) = state_of(root, a);
    // Where it is when no game says it (Accounts.tsx's Activity, its second line): a window still opening, the menu,
    // signed out in a window here, online on the site or app, a game hidden by privacy, Studio, a status not known yet.
    let detail = |k: &str| format!("{state}, {}", root.tr(k));
    let text = match (with_game, game_name(a)) {
        (true, Some(g)) => format!("{state}, {g}"),
        // Dropped, banned by the game, held by the bot check, a join that failed: the window is still there.
        (true, None) if is_local(a) && (matches!(conn(a), "disconnected") || matches!(phase(a), "challenged" | "joinFailed") || a.session.as_ref().is_some_and(|s| s.banned_by_game)) => detail("act.stillOpen"),
        (true, None) if is_local(a) => detail("act.gameLoading"),
        (true, None) if presence(a) == "ingame" => detail("act.hidden"),
        _ if launching(a) => match game_name(a) {
            Some(g) => format!("{state}, {g}"),
            None => detail("act.waitWindow"),
        },
        _ if rejoin_wait(a).is_some() || waits_on_check(a) || closing(root, a).is_some() => state,
        _ if is_local(a) && conn(a) == "menu" => detail("act.menuWhere"),
        _ if is_local(a) && conn(a) == "signedout" => detail("act.signedOutWhere"),
        _ if is_local(a) => state,
        _ if presence(a) == "online" => detail("act.onlineWhere"),
        _ if presence(a) == "studio" => match a.presence.as_ref().and_then(|p| p.game.as_deref()).filter(|g| !g.is_empty()) {
            Some(g) => format!("{state}, {}", crate::pages::home::clean(g)),
            None => detail("act.studioWhat"),
        },
        // Roblox hasn't said yet (the first look after opening the app): not "never opened".
        _ if a.presence.is_none() && !banned(a) && !signed_out(a) => format!("{}, {}", root.tr("act.unknown"), root.tr("act.updating")),
        _ => state,
    };
    (text, tone)
}

/// The Robux on an account ("…" while the first count is on its way).
fn robux_of(a: &AccountDto) -> Option<String> {
    match a.robux {
        Some(n) => Some(crate::kit::thousands(n)),
        None => a.robux_wait.then(|| "…".to_string()),
    }
}
fn robux_el(root: &Root, id: &str, text: String) -> Stateful<Div> {
    let tip: SharedString = root.tr("card.robuxTip").into();
    div()
        .id(SharedString::from(format!("robux-{id}")))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .text_size(px(T_S))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(TEXT_2))
        .font_features(tnum())
        .child(icon("robux", 13., c(MUTED)))
        .child(text)
        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
}

/// A small word on a card or row (Main, VNG, 60 FPS, a group, Old build), in a colour.
fn tag(text: impl Into<SharedString>, col: u32) -> Div {
    div()
        .h(px(20.))
        .px(px(7.))
        .flex()
        .flex_none()
        .items_center()
        .rounded(px(R_XS))
        .bg(if col == TEXT_2 { ca(WHITE, 0.08) } else { ca(col, 0.14) })
        .text_color(c(col))
        .text_size(px(T_XS))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .child(text.into())
}

/// "Old build" on a window on an older Roblox: a click goes to where Roblox is updated (Settings › Roblox).
fn old_tag(root: &Root, a: &AccountDto, cx: &mut Context<Root>) -> Stateful<Div> {
    let tip: SharedString = root.i18n.tv("card.oldTip", &[("v", a.session.as_ref().and_then(|x| x.roblox_version.as_deref()).unwrap_or_default())]).into();
    div()
        .id(SharedString::from(format!("old-{}", a.id.as_str())))
        .flex_none()
        .cursor_pointer()
        .child(tag(root.tr("card.old"), WARN))
        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|r, _, _, cx| {
            r.settings.part = crate::pages::settings::Part::Roblox;
            r.go(crate::pages::Page::Settings);
            cx.notify();
        }))
}

/// The process id, for tools that pick a Roblox window by it; a click copies it.
fn pid_el(root: &Root, a: &AccountDto, cx: &mut Context<Root>) -> Option<Stateful<Div>> {
    let pid = pid_of(a)?;
    let id = id_of(a);
    let tip: SharedString = root.tr("card.pidTip").into();
    let copy_id = id.clone();
    Some(
        div()
            .id(SharedString::from(format!("pid-{id}")))
            .flex_none()
            .text_color(c(MUTED))
            .font_features(tnum())
            .cursor_pointer()
            .hover(|d| d.text_color(c(TEXT)))
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .map(|d| {
                if foreign(a) {
                    // A window Bloxkeep didn't open: copied by its window (MonitorView.tsx's Copy PID).
                    let hwnd = a.foreign.as_deref().unwrap_or_default().to_string();
                    d.on_click(cx.listener(move |r, _, _, cx| {
                        r.send(Cmd::MonitorAct { id: hwnd.to_string(), what: "copyPid".into() });
                        r.toast = Some((r.tr("t.copiedPid"), "ok".into()));
                        cx.notify();
                    }))
                } else {
                    d.on_click(cx.listener(move |r, _, _, cx| copy(r, copy_id.clone(), "pid", cx)))
                }
            })
            // Bloxkeep hid its window (Accounts.tsx's "Hidden" beside the PID).
            .child(if hidden(a) { format!("{}, PID {pid}", root.tr("card.hidden")) } else { format!("PID {pid}") }),
    )
}

/// An account's main button (the web page's card and row button): Verify while Roblox holds it, or its rejoin, on a bot check,
/// Rejoin when dropped, Close while open, Cancel rejoin while one waits, Appeal when banned, Sign in when signed out,
/// else Play.
fn action(root: &Root, a: &AccountDto, at: &str, cx: &mut Context<Root>) -> Option<Button> {
    if foreign(a) {
        return None;
    }
    let id = id_of(a);
    let key = SharedString::from(format!("{at}-act-{id}"));
    let b = if held(a) || waits_on_check(a) {
        Button::new(key, root.tr("card.botCheck")).icon("shield").tint().on_click(cx.listener(move |r, _, _, cx| r.ask_typed::<()>(Cmd::SolveBotCheck { id: id.to_string() }, cx, |_, _| {})))
    } else if is_kicked(a) {
        let me = vec![a.clone()];
        Button::new(key, root.tr("card.rejoinNow")).icon("repeat").tint().tip(root.tr("card.rejoinNowTip")).on_click(cx.listener(move |r, _, _, cx| r.rejoin(&me, cx)))
    } else if is_local(a) || launching(a) {
        Button::new(key, root.tr("card.close")).icon("power").on_click(cx.listener(move |r, _, _, cx| close(r, vec![id.clone()], false, cx)))
    } else if rejoin_wait(a).is_some() {
        // (A line's button is narrow: "Cancel"; the card and the detail say what it cancels.)
        Button::new(key, root.tr(if at == "row" { "common.cancel" } else { "rj.cancel" })).icon("x").tip(root.tr("rj.cancelTip")).on_click(cx.listener(move |r, _, _, _| r.send(Cmd::CancelRejoin { id: id.to_string() })))
    } else if banned(a) {
        // Play skips it, so its button is Roblox's appeal page, signed in as it.
        Button::new(key, root.tr("card.appeal")).icon("external").tip(root.tr("card.appealTip")).on_click(cx.listener(move |r, _, _, cx| r.ask_typed::<()>(Cmd::OpenAppeal { id: id.to_string() }, cx, |_, _| {})))
    } else if signed_out(a) {
        Button::new(key, root.tr("card.relogin")).icon("logIn").tint().tip(root.tr("card.reloginTip")).on_click(cx.listener(move |r, _, window, cx| crate::pages::quick::open_for(r, &id, window, cx)))
    } else {
        Button::new(key, root.tr("card.play")).icon("play").on_click(cx.listener(move |r, _, _, cx| r.play(std::slice::from_ref(&id), cx)))
    };
    Some(b.small())
}

use crate::kit::no_pick;
use crate::val::s;
use crate::ask::answer;

/// An account's ⋮: its menu, under it.
fn more_button(root: &Root, a: &AccountDto, at: &str, size: f32, cx: &mut Context<Root>) -> Div {
    let id = id_of(a);
    let open = menu::open_here(&id, true, cx);
    let key = SharedString::from(format!("{at}-more-{id}"));
    no_pick(IconButton::new(key, "more").size(size).on(open).tip(root.tr("card.moreTip")).when_open_no_tip(open).on_click(cx.listener(move |_, _, _, cx| {
        menu::open_button(id.clone(), cx);
        cx.notify();
    })))
    .relative()
    .children(menu::place(root, a, true, cx))
}

/// A right click on a card, tile or row: its menu, where the mouse is.
fn on_right(a: &AccountDto, cx: &mut Context<Root>) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    let id = id_of(a);
    cx.listener(move |_, e: &MouseDownEvent, _, cx| {
        menu::open_at(id.clone(), e.position, cx);
        cx.notify();
    })
}

fn up_of(a: &AccountDto) -> Option<String> {
    (is_local(a) && !is_kicked(a))
        .then(|| a.since().map(|t| crate::time::clock(crate::time::now_secs() - t)))
        .flatten()
}
/// The ring round an account's face (the web page's .avatar background): green playing, blue online, red signed out
/// or banned, amber cut off or opening, else a quiet line.
fn ring_of(a: &AccountDto) -> Hsla {
    if is_kicked(a) || launching(a) {
        c(WARN)
    } else if in_game(a) {
        c(OK)
    } else if is_online(a) {
        c(ONLINE)
    } else if signed_out(a) {
        ca(BAD, 0.6)
    } else if banned(a) {
        ca(WHITE, 0.2)
    } else {
        ca(WHITE, 0.12)
    }
}

/// An account's face as the web page drew it (.avatar): the picture inside a coloured ring of its state, a thin edge
/// of the surface between them, and the state's dot at the corner; its first letter on a colour of its own while it
/// has no picture. `ring` is the surface it sits on.
pub fn avatar(a: &AccountDto, size: f32, ring: u32, cx: &mut App) -> Div {
    let d = (size * 0.26).clamp(9., 14.);
    face(a, size, c(ring), cx).child(div().absolute().right(px(-2.)).bottom(px(-2.)).size(px(d)).rounded(px(d * 0.35)).border_2().border_color(c(ring)).bg(c(dot_of(a))))
}

/// An account's face in a row of faces, each over the one before: no state mark (caught under the next face's edge it
/// read as a grey chip between them), and its edge solid, so the face before doesn't show through it where the surface
/// `ring` is see-through (a picture theme).
pub fn stacked(a: &AccountDto, size: f32, ring: u32, cx: &mut App) -> Div {
    face(a, size, crate::theme::over(c(ring), Hsla { a: 1., ..c(GROUND) }), cx)
}

/// What stands for an account with no picture, wherever its face shows: its first letter, on a hue of its own
/// (FNV-1a over the id), as the web page's --h.
pub(crate) fn letter_of(a: &AccountDto) -> (String, Hsla) {
    letter(&label(a), &a.id)
}

/// `letter_of` from a name and an id.
pub(crate) fn letter(name: &str, id: &str) -> (String, Hsla) {
    let first: String = name.trim().chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
    let h = id.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    (first, hsla((h % 360) as f32 / 360., 0.38, 0.40, 1.))
}

/// `letter` as a face with no ring: a list of people that isn't the accounts' own (a file's, a box's head).
pub(crate) fn letter_tile(name: &str, id: &str, size: f32) -> Div {
    let (first, ground) = letter(name, id);
    div().size(px(size)).flex_none().rounded(px((size * 0.3).round())).bg(ground).flex().items_center().justify_center().text_color(c(WHITE)).text_size(px((size * 0.42).round())).font_weight(FontWeight::BOLD).child(first)
}

/// The face itself: the picture (or the first letter) inside the ring of its state, an edge of `ring` between them.
pub(crate) fn face(a: &AccountDto, size: f32, ring: Hsla, cx: &mut App) -> Div {
    let pad = if size >= 34. { 2. } else { 1.5 };
    let edge = if size >= 34. { 2. } else { 1.5 };
    let inner = size - 2. * pad - 2. * edge;
    let url = a.avatar_url.as_deref().unwrap_or_default();
    let face = images::pic_sq(url, inner, cx);
    let r = (size * 0.3).round();
    let letter = (url.is_empty()).then(|| letter_of(a));
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .rounded(px(r))
        .p(px(pad))
        .bg(ring_of(a))
        .child(
            div()
                .size_full()
                .rounded(px((r - pad).max(2.)))
                .border(px(edge))
                .border_color(ring)
                .bg(c(RAISED_2))
                .flex()
                .items_center()
                .justify_center()
                .map(|x| match (face, letter) {
                    (Some(f), _) => x.child(img(f).size_full().object_fit(ObjectFit::Cover).rounded(px((r - pad - edge).max(2.)))),
                    (None, Some((first, bg))) => {
                        x.bg(bg).text_color(c(WHITE)).text_size(px((inner * 0.45).round())).font_weight(FontWeight::BOLD).child(first)
                    }
                    (None, None) => x,
                }),
        )
}

/// One grid for the whole page: window tiles and cards share its columns (each at least this wide, the row ending
/// where the page does), so every section lines up: four across at 1707 px, three at 1180.
const COL_MIN: f32 = 330.;
/// Monitor tiles can become compact, with room for the account details and actions below the preview.
const MON_COL_MIN: f32 = 320.;
/// With many windows open (a farm, past MON_MANY), tiles as narrow as this and pared down (`tile`'s `compact`): six
/// in a row at a common window's width instead of four (30 windows in eight rows).
const MON_COL_COMPACT: f32 = 228.;
const MON_MANY: usize = 12;
const MON_COL_MAX: f32 = 560.;
const MON_PIC_INSET: f32 = 14.;
/// The page's sides (the header's and the body's), on the 8 px rhythm.
const SIDE_PAD: f32 = PAGE_X;
/// How far a block's base shows under it.
const RISE: f32 = 4.;

/// A Roblox window not opened by Bloxkeep: shown with the accounts' windows, as the old Game monitor did.
fn foreign(a: &AccountDto) -> bool {
    a.foreign.is_some()
}

/// The window the app last sent for this account (by its process), or the foreign one itself.
fn window_of<'a>(windows: &'a [bk_base::events::MonitorTile], a: &AccountDto) -> Option<&'a bk_base::events::MonitorTile> {
    if let Some(h) = &a.foreign {
        return windows.iter().find(|w| w.id.as_str() == h);
    }
    let pid = a.pid()?;
    windows.iter().find(|w| i64::from(w.pid) == pid)
}

/// The windows Bloxkeep didn't open, as accounts of their own (named as the app names them, "Roblox"), so they sit in
/// their game's lane; "No game" is the Roblox menu.
fn others(root: &Root, cx: &App) -> Vec<AccountDto> {
    let no_game = root.tr("mon.noGame");
    root.windows(cx)
        .iter()
        .filter(|w| !w.ours)
        .map(|w| {
            let game = w.game.as_str();
            let status = if game == no_game || game.is_empty() { "menu" } else { w.status.as_str() };
            AccountDto {
                id: format!("win-{}", w.id.as_str()),
                foreign: Some(w.id.as_str().to_string()),
                label: w.name.as_str().to_string(),
                state: "running".into(),
                session: Some(bk_base::state::SessionDto {
                    pid: w.pid,
                    connection: status.to_string(),
                    game: Some(bk_base::state::GameDto { name: game.to_string(), icon_url: w.icon_url.clone(), ..Default::default() }),
                    ..Default::default()
                }),
                ..Default::default()
            }
        })
        .collect()
}

fn ram_mb(root: &Root, a: &AccountDto, cx: &App) -> Option<f64> {
    if let Some(mb) = window_of(&root.windows(cx), a).map(|w| w.ram_mb as f64).filter(|m| *m > 0.) {
        return Some(mb);
    }
    let id = a.id.as_str();
    is_local(a)
        .then(|| root.metrics(cx).accounts.iter().find(|m| m.id == id).map(|m| m.ram_mb as f64))
        .flatten()
}
/// RAM in MB or GB in the language shown ("1,7 GB", "1,7 ГБ"): lang.rs › mb.
pub(crate) fn mb_text(mb: f64) -> String {
    crate::lang::cur().mb(mb)
}
fn hidden(a: &AccountDto) -> bool {
    a.session.as_ref().is_some_and(|s| s.hidden)
}
fn cover_of(root: &Root, place: Option<i64>) -> Option<String> {
    place.and_then(|p| root.looks.get(&p)).and_then(|l| l.get("cover")).and_then(Value::as_str).filter(|u| !u.is_empty()).map(str::to_string)
}

/// The wide picture of the game an account is playing, behind its card, its line and its detail: none on Roblox's
/// home screen, nor while dropped or held at a bot check (its state in red says that, a game's picture would not).
pub(crate) fn playing_cover(root: &Root, a: &AccountDto) -> Option<String> {
    if in_menu(a) || is_kicked(a) || held(a) {
        return None;
    }
    cover_of(root, game_place(a))
}

/// How a game's picture melts behind an account, from which sides (hundredths of its width or height). Fainter on a
/// light theme: the dark words laid over its edge still read there, as the light ones do on a dark one.
pub(crate) fn banner_fade(left: u8, right: u8, top: u8, foot: u8, most: u8) -> images::Fade {
    let dark = !light();
    images::Fade { left, right, top, foot, most: if dark { most } else { (most as f32 * 0.72) as u8 }, dark }
}

/// A game's picture melting into what is under it, filling a box of `w`×`h` (absolute: placed by the caller).
pub(crate) fn banner_el(url: &str, w: f32, h: f32, fade: images::Fade, cx: &mut App) -> Option<Div> {
    let p = images::banner_at(url, w, h, fade, cx)?;
    Some(div().absolute().w(px(w)).h(px(h)).child(img(p).size_full().object_fit(ObjectFit::Cover)))
}

/// Picks or drops one account (a card or a tile is a tick box: the bar below acts on all those picked). With Shift,
/// every one shown from the last clicked to this one is picked (app.js's onCardClick).
fn toggle(r: &mut Root, id: &str, shift: bool, cx: &App) {
    // (A click ends the arrow keys' ring.)
    r.acc_cursor = None;
    if shift && let Some(anchor) = r.acc_anchor.clone() {
        // (Accounts only: another program's window is picked by its own click, as Select all leaves them out.)
        let shown = shown_accounts(r, cx);
        let mut own: Vec<&AccountDto> = shown.iter().filter(|a| !foreign(a)).collect();
        // In the order on screen: the cards come in sections (needs a look, open here, the rest), so a range by the
        // sorted list picked accounts that weren't between the two clicks.
        let listed = cx.try_global::<menu::Ui>().and_then(|u| u.list).unwrap_or(r.state.settings.as_ref().map(|x| &x.layout).map(|v| v.as_str()) != Some("cards"));
        if !r.acc_win && !listed {
            let not_open = |a: &AccountDto| !is_local(a) && !launching(a);
            own.sort_by_key(|a| if not_open(a) { if signed_out(a) || banned(a) { 0 } else { 2 } } else { 1 });
        }
        let ids: Vec<String> = own.into_iter().map(id_of).collect();
        if let (Some(i), Some(j)) = (ids.iter().position(|x| *x == anchor), ids.iter().position(|x| x == id)) {
            let (i, j) = (i.min(j), i.max(j));
            r.selected.extend(ids[i..=j].iter().cloned());
            return;
        }
    }
    if !r.selected.remove(id) {
        r.selected.insert(id.to_string());
    }
    r.acc_anchor = Some(id.to_string());
}

/// The Roblox windows of one game: the old Game monitor's lane, now beside the accounts they belong to.
struct Lane {
    name: String,
    place: Option<i64>,
    icon: Option<String>,
    items: Vec<AccountDto>,
    kicked: usize,
    ram: f64,
}

/// The open accounts by game: a game with one cut off first, then the most windows; the Roblox menu ("No game") last.
fn lanes(root: &Root, shown: &[AccountDto], cx: &App) -> Vec<Lane> {
    let no_game = root.tr("mon.noGame");
    let loading = root.tr("act.gameLoading");
    let mut out: Vec<Lane> = Vec::new();
    for a in shown.iter().filter(|a| is_local(a) || launching(a)) {
        let menu = is_local(a) && conn(a) == "menu";
        let place = if menu { None } else { game_place(a) };
        // (A window on its way into a game Roblox hasn't named yet: the name is on its way too.)
        let unnamed = if is_local(a) && !foreign(a) && !matches!(conn(a), "disconnected" | "signedout") { &loading } else { &no_game };
        let name = if menu { no_game.clone() } else { game_name(a).unwrap_or_else(|| unnamed.clone()) };
        // A window known only by its game's name (not opened by Bloxkeep) joins the lane of that name.
        let i = match out.iter().position(|l| l.name == name && (l.place == place || l.place.is_none() || place.is_none())) {
            Some(i) => {
                out[i].place = out[i].place.or(place);
                i
            }
            None => {
                out.push(Lane { name, place, icon: None, items: Vec::new(), kicked: 0, ram: 0. });
                out.len() - 1
            }
        };
        let l = &mut out[i];
        l.items.push(a.clone());
        l.kicked += is_kicked(a) as usize;
        l.ram += ram_mb(root, a, cx).unwrap_or(0.);
        if l.icon.is_none() && !menu {
            l.icon = game_icon(a);
        }
    }
    out.sort_by(|a, b| {
        (b.kicked > 0)
            .cmp(&(a.kicked > 0))
            .then(a.place.is_none().cmp(&b.place.is_none()))
            .then(b.items.len().cmp(&a.items.len()))
            .then(a.name.cmp(&b.name))
    });
    out
}

/// One place for everything an account is doing. On top what needs a look (signed out, banned); then a lane for each
/// game the accounts play here, each window a tile (its picture, face, name, time, RAM); then the accounts not open.
/// A tile or a card is a tick box: the bar at the foot acts on those picked (play, rejoin, close).
/// The cards the page shows: the search, the filter and the group applied, sorted, other PCs' after.
fn shown_accounts(root: &Root, cx: &App) -> std::rc::Rc<Vec<AccountDto>> {
    let query = root.acc_search.read(cx).value().to_string();
    // The list layout is a part a group: the accounts go by group first, those in none last, each group in the order
    // picked. So the arrow keys and a range picked with Shift go the way the page reads.
    let grouped = cx.try_global::<menu::Ui>().and_then(|u| u.list).unwrap_or_else(|| root.state.settings.as_ref().map(|x| &x.layout).map(|v| v.as_str()) != Some("cards"));
    let key = ShownKey { grouped, ..shown_key(root, query.clone(), Some(root.acc_filter), root.acc_group.clone(), cx) };
    cached(&SHOWN, key, || {
        let all = root.accounts();
        // (A group picked that no account is in any more counts as none.)
        let group = root.acc_group.clone().filter(|g| all.iter().any(|a| a.group.as_str() == g));
        let mut shown: Vec<AccountDto> = all.iter().filter(|a| passes(a, root.acc_filter, &query)).filter(|a| group.as_deref().is_none_or(|g| a.group.as_str() == g)).cloned().collect();
        sort(root, &mut shown);
        if grouped {
            // (Keeps the order within a group: this sort is stable.)
            shown.sort_by_cached_key(|a| {
                let g = a.group.as_str();
                (g.is_empty(), Natural(folded(g)), g.to_string())
            });
        }
        shown.extend(others(root, cx).into_iter().filter(|a| passes(a, root.acc_filter, &query)));
        shown
    })
}

/// A key on the Accounts page (none typed into a box, no dialog open), as the old page had them.
#[derive(Clone, Copy)]
pub enum Key {
    /// Ctrl+A: every card shown picked.
    All,
    /// Delete: the picked ones deleted, asked first.
    Delete,
    /// F2: the one picked edited.
    Edit,
    /// Enter: the picked ones played.
    Play,
    /// Escape: none picked.
    Clear,
}

/// Does what the key says; false when it says nothing here (the key then goes on as usual).
pub fn key(r: &mut Root, k: Key, window: &mut Window, cx: &mut Context<Root>) -> bool {
    let picked: Vec<AccountDto> = r.accounts().iter().filter(|a| r.selected.contains(a.id.as_str())).cloned().collect();
    let own: Vec<String> = picked.iter().filter(|a| !foreign(a)).map(id_of).collect();
    match k {
        Key::All => {
            // (As the header's Select all: accounts only, not another program's windows.)
            let shown: Vec<AccountDto> = shown_accounts(r, cx).iter().filter(|a| !foreign(a)).cloned().collect();
            if shown.is_empty() {
                return false;
            }
            let farm: Vec<String> = shown.iter().filter(|a| !a.is_main).map(id_of).collect();
            let all: std::collections::HashSet<String> = if farm.is_empty() { shown.iter().map(id_of).collect() } else { farm.into_iter().collect() };
            // (Again with all of them picked: none.)
            r.selected = if r.selected == all { Default::default() } else { all };
        }
        Key::Clear => {
            // (An open menu closes first; what is picked stays.)
            if menu::is_open(cx) {
                menu::shut(cx);
            } else if r.preset_menu.open {
                crate::pages::preset_menu::shut(r, cx);
            } else if r.acc_drop.is_some() {
                r.acc_drop = None;
            } else if r.acc_menu {
                r.acc_menu = false;
            } else if !r.selected.is_empty() {
                r.selected.clear();
            } else if cx.try_global::<menu::Ui>().is_some_and(|u| u.place_wanted.is_some()) {
                cx.global_mut::<menu::Ui>().place_wanted = None;
            } else {
                return false;
            }
        }
        Key::Delete => {
            if own.is_empty() {
                return false;
            }
            let names = picked.iter().filter(|a| !foreign(a)).map(label).collect();
            ask_delete(r, own, names, window, cx);
        }
        Key::Edit => {
            if own.len() != 1 || picked.len() != 1 {
                return false;
            }
            crate::pages::account_form::open(r, Some(own[0].clone()), window, cx);
        }
        Key::Play => {
            if own.is_empty() {
                return false;
            }
            r.play(&own, cx);
        }
    }
    cx.notify();
    true
}

/// Asks before deleting these accounts (their names, five at most, in the question), then deletes them.
fn ask_delete(r: &mut Root, ids: Vec<String>, names: Vec<String>, window: &mut Window, cx: &mut Context<Root>) {
    let n = ids.len() as i64;
    let list = format!("{}{}", names.iter().take(5).cloned().collect::<Vec<_>>().join(", "), if names.len() > 5 { ", …" } else { "" });
    let (title, text) = (r.i18n.tn("t.deleteTitle", n, &[("n", &n.to_string())]), r.i18n.tn("t.deleteQ", n, &[("n", &n.to_string()), ("list", &list)]));
    r.confirm(title, text, r.tr("t.deleteOk"), true, None, window, cx, move |r, cx| {
        let gone = ids.clone();
        r.ask_typed::<i64>(Cmd::DeleteAccounts { ids: ids.iter().map(|x| x.to_string()).collect() }, cx, move |r, v| {
            for id in &gone {
                r.selected.remove(id);
            }
            let n = v;
            r.toast = Some((r.i18n.tn("t.deleted", n, &[("n", &n.to_string())]), "ok".into()));
        });
    });
}

/// The layout shown: cards or a list, as picked here or as the app's settings keep it ("layout", as app.js sent it).
/// A list until cards are picked (the setting is "" until first chosen).
fn as_list(root: &Root, cx: &mut App) -> bool {
    let kept = root.state.settings.as_ref().map(|x| &x.layout).map(|v| v.as_str()) != Some("cards");
    let picked = cx.try_global::<menu::Ui>().and_then(|u| u.list);
    // (Once the settings say the same, they lead again: another vault brings its own.)
    if picked == Some(kept) {
        cx.default_global::<menu::Ui>().list = None;
    }
    picked.unwrap_or(kept)
}

pub fn accounts(root: &Root, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    FRAME.with(|f| f.set(f.get() + 1));
    // Older frames' places go (windows not opened by Bloxkeep get a new id each time, so the map only grew).
    let now = FRAME.with(std::cell::Cell::get);
    SPOTS.with(|s| s.borrow_mut().retain(|_, (f, _)| *f + 1 >= now));
    #[cfg(feature = "shot")]
    menu::shot_hooks(root, cx);
    #[cfg(feature = "shot")]
    shot_place(cx);
    let all = root.accounts();
    let shown = shown_accounts(root, cx);
    let picked: Vec<AccountDto> = all.iter().filter(|a| root.selected.contains(a.id.as_str())).cloned().collect();
    let inner = width - 2. * SIDE_PAD;
    let rows = as_list(root, cx);

    let mut body = div().flex().flex_col().gap(px(SECTION_GAP)).px(px(SIDE_PAD)).pt(px(8.)).pb(px(32.));
    // Getting started (add an account, pick a game, select and Play), until Bloxkeep has opened Roblox for one.
    if let Some(steps) = start::steps(root, true) {
        body = body.child(steps);
    }
    if root.acc_win {
        #[cfg(feature = "core")]
        if crate::core::remote_watch::available() {
            body = body.child(super::remote_watch::controls(root, cx));
        }
        // The Roblox windows' live pictures, a block a game, with the buttons for each game's windows (the old Game
        // monitor, its own view of the page: over pictures above the cards). Every window, whatever the filter says:
        // with "Playing" picked, a window on Roblox's home screen (or one not opened by Bloxkeep) went, and the view
        // said "Open a game…" under a tab that counted 1, with "No matching accounts" under that.
        let every = every_sorted(root, cx);
        body = match windows(root, &every, inner, cx) {
            // (What a picture does, as the old monitor's head said.)
            Some(w) => body
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(load::strip(root, &every, inner, cx))
                        .child(div().text_size(px(T_S)).line_height(px(16.)).text_color(c(MUTED)).child(root.tr("mon.hint"))),
                )
                .child(w),
            None => body.child(
                div()
                    .py(px(56.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .child(div().size(px(44.)).rounded(px(R_M)).bg(over(c(RAISED_2), c(PANEL))).flex().items_center().justify_center().child(icon("screens", 20., c(MUTED))))
                    .child(div().text_size(px(T_L)).text_color(c(TEXT_2)).child(root.tr("mon.empty"))),
            ),
        };
    } else if rows {
        let own: Vec<&AccountDto> = shown.iter().filter(|a| !foreign(a)).collect();
        if !own.is_empty() {
            // Wide enough: the account clicked last in full beside the list (a list and its detail, as launchers lay
            // out a list of things to pick), else the first one picked, else the first one.
            if width >= 1300. {
                // (While some are picked the detail is one of them: the last one clicked only when it is among them, else
                // a filter's list showed the detail of a line not picked beside the picked one.)
                let picked = |a: &&AccountDto| root.selected.is_empty() || root.selected.contains(a.id.as_str());
                let focus = root
                    .acc_anchor
                    .as_deref()
                    .and_then(|id| own.iter().copied().filter(picked).find(|a| a.id.as_str() == id))
                    .or_else(|| own.iter().copied().find(|a| root.selected.contains(a.id.as_str())))
                    .unwrap_or(own[0]);
                body = body.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(16.))
                        .child(div().flex_1().min_w_0().child(list::rows(root, &shown, &own, inner - 356., cx)))
                        .child(list::detail(root, focus, cx)),
                );
            } else {
                body = body.child(list::rows(root, &shown, &own, inner, cx));
            }
        }
    } else {
        body = cards(root, body, &shown, inner, cx);
    }
    if shown.is_empty() && !all.is_empty() && !root.acc_win {
        body = body.child(
            // In the middle of the page (tucked at the top left it read as left over).
            div()
                .w_full()
                .pt(px(120.))
                .pb(px(40.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(div().size(px(52.)).mb(px(8.)).rounded_full().bg(c(RAISED)).border_1().border_color(c(LINE)).flex().items_center().justify_center().child(icon("search", 20., c(MUTED))))
                .child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).child(root.tr("nores.title")))
                .child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("nores.text")))
                // Clear search with a search typed, else Show all; either puts the search, filter and group aside
                // (Accounts.tsx's clear-search).
                .child(div().pt(px(12.)).flex().child(
                    Button::new("nores-clear", root.tr(if root.acc_search.read(cx).value().trim().is_empty() { "nores.all" } else { "nores.clear" })).on_click(cx.listener(
                        |r, _, window, cx| {
                            r.acc_filter = Filter::All;
                            r.acc_group = None;
                            let search = r.acc_search.clone();
                            search.update(cx, |st, cx| {
                                st.set_value("", window, cx);
                                st.focus(window, cx);
                            });
                            cx.notify();
                        },
                    )),
                )),
        );
    }

    // A low window (the smallest is 500 px high): the header goes with the list, a scroll away. Held in place it took
    // most of the page, and with the selected accounts' bar up no line of the list was left to see (the shots of
    // every size, 2026-11-18).
    let head = header(root, all, width, rows, cx).into_any_element();
    // (The bar for the accounts picked stands over the status bar's pills, and the list ends over it.)
    let with_bar = !picked.is_empty() || cx.try_global::<menu::Ui>().is_some_and(|u| u.place_wanted == Some(root.nav));
    let foot = crate::scrolled::foot();
    let (fixed_head, body) = if root.window_h.get() < 620. && !all.is_empty() { (None, div().flex().flex_col().child(head).child(body)) } else { (Some(head), body) };
    div()
        .size_full()
        .rounded(px(R_PANEL))
        .bg(c(PANEL))
        .overflow_hidden()
        .relative()
        .flex()
        .flex_col()
        .children(fixed_head)
        .child(if all.is_empty() {
            start::empty(root, width, cx).into_any_element()
        } else {
            // The live pictures show only inside the scrolling part (never over the header or the bar).
            div()
                .flex_1()
                .min_h_0()
                .relative()
                // (Windows draws them above everything of the app: they end over the pills.)
                .child(div().absolute().top_0().left_0().right_0().bottom(px(if with_bar { 0. } else { foot })).child(root.live.area()))
                .child(if with_bar { crate::scrolled::boxed("acc-body", body) } else { crate::scrolled::body("acc-body", body) })
                .into_any_element()
        })
        .when(with_bar, |d| d.pb(px(foot)).child(bar(root, &picked, width, cx)))
}

/// A pop-up menu is built while it is open and while it fades out after (kit::pop's 140 ms): not, as before, every
/// frame from its first opening on, shut or not.
pub fn pop_alive(key: &str, open: bool) -> bool {
    thread_local! {
        /// By menu: open at the last look, and when it was seen shut after being open.
        static SEEN: std::cell::RefCell<std::collections::HashMap<String, (bool, Option<std::time::Instant>)>> = Default::default();
    }
    SEEN.with(|m| {
        let mut m = m.borrow_mut();
        let e = m.entry(key.to_string()).or_insert((false, None));
        if open {
            *e = (true, None);
            return true;
        }
        if e.0 {
            *e = (false, Some(std::time::Instant::now()));
        }
        e.1.is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(250))
    })
}

/// Ctrl+L or "/" (app.js ~3222): the bar's game box wanted, even with none picked (the bar shows for it).
pub fn want_place(nav: u64, cx: &mut App) {
    cx.default_global::<menu::Ui>().place_wanted = Some(nav);
}

/// Esc in the game box: the bar shown for it alone goes.
pub fn unwant_place(cx: &mut App) {
    cx.default_global::<menu::Ui>().place_wanted = None;
}

/// A shot's bar with a game in its box (BLOXKEEP_SHOT_PLACE=<place id>) and, with BLOXKEEP_SHOT_JOB=1, the Job ID box
/// open with a server in it: set once, just after this frame (a box needs the window).
#[cfg(feature = "shot")]
fn shot_place(cx: &mut Context<Root>) {
    let Ok(place) = std::env::var("BLOXKEEP_SHOT_PLACE") else { return };
    if cx.try_global::<menu::Ui>().is_some_and(|u| u.shot_place_done) {
        return;
    }
    let Some(h) = cx.windows().first().copied() else { return };
    cx.default_global::<menu::Ui>().shot_place_done = true;
    let this = cx.weak_entity();
    cx.spawn(async move |_, cx| {
        let _ = cx.update_window(h, |_, window, cx| {
            let _ = this.update(cx, |r, cx| {
                clear_job(window, cx);
                r.place.update(cx, |st, cx| st.set_value(place.clone(), window, cx));
                r.resolve_place(cx);
                if std::env::var("BLOXKEEP_SHOT_JOB").is_ok() {
                    let e = job_entity(r, window, cx);
                    e.update(cx, |st, cx| st.set_value("1f0a3c2e-77d1-4b8e-9c5a-2d6e8f9a0b1c", window, cx));
                    cx.default_global::<menu::Ui>().job_open = true;
                }
                cx.notify();
            });
        });
    })
    .detach();
}

/// The Roblox windows open now, a block per game with their live pictures (the old Game monitor), for the cards and the
/// list alike: the games flow on the page's grid, each taking as many columns as it has windows (all of them at most,
/// wrapping inside its own block past that), its head over its own tiles. None while no window is open.
fn windows(root: &Root, shown: &[AccountDto], inner: f32, cx: &mut Context<Root>) -> Option<Div> {
    let mut lanes = lanes(root, shown, cx);
    if lanes.is_empty() {
        return None;
    }
    let multi = lanes.len() > 1;
    // One game alone (its head's Only this game), while it is still open.
    if let Some(solo) = root.mon_solo.as_deref().filter(|g| lanes.iter().any(|l| l.name == *g)) {
        lanes.retain(|l| l.name == solo);
    }
    // Every tile reserves room for the fullest account's details, so neighboring tiles end on one line (pared-down
    // tiles show none of them).
    let many = lanes.iter().map(|l| l.items.len()).sum::<usize>() > MON_MANY;
    let tile_n = if many { 0 } else { lanes.iter().flat_map(|l| l.items.iter()).map(|a| tile_lines(root, a)).max().unwrap_or(0) };
    let height = root.live.area_height().unwrap_or_else(|| (root.window_h.get() - 210.).max(0.));
    let tile_room = (height - 176.).max(0.);
    Some(
        div().w_full().flex().flex_wrap().items_start().gap_x(px(GRID_GAP)).gap_y(px(SECTION_GAP)).children(
            lanes
                .into_iter()
                .enumerate()
                .map(|(i, l)| {
                    let (cols, col_w) = monitor_grid(l.items.len(), inner, tile_room, tile_n, many);
                    lane(root, i, l, col_w, cols, tile_n, multi, many, cx).into_any_element()
                })
                .collect::<Vec<_>>(),
        ),
    )
}

/// Pick the largest 16:9 previews that fit the lane. If all layouts need to scroll, use the fewest rows.
fn monitor_grid(count: usize, width: f32, height: f32, detail_lines: usize, many: bool) -> (usize, f32) {
    let narrowest = if many { MON_COL_COMPACT } else { MON_COL_MIN };
    let (max_cols, _) = grid_fit(width, narrowest, GRID_GAP);
    let max_cols = max_cols.min(count).max(1);
    let minimum = width.min(narrowest);
    let chrome = if many { 104. } else { 132. + 30. * detail_lines as f32 };
    // When no layout fits the screen (30 windows of a farm), the most columns, the tiles across the whole width: they
    // stayed at their smallest and left a band empty at the right.
    let across_all = ((width - (max_cols - 1) as f32 * GRID_GAP) / max_cols as f32).min(MON_COL_MAX).max(minimum).floor();
    let mut best = (max_cols, across_all);
    let mut best_fits = false;
    for cols in 1..=max_cols {
        let rows = count.max(1).div_ceil(cols) as f32;
        let room = (height - (rows - 1.) * GRID_GAP) / rows;
        let across = (width - (cols - 1) as f32 * GRID_GAP) / cols as f32;
        let by_height = (room - chrome) * 16. / 9. + MON_PIC_INSET;
        let tile = across.min(MON_COL_MAX).min(by_height.max(minimum)).floor();
        let fits = tile <= by_height;
        let fewer_rows = rows < count.max(1).div_ceil(best.0) as f32;
        if fits && (!best_fits || tile > best.1 || (tile == best.1 && fewer_rows)) {
            best = (cols, tile);
            best_fits = true;
        }
    }
    best
}

/// The cards layout: what needs a look on top, a lane for each game played here with a tile a window, then the
/// accounts not open.
fn cards(root: &Root, mut body: Div, shown: &[AccountDto], inner: f32, cx: &mut Context<Root>) -> Div {
    let not_open = |a: &&AccountDto| !is_local(a) && !launching(a);
    let check: Vec<&AccountDto> = shown.iter().filter(not_open).filter(|a| signed_out(a) || banned(a)).collect();
    let idle: Vec<&AccountDto> = shown.iter().filter(not_open).filter(|a| !signed_out(a) && !banned(a)).collect();
    let (per, col_w) = grid_fit(inner, COL_MIN, GRID_GAP);
    // What needs a hand: one calm panel, a full-width row each with its fix lined up at the right.
    if !check.is_empty() {
        let n = check.len();
        let mut panel = alert_panel(WARN, root.tr("ui.grp.check"), n);
        for a in check {
            panel = panel.child(alert_line(WARN)).child(look_row(root, a, cx));
        }
        body = body.child(panel);
    }
    // Open here (or opening): cards as the others, their windows' pictures being on the Windows view.
    let open: Vec<&AccountDto> = shown.iter().filter(|a| !foreign(a) && (is_local(a) || launching(a))).collect();
    if !open.is_empty() {
        let n = open.len();
        let lines = open.iter().map(|a| card_lines(root, a)).max().unwrap_or(0);
        let must = revealed_in(root, &open);
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(section_head(root.tr("acc.grp.open"), Some(n)))
                .child(crate::near::grid_in(Some(&crate::scrolled::handle("acc-body")), n.div_ceil(per) >= crate::near::ROWS_FROM, "acc-open", n, per, card_h(lines), GRID_GAP, must, |i| card(root, open[i], col_w, lines, cx).into_any_element()).pb(px(RISE))),
        );
    }
    if !idle.is_empty() {
        let n = idle.len();
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(section_head(root.tr("acc.grp.notHere"), Some(n)))
                // (Every card as tall as the fullest one: the grid's rows stay even.)
                .child({
                    let lines = idle.iter().map(|a| card_lines(root, a)).max().unwrap_or(0);
                    let must = revealed_in(root, &idle);
                    crate::near::grid_in(Some(&crate::scrolled::handle("acc-body")), n.div_ceil(per) >= crate::near::ROWS_FROM, "acc-idle", n, per, card_h(lines), GRID_GAP, must, |i| card(root, idle[i], col_w, lines, cx).into_any_element()).pb(px(RISE))
                }),
        );
    }
    body
}

/// What is wrong with an account that needs a look, in plain words after its state: a sign-in to do again, a ban.
fn look_hint(root: &Root, a: &AccountDto) -> Option<String> {
    if rejoin_wait(a).is_some() {
        None
    } else if banned(a) {
        Some(root.tr("card.bannedTip"))
    } else if signed_out(a) {
        Some(root.tr("act.signInAgain"))
    } else {
        None
    }
}

/// A row of the panel of what needs a look: the face, the name, what is wrong in plain words, then its fix (Sign in,
/// Appeal, Cancel rejoin) in one column at the right, and the ⋮. A click picks it, as a card's.
fn look_row(root: &Root, a: &AccountDto, cx: &mut Context<Root>) -> impl IntoElement {
    let id = id_of(a);
    let on = root.selected.contains(&id);
    let (line, tone) = line_of(root, a);
    let hint = look_hint(root, a);
    let fix = action(root, a, "look", cx);
    let user = a.username.as_str().to_string();
    let pick = id.clone();
    // Its group, when Bloxkeep last opened it, its note: what the card had before it needed a look (review 2.1).
    let tags = tags_of(root, a);
    let opened = opened_of(root, a);
    let note = note_of(a);
    // (Three lines: taller than an alert row's two, or the third ran into the next row.)
    alert_row(SharedString::from(format!("look-{id}")))
        .h(px(88.))
        .relative()
        .child(spot(root, &id, R_M))
        .map(|d| if on { d.tones(tinted(PANEL, FACE, 0.10), tinted(PANEL, FACE, 0.13)) } else { d })
        .on_click(cx.listener(move |r, e: &ClickEvent, _, cx| {
            toggle(r, &pick, e.modifiers().shift, cx);
            cx.notify();
        }))
        .on_mouse_down(MouseButton::Right, on_right(a, cx))
        .children(menu::place(root, a, false, cx))
        .child(avatar(a, 40., PANEL, cx))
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
                        .items_baseline()
                        .gap(px(8.))
                        // (The name keeps its room, the @username gives way first: a long one cut the name to a letter.)
                        .child(div().flex_shrink_0().max_w(relative(1.)).truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(label(a)))
                        .when(!user.is_empty(), |d| d.child(div().min_w_0().flex_shrink(1.).truncate().text_size(px(T_S)).text_color(c(MUTED)).child(format!("@{user}")))),
                )
                .child(
                    div()
                        .flex()
                        .min_w_0()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(T_M))
                        .child(div().size(px(7.)).flex_none().rounded_full().bg(c(tone)))
                        .child(div().flex_none().text_color(c(tone)).font_weight(FontWeight::MEDIUM).child(line))
                        .when_some(hint, |d, h| d.child(div().min_w_0().truncate().text_color(c(MUTED)).child(h))),
                )
                .child(
                    div()
                        .pt(px(2.))
                        .flex()
                        .min_w_0()
                        .items_center()
                        .gap(px(10.))
                        .children(tags)
                        .child(last_line(root, a, opened).flex_none())
                        .when_some(note, |d, n| d.child(small_line("message", n).min_w_0())),
                ),
        )
        .when(on, |d| d.child(tick_mark(22.)))
        .child(alert_fix(div().children(fix.map(no_pick))))
        .child(main_button(root, a, "look", H_M, cx))
        .child(edit_button(root, a, "look", H_M, cx))
        .child(more_button(root, a, "look", H_M, cx))
        // Picked: the yellow ring every picked card has (the tick alone was easy to miss on a long row).
        .when(on, |d| d.child(div().absolute().inset_0().rounded(px(R_M)).border_2().border_color(c(FACE))))
}

