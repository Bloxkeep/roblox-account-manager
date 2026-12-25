// A release's notes as they are read in What's new: what is new as cards, each with its name and what it
// does; what got better as rows; what was fixed small, in two columns. The notes themselves are plain sentences
// (whatsnew.json), so the emoji after a line comes from what its English sentence speaks of.
use bk_base::state::ReleaseDto;
use gpui_kit::{prelude::*, *};

use crate::{kit::*, shell::Root, theme::*};

/// A card's ground on a dialog, whose own is as light as a card's on a page.
pub fn on_dialog() -> Hsla {
    ca(TEXT, 0.05)
}

/// A subject: the words that speak of it, and its emoji, "" where
/// none belongs: a dry or a sour matter (a ban, an update, a list) is told plainly. The one named first in a note is what the note is
/// about; the subjects of the second list are named in nearly every note ("a Roblox window", "the game"), so they
/// count only where none of the first is.
type Subject = (&'static [&'static str], &'static str);

/// Things named by two words that each speak of something else.
const NAMED: &[Subject] = &[
    (&["network tab"], "🌐"),
    (&["emoji picker"], "😄"),
    (&["profile effects"], "✨"),
];

const ABOUT: &[Subject] = &[
    (&["antivirus", "administrator", "uninstaller"], "🛡️"),
    (&["captcha", "press-and-hold", "human check", "check page", "verification"], "🧩"),
    (&["2-step", "password", "passcode", "authenticator"], "🔒"),
    (&["cookie", "cookies", "sign-in", "sign in", "signed in", "signing in", "signs in", "login"], "🔑"),
    (&["ban", "bans", "banned", "appeal", "appeals"], ""),
    (&["anti-afk", "light afk", "afk"], "😴"),
    (&["macro", "macros", "recording", "key", "keys", "typed", "altgr", "shortcut", "shortcuts", "hotkey"], "⌨️"),
    (&["mute", "muted", "sound", "volume"], "🔊"),
    (&["song", "songs", "music", "spotify", "album"], "🎵"),
    (&["recap"], "📅"),
    (&["limited", "limiteds", "on sale"], "🏷️"),
    (&["robux", "price", "prices", "paid access", "marketplace", "shop"], "💰"),
    (&["closet", "outfit", "outfits", "accessories", "item to your avatar", "profile frame"], "👕"),
    (&["profile picture", "headshot", "avatar", "3d avatar"], "🙂"),
    (&["effect", "effects", "animation", "animations", "pixel art"], "✨"),
    (&["theme", "themes", "scene", "scenes", "color pickers", "home picture"], "🎨"),
    (&["game stats", "game's stats", "stats", "statistics", "chart", "charts", "ranking"], "📈"),
    (&["network tab", "network", "vpn", "internet", "offline", "ipv6", "proxy"], "🌐"),
    (&["ram", "memory", "cpu", "gpu", "frames a second", "fps", "graphics card", "faster", "slowly"], "⚡"),
    (&["rejoin", "rejoins", "rejoined", "reconnect", "reconnects", "teleport", "kick from a game", "kicked"], ""),
    (&["private server", "private servers", "public server", "public servers", "servers", "server countries", "server"], ""),
    (&["roblox update", "roblox updates", "update box", "asks to update", "update", "updates", "updater", "older roblox", "old build", "new versions", "new build", "newest build"], ""),
    (&["microsoft store", "corestrap", "bloxstrap", "launcher", "launch options", "installer"], ""),
    (&["find items", "quick search", "search", "filters"], "🔍"),
    (&["discord", "/pc", "bot"], "👾"),
    (&["party", "chat", "chats", "messages", "messaging", "feedback", "bug reports", "error log"], "💬"),
    (&["emoji", "emojis"], "😄"),
    (&["inbox", "notification", "notifications", "notice"], "🔔"),
    (&["language", "languages", "vietnamese", "translated"], "🗣️"),
    (&["friend", "friends", "friend's"], "🤝"),
    (&["community", "communities", "groups"], ""),
    (&["badge", "badges"], "🏅"),
    (&["preset", "presets"], ""),
    (&["schedule", "schedules", "timer", "screen time", "game hours"], "⏰"),
    (&["activity", "history"], ""),
    (&["backup", "backups", "vault", "import"], "💾"),
    (&["mini window", "overlay", "arrange"], ""),
    (&["tray", "taskbar", "status bar", "sidebar", "title bar", "tab bar"], ""),
    (&["scroll", "scrolling", "scroll bar", "mouse", "hovering", "clicks"], ""),
    (&["clip", "clips", "what's new"], "🎬"),
];

