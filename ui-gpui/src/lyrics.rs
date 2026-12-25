//! A song's words with the time each line is sung at, for the song's card. They come from LRCLIB (lrclib.net, an open
//! library people add to; no key, no sign-in) and are asked for only while the card shows them. Asked by the song's name
//! and its first artist; how long the song is says which of the records kept there is the one that plays (another take
//! of a song is longer or shorter, and its lines would come at the wrong time).
#![cfg_attr(not(any(feature = "core", feature = "shot")), allow(dead_code))]

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::song_cover::{artists, other_take, plain};

/// One line and when it starts, in ms. No words: the song goes on without any for a while.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub at: u64,
    pub words: String,
}

/// One record of the song's words, and how long its song is.
#[derive(Clone, Debug)]
pub struct Take {
    length: u64,
    /// Said to be the same take of the song as the one that plays (not its remix, not a live one).
    same: bool,
    pub lines: Arc<Vec<Line>>,
}

#[derive(Clone, Debug)]
pub enum Look {
    Asking,
    /// Every record with timed words, none when there is no such song.
    Found(Arc<Vec<Take>>),
    /// No answer (offline, the library busy).
    Failed(Instant),
}

static BOOK: LazyLock<Mutex<HashMap<String, Look>>> = LazyLock::new(Default::default);
/// Songs kept in the book; past this many it starts over.
const KEPT: usize = 200;
const RETRY: Duration = Duration::from_secs(60);
/// How far a record's length may be from the song's: more, and its lines are another take's.
const OFF: u64 = 3000;
/// A stretch without words shorter than this is not shown as one.
const PAUSE: u64 = 4000;
/// No song's words come near these.
const LINES: usize = 1000;
const LETTERS: usize = 400;

fn key(title: &str, artist: &str) -> String {
    format!("{title}\u{1}{artist}")
}

/// What is known of this song's words; nothing is asked.
pub fn known(title: &str, artist: &str) -> Option<Look> {
    BOOK.lock().unwrap_or_else(|p| p.into_inner()).get(&key(title, artist)).cloned()
}

/// This song's words. The first call asks for them on a pool thread; one that got no answer is asked again after a
/// minute, or at once with `again`.
pub fn find(title: &str, artist: &str, again: bool) -> Look {
    let key = key(title, artist);
    let mut book = BOOK.lock().unwrap_or_else(|p| p.into_inner());
    match book.get(&key) {
        Some(Look::Failed(at)) if again || at.elapsed() >= RETRY => {}
        Some(look) => return look.clone(),
        None => {}
    }
    if book.len() >= KEPT {
        book.retain(|_, l| matches!(l, Look::Asking));
    }
    book.insert(key.clone(), Look::Asking);
    drop(book);
    let (title, artist) = (title.to_string(), artist.to_string());
    crate::threads::run(move || {
        let look = match look_up(&title, &artist) {
            Ok(takes) => {
                #[cfg(feature = "core")]
                crate::core::log::note(&format!("Lyrics for the song playing: {} timed record(s) found", takes.len()));
                Look::Found(Arc::new(takes))
            }
            Err(e) => {
                #[cfg(feature = "core")]
                crate::core::log::warn(&format!("Lyrics for the song playing: no answer: {e}"));
                let _ = e;
                Look::Failed(Instant::now())
            }
        };
        BOOK.lock().unwrap_or_else(|p| p.into_inner()).insert(key, look);
    });
    Look::Asking
}

/// The record for a song `length` ms long: the same take first, then the nearest in length.
pub fn pick(takes: &[Take], length: u64) -> Option<&Take> {
    takes.iter().filter(|t| t.length.abs_diff(length) <= OFF).min_by_key(|t| (!t.same, t.length.abs_diff(length)))
}

/// The line sung at `ms`: the last that has started.
pub fn line_at(lines: &[Line], ms: u64) -> usize {
    lines.partition_point(|l| l.at <= ms).saturating_sub(1)
}

