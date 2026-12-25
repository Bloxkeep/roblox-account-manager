// AppController.Installs.cs: what is installed: the Roblox launchers and clients found, which one a launch starts, and the
// newest Roblox version.
use std::cell::RefCell;
use std::rc::Rc;


use super::App;
use super::controller::{INSTALL_CACHE_LIFETIME, REGISTRY_CACHE_LIFETIME};
use crate::core::base::{Cancel, Guid, Res, Stamp};
use crate::core::roblox_installs::{self, ClientVersion};
use crate::core::{l, multi_instance, roblox_api, roblox_builds, roblox_launcher, rt, win_kit};

/// The instance fields AppController.Installs.cs declares.
#[derive(Default)]
pub struct InstallsState {
    pub installs: RefCell<Option<InstallsInfo>>,
    /// The launcher that can update the client the launch option starts (RobloxInstalls.UpdaterFor).
    pub updater_exe: RefCell<Option<String>>,
    /// The client last read with the vault open: what a new one is told against (take_installs).
    pub said_client: RefCell<Option<ClientVersion>>,
}

/// Which Roblox clients and launchers exist, and the version of the client the chosen option starts.
/// `others`: other Bloxstrap-style launchers found here (their option is "other:<name>").
#[derive(Clone, Debug)]
pub struct InstallsInfo {
    pub handler: Option<String>,
    pub bloxstrap: bool,
    pub corestrap: bool,
    pub fishstrap: bool,
    pub others: Vec<String>,
    pub roblox: bool,
    pub direct: bool,
    pub store: bool,
    pub client: Option<ClientVersion>,
    pub vng: bool,
    pub voidstrap: bool,
}

impl InstallsInfo {
    /// As the page gets it (camelCase; the client's Source and Exe are never sent).
    pub fn to_dto(&self) -> bk_base::state::InstallsDto {
        bk_base::state::InstallsDto {
            handler: self.handler.clone(),
            bloxstrap: self.bloxstrap,
            corestrap: self.corestrap,
            fishstrap: self.fishstrap,
            others: self.others.clone(),
            roblox: self.roblox,
            direct: self.direct,
            store: self.store,
            client: self.client.as_ref().map(|c| bk_base::state::ClientDto { version: c.version.clone(), folder: c.folder.clone() }),
            vng: self.vng,
            voidstrap: self.voidstrap,
        }
    }
}

pub use bk_base::state::RobloxVersionInfo;


/// .NET's Version.TryParse: two to four whole numbers; a part not given counts below 0 (1.2 < 1.2.0).
pub fn net_version(text: Option<&str>) -> Option<[i64; 4]> {
    let text = text?.trim();
    let parts: Vec<&str> = text.split('.').collect();
    if !(2..=4).contains(&parts.len()) {
        return None;
    }
    let mut out = [-1i64; 4];
    for (i, p) in parts.iter().enumerate() {
        let p = p.trim();
        if p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let n: i64 = p.parse().ok()?;
        if n > i32::MAX as i64 {
            return None;
        }
        out[i] = n;
    }
    Some(out)
}

