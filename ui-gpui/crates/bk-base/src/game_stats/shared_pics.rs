//! Pictures for the things in a game's inventory that the game gave no picture for (or only a private one), shared by
//! everyone through Bloxkeep's bot (services/DiscordBot/rust/src/itempics.rs): the game's list of names → pictures is
//! read from img.letanlex.id.vn/u/<universe>.json now and then, and every name it lacks is sent to the bot as soon as a
//! bag shows it (the game's universe and name and the things' names, nothing about the account). The bot answers with
//! the pictures it already has for them and how many it is still looking for; while some are, they are asked again a
//! few times (CHECKS), so a picture found meanwhile shows without waiting for the list. Kept in memory only: the
//! pictures themselves go through the app's picture cache like any other.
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
/// While the bot is still looking for names sent, they are asked again this long after they were sent, then left to
/// the list's next reading.
const CHECKS: [u64; 4] = [5, 15, 30, 60];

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
    /// A call to the bot on its way (one at a time per game).
    asking: bool,
    /// Names already sent to the bot this run (as compared).
    sent: HashSet<String>,
    /// Names the bot said it is still looking for: as compared → as sent.
    waiting: HashMap<String, String>,
    /// The checks of `waiting` running (one at a time per game).
    checking: bool,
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

/// What the bot's list for a game (or its answer to the names sent) says: name → picture address.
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

/// The names among `wanted` to send now: not in the list, not sent this run, each once.
fn to_send(g: &Game, wanted: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in wanted {
        let k = norm(n);
        if !k.is_empty() && !g.pics.contains_key(&k) && !g.sent.contains(&k) && !out.iter().any(|o| norm(o) == k) {
            out.push(n.clone());
        }
    }
    out
}

/// What the bot's answer adds: its pictures go in the list, the names it still looks for in `waiting`, the others
/// (found, or looked for too often) out of it. An answer with no `waiting` (an older bot) leaves nothing waiting.
fn take_answer(g: &mut Game, asked: &[String], answer: &Value) -> bool {
    let found = read_list(answer);
    let new = found.keys().any(|k| !g.pics.contains_key(k));
    g.pics.extend(found);
    let still = answer.get("waiting").and_then(Value::as_u64).unwrap_or(0) > 0;
    for n in asked {
        let k = norm(n);
        if still && !g.pics.contains_key(&k) {
            g.waiting.insert(k, n.clone());
        } else {
            g.waiting.remove(&k);
        }
    }
    new
}

/// The shared pictures known now for `names` (thing name → address), for the game `universe` called `game`. Reads the
/// game's list when not read in the last hour, and sends the names it lacks to the bot as soon as they show (a bag
/// opened after another of the same game needn't wait for the list to age); both off this thread, the page drawn again
/// when pictures come in (game_stats::version).
pub fn pictures(universe: i64, game: &str, names: &[&str]) -> HashMap<String, String> {
    if universe <= 0 || names.is_empty() {
        return HashMap::new();
    }
    let mut games = GAMES.lock().unwrap_or_else(|e| e.into_inner());
    let g = games.entry(universe).or_default();
    let out: HashMap<String, String> = names.iter().filter_map(|n| Some((n.to_string(), g.pics.get(&key(n))?.clone()))).collect();
    let game = game.trim().to_owned();
    let stale = g.read_at.is_none_or(|t| t.elapsed() > FRESH);
    if stale && !g.reading {
        g.reading = true;
        crate::threads::run(move || read_list_of(universe));
        return out; // (the names go once the list is in, so none it has is sent)
    }
    if g.reading || g.asking || game.is_empty() {
        return out;
    }
    let wanted: Vec<String> = names.iter().map(|n| bare(n)).collect();
    let send = to_send(g, &wanted);
    if !send.is_empty() {
        g.asking = true;
        g.sent.extend(send.iter().map(|n| norm(n)));
        drop(games);
        crate::threads::run(move || ask(universe, game, send));
    }
    out
}

fn read_list_of(universe: i64) {
    let url = format!("{}/u/{universe}.json", pics_base());
    // (No list yet is a 404: the game has no shared pictures.)
    let list = match HTTP.get(&url).call() {
        Ok(r) => r.into_string().ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).map(|v| read_list(&v)),
        Err(ureq::Error::Status(404, _)) => Some(HashMap::new()),
        Err(_) => None,
    };
    let mut games = GAMES.lock().unwrap_or_else(|e| e.into_inner());
    let g = games.entry(universe).or_default();
    g.reading = false;
    let Some(list) = list else { return }; // not reached: read again at the next draw
    // (Pictures the bot answered with since stay: the list may be behind them in Cloudflare's cache.)
    g.pics.extend(list);
    g.read_at = Some(Instant::now());
    // (Names the bot hasn't found by now may go again: it looks for one a few times over days.)
    if !g.checking {
        g.sent.clear();
    }
    drop(games);
    super::VERSION.fetch_add(1, Ordering::AcqRel);
}

/// One call to the bot with `names` (at most NAMES_MAX a call); None when it couldn't be made.
fn call_bot(universe: i64, game: &str, names: &[String]) -> Option<Value> {
    let body = json!({ "universe": universe, "game": game, "names": names });
    let r = HTTP.post(&format!("{}/itempics/want", bot_base())).set("Content-Type", "application/json").send_string(&body.to_string()).ok()?;
    r.into_string().ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
}

