//! Holding a Roblox build back, on Bloxkeep's own builds (roblox_builds.rs): when Roblox serves a newer build, the build
//! windows opened on until then (the old one) can go on being the one new windows open on, for as long as the person
//! set (none, 12 hours, a day, two days), and they can move to the new one sooner or back to the old one, never past two
//! days from when Bloxkeep first saw the new build. Counting from that sighting, not from a pick: picking again doesn't
//! make the old build last longer.
//!
//! What is held is kept in "hold.json" beside the builds, so it lasts through a restart of Bloxkeep. The old build stays
//! on disk until the two days end; one that is gone (cleared, or never here) is fetched again by its version, as Roblox
//! keeps old builds on its setup server.

use serde::{Deserialize, Serialize};

use crate::core::roblox_builds;

/// The longest a build is held back, in seconds: two days from when Bloxkeep first saw the newer one.
pub const MOST: i64 = 48 * 3600;
/// The holds a person can pick, in hours (0: none, new windows open on the new build at once).
pub const HOURS: [u32; 4] = [0, 12, 24, 48];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hold {
    /// The build windows opened on before the new one came (folder "version-…", Roblox's number).
    pub old_folder: String,
    pub old_version: String,
    /// The newest build Roblox serves now.
    pub new_folder: String,
    pub new_version: String,
    /// When Bloxkeep first saw a build newer than the old one (seconds since 1970).
    pub seen_at: i64,
    /// The channel the builds are on (None: the main one): moving to another channel ends the hold.
    #[serde(default)]
    pub channel: Option<String>,
    /// The person's own pick: Some(true) the old build, Some(false) the new one; None as the hold setting says.
    #[serde(default)]
    pub pick: Option<bool>,
    /// The executor last seen updated for the new build. Kept so a start knows it before WEAO's word is read again:
    /// without it, new windows went to the old build at every start until the bot answered.
    #[serde(default)]
    pub executor: Option<String>,
}

impl Hold {
    /// Until when the old build can be picked (two days from the sighting).
    pub fn back_until(&self) -> i64 {
        self.seen_at + MOST
    }

    /// Whether the hold is over: two days went by.
    pub fn over(&self, now: i64) -> bool {
        now >= self.back_until()
    }

    /// Until when new windows open on the old build: the hold set (from the sighting), or two days for a person who
    /// picked the old build themselves. None when they open on the new one.
    pub fn old_until(&self, hours: u32) -> Option<i64> {
        let end = match self.pick {
            Some(true) => self.back_until(),
            Some(false) => return None,
            None => self.seen_at + (hours as i64 * 3600).min(MOST),
        };
        (end > self.seen_at).then_some(end)
    }

    /// Whether new windows open on the old build now.
    pub fn on_old(&self, hours: u32, now: i64) -> bool {
        !self.over(now) && self.old_until(hours).is_some_and(|end| now < end)
    }

    /// The build a window opens on now: (folder, version).
    pub fn build(&self, hours: u32, now: i64) -> (String, String) {
        if self.on_old(hours, now) {
            (self.old_folder.clone(), self.old_version.clone())
        } else {
            (self.new_folder.clone(), self.new_version.clone())
        }
    }
}

/// Roblox's numbers ("0.751.0.7511594"), compared part by part.
fn number(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.trim().parse().unwrap_or(0)).collect()
}

/// Whether `a` is a newer build than `b` by Roblox's numbers (an unreadable one is newer than nothing).
pub fn newer(a: &str, b: &str) -> bool {
    number(a) > number(b)
}

/// The hold after Roblox answered which build it serves (`live`: folder, version), given the one kept (`kept`), the
/// build windows opened on before (`before`: the last build Roblox served this run, else the newest one here) and the
/// channel this PC is on now.
pub fn on_live(kept: Option<Hold>, live: (&str, &str), before: Option<(&str, &str)>, channel: Option<&str>, now: i64) -> Option<Hold> {
    let (folder, version) = live;
    // Moved to another channel: its builds aren't the next of the ones held, so nothing is held.
    if kept.as_ref().is_some_and(|h| h.channel.as_deref() != channel) {
        return None;
    }
    let mut before = before;
    if let Some(h) = kept.as_ref().filter(|h| h.over(now)) {
        // Two days gone, still the same build: the hold stays over (kept, so this build never starts another one).
        if h.new_folder.eq_ignore_ascii_case(folder) {
            return kept;
        }
        // A newer build after an ended hold: held from the build the windows moved to.
        before = Some((h.new_folder.as_str(), h.new_version.as_str()));
    }
    if let Some(h) = kept.clone().filter(|h| !h.over(now)) {
        if h.new_folder.eq_ignore_ascii_case(folder) {
            return Some(h);
        }
        // Roblox serves the old build again (a build taken back): nothing to hold.
        if h.old_folder.eq_ignore_ascii_case(folder) || !newer(version, &h.old_version) {
            return None;
        }
        // Yet another build within the two days: the old one stays the one held, the time still runs from the first.
        return Some(Hold { new_folder: folder.to_string(), new_version: version.to_string(), executor: None, ..h });
    }
    let (old_folder, old_version) = before?;
    if old_folder.eq_ignore_ascii_case(folder) || old_version.is_empty() || !newer(version, old_version) {
        return None;
    }
    Some(Hold {
        old_folder: old_folder.to_string(),
        old_version: old_version.to_string(),
        new_folder: folder.to_string(),
        new_version: version.to_string(),
        seen_at: now,
        channel: channel.map(str::to_string),
        pick: None,
        executor: None,
    })
}