/// What is installed, from disk and registry: up to a second on a busy PC (0.9 s in a process check), so the
/// process tick reads it on a worker (`tick_roblox_updates`).
pub fn read_installs(via: &str, custom: &str) -> (InstallsInfo, Option<String>) {
    // What Default opens Roblox with: the links' program, or what stands in for it when they are gone or Roblox
    // VNG's (RobloxLauncher.FallbackLauncher), so Settings names the program really used.
    // Roblox's files about to be opened checked for Roblox's signature here, on this worker (a second each, once per
    // file): a launch then only reads the answer (roblox_setup::known_not_roblox), and another program's file left in
    // Roblox's place is passed over. Read again below without the ones that weren't Roblox's.
    let named = |exe: &String| roblox_launcher::is_roblox_named(exe) && !roblox_installs::is_store_client(exe) && !roblox_installs::is_vng_client(exe);
    for exe in [roblox_installs::usable_handler_path(), roblox_installs::client_for(via, custom), roblox_installs::find_any_client()].into_iter().flatten().filter(named) {
        crate::core::roblox_setup::check_roblox_file(&exe);
    }
    let used = roblox_installs::usable_handler_path().or_else(|| roblox_launcher::fallback_launcher().map(|f| f.0));
    // Bloxkeep's own builds (roblox_builds) when this option opens on them: nothing but Bloxkeep updates those, so no
    // launcher is named to update them either. Until the first one is here, what Roblox has installed is shown.
    let own = roblox_builds::applies_to(via);
    // PORT: the C# let ClientFor's exception go up from here; roblox_installs::client_for answers None instead.
    let client = own.then(roblox_builds::current_client).flatten().or_else(|| roblox_installs::client_for(via, custom));
    // Each of these scans folders and the registry: once each per read.
    let vng = roblox_installs::find_vng_client().is_some();
    let direct = vng || roblox_installs::find_any_client().is_some();
    let installs = InstallsInfo {
        handler: used.map(|u| win_kit::file_stem(&u)),
        bloxstrap: roblox_installs::find_bootstrapper("Bloxstrap").is_some(),
        corestrap: roblox_installs::find_bootstrapper("Corestrap").is_some(),
        fishstrap: roblox_installs::find_bootstrapper("Fishstrap").is_some(),
        others: roblox_installs::find_other_bootstrappers(),
        roblox: roblox_installs::find_official_client().is_some(),
        direct,
        store: roblox_installs::store_edition_installed(),
        client: roblox_installs::version_of(client.as_deref()),
        vng,
        voidstrap: roblox_installs::find_bootstrapper("Voidstrap").is_some(),
    };
    (installs, if own { None } else { roblox_installs::updater_for(via, custom) })
}

impl App {
    /// Registry facts shown on the page; BuildState runs on every push, so they're re-read at most every 30 s.
    pub fn registry_info(&self) -> (bool, bool) {
        if let Some(cached) = self.controller.registry.get()
            && Stamp::utc_now().secs_since(self.controller.registry_read_at.get()) < REGISTRY_CACHE_LIFETIME.as_secs_f64()
        {
            return cached;
        }
        self.controller.registry_read_at.set(Stamp::utc_now());
        let tray = multi_instance::find_tray_autostart().ok().flatten();
        let info = (roblox_launcher::is_protocol_registered(), tray.is_some_and(|t| t.enabled));
        self.controller.registry.set(Some(info));
        info
    }

    pub fn installs(&self) -> InstallsInfo {
        if let Some(cached) = self.installs.installs.borrow().clone()
            && Stamp::utc_now().secs_since(self.controller.installs_read_at.get()) < INSTALL_CACHE_LIFETIME.as_secs_f64()
        {
            return cached;
        }
        let (via, custom) = self.launch_option();
        self.note_held(); // the build a hold keeps windows on: known before the client is read, not a tick later
        let (installs, updater) = read_installs(&via, &custom);
        self.take_installs(installs, updater, Stamp::utc_now())
    }

    /// The vault's launch option and custom launcher ("auto" and "" without a vault).
    pub fn launch_option(&self) -> (String, String) {
        match self.controller.vault.borrow().clone() {
            Some(v) => {
                let d = v.data();
                (d.settings.launch_via.clone(), d.settings.custom_launcher.clone())
            }
            None => ("auto".into(), String::new()),
        }
    }

