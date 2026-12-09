//! What each account carries in a game, as the collector reads it (POST /items): the things in its backpack and in
//! its hands, each with its picture and the game's own attributes (a pet's mutation, weight…).
//!
//! `{"userId": 1, "placeId": 2, "items": [{"name": "Rainbow Mantaris", "icon": 123, "equipped": true,
//! "attributes": {"DisplayName": "Mantaris", "Mutations": "Rainbow"}}]}`
//!
//! The latest list of each account is kept (no history), and every picture seen for a kind of thing is remembered per
//! game: the collector finds most pictures in the game's own screens, which show a few things at a time.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{atomic::Ordering, LazyLock, Mutex},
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
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub attributes: Map<String, Value>,
    /// The game's own screens that list it among a few (Steal An Egg's "ActivePets": the pets out working).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screens: Vec<String>,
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

impl Thing {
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
        *out.entry(t.name.clone()).or_insert(0) += 1;
    }
    out
}

impl Bag {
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

/// One way a game sorts its things, read from their attributes: a word with a few values most of them carry
/// ("ItemType": Asset, Gear; "Mutations": Golden, Rainbow), or a switch some are on ("Favorite"). Any game's own
/// sorting shows this way, with no list of names per game.
pub struct Split {
    pub attribute: String,
    /// (value, how many), most first; a switch has the one value "".
    pub values: Vec<(String, usize)>,
}

pub fn splits(things: &[Thing]) -> Vec<Split> {
    let mut seen: BTreeMap<&str, BTreeMap<String, usize>> = BTreeMap::new();
    let mut carried: BTreeMap<&str, usize> = BTreeMap::new();
    for t in things {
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
    for (attribute, values) in seen {
        let switch = values.keys().all(|v| v.is_empty() || v == "\u{1}");
        let mut named: Vec<(String, usize)> = values.into_iter().filter(|(v, _)| !v.is_empty() && v.chars().count() <= 24).collect();
        // (A switch: how many are on, when some are and some aren't.)
        let common = carried[attribute] * 2 >= total;
        if switch {
            match named.first().filter(|_| common) {
                Some((_, on)) if *on < total => out.push(Split { attribute: attribute.to_owned(), values: vec![(String::new(), *on)] }),
                _ => {}
            }
            continue;
        }
        // (Most of the things carry it, with two to eight values, or one value only some have: "Golden" among plain.)
        let have: usize = named.iter().map(|v| v.1).sum();
        let fits = (2..=8).contains(&named.len()) || (named.len() == 1 && have < total);
        if !common || !fits || have * 50 < total {
            continue;
        }
        named.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out.push(Split { attribute: attribute.to_owned(), values: named });
    }
    // (The split that covers most things first: a thing's type before its rare marks.)
    out.sort_by_key(|s| std::cmp::Reverse(s.values.iter().map(|v| v.1).sum::<usize>()));
    out.truncate(3);
    out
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
static KEPT: LazyLock<Mutex<Kept>> =
    LazyLock::new(|| Mutex::new(if FILE.exists() { crate::net::saved("Game items", &FILE).unwrap_or_default() } else { Kept::default() }));

/// Takes one report. The list replaces the account's last one; pictures are added to what the game is known to show.
pub fn take(v: &Value, now: i64) -> Result<(), String> {
    let user = v.get("userId").and_then(Value::as_i64).filter(|u| *u > 0).ok_or("userId missing")?;
    let place = v.get("placeId").and_then(Value::as_i64).unwrap_or(0);
    let list = v.get("items").and_then(Value::as_array).ok_or("items missing")?;
    let mut things: Vec<Thing> = list.iter().take(MOST_THINGS).filter_map(|t| serde_json::from_value(t.clone()).ok()).filter(|t: &Thing| !t.name.is_empty()).collect();
    let key = super::with(|st| st.key(place, ""));
    let text = {
        let mut kept = KEPT.hold();
        let pictures = kept.pictures.entry(key.clone()).or_default();
        for t in &things {
            if t.icon > 0 {
                pictures.insert(t.kind().to_owned(), t.icon);
            }
        }
        for t in &mut things {
            if t.icon == 0 {
                t.icon = pictures.get(t.kind()).copied().unwrap_or(0);
            }
        }
        let bags = kept.bags.entry(key).or_default();
        let bag = Bag::carry(bags.get(&user), things, now);
        bags.insert(user, bag);
        serde_json::to_string(&*kept).map_err(|e| e.to_string())?
    };
    super::VERSION.fetch_add(1, Ordering::AcqRel);
    // (Written off the listener: a big list must not hold the next report.)
    crate::threads::run(move || {
        if let Some(dir) = FILE.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = FILE.with_extension("json.tmp");
        crate::net::wrote("Game items", &FILE, std::fs::write(&tmp, text).and_then(|_| std::fs::rename(&tmp, &*FILE)));
    });
    Ok(())
}

/// A place's universe is known: its bags and pictures kept apart till now join the universe's (a bag read later wins).
pub fn join(place: i64, universe: i64) {
    let (from, to) = (super::game_key(place, ""), format!("u{universe}"));
    let mut kept = KEPT.hold();
    if let Some(old) = kept.bags.remove(&from) {
        let into = kept.bags.entry(to.clone()).or_default();
        for (user, bag) in old {
            if into.get(&user).is_none_or(|b| b.at < bag.at) {
                into.insert(user, bag);
            }
        }
    }
    if let Some(old) = kept.pictures.remove(&from) {
        let into = kept.pictures.entry(to).or_default();
        for (kind, icon) in old {
            into.entry(kind).or_insert(icon);
        }
    }
}

/// The bags kept for a game, by user id.
pub fn bags(key: &str) -> BTreeMap<i64, Bag> {
    KEPT.hold().bags.get(key).cloned().unwrap_or_default()
}

/// A shot's own bags (never this PC's).
#[cfg(feature = "shot")]
pub fn seed_demo(key: &str, users: &[i64]) {
    let mut kept = KEPT.hold();
    if kept.bags.contains_key(key) {
        return;
    }
    let pets = [("Gargoyle", 99077940722686i64), ("Gorilla King", 135650224014044), ("Pure Jellyfish", 125711705647799), ("Mosasaurus", 124293259998827), ("Unicorn", 70463817382627), ("Pegasus", 112830316982322)];
    let marks = ["", "Golden ", "Rainbow ", "Scrambled "];
    for (k, user) in users.iter().enumerate() {
        let mut things = vec![Thing { name: "Butterfly Net".into(), equipped: true, icon: 131116540264095, attributes: Map::new(), screens: Vec::new() }];
        for i in 0..(14 + k * 5) {
            let (pet, icon) = pets[(i * 7 + k) % pets.len()];
            let mark = marks[(i + k) % marks.len()];
            let mut attributes = Map::new();
            attributes.insert("DisplayName".into(), Value::from(pet));
            attributes.insert("Mutations".into(), Value::from(mark.trim()));
            attributes.insert("Weight".into(), Value::from(120. + (i * 37 % 900) as f64));
            let screens = if i % 3 == 0 { vec!["ActivePets".to_owned()] } else { Vec::new() };
            things.push(Thing { name: format!("{mark}{pet}"), equipped: false, icon: if i % 5 == 4 { 0 } else { icon }, attributes, screens });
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(name: &str, attrs: &[(&str, Value)]) -> Thing {
        Thing { name: name.into(), attributes: attrs.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect(), ..Default::default() }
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
            things.push(thing("Pet", &[("ItemType", "Asset".into()), ("Mutations", mark.into()), ("UID", format!("u{i}").into()), ("Favorite", (i % 10 == 0).into()), ("Weight", (i as f64).into())]));
        }
        things.push(thing("Katana", &[("ItemType", "Gear".into()), ("GearName", "Katana".into())]));
        let s = splits(&things);
        let names: Vec<&str> = s.iter().map(|s| s.attribute.as_str()).collect();
        assert_eq!(names, ["ItemType", "Mutations", "Favorite"]);
        assert_eq!(s[0].values, [("Asset".to_owned(), 40), ("Gear".to_owned(), 1)]);
        assert_eq!(s[1].values, [("Boss".to_owned(), 8), ("Golden".to_owned(), 8)]);
        assert_eq!(s[2].values, [(String::new(), 4)]);
        assert!(is_in(&things[0], "Favorite", "") && !is_in(&things[1], "Favorite", ""));
    }

    #[test]
    fn screen_names_as_words() {
        assert_eq!(super::screen_words("ActivePets"), "Active Pets");
        assert_eq!(super::screen_words("Active_Pets"), "Active Pets");
        assert_eq!(super::screen_words("HUD"), "HUD");
        assert_eq!(super::screen_words("Pets2Equip"), "Pets2 Equip");
    }
}
