//! What a Console line is coloured by (stats.rs › console): its [source] by what it is about, the words that say how it
//! went, the figures in the source's own hue, and the long ids set back. Bloxkeep's notes are English in every language;
//! an account's own lines come with their tone already (activity.rs).
use std::{ops::Range, sync::LazyLock};

use regex::Regex;

/// What a line is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    /// Opening, joining, rejoining and closing games.
    Play,
    /// Sign-ins and Roblox's human checks.
    SignIn,
    /// Bloxkeep's and Roblox's versions, mods and Fast Flags.
    Updates,
    /// The Roblox windows and the PC they run on: Anti-AFK, RAM, arranging, sound.
    Windows,
    /// What was asked of a site: Roblox's, the wiki's, Discord's.
    Web,
    /// Any other work of the app.
    Other,
    /// The app's notes about itself, of use only when something is wrong.
    Own,
}

impl Area {
    /// None: the page's greys.
    pub fn hue(self) -> Option<u32> {
        match self {
            Area::Play => Some(0x4db8ff),
            Area::SignIn => Some(0x2ec4b6),
            Area::Updates => Some(0xb388ff),
            Area::Windows => Some(0xff8fc7),
            Area::Web => Some(0x8fa8d8),
            Area::Other | Area::Own => None,
        }
    }
}

pub fn area(source: &str, text: &str) -> Area {
    let s = source.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| s.contains(w));
    if s == "bloxkeep" {
        // (A note with no source of its own: by how it starts.)
        let starts = |words: &[&str]| words.iter().any(|w| text.starts_with(w));
        return if starts(&["Roblox's check", "Sign-in", "Captcha", "Check answer", "Join held", "Roblox renewed"]) {
            Area::SignIn
        } else if starts(&["Roblox window", "Roblox account", "Roblox pid", "Launch requested"]) {
            Area::Play
        } else if starts(&["Update "]) {
            Area::Updates
        } else {
            Area::Own
        };
    }
    if has(&["main window", "control", "ui frames", "memory", "heap", "slow process", "interface", "tray", "alpha", "message box", "command "]) {
        Area::Own
    } else if has(&["sign-in", "captcha", "check", "login", "password", "two-step", "cookie", "puzzle", "solve"]) && !has(&["status check"]) {
        Area::SignIn
    } else if has(&["update", "build", "mods", "fast flags", "weao", "installs"]) {
        Area::Updates
    } else if has(&["afk", "ram", "cpu", "capacity", "taskbar", "arrange", "window", "mute", "cores", "monitor", "live view", "raw input"]) {
        Area::Windows
    } else if has(&["rejoin", "launch", "roblox start", "roblox launch", "game", "close", "closing", "join", "restart", "schedule", "switch server", "drop", "multi-roblox", "macro"]) {
        Area::Play
    } else if has(&["http", "wiki", "status check", "roblox tab", "roblox said", "website", "friend", "community", "discord", "picture", "server", "robux", "party", "online count", "avatars", "remote"]) {
        Area::Web
    } else {
        Area::Other
    }
}

/// What a stretch of a line's words is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// It went right.
    Good,
    /// It didn't.
    Trouble,
    /// A figure, a version.
    Value,
    /// An id, a key, a time in full: there for a search, not for reading.
    Id,
}

static TROUBLE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\b(?:failed|refused|timed out|no answer(?: in time)?|network error|connection lost|lost connection|HTTP [45]\d\d|returned [45]\d\d|Roblox [45]\d\d|error \d+|not opened|not rejoined|not loaded|stopped answering|still isn't answering|didn't \w+|doesn't \w+|couldn't \w+|can't be \w+|crashed|over its [\d.,]+ [KMG]B)")
});
static GOOD: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:done|opened|recovered|solved|succeeded|saved|rejoined|joined|answered again|already here|ready to install)\b"));
static ID: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\bversion-[0-9a-f]{8,}|\b\w+=(?:\d{4}-\d\d-\d\dT[\d:.]+Z|\d{5,}\b)?|\((?:pids? )?\d{4,}(?:, ?\d{4,})*\)|\b(?:pids?|account|place|window|holder) (?:[0-9a-f]{8}\b|\d{4,}\b)|\[[\w/]+\.rs:\d+\]|\+?0x[0-9A-Fa-f]+")
});
static VALUE: LazyLock<Regex> = LazyLock::new(|| re(r"\b\d+(?:[.,:×]\d+)*(?:-(?:alpha|beta)\.\d+)?(?: ?(?:[KMG]B|ms|s|min|h|FPS)\b| ?%)?"));

fn re(p: &str) -> Regex {
    Regex::new(p).expect("a pattern of our own")
}

/// The stretches of `text` with a colour of their own, in order, none over another. The app's notes about itself keep
/// only what went wrong.
pub fn marks(text: &str, area: Area) -> Vec<(Range<usize>, Mark)> {
    let mut out: Vec<(Range<usize>, Mark)> = Vec::new();
    let mut add = |r: Range<usize>, m: Mark| {
        if !r.is_empty() && !out.iter().any(|(o, _)| o.start < r.end && r.start < o.end) {
            out.push((r, m));
        }
    };
    // ("0 not opened" is nothing wrong, "0 opened" and "not opened" nothing done.)
    let after = |at: usize, words: &[&str]| words.iter().any(|w| text[..at].ends_with(w));
    let none = |at: usize| after(at, &["0 "]) && !text[..at - 2].ends_with(|c: char| c.is_ascii_digit() || c == '.' || c == ',');
    for m in TROUBLE.find_iter(text).filter(|m| !none(m.start())) {
        add(m.range(), Mark::Trouble);
    }
    if area != Area::Own {
        for m in GOOD.find_iter(text).filter(|m| !none(m.start()) && !after(m.start(), &["not ", "n't ", "after ", "be ", "windows "])) {
            add(m.range(), Mark::Good);
        }
        for m in ID.find_iter(text) {
            // ("window 40532": the number alone is the id.)
            let from = m.as_str().find(' ').filter(|_| !m.as_str().starts_with('(')).map_or(m.start(), |i| m.start() + i + 1);
            add(from..m.end(), Mark::Id);
        }
        for m in VALUE.find_iter(text) {
            add(m.range(), Mark::Value);
        }
    }
    out.sort_by_key(|(r, _)| r.start);
    out
}