const BESIDE: &[Subject] = &[
    (&["roblox settings", "setting", "settings"], ""),
    (&["home"], ""),
    (&["window", "windows", "minimised", "minimized", "dialog", "dialogs", "screens"], ""),
    (&["game", "games", "game's page", "wiki", "codes"], ""),
    (&["account", "accounts", "profile", "profiles", "face", "faces"], ""),
    (&["list", "lists", "page", "pages"], ""),
];

/// In every other note: only where nothing else is.
const LAST: &[Subject] = &[(&["roblox", "roblox's"], "")];

/// Where `word` stands in `text` as a word of its own.
fn stands(text: &str, word: &str) -> Option<usize> {
    let part = |ch: Option<char>| ch.is_some_and(|ch| ch.is_alphanumeric());
    text.match_indices(word).map(|(i, _)| i).find(|i| !part(text[..*i].chars().next_back()) && !part(text[i + word.len()..].chars().next()))
}

/// What a note speaks of first, as its emoji.
fn subject(text: &str) -> Option<&'static str> {
    let text = text.to_lowercase().replace('’', "'");
    [NAMED, ABOUT, BESIDE, LAST].into_iter().find_map(|list| {
        // (Of two that start at one place, the longer: "game stats", not "game".)
        list.iter()
            .flat_map(|(words, sign)| words.iter().filter_map(|w| stands(&text, w).map(|at| (at, usize::MAX - w.len(), *sign))))
            .min_by_key(|(at, len, _)| (*at, *len))
            .map(|(.., sign)| sign)
    })
}

/// A note as it is drawn.
pub struct Note {
    pub sign: &'static str,
    pub title: Option<String>,
    /// Where it is, said in brackets after its title ("Settings › Roblox version").
    place: Option<String>,
    pub text: String,
}

/// `en`: the note in English, which its emoji is taken from; `shown`: in the language shown. `kind`: its group.
pub fn note(en: &str, shown: &str, kind: &str) -> Note {
    let (name, _) = split(en);
    // (What was wrong or is gone has none either.)
    let sign = if matches!(kind, "fixed" | "removed") { "" } else { name.as_deref().and_then(subject).or_else(|| subject(en)).unwrap_or_default() };
    let (title, text) = split(shown);
    let (title, place) = match title {
        Some(t) => match t.strip_suffix(')').and_then(|t| t.rsplit_once(" (")) {
            Some((name, place)) => (Some(name.to_string()), Some(place.to_string())),
            None => (Some(t), None),
        },
        None => (None, None),
    };
    Note { sign, title, place, text }
}

/// Words with their note's emoji after them.
pub fn signed(words: &str, sign: &str) -> String {
    if sign.is_empty() { words.to_string() } else { format!("{words}\u{a0}{sign}") }
}

/// "Title: what it does" as its title and its words; a note without a short title before its first ": " is all words.
fn split(note: &str) -> (Option<String>, String) {
    match note.find(": ") {
        Some(i) if i > 0 && note[..i].chars().count() <= 60 && !note[..i].contains('.') => {
            let text = &note[i + 2..];
            // (Under its own title it starts a sentence: "choose it…" reads "Choose it…".)
            let mut chars = text.chars();
            let text = match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            };
            (Some(note[..i].to_string()), text)
        }
        _ => (None, note.to_string()),
    }
}

/// An icon on a tile of its own colour.
pub fn tile(icon_name: &str, tone: u32, size: f32) -> Div {
    tile_of(icon(icon_name, (size * 0.52).round(), c(tone)), tone, size)
}

