//! Game stats: the numbers a player's own script inside a game sends (Gems, Wave, Trait rerolls…), kept per account
//! with their history, for Statistics › Game stats (pages/farm.rs).
//!
//! The script posts to this PC only (127.0.0.1, never the network): `POST /stats` with
//! `{"userId": 1, "name": "…", "placeId": 2, "stats": {"Gems": 12500, "Wave": {"value": 34, "kind": "progress"}}}`.
//! A stat is a number, a word ("Namek"), or {value, kind} where kind says how the page shows it: "currency" (summed
//! over the accounts, earned per hour), "progress" (now and the best), "text", or a plain "number". Text like "1.2K" or
//! "3,450" (a player list's way) is read as its number.
//!
//! Kept in `game-stats.json` beside the interface's choices: each stat's latest value and its history, a point a
//! minute for the last day, one per ten minutes before, 30 days in all.
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::threads::Hold;
pub mod automatic;
pub mod hub;
pub mod items;
pub mod number;
pub mod setup;
pub mod shared_pics;
pub mod shared_picks;
pub mod shapes;

/// The port the script sends to (the sample script names it).
pub const PORT: u16 = 8796;
/// A body past this is refused (a whole inventory sent as stats).
const MOST_BODY: usize = 64 * 1024;
/// An inventory's report (POST /items): a thousand things with their attributes.
const MOST_ITEMS_BODY: usize = 2 * 1024 * 1024;
/// Stats an account may have, and how long a name or a word may be.
const MOST_STATS: usize = 24;
const MOST_NAME: usize = 32;
const MOST_TEXT: usize = 48;
/// History: a point a minute for a day, then one per ten minutes, 30 days in all.
const STEP: i64 = 60;
/// How long a number no report holds stays: a collector's reports each hold what it could read that moment, one now
/// and then without a number it reads most of the time. Dropped at the first report without it, the number left
/// every page and came back, the whole table jumping and its rows saying it wasn't read.
const GONE_AFTER: i64 = 180;
pub const LIVE_SPAN: i64 = 120;
const OLD_STEP: i64 = 600;
const FINE_FOR: i64 = 86_400;
const KEPT_FOR: i64 = 30 * 86_400;
/// Reports further apart than this are two play sessions.
pub const SESSION_GAP: i64 = 600;

/// How often the file is written while numbers come in.
const SAVE_EVERY: i64 = 60;

/// Where a span starting at `from` began for the accounts' numbers of one stat, put together as `combine` puts their
/// numbers now, from the same accounts: each from its own number at `from`, else its first one after (read late in the
/// span, or joined late), else its number now (none kept: no change). A word is left out, as it is from the total.
pub fn span_start<'a>(stats: impl IntoIterator<Item = &'a Stat>, from: i64, agg: setup::Agg, kind: Kind) -> Option<f64> {
    let starts: Vec<f64> = stats.into_iter().filter(|s| s.numeric()).map(|s| s.start_in(from).unwrap_or(s.value)).collect();
    combine(&starts, agg, kind)
}

