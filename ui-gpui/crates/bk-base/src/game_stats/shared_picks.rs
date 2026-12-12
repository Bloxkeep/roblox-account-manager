//! What players track in each game, put together for everyone by Bloxkeep's bot (services/DiscordBot/worker/
//! statpicks.js). A PC tells the bot what it changed in a game's Customize from what it was given (numbers added or
//! renamed, numbers taken away or hidden), with the game's universe and the id it is counted online under, nothing about
//! an account, and only while the online count is on. Once enough PCs agree, the game's shared choice is read from
//! img.letanlex.id.vn/s/<universe>.json and stands in, for a game with no ready-made setup, while the player has set
//! nothing up: the collector reads it as the game's `u{universe}.json`, Bloxkeep's own finding staying on beside it.
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use super::setup::{Pick, Setup};
use crate::threads::Hold;

const PICS: &str = "https://img.letanlex.id.vn";
const BOT: &str = "https://bloxkeep-bot.bloxkeep-app.workers.dev";
/// A game's shared choice is read again after this long.
const FRESH: Duration = Duration::from_secs(3600);

fn pics_base() -> String {
    std::env::var("BLOXKEEP_PICS_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| PICS.to_owned())
}
fn bot_base() -> String {
    std::env::var("BLOXKEEP_HUB_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| BOT.to_owned())
}

static HTTP: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder().timeout(Duration::from_secs(12)).build());

/// A game's shared choice, as the bot writes it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Choice {
    #[serde(default)]
    pub stats: Vec<Pick>,
    #[serde(default)]
    pub hide: Vec<String>,
}

#[derive(Default)]
struct Game {
    choice: Option<Choice>,
    read_at: Option<Instant>,
    reading: bool,
}

static GAMES: LazyLock<Mutex<HashMap<i64, Game>>> = LazyLock::new(Default::default);
/// What was last told the bot for each game this run, so a save that changes nothing sends nothing.
static TOLD: LazyLock<Mutex<HashMap<i64, String>>> = LazyLock::new(Default::default);

/// Whether a path may leave this PC: under the player, and with no long run of digits (a frame named after the player's
/// own user id, MineNameplate_1234567890, would say who they are). The bot refuses the same.
pub fn path_ok(path: &str) -> bool {
    let mut run = 0;
    path.starts_with("Player/") && path.len() <= 300 && !path.contains(['\n', '\r']) && path.chars().all(|c| {
        run = if c.is_ascii_digit() { run + 1 } else { 0 };
        run < 7
    })
}

/// A game's shared choice, known now (None until read, or when it has none); reads it when not read in the last hour,
/// off this thread.
pub fn choice(universe: i64) -> Option<Choice> {
    if universe <= 0 {
        return None;
    }
    let mut games = GAMES.hold();
    let g = games.entry(universe).or_default();
    if g.read_at.is_none_or(|t| t.elapsed() > FRESH) && !g.reading && cfg!(not(any(test, feature = "shot"))) {
        g.reading = true;
        crate::threads::run(move || read(universe));
    }
    g.choice.clone()
}

/// What the bot's file for a game says, checked as the bot checks a say.
pub fn read_choice(v: &Value) -> Option<Choice> {
    let mut c: Choice = serde_json::from_value(v.clone()).ok()?;
    c.stats.retain(|p| path_ok(&p.path) && !p.name.trim().is_empty() && p.name.chars().count() <= super::setup::MOST_NAME);
    c.stats.truncate(super::setup::MOST_STATS);
    c.hide.retain(|p| path_ok(p));
    (!c.stats.is_empty() || !c.hide.is_empty()).then_some(c)
}

fn read(universe: i64) {
    // (No file is a 404: no shared choice for the game.)
    let got = match HTTP.get(&format!("{}/s/{universe}.json", pics_base())).call() {
        Ok(r) => Some(r.into_string().ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| read_choice(&v))),
        Err(ureq::Error::Status(404, _)) => Some(None),
        Err(_) => None,
    };
    let changed = {
        let mut games = GAMES.hold();
        let g = games.entry(universe).or_default();
        g.reading = false;
        let Some(choice) = got else { return }; // not reached: read again when next asked
        g.read_at = Some(Instant::now());
        let changed = g.choice != choice;
        g.choice = choice.clone();
        changed.then_some(choice)
    };
    if let Some(choice) = changed {
        super::setup::put_shared(universe, choice.as_ref());
        super::VERSION.fetch_add(1, Ordering::AcqRel);
    }
}

