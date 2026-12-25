//! What each account carries in a game, as the collector reads it (POST /items): the things in its backpack and in
//! its hands, each with its picture and the game's own attributes (a pet's mutation, weight…).
//!
//! `{"userId": 1, "placeId": 2, "items": [{"name": "Rainbow Mantaris", "icon": 123, "equipped": true,
//! "attributes": {"DisplayName": "Mantaris", "Mutations": "Rainbow"}}]}`
//!
//! The latest list of each account is kept (no history), and every picture seen for a kind of thing is remembered per
//! game: the collector finds most pictures in the game's own screens, which show a few things at a time.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, LazyLock, Mutex,
    },
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::threads::Hold;

/// The most things kept for one account (the collector sends at most 1000).
const MOST_THINGS: usize = 2000;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Thing {
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub equipped: bool,
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub icon: i64,
    /// The part of the picture shown (x, y, width, height in its pixels) when the game shows one part of a sheet.
    #[serde(default, rename = "iconRect", skip_serializing_if = "Option::is_none")]
    pub icon_rect: Option<[f32; 4]>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub attributes: Map<String, Value>,
    /// The game's own screens that list it among a few (Steal An Egg's "ActivePets": the pets out working).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<String>,
    /// Its grade in the game (Rarity, Tier…), read by the collector from the game's own tables: the attribute that
    /// holds it, and its rank (higher = rarer) when the game gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<Grade>,
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
pub struct Grade {
    pub attribute: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<f64>,
}

/// A screen's name as words: "ActivePets" and "Active_Pets" read "Active Pets".
pub fn screen_words(name: &str) -> String {
    let mut out = String::new();
    let mut last: Option<char> = None;
    for ch in name.chars() {
        if ch == '_' || ch == '-' {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
        } else {
            if ch.is_uppercase() && last.is_some_and(|l| l.is_lowercase() || l.is_ascii_digit()) && !out.ends_with(' ') {
                out.push(' ');
            }
            out.push(ch);
        }
        last = Some(ch);
    }
    out.trim().to_owned()
}

/// A Roblox picture's asset id in words a game keeps ("rbxassetid://123", "…/asset/?id=123", "rbxthumb://…id=123"),
/// or a bare number when `named` (the attribute is called an image or icon).
fn asset_in(v: &Value, named: bool) -> Option<i64> {
    let Some(raw) = v.as_str() else {
        if !named {
            return None;
        }
        return v.as_i64().filter(|n| *n > 0).or_else(|| {
            let n = v.as_f64()?;
            (n >= 1. && n < (1u64 << 53) as f64 && n.fract() == 0.).then_some(n as i64)
        });
    };
    let lower = raw.trim().to_ascii_lowercase();
    let digits = |s: &str| -> Option<i64> {
        if !s.bytes().all(|b| b.is_ascii_digit()) { return None }
        s.parse::<i64>().ok().filter(|n| *n > 0)
    };
    if let Some(id) = lower.strip_prefix("rbxassetid://") {
        return digits(id);
    }
    let query = lower.strip_prefix("rbxthumb://type=asset&").or_else(|| {
        let url = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"))?;
        let (path, query) = url.split_once('?')?;
        matches!(path.trim_end_matches('/'), "www.roblox.com/asset" | "roblox.com/asset").then_some(query)
    });
    if let Some(query) = query {
        let mut ids = query.split('&').filter_map(|pair| pair.strip_prefix("id="));
        let id = digits(ids.next()?)?;
        return ids.next().is_none().then_some(id);
    }
    if named { digits(&lower) } else { None }
}

/// A single unambiguous image reference. A sound, animation or other arbitrary
/// asset reference is not evidence for a picture of the item.
fn picture_in(attributes: &Map<String, Value>) -> i64 {
    let mut found = None;
    for (key, value) in attributes {
        let key = key.to_ascii_lowercase().replace(['_', '-'], "");
        let stem = key.strip_suffix("id").unwrap_or(&key);
        let named = ["image", "icon", "texture", "decal", "thumbnail", "picture"].iter().any(|w| stem.ends_with(w));
        if !named && !value.as_str().is_some_and(|s| s.trim().to_ascii_lowercase().starts_with("rbxthumb://type=asset&")) {
            continue;
        }
        if let Some(id) = asset_in(value, named) {
            if found.is_some_and(|n| n != id) {
                return 0;
            }
            found = Some(id);
        }
    }
    found.unwrap_or_default()
}

/// A thing left with its class's own name ("Tool"): the game never named it, so there is nothing to tell of it.
fn unnamed(t: &Thing) -> bool {
    matches!(t.name.as_str(), "Tool" | "HopperBin")
}

/// A thing as kept: its picture from its own attributes when Roblox's is empty.
fn filled(mut t: Thing) -> Thing {
    t.resolve_icon();
    t
}

/// How many of a thing one entry stands for: the amount a game keeps with a name ("Royal Jelly" = 3, PS99's "_am"),
/// else one.
pub fn amount(t: &Thing) -> usize {
    ["Amount", "amount", "_am", "Count", "count", "Quantity", "quantity"]
        .iter()
        .find_map(|k| t.attributes.get(*k).and_then(Value::as_f64))
        .filter(|n| n.is_finite() && *n >= 1.)
        .map_or(1, |n| n.min(1e9) as usize)
}

impl Thing {
    fn resolve_icon(&mut self) {
        if self.icon == 0 {
            self.icon = picture_in(&self.attributes);
        }
    }

    /// What kind of thing it is: the game's DisplayName ("Golden Gargoyle" is a Gargoyle), else its name.
    pub fn kind(&self) -> &str {
        self.attributes.get("DisplayName").and_then(Value::as_str).filter(|n| !n.is_empty()).unwrap_or(&self.name)
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Bag {
    /// When it was read, seconds since 1970.
    pub at: i64,
    pub things: Vec<Thing>,
    /// When this play session's first list came (a list after a long quiet starts a new one).
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub since: i64,
    /// How many of each thing (by name) the session started with.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub start: BTreeMap<String, u32>,
    /// The last thing that came in (a hatch, a drop, a buy) and when.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub newest: String,
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub newest_at: i64,
}

/// Lists further apart than this are two play sessions.
const SESSION_GAP: i64 = 600;

fn counts(things: &[Thing]) -> BTreeMap<String, u32> {
    let mut out = BTreeMap::new();
    for t in things {
        *out.entry(t.name.clone()).or_insert(0) += amount(t) as u32;
    }
    out
}

impl Bag {
    /// Same migration for the on-disk store and for offline replay.
    pub fn restore_items(&mut self) {
        self.things.retain(|t| !unnamed(t));
        for t in &mut self.things {
            t.resolve_icon();
        }
    }

    /// A new list, carrying the session over from the last one: when it started, what it started with, the last
    /// thing that came in.
    pub fn carry(prev: Option<&Bag>, things: Vec<Thing>, now: i64) -> Bag {
        let now_counts = counts(&things);
        let Some(prev) = prev.filter(|p| p.since > 0 && now - p.at <= SESSION_GAP && now >= p.at) else {
            return Bag { at: now, since: now, start: now_counts, things, ..Default::default() };
        };
        let before = counts(&prev.things);
        // (The thing that rose most since the last list is the newest; several at once, the rarest of them.)
        let came = now_counts
            .iter()
            .filter_map(|(name, n)| n.checked_sub(before.get(name).copied().unwrap_or(0)).filter(|d| *d > 0).map(|d| (name, d, *n)))
            .max_by(|a, b| a.1.cmp(&b.1).then(b.2.cmp(&a.2)));
        let (newest, newest_at) = match came {
            Some((name, _, _)) => (name.clone(), now),
            None => (prev.newest.clone(), prev.newest_at),
        };
        Bag { at: now, things, since: prev.since, start: prev.start.clone(), newest, newest_at }
    }

    /// How many of `name` came in this session (0 when none or fewer than at its start).
    pub fn gained(&self, name: &str) -> u32 {
        let now = self.things.iter().filter(|t| t.name == name).count() as u32;
        now.saturating_sub(self.start.get(name).copied().unwrap_or(0))
    }

    /// Everything that came in this session, over all kinds.
    pub fn gained_all(&self) -> u32 {
        counts(&self.things).iter().map(|(name, n)| n.saturating_sub(self.start.get(name).copied().unwrap_or(0))).sum()
    }
}

/// One way a game sorts its things, read from their attributes: the game's grade (Rarity: Divine, Eternal…, rarest
/// first), a word with a few values most of them carry ("Mutations": Golden, Rainbow), or a switch some are on and some
/// off ("Favorite"). Any game's own sorting shows this way, with no list of names per game.
pub struct Split {
    pub attribute: String,
    /// (value, how many), most first; a switch has the one value "".
    pub values: Vec<(String, usize)>,
}

pub fn splits(things: &[Thing]) -> Vec<Split> {
    let mut seen: BTreeMap<&str, BTreeMap<String, usize>> = BTreeMap::new();
    let mut carried: BTreeMap<&str, usize> = BTreeMap::new();
    // (The grade's values by rank: the highest rank a value was seen with.)
    let mut graded: BTreeMap<&str, BTreeMap<String, f64>> = BTreeMap::new();
    for t in things {
        if let Some(g) = &t.grade
            && let Some(Value::String(v)) = t.attributes.get(&g.attribute)
        {
            let rank = graded.entry(g.attribute.as_str()).or_default().entry(v.trim().to_owned()).or_insert(f64::MIN);
            *rank = rank.max(g.rank.unwrap_or(f64::MIN));
        }
        for (k, v) in &t.attributes {
            if k == "DisplayName" {
                continue;
            }
            let value = match v {
                Value::String(s) => s.trim().to_owned(),
                Value::Bool(true) => "\u{1}".to_owned(),
                Value::Bool(false) => String::new(),
                _ => continue,
            };
            *carried.entry(k).or_insert(0) += 1;
            *seen.entry(k).or_default().entry(value).or_insert(0) += 1;
        }
    }
    let total = things.len();
    let mut out: Vec<Split> = Vec::new();
    let mut grades: Vec<Split> = Vec::new();
    for (attribute, values) in seen {
        let switch = values.keys().all(|v| v.is_empty() || v == "\u{1}");
        let mut named: Vec<(String, usize)> = values.into_iter().filter(|(v, _)| !v.is_empty() && v.chars().count() <= 32).collect();
        let carriers = carried[attribute];
        let common = carriers * 2 >= total;
        if let Some(ranks) = graded.get(attribute) {
            // (The game's grade: every value, rarest first, however many.)
            // (Where the game ranks some of its values, one it doesn't rank is not a grade of its: Steal An Egg's
            // pets all carry Rarity "Amount", which its rarity table has no place for, beside Common and Uncommon.)
            if ranks.values().any(|r| *r > f64::MIN) {
                named.retain(|(v, _)| ranks.get(v.as_str()).is_some_and(|r| *r > f64::MIN));
            }
            if named.len() >= 2 {
                let rank = |v: &str| ranks.get(v).copied().unwrap_or(f64::MIN);
                // (Of one rank, the fewer first: the rarer.)
                named.sort_by(|a, b| rank(&b.0).total_cmp(&rank(&a.0)).then(a.1.cmp(&b.1)).then_with(|| a.0.cmp(&b.0)));
                grades.push(Split { attribute: attribute.to_owned(), values: named });
            }
            continue;
        }
        if switch {
            // (How many are on, when some of the things that carry it are and some aren't.)
            match named.first().filter(|_| common) {
                Some((_, on)) if *on < carriers => out.push(Split { attribute: attribute.to_owned(), values: vec![(String::new(), *on)] }),
                _ => {}
            }
            continue;
        }
        // (Most of the things carry it, with two to eight values, or one value only some have: "Golden" among plain.
        // Values that are nearly all one ("Asset" 209, "Gear" 2) sort nothing.)
        let have: usize = named.iter().map(|v| v.1).sum();
        let fits = (2..=8).contains(&named.len()) || (named.len() == 1 && have < total);
        let lopsided = named.len() >= 2 && named.iter().map(|v| v.1).max().unwrap_or(0) * 10 >= have * 9;
        if !common || !fits || lopsided || have * 50 < total {
            continue;
        }
        named.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out.push(Split { attribute: attribute.to_owned(), values: named });
    }
    // (The grade first, then the split that covers most things: a thing's type before its rare marks.)
    out.sort_by_key(|s| std::cmp::Reverse(s.values.iter().map(|v| v.1).sum::<usize>()));
    grades.truncate(1);
    grades.extend(out);
    grades.truncate(3);
    grades
}

/// Whether a thing is in a split's value (a switch's "" is "on").
pub fn is_in(t: &Thing, attribute: &str, value: &str) -> bool {
    match t.attributes.get(attribute) {
        Some(Value::String(s)) => s.trim() == value,
        Some(Value::Bool(b)) => *b && value.is_empty(),
        _ => false,
    }
}

#[derive(Serialize, Deserialize, Default)]
struct Kept {
    /// By game key, then Roblox user id.
    bags: BTreeMap<String, BTreeMap<i64, Bag>>,
    /// By game key: each kind of thing's picture, once seen.
    pictures: BTreeMap<String, BTreeMap<String, i64>>,
}

static FILE: LazyLock<PathBuf> = LazyLock::new(|| super::data_dir().join("game-items.json"));
static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(|| {
    let mut kept: Kept = if FILE.exists() { crate::net::saved("Game items", &FILE).unwrap_or_default() } else { Kept::default() };
    // (Bags kept before things were given their own pictures and unnamed ones left out, made so as they're read.)
    for bags in kept.bags.values_mut() {
        for bag in bags.values_mut() {
            bag.restore_items();
        }
    }
    Mutex::new(kept)
});

/// How many reports brought an account a kind of thing it did not carry in the list before (`brings`).
static FRESH: AtomicU64 = AtomicU64::new(0);

pub fn fresh() -> u64 {
    FRESH.load(Ordering::Acquire)
}

/// Whether `things` has a kind that `was`, the list just before in the same session, has not: not the first list of
/// a session, and not after an empty one (a game still loading its bag).
fn brings(was: &Bag, things: &[Thing], now: i64) -> bool {
    let had: std::collections::HashSet<&str> = was.things.iter().map(|t| t.kind()).collect();
    !had.is_empty() && now >= was.at && now - was.at <= SESSION_GAP && things.iter().any(|t| !had.contains(t.kind()))
}

/// Takes one report. The list replaces the account's last one; pictures are added to what the game is known to show.
pub fn take(v: &Value, now: i64) -> Result<(), String> {
    let user = v.get("userId").and_then(Value::as_i64).filter(|u| *u > 0).ok_or("userId missing")?;
    let place = v.get("placeId").and_then(Value::as_i64).unwrap_or(0);
    super::keep_models(v, place);
    let list = v.get("items").and_then(Value::as_array).ok_or("items missing")?;
    let mut things: Vec<Thing> = list.iter().take(MOST_THINGS).filter_map(|t| serde_json::from_value(t.clone()).ok()).filter(|t: &Thing| !t.name.is_empty() && !unnamed(t)).map(filled).collect();
    let key = super::with(|st| st.key(place, ""));
    let text = {
        let mut kept = KEPT.hold();
        let pictures = kept.pictures.entry(key.clone()).or_default();
        for t in &things {
            if t.icon != 0 {
                pictures.insert(t.kind().to_owned(), t.icon);
            }
        }
        for t in &mut things {
            if t.icon == 0 {
                t.icon = pictures.get(t.kind()).copied().unwrap_or(0);
            }
        }
        let bags = kept.bags.entry(key).or_default();
        if bags.get(&user).is_some_and(|was| brings(was, &things, now)) {
            FRESH.fetch_add(1, Ordering::AcqRel);
        }
        let bag = Bag::carry(bags.get(&user), things, now);
        bags.insert(user, bag);
        serde_json::to_string(&*kept).map_err(|e| e.to_string())?
    };
    write(text);
    Ok(())
}

/// The kept bags written down, off the caller's thread (a big list must not hold the next report).
fn write(text: String) {
    super::VERSION.fetch_add(1, Ordering::AcqRel);
    EDITS.fetch_add(1, Ordering::AcqRel);
    crate::threads::run(move || {
        if let Some(dir) = FILE.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        crate::net::wrote("Game items", &FILE, crate::durable_file::write(&*FILE, text.as_bytes()));
    });
}

/// A place's universe is known: its bags and pictures kept apart till now join the universe's (a bag read later wins),
/// and are written down so.
pub fn join(place: i64, universe: i64) {
    join_known(&[(place, universe)]);
}

/// The same for every place whose universe is known, at start: bags joined in memory only, before joining wrote them
/// down, stayed under their place on disk, and the game's page found no bag (its Inventory tab gone).
pub fn join_known(places: &[(i64, i64)]) {
    let text = {
        let mut kept = KEPT.hold();
        let mut moved = false;
        for &(place, universe) in places {
            moved |= join_in(&mut kept, place, universe);
        }
        if !moved {
            return;
        }
        match serde_json::to_string(&*kept) {
            Ok(text) => text,
            Err(_) => return,
        }
    };
    write(text);
}

/// Moves one place's bags and pictures under its universe; whether there were any.
fn join_in(kept: &mut Kept, place: i64, universe: i64) -> bool {
    let (from, to) = (super::game_key(place, ""), format!("u{universe}"));
    let mut moved = false;
    if let Some(old) = kept.bags.remove(&from) {
        moved = true;
        let into = kept.bags.entry(to.clone()).or_default();
        for (user, bag) in old {
            if into.get(&user).is_none_or(|b| b.at < bag.at) {
                into.insert(user, bag);
            }
        }
    }
    if let Some(old) = kept.pictures.remove(&from) {
        moved = true;
        let into = kept.pictures.entry(to).or_default();
        for (kind, icon) in old {
            into.entry(kind).or_insert(icon);
        }
    }
    moved
}

/// Read a game's items without copying the whole inventory on each frame.
/// Keep the callback to local, in-memory work only.
pub fn with_bags<R>(key: &str, read: impl FnOnce(&BTreeMap<i64, Bag>) -> R) -> R {
    let kept = KEPT.hold();
    match kept.bags.get(key) {
        Some(bags) => read(bags),
        None => read(&BTreeMap::new()),
    }
}

/// The bags kept for a game, by user id.
/// The games (their keys) whose kept bags hold a thing with one of these pictures.
pub fn games_with_pictures(ids: &[i64]) -> Vec<(String, Vec<i64>)> {
    let kept = KEPT.hold();
    kept.bags
        .iter()
        .filter_map(|(key, bags)| {
            let mut got: Vec<i64> = bags.values().flat_map(|b| &b.things).map(|t| t.icon).filter(|i| ids.contains(i)).collect();
            got.sort_unstable();
            got.dedup();
            (!got.is_empty()).then(|| (key.clone(), got))
        })
        .collect()
}

pub fn bags(key: &str) -> BTreeMap<i64, Bag> {
    KEPT.hold().bags.get(key).cloned().unwrap_or_default()
}

/// One account's share of a kind of thing in a game.
#[derive(Clone, Debug, PartialEq)]
pub struct Owner {
    pub user: i64,
    pub count: u32,
    /// The kind's other names it carries ("Golden" for a Golden Gargoyle among Gargoyles) and how many of each, most
    /// first; the plain one isn't listed.
    pub variants: Vec<(String, u32)>,
    /// When its bag was read, seconds since 1970.
    pub at: i64,
}

/// A kind of thing across the kept bags of one game: who carries it and how many.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    /// The game's key.
    pub game: String,
    pub kind: String,
    pub icon: i64,
    /// Its grade's word (Mythic…) and rank, from the first one that has one.
    pub grade: Option<(String, Option<f64>)>,
    pub count: u32,
    /// Most first.
    pub owners: Vec<Owner>,
    /// The group the game puts it in, in its own words (Pets, Gear, Sword…): see `group_attribute`.
    pub group: Option<String>,
}

/// Changes to the kept bags (each written down after it): what `held` was worked out from.
static EDITS: AtomicU64 = AtomicU64::new(0);
static HELD: LazyLock<Mutex<Option<(u64, Arc<Vec<Held>>)>>> = LazyLock::new(|| Mutex::new(None));

/// Every kind of thing kept, in every game, most carried first. Worked out again only after the bags changed: a page
/// drawn many times a second reads the same list.
pub fn held() -> Arc<Vec<Held>> {
    let edits = EDITS.load(Ordering::Acquire);
    let mut cache = HELD.hold();
    if let Some((at, list)) = cache.as_ref()
        && *at == edits
    {
        return list.clone();
    }
    let list = {
        let kept = KEPT.hold();
        Arc::new(held_in(&kept.bags, &kept.pictures))
    };
    *cache = Some((edits, list.clone()));
    list
}

/// How many things each account's kept bag in a game holds, by user id (the bags themselves not copied).
pub fn bag_sizes(key: &str) -> BTreeMap<i64, usize> {
    KEPT.hold().bags.get(key).map(|m| m.iter().map(|(u, b)| (*u, b.things.len())).collect()).unwrap_or_default()
}

fn grade_word(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A thing's name less its kind: "Golden Gargoyle" under Gargoyle is "Golden"; None for the plain one.
fn variant_of(name: &str, kind: &str) -> Option<String> {
    let name = name.trim();
    if name.eq_ignore_ascii_case(kind) {
        return None;
    }
    let less = name.replace(kind, " ");
    let less = less.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(if less.is_empty() { name.to_owned() } else { less })
}

/// The attribute a game sorts its things into groups by: one whose name says so (ItemType, WeaponType, item_group,
/// Category, Bag: the save's bag it was read from) that most of its things carry, with a few values each shared by
/// several kinds (Steal An Egg's Category names each creature: not a group). The one most things carry wins, then the
/// one with more groups; None when no attribute does.
fn group_attribute<'a>(things: impl Iterator<Item = &'a Thing>) -> Option<String> {
    const WORDS: [&str; 6] = ["type", "category", "group", "kind", "class", "bag"];
    let mut total = 0usize;
    // (Attribute: things carrying it, its values with the kinds under each.)
    let mut seen: BTreeMap<String, (usize, BTreeMap<String, BTreeSet<String>>)> = BTreeMap::new();
    for t in things {
        total += 1;
        for (k, v) in &t.attributes {
            let low = k.to_ascii_lowercase();
            if !WORDS.iter().any(|w| low.contains(w)) {
                continue;
            }
            let Some(word) = grade_word(v).filter(|w| w.chars().count() <= 32) else { continue };
            let e = seen.entry(k.clone()).or_default();
            e.0 += 1;
            e.1.entry(word).or_default().insert(t.kind().trim().to_owned());
        }
    }
    seen.into_iter()
        .filter(|(_, (n, values))| {
            let kinds: usize = values.values().map(BTreeSet::len).sum();
            // (A few kinds may each have a group of their own: Sword, Gun, Fruit. Among many kinds a group holds several.)
            *n * 2 >= total && values.len() <= 12 && (values.len() * 2 <= kinds || kinds <= 12)
        })
        .max_by_key(|(_, (n, values))| (*n, values.len()))
        .map(|(k, _)| k)
}

/// A group's name as the player sees it: when one of the game's screens lists things of that group only (Steal An
/// Egg's "ActivePets" lists its Asset things), the screen's last word ("Pets") names the group. By the group's word as
/// `held_in` keeps it.
fn group_names<'a>(things: impl Iterator<Item = &'a Thing>, by: Option<&str>) -> BTreeMap<String, String> {
    let Some(by) = by else { return BTreeMap::new() };
    // (Screen: the groups of the things it lists, and how many it lists.)
    let mut screens: BTreeMap<&str, (BTreeSet<String>, usize)> = BTreeMap::new();
    for t in things {
        let group = t.attributes.get(by).and_then(grade_word).map(|g| screen_words(&g)).unwrap_or_default();
        for s in &t.screens {
            let e = screens.entry(s.as_str()).or_default();
            e.0.insert(group.clone());
            e.1 += 1;
        }
    }
    let mut out: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for (screen, (groups, n)) in screens {
        let (Some(group), 1, true) = (groups.first(), groups.len(), n >= 2) else { continue };
        let Some(last) = screen_words(screen).split_whitespace().last().map(str::to_owned) else { continue };
        if group.is_empty() || last.chars().count() < 3 {
            continue;
        }
        if out.get(group).is_none_or(|(m, _)| n > *m) {
            out.insert(group.clone(), (n, last));
        }
    }
    out.into_iter().map(|(g, (_, name))| (g, name)).collect()
}

/// A grade's word as it is shown: one the game writes all small ("legendary") starts with a capital, as the others do.
fn grade_shown(word: String) -> String {
    if word.chars().any(char::is_uppercase) {
        return word;
    }
    let mut ch = word.chars();
    ch.next().map(|f| f.to_uppercase().chain(ch).collect()).unwrap_or(word)
}

/// A thing's kind as it is shown: a game's own key for it ("can_haste": small words joined by "_") as words.
pub fn kind_shown(kind: &str) -> String {
    if kind.contains('_') && !kind.contains(' ') && !kind.chars().any(char::is_uppercase) {
        grade_shown(screen_words(kind))
    } else {
        kind.to_owned()
    }
}

fn held_in(bags: &BTreeMap<String, BTreeMap<i64, Bag>>, pictures: &BTreeMap<String, BTreeMap<String, i64>>) -> Vec<Held> {
    let mut out = Vec::new();
    for (game, users) in bags {
        let by = group_attribute(users.values().flat_map(|b| b.things.iter()));
        // (The grade attributes the game gives a rank somewhere: an unranked value of theirs is no grade, see `splits`.)
        let ranked: BTreeSet<&str> = users.values().flat_map(|b| b.things.iter()).filter_map(|t| t.grade.as_ref().filter(|g| g.rank.is_some()).map(|g| g.attribute.as_str())).collect();
        let mut kinds: BTreeMap<String, Held> = BTreeMap::new();
        for (user, bag) in users {
            for t in &bag.things {
                let kind = t.kind().trim();
                if kind.is_empty() {
                    continue;
                }
                let h = kinds.entry(kind.to_owned()).or_insert_with(|| Held { game: game.clone(), kind: kind.to_owned(), icon: 0, grade: None, count: 0, owners: Vec::new(), group: None });
                if h.group.is_none() {
                    h.group = by.as_ref().and_then(|a| t.attributes.get(a)).and_then(grade_word).map(|g| screen_words(&g));
                }
                if h.icon == 0 && t.icon != 0 {
                    h.icon = t.icon;
                }
                if h.grade.is_none() {
                    h.grade = t.grade.as_ref().filter(|g| g.rank.is_some() || !ranked.contains(g.attribute.as_str())).and_then(|g| Some((grade_shown(grade_word(t.attributes.get(&g.attribute)?)?), g.rank)));
                }
                h.count += 1;
                if h.owners.last().map(|o| o.user) != Some(*user) {
                    h.owners.push(Owner { user: *user, count: 0, variants: Vec::new(), at: bag.at });
                }
                let o = h.owners.last_mut().expect("just pushed");
                o.count += 1;
                if let Some(v) = variant_of(&t.name, kind) {
                    match o.variants.iter_mut().find(|(w, _)| *w == v) {
                        Some((_, n)) => *n += 1,
                        None => o.variants.push((v, 1)),
                    }
                }
            }
        }
        let names = group_names(users.values().flat_map(|b| b.things.iter()), by.as_deref());
        for (kind, mut h) in kinds {
            if let Some(name) = h.group.as_ref().and_then(|g| names.get(g)) {
                h.group = Some(name.clone());
            }
            if h.icon == 0 {
                h.icon = pictures.get(game).and_then(|p| p.get(&kind)).copied().unwrap_or(0);
            }
            h.owners.sort_by(|a, b| b.count.cmp(&a.count).then(b.at.cmp(&a.at)));
            for o in &mut h.owners {
                o.variants.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            }
            out.push(h);
        }
    }
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.kind.to_lowercase().cmp(&b.kind.to_lowercase())));
    out
}

