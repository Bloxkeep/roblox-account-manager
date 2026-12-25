// AppController.cs: everything behind the interface. The interface sends {id, cmd, args}; each command gets a
// {type:"reply"} and state changes are pushed as events. Cookies and passwords reach the interface only when the user
// reveals one.
//
// `UserError` (an error whose message is shown to the user as-is) is `base::Fail::User` here.
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::hash::{Hash, Hasher};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use indexmap::IndexMap;
use serde_json::Value;

use super::App;
use bk_base::cmd::Cmd;
use bk_base::reply::{self, CommandReply};
use super::accounts::BootProgress;
use crate::core::base::{Cancel, Fail, Guid, Res, Stamp};
use crate::core::game_target::GameTarget;
use crate::core::gpui_host::Message;
use crate::core::models::{Account, stamp_min};
use crate::core::roblox_api::{GameInfo, HTTP_REQUEST_EXCEPTION, JSON_EXCEPTION, Presence, TASK_CANCELED_EXCEPTION, fail_type_name, is_fail_kind, realm};
use crate::core::roblox_log_watcher::RobloxLogWatcher;
use crate::core::roblox_usage::RobloxUsage;
use crate::core::vault::{self, Vault};
use crate::core::{l, log, multi_instance, prefs, rt};

/// A future the interface hands the controller (the window's own work, awaited on the core's thread).
pub type LocalFuture = Pin<Box<dyn Future<Output = ()>>>;

/// `rejoin`: started by auto-rejoin rather than by the person. `preset_id`: the preset that opened the client; kept
/// through rejoins and restarts. Compared by reference where the C# does (ReferenceEqualityComparer): hold it in an
/// `Rc` and key sets with `LaunchRef`.
#[derive(Debug)]
pub struct PendingLaunch {
    pub(crate) launch_route: Option<super::presence::Route>,
    pub account_id: Guid,
    pub before: HashSet<i32>,
    /// Settable: moved back with the clock (see TrackProcesses).
    pub started_at: Cell<Stamp>,
    pub target: Option<GameTarget>,
    pub rejoin: bool,
    pub preset_id: Option<Guid>,
    /// The tracker id in its launch link, also on its client's command line (see ClaimWindows).
    pub tracker: Option<String>,
    /// The rejoin's earlier tries that opened no window (see `RejoinRequest::open_retries`).
    pub open_retries: i32,
    /// The frame rate limit Bloxkeep gave it as it opened; 0: none. Its card says so.
    pub fps_limit: i32,
    /// Opened by Bloxkeep on Roblox's home screen: every game in it is the person's pick, and a drop goes back to the one
    /// it was in. Not a window adopted from outside Bloxkeep, whose server may be a private one (audit R9).
    pub home_screen: bool,
    /// Roblox's notification-area copies left running as it started, because other Roblox windows were open
    /// (roblox_processes::tray_copy_may_end): its client hands its start to one of them, whose window is then this
    /// launch's although it ran before it.
    pub tray_copies: Vec<i32>,
    /// Its client's log said it handed the start to a tray copy (said once; its window is waited for).
    pub handed_to_tray: Cell<bool>,
    /// The CDP debug port for in-window auto-solve (0: not set). Stored when the PID is discovered,
    /// then moved to `roblox_site::DEBUG_PORTS`.
    pub debug_port: Cell<u16>,
}

impl PendingLaunch {
    pub fn new(account_id: Guid, before: HashSet<i32>, started_at: Stamp, target: Option<GameTarget>, rejoin: bool, preset_id: Option<Guid>) -> PendingLaunch {
        PendingLaunch {
            launch_route: None,
            account_id,
            before,
            started_at: Cell::new(started_at),
            target,
            rejoin,
            preset_id,
            tracker: None,
            open_retries: 0,
            fps_limit: 0,
            home_screen: false,
            tray_copies: Vec::new(),
            handed_to_tray: Cell::new(false),
            debug_port: Cell::new(0),
        }
    }
}

/// A launch compared by reference (C#'s ReferenceEqualityComparer.Instance), for the sets and maps keyed by one.
#[derive(Clone, Debug)]
pub struct LaunchRef(pub Rc<PendingLaunch>);

impl PartialEq for LaunchRef {
    fn eq(&self, other: &LaunchRef) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for LaunchRef {}
impl Hash for LaunchRef {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (Rc::as_ptr(&self.0) as usize).hash(state);
    }
}

/// `network_retries`: attempts that failed only because there was no connection. `restart`: its preset's planned
/// restart, not a drop: it goes ahead whatever auto-rejoin says.
#[derive(Clone, Debug, PartialEq)]
pub struct RejoinRequest {
    pub account_id: Guid,
    pub target: GameTarget,
    pub due: Stamp,
    pub network_retries: i32,
    pub preset_id: Option<Guid>,
    pub restart: bool,
    /// Tries that opened no window: Roblox wouldn't start (its updater swapping the build folder) or quit before
    /// its window came. One that wouldn't start is tried again up to `MAX_OPEN_RETRIES` times; one that quit, for as
    /// long as auto-rejoin is on (`retry_open`), said once after `MAX_OPEN_RETRIES`.
    pub open_retries: i32,
}

impl RejoinRequest {
    pub fn new(account_id: Guid, target: GameTarget, due: Stamp) -> RejoinRequest {
        RejoinRequest { account_id, target, due, network_retries: 0, preset_id: None, restart: false, open_retries: 0 }
    }
}

pub const HAND_OVER_WINDOW: Duration = Duration::from_secs(60);
pub const PENDING_TIMEOUT: Duration = Duration::from_secs(120);
pub const PRESENCE_INTERVAL: Duration = Duration::from_secs(30);
pub const BACKGROUND_PRESENCE_INTERVAL: Duration = Duration::from_secs(4 * 60);
pub const REJOIN_DELAY: Duration = Duration::from_secs(10);
pub const DISCONNECT_GRACE: Duration = Duration::from_secs(2 * 60);
pub const RESUME_GRACE: Duration = Duration::from_secs(60);
pub const NETWORK_RETRY_DELAY: Duration = Duration::from_secs(30);
pub const MAX_RETRY_DELAY: Duration = Duration::from_secs(5 * 60);
pub const MAX_NETWORK_RETRIES: i32 = 20;
/// A refused launch ticket the sign-in check didn't confirm as a sign-out: tried again this many times, then said.
pub const MAX_TICKET_RETRIES: i32 = 3;
/// A rejoin that opened no window: tried again this many times (30 s, 1 min, 1.5 min on), then said.
pub const MAX_OPEN_RETRIES: i32 = 3;

/// Said for a refused launch ticket when the account is still signed in.
pub fn refused_text() -> String {
    l::t("Roblox refused to open the game for this account. Try again in a moment.")
}

/// One small GitHub API request an hour, well within its 60 an hour for anonymous callers (several PCs per IP too).
pub const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(60 * 60);
pub const ROBLOX_VERSION_INTERVAL: Duration = Duration::from_secs(30 * 60);
pub const MEMORY_WARNING_INTERVAL: Duration = Duration::from_secs(5 * 60);
// Scanning launcher folders and the client's file version is slow; also re-read on a launch option change or vault open.
pub const INSTALL_CACHE_LIFETIME: Duration = Duration::from_secs(3 * 60);
pub const REGISTRY_CACHE_LIFETIME: Duration = Duration::from_secs(30);
pub const SAVE_DELAY: Duration = Duration::from_secs(3);
pub const BACKGROUND_SWEEP: Duration = Duration::from_secs(15);
pub const MEMORY_WARNING_LOAD: i32 = 92;
/// RAM use the low-RAM warning has to fall under before it may come again (a PC that sits at 92–98 % with one window
/// was told every five minutes for hours).
pub const MEMORY_WARNING_REARM: i32 = 85;
pub const DEFAULT_CLIENT_MB: i64 = 900;
/// A Roblox client's in-game share of Windows' commit limit when none runs to measure: 2.1–2.4 GB on 0.743,
/// 3.05–3.16 GB on 0.744 (the three biggest in Windows' low-virtual-memory event of 2026-10-22).
pub const DEFAULT_CLIENT_COMMIT_MB: i64 = 3072;
/// Below this much of the commit limit left, programs start failing; Windows itself warns at about this point.
pub const COMMIT_MARGIN_MB: i64 = 1024;
pub const MB: i64 = 1024 * 1024;
// PORT: `Json` (JsonSerializerDefaults.Web: camelCase names) is the shape every reply and event is built in here with
// json!; the names are written camelCase by hand.

