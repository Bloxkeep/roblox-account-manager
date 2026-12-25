// The app's state as the core builds it and the window draws it: one set of types for both sides (bk-core makes it,
// the window reads its fields), so a name the window reads that the core doesn't make fails to compile.
use serde::{Deserialize, Serialize};
#[cfg(test)]
use serde_json::Value;

use crate::base::{Guid, Stamp};

/// The app's whole state as the window gets it: built by the core (bk-core's state.rs) and handed over as it is; the
/// shot harness sends the same as JSON. MacroLibrary preserves editor-specific fields.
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
    pub custom_theme: LookDto,
    pub saved_themes: Vec<SavedThemeDto>,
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
    pub backup: BackupDto,
    pub discord: Option<DiscordDto>,
    pub phone: PhoneDto,
    pub feeds: FeedsDto,
    pub wikis: WikisDto,
    pub safe_rendering: bool,
    pub update: UpdateDto,
    pub lock_update: Option<LockUpdateDto>,
    pub count_online: bool,
    pub board_name: Option<String>,
    pub community: Option<CommunityDto>,
    pub remote: RemoteDto,
    pub roblox_version: RobloxVersionInfo,
    pub roblox_updates: RobloxUpdatesDto,
    pub whats_new: Option<WhatsNewDto>,
    pub vault_exists: bool,
    pub vaults: VaultsDto,
    pub multi_at_start: bool,
    pub locked: bool,
    pub screen_lock: Option<ScreenLockDto>,
    pub data_path: String,
    pub paths: PathsDto,
    pub roblox_installed: bool,
    pub launching: bool,
    /// How far the launch asked for last has got (app/launch_steps.rs): kept until the next one, so the form can still
    /// say how it ended.
    pub launch_steps: Option<LaunchStepsDto>,
    pub checking: bool,
    pub boot: Option<BootDto>,
    pub multi: MultiDto,
    pub installs: InstallsDto,
    pub monitors: Vec<MonitorDto>,
    pub settings: Option<SettingsDto>,
    pub accounts: Vec<AccountDto>,
    pub macro_runs: Vec<MacroRunDto>,
    pub macro_recording: Option<MacroRecordingDto>,
    /// Each account's macro variables: account id, then name and value.
    pub macro_vars: std::collections::BTreeMap<String, std::collections::BTreeMap<String, f64>>,
    pub macro_sweep: Option<MacroSweepDto>,
    pub macro_can_run: Vec<String>,
    pub panels_shown: Vec<String>,
}

impl State {
    /// The vault's settings, or each at its zero with no vault open (locked): what a page reads them through, as it
    /// read missing fields as zero, "" or off before.
    pub fn set(&self) -> &SettingsDto {
        static NONE: std::sync::LazyLock<SettingsDto> = std::sync::LazyLock::new(SettingsDto::default);
        self.settings.as_ref().unwrap_or(&NONE)
    }
    /// Discord's settings, or each at its zero while they aren't shown (locked).
    pub fn dc(&self) -> &DiscordDto {
        static NONE: std::sync::LazyLock<DiscordDto> = std::sync::LazyLock::new(DiscordDto::default);
        self.discord.as_ref().unwrap_or(&NONE)
    }
}

/// A macro playing (or how it ended) on an account. `step`: the step playing (shown from 1 as the editor counts),
/// `lastStep`: where an ended run was; `section`: the feature playing, none for the main steps; `trial`: Try it's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct MacroRunDto {
    pub macro_id: String,
    pub account_id: String,
    pub status: String,
    pub reason: Option<String>,
    pub step: Option<i32>,
    pub section: Option<String>,
    pub last_step: Option<i32>,
    pub trial: Option<bool>,
    pub loops: Option<i32>,
    pub started_at: Option<Stamp>,
    pub ends_at: Option<Stamp>,
}

impl MacroRunDto {
    /// Still playing: waiting its turn, running or paused.
    pub fn live(&self) -> bool {
        matches!(self.status.as_str(), "waiting" | "running" | "paused")
    }
}

