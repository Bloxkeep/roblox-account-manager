//! Watches Bloxkeep's own Roblox builds (roblox_builds.rs) for what happens to them behind its back. A build it put in
//! and never removed that is no longer whole goes to error.log once, with what could tell who did it: since when, what is
//! left of it, what else is in the folder, Roblox's installer (running, or its last log and whether that names the
//! folder) and the builds Roblox runs from. A build that turns up there without Bloxkeep putting it in is said too.
//!
//! The builds put in are kept in "roblox-builds.txt" in the data folder (not beside the builds: it must outlive them).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::base::Stamp;
use super::{log, roblox_builds, roblox_installs, roblox_processes, vault};
use crate::threads::Hold;

/// How often the time a build was last seen whole is written, so a loss while Bloxkeep was closed has a "since".
const SEEN_SAVED_EVERY: f64 = 600.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Had {
    pub folder: String,
    pub version: String,
    pub put_in: i64,
    pub seen_whole: i64,
}

#[derive(Default)]
struct Watch {
    had: Vec<Had>,
    /// Builds there that Bloxkeep didn't put in, said once each.
    strangers: HashSet<String>,
    saved_at: Option<Stamp>,
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

fn file() -> PathBuf {
    vault::data_dir().join("roblox-builds.txt")
}

fn parse(text: &str) -> Vec<Had> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.split('\t');
            let (folder, version) = (p.next()?.trim(), p.next()?.trim());
            let (put_in, seen_whole) = (p.next()?.parse().ok()?, p.next()?.trim().parse().ok()?);
            folder.starts_with("version-").then(|| Had { folder: folder.into(), version: version.into(), put_in, seen_whole })
        })
        .collect()
}

fn written(had: &[Had]) -> String {
    had.iter().map(|h| format!("{}\t{}\t{}\t{}\n", h.folder, h.version, h.put_in, h.seen_whole)).collect()
}

fn save(watch: &mut Watch) {
    watch.saved_at = Some(Stamp::utc_now());
    let _ = std::fs::write(file(), written(&watch.had));
}

/// The watch, read from its file the first time. No file yet: the builds here now are taken as Bloxkeep's.
fn with<R>(f: impl FnOnce(&mut Watch) -> R) -> R {
    let mut kept = WATCH.hold();
    let watch = kept.get_or_insert_with(|| {
        let now = Stamp::utc_now().unix_secs();
        let had = match std::fs::read_to_string(file()) {
            Ok(text) => parse(&text),
            Err(_) => roblox_builds::installed()
                .into_iter()
                .map(|(folder, version, at)| Had {
                    folder,
                    version,
                    put_in: at.duration_since(std::time::UNIX_EPOCH).map_or(now, |d| d.as_secs() as i64),
                    seen_whole: now,
                })
                .collect(),
        };
        Watch { had, ..Default::default() }
    });
    f(watch)
}

pub fn put_in(folder: &str, version: &str) {
    let now = Stamp::utc_now().unix_secs();
    with(|w| {
        w.had.retain(|h| !h.folder.eq_ignore_ascii_case(folder));
        w.had.push(Had { folder: folder.into(), version: version.into(), put_in: now, seen_whole: now });
        w.strangers.remove(&folder.to_ascii_lowercase());
        save(w);
    });
}

/// Bloxkeep is about to remove it itself. (Told before, not after: a look in between would say someone else did. Not
/// a stranger either if a file in use keeps some of it there.)
pub fn letting_go(folder: &str) {
    with(|w| {
        w.had.retain(|h| !h.folder.eq_ignore_ascii_case(folder));
        w.strangers.insert(folder.to_ascii_lowercase());
        save(w);
    });
}