/// A launch whose clients have all quit (failed sign-in, closed by the person) stops waiting after this.
pub const PENDING_GONE_GRACE: Duration = Duration::from_secs(5);
pub const TRAY_SWEEP: Duration = Duration::from_secs(15);
/// A log stuck in "joining" (a join or teleport that never finished) stops being trusted after this.
pub const JOINING_TIMEOUT: Duration = Duration::from_secs(2 * 60);
/// A client that started its game and got no server in this time isn't getting one (server ended, full, or
/// join failed). 2026-10-17 (0.743): five clients sat on "This experience has ended, or the server became unavailable…"
/// for three minutes with no "Joining game" line.
pub const GET_IN_TIMEOUT: Duration = Duration::from_secs(60);
/// A teleport that hasn't reached its next server this long after it started is no longer taken as one under way:
/// Roblox's status for the account is asked again (rejoin.rs's stuck_in_game). A teleport takes seconds; one that ends
/// in Roblox's "Disconnected" box (Error Code 256, "Lost connection due to an unknown error") logs no arrival and often
/// no disconnect either, and the window read as teleporting for good: nothing looked at it again. A real teleport
/// reaches its next server in about a second (a user's 0.748 logs: doTeleport to the new serverId in 0.5 s and 2 s),
/// so 45 s leaves a slow one plenty.
pub const TELEPORT_GIVE_UP: Duration = Duration::from_secs(45);
/// …and past this long it is a failed one whatever Roblox's status says (an account whose status is hidden): rejoined.
pub const TELEPORT_DEAD: Duration = Duration::from_secs(3 * 60);
/// How long past its time a rejoin kept with the vault is still done after an unlock (see OnUnlocked).
pub const WAITING_REJOIN_KEPT: Duration = Duration::from_secs(10 * 60);
pub const MAX_ASLEEP_EVENTS: usize = 30;

/// The only commands allowed while the screen is locked; the rest would show or change what is behind it.
pub const SCREEN_LOCK_COMMANDS: &[&str] = &["getState", "keepView", "pageBusy", "pageShown", "monitorArea", "setLanguage", "unlock", "lock"];

/// The instance fields AppController.cs declares.
pub struct ControllerState {
    // PORT: `_owner` (the WinForms Form) is the main window's handle here: dialogs are owned by it.
    pub owner: Cell<isize>,
    /// Where replies and events go (the interface): `_post`.
    pub post: RefCell<Option<Rc<dyn Fn(Message)>>>,
    // PORT: `_procTimer` (a WinForms timer, 1500 ms, 5000 ms in the background) is the loop `start` spawns; this is
    // its interval.
    pub proc_interval_ms: Cell<u64>,
    pub running: RefCell<IndexMap<Guid, (i32, Rc<PendingLaunch>)>>,
    pub pending: RefCell<Vec<Rc<PendingLaunch>>>,
    pub pending_seen_alive: RefCell<HashMap<LaunchRef, Stamp>>,
    /// The client last seen starting for a launch (a Roblox begun since it, no window yet): should it quit before its
    /// window, what it left behind (a crash report, Windows' error record) is looked up by this id.
    pub pending_seen_pid: RefCell<HashMap<LaunchRef, i32>>,
    /// Launches the person closed while still opening: their client is closed as soon as it is claimed.
    pub close_when_claimed: RefCell<HashSet<LaunchRef>>,
    /// Clients that left a game by ending (X button, crash): the windowless tray copy Roblox then starts as
    /// their child is ended if it appears within `TRAY_SWEEP`.
    pub tray_sweep: RefCell<HashMap<i32, Stamp>>,
    pub avatar_urls: RefCell<HashMap<i64, String>>,
    /// The ids whose face Roblox gave this run; the rest of `avatar_urls` are the addresses this PC kept from before,
    /// shown until Roblox answers.
    pub avatar_fresh: RefCell<HashSet<i64>>,
    pub games: RefCell<HashMap<i64, Option<GameInfo>>>,
    pub game_fetched_at: RefCell<HashMap<i64, Stamp>>,
    pub presence: RefCell<HashMap<i64, Presence>>,
    /// Accounts whose last presence came from their own cookie (or showed them in a game): trustworthy.
    pub presence_reliable: RefCell<HashSet<i64>>,
    pub logs: RefCell<RobloxLogWatcher>,
    /// The Roblox settings file holds values Bloxkeep wrote; the person's own come back when Roblox is closed.
    pub roblox_settings_pending: Cell<bool>,
    /// Light AFK's Fast Flags are in a client's file (or were, when Bloxkeep closed before putting it back).
    pub roblox_flags_pending: Cell<bool>,
    pub roblox_settings_written_at: Cell<Stamp>,
    pub nudging: Cell<bool>,
    pub rejoin_queue: RefCell<Vec<RejoinRequest>>,
    /// Rejoins of each account since its client last stayed in a game a while (see KeepsDropping).
    pub rejoins_in_a_row: RefCell<HashMap<Guid, i32>>,
    pub offline_strikes: RefCell<HashMap<Guid, i32>>,
    pub vault: RefCell<Option<Arc<Vault>>>,
    /// The vault `vault_token` last saw and its number: the Weak keeps its memory from being reused by the next vault
    /// (an address alone came back the same after a lock and unlock), while its contents go with the last strong one.
    pub last_vault: RefCell<(std::sync::Weak<Vault>, usize)>,
    pub launch_cts: RefCell<Option<Cancel>>,
    pub rejoin_cts: RefCell<Option<Cancel>>,
    /// While a multi-account launch waits between two: the accounts still to open (rejoins of the others go
    /// meanwhile, see RunDueRejoin). None while it opens one or when none is going.
    pub launch_waiting: RefCell<Option<HashSet<Guid>>>,
    /// A launch whose windows are tiled as each joins its game: its start and the accounts it opens, each holding its
    /// tile from the first (see `tile_when_open`).
    pub tile_plan: RefCell<Option<(Stamp, Vec<Guid>)>>,
    pub boot_status_done: Cell<bool>,
    pub boot_avatars_done: Cell<bool>,
    pub boot: RefCell<Option<BootProgress>>,
    pub checking: Cell<bool>,
    pub last_armed: Cell<bool>,
    pub presence_busy: Cell<bool>,
    pub presence_loaded: Cell<bool>,
    pub rejoining: Cell<bool>,
    pub trim_refused_shown: Cell<bool>,
    pub disposed: Cell<bool>,
    pub next_presence: Cell<Stamp>,
    pub last_full_presence: Cell<Stamp>,
    pub last_memory_warning: Cell<Stamp>,
    /// Roblox windows open at the last low-RAM warning; 0 once RAM fell back (memory.rs: told again only then, or with
    /// more windows).
    pub memory_warned_windows: Cell<usize>,
    /// Auto clean RAM's last run, either kind (memory.rs).
    pub last_auto_clean: Cell<Stamp>,
    /// When the timed auto clean started counting (the first look with it on).
    pub auto_clean_since: Cell<Stamp>,
    pub installs_read_at: Cell<Stamp>,
    pub sweep_background_until: Cell<Stamp>,
    pub resumed_at: Cell<Stamp>,
    pub last_session_start: Cell<Stamp>,
    pub last_tick: Cell<Stamp>,
    pub last_metrics: RefCell<Option<bk_base::events::Metrics>>,
    pub last_state: RefCell<Option<Arc<super::state::State>>>,
    pub page_view: RefCell<Option<String>>,
    pub roblox_usage: RefCell<RobloxUsage>,
    pub roblox_updating: Cell<bool>,
    pub registry: Cell<Option<(bool, bool)>>,
    pub registry_read_at: Cell<Stamp>,
    pub background: Cell<bool>,
    /// Set when the browser was recreated while the app kept running; the next page restores its view.
    pub resuming_page: Cell<bool>,
    /// The page drew its first screen after loading (the window drops the picture it showed meanwhile).
    pub page_shown: RefCell<Option<Rc<dyn Fn() -> LocalFuture>>>,
    /// Recreates the interface drawing on the CPU (true) or the graphics card (false).
    pub set_safe_rendering: RefCell<Option<Rc<dyn Fn(bool) -> LocalFuture>>>,
    pub appearance_changed: RefCell<Option<Rc<dyn Fn()>>>,
    /// A page is there to receive state. False after the window released its browser in the background (building
    /// state for nobody is the costly part of a day in the tray); the next page asks with getState.
    pub page_attached: Cell<bool>,
    /// Set while the window suspends the page in the background: no state is built or sent (that would wake it), and
    /// events wait, the latest few, with every reply. Woken, it gets those, one fresh state and the memory figures.
    pub page_asleep: Cell<bool>,
    pub asleep_events: RefCell<Vec<Message>>,
    /// What the bar of a launch says now, and since when: what a Stop was waiting on (cancel_launch).
    pub last_progress: RefCell<Option<(String, std::time::Instant)>>,
}