/// No hold kept, though Roblox's update came less than two days ago: one from the builds seen here (`history`: folder,
/// version, when first seen, oldest first), so the build before it can still be picked back. Covers an update that came
/// before this Bloxkeep could hold builds, or while it was closed. The time runs from when the update was first seen.
pub fn from_history(history: &[(String, String, i64)], live: (&str, &str), now: i64) -> Option<Hold> {
    let (folder, version) = live;
    let at = history.iter().position(|h| h.0.eq_ignore_ascii_case(folder))?;
    let (seen_at, before) = (history[at].2.min(now), history[..at].last()?);
    if now - seen_at >= MOST || before.1.is_empty() || !newer(version, &before.1) {
        return None;
    }
    Some(Hold {
        old_folder: before.0.clone(),
        old_version: before.1.clone(),
        new_folder: folder.to_string(),
        new_version: version.to_string(),
        seen_at,
        channel: None,
        pick: None,
        executor: None,
    })
}

/// The person picks a build: `old` the held one, else the new one. Refused (None) once the two days are over.
pub fn pick(kept: Option<Hold>, old: bool, now: i64) -> Option<Hold> {
    kept.filter(|h| !h.over(now)).map(|h| Hold { pick: Some(old), ..h })
}

// ───────── Kept on disk ─────────

fn file() -> std::path::PathBuf {
    roblox_builds::root().join("hold.json")
}

/// The hold kept, if any (an unreadable file counts as none).
pub fn load() -> Option<Hold> {
    serde_json::from_slice(&std::fs::read(file()).ok()?).ok()
}

