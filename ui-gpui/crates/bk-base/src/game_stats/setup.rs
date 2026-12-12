//! A player's own setup for a game, as the collector reads it (`game-stats-setups/{place}.json`, BloxkeepStats'
//! setup.rs): numbers Bloxkeep didn't find, by where each sits, named their way; the ones found that are wrong; and
//! whether Bloxkeep's own finds stay. And what the collector sees in the game now (`seen-{place}.json`), to pick from.
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf, sync::Mutex, time::SystemTime};

use crate::threads::Hold;

pub const MOST_STATS: usize = 24;
pub const MOST_NAME: usize = 32;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    pub path: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// How the page puts the accounts' numbers together (the app's own: the collector doesn't read it).
    #[serde(default, skip_serializing_if = "Agg::is_auto")]
    pub agg: Agg,
    /// Left off the page's tiles, or off the accounts' table, while still tracked.
    #[serde(default, rename = "noCard", skip_serializing_if = "is_false")]
    pub no_card: bool,
    #[serde(default, rename = "noColumn", skip_serializing_if = "is_false")]
    pub no_column: bool,
    /// Where it stood in the list when it was turned off (a parked pick's), to come back there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
}

impl Pick {
    pub fn new(path: impl Into<String>, name: impl Into<String>, kind: Option<String>) -> Self {
        Self { path: path.into(), name: name.into(), kind, ..Self::default() }
    }
    /// What the collector reads and players share: where it sits, its name and kind (how one PC shows it stays there).
    pub fn core(&self) -> Self {
        Self::new(self.path.clone(), self.name.clone(), self.kind.clone())
    }
}

/// How a number of several accounts is put together on the game's page. Auto: summed, the highest for progress, the
/// soonest for a time left. Each: no total at all, every account's own number in the table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agg {
    Sum,
    Avg,
    Max,
    Min,
    Each,
    /// (Last: a word this build doesn't know reads as this one.)
    #[default]
    #[serde(other)]
    Auto,
}

impl Agg {
    pub const ALL: [Agg; 6] = [Agg::Auto, Agg::Sum, Agg::Avg, Agg::Max, Agg::Min, Agg::Each];
    pub fn is_auto(&self) -> bool {
        *self == Agg::Auto
    }
    pub fn key(self) -> &'static str {
        match self {
            Agg::Auto => "auto",
            Agg::Sum => "sum",
            Agg::Avg => "avg",
            Agg::Max => "max",
            Agg::Min => "min",
            Agg::Each => "each",
        }
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    pub place_id: i64,
    #[serde(default)]
    pub stats: Vec<Pick>,
    #[serde(default)]
    pub hide: Vec<String>,
    #[serde(default = "yes")]
    pub auto: bool,
    /// The shared setup this was taken from (Community), while it's unchanged: its "works" count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<i64>,
    /// Picks turned off, kept with their name and kind for when they're turned on again (the collector reads only
    /// `stats`; never shared).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parked: Vec<Pick>,
    /// Kept the same in every place of the game (each place's file a copy), not for this place alone.
    #[serde(default, skip_serializing_if = "is_false")]
    pub whole: bool,
}

fn yes() -> bool {
    true
}

impl Setup {
    pub fn new(place: i64) -> Self {
        Self { place_id: place, stats: Vec::new(), hide: Vec::new(), auto: true, from: None, parked: Vec::new(), whole: false }
    }
    pub fn pick(&self, path: &str) -> Option<&Pick> {
        self.stats.iter().find(|p| p.path == path)
    }
    /// Turns a pick off, keeping it aside with its name and kind.
    pub fn park(&mut self, path: &str) {
        if let Some(i) = self.stats.iter().position(|p| p.path == path) {
            let mut pick = self.stats.remove(i);
            pick.at = Some(i);
            self.parked.retain(|p| p.path != path);
            self.parked.push(pick);
        }
    }
    /// A pick turned off before, taken back out (None if there's none).
    pub fn unpark(&mut self, path: &str) -> Option<Pick> {
        let i = self.parked.iter().position(|p| p.path == path)?;
        Some(self.parked.remove(i))
    }
    /// Turns a pick on where it stood when it was turned off (the end, for a new one or one whose place is gone).
    pub fn put_back(&mut self, mut pick: Pick) {
        let at = pick.at.take().unwrap_or(usize::MAX).min(self.stats.len());
        self.stats.retain(|p| p.path != pick.path);
        self.stats.insert(at.min(self.stats.len()), pick);
    }
    /// Whether `name` is taken by another number than the one at `path` (case and outer spaces don't count): a picked
    /// one, or one Bloxkeep shows by itself among `shown` (paths with their names).
    pub fn name_taken<'a>(&self, path: &str, name: &str, shown: impl IntoIterator<Item = (&'a str, String)>) -> bool {
        let same = |other: &str| other.trim().to_lowercase() == name.trim().to_lowercase();
        let picked = self.stats.iter().any(|p| p.path != path && same(&p.name));
        let found = shown.into_iter().any(|(p, n)| p != path && self.pick(p).is_none() && !self.hide.iter().any(|h| h == p) && same(&n));
        picked || found
    }
}