impl Default for ControllerState {
    fn default() -> ControllerState {
        let min = stamp_min();
        ControllerState {
            owner: Cell::new(0),
            post: RefCell::new(None),
            proc_interval_ms: Cell::new(1500),
            running: RefCell::new(IndexMap::new()),
            pending: RefCell::new(Vec::new()),
            pending_seen_alive: RefCell::new(HashMap::new()),
            pending_seen_pid: RefCell::new(HashMap::new()),
            close_when_claimed: RefCell::new(HashSet::new()),
            tray_sweep: RefCell::new(HashMap::new()),
            avatar_urls: RefCell::new(HashMap::new()),
            avatar_fresh: RefCell::new(HashSet::new()),
            games: RefCell::new(HashMap::new()),
            game_fetched_at: RefCell::new(HashMap::new()),
            presence: RefCell::new(HashMap::new()),
            presence_reliable: RefCell::new(HashSet::new()),
            logs: RefCell::new(RobloxLogWatcher::new()),
            roblox_settings_pending: Cell::new(crate::core::roblox_game_settings::has_baseline()),
            roblox_flags_pending: Cell::new(crate::core::roblox_flags::pending()),
            roblox_settings_written_at: Cell::new(min),
            nudging: Cell::new(false),
            rejoin_queue: RefCell::new(Vec::new()),
            rejoins_in_a_row: RefCell::new(HashMap::new()),
            offline_strikes: RefCell::new(HashMap::new()),
            vault: RefCell::new(None),
            last_vault: RefCell::new((std::sync::Weak::new(), 0)),
            launch_cts: RefCell::new(None),
            rejoin_cts: RefCell::new(None),
            launch_waiting: RefCell::new(None),
            tile_plan: RefCell::new(None),
            boot_status_done: Cell::new(false),
            boot_avatars_done: Cell::new(false),
            boot: RefCell::new(None),
            checking: Cell::new(false),
            last_armed: Cell::new(false),
            presence_busy: Cell::new(false),
            presence_loaded: Cell::new(false),
            rejoining: Cell::new(false),
            trim_refused_shown: Cell::new(false),
            disposed: Cell::new(false),
            next_presence: Cell::new(min),
            last_full_presence: Cell::new(min),
            last_memory_warning: Cell::new(min),
            memory_warned_windows: Cell::new(0),
            last_auto_clean: Cell::new(min),
            auto_clean_since: Cell::new(min),
            installs_read_at: Cell::new(min),
            sweep_background_until: Cell::new(min),
            resumed_at: Cell::new(min),
            last_session_start: Cell::new(min),
            last_tick: Cell::new(min),
            last_metrics: RefCell::new(None),
            last_state: RefCell::new(None),
            page_view: RefCell::new(None),
            roblox_usage: RefCell::new(RobloxUsage::new()),
            roblox_updating: Cell::new(false),
            registry: Cell::new(None),
            registry_read_at: Cell::new(min),
            background: Cell::new(false),
            resuming_page: Cell::new(false),
            page_shown: RefCell::new(None),
            set_safe_rendering: RefCell::new(None),
            appearance_changed: RefCell::new(None),
            page_attached: Cell::new(false),
            page_asleep: Cell::new(false),
            asleep_events: RefCell::new(Vec::new()),
            last_progress: RefCell::new(None),
        }
    }
}

// ───────────────────────────── replies ─────────────────────────────

/// What a command's method hands back, as the interface's `result` (C#'s `object?`): every method of the command table
/// returns one of these, sync or awaited.
pub trait Reply {
    fn into_reply(self) -> Res<CommandReply>;
}

impl Reply for Value {
    fn into_reply(self) -> Res<CommandReply> {
        Ok(match self {
            Value::Null => CommandReply::Empty,
            Value::Bool(v) => CommandReply::Flag(v),
            Value::Number(v) => CommandReply::Number(v),
            Value::String(v) => CommandReply::Text(v),
            other => CommandReply::Json(other),
        })
    }
}
impl Reply for () {
    fn into_reply(self) -> Res<CommandReply> {
        Ok(CommandReply::Empty)
    }
}
impl<T: Reply> Reply for Option<T> {
    fn into_reply(self) -> Res<CommandReply> {
        match self {
            Some(v) => v.into_reply(),
            None => Ok(CommandReply::Empty),
        }
    }
}
impl<T: Reply> Reply for Res<T> {
    fn into_reply(self) -> Res<CommandReply> {
        self.and_then(Reply::into_reply)
    }
}

macro_rules! native_replies {
    ($($ty:ty),*) => {$(
        impl Reply for $ty {
            fn into_reply(self) -> Res<CommandReply> { Ok(self.into()) }
        }
    )*}
}
native_replies!(bool, String, Guid,
    reply::PlayStats,
    reply::RecapData,
    reply::ReplayData,
    reply::GameCodes,
    reply::GameDetails,
    reply::ServerPage,
    reply::RegionsFound,
    reply::FriendServers,
    reply::PrivateServers,
    reply::OwnedServers,
    reply::ImportPicked,
    reply::ImportPreview,
    reply::ImportApplied,
    reply::BrowserAdded,
    reply::QuickLoginShown,
    reply::QuickLoginState,
    reply::LoginState,
    reply::TotpNow,
    reply::CopyResult,
    reply::MacroQueued,
    reply::MacroPicture,
    reply::GamePick,
    reply::MacroTrial,
    reply::MacroTemplates,
    reply::MacroExport,
    reply::CommunityInfo,


    reply::ActivityPage,
    bk_base::history::PlayHistory,

    bk_base::state::SavedServerDto,
    bk_base::macro_doc::MacroDoc,
    reply::ConsoleSnapshot,
    reply::FeedbackPreview,
    reply::ModRestore,
    reply::ModFile,
    reply::ScreenTime,
    reply::FriendAction,
    reply::GameAccess,
    reply::ServerFacts,
    reply::GameLists,
    reply::ServerCode,
    reply::TodayStrips,
    reply::GameIcons,

    reply::LaunchResult,
    reply::AddResult,
    reply::PlayerFound,
    reply::AccountsChecked,
    reply::PresenceSkipped,
    reply::ThemeExported,
    reply::RobloxSession,
    Vec<reply::GameRow>,
    Vec<reply::SocialLink>,
    Vec<bk_base::events::FeedCard>,
    Vec<bk_base::state::ReleaseDto>,
    Vec<reply::RecapMonth>);
impl Reply for &str {
    fn into_reply(self) -> Res<CommandReply> { Ok(CommandReply::Text(self.to_owned())) }
}
macro_rules! integers {
    ($($ty:ty),*) => {$(
        impl Reply for $ty {
            fn into_reply(self) -> Res<CommandReply> { Ok(CommandReply::Number(self.into())) }
        }
    )*}
}
integers!(i32, i64, u32, u64, usize);
impl Reply for f64 {
    fn into_reply(self) -> Res<CommandReply> {
        Ok(serde_json::Number::from_f64(self).map_or(CommandReply::Empty, CommandReply::Number))
    }
}

pub fn done(value: impl Reply) -> Res<CommandReply> { value.into_reply() }

// ───────────────────────────── arguments ─────────────────────────────

/// JsonValueKind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JsonKind {
    Object,
    Array,
    String,
    Number,
    True,
    False,
    Null,
}

pub fn kind_of(v: &Value) -> JsonKind {
    match v {
        Value::Object(_) => JsonKind::Object,
        Value::Array(_) => JsonKind::Array,
        Value::String(_) => JsonKind::String,
        Value::Number(_) => JsonKind::Number,
        Value::Bool(true) => JsonKind::True,
        Value::Bool(false) => JsonKind::False,
        Value::Null => JsonKind::Null,
    }
}

pub fn has(a: &Value, name: &str, kind: JsonKind) -> bool {
    a.as_object().and_then(|o| o.get(name)).is_some_and(|v| kind_of(v) == kind)
}

/// Str: the string, or "" when it isn't one.
pub fn str_of(a: &Value, name: &str) -> String {
    if has(a, name, JsonKind::String) { a[name].as_str().unwrap_or("").to_string() } else { String::new() }
}

pub fn opt_str(a: &Value, name: &str) -> Option<String> {
    if has(a, name, JsonKind::String) { a[name].as_str().map(str::to_string) } else { None }
}

/// Bool: true only for a JSON true.
pub fn bool_of(a: &Value, name: &str) -> bool {
    has(a, name, JsonKind::True)
}

pub fn opt_bool(a: &Value, name: &str) -> Option<bool> {
    if has(a, name, JsonKind::True) {
        Some(true)
    } else if has(a, name, JsonKind::False) {
        Some(false)
    } else {
        None
    }
}

/// Long: a whole number that fits an Int64, else 0 (TryGetInt64: 1.5 is not one).
pub fn long_of(a: &Value, name: &str) -> i64 {
    if has(a, name, JsonKind::Number) { a[name].as_i64().unwrap_or(0) } else { 0 }
}
pub fn long(a: &Value, name: &str) -> i64 {
    long_of(a, name)
}

/// TryGetInt32 of a property: None when missing, not a number or out of Int32's range.
pub fn int32_of(a: &Value, name: &str) -> Option<i32> {
    a.as_object().and_then(|o| o.get(name)).and_then(Value::as_i64).and_then(|v| i32::try_from(v).ok())
}