fn look_up(title: &str, artist: &str) -> Result<Vec<Take>, String> {
    // (A hidden shot's words from a file, or none at all: nothing is asked of the web for a shot.)
    #[cfg(feature = "shot")]
    if let Ok(file) = std::env::var("BLOXKEEP_SHOT_LYRICS") {
        if let Some(ms) = std::env::var("BLOXKEEP_SHOT_LYRICS_AFTER").ok().and_then(|v| v.parse().ok()) {
            std::thread::sleep(Duration::from_millis(ms));
        }
        return match file.as_str() {
            "none" => Ok(Vec::new()),
            "fail" => Err("a shot without an answer".into()),
            _ => std::fs::read_to_string(&file).map(|t| vec![Take { length: 145_000, same: true, lines: Arc::new(read(&t)) }]).map_err(|e| e.to_string()),
        };
    }
    let agent = crate::net::builder().timeout(Duration::from_secs(12)).build();
    let first = artists(artist).into_iter().next().unwrap_or_default();
    let name = plain(title);
    let ask = |with: &[(&str, &str)]| -> Result<serde_json::Value, String> {
        let mut call = agent.get("https://lrclib.net/api/search");
        for (k, v) in with {
            call = call.query(k, v);
        }
        call.call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string()).and_then(|body| serde_json::from_str(&body).map_err(|e| e.to_string()))
    };
    let found = takes(&ask(&[("track_name", &name), ("artist_name", &first)])?, title, artist);
    if !found.is_empty() {
        return Ok(found);
    }
    // (Kept under another spelling of the artist: searched by all of it at once.)
    Ok(takes(&ask(&[("q", &format!("{name} {first}"))])?, title, artist))
}

/// The records in an answer that are this song by one of these artists and have timed words.
fn takes(answer: &serde_json::Value, title: &str, artist: &str) -> Vec<Take> {
    let (want, by, ours) = (plain(title), artists(artist), other_take(title));
    let one = |r: &serde_json::Value| {
        let full = r.get("trackName")?.as_str()?;
        let theirs = artists(r.get("artistName")?.as_str()?);
        if plain(full) != want || !theirs.iter().any(|a| by.contains(a)) {
            return None;
        }
        let lines = read(r.get("syncedLyrics")?.as_str()?);
        let length = (r.get("duration")?.as_f64()? * 1000.).max(0.) as u64;
        lines.iter().any(|l| !l.words.is_empty()).then(|| Take { length, same: other_take(full) == ours, lines: Arc::new(lines) })
    };
    answer.as_array().map(|all| all.iter().filter_map(one).collect()).unwrap_or_default()
}

/// The lines of an .lrc text ("[01:02.34] words", a line sung twice with both its times), in order. A stretch without
/// words is one empty line, at the start too.
fn read(text: &str) -> Vec<Line> {
    let mut all: Vec<Line> = Vec::new();
    let mut shift = 0i64;
    for row in text.lines() {
        let mut rest = row.trim();
        let mut times = Vec::new();
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            match (time(tag), tag.split_once(':')) {
                (Some(t), _) => times.push(t),
                // (Every line comes that much sooner.)
                (None, Some((k, v))) if k.trim().eq_ignore_ascii_case("offset") => shift = v.trim().parse().unwrap_or(0),
                _ => {}
            }
            rest = after.trim_start();
        }
        let words: String = without_marks(rest).chars().filter(|c| !c.is_control()).take(LETTERS).collect();
        let words = words.trim();
        // (A stretch without words is written as nothing or as a note.)
        let words = if words.chars().all(|c| "♪♫♬.… ".contains(c)) { "" } else { words };
        all.extend(times.into_iter().map(|at| Line { at, words: words.to_string() }));
    }
    for l in &mut all {
        l.at = l.at.saturating_add_signed(-shift);
    }
    all.sort_by_key(|l| l.at);
    all.truncate(LINES);
    if all.first().is_some_and(|l| l.at >= PAUSE && !l.words.is_empty()) {
        all.insert(0, Line { at: 0, words: String::new() });
    }
    let next: Vec<u64> = all.iter().skip(1).map(|l| l.at).chain([u64::MAX]).collect();
    let mut kept: Vec<Line> = Vec::with_capacity(all.len());
    for (l, next) in all.into_iter().zip(next) {
        if l.words.is_empty() && (next.saturating_sub(l.at) < PAUSE || kept.last().is_some_and(|k| k.words.is_empty())) {
            continue;
        }
        kept.push(l);
    }
    kept
}

/// "01:02.34" (or "01:02:34", "1:02") in ms.
fn time(tag: &str) -> Option<u64> {
    let (m, s) = tag.trim().split_once(':')?;
    let (s, part) = s.split_once(['.', ':']).unwrap_or((s, ""));
    let whole = |v: &str| if v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) { None } else { v.parse::<u64>().ok() };
    let part = if part.is_empty() { 0 } else { whole(part)?.checked_mul(1000)? / 10u64.checked_pow(part.len() as u32)? };
    whole(m)?.checked_mul(60_000)?.checked_add(whole(s)?.checked_mul(1000)?)?.checked_add(part)
}

