// Why the run before ended without closing, from what Windows kept: its crash (event 1000) or hang (1002) record of
// that Bloxkeep, its shutdown and start records. The running mark (log.rs) carries the run's process id and start;
// its file's time is the run's last sign of life, set again every minute while it runs.
use std::time::{Duration, SystemTime};

use super::base::Stamp;
use super::log;
use super::roblox_crash_info::{events, field};

/// How often the running mark's time is set: the last sign of life is at most this old when a run ends.
const BEAT: Duration = Duration::from_secs(60);
/// A shutdown record this close to the last sign of life is what ended the run (Windows ends what is still open
/// some seconds after it starts shutting down; the mark's time is up to `BEAT` old).
const NEAR_SECS: i64 = 120;

/// The mark's second line: this process and when it started.
pub fn mark_line() -> String {
    format!("pid {}, at {}", std::process::id(), crate::time::now_secs())
}

/// Sets the mark's time every minute while it is there (run_ended takes it away; it is never made again here).
pub fn keep_beating(mark: std::path::PathBuf) {
    let _ = crate::threads::own("run-mark", move || {
        loop {
            std::thread::sleep(BEAT);
            let Ok(file) = std::fs::OpenOptions::new().write(true).open(&mark) else { return };
            let _ = file.set_modified(SystemTime::now());
        }
    });
}

/// The run before, as its mark has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Prior {
    pub pid: Option<u32>,
    /// When it started (seconds since 1970).
    pub started: i64,
    /// Its last sign of life; None from a mark written before the mark was kept up (only its start is known).
    pub alive: Option<i64>,
}

pub(crate) fn prior(mark: &str, modified: Option<SystemTime>) -> Option<Prior> {
    let modified = modified.and_then(|m| m.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
    let line = mark.lines().nth(1).unwrap_or_default();
    let (pid, at) = line.strip_prefix("pid ").and_then(|rest| rest.split_once(", at ")).unwrap_or_default();
    match (pid.trim().parse::<u32>().ok(), at.trim().parse::<i64>().ok()) {
        (Some(pid), Some(started)) => Some(Prior { pid: Some(pid), started, alive: Some(modified.unwrap_or(started).max(started)) }),
        _ => modified.map(|started| Prior { pid: None, started, alive: None }),
    }
}

/// Asks Windows, off the start's way, and writes what it says.
pub fn explain(mark: String, modified: Option<SystemTime>) {
    let Some(prior) = prior(&mark, modified) else { return };
    crate::threads::run(move || {
        let from = crate::time::iso(prior.started - 5);
        let apps = events(
            "Application",
            &format!("*[System[(EventID=1000 or EventID=1002) and TimeCreated[@SystemTime >= '{from}']]]"),
            200,
        );
        let since = crate::time::iso(prior.alive.unwrap_or(prior.started) - NEAR_SECS);
        let system = events(
            "System",
            &format!("*[System[(EventID=12 or EventID=13 or EventID=41 or EventID=1074 or EventID=6008) and TimeCreated[@SystemTime >= '{since}']]]"),
            100,
        );
        if apps.is_none() && system.is_none() {
            log::note("The last run's end: Windows' records couldn't be read.");
            return;
        }
        // Its records name the program as this one is named (Bloxkeep.exe; a test's own exe in tests).
        let exe = std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "Bloxkeep.exe".into());
        log::note(&format!("The last run's end: {}", verdict(&prior, &exe, apps.as_deref().unwrap_or(""), system.as_deref().unwrap_or(""))));
    });
}

/// One record of wevtutil's XML.
struct Record<'a> {
    provider: &'a str,
    id: u32,
    at: i64,
    text: &'a str,
}

fn records(xml: &str) -> Vec<Record<'_>> {
    let mut out: Vec<Record> = xml
        .split("<Event ")
        .filter_map(|text| {
            let provider = between(text, "Provider Name='", "'")?;
            let id = between(text, "<EventID", "</EventID>")?.rsplit('>').next()?.trim().parse().ok()?;
            let at = crate::time::iso_secs(between(text, "SystemTime='", "'")?)?;
            Some(Record { provider, id, at, text })
        })
        .collect();
    out.sort_by_key(|r| r.at);
    out
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let rest = &text[text.find(start)? + start.len()..];
    Some(&rest[..rest.find(end)?])
}

