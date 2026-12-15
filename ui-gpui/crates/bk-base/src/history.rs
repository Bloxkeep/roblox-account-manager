//! Core constructs this snapshot once. GPUI borrows it for the game, account and server views.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// A stay of an account in a game (times in milliseconds since 1970).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    /// Whose it is (the app's id for the account), the name the account had then (none while names are hidden), why
    /// the stay ended ("left", "disconnected", "closed"…) and Roblox's code for a disconnect.
    pub account: String,
    pub label: Option<String>,
    pub reason: Option<String>,
    pub preset: Option<String>,
    pub code: Option<i64>,
    pub place: i64,
    pub universe: i64,
    pub game: String,
    pub start: i64,
    pub end: Option<i64>,
    /// When the window was last seen still playing: the end of a stay nobody saw end.
    pub seen: Option<i64>,
    /// The servers it was in, in order, as the client's log named them.
    pub servers: Vec<SeenServer>,
}

/// A server a stay was in: Roblox's Job ID, the place it runs and when the client came in (ms since 1970).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SeenServer {
    pub job: String,
    pub place: i64,
    pub at: i64,
}

/// A server accounts were in lately, for a game's page to join again: the newest time one came in, and every account
/// that was in it (the one in it now, or that came in last, first).
#[derive(Debug, Clone, PartialEq)]
pub struct RecentServer {
    pub job: String,
    pub place: i64,
    pub at: i64,
    pub accounts: Vec<ServerAccount>,
}

/// An account that was in a server: its id, its name then, and whether it is in it now (its stay goes on and this is
/// its last server).
#[derive(Debug, Clone, PartialEq)]
pub struct ServerAccount {
    pub account: String,
    pub label: Option<String>,
    pub now: bool,
}

impl RecentServer {
    /// An account is in it now.
    pub fn now(&self) -> bool {
        self.accounts.iter().any(|a| a.now)
    }
}

/// How many servers a game's page lists, and how far back.
const RECENT_SERVERS: usize = 12;
const RECENT_DAYS: i64 = 30;

/// A game the app has looked up: its universe, name and start place.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    pub universe: i64,
    pub name: String,
    pub root: i64,
}

/// A game played: its name, a place to open it by, the hours in it and when its latest stay began.
#[derive(Debug, Clone, PartialEq)]
pub struct Played {
    pub name: String,
    pub place: i64,
    pub hours: f64,
    pub last: i64,
}

/// How far back the history is counted.
pub const HISTORY_MS: i64 = 90 * 24 * 3600 * 1000;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayHistory {
    pub now: i64,
    pub sessions: Vec<Session>,
    pub games: HashMap<i64, Known>,
    pub bans: Vec<Ban>,
}

/// The games played in the 90 days before `now`, most played first, thirty at most. Stays are of one game when they
/// share a universe: a stay's own, else the one another stay of its place has, else the one the app knows for the
/// place, else the place stands alone. A game nothing names is left out.
#[cfg(test)]
pub fn played(sessions: &[Session], known: &HashMap<i64, Known>, now: i64) -> Vec<Played> {
    let mut games = played_in_order(sessions, known, now, |a, b| b.hours.total_cmp(&a.hours));
    for g in &mut games {
        g.hours = (g.hours * 10.).round_ties_even() / 10.;
    }
    games
}

/// Recently started games for Home and Keep playing. Sort before applying the history limit.
pub fn recently_played(sessions: &[Session], known: &HashMap<i64, Known>, now: i64) -> Vec<Played> {
    played_in_order(sessions, known, now, |a, b| b.last.cmp(&a.last))
}