/// Guid.TryParse.
pub fn parse_guid(text: &str) -> Option<Guid> {
    let t = text.trim();
    if t.is_empty() { None } else { Guid::parse_str(t).ok() }
}

/// Id: the "id" argument as a Guid, or Guid.Empty.
pub fn id_of(a: &Value) -> Guid {
    parse_guid(&str_of(a, "id")).unwrap_or(Guid::nil())
}

pub fn ids_of(a: &Value) -> Vec<Guid> {
    guid_list(a, "ids")
}

/// A command's id as a Guid, or Guid.Empty.
pub fn guid(text: &str) -> Guid {
    parse_guid(text).unwrap_or(Guid::nil())
}

fn optional_guid(text: Option<&str>) -> Guid {
    text.and_then(parse_guid).unwrap_or_default()
}

/// A command's ids as Guids, each once in its order; one that isn't a Guid is left out.
pub fn guids(list: &[String]) -> Vec<Guid> {
    let mut out: Vec<Guid> = Vec::new();
    for g in list.iter().filter_map(|s| parse_guid(s)) {
        if g != Guid::nil() && !out.contains(&g) {
            out.push(g);
        }
    }
    out
}

/// The array's Guids, each once in its order; an entry that isn't one is left out.
pub fn guid_list(a: &Value, name: &str) -> Vec<Guid> {
    if !has(a, name, JsonKind::Array) {
        return Vec::new();
    }
    let mut out: Vec<Guid> = Vec::new();
    for e in a[name].as_array().into_iter().flatten() {
        let g = e.as_str().and_then(parse_guid).unwrap_or(Guid::nil());
        if g != Guid::nil() && !out.contains(&g) {
            out.push(g);
        }
    }
    out
}

/// What the person is told: Bloxkeep's and Roblox's own sentences as they are, else a short fixed sentence. Windows'
/// texts are in Windows' language and name internals, so they go to the log.
#[track_caller]
pub fn error_text(fail: &Fail) -> String {
    if let Fail::Other(m) = fail && !vault::is_invalid_password(fail) {
        if is_fail_kind(fail, HTTP_REQUEST_EXCEPTION) || is_fail_kind(fail, TASK_CANCELED_EXCEPTION) {
            log::note(&format!("{}: {m}", fail_type_name(fail)));
        } else {
            log::write(fail);
        }
    }
    user_message(fail)
}

// Command handling logs the operation and the failure together, then uses the same UI translation.
fn user_message(fail: &Fail) -> String {
    match fail {
        Fail::User(m) => m.clone(),
        Fail::Roblox { message, .. } => message.clone(),
        Fail::Other(m) if vault::is_invalid_password(fail) => m.clone(),
        // HttpRequestException or TaskCanceledException (a call off: "cancelled", base::Cancel::check).
        Fail::Other(_) if is_fail_kind(fail, HTTP_REQUEST_EXCEPTION) || is_fail_kind(fail, TASK_CANCELED_EXCEPTION) => {
            l::t("Couldn't reach Roblox. Check your internet connection and try again.")
        }
        // The C#'s sentence by the exception's type: access denied, a file in use, unexpected JSON (an io::Error's text
        // ends with "(os error N)"; 5 is access denied).
        Fail::Other(m) => {
            match os_error_code(m) {
                Some(5) => l::t("Windows denied access to the file."),
                // Only the file errors (not found, path not found, in use, locked): out of memory (8), a small page file
                // (1455), a socket (10000 and up) aren't about a file.
                // Disk full (39, 112) and a file mapped by another program (1224) are IOExceptions in the C# too.
                Some(2 | 3 | 32 | 33 | 39 | 112 | 1224) => l::t("Windows couldn't read or write the file (another program may be using it)."),
                Some(_) => l::t("Something went wrong. Try again in a moment."),
                None if is_fail_kind(fail, JSON_EXCEPTION) => l::t("Roblox sent an answer Bloxkeep didn't expect. Try again in a moment."),
                None => l::t("Something went wrong. Try again in a moment."),
            }
        }
    }
}

/// Windows' error number in an io::Error's text ("… (os error 2)"), as Win32Exception.NativeErrorCode.
pub(crate) fn os_error_code(text: &str) -> Option<i32> {
    let at = text.rfind("(os error ")?;
    text[at + 10..].trim_end_matches(')').trim().parse().ok()
}

/// Why Roblox wouldn't start, for the person (a notification, Discord, /pc, the activity log). Windows' own message
/// names the program it was asked to start, and with the roblox-player: link handed to Windows that is the link, sign-in
/// ticket and all (.NET's "An error occurred trying to start process '…'", checked 2026-10-30): never shown. Bloxkeep's
/// own sentences (a launcher not installed) are, the ticket-like parts hidden all the same.
pub fn start_error_text(fail: &Fail) -> String {
    log::note(&format!("Roblox didn't start: {}", start_error_log(fail)));
    match os_error_code(fail.message()) {
        Some(code) => l::f("Windows couldn't start Roblox (error {0}).", &[&code]),
        None => crate::core::roblox_launcher::hide_ticket(fail.message()),
    }
}

pub fn start_error_log(fail: &Fail) -> String {
    let kind = match fail {
        Fail::User(_) => "UserError",
        Fail::Roblox { .. } => "RobloxApiException",
        Fail::Other(_) => if os_error_code(fail.message()).is_some() { "Win32Exception" } else { "Exception" },
    };
    let code = os_error_code(fail.message()).unwrap_or(0);
    format!("{kind} {code}: {}", crate::core::roblox_launcher::hide_ticket(fail.message()))
}

impl App {
    /// `Self::ids_of` and the rest, for partials that call AppController's static helpers through the type.
    pub fn ids_of(a: &Value) -> Vec<Guid> {
        ids_of(a)
    }

    pub fn bool_of(a: &Value, name: &str) -> bool {
        bool_of(a, name)
    }

    pub fn str_of(a: &Value, name: &str) -> String {
        str_of(a, name)
    }

    #[track_caller]
    pub fn error_text(fail: &Fail) -> String {
        error_text(fail)
    }

    /// The constructor's work (AppController(owner, postJson)); the App itself is made by mod.rs's `App::start`,
    /// so this one is `init`.
    pub fn init(self: &Rc<Self>, owner: isize, post: Rc<dyn Fn(Message)>) {
        self.controller.owner.set(owner);
        *self.controller.post.borrow_mut() = Some(post);
        // _procTimer.Tick += OnProcTimer; _procTimer.Start();
        {
            let app = self.clone();
            rt::spawn(async move {
                loop {
                    // Waited in short steps: the time between checks may be shortened meanwhile (a launch starts
                    // while the app idles at 4 s, and its window must not wait those out).
                    let mut waited = 0u64;
                    loop {
                        let want = app.controller.proc_interval_ms.get();
                        if waited >= want {
                            break;
                        }
                        let step = (want - waited).min(250);
                        rt::sleep(Duration::from_millis(step)).await;
                        waited += step;
                    }
                    if app.controller.disposed.get() {
                        break;
                    }
                    app.on_proc_timer();
                }
            });
        }
        // _updater.Changed += OnUpdaterChanged: the updater reports from its own threads.
        self.hook_updater();
        // Checked here, not at the first tick: an update found before unlock replaces the lock screen, best before anyone types.
        let updater = self.updates.updater.borrow().clone();
        if prefs::lock().check_updates && updater.supported() {
            self.updates.next_update_check.set(Stamp::utc_now().plus_secs(UPDATE_CHECK_INTERVAL.as_secs_f64()));
            rt::spawn(async move {
                let _ = rt::blocking(move || updater.check()).await;
            });
        }
        // A newer package put into the packages folder while the app runs (a test build) is offered at once.
        let staged = self.updates.updater.borrow().clone();
        if staged.supported() {
            let app = self.clone();
            rt::spawn(async move {
                loop {
                    let updater = staged.clone();
                    let _ = rt::blocking(move || updater.notice_staged()).await;
                    rt::sleep(Duration::from_secs(10)).await;
                    if app.controller.disposed.get() {
                        break;
                    }
                }
            });
        }
        self.watch_foreground();
        self.watch_drags();
        // Multi-Roblox before the master password (see Prefs.MultiRobloxAtStart).
        let at_start = prefs::lock().multi_roblox_at_start;
        if at_start && !multi_instance::armed() {
            multi_instance::enable();
        }
        // PORT: SystemEvents.PowerModeChanged and TimeChanged come as WM_POWERBROADCAST and WM_TIMECHANGE to the shell
        // window (shell_form's wnd_proc); NetworkChange.NetworkAvailabilityChanged is this watcher (AppController.Power).
        super::power::watch_network();
        self.note_version();
    }