/// One thing the collector saw in the game: a value under the player, or a number on its screens.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Seen {
    pub path: String,
    #[serde(default)]
    pub name: String,
    /// "value" or "screen".
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub value: Option<f64>,
    /// The kind Bloxkeep gave it, when it tracks it by itself.
    #[serde(default)]
    pub found: Option<String>,
    #[serde(default)]
    pub visible: Option<bool>,
    /// Tracked by Bloxkeep's own finding (unless the player hid it).
    #[serde(default)]
    pub auto: bool,
    /// Seen to change while read.
    #[serde(default)]
    pub moved: bool,
    /// Another player's row (a folder keeping one for each player in the server).
    #[serde(default)]
    pub others: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeenNow {
    pub place_id: i64,
    pub at: i64,
    pub stats: Vec<Seen>,
}

pub fn dir() -> PathBuf {
    super::data_dir().join("game-stats-setups")
}

/// A game's ready-made setup: where its numbers sit, read from the game itself, for the games many people play
/// (`assets/game-stat-templates.json`). It stands in while the player has no setup of their own for the place, in
/// every place of the game.
#[derive(Clone, Debug, Deserialize)]
struct ReadyMade {
    universe: i64,
    #[serde(default)]
    places: Vec<i64>,
    #[serde(default)]
    stats: Vec<Pick>,
    #[serde(default)]
    hide: Vec<String>,
}

#[derive(Deserialize)]
struct ReadyMadeFile {
    games: Vec<ReadyMade>,
}

static READY_MADE: std::sync::LazyLock<Vec<ReadyMade>> = std::sync::LazyLock::new(|| {
    serde_json::from_str::<ReadyMadeFile>(include_str!("../../../../assets/game-stat-templates.json")).map(|f| f.games).unwrap_or_default()
});
/// The universe of each place seen (told by Game stats as it learns them): a ready-made setup is for all of them.
static UNIVERSES: Mutex<Option<HashMap<i64, i64>>> = Mutex::new(None);

/// A place is of this universe: a game with no ready-made setup has its players' shared choice read, so the collector
/// has it when the game is played.
pub fn learn(place: i64, universe: i64) {
    let new = UNIVERSES.hold().get_or_insert_with(HashMap::new).insert(place, universe) != Some(universe);
    if universe > 0 && !READY_MADE.iter().any(|g| g.universe == universe) {
        let _ = super::shared_picks::choice(universe);
    }
    // (A place of a game whose setup is kept the same in every place gets its copy, for the collector to read.)
    if new && universe > 0 && !file(place).exists()
        && let Some(whole) = whole_of(place)
    {
        let _ = write(&whole);
    }
}

/// The other places known of a place's game.
fn siblings(place: i64) -> Vec<i64> {
    let Some(universe) = universe_of(place) else { return Vec::new() };
    let mut out: Vec<i64> = UNIVERSES.hold().as_ref().map(|m| m.iter().filter(|(p, u)| **u == universe && **p != place).map(|(p, _)| *p).collect()).unwrap_or_default();
    out.sort_unstable();
    out
}

/// A setup another place of the game keeps for the whole game, as this place's.
fn whole_of(place: i64) -> Option<Setup> {
    siblings(place).into_iter().find_map(|other| {
        let s: Setup = serde_json::from_slice(&std::fs::read(file(other)).ok()?).ok()?;
        (s.whole && s.place_id == other).then(|| Setup { place_id: place, ..s })
    })
}

