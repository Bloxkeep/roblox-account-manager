// Bloxkeep's own Roblox builds (core/roblox_builds.rs) in the app: Roblox's live build for this PC's channel asked every
// 10 minutes and fetched at once when it is new, a window opening on it (waiting for it while it comes), and the builds
// nobody needs any more cleared out.
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use super::App;
use super::controller::PendingLaunch;
use super::launching::{delay, short};
use crate::core::base::{Cancel, Guid, Res, Stamp};
use crate::core::models::stamp_min;
use crate::core::roblox_hold::{self, Hold};
use crate::core::{l, log, prefs, roblox_api, roblox_builds, roblox_installs, roblox_processes, rt};

/// How often Roblox is asked for its live build.
const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);
/// A launch asks again when the last answer is older than this (Roblox may have released a build since).
const ASK_AT_LAUNCH: Duration = Duration::from_secs(60);
/// The longest a window waits for a build to come before it opens on the newest one here.
const WAIT_AT_MOST: Duration = Duration::from_secs(10 * 60);
/// How often the builds are looked at for one lost behind Bloxkeep's back (roblox_build_watch).
const LOOK_EVERY: f64 = 5.0;
/// Clients of one of Bloxkeep's builds that ended as they started, in a row, before windows open on Roblox's own install.
const QUITS_TO_LEAVE: u32 = 2;
/// A client still running after this long did start: its end is another matter.
const ENDS_AS_IT_STARTS: f64 = 15.0;

/// How long a build a window is being opened on isn't cleared out: from picking it to its client running, the sign-in
/// ticket and the waits between included.
const OPENING_FOR: f64 = 180.0;

#[derive(Default)]
pub struct OwnBuildsState {
    next_check: Cell<Option<Stamp>>,
    pub asked_at: Cell<Option<Stamp>>,
    /// The builds whose download ended since the last tick, so the client shown and the sweep follow them.
    seen_ended: RefCell<HashSet<String>>,
    swept_at_start: Cell<bool>,
    looked_at: Cell<Option<Stamp>>,
    /// The build a window was last opened on in place of the live one, and when (kept from the sweep, OPENING_FOR).
    opening_on: RefCell<Option<(String, Stamp)>>,
    /// The one failure said in a toast for each build.
    told: RefCell<HashSet<String>>,
    /// The hold on an old build (roblox_hold.rs), as read from its file once (None inside: none).
    hold: RefCell<Option<Option<Hold>>>,
    /// The build whose clients end as they start, and how many did in a row (own_build_quit).
    quits: RefCell<(String, u32)>,
}

impl App {
    fn own_builds_used(&self) -> bool {
        // (Also while they fail here: a new one is fetched all the same, and tried.)
        roblox_builds::meant_for(&self.launch_option().0)
    }

    /// A client of Bloxkeep's build `folder` quit before its window, `ran` seconds after it started. A person's PC
    /// (1.1.12): all 40 clients Bloxkeep started ended at once, on two builds, with no Roblox log, crash report or Windows
    /// error, while the Roblox opened outside Bloxkeep played. After QUITS_TO_LEAVE such ends in a row (one, when a
    /// build before it failed so) windows open on Roblox's own install, until another build comes. Only with no other
    /// Roblox open as it started: beside one, a client may end because it hands its start on (App::note_quit).
    pub(super) fn own_build_quit(&self, folder: &str, launch: &PendingLaunch, ran: f64) {
        if ran > ENDS_AS_IT_STARTS || !launch.before.is_empty() || !launch.tray_copies.is_empty() || self.left_a_log(launch) {
            return;
        }
        let in_a_row = {
            let mut quits = self.own_builds.quits.borrow_mut();
            if !quits.0.eq_ignore_ascii_case(folder) {
                *quits = (folder.to_string(), 0);
            }
            quits.1 += 1;
            quits.1
        };
        let failed_before = prefs::lock().own_build_fails.clone();
        if failed_before.as_deref().is_some_and(|f| f.eq_ignore_ascii_case(folder)) || (failed_before.is_none() && in_a_row < QUITS_TO_LEAVE) {
            return;
        }
        if roblox_installs::find_official_client().is_none() {
            log::warn(&format!("Roblox builds: Bloxkeep's build {folder} ends as it starts on this PC ({in_a_row} in a row); Roblox's own install isn't here to open windows instead."));
            return;
        }
        log::warn(&format!(
            "Roblox builds: Bloxkeep's build {folder} ends as it starts on this PC ({in_a_row} in a row); windows open on Roblox's own install, as from the website, until another build comes."
        ));
        prefs::lock().own_build_fails = Some(folder.to_string());
        prefs::save();
        self.controller.installs_read_at.set(stamp_min()); // the client shown is Roblox's own now
        self.push_state();
    }

