//! /pc stats from Discord: the numbers Game stats keeps, as a card in Discord's newer layout (components), as the bot's
//! Roblox update card is: the game with its picture, its numbers summed over the accounts with this play session's
//! gains, then each account with its avatar. A number's picture goes in its words as {{i:KEY}}: the bot makes it one
//! of its emojis (services/DiscordBot/worker/emojis.js), from the game's own icon (KEY a<asset id>, its address in
//! "icons") or one of Bloxkeep's (KEY b<name>).
use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::core::app::App;
use crate::core::app::remote::machine_name;
use crate::core::base::{Fail, Res, Stamp};
use crate::core::discord_webhook::{self as webhook};
use crate::core::remote_link::RemoteLink;
use crate::game_stats::{self, Account, GameNow, Kind};
use crate::core::ui_hooks::{as_kind, signed, total_now};

/// A report this recent: the account is playing now (the collector sends every 15 s at the most).
const PLAYING_FOR: i64 = 90;
/// The game's numbers on a card, accounts listed (each a part with its avatar), and numbers said for each: Discord takes
/// 40 parts in a message.
const MOST_NUMBERS: usize = 6;
const MOST_ACCOUNTS: usize = 5;
const NUMBERS_EACH: usize = 2;
/// A live card is sent at most this often (seconds), and at least this often when nothing changed.
const BOARD_EVERY: f64 = 60.0;
const BOARD_ANYWAY: f64 = 600.0;
/// Discord's colours (docs/discord-style.md): green someone plays, grey nobody does.
const GREEN: i64 = 0x57F287;
const GREY: i64 = 0x4E5058;

/// What a card says, as a hash.
fn said_hash(answer: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    answer.to_string().hash(&mut h);
    h.finish()
}

fn text(content: String) -> Value {
    json!({ "type": 10, "content": content })
}

fn line() -> Value {
    json!({ "type": 14, "divider": true, "spacing": 1 })
}

/// Words with a picture beside them (a part of the card): with none, the words alone.
fn beside(words: Vec<Value>, picture: Option<&str>, about: &str) -> Vec<Value> {
    match picture {
        Some(url) => vec![json!({ "type": 9, "components": words, "accessory": { "type": 11, "media": { "url": url }, "description": about } })],
        None => words,
    }
}

/// A number's picture: the game's own icon for it, else Bloxkeep's for its kind.
fn token(icon: i64, kind: Kind, urls: &HashMap<i64, String>, icons: &mut Map<String, Value>) -> String {
    if let Some(url) = urls.get(&icon).filter(|u| webhook::is_roblox_picture(Some(u.as_str()))) {
        icons.insert(format!("a{icon}"), json!(url));
        return format!("{{{{i:a{icon}}}}}");
    }
    let own = match kind {
        Kind::Currency => "coins",
        Kind::Progress => "flag",
        Kind::Time => "clock",
        _ => "trendUp",
    };
    format!("{{{{i:b{own}}}}}")
}

impl App {
    /// /pc stats [game]: the game named (by its name, any case), else the one played most lately with the others named
    /// under it. The game's icons are looked up first when not known yet (`fetch_stat_icons`).
    pub fn remote_stats(&self, wanted: Option<&str>) -> Res<Value> {
        let games = self.named_games();
        if games.is_empty() {
            return Ok(self.remote_say(&self.dt("No game stats yet: turn on Track this game in Bloxkeep's Game stats first.")));
        }
        let wanted = wanted.map(str::trim).filter(|w| !w.is_empty());
        let g = match wanted {
            Some(w) => {
                let w = w.to_lowercase();
                match games.iter().find(|g| g.name.to_lowercase() == w).or_else(|| games.iter().find(|g| g.name.to_lowercase().contains(&w))) {
                    Some(g) => g,
                    None => return Err(Fail::user(self.df("No game in Game stats is called {0}.", &[&webhook::escape(wanted)]))),
                }
            }
            None => &games[0],
        };
        let others: Vec<&str> = if wanted.is_none() { games.iter().skip(1).take(5).map(|g| g.name.as_str()).collect() } else { Vec::new() };
        Ok(self.stats_card(g, &others, Stamp::now()))
    }