pub fn universe_of(place: i64) -> Option<i64> {
    UNIVERSES.hold().as_ref().and_then(|m| m.get(&place).copied()).filter(|u| *u > 0)
}

fn ready_made(place: i64) -> Option<&'static ReadyMade> {
    let universe = universe_of(place);
    READY_MADE.iter().find(|g| Some(g.universe) == universe || (universe.is_none() && g.places.contains(&place)))
}

/// Whether the game has a ready-made setup.
pub fn has_ready_made(place: i64) -> bool {
    ready_made(place).is_some()
}

/// The setup a place has before the player changes anything: its game's ready-made one, else what its players chose
/// together (shared_picks.rs) beside Bloxkeep's own finding, else Bloxkeep's own finding.
pub fn fresh(place: i64) -> Setup {
    if let Some(g) = ready_made(place) {
        return Setup { place_id: place, stats: g.stats.clone(), hide: g.hide.clone(), auto: false, from: None, parked: Vec::new(), whole: false };
    }
    match universe_of(place).and_then(super::shared_picks::choice) {
        Some(c) => Setup { place_id: place, stats: c.stats, hide: c.hide, auto: true, from: None, parked: Vec::new(), whole: false },
        None => Setup::new(place),
    }
}

/// Puts a game's shared choice where the collector reads it (`u{universe}.json`, marked shared), or takes it away when
/// the game has none any more. Never over a ready-made setup.
pub fn put_shared(universe: i64, choice: Option<&super::shared_picks::Choice>) {
    if universe <= 0 || READY_MADE.iter().any(|g| g.universe == universe) {
        return;
    }
    let path = dir().join(format!("u{universe}.json"));
    let Some(c) = choice else {
        let _ = std::fs::remove_file(&path);
        return;
    };
    let body = serde_json::json!({ "placeId": 0, "universeId": universe, "stats": c.stats, "hide": c.hide, "auto": true, "shared": true }).to_string();
    let _ = std::fs::create_dir_all(dir());
    let temporary = path.with_extension("tmp");
    if std::fs::write(&temporary, &body).is_ok() && std::fs::rename(&temporary, &path).is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
}

/// Whether a `u{universe}.json` holds a shared choice (put_shared), not an old ready-made setup.
fn is_shared(path: &std::path::Path) -> bool {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).is_some_and(|v| v["shared"] == true)
}