    /// A read of what is installed kept, and a new Roblox build since the last one said.
    pub fn take_installs(&self, installs: InstallsInfo, updater: Option<String>, read_at: Stamp) -> InstallsInfo {
        self.controller.installs_read_at.set(read_at);
        // Compared with the last client read with the vault open. Until it opens, neither the launch option nor a hold is
        // known, and what they change as it does is no update.
        let (before, before_version) = if self.controller.vault.borrow().is_some() {
            let old = self.installs.said_client.replace(installs.client.clone());
            (old.as_ref().map(|c| c.folder.clone()), old.map(|c| c.version))
        } else {
            (None, None)
        };
        *self.installs.installs.borrow_mut() = Some(installs.clone());
        *self.installs.updater_exe.borrow_mut() = updater;
        // A new build since the last look, or an older one (a launcher pinned to a version), which isn't an update. The Store
        // edition has no build folder, so switching to or from it says nothing. Going older while the newer build stays installed
        // is Roblox switching channel (RobloxInstalls.HasBuild): nothing to say.
        if let Some(before) = before.as_deref().filter(|b| !b.is_empty())
            && let Some(now) = installs.client.as_ref().filter(|c| !c.folder.is_empty())
            && now.folder != before
        {
            let older = match (net_version(Some(&now.version)), net_version(before_version.as_deref())) {
                (Some(have), Some(had)) => have < had,
                _ => false,
            };
            // A move between the two builds a hold keeps (held back, picked by hand, the hold over) is always said,
            // though both builds stay here.
            let held_move = self.roblox_hold().is_some_and(|h| {
                let ours = |f: &str| f.eq_ignore_ascii_case(&h.old_folder) || f.eq_ignore_ascii_case(&h.new_folder);
                ours(before) && ours(&now.folder)
            });
            if held_move || !(older && roblox_installs::has_build(now.exe.as_deref(), Some(before))) {
                let updated = if older {
                    l::f("Roblox went back to version {0}.", &[&now.version])
                } else {
                    l::f("Roblox updated to {0}.", &[&now.version])
                };
                self.toast(&updated, "ok");
                self.note_activity("robloxUpdated", Guid::nil(), None, None, None, Some(&updated), Some("info"));
            }
        }
        App::note_roblox_build(installs.client.as_ref()); // Settings › Roblox updates (roblox_updates.rs)
        installs
    }

