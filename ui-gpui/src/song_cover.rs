//! An album picture found by the song's name, for a song whose music app gives Windows none. Spotify gives none for some
//! songs the whole time they play (Naughty Boy's "La La La" in a measured run, while the songs around it all had one),
//! and the card then showed only the note mark. Asked of Apple's iTunes Search (no key, no sign-in): the store of the
//! PC's region first (a Vietnamese song is in Apple's Vietnamese store and not in its US one), then the US store.
//! Only a song whose name and one of whose artists match is taken: a near name (a remix, a cover by someone else) would
//! put another record's picture on the card.
#![cfg_attr(not(any(feature = "core", feature = "shot")), allow(dead_code))]

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

enum Look {
    Asking,
    /// The picture's address, or None when the stores have no such song.
    Found(Option<String>),
    /// No answer (offline, the store busy): asked again after `RETRY`.
    Failed(Instant),
}

static BOOK: LazyLock<Mutex<HashMap<String, Look>>> = LazyLock::new(Default::default);
/// Songs kept in the book; past this many it starts over (a song played again is looked for again).
const KEPT: usize = 500;
const RETRY: Duration = Duration::from_secs(60);

/// The picture's address for this song once found. None while it is looked for (the first ask starts the look, on a
/// pool thread), when the stores have no such song, or when they didn't answer (asked again a minute later).
pub fn find(title: &str, artist: &str) -> Option<String> {
    let key = format!("{title}\u{1}{artist}");
    let mut book = BOOK.lock().unwrap_or_else(|p| p.into_inner());
    match book.get(&key) {
        Some(Look::Found(url)) => return url.clone(),
        Some(Look::Asking) => return None,
        Some(Look::Failed(at)) if at.elapsed() < RETRY => return None,
        _ => {}
    }
    if book.len() >= KEPT {
        book.retain(|_, l| matches!(l, Look::Asking));
    }
    book.insert(key.clone(), Look::Asking);
    drop(book);
    let (title, artist) = (title.to_string(), artist.to_string());
    crate::threads::run(move || {
        let look = match look_up(&title, &artist) {
            Ok(url) => {
                #[cfg(feature = "core")]
                crate::core::log::note(&format!(
                    "Music app gave no album picture for a song; by its name: {}",
                    if url.is_some() { "found in Apple's store" } else { "not in Apple's store" }
                ));
                Look::Found(url)
            }
            Err(e) => {
                #[cfg(feature = "core")]
                crate::core::log::warn(&format!("Music app gave no album picture for a song; looking it up by its name failed: {e}"));
                let _ = e;
                Look::Failed(Instant::now())
            }
        };
        BOOK.lock().unwrap_or_else(|p| p.into_inner()).insert(key, look);
    });
    None
}

fn look_up(title: &str, artist: &str) -> Result<Option<String>, String> {
    let agent = crate::net::builder().timeout(Duration::from_secs(10)).build();
    let first_artist = artists(artist).into_iter().next().unwrap_or_default();
    let term = format!("{} {first_artist}", plain(title));
    // (The store of the song's own writing first: a PC set to the United States plays Vietnamese songs too, and Apple's
    // US store doesn't have them.)
    let mut stores: Vec<String> = Vec::new();
    for store in [script_store(&format!("{title} {artist}")).map(str::to_string), Some(region()), Some("US".to_string())].into_iter().flatten() {
        if !stores.contains(&store) {
            stores.push(store);
        }
    }
    for store in stores {
        let answer: serde_json::Value = agent
            .get("https://itunes.apple.com/search")
            .query("term", &term)
            .query("media", "music")
            .query("entity", "song")
            .query("limit", "10")
            .query("country", &store)
            .call()
            .map_err(|e| e.to_string())?
            .into_string()
            .map_err(|e| e.to_string())
            .and_then(|body| serde_json::from_str(&body).map_err(|e| e.to_string()))?;
        if let Some(url) = pick(&answer, title, artist) {
            return Ok(Some(url));
        }
    }
    Ok(None)
}

/// The first result that is this song by one of these artists: its picture, at 300 px (the size Spotify gives Windows).
fn pick(answer: &serde_json::Value, title: &str, artist: &str) -> Option<String> {
    let (want, by) = (plain(title), artists(artist));
    let ours = other_take(title);
    answer.get("results")?.as_array()?.iter().find_map(|r| {
        let full = r.get("trackName")?.as_str()?;
        let theirs = artists(r.get("artistName")?.as_str()?);
        // (Another take of the song, a remix or a live one, is another record with its own picture.)
        if plain(full) != want || other_take(full) != ours || !theirs.iter().any(|a| by.contains(a)) {
            return None;
        }
        let small = r.get("artworkUrl100")?.as_str()?;
        Some(small.replace("/100x100bb.", "/300x300bb."))
    })
}

