// How many people have Bloxkeep open right now. While open, the app beats POST /online/ping every minute (further apart
// when many have it open) with an id made from that PC (scrambled so it leads back to nothing, the same after a
// reinstall), its version and language, and says goodbye as it closes. Online = a beat within 1.5 gaps and a minute;
// the id is forgotten once they aren't. No IP address and no history of who was online when: only each day's peak, and
// how many different PCs had it open (ids scrambled with a key made for that day; the list and the key go with the day).
// Seen with /online (worker.rs), its dashboard (dashboard_page), and as a count in the bot's status (texts.rs presence_lines).
use crate::js::{self, obj};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

/** How often the app says it's open while few have it open (the app does what each answer says: changed here alone). */
pub const BEAT_SECONDS: f64 = 60.0;
// Beats a day the bot takes at most: with more online they come further apart (beat_every), so they and the bot's own work
// stay within Cloudflare's free plan (100,000 requests, and as many rows written, a day for the whole account). Past that,
// the bot itself would stop answering (slash commands, the app's Discord button) until the next day.
pub const BEAT_BUDGET: f64 = 40_000.0;
/** The longest the app is told to wait between beats (about 10,000 online); it never waits longer, whatever it's told. */
pub const MAX_BEAT_SECONDS: f64 = 6.0 * 3600.0;
/** Online until one and a half gaps and a minute after a beat: one that comes late, or once tried again, still counts. */
pub const GRACE: f64 = 1.5;
/** What of a PC's beat the online table keeps beside its id (gateway/mod.rs), so a restart brings back what it plays:
 *  gone with the row once the PC stops counting as open. */
pub const KEPT: &[&str] = &["games", "alts", "name", "theme", "watching", "since"];
pub const GRACE_SLACK_SECONDS: f64 = 60.0;

/** Seconds between beats with this many online: a minute up to about 27 online, then further apart. */
pub fn beat_every(online: f64, budget: Option<f64>) -> f64 {
    let budget = budget.unwrap_or(BEAT_BUDGET);
    js::min(MAX_BEAT_SECONDS, js::max(BEAT_SECONDS, (online * 86_400.0 / budget).ceil()))
}
/** Days run on Vietnam's time (UTC+7, no summer time), the developer's. */
const DAY_OFFSET: f64 = 7.0 * 3600_000.0;
pub const DAYS_SHOWN: usize = 30;

pub fn day_of(ms: f64) -> String {
    js::cut(&js::iso(ms + DAY_OFFSET), 10)
}