    /// The version the chosen launcher starts, next to the newest Roblox serves. An older client updates itself on
    /// its next start (that window takes longer); Direct only when nothing would update it (RobloxInstalls.UpdatesOnOpen).
    pub fn roblox_version_dto(&self) -> RobloxVersionInfo {
        let installed = self.installs().client;
        let latest = self.updates.latest_roblox.borrow().clone();
        // The same build: the same folder, or the same number in another folder (roblox_installs::is_behind). A newer
        // number than Roblox serves (another channel) still counts as up to date.
        let same_build = matches!((&installed, &latest), (Some(i), Some(l)) if roblox_installs::same_build(i, l));
        let newer = match (&installed, &latest) {
            (Some(i), Some(l)) => matches!((net_version(Some(&i.version)), net_version(Some(&l.version))), (Some(have), Some(latest)) if have > latest),
            _ => false,
        };
        let starts_version = |c: &Option<ClientVersion>| c.as_ref().is_some_and(|c| c.folder.to_lowercase().starts_with("version-"));
        let folders_known = starts_version(&installed) && starts_version(&latest);
        let mut up_to_date = match (&installed, &latest) {
            (Some(i), Some(l)) => Some(same_build || newer || (!folders_known && i.version == l.version)),
            _ => None,
        };
        // The links on another channel's build (Roblox puts some accounts on test builds), with the newest build
        // installed beside it: that one is what an account on the main channel starts.
        let mut shown = installed.as_ref().map(|i| i.version.clone());
        if up_to_date == Some(false)
            && let (Some(i), Some(l)) = (&installed, &latest)
            && roblox_installs::has_build(i.exe.as_deref(), Some(&l.folder))
        {
            shown = Some(l.version.clone());
            up_to_date = Some(true);
        }
        // Listed by Roblox but not rolled out to this PC yet (live_not_here): Roblox has nothing to update here, so nothing is out of date.
        if up_to_date == Some(false) && latest.as_ref().is_some_and(|l| self.live_not_here(l)) {
            up_to_date = Some(true);
        }
        let launch_via = self.controller.vault.borrow().as_ref().map(|v| v.data().settings.launch_via.clone());
        let own = roblox_builds::applies_to(launch_via.as_deref().unwrap_or("auto"));
        // (The build new windows open on: the held one while a hold keeps them on it.)
        let downloading = own
            .then(|| self.open_build())
            .flatten()
            .and_then(|(folder, version)| roblox_builds::job(&folder).filter(|j| j.running).map(|j| (version, if j.total > 0 { j.done * 100 / j.total } else { 0 })));
        let updater = self.installs.updater_exe.borrow().clone().map(|u| {
            if roblox_installs::is_own_installer(Some(&u)) { "Roblox".to_string() } else { win_kit::file_stem(&u) }
        });
        let running: Vec<(Guid, (i32, Rc<super::controller::PendingLaunch>))> =
            self.controller.running.borrow().iter().map(|(k, v)| (*k, v.clone())).collect();
        let old_windows = running.iter().filter(|(id, run)| self.find_account(*id).is_some_and(|a| self.runs_old_build(&a, run.0))).count() as i32;
        let reopens = running.iter().filter(|(id, run)| self.can_reopen(*id, run)).count() as i32;
        // As hold_for_roblox_update reads it: a launcher's copy (its updater found beside it), or Roblox's own install.
        let client_exe = installed.as_ref().and_then(|i| i.exe.as_deref());
        let may_hold = !own
            && (self.installs.updater_exe.borrow().as_deref().is_some_and(|u| !roblox_installs::is_own_installer(Some(u)))
                || client_exe.is_some_and(|e| roblox_installs::is_roblox_own(e) && !roblox_installs::is_vng_client(e)));
        // New windows held on the build before Roblox's update: that one is the Roblox this PC plays, and it isn't the newest.
        if own
            && let Some(h) = self.roblox_hold().filter(|h| h.on_old(self.held_hours(h), crate::core::roblox_hold::now()))
        {
            shown = Some(h.old_version);
            up_to_date = Some(false);
        }
        let (executors, executor) = self.executor_info();
        RobloxVersionInfo {
            installed: shown,
            latest: latest.as_ref().map(|l| l.version.clone()),
            up_to_date,
            direct: launch_via.as_deref() == Some("direct") && !roblox_installs::updates_on_open(installed.as_ref().and_then(|i| i.exe.as_deref())),
            store: launch_via.as_deref() == Some("store"),
            updater,
            updating: self.controller.roblox_updating.get() || self.roblox_updates.update_reopen_since.get().is_some(),
            old_windows,
            reopens,
            own,
            downloading,
            may_hold,
            hold: own.then(|| self.roblox_hold()).flatten().filter(|h| !h.over(crate::core::roblox_hold::now())).map(|h| {
                let hours = self.held_hours(&h);
                let now = crate::core::roblox_hold::now();
                bk_base::state::BuildHold {
                    old_version: h.old_version.clone(),
                    new_version: h.new_version.clone(),
                    on_old: h.on_old(hours, now),
                    old_until: h.old_until(hours).filter(|_| h.on_old(hours, now)),
                    back_until: h.back_until(),
                    waits_for: self.hold_waits_for(&h).filter(|_| h.on_old(hours, now)),
                }
            }),
            executors,
            executor,
        }
    }

    pub async fn refresh_latest_roblox(self: &Rc<Self>) -> Res<()> {
        let asked = rt::blocking(|| roblox_api::get_latest_client_version(&Cancel::new())).await;
        if asked.is_ok() {
            self.roblox_updates.latest_roblox_at.set(Stamp::utc_now());
        }
        match asked {
            Ok(Some(latest)) => {
                if self.updates.latest_roblox.borrow().as_ref() != Some(&latest) {
                    if self.updates.latest_roblox.borrow().as_ref().map(|l| l.folder.as_str()) != Some(latest.folder.as_str()) {
                        self.roblox_updates.latest_roblox_since.set(Stamp::utc_now());
                    }
                    // Launches start this build when it is installed (another channel's would update and close every window).
                    roblox_installs::set_live_build(roblox_api::starts_with_ci(&latest.folder, "version-").then(|| latest.folder.clone()));
                    self.controller.installs_read_at.set(crate::core::models::stamp_min()); // the client picked may change with it
                    *self.updates.latest_roblox.borrow_mut() = Some(latest);
                    self.push_state();
                }
                Ok(())
            }
            Ok(None) => Ok(()),
            // Shown as "couldn't check"; tried again next time.
            Err(e) if roblox_api::is_expected_error(&e) => Ok(()),
            Err(e) => Err(e),
        }
    }
}
