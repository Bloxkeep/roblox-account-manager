//! Game stats' Community: setups players share for games, kept by Bloxkeep's bot (services/DiscordBot/worker/
//! setups.js). This PC is known to it only by the id it is counted online under (a scrambled hash of Windows' id),
//! so it can replace or remove its own shares and like or take one once.
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::LazyLock;
use std::time::Duration;

use super::setup::Setup;

const BOT: &str = "https://bloxkeep-bot.bloxkeep-app.workers.dev";

fn base() -> String {
    std::env::var("BLOXKEEP_HUB_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| BOT.to_owned())
}

static HTTP: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder().timeout(Duration::from_secs(12)).build());

/// This PC's id: the online count's, or a random one kept beside the setups where Windows' can't be read.
pub fn pc() -> String {
    static ID: LazyLock<String> = LazyLock::new(|| {
        #[cfg(feature = "core")]
        let counted = crate::hooks::online_id_for_this_pc();
        #[cfg(not(feature = "core"))]
        let counted: Option<String> = None;
        counted.unwrap_or_else(|| {
            let path = super::setup::dir().join("pc-id");
            if let Some(id) = std::fs::read_to_string(&path).ok().map(|t| t.trim().to_owned()).filter(|t| t.len() == 32) {
                return id;
            }
            // (Random: std's hasher keys are.)
            use std::hash::{BuildHasher, Hasher};
            let half = || std::collections::hash_map::RandomState::new().build_hasher().finish();
            let id = format!("{:016x}{:016x}", half(), half());
            let _ = std::fs::create_dir_all(super::setup::dir());
            let _ = std::fs::write(&path, &id);
            id
        })
    });
    ID.clone()
}

/// A setup someone shared, as listed.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Shared {
    pub id: i64,
    pub place: i64,
    #[serde(default)]
    pub game: Option<String>,
    pub title: String,
    #[serde(default)]
    pub note: Option<String>,
    pub author: String,
    pub at: i64,
    #[serde(default)]
    pub stats: Vec<String>,
    #[serde(default)]
    pub taken: i64,
    #[serde(default)]
    pub likes: i64,
    #[serde(default)]
    pub dislikes: i64,
    /// PCs whose numbers came in through it in the last day.
    #[serde(default)]
    pub works: i64,
    #[serde(default)]
    pub liked: bool,
    #[serde(default)]
    pub disliked: bool,
    #[serde(default)]
    pub mine: bool,
}

/// A game in the Community: its setups and how many PCs track it now.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct HubGame {
    pub place: i64,
    #[serde(default)]
    pub game: Option<String>,
    #[serde(default)]
    pub setups: i64,
    #[serde(default)]
    pub tracking: i64,
}

fn answer(r: Result<ureq::Response, ureq::Error>) -> Result<Value, String> {
    let (status, text) = match r {
        Ok(res) => (res.status(), res.into_string().map_err(|e| e.to_string())?),
        Err(ureq::Error::Status(s, res)) => (s, res.into_string().unwrap_or_default()),
        Err(ureq::Error::Transport(t)) => return Err(t.to_string()),
    };
    let v: Value = serde_json::from_str(&text).map_err(|_| format!("HTTP {status}"))?;
    match v.get("error").and_then(Value::as_str) {
        Some(e) => Err(e.to_owned()),
        None if (200..300).contains(&status) => Ok(v),
        None => Err(format!("HTTP {status}")),
    }
}

fn get(path: &str) -> Result<Value, String> {
    answer(HTTP.get(&format!("{}{path}", base())).call())
}

fn post(path: &str, body: Value) -> Result<Value, String> {
    answer(HTTP.post(&format!("{}{path}", base())).set("Content-Type", "application/json").send_string(&body.to_string()))
}

pub fn games() -> Result<Vec<HubGame>, String> {
    serde_json::from_value(get("/setups/games")?.get("games").cloned().unwrap_or_default()).map_err(|e| e.to_string())
}

