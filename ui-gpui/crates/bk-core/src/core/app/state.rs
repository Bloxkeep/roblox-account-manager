// AppController.State.cs: the state the page is drawn from: the app's whole state, each account's and game's part of it
// (what is installed: installs.rs).
//
// The JSON is the C#'s (JsonSerializerDefaults.Web): camelCase names, null written for a missing value.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use bk_base::reply::InitialState;
use serde_json::Value;

use super::App;
use super::controller::{DISCONNECT_GRACE, PendingLaunch};
use super::notify::NOTIFY_KINDS;
use crate::core::base::{Guid, Stamp};
use crate::core::models::{Account, AppSettings, RecentGame};
use crate::core::roblox_api::{JoinAnswer, Presence};
use crate::core::{l, multi_instance, prefs, rt, start_with_windows, themes, vault, win_kit};

/// How long a teleport is shown as one: Roblox's took 0.5-3.6 s here (2026-10-21); one that failed leaves the window where it was.
pub const TELEPORT_SHOWN: Duration = Duration::from_secs(60);
pub const STALE_PRESENCE: Duration = Duration::from_secs(15 * 60);

/// The instance fields AppController.State.cs declares.
#[derive(Default)]
pub struct StateState {
    /// The page has something closing the browser would lose (a form, a sign-in): the window keeps it alive.
    pub page_busy: Cell<bool>,
    /// Clients that ended here, with their game and server. Roblox keeps reporting the account in that game long after:
    /// on 2026-10-13 a clean leave at 00:02:19 UTC was still "in game" at 00:06, flipping with offline. Until Roblox says
    /// otherwise, the same server (or game, when no server is given) is taken as stale, not "playing elsewhere". Kept in
    /// the vault (NoteOpenSessions) so a restart to update right after, or a lock, doesn't forget them.
    pub ended_here: RefCell<HashMap<Guid, (Option<String>, Option<i64>, Stamp)>>,
    /// Every client of an account that ended here in the last STALE_PRESENCE, not only the last (`ended_here`): Roblox's
    /// status can still name an earlier one's server for minutes, so an account played twice in a row and closed read
    /// as "playing on another device" in the first one's server.
    pub ended_recent: RefCell<HashMap<Guid, Vec<(Option<String>, Option<i64>, Stamp)>>>,
}

/// What a client's log line says, as `connection` names it.
/// Roblox's in-game status names the server (or, with no server id to compare, the game) of a client that ended here.
pub fn stale_match(p: &Presence, ended_job: Option<&str>, ended_place: Option<i64>) -> bool {
    if let (Some(job), Some(ended_job)) = (&p.job_id, ended_job) {
        return job.eq_ignore_ascii_case(ended_job);
    }
    // No server id to compare: the same game counts, and so does no game at all (privacy hides it).
    let place = p.root_place_id.or(p.place_id);
    place.is_none() || ended_place.is_none() || place == ended_place || p.place_id == ended_place
}

pub fn log_connection(status: &str) -> &'static str {
    match status {
        "ingame" => "ingame",
        "joining" => "joining",
        "left" => "menu",
        "signedout" => "signedout",
        _ => "disconnected",
    }
}

fn secs(d: Duration) -> f64 {
    d.as_secs_f64()
}

/// What build_state asks Windows for: the start-with-Windows entry, the monitors and whether the vault file is there.
#[derive(Clone)]
struct Probes {
    start_with_windows: bool,
    monitors: Vec<MonitorDto>,
    vault_exists: bool,
}

/// How long the timers' pushes reuse those answers (a command's push reads them fresh).
const PROBES_KEPT: Duration = Duration::from_secs(2);