/// A shot's own bags (never this PC's).
#[cfg(feature = "shot")]
pub fn seed_demo(key: &str, users: &[i64]) {
    let mut kept = KEPT.hold();
    if kept.bags.contains_key(key) {
        return;
    }
    let pets = [("Gargoyle", 99077940722686i64), ("Gorilla King", 135650224014044), ("Pure Jellyfish", 125711705647799), ("Mosasaurus", 124293259998827), ("Unicorn", 70463817382627), ("Pegasus", 112830316982322)];
    let grades = [("Secret", 8.), ("Mythic", 6.), ("Legendary", 5.), ("Mythic", 6.), ("Eternal", 9.), ("Divine", 10.)];
    let marks = ["", "Golden ", "Rainbow ", "Scrambled "];
    for (k, user) in users.iter().enumerate() {
        let mut things = vec![Thing { name: "Butterfly Net".into(), equipped: true, icon: 131116540264095, icon_rect: None, attributes: Map::new(), screens: Vec::new(), grade: None }];
        for i in 0..(14 + k * 5) {
            let (pet, icon) = pets[(i * 7 + k) % pets.len()];
            let mark = marks[(i + k) % marks.len()];
            let mut attributes = Map::new();
            attributes.insert("DisplayName".into(), Value::from(pet));
            attributes.insert("Mutations".into(), Value::from(mark.trim()));
            attributes.insert("Weight".into(), Value::from(120. + (i * 37 % 900) as f64));
            let (grade, rank) = grades[(i * 7 + k) % pets.len()];
            attributes.insert("Rarity".into(), Value::from(grade));
            let screens = if i % 3 == 0 { vec!["ActivePets".to_owned()] } else { Vec::new() };
            let grade = Some(Grade { attribute: "Rarity".into(), rank: Some(rank) });
            things.push(Thing { name: format!("{mark}{pet}"), equipped: false, icon: if i % 5 == 4 { 0 } else { icon }, icon_rect: None, attributes, screens, grade });
        }
        let now = crate::time::now_secs();
        let mut start = counts(&things);
        // (A session that has hatched a few.)
        for (i, n) in start.values_mut().enumerate() {
            if (i + k) % 3 == 0 {
                *n = n.saturating_sub(1 + (i % 2) as u32);
            }
        }
        let newest = things.last().map(|t| t.name.clone()).unwrap_or_default();
        kept.bags.entry(key.to_owned()).or_default().insert(*user, Bag { at: now, things, since: now - 5400, start, newest, newest_at: now - 190 - k as i64 * 60 });
    }
    EDITS.fetch_add(1, Ordering::AcqRel);
}