/// Looks once; said in error.log is what changed since the last look.
pub fn look() {
    let now = Stamp::utc_now();
    let (gone, strangers) = with(|w| {
        let (gone, strangers) = compare(&w.had, &roblox_builds::root(), &|folder| roblox_builds::job(folder).is_some_and(|j| j.running));
        w.had.retain(|h| !gone.contains(h));
        for h in &mut w.had {
            h.seen_whole = now.unix_secs();
        }
        let strangers: Vec<String> = strangers.into_iter().filter(|s| w.strangers.insert(s.to_ascii_lowercase())).collect();
        if !gone.is_empty() || w.saved_at.is_none_or(|at| now.secs_since(at) >= SEEN_SAVED_EVERY || now < at) {
            save(w);
        }
        (gone, strangers)
    });
    if gone.is_empty() && strangers.is_empty() {
        return;
    }
    let root = roblox_builds::root();
    let around = format!("{} {} {}", listing(&root), installer_words(), running_from());
    for h in gone {
        log::warn(&format!(
            "Roblox builds: {} ({}) is no longer whole, and Bloxkeep didn't remove it. Put in {}, last seen whole {}; {}. {around}",
            h.version,
            h.folder,
            clock(h.put_in),
            clock(h.seen_whole),
            left_of(&root.join(&h.folder)),
        ));
    }
    for s in strangers {
        log::note(&format!("Roblox builds: {s} is in Bloxkeep's folder, and Bloxkeep didn't put it in ({}). {around}", left_of(&root.join(&s))));
    }
}

fn whole(dir: &Path) -> bool {
    dir.join(roblox_builds::COMPLETE).is_file() && dir.join(roblox_builds::CLIENT).is_file()
}

/// The builds had that aren't whole any more, and the build folders there that Bloxkeep never put in.
fn compare(had: &[Had], root: &Path, coming: &dyn Fn(&str) -> bool) -> (Vec<Had>, Vec<String>) {
    let gone = had.iter().filter(|h| !whole(&root.join(&h.folder)) && !coming(&h.folder)).cloned().collect();
    let strangers = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| roblox_builds::is_build_name(n) && !had.iter().any(|h| h.folder.eq_ignore_ascii_case(n)) && !coming(n))
        .collect();
    (gone, strangers)
}

fn clock(unix: i64) -> String {
    let c = Stamp::from_unix_secs(unix).local();
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute, c.second)
}

fn left_of(dir: &Path) -> String {
    if !dir.is_dir() {
        return "its whole folder is gone".into();
    }
    let yes = |there: bool| if there { "there" } else { "gone" };
    format!(
        "its folder is there with {} entries, {} {}, its mark {}",
        std::fs::read_dir(dir).map_or(0, |d| d.count()),
        roblox_builds::CLIENT,
        yes(dir.join(roblox_builds::CLIENT).is_file()),
        yes(dir.join(roblox_builds::COMPLETE).is_file())
    )
}

fn listing(root: &Path) -> String {
    let Ok(entries) = std::fs::read_dir(root) else { return "The builds' folder itself is gone.".into() };
    let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names.truncate(12);
    format!("In the folder now: {}.", if names.is_empty() { "nothing".into() } else { names.join(", ") })
}