/** An id scrambled with the day's key (HMAC-SHA-256, 32 hex digits): the same all day, nothing to go back from. */
pub fn scramble(key: &str, id: &str) -> String {
    js::hmac_sha256(key.as_bytes(), id.as_bytes())[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/** How long a PC has had Bloxkeep, as the app says it (its data folder's age): a day, a week, longer. */
pub const AGES: [&str; 3] = ["new", "week", "old"];
/** The app's languages (ui-gpui/src/lang.rs ALL), each named in its own words on the dashboard; anything else counts as English. */
pub const LANGS: [(&str, &str); 16] = [
    ("en", "English"),
    ("vi", "Tiếng Việt"),
    ("es", "Español"),
    ("pt", "Português (Brasil)"),
    ("id", "Bahasa Indonesia"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("ru", "Русский"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("tr", "Türkçe"),
    ("pl", "Polski"),
    ("th", "ไทย"),
    ("lo", "ລາວ"),
    ("fil", "Filipino"),
    ("ms", "Bahasa Melayu"),
];
/** How long they'd had it, in the developers' /online lines. */
fn age_words(a: &str) -> &'static str {
    match a {
        "new" => "had it a day",
        "week" => "a week",
        _ => "longer",
    }
}
/** Why someone removed Bloxkeep, as its uninstaller's buttons say it: after "It didn't work", what didn't (signin,
 * launch, antivirus; "Something else" there, or an uninstaller before 1.0.18, says broken). */
pub const WHY: [&str; 7] = ["broken", "signin", "launch", "antivirus", "unneeded", "hard", "other"];

// What a beat may also say of the PC's play (Settings › Privacy, with the online count; app 1.0.19 on): the games its
// accounts are in now (Roblox universes), how many of its accounts are running, its accounts dropped out since the last
// beat and why, and, only if it joined the alts board, its name there. Never an account. Kept in memory alone: what's
// shown is the sums ("Playing now", the radar, the board), none of it written down.
/** Why an account dropped out, for the radar: kicked by the game, connection lost, server shut down, couldn't join. */
pub const DROPS: [&str; 4] = ["kick", "lost", "shutdown", "join"];

/** Where a PC's updating stands, as the app's beat says it (App::update_state): on the version out, downloading one,
 * one waiting to install, GitHub's hourly limit, the download stopped by its antivirus, offline, another failure, a copy
 * that can't update itself, updates turned off, an update that failed to start. */
pub const UPDATES: [&str; 10] = ["current", "getting", "waiting", "limit", "blocked", "offline", "error", "none", "off", "failed"];
/** A name on the alts board: 2 to 20 letters, digits, spaces, dots, dashes, underscores, starting with a letter or digit. */
fn board_name(s: &str) -> bool {
    static BOARD: OnceLock<Regex> = OnceLock::new();
    BOARD.get_or_init(|| Regex::new(r"^[\p{L}\p{N}][\p{L}\p{N} ._-]{1,19}$").unwrap()).is_match(s)
}
pub const GAMES_MAX: usize = 20;
pub const DROPS_MAX: usize = 20;
pub const ALTS_MAX: f64 = 500.0;
/** A game shows with at least this many PCs on it, a radar line with this many PCs dropped there the same way (fewer
 * would point at someone); the radar looks this far back. */
pub const GAME_MIN: f64 = 3.0;
pub const RADAR_MIN: f64 = 3.0;
pub const RADAR_MINUTES: f64 = 15.0;
pub const GAMES_SHOWN: usize = 12;
pub const BOARD_SHOWN: usize = 10;
/** The theme the app is in (app 1.0.21 on), for "Popular" in its theme picker: one of Bloxkeep's own by id; a custom
 * theme or "follow Windows" isn't sent. Shown with at least THEME_MIN PCs in it, the THEMES_SHOWN most used. */
fn theme_id(s: &str) -> bool {
    static THEME: OnceLock<Regex> = OnceLock::new();
    THEME.get_or_init(|| Regex::new("^[a-z][a-z0-9-]{0,39}$").unwrap()).is_match(s)
}
pub const THEME_MIN: f64 = 2.0;
pub const THEMES_SHOWN: usize = 8;

/** Number.isSafeInteger(v) */
pub fn safe_integer(v: &Value) -> Option<f64> {
    let x = v.as_f64()?;
    (x.fract() == 0.0 && x.abs() <= 9007199254740991.0).then_some(x)
}

fn ids(list: &Value, max: usize) -> Value {
    let Some(list) = list.as_array() else { return json!([]) };
    let mut seen: Vec<f64> = Vec::new();
    for x in list.iter().filter_map(safe_integer).filter(|x| *x > 0.0) {
        if !seen.contains(&x) {
            seen.push(x);
        }
    }
    Value::Array(seen.into_iter().take(max).map(js::n).collect())
}

/** A version as the app (or its uninstaller) says it: 1.0.23 or 1.0.23-alpha.4. */
fn version_of(v: &Value) -> Value {
    static VERSION: OnceLock<Regex> = OnceLock::new();
    match v.as_str() {
        Some(s) if VERSION.get_or_init(|| Regex::new(r"^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$").unwrap()).is_match(s) && js::len16(s) <= 30 => v.clone(),
        _ => Value::Null,
    }
}

/** list.includes(v): the same string. */
fn one_of(list: &[&str], v: &Value) -> bool {
    v.as_str().is_some_and(|s| list.contains(&s))
}

/** What the app sent, checked: { id, app, lang, first, age, games, alts, drops, name, theme } or { id, gone: true, removed,
 * why, age, app }; None for anything else. first: a new install's first beat; removed: its uninstaller saying so, with
 * how long the PC had Bloxkeep and the version removed (uninstallers from 1.0.23 on; null before). */
pub fn read_beat(body: &Value) -> Option<Value> {
    static ID: OnceLock<Regex> = OnceLock::new();
    static SPACES: OnceLock<Regex> = OnceLock::new();
    let at = |k: &str| body.get(k).unwrap_or(&js::NULL);
    let id = at("id").as_str().map(|s| s.to_lowercase()).unwrap_or_default();
    if !ID.get_or_init(|| Regex::new("^[0-9a-f]{32}$").unwrap()).is_match(&id) {
        return None;
    }
    if at("gone") == &Value::Bool(true) {
        let removed = at("removed") == &Value::Bool(true);
        return Some(obj(vec![
            ("id", Value::String(id)),
            ("gone", Value::Bool(true)),
            ("removed", Value::Bool(removed)),
            ("why", if removed && one_of(&WHY, at("why")) { at("why").clone() } else { Value::Null }),
            ("age", if removed && one_of(&AGES, at("age")) { at("age").clone() } else { Value::Null }),
            ("app", if removed { version_of(at("app")) } else { Value::Null }),
        ]));
    }
    let app = version_of(at("app"));
    if app.is_null() {
        return None;
    }
    let name = match at("board").as_str() {
        Some(b) => js::trim(&SPACES.get_or_init(|| Regex::new(&format!("[{}]+", js::S)).unwrap()).replace_all(&js::normalize(b, "NFC"), " ")).to_string(),
        None => String::new(),
    };
    // Object.hasOwn(LANGS, language) reads the language as a property name: its text (an array ['vi'] is "vi").
    let lang = match body.get("language") {
        Some(l) if LANGS.iter().any(|(k, _)| *k == js::string(l)) => l.clone(),
        _ => Value::String("en".into()),
    };
    let alts = match safe_integer(at("alts")) {
        Some(a) => js::n(js::min(js::max(a, 0.0), ALTS_MAX)),
        None => js::n(0.0),
    };
    let drops: Vec<Value> = at("drops")
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter(|d| safe_integer(js::get(d, "game")).is_some_and(|g| g > 0.0) && one_of(&DROPS, js::get(d, "why")))
        .take(DROPS_MAX)
        .map(|d| obj(vec![("game", js::get(d, "game").clone()), ("why", js::get(d, "why").clone())]))
        .collect();
    let theme = match at("theme").as_str() {
        Some(t) if theme_id(t) && t != "custom" && t != "system" => Value::String(t.into()),
        _ => Value::Null,
    };
    Some(obj(vec![
        ("id", Value::String(id)),
        ("app", app),
        ("lang", lang),
        ("first", Value::Bool(at("first") == &Value::Bool(true))),
        // A first beat from a PC that had Bloxkeep before and removed it (the app's own note says; nothing kept here).
        ("back", Value::Bool(at("first") == &Value::Bool(true) && at("back") == &Value::Bool(true))),
        ("age", if one_of(&AGES, at("age")) { at("age").clone() } else { Value::Null }),
        ("games", ids(at("games"), GAMES_MAX)),
        ("alts", alts),
        ("drops", Value::Array(drops)),
        ("name", if board_name(&name) { Value::String(name) } else { Value::Null }),
        ("theme", theme),
        // Watch remotely on (its private link is up): counted; the link itself is never sent.
        ("watching", Value::Bool(at("watching") == &Value::Bool(true))),
        ("update", if one_of(&UPDATES, at("update")) { at("update").clone() } else { Value::Null }),
    ]))
}

/** A value as a template writes it. */
fn text_of(v: &Value) -> String {
    js::string(v)
}

/** x ?? d */
fn or<'a>(v: &'a Value, d: &'a Value) -> &'a Value {
    if v.is_null() {
        d
    } else {
        v
    }
}

/**
 * What the apps are told back with each beat, and /online shows: the games Bloxkeep's users play now (with at least
 * GAME_MIN PCs on each), the radar (a game where RADAR_MIN PCs or more dropped out the same way in the last
 * RADAR_MINUTES), the PCs running the most accounts that joined the board, how many accounts run in all, and the themes
 * the apps are in (with at least THEME_MIN PCs in each, most first). here: id → { games, alts, name, theme }; drops:
 * [{ id, game, why, at }]; names: universe (as text) → { name, place }.
 */
pub fn community_of(here: &Map<String, Value>, drops: &[Value], names: &Map<String, Value>, now: f64, min: &Value) -> Value {
    let min_of = |k: &str, d: f64| match js::get(min, k) {
        Value::Null => d,
        v => js::number(v),
    };
    let game_min = min_of("game", GAME_MIN);
    let radar_min = min_of("radar", RADAR_MIN);
    let theme_min = min_of("theme", THEME_MIN);
    let named = |u: &Value| {
        let known = names.get(&text_of(u)).unwrap_or(&js::NULL);
        obj(vec![("game", u.clone()), ("name", js::get(known, "name").clone()), ("place", js::get(known, "place").clone())])
    };
    let zero = js::n(0.0);
    let mut playing: Vec<(Value, f64)> = Vec::new();
    let mut in_theme: Vec<(String, f64)> = Vec::new();
    let mut alts = 0.0;
    for h in here.values() {
        alts += js::number(or(js::get(h, "alts"), &zero));
        let theme = js::get(h, "theme");
        if js::truthy(theme) {
            let t = text_of(theme);
            match in_theme.iter_mut().find(|(k, _)| *k == t) {
                Some(e) => e.1 += 1.0,
                None => in_theme.push((t, 1.0)),
            }
        }
        for u in js::get(h, "games").as_array().cloned().unwrap_or_default() {
            let x = js::number(&u);
            match playing.iter_mut().find(|(k, _)| js::number(k) == x) {
                Some(e) => e.1 += 1.0,
                None => playing.push((u, 1.0)),
            }
        }
    }
    let mut games: Vec<(Value, f64)> = playing.into_iter().filter(|(_, n)| *n >= game_min).collect();
    games.sort_by(|a, b| js::order(b.1 - a.1).then(js::order(js::number(&a.0) - js::number(&b.0))));
    let games: Vec<Value> = games
        .into_iter()
        .take(GAMES_SHOWN)
        .map(|(u, n)| {
            let mut g = named(&u);
            g["pcs"] = js::n(n);
            g
        })
        .collect();
    let since = now - RADAR_MINUTES * 60_000.0;
    let mut hit: Vec<(String, Vec<Value>)> = Vec::new();
    for d in drops {
        if js::number(js::get(d, "at")) >= since {
            let key = format!("{}|{}", text_of(js::get(d, "game")), text_of(js::get(d, "why")));
            let id = js::get(d, "id").clone();
            match hit.iter_mut().find(|(k, _)| *k == key) {
                Some(e) => {
                    if !e.1.contains(&id) {
                        e.1.push(id)
                    }
                }
                None => hit.push((key, vec![id])),
            }
        }
    }
    let mut radar: Vec<(String, Vec<Value>)> = hit.into_iter().filter(|(_, pcs)| pcs.len() as f64 >= radar_min).collect();
    radar.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
    let radar: Vec<Value> = radar
        .into_iter()
        .map(|(k, pcs)| {
            let mut parts = k.split('|');
            let u = parts.next().unwrap_or("");
            let why = parts.next().map(|w| Value::String(w.into())).unwrap_or(Value::Null);
            let mut r = named(&js::n(js::number_of(u)));
            r["why"] = why;
            r["pcs"] = Value::from(pcs.len());
            r["minutes"] = js::n(RADAR_MINUTES);
            r
        })
        .collect();
    let mut board: Vec<(&String, &Value)> = here.iter().filter(|(_, h)| js::truthy(js::get(h, "name")) && js::number(js::get(h, "alts")) > 0.0).collect();
    board.sort_by(|a, b| {
        js::order(js::number(js::get(b.1, "alts")) - js::number(js::get(a.1, "alts")))
            .then(js::order(js::number(or(js::get(a.1, "since"), &zero)) - js::number(or(js::get(b.1, "since"), &zero))))
    });
    let mut themes: Vec<(String, f64)> = in_theme.into_iter().filter(|(_, n)| *n >= theme_min).collect();
    themes.sort_by(|a, b| js::order(b.1 - a.1).then(if a.0 < b.0 { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater }));
    let themes: Vec<Value> = themes.into_iter().take(THEMES_SHOWN).map(|(id, n)| obj(vec![("id", Value::String(id)), ("pcs", js::n(n))])).collect();
    obj(vec![
        ("pcs", Value::from(here.len())),
        ("alts", js::n(alts)),
        ("games", Value::Array(games)),
        ("radar", Value::Array(radar)),
        ("themes", Value::Array(themes)),
        ("board", Value::Array(board.iter().take(BOARD_SHOWN).map(|(_, h)| obj(vec![("name", js::get(h, "name").clone()), ("alts", js::get(h, "alts").clone())])).collect())),
        ("ranked", Value::Array(board.iter().map(|(id, _)| Value::String((*id).clone())).collect())),
    ])
}

/** The dashboard's key, made from the bot's token: only the link /online gives opens it, and a new token changes it. */
pub fn dashboard_key(token: Option<&str>) -> Option<String> {
    let token = token.filter(|t| !t.is_empty())?;
    let mac = js::hmac_sha256(token.as_bytes(), b"bloxkeep-online");
    Some(js::base64(&mac[..18]).replace('+', "-").replace('/', "_"))
}

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
fn why_words(k: &str) -> Option<&'static str> {
    Some(match k {
        "broken" => "didn't work",
        "signin" => "couldn't sign in",
        "launch" => "Roblox didn't open",
        "antivirus" => "antivirus",
        "unneeded" => "not needed",
        "hard" => "too hard",
        "other" => "other",
        _ => return None,
    })
}

/** new Date(`${day}T00:00:00Z`).getUTCDay(), None for a day that isn't one. */
fn weekday(day: &str) -> Option<usize> {
    let b = day.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !day.bytes().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    let (y, m, d): (i64, i64, i64) = (day[..4].parse().ok()?, day[5..7].parse().ok()?, day[8..].parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days from 1970-01-01 (a Thursday), by the civil calendar; a 31st in a shorter month runs on as Date does.
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days + 4).rem_euclid(7) as usize)
}

// The last 7 days as a bar chart drawn by QuickChart (quickchart.io, Chart.js) from those numbers alone: each day's peak
// (darker bars) and its people (different PCs, brighter), each number over its bar, on Discord's dark grey.
pub fn week_chart(days: &[Value], today: &Value) -> String {
    let week = &days[days.len().saturating_sub(7)..];
    let label = |d: &Value| {
        let day = js::get(d, "day");
        if day == today {
            return "Today".to_string();
        }
        let text = text_of(day);
        let name = weekday(&text).map(|w| WEEKDAYS[w]).unwrap_or("undefined");
        format!("{name} {}", js::num_str(js::number_of(&js::slice(&text, 8, None))))
    };
    let field = |k: &str| Value::Array(week.iter().map(|d| js::get(d, k).clone()).collect());
    let chart = json!({
        "type": "bar",
        "data": {
            "labels": week.iter().map(label).collect::<Vec<_>>(),
            "datasets": [
                { "label": "Most at once", "data": field("peak"), "backgroundColor": "#3f6f52", "borderRadius": 6, "barPercentage": 0.8 },
                // A day from before people were counted has no bar.
                { "label": "People that day", "data": field("people"), "backgroundColor": "#23a55a", "borderRadius": 6, "barPercentage": 0.8 },
            ],
        },
        "options": {
            "layout": { "padding": { "top": 26, "left": 8, "right": 8, "bottom": 4 } },
            "plugins": {
                "legend": { "display": true, "position": "bottom", "labels": { "color": "#b5bac1", "boxWidth": 12, "font": { "size": 12 } } },
                "datalabels": { "anchor": "end", "align": "end", "color": "#f2f3f5", "font": { "size": 12, "weight": "bold" } },
            },
            "scales": { "x": { "grid": { "display": false }, "border": { "display": false }, "ticks": { "color": "#949ba4", "font": { "size": 12 } } }, "y": { "display": false, "beginAtZero": true } },
        },
    });
    format!("https://quickchart.io/chart?v=4&w=640&h=240&devicePixelRatio=2&bkg={}&c={}", js::encode_uri_component("#2b2d31"), js::encode_uri_component(&js::stringify(&chart)))
}

fn radar_words(k: &str) -> Option<&'static str> {
    Some(match k {
        "kick" => "kicked by the game",
        "lost" => "lost connection",
        "shutdown" => "server shut down",
        "join" => "couldn't join",
        _ => return None,
    })
}
/** How many of each list /online shows. */
const LIST_SHOWN: usize = 5;