#[cfg(test)]
mod tests {
    #[test]
    fn things_are_grouped_by_the_games_own_type_not_by_each_creature() {
        use super::*;
        let thing = |name: &str, attrs: &[(&str, &str)]| Thing { name: name.into(), attributes: attrs.iter().map(|(k, v)| (k.to_string(), Value::from(*v))).collect(), ..Default::default() };
        // (Each creature its own Category, all of them one ItemType: the ItemType groups them.)
        let mut eggs: Vec<Thing> = (0..20).map(|i| thing(&format!("Beast {i}"), &[("ItemType", "Asset"), ("Category", &format!("Beast {i}"))])).collect();
        eggs.push(thing("Trap", &[("ItemType", "Gear")]));
        assert_eq!(group_attribute(eggs.iter()).as_deref(), Some("ItemType"));
        // (A few kinds, each its own group.)
        let fruits = [thing("Katana", &[("WeaponType", "Sword")]), thing("Flintlock", &[("WeaponType", "Gun")]), thing("Flame", &[("WeaponType", "Demon Fruit")])];
        assert_eq!(group_attribute(fruits.iter()).as_deref(), Some("WeaponType"));
        // (No attribute says a group.)
        assert_eq!(group_attribute([thing("Meteor", &[("SourceEgg", "Volcanic")])].iter()), None);
        let mut bags = BTreeMap::new();
        bags.insert("g".to_string(), BTreeMap::from([(1, Bag { things: eggs, ..Default::default() })]));
        let held = held_in(&bags, &BTreeMap::new());
        assert_eq!(held.iter().find(|h| h.kind == "Trap").and_then(|h| h.group.clone()).as_deref(), Some("Gear"));
        assert_eq!(held.iter().find(|h| h.kind == "Beast 3").and_then(|h| h.group.clone()).as_deref(), Some("Asset"));
        // (A screen of the game listing its Asset things only names that group as the player sees it.)
        let bag = bags.get_mut("g").and_then(|m| m.get_mut(&1)).expect("bag");
        for t in bag.things.iter_mut().filter(|t| t.name.starts_with("Beast")).take(3) {
            t.screens = vec!["ActivePets".into()];
        }
        let held = held_in(&bags, &BTreeMap::new());
        assert_eq!(held.iter().find(|h| h.kind == "Beast 9").and_then(|h| h.group.clone()).as_deref(), Some("Pets"));
        assert_eq!(held.iter().find(|h| h.kind == "Trap").and_then(|h| h.group.clone()).as_deref(), Some("Gear"));
    }