fn played_in_order(
    sessions: &[Session], known: &HashMap<i64, Known>, now: i64,
    sort: impl FnMut(&Played, &Played) -> std::cmp::Ordering,
) -> Vec<Played> {
    let since = now - HISTORY_MS;
    // (Of every stay, not only the 90 days'; the last one of a place tells.)
    let mut universe_of: HashMap<i64, i64> = HashMap::new();
    for s in sessions.iter().filter(|s| s.universe > 0) {
        universe_of.insert(s.place, s.universe);
    }
    let key = |s: &Session| -> i64 {
        if s.universe > 0 {
            s.universe
        } else if let Some(u) = universe_of.get(&s.place).copied().filter(|u| *u > 0) {
            u
        } else if let Some(u) = known.get(&s.place).map(|g| g.universe).filter(|u| *u > 0) {
            u
        } else {
            -s.place
        }
    };
    let ended = |s: &Session| s.end.or(s.seen).unwrap_or(now);
    // The games in the order they first come, each with its stays in theirs (the app's sort keeps that order on a tie).
    let mut groups: Vec<(i64, Vec<&Session>)> = Vec::new();
    for s in sessions.iter().filter(|s| s.place > 0 && ended(s) > since) {
        let k = key(s);
        match groups.iter_mut().find(|g| g.0 == k) {
            Some(g) => g.1.push(s),
            None => groups.push((k, vec![s])),
        }
    }
    // The latest by its start (the first of them on a tie).
    fn latest<'a>(stays: impl Iterator<Item = &'a Session>) -> Option<&'a Session> {
        let mut best: Option<&Session> = None;
        for s in stays {
            if best.is_none_or(|b| s.start > b.start) {
                best = Some(s);
            }
        }
        best
    }
    let mut out: Vec<Played> = groups
        .iter()
        .filter_map(|(_, stays)| {
            let last = latest(stays.iter().copied())?;
            let name = latest(stays.iter().copied().filter(|s| !s.game.is_empty())).map(|s| s.game.clone()).or_else(|| known.get(&last.place).map(|g| g.name.clone())).unwrap_or_default();
            let place = stays.iter().filter_map(|s| known.get(&s.place).map(|g| g.root)).find(|p| *p > 0).unwrap_or(last.place);
            let hours: f64 = stays.iter().map(|s| ((ended(s) - s.start.max(since)) as f64 / 3_600_000.).max(0.)).sum();
            (!name.is_empty()).then_some(Played { name, place, hours, last: last.start })
        })
        .collect();
    out.sort_by(sort);
    out.truncate(30);
    out
}

/// An account's stays in a game over 7 days, summed.
#[derive(Debug, Clone, PartialEq)]
pub struct Stay {
    pub account: String,
    pub seconds: f64,
    /// Kicked by the game (267) or for idling 20 minutes (278); `idle` when one was for idling.
    pub kicks: i64,
    pub idle: bool,
    /// Its other disconnects.
    pub drops: i64,
    /// In it now.
    pub now: bool,
    /// When it last was (now, while it is).
    pub last: i64,
    /// The name its last stay kept.
    pub label: Option<String>,
}

/// Roblox's disconnect codes that are a kick: by the game, for idling.
const KICKS: [i64; 2] = [267, 278];
const IDLE: i64 = 278;

/// The accounts that played a game in the 7 days before `now` (any of its places), most played first: the app's
/// GameAccountsOf. A stay is of the game when it is at `place`, or when the game's `universe` is known and is the
/// stay's (its own, else the one another stay of its place has, else the one the app knows for the place).
pub fn game_accounts(sessions: &[Session], known: &HashMap<i64, Known>, place: i64, universe: i64, now: i64) -> Vec<Stay> {
    let since = now - 7 * 24 * 3600 * 1000;
    let mut universe_of: HashMap<i64, i64> = HashMap::new();
    for s in sessions.iter().filter(|s| s.universe > 0) {
        universe_of.insert(s.place, s.universe);
    }
    let of = |s: &Session| -> i64 {
        if s.universe > 0 {
            s.universe
        } else if let Some(u) = universe_of.get(&s.place).copied().filter(|u| *u > 0) {
            u
        } else {
            known.get(&s.place).map(|g| g.universe).unwrap_or(0)
        }
    };
    // (A stay still open ends now here: when it was last seen is the play history's business, not this one's.)
    let ended = |s: &Session| s.end.unwrap_or(now);
    let mut groups: Vec<(&str, Vec<&Session>)> = Vec::new();
    for s in sessions.iter().filter(|s| (s.place == place || (universe > 0 && of(s) == universe)) && ended(s) > since) {
        match groups.iter_mut().find(|g| g.0 == s.account) {
            Some(g) => g.1.push(s),
            None => groups.push((&s.account, vec![s])),
        }
    }
    let mut out: Vec<Stay> = groups
        .into_iter()
        .map(|(account, stays)| {
            let dropped: Vec<&&Session> = stays.iter().filter(|s| s.reason.as_deref() == Some("disconnected") && s.end.is_some_and(|e| e > since)).collect();
            let kicks = dropped.iter().filter(|s| s.code.is_some_and(|c| KICKS.contains(&c))).count() as i64;
            Stay {
                account: account.to_string(),
                seconds: stays.iter().map(|s| ((ended(s) - s.start.max(since)) as f64 / 1000.).max(0.)).sum(),
                kicks,
                idle: dropped.iter().any(|s| s.code == Some(IDLE)),
                drops: dropped.len() as i64 - kicks,
                now: stays.iter().any(|s| s.end.is_none()),
                last: stays.iter().map(|s| ended(s)).max().unwrap_or(now),
                label: stays.last().and_then(|s| s.label.clone()),
            }
        })
        .collect();
    out.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
    out
}