    /// A window came up on one of Bloxkeep's builds: they run on this PC.
    pub(crate) fn own_build_opened(&self) {
        self.own_builds.quits.borrow_mut().1 = 0;
        if prefs::lock().own_build_fails.take().is_some() {
            log::note("Roblox builds: a window opened on Bloxkeep's build again; windows go on opening on those.");
            prefs::save();
        }
    }

    /// How long a new Roblox build is held back (hours; 0 none), as set.
    pub fn hold_hours(&self) -> u32 {
        self.controller.vault.borrow().as_ref().map_or(0, |v| v.data().settings.roblox_hold_hours)
    }

    /// The hold on an old build, if one runs (read from its file the first time).
    pub fn roblox_hold(&self) -> Option<Hold> {
        let mut kept = self.own_builds.hold.borrow_mut();
        kept.get_or_insert_with(roblox_hold::load).clone()
    }

    pub(super) fn set_roblox_hold(&self, hold: Option<Hold>) {
        roblox_hold::save(hold.as_ref());
        *self.own_builds.hold.borrow_mut() = Some(hold);
        self.note_held();
    }

    /// Tells roblox_builds which build a hold keeps new windows on now (the client shown follows it).
    pub(super) fn note_held(&self) {
        let now = roblox_hold::now();
        let held = self.roblox_hold().filter(|h| h.on_old(self.held_hours(h), now)).map(|h| h.old_folder);
        roblox_builds::set_held(held.as_deref());
    }

    /// The build new windows open on: the held old one while the hold lasts, else Roblox's live one.
    pub fn open_build(&self) -> Option<(String, String)> {
        let live = roblox_builds::wanted_build();
        match self.roblox_hold() {
            Some(h) if live.as_ref().is_none_or(|(f, _)| f.eq_ignore_ascii_case(&h.new_folder)) => Some(h.build(self.held_hours(&h), roblox_hold::now())),
            _ => live,
        }
    }

    /// The person picks the old build (`old`) or the new one, within the two days.
    pub fn pick_roblox_build(&self, old: bool) -> Res<serde_json::Value> {
        let Some(h) = roblox_hold::pick(self.roblox_hold(), old, roblox_hold::now()) else {
            return Err(crate::core::base::Fail::user(l::t("The old Roblox build can't be picked any more: two days went by.")));
        };
        log::note(&format!("Roblox builds: {} picked by hand; new windows open on {}.", if old { "the old build" } else { "the new build" }, if old { &h.old_version } else { &h.new_version }));
        let folder = if old { h.old_folder.clone() } else { h.new_folder.clone() };
        let version = if old { h.old_version.clone() } else { h.new_version.clone() };
        self.set_roblox_hold(Some(h));
        // Not here (cleared, or never fetched): fetched now, so the next window doesn't wait for it.
        if roblox_builds::client_of(&folder).is_none() {
            roblox_builds::start(&folder, &version, roblox_builds::channel().as_deref());
        }
        self.controller.installs_read_at.set(stamp_min());
        self.push_state();
        Ok(serde_json::Value::Null)
    }