thread_local! {
    static PROBES: RefCell<Option<(std::time::Instant, Probes)>> = const { RefCell::new(None) };
    static TIMER_PUSH: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` (a timer's build_state) with the answers of the last 2 s reused instead of the registry, the monitors and
/// the disk being asked again every tick.
pub(super) fn with_kept_probes<R>(f: impl FnOnce() -> R) -> R {
    struct Off;
    impl Drop for Off {
        fn drop(&mut self) {
            TIMER_PUSH.with(|t| t.set(false));
        }
    }
    TIMER_PUSH.with(|t| t.set(true));
    let _off = Off;
    f()
}

fn probes() -> Probes {
    let reuse = TIMER_PUSH.with(Cell::get);
    if reuse && let Some(kept) = PROBES.with(|p| p.borrow().as_ref().filter(|(at, _)| at.elapsed() < PROBES_KEPT).map(|(_, k)| k.clone())) {
        return kept;
    }
    let fresh = Probes {
        start_with_windows: start_with_windows::is_on(),
        monitors: win_kit::all_screens()
            .into_iter()
            .enumerate()
            .map(|(i, s)| MonitorDto { index: i, primary: s.primary, width: s.bounds.width, height: s.bounds.height })
            .collect(),
        vault_exists: vault::exists(),
    };
    PROBES.with(|p| *p.borrow_mut() = Some((std::time::Instant::now(), fresh.clone())));
    fresh
}

pub use bk_base::state::*;

impl App {
    /// The page's first request; says once whether it replaces an earlier page of this session.
    pub fn initial_state(self: &Rc<Self>) -> InitialState {
        let resume = self.controller.resuming_page.get();
        self.controller.resuming_page.set(false);
        self.controller.page_attached.set(true);
        self.forget_sleep(); // a new page is awake and gets everything here
        self.state.page_busy.set(false); // a fresh page has nothing open yet
        // A new page has nothing yet; send both again.
        *self.controller.last_metrics.borrow_mut() = None;
        *self.controller.last_state.borrow_mut() = None;
        if self.controller.vault.borrow().is_some() && self.controller.boot.borrow().is_none() {
            // A page made again (after the browser was closed in the background) gets ready too.
            let app = self.clone();
            rt::spawn(async move {
                let _ = app.settled().await;
            });
        }
        let view = if resume && self.open().is_some() { self.controller.page_view.borrow().clone() } else { None };
        *self.controller.page_view.borrow_mut() = None;
        InitialState { resume, view, state: Box::new(self.build_state_typed()) }
    }

    /// What the page had on screen (selection, filter, search, scroll), kept in memory while the browser is closed in
    /// the background so a recreated page looks the same. On disk only inside an update's encrypted hand-over (see Relaunch).
    /// `restart`: sent right before the page asks for a browser restart (GPU switch), while the window is in front.
    pub fn keep_view(&self, view: &str, restart: bool) -> Value {
        // One that arrives after the window is already back (a quick minimise and restore) is stale.
        if !self.controller.background.get() && !restart {
            return Value::Null;
        }
        // C#'s view.Length counts UTF-16 units.
        *self.controller.page_view.borrow_mut() = if view.encode_utf16().count() <= 256 * 1024 { Some(view.to_string()) } else { None };
        Value::Null
    }

    pub fn page_busy(&self) -> bool {
        self.state.page_busy.get()
    }

    pub fn set_page_busy(&self, busy: bool) -> Value {
        self.state.page_busy.set(busy);
        Value::Null
    }

    /// Answered once the window's cover is off (the start logo between hops): the page's opening starts then.
    pub async fn on_page_shown(self: &Rc<Self>) -> Value {
        let shown = self.controller.page_shown.borrow().clone();
        if let Some(shown) = shown {
            shown().await;
        }
        Value::Null
    }

    pub fn build_state(&self) -> Value {
        serde_json::to_value(self.build_state_typed()).unwrap()
    }

    pub fn build_state_typed(&self) -> State {
        let (theme, close_to_tray, global_hotkeys, hide_names, notifications, notify_off_set, daily_sign_in_check, last_sign_in_check, mini_open, safe_rendering, count_online, board_name, multi_at_start) = {
            let p = prefs::lock();
            (
                p.theme.clone(),
                p.close_to_tray,
                p.global_hotkeys,
                p.hide_names,
                p.notifications,
                p.notify_off.clone(),
                p.daily_sign_in_check,
                p.last_sign_in_check,
                p.mini_open,
                p.safe_rendering,
                p.count_online,
                p.board_name.clone(),
                p.multi_roblox_at_start,
            )
        };
        let mut notify_off: Vec<String> = notify_off_set.into_iter().filter(|k| NOTIFY_KINDS.contains(&k.as_str())).collect();
        notify_off.sort();
        let vault = self.controller.vault.borrow().clone();
        let open = self.open();
        let open_settings: Option<AppSettings> = open.as_ref().map(|v| v.data().settings.clone());
        let open_accounts: Vec<Account> = open.as_ref().map(|v| v.data().accounts.clone()).unwrap_or_default();
        let updater = self.updates.updater.borrow().clone();
        let updated_from = self.updates.updated_from.borrow().clone();
        let screen_locked = self.auto_lock.screen_locked.get();
        let installs = self.installs();
        let registry = self.registry_info();
        let Probes { start_with_windows: start_on, monitors, vault_exists } = probes();
        State {
            language: l::language(),
            language_chosen: prefs::language_chosen(),
            system_language: prefs::system_language().to_string(),
            theme,
            theme_applied: themes::current().id.to_string(),
            theme_light: { prefs::lock().system_light.clone() },
            theme_dark: { prefs::lock().system_dark.clone() },
            custom_theme: App::custom_theme_dto(),
            saved_themes: App::saved_themes_dto(),
            close_to_tray,
            start_with_windows: start_on,
            hotkeys: HotkeysDto { on: global_hotkeys, taken: { self.hotkeys.hotkeys_taken.borrow().clone() }, typing: { self.hotkeys.hotkeys_typing.borrow().clone() } },
            hide_names,
            notifications,
            notify_off,
            daily_sign_in_check,
            skip_confirm: App::skipped_confirms(),
            last_sign_in_check, // shown next to the switch, like the update check's time
            mini_open,
            backup: self.backup_dto(),
            discord: self.discord_dto(),
            phone: self.phone_dto(),
            feeds: self.feeds_dto(),
            wikis: App::wikis_dto(),
            safe_rendering,
            update: updater.dto(),
            // An update found before the unlock, which the lock screen gives its place to; go: its answer (null: not yet).
            lock_update: self.update_offers_at_lock().then(|| LockUpdateDto { go: self.relaunch.update_at_lock.get() }),
            count_online,
            board_name,
            community: self.community_dto(),
            remote: self.remote_dto(),
            roblox_version: self.roblox_version_dto(),
            roblox_updates: self.roblox_updates_dto(),
            whats_new: match (&updated_from, &open) {
                (Some(from), Some(_)) => Some(WhatsNewDto { from: from.to_string(), releases: super::updates::releases_dto(&crate::core::whats_new::between(Some(from), &updater.current_version())) }),
                _ => None,
            },
            vault_exists,
            vaults: self.vaults_dto(),
            multi_at_start,
            locked: open.is_none(),
            // The lock screen after a while without use: Bloxkeep is open behind it, Roblox and the background carry on.
            screen_lock: if screen_locked { Some(ScreenLockDto { minutes: vault.as_ref().map(|v| v.data().settings.auto_lock_minutes).unwrap_or(0) }) } else { None },
            data_path: vault::data_dir().to_string_lossy().into_owned(),
            paths: PathsDto {
                vault: vault.as_ref().map(|v| v.file_path().to_string_lossy().into_owned()),
                log: App::log_path(),
                app: App::app_folder(),
            },
            // Not only the roblox-player: links: another Roblox's uninstaller takes them with it (Roblox VNG's, 2026-10-28)
            // while a client, a launcher or the Store edition is still here, and Default opens that one (FallbackLauncher).
            roblox_installed: registry.0 || installs.direct || installs.store || installs.bloxstrap || installs.corestrap || installs.fishstrap || installs.voidstrap || !installs.others.is_empty(),
            launching: { self.controller.launch_cts.borrow().is_some() },
            launch_steps: if open.is_none() { None } else { self.launch_steps_dto() },
            checking: self.controller.checking.get(),
            boot: if open.is_none() { None } else { self.controller.boot.borrow().as_ref().map(|b| BootDto { stage: b.stage.clone(), percent: b.percent }) },
            multi: MultiDto {
                enabled: open_settings.as_ref().map(|s| s.multi_instance).unwrap_or(false),
                armed: multi_instance::armed(),
                windowed: open_settings.as_ref().map(|s| s.multi_instance_windowed).unwrap_or(true),
                tile: open_settings.as_ref().map(|s| s.multi_instance_tile).unwrap_or(false),
                tray_autostart: registry.1,
            },
            installs: installs.to_dto(),
            monitors,
            settings: open_settings.as_ref().map(|s| self.settings_typed(s)),
            accounts: open_accounts.iter().map(|a| self.account_typed(a)).collect::<Vec<_>>(),
            // Macros (Beta), AppController.Macros.cs: nothing of them while locked.
            macro_runs: self.macro_runs_dto(),
            macro_recording: self.macro_recording_dto(),
            macro_vars: self.macro_vars_dto(),
            macro_sweep: self.macro_sweep_dto(),
            macro_can_run: self.macro_can_run_dto(),
            panels_shown: self.panels_shown_dto(),
        }
    }

    pub fn account_dto(&self, a: &Account) -> Value {
        serde_json::to_value(self.account_typed(a)).unwrap()
    }

    pub fn account_typed(&self, a: &Account) -> AccountDto {
        let run = self.controller.running.borrow().get(&a.id).cloned();
        let launching = self
            .controller
            .pending
            .borrow()
            .iter()
            .any(|p| p.account_id == a.id && !self.controller.close_when_claimed.borrow().contains(&super::controller::LaunchRef(p.clone())));
        let state = if run.is_some() {
            "running"
        } else if launching {
            "launching"
        } else {
            "idle"
        };
        let session = match &run {
            Some(run) => {
                let (pid, launch) = (run.0, &run.1);
                let log = self.controller.logs.borrow().state_of(pid);
                let disconnected = log.as_ref().filter(|s| s.status == "disconnected");
                let phase = self.phase(pid);
                let banned_window = self.banned_window(a, run);
                Some(SessionDto {
                    pid,
                    since: launch.started_at.get(),
                    game: self.session_game_dto(pid, launch),
                    connection: self.connection(a, pid, launch).to_string(),
                    queue_position: if phase.as_deref() == Some("full") { self.join_answer_of(pid).and_then(|j| j.queue_position) } else { None },
                    phase,
                    reason: disconnected.and_then(|s| s.reason),
                    // The game's words with a kick or ban, and whether it was a ban (both come with Roblox's code 267), or
                    // the window is stuck on Roblox's Join Error 600 for a game that banned the account (its log says nothing).
                    kick_message: match disconnected {
                        Some(said) => said.kick_message.clone(),
                        None => banned_window.as_ref().and_then(|stuck| stuck.message.clone()),
                    },
                    banned_by_game: disconnected.is_some_and(|s| s.banned_by_game) || banned_window.is_some(),
                    job_id: log.as_ref().and_then(|s| s.job_id.clone()),
                    job_place_id: log.as_ref().and_then(|s| s.place_id),
                    hidden: crate::core::roblox_processes::has_hidden(pid),
                    fps_limit: launch.fps_limit,
                    roblox_version: { self.roblox_updates.client_builds.borrow().get(&pid).cloned().flatten().map(|b| b.version) },
                    old_build: self.runs_old_build(a, pid),
                    // The preset that opened it may turn auto-rejoin on or off for this client.
                    auto_rejoin: self.rejoin_on(a, launch.preset_id),
                    // What Bloxkeep does next with it, and when: the card says so.
                    next: self.next_step(a, launch, log.as_ref()),
                })
            }
            None => None,
        };
        // A rejoin waiting its turn (auto-rejoin's wait, or a preset's restart): the card counts down and can call it off.
        // Also one under way (out of the queue, its window not asked for yet): "Rejoining…", and Cancel and Close still stop it.
        let queued = self.controller.rejoin_queue.borrow().iter().find(|r| r.account_id == a.id).cloned().or_else(|| {
            self.rejoin.rejoin_in_flight.borrow().as_ref().filter(|r| r.account_id == a.id).map(|r| (**r).clone())
        });
        let rejoin = match queued {
            Some(q) => Some(RejoinDto { at: q.due, restart: q.restart, game: self.game_dto(Some(q.target.place_id)), follow: q.target.follow.as_ref().map_or(0, |f| f.user_id) }),
            None => None,
        };
        AccountDto {
            id: a.id.to_string(),
            user_id: a.user_id,
            username: a.username.clone(),
            display_name: a.display_name.clone(),
            alias: a.alias.clone(),
            label: a.label(),
            group: a.group.clone(),
            note: a.note.clone(),
            has_password: !a.password.is_empty(),
            has_authenticator: a.authenticator.is_some(),
            banned: a.banned == Some(true),
            banned_since: a.banned_since,
            realm: a.realm.clone(),
            cookie_valid: a.cookie_valid,
            last_used: a.last_used,
            auto_rejoin: a.auto_rejoin,
            use_roblox_config: a.use_roblox_config,
            fps_cap: a.fps_cap,
            is_main: a.is_main,
            avatar_url: { self.controller.avatar_urls.borrow().get(&a.user_id).cloned() },
            robux: self.robux_of(a),
            robux_wait: self.robux_waiting(a),
            state: state.to_string(),
            presence: self.presence_dto(a),
            session,
            rejoin,
            check_wait: run.is_none() && self.rejoin.check_waits.borrow().contains_key(&a.id),
            real: None,
            foreign: None,
        }
    }

    /// What comes next for a window, for its card: { kind: "rejoin", at } (dropped: closed and rejoined then),
    /// "waitDevice" (another device took the account: rejoined when it leaves), "checking" (a teleport taking too
    /// long: Roblox's status is being asked). None when nothing is planned (rejoin off, a code Roblox won't reconnect
    /// after, a ban).
    fn next_step(&self, a: &Account, launch: &PendingLaunch, log: Option<&crate::core::roblox_log_watcher::ClientState>) -> Option<NextDto> {
        use super::rejoin::{roblox_wont_reconnect, signed_in_elsewhere};
        let log = log?;
        if !self.rejoin_on(a, launch.preset_id) || a.banned == Some(true) {
            return None;
        }
        let moving_long = (log.status == "ingame" || log.status == "joining") && log.teleport_started.is_some_and(|t| Stamp::utc_now().secs_since(t) >= super::presets::secs(super::controller::TELEPORT_GIVE_UP));
        if moving_long {
            return Some(NextDto::Checking);
        }
        if log.status != "disconnected" || log.banned_by_game || roblox_wont_reconnect(log.reason) {
            return None;
        }
        if signed_in_elsewhere(log.reason) {
            return Some(NextDto::WaitDevice);
        }
        let wait = self.vault(|d| d.settings.rejoin_wait_seconds).unwrap_or(0).max(3) as f64;
        Some(NextDto::Rejoin { at: log.at.plus_secs(wait) })
    }

    /// What a client here is doing: "ingame", "joining" (just started or not known), "menu" (no game, or left it),
    /// "disconnected" (kicked or lost connection; the window stays on Roblox's error screen). Its log says so at once;
    /// without one, Roblox's status for the account is used.
    pub fn connection(&self, a: &Account, pid: i32, launch: &PendingLaunch) -> &'static str {
        if let Some(log) = self.controller.logs.borrow().state_of(pid) {
            return log_connection(&log.status);
        }
        let p = self.controller.presence.borrow().get(&a.user_id).cloned();
        let reliable = self.controller.presence_reliable.borrow().contains(&a.user_id);
        if let Some(p) = &p {
            if p.r#type == 2 {
                return "ingame";
            }
            // Online but not in a game: in Roblox's menu (no log line said otherwise), not cut off.
            if p.r#type == 1 && reliable {
                return "menu";
            }
        }
        if p.is_none() || !reliable || Stamp::utc_now().secs_since(launch.started_at.get()) < secs(DISCONNECT_GRACE) {
            return "joining";
        }
        if launch.target.is_none() { "menu" } else { "disconnected" }
    }

    /// Roblox's answer about a window that hasn't got in (CheckJoinAsync), once it came.
    pub fn join_answer_of(&self, pid: i32) -> Option<JoinAnswer> {
        let asked = self.rejoin.join_checks.borrow().get(&pid).cloned()?;
        let answer = asked.answer.borrow().clone();
        match answer {
            Some(Some(answer)) => Some(answer),
            // Asked again while in a full game's line: the place it had, until the new answer comes.
            None => self.rejoin.in_line.borrow().get(&pid).cloned(),
            Some(None) => None,
        }
    }

    /// What a client's log says beyond `connection`: "teleporting"; "waiting" (no server yet: normally a second, longer
    /// in a full server's line or on a join error, which the log doesn't tell apart); "full" (Roblox's join answer says
    /// so); "joinFailed" (left before any server took it); or None.
    pub fn phase(&self, pid: i32) -> Option<String> {
        let log = self.controller.logs.borrow().state_of(pid)?;
        let joining = log.status == "joining";
        if (log.status == "ingame" || joining)
            && let Some(t) = log.teleport_started
            && Stamp::utc_now().secs_since(t) < secs(TELEPORT_SHOWN)
        {
            return Some("teleporting".into());
        }
        if joining && log.job_id.is_none() {
            if self.controller.logs.borrow().join_challenged_at(pid).is_some() {
                return Some("challenged".into());
            }
            if self.join_answer_of(pid).is_some_and(|j| j.full()) {
                return Some("full".into());
            }
            return Some("waiting".into());
        }
        if log.status == "left" && log.never_joined {
            return Some("joinFailed".into());
        }
        None
    }

    pub async fn name_logged_places(self: &Rc<Self>, place_ids: Vec<i64>) {
        crate::core::log::background("load game details", self.load_games(place_ids.iter().map(|id| (*id, 0i64)).collect(), false).await);
        // Nothing came back (offline, rate-limited): the page would show the same thing.
        let any = place_ids.iter().any(|id| self.controller.games.borrow().get(id).is_some_and(Option::is_some));
        if any {
            self.push_state_if_changed();
        }
    }

    /// The game a client here is in: the place its log reports once that place is named, else the game it was opened
    /// with (games often move players to another of their places right after they join).
    pub fn session_game_dto(&self, pid: i32, launch: &PendingLaunch) -> Option<GameDto> {
        let logged = self.controller.logs.borrow().state_of(pid).and_then(|s| s.place_id);
        let opened = launch.target.as_ref().map(|t| t.place_id);
        let logged_named = logged.is_some_and(|l| self.controller.games.borrow().get(&l).and_then(|g| g.as_ref()).is_some_and(|g| !g.name.is_empty()));
        self.game_dto(if logged_named || opened.is_none() { logged.or(opened) } else { opened })
    }

    pub fn game_dto(&self, place_id: Option<i64>) -> Option<GameDto> {
        let id = place_id?;
        let info = self.controller.games.borrow().get(&id).cloned().flatten();
        Some(GameDto {
            place_id: id,
            // The game's start place: where a join with no server goes in (a game's other places may take only its
            // own teleports, and Roblox refuses a plain join to them with status 12, Error Code 524).
            start_place_id: info.as_ref().map(|g| g.place_id).filter(|p| *p > 0).unwrap_or(id),
            name: info.as_ref().map(|g| g.name.clone()).unwrap_or_default(),
            icon_url: info.and_then(|g| g.icon_url),
        })
    }

    /// A client of the account ended here (its server and game, when known).
    pub fn note_ended_here(&self, id: Guid, job: Option<String>, place: Option<i64>, at: Stamp) {
        self.state.ended_here.borrow_mut().insert(id, (job.clone(), place, at));
        let mut recent = self.state.ended_recent.borrow_mut();
        let ends = recent.entry(id).or_default();
        ends.retain(|e| at.secs_since(e.2).abs() < secs(STALE_PRESENCE));
        ends.push((job, place, at));
    }

    /// Roblox says the account is in a game, but it is one of its clients that ended here lately (any of them, not
    /// only the last: Roblox's status lags by minutes).
    pub fn is_stale_in_game(&self, a: &Account, p: &Presence) -> bool {
        if p.r#type != 2 || self.controller.running.borrow().contains_key(&a.id) {
            return false;
        }
        let mut ends: Vec<(Option<String>, Option<i64>, Stamp)> = self.state.ended_recent.borrow().get(&a.id).cloned().unwrap_or_default();
        // The last one is also kept in the vault, so it outlives a restart.
        ends.extend(self.state.ended_here.borrow().get(&a.id).cloned());
        let now = Stamp::utc_now();
        ends.iter().filter(|e| now.secs_since(e.2) < secs(STALE_PRESENCE)).any(|(job, place, _)| stale_match(p, job.as_deref(), *place))
    }

    pub fn presence_dto(&self, a: &Account) -> Option<PresenceDto> {
        let p = self.controller.presence.borrow().get(&a.user_id).cloned()?;
        if self.is_stale_in_game(a, &p) {
            let at = self.state.ended_here.borrow().get(&a.id).map(|e| e.2);
            return Some(PresenceDto { r#type: "offline".into(), last_online: at, ..Default::default() });
        }
        let place_id = p.root_place_id.or(p.place_id);
        let info = place_id.and_then(|id| self.controller.games.borrow().get(&id).cloned().flatten());
        Some(PresenceDto {
            r#type: match p.r#type { 0 => "offline", 1 => "online", 2 => "ingame", 3 => "studio", 4 => "invisible", _ => "unknown" }.into(),
            game: match info.as_ref().map(|g| g.name.clone()) { Some(name) if !name.is_empty() => Some(name), _ => p.location.clone() },
            place_id,
            job_id: p.job_id,
            // The place that server belongs to (place_id above is the game's start place, for its name and icon).
            join_place_id: p.place_id,
            icon_url: info.and_then(|g| g.icon_url),
            last_online: p.last_online,
        })
    }

    pub fn settings_dto(&self, s: &AppSettings) -> Value {
        serde_json::to_value(self.settings_typed(s)).unwrap()
    }

    pub fn settings_typed(&self, s: &AppSettings) -> SettingsDto {
        let c = &s.roblox_config;
        SettingsDto {
            auto_lock_minutes: s.auto_lock_minutes,
            last_place_input: s.last_place_input.clone(),
            last_job_id: s.last_job_id.clone(),
            rename_windows: s.rename_windows,
            window_pictures: s.window_pictures.unwrap_or(s.rename_windows),
            taskbar_groups: s.taskbar_groups.clone(),
            window_layout: s.window_layout.clone(),
            window_width: s.window_width,
            window_height: s.window_height,
            maximize_on_open: s.maximize_on_open,
            on_join: s.on_join.clone(),
            close_after_leave: s.close_after_leave,
            launch_via: s.launch_via.clone(),
            custom_launcher: if s.custom_launcher.is_empty() { None } else { Some(win_kit::file_stem(&s.custom_launcher)) },
            layout: s.layout.clone(),
            sort: s.sort.clone(),
            launch_delay_seconds: s.launch_delay_seconds,
            // (Missing in the C# too, whose page kept its own copy: the chips here read the state, and went back to Off.)
            hop_above_players: s.hop_above_players,
            hop_interval_minutes: s.hop_interval_minutes,
            rejoin_wait_seconds: s.rejoin_wait_seconds,
            rejoin_same_server: s.rejoin_same_server,
            memory_warnings: s.memory_warnings,
            trim_background: s.trim_background,
            mute_background: s.mute_background,
            clean_areas: s.clean_areas,
            auto_clean_at: s.auto_clean_at,
            auto_clean_every: s.auto_clean_every,
            auto_update_roblox: s.auto_update_roblox,
            own_roblox_links: crate::core::roblox_links::shown(),
            roblox_update_when: s.roblox_update_when.clone(),
            roblox_hold_hours: s.roblox_hold_hours,
            executor: s.executor.clone(),
            executor_waits: s.executor_waits,
            fast_flags: s.fast_flags,
            ram_limit_mb: s.ram_limit_mb,
            ram_limit_open: s.ram_limit_open,
            cpu_limit: s.cpu_limit_percent,
            cpu_total: s.cpu_total_percent,
            restart_above_mb: s.restart_above_mb,
            split_cores: s.split_cores,
            cores: App::cores_dto(),
            anti_afk: s.anti_afk,
            anti_afk_minutes: s.anti_afk_minutes,
            anti_afk_key: s.anti_afk_key.clone(),
            auto_solve_captcha: s.auto_solve_captcha,
            roblox_config: RobloxConfigDto { mode: c.mode.clone(), graphics: c.graphics, fps: c.fps, volume: c.volume },
            recent_games: s.recent_games.iter().map(|g| self.saved_game_dto(g)).collect::<Vec<_>>(),
            pinned_games: s.pinned_games.iter().map(|g| self.saved_game_dto(g)).collect::<Vec<_>>(),
            saved_servers: s.saved_servers.iter().map(|v| self.saved_server_dto(v)).collect::<Vec<_>>(),
            recent_players: s.recent_players.clone(),
            follow_joined_player: s.follow_joined_player,
            presets: s.presets.iter().map(|p| self.preset_dto(p)).collect::<Vec<_>>(),
            // The macros as they are, in the page's camelCase shape (Web options), unknown fields as written.
            macros: s.macros.iter().filter_map(|m| crate::core::macro_model::macro_rules::page_json::doc(m)).collect(),
            launch_order: self.launch_order_dto(),
        }
    }

    pub fn saved_game_dto(&self, g: &RecentGame) -> SavedGameDto {
        let icon = self
            .controller
            .games
            .borrow()
            .get(&g.place_id)
            .cloned()
            .flatten()
            .and_then(|i| i.icon_url)
            .or_else(|| self.game_picker.icon_by_universe.borrow().get(&g.universe_id).cloned());
        SavedGameDto {
            place_id: g.place_id,
            universe_id: g.universe_id,
            name: if g.name.is_empty() { format!("Place {}", g.place_id) } else { g.name.clone() },
            icon_url: icon,
        }
    }

    // RequireVault (throws UserError "Bloxkeep is locked.") and RequireAccount (that, or UserError "Account not found.")
    // are mod.rs's `vault`/`account` helpers; FindAccount is mod.rs's `find_account`.
}
