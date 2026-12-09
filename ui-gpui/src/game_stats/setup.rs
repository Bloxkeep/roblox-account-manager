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
}

fn yes() -> bool {
    true
}

impl Setup {
    pub fn new(place: i64) -> Self {
        Self { place_id: place, stats: Vec::new(), hide: Vec::new(), auto: true, from: None }
    }
    /// Nothing changed from Bloxkeep's own finding.
    pub fn is_plain(&self) -> bool {
        self.stats.is_empty() && self.hide.is_empty() && self.auto
    }
    pub fn pick(&self, path: &str) -> Option<&Pick> {
        self.stats.iter().find(|p| p.path == path)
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

fn file(place: i64) -> PathBuf {
    dir().join(format!("{place}.json"))
}

pub fn load(place: i64) -> Setup {
    std::fs::read(file(place))
        .ok()
        .and_then(|b| serde_json::from_slice::<Setup>(&b).ok())
        .filter(|s| s.place_id == place)
        .unwrap_or_else(|| Setup::new(place))
}

/// Keeps it (the collector reads it within a moment); a setup that changes nothing is removed.
pub fn save(setup: &Setup) -> Result<(), String> {
    let path = file(setup.place_id);
    if setup.is_plain() && setup.from.is_none() {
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

/// A name for a thing seen, from where it sits: its last part that isn't "Value", "Text", "Amount"…
pub fn name_for(seen: &Seen) -> String {
    if seen.from == "value" && !seen.name.is_empty() {
        return seen.name.chars().take(MOST_NAME).collect();
    }
    const PLAIN: [&str; 12] = ["value", "text", "amount", "label", "number", "count", "frame", "holder", "display", "title", "quantitylabel", "main"];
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
    fn names_from_where() {
        let s = Seen { path: "Player/PlayerGui/HUD/GameHUD/BottomLeft/Money/Value".into(), from: "screen".into(), ..Seen::default() };
        assert_eq!(name_for(&s), "Money");
        assert_eq!(where_words(&s.path), "HUD › GameHUD › BottomLeft › Money › Value");
        let v = Seen { path: "Player/leaderstats/Money~1s".into(), name: "Money/s".into(), from: "value".into(), ..Seen::default() };
        assert_eq!(name_for(&v), "Money/s");
        assert_eq!(where_words(&v.path), "leaderstats › Money/s");
    }

    #[test]
    fn keeps_what_collector_reads() {
        let mut s = Setup::new(7);
        s.stats.push(Pick { path: "Player/PlayerGui/A/B".into(), name: "Gems".into(), kind: Some("currency".into()) });
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains("\"placeId\":7") && text.contains("\"auto\":true") && !text.contains("from"));
    }
}