/// A game's setups (or all games'), the ones working for people first, or the newest.
pub fn list(place: Option<i64>, newest: bool) -> Result<Vec<Shared>, String> {
    let mut q = format!("/setups?pc={}&sort={}", pc(), if newest { "new" } else { "top" });
    if let Some(p) = place {
        q += &format!("&place={p}");
    }
    serde_json::from_value(get(&q)?.get("setups").cloned().unwrap_or_default()).map_err(|e| e.to_string())
}

/// One whole, as this PC's own setup for its game (counted as taken once).
pub fn take(id: i64) -> Result<Setup, String> {
    let one = get(&format!("/setups/{id}?pc={}", pc()))?;
    let data = one.get("setup").and_then(|s| s.get("data")).cloned().ok_or("gone")?;
    let mut setup: Setup = serde_json::from_value(data).map_err(|e| e.to_string())?;
    if !fits(&setup) {
        return Err("bad".into());
    }
    setup.from = Some(id);
    let _ = mark(id, "take");
    Ok(setup)
}

/// A setup taken from the Community holds only what the bot lets in (its setups.rs read_data): a real place, at most
/// 24 numbers and 64 hidden ones, each read under the player ("Player/…", one line, 300 characters at most) with a
/// name of 32 characters at most and one of the four kinds. Checked again here, so whatever the bot hands over, a
/// setup can only point the stats reader at the player's own numbers.
fn fits(setup: &Setup) -> bool {
    let path_ok = |p: &str| p.starts_with("Player/") && p.encode_utf16().count() <= 300 && !p.contains(['\n', '\r']);
    setup.place_id > 0
        && setup.stats.len() <= 24
        && setup.hide.len() <= 64
        && setup.hide.iter().all(|h| path_ok(h))
        && setup.stats.iter().all(|s| {
            path_ok(&s.path)
                && !s.name.trim().is_empty()
                && s.name.encode_utf16().count() <= 32
                && s.kind.as_deref().is_none_or(|k| ["number", "currency", "progress", "text"].contains(&k))
        })
        && setup.parked.is_empty()
        && !setup.whole
}

/// Shares this PC's setup for its game (replacing the one shared before): its id.
pub fn share(setup: &Setup, game: &str, title: &str, note: &str, author: &str) -> Result<i64, String> {
    let mut data = serde_json::to_value(setup).map_err(|e| e.to_string())?;
    if let Some(o) = data.as_object_mut() {
        o.remove("from");
    }
    let body = json!({ "pc": pc(), "place": setup.place_id, "game": game, "title": title, "note": note, "author": author, "data": data });
    post("/setups", body)?.get("id").and_then(Value::as_i64).ok_or_else(|| "no id".into())
}

/// like | unlike | dislike | undislike | report | works | remove | take.
pub fn mark(id: i64, what: &str) -> Result<(), String> {
    post(&format!("/setups/{id}/{what}"), json!({ "pc": pc() })).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_setup_reads_only_the_players_own_numbers() {
        let ok: Setup = serde_json::from_value(json!({"placeId": 5, "stats": [{"path": "Player/leaderstats/Coins", "name": "Coins", "kind": "currency"}]})).unwrap();
        assert!(fits(&ok));
        let outside: Setup = serde_json::from_value(json!({"placeId": 5, "stats": [{"path": "Workspace/Other/Coins", "name": "Coins"}]})).unwrap();
        assert!(!fits(&outside));
        let long: Setup = serde_json::from_value(json!({"placeId": 5, "stats": [{"path": "Player/a", "name": "x".repeat(40)}]})).unwrap();
        assert!(!fits(&long));
        let many: Setup = serde_json::from_value(json!({"placeId": 5, "stats": (0..25).map(|i| json!({"path": format!("Player/s{i}"), "name": "n"})).collect::<Vec<_>>()})).unwrap();
        assert!(!fits(&many));
        let odd_kind: Setup = serde_json::from_value(json!({"placeId": 5, "stats": [{"path": "Player/a", "name": "A", "kind": "script"}]})).unwrap();
        assert!(!fits(&odd_kind));
    }
}