/// A game's private pictures kept by the bot for everyone: of `ids`, the ones it has, each with its address (asked in
/// one call; none when the bot can't be reached).
pub fn kept_assets(ids: &[i64]) -> HashMap<i64, String> {
    let mut out = HashMap::new();
    for part in ids.chunks(100) {
        let body = json!({ "ask": part });
        let Ok(r) = HTTP.post(&format!("{}/itempics/assets", bot_base())).set("Content-Type", "application/json").send_string(&body.to_string()) else { break };
        let Some(answer) = r.into_string().ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { break };
        for id in answer.get("have").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64) {
            out.insert(id, format!("{}/a/{id}", pics_base()));
        }
    }
    out
}

/// Tells the bot where Roblox keeps private pictures this app was given (asset id → the address on Roblox's own
/// servers): it fetches each from there itself and keeps it for everyone. Nothing about the account goes.
pub fn give_assets(got: &[(i64, String)]) {
    for part in got.chunks(100) {
        let give: Vec<Value> = part.iter().map(|(id, url)| json!({ "id": id, "url": url })).collect();
        let body = json!({ "give": give });
        if HTTP.post(&format!("{}/itempics/assets", bot_base())).set("Content-Type", "application/json").send_string(&body.to_string()).is_err() {
            break;
        }
    }
}

/// Sends `names` (in calls of NAMES_MAX), takes what the bot answers, and starts the checks while it still looks.
fn ask(universe: i64, game: String, names: Vec<String>) {
    let mut changed = false;
    for part in names.chunks(NAMES_MAX) {
        let answer = call_bot(universe, &game, part);
        let mut games = GAMES.lock().unwrap_or_else(|e| e.into_inner());
        let g = games.entry(universe).or_default();
        match answer {
            Some(a) => changed |= take_answer(g, part, &a),
            // (Sent again at the next draw.)
            None => part.iter().for_each(|n| {
                g.sent.remove(&norm(n));
            }),
        }
    }
    let check = {
        let mut games = GAMES.lock().unwrap_or_else(|e| e.into_inner());
        let g = games.entry(universe).or_default();
        g.asking = false;
        let start = !g.waiting.is_empty() && !g.checking;
        g.checking |= start;
        start
    };
    if changed {
        super::VERSION.fetch_add(1, Ordering::AcqRel);
    }
    if check {
        check_waiting(universe, game);
    }
}

/// Asks again for the names the bot is still looking for, at CHECKS seconds, until none waits.
fn check_waiting(universe: i64, game: String) {
    let started = Instant::now();
    for at in CHECKS {
        std::thread::sleep(Duration::from_secs(at).saturating_sub(started.elapsed()));
        let names: Vec<String> = {
            let games = GAMES.lock().unwrap_or_else(|e| e.into_inner());
            games.get(&universe).map(|g| g.waiting.values().cloned().collect()).unwrap_or_default()
        };
        if names.is_empty() {
            break;
        }
        let mut changed = false;
        for part in names.chunks(NAMES_MAX) {
            if let Some(a) = call_bot(universe, &game, part) {
                let mut games = GAMES.lock().unwrap_or_else(|e| e.into_inner());
                changed |= take_answer(games.entry(universe).or_default(), part, &a);
            }
        }
        if changed {
            super::VERSION.fetch_add(1, Ordering::AcqRel);
        }
    }
    let mut games = GAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(g) = games.get_mut(&universe) {
        g.checking = false;
        // (What is still waiting stays sent: it goes again after the list's next reading, an hour on.)
        g.waiting.clear();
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
    fn names_go_once_and_not_when_the_list_has_them() {
        let mut g = Game::default();
        g.pics.insert("cerberus".into(), "x".into());
        let wanted: Vec<String> = ["Cerberus", "Eye Bat", "eye  bat", "Owl"].iter().map(|s| s.to_string()).collect();
        assert_eq!(to_send(&g, &wanted), vec!["Eye Bat".to_string(), "Owl".to_string()]);
        g.sent.insert("owl".into());
        assert_eq!(to_send(&g, &wanted), vec!["Eye Bat".to_string()]);
    }

    #[test]
    fn an_answer_fills_the_list_and_what_waits() {
        let mut g = Game::default();
        let asked: Vec<String> = ["Eye Bat", "Owl"].iter().map(|s| s.to_string()).collect();
        let a = json!({ "queued": 1, "waiting": 1, "pics": { "eye bat": { "file": "p/aa.png", "page": "x" } } });
        assert!(take_answer(&mut g, &asked, &a));
        assert_eq!(g.pics["eye bat"], format!("{}/p/aa.png", pics_base()));
        assert_eq!(g.waiting.keys().collect::<Vec<_>>(), vec!["owl"]);
        // (Found the next time: nothing waits.)
        let b = json!({ "queued": 0, "waiting": 0, "pics": { "owl": { "file": "p/bb.png" } } });
        assert!(take_answer(&mut g, &["Owl".to_string()], &b));
        assert!(g.waiting.is_empty());
        // (An older bot answers queued only: nothing is left waiting.)
        assert!(!take_answer(&mut g, &["Cat".to_string()], &json!({ "queued": 1 })));
        assert!(g.waiting.is_empty());
    }

    #[test]
    fn a_list_names_only_its_own_files() {
        let v = json!({ "universe": 1, "pics": { "cerberus": { "file": "p/ab.png", "page": "x" }, "bad": { "file": "../x" }, "none": {} } });
        let got = read_list(&v);
        assert_eq!(got.len(), 1);
        assert_eq!(got["cerberus"], format!("{}/p/ab.png", pics_base()));
    }
}