/// A recording under way: on which account, when it starts (a countdown first), how many steps so far.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct MacroRecordingDto {
    pub account_id: String,
    pub starts_at: Option<Stamp>,
    pub steps: i32,
}

/// Macros waiting for their turn go round every `seconds`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacroSweepDto {
    pub seconds: f64,
}

/// A custom theme's look: its colours, fade and blur, and its picture or video (a "user/…" file). What one doesn't
/// say is the first custom look's (a dark blue ground, an amber accent, 45 % fade, no blur).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookDto {
    pub background: String,
    pub accent: String,
    pub fade: i32,
    pub blur: i32,
    pub picture: Option<String>,
    pub video: bool,
}

impl Default for LookDto {
    fn default() -> Self {
        LookDto { background: "#1b2a3a".into(), accent: "#f59e0b".into(), fade: 45, blur: 0, picture: None, video: false }
    }
}

impl LookDto {
    /// One of its two colours by name ("background" or "accent").
    pub fn colour(&self, which: &str) -> &str {
        if which == "accent" { &self.accent } else { &self.background }
    }
    pub fn set_colour(&mut self, which: &str, hex: String) {
        if which == "accent" { self.accent = hex } else { self.background = hex }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedThemeDto {
    pub id: String,
    pub name: String,
    pub look: LookDto,
}

/// Backups: where to, when last, what went wrong, the folders worth suggesting. `cloud`: the folder looks synced to a
/// cloud; `weak_password`: the vault's password is too weak for a copy kept elsewhere.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct BackupDto {
    pub enabled: bool,
    pub folder: Option<String>,
    pub last_backup: Option<Stamp>,
    pub error: Option<String>,
    pub suggested: Vec<FolderDto>,
    pub cloud: bool,
    pub weak_password: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderDto {
    pub path: String,
    pub name: String,
}

/// Discord alerts and summaries, while the vault is open. The webhook stays in the app: only whether there is one and
/// its masked form.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct DiscordDto {
    pub enabled: bool,
    pub presence: bool,
    pub presence_ready: bool,
    pub has_webhook: bool,
    pub webhook_hint: String,
    pub stopped: Option<String>,
    pub username: String,
    pub avatar_url: String,
    pub language: String,
    pub style: String,
    pub hide_names: bool,
    pub summary: DiscordSummaryDto,
    pub board: DiscordBoardDto,
    pub events: Vec<String>,
    pub pings: std::collections::BTreeMap<String, String>,
    pub quiet: DiscordQuietDto,
    pub last_sent: Option<Stamp>,
    pub error: Option<String>,
    pub queued: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct DiscordSummaryDto {
    pub daily: bool,
    pub daily_time: String,
    pub weekly: bool,
    pub weekday: i32,
    pub weekly_time: String,
    pub after_schedule: bool,
    pub days: i32,
    pub parts: Vec<String>,
    pub accounts: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordBoardDto {
    pub enabled: bool,
    pub minutes: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordQuietDto {
    pub enabled: bool,
    pub from: String,
    pub to: String,
}

/// Phone alerts through ntfy: on, its topic, what went wrong last.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhoneDto {
    pub enabled: bool,
    pub topic: String,
    pub error: Option<String>,
}

/// Games' news from Bloxkeep's bot: the games it has news for and what of it is unread.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FeedsDto {
    pub on: bool,
    pub connected: bool,
    pub loaded: bool,
    pub games: Vec<FeedGameDto>,
    pub unread: i32,
    pub fresh: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct FeedGameDto {
    pub id: String,
    pub name: String,
    pub place: Option<i64>,
    pub icon_url: Option<String>,
    pub sources: Vec<FeedSourceDto>,
    pub followed: bool,
    pub unread: i32,
    pub read: i64,
    pub is_new: bool,
    pub alert: FeedAlertDto,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct FeedSourceDto {
    pub id: String,
    pub title: String,
}

/// When a game's news alerts: "off", or a mode with the words it waits for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct FeedAlertDto {
    pub mode: String,
    pub words: Vec<String>,
}

/// The wikis picked, and the pages saved or read lately.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WikisDto {
    pub games: Vec<WikiPickDto>,
    pub saved: Vec<WikiMarkDto>,
    pub recent: Vec<WikiMarkDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct WikiPickDto {
    pub id: String,
    pub name: String,
    pub site: String,
    pub place: i64,
    pub img: Option<String>,
    pub added: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WikiMarkDto {
    pub site: String,
    pub title: String,
    pub game: String,
    pub at: i64,
}

/// Bloxkeep's own updates. `status`: idle, checking, downloading, ready, upToDate or error; `quiet`: a quiet fix on its
/// way that installs by itself; `staged`: found in the packages folder, not downloaded; `checked_at`: as .NET's "o".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDto {
    pub supported: bool,
    pub current: String,
    pub build: String,
    pub status: String,
    pub version: Option<String>,
    pub quiet: bool,
    pub progress: i32,
    pub staged: bool,
    pub error: Option<String>,
    pub auto: bool,
    pub beta: bool,
    pub checked_at: Option<String>,
    /// The update found: its release notes as the package carries them (release-notes.ps1's Markdown: English, then
    /// "**Tiếng Việt**" and Vietnamese; "#### New"/"Improved"/"Fixed" groups of "- **Title**: words"), and its size in bytes.
    pub notes: String,
    pub size: u64,
}

/// An update found before the unlock, which the lock screen gives its place to; `go`: its answer (None: not yet).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LockUpdateDto {
    pub go: Option<bool>,
}

/// What the bot last said Bloxkeep's users play, as it said it (services/DiscordBot/worker/online.js communityOf), and
/// when (unix ms).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CommunityDto {
    pub data: CommunityData,
    pub at: i64,
}

/// What the bot says Bloxkeep's users do now: PCs and accounts running (None from a bot that doesn't say), the games
/// played on several PCs, the radar (a game where several PCs dropped out the same way lately), the themes most PCs
/// are in, the PCs running the most accounts (the board) and where this PC stands on it (`you`, None off it).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CommunityData {
    pub pcs: Option<i64>,
    pub alts: Option<i64>,
    pub games: Vec<CommunityGameDto>,
    pub radar: Vec<RadarDto>,
    pub themes: Vec<CommunityThemeDto>,
    pub board: Vec<BoardDto>,
    pub you: Option<YouDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoardDto {
    pub name: String,
    pub alts: i64,
}

/// This PC's place on the board (None until it is ranked) of how many.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct YouDto {
    pub rank: Option<i64>,
    pub of: i64,
}