/// `marks` with the stretches `over` (in order) cut out of them.
pub fn cut(marks: &[(Range<usize>, Mark)], over: &[Range<usize>]) -> Vec<(Range<usize>, Mark)> {
    let mut out = Vec::new();
    for (r, m) in marks {
        let mut at = r.start;
        for o in over.iter().filter(|o| o.start < r.end && r.start < o.end) {
            if at < o.start {
                out.push((at..o.start, *m));
            }
            at = at.max(o.end);
        }
        if at < r.end {
            out.push((at..r.end, *m));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Area, Mark, area, cut, marks};

    fn said<'a>(text: &'a str, a: Area, what: Mark) -> Vec<&'a str> {
        marks(text, a).into_iter().filter(|(_, m)| *m == what).map(|(r, _)| &text[r]).collect()
    }

    #[test]
    fn sources_by_what_they_are_about() {
        for (s, t, want) in [
            ("Launch", "done", Area::Play), ("Game", "", Area::Play), ("Rejoin", "", Area::Play), ("Close", "", Area::Play),
            ("Anti-AFK", "", Area::Windows), ("RAM limit", "", Area::Windows), ("Taskbar buttons", "", Area::Windows),
            ("Roblox builds", "", Area::Updates), ("Update", "", Area::Updates),
            ("Captcha window", "", Area::SignIn), ("Bot check", "", Area::SignIn), ("Status check", "", Area::Web), ("Wiki", "", Area::Web),
            ("Main window", "", Area::Own), ("Control", "", Area::Own),
            ("Bloxkeep", "Roblox window 14076 runs 0.751", Area::Play), ("Bloxkeep", "Sign-in over IPv4", Area::SignIn), ("Bloxkeep", "UI frames asked", Area::Own),
        ] {
            assert_eq!(area(s, t), want, "{s}: {t}");
        }
    }

    #[test]
    fn how_it_went() {
        let t = "done, 1 opened, 0 not opened, 0 skipped.";
        assert_eq!(said(t, Area::Play, Mark::Good), ["done", "opened"]);
        assert!(said(t, Area::Play, Mark::Trouble).is_empty());
        assert_eq!(said("done, 0 opened, 1 not opened.", Area::Play, Mark::Trouble), ["not opened"]);
        assert_eq!(said("done, 0 opened, 1 not opened.", Area::Play, Mark::Good), ["done"]);
        assert_eq!(said("done, 10 opened, 10 not opened.", Area::Play, Mark::Trouble), ["not opened"]);
        assert_eq!(said("HTTP 403.", Area::Web, Mark::Trouble), ["HTTP 403"]);
        assert_eq!(said("lookup of 1 place(s) failed (network error (no answer in time))", Area::Play, Mark::Trouble), ["failed", "network error", "no answer in time"]);
        assert_eq!(said("The window stopped answering (5 s so far).", Area::Own, Mark::Trouble), ["stopped answering"]);
        assert!(marks("frames 3395, done", Area::Own).is_empty());
    }

    #[test]
    fn figures_and_ids() {
        let t = "Roblox window 40532 held 2601 MB, over its 512 MB: emptied (again no sooner than 30 s).";
        assert_eq!(said(t, Area::Windows, Mark::Id), ["40532"]);
        assert_eq!(said(t, Area::Windows, Mark::Value), ["2601 MB", "30 s"]);
        assert_eq!(said(t, Area::Windows, Mark::Trouble), ["over its 512 MB"]);
        let t = "Roblox window 14076 runs 0.751.0.7511602 from version-c1f9d027352b4852";
        assert_eq!(said(t, Area::Play, Mark::Value), ["0.751.0.7511602"]);
        assert_eq!(said(t, Area::Play, Mark::Id), ["14076", "version-c1f9d027352b4852"]);
        let t = "Roblox pid=40532 state=ingame at=2026-12-22T21:22:56.858Z";
        assert_eq!(said(t, Area::Play, Mark::Id), ["pid=40532", "state=", "at=2026-12-22T21:22:56.858Z"]);
    }

    /// Whatever a line holds, its marks are in order, apart and on whole characters.
    #[test]
    fn never_over_one_another() {
        for t in ["", "đã mở 3 cửa sổ, lỗi 279 ×31", "0 not opened", "0 opened", "failed failed 12%12% (40532)", "×4 → 12:30 不明 12 MB pid=1 =5"] {
            for a in [Area::Play, Area::Own] {
                let m = marks(t, a);
                assert!(m.windows(2).all(|w| w[0].0.end <= w[1].0.start), "{t}");
                assert!(m.iter().all(|(r, _)| t.get(r.clone()).is_some()), "{t}");
            }
        }
        let m = [(2..10, Mark::Value), (12..14, Mark::Id)];
        assert_eq!(cut(&m, &[4..6, 13..20]), [(2..4, Mark::Value), (6..10, Mark::Value), (12..13, Mark::Id)]);
    }
}