    #[test]
    fn item_images_reject_unrelated_or_ambiguous_ids() {
        use serde_json::json;
        let cases = [
            (json!({"OriginalImage": "http://www.roblox.com/asset/?id=765"}), 765),
            (json!({"Icon": "rbxassetid://456", "ImageId": 456}), 456),
            (json!({"TextureID": "123"}), 123),
            (json!({"Texture": "rbxthumb://type=Asset&id=321&w=150&h=150"}), 321),
            (json!({"Audio": "rbxassetid://123", "IconScale": 3}), 0),
            (json!({"Icon": "https://notroblox.com/asset/?id=777"}), 0),
            (json!({"Icon": "https://www.roblox.com/asset/?id=12&id=34"}), 0),
            (json!({"OwnerId": 123, "ItemId": 88, "OriginalImage": ""}), 0),
            (json!({"Image": "https://other.example/?id=777", "IconId": -2}), 0),
            (json!({"Image": "rbxassetid://456", "Icon": 789}), 0),
        ];
        for (attrs, expected) in cases {
            let mut item: super::Thing = serde_json::from_value(json!({"name": "sample", "attributes": attrs})).unwrap();
            item.resolve_icon();
            assert_eq!(item.icon, expected);
            item.icon = 42;
            item.resolve_icon();
            assert_eq!(item.icon, 42);
        }
    }

