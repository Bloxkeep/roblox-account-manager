//! An album picture found by the song's name, for a song whose music app gives Windows none. Spotify gives none for some
//! songs the whole time they play (Naughty Boy's "La La La" in a measured run, while the songs around it all had one),
//! and the card then showed only the note mark. Asked of Apple's iTunes Search (no key, no sign-in): the store of the
//! PC's region first (a Vietnamese song is in Apple's Vietnamese store and not in its US one), then the US store.
//! Only a song whose name and one of whose artists match is taken: a near name (a remix, a cover by someone else) would
//! put another record's picture on the card.
//!
//! And for a song whose picture is no album's: played with its music video, Spotify hands Windows a still of the video
//! in the song's name, black bars and all (`still_of_video`).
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
/// `album`: of the records the song is on, the one whose picture is wanted (the first found when it is on none by that
/// name).
pub fn find(title: &str, artist: &str, album: &str) -> Option<String> {
    let key = key_of(title, artist, album);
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
    let (title, artist, album) = (title.to_string(), artist.to_string(), album.to_string());
    crate::threads::run(move || {
        let look = match look_up(&title, &artist, &album) {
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

fn key_of(title: &str, artist: &str, album: &str) -> String {
    format!("{title}\u{1}{artist}\u{1}{album}")
}

/// Whether the stores are being asked for this song now.
pub fn asking(title: &str, artist: &str, album: &str) -> bool {
    matches!(BOOK.lock().unwrap_or_else(|p| p.into_inner()).get(&key_of(title, artist, album)), Some(Look::Asking))
}

/// Whether they didn't answer when last asked for it.
pub fn unanswered(title: &str, artist: &str, album: &str) -> bool {
    matches!(BOOK.lock().unwrap_or_else(|p| p.into_inner()).get(&key_of(title, artist, album)), Some(Look::Failed(_)))
}

/// A picture that is a video's frame and no album cover: wider than tall, or with a black bar of one height along two
/// facing edges and a picture between them that reaches the other two (a mark on a black cover doesn't). Given with
/// what to show when the album's own isn't found: a 4:3 frame's bars cut off and its middle taken, any other as it is
/// (None).
pub fn still_of_video(bytes: &[u8]) -> Option<Option<Vec<u8>>> {
    const N: u32 = 100;
    let whole = image::load_from_memory(bytes).ok()?;
    let small = whole.thumbnail_exact(N, N).to_luma8();
    let bar_of = |across: bool, dark: u8| -> Option<u32> {
        let at = |x: u32, y: u32| if across { small.get_pixel(x, y)[0] } else { small.get_pixel(y, x)[0] };
        let black = |y: u32| (0..N).all(|x| at(x, y) <= dark);
        let first = (0..N).find(|y| !black(*y))?;
        let last = (0..N).find(|y| !black(N - 1 - y))?;
        let reaches = |from: u32| (from..from + 3).any(|x| (first..N - last).any(|y| at(x, y) > dark + dark / 5));
        ((4..=40).contains(&first) && last >= 4 && first.abs_diff(last) <= 2 && reaches(0) && reaches(N - 3)).then_some(first)
    };
    // (A night scene is hardly lighter than its bars: those of a 4:3 frame are known by their height, and are black.)
    let bar = |across: bool| bar_of(across, 20).or_else(|| bar_of(across, 2).filter(|b| (11..=14).contains(b)));
    let (w, h) = (whole.width(), whole.height());
    let over = bar(true);
    if over.is_none() && bar(false).is_none() && f64::from(w) < f64::from(h) * 1.2 {
        return None;
    }
    // (12.5 % each: a 16:9 picture in a 4:3 frame, squeezed to a square on its way here.)
    let cut = over.filter(|b| (11..=14).contains(b)).and_then(|_| {
        let bar = h / 8 + h / 100;
        let tall = h - 2 * bar;
        let wide = tall * 16 / 9;
        let whole = whole.crop_imm(0, bar, w, tall).resize_exact(wide, tall, image::imageops::FilterType::Triangle).crop_imm((wide - tall) / 2, 0, tall, tall);
        let mut out = std::io::Cursor::new(Vec::new());
        whole.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(out.into_inner())
    });
    Some(cut)
}

fn look_up(title: &str, artist: &str, album: &str) -> Result<Option<String>, String> {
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
            .query("limit", "25")
            .query("country", &store)
            .call()
            .map_err(|e| e.to_string())?
            .into_string()
            .map_err(|e| e.to_string())
            .and_then(|body| serde_json::from_str(&body).map_err(|e| e.to_string()))?;
        if let Some(url) = pick(&answer, title, artist, album) {
            return Ok(Some(url));
        }
    }
    Ok(None)
}

/// The result that is this song by one of these artists, on this album when it is on it there, else the first: its
/// picture, at 300 px (the size Spotify gives Windows).
fn pick(answer: &serde_json::Value, title: &str, artist: &str, album: &str) -> Option<String> {
    let (want, by) = (plain(title), artists(artist));
    let ours = other_take(title);
    let on = plain(album);
    let found: Vec<(bool, String)> = answer.get("results")?.as_array()?.iter().filter_map(|r| {
        let full = r.get("trackName")?.as_str()?;
        let theirs = artists(r.get("artistName")?.as_str()?);
        // (Another take of the song, a remix or a live one, is another record with its own picture.)
        if plain(full) != want || other_take(full) != ours || !theirs.iter().any(|a| by.contains(a)) {
            return None;
        }
        let small = r.get("artworkUrl100")?.as_str()?;
        let there = !on.is_empty() && r.get("collectionName").and_then(|c| c.as_str()).is_some_and(|c| plain(c) == on);
        Some((there, small.replace("/100x100bb.", "/300x300bb.")))
    }).collect();
    found.iter().find(|(there, _)| *there).or(found.first()).map(|(_, url)| url.clone())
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
        assert_eq!(pick(&answer, "Hymn for the Weekend", "Coldplay", "").as_deref(), Some("https://x/c/300x300bb.jpg"));
        assert_eq!(pick(&answer, "Hymn for the Weekend", "Adele", ""), None);
        assert_eq!(pick(&answer, "Hymn for the Weekend - Seeb Remix", "Coldplay", "").as_deref(), Some("https://x/a/300x300bb.jpg"));
        assert_eq!(other_take("Somebody That I Used to Know (feat. Kimbra)"), Vec::<&str>::new());
    }

    #[test]
    fn the_album_it_is_played_from_comes_first() {
        let answer = serde_json::json!({"results": [
            {"trackName": "Rather Be (feat. Jess Glynne)", "artistName": "Clean Bandit", "collectionName": "Rather Be (feat. Jess Glynne)", "artworkUrl100": "https://x/a/100x100bb.jpg"},
            {"trackName": "Rather Be (feat. Jess Glynne)", "artistName": "Clean Bandit", "collectionName": "New Eyes (Deluxe)", "artworkUrl100": "https://x/b/100x100bb.jpg"}
        ]});
        let of = |album: &str| pick(&answer, "Rather Be (feat. Jess Glynne)", "Clean Bandit", album);
        assert_eq!(of("New Eyes").as_deref(), Some("https://x/b/300x300bb.jpg"));
        assert_eq!(of("Another").as_deref(), Some("https://x/a/300x300bb.jpg"));
    }

    /// A picture of `size` with what `ink` says at each place (0..1 each way).
    fn picture(size: (u32, u32), ink: impl Fn(f32, f32) -> u8) -> Vec<u8> {
        let im = image::GrayImage::from_fn(size.0, size.1, |x, y| image::Luma([ink(x as f32 / size.0 as f32, y as f32 / size.1 as f32)]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma8(im).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_videos_frame_is_no_album_cover() {
        let between = |at: f32, bar: f32| if at < bar || at > 1. - bar { 0 } else { 160 };
        // A 4:3 frame's still, squeezed to a square: its bars go, its middle stays square.
        let cut = still_of_video(&picture((300, 300), |_, y| between(y, 0.125))).flatten().expect("cut");
        let cut = image::load_from_memory(&cut).unwrap().to_luma8();
        assert_eq!(cut.width(), cut.height());
        assert!(cut.pixels().all(|p| p[0] > 100));
        // One of a night scene, hardly lighter than its bars, and a dark cover without any.
        let night = |x: f32, y: f32| if between(y, 0.125) == 0 { 0 } else if (0.4..0.6).contains(&x) { 60 } else { 5 };
        assert!(still_of_video(&picture((300, 300), night)).flatten().is_some());
        assert_eq!(still_of_video(&picture((300, 300), |x, y| if (0.4..0.6).contains(&x) && (0.4..0.6).contains(&y) { 60 } else { 5 })), None);
        // Other bars, and a picture wider than tall.
        assert_eq!(still_of_video(&picture((300, 300), |_, y| between(y, 0.22))), Some(None));
        assert_eq!(still_of_video(&picture((300, 300), |x, _| between(x, 0.1))), Some(None));
        assert_eq!(still_of_video(&picture((640, 360), |_, _| 160)), Some(None));
        // Covers: a full one, a mark in the middle of black, black below only, all black.
        assert_eq!(still_of_video(&picture((300, 300), |_, _| 160)), None);
        assert_eq!(still_of_video(&picture((300, 300), |x, y| between(x, 0.2).min(between(y, 0.2)))), None);
        assert_eq!(still_of_video(&picture((300, 300), |_, y| if y > 0.8 { 0 } else { 160 })), None);
        assert_eq!(still_of_video(&picture((300, 300), |_, _| 0)), None);
        assert_eq!(still_of_video(b"no picture"), None);
    }

    /// The pictures named in BLOXKEEP_TEST_PICTURES (";" between): what each is taken for, a still's cut put beside it.
    #[test]
    #[ignore]
    fn sorts_real_pictures() {
        for path in std::env::var("BLOXKEEP_TEST_PICTURES").unwrap_or_default().split(';').filter(|p| !p.is_empty()) {
            let still = still_of_video(&std::fs::read(path).unwrap());
            println!("{path}: {}", match &still { None => "an album's", Some(None) => "a video's, left as it is", Some(Some(_)) => "a video's, cut" });
            if let Some(Some(cut)) = still {
                std::fs::write(format!("{path}.cut.png"), cut).unwrap();
            }
        }
    }

    /// Asks Apple's store for real (needs the internet): `cargo test --bin bloxkeep-ui song_cover -- --ignored`.
    #[test]
    #[ignore]
    fn finds_real_songs() {
        for (title, artist) in [("La La La", "Naughty Boy, Sam Smith"), ("End of Beginning", "Djo"), ("Chúng Ta Của Hiện Tại", "Sơn Tùng M-TP")] {
            let found = look_up(title, artist, "");
            println!("{title} | {artist} -> {found:?}");
            assert!(matches!(found, Ok(Some(_))));
        }
        // (The record it was played from, on the picture Spotify itself shows: New Eyes, not the single's.)
        let new_eyes = look_up("Rather Be (feat. Jess Glynne)", "Clean Bandit", "New Eyes");
        println!("Rather Be on New Eyes -> {new_eyes:?}");
        assert_ne!(new_eyes, look_up("Rather Be (feat. Jess Glynne)", "Clean Bandit", ""));
        assert_eq!(look_up("No Such Song Anywhere Qwzx", "Nobody Qwzx", ""), Ok(None));
    }
}
