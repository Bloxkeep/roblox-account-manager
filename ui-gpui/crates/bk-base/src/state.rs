// The app's state as the core builds it and the window draws it: one set of types for both sides (bk-core makes it,
// the window reads its fields), so a name the window reads that the core doesn't make fails to compile.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::base::{Guid, Stamp};

/// The app's whole state as the window gets it: built by the core (bk-core's state.rs) and handed over as it is; the
/// shot harness sends the same as JSON (camelCase names), read back into it. What is still `Value` is as its part of
/// the core builds it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub language: String,
    pub language_chosen: bool,
    pub system_language: String,
    pub theme: String,
    pub theme_applied: String,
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
    pub roblox_version: RobloxVersionInfo,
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

impl State {
    /// The vault's settings, or each at its zero with no vault open (locked): what a page reads them through, as it
    /// read missing fields as zero, "" or off before.
    pub fn set(&self) -> &SettingsDto {
        static NONE: std::sync::LazyLock<SettingsDto> = std::sync::LazyLock::new(SettingsDto::default);
        self.settings.as_ref().unwrap_or(&NONE)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeysDto {
    pub on: bool,
    pub taken: Vec<String>,
    pub typing: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenLockDto {
    pub minutes: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PathsDto {
    pub vault: Option<String>,
    pub log: String,
    pub app: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BootDto {
    pub stage: String,
    pub percent: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct MultiDto {
    pub enabled: bool,
    pub armed: bool,
    pub windowed: bool,
    pub tile: bool,
    pub tray_autostart: bool,
}

/// One account as the interface draws it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct AccountDto {
    pub id: String,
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
    pub state: String,
    pub presence: Option<PresenceDto>,
    pub session: Option<SessionDto>,
    pub rejoin: Option<RejoinDto>,
    /// What it is really called while the window hides names (Settings › Appearance): the window masks the fields
    /// above and keeps these, never drawn. The core never fills it; never sent.
    #[serde(skip)]
    pub real: Option<Box<RealNames>>,
    /// A Roblox window Bloxkeep didn't open, shown among the accounts' windows: its window's id. Made by the window
    /// only; never sent.
    #[serde(skip)]
    pub foreign: Option<String>,
}

impl AccountDto {
    /// Its window's connection ("ingame", "menu", "disconnected"…), "" with no window.
    pub fn conn(&self) -> &str {
        self.session.as_ref().map_or("", |s| s.connection.as_str())
    }
    /// The game its window is in (`SessionDto::game`), while one is open in a known game.
    pub fn game(&self) -> Option<&GameDto> {
        self.session.as_ref().and_then(|s| s.game.as_ref())
    }
    /// What Roblox says it is doing ("ingame", "online", "offline"…), "" before Roblox was asked.
    pub fn presence_type(&self) -> &str {
        self.presence.as_ref().map_or("", |p| p.r#type.as_str())
    }
    /// When its window opened (unix seconds), while one is open; None for a window nobody dated (one Bloxkeep didn't
    /// open, made by the window, or a state read from JSON without it), as the field missing read before.
    pub fn since(&self) -> Option<i64> {
        self.session.as_ref().map(|s| s.since.unix_secs()).filter(|t| *t > 0)
    }
    /// Its window's process, while one is open.
    pub fn pid(&self) -> Option<i64> {
        self.session.as_ref().map(|s| s.pid as i64).filter(|p| *p > 0)
    }
}

/// A game a window is in or a rejoin goes to. `start_place_id`: the game's start place, where a join with no server goes
/// in (a game's other places may take only its own teleports); `name` "" until Roblox named it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct GameDto {
    pub place_id: i64,
    pub start_place_id: i64,
    pub name: String,
    pub icon_url: Option<String>,
}

/// What Roblox says an account is doing. `type`: "offline", "online", "ingame", "studio", "invisible" or "unknown";
/// `place_id`: the game's start place (its name and icon), `join_place_id`: the place its server belongs to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct PresenceDto {
    pub r#type: String,
    pub game: Option<String>,
    pub place_id: Option<i64>,
    pub job_id: Option<String>,
    pub join_place_id: Option<i64>,
    pub icon_url: Option<String>,
    pub last_online: Option<Stamp>,
}

/// What Bloxkeep does next with a window, for its card: rejoin at a time (dropped), wait for the other device to leave,
/// or ask Roblox's status (a teleport taking too long).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NextDto {
    Rejoin { at: Stamp },
    WaitDevice,
    Checking,
}

/// An account's own names, kept aside while the window shows it by its first letter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RealNames {
    pub label: String,
    pub username: String,
    pub display_name: String,
    pub alias: String,
}

/// The window an account has open.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct SessionDto {
    pub pid: i32,
    pub since: Stamp,
    pub game: Option<GameDto>,
    pub connection: String,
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
    pub next: Option<NextDto>,
}

/// A rejoin waiting its turn or under way.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RejoinDto {
    pub at: Stamp,
    pub restart: bool,
    pub game: Option<GameDto>,
    /// The Roblox id of the player the rejoin follows (0: none): the app opens that account's live feed for it.
    pub follow: i64,
}