    #[test]
    fn held_counts_each_kind_by_account_and_variant() {
        use super::*;
        let thing = |name: &str, kind: Option<&str>| {
            let mut attributes = Map::new();
            if let Some(k) = kind {
                attributes.insert("DisplayName".into(), Value::from(k));
                attributes.insert("Rarity".into(), Value::from("Mythic"));
            }
            Thing { name: name.into(), attributes, grade: kind.map(|_| Grade { attribute: "Rarity".into(), rank: Some(6.) }), ..Default::default() }
        };
        let mut users = BTreeMap::new();
        users.insert(1, Bag { at: 100, things: vec![thing("Golden Gargoyle", Some("Gargoyle")), thing("Gargoyle", Some("Gargoyle")), thing("Net", None)], ..Default::default() });
        users.insert(2, Bag { at: 200, things: vec![thing("Golden Gargoyle", Some("Gargoyle")), thing("Golden Gargoyle", Some("Gargoyle")), thing("Rainbow Gargoyle", Some("Gargoyle"))], ..Default::default() });
        let mut bags = BTreeMap::new();
        bags.insert("u9".to_owned(), users);
        let mut pics = BTreeMap::new();
        pics.insert("u9".to_owned(), BTreeMap::from([("Net".to_owned(), 77)]));
        let held = held_in(&bags, &pics);
        assert_eq!(held.len(), 2);
        let g = &held[0];
        assert_eq!((g.kind.as_str(), g.count, g.grade.clone()), ("Gargoyle", 5, Some(("Mythic".to_owned(), Some(6.)))));
        assert_eq!(g.owners.iter().map(|o| (o.user, o.count)).collect::<Vec<_>>(), [(2, 3), (1, 2)]);
        assert_eq!(g.owners[0].variants, [("Golden".to_owned(), 2), ("Rainbow".to_owned(), 1)]);
        assert_eq!(g.owners[1].variants, [("Golden".to_owned(), 1)]);
        assert_eq!((held[1].kind.as_str(), held[1].icon), ("Net", 77));
    }