/// A game by its universe (`game`), with its name and start place once the bot knows them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct CommunityGameDto {
    pub game: i64,
    pub name: Option<String>,
    pub place: Option<i64>,
    pub pcs: i64,
}

/// `why`: how they dropped out; `minutes`: over how long.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RadarDto {
    pub game: i64,
    pub name: Option<String>,
    pub place: Option<i64>,
    pub why: String,
    pub pcs: i64,
    pub minutes: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CommunityThemeDto {
    pub id: String,
    pub pcs: i64,
}

/// Control from Discord: on, connected, the Discord user linked, a code to link with, and someone asking to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDto {
    pub on: bool,
    pub connected: bool,
    pub linked: Option<bool>,
    pub user: Option<String>,
    pub code: Option<String>,
    pub code_until: Option<i64>,
    pub ask: Option<RemoteAskDto>,
    pub busy: bool,
    pub pc: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteAskDto {
    pub user: String,
    pub replacing: Option<String>,
    pub id: Option<String>,
}

/// Roblox's builds here: the one installed, those seen before, what the watch says of them, and Roblox's windows
/// closed by an update.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RobloxUpdatesDto {
    pub installed: Option<RobloxBuildDto>,
    pub history: Vec<RobloxHistoryDto>,
    pub watch: RobloxWatchDto,
    pub closed: Option<RobloxClosedDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RobloxBuildDto {
    pub version: String,
    pub build: String,
    pub source: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RobloxHistoryDto {
    pub at: Stamp,
    pub version: String,
    pub build: String,
    pub source: String,
    pub first: bool,
    pub check: Option<String>,
    pub worked: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct RobloxWatchDto {
    pub read_at: Option<Stamp>,
    pub version: Option<String>,
    pub updates_first: bool,
    pub check: Option<String>,
    pub worked: bool,
    pub next: Option<RobloxNextDto>,
    pub held: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RobloxNextDto {
    pub version: String,
    pub check: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct RobloxClosedDto {
    pub at: Stamp,
    pub count: i32,
    pub updated_at: Option<Stamp>,
}

/// What's new since the version Bloxkeep was updated from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WhatsNewDto {
    pub from: String,
    pub releases: Vec<ReleaseDto>,
}

/// One release's notes, in English and Vietnamese.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReleaseDto {
    pub version: String,
    pub date: String,
    pub en: Option<Vec<String>>,
    pub vi: Option<Vec<String>>,
    pub highlights: Option<Vec<HighlightDto>>,
    pub new: Option<NotesDto>,
    pub improved: Option<NotesDto>,
    pub fixed: Option<NotesDto>,
    pub removed: Option<NotesDto>,
}

/// A headline feature: an icon, [title, sentences, button] per language, where the button leads, its picture.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HighlightDto {
    pub icon: String,
    pub go: Option<String>,
    pub en: Vec<String>,
    pub vi: Vec<String>,
    pub image: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotesDto {
    pub en: Vec<String>,
    pub vi: Vec<String>,
}

/// The vaults on this PC and the one the lock screen is about. `current`/`name`/`picture`: the one being added or
/// offered; `open`: the one open now (None while locked).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultsDto {
    pub list: Vec<VaultDto>,
    pub current: Option<String>,
    pub name: Option<String>,
    pub picture: Option<String>,
    pub open: Option<String>,
    pub pick: bool,
    pub adding: bool,
    pub ask: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultDto {
    pub id: String,
    pub name: String,
    pub picture: Option<String>,
}

/// Which Roblox clients and launchers are here, and the version of the client the chosen option starts. `others`: other
/// Bloxstrap-style launchers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InstallsDto {
    pub handler: Option<String>,
    pub bloxstrap: bool,
    pub corestrap: bool,
    pub fishstrap: bool,
    pub others: Vec<String>,
    pub roblox: bool,
    pub direct: bool,
    pub store: bool,
    pub client: Option<ClientDto>,
    pub vng: bool,
    pub voidstrap: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClientDto {
    pub version: String,
    pub folder: String,
}

/// A screen: its place in Windows' list, whether it is the main one, its size.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MonitorDto {
    pub index: usize,
    pub primary: bool,
    pub width: i32,
    pub height: i32,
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
    /// Its window is gone and its rejoin waits for Roblox's human check: its menu's "Bot check" shows it.
    pub check_wait: bool,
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

/// A launch's accounts and how far each has got.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct LaunchStepsDto {
    /// Which launch of this run it is.
    pub n: u64,
    /// When it was asked for.
    pub began: Stamp,
    /// The preset's name, when one opened them.
    pub preset: Option<String>,
    /// Stopped by the person before every account had its turn.
    pub stopped: bool,
    /// What the next account waits for, between two accounts.
    pub wait: Option<LaunchWaitDto>,
    pub rows: Vec<LaunchStepDto>,
}

/// Why the next account of a launch isn't opened yet.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct LaunchWaitDto {
    /// The account that waits, and the one opened before it.
    pub id: String,
    pub after: String,
    /// "delay" (the wait set between two accounts: over at `until`, `whole` seconds long), "window" (the window before
    /// it is still opening), "join" (the account before it is still joining its game), "ram" (the windows still loading
    /// leave too little RAM for one more).
    pub why: String,
    pub until: Option<Stamp>,
    pub whole: i32,
}

