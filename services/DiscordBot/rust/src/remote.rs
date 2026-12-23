// Bloxkeep from Discord (/pc): a person links the Bloxkeep on their PC to their Discord account, then asks it how their
// accounts are doing, runs a preset, closes windows, switches server or sees the windows, from anywhere. The app keeps a
// WebSocket to the bot's object while Settings › Discord › Control from Discord is on (worker.rs Gateway fetch, accepted
// with Cloudflare's hibernation API, so a quiet socket costs nothing); the bot hands each command to that PC and shows its
// answer.
//
// What the bot keeps: which Discord account each PC is linked to (the PC by a hash of a secret only that app has),
// on disk; a six-letter code while a link is being made, in memory for ten minutes; the names of the PC, its accounts
// and presets that its app sent, for autocomplete, with the socket only (gone when it closes). Commands and answers
// pass through without being kept. The pictures of /pc screenshot don't pass here at all: the PC is handed that one
// command's reply link (Discord's, good for 15 minutes and for that answer only) and sends them to Discord itself, so
// the object that keeps the bot online never holds them. /pc watch's link (the key to the PC's Roblox windows, live)
// goes up the same way.
use crate::js::{self, obj};
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

// A code to link a PC: six letters and digits, no look-alikes (0/O, 1/I/L), good for ten minutes and once.
pub const CODE_FOR: f64 = 10.0 * 60_000.0;
// Once its app's socket closes, a code works this much longer at most (the app back after a blip still shows it).
pub const CODE_GRACE: f64 = 2.0 * 60_000.0;
const CODE_CHARS: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
pub const LINK_CODE_LENGTH: usize = 6;
// How long the bot waits for the PC's answer before it says "working on it" and edits that once the answer comes. Discord
// wants an answer within 3 s of the command, and reaching the bot's object takes part of that: 2.5 s left too little,
// and a slow run said "The application did not respond" though the command ran (2026-10-30 review).
pub const ANSWER_WAIT: f64 = 1500.0;
// An Allow from an app that doesn't say whose question it answers (1.0.12, 1.0.13) is refused this soon after someone
// else's question replaced the one it may have been pressed on; the new question is put again instead.
pub const REASKED_GAP: f64 = 10_000.0;
// Discord lets a command's answer be changed (and followed up) for 15 minutes.
pub const TOKEN_FOR: f64 = 15.0 * 60_000.0;
// Commands one person may send in a minute (all their PCs together).
pub const COMMANDS_PER_MINUTE: f64 = 20.0;
// PCs one Discord account may link.
pub const MAX_PCS: usize = 10;
// A link waits this long for the person at the PC to allow it in Bloxkeep (a code seen on a stream, or given to
// someone who asked for it, links nothing by itself).
pub const ALLOW_FOR: f64 = 5.0 * 60_000.0;
// Wrong codes one Discord account may type in ten minutes.
pub const WRONG_CODES: usize = 5;
pub const WRONG_WINDOW: f64 = 10.0 * 60_000.0;
// What the object holds for apps at most: codes waiting, apps connected that aren't linked, messages a minute from one.
pub const MAX_CODES: f64 = 5000.0;
pub const MAX_UNLINKED: f64 = 3000.0;
pub const MESSAGES_PER_MINUTE: f64 = 60.0;
// What one message from an app may be at most (a status card with 25 accounts is about 5 KB).
pub const MAX_MESSAGE: usize = 16_000;
const MAX_NAME: usize = 60;
const MAX_LIST: usize = 200;
// Game names a PC gives for /pc stats's autocomplete: kept with its socket (2 KB at most there).
const MAX_GAMES: usize = 10;
const MAX_GAME_NAME: usize = 40;
// Live game stats cards (/pc stats live): a few a person, each updated at most once a minute, for 12 hours.
pub const MAX_BOARDS: usize = 3;
pub const BOARD_GAP: f64 = 50_000.0;
pub const BOARD_FOR: f64 = 12.0 * 3600_000.0;
// Screenshots one person may ask for in a minute (all their PCs together): each shows minimized windows for a moment
// and sends pictures from their PC, so fewer than other commands.
pub const SHOTS_PER_MINUTE: usize = 4;

/** The commands the app is sent (the subcommand's name), and the option each needs. */
pub fn app_command(name: &str) -> Option<Option<&'static str>> {
    Some(match name {
        "status" => None,
        "stats" => Some("game"),
        "preset" => Some("name"),
        "close" => Some("account"),
        "switch" => Some("account"),
        "screenshot" => Some("account"),
        "watch" => Some("action"),
        _ => return None,
    })
}

/** The commands whose account may be "All accounts". */
pub const ALL_ACCOUNTS_COMMANDS: [&str; 3] = ["close", "switch", "screenshot"];

/** A new code; `taken` says whether one is in use already. */
pub fn make_code(taken: impl Fn(&str) -> bool) -> String {
    loop {
        let bytes = js::random_bytes(LINK_CODE_LENGTH);
        let code: String = bytes.iter().map(|b| CODE_CHARS[*b as usize % CODE_CHARS.len()] as char).collect();
        if !taken(&code) {
            return code;
        }
    }
}

