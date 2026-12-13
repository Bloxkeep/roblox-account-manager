// AppController.State.cs: the state the page is drawn from: the app's whole state, each account's and game's part of it
// (what is installed: installs.rs).
//
// The JSON is the C#'s (JsonSerializerDefaults.Web): camelCase names, null written for a missing value.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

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
    monitors: Vec<Value>,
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
            .map(|(i, s)| json!({ "index": i, "primary": s.primary, "width": s.bounds.width, "height": s.bounds.height }))
            .collect(),
        vault_exists: vault::exists(),
    };
    PROBES.with(|p| *p.borrow_mut() = Some((std::time::Instant::now(), fresh.clone())));
    fresh
}

/// The app's whole state as the interface gets it: the fields in the order they are written. `serde_json::to_value` of it is
/// the JSON the page was always sent (camelCase names, null for a missing value); what other files build (`Value`) is as they build it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub language: String,
    pub language_chosen: bool,
    pub system_language: &'static str,
    pub theme: String,
    pub theme_applied: &'static str,
    pub theme_light: String,
    pub theme_dark: String,
    pub custom_theme: Value,
    pub saved_themes: Value,
    pub close_to_tray: bool,
    pub start_with_windows: bool,
    pub hotkeys: HotkeysDto,
    pub hide_names: bool,
    pub notifications: bool,
    pub notify_off: Vec<String>,
    pub daily_sign_in_check: bool,
    pub skip_confirm: Vec<String>,
    pub last_sign_in_check: Option<Stamp>,
    pub mini_open: bool,
    pub backup: Value,
    pub discord: Value,
    pub phone: Value,
    pub feeds: Value,
    pub wikis: Value,
    pub safe_rendering: bool,
    pub update: Value,
    pub lock_update: Value,
    pub count_online: bool,
    pub board_name: Option<String>,
    pub community: Value,
    pub remote: Value,
    pub roblox_version: super::installs::RobloxVersionInfo,
    pub roblox_updates: Value,
    pub whats_new: Value,
    pub vault_exists: bool,
    pub vaults: Value,
    pub multi_at_start: bool,
    pub locked: bool,
    pub screen_lock: Option<ScreenLockDto>,
    pub data_path: String,
    pub paths: PathsDto,
    pub roblox_installed: bool,
    pub launching: bool,
    pub checking: bool,
    pub boot: Option<BootDto>,
    pub multi: MultiDto,
    pub installs: Value,
    pub monitors: Vec<Value>,
    pub settings: Option<SettingsDto>,
    pub accounts: Vec<AccountDto>,
    pub macro_runs: Value,
    pub macro_recording: Value,
    pub macro_vars: Value,
    pub macro_sweep: Value,
    pub macro_can_run: Value,
    pub panels_shown: Value,
}

#[derive(Serialize)]
pub struct HotkeysDto {
    pub on: bool,
    pub taken: Vec<String>,
    pub typing: Vec<String>,
}

#[derive(Serialize)]
pub struct ScreenLockDto {
    pub minutes: i32,
}

#[derive(Serialize)]
pub struct PathsDto {
    pub vault: Option<String>,
    pub log: String,
    pub app: String,
}

#[derive(Serialize)]
pub struct BootDto {
    pub stage: String,
    pub percent: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiDto {
    pub enabled: bool,
    pub armed: bool,
    pub windowed: bool,
    pub tile: bool,
    pub tray_autostart: bool,
}

/// One account as the interface draws it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountDto {
    pub id: Guid,
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
    pub alias: String,
    pub label: String,
    pub group: String,
    pub note: String,
    pub has_password: bool,
    pub has_authenticator: bool,
    pub banned: bool,
    pub banned_since: Option<Stamp>,
    pub realm: String,
    pub cookie_valid: Option<bool>,
    pub last_used: Option<Stamp>,
    pub auto_rejoin: bool,
    pub use_roblox_config: bool,
    pub fps_cap: i32,
    pub is_main: bool,
    pub avatar_url: Option<String>,
    pub robux: Option<i64>,
    pub robux_wait: bool,
    pub state: &'static str,
    pub presence: Value,
    pub session: Option<SessionDto>,
    pub rejoin: Option<RejoinDto>,
}

/// The window an account has open.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDto {
    pub pid: i32,
    pub since: Stamp,
    pub game: Value,
    pub connection: &'static str,
    pub phase: Option<String>,
    pub queue_position: Option<i32>,
    pub reason: Option<i32>,
    pub kick_message: Option<String>,
    pub banned_by_game: bool,
    pub job_id: Option<String>,
    pub job_place_id: Option<i64>,
    pub hidden: bool,
    pub fps_limit: i32,
    pub roblox_version: Option<String>,
    pub old_build: bool,
    pub auto_rejoin: bool,
    pub next: Option<Value>,
}