    use super::*;
    use serde_json::json;

    #[test]
    fn a_things_own_picture_is_read_from_its_attributes() {
        let attrs = |l: &[(&str, Value)]| l.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect::<Map<String, Value>>();
        assert_eq!(picture_in(&attrs(&[("OriginalImage", json!("http://www.roblox.com/asset/?id=4831781711"))])), 4831781711);
        assert_eq!(picture_in(&attrs(&[("Icon", json!("rbxassetid://123"))])), 123);
        assert_eq!(picture_in(&attrs(&[("ImageId", json!(456))])), 456);
        assert_eq!(picture_in(&attrs(&[("Level", json!(516)), ("OriginalImage", json!(""))])), 0);
        assert_eq!(picture_in(&attrs(&[("Level", json!(516))])), 0);
        assert!(unnamed(&Thing { name: "Tool".into(), ..Default::default() }));
    }

    fn thing(name: &str, attrs: &[(&str, Value)]) -> Thing {
        Thing { name: name.into(), attributes: attrs.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect(), ..Default::default() }
    }

    /// A bag kept under its place (as written before joining wrote the file) moves under the universe and stays there
    /// once written and read back; a newer bag already there wins; nothing to move says so.
    #[test]
    fn bags_kept_under_a_place_join_their_universe() {
        let old = Bag::carry(None, vec![thing("Gargoyle", &[]), thing("Crab", &[])], 1000);
        let newer = Bag::carry(None, vec![thing("Crab", &[])], 2000);
        let mut kept = Kept::default();
        kept.bags.entry("p107778070777162".into()).or_default().insert(1211702436, old);
        kept.bags.entry("p107778070777162".into()).or_default().insert(7, Bag::carry(None, vec![thing("Old", &[])], 500));
        kept.bags.entry("u10563114921".into()).or_default().insert(7, newer);
        kept.pictures.entry("p107778070777162".into()).or_default().insert("Pet".into(), 42);
        assert!(join_in(&mut kept, 107778070777162, 10563114921));
        let back: Kept = serde_json::from_str(&serde_json::to_string(&kept).unwrap()).unwrap();
        assert!(!back.bags.contains_key("p107778070777162") && !back.pictures.contains_key("p107778070777162"));
        let u = &back.bags["u10563114921"];
        assert_eq!(u[&1211702436].things.len(), 2);
        assert_eq!(u[&7].things[0].name, "Crab");
        assert_eq!(back.pictures["u10563114921"]["Pet"], 42);
        let mut again = back;
        assert!(!join_in(&mut again, 107778070777162, 10563114921));
    }