/// The words without the marks of single words' times ("<01:02.34>").
fn without_marks(row: &str) -> String {
    let mut out = String::with_capacity(row.len());
    let mut rest = row;
    while let Some((before, after)) = rest.split_once('<') {
        out.push_str(before);
        match after.split_once('>') {
            Some((tag, on)) if time(tag).is_some() => rest = on.strip_prefix(' ').filter(|_| out.ends_with(' ') || out.is_empty()).unwrap_or(on),
            _ => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(at: u64, words: &str) -> Line {
        Line { at, words: words.into() }
    }

    #[test]
    fn times_are_read_as_written() {
        assert_eq!(time("01:02.34"), Some(62_340));
        assert_eq!(time("1:02"), Some(62_000));
        assert_eq!(time("00:05.5"), Some(5_500));
        assert_eq!(time("00:05:120"), Some(5_120));
        for not in ["ar:Someone", "offset:200", "", "1", "-1:20", "99999999999999999999:00", "00:01.99999999999999999999999"] {
            assert_eq!(time(not), None, "{not}");
        }
    }

    #[test]
    fn lines_come_in_order_with_the_stretches_without_words() {
        let text = "[ar:Nobody]\n[00:10.00] second\n[00:06.00][00:40.00] chorus\n\n[00:12.00]\n[00:12.50] third\n[00:15.00] ♪\n[00:30.00]\nno time here";
        assert_eq!(read(text), vec![line(0, ""), line(6_000, "chorus"), line(10_000, "second"), line(12_500, "third"), line(15_000, ""), line(40_000, "chorus")]);
        assert_eq!(read("[00:01.00] at once"), vec![line(1_000, "at once")]);
        assert_eq!(read("[offset:+500]\n[00:01.00] a\n[00:00.20] b"), vec![line(0, "b"), line(500, "a")]);
        assert_eq!(read("[00:01.00] <00:01.00> one <00:01.50> two"), vec![line(1_000, "one two")]);
        assert_eq!(read("[00:01.00] a < b"), vec![line(1_000, "a < b")]);
        assert!(read("").is_empty() && read("just words\nand more").is_empty());
    }

    #[test]
    fn the_line_sung_now() {
        let l = read("[00:01.00] a\n[00:02.00] b\n[00:03.00] c");
        assert_eq!([0, 999, 1_000, 2_500, 90_000].map(|ms| line_at(&l, ms)), [0, 0, 0, 1, 2]);
        assert_eq!(line_at(&[], 5), 0);
    }

    #[test]
    fn only_this_songs_words_are_taken() {
        let r = |name: &str, by: &str, secs: f64, words: &str| serde_json::json!({"trackName": name, "artistName": by, "duration": secs, "syncedLyrics": words});
        let mut unsung = r("Song", "A", 200., "");
        unsung["syncedLyrics"] = serde_json::Value::Null;
        let answer = serde_json::json!([
            r("Song", "Somebody Else", 200., "[00:01.00] other"),
            r("Another Song", "A", 200., "[00:01.00] other"),
            unsung,
            r("Song (Live)", "A", 200.5, "[00:01.00] live"),
            r("Song", "A & B", 202., "[00:01.00] right"),
            r("Song", "A", 240., "[00:01.00] long"),
        ]);
        let t = takes(&answer, "Song", "A");
        assert_eq!(t.len(), 3);
        // (The same take before a nearer one that says it is another.)
        assert_eq!(pick(&t, 200_400).unwrap().lines[0].words, "right");
        assert_eq!(pick(&t, 239_000).unwrap().lines[0].words, "long");
        assert!(pick(&t, 220_000).is_none());
        assert!(takes(&serde_json::json!({"error": "x"}), "Song", "A").is_empty());
    }

    /// Asks the library for real (needs the internet): `cargo test --bin bloxkeep-ui lyrics -- --ignored`. Says only how
    /// many lines there are.
    #[test]
    #[ignore]
    fn finds_real_songs() {
        for (title, artist, secs) in [("Rather Be (feat. Jess Glynne)", "Clean Bandit", 228), ("Blinding Lights", "The Weeknd", 200), ("Nơi Này Có Anh", "Sơn Tùng M-TP", 260), ("Dynamite", "BTS", 199)] {
            let t = look_up(title, artist).unwrap();
            let one = pick(&t, secs * 1000).map(|t| t.lines.len());
            println!("{title}: {} records, {one:?} lines", t.len());
            assert!(one.is_some_and(|n| n > 10), "{title}");
        }
        assert!(look_up("No Such Song Anywhere Qwzx", "Nobody Qwzx").unwrap().is_empty());
    }
}