/// What a player's setup changed from what the place was given (`given`, its fresh setup): numbers added or renamed,
/// and numbers taken away or hidden. A setup taken whole from the Community is someone else's choice: none.
pub fn changes(setup: &Setup, given: &Setup) -> (Vec<Pick>, Vec<String>) {
    if setup.from.is_some() {
        return (Vec::new(), Vec::new());
    }
    // (How this PC shows a number, its total and where, is its own: only where it sits, its name and kind go.)
    let stats: Vec<Pick> = setup.stats.iter().map(Pick::core).filter(|p| path_ok(&p.path) && given.pick(&p.path).map(Pick::core).as_ref() != Some(p)).collect();
    let mut hide: Vec<String> = setup.hide.iter().filter(|p| path_ok(p) && !given.hide.contains(p)).cloned().collect();
    for p in &given.stats {
        if setup.pick(&p.path).is_none() && path_ok(&p.path) && !hide.contains(&p.path) {
            hide.push(p.path.clone());
        }
    }
    (stats, hide)
}

/// Tells the bot what this PC changed in a game (nothing changed takes back what it said before), off this thread;
/// only while the online count is on, and once per change.
pub fn tell(universe: i64, stats: Vec<Pick>, hide: Vec<String>) {
    if universe <= 0 || cfg!(any(test, feature = "shot")) || !crate::hooks::count_online() {
        return;
    }
    let body = json!({ "pc": super::hub::pc(), "universe": universe, "stats": stats, "hide": hide }).to_string();
    if TOLD.hold().get(&universe) == Some(&body) {
        return;
    }
    TOLD.hold().insert(universe, body.clone());
    crate::threads::run(move || {
        let sent = HTTP.post(&format!("{}/statpicks", bot_base())).set("Content-Type", "application/json").send_string(&body);
        if sent.is_err() {
            // (Told again at the next save.)
            TOLD.hold().remove(&universe);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_with_a_user_id_never_leaves() {
        assert!(path_ok("Player/leaderstats/Level"));
        assert!(path_ok("Player/PlayerGui/List/123456/Amount"));
        assert!(!path_ok("Player/PlayerGui/MineNameplate_1234567890/Value"));
        assert!(!path_ok("Workspace/Plot/Cash"));
    }

    #[test]
    fn only_what_the_player_changed_is_told() {
        let pick = |path: &str, name: &str| Pick::new(path, name, None);
        let mut given = Setup::new(1);
        given.stats = vec![pick("Player/a/Gems", "Gems"), pick("Player/a/Level", "Level")];
        let mut mine = given.clone();
        mine.stats = vec![pick("Player/a/Gems", "Diamonds"), pick("Player/a/Coins", "Coins")];
        mine.hide = vec!["Player/PlayerGui/FPS".into()];
        let (stats, hide) = changes(&mine, &given);
        assert_eq!(stats.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Diamonds", "Coins"]);
        assert_eq!(hide, ["Player/PlayerGui/FPS", "Player/a/Level"]);
        assert_eq!(changes(&given, &given), (Vec::new(), Vec::new()));
        mine.from = Some(7);
        assert_eq!(changes(&mine, &given), (Vec::new(), Vec::new()));
    }

    #[test]
    fn a_shared_file_is_checked() {
        let v = json!({ "universe": 5, "stats": [{ "path": "Player/a/Gems", "name": "Gems", "kind": "currency" }, { "path": "Player/x_12345678/V", "name": "Me" }], "hide": ["Player/a/FPS"] });
        let c = read_choice(&v).unwrap();
        assert_eq!(c.stats.len(), 1);
        assert_eq!(c.stats[0].kind.as_deref(), Some("currency"));
        assert!(read_choice(&json!({ "stats": [], "hide": [] })).is_none());
    }
}
