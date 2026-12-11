//! The month's Recap: the story of every account's play over one local calendar month, from the stays the vault keeps
//! (90 days of them, so the last three months can be looked back on) and the month's tally of rejoins.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use indexmap::IndexMap;
use serde_json::{Value, json};

use crate::core::app::App;
use crate::core::app::stats::add_heat;
use crate::core::base::{Cancel, Fail, Guid, Res, Stamp};
use crate::core::models::PlaySession;
use crate::core::{l, play_losses, rt};

/// How many games the page shows.
const MAX_GAMES: usize = 8;
/// A day that counts as played through: 23 of its hours or more (as Statistics' streaks).
const FULL_DAY_HOURS: f64 = 23.0;
/// Night: from midnight to 6 in the morning, local.
const NIGHT_END_HOUR: usize = 6;
/// Months offered to look back on, newest first.
const MAX_MONTHS: usize = 4;
/// The accounts whose play is given day by day (the race of the hardest-working).
const RACE_ACCOUNTS: usize = 6;
/// How many of the month's new games are told.
const MAX_NEW_GAMES: usize = 4;
/// Play the vault must hold from before the month for a game to count as new in it, and for the month before to be
/// compared with (it keeps 90 days of stays).
const HISTORY_DAYS: f64 = 25.0;

/// The first local midnight of a month.
fn month_start(year: i32, month: u32) -> Stamp {
    Stamp::from_local(year, month, 1, 0, 0, 0)
}

fn next_month(year: i32, month: u32) -> (i32, u32) {
    if month == 12 { (year + 1, 1) } else { (year, month + 1) }
}

fn prev_month(year: i32, month: u32) -> (i32, u32) {
    if month == 1 { (year - 1, 12) } else { (year, month - 1) }
}

/// "2026-11" → (2026, 11).
pub fn parse_month(key: &str) -> Option<(i32, u32)> {
    let (y, m) = key.split_once('-')?;
    let (y, m) = (y.parse::<i32>().ok()?, m.parse::<u32>().ok()?);
    (1..=12).contains(&m).then_some((y, m))
}

pub fn month_key(year: i32, month: u32) -> String {
    format!("{year:04}-{month:02}")
}

/// The part of a stay inside [from, to), up to `now` for one still going.
fn clip(s: &PlaySession, from: Stamp, to: Stamp, now: Stamp) -> Option<(Stamp, Stamp)> {
    let end = match s.ended_at {
        Some(ended) if ended < now => ended,
        _ => now,
    };
    let a = if s.started_at > from { s.started_at } else { from };
    let b = if end < to { end } else { to };
    (b > a).then_some((a, b))
}

/// The longest run of trues: (its length, the index of its last one; -1 when none).
fn longest_run(days: impl Iterator<Item = bool>) -> (i32, i32) {
    let (mut best, mut best_end, mut run) = (0, -1, 0);
    for (i, on) in days.enumerate() {
        run = if on { run + 1 } else { 0 };
        if run > best {
            best = run;
            best_end = i as i32;
        }
    }
    (best, best_end)
}

fn by_seconds(a: f64, b: f64) -> std::cmp::Ordering {
    b.partial_cmp(&a).unwrap_or(std::cmp::Ordering::Equal)
}

impl App {
    /// The months with play to look back on, newest first: the month now (still going) and those before it that
    /// the vault still holds stays of.
    pub fn recap_months(&self) -> Res<Vec<Value>> {
        let sessions = self.vault(|d| d.play_sessions.clone())?;
        let now = Stamp::utc_now();
        let c = now.local();
        let (mut y, mut m) = (c.year, c.month);
        let mut out = Vec::new();
        for i in 0..MAX_MONTHS {
            let from = month_start(y, m).to_utc();
            let (ny, nm) = next_month(y, m);
            let to = month_start(ny, nm).to_utc();
            if sessions.iter().any(|s| clip(s, from, to, now).is_some()) {
                out.push(json!({ "key": month_key(y, m), "year": y, "month": m, "done": i > 0 }));
            }
            (y, m) = prev_month(y, m);
        }
        Ok(out)
    }