/// One account's way into its game: when each part was seen done, None while it hasn't.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct LaunchStepDto {
    pub id: String,
    /// The game it was opened for; none for Roblox's home screen.
    pub game: Option<GameDto>,
    /// Its turn came.
    pub from: Option<Stamp>,
    /// Roblox was asked whether it wants a human check of this join first, and the check is behind it.
    pub checked: Option<Stamp>,
    /// How that went: "ask" (being asked), "asked" (it wants one), "auto" (Bloxkeep is solving it), "yours" (it waits for
    /// the person), "solved", "none" (it wants none), "unasked" (it couldn't be asked: Roblox opens as it is).
    pub check: Option<String>,
    /// Roblox took its sign-in.
    pub ticket: Option<Stamp>,
    /// Roblox's client is up.
    pub app: Option<Stamp>,
    /// A server was found.
    pub server: Option<Stamp>,
    /// In the game (its window up, for one opened on the home screen).
    pub done: Option<Stamp>,
    /// Where its server runs: country code and city.
    pub region: Option<(String, String)>,
    /// Why it didn't get in: "start" (Bloxkeep couldn't open it, `text` says why), "closed" (Roblox quit), "noWindow",
    /// "left", "disconnected" (`code`), "signedout", "banned", "stopped".
    pub failed: Option<String>,
    pub failed_at: Option<Stamp>,
    pub code: Option<i32>,
    pub text: Option<String>,
    /// Already in this game, or gone meanwhile: nothing was opened for it.
    pub skipped: bool,
    /// What holds it up: "update" (Roblox is updating), "download" (its build is on its way), "full" (its server's line),
    /// "challenged" (Roblox's human check, in its window).
    pub note: Option<String>,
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
    #[serde(default)]
    pub hop_interval_minutes: i32,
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
    pub roblox_hold_hours: u32,
    pub executor: String,
    pub executor_waits: bool,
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
    pub auto_solve_captcha: bool,
    pub roblox_config: RobloxConfigDto,
    pub recent_games: Vec<SavedGameDto>,
    pub pinned_games: Vec<SavedGameDto>,
    pub saved_servers: Vec<SavedServerDto>,
    pub recent_players: Vec<String>,
    pub follow_joined_player: bool,
    pub presets: Vec<PresetDto>,
    /// The macros in the page's shape. One that can't be read is left out, not the whole state.
    #[serde(deserialize_with = "crate::macro_doc::lenient_list")]
    pub macros: Vec<crate::macro_doc::MacroDoc>,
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
    /// A window opened while Roblox is open could be held back for its update (launching's hold_for_roblox_update): the
    /// client is Roblox's own install or a launcher's. Not on Bloxkeep's builds, the Store edition or Roblox VNG.
    pub may_hold: bool,
    /// On Bloxkeep's own builds, a newer Roblox build came within two days: the old build can be (or is) the one new
    /// windows open on.
    pub hold: Option<BuildHold>,
    /// The executors WEAO lists for Windows, for the pick.
    pub executors: Vec<ExecutorItem>,
    /// The executor picked, as WEAO has it now.
    pub executor: Option<ExecutorStatus>,
}