/// The same round an icon made elsewhere (one that moves: icon_play.rs).
pub fn tile_of(mark: impl IntoElement, tone: u32, size: f32) -> Div {
    div().size(px(size)).flex_none().rounded(px(if size > 34. { R_M } else { R_S })).bg(ca(tone, if light() { 0.16 } else { 0.15 })).flex().items_center().justify_center().child(mark)
}

/// Cards of uneven heights side by side, each under the shorter column (`tall`: about how tall one is).
fn columns(n: usize, gap: f32, items: Vec<(f32, AnyElement)>) -> Div {
    let mut cols: Vec<(f32, Vec<AnyElement>)> = (0..n.max(1)).map(|_| (0., Vec::new())).collect();
    for (tall, el) in items {
        let at = (0..cols.len()).min_by(|a, b| cols[*a].0.total_cmp(&cols[*b].0)).unwrap_or(0);
        cols[at].0 += tall + gap;
        cols[at].1.push(el);
    }
    div().flex().items_start().gap(px(gap)).children(cols.into_iter().map(|(_, els)| div().flex_1().min_w_0().flex().flex_col().gap(px(gap)).children(els)))
}

/// About how many lines `text` takes at `size` in `w`.
fn lines(text: &str, size: f32, w: f32) -> f32 {
    (text.chars().count() as f32 * size * 0.53 / w.max(40.)).ceil()
}