    /// While the window is minimised, poll less often; Roblox status comes back up to date when it shows again.
    pub fn set_background(&self, value: bool) {
        if self.controller.background.get() && !value {
            self.refresh_presence_soon(Duration::ZERO);
        }
        self.controller.background.set(value);
        self.controller.proc_interval_ms.set(if value { 5000 } else { 1500 });
    }

    /// The vault is open and no lock screen is up: what the mini window and the window's cover picture may show.
    /// The idle lock screen counts as locked (2026-10-30 review: the mini window offered "Close all" behind it).
    pub fn unlocked(&self) -> bool {
        self.open().is_some()
    }

    /// The sleeping page went (the browser closed, or a new page): what waited for it goes too.
    pub fn forget_sleep(&self) {
        self.controller.page_asleep.set(false);
        self.controller.asleep_events.borrow_mut().clear();
    }

    /// When a join not in a server yet is asked about (CheckJoinAsync). A join waiting for room logs nothing, like a
    /// refused one: on 2026-10-16 four accounts waited 17-38 s silently, then got in. Asking Roblox in that wait might
    /// upset it, so wait past the longest seen; an account the game is known to have banned is asked at once.
    pub fn join_check_after(&self, account: &Account, target: &GameTarget) -> Duration {
        // A chosen server is asked about as a party's is (SERVER_CHECK): one that had ended sat on Roblox's "This experience
        // has ended" for a minute before another was tried.
        if self.game_ban_of(account, Some(target.place_id)).is_some() {
            Duration::from_secs(5)
        } else if target.job_id.as_deref().is_some_and(|j| !j.is_empty()) {
            super::launching::SERVER_CHECK
        } else {
            Duration::from_secs(40)
        }
    }

    // ───────────────────────────── bridge ─────────────────────────────

    pub fn post(&self, message: Message) {
        if self.controller.disposed.get() {
            return;
        }
        if self.controller.page_asleep.get() {
            // A reply always waits, or the page's command would never finish; only the newest events are kept.
            let mut events = self.controller.asleep_events.borrow_mut();
            events.push(message);
            if events.len() > MAX_ASLEEP_EVENTS
                && let Some(oldest) = events.iter().position(|j| matches!(j, Message::Event(..) | Message::State(..)))
            {
                events.remove(oldest);
            }
            return;
        }
        let post = self.controller.post.borrow().clone();
        if let Some(post) = post {
            post(message);
        }
    }

    /// An event for the page; none while the screen is locked (a toast could name an account on the lock screen).
    pub fn emit(&self, event: CoreEvent) {
        if !self.auto_lock.screen_locked.get() || matches!(event, CoreEvent::SaveView) {
            self.post(Message::Event(event));
        }
    }

    #[track_caller]
    pub fn toast(&self, text: &str, kind: &str) {
        // A warning or error the person saw is in error.log too (names and ids scrubbed): reports carry it.
        if kind == "warn" || kind == "error" {
            log::shown(kind, &self.scrub(text));
        }
        self.emit(CoreEvent::Toast { text: text.to_string(), kind: kind.to_string() });
    }

    pub fn progress(&self, text: Option<&str>) {
        // The clear names nobody, so it goes through the lock screen too: a check that ends behind it would otherwise
        // leave its banner up after unlocking.
        if text.is_none() {
            self.controller.last_progress.borrow_mut().take();
            self.post(Message::Event(CoreEvent::Progress { text: None }));
            return;
        }
        *self.controller.last_progress.borrow_mut() = text.map(|t| (t.to_owned(), std::time::Instant::now()));
        self.emit(CoreEvent::Progress { text: text.map(str::to_owned) });
    }

    pub fn push_state(&self) {
        self.rename_websites();
        if self.controller.page_attached.get() && !self.controller.page_asleep.get() {
            let state = self.build_state_typed();
            self.post_state(state, true);
        }
    }

    /// For timers: an identical state isn't sent again (re-rendering is costly with hundreds of accounts). Commands
    /// always push, so a control the page changed on its own is put back when the app refused the change.
    pub fn push_state_if_changed(&self) {
        if self.controller.page_attached.get() && !self.controller.page_asleep.get() {
            let state = super::state::with_kept_probes(|| self.build_state_typed());
            self.post_state(state, false);
        }
    }

    fn post_state(&self, state: super::state::State, force: bool) {
        if !force && self.controller.last_state.borrow().as_deref().is_some_and(|last| *last == state) {
            return;
        }
        let state = Arc::new(state);
        *self.controller.last_state.borrow_mut() = Some(state.clone());
        self.post(Message::State(state));
    }

    /// A message from the interface, {id, cmd, args}: its reply goes out through `post`. This is the boundary to the
    /// page: every failure becomes an error reply instead of a crash.
    pub async fn handle_message(self: &Rc<Self>, json: &str) {
        self.handle_parsed(serde_json::from_str(json)).await
    }