/// A rejoin waiting its turn or under way.
#[derive(Serialize)]
pub struct RejoinDto {
    pub at: Stamp,
    pub restart: bool,
    pub game: Value,
    /// The Roblox id of the player the rejoin follows (0: none): the app opens that account's live feed for it.
    pub follow: i64,
}

/// The vault's settings as the interface draws them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    pub auto_lock_minutes: i32,
    pub last_place_input: String,
    pub last_job_id: String,
    pub rename_windows: bool,
    pub window_pictures: bool,
    pub taskbar_groups: String,
    pub window_layout: String,
    pub window_width: i32,
    pub window_height: i32,
    pub maximize_on_open: bool,
    pub on_join: String,
    pub close_after_leave: bool,
    pub launch_via: String,
    pub custom_launcher: Option<String>,
    pub layout: String,
    pub sort: String,
    pub launch_delay_seconds: i32,
    pub hop_above_players: i32,
    pub rejoin_wait_seconds: i32,
    pub rejoin_same_server: bool,
    pub memory_warnings: bool,
    pub trim_background: bool,
    pub mute_background: bool,
    pub clean_areas: u32,
    pub auto_clean_at: i32,
    pub auto_clean_every: i32,
    pub auto_update_roblox: bool,
    pub own_roblox_links: bool,
    pub roblox_update_when: String,
    pub fast_flags: bool,
    pub ram_limit_mb: i32,
    pub ram_limit_open: bool,
    pub cpu_limit: i32,
    pub cpu_total: i32,
    pub restart_above_mb: i32,
    pub split_cores: bool,
    pub cores: Value,
    pub anti_afk: bool,
    pub anti_afk_minutes: i32,
    pub anti_afk_key: String,
    pub roblox_config: RobloxConfigDto,
    pub recent_games: Vec<Value>,
    pub pinned_games: Vec<Value>,
    pub saved_servers: Vec<Value>,
    pub recent_players: Vec<String>,
    pub follow_joined_player: bool,
    pub presets: Vec<Value>,
    pub macros: Vec<Value>,
    pub launch_order: Vec<Guid>,
}

#[derive(Serialize)]
pub struct RobloxConfigDto {
    pub mode: String,
    pub graphics: i32,
    pub fps: i32,
    pub volume: i32,
}

impl App {
    /// The page's first request; says once whether it replaces an earlier page of this session.
    pub fn initial_state(self: &Rc<Self>) -> Value {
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
        json!({ "resume": resume, "view": view, "state": self.build_state() })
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
            system_language: prefs::system_language(),
            theme,
            theme_applied: themes::current().id,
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
            lock_update: if self.update_offers_at_lock() { json!({ "go": self.relaunch.update_at_lock.get() }) } else { Value::Null },
            count_online,
            board_name,
            community: self.community_dto(),
            remote: self.remote_dto(),
            roblox_version: self.roblox_version_dto(),
            roblox_updates: self.roblox_updates_dto(),
            whats_new: match (&updated_from, &open) {
                (Some(from), Some(_)) => json!({ "from": from, "releases": super::updates::releases_json(&crate::core::whats_new::between(Some(from), &updater.current_version())) }),
                _ => Value::Null,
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
            checking: self.controller.checking.get(),
            boot: if open.is_none() { None } else { self.controller.boot.borrow().as_ref().map(|b| BootDto { stage: b.stage.clone(), percent: b.percent }) },
            multi: MultiDto {
                enabled: open_settings.as_ref().map(|s| s.multi_instance).unwrap_or(false),
                armed: multi_instance::armed(),
                windowed: open_settings.as_ref().map(|s| s.multi_instance_windowed).unwrap_or(true),
                tile: open_settings.as_ref().map(|s| s.multi_instance_tile).unwrap_or(false),
                tray_autostart: registry.1,
            },
            installs: installs.to_json(),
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
                    connection: self.connection(a, pid, launch),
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
            id: a.id,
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
            state,
            presence: self.presence_dto(a),
            session,
            rejoin,
        }
    }