/**
 * Who asks, as the PC is told: the account's unique username (@name), which nobody else can have, never the name it
 * shows (global_name), which anyone can set to the PC owner's (2026-10-30 review).
 */
pub fn handle_of(user: &Value) -> String {
    let d = js::get(user, "discriminator");
    if js::truthy(d) && d != &Value::String("0".into()) {
        format!("{}#{}", js::string(js::get(user, "username")), js::string(d))
    } else {
        match js::get(user, "username") {
            Value::Null => "@?".into(),
            u => format!("@{}", js::string(u)),
        }
    }
}

/** A code as typed: upper case, spaces and dashes left out. */
pub fn read_code(text: &Value) -> String {
    let s = if text.is_null() { String::new() } else { js::string(text) };
    s.to_uppercase().chars().filter(|c| !(js::js_space(*c) || *c == '-')).collect()
}

/** The PC's id: a hash of the secret its app holds (the secret itself is never kept). */
pub fn pc_id(secret: &str) -> Option<String> {
    let n = js::len16(secret);
    if !(32..=200).contains(&n) {
        return None;
    }
    use sha2::Digest;
    let hash = sha2::Sha256::digest(format!("bloxkeep-remote:{secret}").as_bytes());
    Some(hash[..16].iter().map(|b| format!("{:02x}", b)).collect())
}

fn text(v: &Value, max: usize) -> String {
    v.as_str().map(|s| js::cut(s, max)).unwrap_or_default()
}

fn list(v: &Value) -> Vec<Value> {
    match v.as_array() {
        Some(a) => a.iter().take(MAX_LIST).map(|x| text(x, MAX_NAME)).filter(|s| !s.is_empty()).map(Value::String).collect(),
        None => vec![],
    }
}

/** What the app says about itself when it connects (and when its names change): only names, cut short. */
pub fn read_hello(m: &Value) -> Value {
    let name = text(js::get(m, "name"), MAX_NAME);
    let games: Vec<Value> = match js::get(m, "games").as_array() {
        Some(a) => a.iter().take(MAX_GAMES).map(|x| text(x, MAX_GAME_NAME)).filter(|s| !s.is_empty()).map(Value::String).collect(),
        None => vec![],
    };
    let yes = |k: &str| Value::Bool(js::get(m, k) == &Value::Bool(true));
    obj(vec![
        ("name", Value::String(if name.is_empty() { "PC".into() } else { name })),
        ("accounts", Value::Array(list(js::get(m, "accounts")))),
        ("presets", Value::Array(list(js::get(m, "presets")))),
        ("lang", Value::String(if js::get(m, "lang") == &Value::String("vi".into()) { "vi" } else { "en" }.into())),
        ("ask", yes("ask")),
        ("shots", yes("shots")),
        ("watch", yes("watch")),
        ("stats", yes("stats")),
        ("games", Value::Array(games)),
    ])
}

// Discord's newer layout (components): a message in it says so with this flag, and has no content or embeds.
pub const CARD: i64 = 1 << 15;

fn object_like(c: &Value) -> bool {
    c.is_object() || c.is_array()
}

/** A PC's answer as Discord takes it, seen only by who asked: words, embeds, or a card in Discord's newer layout. */
pub fn read_answer(m: &Value) -> Value {
    if let Some(c) = js::get(m, "components").as_array().filter(|c| !c.is_empty()) {
        return obj(vec![
            ("components", Value::Array(c.iter().take(10).filter(|c| object_like(c)).cloned().collect())),
            ("allowed_mentions", obj(vec![("parse", Value::Array(vec![]))])),
            ("flags", Value::from(64 | CARD)),
        ]);
    }
    let mut data = obj(vec![
        ("content", Value::String(text(js::get(m, "content"), 2000))),
        ("allowed_mentions", obj(vec![("parse", Value::Array(vec![]))])),
        ("flags", Value::from(64)),
    ]);
    if let Some(e) = js::get(m, "embeds").as_array() {
        data["embeds"] = Value::Array(e.iter().take(10).filter(|e| object_like(e)).cloned().collect());
    }
    let empty = data["content"].as_str() == Some("") && data.get("embeds").and_then(|e| e.as_array()).map(|e| e.is_empty()).unwrap_or(true);
    if empty {
        data["content"] = Value::String("…".into());
    }
    data
}

/** The pictures a PC gives for a card's {{i:KEY}} (emojis.rs): KEY → address, a few dozen at most. */
pub fn read_icons(m: &Value) -> HashMap<String, String> {
    static KEY: OnceLock<Regex> = OnceLock::new();
    let key = KEY.get_or_init(|| Regex::new(r"^[A-Za-z0-9_]{1,28}$").unwrap());
    let mut out = HashMap::new();
    if let Value::Object(icons) = js::get(m, "icons") {
        for k in js::keys(icons).into_iter().take(40) {
            if let Some(v) = icons[k].as_str() {
                if key.is_match(k) && js::len16(v) < 500 {
                    out.insert(k.clone(), v.to_string());
                }
            }
        }
    }
    out
}