/// Puts the ready-made setups where the collector reads them (`u{universe}.json`; a player's own `{place}.json`
/// goes before them), and takes away those of games that have none any more.
pub fn write_ready_made() {
    let _ = std::fs::create_dir_all(dir());
    let mut ours = std::collections::HashSet::new();
    for g in READY_MADE.iter() {
        let name = format!("u{}.json", g.universe);
        let body = serde_json::json!({ "placeId": 0, "universeId": g.universe, "stats": g.stats, "hide": g.hide, "auto": false }).to_string();
        let path = dir().join(&name);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(body.as_str()) {
            let temporary = path.with_extension("tmp");
            if std::fs::write(&temporary, &body).is_ok() && std::fs::rename(&temporary, &path).is_err() {
                let _ = std::fs::remove_file(&temporary);
            }
        }
        ours.insert(name);
    }
    for entry in std::fs::read_dir(dir()).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let made = name.strip_prefix('u').and_then(|n| n.strip_suffix(".json")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if made && !ours.contains(&name) && !is_shared(&entry.path()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Each game's genre and subgenre from Roblox by universe (`genres.json`: {"994732206": ["RPG", "Action RPG"]}): the
/// collector's own finding weighs what a kind of game plays for (a tower defense its waves, an RPG its level and money).
static GENRES: Mutex<Option<std::collections::BTreeMap<i64, Vec<String>>>> = Mutex::new(None);

fn genres_file() -> PathBuf {
    dir().join("genres.json")
}

/// Keeps a game's genres (games API `genre_l1`, `genre_l2`) for the collector; the file is written only on a change.
pub fn note_genres(universe: i64, genres: &[String]) {
    let genres: Vec<String> = genres.iter().map(|g| g.trim().chars().take(48).collect::<String>()).filter(|g| !g.is_empty()).take(4).collect();
    if universe <= 0 || genres.is_empty() {
        return;
    }
    let mut kept = GENRES.hold();
    let map = kept.get_or_insert_with(|| std::fs::read(genres_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default());
    if map.get(&universe) == Some(&genres) {
        return;
    }
    map.insert(universe, genres);
    let body = serde_json::to_string(map).unwrap_or_default();
    let _ = std::fs::create_dir_all(dir());
    let path = genres_file();
    let temporary = path.with_extension("tmp");
    if std::fs::write(&temporary, body).is_ok() && std::fs::rename(&temporary, &path).is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
}

/// The genres of every game whose page kept its details (`cache/game-details/{place}.json`), for the collector.
pub fn note_kept_genres() {
    for entry in std::fs::read_dir(crate::images::kept_dir("game-details")).into_iter().flatten().flatten() {
        let Some(v) = std::fs::read(entry.path()).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
        let universe = v.get("universe").and_then(serde_json::Value::as_i64).unwrap_or(0);
        let genres: Vec<String> = v.get("genres").and_then(serde_json::Value::as_array).map(|a| a.iter().filter_map(|g| g.as_str().map(str::to_owned)).collect()).unwrap_or_default();
        note_genres(universe, &genres);
    }
}

fn file(place: i64) -> PathBuf {
    dir().join(format!("{place}.json"))
}

/// The setups read last, with their file's time (`load` reads a file again when it changes; `save` drops its game's,
/// since two saves within one tick of the clock leave the same time).
static LOADED: Mutex<Option<HashMap<i64, (SystemTime, Setup)>>> = Mutex::new(None);

/// A game's setup (read again when its file changes, as `seen` does: pages ask for it on every frame).
pub fn load(place: i64) -> Setup {
    let path = file(place);
    let Ok(stamp) = std::fs::metadata(&path).and_then(|m| m.modified()) else {
        return whole_of(place).unwrap_or_else(|| fresh(place));
    };
    let mut kept = LOADED.hold();
    let map = kept.get_or_insert_with(HashMap::new);
    if let Some((_, setup)) = map.get(&place).filter(|(at, _)| *at == stamp) {
        return setup.clone();
    }
    let setup = std::fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Setup>(&b).ok())
        .filter(|s| s.place_id == place)
        .unwrap_or_else(|| fresh(place));
    let one = one_per_name(setup.clone());
    let setup = if one.stats.len() == setup.stats.len() {
        setup
    } else {
        // (Written so, for the collector reads the file: the next look finds the new file's time.)
        let _ = write(&one);
        one
    };
    map.insert(place, (stamp, setup.clone()));
    setup
}

/// Two picks under one name show as one number only (accounts and pages know a number by its name), so a setup keeps
/// one: the one read from the player's values rather than a screen (it is there with the screen closed), with a kind
/// that holds a number ("text" given to words that read as one, "20.72B", is dropped).
fn one_per_name(mut setup: Setup) -> Setup {
    let mut kept: Vec<Pick> = Vec::with_capacity(setup.stats.len());
    for p in std::mem::take(&mut setup.stats) {
        match kept.iter_mut().find(|k| k.name.trim().eq_ignore_ascii_case(p.name.trim())) {
            Some(k) => {
                let screen = |x: &Pick| x.path.starts_with("Player/PlayerGui/");
                let other_kind = if screen(k) && !screen(&p) {
                    let was = std::mem::replace(k, p);
                    was.kind
                } else {
                    p.kind
                };
                if k.kind.as_deref().is_none_or(|t| t == "text") {
                    k.kind = other_kind.filter(|t| t != "text");
                }
            }
            None => kept.push(p),
        }
    }
    setup.stats = kept;
    setup
}

/// Keeps it (the collector reads it within a moment); a setup that changes nothing from what the place starts with
/// (`fresh`) is removed. In a game with a ready-made setup, Bloxkeep's own finding alone is a change, and kept.
/// What the player changed from what the place was given is told to the bot for the game's shared choice (only while
/// the online count is on: shared_picks::tell).
pub fn save(setup: &Setup) -> Result<(), String> {
    let was_whole = load(setup.place_id).whole;
    let done = write(setup);
    // The game's other places: the same setup while it's for the whole game; each keeps the copy it has as its own
    // when it stops being.
    if done.is_ok() && (setup.whole || was_whole) {
        for other in siblings(setup.place_id) {
            let copy = if setup.whole { Setup { place_id: other, ..setup.clone() } } else { Setup { whole: false, ..load(other) } };
            let _ = write(&copy);
        }
    }
    // (After writing: a load meanwhile may have kept the old one under the new file's time.)
    if let Some(map) = LOADED.hold().as_mut() {
        map.clear();
    }
    if done.is_ok()
        && let Some(universe) = universe_of(setup.place_id)
    {
        let (stats, hide) = super::shared_picks::changes(setup, &fresh(setup.place_id));
        super::shared_picks::tell(universe, stats, hide);
    }
    done
}

fn write(setup: &Setup) -> Result<(), String> {
    let path = file(setup.place_id);
    if *setup == fresh(setup.place_id) {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(setup).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, text).map_err(|e| e.to_string())?;
    std::fs::rename(&temporary, &path).map_err(|e| e.to_string())
}

/// What the collector last saw in the game (read again when its file changes).
pub fn seen(place: i64) -> Option<SeenNow> {
    static KEPT: Mutex<Option<HashMap<i64, (SystemTime, SeenNow)>>> = Mutex::new(None);
    let path = dir().join(format!("seen-{place}.json"));
    let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
    let mut kept = KEPT.hold();
    let map = kept.get_or_insert_with(HashMap::new);
    if let Some((at, now)) = map.get(&place).filter(|(at, _)| *at == stamp) {
        let _ = at;
        return Some(now.clone());
    }
    let now: SeenNow = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
    map.insert(place, (stamp, now.clone()));
    Some(now)
}

/// Where a thing sits, as a person reads it: "HUD › Money › Value", the player's folder left out.
pub fn where_words(path: &str) -> String {
    let rest = path.strip_prefix("Player/PlayerGui/").or_else(|| path.strip_prefix("Player/")).unwrap_or(path);
    rest.split('/').map(|p| p.replace("~1", "/").replace("~0", "~")).collect::<Vec<_>>().join(" › ")
}

/// The rows of a list on a game's screen: a leaderboard's other players, a shop's items. Each is one of three or more
/// values whose paths differ only by a row number ("…/List/4/Amount", "…/List/5/Amount"); the player's own row of a
/// leaderboard ("…/Self/Amount") has no number and stays.
pub fn list_rows(stats: &[Seen]) -> std::collections::HashSet<String> {
    let shape = |path: &str| path.split('/').map(|p| if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) { "#" } else { p }).collect::<Vec<_>>().join("/");
    let mut count: HashMap<String, usize> = HashMap::new();
    for s in stats.iter().filter(|s| s.path.split('/').any(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))) {
        *count.entry(shape(&s.path)).or_default() += 1;
    }
    stats.iter().filter(|s| count.get(&shape(&s.path)).is_some_and(|n| *n >= 3)).map(|s| s.path.clone()).collect()
}

/// A name for a thing seen, from where it sits: its last part that isn't "Value", "Text", "Amount"…
pub fn name_for(seen: &Seen) -> String {
    const PLAIN: [&str; 12] = ["value", "text", "amount", "label", "number", "count", "frame", "holder", "display", "title", "quantitylabel", "main"];
    // (The collector names a number on a screen as the player reads it, "Fish Caught" for FishingMastery/…/MasteryLabel:
    // that name, unless it only says what kind of text it is.)
    if !seen.name.is_empty() && (seen.from == "value" || !PLAIN.contains(&seen.name.to_lowercase().as_str())) {
        return seen.name.chars().take(MOST_NAME).collect();
    }
    seen.path
        .rsplit('/')
        .find(|p| !PLAIN.contains(&p.to_lowercase().as_str()) && p.chars().any(char::is_alphabetic))
        .map(|p| p.replace("~1", "/").replace("~0", "~"))
        .unwrap_or_else(|| seen.name.clone())
        .chars()
        .take(MOST_NAME)
        .collect()
}

/// What a shot's made-up game shows in its setup: values under the player and numbers on its screens.
#[cfg(feature = "shot")]
pub fn seed_demo(place: i64) {
    let row = |path: &str, name: &str, from: &str, text: &str, value: Option<f64>, found: Option<&str>| {
        serde_json::json!({ "path": path, "name": name, "from": from, "text": text, "value": value, "found": found, "visible": true, "auto": found.is_some() })
    };
    let stats = vec![
        row("Player/leaderstats/Money", "Money", "value", "29.2Qa", Some(2.92e16), Some("currency")),
        row("Player/leaderstats/Rebirths", "Rebirths", "value", "41", Some(41.), Some("progress")),
        row("Player/PlayerGui/HUD/GameHUD/BottomLeft/Speed/Value", "Value", "screen", "20.72B", Some(2.072e10), Some("number")),
        row("Player/PlayerGui/HUD/GameHUD/BottomLeft/MoneyPerSec/Amount", "Amount", "screen", "$111.26B/s", Some(1.1126e11), None),
        row("Player/PlayerGui/HUD/Eggs/Golden/Count", "Count", "screen", "x3", Some(3.), None),
        row("Player/PlayerGui/HUD/Eggs/Common/Count", "Count", "screen", "x128", Some(128.), None),
        row("Player/PlayerGui/HUD/Quest/Progress/Label", "Label", "screen", "7/10 eggs", Some(7.), None),
        row("Player/PlayerGui/HUD/Season/Level", "Level", "screen", "Level 18", Some(18.), None),
        row("Player/PlayerGui/HUD/Timer/Text", "Text", "screen", "Event in 04:12", None, None),
        row("Player/PlayerGui/Menus/Shop/Frame/Price", "Price", "screen", "$2.5M", Some(2.5e6), None),
    ];
    let body = serde_json::json!({ "placeId": place, "at": crate::time::now_secs(), "stats": stats });
    let _ = std::fs::create_dir_all(dir());
    let _ = std::fs::write(dir().join(format!("seen-{place}.json")), body.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_picks_with_one_name_become_the_values_one() {
        let pick = |path: &str, kind: Option<&str>| Pick { path: path.into(), name: "Speed".into(), kind: kind.map(str::to_owned), ..Default::default() };
        let mut setup = fresh(1);
        setup.stats = vec![pick("Player/PlayerGui/HUD/Speed/Value", Some("number")), pick("Player/leaderstats/Speed", Some("text"))];
        let one = one_per_name(setup);
        assert_eq!(one.stats.len(), 1);
        assert_eq!(one.stats[0].path, "Player/leaderstats/Speed");
        assert_eq!(one.stats[0].kind.as_deref(), Some("number"));
    }

    #[test]
    fn names_from_where() {
        let s = Seen { path: "Player/PlayerGui/HUD/GameHUD/BottomLeft/Money/Value".into(), from: "screen".into(), ..Seen::default() };
        assert_eq!(name_for(&s), "Money");
        assert_eq!(where_words(&s.path), "HUD › GameHUD › BottomLeft › Money › Value");
        let v = Seen { path: "Player/leaderstats/Money~1s".into(), name: "Money/s".into(), from: "value".into(), ..Seen::default() };
        assert_eq!(name_for(&v), "Money/s");
        assert_eq!(where_words(&v.path), "leaderstats › Money/s");
    }

    /// Every ready-made setup is one the collector takes: paths under the player, names and kinds it knows, no game
    /// or name twice, and no more numbers than it sends.
    #[test]
    fn ready_made_setups_are_well_formed() {
        assert!(READY_MADE.len() >= 10);
        let mut universes = std::collections::HashSet::new();
        for g in READY_MADE.iter() {
            assert!(g.universe > 0 && universes.insert(g.universe), "universe {}", g.universe);
            assert!(!g.stats.is_empty() && g.stats.len() <= MOST_STATS);
            let mut names = std::collections::HashSet::new();
            let mut paths = std::collections::HashSet::new();
            for p in &g.stats {
                assert!(p.path.starts_with("Player/") && p.path.len() <= 300, "{}", p.path);
                assert!(!p.name.trim().is_empty() && p.name.chars().count() <= MOST_NAME && names.insert(p.name.to_lowercase()), "{}", p.name);
                assert!(paths.insert(&p.path), "{}", p.path);
                assert!(p.kind.as_deref().is_none_or(|k| ["number", "currency", "progress", "text"].contains(&k)));
            }
        }
    }

    #[test]
    fn a_place_starts_with_its_games_ready_made_setup() {
        // (Blox Fruits: its first sea by the list of places, its second by the universe learned.)
        assert!(fresh(2753915549).pick("Player/Data/Beli").is_some_and(|p| p.name == "Beli"));
        assert!(!fresh(2753915549).auto);
        learn(4442272183, 994732206);
        assert!(fresh(4442272183).pick("Player/Data/Level").is_some());
        assert_eq!(fresh(1), Setup::new(1));
        assert!(has_ready_made(8304191830) && !has_ready_made(1));
    }

    #[test]
    fn keeps_what_collector_reads() {
        let mut s = Setup::new(7);
        s.stats.push(Pick::new("Player/PlayerGui/A/B", "Gems", Some("currency".into())));
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains("\"placeId\":7") && text.contains("\"auto\":true") && !text.contains("from"));
    }
}

#[cfg(test)]
mod park_tests {
    use super::*;

    fn pick(path: &str, name: &str, kind: &str) -> Pick {
        Pick::new(path, name, Some(kind.into()))
    }

    #[test]
    fn a_pick_turned_off_and_on_comes_back_as_it_was() {
        let mut s = Setup::new(1);
        s.stats.push(pick("Player/Data/Beli", "Money", "currency"));
        s.park("Player/Data/Beli");
        assert!(s.stats.is_empty());
        // (Turned off twice: still one kept aside.)
        s.park("Player/Data/Beli");
        assert_eq!(s.parked.len(), 1);
        let back = s.unpark("Player/Data/Beli").unwrap();
        assert_eq!(back, Pick { at: Some(0), ..pick("Player/Data/Beli", "Money", "currency") });
        assert!(s.parked.is_empty() && s.unpark("Player/Data/Beli").is_none());
    }

    #[test]
    fn a_setup_from_before_parking_still_reads() {
        let s: Setup = serde_json::from_str(r#"{"placeId":1,"stats":[{"path":"a","name":"A"}],"hide":[],"auto":true}"#).unwrap();
        assert!(s.parked.is_empty());
        assert!(!serde_json::to_string(&s).unwrap().contains("parked"));
    }

    #[test]
    fn a_name_is_taken_whatever_its_case() {
        let mut s = Setup::new(1);
        s.stats.push(pick("a", "Beli", "currency"));
        s.stats.push(pick("b", "Gems", "number"));
        assert!(s.name_taken("b", "  beli ", []));
        assert!(!s.name_taken("a", "Beli", []));
        // One Bloxkeep shows by itself counts, unless it's hidden or picked.
        assert!(s.name_taken("a", "Level", [("c", "Level".to_owned())]));
        s.hide.push("c".into());
        assert!(!s.name_taken("a", "Level", [("c", "Level".to_owned())]));
    }
}

#[cfg(test)]
mod shape_tests {
    use super::*;

    #[test]
    fn a_number_turned_back_on_goes_where_it_was() {
        let mut s = Setup::new(1);
        for (p, n) in [("a", "A"), ("b", "B"), ("c", "C")] {
            s.stats.push(Pick::new(p, n, None));
        }
        s.stats[1].agg = Agg::Avg;
        s.park("b");
        let back = s.unpark("b").unwrap();
        s.put_back(back);
        assert_eq!(s.stats.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!(s.stats[1].agg, Agg::Avg);
        assert_eq!(s.stats[1].at, None);
        // (One whose place is past the end now goes last.)
        s.park("b");
        s.park("c");
        let back = s.unpark("b").unwrap();
        s.put_back(back);
        assert_eq!(s.stats.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn how_a_number_shows_is_kept_and_an_old_file_still_reads() {
        let mut p = Pick::new("a", "A", Some("currency".into()));
        p.agg = Agg::Max;
        p.no_card = true;
        let text = serde_json::to_string(&p).unwrap();
        assert!(text.contains("\"agg\":\"max\"") && text.contains("\"noCard\":true") && !text.contains("noColumn"));
        assert_eq!(serde_json::from_str::<Pick>(&text).unwrap(), p);
        // (A way of putting numbers together this build doesn't know reads as Auto, not as a broken file.)
        let odd: Pick = serde_json::from_str(r#"{"path":"a","name":"A","agg":"median"}"#).unwrap();
        assert_eq!(odd.agg, Agg::Auto);
        assert!(!serde_json::to_string(&Pick::new("a", "A", None)).unwrap().contains("agg"));
        assert_eq!(p.core(), Pick::new("a", "A", Some("currency".into())));
    }
}
