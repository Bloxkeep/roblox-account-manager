//! Roblox's own yearly Replay of one account, as its app asks for it (apis.roblox.com, spotlight-collection
//! "roblox-replay"): a list of slides, each some words, games and people. The words come in the account's own language,
//! so a slide is told by what it holds (a date, a count beside game icons, a percentage, ranked games), never by its
//! words or its number: the slides an account gets and their order differ. A slide that fits none is kept as it was
//! written.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An account's Replay. What Roblox left out stands empty (0, "").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReplayStory {
    pub year: i32,
    /// The day the account joined Roblox: as "2026-10-11" where the date could be read, and as Roblox wrote it.
    pub joined: String,
    pub joined_words: String,
    /// Games played in the year, and the share (0 to 100) of players who played fewer.
    pub games_played: i64,
    pub games_over: i64,
    /// The kind of game it kept coming back to, as Roblox names it, and the share of players who do too.
    pub genre: String,
    pub genre_share: i64,
    /// The account is in the top so many percent of its most played game's players.
    pub top_share: i64,
    /// The games played most, the first first.
    pub top: Vec<ReplayGame>,
    /// Games Roblox showed beside the count (not ranked).
    pub played: Vec<ReplayGame>,
    /// The play style Roblox gave it, and the line under it.
    pub style: String,
    pub style_line: String,
    /// The pictures of the stage Roblox stands that style's avatar on (each style has its own set).
    pub stage: ReplayStage,
    /// Slides of a kind not known here.
    pub more: Vec<ReplaySlide>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReplayGame {
    pub universe_id: i64,
    pub name: String,
}

/// A play style's stage, as Roblox's pictures (asset ids; 0: none): the light and floor behind, the platform, and the
/// tilted frame behind the avatar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReplayStage {
    pub back: i64,
    pub platform: i64,
    pub frame: i64,
}

/// A slide as Roblox wrote it: its line, the part of it that stands out, and what is under it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReplaySlide {
    pub before: String,
    pub mark: String,
    pub after: String,
    pub line: String,
    pub games: Vec<ReplayGame>,
    pub users: Vec<i64>,
}

/// What Roblox answered.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Story(Box<ReplayStory>),
    /// Roblox has no Replay for this account.
    Without,
    /// An answer of another shape than the one known.
    Unread,
}

/// A slide's parts, before it is told what kind it is.
#[derive(Default)]
struct Parts {
    title: String,
    line: String,
    games: Vec<ReplayGame>,
    carousels: usize,
    users: Vec<i64>,
    pictures: usize,
    stage: ReplayStage,
}

/// Reads Roblox's answer. `now_year` and `now_month`: today's, for the year when the answer doesn't name it (a Replay
/// is out from December to January).
pub fn read(body: &str, now_year: i32, now_month: u32) -> Answer {
    let Ok(v) = serde_json::from_str::<Value>(body) else { return Answer::Unread };
    let Some(entries) = v["pageEntries"].as_array() else { return Answer::Unread };
    if entries.iter().any(|e| e["pageEntry"]["robloxComponent"].as_str().is_some_and(|c| c.contains("Fallback"))) {
        return Answer::Without;
    }
    let mut story = ReplayStory { year: year_named(&v).unwrap_or(season_year(now_year, now_month)), ..ReplayStory::default() };
    for e in entries {
        for (_, slide) in ordered(&e["inputData"]["verticalFeed"]) {
            let mut p = Parts::default();
            gather(&slide["inputData"], &mut p);
            put(&mut story, p);
        }
    }
    // (A story of nothing but unknown slides is still one; nothing at all isn't.)
    if (ReplayStory { year: 0, ..story.clone() }) == ReplayStory::default() { Answer::Unread } else { Answer::Story(Box::new(story)) }
}

/// The year whose Replay is out at a date: December's own, else the year before.
pub fn season_year(year: i32, month: u32) -> i32 {
    if month >= 12 { year } else { year - 1 }
}

/// Replays are out from December to the end of January.
pub fn in_season(month: u32) -> bool {
    month == 12 || month == 1
}