/// Keeps the hold (None: removes it).
pub fn save(hold: Option<&Hold>) {
    let path = file();
    match hold {
        Some(h) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let tmp = path.with_extension("json.tmp");
            if let Ok(text) = serde_json::to_vec_pretty(h)
                && std::fs::write(&tmp, text).is_ok()
                && std::fs::rename(&tmp, &path).is_err()
            {
                let _ = std::fs::remove_file(&tmp);
            }
        }
        None => {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Seconds since 1970 now.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: (&str, &str) = ("version-aaaa", "0.750.0.7501");
    const B: (&str, &str) = ("version-bbbb", "0.751.0.7511");
    const C: (&str, &str) = ("version-cccc", "0.752.0.7521");
    const H: i64 = 3600;

    fn held(at: i64) -> Hold {
        on_live(None, B, Some(A), None, at).unwrap()
    }

    fn seen(list: &[((&str, &str), i64)]) -> Vec<(String, String, i64)> {
        list.iter().map(|((f, v), at)| (f.to_string(), v.to_string(), *at)).collect()
    }

    #[test]
    fn an_update_seen_before_holding_began_can_still_be_gone_back_from() {
        let history = seen(&[(A, 100), (B, 1000)]);
        // Seen 5 hours ago: the old build can be picked back until two days from then, not from now.
        let h = from_history(&history, B, 1000 + 5 * 3600).unwrap();
        assert_eq!((h.old_folder.as_str(), h.new_folder.as_str(), h.seen_at, h.back_until()), ("version-aaaa", "version-bbbb", 1000, 1000 + MOST));
        assert!(!h.on_old(0, 1000 + 5 * 3600), "with no hold set new windows stay on the new build");
        assert!(h.on_old(24, 1000 + 5 * 3600) && !h.on_old(12, 1000 + 13 * 3600), "a hold set counts from the sighting too");
        // Two days gone: nothing to go back to.
        assert_eq!(from_history(&history, B, 1000 + MOST), None);
        // Only the newest build seen here (nothing before it), a build not in the list, an older one or the same version: none.
        assert_eq!(from_history(&seen(&[(B, 1000)]), B, 2000), None);
        assert_eq!(from_history(&history, C, 2000), None);
        assert_eq!(from_history(&seen(&[(B, 100), (A, 1000)]), A, 2000), None);
        assert_eq!(from_history(&seen(&[(A, 100), (("version-a2", "0.750.0.7501"), 1000)]), ("version-a2", "0.750.0.7501"), 2000), None);
        // A time in the future (a clock moved back) counts as now.
        assert_eq!(from_history(&history, B, 500).unwrap().seen_at, 500);
        // The build right before the live one is the one held, not the oldest.
        let h = from_history(&seen(&[(A, 100), (B, 1000), (C, 2000)]), C, 3000).unwrap();
        assert_eq!((h.old_folder.as_str(), h.seen_at), ("version-bbbb", 2000));
    }

    #[test]
    fn a_newer_build_starts_a_hold_from_the_one_before() {
        let h = held(1000);
        assert_eq!((h.old_folder.as_str(), h.new_folder.as_str(), h.seen_at, h.pick), ("version-aaaa", "version-bbbb", 1000, None));
        // The same build, an older one, or nothing before: no hold.
        assert_eq!(on_live(None, A, Some(A), None, 1000), None);
        assert_eq!(on_live(None, A, Some(B), None, 1000), None);
        assert_eq!(on_live(None, B, None, None, 1000), None);
        assert_eq!(on_live(None, B, Some(("version-aaaa", "")), None, 1000), None);
    }

    #[test]
    fn each_hold_length_keeps_the_old_build_its_time() {
        let h = held(0);
        // No hold: the new build at once; the old one can still be picked back for two days.
        assert!(!h.on_old(0, 0));
        assert_eq!(h.build(0, 0).0, "version-bbbb");
        for hours in [12u32, 24, 48] {
            let end = hours as i64 * H;
            assert!(h.on_old(hours, end - 1), "{hours} h: still old just before its end");
            assert!(!h.on_old(hours, end), "{hours} h: new at its end");
            assert_eq!(h.build(hours, end - 1).0, "version-aaaa");
        }
        // A length over two days never holds past two days.
        assert!(!h.on_old(1000, MOST));
    }

    #[test]
    fn updating_early_and_going_back_stay_within_two_days_from_the_sighting() {
        let h = held(0);
        // Updates after half a day on a two-day hold.
        let h = pick(Some(h), false, 12 * H).unwrap();
        assert!(!h.on_old(48, 12 * H));
        // Changes their mind at 14 h: the old build until two days from the sighting, not from the pick.
        let h = pick(Some(h), true, 14 * H).unwrap();
        assert!(h.on_old(0, 14 * H), "picked by hand: held whatever the setting");
        assert!(h.on_old(0, MOST - 1));
        assert!(!h.on_old(0, MOST));
        // Past two days nothing can be picked.
        assert_eq!(pick(Some(h), true, MOST), None);
    }

    #[test]
    fn a_hold_ends_after_two_days_or_on_another_channel() {
        let h = held(0);
        assert_eq!(on_live(Some(h.clone()), B, Some(A), None, MOST - 1), Some(h.clone()));
        // Two days over: kept as over, never started again for the same build (the old one still being the newest here).
        let over = on_live(Some(h.clone()), B, Some(A), None, MOST).unwrap();
        assert!(over.over(MOST) && !over.on_old(48, MOST) && over.seen_at == 0);
        assert_eq!(on_live(Some(over.clone()), B, Some(A), None, MOST * 5).unwrap().seen_at, 0);
        assert_eq!(pick(Some(over.clone()), true, MOST), None);
        // A newer build after that: a new hold, from the build the windows moved to.
        let next = on_live(Some(over), C, Some(A), None, MOST * 3).unwrap();
        assert_eq!((next.old_folder.as_str(), next.new_folder.as_str(), next.seen_at), ("version-bbbb", "version-cccc", MOST * 3));
        assert_eq!(on_live(Some(h.clone()), B, Some(A), Some("zbisect002"), 10), None, "channel changed");
        let on_test = on_live(None, B, Some(A), Some("zbisect002"), 0).unwrap();
        assert_eq!(on_test.channel.as_deref(), Some("zbisect002"));
        assert!(on_live(Some(on_test), B, Some(A), Some("zbisect002"), 10).is_some());
    }

    #[test]
    fn another_build_within_the_hold_keeps_the_old_one_and_its_clock() {
        let h = pick(Some(held(100)), true, 200).unwrap();
        let h2 = on_live(Some(h), C, Some(B), None, 5 * H).unwrap();
        assert_eq!((h2.old_folder.as_str(), h2.new_folder.as_str(), h2.seen_at, h2.pick), ("version-aaaa", "version-cccc", 100, Some(true)));
        // Roblox takes the new build back and serves the old one again: no hold.
        assert_eq!(on_live(Some(held(0)), A, Some(B), None, 10), None);
    }

    #[test]
    fn compares_robloxs_numbers_part_by_part() {
        assert!(newer("0.751.0.7511594", "0.750.2.7502040"));
        assert!(newer("0.751.10.1", "0.751.9.9"));
        assert!(!newer("0.750.0.1", "0.750.0.1"));
        assert!(!newer("0.749.0.1", "0.750.0.1"));
    }

    #[test]
    fn a_kept_hold_reads_back_and_an_old_file_without_new_fields_too() {
        let h = held(42);
        let text = serde_json::to_string(&h).unwrap();
        assert_eq!(serde_json::from_str::<Hold>(&text).unwrap(), h);
        let bare = r#"{"old_folder":"version-aaaa","old_version":"0.750","new_folder":"version-bbbb","new_version":"0.751","seen_at":1}"#;
        assert_eq!(serde_json::from_str::<Hold>(bare).unwrap().pick, None);
    }
}