    /// The icons of the games' numbers, looked up at Roblox when not known yet (off the core's thread: it waits).
    pub async fn fetch_stat_icons(&self) {
        let ids: Vec<i64> = game_stats::games_now().iter().flat_map(|g| g.accounts.iter().flat_map(|(_, a)| a.stats.iter().map(|s| s.icon))).filter(|i| *i > 0).collect();
        if !ids.is_empty() {
            crate::core::rt::blocking(move || game_stats::fetch_icons(&ids)).await;
        }
    }

    /// One game's card: `{components, icons}` as the bot takes it.
    pub fn stats_card(&self, g: &GameNow, others: &[&str], now: Stamp) -> Value {
        let secs = now.unix_secs();
        let rows: Vec<(i64, &Account)> = g.accounts.iter().map(|(u, a)| (*u, a)).collect();
        let playing = rows.iter().filter(|(_, a)| secs - a.at <= PLAYING_FOR).count();
        let hide = self.vault(|d| d.discord.hide_names).unwrap_or(false);
        // The game's numbers in the order its reports gave them (the player's picks, then what looks played for).
        let mut names: Vec<(String, Kind, i64)> = Vec::new();
        for (_, a) in &rows {
            for s in a.stats.iter().filter(|s| s.numeric()) {
                match names.iter_mut().find(|(n, _, _)| *n == s.name) {
                    Some(known) if known.2 == 0 => known.2 = s.icon,
                    Some(_) => {}
                    None => names.push((s.name.clone(), s.kind, s.icon)),
                }
            }
        }
        let urls = game_stats::icons(&names.iter().map(|n| n.2).filter(|i| *i > 0).collect::<Vec<_>>());
        let mut icons = Map::new();
        let mut parts: Vec<Value> = Vec::new();

        // The game, who plays it, and from where.
        let who = if playing > 0 {
            format!("{{{{i:busers}}}} {}", self.df("Playing now: **{0}** of {1} accounts", &[&playing, &rows.len()]))
        } else {
            self.df("No account is playing now. Last numbers {0}.", &[&format!("<t:{}:R>", g.at)])
        };
        let from = format!("-# {}", self.df("Game stats from **{0}**, updated {1}", &[&webhook::escape(Some(&machine_name())), &format!("<t:{}:R>", g.at)]));
        let picture = if g.icon.starts_with("https://") { Some(g.icon.clone()) } else { self.game_icon(g.place, 0) };
        parts.extend(beside(vec![text(format!("## {}", webhook::escape(Some(&g.name)))), text(who), text(from)], picture.as_deref(), &g.name));

        // Its numbers, summed over the accounts, with this play session's gains (money and counts: a bar or a timer
        // starts again, so it has none).
        let mut lines: Vec<String> = Vec::new();
        for (name, kind, icon) in names.iter().take(MOST_NUMBERS) {
            let Some(total) = total_now(&rows, name, *kind) else { continue };
            let max = rows.iter().filter_map(|(_, a)| a.stat(name)).map(|s| s.max).fold(0., f64::max);
            let mut said = format!("{} **{}** {}", token(*icon, *kind, &urls, &mut icons), as_kind(total, *kind, max), webhook::escape(Some(&game_stats::label(name))));
            if matches!(kind, Kind::Currency | Kind::Number) {
                let gain: f64 = rows.iter().filter_map(|(_, a)| a.stat(name)?.session_gain()).sum();
                if gain.abs() > 1e-9 {
                    said.push_str(&format!("  `{}`", self.df("{0} this session", &[&signed(gain)])));
                }
            }
            lines.push(said);
        }
        if !lines.is_empty() {
            parts.push(line());
            parts.push(text(lines.join("\n")));
        }

        // Each account: its avatar, its first numbers, and whether it plays now.
        if !rows.is_empty() {
            parts.push(line());
        }
        for (user, a) in rows.iter().take(MOST_ACCOUNTS) {
            let mut said: Vec<String> = Vec::new();
            for (name, kind, icon) in &names {
                if said.len() >= NUMBERS_EACH {
                    break;
                }
                let Some(s) = a.stat(name) else { continue };
                let gain = if matches!(kind, Kind::Currency | Kind::Number) { s.session_gain().filter(|g| g.abs() > 1e-9).map(|g| format!(" `{}`", signed(g))).unwrap_or_default() } else { String::new() };
                said.push(format!("{} {}{gain}", token(*icon, *kind, &urls, &mut icons), as_kind(s.value, *kind, s.max)));
            }
            let state = if secs - a.at <= PLAYING_FOR { self.dt("Playing now") } else { self.df("Last numbers {0}", &[&format!("<t:{}:R>", a.at)]) };
            let name = self.stats_account_name(*user, a);
            let avatar = if hide { None } else { self.controller.avatar_urls.borrow().get(user).cloned().filter(|u| webhook::is_roblox_picture(Some(u.as_str()))) };
            let mut words = vec![text(format!("**{name}**"))];
            if !said.is_empty() {
                words.push(text(said.join("   ")));
            }
            words.push(text(format!("-# {state}")));
            parts.extend(beside(words, avatar.as_deref(), &name));
        }
        let mut foot: Vec<String> = Vec::new();
        if rows.len() > MOST_ACCOUNTS {
            foot.push(format!("-# {}", self.df("and {0} more", &[&(rows.len() - MOST_ACCOUNTS)])));
        }
        if !others.is_empty() {
            let list = others.iter().map(|o| webhook::escape(Some(o))).collect::<Vec<_>>().join(", ");
            foot.push(format!("-# {}", self.df("Also tracked: {0}", &[&list])));
        }
        if !foot.is_empty() {
            parts.push(text(foot.join("\n")));
        }
        json!({
            "components": [{ "type": 17, "accent_color": if playing > 0 { GREEN } else { GREY }, "components": parts }],
            "icons": icons,
        })
    }