/// A feed's entries, in the order Roblox shows them (those it only loads ahead aren't in it).
fn ordered(feed: &Value) -> Vec<(&str, &Value)> {
    let Some(order) = feed["entryOrder"].as_array() else { return Vec::new() };
    order.iter().filter_map(|k| k.as_str()).filter_map(|k| Some((k, feed["entryMap"].get(k)?))).collect()
}

/// A slide's words, games, people and pictures. The first words that are neither a hint nor a share button are its line.
fn gather(input: &Value, p: &mut Parts) {
    for (key, part) in ordered(&input["verticalFeed"]) {
        let d = &part["inputData"];
        if let Some(text) = d.get("mediaTextSection").filter(|t| !t.is_null()) {
            if matches!(key, "hint" | "share") || !p.title.is_empty() {
                continue;
            }
            p.title = text["title"].as_str().unwrap_or_default().trim().to_string();
            p.line = plain(text["subtitle"].as_str().unwrap_or_default());
        } else if let Some(games) = d["experienceCarousel"]["universeItems"].as_array() {
            p.carousels += 1;
            let mut games: Vec<(i64, ReplayGame)> = games
                .iter()
                .filter_map(|g| {
                    let universe_id = whole(&g["universeId"])?;
                    let game = ReplayGame { universe_id, name: crate::val::entities(g["title"].as_str().unwrap_or_default().trim()) };
                    Some((whole(&g["rank"]).filter(|r| *r > 0).unwrap_or(i64::MAX), game))
                })
                .collect();
            games.sort_by_key(|g| g.0);
            for (_, g) in games {
                if !p.games.contains(&g) {
                    p.games.push(g);
                }
            }
        } else if let Some(users) = d["userList"]["userItems"].as_array() {
            p.users.extend(users.iter().filter_map(|u| whole(&u["userId"])));
        } else if let Some(pic) = d.get("imageCtaSection").filter(|i| !i.is_null()) {
            p.pictures += 1;
            let id = whole(&pic["imageAssetId"]).unwrap_or(0);
            match key {
                "background" => p.stage.back = id,
                "foreground" => p.stage.platform = id,
                "frame" => p.stage.frame = id,
                _ => {}
            }
        } else if d.get("verticalFeed").is_some_and(|i| !i.is_null()) {
            gather(d, p);
        }
    }
}

/// Puts a slide where it belongs in the story.
fn put(story: &mut ReplayStory, p: Parts) {
    let (before, mark, after) = split(&p.title);
    if before.is_empty() && mark.is_empty() && after.is_empty() {
        return;
    }
    let share = percent(&p.line);
    // One number alone stands out, beside several rows of one game each: how many games were played.
    if let Some(n) = only_number(&mark).filter(|_| p.carousels != 1 && p.users.is_empty() && story.games_played == 0 && (p.carousels > 1 || share > 0)) {
        story.games_played = n;
        story.games_over = share;
        story.played = p.games;
        return;
    }
    // One row of games: the most played one with its place ("#1"), or the ranked list.
    if p.carousels == 1 && p.users.is_empty() && !p.games.is_empty() {
        if p.games.len() > 1 {
            // (The list names its first too: it stands, whatever a slide before said.)
            story.top = p.games;
            return;
        }
        if story.top.is_empty() && mark.chars().any(|c| c.is_ascii_digit()) {
            story.top = p.games;
            story.top_share = share;
            return;
        }
    }
    if p.games.is_empty() && p.users.is_empty() && !mark.is_empty() {
        if let Some(day) = year_in(&mark).and(Some(date(&mark))).filter(|_| story.joined_words.is_empty()) {
            story.joined = day.unwrap_or_default();
            story.joined_words = mark;
            return;
        }
        if share > 0 && story.genre.is_empty() && !mark.chars().any(|c| c.is_ascii_digit()) {
            story.genre = mark;
            story.genre_share = share;
            return;
        }
        // Words between two slides ("Now for the big reveal").
        if p.line.is_empty() && !mark.chars().any(|c| c.is_ascii_digit()) {
            return;
        }
    }
    // A name on pictures, nothing in it standing out: the play style.
    if mark.is_empty() && p.pictures >= 2 && p.games.is_empty() && story.style.is_empty() {
        story.style = before;
        story.style_line = p.line;
        story.stage = p.stage;
        return;
    }
    story.more.push(ReplaySlide { before, mark, after, line: p.line, games: p.games, users: p.users });
}