    /// `handle_message` for a message already read (the interface in this process hands its messages over as they are).
    pub async fn handle_parsed(self: &Rc<Self>, parsed: Result<Value, serde_json::Error>) {
        let mut id: i64 = 0;
        let mut asked = String::new();
        let outcome: Res<Value> = async {
            let root: Value = match parsed {
                Ok(v) => v,
                Err(e) => {
                    log::write(&e);
                    return Err(Fail::user(l::t("Roblox sent an answer Bloxkeep didn't expect. Try again in a moment.")));
                }
            };
            id = root.get("id").and_then(Value::as_i64).filter(|v| i32::try_from(*v).is_ok()).ok_or_else(|| Fail::other("The given key 'id' was not present."))?;
            let cmd = match root.get("cmd") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Null) => String::new(),
                _ => return Err(Fail::other("The requested operation requires an element of type 'String'.")),
            };
            let args = root.get("args").cloned().unwrap_or(Value::Null);
            asked = cmd.clone();
            self.handle(&cmd, &args).await
        }
        .await;
        self.reply(id, &asked, outcome.map(CommandReply::Json));
    }

    /// A command from the interface in this process, as it is: its reply goes out through `post`.
    pub async fn handle_typed(self: &Rc<Self>, id: i64, cmd: Cmd) {
        let asked = cmd.name();
        let outcome = self.run_command(cmd).await;
        self.reply(id, asked, outcome);
    }

    fn reply(&self, id: i64, asked: &str, outcome: Res<CommandReply>) {
        let reply = match outcome {
            Ok(result) => Message::Reply(id, Ok(result)),
            Err(fail) => {
                // One record, even when several commands fail concurrently. Never include the arguments.
                let message = user_message(&fail);
                if matches!(fail, Fail::Other(_)) && !vault::is_invalid_password(&fail) {
                    log::write(&format!("Command \"{asked}\" failed: {}", self.scrub(fail.message())));
                } else if !self.withheld(&asked) {
                    // What the person was told goes in error.log too, so a report never needs a screenshot to say why
                    // (error.log must cover every case). Names and ids scrubbed.
                    let why = if vault::is_invalid_password(&fail) { "wrong password".to_string() } else { self.scrub(&message) };
                    log::warn_file(&format!("Command \"{asked}\" refused: {why}"));
                }
                Message::Reply(id, Err(message))
            }
        };
        self.post(reply);
    }

    /// A command the lock screen doesn't send, while it is up: refused, and its answer withheld.
    fn withheld(&self, cmd: &str) -> bool {
        self.auto_lock.screen_locked.get() && !SCREEN_LOCK_COMMANDS.contains(&cmd)
    }

    /// One command by its name and JSON arguments (a pipe, the control door, a test), its answer or why not.
    pub async fn handle(self: &Rc<Self>, cmd: &str, a: &Value) -> Res<Value> {
        match Cmd::from_json(cmd, a) {
            Some(cmd) => Ok(self.run_command(cmd).await?.into_json()?),
            None if self.withheld(cmd) => Err(Fail::user(l::t("Bloxkeep is locked."))),
            None => Err(Fail::user(l::f("Unknown command: {0}", &[&cmd]))),
        }
    }

    /// One command, its answer or why not (DispatchAsync).
    pub async fn run_command(self: &Rc<Self>, cmd: Cmd) -> Res<CommandReply> {
        // AppController.Gpui.cs: the GPUI window's own command, answered before the page's commands (and their lock
        // screen rule) were looked at, as HandleGpuiMessageAsync did (see gpui.rs).
        if let Cmd::RobloxSignIn { id } = &cmd {
            return done(self.roblox_sign_in(id.as_deref()));
        }
        let name = cmd.name();
        if self.withheld(name) {
            return Err(Fail::user(l::t("Bloxkeep is locked.")));
        }
        // Command names only. Arguments may contain private links, player names or sign-in material.
        if matches!(name, "launch" | "cancelLaunch" | "joinServer" | "switchServer" | "runPreset" | "closePreset"
            | "closeAccounts" | "closeAll" | "setAutoRejoin" | "cancelRejoin")
        {
            log::note_file(&format!("Roblox UI action={name}"));
        }
        let result = self.dispatch_command(cmd).await?;
        // The lock screen came up while it ran: what it did stands, but its answer doesn't reach the lock screen.
        if self.withheld(name) {
            return Err(Fail::user(l::t("Bloxkeep is locked.")));
        }
        Ok(result)
    }

    async fn dispatch_command(self: &Rc<Self>, cmd: Cmd) -> Res<CommandReply> {
        let value = match cmd {
            Cmd::GetState => return Ok(CommandReply::Initial(self.initial_state())),
            Cmd::Console { version } => {
                let since = version.unwrap_or(u64::MAX);
                done(log::console_lines(since).map(|(version, lines)| reply::ConsoleSnapshot { version, lines }))
            }
            Cmd::ConsoleClear => {
                log::console_clear();
                done(())
            }
            Cmd::KeepView { view, restart } => done(self.keep_view(&view, restart)),
            Cmd::PageBusy { busy } => done(self.set_page_busy(busy)),
            Cmd::PageShown => done(self.on_page_shown().await),
            Cmd::CheckUpdates => done(self.check_updates().await),
            Cmd::ApplyUpdate => done(self.apply_update().await),
            Cmd::UpdateAtLock { go } => done(self.set_update_at_lock(go)),
            Cmd::SetAutoUpdate { enabled } => done(self.set_auto_update(enabled)),
            Cmd::SetBetaUpdates { enabled } => done(self.set_beta_updates(enabled)),
            Cmd::SetCountOnline { enabled } => done(self.set_count_online(enabled)),
            Cmd::SetBoardName { name } => done(self.set_board_name(&name)),
            Cmd::CommunityNow => done(self.community_now()),
            Cmd::WhatsNew => {
                let current = self.updates.updater.borrow().current_version().to_string();
                Ok(super::updates::releases_dto(&crate::core::whats_new::between(None, &current)).into())
            }
            Cmd::SeenWhatsNew => done(self.seen_whats_new()),
            Cmd::SetLanguage { language } => done(self.set_language(&language)),
            Cmd::TryLanguage { language } => done(self.try_language(&language)),
            Cmd::SetTheme { theme } => done(self.set_theme(&theme)),
            Cmd::SetSystemThemes { light, dark } => done(self.set_system_themes(&light, &dark)),
            Cmd::SetCustomTheme { background, accent, fade, blur } => done(self.set_custom_theme(
                &background,
                &accent,
                fade,
                blur,
            )),
            Cmd::PickThemePicture => done(self.pick_theme_picture().await),
            Cmd::ClearThemePicture => done(self.clear_theme_picture()),
            Cmd::UseWallpaperEngine { path, accent } => done(self.use_wallpaper_engine(&path, &accent)),
            Cmd::SaveTheme { name } => done(self.save_theme(&name)),
            Cmd::UseSavedTheme { id } => done(self.use_saved_theme(&id)),
            Cmd::DeleteSavedTheme { id } => done(self.delete_saved_theme(&id)),
            Cmd::ExportTheme { id } => done(self.export_theme(&id).await),
            Cmd::ImportTheme => done(self.import_theme().await),
            Cmd::SetCloseToTray { enabled } => done(self.set_close_to_tray(enabled)),
            Cmd::SetStartWithWindows { enabled } => done(self.set_start_with_windows(enabled)),
            Cmd::SetHotkeys { enabled } => done(self.set_hotkeys(enabled)),
            Cmd::SetHideNames { enabled } => done(self.set_hide_names(enabled)),
            Cmd::CreateVault { password, name } => return self.create_vault(&password, &name).await.map(CommandReply::State),
            Cmd::Unlock { password } => return self.unlock(&password).await.map(CommandReply::State),
            Cmd::Lock => done(self.lock()),
            Cmd::ChangePassword { current, next } => done(self.change_password(&current, &next).await),
            Cmd::AddViaBrowser { create } => done(self.add_via_browser(create).await),
            Cmd::QuickLoginStart { realm } => done(self.quick_login_start(realm::normalize(Some(&realm))).await),
            Cmd::QuickLoginPoll => done(self.quick_login_poll().await),
            Cmd::QuickLoginCancel => done(self.quick_login_cancel()),
            Cmd::LoginPassword { username, password, realm } => {
                let (username, password, realm) = (username, password, realm::normalize(Some(&realm)));
                let app = self.clone();
                done(self.login_step(move || async move { app.login_password(&username, &password, realm).await }, true).await)
            }
            Cmd::LoginFinish => {
                let app = self.clone();
                done(self.login_step(move || async move { app.login_finish().await }, false).await)
            }
            Cmd::LoginTwoStep { method, code } => {
                let (method, code) = (method, code);
                let app = self.clone();
                done(self.login_step(move || async move { app.login_two_step(&method, &code).await }, false).await)
            }
            Cmd::LoginTwoStepSend { method } => {
                let method = method;
                let app = self.clone();
                done(self.login_step(move || async move { app.login_two_step_send(&method).await }, false).await)
            }
            Cmd::LoginTwoStepCode => done(self.login_two_step_code()),
            Cmd::LoginCancel => done(self.login_cancel()),
            Cmd::LoginCaptcha => {
                let app = self.clone();
                done(self.login_step(move || async move { app.login_captcha().await }, false).await)
            }
            Cmd::AddViaCookie { cookie, alias, group, password, note } => done(self.add_via_cookie(cookie, alias, group, password, note).await),
            Cmd::VaultImportPick { from } => done(
                self.vault_import_pick(if from == "ram" { super::vault_import::ImportFrom::Ram } else { super::vault_import::ImportFrom::Vault }).await,
            ),
            Cmd::ListImportOpen { text } => done(self.list_import_open(&text).await),
            Cmd::VaultImportOpen { password } => done(self.vault_import_open(&password).await),
            Cmd::VaultImportApply { token, keys, presets } => done(self.vault_import_apply(token, keys, presets)),
            Cmd::VaultImportCancel => done(self.drop_vault_import(false)),
            Cmd::UpdateAccount { id, authenticator, cookie, alias, group, note, password } => done(self.update_account_command(guid(&id), authenticator, cookie, alias, group, note, password).await),
            Cmd::SetAutoRejoin { enabled, ids } => done(self.set_auto_rejoin(&guids(&ids), enabled)),
            Cmd::CancelRejoin { id } => done(self.cancel_rejoin(guid(&id))),
            Cmd::SetUseRobloxConfig { enabled, ids } => done(self.set_use_roblox_config(&guids(&ids), enabled)),
            Cmd::SetFpsCap { fps, ids } => done(self.set_fps_cap(&guids(&ids), fps.clamp(0, i32::MAX as i64) as i32)),
            Cmd::SetGroup { group, ids } => done(self.set_group(&guids(&ids), &group)),
            Cmd::SetMain { on, ids } => done(self.set_main(&guids(&ids), on)),
            Cmd::MakeFriends { ids } => done(self.make_friends(&guids(&ids)).await),
            Cmd::FriendAct { id, user_id, act } => done(self.friend_act(guid(&id), user_id, act).await),
            Cmd::Reveal { field, id } => done(self.reveal(guid(&id), &field)),
            Cmd::TotpCode { id } => done(self.authenticator_code(guid(&id))),
            Cmd::TotpCheck { key } => done(App::check_authenticator(&key)),
            Cmd::DeleteAccounts { ids } => done(self.delete_accounts(&guids(&ids))),
            Cmd::CheckAccounts { ids } => done(self.check_accounts(&guids(&ids)).await),
            Cmd::SolveBotCheck { id } => done(self.solve_bot_check(guid(&id)).await),
            Cmd::FaceChanged { user_id } => done(self.spawn_face_changed(user_id)),
            Cmd::SwitchServer { ids } => done(self.switch_server(&guids(&ids)).await),
            Cmd::HideWindows { ids } => done(self.hide_windows(&guids(&ids))),
            Cmd::ShowWindows { ids } => done(self.show_windows(&guids(&ids))),
            Cmd::FrontWindow { id } => {
                let ids = guids(&[id]);
                self.show_windows(&ids);
                if let Some(id) = ids.first() {
                    self.show_client(*id);
                }
                done(Value::Null)
            }
            Cmd::RefreshPresence => done(self.refresh_presence().await),
            Cmd::Copy { field, id } => done(self.copy(guid(&id), &field)),
            Cmd::ResolveGame { input } => done(self.resolve_game(&input).await),
            Cmd::SearchGames { query } => Ok(self.search_games(&query).await?.into()),
            Cmd::GameIcons { universe_ids } => done(self.game_icons(universe_ids).await),
            Cmd::GameLists => done(self.game_lists().await),
            Cmd::Servers { cursor, fewest, place_id } => done(self.servers(place_id, fewest, cursor).await),
            Cmd::GameDetails { place_id } => done(self.game_details(place_id).await),
            Cmd::GameSocialLinks { universe_id, id } => Ok(self.game_social_links(universe_id, guid(&id)).await?.into()),
            Cmd::GameAccess { universe_id, id } => done(self.game_access(universe_id, guid(&id)).await),
            Cmd::GameBuy { universe_id, price, id } => done(self.game_buy(universe_id, guid(&id), price).await),
            Cmd::OpenGameWiki { name } => done(App::open_game_wiki(&name)),
            Cmd::OpenGamePage { place_id } => done(App::open_game_page(place_id)),
            Cmd::ServerRegions { place_id, ids, ask } => done(self.server_regions(place_id, &guids(&ids), ask.unwrap_or(60) as usize).await),
            Cmd::ServerFacts { place_id, jobs, ids } => {
                done(self.server_facts(place_id, jobs, &guids(&ids)).await)
            }
            Cmd::GameCodes { name, universe, place_id } => {
                let (name, universe, place) = (name, universe, place_id);
                done(crate::core::rt::blocking(move || crate::core::game_codes::codes(&name, universe, place, &crate::core::base::Cancel::new())).await)
            }
            Cmd::LiveFeed { open, id } => done(self.live_feed(guid(&id), open)),
            Cmd::FriendMoved { user_id } => done(self.friend_moved(user_id)),
            Cmd::FriendServers { fresh, friends_changed, place_id, ids } => done(self.friend_servers(place_id, &guids(&ids), fresh, friends_changed).await),
            Cmd::PrivateServers { fresh, place_id, ids } => done(self.private_servers(place_id, &guids(&ids), fresh).await),
            Cmd::OpenGameServers { place_id, id } => done(self.open_game_servers(guid(&id), place_id)),
            Cmd::GameCommunity { action, group_id, id } => done(self.game_community(group_id, guid(&id), &action).await),
            Cmd::OwnedServers { fresh } => done(self.owned_servers(fresh).await),
            Cmd::PinGame { name, place_id, universe_id } => done(self.toggle_pin(place_id, universe_id, &name)),
            Cmd::SaveServer { link, code, name, game_name, place_id, universe_id } => done(self.save_server(link, code, name, game_name, place_id, universe_id)),
            Cmd::DeleteServer { id } => done(self.delete_server(guid(&id))),
            Cmd::CopyServerCode { id } => done(self.copy_server_code(guid(&id))),
            Cmd::Launch { ids, app_only, force, place_input, job_id } => done(self.launch(guids(&ids), app_only, force, place_input, job_id).await),
            Cmd::CancelLaunch => done(self.cancel_launch()),
            Cmd::SavePreset(a) => done(self.save_preset(&a).await),
            Cmd::DeletePreset { id } => done(self.delete_preset(guid(&id))),
            Cmd::RunPreset { force, id, ids } => done(self.run_preset(guid(&id), &guids(&ids), force).await),
            Cmd::ClosePreset { id } => done(self.close_preset_windows(guid(&id))),
            Cmd::PresetDiscordTest { url, id } => done(self.send_preset_discord_test(guid(&id), url).await),
            Cmd::DuplicatePreset { id } => done(self.duplicate_preset(guid(&id))),
            Cmd::SetPresetOrder { ids } => done(self.set_preset_order(&guids(&ids))),
            Cmd::SetPresetSchedule { enabled, id } => done(self.set_preset_schedule(guid(&id), enabled)),
            Cmd::PresetIcons => done(self.preset_icons().await),
            Cmd::SaveMacro { draft } => done(self.save_macro(&serde_json::to_value(draft)?)),
            Cmd::DeleteMacro { id } => done(self.delete_macro(guid(&id))),
            Cmd::DuplicateMacro { id } => done(self.duplicate_macro(guid(&id))),
            Cmd::MoveMacro { to, id } => done(self.move_macro(guid(&id), to as i32)),
            Cmd::RunMacro { id, account_ids } => {
                let accounts = account_ids.as_deref().map(guids);
                done(self.run_macro(guid(&id), accounts.as_deref()))
            }
            Cmd::StopMacros { account_id, trial, id } => {
                let stop = guid(&id);
                done(self.stop_macros(if stop != Guid::nil() { Some(stop) } else { None }, parse_guid(&account_id), trial))
            }
            Cmd::MacroPicture { account_id } => done(self.macro_picture(parse_guid(&account_id).unwrap_or(Guid::nil())).await),
            Cmd::MacroTest { account_id, test, recorded_size } => done(self.macro_test(guid(&account_id), &serde_json::to_value(test)?, recorded_size.and_then(|s| s.w)).await),
            Cmd::RecordMacro { account_id } => done(self.record_macro(parse_guid(&account_id).unwrap_or(Guid::nil()))),
            Cmd::StopRecording => done(self.stop_recording().await),
            Cmd::ImportMacro => done(self.import_macro().await),
            Cmd::PickModFile => done(self.pick_mod_file().await),
            Cmd::ExportMacro { id } => done(self.export_macro(guid(&id)).await),
            Cmd::ShowPanel { id } => done(self.show_panel(guid(&id), true)),
            Cmd::HidePanel { id } => done(self.show_panel(guid(&id), false)),
            Cmd::SetOption { id, name, value } => {
                // PORT: `default(JsonElement)` (no "value" given) is JSON null here.
                done(self.set_option(guid(&id), &name, &value.map(serde_json::to_value).transpose()?.unwrap_or(Value::Null), false))
            }
            Cmd::EditOnGame { account_id, id, draft } => {
                done(self.edit_on_game_command(optional_guid(account_id.as_deref()), optional_guid(id.as_deref()), draft.map(serde_json::to_value).transpose()?.as_ref()))
            }
            Cmd::PickOnGame { account_id } => done(self.pick_on_game_command(account_id).await),
            Cmd::MacroRecovery { id, write, data } => {
                if write {
                    let changed = self.vault_mut(move |d| {
                        if data.is_null() {
                            return d.macro_recovery.remove(&id).is_some();
                        } else {
                            d.macro_recovery.insert(id, data);
                        }
                        true
                    })?;
                    if changed { self.persist(); }
                    done(())
                } else {
                    done(self.vault(|d| d.macro_recovery.get(&id).cloned().unwrap_or_default())?)
                }
            }
            Cmd::MacroContinue { id, step } => {
                if self.panels.try_run.get().is_some_and(|(m,_)| m == guid(&id)) {
                    self.macro_player_now().control_run(guid(&id), true, false, step);
                }
                done(())
            }
            Cmd::MacroTryRun { account_id, draft, breaks, single } => done(self.macro_try_run_command(guid(&account_id), &serde_json::to_value(draft)?, &breaks, single)),
            Cmd::MacroTemplates => done(self.macro_templates_dto()),
            Cmd::MacroWatch { account_id, macro_id, draft } => {
                done(self.macro_watch_command(optional_guid(account_id.as_deref()), optional_guid(macro_id.as_deref()), draft.map(serde_json::to_value).transpose()?.as_ref()))
            }
            Cmd::SetLaunchOrder { ids } => done(self.set_launch_order(&guids(&ids))),
            Cmd::CloseAccounts { force, ids } => done(self.close_accounts(&guids(&ids), force)),
            Cmd::CloseAll { force } => done(self.close_all(force)),
            Cmd::ArrangeWindows { monitor } => done(self.arrange_windows(monitor as i32, false, false).await),
            Cmd::SetSettings(a) => done(self.set_settings(&a)),
            Cmd::SetRendering { gpu } => done(self.set_rendering(gpu).await),
            Cmd::DisableTrayAutostart => done(self.disable_tray_autostart()),
            Cmd::RemoveRecent { place_id } => done(self.remove_recent(place_id)),
            Cmd::OpenProfile { user_id } => done(App::open_url(&format!("https://www.roblox.com/users/{}/profile", user_id))),
            Cmd::OpenRobloxPage { kind, id } => {
                let kind = kind;
                let url = if kind == "trades" {
                    "https://www.roblox.com/trades".to_string()
                } else if kind == "groupCreate" {
                    "https://www.roblox.com/communities/create".to_string()
                } else if kind == "event" {
                    // (A game's event: its id is a long number Roblox writes as text.)
                    let id: String = id.chars().filter(char::is_ascii_digit).collect();
                    format!("https://www.roblox.com/events/{id}")
                } else {
                    let path = match kind.as_str() {
                        "bundle" => "bundles",
                        "group" => "communities",
                        "badge" => "badges",
                        "pass" => "game-pass",
                        "library" => "library",
                        _ => "catalog",
                    };
                    format!("https://www.roblox.com/{path}/{}", id.trim().parse::<i64>().unwrap_or(0))
                };
                done(App::open_url(&url))
            }
            // (page "settings": on Roblox's own Settings page, for what it keeps there only: privacy, security…)
            // (page "game": on a game's own roblox.com page, `placeId`: to buy a paid-access game as Roblox sells it.)
            Cmd::OpenWebsite { page, place_id, id } => {
                let game = (page.clone() == "game" && place_id > 0).then(|| format!("https://www.roblox.com/games/{}", place_id));
                let url = if page == "settings" { Some(super::website::SETTINGS_URL) } else { game.as_deref().or_else(|| super::website::page_url(&page)) };
                done(self.open_website(guid(&id), url))
            }
            Cmd::OpenAppeal { id } => done(self.open_website(guid(&id), Some(super::website::APPEAL_URL))),
            // Marketplace › Watching: a change to a watched thing, said as Bloxkeep's other news is.
            Cmd::NotifyItem { text, key } => {
                self.notify(&text, "info", "item", Guid::nil(), true, Some(&key));
                done(Value::Null)
            }
            Cmd::OpenModPage { id } => done(App::open_url(&format!("https://gamebanana.com/mods/{}", id))),
            // Roblox › Mods: every file a mod gave back to Roblox's own, now.
            Cmd::RestoreMods => {
                let (back, left) = crate::core::rt::blocking(crate::core::roblox_mods::restore_all).await;
                done(reply::ModRestore { back: back as i64, left: left as i64 })
            }
            Cmd::OpenWebsiteBlank => done(self.open_blank_website()),
            Cmd::OpenDataFolder => done(App::open_data_folder()),
            Cmd::ShowPath { which } => done(self.show_path(&which)),
            Cmd::MonitorArea(a) => done(self.monitor_area_command(&a)),
            Cmd::MonitorAct { id, what } => done(self.monitor_act_command(id, what)),
            Cmd::MonitorLane { ids, what } => done(self.monitor_lane_command(ids, what)),
            Cmd::SetNotifications { enabled, kind } => done(self.set_notifications(enabled, kind)),
            Cmd::SetDailySignInCheck { enabled } => done(self.set_daily_sign_in_check(enabled)),
            Cmd::SkipConfirm { key } => done(self.skip_confirm(&key)),
            Cmd::ResetSkipConfirm => done(self.reset_skip_confirm()),
            Cmd::ToggleMini => done(self.toggle_mini()),
            Cmd::Window { action } => done(self.control_window(&action)),
            Cmd::SetBackup { enabled, folder } => done(self.set_backup(enabled, folder)),
            Cmd::PickBackupFolder => done(self.pick_backup_folder().await),
            Cmd::OpenBackupFolder => done(App::open_backup_folder()),
            Cmd::BackupSuggestions => done(self.refresh_backup_suggestions()),
            Cmd::BackupNow => done(self.backup_now().await),
            Cmd::RestoreBackup => done(self.restore_backup().await),
            Cmd::PickVault => done(self.show_vault_picker()),
            Cmd::CloseVaultPicker => done(self.close_vault_picker()),
            Cmd::SelectVault { id } => done(self.select_vault(&id)),
            Cmd::AddVault => done(self.add_vault()),
            Cmd::CancelAddVault => done(self.cancel_add_vault()),
            Cmd::RenameVault { id, name } => done(self.rename_vault(&id, &name)),
            Cmd::PickVaultPicture { id } => done(self.pick_vault_picture(&id).await),
            Cmd::ClearVaultPicture { id } => done(self.clear_vault_picture(&id)),
            Cmd::RemoveVault { id } => done(self.remove_vault(&id)),
            Cmd::SetAskVault { enabled } => done(self.set_ask_vault(enabled)),
            Cmd::PickLauncher => done(self.pick_launcher().await),
            Cmd::Replay => done(self.replay()),
            Cmd::RecapMonths => done(self.recap_months()),
            Cmd::RecapPicture(a) => done(self.recap_picture(&a).await),
            Cmd::Recap { month } => done(self.recap_async(month.filter(|m| !m.is_empty())).await),
            Cmd::PlayStats { game, days } => {
                let game = game.filter(|g| !g.is_empty());
                done(self.play_stats_async(days as i32, game).await)
            }
            Cmd::TodayStrips => done(self.today_strips()),
            Cmd::Activity { account, group, limit, offset } => done(self.activity_list(account, group, limit, offset)),
            Cmd::ExportActivity { account, group } => done(self.export_activity(account, group).await),
            Cmd::FindPlayer { ids, input } => done(self.find_player(guids(&ids), input).await),
            Cmd::JoinServer { ids, place_id, job_id, force, follow, follow_user_id, follow_name } => done(self.join_server(guids(&ids), place_id, &job_id, force, follow, follow_user_id, &follow_name).await),
            Cmd::ForgetPlayer { name } => done(self.forget_player(&name)),
            Cmd::SetDiscord(a) => done(self.set_discord(&a)),
            Cmd::SetDiscordPresence { enabled } => done(self.set_discord_presence(enabled)),
            Cmd::SetDiscordWebhook { url } => done(self.set_discord_webhook(&url)),
            Cmd::SetRemote { enabled } => done(self.set_remote(enabled)),
            Cmd::RemoteCode => done(self.remote_new_code()),
            Cmd::RemoteAllow { id, allow } => done(self.remote_allow(allow, id.as_deref())),
            Cmd::RevealDiscordWebhook => done(self.reveal_discord_webhook()),
            Cmd::DiscordTest => done(self.send_discord_now(false).await),
            Cmd::SetPhone { topic, enabled } => done(self.set_phone(topic, enabled)),
            Cmd::FeedCards => Ok(self.feed_cards_dto().into()),
            Cmd::WikiGames { again } => done(self.wiki_games(again).await),
            Cmd::GameLooks { places } => done(self.game_looks(places).await),
            Cmd::PlayedGames => done(self.played_games()),
            Cmd::PlaySessions => done(self.play_history()),
            Cmd::ScreenTime { user_id } => done(self.screen_time_of(user_id)),
            Cmd::WikiGame { id } => done(self.wiki_game(&id).await),
            Cmd::WikiOpen { url } => done(self.open_wiki_link(&url)),
            Cmd::WikiApi { q, site } => done(App::wiki_api(q, site).await),
            Cmd::WikiFind { name } => done(App::wiki_find(name).await),
            Cmd::WikiAbout { url } => done(App::wiki_about(url).await),
            Cmd::WikiPick { id, site, img, name, place, added } => done(self.set_wiki_pick(id, site, img, name, place, added)),
            Cmd::WikiMark { site, title, game, list, on } => done(self.mark_wiki_page(site, title, game, list, on)),
            Cmd::FeedFollow { game, on } => done(self.set_feed_follow(&game, on)),
            Cmd::FeedRead { game } => done(self.mark_feed_read(&game)),
            Cmd::FeedSeen => done(self.mark_feeds_seen()),
            Cmd::FeedAlert { game, mode, words } => done(self.set_feed_alert(game, mode, words)),
            Cmd::FeedOpen { url } => done(self.open_feed_link(&url)),
            Cmd::PhoneTest => done(self.send_phone_test().await),
            Cmd::DiscordSummaryNow => done(self.send_discord_now(true).await),
            Cmd::OpenReleaseNotes { version } => done(App::open_release_notes(&version)),
            Cmd::HideRobloxClosed => done(self.hide_roblox_closed()),
            Cmd::MultiOnly { on } => done(self.multi_only(on)),
            Cmd::UpdateRoblox => done(self.update_roblox(false)),
            Cmd::UpdateAndReopen => done(self.update_and_reopen()),
            Cmd::PickRobloxBuild { old } => done(self.pick_roblox_build(old)),
            Cmd::OpenRobloxWatch => done(App::open_url(crate::core::roblox_watch::DOCS_URL)),
            // The user guide on GitHub, in the app's language (docs/guide.md, docs/guide.vi.md).
            Cmd::OpenGuide => done(App::open_url(&format!(
                "https://github.com/Bloxkeep/roblox-account-manager/blob/main/docs/guide{}.md",
                if l::language() == "vi" { ".vi" } else { "" }
            ))),
            Cmd::OpenGitHub => done(App::open_url("https://github.com/Bloxkeep/roblox-account-manager")),
            // The bot redirects to a working community invite (services/DiscordBot/worker invite()), so this address never changes.
            Cmd::OpenDiscord => done(App::open_url("https://bloxkeep-bot.bloxkeep-app.workers.dev/discord")),
            // Bloxkeep's app added to the person's own Discord account, so /pc works in any DM (Control from Discord).
            Cmd::OpenDiscordApp => done(App::open_url("https://discord.com/oauth2/authorize?client_id=1561788269933498408&integration_type=1&scope=applications.commands")),
            Cmd::FeedbackPreview(a) => done(self.feedback_preview(&a)),
            Cmd::SendFeedback(a) => done(self.send_feedback(&a).await),
            Cmd::RobloxSignIn { id } => done(self.roblox_sign_in(id.as_deref())),
            Cmd::DebugCustomTheme { .. } => Err(Fail::user(l::f("Unknown command: {0}", &[&"debugCustomTheme"]))),
        }?;
        Ok(value)
    }
}

use bk_base::events::CoreEvent;