    /// The month's Recap with the games' names and icons looked up first. `month`: "2026-11"; None for the last
    /// month that ended with play in it, or this one when none did.
    pub async fn recap_async(self: &Rc<Self>, month: Option<String>) -> Res<Value> {
        let months = self.recap_months()?;
        let key = month
            .and_then(|k| parse_month(&k).map(|(y, m)| month_key(y, m)))
            .or_else(|| {
                months.iter().find(|m| m["done"] == true).or(months.first()).and_then(|m| m["key"].as_str().map(str::to_string))
            })
            .unwrap_or_else(|| {
                let c = Stamp::utc_now().local();
                month_key(c.year, c.month)
            });
        let (year, month) = parse_month(&key).unwrap_or((2000, 1));
        self.load_play_icons(month_start(year, month).to_utc()).await?;
        let mut out = self.recap(year, month)?;
        out["months"] = Value::Array(months);
        Ok(out)
    }

    /// The month's card as a picture (core/recap_card.rs, from the page's words): put on the clipboard, or saved where
    /// the user picks. The path saved to; true once copied; null when the save was called off.
    pub async fn recap_picture(&self, a: &Value) -> Res<Value> {
        let spec = a.clone();
        let png = rt::blocking(move || crate::core::recap_card::render(&spec, &Cancel::new())).await?;
        if a.get("copy").and_then(Value::as_bool).unwrap_or(false) {
            let copied = rt::blocking(move || crate::core::ui::copy_picture(&png)).await;
            return if copied { Ok(json!(true)) } else { Err(Fail::other("Recap: the clipboard was busy")) };
        }
        let word = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let file: String = word("file").chars().filter(|c| !r#"\/:*?"<>|"#.contains(*c)).collect();
        let (title, filter) = (word("saveTitle"), format!("{} (*.png)|*.png", word("filter")));
        let dir = crate::core::ui::pictures_folder().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let owner = self.controller.owner.get();
        let picked = rt::blocking(move || crate::core::ui::modal(|| crate::core::app::settings::save_file_dialog(owner, &title, &filter, &file, &dir))).await;
        let Some(path) = picked else { return Ok(Value::Null) };
        std::fs::write(&path, png).map_err(|e| Fail::other(format!("Recap: the picture wasn't saved ({e})")))?;
        Ok(json!(path))
    }

    /// The figures of one local month (stays counted for their part inside it, one still going up to now).
    pub fn recap(&self, year: i32, month: u32) -> Res<Value> {
        let key = month_key(year, month);
        let (sessions, rejoin_tally, rejoin_events) = self.vault(|d| {
            let events: Vec<Stamp> = d.activity.iter().filter(|e| e.kind == "rejoined").map(|e| e.at).collect();
            (d.play_sessions.clone(), d.rejoins.get(&key).copied().unwrap_or(0), events)
        })?;
        let now = Stamp::utc_now();
        let first = month_start(year, month);
        let from = first.to_utc();
        let (ny, nm) = next_month(year, month);
        let to = month_start(ny, nm).to_utc();
        let days_in_month = ((to.secs_since(from) / 86400.0).round() as usize).clamp(28, 31);
        let done = now >= to;
        let stop = if done { to } else { now };

        // A stay begun before its place was looked up has no universe id; one learned later puts it with its game.
        let mut universe_of: HashMap<i64, i64> = HashMap::new();
        for s in &sessions {
            if s.universe_id > 0 {
                universe_of.insert(s.place_id, s.universe_id);
            }
        }
        let universe_of_stay = |s: &PlaySession| -> i64 {
            if s.universe_id > 0 {
                return s.universe_id;
            }
            match universe_of.get(&s.place_id) {
                Some(u) if *u > 0 => *u,
                _ => self.known_game(s.place_id).map_or(0, |g| g.universe_id),
            }
        };
        let key_of = |s: &PlaySession| -> String {
            let u = universe_of_stay(s);
            if u > 0 { format!("u{u}") } else { format!("p{}", s.place_id) }
        };

        let in_month: Vec<(&PlaySession, Stamp, Stamp)> =
            sessions.iter().filter_map(|s| clip(s, from, to, now).map(|(a, b)| (s, a, b))).collect();

        // (seconds, longest stay, label)
        let mut by_account: IndexMap<Guid, (f64, f64, Option<String>)> = IndexMap::new();
        // (place, universe, name, seconds)
        let mut by_game: IndexMap<String, (i64, i64, String, f64)> = IndexMap::new();
        let mut account_games: HashMap<(Guid, String), f64> = HashMap::new();
        let mut heat: Vec<Vec<f64>> = (0..days_in_month).map(|_| vec![0.0; 24]).collect();
        let mut account_heat: IndexMap<Guid, Vec<Vec<f64>>> = IndexMap::new();
        let mut total = 0.0;
        let mut longest: (f64, Option<&PlaySession>) = (0.0, None);
        // (moment, +1 or -1, account) for the most accounts at once.
        let mut edges: Vec<(Stamp, i32, Guid)> = Vec::new();
        for (s, a, b) in &in_month {
            let seconds = b.secs_since(*a);
            total += seconds;
            let acc = by_account.entry(s.account_id).or_insert((0.0, 0.0, None));
            acc.0 += seconds;
            acc.1 = acc.1.max(seconds);
            if s.account_label.is_some() {
                acc.2 = s.account_label.clone();
            }
            let key = key_of(s);
            let g = by_game.entry(key.clone()).or_insert((s.place_id, universe_of_stay(s), String::new(), 0.0));
            g.3 += seconds;
            if g.2.is_empty() && !s.game_name.is_empty() {
                g.2 = s.game_name.clone();
            }
            *account_games.entry((s.account_id, key)).or_insert(0.0) += seconds;
            add_heat(&mut heat, first, *a, *b);
            let own = account_heat.entry(s.account_id).or_insert_with(|| (0..days_in_month).map(|_| vec![0.0; 24]).collect());
            add_heat(own, first, *a, *b);
            if seconds > longest.0 {
                longest = (seconds, Some(s));
            }
            edges.push((*a, 1, s.account_id));
            edges.push((*b, -1, s.account_id));
        }

        // The most accounts playing at once, and when that was first reached. Two windows of one account (a rejoin
        // overlapping its old window by a moment) count once; at the same moment, ends go before starts.
        edges.sort_by(|x, y| x.0.secs_since(y.0).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal).then(x.1.cmp(&y.1)));
        let mut open: HashMap<Guid, i32> = HashMap::new();
        let (mut peak, mut peak_at) = (0usize, None::<Stamp>);
        for (at, step, id) in &edges {
            let n = open.entry(*id).or_insert(0);
            *n += step;
            if *n <= 0 {
                open.remove(id);
            }
            if open.len() > peak {
                peak = open.len();
                peak_at = Some(*at);
            }
        }

        let game_name_of = |key: &str| -> String {
            let g = &by_game[key];
            if !g.2.is_empty() {
                return g.2.clone();
            }
            match self.known_game(g.0).map(|i| i.name).filter(|n| !n.is_empty()) {
                Some(name) => name,
                None => l::f("Place {0}", &[&g.0]),
            }
        };
        // Names as the app shows them now: "Hide account names" on, only their first letter (the picture made of the
        // last page is shared).
        let hide = crate::core::prefs::lock().hide_names;
        let label_of = |id: Guid| -> Option<String> {
            match self.find_account(id) {
                Some(a) => Some(self.name_text(&a)),
                None => by_account.get(&id).and_then(|a| a.2.clone()).map(|l| {
                    if hide { l.chars().next().map_or("…".to_string(), |f| format!("{f}…")) } else { l }
                }),
            }
        };

        let month_stays: Vec<PlaySession> = in_month.iter().map(|(s, _, _)| (*s).clone()).collect();
        let losses = play_losses::of(&month_stays, from, stop);
        let drops: i32 = losses.iter().map(|l| l.times).sum();
        let mut drops_of: HashMap<Guid, i32> = HashMap::new();
        for s in &month_stays {
            if s.end_reason.as_deref() == Some("disconnected") && s.ended_at.is_some_and(|e| e >= from && e <= stop) {
                *drops_of.entry(s.account_id).or_insert(0) += 1;
            }
        }

        // The longest run of days one account played through, and whose it was.
        let mut full_streak = (0, None::<Guid>, -1);
        let mut full_days = HashSet::new();
        let mut full_of: HashMap<Guid, i32> = HashMap::new();
        for (id, days) in &account_heat {
            let full: Vec<bool> = days.iter().map(|d| d.iter().sum::<f64>() >= FULL_DAY_HOURS).collect();
            for (i, f) in full.iter().enumerate() {
                if *f {
                    full_days.insert(i);
                }
            }
            let (run, end) = longest_run(full.into_iter());
            full_of.insert(*id, run);
            if run > full_streak.0 {
                full_streak = (run, Some(*id), end);
            }
        }
        let played_days: Vec<bool> = heat.iter().map(|d| d.iter().sum::<f64>() > 0.0).collect();
        let days_played = played_days.iter().filter(|d| **d).count();
        let (play_streak, _) = longest_run(played_days.into_iter());
        let night: f64 = heat.iter().map(|d| d[..NIGHT_END_HOUR].iter().sum::<f64>()).sum::<f64>() * 3600.0;
        // Busiest day: its date and the hours played in it, every account together.
        let busiest = heat
            .iter()
            .enumerate()
            .map(|(i, d)| (i, d.iter().sum::<f64>()))
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .filter(|d| d.1 > 0.0);

        // The month before, when the vault holds it nearly whole: its hours and night hours, to compare with.
        let (py, pm) = prev_month(year, month);
        let prev_from = month_start(py, pm).to_utc();
        let earliest = sessions.iter().map(|s| s.started_at).min_by(|a, b| a.secs_since(*b).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        let held_from = |at: Stamp| earliest.is_some_and(|e| at.secs_since(e) >= 0.0);
        let before = held_from(prev_from.plus_secs(3.0 * 86400.0))
            .then(|| {
                let prev_days = ((from.secs_since(prev_from) / 86400.0).round() as usize).clamp(28, 31);
                let mut prev_heat: Vec<Vec<f64>> = (0..prev_days).map(|_| vec![0.0; 24]).collect();
                let mut prev_total = 0.0;
                for s in &sessions {
                    if let Some((a, b)) = clip(s, prev_from, from, now) {
                        prev_total += b.secs_since(a);
                        add_heat(&mut prev_heat, month_start(py, pm), a, b);
                    }
                }
                let prev_night = prev_heat.iter().map(|d| d[..NIGHT_END_HOUR].iter().sum::<f64>()).sum::<f64>() * 3600.0;
                (prev_total > 0.0).then(|| json!({ "month": month_key(py, pm), "monthNumber": pm, "totalSeconds": prev_total as i64, "nightSeconds": prev_night as i64 }))
            })
            .flatten();
        // The month's new games: none of their stays before it, while the vault holds play from well before it.
        let mut first_seen: HashMap<String, (Stamp, Guid)> = HashMap::new();
        for (s, a, _) in &in_month {
            let k = key_of(s);
            let e = first_seen.entry(k).or_insert((*a, s.account_id));
            if a.secs_since(e.0) < 0.0 {
                *e = (*a, s.account_id);
            }
        }
        let played_before: HashSet<String> = if held_from(from.plus_secs(-HISTORY_DAYS * 86400.0)) {
            sessions.iter().filter(|s| s.started_at.secs_since(from) < 0.0).map(|s| key_of(s)).collect()
        } else {
            by_game.keys().cloned().collect()
        };
        let mut new_games: Vec<(&String, &(i64, i64, String, f64))> = by_game.iter().filter(|(k, g)| !played_before.contains(*k) && g.3 >= 3600.0).collect();
        new_games.sort_by(|a, b| by_seconds(a.1.3, b.1.3));
        let new_games: Vec<Value> = new_games
            .into_iter()
            .take(MAX_NEW_GAMES)
            .map(|(key, g)| {
                let (at, who) = first_seen.get(key).copied().unwrap_or((from, Guid::default()));
                json!({
                    "key": key,
                    "placeId": g.0,
                    "universeId": g.1,
                    "name": game_name_of(key),
                    "iconUrl": self.icon_of(g.0, g.1),
                    "seconds": g.3 as i64,
                    "firstDay": ((at.secs_since(from) / 86400.0).floor() as i64 + 1).max(1),
                    "firstAccount": json!({ "id": who, "label": label_of(who) }),
                })
            })
            .collect();

        let rejoin_seen = rejoin_events.iter().filter(|at| **at >= from && **at < to).count() as i64;
        let rejoins = rejoin_tally.max(rejoin_seen);

        let mut accounts_sorted: Vec<(&Guid, &(f64, f64, Option<String>))> = by_account.iter().collect();
        accounts_sorted.sort_by(|a, b| by_seconds(a.1.0, b.1.0));
        let avatar_urls = self.controller.avatar_urls.borrow().clone();
        let accounts: Vec<Value> = accounts_sorted
            .iter()
            .enumerate()
            .map(|(rank, (id, v))| {
                let account = self.find_account(**id);
                let mut own: Vec<(&String, f64)> = account_games.iter().filter(|e| e.0.0 == **id).map(|e| (&e.0.1, *e.1)).collect();
                own.sort_by(|a, b| by_seconds(a.1, b.1));
                let top = own.first().map(|(key, seconds)| {
                    let g = &by_game[*key];
                    json!({ "key": key, "name": game_name_of(key), "iconUrl": self.icon_of(g.0, g.1), "seconds": *seconds as i64 })
                });
                json!({
                    "id": id,
                    "label": label_of(**id),
                    "deleted": account.is_none(),
                    "userId": account.as_ref().map(|a| a.user_id),
                    "avatarUrl": account.as_ref().and_then(|a| avatar_urls.get(&a.user_id).cloned()),
                    "seconds": v.0 as i64,
                    "longestSeconds": v.1 as i64,
                    "topGame": top,
                    "drops": drops_of.get(*id).copied().unwrap_or(0),
                    "fullDays": full_of.get(*id).copied().unwrap_or(0),
                    "nightSeconds": account_heat.get(*id).map_or(0, |days| (days.iter().map(|d| d[..NIGHT_END_HOUR].iter().sum::<f64>()).sum::<f64>() * 3600.0) as i64),
                    // Seconds played each day of the month (the first few accounts only).
                    "daily": (rank < RACE_ACCOUNTS).then(|| {
                        account_heat.get(*id).map(|days| days.iter().map(|d| (d.iter().sum::<f64>() * 3600.0) as i64).collect::<Vec<i64>>())
                    }).flatten(),
                })
            })
            .collect();

        let mut games_sorted: Vec<(&String, &(i64, i64, String, f64))> = by_game.iter().collect();
        games_sorted.sort_by(|a, b| by_seconds(a.1.3, b.1.3));
        let games: Vec<Value> = games_sorted
            .iter()
            .take(MAX_GAMES)
            .map(|(key, g)| {
                let top = by_account
                    .keys()
                    .filter_map(|id| account_games.get(&(*id, (*key).clone())).map(|s| (*id, *s)))
                    .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
                json!({
                    "key": key,
                    "placeId": g.0,
                    "universeId": g.1,
                    "name": game_name_of(key),
                    "iconUrl": self.icon_of(g.0, g.1),
                    "seconds": g.3 as i64,
                    "topAccount": top.map(|(id, seconds)| json!({ "id": id, "label": label_of(id), "seconds": seconds as i64 })),
                })
            })
            .collect();

        // A day of the month (0 = the 1st) as "2026-11-05".
        let day_of = |i: i32| -> Option<String> {
            (i >= 0).then(|| {
                let c = first.plus_secs(i as f64 * 86400.0 + 43200.0).local();
                format!("{:04}-{:02}-{:02}", c.year, c.month, c.day)
            })
        };
        Ok(json!({
            "month": key,
            "year": year,
            "monthNumber": month,
            "done": done,
            "from": from,
            "to": to,
            "daysInMonth": days_in_month,
            "totalSeconds": total as i64,
            "accountCount": by_account.len(),
            "accounts": accounts,
            "gameCount": by_game.len(),
            "games": games,
            "peak": { "accounts": peak, "at": peak_at },
            "nightSeconds": night as i64,
            "before": before,
            "newGames": new_games,
            "drops": drops,
            "dropKinds": losses.iter().map(|l| json!({ "kind": l.kind, "times": l.times })).collect::<Vec<_>>(),
            "rejoins": rejoins,
            "daysPlayed": days_played,
            "playStreak": play_streak,
            "fullDays": full_days.len(),
            // Each day of the month: some account played it through.
            "fullDayList": (0..days_in_month).map(|i| full_days.contains(&i)).collect::<Vec<bool>>(),
            "dailySeconds": heat.iter().map(|d| (d.iter().sum::<f64>() * 3600.0) as i64).collect::<Vec<i64>>(),
            // Each hour of the day (0 = midnight to 1, local), every day and account together: the Recap's clock.
            "hourSeconds": (0..24).map(|h| (heat.iter().map(|d| d[h]).sum::<f64>() * 3600.0) as i64).collect::<Vec<i64>>(),
            "fullStreak": {
                "days": full_streak.0,
                "account": full_streak.1,
                "label": full_streak.1.and_then(label_of),
                "lastDay": day_of(full_streak.2),
            },
            "busiestDay": busiest.map(|(i, hours)| json!({ "day": day_of(i as i32), "seconds": (hours * 3600.0) as i64 })),
            "longest": match longest {
                (seconds, Some(s)) => json!({
                    "seconds": seconds as i64,
                    "account": s.account_id,
                    "label": label_of(s.account_id),
                    "game": if !s.game_name.is_empty() { Some(s.game_name.clone()) } else { self.known_game(s.place_id).map(|g| g.name) },
                }),
                _ => Value::Null,
            },
        }))
    }
}