    /// An account's name on a card: the vault's, shown or hidden by Discord's own switch; one not in the vault by the
    /// name the game sent, or "Other account" when names are hidden.
    fn stats_account_name(&self, user: i64, a: &Account) -> String {
        let ours = self.vault(|d| d.accounts.iter().find(|x| x.user_id == user).cloned()).ok().flatten();
        match ours {
            Some(x) => webhook::escape(Some(&self.discord_name(&x))),
            None if self.vault(|d| d.discord.hide_names).unwrap_or(false) || a.name.is_empty() => self.dt("Other account"),
            None => webhook::escape(Some(&a.name)),
        }
    }

    /// Live cards (`/pc stats live`): each one's numbers sent once a minute when they changed, and every 10 minutes
    /// anyway (the bot ends a card that ran its time only when it hears of it).
    pub fn tick_stats_boards(&self, link: &RemoteLink) {
        let boards = link.boards();
        let now = Stamp::utc_now();
        let mut sent = self.remote.boards_sent.borrow_mut();
        sent.retain(|id, _| boards.iter().any(|(b, _)| b == id));
        for (id, game) in boards {
            let last = sent.get(&id).copied();
            if last.is_some_and(|(_, at)| now.secs_since(at) < BOARD_EVERY) {
                continue;
            }
            let answer = match self.remote_stats(Some(&game).filter(|g| !g.is_empty()).map(String::as_str)) {
                Ok(a) => a,
                Err(ex) => self.remote_say(&crate::core::app::controller::error_text(&ex)),
            };
            let key = said_hash(&answer);
            if last.is_some_and(|(k, at)| k == key && now.secs_since(at) < BOARD_ANYWAY) {
                continue;
            }
            link.board(&id, &answer);
            sent.insert(id, (key, now));
        }
    }

    /// The games Game stats keeps, each named: as its reports named it, else as Roblox did, else "Place 123".
    fn named_games(&self) -> Vec<GameNow> {
        let mut games = game_stats::games_now();
        for g in &mut games {
            if g.name.is_empty() {
                g.name = self.game_name(g.place, None);
            }
        }
        games
    }

    /// The games Game stats tracks, for /pc stats's autocomplete.
    pub fn stats_game_names(&self) -> Vec<String> {
        game_stats::names_now().into_iter().map(|(place, name)| if name.is_empty() { self.game_name(place, None) } else { name }).collect()
    }
}
