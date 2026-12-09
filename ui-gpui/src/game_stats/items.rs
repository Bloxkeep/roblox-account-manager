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
    let key = super::game_key(place, "");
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
        kept.bags.entry(key).or_default().insert(user, Bag { at: now, things });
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
        let mut things = vec![Thing { name: "Butterfly Net".into(), equipped: true, icon: 131116540264095, attributes: Map::new() }];
        for i in 0..(14 + k * 5) {
            let (pet, icon) = pets[(i * 7 + k) % pets.len()];
            let mark = marks[(i + k) % marks.len()];
            let mut attributes = Map::new();
            attributes.insert("DisplayName".into(), Value::from(pet));
            attributes.insert("Mutations".into(), Value::from(mark.trim()));
            attributes.insert("Weight".into(), Value::from(120. + (i * 37 % 900) as f64));
            things.push(Thing { name: format!("{mark}{pet}"), equipped: false, icon: if i % 5 == 4 { 0 } else { icon }, attributes });
        }
        kept.bags.entry(key.to_owned()).or_default().insert(*user, Bag { at: crate::time::now_secs(), things });
    }
}