fn whole(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok()).filter(|n| *n > 0)
}

/// A title as its words before, in and after `<mark …>`.
fn split(title: &str) -> (String, String, String) {
    let Some(at) = title.find("<mark") else { return (plain(title), String::new(), String::new()) };
    let (before, rest) = title.split_at(at);
    let Some(open) = rest.find('>') else { return (plain(before), String::new(), String::new()) };
    let rest = &rest[open + 1..];
    let (mark, after) = rest.split_once("</mark>").unwrap_or((rest, ""));
    (plain(before), plain(mark), plain(after))
}

/// Roblox's rich text without its tags and escapes, the spaces drawn together.
fn plain(text: &str) -> String {
    let (mut out, mut tag) = (String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            // (A "<" that opens no tag is the text's own: "<3".)
            '<' if chars.peek().is_some_and(|n| *n == '/' || n.is_ascii_alphabetic()) => {
                tag = true;
                out.push(' ');
            }
            '>' if tag => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    crate::val::entities(&out).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The number beside a percent sign, before or after it ("37%", "%37", "37 %"); 0 without one.
fn percent(text: &str) -> i64 {
    let chars: Vec<char> = text.chars().collect();
    let Some(at) = chars.iter().position(|c| matches!(c, '%' | '％' | '٪')) else { return 0 };
    let digits = |it: &mut dyn Iterator<Item = &char>| -> Vec<char> { it.skip_while(|c| c.is_whitespace()).take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).copied().collect() };
    let mut before = digits(&mut chars[..at].iter().rev());
    before.reverse();
    let found = if before.is_empty() { digits(&mut chars[at + 1..].iter()) } else { before };
    let text: String = found.iter().map(|c| if *c == ',' { '.' } else { *c }).collect();
    let n = text.trim_matches('.').parse::<f64>().unwrap_or(0.);
    // (Under one percent is told as one.)
    if n > 0. { (n.round() as i64).clamp(1, 100) } else { 0 }
}

/// A text that is one whole number, its thousands marked or not.
fn only_number(text: &str) -> Option<i64> {
    let digits: String = text.chars().filter(|c| !matches!(c, '.' | ',' | '\'' | '’') && !c.is_whitespace()).collect();
    (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())).then(|| digits.parse().ok()).flatten().filter(|n| *n > 0)
}

fn numbers(text: &str) -> Vec<i64> {
    text.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

/// A year Roblox has been there for, in a text of more than that number alone (the Thai calendar's too).
fn year_in(text: &str) -> Option<i32> {
    let n = numbers(text);
    if n.len() < 2 {
        return None;
    }
    n.iter().find_map(|n| match n {
        2004..=2199 => Some(*n as i32),
        2547..=2742 => Some((*n - 543) as i32),
        _ => None,
    })
}

/// "Oct 11, 2026" (Roblox's English) or a date all in numbers with the year first or the month's number plain
/// ("2026年10月11日", "11 thg 10, 2026"), as "2026-10-11". None where the day and the month can't be told apart.
fn date(text: &str) -> Option<String> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let year = year_in(text)?;
    let rest: Vec<i64> = numbers(text).into_iter().filter(|n| *n < 100).collect();
    let low = text.to_lowercase();
    let word = low.split(|c: char| !c.is_ascii_alphabetic()).find_map(|w| MONTHS.iter().position(|m| w.starts_with(m) && w.len() >= 3));
    let (month, day) = match (rest.as_slice(), word) {
        ([day], Some(m)) => (m as i64 + 1, *day),
        ([m, d], _) if text.contains('月') || text.contains('월') => (*m, *d),
        ([d, m], _) if low.contains("thg") || low.contains("tháng") => (*m, *d),
        _ => return None,
    };
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then(|| format!("{year:04}-{month:02}-{day:02}"))
}