    #[test]
    fn a_session_counts_what_came_in() {
        let a = Bag::carry(None, vec![thing("Crab", &[]), thing("Crab", &[])], 1000);
        assert_eq!((a.since, a.gained_all()), (1000, 0));
        let b = Bag::carry(Some(&a), vec![thing("Crab", &[]), thing("Crab", &[]), thing("Gargoyle", &[]), thing("Crab", &[])], 1060);
        assert_eq!((b.since, b.gained("Crab"), b.gained("Gargoyle"), b.gained_all()), (1000, 1, 1, 2));
        assert_eq!((b.newest.as_str(), b.newest_at), ("Gargoyle", 1060));
        // (Selling one doesn't count as a loss below nothing; the newest stays.)
        let c = Bag::carry(Some(&b), vec![thing("Gargoyle", &[])], 1120);
        assert_eq!((c.gained_all(), c.newest.as_str()), (1, "Gargoyle"));
        // (Back after a long quiet: a new session.)
        let d = Bag::carry(Some(&c), vec![thing("Gargoyle", &[]), thing("Crab", &[])], 1120 + 3600);
        assert_eq!((d.since, d.gained_all(), d.newest.as_str()), (4720, 0, ""));
    }

    #[test]
    fn a_games_own_sorting_is_found() {
        let mut things = Vec::new();
        for i in 0..40 {
            let mark = ["", "", "", "Golden", "Boss"][i % 5];
            let (grade, rank) = [("Secret", 8.), ("Mythic", 6.), ("Divine", 10.), ("Mythic", 6.)][i % 4];
            let mut t = thing("Pet", &[("ItemType", "Asset".into()), ("Mutations", mark.into()), ("UID", format!("u{i}").into()), ("Favorite", (i % 10 == 0).into()), ("Weight", (i as f64).into()), ("Guarded", true.into()), ("Rarity", grade.into())]);
            t.grade = Some(Grade { attribute: "Rarity".into(), rank: Some(rank) });
            things.push(t);
        }
        things.push(thing("Katana", &[("ItemType", "Gear".into()), ("GearName", "Katana".into())]));
        let s = splits(&things);
        let names: Vec<&str> = s.iter().map(|s| s.attribute.as_str()).collect();
        // (The grade first, rarest first; "ItemType" 40 to 1 and "Guarded", on for all that carry it, sort nothing.)
        assert_eq!(names, ["Rarity", "Mutations", "Favorite"]);
        assert_eq!(s[0].values, [("Divine".to_owned(), 10), ("Secret".to_owned(), 10), ("Mythic".to_owned(), 20)]);
        assert_eq!(s[1].values, [("Boss".to_owned(), 8), ("Golden".to_owned(), 8)]);
        assert_eq!(s[2].values, [(String::new(), 4)]);
        assert!(is_in(&things[0], "Favorite", "") && !is_in(&things[1], "Favorite", ""));
        assert!(is_in(&things[2], "Rarity", "Divine"));
    }