/// The servers the accounts were in lately in this game (`place`, or any place of `universe`), each once with every
/// account that was in it, the ones an account is in now first, then the newest joined.
pub fn recent_servers(sessions: &[Session], place: i64, universe: i64, now: i64) -> Vec<RecentServer> {
    let since = now - RECENT_DAYS * 24 * 3600 * 1000;
    // Each visit: (job, place, when, account, name, in it now), newest first.
    let mut visits: Vec<(&str, i64, i64, &str, Option<String>, bool)> = Vec::new();
    for s in sessions.iter().filter(|s| s.place == place || (universe > 0 && s.universe == universe)) {
        let last = s.servers.len().saturating_sub(1);
        for (i, v) in s.servers.iter().enumerate().filter(|(_, v)| v.at > since) {
            visits.push((&v.job, if v.place > 0 { v.place } else { s.place }, v.at, &s.account, s.label.clone(), s.end.is_none() && i == last));
        }
    }
    visits.sort_by(|a, b| b.5.cmp(&a.5).then(b.2.cmp(&a.2)));
    let mut out: Vec<RecentServer> = Vec::new();
    for (job, place, at, account, label, here) in visits {
        let i = match out.iter().position(|o| o.job.eq_ignore_ascii_case(job)) {
            Some(i) => i,
            None => {
                out.push(RecentServer { job: job.to_string(), place, at, accounts: Vec::new() });
                out.len() - 1
            }
        };
        let server = &mut out[i];
        match server.accounts.iter_mut().find(|a| a.account == account) {
            Some(a) => a.now |= here,
            None => server.accounts.push(ServerAccount { account: account.to_string(), label, now: here }),
        }
    }
    out.truncate(RECENT_SERVERS);
    out
}

/// One account's servers lately, newest first, each once, straight from the app's "playSessions" answer (read when its
/// menu shows, so the stays aren't all made first): Job ID, place, when (ms), the game's name and whether it is in it now.
pub fn servers_of(raw: &PlayHistory, account: &str, at_most: usize) -> Vec<(String, i64, i64, String, bool)> {
    let since = raw.now - RECENT_DAYS * 24 * 3600 * 1000;
    let mut all = Vec::new();
    for st in raw.sessions.iter().filter(|st| st.account == account) {
        for (i, v) in st.servers.iter().enumerate() {
            if v.job.is_empty() || v.at <= since { continue; }
            let place = if v.place > 0 { v.place } else { st.place };
            let game = if st.game.is_empty() {
                raw.games.get(&place).map(|g| g.name.clone()).unwrap_or_default()
            } else { st.game.clone() };
            all.push((v.job.clone(), place, v.at, game, st.end.is_none() && i + 1 == st.servers.len()));
        }
    }
    all.sort_by(|a, b| b.4.cmp(&a.4).then(b.2.cmp(&a.2)));
    let mut out: Vec<(String, i64, i64, String, bool)> = Vec::new();
    for v in all {
        if !out.iter().any(|o| o.0.eq_ignore_ascii_case(&v.0)) {
            out.push(v);
        }
    }
    out.truncate(at_most);
    out
}

/// A game that banned an account, by the place the ban names.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ban {
    pub account: String,
    pub place: i64,
}

/// Whether a ban is of this game: the same place, or places the app knows to be of one universe (its SameGame).
pub fn same_game(known: &HashMap<i64, Known>, a: i64, b: i64) -> bool {
    a == b || known.get(&a).map(|g| g.universe).filter(|u| *u > 0).is_some_and(|u| known.get(&b).map(|g| g.universe) == Some(u))
}