/// The year the answer itself names ("Check out your 2026 Roblox Replay!").
fn year_named(v: &Value) -> Option<i32> {
    match v {
        Value::Object(o) => o.iter().find_map(|(k, v)| match v.as_str() {
            Some(s) if k == "ctaButtonText" => numbers(s).into_iter().find(|n| (2020..2200).contains(n)).map(|n| n as i32),
            _ => year_named(v),
        }),
        Value::Array(a) => a.iter().find_map(year_named),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn words(title: &str, line: &str) -> Value {
        json!({ "inputData": { "mediaTextSection": { "title": title, "subtitle": line, "ctaButtonText": "" } } })
    }
    fn games(list: &[(i64, &str, i64)]) -> Value {
        json!({ "inputData": { "experienceCarousel": { "universeItems": list.iter().map(|(u, n, r)| json!({ "universeId": u, "title": n, "rank": r })).collect::<Vec<_>>() } } })
    }
    fn picture() -> Value {
        json!({ "inputData": { "imageCtaSection": { "imageAssetId": "5" } } })
    }
    fn people(ids: &[i64]) -> Value {
        json!({ "inputData": { "userList": { "userItems": ids.iter().map(|u| json!({ "userId": u })).collect::<Vec<_>>() } } })
    }
    fn feed(parts: Vec<(&str, Value)>) -> Value {
        json!({ "inputData": { "verticalFeed": { "entryOrder": parts.iter().map(|p| p.0).collect::<Vec<_>>(), "entryMap": parts.iter().map(|p| (p.0.to_string(), p.1.clone())).collect::<serde_json::Map<_, _>>() } } })
    }
    fn answer(slides: Vec<(&str, Value)>) -> String {
        let mut page = feed(slides);
        page["pageEntry"] = json!({ "robloxComponent": "RobloxReplay121726Feed" });
        json!({ "pageEntries": [page] }).to_string()
    }
    fn story(slides: Vec<(&str, Value)>) -> ReplayStory {
        match read(&answer(slides), 2026, 12) {
            Answer::Story(s) => *s,
            other => panic!("{other:?}"),
        }
    }
    const M: &str = "<mark color=\"#335FFF\" transparency=\"0\">";

    #[test]
    fn reads_an_accounts_replay() {
        let mut share = words("Share", "");
        share["inputData"]["mediaTextSection"]["ctaButtonText"] = json!("Check out your 2026 Roblox Replay!");
        let s = story(vec![
            ("slide-1", feed(vec![("headline", json!({ "inputData": {} })), ("hint", words("Swipe up to start", "Scroll down to start"))])),
            ("slide-2", feed(vec![("headline", words(&format!("You joined Roblox on {M} Oct 11, 2026 </mark>"), ""))])),
            ("slide-15", feed(vec![("icon-1", games(&[(7, "Adopt Me!", 0)])), ("icon-2", games(&[(8, "Pets &amp; Co", 0)])), ("headline", words(&format!("You played {M} 6 </mark> games this year"), "That's more than 37% of all players"))])),
            ("slide-5", feed(vec![("headline", words(&format!("You kept coming back to {M} RPG </mark> games"), "Only 3% of players do"))])),
            ("slide-6", feed(vec![("headline", words(&format!("Let's see some of your {M} top games </mark>"), ""))])),
            ("slide-7", feed(vec![("game", games(&[(9, "Grand Piece Online", 0)])), ("rank", words(&format!("{M} #1 </mark> most played"), "You're in the top 17% of its players")), ("share", share)])),
            ("slide-16", feed(vec![("heading", words(&format!("Your {M} top 5 </mark> games"), "")), ("games", games(&[(8, "Pets", 2), (9, "Grand Piece Online", 1)]))])),
            ("slide-13", feed(vec![("headline", words(&format!("Now for the big {M} reveal </mark>"), "")), ("hint", words("Swipe up", "Scroll")), ("glow", picture())])),
            ("slide-14", feed(vec![("background", picture()), ("frame", picture()), ("foreground", json!({ "inputData": { "imageCtaSection": { "imageAssetId": 7 } } })), ("avatars", people(&[1])), ("headline", words("Visionary Adventurer", "Survive, explore, repeat")), ("share", words("Share", ""))])),
        ]);
        assert_eq!((s.year, s.joined.as_str(), s.joined_words.as_str()), (2026, "2026-10-11", "Oct 11, 2026"));
        assert_eq!((s.games_played, s.games_over, s.played.len(), s.played[1].name.as_str()), (6, 37, 2, "Pets & Co"));
        assert_eq!((s.genre.as_str(), s.genre_share, s.top_share), ("RPG", 3, 17));
        assert_eq!(s.top.iter().map(|g| g.universe_id).collect::<Vec<_>>(), [9, 8]);
        assert_eq!((s.style.as_str(), s.style_line.as_str()), ("Visionary Adventurer", "Survive, explore, repeat"));
        assert_eq!(s.stage, ReplayStage { back: 5, platform: 7, frame: 5 });
        assert!(s.more.is_empty(), "{:?}", s.more);
    }

    #[test]
    fn reads_other_languages_by_what_a_slide_holds() {
        let s = story(vec![
            ("a", feed(vec![("headline", words("Bạn đã tham gia Roblox vào <mark>11 thg 10, 2019</mark>", ""))])),
            ("b", feed(vec![("i", games(&[(1, "A", 0)])), ("j", games(&[(2, "B", 0)])), ("headline", words("Bu yıl <mark>1.204</mark> oyun oynadın", "Tüm oyuncuların %37,5'inden fazla"))])),
            ("c", feed(vec![("headline", words("<mark>Nhập vai</mark>", "Chỉ 0,4 % người chơi"))])),
        ]);
        assert_eq!((s.joined.as_str(), s.games_played, s.games_over, s.genre.as_str(), s.genre_share), ("2019-10-11", 1204, 38, "Nhập vai", 1));
        assert_eq!(date("2019年3月5日").as_deref(), Some("2019-03-05"));
        assert_eq!(plain("You <3 <b>it</b>  all"), "You <3 it all");
        assert_eq!(date("Mar 5, 2019").as_deref(), Some("2019-03-05"));
        // (Day or month first isn't told: kept as Roblox wrote it, not guessed.)
        assert_eq!(date("05/03/2019"), None);
        assert_eq!(year_in("5 มี.ค. 2562"), Some(2019));
    }

    #[test]
    fn keeps_a_slide_it_does_not_know_and_an_account_of_one_game() {
        let s = story(vec![
            ("f", feed(vec![("avatars", people(&[1, 2])), ("headline", words("Your top friend was <mark>Someone</mark>", "42 hours together"))])),
            ("g", feed(vec![("game", games(&[(9, "Only One", 0)])), ("rank", words("<mark>#1</mark> most played", ""))])),
        ]);
        assert_eq!((s.more.len(), s.more[0].users.len(), s.more[0].mark.as_str(), s.more[0].before.as_str()), (1, 2, "Someone", "Your top friend was"));
        assert_eq!((s.top.len(), s.top_share, s.games_played), (1, 0, 0));
    }

    #[test]
    fn tells_no_replay_from_an_answer_it_cannot_read() {
        let mut none: Value = serde_json::from_str(&answer(vec![("header", json!({}))])).unwrap();
        none["pageEntries"][0]["pageEntry"]["robloxComponent"] = json!("RobloxReplay120726FallbackFeed");
        assert_eq!(read(&none.to_string(), 2026, 12), Answer::Without);
        assert_eq!(read(&answer(vec![]), 2026, 12), Answer::Unread);
        assert_eq!(read("<html>", 2026, 12), Answer::Unread);
        assert_eq!((season_year(2026, 12), season_year(2027, 1)), (2026, 2026));
    }
}