/** `${v}` inside a template: absent as "undefined". */
fn tpl(parent: &Value, k: &str) -> String {
    match parent.get(k) {
        None => "undefined".into(),
        Some(v) => text_of(v),
    }
}

/** `${v ?? d}` inside a template. */
fn tpl_or(parent: &Value, k: &str, d: &str) -> String {
    match js::get(parent, k) {
        Value::Null => d.into(),
        v => text_of(v),
    }
}

fn is_one(v: &Value) -> bool {
    v.as_f64() == Some(1.0)
}

/** /online's play, one block each: the games played most and the alts board as lists, a count in front of each line
 * (in a code span, so the board's names, which may end in a number, don't run into it), then the radar. */
pub fn community_blocks(c: &Value) -> Vec<String> {
    if !js::truthy(js::get(c, "pcs")) {
        return Vec::new();
    }
    let game = |g: &Value| {
        clean(&match js::get(g, "name") {
            Value::Null => format!("game {}", tpl(g, "game")),
            n => text_of(n),
        })
    };
    let list = |k: &str| js::get(c, k).as_array().cloned().unwrap_or_default();
    let accounts = if is_one(js::get(c, "alts")) { "account" } else { "accounts" };
    let mut blocks = Vec::new();
    let games = list("games");
    if !games.is_empty() {
        let mut lines = vec!["### Playing now".to_string()];
        lines.extend(games.iter().take(LIST_SHOWN).map(|g| format!("`{}` {}", tpl(g, "pcs"), game(g))));
        lines.push(format!("-# PCs on each game · **{}** {accounts} running in all", tpl(c, "alts")));
        blocks.push(lines.join("\n"));
    } else {
        blocks.push(format!("**{}** {accounts} running now", tpl(c, "alts")));
    }
    let board = list("board");
    if !board.is_empty() {
        let mut lines = vec!["### Most alts".to_string()];
        lines.extend(board.iter().take(LIST_SHOWN).map(|b| format!("`{}` {}", tpl(b, "alts"), clean(&text_of(js::get(b, "name"))))));
        blocks.push(lines.join("\n"));
    }
    let radar = list("radar");
    if !radar.is_empty() {
        let mut lines = vec!["### Radar".to_string()];
        lines.extend(radar.iter().take(3).map(|r| {
            let why = tpl(r, "why");
            let words = radar_words(&why).map(String::from).unwrap_or_else(|| why.clone());
            format!("{}: {} PCs {words} in the last {} min", game(r), tpl(r, "pcs"), tpl(r, "minutes"))
        }));
        blocks.push(lines.join("\n"));
    }
    blocks
}

