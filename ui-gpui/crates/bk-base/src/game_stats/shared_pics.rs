//! Pictures for the things in a game's inventory that the game gave no picture for (or only a private one), shared by
//! everyone through Bloxkeep's bot (services/DiscordBot/worker/itempics.js): the game's list of names → pictures is
//! read from img.letanlex.id.vn/u/<universe>.json, and the names it lacks are sent to the bot once a run (the game's
//! universe and name and the things' names, nothing about the account), so it looks them up for everyone. Kept in
//! memory only: the pictures themselves go through the app's picture cache like any other.
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const PICS: &str = "https://img.letanlex.id.vn";
const BOT: &str = "https://bloxkeep-bot.bloxkeep-app.workers.dev";
/// A game's list is read again after this long (the bot adds a few pictures a day).
const FRESH: Duration = Duration::from_secs(3600);
/// Names sent in one call at most (the bot's own limit).
const NAMES_MAX: usize = 300;

fn pics_base() -> String {
    std::env::var("BLOXKEEP_PICS_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| PICS.to_owned())
}
fn bot_base() -> String {
    std::env::var("BLOXKEEP_HUB_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| BOT.to_owned())
}

static HTTP: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder().timeout(Duration::from_secs(12)).build());

#[derive(Default)]
struct Game {
    /// Name as compared → the picture's address.
    pics: HashMap<String, String>,
    read_at: Option<Instant>,
    reading: bool,
    /// Names already sent to the bot this run.
    sent: HashSet<String>,
}

static GAMES: LazyLock<Mutex<HashMap<i64, Game>>> = LazyLock::new(Default::default);

/// A name as the bot compares it: lower case, letters and digits only, single spaces.
pub fn norm(s: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for ch in s.chars() {
        if ch.is_alphanumeric() {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.extend(ch.to_lowercase());
        } else {
            gap = true;
        }
    }
    out
}

/// A thing's name without what tells copies apart: a trailing number (#12) or a bracket ([X1], (Shiny)).
pub fn bare(s: &str) -> String {
    let t = s.trim_end();
    let cut = if let Some(i) = t.rfind('#').filter(|&i| t[i + 1..].chars().all(|c| c.is_ascii_digit()) && i + 1 < t.len()) {
        Some(i)
    } else if (t.ends_with(']') && t.contains('[')) || (t.ends_with(')') && t.contains('(')) {
        t.rfind(if t.ends_with(']') { '[' } else { '(' })
    } else {
        None
    };
    cut.map_or(t, |i| &t[..i]).trim().to_owned()
}

/// The key a thing is found under in the game's list.
pub fn key(name: &str) -> String {
    norm(&bare(name))
}

/// What the bot's list for a game says: name → picture address.
pub fn read_list(v: &Value) -> HashMap<String, String> {
    let base = pics_base();
    v.get("pics")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(name, p)| {
            let file = p.get("file").and_then(Value::as_str)?;
            (file.starts_with("p/") && !file.contains("..")).then(|| (name.clone(), format!("{base}/{file}")))
        })
        .collect()
}

/// The shared pictures known now for `names` (thing name → address), for the game `universe` called `game`. Reads the
/// game's list when not read in the last hour, and sends the names it lacks to the bot once a run; both off this
/// thread, the page drawn again when they come in (game_stats::version).
pub fn pictures(universe: i64, game: &str, names: &[&str]) -> HashMap<String, String> {
    if universe <= 0 || names.is_empty() {
        return HashMap::new();
    }
    let mut games = GAMES.lock().unwrap_or_else(|e| e.into_inner());
    let g = games.entry(universe).or_default();
    let out: HashMap<String, String> = names.iter().filter_map(|n| Some((n.to_string(), g.pics.get(&key(n))?.clone()))).collect();
    let stale = g.read_at.is_none_or(|t| t.elapsed() > FRESH);
    if stale && !g.reading {
        g.reading = true;
        let mut wanted: Vec<String> = Vec::new();
        for n in names {
            let b = bare(n);
            let k = norm(&b);
            if !k.is_empty() && !wanted.iter().any(|w| norm(w) == k) {
                wanted.push(b);
            }
        }
        let game = game.trim().to_owned();
        drop(games);
        crate::threads::run(move || read_then_ask(universe, game, wanted));
    }
    out
}

fn read_then_ask(universe: i64, game: String, wanted: Vec<String>) {
    let url = format!("{}/u/{universe}.json", pics_base());
    // (No list yet is a 404: the game has no shared pictures.)
    let list = match HTTP.get(&url).call() {
        Ok(r) => r.into_string().ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).map(|v| read_list(&v)),
        Err(ureq::Error::Status(404, _)) => Some(HashMap::new()),
        Err(_) => None,
    };
    let ask: Vec<String> = {
        let mut games = GAMES.lock().unwrap_or_else(|e| e.into_inner());
        let g = games.entry(universe).or_default();
        g.reading = false;
        let Some(list) = list else { return }; // not reached: asked again at the next draw
        g.pics = list;
        g.read_at = Some(Instant::now());
        let ask: Vec<String> = wanted.into_iter().filter(|n| !g.pics.contains_key(&norm(n)) && !g.sent.contains(&norm(n))).take(NAMES_MAX).collect();
        g.sent.extend(ask.iter().map(|n| norm(n)));
        ask
    };
    super::VERSION.fetch_add(1, Ordering::AcqRel);
    if ask.is_empty() || game.is_empty() {
        return;
    }
    let body = json!({ "universe": universe, "game": game, "names": ask });
    let sent = HTTP.post(&format!("{}/itempics/want", bot_base())).set("Content-Type", "application/json").send_string(&body.to_string());
    if sent.is_err() {
        // (Sent again at the next reading.)
        let mut games = GAMES.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(g) = games.get_mut(&universe) {
            for n in body["names"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                g.sent.remove(&norm(n));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_compare_as_the_bot_does() {
        assert_eq!(key("Eye Bat #021"), "eye bat");
        assert_eq!(key("Katana [X1]"), "katana");
        assert_eq!(key("Rainbow  Mantaris"), "rainbow mantaris");
        assert_eq!(key("T-Rex (Shiny)"), "t rex");
        assert_eq!(key("#1"), "");
        assert_eq!(key("Ölfass"), "ölfass");
    }

    #[test]
    fn a_list_names_only_its_own_files() {
        let v = json!({ "universe": 1, "pics": { "cerberus": { "file": "p/ab.png", "page": "x" }, "bad": { "file": "../x" }, "none": {} } });
        let got = read_list(&v);
        assert_eq!(got.len(), 1);
        assert_eq!(got["cerberus"], format!("{}/p/ab.png", pics_base()));
    }
}