    #[test]
    fn without_a_grade_the_types_still_sort() {
        let mut things: Vec<Thing> = (0..30).map(|i| thing("Pet", &[("ItemType", "Asset".into()), ("Element", ["Fire", "Water", "Earth"][i % 3].into())])).collect();
        things.extend((0..10).map(|_| thing("Sword", &[("ItemType", "Gear".into())])));
        let s = splits(&things);
        let names: Vec<&str> = s.iter().map(|s| s.attribute.as_str()).collect();
        assert_eq!(names, ["ItemType", "Element"]);
    }

    /// The splits of a collector's real list: `BK_ITEMS=<file with {"items": [...]}> cargo test -p bk-base --lib
    /// replay_items -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn replay_items() {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(std::env::var("BK_ITEMS").unwrap()).unwrap()).unwrap();
        let things: Vec<Thing> = v["items"].as_array().unwrap().iter().filter_map(|t| serde_json::from_value(t.clone()).ok()).collect();
        for s in splits(&things) {
            println!("{}: {:?}", s.attribute, s.values);
        }
    }

    #[test]
    fn screen_names_as_words() {
        assert_eq!(super::screen_words("ActivePets"), "Active Pets");
        assert_eq!(super::screen_words("Active_Pets"), "Active Pets");
        assert_eq!(super::screen_words("HUD"), "HUD");
        assert_eq!(super::screen_words("Pets2Equip"), "Pets2 Equip");
    }
}