/** Markdown in a name (a game's, a board name) shown as it is, not as formatting. */
fn clean(s: &str) -> String {
    static MARKS: OnceLock<Regex> = OnceLock::new();
    MARKS.get_or_init(|| Regex::new(r"[\\_*~`|>#-]").unwrap()).replace_all(s, |c: &regex::Captures| format!("\\{}", &c[0])).into_owned()
}

/** /online's card: online now with today's peak and the last 7 days as a chart, then what's played; for Bloxkeep's
 * developers (full) also, under a line, today's installs and removals, the versions in use, how far the bot reaches and
 * the dashboard link, the questions the bot's notes didn't answer this week (`gaps`, [{topic, n}]), and how many
 * inventory pictures players' apps got found for each game (`pics`, [{universe, game, n}]). */
pub fn online_message(o: &Value, link: Option<&str>, bot: &Value, full: bool, gaps: &[Value], pics: &[Value]) -> Value {
    let time = |at: &Value| format!("<t:{}:t>", js::num_str((js::number(at) / 1000.0).floor()));
    let text = |content: String| obj(vec![("type", Value::from(10)), ("content", Value::String(content))]);
    let line = json!({ "type": 14, "divider": true, "spacing": 1 });
    let t = js::get(o, "today");
    let peak = if js::truthy(js::get(t, "peak")) {
        format!(
            "Peak today **{}** at {} · **{}** {} today",
            tpl(t, "peak"),
            time(js::get(t, "at")),
            tpl_or(t, "people", "0"),
            if is_one(js::get(t, "people")) { "person" } else { "people" }
        )
    } else {
        "Nobody yet today".to_string()
    };
    let versions = js::get(o, "apps").as_array().cloned().unwrap_or_default().iter().map(|r| format!("{} (**{}**)", tpl(r, "name"), tpl(r, "n"))).collect::<Vec<_>>().join(" · ");
    // Who stays: today's new installs and who removed it (and why), the people by how long they've had it.
    let empty = json!({});
    let ages = or(js::get(t, "ages"), &empty);
    let entries = |v: &Value| -> Vec<(String, Value)> {
        match v {
            Value::Object(m) => js::keys(m).into_iter().map(|k| (k.clone(), m[k].clone())).collect(),
            _ => Vec::new(),
        }
    };
    let why = entries(js::get(t, "why"))
        .into_iter()
        .filter(|(k, _)| k != "none")
        .map(|(k, n)| format!("{} {}", why_words(&k).map(String::from).unwrap_or_else(|| k.clone()), text_of(&n)))
        .collect::<Vec<_>>()
        .join(", ");
    // Who removed it, as uninstallers from 1.0.23 on say: how long they'd had it, the version they had.
    let gone_ages_of = js::get(t, "goneAges");
    let gone_ages = AGES.iter().filter(|a| js::truthy(js::get(gone_ages_of, a))).map(|a| format!("{} **{}**", age_words(a), text_of(js::get(gone_ages_of, a))));
    let mut gone_apps = entries(js::get(t, "goneApps"));
    gone_apps.sort_by(|a, b| js::order(js::number(&b.1) - js::number(&a.1)));
    let gone = gone_ages.chain(gone_apps.iter().map(|(v, n)| format!("{v} (**{}**)", text_of(n)))).collect::<Vec<_>>().join(" · ");
    let count = |n: &Value, one: &str, many: &str| format!("**{}** {}", if n.is_null() { "?".to_string() } else { text_of(n) }, if is_one(n) { one } else { many });
    let zero = js::n(0.0);
    let dev = full.then(|| {
        let mut lines = vec![format!(
            "Today **{}** new {}{} · **{}** removed{}",
            tpl_or(t, "installs", "0"),
            if is_one(js::get(t, "installs")) { "install" } else { "installs" },
            if js::number(js::get(t, "returns")) > 0.0 { format!(" (**{}** came back after removing it)", tpl(t, "returns")) } else { String::new() },
            tpl_or(t, "removed", "0"),
            if why.is_empty() { String::new() } else { format!(" ({why})") }
        )];
        if !gone.is_empty() {
            lines.push(format!("Removed by: {gone}"));
        }
        lines.push(format!("Had it a day **{}** · a week **{}** · longer **{}**", tpl_or(ages, "new", "0"), tpl_or(ages, "week", "0"), tpl_or(ages, "old", "0")));
        if !versions.is_empty() {
            lines.push(format!("Versions {versions}"));
        }
        lines.push(format!("Watch remotely {} now · {} today", count(or(js::get(o, "watching"), &zero), "PC", "PCs"), count(or(js::get(t, "watchers"), &zero), "PC", "PCs")));
        // Updating: PCs in each state today (one that moved from one to another counts in both), the ones now beside.
        let updates_today = UPDATES.iter().filter(|u| js::number(js::get(js::get(t, "updates"), u)) > 0.0).map(|u| format!("{u} **{}**", tpl(js::get(t, "updates"), u))).collect::<Vec<_>>();
        if !updates_today.is_empty() {
            let now_in = js::get(o, "updatesNow").as_array().cloned().unwrap_or_default().iter().filter(|r| js::get(r, "name").is_string()).map(|r| format!("{} {}", tpl(r, "name"), tpl(r, "n"))).collect::<Vec<_>>().join(", ");
            lines.push(format!("Updating today: {}{}", updates_today.join(", "), if now_in.is_empty() { String::new() } else { format!(" (now: {now_in})") }));
        }
        if !gaps.is_empty() {
            let said = gaps
                .iter()
                .take(8)
                .map(|g| format!("{}{}", clean(&text_of(js::get(g, "topic"))), if js::number(js::get(g, "n")) > 1.0 { format!(" (**{}**)", tpl(g, "n")) } else { String::new() }))
                .collect::<Vec<_>>()
                .join(" · ");
            lines.push(format!("Bot didn't know (7 days): {said}"));
        }
        if !pics.is_empty() {
            let total: f64 = pics.iter().map(|g| js::number(js::get(g, "n"))).sum();
            let each = pics
                .iter()
                .take(10)
                .map(|g| {
                    let name = text_of(js::get(g, "game"));
                    let name = if name.trim().is_empty() { format!("game {}", text_of(js::get(g, "universe"))) } else { clean(&name) };
                    format!("{name} (**{}**)", tpl(g, "n"))
                })
                .collect::<Vec<_>>()
                .join(" · ");
            let more = if pics.len() > 10 { format!(" · {} more games", pics.len() - 10) } else { String::new() };
            lines.push(format!("Pictures players found **{}**: {each}{more}", js::num_str(total)));
        }
        if js::truthy(bot) {
            lines.push(format!(
                "Bot in {} · {} · {}",
                count(js::get(bot, "servers"), "server", "servers"),
                count(js::get(bot, "installs"), "user install", "user installs"),
                count(js::get(bot, "linked"), "PC linked", "PCs linked")
            ));
        }
        lines.push(format!("-# Online: the app said it's open within {} minutes. People: different PCs that day.", tpl(o, "forMinutes")));
        lines.join("\n")
    });
    let play = community_blocks(js::get(o, "community"));
    let days = js::get(o, "days").as_array().cloned().unwrap_or_default();
    let mut parts = vec![text(format!("## {} using Bloxkeep now\n{peak}", tpl(o, "now")))];
    // No chart of seven empty days.
    if days[days.len().saturating_sub(7)..].iter().any(|d| js::truthy(js::get(d, "peak"))) {
        parts.push(json!({ "type": 12, "items": [{ "media": { "url": week_chart(&days, js::get(t, "day")) }, "description": "Each day's most at once and its people, the last 7 days" }] }));
    }
    if !play.is_empty() {
        parts.push(line.clone());
        parts.extend(play.into_iter().map(text));
    }
    if let Some(dev) = dev {
        parts.push(line);
        parts.push(text(dev));
    }
    if let Some(link) = link.filter(|l| !l.is_empty()) {
        parts.push(json!({ "type": 1, "components": [{ "type": 2, "style": 5, "label": "Dashboard", "url": link }] }));
    }
    json!({
        "flags": 1 << 15,
        "components": [{ "type": 17, "accent_color": if js::truthy(js::get(o, "now")) { 0x57F287 } else { 0x4E5058 }, "components": parts }],
    })
}

// The dashboard: online now, today's peak, the last 30 days' peaks, who is online by version and language. Reads
// /online.json with the same key every 30 seconds. English, or Vietnamese for a Vietnamese browser.
pub fn dashboard_page() -> &'static str {
    include_str!("../data/dashboard.html")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_beat_keeps_a_known_update_state_only() {
        let beat = |update: Value| read_beat(&json!({ "id": "0123456789abcdef0123456789abcdef", "app": "1.1.11", "language": "en", "update": update })).unwrap();
        assert_eq!(beat(json!("blocked"))["update"], json!("blocked"));
        assert_eq!(beat(json!("offline"))["update"], json!("offline"));
        assert_eq!(beat(json!("hacked"))["update"], Value::Null);
        assert_eq!(beat(json!(3))["update"], Value::Null);
    }
}