    /// Asks Roblox which build this PC's channel plays (the main channel's if Roblox won't say for it) and starts
    /// fetching it when it isn't here. Returns that build (folder, version).
    pub async fn refresh_own_build(self: &Rc<Self>) -> Option<(String, String)> {
        let channel = roblox_builds::channel();
        let asked = {
            let channel = channel.clone();
            rt::blocking(move || roblox_api::get_channel_client_version(channel.as_deref(), &Cancel::new())).await
        };
        let live = match asked {
            Ok(Some(v)) if !v.folder.is_empty() => v,
            Ok(_) => return roblox_builds::wanted_build(),
            Err(e) => {
                if !roblox_api::is_expected_error(&e) {
                    log::write(&e);
                }
                return roblox_builds::wanted_build();
            }
        };
        self.own_builds.asked_at.set(Some(Stamp::utc_now()));
        // The build windows opened on until now: the last one Roblox served this run, else the newest one here.
        let before = roblox_builds::wanted_build().or_else(|| {
            let newest = roblox_builds::newest_installed()?;
            roblox_builds::installed().into_iter().find(|b| b.0 == newest).map(|b| (b.0, b.1))
        });
        let kept = self.roblox_hold();
        let mut hold = roblox_hold::on_live(
            kept.clone(),
            (&live.folder, &live.version),
            before.as_ref().map(|(f, v)| (f.as_str(), v.as_str())),
            channel.as_deref(),
            roblox_hold::now(),
        );
        // Nothing held, yet the update may have come in the last two days (before holding existed, or while Bloxkeep was
        // closed): the builds seen here say which build came before it and when. The main channel's only: another
        // channel's builds aren't kept in that list apart.
        if hold.is_none() && kept.is_none() && channel.as_deref().is_none_or(str::is_empty) {
            let seen: Vec<(String, String, i64)> =
                prefs::lock().roblox_history.iter().map(|h| (h.folder.clone(), h.version.clone(), h.at.unix_secs())).collect();
            hold = roblox_hold::from_history(&seen, (&live.folder, &live.version), roblox_hold::now());
        }
        if hold != kept {
            match (&hold, &kept) {
                (Some(h), None) => log::note(&format!(
                    "Roblox builds: {} came after {} ({} min ago); new windows {} (hold {} h), the old build can be picked back for two days from then.",
                    h.new_version,
                    h.old_version,
                    (roblox_hold::now() - h.seen_at) / 60,
                    if h.on_old(self.held_hours(h), roblox_hold::now()) { "stay on the old build" } else { "open on the new build" },
                    self.hold_hours()
                )),
                (Some(h), Some(_)) => log::note(&format!("Roblox builds: {} came during the hold of {}; still held.", h.new_version, h.old_version)),
                (None, Some(k)) => log::note(&format!("Roblox builds: the hold of {} ended (Roblox serves {}).", k.old_version, live.version)),
                (None, None) => {}
            }
            self.set_roblox_hold(hold);
        }
        if roblox_builds::wanted_build().as_ref().map(|w| w.0.as_str()) != Some(live.folder.as_str()) {
            log::note(&format!(
                "Roblox builds: Roblox's build for this PC ({}) is {} ({}){}.",
                match (live.source.as_deref(), channel.as_deref().filter(|c| !c.is_empty())) {
                    (Some(c), _) => format!("channel {c}"),
                    (None, Some(c)) => format!("main channel; channel {c} isn't open to this PC"),
                    (None, None) => "main channel".to_string(),
                },
                live.version,
                live.folder,
                if roblox_builds::client_of(&live.folder).is_some() { ", already here" } else { "" }
            ));
        }
        roblox_builds::set_wanted(&live.folder, &live.version);
        // New windows stay on the old build: fetched ahead (again each check after a failed try), so the next window
        // doesn't wait for it.
        if let Some(h) = self.roblox_hold().filter(|h| h.on_old(self.held_hours(h), roblox_hold::now()))
            && self.own_builds_used()
        {
            roblox_builds::start(&h.old_folder, &h.old_version, h.channel.as_deref());
        }
        if self.own_builds_used() && roblox_builds::client_of(&live.folder).is_none() {
            roblox_builds::start(&live.folder, &live.version, live.source.as_deref());
        }
        Some((live.folder, live.version))
    }