/// One of a release's groups under its name and how many there are. `wide`: the room it has.
fn group(root: &Root, kind: &'static str, title: Option<String>, notes: Vec<Note>, wide: f32) -> Div {
    let two = wide > 500.;
    let count = notes.len();
    let head = title.map(|t| {
        div()
            .flex()
            .items_baseline()
            .gap(px(8.))
            .child(div().text_size(px(T_L)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(t))
            .child(div().text_size(px(T_M)).text_color(c(MUTED)).font_features(tnum()).child(count.to_string()))
    });
    let _ = root;
    let body = match kind {
        "new" | "own" => {
            const PAD: f32 = 14.;
            // (A lone one has the whole width.)
            let n = if two && count > 1 { 2 } else { 1 };
            let w = (wide - 10. * (n - 1) as f32) / n as f32 - 2. * PAD;
            let cards = notes.into_iter().map(|it| {
                let tall = 2. * PAD + it.title.as_ref().map_or(0., |t| lines(t, T_L, w) * 20. + 4.) + it.place.as_ref().map_or(0., |_| 20.) + lines(&it.text, T_M, w) * 20.;
                // (A note without a name says it all in its sentence, which is read as one.)
                let named = it.title.is_some();
                let card = div()
                    .p(px(PAD))
                    .rounded(px(R_L))
                    .bg(on_dialog())
                    .flex()
                    .flex_col()
                    .children(it.title.map(|t| div().text_size(px(T_L)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(signed(&t, it.sign))))
                    .children(it.place.map(|p| div().mt(px(2.)).text_size(px(T_S)).line_height(px(17.)).text_color(c(MUTED)).child(p)))
                    .child(div().when(named, |d| d.mt(px(4.))).text_size(px(T_M)).line_height(px(20.)).text_color(c(if named { TEXT_2 } else { TEXT })).child(if named { it.text } else { signed(&it.text, it.sign) }));
                (tall, card.into_any_element())
            });
            columns(n, 10., cards.collect())
        }
        "improved" => div().rounded(px(R_L)).bg(on_dialog()).py(px(4.)).flex().flex_col().children(notes.into_iter().enumerate().map(|(i, it)| {
            div()
                .mx(px(14.))
                .py(px(10.))
                .when(i > 0, |d| d.border_t_1().border_color(c(LINE)))
                .text_size(px(T_M))
                .line_height(px(20.))
                .map(|d| match it.title {
                    Some(t) => d
                        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(signed(&t, it.sign)))
                        .children(it.place.map(|p| div().text_size(px(T_S)).line_height(px(17.)).text_color(c(MUTED)).child(p)))
                        .child(div().text_color(c(TEXT_2)).child(it.text)),
                    None => d.text_color(c(TEXT)).child(signed(&it.text, it.sign)),
                })
        })),
        _ => {
            let n = if two && count > 1 { 2 } else { 1 };
            let w = (wide - 28. - 20. * (n - 1) as f32) / n as f32;
            let rows = notes.into_iter().map(|it| {
                let text = match it.title {
                    Some(t) => format!("{t}: {}", it.text),
                    None => it.text,
                };
                let text = signed(&text, it.sign);
                let tall = lines(&text, T_S, w) * 17.;
                let row = div().text_size(px(T_S)).line_height(px(17.)).text_color(c(TEXT_2)).child(text);
                (tall, row.into_any_element())
            });
            div().rounded(px(R_L)).bg(on_dialog()).px(px(14.)).py(px(13.)).child(columns(n, 12., rows.collect()))
        }
    };
    div().flex().flex_col().gap(px(10.)).children(head).child(body)
}

/// A release's groups: its own lines, then New, Improved, Fixed and Removed. `also`: the emoji of the features shown above them.
pub fn release(root: &Root, rel: &ReleaseDto, also: &[&'static str], wide: f32) -> Vec<Div> {
    let vi = root.i18n.vietnamese;
    let all = |en: &[String], own: &[String], kind: &str| -> Vec<Note> {
        let shown = if vi && !own.is_empty() { own } else { en };
        // (The two lists go line by line; where one has more, a line's emoji comes from its own words.)
        shown.iter().enumerate().map(|(i, s)| note(en.get(i).filter(|_| en.len() == shown.len()).unwrap_or(s), s, kind)).collect()
    };
    let mut out = Vec::new();
    // (One emoji once in a release: the second of a kind says nothing more.)
    let mut seen: Vec<&str> = also.iter().copied().collect();
    let mut once = |mut notes: Vec<Note>| {
        for n in &mut notes {
            if seen.contains(&n.sign) { n.sign = "" } else { seen.push(n.sign) }
        }
        notes
    };
    let own = all(rel.en.as_deref().unwrap_or_default(), rel.vi.as_deref().unwrap_or_default(), "own");
    let own = once(own);
    if !own.is_empty() {
        out.push(group(root, "own", (!also.is_empty()).then(|| root.tr("wn.also")), own, wide));
    }
    for (part, kind) in [(&rel.new, "new"), (&rel.improved, "improved"), (&rel.fixed, "fixed"), (&rel.removed, "removed")] {
        let notes = part.as_ref().map(|n| all(&n.en, &n.vi, kind)).unwrap_or_default();
        let notes = once(notes);
        if !notes.is_empty() {
            out.push(group(root, kind, Some(root.tr(&format!("wn.kind.{kind}"))), notes, wide));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{ReleaseDto, note, subject};

    /// Every note there has ever been: few find no emoji of their own.
    #[test]
    fn every_note_has_its_emoji() {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let all: Vec<ReleaseDto> = serde_json::from_str(&std::fs::read_to_string(here.join("../RobloxManager/whatsnew.json")).unwrap()).unwrap();
        let (mut n, mut none) = (0, Vec::new());
        for r in &all {
            for part in [&r.new, &r.improved, &r.fixed, &r.removed].into_iter().flatten() {
                assert_eq!(part.en.len(), part.vi.len(), "{}", r.version);
                for en in &part.en {
                    n += 1;
                    if subject(en).is_none() {
                        none.push(en.clone());
                    }
                }
            }
        }
        assert!(none.len() * 50 < n, "{} of {n}: {none:#?}", none.len());
        for (text, sign) in [
            ("Game stats: each game's numbers for every account", "📈"),
            ("Emoji picker in the profile's thought bubble, chats: groups, search", "😄"),
            ("Activity shows each visit, and how many servers it went through.", ""),
            ("A Roblox window that closes on its own says why.", ""),
            ("Roblox's press-and-hold check is solved before Roblox opens", "🧩"),
        ] {
            assert_eq!(subject(text), Some(sign), "{text}");
        }
        let n = note("Hold Roblox updates (Settings › Roblox version): when a new build is out", "Hoãn cập nhật (Cài đặt › Phiên bản Roblox): khi có bản mới", "new");
        assert_eq!((n.sign, n.title.as_deref(), n.place.as_deref(), n.text.as_str()), ("", Some("Hoãn cập nhật"), Some("Cài đặt › Phiên bản Roblox"), "Khi có bản mới"));
    }
}