/// An executor WEAO lists: its name and its logo's address (empty when none was found).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct ExecutorItem {
    pub name: String,
    pub logo: String,
}

/// An executor's state for Roblox's live Windows build, from WEAO (weao.rs).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct ExecutorStatus {
    pub name: String,
    pub logo: String,
    /// Updated for the build new windows move to (Roblox's live one).
    pub updated: bool,
    /// The Roblox build it was last updated for ("0.751.0.7511594"; empty when WEAO's build isn't known here).
    pub for_version: String,
    /// When it was last updated (seconds since 1970).
    pub at: Option<i64>,
    pub sunc: Option<u32>,
    /// WEAO marks it detected.
    pub detected: bool,
    pub free: bool,
}

/// A hold on an old Roblox build (bk-core roblox_hold.rs), as the settings show it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[serde(rename_all = "camelCase")]
pub struct BuildHold {
    pub old_version: String,
    pub new_version: String,
    /// New windows open on the old build now.
    pub on_old: bool,
    /// When new windows move to the new build by themselves (seconds since 1970), while on the old one.
    pub old_until: Option<i64>,
    /// Until when the old build can be picked back (seconds since 1970).
    pub back_until: i64,
    /// New windows move on as soon as this executor is updated for the new build (settings' executor_waits).
    pub waits_for: Option<String>,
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