/// A song's name without what stores add after it: "(feat. …)", "[… Remix]", " - 2023 Remaster". Lower case.
pub(crate) fn plain(name: &str) -> String {
    let cut = [" (", " [", " - "].iter().filter_map(|s| name.find(s)).min().unwrap_or(name.len());
    name[..cut].trim().to_lowercase()
}

/// Which other take of a song its name says it is (remix, live, acoustic…), from what follows the name itself.
pub(crate) fn other_take(name: &str) -> Vec<&'static str> {
    let cut = [" (", " [", " - "].iter().filter_map(|s| name.find(s)).min().unwrap_or(name.len());
    let rest = name[cut..].to_lowercase();
    ["remix", "mix", "live", "acoustic", "instrumental", "karaoke", "sped up", "slowed", "version", "edit", "cover", "demo"]
        .into_iter()
        .filter(|w| rest.contains(w))
        .collect()
}

/// The artists named in one line ("A, B & C", "A feat. B", "A x B"), lower case.
pub(crate) fn artists(line: &str) -> Vec<String> {
    let mut all = vec![line.to_lowercase()];
    for sep in [", ", " & ", " feat. ", " ft. ", " x ", " and "] {
        all = all.iter().flat_map(|a| a.split(sep).map(str::to_string).collect::<Vec<_>>()).collect();
    }
    all.into_iter().map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect()
}

/// The store a song's writing points to: Vietnamese letters, Hangul, kana or Thai.
fn script_store(text: &str) -> Option<&'static str> {
    const VIETNAMESE: &str = "ăâđêôơưạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ";
    text.to_lowercase().chars().find_map(|c| match c {
        _ if VIETNAMESE.contains(c) => Some("VN"),
        '\u{AC00}'..='\u{D7A3}' | '\u{1100}'..='\u{11FF}' => Some("KR"),
        '\u{3040}'..='\u{30FF}' => Some("JP"),
        '\u{0E00}'..='\u{0E7F}' => Some("TH"),
        _ => None,
    })
}

/// The PC's region as Windows has it (Settings › Time & language › Region), two letters: which Apple store to ask first.
fn region() -> String {
    #[cfg(windows)]
    {
        let mut buf = [0u16; 16];
        let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultGeoName(buf.as_mut_ptr(), buf.len() as i32) };
        if n > 1 {
            let name = String::from_utf16_lossy(&buf[..(n - 1) as usize]);
            if name.len() == 2 && name.chars().all(|c| c.is_ascii_alphabetic()) {
                return name.to_ascii_uppercase();
            }
        }
    }
    "US".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_artists_match_as_stores_write_them() {
        assert_eq!(plain("Somebody That I Used to Know (feat. Kimbra)"), plain("Somebody That I Used To Know"));
        assert_eq!(plain("I'm Yours - 2023 Remaster"), "i'm yours");
        assert_eq!(artists("Naughty Boy, Sam Smith"), vec!["naughty boy", "sam smith"]);
        assert_eq!(artists("ARTBAT & David Guetta"), vec!["artbat", "david guetta"]);
        let answer = serde_json::json!({"results": [
            {"trackName": "Hymn for the Weekend (Seeb Remix)", "artistName": "Coldplay", "artworkUrl100": "https://x/a/100x100bb.jpg"},
            {"trackName": "Hymn for the Weekend", "artistName": "Twinkle Twinkle Little Rock Star", "artworkUrl100": "https://x/b/100x100bb.jpg"},
            {"trackName": "Hymn for the Weekend", "artistName": "Coldplay", "artworkUrl100": "https://x/c/100x100bb.jpg"}
        ]});
        assert_eq!(pick(&answer, "Hymn for the Weekend", "Coldplay").as_deref(), Some("https://x/c/300x300bb.jpg"));
        assert_eq!(pick(&answer, "Hymn for the Weekend", "Adele"), None);
        assert_eq!(pick(&answer, "Hymn for the Weekend - Seeb Remix", "Coldplay").as_deref(), Some("https://x/a/300x300bb.jpg"));
        assert_eq!(other_take("Somebody That I Used to Know (feat. Kimbra)"), Vec::<&str>::new());
    }

    /// Asks Apple's store for real (needs the internet): `cargo test --bin bloxkeep-ui song_cover -- --ignored`.
    #[test]
    #[ignore]
    fn finds_real_songs() {
        for (title, artist) in [("La La La", "Naughty Boy, Sam Smith"), ("End of Beginning", "Djo"), ("Chúng Ta Của Hiện Tại", "Sơn Tùng M-TP")] {
            let found = look_up(title, artist);
            println!("{title} | {artist} -> {found:?}");
            assert!(matches!(found, Ok(Some(_))));
        }
        assert_eq!(look_up("No Such Song Anywhere Qwzx", "Nobody Qwzx"), Ok(None));
    }
}