/// The vault's settings as the interface draws them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
    pub cores: CoresDto,
    pub anti_afk: bool,
    pub anti_afk_minutes: i32,
    pub anti_afk_key: String,
    pub roblox_config: RobloxConfigDto,
    pub recent_games: Vec<SavedGameDto>,
    pub pinned_games: Vec<SavedGameDto>,
    pub saved_servers: Vec<SavedServerDto>,
    pub recent_players: Vec<String>,
    pub follow_joined_player: bool,
    pub presets: Vec<PresetDto>,
    pub macros: Vec<Value>,
    pub launch_order: Vec<Guid>,
}

/// This PC's processor: whether it mixes fast and efficient cores, how many efficient ones, how many threads.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CoresDto {
    pub hybrid: bool,
    pub efficient: i32,
    pub logical: i32,
}

/// A game played lately or pinned. `name` is "Place <id>" until Roblox named it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct SavedGameDto {
    pub place_id: i64,
    pub universe_id: i64,
    pub name: String,
    pub icon_url: Option<String>,
}

/// A private server kept by its link or its code.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct SavedServerDto {
    pub id: String,
    pub name: String,
    pub place_id: i64,
    pub universe_id: i64,
    pub game_name: String,
    pub link: String,
    pub code: String,
    pub icon_url: Option<String>,
}

/// A preset as the window draws it. `discord`: its webhook masked (the link stays in the app); `running`: its windows
/// open now; `next_run`: when its schedule starts it next. Ids as text, as the window keeps them (and a shot's made-up
/// ones are not Guids).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct PresetDto {
    pub id: String,
    pub name: String,
    pub account_ids: Vec<String>,
    pub place_input: String,
    pub game_name: String,
    pub server: String,
    pub job_id: String,
    pub follow_player: String,
    pub delay_seconds: Option<i32>,
    pub schedule: Option<ScheduleDto>,
    pub next_run: Option<Stamp>,
    pub icon_url: Option<String>,
    pub last_run: Option<Stamp>,
    pub anti_afk: Option<bool>,
    pub auto_rejoin: Option<bool>,
    pub rejoin_with: String,
    pub profile: String,
    pub restart_hours: i32,
    pub arrange: Option<bool>,
    pub on_join: String,
    pub macro_id: Option<String>,
    pub discord: Option<String>,
    pub running: usize,
}

/// A preset's schedule. `days`: weekdays it repeats on (0 = Sunday), empty for a one-off on `date` ("yyyy-MM-dd");
/// `stop`: "never", "after" (`stop_hours`) or "at" (`stop_time`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleDto {
    pub enabled: bool,
    pub time: String,
    pub days: Vec<i32>,
    pub date: String,
    pub stop: String,
    pub stop_hours: f64,
    pub stop_time: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RobloxConfigDto {
    pub mode: String,
    pub graphics: i32,
    pub fps: i32,
    pub volume: i32,
}