/// The accounts' numbers of one stat put together as the page shows it (`agg`), from the accounts that have one: an
/// account without a number is left out, never counted as 0. None when none has one, or for Each (no total).
pub fn combine(vals: &[f64], agg: setup::Agg, kind: Kind) -> Option<f64> {
    use setup::Agg;
    if vals.is_empty() {
        return None;
    }
    let agg = match (agg, kind) {
        (Agg::Auto, Kind::Progress) => Agg::Max,
        (Agg::Auto, Kind::Time) => Agg::Min,
        (Agg::Auto, _) => Agg::Sum,
        (a, _) => a,
    };
    match agg {
        Agg::Max => Some(vals.iter().copied().fold(f64::MIN, f64::max)),
        Agg::Min => Some(vals.iter().copied().fold(f64::MAX, f64::min)),
        Agg::Avg => Some(vals.iter().sum::<f64>() / vals.len() as f64),
        Agg::Each => None,
        _ => Some(vals.iter().sum()),
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Number,
    Currency,
    Progress,
    /// A time left, in seconds (an event's or a round's timer).
    Time,
    Text,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Stat {
    pub name: String,
    /// Where the collector reads it in the game, when it says: the number's history goes by it, so a name the player
    /// changes keeps the same line (empty for numbers kept before collectors said it, matched by name).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    pub kind: Kind,
    /// The latest number (0 for a word).
    pub value: f64,
    /// The latest word, for a text stat.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The highest it has been (progress shows it).
    #[serde(default)]
    pub best: f64,
    /// The game's own picture for it (a Roblox image asset the script found in the game's screens), 0 for none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub icon: i64,
    /// The part of that picture the game shows (x, y, width, height in its pixels), when it shows one part of a sheet
    /// of many: the whole sheet would show every picture on it.
    #[serde(default, rename = "iconRect", skip_serializing_if = "Option::is_none")]
    pub icon_rect: Option<[u32; 4]>,
    /// The place that last sent it, 0 when not known: a game's other places (a lobby, its matches) don't send it, and
    /// it stays while the account is there.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub place: i64,
    /// Its value when this play session started (or when it first came in the session).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    /// What it counts toward, as the game shows it ("34/50": 50), 0 for none.
    #[serde(default, skip_serializing_if = "is_zero_f")]
    pub max: f64,
    /// (seconds since 1970, value), oldest first; none for a word.
    #[serde(default)]
    pub points: Vec<(i64, f64)>,
    #[serde(skip)]
    pub recent: VecDeque<(i64, f64)>,
    /// When a report last held it (seconds since 1970; 0 not yet this run).
    #[serde(skip)]
    pub seen: i64,
    /// A time left kept running between reports (`live`).
    #[serde(skip)]
    pub clock: Option<Clock>,
}

/// A game's timer as shown between reports. Reports come about every 1.2-1.5 s (the collector reads, then waits a
/// second), so the timer drawn from them alone sat on one second for two reports and then skipped one. Once two reports
/// show it moving a second a second, it runs by itself from when a report first showed its value, one second at a
/// time, and a report only sets it again when it is more than a second off (the game reset it, paused it, or the run
/// drifted).
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    base: f64,
    /// -1 running down, 1 up, 0 standing.
    dir: f64,
    from: std::time::Instant,
    raw: f64,
    raw_at: std::time::Instant,
}

/// How long it runs on after the last report that held its value: reports stopping (the game closed, the collector
/// stopped) stop it soon after.
const CLOCK_ON: f64 = 3.;

impl Clock {
    fn new(value: f64, now: std::time::Instant) -> Clock {
        Clock { base: value, dir: 0., from: now, raw: value, raw_at: now }
    }

    /// Whole seconds it has run at `now`.
    fn ran(&self, now: std::time::Instant) -> f64 {
        let most = (self.raw_at - self.from).as_secs_f64() + CLOCK_ON;
        now.saturating_duration_since(self.from).as_secs_f64().min(most).floor()
    }

    pub fn at(&self, now: std::time::Instant) -> f64 {
        let v = self.base + self.dir * self.ran(now);
        if self.dir < 0. { v.max(0.) } else { v }
    }

    /// When it next turns a second, while it runs.
    pub fn next_turn(&self, now: std::time::Instant) -> Option<std::time::Instant> {
        let since = now.saturating_duration_since(self.from).as_secs_f64();
        let most = (self.raw_at - self.from).as_secs_f64() + CLOCK_ON;
        (self.dir != 0. && since < most && self.at(now) > 0.).then(|| self.from + std::time::Duration::from_secs_f64(since.floor() + 1.))
    }

    /// A report's value come in at `now`.
    fn heard(self, value: f64, now: std::time::Instant) -> Clock {
        if value == self.raw {
            return self;
        }
        let dt = (now - self.raw_at).as_secs_f64();
        let dv = value - self.raw;
        // (Moving as a clock does: about as many seconds as passed, one way.)
        let dir = if dv.abs() <= dt + 1.5 { dv.signum() } else { 0. };
        if dir != 0. && dir == self.dir && (self.at(now) - value).abs() <= 1. {
            return Clock { raw: value, raw_at: now, ..self };
        }
        Clock { base: value, dir, from: now, raw: value, raw_at: now }
    }
}

impl Stat {
    pub fn numeric(&self) -> bool {
        self.kind != Kind::Text
    }

    /// Its value to show now: a time left as it runs between reports (`Clock`), anything else as last sent.
    pub fn live(&self) -> f64 {
        match self.clock.filter(|_| self.kind == Kind::Time) {
            Some(c) => c.at(std::time::Instant::now()),
            None => self.value,
        }
    }

    /// Its value at `t`: the last point at or before it; None before the first.
    pub fn at(&self, t: i64) -> Option<f64> {
        let i = self.points.partition_point(|p| p.0 <= t);
        (i > 0).then(|| self.points[i - 1].1)
    }

    /// Its value when a span starting at `from` began for it: at `from`, else its first point after (a stat first
    /// read later in the span starts there, not at nothing).
    pub fn start_in(&self, from: i64) -> Option<f64> {
        self.at(from).or_else(|| self.points.iter().find(|p| p.0 > from).map(|p| p.1))
    }

    pub fn at_recent(&self, t: i64) -> Option<f64> {
        self.recent.iter().rev().find(|(at, _)| *at <= t).map(|(_, value)| *value)
    }

    fn observe_recent(&mut self, now: i64, value: f64) {
        if self.recent.back().is_some_and(|(at, _)| *at > now) {
            self.recent.clear();
        }
        if let Some(last) = self.recent.back_mut().filter(|(at, _)| *at == now) {
            last.1 = value;
        } else {
            self.recent.push_back((now, value));
        }
        while self.recent.front().is_some_and(|(at, _)| now - *at > LIVE_SPAN) {
            self.recent.pop_front();
        }
    }

    pub fn live_change(&self, now: i64) -> Option<(f64, f64)> {
        let (to, last) = *self.recent.back()?;
        if to < now - LIVE_SPAN {
            return None;
        }
        let (from, first) = *self.recent.iter().find(|(time, _)| *time >= now - LIVE_SPAN)?;
        let elapsed = to - from;
        if elapsed < 1 {
            return None;
        }
        let delta = last - first;
        Some((delta, delta * 60.0 / elapsed as f64))
    }

    /// Earned per hour lately, measured between the moments it went up: from the first rise to the last one in the
    /// last hour (else the last 3, 12 or 24 hours), at least ten minutes apart. What was spent (a drop) is not taken
    /// off: buying something does not make the farming slower.
    ///
    /// (A game shows its money rounded, "23.4Qa": the number moves a step at a time, minutes apart. Measured from a
    /// set time, the part of a step made before it counts as made after it; measured between steps, nothing is out.
    /// A rise after a gap with no numbers, Roblox or Bloxkeep closed, happened somewhere in that gap: it isn't a
    /// moment to measure from, though what it went up by counts once inside.)
    pub fn per_hour(&self, now: i64) -> Option<f64> {
        const KNOWN: i64 = 180;
        for span in [3600, 3 * 3600, 12 * 3600, 24 * 3600] {
            let from = now - span;
            let start = self.points.partition_point(|p| p.0 < from).max(1);
            let rises: Vec<usize> = (start..self.points.len())
                .filter(|&i| self.points[i].1 > self.points[i - 1].1 && self.points[i].0 - self.points[i - 1].0 <= KNOWN)
                .collect();
            let (Some(&a), Some(&b)) = (rises.first(), rises.last()) else { continue };
            let time = self.points[b].0 - self.points[a].0;
            if time < 600 {
                continue;
            }
            let up: f64 = (a + 1..=b).map(|i| (self.points[i].1 - self.points[i - 1].1).max(0.)).sum();
            return Some(up * 3600. / time as f64);
        }
        None
    }

    /// What it went up by (earned) and down by (spent) from `from` to `to`, step by step over the points kept;
    /// None when there is no step in that time.
    pub fn flows(&self, from: i64, to: i64) -> Option<(f64, f64)> {
        let start = self.points.partition_point(|p| p.0 <= from);
        let mut last = self.at(from);
        let (mut up, mut down, mut any) = (0., 0., false);
        for &(_, v) in self.points[start..].iter().take_while(|p| p.0 <= to) {
            if let Some(l) = last {
                let d = v - l;
                if d > 0. { up += d } else { down -= d }
                any = true;
            }
            last = Some(v);
        }
        any.then_some((up, down))
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Account {
    /// The name the script sent (for an account that isn't in the vault).
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub place: i64,
    /// The game's name, when the script sent it or Roblox told it (place_game).
    #[serde(default)]
    pub game: String,
    /// The game's icon (its address), as Roblox told it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// The last report, seconds since 1970.
    pub at: i64,
    pub stats: Vec<Stat>,
    /// When this play session's first report came (reports further apart than SESSION_GAP are two sessions).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub since: i64,
}

impl Account {
    pub fn stat(&self, name: &str) -> Option<&Stat> {
        self.stats.iter().find(|s| s.name == name)
    }
}

impl Stat {
    /// How much it moved this play session (none for a word, a time left, or no move).
    pub fn session_gain(&self) -> Option<f64> {
        if matches!(self.kind, Kind::Text | Kind::Time) {
            return None;
        }
        self.start.map(|s| self.value - s).filter(|d| d.abs() > 1e-9 && d.is_finite())
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Store {
    /// By game, then Roblox user id.
    pub games: BTreeMap<String, BTreeMap<i64, Account>>,
    /// The games not tracked (their keys): a report from one keeps only that the account is there.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub muted: BTreeSet<String>,
    /// The games left off the games' list (still tracked, still found by a name typed).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden: BTreeSet<String>,
    /// Each place's universe, as Roblox told it: a game's places (a lobby and its matches) are kept as one game.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub universes: BTreeMap<i64, i64>,
    /// How far the numbers older collectors kept have been cleaned up (`Store::tidy_old`).
    #[serde(default)]
    pub tidied: u32,
}

/// The clean-ups of numbers kept from older collectors that have been done (`Store::tidy_old`).
const TIDIED: u32 = 1;

#[derive(Deserialize, Default)]
struct LegacyStore {
    accounts: BTreeMap<i64, Account>,
}

/// A number's name as the page shows it: a game's code name in words ("autosell_epic" Autosell Epic,
/// "gemAmount" Gem Amount, "player_xp" Player XP). A name already in words ("Total Damage", "Money/s") stays as it is.
pub fn label(name: &str) -> String {
    // (The collector's last way to tell two values of one name apart, "Level~0221421f": the mark is never shown.)
    let name = match name.rsplit_once('~') {
        Some((head, mark)) if !head.is_empty() && mark.len() == 8 && mark.chars().all(|c| c.is_ascii_hexdigit()) => head,
        _ => name,
    };
    let code =!name.contains(' ') && (name.contains('_') || name.chars().zip(name.chars().skip(1)).any(|(a, b)| a.is_lowercase() && b.is_uppercase()));
    if !code {
        return name.to_owned();
    }
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut prev: Option<char> = None;
    for ch in name.chars() {
        let split = ch == '_' || ch == '-' || (ch.is_uppercase() && prev.is_some_and(|p| p.is_lowercase() || p.is_ascii_digit()));
        if split && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if ch != '_' && ch != '-' {
            word.push(ch);
        }
        prev = Some(ch);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
        .iter()
        .map(|w| {
            // (Two letters that aren't a word of their own are a short form: XP, HP, ID.)
            const WORDS: [&str; 22] = ["an", "as", "at", "be", "by", "do", "go", "he", "if", "in", "is", "it", "me", "my", "no", "of", "on", "or", "so", "to", "up", "we"];
            if w.chars().count() == 2 && w.chars().all(char::is_alphabetic) && !WORDS.contains(&w.to_lowercase().as_str()) {
                return w.to_uppercase();
            }
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn game_key(place: i64, name: &str) -> String {
    if place > 0 {
        format!("p{place}")
    } else if !name.is_empty() {
        format!("n{}", name.to_lowercase())
    } else {
        "-".into()
    }
}

impl Store {
    fn from_legacy(legacy: LegacyStore) -> Self {
        let mut store = Self::default();
        for (user, account) in legacy.accounts {
            store.games.entry(game_key(account.place, &account.game)).or_default().insert(user, account);
        }
        store
    }

    /// The key a place's numbers are kept under: its universe's once that is known.
    pub fn key(&self, place: i64, name: &str) -> String {
        match self.universes.get(&place) {
            Some(u) if place > 0 => format!("u{u}"),
            _ => game_key(place, name),
        }
    }

    /// Whether two places are of one game (one place, or one universe).
    pub fn same_game(&self, a: Option<i64>, b: i64) -> bool {
        let Some(a) = a.filter(|a| *a > 0) else { return false };
        a == b || matches!((self.universes.get(&a), self.universes.get(&b)), (Some(x), Some(y)) if x == y)
    }

    /// A place's universe is known: its numbers kept apart till now join the universe's (and whether it was tracked).
    fn join(&mut self, place: i64, universe: i64) {
        self.universes.insert(place, universe);
        setup::learn(place, universe);
        let (from, to) = (game_key(place, ""), format!("u{universe}"));
        if self.muted.remove(&from) {
            self.muted.insert(to.clone());
        }
        if self.hidden.remove(&from) {
            self.hidden.insert(to.clone());
        }
        let Some(old) = self.games.remove(&from) else { return };
        let into = self.games.entry(to).or_default();
        for (user, a) in old {
            let a = match into.remove(&user) {
                Some(b) => merged(a, b),
                None => a,
            };
            into.insert(user, a);
        }
    }

    /// Numbers older collectors took for stats, gone once: a game's settings switches and its own bookkeeping (on/off,
    /// a volume, "already in lobby"), which today's collector leaves out by where they sit in the game. Kept, they
    /// read as a number that never moved and stayed between 0 and 1 on every account; a number played for moves.
    /// Whether any went.
    fn tidy_old(&mut self) -> bool {
        if self.tidied >= TIDIED {
            return false;
        }
        self.tidied = TIDIED;
        let mut gone = false;
        for accounts in self.games.values_mut() {
            let still = |name: &str| {
                accounts.values().filter_map(|a| a.stats.iter().find(|s| s.name == name)).all(|s| {
                    s.kind != Kind::Text && s.points.iter().map(|p| p.1).chain([s.value]).all(|v| v == s.value && (0. ..=1.).contains(&v))
                })
            };
            let names: BTreeSet<String> = accounts.values().flat_map(|a| a.stats.iter().map(|s| s.name.clone())).filter(|n| still(n)).collect();
            if names.is_empty() {
                continue;
            }
            gone = true;
            for a in accounts.values_mut() {
                a.stats.retain(|s| !names.contains(&s.name));
            }
        }
        gone
    }

    /// Numbers kept as words ("20.72B") that their game's setup now gives a number's kind: made that number, so its
    /// tile shows at once rather than after the game sends it again. Whether any changed.
    fn numbers_from_setups(&mut self) -> bool {
        let mut setups: HashMap<i64, setup::Setup> = HashMap::new();
        let mut changed = false;
        for accounts in self.games.values_mut() {
            for a in accounts.values_mut() {
                let home = a.place;
                for s in a.stats.iter_mut().filter(|s| s.kind == Kind::Text) {
                    let Some(n) = number_in(&s.text) else { continue };
                    let place = if s.place > 0 { s.place } else { home };
                    if place <= 0 {
                        continue;
                    }
                    let setup = setups.entry(place).or_insert_with(|| setup::load(place));
                    let kind = setup.stats.iter().find(|p| p.name.trim().eq_ignore_ascii_case(s.name.trim())).and_then(|p| p.kind.as_deref()).and_then(kind_of);
                    let Some(kind) = kind.filter(|k| !matches!(k, Kind::Text | Kind::Time)) else { continue };
                    s.kind = kind;
                    s.value = n;
                    s.text.clear();
                    s.best = s.best.max(n);
                    s.start.get_or_insert(n);
                    changed = true;
                }
            }
        }
        changed
    }

    fn account_for_report(&mut self, key: &str, user: i64, place: i64, game: &str) -> &mut Account {
        let account = self.games.entry(key.to_owned()).or_default().entry(user).or_default();
        account.place = place;
        if !game.is_empty() {
            account.game = game.to_owned();
        }
        account
    }
}

/// One account's numbers from two places of a game, as one: the newer report's place and name, each number's points
/// together.
fn merged(a: Account, b: Account) -> Account {
    let (mut new, old) = if a.at >= b.at { (a, b) } else { (b, a) };
    for s in new.stats.iter_mut().filter(|s| s.place == 0) {
        s.place = new.place;
    }
    for mut s in old.stats {
        if s.place == 0 {
            s.place = old.place;
        }
        let room = new.stats.len() < MOST_STATS;
        match new.stats.iter_mut().find(|x| x.name == s.name) {
            Some(x) => {
                x.points.append(&mut s.points);
                x.points.sort_by_key(|p| p.0);
                x.points.dedup_by_key(|p| p.0);
                x.best = x.best.max(s.best);
                if x.icon == 0 {
                    x.icon = s.icon;
                    x.icon_rect = s.icon_rect;
                }
            }
            None if room => new.stats.push(s),
            None => {}
        }
    }
    if new.since == 0 {
        new.since = old.since;
    }
    for (mine, theirs) in [(&mut new.game, old.game), (&mut new.icon, old.icon), (&mut new.name, old.name)] {
        if mine.is_empty() {
            *mine = theirs;
        }
    }
    new
}

static FILE: LazyLock<PathBuf> = LazyLock::new(|| crate::data_folder::kept_or_data().join("game-stats-v2.json"));

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| {
    let mut store: Store = if FILE.exists() {
        crate::net::saved("Game stats", &FILE).unwrap_or_default()
    } else {
        Store::from_legacy(crate::net::saved("Game stats", &FILE.with_file_name("game-stats.json")).unwrap_or_default())
    };
    if store.tidy_old() {
        DIRTY.store(true, Ordering::Release);
    }
    if store.numbers_from_setups() {
        DIRTY.store(true, Ordering::Release);
    }
    for (place, universe) in &store.universes {
        setup::learn(*place, *universe);
    }
    Mutex::new(store)
});
/// Goes up each time something changes: the page redraws when it moved.
pub(crate) static VERSION: AtomicU64 = AtomicU64::new(1);
static SAVED_AT: Mutex<i64> = Mutex::new(0);
static DIRTY: AtomicBool = AtomicBool::new(false);
/// A save of the last numbers is already waited for.
static SAVE_WAITS: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);

pub fn version() -> u64 {
    VERSION.load(Ordering::Acquire)
}

/// Tracks a game again, or stops: its numbers so far stay, new ones aren't kept.
pub fn set_tracked(key: &str, on: bool) {
    {
        let mut st = STORE.hold();
        if on {
            st.muted.remove(key);
        } else {
            st.muted.insert(key.to_owned());
        }
    }
    VERSION.fetch_add(1, Ordering::AcqRel);
    save_now();
}

/// Leaves a game off the games' list, or puts it back: its numbers and tracking stay as they are.
pub fn set_hidden(key: &str, hide: bool) {
    {
        let mut st = STORE.hold();
        if hide {
            st.hidden.insert(key.to_owned());
        } else {
            st.hidden.remove(key);
        }
    }
    VERSION.fetch_add(1, Ordering::AcqRel);
    save_now();
}

/// The games (places) whose numbers are coming in now from the collector, tracked (for the online count's beat:
/// how many track each game, in the Community). A taken setup in use there is said to work, once a day.
pub fn tracking_now() -> Vec<i64> {
    static TOLD: Mutex<Option<HashMap<i64, i64>>> = Mutex::new(None);
    let now = crate::time::now_secs();
    let seen = automatic::seen();
    let st = STORE.hold();
    let mut places: Vec<i64> = seen
        .into_iter()
        .filter(|s| s.place > 0 && s.sent_at.is_some_and(|t| now - t <= 90) && !st.muted.contains(&st.key(s.place, "")))
        .map(|s| s.place)
        .collect();
    places.sort_unstable();
    places.dedup();
    drop(st);
    for &place in &places {
        let Some(id) = setup::load(place).from else { continue };
        let day = now.div_euclid(86_400);
        let mut told = TOLD.hold();
        let map = told.get_or_insert_with(HashMap::new);
        if map.get(&id) != Some(&day) {
            map.insert(id, day);
            crate::threads::run(move || {
                let _ = hub::mark(id, "works");
            });
        }
    }
    places
}

/// The time a game's rates are shown in, the same for any game and every stat on its page. The game's own words
/// first: a rate it shows ("Money/s", "$111.26B/s" on its screen, "Cash per min") gives its time. Where it shows none,
/// the smallest time the fastest rate is still 1 or more in: a game earning billions a second reads per second, one
/// earning 50 an hour per hour.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Per {
    Sec,
    Min,
    Hour,
}

/// The time the game's own words say (`words`: its stats' names and what its screens show), if any.
pub fn per_said<'a>(words: impl IntoIterator<Item = &'a str>) -> Option<Per> {
    const SEC: [&str; 7] = ["/s", "/sec", "/second", "persec", "persecond", "/giây", "/seg"];
    const MIN: [&str; 6] = ["/m", "/min", "/minute", "permin", "perminute", "/phút"];
    const HOUR: [&str; 6] = ["/h", "/hr", "/hour", "perhour", "/giờ", "/hora"];
    let (mut sec, mut min, mut hour) = (0, 0, 0);
    for w in words {
        let k: String = w.to_lowercase().chars().filter(|c| !c.is_whitespace() && !matches!(c, ')' | ']' | '!' | '.')).collect();
        if SEC.iter().any(|x| k.ends_with(x)) {
            sec += 1;
        } else if MIN.iter().any(|x| k.ends_with(x)) {
            min += 1;
        } else if HOUR.iter().any(|x| k.ends_with(x)) {
            hour += 1;
        }
    }
    // (The one it says most; a tie goes to the shorter time.)
    let most = sec.max(min).max(hour);
    (most > 0).then(|| if sec == most { Per::Sec } else if min == most { Per::Min } else { Per::Hour })
}

/// The game's time (`per_said`), else the one its fastest rate (per hour) reads best in.
pub fn per_of<'a>(words: impl IntoIterator<Item = &'a str>, fastest_per_hour: f64) -> Per {
    per_said(words).unwrap_or_else(|| {
        let r = fastest_per_hour.abs();
        if r >= 3600. {
            Per::Sec
        } else if r >= 60. {
            Per::Min
        } else {
            Per::Hour
        }
    })
}

/// The folder the numbers are kept in (the collector's log and status go beside them).
pub fn data_dir() -> PathBuf {
    FILE.parent().map(PathBuf::from).unwrap_or_default()
}

/// Reads the kept numbers (briefly: the lock is held while `f` runs).
/// A game as the numbers kept name it: the account heard from last gives its name, place and picture.
pub struct GameNow {
    pub key: String,
    pub name: String,
    pub place: i64,
    pub icon: String,
    /// The last report from any of its accounts.
    pub at: i64,
    pub accounts: Vec<(i64, Account)>,
}

/// The games kept (turned off ones left out), newest report first. `name` is "" when no report named the game.
pub fn games_now() -> Vec<GameNow> {
    let mut out: Vec<GameNow> = with(|st| {
        st.games
            .iter()
            .filter(|(key, _)| !st.muted.contains(*key))
            .filter_map(|(key, accounts)| {
                let last = accounts.values().max_by_key(|a| a.at)?;
                let name = accounts.values().filter(|a| !a.game.is_empty()).max_by_key(|a| a.at).map(|a| a.game.clone()).unwrap_or_default();
                let mut list: Vec<(i64, Account)> = accounts.iter().map(|(u, a)| (*u, a.clone())).collect();
                list.sort_by_key(|(_, a)| std::cmp::Reverse(a.at));
                Some(GameNow { key: key.clone(), name, place: last.place, icon: last.icon.clone(), at: last.at, accounts: list })
            })
            .collect()
    });
    out.sort_by_key(|g| std::cmp::Reverse(g.at));
    out
}

/// Only the games' places and names (`games_now` without copying their numbers): what Discord's autocomplete offers.
pub fn names_now() -> Vec<(i64, String)> {
    let mut out: Vec<(i64, i64, String)> = with(|st| {
        st.games
            .iter()
            .filter(|(key, _)| !st.muted.contains(*key))
            .filter_map(|(_, accounts)| {
                let last = accounts.values().max_by_key(|a| a.at)?;
                let name = accounts.values().filter(|a| !a.game.is_empty()).max_by_key(|a| a.at).map(|a| a.game.clone()).unwrap_or_default();
                Some((last.at, last.place, name))
            })
            .collect()
    });
    out.sort_by_key(|g| std::cmp::Reverse(g.0));
    out.into_iter().map(|(_, place, name)| (place, name)).collect()
}

pub fn with<R>(f: impl FnOnce(&Store) -> R) -> R {
    f(&STORE.hold())
}

/// When the next running timer (`Clock`) turns a second, if one runs: a page showing them is drawn then.
pub fn next_turn() -> Option<std::time::Instant> {
    let now = std::time::Instant::now();
    with(|s| s.games.values().flat_map(|g| g.values()).flat_map(|a| a.stats.iter()).filter_map(|st| st.clock.and_then(|c| c.next_turn(now))).min())
}

/// Starts listening, once a run. A port someone else holds is tried again every half minute.
pub fn start() {
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    // (Games kept from before a game's name was asked: named now, not only once a report comes again.)
    // (And grouped by game: places kept before their universe was asked.)
    let asked: Vec<(i64, bool)> = {
        let st = STORE.hold();
        let mut out: Vec<(i64, bool)> = st.games.values().flat_map(|accounts| accounts.values()).filter(|a| a.place > 0 && (a.game.is_empty() || !st.universes.contains_key(&a.place))).map(|a| (a.place, a.game.is_empty())).collect();
        out.sort_unstable();
        out.dedup_by_key(|p| p.0);
        out
    };
    for (place, name) in asked {
        learn_game(place, name);
    }
    shapes::start();
    let known: Vec<(i64, i64)> = STORE.hold().universes.iter().map(|(p, u)| (*p, *u)).collect();
    items::join_known(&known);
    let mut listener: Option<TcpListener> = None;
    let _ = crate::threads::keep("game-stats", move || {
        let Some(l) = listener.as_ref() else {
            match TcpListener::bind((Ipv4Addr::LOCALHOST, PORT)) {
                Ok(l) => listener = Some(l),
                Err(e) => {
                    crate::net::note_failed("Game stats", "", &format!("can't listen on 127.0.0.1:{PORT}: {e}"));
                    std::thread::sleep(Duration::from_secs(30));
                }
            }
            return true;
        };
        match l.accept() {
            Ok((stream, _)) => {
                // (A slow or broken sender costs only its own request: answered on the pool.)
                crate::threads::run(move || {
                    let _ = serve(stream);
                });
            }
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
        true
    });
}

fn serve(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut parts = first.split_whitespace();
    let (method, path) = (parts.next().unwrap_or_default().to_string(), parts.next().unwrap_or_default().to_string());
    let mut length = 0usize;
    let mut from_page = false;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            if k == "content-length" {
                length = v.trim().parse().unwrap_or(0);
            }
            // A web page in a browser sends its Origin: only a program on this PC (the game's script) may report.
            if k == "origin" {
                from_page = true;
            }
        }
    }
    let path = path.split('?').next().unwrap_or_default();
    if from_page {
        return reply(&mut stream, 403, r#"{"ok":false,"error":"not from a web page"}"#);
    }
    match (method.as_str(), path) {
        ("GET", "/" | "/stats") => reply(&mut stream, 200, &format!(r#"{{"ok":true,"app":"Bloxkeep","port":{PORT}}}"#)),
        ("POST", "/items") => {
            if length == 0 || length > MOST_ITEMS_BODY {
                return reply(&mut stream, 413, r#"{"ok":false,"error":"empty or too big"}"#);
            }
            let mut body = vec![0u8; length];
            reader.read_exact(&mut body)?;
            match serde_json::from_slice::<Value>(&body).map_err(|e| e.to_string()).and_then(|v| items::take(&v, crate::time::now_secs())) {
                Ok(()) => reply(&mut stream, 200, r#"{"ok":true}"#),
                Err(why) => reply(&mut stream, 400, &serde_json::json!({ "ok": false, "error": why }).to_string()),
            }
        }
        ("POST", "/" | "/stats") => {
            if length == 0 || length > MOST_BODY {
                return reply(&mut stream, 413, r#"{"ok":false,"error":"empty or too big"}"#);
            }
            let mut body = vec![0u8; length];
            reader.read_exact(&mut body)?;
            match serde_json::from_slice::<Value>(&body).map_err(|e| e.to_string()).and_then(|v| take(&v, crate::time::now_secs())) {
                Ok(()) => reply(&mut stream, 200, r#"{"ok":true}"#),
                Err(why) => reply(&mut stream, 400, &serde_json::json!({ "ok": false, "error": why }).to_string()),
            }
        }
        _ => reply(&mut stream, 404, r#"{"ok":false,"error":"POST /stats"}"#),
    }
}

fn reply(stream: &mut TcpStream, code: u16, body: &str) -> std::io::Result<()> {
    let word = match code {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Payload Too Large",
    };
    write!(stream, "HTTP/1.1 {code} {word}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
    stream.flush()
}

/// "12500", "1,234", "1.2K", "3.5M": its number.
/// The number words show whole ("20.72B", "1,250"), if they are one.
pub fn number_in(text: &str) -> Option<f64> {
    let t: String = text.trim().chars().filter(|c| !matches!(c, ',' | '_' | ' ' | '$')).collect();
    let (digits, times) = match t.chars().last()?.to_ascii_uppercase() {
        'K' => (&t[..t.len() - 1], 1e3),
        'M' => (&t[..t.len() - 1], 1e6),
        'B' => (&t[..t.len() - 1], 1e9),
        'T' => (&t[..t.len() - 1], 1e12),
        _ => (t.as_str(), 1.),
    };
    digits.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v * times)
}

fn kind_of(word: &str) -> Option<Kind> {
    match word.to_ascii_lowercase().as_str() {
        "currency" | "money" | "coin" | "coins" => Some(Kind::Currency),
        "progress" | "level" | "wave" => Some(Kind::Progress),
        "time" | "timer" | "countdown" => Some(Kind::Time),
        "text" | "word" => Some(Kind::Text),
        "number" => Some(Kind::Number),
        _ => None,
    }
}

/// Where a report's number is read in the game, when the collector says it.
fn path_of(raw: &Value) -> Option<&str> {
    raw.get("path").and_then(Value::as_str).map(str::trim).filter(|p| !p.is_empty() && p.len() <= 512)
}

fn clip(s: &str, n: usize) -> String {
    s.trim().chars().take(n).collect()
}

/// One report taken in at `now`.
fn take(v: &Value, now: i64) -> Result<(), String> {
    let user = match v.get("userId") {
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
    .filter(|u| *u > 0)
    .ok_or("userId is missing")?;
    let stats = v.get("stats").and_then(Value::as_object).ok_or("stats is missing")?;
    let named = v.get("game").and_then(Value::as_str).is_some_and(|g| !g.trim().is_empty());
    if let Some(place) = v.get("placeId").and_then(Value::as_i64).filter(|p| *p > 0) {
        learn_game(place, !named);
    }
    keep_models(v, v.get("placeId").and_then(Value::as_i64).unwrap_or(0));
    record(&mut STORE.hold(), user, stats, v, now);
    VERSION.fetch_add(1, Ordering::AcqRel);
    DIRTY.store(true, Ordering::Release);
    let due = {
        let mut at = SAVED_AT.hold();
        let due = now - *at >= SAVE_EVERY;
        if due {
            *at = now;
        }
        due
    };
    if due {
        save_now();
    } else if !SAVE_WAITS.swap(true, Ordering::AcqRel) {
        // (The last numbers of a run are written a minute later at the most: one wait for all the reports till then.)
        crate::threads::after(Duration::from_secs(SAVE_EVERY as u64 + 1), || {
            SAVE_WAITS.store(false, Ordering::Release);
            if DIRTY.load(Ordering::Acquire) {
                *SAVED_AT.hold() = crate::time::now_secs();
                save_now();
            }
        });
    }
    Ok(())
}

/// One report into the kept numbers.
fn record(st: &mut Store, user: i64, stats: &serde_json::Map<String, Value>, v: &Value, now: i64) {
    let place = v.get("placeId").and_then(Value::as_i64).filter(|p| *p > 0).unwrap_or(0);
    let game = v.get("game").and_then(Value::as_str).map(|g| clip(g, MOST_NAME * 2)).unwrap_or_default();
    let key = st.key(place, &game);
    let muted = st.muted.contains(&key);
    let acc = st.account_for_report(&key, user, place, &game);
    if let Some(n) = v.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()) {
        acc.name = clip(n, MOST_NAME);
    }
    // (A report after a long quiet starts a new play session: each number's gain counts from here.)
    if acc.since == 0 || now - acc.at > SESSION_GAP || now < acc.at {
        acc.since = now;
        for s in &mut acc.stats {
            s.start = None;
        }
    }
    acc.at = now;
    // (A number no report has held for GONE_AFTER was turned off or isn't a stat. A number kept with its place in the
    // game is looked for by it, so one sent under a new name is still there.)
    if !muted {
        let sent: std::collections::HashSet<String> = stats.keys().map(|n| clip(n, MOST_NAME)).collect();
        let paths: std::collections::HashSet<&str> = stats.values().filter_map(path_of).collect();
        // (A number another place of the game sent stays: the lobby doesn't send a match's wave.)
        acc.stats.retain_mut(|s| {
            let still = if !s.path.is_empty() && !paths.is_empty() { paths.contains(s.path.as_str()) } else { sent.contains(&s.name) };
            if still || s.seen == 0 {
                s.seen = now;
            }
            // (Its name now another number's: that one is it now.)
            still || (s.place > 0 && s.place != place) || (now - s.seen < GONE_AFTER && !sent.contains(&s.name))
        });
    }
    // (In a session's first minute a game's screens still show what they held before its numbers came: a money label
    // reads 2.6T for a second, then 0. The session counts from where the numbers stand after it.)
    let (since, settling) = (acc.since, now - acc.since < STEP);
    for (name, raw) in stats.iter().filter(|_| !muted) {
        let name = clip(name, MOST_NAME);
        if name.is_empty() {
            continue;
        }
        let path = path_of(raw).unwrap_or_default();
        let max = raw.as_object().and_then(|o| o.get("max")).and_then(Value::as_f64).filter(|m| m.is_finite() && *m > 0.).unwrap_or(0.);
        let (raw, said, icon) = match raw {
            Value::Object(o) => (o.get("value").cloned().unwrap_or(Value::Null), o.get("kind").and_then(Value::as_str).and_then(kind_of), o.get("icon").and_then(asset_id).map(|id| (id, o.get("iconRect").and_then(rect_of)))),
            other => (other.clone(), None, None),
        };
        let (number, text) = match &raw {
            Value::Number(n) => (n.as_f64().filter(|f| f.is_finite()), String::new()),
            Value::Bool(b) => (Some(if *b { 1. } else { 0. }), String::new()),
            Value::String(s) => (number_in(s), clip(s, MOST_TEXT)),
            _ => continue,
        };
        let kind = match (said, number) {
            (Some(Kind::Text), _) | (_, None) => Kind::Text,
            (Some(k), Some(_)) => k,
            (None, Some(_)) => acc.stat(&name).map(|s| s.kind).filter(|k| *k != Kind::Text).unwrap_or(Kind::Number),
        };
        // (By where it's read first; by name only one kept without a place in the game, or before collectors said it.)
        let found = acc
            .stats
            .iter()
            .position(|s| !path.is_empty() && s.path == path)
            .or_else(|| acc.stats.iter().position(|s| s.name == name && (s.path.is_empty() || path.is_empty() || s.path == path)));
        let i = match found {
            Some(i) => i,
            None => {
                if acc.stats.len() >= MOST_STATS {
                    continue;
                }
                acc.stats.push(Stat { name: name.clone(), ..Default::default() });
                acc.stats.len() - 1
            }
        };
        let s = &mut acc.stats[i];
        s.seen = now;
        s.name = name.clone();
        if !path.is_empty() {
            s.path = path.to_owned();
        }
        s.kind = kind;
        s.place = place;
        s.max = max;
        if let Some((icon, rect)) = icon {
            s.icon = icon;
            s.icon_rect = rect;
        }
        if kind == Kind::Text {
            // (The numbers it had stay: a player trying "text" on a number and back keeps its line.)
            s.text = text;
            s.value = 0.;
            continue;
        }
        let value = number.unwrap_or(0.);
        s.text.clear();
        s.value = value;
        if kind == Kind::Time {
            let at = std::time::Instant::now();
            s.clock = Some(s.clock.map_or_else(|| Clock::new(value, at), |c| c.heard(value, at)));
        } else {
            s.clock = None;
        }
        if settling {
            s.start = Some(value);
        } else {
            s.start.get_or_insert(value);
        }
        s.observe_recent(now, value);
        // (A number new this session takes its best from where it stands while settling; one kept from before keeps its
        // best till the minute is over.)
        let new = s.points.iter().all(|p| p.0 >= since);
        s.best = if s.points.is_empty() || (settling && new) { value } else if settling { s.best } else { s.best.max(value) };
        match s.points.last_mut() {
            // Within the minute: the minute's point becomes the latest.
            Some(last) if now - last.0 < STEP && now >= last.0 => last.1 = value,
            _ => s.points.push((now, value)),
        }
        if s.points.len() % 64 == 0 {
            thin(&mut s.points, now);
        }
    }
    // In the report's order: the collector sends the player's picks, then its strongest finds, first (the page's
    // big cards are the first numbers). One this report doesn't hold stays right after the one it followed.
    if !muted {
        let order: Vec<String> = stats.keys().map(|n| clip(n, MOST_NAME)).collect();
        let mut last = 0;
        let keys: Vec<usize> = acc
            .stats
            .iter()
            .map(|s| {
                if let Some(i) = order.iter().position(|n| *n == s.name) {
                    last = i;
                }
                last
            })
            .collect();
        let mut keyed: Vec<(usize, Stat)> = keys.into_iter().zip(std::mem::take(&mut acc.stats)).collect();
        keyed.sort_by_key(|(k, _)| *k);
        acc.stats = keyed.into_iter().map(|(_, s)| s).collect();
    }
}

/// The name and icon of the game at `place` asked of Roblox once a run, then kept with its accounts: the page names a
/// game by them once no account is in it any more (an account in it names it by what it plays).
/// Its universe too, once (a game's lobby and matches are one game on the page).
fn learn_game(place: i64, name: bool) {
    static ASKED: LazyLock<Mutex<std::collections::HashSet<i64>>> = LazyLock::new(Default::default);
    let known = STORE.hold().universes.contains_key(&place);
    if (known && !name) || !ASKED.hold().insert(place) {
        return;
    }
    crate::threads::run(move || {
        if !known {
            match crate::roblox::universe_of(place) {
                Some(universe) => {
                    STORE.hold().join(place, universe);
                    items::join(place, universe);
                    VERSION.fetch_add(1, Ordering::AcqRel);
                    save_now();
                }
                None => {
                    // (Asked again at the next report.)
                    ASKED.hold().remove(&place);
                    return;
                }
            }
        }
        if !name {
            return;
        }
        let Some((name, icon)) = crate::roblox::place_game(place) else {
            ASKED.hold().remove(&place);
            return;
        };
        {
            let mut st = STORE.hold();
            let key = st.key(place, "");
            let Some(accounts) = st.games.get_mut(&key) else { return };
            for a in accounts.values_mut().filter(|a| a.place == place) {
                a.game = name.clone();
                if let Some(icon) = &icon {
                    a.icon = icon.clone();
                }
            }
        }
        VERSION.fetch_add(1, Ordering::AcqRel);
        save_now();
    });
}

/// Older points thinned: past a day, one per ten minutes (the last of each); past 30 days, none.
fn thin(points: &mut Vec<(i64, f64)>, now: i64) {
    let mut out: Vec<(i64, f64)> = Vec::with_capacity(points.len());
    for &(t, v) in points.iter() {
        if now - t > KEPT_FOR {
            continue;
        }
        if now - t > FINE_FOR
            && let Some(last) = out.last_mut()
            && now - last.0 > FINE_FOR
            && last.0.div_euclid(OLD_STEP) == t.div_euclid(OLD_STEP)
        {
            *last = (t, v);
            continue;
        }
        out.push((t, v));
    }
    *points = out;
}

fn save_now() {
    DIRTY.store(false, Ordering::Release);
    let text = {
        let mut st = STORE.hold();
        let now = crate::time::now_secs();
        for accounts in st.games.values_mut() {
            for acc in accounts.values_mut() {
                for s in &mut acc.stats {
                    thin(&mut s.points, now);
                }
            }
            accounts.retain(|_, a| now - a.at <= KEPT_FOR);
        }
        st.games.retain(|_, accounts| !accounts.is_empty());
        serde_json::to_string(&*st)
    };
    let Ok(text) = text else { return };
    crate::threads::run(move || {
        if let Some(dir) = FILE.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        crate::net::wrote("Game stats", &FILE, crate::durable_file::write(&*FILE, text.as_bytes()));
    });
}

fn is_zero_f(n: &f64) -> bool {
    *n == 0.
}

pub(crate) fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// A Roblox image as a script names it: 123, "123", "rbxassetid://123", "http://www.roblox.com/asset/?id=123".
/// The part of a picture shown ([x, y, width, height] in its pixels), as the collector sends it.
fn rect_of(v: &Value) -> Option<[u32; 4]> {
    let a = v.as_array().filter(|a| a.len() == 4)?;
    let mut out = [0u32; 4];
    for (o, v) in out.iter_mut().zip(a) {
        let f = v.as_f64().filter(|f| f.is_finite() && (0. ..=16384.).contains(f))?;
        *o = f.round() as u32;
    }
    (out[2] > 0 && out[3] > 0).then_some(out)
}

fn asset_id(v: &Value) -> Option<i64> {
    let id = match v {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => {
            let s = s.trim();
            let tail = s.rsplit(|c: char| c == '/' || c == '=').next().unwrap_or(s);
            tail.parse().ok()
        }
        _ => None,
    };
    // (Below 0: a 3D view's model, drawn here, model_picture.rs.)
    id.filter(|i| *i != 0)
}

/// Keeps the 3D views' models a report names under "models" (by their number), for drawing when shown.
pub(crate) fn keep_models(v: &Value, place: i64) {
    for (key, model) in v.get("models").and_then(Value::as_object).into_iter().flatten() {
        if let Ok(key) = key.parse::<i64>() {
            crate::model_picture::keep(key, place, model);
        }
    }
}

fn redraw() {
    VERSION.fetch_add(1, Ordering::AcqRel);
}

/// Each stat picture's address (thumbnails' 150x150), asked once a run; None while it is asked or when Roblox has none.
static ICONS: LazyLock<Mutex<HashMap<i64, Option<String>>>> = LazyLock::new(Default::default);

/// The stats' pictures the page shows: the addresses known; the ones never asked are asked in one request (the page
/// redraws when they come). Called under `with`: it doesn't take the store.
pub fn icons(ids: &[i64]) -> HashMap<i64, String> {
    // A 3D view's model (below 0): its picture drawn here once its meshes come, signed in as the private pictures are.
    let models: Vec<i64> = ids.iter().copied().filter(|i| *i < 0 && !ICONS.hold().get(i).is_some_and(Option::is_some)).collect();
    if !models.is_empty() {
        let cookie = PICTURE_KEY.hold().clone();
        for id in models {
            if let Some(url) = crate::model_picture::url(id, cookie.as_deref(), redraw) {
                ICONS.hold().insert(id, Some(url));
            }
        }
    }
    let mut known = ICONS.hold();
    let mut ask: Vec<i64> = ids.iter().copied().filter(|i| *i > 0 && !known.contains_key(i)).collect();
    ask.sort_unstable();
    ask.dedup();
    let out = ids.iter().filter_map(|i| Some((*i, known.get(i)?.clone()?))).collect();
    if !ask.is_empty() {
        for i in &ask {
            known.insert(*i, None);
        }
        crate::threads::run(move || {
            // (Found in an earlier run: shown at once, without asking anyone again.)
            let ask = kept_icons(&ask);
            if ask.is_empty() {
                return;
            }
            match crate::roblox::asset_pictures(&ask, "150x150") {
                Ok(got) => {
                    let private: Vec<i64> = ask.iter().copied().filter(|i| !got.contains_key(i)).collect();
                    crate::roblox::keep_addresses(KEPT_PUBLIC, &got);
                    ICONS.hold().extend(got.into_iter().map(|(k, v)| (k, Some(v))));
                    VERSION.fetch_add(1, Ordering::AcqRel);
                    private_icons(&private);
                }
                // Not reached: asked again at the page's next redraw.
                Err(_) => ICONS.hold().retain(|k, v| v.is_some() || !ask.contains(k)),
            }
        });
    }
    out
}

/// How the stats' pictures are kept between runs (roblox::kept_addresses): an address that lasts (a thumbnail's, the
/// shared store's), and a signed one on Roblox's servers (a private picture's), trusted a day.
const KEPT_PUBLIC: &str = "stat-pictures";
const KEPT_SIGNED: &str = "signed-stat-pictures";
const KEPT_FILES: &str = "signed-stat-files";

/// The pictures among `ids` kept from an earlier run put with the known ones (the page redraws); the rest returned.
fn kept_icons(ids: &[i64]) -> Vec<i64> {
    let (public, rest) = crate::roblox::kept_addresses(KEPT_PUBLIC, ids);
    let (signed, rest) = crate::roblox::kept_addresses(KEPT_SIGNED, &rest);
    if !public.is_empty() || !signed.is_empty() {
        ICONS.hold().extend(public.into_iter().chain(signed).map(|(k, v)| (k, Some(v))));
        VERSION.fetch_add(1, Ordering::AcqRel);
    }
    rest
}

/// The pictures' own files (Roblox's original, not a thumbnail), by asset: what a part of a sheet is cut from.
static FULL: LazyLock<Mutex<HashMap<i64, Option<String>>>> = LazyLock::new(Default::default);

/// Each (picture, part shown) to an address to draw. A whole picture as `icons` gives it. A part of a sheet of many
/// (`rect`: x, y, width, height in the picture's own pixels) from the picture's own file, cut by the picture loader
/// ("#crop=x,y,w,h"): a thumbnail is the sheet made smaller, and its pixels aren't the game's. Asks for the files not
/// known yet (signed in, as the game's private pictures are asked for); nothing for those until they come.
pub fn icon_urls(wanted: &[(i64, Option<[u32; 4]>)]) -> HashMap<(i64, Option<[u32; 4]>), String> {
    let whole: Vec<i64> = wanted.iter().filter(|(_, r)| r.is_none()).map(|(i, _)| *i).collect();
    let mut out: HashMap<(i64, Option<[u32; 4]>), String> = icons(&whole).into_iter().map(|(i, u)| ((i, None), u)).collect();
    let mut ask = Vec::new();
    {
        let mut full = FULL.hold();
        for (id, rect) in wanted.iter().filter(|(i, r)| *i > 0 && r.is_some()) {
            let [x, y, w, h] = rect.unwrap();
            match full.get(id) {
                Some(Some(url)) => {
                    out.insert((*id, *rect), format!("{url}#crop={x},{y},{w},{h}"));
                }
                Some(None) => {}
                None => {
                    full.insert(*id, None);
                    ask.push(*id);
                }
            }
        }
    }
    if !ask.is_empty() {
        crate::threads::run(move || full_pictures(&ask));
    }
    out
}

/// Asks Roblox for these pictures' own files, as the account the game's private pictures are asked as, from a place
/// where they were seen. Without that account signed in, asked again a minute on (at a draw then); one Roblox didn't
/// give isn't asked again this run.
fn full_pictures(ids: &[i64]) {
    let later = |ids: &[i64]| {
        std::thread::sleep(Duration::from_secs(60));
        FULL.hold().retain(|k, v| v.is_some() || !ids.contains(k));
    };
    let (kept, ids) = crate::roblox::kept_addresses(KEPT_FILES, ids);
    if !kept.is_empty() {
        FULL.hold().extend(kept.into_iter().map(|(k, v)| (k, Some(v))));
        VERSION.fetch_add(1, Ordering::AcqRel);
    }
    if ids.is_empty() {
        return;
    }
    let ids = &ids[..];
    let Some(cookie) = PICTURE_KEY.hold().clone() else { return later(ids) };
    if !matches!(crate::roblox::still_signed_in(&cookie), Ok(true)) {
        return later(ids);
    }
    let mut by_place: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    with(|st| {
        for a in st.games.values().flat_map(BTreeMap::values).filter(|a| a.place > 0) {
            for s in a.stats.iter().filter(|s| ids.contains(&s.icon)) {
                by_place.entry(a.place).or_default().insert(s.icon);
            }
        }
    });
    let mut found = 0;
    for (place, wanted) in by_place {
        let wanted: Vec<i64> = wanted.into_iter().filter(|i| !FULL.hold().get(i).is_some_and(Option::is_some)).collect();
        if wanted.is_empty() {
            continue;
        }
        match crate::roblox::private_pictures(&cookie, place, &wanted) {
            Ok(got) => {
                found += got.len();
                crate::roblox::keep_addresses(KEPT_FILES, &got);
                FULL.hold().extend(got.into_iter().map(|(k, v)| (k, Some(v))));
            }
            Err(why) => crate::hooks::note(&format!("Game stats pictures: place {place}'s picture files not given ({why})."))
        }
    }
    crate::hooks::note(&format!("Game stats pictures: {found} of {} picture files given (for parts of sheets).", ids.len()));
    if found > 0 {
        VERSION.fetch_add(1, Ordering::AcqRel);
    }
    sign_in_after_asks(cookie);
}

/// The icons of these assets looked up at Roblox now when not known yet (waits: off the core's thread), kept for `icons`.
pub fn fetch_icons(ids: &[i64]) {
    let mut ask: Vec<i64> = {
        let known = ICONS.hold();
        ids.iter().copied().filter(|i| *i > 0 && !known.get(i).is_some_and(Option::is_some)).collect()
    };
    ask.sort_unstable();
    ask.dedup();
    let ask = kept_icons(&ask);
    if ask.is_empty() {
        return;
    }
    if let Ok(got) = crate::roblox::asset_pictures(&ask, "150x150") {
        let private: Vec<i64> = ask.iter().copied().filter(|i| !got.contains_key(i)).collect();
        crate::roblox::keep_addresses(KEPT_PUBLIC, &got);
        ICONS.hold().extend(got.into_iter().map(|(k, v)| (k, Some(v))));
        VERSION.fetch_add(1, Ordering::AcqRel);
        private_icons(&private);
    }
}

/// The signed-in account's cookie, for the pictures a game keeps private (`picture_key`).
static PICTURE_KEY: LazyLock<Mutex<Option<String>>> = LazyLock::new(Default::default);

/// Private pictures met before there was an account to ask them as (`picture_key` asks them when one comes).
static PRIVATE_WAITING: LazyLock<Mutex<BTreeSet<i64>>> = LazyLock::new(Default::default);

/// When private pictures were last asked again (`retry_private`).
static PRIVATE_TRIED: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// Private pictures an ask couldn't reach Roblox for, asked again a minute after the last try (called each second
/// while Game stats is open).
pub fn retry_private() {
    if PICTURE_KEY.hold().is_none() || PRIVATE_WAITING.hold().is_empty() {
        return;
    }
    {
        let mut tried = PRIVATE_TRIED.hold();
        if tried.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            return;
        }
        *tried = Some(std::time::Instant::now());
    }
    let waiting: Vec<i64> = std::mem::take(&mut *PRIVATE_WAITING.hold()).into_iter().collect();
    crate::threads::run(move || private_icons(&waiting));
}

/// No account to read private pictures as yet (the app asks the core for one: `picture_key`).
pub fn wants_picture_key() -> bool {
    PICTURE_KEY.hold().is_none()
}

/// The account the app reads private stat pictures as (the one signed in to the Roblox tabs). The pictures met before
/// it came are asked now.
pub fn picture_key(cookie: &str) {
    {
        let mut key = PICTURE_KEY.hold();
        if key.as_deref() == Some(cookie) || cookie.is_empty() {
            return;
        }
        *key = Some(cookie.to_string());
    }
    // (The 3D views' models waiting for it are drawn at the page's next look.)
    redraw();
    let waiting: Vec<i64> = std::mem::take(&mut *PRIVATE_WAITING.hold()).into_iter().collect();
    if !waiting.is_empty() {
        crate::threads::run(move || private_icons(&waiting));
    }
}

/// Pictures the thumbnails answer only with Roblox's grey stand-in (the game made them private): asked the way
/// Roblox's client asks while it plays that game (roblox::private_pictures), with the place each was seen in.
fn private_icons(ids: &[i64]) {
    if ids.is_empty() {
        return;
    }
    // (First the ones the bot keeps for everyone: no sign-in needed, and no ask of Roblox.)
    let unknown: Vec<i64> = ids.iter().copied().filter(|i| !ICONS.hold().get(i).is_some_and(Option::is_some)).collect();
    let shared = shared_pics::kept_assets(&unknown);
    if !shared.is_empty() {
        let n = shared.len();
        crate::roblox::keep_addresses(KEPT_PUBLIC, &shared);
        ICONS.hold().extend(shared.into_iter().map(|(k, v)| (k, Some(v))));
        VERSION.fetch_add(1, Ordering::AcqRel);
        crate::hooks::note(&format!("Game stats pictures: {n} private pictures from the shared store."));
    }
    let ids: Vec<i64> = ids.iter().copied().filter(|i| !ICONS.hold().get(i).is_some_and(Option::is_some)).collect();
    if ids.is_empty() {
        return;
    }
    let ids = &ids[..];
    let Some(cookie) = PICTURE_KEY.hold().clone() else {
        PRIVATE_WAITING.hold().extend(ids);
        return;
    };
    // The sign-in is checked before each ask, and its life after the ask is followed (sign_in_after_asks): an
    // account Roblox signed out isn't asked with again; its key is let go, and the next account the vault has is taken.
    let before = crate::roblox::still_signed_in(&cookie);
    crate::hooks::note(&format!("Game stats pictures: the account they are asked as, before the ask: {}.", life_words(&before)));
    if matches!(before, Ok(false)) {
        let mut key = PICTURE_KEY.hold();
        if key.as_deref() == Some(cookie.as_str()) {
            *key = None;
        }
        PRIVATE_WAITING.hold().extend(ids);
        return;
    }
    let mut by_place: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    // (A stat's picture where the stat was read; a kept thing's where its bag was.)
    let in_bags = items::games_with_pictures(ids);
    with(|st| {
        for a in st.games.values().flat_map(BTreeMap::values).filter(|a| a.place > 0) {
            for s in a.stats.iter().filter(|s| ids.contains(&s.icon)) {
                by_place.entry(a.place).or_default().insert(s.icon);
            }
        }
        for (key, got) in &in_bags {
            if let Some(place) = st.games.get(key).and_then(|accs| accs.values().map(|a| a.place).find(|p| *p > 0)) {
                by_place.entry(place).or_default().extend(got);
            }
        }
    });
    let mut found = 0;
    let (asked, places) = (ids.len(), by_place.len());
    for (place, wanted) in by_place {
        let wanted: Vec<i64> = wanted.into_iter().filter(|i| !ICONS.hold().get(i).is_some_and(Option::is_some)).collect();
        if wanted.is_empty() {
            continue;
        }
        match crate::roblox::private_pictures(&cookie, place, &wanted) {
            Ok(got) => {
                found += got.len();
                crate::roblox::keep_addresses(KEPT_SIGNED, &got);
                let given: Vec<(i64, String)> = got.iter().map(|(k, v)| (*k, v.clone())).collect();
                crate::threads::run(move || shared_pics::give_assets(&given));
                if got.len() < wanted.len() {
                    crate::hooks::note(&format!("Game stats pictures: place {place} gave {} of {} private pictures.", got.len(), wanted.len()));
                }
                ICONS.hold().extend(got.into_iter().map(|(k, v)| (k, Some(v))));
            }
            Err(why) => {
                // (Asked again a minute on: a network that dropped for a moment left them unasked for the run.)
                PRIVATE_WAITING.hold().extend(&wanted);
                crate::hooks::note(&format!("Game stats pictures: place {place}'s private pictures not given ({why})."));
            }
        }
    }
    crate::hooks::note(&format!("Game stats pictures: {asked} private pictures asked, {found} given ({places} places)."));
    if found > 0 {
        VERSION.fetch_add(1, Ordering::AcqRel);
    }
    sign_in_after_asks(cookie);
}

fn life_words(r: &Result<bool, String>) -> String {
    match r {
        Ok(true) => "signed in".into(),
        Ok(false) => "signed out by Roblox (401)".into(),
        Err(why) => format!("not known ({why})"),
    }
}

/// The asking account's sign-in 1, 3 and 10 minutes after its asks, said in error.log: whether asking signs it out.
/// One watch at a time per sign-in.
fn sign_in_after_asks(cookie: String) {
    static WATCHED: LazyLock<Mutex<BTreeSet<u64>>> = LazyLock::new(Default::default);
    let tag = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        cookie.hash(&mut h);
        h.finish()
    };
    if !WATCHED.hold().insert(tag) {
        return;
    }
    crate::threads::run(move || {
        let mut said = Vec::new();
        for (wait, label) in [(60, "1 min"), (120, "3 min"), (420, "10 min")] {
            std::thread::sleep(Duration::from_secs(wait));
            let now = crate::roblox::still_signed_in(&cookie);
            said.push(format!("{label}: {}", life_words(&now)));
            crate::hooks::note(&format!("Game stats pictures: the asking account's sign-in after the ask, {}.", said.join(", ")));
            if matches!(now, Ok(false)) {
                break;
            }
        }
        WATCHED.hold().remove(&tag);
    });
}

/// Made-up numbers for the screenshots and the checks: two days of farming for the accounts given (user id, name).
#[cfg(any(feature = "shot", feature = "core"))]
pub fn seed_demo(users: &[(i64, String)], place: i64) {
    let now = crate::time::now_secs();
    let mut st = STORE.hold();
    if !st.games.is_empty() {
        return;
    }
    for (k, (user, name)) in users.iter().enumerate() {
        let k = k as f64;
        let mut acc = Account { name: name.clone(), place, game: String::new(), icon: String::new(), at: now - (k as i64 % 3) * 20, stats: Vec::new(), since: now - 5400 - k as i64 * 600 };
        let mut gems = Stat { name: "Gems".into(), kind: Kind::Currency, icon: 6031075938, ..Default::default() };
        let mut pearl = Stat { name: "Summer Pearl".into(), kind: Kind::Currency, icon: 3926305904, ..Default::default() };
        let mut rerolls = Stat { name: "Trait Reroll".into(), kind: Kind::Currency, ..Default::default() };
        let mut wave = Stat { name: "Wave".into(), kind: Kind::Progress, ..Default::default() };
        let mut quest = Stat { name: "Forest Eggs".into(), kind: Kind::Progress, max: 20., ..Default::default() };
        let mut night = Stat { name: "Night Timer".into(), kind: Kind::Time, ..Default::default() };
        let rate = 900. + 260. * k;
        let mut t = now - 2 * 86_400;
        let mut g = 4_000. + 3_100. * k;
        while t <= now {
            let hour = (t / 3600) as f64;
            g += rate / 60. * (1. + 0.6 * (hour * 0.7 + k).sin()).max(0.);
            if (t / 60) % 900 == 0 {
                g -= 2_500.;
            }
            gems.points.push((t, g.round()));
            pearl.points.push((t, ((t - now + 2 * 86_400) as f64 / 3600. * (14. + k * 3.)).round()));
            rerolls.points.push((t, (12. + k * 4. + ((t - now + 2 * 86_400) as f64 / 7200.).floor()).round()));
            wave.points.push((t, (((t / 60) % 45) as f64 + k * 3.).min(50.)));
            quest.points.push((t, (((t - now + 2 * 86_400) / 5400) as f64 + k * 2.).min(20.)));
            night.points.push((t, (600 - (t + k as i64 * 37) % 600) as f64));
            t += STEP;
        }
        for s in [&mut gems, &mut pearl, &mut rerolls, &mut wave, &mut quest, &mut night] {
            thin(&mut s.points, now);
            s.value = s.points.last().map(|p| p.1).unwrap_or(0.);
            s.best = s.points.iter().map(|p| p.1).fold(0., f64::max);
            // (Where this play session started: its value an hour and a half ago.)
            s.start = s.points.iter().rev().find(|p| p.0 <= acc.since).map(|p| p.1);
        }
        let map = Stat { name: "Map".into(), kind: Kind::Text, text: ["Namek", "Shibuya", "Marine Ford", "Spirit Society"][k as usize % 4].into(), ..Default::default() };
        acc.stats = vec![gems, quest, night, pearl, rerolls, wave, map];
        st.games.entry(game_key(place, "")).or_default().insert(*user, acc);
    }
    VERSION.fetch_add(1, Ordering::AcqRel);
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_span_starts_from_each_accounts_own_first_number() {
        use super::{setup::Agg, span_start, Kind, Stat};
        let st = |pts: &[(i64, f64)], value: f64| Stat { kind: Kind::Currency, value, points: pts.to_vec(), ..Default::default() };
        let early = st(&[(50, 10.), (150, 12.)], 12.); // read before the span starts (at 100)
        let late = st(&[(160, 28.9), (190, 29.)], 29.); // first read inside the span
        let before = st(&[(20, 4.)], 4.); // not read since before the span (not played)
        let none = st(&[], 3.); // a number now but nothing kept
        let zero = st(&[(110, 0.)], 0.); // in another place, reading 0
        let word = Stat { kind: Kind::Text, value: 9., points: vec![(10, 9.)], ..Default::default() };
        let c = Kind::Currency;
        // One account.
        assert_eq!(span_start([&early], 100, Agg::Auto, c), Some(10.));
        assert_eq!(span_start([&late], 100, Agg::Auto, c), Some(28.9));
        // An account read late adds its own start, not a jump from nothing.
        assert_eq!(span_start([&early, &late], 100, Agg::Sum, c), Some(38.9));
        assert_eq!(span_start([&late, &zero, &zero], 100, Agg::Auto, c), Some(28.9));
        // Not read in the span: it starts where it is (no change); nothing kept: its number now.
        assert_eq!(span_start([&before], 100, Agg::Sum, c), Some(4.));
        assert_eq!(span_start([&none], 100, Agg::Sum, c), Some(3.));
        // Average, highest, lowest over the same accounts.
        assert_eq!(span_start([&early, &late], 100, Agg::Avg, c), Some(19.45));
        assert_eq!(span_start([&early, &late], 100, Agg::Max, c), Some(28.9));
        assert_eq!(span_start([&early, &late], 100, Agg::Min, c), Some(10.));
        // A word isn't counted; no accounts, no start.
        assert_eq!(span_start([&early, &word], 100, Agg::Sum, c), Some(10.));
        assert_eq!(span_start([], 100, Agg::Sum, c), None);
        assert_eq!(span_start([&early], 100, Agg::Each, c), None);
    }

    #[test]
    fn a_stat_read_late_in_a_span_starts_at_its_first_number() {
        let s = super::Stat { points: vec![(100, 5.0), (200, 7.0)], ..Default::default() };
        assert_eq!(s.start_in(150), Some(5.0));
        assert_eq!(s.start_in(50), Some(5.0));
        assert_eq!(s.start_in(300), Some(7.0));
        assert_eq!(super::Stat::default().start_in(50), None);
    }

    use super::*;

    /// A game's timer running down a second a second, read every 1.3 s (the collector's pace): shown between reports,
    /// it turns one second at a time, never stands for two reports nor skips, and stays within a second of the game's.
    #[test]
    fn timer_runs_between_reports() {
        for phase in [0.0, 0.3, 0.55, 0.9] {
            for pace in [1.15, 1.3, 1.45] {
                let t0 = std::time::Instant::now();
                let at = |t: f64| t0 + std::time::Duration::from_secs_f64(t);
                let game = |t: f64| (300. - (t + phase).floor()).max(0.);
                let mut clock: Option<Clock> = None;
                let mut next_report = 0.0;
                let mut last_shown: Option<f64> = None;
                let mut last_change = 0.0;
                let mut t = 0.0;
                while t < 60. {
                    if t >= next_report {
                        let v = game(t);
                        clock = Some(clock.map_or_else(|| Clock::new(v, at(t)), |c| c.heard(v, at(t))));
                        next_report += pace;
                    }
                    let shown = clock.unwrap().at(at(t));
                    if t > 4. {
                        assert!((shown - game(t)).abs() <= 1., "phase {phase} pace {pace} t {t}: shown {shown}, game {}", game(t));
                        if let Some(l) = last_shown {
                            assert!(l - shown == 0. || l - shown == 1., "phase {phase} pace {pace} t {t}: {l} to {shown}");
                            if l != shown {
                                assert!(t - last_change > 0.6 || last_change == 0.0, "phase {phase} pace {pace} t {t}: turned {:.2} s after the last", t - last_change);
                                assert!(t - last_change < 1.4 || last_change == 0.0, "phase {phase} pace {pace} t {t}: stood {:.2} s", t - last_change);
                                last_change = t;
                            }
                        }
                        last_shown = Some(shown);
                    }
                    t += 0.01;
                }
            }
        }
    }

    fn stat(name: &str, place: i64, points: &[(i64, f64)]) -> Stat {
        Stat { name: name.into(), place, value: points.last().map(|p| p.1).unwrap_or(0.), points: points.to_vec(), ..Default::default() }
    }

    #[test]
    fn a_games_lobby_and_matches_are_one_game() {
        // The lobby (1) and a match (2) of universe 9, kept apart before the universe was known.
        let mut st = Store::default();
        st.games.entry("p1".into()).or_default().insert(7, Account { place: 1, game: "TD".into(), at: 100, stats: vec![stat("Gems", 0, &[(50, 10.), (100, 20.)])], ..Default::default() });
        st.games.entry("p2".into()).or_default().insert(7, Account { place: 2, at: 200, stats: vec![stat("Gems", 2, &[(150, 25.), (200, 30.)]), stat("Wave", 2, &[(200, 12.)])], ..Default::default() });
        st.muted.insert("p1".into());
        st.join(1, 9);
        st.join(2, 9);
        assert_eq!(st.games.keys().collect::<Vec<_>>(), ["u9"]);
        assert!(st.muted.contains("u9") && !st.muted.contains("p1"));
        let a = &st.games["u9"][&7];
        assert_eq!((a.place, a.at, a.game.as_str()), (2, 200, "TD"));
        let gems = a.stat("Gems").unwrap();
        assert_eq!(gems.points, [(50, 10.), (100, 20.), (150, 25.), (200, 30.)]);
        assert_eq!(st.key(1, ""), "u9");
        assert!(st.same_game(Some(1), 2) && !st.same_game(Some(3), 2) && !st.same_game(None, 2));
    }

    #[test]
    fn a_session_counts_each_numbers_gain() {
        let mut st = Store::default();
        let send = |st: &mut Store, stats: Value, at: i64| {
            let v = serde_json::json!({"userId": 7, "placeId": 1, "game": "G", "stats": stats});
            record(st, 7, v["stats"].as_object().unwrap(), &v, at);
        };
        send(&mut st, serde_json::json!({"Money": 100, "Night Timer": {"value": 200, "kind": "time"}}), 1000);
        send(&mut st, serde_json::json!({"Money": 160, "Night Timer": {"value": 140, "kind": "time"}, "Eggs": 3}), 1060);
        send(&mut st, serde_json::json!({"Money": 150, "Night Timer": {"value": 80, "kind": "time"}, "Eggs": 5}), 1120);
        let a = &st.games["p1"][&7];
        assert_eq!(a.since, 1000);
        assert_eq!(a.stat("Money").unwrap().session_gain(), Some(50.));
        assert_eq!(a.stat("Eggs").unwrap().session_gain(), Some(2.));
        assert_eq!(a.stat("Night Timer").unwrap().session_gain(), None);
        // (Back after an hour: a new session.)
        send(&mut st, serde_json::json!({"Money": 170, "Eggs": 5}), 1120 + 3600);
        let a = &st.games["p1"][&7];
        assert_eq!((a.since, a.stat("Money").unwrap().session_gain()), (4720, None));
    }

    #[test]
    fn a_renamed_number_keeps_its_history() {
        let mut st = Store::default();
        let send = |st: &mut Store, stats: Value, at: i64| {
            let v = serde_json::json!({"userId": 7, "placeId": 1, "game": "G", "stats": stats});
            record(st, 7, v["stats"].as_object().unwrap(), &v, at);
        };
        // Kept before collectors said where a number is read (no path), then a collector that says it.
        send(&mut st, serde_json::json!({"Beli": 100}), 1000);
        send(&mut st, serde_json::json!({"Beli": {"value": 150, "path": "Player/Data/Beli"}}), 1060);
        assert_eq!(st.games["p1"][&7].stat("Beli").unwrap().path, "Player/Data/Beli");
        // The player names it Money: the same number, its line and session go on.
        send(&mut st, serde_json::json!({"Money": {"value": 210, "path": "Player/Data/Beli"}}), 1120);
        let a = &st.games["p1"][&7];
        assert!(a.stat("Beli").is_none());
        let money = a.stat("Money").unwrap();
        assert_eq!(money.points.iter().map(|p| p.1).collect::<Vec<_>>(), [100., 150., 210.]);
        assert_eq!(money.session_gain(), Some(110.));
        // A name taken over by another number doesn't take the old one's history.
        send(&mut st, serde_json::json!({"Money": {"value": 5, "path": "Player/Data/Gems"}}), 1180);
        let a = &st.games["p1"][&7];
        assert_eq!(a.stats.len(), 1);
        assert_eq!(a.stat("Money").unwrap().points, vec![(1180, 5.)]);
    }

    #[test]
    fn turning_a_number_to_text_and_back_keeps_its_line() {
        let mut st = Store::default();
        let send = |st: &mut Store, value: Value, at: i64| {
            let v = serde_json::json!({"userId": 7, "placeId": 1, "game": "G", "stats": {"Level": value}});
            record(st, 7, v["stats"].as_object().unwrap(), &v, at);
        };
        send(&mut st, serde_json::json!({"value": 10, "path": "Player/Level"}), 1000);
        send(&mut st, serde_json::json!({"value": "10", "kind": "text", "path": "Player/Level"}), 1060);
        assert_eq!(st.games["p1"][&7].stat("Level").unwrap().kind, Kind::Text);
        send(&mut st, serde_json::json!({"value": 12, "path": "Player/Level"}), 1120);
        let level = st.games["p1"][&7].stat("Level").unwrap().clone();
        assert_eq!(level.points.iter().map(|p| p.1).collect::<Vec<_>>(), [10., 12.]);
    }

    #[test]
    fn a_bar_keeps_its_goal_and_a_timer_is_a_time() {
        let mut st = Store::default();
        let v = serde_json::json!({"userId": 7, "placeId": 1, "game": "Eggs", "stats": {
            "Forest Eggs": {"value": 3, "kind": "progress", "max": 20},
            "Night Timer": {"value": 229, "kind": "time"},
            "Money": {"value": 5, "kind": "currency"}
        }});
        record(&mut st, 7, v["stats"].as_object().unwrap(), &v, 1000);
        let a = &st.games["p1"][&7];
        let quest = a.stat("Forest Eggs").unwrap();
        assert_eq!((quest.kind, quest.value, quest.max), (Kind::Progress, 3., 20.));
        let night = a.stat("Night Timer").unwrap();
        assert_eq!((night.kind, night.value, night.max), (Kind::Time, 229., 0.));
        assert_eq!(a.stat("Money").unwrap().max, 0.);
    }

    #[test]
    fn a_report_from_the_lobby_keeps_the_matchs_numbers() {
        let mut st = Store::default();
        st.universes.insert(1, 9);
        st.universes.insert(2, 9);
        let mut send = |place: i64, stats: Value, at: i64| {
            let v = serde_json::json!({"userId": 7, "placeId": place, "game": "TD", "stats": stats});
            record(&mut st, 7, v["stats"].as_object().unwrap(), &v, at);
        };
        send(2, serde_json::json!({"Gems": 30, "Wave": 12}), 1000);
        send(1, serde_json::json!({"Gems": 31}), 1060);
        // (A number the same place stops sending goes, once no report has held it for GONE_AFTER.)
        send(2, serde_json::json!({"Gems": 32}), 1120);
        send(2, serde_json::json!({"Gems": 33}), 1000 + GONE_AFTER);
        let a = &st.games["u9"][&7];
        assert_eq!(a.place, 2);
        assert!(a.stat("Wave").is_none());
        // (Missing from a report for less than GONE_AFTER, it stays.)
        let mut st3 = Store::default();
        st3.universes.insert(2, 9);
        for (stats, at) in [(serde_json::json!({"Gems": 30, "Wave": 12}), 1000), (serde_json::json!({"Gems": 31}), 1120)] {
            let v = serde_json::json!({"userId": 7, "placeId": 2, "game": "TD", "stats": stats});
            record(&mut st3, 7, v["stats"].as_object().unwrap(), &v, at);
        }
        assert!(st3.games["u9"][&7].stat("Wave").is_some());
        let mut st2 = Store::default();
        st2.universes.insert(1, 9);
        st2.universes.insert(2, 9);
        for (place, stats, at) in [(2, serde_json::json!({"Gems": 30, "Wave": 12}), 1000), (1, serde_json::json!({"Gems": 31}), 1060)] {
            let v = serde_json::json!({"userId": 7, "placeId": place, "game": "TD", "stats": stats});
            record(&mut st2, 7, v["stats"].as_object().unwrap(), &v, at);
        }
        let a = &st2.games["u9"][&7];
        assert_eq!((a.place, a.stat("Wave").map(|s| s.value)), (1, Some(12.)));
    }

    /// A stat whose picture is one part of a sheet (Tap Simulator's Rebirths icon among the HUD's pictures) keeps the
    /// part; a broken part is no part.
    #[test]
    fn a_stats_picture_cut_from_a_sheet_keeps_its_part() {
        let mut st = Store::default();
        let v = serde_json::json!({"userId": 7, "placeId": 5, "game": "Taps", "stats": {
            "Rebirths": {"value": 68.4e9, "icon": 123637606615997i64, "iconRect": [166.0, 230.0, 140.0, 140.0]},
            "Gems": {"value": 5, "icon": 55},
            "Wins": {"value": 3, "icon": 66, "iconRect": [1.0, 2.0, 0.0, 9.0]}
        }});
        record(&mut st, 7, v["stats"].as_object().unwrap(), &v, 1000);
        let a = &st.games["p5"][&7];
        assert_eq!(a.stat("Rebirths").map(|s| (s.icon, s.icon_rect)), Some((123637606615997, Some([166, 230, 140, 140]))));
        assert_eq!(a.stat("Gems").and_then(|s| s.icon_rect), None);
        assert_eq!(a.stat("Wins").and_then(|s| s.icon_rect), None);
    }

    #[test]
    fn a_report_missing_a_number_for_a_moment_keeps_it_in_its_place() {
        let mut st = Store::default();
        let send = |st: &mut Store, stats: Value, at: i64| {
            let v = serde_json::json!({"userId": 7, "placeId": 5, "game": "Eggs", "stats": stats});
            record(st, 7, v["stats"].as_object().unwrap(), &v, at);
        };
        let names = |st: &Store| st.games["p5"][&7].stats.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        send(&mut st, serde_json::json!({"Money": 10, "Eggs": 6, "Kills": 20}), 1000);
        let first = names(&st);
        send(&mut st, serde_json::json!({"Money": 11, "Kills": 21}), 1001);
        send(&mut st, serde_json::json!({"Money": 12}), 1002);
        assert_eq!(names(&st), first);
        let a = &st.games["p5"][&7];
        assert_eq!((a.stat("Eggs").map(|s| s.value), a.stat("Kills").map(|s| s.value)), (Some(6.), Some(21.)));
    }

    #[test]
    fn the_games_own_time_first() {
        assert_eq!(per_of(["Money", "Money/s", "Speed"], 10.), Per::Sec);
        assert_eq!(per_of(["Money", "$111.26B/s"], 10.), Per::Sec);
        assert_eq!(per_of(["Cash", "Cash Per Min"], 1e12), Per::Min);
        assert_eq!(per_of(["Coins", "Income (+5 / sec)"], 1.), Per::Sec);
        assert_eq!(per_of(["XP", "+120/h", "+40/h", "+2/s"], 1e9), Per::Hour);
    }

    #[test]
    fn else_the_time_its_rate_reads_in() {
        assert_eq!(per_of(["Money", "Speed"], 2.8e15), Per::Sec);
        assert_eq!(per_of(["Gems"], 900.), Per::Min);
        assert_eq!(per_of(["Wins/stage", "1/5"], 50.), Per::Hour);
    }

    #[test]
    fn migrates_the_account_and_keeps_two_places_separate() {
        let mut store = Store::from_legacy(LegacyStore {
            accounts: BTreeMap::from([(12, Account {
                place: 10,
                stats: vec![Stat { name: "Money".into(), value: 8., ..Default::default() }],
                ..Default::default()
            })]),
        });
        let second = store.account_for_report(&game_key(20, "Other game"), 12, 20, "Other game");
        assert!(second.stat("Money").is_none());
        second.stats.push(Stat { name: "Money".into(), value: 3., ..Default::default() });
        let unattributed = store.account_for_report(&game_key(0, ""), 12, 0, "");
        assert!(unattributed.stats.is_empty());
        assert_eq!(store.games["p10"][&12].stat("Money").unwrap().value, 8.);
        assert_eq!(store.games["p20"][&12].stat("Money").unwrap().value, 3.);
        let roundtrip: Store = serde_json::from_str(&serde_json::to_string(&store).unwrap()).unwrap();
        assert_eq!(roundtrip.games.len(), 3);
    }

    #[test]
    fn numbers_in_words() {
        assert_eq!(number_in("12500"), Some(12500.));
        assert_eq!(number_in("1,234"), Some(1234.));
        assert_eq!(number_in("1.2K"), Some(1200.));
        assert_eq!(number_in("3.5m"), Some(3_500_000.));
        assert_eq!(number_in("Namek"), None);
    }

    #[test]
    fn spending_is_not_a_loss() {
        let stat = Stat { name: "Money".into(), path: String::new(), kind: Kind::Currency, value: 22.4, text: String::new(), best: 26.6, icon: 0, icon_rect: None, place: 0, start: None, max: 0., points: vec![(0, 26.0), (600, 26.6), (1200, 22.3), (1800, 22.4), (3600, 23.0)], recent: VecDeque::new(), seen: 0, clock: None };
        let (up, down) = stat.flows(0, 3600).unwrap();
        assert!((up - 1.3).abs() < 1e-9 && (down - 4.3).abs() < 1e-9, "{up} {down}");
        assert_eq!(stat.flows(4000, 5000), None);
        // Read every minute: earned 1.0 an hour, 30.0 spent halfway; the rate is what was earned (less the minute
        // the spending hides).
        let mut points = Vec::new();
        for m in 0..=60 {
            points.push((m * 60, 100. + m as f64 / 60. - if m >= 30 { 30. } else { 0. }));
        }
        let stat = Stat { points, ..stat };
        assert!((stat.per_hour(3600).unwrap() - 1.0).abs() < 0.03, "{:?}", stat.per_hour(3600));
    }

    #[test]
    fn rounded_money_after_a_gap() {
        // 111 a second, shown in steps of 100 000 (a step every 900 s); read each minute, with no numbers for 70
        // minutes before the last hour ended. The steps' moments give the rate; the gap's step doesn't.
        let shown = |t: i64| ((1e9 + 111. * t as f64) / 1e5).floor() * 1e5;
        let mut points: Vec<(i64, f64)> = (0..=3000).step_by(60).map(|t| (t, shown(t))).collect();
        points.extend((7200..=10_800).step_by(60).map(|t| (t, shown(t))));
        let stat = Stat { name: "Money".into(), path: String::new(), kind: Kind::Currency, value: 0., text: String::new(), best: 0., icon: 0, icon_rect: None, place: 0, start: None, max: 0., points, recent: VecDeque::new(), seen: 0, clock: None };
        let per_sec = stat.per_hour(10_800).unwrap() / 3600.;
        assert!((per_sec - 111.).abs() < 10., "{per_sec}");
    }

    #[test]
    fn thinning_keeps_recent_minutes() {
        let now = 10 * 86_400;
        let mut p: Vec<(i64, f64)> = (0..(3 * 86_400 / 60)).map(|i| (now - 3 * 86_400 + i * 60, i as f64)).collect();
        thin(&mut p, now);
        let recent = p.iter().filter(|x| now - x.0 <= FINE_FOR).count();
        let old = p.iter().filter(|x| now - x.0 > FINE_FOR).count();
        assert!(recent >= 1439, "{recent}");
        assert!(old <= 2 * 86_400 / OLD_STEP as usize + 2, "{old}");
    }

    #[test]
    fn measures_live_change_from_distinct_recent_observations() {
        let mut stat = Stat::default();
        stat.observe_recent(60, 19_970_000_000.);
        stat.observe_recent(60, 19_980_000_000.);
        assert_eq!(stat.live_change(60), None);
        stat.observe_recent(90, 19_990_000_000.);
        assert_eq!(stat.live_change(90), Some((10_000_000., 20_000_000.)));
        stat.observe_recent(240, 20_000_000_000.);
        assert_eq!(stat.live_change(240), None);
    }
}

#[cfg(test)]
mod label_tests {
    use super::label;

    #[test]
    fn names_read_as_words() {
        assert_eq!(label("autosell_epic_shiny"), "Autosell Epic Shiny");
        assert_eq!(label("player_xp"), "Player XP");
        assert_eq!(label("gem_amount"), "Gem Amount");
        assert_eq!(label("AlreadyInLobby"), "Already In Lobby");
        assert_eq!(label("Total Damage"), "Total Damage");
        assert_eq!(label("Money/s"), "Money/s");
        assert_eq!(label("Money"), "Money");
        assert_eq!(label("WaveNumber"), "Wave Number");
        assert_eq!(label("time_to_go"), "Time To Go");
        assert_eq!(label("hp_max"), "HP Max");
    }
}

#[cfg(test)]
mod combine_tests {
    use super::*;
    use setup::Agg;

    #[test]
    fn totals_leave_out_accounts_without_a_number() {
        let two = [8.45e6, 4.05e6];
        assert_eq!(combine(&two, Agg::Sum, Kind::Currency), Some(12.5e6));
        assert_eq!(combine(&two, Agg::Avg, Kind::Currency), Some(6.25e6));
        assert_eq!(combine(&two, Agg::Max, Kind::Currency), Some(8.45e6));
        assert_eq!(combine(&two, Agg::Min, Kind::Currency), Some(4.05e6));
        assert_eq!(combine(&two, Agg::Each, Kind::Currency), None);
        assert_eq!(combine(&[], Agg::Sum, Kind::Currency), None);
        // Auto: the highest of a progress, the soonest of a time left, else the sum.
        assert_eq!(combine(&[3., 7.], Agg::Auto, Kind::Progress), Some(7.));
        assert_eq!(combine(&[30., 12.], Agg::Auto, Kind::Time), Some(12.));
        assert_eq!(combine(&[3., 7.], Agg::Auto, Kind::Number), Some(10.));
    }
}