fn words(secs: i64) -> String {
    let c = Stamp::from_unix_secs(secs).local();
    format!("{:04}-{:02}-{:02} {:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute)
}

/// The file name of a path (a 1074 record names the program with its full path and the PC's name after it).
fn program(path: &str) -> String {
    let path = path.split(" (").next().unwrap_or(path);
    path.rsplit(['\\', '/']).next().unwrap_or(path).trim().to_string()
}

/// What the records say about how the run ended. `exe`: the program's file name as Windows' records name it;
/// `apps`: Application's crash and hang records since it started; `system`: System's start, shutdown and
/// unexpected-stop records from a little before its last sign of life.
pub(crate) fn verdict(prior: &Prior, exe: &str, apps: &str, system: &str) -> String {
    // Its own crash or hang record: the process id when the mark has it, else any Bloxkeep's since it started.
    let own = records(apps).into_iter().find(|r| {
        r.at >= prior.started - 5
            && matches!((r.provider, r.id), ("Application Error", 1000) | ("Application Hang", 1002))
            && field(r.text, "AppName").is_some_and(|n| n.eq_ignore_ascii_case(exe))
            && prior.pid.is_none_or(|pid| {
                field(r.text, "ProcessId")
                    .and_then(|h| u32::from_str_radix(h.trim_start_matches("0x").trim_start_matches("0X"), 16).ok())
                    == Some(pid)
            })
    });
    if let Some(r) = own {
        let or_ask = |name: &str| field(r.text, name).unwrap_or_else(|| "?".into());
        return if r.id == 1000 {
            format!(
                "it crashed at {}: Bloxkeep{} faulted in {} (exception {}, offset {}).",
                words(r.at),
                field(r.text, "AppVersion").filter(|v| v != "0.0.0.0").map(|v| format!(" {v}")).unwrap_or_default(),
                or_ask("ModuleName"),
                or_ask("ExceptionCode"),
                or_ask("FaultingOffset")
            )
        } else {
            format!("it stopped answering and was ended at {} (Windows' hang record: \"not responding\", then closed).", words(r.at))
        };
    }
    let Some(alive) = prior.alive else {
        return "Windows has no crash or hang record of it. (This run's mark didn't keep its last sign of life, so a shutdown can't be told from End task.)".into();
    };
    let system = records(system);
    let near = |r: &&Record| (alive - NEAR_SECS..=alive + NEAR_SECS).contains(&r.at);
    // Windows shut down or restarted as it ran.
    if let Some(r) = system.iter().filter(near).find(|r| r.provider == "User32" && r.id == 1074) {
        let kind = field(r.text, "param5").unwrap_or_else(|| "shutdown".into());
        let by = field(r.text, "param1").map(|p| program(&p)).unwrap_or_else(|| "?".into());
        let why = field(r.text, "param3").unwrap_or_default();
        return format!("Windows was shutting down ({kind}, asked by {by}{}) at {}, its last sign of life {}.", if why.is_empty() { String::new() } else { format!(", \"{why}\"") }, words(r.at), words(alive));
    }
    if let Some(r) = system.iter().filter(near).find(|r| r.provider == "Microsoft-Windows-Kernel-General" && r.id == 13) {
        return format!("Windows shut down at {}, its last sign of life {}.", words(r.at), words(alive));
    }
    // Windows started again with no shutdown in between: the PC stopped without one.
    let clean_between = |boot: i64| system.iter().any(|r| r.at >= alive - NEAR_SECS && r.at < boot && ((r.provider == "User32" && r.id == 1074) || (r.provider == "Microsoft-Windows-Kernel-General" && r.id == 13)));
    if let Some(boot) = system.iter().find(|r| r.provider == "Microsoft-Windows-Kernel-General" && r.id == 12 && r.at > alive) {
        if !clean_between(boot.at) {
            let unexpected = system.iter().any(|r| r.at >= boot.at - 60 && ((r.provider == "Microsoft-Windows-Kernel-Power" && r.id == 41) || (r.provider == "EventLog" && r.id == 6008)));
            return format!(
                "the PC stopped without shutting down (a power cut, a hard reset or a Windows crash{}): its last sign of life {}, Windows started again {}.",
                if unexpected { "; Windows recorded the stop as unexpected" } else { "" },
                words(alive),
                words(boot.at)
            );
        }
    }
    format!(
        "Windows kept running and has no crash or hang record of it: it was ended from outside (End task in Task Manager or another program) between {} and a minute after.",
        words(alive)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(provider: &str, id: u32, at: &str, data: &[(&str, &str)]) -> String {
        let data: String = data.iter().map(|(k, v)| format!("<Data Name='{k}'>{v}</Data>")).collect();
        format!(
            "<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='{provider}' Guid='{{0}}'/><EventID Qualifiers='0'>{id}</EventID><TimeCreated SystemTime='{at}'/></System><EventData>{data}</EventData></Event>"
        )
    }

    fn secs(iso: &str) -> i64 {
        crate::time::iso_secs(iso).unwrap()
    }

    /// Started 2026-12-18 13:49 UTC as pid 5368, last sign of life 14:09.
    fn prior() -> Prior {
        Prior { pid: Some(5368), started: secs("2026-12-18T13:49:05Z"), alive: Some(secs("2026-12-18T14:09:11Z")) }
    }

    #[test]
    fn the_mark_gives_pid_start_and_last_sign_of_life() {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_600);
        assert_eq!(
            super::prior("Bloxkeep 1.1.13, started 2026-12-19 10:00\npid 42, at 1800000000\n", Some(at)),
            Some(Prior { pid: Some(42), started: 1_800_000_000, alive: Some(1_800_000_600) })
        );
        // A mark from before: only its start (the file's time, never set again).
        assert_eq!(super::prior("Bloxkeep 1.1.12, started 2026-12-18 20:49", Some(at)), Some(Prior { pid: None, started: 1_800_000_600, alive: None }));
        assert_eq!(super::prior("Bloxkeep 1.1.12, started 2026-12-18 20:49", None), None);
    }

    #[test]
    fn its_own_crash_record_says_where_it_faulted() {
        let apps = [
            event("Application Error", 1000, "2026-12-18T14:00:00Z", &[("AppName", "Bloxkeep.exe"), ("ProcessId", "0x9999"), ("ModuleName", "other.dll")]),
            event(
                "Application Error",
                1000,
                "2026-12-18T14:09:40Z",
                &[("AppName", "Bloxkeep.exe"), ("AppVersion", "1.1.12.0"), ("ProcessId", "0x14f8"), ("ModuleName", "nvwgf2umx.dll"), ("ExceptionCode", "c0000409"), ("FaultingOffset", "0x1234")],
            ),
        ]
        .concat();
        let said = verdict(&prior(), "Bloxkeep.exe", &apps, "");
        assert!(said.starts_with("it crashed at "), "{said}");
        assert!(said.contains("1.1.12.0 faulted in nvwgf2umx.dll (exception c0000409, offset 0x1234)"), "another Bloxkeep's record is not this run's: {said}");
    }

    #[test]
    fn a_hang_record_says_it_stopped_answering() {
        let apps = event("Application Hang", 1002, "2026-12-18T14:09:50Z", &[("AppName", "Bloxkeep.exe"), ("ProcessId", "0x14F8")]);
        assert!(verdict(&prior(), "Bloxkeep.exe", &apps, "").starts_with("it stopped answering and was ended at "));
    }

    #[test]
    fn a_shutdown_near_its_last_sign_of_life_ended_it() {
        let system = [
            event("Microsoft-Windows-Kernel-General", 12, "2026-12-18T14:12:00Z", &[]),
            event(
                "User32",
                1074,
                "2026-12-18T14:09:55Z",
                &[("param1", r"C:\Windows\SystemApps\X\StartMenuExperienceHost.exe (MY-PC)"), ("param3", "Other (Unplanned)"), ("param5", "restart"), ("param7", r"MY-PC\me")],
            ),
        ]
        .concat();
        let said = verdict(&prior(), "Bloxkeep.exe", "", &system);
        assert!(said.starts_with("Windows was shutting down (restart, asked by StartMenuExperienceHost.exe, \"Other (Unplanned)\")"), "{said}");
        assert!(!said.contains("MY-PC") && !said.contains("me\\"), "no PC or user name: {said}");
    }

    #[test]
    fn a_start_with_no_shutdown_before_it_is_a_stop_without_one() {
        let system = [
            event("Microsoft-Windows-Kernel-General", 12, "2026-12-18T14:30:00Z", &[]),
            event("Microsoft-Windows-Kernel-Power", 41, "2026-12-18T14:30:04Z", &[]),
        ]
        .concat();
        let said = verdict(&prior(), "Bloxkeep.exe", "", &system);
        assert!(said.starts_with("the PC stopped without shutting down"), "{said}");
        assert!(said.contains("recorded the stop as unexpected"), "{said}");
    }

    #[test]
    fn nothing_from_windows_is_an_end_from_outside() {
        // A shutdown hours later, and the start after it, didn't end this run.
        let system = [
            event("User32", 1074, "2026-12-18T20:00:00Z", &[("param1", "a.exe"), ("param5", "power off")]),
            event("Microsoft-Windows-Kernel-General", 13, "2026-12-18T20:00:10Z", &[]),
            event("Microsoft-Windows-Kernel-General", 12, "2026-12-19T08:00:00Z", &[]),
        ]
        .concat();
        assert!(verdict(&prior(), "Bloxkeep.exe", "", &system).starts_with("Windows kept running and has no crash or hang record of it: it was ended from outside"));
        let old = Prior { pid: None, started: prior().started, alive: None };
        assert!(verdict(&old, "Bloxkeep.exe", "", &system).starts_with("Windows has no crash or hang record of it."));
    }

    /// Windows' own records on this PC, read back: its newest Bloxkeep crash, its newest restart or shutdown, and its
    /// newest start after a stop without one, each said as the start after such a run says it.
    #[test]
    #[ignore]
    fn this_pcs_own_records_are_told_apart() {
        let apps = events("Application", "*[System[Provider[@Name='Application Error'] and EventID=1000]]", 400).unwrap();
        if let Some(r) = records(&apps).into_iter().rev().find(|r| field(r.text, "AppName").is_some_and(|n| n.eq_ignore_ascii_case("Bloxkeep.exe"))) {
            let pid = u32::from_str_radix(field(r.text, "ProcessId").unwrap().trim_start_matches("0x"), 16).unwrap();
            let said = verdict(&Prior { pid: Some(pid), started: r.at - 600, alive: Some(r.at - 30) }, "Bloxkeep.exe", &apps, "");
            eprintln!("crash: {said}");
            assert!(said.starts_with("it crashed at "), "{said}");
            let other = verdict(&Prior { pid: Some(pid + 4), started: r.at - 600, alive: Some(r.at - 30) }, "Bloxkeep.exe", &apps, "");
            assert!(!other.starts_with("it crashed"), "another process's record: {other}");
        }
        let system = events("System", "*[System[(EventID=12 or EventID=13 or EventID=41 or EventID=1074 or EventID=6008)]]", 400).unwrap();
        let all = records(&system);
        if let Some(r) = all.iter().rev().find(|r| r.provider == "User32" && r.id == 1074) {
            let said = verdict(&Prior { pid: Some(1), started: r.at - 3600, alive: Some(r.at - 20) }, "Bloxkeep.exe", "", &system);
            eprintln!("shutdown: {said}");
            assert!(said.starts_with("Windows was shutting down ("), "{said}");
        }
        if let Some(r) = all.iter().rev().find(|r| r.provider == "Microsoft-Windows-Kernel-Power" && r.id == 41) {
            let boot = all.iter().rev().find(|b| b.provider == "Microsoft-Windows-Kernel-General" && b.id == 12 && (b.at - r.at).abs() < 60).unwrap();
            // The last clean shutdown or start before that boot: the run was alive after it.
            let before = all.iter().rev().find(|b| b.at < boot.at - 5).map_or(boot.at - 3600, |b| b.at);
            let alive = before + (boot.at - before) / 2;
            let said = verdict(&Prior { pid: Some(1), started: alive - 600, alive: Some(alive) }, "Bloxkeep.exe", "", &system);
            eprintln!("stop: {said}");
            assert!(said.starts_with("the PC stopped without shutting down"), "{said}");
        }
    }
}