    /// Every process tick: asks Roblox every 10 minutes, notices a download that ended (the client shown changes, the
    /// old builds are cleared), and clears out once at start.
    pub fn tick_own_builds(self: &Rc<Self>, now: Stamp) {
        if !self.own_builds_used() {
            return;
        }
        if self.own_builds.next_check.get().is_none_or(|at| now >= at) && !self.controller.background.get() {
            self.own_builds.next_check.set(Some(now.plus_secs(CHECK_EVERY.as_secs_f64())));
            let app = self.clone();
            rt::spawn(async move {
                app.refresh_own_build().await;
            });
        }
        if self.own_builds.looked_at.get().is_none_or(|at| now < at || now.secs_since(at) >= LOOK_EVERY) {
            self.own_builds.looked_at.set(Some(now));
            crate::threads::run(crate::core::roblox_build_watch::look);
        }
        let mut ended = false;
        if let Some((folder, _)) = roblox_builds::wanted_build()
            && let Some(job) = roblox_builds::job(&folder)
            && !job.running
            && self.own_builds.seen_ended.borrow_mut().insert(folder.to_ascii_lowercase())
        {
            ended = true;
            if let Some(why) = job.failed
                && self.own_builds.told.borrow_mut().insert(folder.clone())
            {
                // (With none here yet, windows open on Roblox's own install.)
                let text = if roblox_builds::newest_installed().is_some() {
                    l::f("Roblox {0} couldn't be downloaded; windows open on the build Bloxkeep already has. It's tried again in 10 minutes.", &[&job.version])
                } else {
                    super::said(
                        "Roblox {0} couldn't be downloaded; windows open on the Roblox installed on this PC. It's tried again in 10 minutes.",
                        "Không tải được Roblox {0}; cửa sổ sẽ mở bằng Roblox cài sẵn trên máy. Bloxkeep thử tải lại sau 10 phút.",
                        &[&job.version],
                    )
                };
                self.toast(&text, "warn");
                log::note(&format!("Roblox builds: {} not here, Roblox windows open on {}: {why}", job.version, roblox_builds::newest_installed().unwrap_or_else(|| "nothing yet".into())));
                self.own_builds.seen_ended.borrow_mut().remove(&folder.to_ascii_lowercase());
            }
        }
        // (A hold's end, or a change of its setting, moves new windows to the new build.)
        let was = roblox_builds::current_client();
        self.note_held();
        if roblox_builds::current_client() != was {
            ended = true;
        }
        // Two days over: the hold ends (kept as ended, so the same build never starts another), its old build goes.
        if let Some(h) = self.roblox_hold().filter(|h| h.over(roblox_hold::now()))
            && self.own_builds.told.borrow_mut().insert(format!("hold-over:{}", h.new_folder))
        {
            log::note(&format!("Roblox builds: two days since {} came; the old build {} is no longer kept.", h.new_version, h.old_version));
            ended = true;
        }
        if ended || !self.own_builds.swept_at_start.replace(true) {
            self.controller.installs_read_at.set(stamp_min()); // the client shown is the new one
            self.sweep_own_builds();
        }
    }

    /// Removes the builds Roblox doesn't serve any more that no Roblox runs from.
    pub fn sweep_own_builds(&self) {
        let mut keep: HashSet<String> = HashSet::new();
        match roblox_builds::wanted_build() {
            Some((folder, _)) => {
                keep.insert(folder.clone());
                // Until the live one is here, the newest one stays to open on.
                if roblox_builds::client_of(&folder).is_none()
                    && let Some(newest) = roblox_builds::newest_installed()
                {
                    keep.insert(newest);
                }
            }
            // Roblox not asked yet: nothing is known to be old.
            None => return,
        }
        // The old build of a hold stays until its two days end, to go back to.
        if let Some(h) = self.roblox_hold().filter(|h| !h.over(roblox_hold::now())) {
            keep.insert(h.old_folder.clone());
        }
        if let Some((folder, at)) = self.own_builds.opening_on.borrow().as_ref()
            && Stamp::utc_now().secs_since(*at) < OPENING_FOR
        {
            keep.insert(folder.clone());
        }
        let running: Vec<String> =
            roblox_processes::get_players().iter().filter_map(|p| roblox_processes::launch_path(p.pid, p.created)).collect();
        crate::threads::run(move || {
            for removed in roblox_builds::sweep(&keep, &running, &crate::core::roblox_build_watch::letting_go) {
                log::note(&format!("Roblox builds: {removed} removed, Roblox serves a newer build and no Roblox runs from it."));
            }
        });
    }