/// Roblox's installer: running now, and what its newest log says of Bloxkeep's folder.
fn installer_words() -> String {
    let running = if roblox_processes::updater_running() { "Roblox's installer runs now;" } else { "Roblox's installer isn't running;" };
    let logs = PathBuf::from(roblox_installs::local()).join("Roblox").join("logs");
    let newest = std::fs::read_dir(logs)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().to_ascii_lowercase().contains("installer"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max();
    let Some((at, path)) = newest else { return format!("{running} it left no log.") };
    let at = at.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let text = std::fs::read(&path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let named = naming_us(&text);
    format!(
        "{running} its last log ended {}, {}.",
        clock(at),
        if named.is_empty() { "with nothing about Bloxkeep's folder".to_string() } else { format!("and says of Bloxkeep's folder: {}", named.join(" | ")) }
    )
}

/// The first few lines of a log that name Bloxkeep's builds, without the part of the path that holds the Windows
/// user's name.
fn naming_us(text: &str) -> Vec<String> {
    const OURS: &str = "\\bloxkeep\\";
    text.lines()
        .filter_map(|line| {
            let at = line.to_ascii_lowercase().find(OURS)?;
            let drive = line[..at].rfind(':').map_or(at, |c| c.saturating_sub(1));
            let before: String = line.get(..drive)?.chars().rev().take(90).collect::<Vec<_>>().into_iter().rev().collect();
            let after: String = line[at..].chars().take(120).collect();
            Some(format!("{}…{after}", before.trim_start()))
        })
        .take(3)
        .collect()
}

fn running_from() -> String {
    let mut from: Vec<String> = roblox_processes::get_players()
        .iter()
        .map(|p| roblox_processes::launch_path(p.pid, p.created).map_or_else(|| "a build Windows doesn't name".into(), |exe| whose(&exe)))
        .collect();
    from.sort();
    from.dedup();
    if from.is_empty() { "No Roblox is open.".into() } else { format!("Roblox open from: {}.", from.join(", ")) }
}

/// "version-… (Bloxkeep's build)": the build folder a client is in and whose copy it is, never its path.
pub fn whose(exe: &str) -> String {
    let folder = roblox_installs::dir_name(exe).map(|d| roblox_installs::file_name(&d)).unwrap_or_default();
    let under = |root: String| Path::new(exe).starts_with(root);
    let copy = if roblox_builds::is_ours(exe) {
        "Bloxkeep's build"
    } else if under(roblox_installs::kept_root()) || under(roblox_installs::mods_root()) {
        "Bloxkeep's copy"
    } else if roblox_installs::is_roblox_own(exe) {
        "Roblox's own install"
    } else {
        "another program's copy"
    };
    format!("{} ({copy})", if folder.starts_with("version-") { folder.as_str() } else { "a build" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn had(folder: &str) -> Had {
        Had { folder: folder.into(), version: "0.751.0.1".into(), put_in: 100, seen_whole: 200 }
    }

    fn build(root: &Path, folder: &str, mark: bool, client: bool) {
        let dir = root.join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        if mark {
            std::fs::write(dir.join(roblox_builds::COMPLETE), "0.751.0.1").unwrap();
        }
        if client {
            std::fs::write(dir.join(roblox_builds::CLIENT), "x").unwrap();
        }
    }

    #[test]
    fn a_build_lost_or_turned_up_is_told() {
        let root = std::env::temp_dir().join(format!("bloxkeep-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        build(&root, "version-aaaaaaaa1", true, true);
        build(&root, "version-bbbbbbbb2", true, false);
        build(&root, "version-dddddddd4", true, true);
        build(&root, "version-eeeeeeee5.part", false, true);
        let kept = [had("version-aaaaaaaa1"), had("version-bbbbbbbb2"), had("version-cccccccc3")];
        let (gone, strangers) = compare(&kept, &root, &|_| false);
        assert_eq!(gone, [kept[1].clone(), kept[2].clone()], "its client gone; its folder gone");
        assert_eq!(strangers, ["version-dddddddd4"], "not a download under way");
        let (gone, _) = compare(&kept, &root, &|f| f == "version-cccccccc3");
        assert_eq!(gone, [kept[1].clone()], "one being fetched isn't lost");
        assert!(left_of(&root.join("version-bbbbbbbb2")).contains("RobloxPlayerBeta.exe gone, its mark there"));
        assert_eq!(left_of(&root.join("version-cccccccc3")), "its whole folder is gone");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn its_file_reads_back() {
        let list = vec![had("version-aaaaaaaa1"), had("version-bbbbbbbb2")];
        assert_eq!(parse(&written(&list)), list);
        assert_eq!(parse("junk\nversion-a\t1\n"), []);
    }

    #[test]
    fn an_installer_log_naming_the_folder_is_quoted_without_the_user() {
        let text = "a\n03:00:01 [FLog::Install] Deleting C:\\Users\\Someone\\AppData\\Local\\Bloxkeep\\Roblox\\version-c1\nb";
        let said = naming_us(text);
        assert_eq!(said, ["03:00:01 [FLog::Install] Deleting …\\Bloxkeep\\Roblox\\version-c1"]);
        assert!(naming_us("Deleting C:\\Users\\Someone\\AppData\\Local\\Roblox\\Versions\\version-c1").is_empty());
    }
}
