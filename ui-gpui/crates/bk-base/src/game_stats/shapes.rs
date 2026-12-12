//! What the collector saw in each game, told to Bloxkeep's bot (services/DiscordBot/rust/src/statpicks.rs,
//! /statshapes) so Bloxkeep can measure how it picks numbers on its own against every game its players play, with
//! what they changed in Customize (shared_picks.rs) as the answer. Only while the online count is on, like
//! shared_picks. Nothing about an account leaves: a line whose path or name holds an account's name or id is left
//! out, as are other players' rows and paths with a long run of digits; words a value holds never go, a number goes
//! rounded to three digits.
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use super::setup::{self, Seen, SeenNow};
use crate::threads::Hold;

const BOT: &str = "https://bloxkeep-bot.bloxkeep-app.workers.dev";
/// How often the seen lists are looked at; a game's list goes at most this often.
const EVERY: Duration = Duration::from_secs(600);
/// Lines of one game at most (the bot refuses more).
const MOST: usize = 240;

fn bot_base() -> String {
    std::env::var("BLOXKEEP_HUB_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| BOT.to_owned())
}

static HTTP: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder().timeout(Duration::from_secs(15)).build());
/// Each place's seen list last told, by the time the collector wrote it.
static TOLD: LazyLock<Mutex<HashMap<i64, i64>>> = LazyLock::new(Default::default);
static STARTED: AtomicBool = AtomicBool::new(false);

/// A number with three digits kept: 20,724,381,553 is 20,700,000,000.
fn rounded(x: f64) -> f64 {
    if x == 0. || !x.is_finite() {
        return x;
    }
    let digits = 3 - 1 - x.abs().log10().floor() as i32;
    let scale = 10f64.powi(digits);
    (x * scale).round() / scale
}

/// Whether `text` holds one of `marks` (accounts' names, lower-case, and ids), as a whole or inside a longer word.
fn names_someone(text: &str, marks: &[String]) -> bool {
    let lower = text.to_lowercase();
    marks.iter().any(|m| lower.contains(m.as_str()))
}

/// One seen line as it is told, or None when it must not leave.
fn line(s: &Seen, marks: &[String]) -> Option<Value> {
    if s.others || !super::shared_picks::path_ok(&s.path) || names_someone(&s.path, marks) || names_someone(&s.name, marks) {
        return None;
    }
    let holds = match (s.value, s.text.as_str()) {
        (Some(_), _) => "n",
        (None, "true" | "false") => "b",
        _ => "t",
    };
    let name: String = s.name.chars().take(48).collect();
    Some(json!({
        "p": s.path,
        "n": name,
        "f": if s.from == "screen" { "s" } else { "v" },
        "k": holds,
        "x": s.value.map(rounded),
        "v": s.visible,
        "m": s.moved,
        "a": s.auto,
        "d": s.found,
    }))
}

/// What is told for a place's seen list.
fn body(place: i64, universe: i64, seen: &SeenNow, marks: &[String]) -> Value {
    let lines: Vec<Value> = seen.stats.iter().filter_map(|s| line(s, marks)).take(MOST).collect();
    json!({ "pc": super::hub::pc(), "universe": universe, "place": place, "shapes": lines })
}

/// The accounts' names and ids, lower-case, that a line must not hold.
fn marks() -> Vec<String> {
    super::with(|st| {
        let mut out: Vec<String> = Vec::new();
        for accounts in st.games.values() {
            for (id, a) in accounts {
                if *id > 0 {
                    out.push(id.to_string());
                }
                if a.name.chars().count() >= 3 {
                    out.push(a.name.to_lowercase());
                }
            }
        }
        out.sort();
        out.dedup();
        out
    })
}

/// The places with a seen list, from the setups folder.
fn places() -> Vec<i64> {
    let Ok(dir) = std::fs::read_dir(setup::dir()) else { return Vec::new() };
    dir.filter_map(|e| e.ok()?.file_name().to_str()?.strip_prefix("seen-")?.strip_suffix(".json")?.parse().ok()).collect()
}

/// One look: every place whose seen list changed since it was last told goes, one after another.
fn round() {
    if !crate::hooks::count_online() {
        return;
    }
    let marks = marks();
    for place in places() {
        let Some(universe) = setup::universe_of(place) else { continue };
        let Some(seen) = setup::seen(place) else { continue };
        if TOLD.hold().get(&place) == Some(&seen.at) {
            continue;
        }
        let body = body(place, universe, &seen, &marks);
        if body["shapes"].as_array().is_none_or(Vec::is_empty) {
            continue;
        }
        let sent = HTTP.post(&format!("{}/statshapes", bot_base())).set("Content-Type", "application/json").send_string(&body.to_string());
        if sent.is_ok() {
            TOLD.hold().insert(place, seen.at);
        }
    }
}

/// Starts the looks, once a run.
pub fn start() {
    if cfg!(any(test, feature = "shot")) || STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut last: Option<SystemTime> = None;
    let _ = crate::threads::keep("game-shapes", move || {
        if last.is_none_or(|t| t.elapsed().map_or(true, |e| e >= EVERY)) {
            last = Some(SystemTime::now());
            round();
        }
        std::thread::sleep(Duration::from_secs(30));
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(path: &str, name: &str, value: Option<f64>) -> Seen {
        Seen { path: path.into(), name: name.into(), from: "value".into(), value, ..Default::default() }
    }

    #[test]
    fn numbers_go_rounded_words_never() {
        assert_eq!(rounded(20_724_381_553.), 20_700_000_000.);
        assert_eq!(rounded(1_211_702_436.), 1_210_000_000.);
        assert_eq!(rounded(0.04567), 0.0457);
        let mut s = seen("Player/Data/Race", "Race", None);
        s.text = "Mink".into();
        let l = line(&s, &[]).unwrap();
        assert_eq!(l["k"], "t");
        assert!(!l.to_string().contains("Mink"));
    }

    #[test]
    fn nothing_naming_an_account_leaves() {
        let marks = vec!["noober".to_owned(), "1211702436".to_owned()];
        assert!(line(&seen("Player/Plot/NooberMan_VN/Cash", "Cash", Some(5.)), &marks).is_none());
        assert!(line(&seen("Player/PlayerGui/Tag/Title", "noober's base", Some(5.)), &marks).is_none());
        assert!(line(&seen("Player/PlayerGui/MineNameplate_1211702436/Value", "Value", Some(5.)), &marks).is_none());
        let mut other = seen("Player/Dominations/ziere042", "ziere042", Some(3.));
        other.others = true;
        assert!(line(&other, &marks).is_none());
        assert!(line(&seen("Player/leaderstats/Money", "Money", Some(5.)), &marks).is_some());
    }
}