    /// What comes next for a window, for its card: { kind: "rejoin", at } (dropped: closed and rejoined then),
    /// "waitDevice" (another device took the account: rejoined when it leaves), "checking" (a teleport taking too
    /// long: Roblox's status is being asked). None when nothing is planned (rejoin off, a code Roblox won't reconnect
    /// after, a ban).
    fn next_step(&self, a: &Account, launch: &PendingLaunch, log: Option<&crate::core::roblox_log_watcher::ClientState>) -> Option<Value> {
        use super::rejoin::{roblox_wont_reconnect, signed_in_elsewhere};
        let log = log?;
        if !self.rejoin_on(a, launch.preset_id) || a.banned == Some(true) {
            return None;
        }
        let moving_long = (log.status == "ingame" || log.status == "joining") && log.teleport_started.is_some_and(|t| Stamp::utc_now().secs_since(t) >= super::presets::secs(super::controller::TELEPORT_GIVE_UP));
        if moving_long {
            return Some(json!({ "kind": "checking" }));
        }
        if log.status != "disconnected" || log.banned_by_game || roblox_wont_reconnect(log.reason) {
            return None;
        }
        if signed_in_elsewhere(log.reason) {
            return Some(json!({ "kind": "waitDevice" }));
        }
        let wait = self.vault(|d| d.settings.rejoin_wait_seconds).unwrap_or(0).max(3) as f64;
        Some(json!({ "kind": "rejoin", "at": log.at.plus_secs(wait).to_iso() }))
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
    pub fn session_game_dto(&self, pid: i32, launch: &PendingLaunch) -> Value {
        let logged = self.controller.logs.borrow().state_of(pid).and_then(|s| s.place_id);
        let opened = launch.target.as_ref().map(|t| t.place_id);
        let logged_named = logged.is_some_and(|l| self.controller.games.borrow().get(&l).and_then(|g| g.as_ref()).is_some_and(|g| !g.name.is_empty()));
        self.game_dto(if logged_named || opened.is_none() { logged.or(opened) } else { opened })
    }

    pub fn game_dto(&self, place_id: Option<i64>) -> Value {
        match place_id {
            Some(id) => {
                let info = self.controller.games.borrow().get(&id).cloned().flatten();
                json!({
                    "placeId": id,
                    // The game's start place: where a join with no server goes in (a game's other places may take
                    // only its own teleports, and Roblox refuses a plain join to them with status 12, Error Code 524).
                    "startPlaceId": info.as_ref().map(|g| g.place_id).filter(|p| *p > 0).unwrap_or(id),
                    "name": info.as_ref().map(|g| g.name.clone()).unwrap_or_default(),
                    "iconUrl": info.and_then(|g| g.icon_url),
                })
            }
            None => Value::Null,
        }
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

    pub fn presence_dto(&self, a: &Account) -> Value {
        let Some(p) = self.controller.presence.borrow().get(&a.user_id).cloned() else {
            return Value::Null;
        };
        if self.is_stale_in_game(a, &p) {
            let at = self.state.ended_here.borrow().get(&a.id).map(|e| e.2);
            return json!({ "type": "offline", "game": null, "placeId": null, "jobId": null, "joinPlaceId": null, "iconUrl": null, "lastOnline": at });
        }
        let place_id = p.root_place_id.or(p.place_id);
        let info = place_id.and_then(|id| self.controller.games.borrow().get(&id).cloned().flatten());
        json!({
            "type": match p.r#type { 0 => "offline", 1 => "online", 2 => "ingame", 3 => "studio", 4 => "invisible", _ => "unknown" },
            "game": match info.as_ref().map(|g| g.name.clone()) { Some(name) if !name.is_empty() => Some(name), _ => p.location.clone() },
            "placeId": place_id,
            "jobId": p.job_id,
            // The place that server belongs to (placeId above is the game's start place, for its name and icon).
            "joinPlaceId": p.place_id,
            "iconUrl": info.and_then(|g| g.icon_url),
            "lastOnline": p.last_online,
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
            roblox_config: RobloxConfigDto { mode: c.mode.clone(), graphics: c.graphics, fps: c.fps, volume: c.volume },
            recent_games: s.recent_games.iter().map(|g| self.saved_game_dto(g)).collect::<Vec<_>>(),
            pinned_games: s.pinned_games.iter().map(|g| self.saved_game_dto(g)).collect::<Vec<_>>(),
            saved_servers: s.saved_servers.iter().map(|v| self.saved_server_dto(v)).collect::<Vec<_>>(),
            recent_players: s.recent_players.clone(),
            follow_joined_player: s.follow_joined_player,
            presets: s.presets.iter().map(|p| self.preset_dto(p)).collect::<Vec<_>>(),
            // The macros as they are, in the page's camelCase shape (Web options), unknown fields as written.
            macros: s.macros.iter().map(|m| {
                let v = serde_json::to_value(m).unwrap_or(Value::Null);
                crate::core::macro_model::macro_rules::page_json::to_page(v, crate::core::macro_model::macro_rules::page_json::Shape::Macro)
            }).collect::<Vec<_>>(),
            launch_order: self.launch_order_dto(),
        }
    }

    pub fn saved_game_dto(&self, g: &RecentGame) -> Value {
        let icon = self
            .controller
            .games
            .borrow()
            .get(&g.place_id)
            .cloned()
            .flatten()
            .and_then(|i| i.icon_url)
            .or_else(|| self.game_picker.icon_by_universe.borrow().get(&g.universe_id).cloned());
        json!({
            "placeId": g.place_id,
            "universeId": g.universe_id,
            "name": if g.name.is_empty() { format!("Place {}", g.place_id) } else { g.name.clone() },
            "iconUrl": icon,
        })
    }

    // RequireVault (throws UserError "Bloxkeep is locked.") and RequireAccount (that, or UserError "Account not found.")
    // are mod.rs's `vault`/`account` helpers; FindAccount is mod.rs's `find_account`.
}