/// `up_to_date`: None until both versions are known. `store`: Roblox from the Microsoft Store is chosen: the Store
/// installs its updates, not Roblox itself. `updater`: the launcher that can update this copy of Roblox now (its name),
/// when there is one. `old_windows`: windows still on a build older than Roblox's newest. `reopens`: of all the windows
/// open, those "Close, update, reopen" would open again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct RobloxVersionInfo {
    pub installed: Option<String>,
    pub latest: Option<String>,
    pub up_to_date: Option<bool>,
    pub direct: bool,
    pub store: bool,
    pub updater: Option<String>,
    pub updating: bool,
    pub old_windows: i32,
    pub reopens: i32,
    /// Windows open on Bloxkeep's own builds (roblox_builds): Bloxkeep updates them, nothing has to close.
    pub own: bool,
    /// The build on its way, and how far: ("0.751.0.…", 0-100).
    pub downloading: Option<(String, u64)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The state the core hands over, written as JSON (pipe and shot modes) and read back, is the same state.
    #[test]
    fn json_round_trip_keeps_the_state() {
        let state = State {
            language: "vi".into(),
            theme: "sunset".into(),
            hide_names: true,
            skip_confirm: vec!["multi".into()],
            last_sign_in_check: Some(Stamp::from_unix_secs(1_700_000_000)),
            multi: MultiDto { enabled: true, windowed: true, ..Default::default() },
            roblox_version: RobloxVersionInfo { installed: Some("0.700.0".into()), up_to_date: Some(false), downloading: Some(("0.701.0".into(), 40)), ..Default::default() },
            settings: Some(SettingsDto { sort: "status".into(), window_width: 800, launch_order: vec![Guid::nil()], presets: vec![PresetDto { name: "p".into(), ..Default::default() }], ..Default::default() }),
            accounts: vec![AccountDto {
                id: "a1".into(),
                user_id: 42,
                label: "One".into(),
                cookie_valid: Some(true),
                state: "running".into(),
                presence: Some(PresenceDto { r#type: "ingame".into(), place_id: Some(7), ..Default::default() }),
                session: Some(SessionDto { pid: 1234, since: Stamp::from_unix_secs(1_700_000_100), game: Some(GameDto { name: "G".into(), ..Default::default() }), connection: "ingame".into(), job_id: Some("j".into()), next: Some(NextDto::Rejoin { at: Stamp::from_unix_secs(1_700_000_300) }), ..Default::default() }),
                rejoin: Some(RejoinDto { at: Stamp::from_unix_secs(1_700_000_200), follow: 9, ..Default::default() }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let text = serde_json::to_string(&state).unwrap();
        let back: State = serde_json::from_str(&text).unwrap();
        assert_eq!(back, state);
        // (camelCase names, as the window's JSON reads always had them.)
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v.pointer("/accounts/0/session/pid"), Some(&json!(1234)));
        assert_eq!(v.pointer("/settings/windowWidth"), Some(&json!(800)));
        assert_eq!(v.pointer("/robloxVersion/upToDate"), Some(&json!(false)));
        assert_eq!(v.pointer("/accounts/0/session/next/kind"), Some(&json!("rejoin")));
        assert_eq!(v.pointer("/accounts/0/presence/type"), Some(&json!("ingame")));
    }

    /// Fields a shot's JSON leaves out read as their zero, and the window's own fields are never written.
    #[test]
    fn missing_fields_read_as_zero() {
        let state: State = serde_json::from_value(json!({ "accounts": [{ "id": "a", "session": { "pid": 5 } }] })).unwrap();
        let a = &state.accounts[0];
        assert_eq!(a.pid(), Some(5));
        assert_eq!(a.since(), None);
        assert_eq!(a.conn(), "");
        assert!(state.settings.is_none());
        assert_eq!(state.set().window_width, 0);
        assert!(state.set().presets.is_empty());
        let shown = AccountDto { foreign: Some("1".into()), real: Some(Box::default()), ..Default::default() };
        let v = serde_json::to_value(&shown).unwrap();
        assert!(v.get("foreign").is_none() && v.get("real").is_none());
    }
}