    /// The client a window opens on when this launch option uses Bloxkeep's builds: Roblox's live build for this PC.
    /// While that one still has to download, a build close to it that is here already (stand_in_client), so nobody waits
    /// minutes for a window; none close enough, it is waited for (the progress shown); the newest build here when it
    /// can't be had. None: no build here at all and none could be fetched (the window opens the way it did before
    /// Bloxkeep had its own builds).
    pub async fn own_client(self: &Rc<Self>, account_id: Guid, ct: &Cancel) -> Res<Option<String>> {
        let stale = self.own_builds.asked_at.get().is_none_or(|at| Stamp::utc_now().secs_since(at) > ASK_AT_LAUNCH.as_secs_f64());
        if stale {
            self.refresh_own_build().await;
        }
        let Some((folder, version)) = self.open_build() else {
            log::note(&format!("Roblox start: account {} — Roblox didn't say its live build; opens on the newest build Bloxkeep has.", short(account_id)));
            return Ok(roblox_builds::current_client());
        };
        if let Some(client) = roblox_builds::client_of(&folder) {
            return Ok(Some(client));
        }
        // (Lost since the last look: said before the window opens on another.)
        rt::blocking(crate::core::roblox_build_watch::look).await;
        roblox_builds::start(&folder, &version, roblox_builds::channel().as_deref());
        if let Some(client) = self.stand_in_client(account_id, &folder, &version).await {
            return Ok(Some(client));
        }
        log::note(&format!("Roblox start: account {} waits for Roblox {version} ({folder}) to download: no other build close to it is on this PC.", short(account_id)));
        let started = Stamp::utc_now();
        loop {
            let job = roblox_builds::job(&folder).unwrap_or_default();
            if !job.running {
                break;
            }
            if Stamp::utc_now().secs_since(started) > WAIT_AT_MOST.as_secs_f64() {
                log::note(&format!("Roblox start: account {} stopped waiting for Roblox {version} after {} s.", short(account_id), WAIT_AT_MOST.as_secs()));
                break;
            }
            let percent = if job.total > 0 { job.done * 100 / job.total } else { 0 };
            self.steps_held(account_id, Some("download"));
            self.progress(Some(&l::f("Downloading Roblox {0}… {1}%", &[&version, &percent.to_string()])));
            if let Err(stopped) = delay(ct, Duration::from_millis(500)).await {
                log::note(&format!(
                    "Roblox start: account {} stopped after waiting {} s for Roblox {version} ({percent}% of {} MB here); the download goes on.",
                    short(account_id),
                    Stamp::utc_now().secs_since(started) as i64,
                    job.total / 1_000_000
                ));
                return Err(stopped);
            }
        }
        self.progress(None);
        self.steps_held(account_id, None);
        if let Some(client) = roblox_builds::client_of(&folder) {
            self.controller.installs_read_at.set(stamp_min());
            return Ok(Some(client));
        }
        let fallback = roblox_builds::current_client();
        log::note(&format!(
            "Roblox start: account {} opens on {} — Roblox {version} couldn't be downloaded{}.",
            short(account_id),
            fallback.as_deref().and_then(crate::core::roblox_installs::dir_name).map(|d| crate::core::roblox_installs::file_name(&d)).unwrap_or_else(|| "Roblox's own install".into()),
            roblox_builds::job(&folder).and_then(|j| j.failed).map(|f| format!(": {f}")).unwrap_or_default()
        ));
        Ok(fallback)
    }

    /// A build to open on now while `live` downloads: the newest one here close enough to it (roblox_builds::plays_beside),
    /// else Roblox's own install when that is, copied in as one of Bloxkeep's (so no updater of Roblox's runs beside it).
    async fn stand_in_client(self: &Rc<Self>, account_id: Guid, live: &str, version: &str) -> Option<String> {
        let (folder, had, client, from) = match roblox_builds::stand_in(live, version) {
            Some((folder, had, client)) => (folder, had, client, "a build it already had"),
            None => {
                let own = roblox_installs::version_of(roblox_installs::find_official_client().as_deref())?;
                if own.folder.eq_ignore_ascii_case(live) || !roblox_builds::plays_beside(&own.version, version) {
                    return None;
                }
                let exe = own.exe?;
                let (folder, had) = (own.folder.clone(), own.version.clone());
                *self.own_builds.opening_on.borrow_mut() = Some((folder.clone(), Stamp::utc_now()));
                match rt::blocking(move || roblox_builds::take_own_install(&exe, &own.folder, &own.version)).await {
                    Ok(client) => (folder, had, client, "Roblox's own install, copied"),
                    Err(why) => {
                        log::note(&format!("Roblox builds: Roblox's own install ({had}, {folder}) couldn't stand in: {why}."));
                        return None;
                    }
                }
            }
        };
        *self.own_builds.opening_on.borrow_mut() = Some((folder.clone(), Stamp::utc_now()));
        log::note(&format!("Roblox start: account {} opens on {had} ({folder}; {from}) while Roblox {version} ({live}) downloads.", short(account_id)));
        Some(client)
    }
}