/** Autocomplete's choices: the names that contain what was typed so far, first those that start with it (25 at most). */
pub fn choices(names: &[String], typed: &Value) -> Value {
    let t = if typed.is_null() { String::new() } else { js::string(typed) }.to_lowercase();
    let mut hits: Vec<&String> = names.iter().filter(|n| n.to_lowercase().contains(&t)).collect();
    hits.sort_by_key(|n| !n.to_lowercase().starts_with(&t)); // stable, as JavaScript's sort
    Value::Array(hits.into_iter().take(25).map(|n| obj(vec![("name", Value::String(n.clone())), ("value", Value::String(n.clone()))])).collect())
}

/** The bot's own words for /pc (the app answers the rest in its own language). */
pub mod pc_text {
    use super::{MAX_BOARDS, MAX_PCS, SHOTS_PER_MINUTE};
    pub fn linked(pc: &str) -> String { format!("Linked: **{pc}** can now be controlled from here. Try `/pc status`.") }
    pub fn allow_first(pc: &str) -> String { format!("Bloxkeep on **{pc}** is asking whether to allow this. Press **Allow** there to finish linking (within 5 minutes).") }
    pub fn refused_link(pc: &str) -> String { format!("Bloxkeep on **{pc}** didn't allow it. Nothing was linked.") }
    pub fn allow_late(pc: &str) -> String { format!("Nobody allowed it on **{pc}** within 5 minutes. Nothing was linked: get a new code in Bloxkeep.") }
    pub const TOO_MANY_WRONG: &str = "Too many wrong codes. Wait 10 minutes, then try again with the code Bloxkeep shows.";
    pub const BUSY: &str = "Bloxkeep's bot is too busy for a new code right now. Try again in a minute.";
    pub const BAD_CODE: &str = "That code doesn't work: it may be mistyped or more than 10 minutes old. Bloxkeep shows a new one in Settings › Discord.";
    pub fn too_many_pcs() -> String { format!("You have {MAX_PCS} PCs linked already. Unlink one first with `/pc unlink`.") }
    pub const NO_PC: &str = "No PC is linked to your Discord yet. In Bloxkeep, open Settings › Discord › Control from Discord, then type `/pc link` with the code it shows.";
    pub fn which_pc(names: &str) -> String { format!("You have more than one PC linked: pick one in the `pc` box ({names}).") }
    pub fn unknown_pc(pc: &str) -> String { format!("None of your linked PCs is called **{pc}**.") }
    pub fn offline(pc: &str) -> String { format!("**{pc}** isn't connected right now: Bloxkeep is closed, the PC is off or offline, or Control from Discord is turned off there.") }
    pub fn unlinked(pc: &str) -> String { format!("Unlinked: **{pc}** can't be controlled from Discord any more.") }
    pub const SLOW: &str = "Asked Bloxkeep. Its answer will show here.";
    pub fn no_answer(pc: &str) -> String { format!("**{pc}** didn't answer in time. It may still have done it: check with `/pc status`.") }
    pub const TOO_FAST: &str = "Too many commands in a minute. Wait a moment, then try again.";
    pub fn update_first(pc: &str) -> String { format!("Bloxkeep on **{pc}** can't take screenshots yet: update it there first.") }
    pub fn shots_too_fast() -> String { format!("{SHOTS_PER_MINUTE} screenshots a minute at most. Wait a moment, then try again.") }
    pub fn update_first_watch(pc: &str) -> String { format!("Bloxkeep on **{pc}** can't start Watch remotely from Discord yet: update it there first.") }
    pub fn update_first_stats(pc: &str) -> String { format!("Bloxkeep on **{pc}** can't show game stats in Discord yet: update it there first.") }
    pub fn board_starting(pc: &str) -> String { format!("Game stats from **{pc}**: the first numbers come in a moment.") }
    pub fn board_started(link: &str, until: f64) -> String { format!("Live card sent to your DMs: {link}\n-# It updates every minute until <t:{}:t>. `/pc stats live:False` stops it.", crate::js::num_str(until)) }
    pub fn board_live(until: f64) -> String { format!("-# Updates every minute until <t:{}:t>", crate::js::num_str(until)) }
    pub const BOARD_ENDED: &str = "-# No longer updated. `/pc stats live:True` starts a new card.";
    pub const BOARD_STOPPED: &str = "-# Stopped. `/pc stats live:True` starts a new card.";
    pub fn boards_stopped(n: usize) -> String { if n == 1 { "Stopped your live card.".into() } else { format!("Stopped your {n} live cards.") } }
    pub const NO_BOARDS: &str = "No live card to stop.";
    pub fn too_many_boards() -> String { format!("You have {MAX_BOARDS} live cards already. Stop them first: `/pc stats live:False`.") }
    pub const NO_DM: &str = "The bot can't send you a DM. Allow direct messages from the Bloxkeep server's members (or from apps) in Discord's privacy settings, then try again.";
    pub const ALL_ACCOUNTS: &str = "All accounts";
}