/// The universe of a place as the stays and the looked-up games tell it (0: nobody knows).
pub fn universe_of(sessions: &[Session], known: &HashMap<i64, Known>, place: i64) -> i64 {
    sessions.iter().rev().find(|s| s.place == place && s.universe > 0).map(|s| s.universe).or_else(|| known.get(&place).map(|g| g.universe).filter(|u| *u > 0)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use crate::val::int;

    #[test]
    fn history_wire_preserves_nullable_fields_and_server_order() {
        let wire = serde_json::json!({"now":500,"sessions":[{"account":"one","label":null,"game":"","place":7,"universe":1,"preset":"p","start":1,"seen":null,"end":null,"reason":null,"code":null,"servers":[{"job":"a","place":7,"at":2},{"job":"b","place":7,"at":3}]}],"games":{"7":{"root":7,"name":"Demo","universe":1}},"bans":[]});
        let history: PlayHistory = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&history).unwrap(), wire);
        assert_eq!(servers_of(&history, "one", 1), vec![("b".to_owned(), 7, 3, "Demo".to_owned(), true)]);
        assert!(servers_of(&history, "other", 5).is_empty());
    }

    /// The table both this and the C# app are held to for a game's accounts (Tests/game-accounts-cases.json; the C#
    /// suite is "game-accounts"). Its times are minutes from its `now`.
    #[test]
    fn game_accounts_agree_with_the_app() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../Tests/game-accounts-cases.json");
        let table: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("the cases file")).expect("the cases as JSON");
        let now = table["now"].as_i64().expect("now");
        let at = |m: &Value| m.as_f64().map(|m| now + (m * 60_000.) as i64);
        let cases = table["cases"].as_array().expect("cases");
        assert!(cases.len() >= 10, "the table lost its cases");
        for case in cases {
            let what = case["what"].as_str().unwrap_or_default();
            let sessions: Vec<Session> = case["sessions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| Session {
                    account: s["account"].as_str().unwrap().into(),
                    label: s["label"].as_str().map(str::to_string),
                    preset: None,
                    reason: s["reason"].as_str().map(str::to_owned),
                    code: s["code"].as_i64(),
                    place: int(s, "place"),
                    universe: int(s, "universe"),
                    game: String::new(),
                    start: at(&s["start"]).unwrap(),
                    end: at(&s["end"]),
                    seen: None,
                    servers: Vec::new(),
                })
                .collect();
            let known: HashMap<i64, Known> = case["games"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(p, g)| (p.parse().unwrap(), Known { universe: int(g, "universe"), name: g["name"].as_str().unwrap_or_default().into(), root: int(g, "root") }))
                .collect();
            let got = game_accounts(&sessions, &known, int(case, "place"), int(case, "universe"), now);
            let want = case["expect"].as_array().unwrap();
            assert_eq!(got.len(), want.len(), "{what}: {got:?}");
            for (g, w) in got.iter().zip(want) {
                assert_eq!(g.account, w["account"].as_str().unwrap(), "{what}");
                assert!((g.seconds - w["seconds"].as_f64().unwrap()).abs() < 1e-6, "{what}: {} s", g.seconds);
                assert_eq!((g.kicks, g.idle, g.drops, g.now), (int(w, "kicks"), w["idle"].as_bool().unwrap(), int(w, "drops"), w["now"].as_bool().unwrap()), "{what}");
                assert_eq!(Some(g.last), at(&w["last"]), "{what}");
                assert_eq!(g.label.as_deref(), w["label"].as_str(), "{what}");
            }
        }
    }

    /// The table both this and the C# app are held to (Tests/played-games-cases.json; the C# suite is "played-games").
    /// Its times are minutes from its `now` (before it when below zero).
    #[test]
    fn agrees_with_the_app() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../Tests/played-games-cases.json");
        let table: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("the cases file")).expect("the cases as JSON");
        let now = table["now"].as_i64().expect("now");
        let at = |m: &Value| m.as_f64().map(|m| now + (m * 60_000.) as i64);
        let cases = table["cases"].as_array().expect("cases");
        assert!(cases.len() >= 12, "the table lost its cases");
        for case in cases {
            let what = case["what"].as_str().unwrap_or_default();
            let sessions: Vec<Session> = case["sessions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| Session { place: int(s, "place"), universe: int(s, "universe"), game: s["game"].as_str().unwrap_or_default().into(), start: at(&s["start"]).unwrap(), end: at(&s["end"]), seen: at(&s["seen"]), ..Default::default() })
                .collect();
            let known: HashMap<i64, Known> = case["games"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(p, g)| (p.parse().unwrap(), Known { universe: int(g, "universe"), name: g["name"].as_str().unwrap_or_default().into(), root: int(g, "root") }))
                .collect();
            let got = played(&sessions, &known, now);
            let want = case["expect"].as_array().unwrap();
            assert_eq!(got.len(), want.len(), "{what}: {got:?}");
            for (g, w) in got.iter().zip(want) {
                assert_eq!(g.name, w["name"].as_str().unwrap(), "{what}");
                assert_eq!(g.place, int(w, "place"), "{what}: {}", g.name);
                assert!((g.hours - w["hours"].as_f64().unwrap()).abs() < 1e-9, "{what}: {} hours {}", g.name, g.hours);
                assert_eq!(Some(g.last), at(&w["last"]), "{what}: {}", g.name);
            }
        }
    }
}
