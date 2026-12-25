//! The window's commands to the core, typed: what the window sends and the core matches on. In this process a
//! command goes over as it is; over a pipe, the control door or a test it travels as `{"cmd": name, "args": {...}}`,
//! read back by [`Cmd::from_json`] as leniently as the core always read its arguments (a missing or mistyped
//! argument is its empty value, never an error). Macro drafts and tests keep their editor JSON, including fields
//! the current editor doesn't draw. Option values and external wiki queries are also dynamic.

use serde::Serialize;
use serde_json::Value;

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "cmd", content = "args", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Cmd {
    GetState,
    Console { version: Option<u64> },
    ConsoleClear,
    KeepView { view: String, restart: bool },
    PageBusy { busy: bool },
    PageShown,
    CheckUpdates,
    ApplyUpdate,
    UpdateAtLock { go: bool },
    SetAutoUpdate { enabled: bool },
    SetBetaUpdates { enabled: bool },
    SetCountOnline { enabled: bool },
    SetBoardName { name: String },
    CommunityNow,
    WhatsNew,
    SeenWhatsNew,
    SetLanguage { language: String },
    TryLanguage { language: String },
    SetTheme { theme: String },
    SetSystemThemes { light: String, dark: String },
    SetCustomTheme { background: String, accent: String, fade: Option<i32>, blur: Option<i32> },
    PickThemePicture,
    ClearThemePicture,
    UseWallpaperEngine { path: String, accent: String },
    SaveTheme { name: String },
    UseSavedTheme { id: String },
    DeleteSavedTheme { id: String },
    ExportTheme { id: String },
    ImportTheme,
    SetCloseToTray { enabled: bool },
    SetStartWithWindows { enabled: bool },
    SetHotkeys { enabled: bool },
    SetHideNames { enabled: bool },
    CreateVault { password: String, name: String },
    Unlock { password: String },
    Lock,
    ChangePassword { current: String, next: String },
    AddViaBrowser { create: bool },
    QuickLoginStart { realm: String },
    QuickLoginPoll,
    QuickLoginCancel,
    LoginPassword { username: String, password: String, realm: String },
    LoginFinish,
    LoginTwoStep { method: String, code: String },
    LoginTwoStepSend { method: String },
    LoginTwoStepCode,
    LoginCancel,
    LoginCaptcha,
    AddViaCookie { cookie: String, alias: String, group: String, password: String, note: String },
    VaultImportPick { from: String },
    ListImportOpen { text: String },
    VaultImportOpen { password: String },
    VaultImportApply { token: String, keys: Vec<i64>, presets: bool },
    VaultImportCancel,
    UpdateAccount { id: String, authenticator: Option<String>, cookie: Option<String>, alias: Option<String>, group: String, note: String, password: Option<String> },
    SetAutoRejoin { enabled: bool, ids: Vec<String> },
    CancelRejoin { id: String },
    SetUseRobloxConfig { enabled: bool, ids: Vec<String> },
    SetFpsCap { fps: i64, ids: Vec<String> },
    SetGroup { group: String, ids: Vec<String> },
    SetMain { on: bool, ids: Vec<String> },
    MakeFriends { ids: Vec<String> },
    FriendAct { id: String, user_id: i64, act: String },
    Reveal { field: String, id: String },
    TotpCode { id: String },
    TotpCheck { key: String },
    DeleteAccounts { ids: Vec<String> },
    CheckAccounts { ids: Vec<String> },
    SolveBotCheck { id: String },
    FaceChanged { user_id: i64 },
    SwitchServer { ids: Vec<String> },
    HideWindows { ids: Vec<String> },
    ShowWindows { ids: Vec<String> },
    /// An account's Roblox window shown if it is hidden, and brought to the front.
    FrontWindow { id: String },
    RefreshPresence,
    Copy { field: String, id: String },
    ResolveGame { input: String },
    SearchGames { query: String },
    GameIcons { universe_ids: Option<Vec<i64>> },
    GameLists,
    Servers { cursor: Option<String>, fewest: bool, place_id: i64 },
    GameDetails { place_id: i64 },
    GameSocialLinks { universe_id: i64, id: String },
    GameAccess { universe_id: i64, id: String },
    GameBuy { universe_id: i64, price: i64, id: String },
    OpenGameWiki { name: String },
    OpenGamePage { place_id: i64 },
    ServerRegions { place_id: i64, ids: Vec<String>, ask: Option<u64> },
    ServerFacts { place_id: i64, jobs: Vec<String>, ids: Vec<String> },
    GameCodes { name: String, universe: i64, place_id: i64 },
    LiveFeed { open: bool, id: String },
    FriendMoved { user_id: i64 },
    FriendServers { fresh: bool, friends_changed: bool, place_id: i64, ids: Vec<String> },
    PrivateServers { fresh: bool, place_id: i64, ids: Vec<String> },
    OpenGameServers { place_id: i64, id: String },
    GameCommunity { action: String, group_id: i64, id: String },
    OwnedServers { fresh: bool },
    PinGame { name: String, place_id: i64, universe_id: i64 },
    SaveServer { link: String, code: String, name: String, game_name: String, place_id: i64, universe_id: i64 },
    DeleteServer { id: String },
    CopyServerCode { id: String },
    Launch { ids: Vec<String>, app_only: bool, force: bool, place_input: String, job_id: String },
    CancelLaunch,
    SavePreset(PresetForm),
    DeletePreset { id: String },
    /// `ids`: only these of its accounts (none given: all).
    RunPreset { force: bool, id: String, ids: Vec<String> },
    ClosePreset { id: String },
    PresetDiscordTest { url: Option<String>, id: String },
    DuplicatePreset { id: String },
    SetPresetOrder { ids: Vec<String> },
    SetPresetSchedule { enabled: bool, id: String },
    PresetIcons,
    SaveMacro {
        #[serde(rename = "macro")]
        draft: crate::macro_doc::MacroDraft,
    },
    DeleteMacro { id: String },
    DuplicateMacro { id: String },
    MoveMacro { to: i64, id: String },
    RunMacro { id: String, account_ids: Option<Vec<String>> },
    StopMacros { account_id: String, trial: bool, id: String },
    MacroPicture { account_id: String },
    MacroTest {
        account_id: String,
        test: crate::macro_doc::TestDraft,
        #[serde(skip_serializing_if = "Option::is_none")]
        recorded_size: Option<RecordedSize>,
    },
    RecordMacro { account_id: String },
    StopRecording,
    ImportMacro,
    PickModFile,
    ExportMacro { id: String },
    ShowPanel { id: String },
    HidePanel { id: String },
    /// A macro setting's value; none when the call gave none.
    SetOption { id: String, name: String, value: Option<crate::macro_doc::OptVal> },
    EditOnGame {
        account_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<String>,
        #[serde(rename = "macro", skip_serializing_if = "Option::is_none")]
        draft: Option<crate::macro_doc::MacroDraft>,
    },
    PickOnGame { account_id: String },
    MacroRecovery { id: String, write: bool, data: Value },
    MacroContinue { id: String, step: bool },
    MacroTryRun {
        breaks: Vec<i32>,
        single: bool,
        account_id: String,
        #[serde(rename = "macro")]
        draft: crate::macro_doc::MacroDraft,
    },
    MacroTemplates,
    MacroWatch {
        account_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        macro_id: Option<String>,
        #[serde(rename = "macro", skip_serializing_if = "Option::is_none")]
        draft: Option<crate::macro_doc::MacroDraft>,
    },
    SetLaunchOrder { ids: Vec<String> },
    CloseAccounts { force: bool, ids: Vec<String> },
    CloseAll { force: bool },
    ArrangeWindows { monitor: i64 },
    SetSettings(SettingsPatch),
    SetRendering { gpu: bool },
    DisableTrayAutostart,
    RemoveRecent { place_id: i64 },
    OpenProfile { user_id: i64 },
    OpenRobloxPage { kind: String, id: String },
    OpenWebsite { page: String, place_id: i64, id: String },
    OpenAppeal { id: String },
    NotifyItem { text: String, key: String },
    OpenModPage { id: i64 },
    RestoreMods,
    OpenWebsiteBlank,
    OpenDataFolder,
    ShowPath { which: String },
    MonitorArea(MonitorAreaMsg),
    MonitorAct { id: String, what: String },
    MonitorLane { ids: Vec<String>, what: String },
    SetNotifications { enabled: bool, kind: Option<String> },
    SetDailySignInCheck { enabled: bool },
    SkipConfirm { key: String },
    ResetSkipConfirm,
    ToggleMini,
    Window { action: String },
    SetBackup { enabled: Option<bool>, folder: Option<String> },
    PickBackupFolder,
    OpenBackupFolder,
    BackupSuggestions,
    BackupNow,
    RestoreBackup,
    PickVault,
    CloseVaultPicker,
    SelectVault { id: String },
    AddVault,
    CancelAddVault,
    RenameVault { id: String, name: String },
    PickVaultPicture { id: String },
    ClearVaultPicture { id: String },
    RemoveVault { id: String },
    SetAskVault { enabled: bool },
    PickLauncher,
    RecapMonths,
    RecapPicture(RecapPictureAsk),
    Recap { month: Option<String> },
    /// Roblox's yearly Replay of every account, as far as it is known; asks Roblox for the rest.
    Replay,
    PlayStats { game: Option<String>, days: i64 },
    TodayStrips,
    Activity { account: Option<String>, group: Option<String>, limit: i64, offset: i64 },
    ExportActivity { account: Option<String>, group: Option<String> },
    FindPlayer { ids: Vec<String>, input: String },
    /// The selected accounts into the server a player was found in; `follow`: their rejoins follow that player
    /// (None leaves the remembered choice as it is).
    JoinServer { ids: Vec<String>, place_id: i64, job_id: String, force: bool, follow: Option<bool>, follow_user_id: i64, follow_name: String },
    ForgetPlayer { name: String },
    SetDiscord(DiscordPatch),
    SetDiscordPresence { enabled: bool },
    SetDiscordWebhook { url: String },
    SetRemote { enabled: bool },
    RemoteCode,
    RemoteAllow { id: Option<String>, allow: bool },
    RevealDiscordWebhook,
    DiscordTest,
    SetPhone { topic: Option<String>, enabled: Option<bool> },
    FeedCards,
    WikiGames { again: bool },
    GameLooks { places: Vec<i64> },
    PlayedGames,
    PlaySessions,
    ScreenTime { user_id: i64 },
    WikiGame { id: String },
    WikiOpen { url: String },
    WikiApi { q: Value, site: String },
    WikiFind { name: String },
    WikiAbout { url: String },
    WikiPick { id: String, site: String, img: Option<String>, name: String, place: i64, added: bool },
    WikiMark { site: String, title: String, game: String, list: String, on: bool },
    FeedFollow { game: String, on: bool },
    FeedRead { game: String },
    FeedSeen,
    /// A news feed's alert: `mode` "off", "all" or "words"; `words` the words it looks for (None keeps them).
    FeedAlert { game: String, mode: Option<String>, words: Option<Vec<String>> },
    FeedOpen { url: String },
    PhoneTest,
    DiscordSummaryNow,
    OpenReleaseNotes { version: String },
    HideRobloxClosed,
    MultiOnly { on: bool },
    UpdateRoblox,
    UpdateAndReopen,
    /// On Bloxkeep's own builds, within two days of a newer Roblox build: new windows open on the old build (`old`) or
    /// the new one.
    PickRobloxBuild { old: bool },
    OpenRobloxWatch,
    OpenGuide,
    OpenGitHub,
    OpenDiscord,
    OpenDiscordApp,
    FeedbackPreview(FeedbackAsk),
    SendFeedback(FeedbackAsk),
    RobloxSignIn { id: Option<String> },
    /// A shot's own: the page mock (ui/dev/mock.js) plays a theme video; the core knows no such command.
    DebugCustomTheme { picture: String, video: bool },
}

impl Cmd {
    /// A launch (Play, a preset, a join) as asked again: forced past its warnings, or not.
    pub fn forced(mut self, on: bool) -> Cmd {
        match &mut self {
            Cmd::Launch { force, .. } | Cmd::RunPreset { force, .. } | Cmd::JoinServer { force, .. } => *force = on,
            _ => {}
        }
        self
    }

    /// The command's name, as the core and its logs know it.
    pub fn name(&self) -> &'static str {
        match self {
            Cmd::GetState => "getState",
            Cmd::Console { .. } => "console",
            Cmd::ConsoleClear => "consoleClear",
            Cmd::KeepView { .. } => "keepView",
            Cmd::PageBusy { .. } => "pageBusy",
            Cmd::PageShown => "pageShown",
            Cmd::CheckUpdates => "checkUpdates",
            Cmd::ApplyUpdate => "applyUpdate",
            Cmd::UpdateAtLock { .. } => "updateAtLock",
            Cmd::SetAutoUpdate { .. } => "setAutoUpdate",
            Cmd::SetBetaUpdates { .. } => "setBetaUpdates",
            Cmd::SetCountOnline { .. } => "setCountOnline",
            Cmd::SetBoardName { .. } => "setBoardName",
            Cmd::CommunityNow => "communityNow",
            Cmd::WhatsNew => "whatsNew",
            Cmd::SeenWhatsNew => "seenWhatsNew",
            Cmd::SetLanguage { .. } => "setLanguage",
            Cmd::TryLanguage { .. } => "tryLanguage",
            Cmd::SetTheme { .. } => "setTheme",
            Cmd::SetSystemThemes { .. } => "setSystemThemes",
            Cmd::SetCustomTheme { .. } => "setCustomTheme",
            Cmd::PickThemePicture => "pickThemePicture",
            Cmd::ClearThemePicture => "clearThemePicture",
            Cmd::UseWallpaperEngine { .. } => "useWallpaperEngine",
            Cmd::SaveTheme { .. } => "saveTheme",
            Cmd::UseSavedTheme { .. } => "useSavedTheme",
            Cmd::DeleteSavedTheme { .. } => "deleteSavedTheme",
            Cmd::ExportTheme { .. } => "exportTheme",
            Cmd::ImportTheme => "importTheme",
            Cmd::SetCloseToTray { .. } => "setCloseToTray",
            Cmd::SetStartWithWindows { .. } => "setStartWithWindows",
            Cmd::SetHotkeys { .. } => "setHotkeys",
            Cmd::SetHideNames { .. } => "setHideNames",
            Cmd::CreateVault { .. } => "createVault",
            Cmd::Unlock { .. } => "unlock",
            Cmd::Lock => "lock",
            Cmd::ChangePassword { .. } => "changePassword",
            Cmd::AddViaBrowser { .. } => "addViaBrowser",
            Cmd::QuickLoginStart { .. } => "quickLoginStart",
            Cmd::QuickLoginPoll => "quickLoginPoll",
            Cmd::QuickLoginCancel => "quickLoginCancel",
            Cmd::LoginPassword { .. } => "loginPassword",
            Cmd::LoginFinish => "loginFinish",
            Cmd::LoginTwoStep { .. } => "loginTwoStep",
            Cmd::LoginTwoStepSend { .. } => "loginTwoStepSend",
            Cmd::LoginTwoStepCode => "loginTwoStepCode",
            Cmd::LoginCancel => "loginCancel",
            Cmd::LoginCaptcha => "loginCaptcha",
            Cmd::AddViaCookie { .. } => "addViaCookie",
            Cmd::VaultImportPick { .. } => "vaultImportPick",
            Cmd::ListImportOpen { .. } => "listImportOpen",
            Cmd::VaultImportOpen { .. } => "vaultImportOpen",
            Cmd::VaultImportApply { .. } => "vaultImportApply",
            Cmd::VaultImportCancel => "vaultImportCancel",
            Cmd::UpdateAccount { .. } => "updateAccount",
            Cmd::SetAutoRejoin { .. } => "setAutoRejoin",
            Cmd::CancelRejoin { .. } => "cancelRejoin",
            Cmd::SetUseRobloxConfig { .. } => "setUseRobloxConfig",
            Cmd::SetFpsCap { .. } => "setFpsCap",
            Cmd::SetGroup { .. } => "setGroup",
            Cmd::SetMain { .. } => "setMain",
            Cmd::MakeFriends { .. } => "makeFriends",
            Cmd::FriendAct { .. } => "friendAct",
            Cmd::Reveal { .. } => "reveal",
            Cmd::TotpCode { .. } => "totpCode",
            Cmd::TotpCheck { .. } => "totpCheck",
            Cmd::DeleteAccounts { .. } => "deleteAccounts",
            Cmd::CheckAccounts { .. } => "checkAccounts",
            Cmd::SolveBotCheck { .. } => "solveBotCheck",
            Cmd::FaceChanged { .. } => "faceChanged",
            Cmd::SwitchServer { .. } => "switchServer",
            Cmd::HideWindows { .. } => "hideWindows",
            Cmd::ShowWindows { .. } => "showWindows",
            Cmd::FrontWindow { .. } => "frontWindow",
            Cmd::RefreshPresence => "refreshPresence",
            Cmd::Copy { .. } => "copy",
            Cmd::ResolveGame { .. } => "resolveGame",
            Cmd::SearchGames { .. } => "searchGames",
            Cmd::GameIcons { .. } => "gameIcons",
            Cmd::GameLists => "gameLists",
            Cmd::Servers { .. } => "servers",
            Cmd::GameDetails { .. } => "gameDetails",
            Cmd::GameSocialLinks { .. } => "gameSocialLinks",
            Cmd::GameAccess { .. } => "gameAccess",
            Cmd::GameBuy { .. } => "gameBuy",
            Cmd::OpenGameWiki { .. } => "openGameWiki",
            Cmd::OpenGamePage { .. } => "openGamePage",
            Cmd::ServerRegions { .. } => "serverRegions",
            Cmd::ServerFacts { .. } => "serverFacts",
            Cmd::GameCodes { .. } => "gameCodes",
            Cmd::LiveFeed { .. } => "liveFeed",
            Cmd::FriendMoved { .. } => "friendMoved",
            Cmd::FriendServers { .. } => "friendServers",
            Cmd::PrivateServers { .. } => "privateServers",
            Cmd::OpenGameServers { .. } => "openGameServers",
            Cmd::GameCommunity { .. } => "gameCommunity",
            Cmd::OwnedServers { .. } => "ownedServers",
            Cmd::PinGame { .. } => "pinGame",
            Cmd::SaveServer { .. } => "saveServer",
            Cmd::DeleteServer { .. } => "deleteServer",
            Cmd::CopyServerCode { .. } => "copyServerCode",
            Cmd::Launch { .. } => "launch",
            Cmd::CancelLaunch => "cancelLaunch",
            Cmd::SavePreset(_) => "savePreset",
            Cmd::DeletePreset { .. } => "deletePreset",
            Cmd::RunPreset { .. } => "runPreset",
            Cmd::ClosePreset { .. } => "closePreset",
            Cmd::PresetDiscordTest { .. } => "presetDiscordTest",
            Cmd::DuplicatePreset { .. } => "duplicatePreset",
            Cmd::SetPresetOrder { .. } => "setPresetOrder",
            Cmd::SetPresetSchedule { .. } => "setPresetSchedule",
            Cmd::PresetIcons => "presetIcons",
            Cmd::SaveMacro { .. } => "saveMacro",
            Cmd::DeleteMacro { .. } => "deleteMacro",
            Cmd::DuplicateMacro { .. } => "duplicateMacro",
            Cmd::MoveMacro { .. } => "moveMacro",
            Cmd::RunMacro { .. } => "runMacro",
            Cmd::StopMacros { .. } => "stopMacros",
            Cmd::MacroPicture { .. } => "macroPicture",
            Cmd::MacroTest { .. } => "macroTest",
            Cmd::RecordMacro { .. } => "recordMacro",
            Cmd::StopRecording => "stopRecording",
            Cmd::ImportMacro => "importMacro",
            Cmd::PickModFile => "pickModFile",
            Cmd::ExportMacro { .. } => "exportMacro",
            Cmd::ShowPanel { .. } => "showPanel",
            Cmd::HidePanel { .. } => "hidePanel",
            Cmd::SetOption { .. } => "setOption",
            Cmd::EditOnGame { .. } => "editOnGame",
            Cmd::PickOnGame { .. } => "pickOnGame",
            Cmd::MacroRecovery { .. } => "macroRecovery",
            Cmd::MacroContinue { .. } => "macroContinue",
            Cmd::MacroTryRun { .. } => "macroTryRun",
            Cmd::MacroTemplates => "macroTemplates",
            Cmd::MacroWatch { .. } => "macroWatch",
            Cmd::SetLaunchOrder { .. } => "setLaunchOrder",
            Cmd::CloseAccounts { .. } => "closeAccounts",
            Cmd::CloseAll { .. } => "closeAll",
            Cmd::ArrangeWindows { .. } => "arrangeWindows",
            Cmd::SetSettings(_) => "setSettings",
            Cmd::SetRendering { .. } => "setRendering",
            Cmd::DisableTrayAutostart => "disableTrayAutostart",
            Cmd::RemoveRecent { .. } => "removeRecent",
            Cmd::OpenProfile { .. } => "openProfile",
            Cmd::OpenRobloxPage { .. } => "openRobloxPage",
            Cmd::OpenWebsite { .. } => "openWebsite",
            Cmd::OpenAppeal { .. } => "openAppeal",
            Cmd::NotifyItem { .. } => "notifyItem",
            Cmd::OpenModPage { .. } => "openModPage",
            Cmd::RestoreMods => "restoreMods",
            Cmd::OpenWebsiteBlank => "openWebsiteBlank",
            Cmd::OpenDataFolder => "openDataFolder",
            Cmd::ShowPath { .. } => "showPath",
            Cmd::MonitorArea(_) => "monitorArea",
            Cmd::MonitorAct { .. } => "monitorAct",
            Cmd::MonitorLane { .. } => "monitorLane",
            Cmd::SetNotifications { .. } => "setNotifications",
            Cmd::SetDailySignInCheck { .. } => "setDailySignInCheck",
            Cmd::SkipConfirm { .. } => "skipConfirm",
            Cmd::ResetSkipConfirm => "resetSkipConfirm",
            Cmd::ToggleMini => "toggleMini",
            Cmd::Window { .. } => "window",
            Cmd::SetBackup { .. } => "setBackup",
            Cmd::PickBackupFolder => "pickBackupFolder",
            Cmd::OpenBackupFolder => "openBackupFolder",
            Cmd::BackupSuggestions => "backupSuggestions",
            Cmd::BackupNow => "backupNow",
            Cmd::RestoreBackup => "restoreBackup",
            Cmd::PickVault => "pickVault",
            Cmd::CloseVaultPicker => "closeVaultPicker",
            Cmd::SelectVault { .. } => "selectVault",
            Cmd::AddVault => "addVault",
            Cmd::CancelAddVault => "cancelAddVault",
            Cmd::RenameVault { .. } => "renameVault",
            Cmd::PickVaultPicture { .. } => "pickVaultPicture",
            Cmd::ClearVaultPicture { .. } => "clearVaultPicture",
            Cmd::RemoveVault { .. } => "removeVault",
            Cmd::SetAskVault { .. } => "setAskVault",
            Cmd::PickLauncher => "pickLauncher",
            Cmd::RecapMonths => "recapMonths",
            Cmd::RecapPicture(_) => "recapPicture",
            Cmd::Recap { .. } => "recap",
            Cmd::Replay => "replay",
            Cmd::PlayStats { .. } => "playStats",
            Cmd::TodayStrips => "todayStrips",
            Cmd::Activity { .. } => "activity",
            Cmd::ExportActivity { .. } => "exportActivity",
            Cmd::FindPlayer { .. } => "findPlayer",
            Cmd::JoinServer { .. } => "joinServer",
            Cmd::ForgetPlayer { .. } => "forgetPlayer",
            Cmd::SetDiscord(_) => "setDiscord",
            Cmd::SetDiscordPresence { .. } => "setDiscordPresence",
            Cmd::SetDiscordWebhook { .. } => "setDiscordWebhook",
            Cmd::SetRemote { .. } => "setRemote",
            Cmd::RemoteCode => "remoteCode",
            Cmd::RemoteAllow { .. } => "remoteAllow",
            Cmd::RevealDiscordWebhook => "revealDiscordWebhook",
            Cmd::DiscordTest => "discordTest",
            Cmd::SetPhone { .. } => "setPhone",
            Cmd::FeedCards => "feedCards",
            Cmd::WikiGames { .. } => "wikiGames",
            Cmd::GameLooks { .. } => "gameLooks",
            Cmd::PlayedGames => "playedGames",
            Cmd::PlaySessions => "playSessions",
            Cmd::ScreenTime { .. } => "screenTime",
            Cmd::WikiGame { .. } => "wikiGame",
            Cmd::WikiOpen { .. } => "wikiOpen",
            Cmd::WikiApi { .. } => "wikiApi",
            Cmd::WikiFind { .. } => "wikiFind",
            Cmd::WikiAbout { .. } => "wikiAbout",
            Cmd::WikiPick { .. } => "wikiPick",
            Cmd::WikiMark { .. } => "wikiMark",
            Cmd::FeedFollow { .. } => "feedFollow",
            Cmd::FeedRead { .. } => "feedRead",
            Cmd::FeedSeen => "feedSeen",
            Cmd::FeedAlert { .. } => "feedAlert",
            Cmd::FeedOpen { .. } => "feedOpen",
            Cmd::PhoneTest => "phoneTest",
            Cmd::DiscordSummaryNow => "discordSummaryNow",
            Cmd::OpenReleaseNotes { .. } => "openReleaseNotes",
            Cmd::HideRobloxClosed => "hideRobloxClosed",
            Cmd::MultiOnly { .. } => "multiOnly",
            Cmd::UpdateRoblox => "updateRoblox",
            Cmd::UpdateAndReopen => "updateAndReopen",
            Cmd::PickRobloxBuild { .. } => "pickRobloxBuild",
            Cmd::OpenRobloxWatch => "openRobloxWatch",
            Cmd::OpenGuide => "openGuide",
            Cmd::OpenGitHub => "openGitHub",
            Cmd::OpenDiscord => "openDiscord",
            Cmd::OpenDiscordApp => "openDiscordApp",
            Cmd::FeedbackPreview(_) => "feedbackPreview",
            Cmd::SendFeedback(_) => "sendFeedback",
            Cmd::RobloxSignIn { .. } => "robloxSignIn",
            Cmd::DebugCustomTheme { .. } => "debugCustomTheme",
        }
    }

    /// A command read from its name and JSON arguments; None for a name that isn't a command.
    pub fn from_json(name: &str, a: &Value) -> Option<Cmd> {
        Some(match name {
            "getState" => Cmd::GetState,
            "console" => Cmd::Console { version: opt_u64(a, "version") },
            "consoleClear" => Cmd::ConsoleClear,
            "keepView" => Cmd::KeepView { view: text(a, "view"), restart: yes(a, "restart") },
            "pageBusy" => Cmd::PageBusy { busy: yes(a, "busy") },
            "pageShown" => Cmd::PageShown,
            "checkUpdates" => Cmd::CheckUpdates,
            "applyUpdate" => Cmd::ApplyUpdate,
            "updateAtLock" => Cmd::UpdateAtLock { go: yes(a, "go") },
            "setAutoUpdate" => Cmd::SetAutoUpdate { enabled: yes(a, "enabled") },
            "setBetaUpdates" => Cmd::SetBetaUpdates { enabled: yes(a, "enabled") },
            "setCountOnline" => Cmd::SetCountOnline { enabled: yes(a, "enabled") },
            "setBoardName" => Cmd::SetBoardName { name: text(a, "name") },
            "communityNow" => Cmd::CommunityNow,
            "whatsNew" => Cmd::WhatsNew,
            "seenWhatsNew" => Cmd::SeenWhatsNew,
            "setLanguage" => Cmd::SetLanguage { language: text(a, "language") },
            "tryLanguage" => Cmd::TryLanguage { language: text(a, "language") },
            "setTheme" => Cmd::SetTheme { theme: text(a, "theme") },
            "setSystemThemes" => Cmd::SetSystemThemes { light: text(a, "light"), dark: text(a, "dark") },
            "setCustomTheme" => Cmd::SetCustomTheme { background: text(a, "background"), accent: text(a, "accent"), fade: opt_i32(a, "fade"), blur: opt_i32(a, "blur") },
            "pickThemePicture" => Cmd::PickThemePicture,
            "clearThemePicture" => Cmd::ClearThemePicture,
            "useWallpaperEngine" => Cmd::UseWallpaperEngine { path: text(a, "path"), accent: text(a, "accent") },
            "saveTheme" => Cmd::SaveTheme { name: text(a, "name") },
            "useSavedTheme" => Cmd::UseSavedTheme { id: text(a, "id") },
            "deleteSavedTheme" => Cmd::DeleteSavedTheme { id: text(a, "id") },
            "exportTheme" => Cmd::ExportTheme { id: text(a, "id") },
            "importTheme" => Cmd::ImportTheme,
            "setCloseToTray" => Cmd::SetCloseToTray { enabled: yes(a, "enabled") },
            "setStartWithWindows" => Cmd::SetStartWithWindows { enabled: yes(a, "enabled") },
            "setHotkeys" => Cmd::SetHotkeys { enabled: yes(a, "enabled") },
            "setHideNames" => Cmd::SetHideNames { enabled: yes(a, "enabled") },
            "createVault" => Cmd::CreateVault { password: text(a, "password"), name: text(a, "name") },
            "unlock" => Cmd::Unlock { password: text(a, "password") },
            "lock" => Cmd::Lock,
            "changePassword" => Cmd::ChangePassword { current: text(a, "current"), next: text(a, "next") },
            "addViaBrowser" => Cmd::AddViaBrowser { create: yes(a, "create") },
            "quickLoginStart" => Cmd::QuickLoginStart { realm: text(a, "realm") },
            "quickLoginPoll" => Cmd::QuickLoginPoll,
            "quickLoginCancel" => Cmd::QuickLoginCancel,
            "loginPassword" => Cmd::LoginPassword { username: text(a, "username"), password: text(a, "password"), realm: text(a, "realm") },
            "loginFinish" => Cmd::LoginFinish,
            "loginTwoStep" => Cmd::LoginTwoStep { method: text(a, "method"), code: text(a, "code") },
            "loginTwoStepSend" => Cmd::LoginTwoStepSend { method: text(a, "method") },
            "loginTwoStepCode" => Cmd::LoginTwoStepCode,
            "loginCancel" => Cmd::LoginCancel,
            "loginCaptcha" => Cmd::LoginCaptcha,
            "addViaCookie" => Cmd::AddViaCookie { cookie: text(a, "cookie"), alias: text(a, "alias"), group: text(a, "group"), password: text(a, "password"), note: text(a, "note") },
            "vaultImportPick" => Cmd::VaultImportPick { from: text(a, "from") },
            "listImportOpen" => Cmd::ListImportOpen { text: text(a, "text") },
            "vaultImportOpen" => Cmd::VaultImportOpen { password: text(a, "password") },
            "vaultImportApply" => Cmd::VaultImportApply { token: text(a, "token"), keys: wholes(a, "keys"), presets: yes(a, "presets") },
            "vaultImportCancel" => Cmd::VaultImportCancel,
            "updateAccount" => Cmd::UpdateAccount { id: text(a, "id"), authenticator: opt_text(a, "authenticator"), cookie: opt_text(a, "cookie"), alias: opt_text(a, "alias"), group: text(a, "group"), note: text(a, "note"), password: opt_text(a, "password") },
            "setAutoRejoin" => Cmd::SetAutoRejoin { enabled: yes(a, "enabled"), ids: texts(a, "ids") },
            "cancelRejoin" => Cmd::CancelRejoin { id: text(a, "id") },
            "setUseRobloxConfig" => Cmd::SetUseRobloxConfig { enabled: yes(a, "enabled"), ids: texts(a, "ids") },
            "setFpsCap" => Cmd::SetFpsCap { fps: whole(a, "fps"), ids: texts(a, "ids") },
            "setGroup" => Cmd::SetGroup { group: text(a, "group"), ids: texts(a, "ids") },
            "setMain" => Cmd::SetMain { on: yes(a, "on"), ids: texts(a, "ids") },
            "makeFriends" => Cmd::MakeFriends { ids: texts(a, "ids") },
            "friendAct" => Cmd::FriendAct { id: text(a, "id"), user_id: whole(a, "userId"), act: text(a, "act") },
            "reveal" => Cmd::Reveal { field: text(a, "field"), id: text(a, "id") },
            "totpCode" => Cmd::TotpCode { id: text(a, "id") },
            "totpCheck" => Cmd::TotpCheck { key: text(a, "key") },
            "deleteAccounts" => Cmd::DeleteAccounts { ids: texts(a, "ids") },
            "checkAccounts" => Cmd::CheckAccounts { ids: texts(a, "ids") },
            "solveBotCheck" => Cmd::SolveBotCheck { id: text(a, "id") },
            "faceChanged" => Cmd::FaceChanged { user_id: whole(a, "userId") },
            "switchServer" => Cmd::SwitchServer { ids: texts(a, "ids") },
            "hideWindows" => Cmd::HideWindows { ids: texts(a, "ids") },
            "showWindows" => Cmd::ShowWindows { ids: texts(a, "ids") },
            "frontWindow" => Cmd::FrontWindow { id: text(a, "id") },
            "refreshPresence" => Cmd::RefreshPresence,
            "copy" => Cmd::Copy { field: text(a, "field"), id: text(a, "id") },
            "resolveGame" => Cmd::ResolveGame { input: text(a, "input") },
            "searchGames" => Cmd::SearchGames { query: text(a, "query") },
            "gameIcons" => Cmd::GameIcons { universe_ids: opt_wholes(a, "universeIds") },
            "gameLists" => Cmd::GameLists,
            "servers" => Cmd::Servers { cursor: opt_text(a, "cursor"), fewest: yes(a, "fewest"), place_id: whole(a, "placeId") },
            "gameDetails" => Cmd::GameDetails { place_id: whole(a, "placeId") },
            "gameSocialLinks" => Cmd::GameSocialLinks { universe_id: whole(a, "universeId"), id: text(a, "id") },
            "gameAccess" => Cmd::GameAccess { universe_id: whole(a, "universeId"), id: text(a, "id") },
            "gameBuy" => Cmd::GameBuy { universe_id: whole(a, "universeId"), price: whole(a, "price"), id: text(a, "id") },
            "openGameWiki" => Cmd::OpenGameWiki { name: text(a, "name") },
            "openGamePage" => Cmd::OpenGamePage { place_id: whole(a, "placeId") },
            "serverRegions" => Cmd::ServerRegions { place_id: whole(a, "placeId"), ids: texts(a, "ids"), ask: opt_u64(a, "ask") },
            "serverFacts" => Cmd::ServerFacts { place_id: whole(a, "placeId"), jobs: texts(a, "jobs"), ids: texts(a, "ids") },
            "gameCodes" => Cmd::GameCodes { name: text(a, "name"), universe: whole(a, "universe"), place_id: whole(a, "placeId") },
            "liveFeed" => Cmd::LiveFeed { open: yes(a, "open"), id: text(a, "id") },
            "friendMoved" => Cmd::FriendMoved { user_id: whole(a, "userId") },
            "friendServers" => Cmd::FriendServers { fresh: yes(a, "fresh"), friends_changed: yes(a, "friendsChanged"), place_id: whole(a, "placeId"), ids: texts(a, "ids") },
            "privateServers" => Cmd::PrivateServers { fresh: yes(a, "fresh"), place_id: whole(a, "placeId"), ids: texts(a, "ids") },
            "openGameServers" => Cmd::OpenGameServers { place_id: whole(a, "placeId"), id: text(a, "id") },
            "gameCommunity" => Cmd::GameCommunity { action: text(a, "action"), group_id: whole(a, "groupId"), id: text(a, "id") },
            "ownedServers" => Cmd::OwnedServers { fresh: yes(a, "fresh") },
            "pinGame" => Cmd::PinGame { name: text(a, "name"), place_id: whole(a, "placeId"), universe_id: whole(a, "universeId") },
            "saveServer" => Cmd::SaveServer { link: text(a, "link"), code: text(a, "code"), name: text(a, "name"), game_name: text(a, "gameName"), place_id: whole(a, "placeId"), universe_id: whole(a, "universeId") },
            "deleteServer" => Cmd::DeleteServer { id: text(a, "id") },
            "copyServerCode" => Cmd::CopyServerCode { id: text(a, "id") },
            "launch" => Cmd::Launch { ids: texts(a, "ids"), app_only: yes(a, "appOnly"), force: yes(a, "force"), place_input: text(a, "placeInput"), job_id: text(a, "jobId") },
            "cancelLaunch" => Cmd::CancelLaunch,
            "savePreset" => Cmd::SavePreset(PresetForm::from_json(a)),
            "deletePreset" => Cmd::DeletePreset { id: text(a, "id") },
            "runPreset" => Cmd::RunPreset { force: yes(a, "force"), id: text(a, "id"), ids: texts(a, "ids") },
            "closePreset" => Cmd::ClosePreset { id: text(a, "id") },
            "presetDiscordTest" => Cmd::PresetDiscordTest { url: opt_text(a, "url"), id: text(a, "id") },
            "duplicatePreset" => Cmd::DuplicatePreset { id: text(a, "id") },
            "setPresetOrder" => Cmd::SetPresetOrder { ids: texts(a, "ids") },
            "setPresetSchedule" => Cmd::SetPresetSchedule { enabled: yes(a, "enabled"), id: text(a, "id") },
            "presetIcons" => Cmd::PresetIcons,
            "saveMacro" => Cmd::SaveMacro { draft: raw(a, "macro").into() },
            "deleteMacro" => Cmd::DeleteMacro { id: text(a, "id") },
            "duplicateMacro" => Cmd::DuplicateMacro { id: text(a, "id") },
            "moveMacro" => Cmd::MoveMacro { to: whole(a, "to"), id: text(a, "id") },
            "runMacro" => Cmd::RunMacro { id: text(a, "id"), account_ids: opt_texts(a, "accountIds") },
            "stopMacros" => Cmd::StopMacros { account_id: text(a, "accountId"), trial: yes(a, "trial"), id: text(a, "id") },
            "macroPicture" => Cmd::MacroPicture { account_id: text(a, "accountId") },
            "macroTest" => Cmd::MacroTest {
                account_id: text(a, "accountId"),
                test: raw(a, "test").into(),
                recorded_size: field(a, "recordedSize").filter(|s| s.is_object()).map(|s| RecordedSize { w: opt_i32(s, "w"), h: opt_i32(s, "h") }),
            },
            "recordMacro" => Cmd::RecordMacro { account_id: text(a, "accountId") },
            "stopRecording" => Cmd::StopRecording,
            "importMacro" => Cmd::ImportMacro,
            "pickModFile" => Cmd::PickModFile,
            "exportMacro" => Cmd::ExportMacro { id: text(a, "id") },
            "showPanel" => Cmd::ShowPanel { id: text(a, "id") },
            "hidePanel" => Cmd::HidePanel { id: text(a, "id") },
            "setOption" => Cmd::SetOption { id: text(a, "id"), name: text(a, "name"), value: field(a, "value").filter(|v| !v.is_null()).and_then(|v| serde_json::from_value(v.clone()).ok()) },
            "editOnGame" => Cmd::EditOnGame { account_id: opt_text(a, "accountId"), id: opt_text(a, "id"), draft: macro_draft(a) },
            "pickOnGame" => Cmd::PickOnGame { account_id: text(a, "accountId") },
            "macroRecovery" => Cmd::MacroRecovery { id: text(a,"id"), write: yes(a,"write"), data: raw(a,"data") },
            "macroContinue" => Cmd::MacroContinue { id: text(a,"id"), step: yes(a,"step") },
            "macroTryRun" => Cmd::MacroTryRun { breaks: serde_json::from_value(raw(a,"breaks")).unwrap_or_default(), single: yes(a,"single"), account_id: text(a, "accountId"), draft: raw(a, "macro").into() },
            "macroTemplates" => Cmd::MacroTemplates,
            "macroWatch" => Cmd::MacroWatch { account_id: opt_text(a, "accountId"), macro_id: opt_text(a, "macroId"), draft: macro_draft(a) },
            "setLaunchOrder" => Cmd::SetLaunchOrder { ids: texts(a, "ids") },
            "closeAccounts" => Cmd::CloseAccounts { force: yes(a, "force"), ids: texts(a, "ids") },
            "closeAll" => Cmd::CloseAll { force: yes(a, "force") },
            "arrangeWindows" => Cmd::ArrangeWindows { monitor: whole(a, "monitor") },
            "setSettings" => Cmd::SetSettings(SettingsPatch::from_json(a)),
            "setRendering" => Cmd::SetRendering { gpu: yes(a, "gpu") },
            "disableTrayAutostart" => Cmd::DisableTrayAutostart,
            "removeRecent" => Cmd::RemoveRecent { place_id: whole(a, "placeId") },
            "openProfile" => Cmd::OpenProfile { user_id: whole(a, "userId") },
            "openRobloxPage" => Cmd::OpenRobloxPage { kind: text(a, "kind"), id: num_text(a, "id") },
            "openWebsite" => Cmd::OpenWebsite { page: text(a, "page"), place_id: whole(a, "placeId"), id: text(a, "id") },
            "openAppeal" => Cmd::OpenAppeal { id: text(a, "id") },
            "notifyItem" => Cmd::NotifyItem { text: text(a, "text"), key: text(a, "key") },
            "openModPage" => Cmd::OpenModPage { id: whole(a, "id") },
            "restoreMods" => Cmd::RestoreMods,
            "openWebsiteBlank" => Cmd::OpenWebsiteBlank,
            "openDataFolder" => Cmd::OpenDataFolder,
            "showPath" => Cmd::ShowPath { which: text(a, "which") },
            "monitorArea" => Cmd::MonitorArea(MonitorAreaMsg::from_json(a)),
            "monitorAct" => Cmd::MonitorAct { id: text(a, "id"), what: text(a, "what") },
            "monitorLane" => Cmd::MonitorLane { ids: texts(a, "ids"), what: text(a, "what") },
            "setNotifications" => Cmd::SetNotifications { enabled: yes(a, "enabled"), kind: opt_text(a, "kind") },
            "setDailySignInCheck" => Cmd::SetDailySignInCheck { enabled: yes(a, "enabled") },
            "skipConfirm" => Cmd::SkipConfirm { key: text(a, "key") },
            "resetSkipConfirm" => Cmd::ResetSkipConfirm,
            "toggleMini" => Cmd::ToggleMini,
            "window" => Cmd::Window { action: text(a, "action") },
            "setBackup" => Cmd::SetBackup { enabled: opt_yes(a, "enabled"), folder: opt_text(a, "folder") },
            "pickBackupFolder" => Cmd::PickBackupFolder,
            "openBackupFolder" => Cmd::OpenBackupFolder,
            "backupSuggestions" => Cmd::BackupSuggestions,
            "backupNow" => Cmd::BackupNow,
            "restoreBackup" => Cmd::RestoreBackup,
            "pickVault" => Cmd::PickVault,
            "closeVaultPicker" => Cmd::CloseVaultPicker,
            "selectVault" => Cmd::SelectVault { id: text(a, "id") },
            "addVault" => Cmd::AddVault,
            "cancelAddVault" => Cmd::CancelAddVault,
            "renameVault" => Cmd::RenameVault { id: text(a, "id"), name: text(a, "name") },
            "pickVaultPicture" => Cmd::PickVaultPicture { id: text(a, "id") },
            "clearVaultPicture" => Cmd::ClearVaultPicture { id: text(a, "id") },
            "removeVault" => Cmd::RemoveVault { id: text(a, "id") },
            "setAskVault" => Cmd::SetAskVault { enabled: yes(a, "enabled") },
            "pickLauncher" => Cmd::PickLauncher,
            "recapMonths" => Cmd::RecapMonths,
            "recapPicture" => Cmd::RecapPicture(RecapPictureAsk::from_json(a)),
            "recap" => Cmd::Recap { month: opt_text(a, "month") },
            "replay" => Cmd::Replay,
            "playStats" => Cmd::PlayStats { game: opt_text(a, "game"), days: whole(a, "days") },
            "todayStrips" => Cmd::TodayStrips,
            "activity" => Cmd::Activity { account: opt_text(a, "account"), group: opt_text(a, "group"), limit: whole(a, "limit"), offset: whole(a, "offset") },
            "exportActivity" => Cmd::ExportActivity { account: opt_text(a, "account"), group: opt_text(a, "group") },
            "findPlayer" => Cmd::FindPlayer { ids: texts(a, "ids"), input: text(a, "input") },
            "joinServer" => Cmd::JoinServer {
                ids: texts(a, "ids"),
                place_id: num_or_zero(a, "placeId").unwrap_or(0),
                job_id: text(a, "jobId"),
                force: yes(a, "force"),
                follow: opt_yes(a, "follow"),
                follow_user_id: num_or_zero(a, "followUserId").unwrap_or(0),
                follow_name: text(a, "followName"),
            },
            "forgetPlayer" => Cmd::ForgetPlayer { name: text(a, "name") },
            "setDiscord" => Cmd::SetDiscord(DiscordPatch::from_json(a)),
            "setDiscordPresence" => Cmd::SetDiscordPresence { enabled: yes(a, "enabled") },
            "setDiscordWebhook" => Cmd::SetDiscordWebhook { url: text(a, "url") },
            "setRemote" => Cmd::SetRemote { enabled: yes(a, "enabled") },
            "remoteCode" => Cmd::RemoteCode,
            "remoteAllow" => Cmd::RemoteAllow { id: opt_text(a, "id"), allow: yes(a, "allow") },
            "revealDiscordWebhook" => Cmd::RevealDiscordWebhook,
            "discordTest" => Cmd::DiscordTest,
            "setPhone" => Cmd::SetPhone { topic: opt_text(a, "topic"), enabled: opt_yes(a, "enabled") },
            "feedCards" => Cmd::FeedCards,
            "wikiGames" => Cmd::WikiGames { again: yes(a, "again") },
            "gameLooks" => Cmd::GameLooks { places: wholes(a, "places") },
            "playedGames" => Cmd::PlayedGames,
            "playSessions" => Cmd::PlaySessions,
            "screenTime" => Cmd::ScreenTime { user_id: whole(a, "userId") },
            "wikiGame" => Cmd::WikiGame { id: text(a, "id") },
            "wikiOpen" => Cmd::WikiOpen { url: text(a, "url") },
            "wikiApi" => Cmd::WikiApi { q: raw(a, "q"), site: text(a, "site") },
            "wikiFind" => Cmd::WikiFind { name: text(a, "name") },
            "wikiAbout" => Cmd::WikiAbout { url: text(a, "url") },
            "wikiPick" => Cmd::WikiPick { id: text(a, "id"), site: text(a, "site"), img: opt_text(a, "img"), name: text(a, "name"), place: whole(a, "place"), added: yes(a, "added") },
            "wikiMark" => Cmd::WikiMark { site: text(a, "site"), title: text(a, "title"), game: text(a, "game"), list: text(a, "list"), on: yes(a, "on") },
            "feedFollow" => Cmd::FeedFollow { game: text(a, "game"), on: yes(a, "on") },
            "feedRead" => Cmd::FeedRead { game: text(a, "game") },
            "feedSeen" => Cmd::FeedSeen,
            "feedAlert" => Cmd::FeedAlert { game: text(a, "game"), mode: opt_text(a, "mode"), words: alert_words(a) },
            "feedOpen" => Cmd::FeedOpen { url: text(a, "url") },
            "phoneTest" => Cmd::PhoneTest,
            "discordSummaryNow" => Cmd::DiscordSummaryNow,
            "openReleaseNotes" => Cmd::OpenReleaseNotes { version: text(a, "version") },
            "hideRobloxClosed" => Cmd::HideRobloxClosed,
            "multiOnly" => Cmd::MultiOnly { on: yes(a, "on") },
            "updateRoblox" => Cmd::UpdateRoblox,
            "updateAndReopen" => Cmd::UpdateAndReopen,
            "pickRobloxBuild" => Cmd::PickRobloxBuild { old: yes(a, "old") },
            "openRobloxWatch" => Cmd::OpenRobloxWatch,
            "openGuide" => Cmd::OpenGuide,
            "openGitHub" => Cmd::OpenGitHub,
            "openDiscord" => Cmd::OpenDiscord,
            "openDiscordApp" => Cmd::OpenDiscordApp,
            "feedbackPreview" => Cmd::FeedbackPreview(FeedbackAsk::from_json(a)),
            "sendFeedback" => Cmd::SendFeedback(FeedbackAsk::from_json(a)),
            "robloxSignIn" => Cmd::RobloxSignIn { id: opt_text(a, "id") },
            "debugCustomTheme" => Cmd::DebugCustomTheme { picture: text(a, "picture"), video: yes(a, "video") },
            _ => return None,
        })
    }
}

/// Every command's name.
pub const NAMES: &[&str] = &[
    "getState",
    "console",
    "consoleClear",
    "keepView",
    "pageBusy",
    "pageShown",
    "checkUpdates",
    "applyUpdate",
    "updateAtLock",
    "setAutoUpdate",
    "setBetaUpdates",
    "setCountOnline",
    "setBoardName",
    "communityNow",
    "whatsNew",
    "seenWhatsNew",
    "setLanguage",
    "tryLanguage",
    "setTheme",
    "setSystemThemes",
    "setCustomTheme",
    "pickThemePicture",
    "clearThemePicture",
    "useWallpaperEngine",
    "saveTheme",
    "useSavedTheme",
    "deleteSavedTheme",
    "exportTheme",
    "importTheme",
    "setCloseToTray",
    "setStartWithWindows",
    "setHotkeys",
    "setHideNames",
    "createVault",
    "unlock",
    "lock",
    "changePassword",
    "addViaBrowser",
    "quickLoginStart",
    "quickLoginPoll",
    "quickLoginCancel",
    "loginPassword",
    "loginFinish",
    "loginTwoStep",
    "loginTwoStepSend",
    "loginTwoStepCode",
    "loginCancel",
    "loginCaptcha",
    "addViaCookie",
    "vaultImportPick",
    "listImportOpen",
    "vaultImportOpen",
    "vaultImportApply",
    "vaultImportCancel",
    "updateAccount",
    "setAutoRejoin",
    "cancelRejoin",
    "setUseRobloxConfig",
    "setFpsCap",
    "setGroup",
    "setMain",
    "makeFriends",
    "friendAct",
    "reveal",
    "totpCode",
    "totpCheck",
    "deleteAccounts",
    "checkAccounts",
    "solveBotCheck",
    "faceChanged",
    "switchServer",
    "hideWindows",
    "showWindows",
    "refreshPresence",
    "copy",
    "resolveGame",
    "searchGames",
    "gameIcons",
    "gameLists",
    "servers",
    "gameDetails",
    "gameSocialLinks",
    "gameAccess",
    "gameBuy",
    "openGameWiki",
    "openGamePage",
    "serverRegions",
    "serverFacts",
    "gameCodes",
    "liveFeed",
    "friendMoved",
    "friendServers",
    "privateServers",
    "openGameServers",
    "gameCommunity",
    "ownedServers",
    "pinGame",
    "saveServer",
    "deleteServer",
    "copyServerCode",
    "launch",
    "cancelLaunch",
    "savePreset",
    "deletePreset",
    "runPreset",
    "closePreset",
    "presetDiscordTest",
    "duplicatePreset",
    "setPresetOrder",
    "setPresetSchedule",
    "presetIcons",
    "saveMacro",
    "deleteMacro",
    "duplicateMacro",
    "moveMacro",
    "runMacro",
    "stopMacros",
    "macroPicture",
    "macroTest",
    "recordMacro",
    "stopRecording",
    "importMacro",
    "pickModFile",
    "exportMacro",
    "showPanel",
    "hidePanel",
    "setOption",
    "editOnGame",
    "pickOnGame",
    "macroTryRun",
    "macroTemplates",
    "macroWatch",
    "setLaunchOrder",
    "closeAccounts",
    "closeAll",
    "arrangeWindows",
    "setSettings",
    "setRendering",
    "disableTrayAutostart",
    "removeRecent",
    "openProfile",
    "openRobloxPage",
    "openWebsite",
    "openAppeal",
    "notifyItem",
    "openModPage",
    "restoreMods",
    "openWebsiteBlank",
    "openDataFolder",
    "showPath",
    "monitorArea",
    "monitorAct",
    "monitorLane",
    "setNotifications",
    "setDailySignInCheck",
    "skipConfirm",
    "resetSkipConfirm",
    "toggleMini",
    "window",
    "setBackup",
    "pickBackupFolder",
    "openBackupFolder",
    "backupSuggestions",
    "backupNow",
    "restoreBackup",
    "pickVault",
    "closeVaultPicker",
    "selectVault",
    "addVault",
    "cancelAddVault",
    "renameVault",
    "pickVaultPicture",
    "clearVaultPicture",
    "removeVault",
    "setAskVault",
    "pickLauncher",
    "recapMonths",
    "recapPicture",
    "recap",
    "replay",
    "playStats",
    "todayStrips",
    "activity",
    "exportActivity",
    "findPlayer",
    "joinServer",
    "forgetPlayer",
    "setDiscord",
    "setDiscordPresence",
    "setDiscordWebhook",
    "setRemote",
    "remoteCode",
    "remoteAllow",
    "revealDiscordWebhook",
    "discordTest",
    "setPhone",
    "feedCards",
    "wikiGames",
    "gameLooks",
    "playedGames",
    "playSessions",
    "screenTime",
    "wikiGame",
    "wikiOpen",
    "wikiApi",
    "wikiFind",
    "wikiAbout",
    "wikiPick",
    "wikiMark",
    "feedFollow",
    "feedRead",
    "feedSeen",
    "feedAlert",
    "feedOpen",
    "phoneTest",
    "discordSummaryNow",
    "openReleaseNotes",
    "hideRobloxClosed",
    "multiOnly",
    "updateRoblox",
    "updateAndReopen",
    "openRobloxWatch",
    "openGuide",
    "openGitHub",
    "openDiscord",
    "openDiscordApp",
    "feedbackPreview",
    "sendFeedback",
    "robloxSignIn",
    "debugCustomTheme",
];


fn field<'a>(a: &'a Value, k: &str) -> Option<&'a Value> {
    a.as_object().and_then(|o| o.get(k))
}
fn text(a: &Value, k: &str) -> String {
    opt_text(a, k).unwrap_or_default()
}
fn opt_text(a: &Value, k: &str) -> Option<String> {
    field(a, k).and_then(Value::as_str).map(str::to_string)
}
/// True only for a JSON true.
fn yes(a: &Value, k: &str) -> bool {
    field(a, k).and_then(Value::as_bool) == Some(true)
}
fn opt_yes(a: &Value, k: &str) -> Option<bool> {
    field(a, k).and_then(Value::as_bool)
}
/// A whole number that fits an i64, else 0 (1.5 is not one).
fn whole(a: &Value, k: &str) -> i64 {
    field(a, k).and_then(Value::as_i64).unwrap_or(0)
}
fn opt_i32(a: &Value, k: &str) -> Option<i32> {
    field(a, k).and_then(Value::as_i64).and_then(|v| i32::try_from(v).ok())
}
fn opt_u64(a: &Value, k: &str) -> Option<u64> {
    field(a, k).and_then(Value::as_u64)
}
/// A list's strings, in order; an entry that isn't one is left out.
fn texts(a: &Value, k: &str) -> Vec<String> {
    opt_texts(a, k).unwrap_or_default()
}
fn opt_texts(a: &Value, k: &str) -> Option<Vec<String>> {
    field(a, k).and_then(Value::as_array).map(|l| l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
}
fn wholes(a: &Value, k: &str) -> Vec<i64> {
    opt_wholes(a, k).unwrap_or_default()
}
fn opt_wholes(a: &Value, k: &str) -> Option<Vec<i64>> {
    field(a, k).and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_i64).collect())
}
/// A feed alert's words: a list, or text with the words between commas, semicolons or lines.
fn alert_words(a: &Value) -> Option<Vec<String>> {
    match field(a, "words") {
        Some(Value::Array(l)) => Some(l.iter().filter_map(|w| w.as_str().map(str::to_string)).collect()),
        Some(Value::String(t)) => Some(split_words(t)),
        _ => None,
    }
}

/// Words typed in one box, between commas, semicolons or lines.
pub fn split_words(text: &str) -> Vec<String> {
    text.split([',', '\n', ';']).map(str::to_string).collect()
}

/// An absent or malformed draft lets the overlay and watch use the saved macro instead.
fn macro_draft(a: &Value) -> Option<crate::macro_doc::MacroDraft> {
    field(a, "macro").filter(|v| v.is_object()).cloned().map(Into::into)
}

/// The window the test's picture was cut from. A missing width means no scaling.
#[derive(Clone, Debug, Serialize)]
pub struct RecordedSize {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub w: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub h: Option<i32>,
}

fn raw(a: &Value, k: &str) -> Value {
    field(a, k).cloned().unwrap_or(Value::Null)
}
/// A number or its digits as text, as text.
fn num_text(a: &Value, k: &str) -> String {
    match field(a, k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

/// setSettings: only the settings given change; the rest stay as they are.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_place_input: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_job_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own_roblox_links: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rename_windows: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_pictures: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taskbar_groups: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_layout: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_width: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_height: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch_via: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_warnings: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anti_afk: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_solve_captcha: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anti_afk_minutes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anti_afk_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roblox_config: Option<RobloxConfigPatch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clean_areas: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_clean_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_clean_every: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trim_background: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mute_background: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_update_roblox: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roblox_update_when: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roblox_hold_hours: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub executor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub executor_waits: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fast_flags: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hop_above_players: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hop_interval_minutes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ram_limit_mb: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ram_limit_open: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_limit: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu_total: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restart_above_mb: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split_cores: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rejoin_wait_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rejoin_same_server: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launch_delay_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_lock_minutes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multi_instance: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multi_windowed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multi_tile: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub close_after_leave: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_join: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maximize_on_open: Option<bool>,
}

/// The Roblox settings given to accounts (robloxConfig), only those given.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RobloxConfigPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graphics: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<i64>,
}

pub const HOP_INTERVAL_MINUTES: [i32; 6] = [0, 5, 10, 20, 30, 60];

impl SettingsPatch {
    /// Read leniently from the wire: a key of the wrong kind is left out, as the core always did.
    pub fn from_json(a: &Value) -> SettingsPatch {
        SettingsPatch {
            last_place_input: opt_text(a, "lastPlaceInput"),
            last_job_id: opt_text(a, "lastJobId"),
            layout: opt_text(a, "layout"),
            sort: opt_text(a, "sort"),
            own_roblox_links: opt_yes(a, "ownRobloxLinks"),
            rename_windows: opt_yes(a, "renameWindows"),
            window_pictures: opt_yes(a, "windowPictures"),
            taskbar_groups: opt_text(a, "taskbarGroups"),
            window_layout: opt_text(a, "windowLayout"),
            window_width: opt_i32(a, "windowWidth"),
            window_height: opt_i32(a, "windowHeight"),
            launch_via: opt_text(a, "launchVia"),
            memory_warnings: opt_yes(a, "memoryWarnings"),
            anti_afk: opt_yes(a, "antiAfk"),
            auto_solve_captcha: opt_yes(a, "autoSolveCaptcha"),
            anti_afk_minutes: opt_whole(a, "antiAfkMinutes"),
            anti_afk_key: opt_text(a, "antiAfkKey"),
            roblox_config: opt_rc(a, "robloxConfig"),
            clean_areas: opt_u64(a, "cleanAreas"),
            auto_clean_at: opt_whole(a, "autoCleanAt"),
            auto_clean_every: opt_whole(a, "autoCleanEvery"),
            trim_background: opt_yes(a, "trimBackground"),
            mute_background: opt_yes(a, "muteBackground"),
            auto_update_roblox: opt_yes(a, "autoUpdateRoblox"),
            roblox_update_when: opt_text(a, "robloxUpdateWhen"),
            roblox_hold_hours: opt_u64(a, "robloxHoldHours").and_then(|v| u32::try_from(v).ok()),
            executor: opt_text(a, "executor"),
            executor_waits: opt_yes(a, "executorWaits"),
            fast_flags: opt_yes(a, "fastFlags"),
            hop_above_players: num_or_zero(a, "hopAbovePlayers"),
            hop_interval_minutes: num_or_zero(a, "hopIntervalMinutes"),
            ram_limit_mb: num_or_zero(a, "ramLimitMb"),
            ram_limit_open: opt_yes(a, "ramLimitOpen"),
            cpu_limit: num_or_zero(a, "cpuLimit"),
            cpu_total: num_or_zero(a, "cpuTotal"),
            restart_above_mb: num_or_zero(a, "restartAboveMb"),
            split_cores: opt_yes(a, "splitCores"),
            rejoin_wait_seconds: num_or_zero(a, "rejoinWaitSeconds"),
            rejoin_same_server: opt_yes(a, "rejoinSameServer"),
            launch_delay_seconds: num_or_zero(a, "launchDelaySeconds"),
            auto_lock_minutes: num_or_zero(a, "autoLockMinutes"),
            multi_instance: opt_yes(a, "multiInstance"),
            multi_windowed: opt_yes(a, "multiWindowed"),
            multi_tile: opt_yes(a, "multiTile"),
            close_after_leave: opt_yes(a, "closeAfterLeave"),
            on_join: opt_text(a, "onJoin"),
            maximize_on_open: opt_yes(a, "maximizeOnOpen"),
        }
    }
    pub fn is_empty(&self) -> bool {
        *self == SettingsPatch::default()
    }
    /// Only what is sent while typing in the game box or on a list-look change: just remembered, nothing else done.
    pub fn quick(&self) -> bool {
        let looks = SettingsPatch { last_place_input: self.last_place_input.clone(), last_job_id: self.last_job_id.clone(), layout: self.layout.clone(), sort: self.sort.clone(), ..Default::default() };
        !self.is_empty() && *self == looks
    }
}

impl RobloxConfigPatch {
    pub fn from_json(a: &Value) -> RobloxConfigPatch {
        RobloxConfigPatch {
            mode: opt_text(a, "mode"),
            graphics: num_or_zero(a, "graphics"),
            fps: num_or_zero(a, "fps"),
            volume: num_or_zero(a, "volume"),
        }
    }
}

/// Any number: its whole value, 0 when it has a fraction or is too big (as the core read numbers); None when not a number.
fn num_or_zero(a: &Value, k: &str) -> Option<i64> {
    field(a, k).filter(|v| v.is_number()).map(|v| v.as_i64().unwrap_or(0))
}
fn opt_whole(a: &Value, k: &str) -> Option<i64> {
    field(a, k).and_then(Value::as_i64)
}
fn opt_rc(a: &Value, k: &str) -> Option<RobloxConfigPatch> {
    field(a, k).filter(|v| v.is_object()).map(RobloxConfigPatch::from_json)
}

/// setDiscord: only the Discord settings given change; each is checked before anything is kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_parts: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_days: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_weekday: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board_minutes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event: Option<DiscordEventSwitch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ping: Option<DiscordPingPick>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_accounts: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_names: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_daily: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_daily_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_weekly: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_weekly_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_after_schedule: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quiet: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quiet_from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quiet_to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board: Option<bool>,
}

/// One notification kind switched on or off.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DiscordEventSwitch {
    pub kind: String,
    pub enabled: bool,
}

/// Who a notification kind (or "summary") pings: "" or "none" for nobody, a user id, or "role:<id>".
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DiscordPingPick {
    pub kind: String,
    pub value: String,
}

impl DiscordPatch {
    /// Read leniently from the wire: a key of the wrong kind is left out, as the core always did.
    pub fn from_json(a: &Value) -> DiscordPatch {
        DiscordPatch {
            enabled: opt_yes(a, "enabled"),
            username: opt_text(a, "username"),
            avatar_url: opt_text(a, "avatarUrl"),
            language: opt_text(a, "language"),
            style: opt_text(a, "style"),
            summary_parts: opt_texts(a, "summaryParts"),
            summary_days: num_or_zero(a, "summaryDays"),
            summary_weekday: num_or_zero(a, "summaryWeekday"),
            board_minutes: num_or_zero(a, "boardMinutes"),
            event: opt_event(a, "event"),
            ping: opt_ping(a, "ping"),
            summary_accounts: opt_texts(a, "summaryAccounts"),
            hide_names: opt_yes(a, "hideNames"),
            summary_daily: opt_yes(a, "summaryDaily"),
            summary_daily_time: opt_text(a, "summaryDailyTime"),
            summary_weekly: opt_yes(a, "summaryWeekly"),
            summary_weekly_time: opt_text(a, "summaryWeeklyTime"),
            summary_after_schedule: opt_yes(a, "summaryAfterSchedule"),
            quiet: opt_yes(a, "quiet"),
            quiet_from: opt_text(a, "quietFrom"),
            quiet_to: opt_text(a, "quietTo"),
            board: opt_yes(a, "board"),
        }
    }
}

fn opt_event(a: &Value, k: &str) -> Option<DiscordEventSwitch> {
    field(a, k).filter(|v| v.is_object()).map(|e| DiscordEventSwitch { kind: text(e, "kind"), enabled: yes(e, "enabled") })
}
fn opt_ping(a: &Value, k: &str) -> Option<DiscordPingPick> {
    field(a, k).filter(|v| v.is_object()).map(|p| DiscordPingPick { kind: text(p, "kind"), value: text(p, "value") })
}

/// Where the Roblox tab's live pictures go in the window (CSS pixels), or that it isn't showing.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum MonitorAreaMsg {
    Shown(MonitorShown),
    Hidden { hidden: bool },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct MonitorShown {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    pub pictures: Vec<MonitorBox>,
}

/// One window's picture: its window handle as text, and its box.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct MonitorBox {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl MonitorAreaMsg {
    /// Read leniently from the wire: a number missing or of the wrong kind is NaN (refused by the core's checks); a
    /// picture that isn't an object is left out.
    pub fn from_json(a: &Value) -> MonitorAreaMsg {
        if yes(a, "hidden") {
            return MonitorAreaMsg::Hidden { hidden: true };
        }
        let pictures = field(a, "pictures")
            .and_then(Value::as_array)
            .map(|l| l.iter().filter(|p| p.is_object()).map(|p| MonitorBox { id: text(p, "id"), x: real(p, "x"), y: real(p, "y"), w: real(p, "w"), h: real(p, "h") }).collect())
            .unwrap_or_default();
        MonitorAreaMsg::Shown(MonitorShown { x: real(a, "x"), y: real(a, "y"), w: real(a, "w"), h: real(a, "h"), scale: real(a, "scale"), pictures })
    }
}

fn real(a: &Value, k: &str) -> f64 {
    field(a, k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}

/// The month's player card, in the words of the language shown (the window draws it, the core makes its picture).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct RecapCard {
    pub brand: String,
    pub title: String,
    pub art: String,
    pub face: String,
    pub name: String,
    pub sub: String,
    pub persona: String,
    pub mark: String,
    pub big: String,
    /// Up to three figures along the foot.
    pub stats: Vec<RecapStat>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct RecapStat {
    pub value: String,
    pub label: String,
}

/// recapPicture: the card put on the clipboard (`copy`), or saved where the person picks (the save box's words).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecapPictureAsk {
    #[serde(flatten)]
    pub card: RecapCard,
    pub file: String,
    pub copy: bool,
    pub save_title: String,
    pub filter: String,
}

impl RecapCard {
    /// Read leniently (a word missing or not text is ""; a figure that isn't an object is left out).
    pub fn from_json(a: &Value) -> RecapCard {
        RecapCard {
            brand: text(a, "brand"),
            title: text(a, "title"),
            art: text(a, "art"),
            face: text(a, "face"),
            name: text(a, "name"),
            sub: text(a, "sub"),
            persona: text(a, "persona"),
            mark: text(a, "mark"),
            big: text(a, "big"),
            stats: field(a, "stats").and_then(Value::as_array).map(|l| l.iter().filter(|s| s.is_object()).map(|s| RecapStat { value: text(s, "value"), label: text(s, "label") }).collect()).unwrap_or_default(),
        }
    }
}

impl RecapPictureAsk {
    pub fn from_json(a: &Value) -> RecapPictureAsk {
        RecapPictureAsk { card: RecapCard::from_json(a), file: text(a, "file"), copy: yes(a, "copy"), save_title: text(a, "saveTitle"), filter: text(a, "filter") }
    }
}

/// Feedback as written in its box: "bug" or "idea", the words, how to reach the person, and whether error.log goes too.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct FeedbackAsk {
    pub kind: String,
    pub text: String,
    pub contact: String,
    pub log: bool,
}

impl FeedbackAsk {
    pub fn from_json(a: &Value) -> FeedbackAsk {
        FeedbackAsk { kind: text(a, "kind"), text: text(a, "text"), contact: text(a, "contact"), log: yes(a, "log") }
    }
}

/// savePreset: the preset form as saved (a new preset when `id` is none of the kept ones).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetForm {
    pub id: String,
    pub name: String,
    pub place_input: String,
    /// "any", "job", "small", "follow"…; with no game only "follow" counts.
    pub server: String,
    pub job_id: String,
    pub follow_player: String,
    pub ids: Vec<String>,
    /// None: the app's own delay.
    pub delay_seconds: Option<i64>,
    pub anti_afk: Option<bool>,
    pub auto_rejoin: Option<bool>,
    pub rejoin_with: String,
    pub restart_hours: i64,
    pub arrange: Option<bool>,
    pub on_join: String,
    pub macro_id: String,
    /// Its own Discord channel: None keeps the one saved, "" goes back to Settings' one, a link replaces it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discord_webhook: Option<String>,
    /// None keeps the saved schedule, Some(None) has none, Some(Some(..)) sets it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Option<ScheduleForm>>,
}

/// A preset's schedule as typed in its form.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleForm {
    pub enabled: bool,
    pub time: String,
    /// Weekdays, 0 for Sunday.
    pub days: Vec<i64>,
    /// A date: once, on that day (the weekdays then don't count).
    pub date: String,
    /// "never", "after" (stop_hours) or "at" (stop_time).
    pub stop: String,
    pub stop_hours: f64,
    pub stop_time: String,
}

impl PresetForm {
    /// Read leniently from the wire, as the core always read the form.
    pub fn from_json(a: &Value) -> PresetForm {
        PresetForm {
            id: text(a, "id"),
            name: text(a, "name"),
            place_input: text(a, "placeInput"),
            server: text(a, "server"),
            job_id: text(a, "jobId"),
            follow_player: text(a, "followPlayer"),
            ids: texts(a, "ids"),
            delay_seconds: num_or_zero(a, "delaySeconds"),
            anti_afk: opt_yes(a, "antiAfk"),
            auto_rejoin: opt_yes(a, "autoRejoin"),
            rejoin_with: text(a, "rejoinWith"),
            restart_hours: num_or_zero(a, "restartHours").unwrap_or(0),
            arrange: opt_yes(a, "arrange"),
            on_join: text(a, "onJoin"),
            macro_id: text(a, "macroId"),
            discord_webhook: opt_text(a, "discordWebhook"),
            schedule: match field(a, "schedule") {
                Some(Value::Null) => Some(None),
                Some(s) if s.is_object() => Some(Some(ScheduleForm::from_json(s))),
                _ => None,
            },
        }
    }
}

impl ScheduleForm {
    pub fn from_json(s: &Value) -> ScheduleForm {
        ScheduleForm {
            enabled: yes(s, "enabled"),
            time: text(s, "time"),
            days: wholes(s, "days"),
            date: text(s, "date"),
            stop: text(s, "stop"),
            stop_hours: field(s, "stopHours").filter(|v| v.is_number()).map(|v| v.as_f64().unwrap_or(0.0)).unwrap_or(0.0),
            stop_time: text(s, "stopTime"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_command_goes_out_and_comes_back_the_same() {
        for cmd in [
            Cmd::GetState,
            Cmd::KeepView { view: "games".into(), restart: true },
            Cmd::CloseAccounts { ids: vec!["a".into()], force: true },
            Cmd::SetSettings(SettingsPatch { sort: Some("name".into()), ..Default::default() }),
        ] {
            let v = serde_json::to_value(&cmd).unwrap();
            assert_eq!(v["cmd"], cmd.name());
            let back = Cmd::from_json(cmd.name(), v.get("args").unwrap_or(&Value::Null)).unwrap();
            assert_eq!(format!("{back:?}"), format!("{cmd:?}"));
        }
    }

    #[test]
    fn macro_commands_keep_the_draft_and_wire_names() {
        let draft = json!({ "id": "draft", "steps": [{ "kind": "click", "extra": true }], "future": { "v": 1 } });
        for (name, args) in [
            ("saveMacro", json!({ "macro": draft })),
            ("macroTryRun", json!({ "macro": draft, "accountId": "a", "breaks": [2], "single": true })),
            ("macroTest", json!({ "test": { "kind": "var" }, "recordedSize": { "w": 800, "h": 600 }, "accountId": "a" })),
            ("editOnGame", json!({ "accountId": "a", "id": "b", "macro": draft })),
            ("editOnGame", json!({ "accountId": null })),
            ("macroWatch", json!({ "accountId": "a", "macroId": "b" })),
            ("macroWatch", json!({ "accountId": "a", "macro": draft })),
            ("macroWatch", json!({ "accountId": null })),
        ] {
            let cmd = Cmd::from_json(name, &args).unwrap();
            assert_eq!(cmd.name(), name);
            assert_eq!(serde_json::to_value(cmd).unwrap(), json!({ "cmd": name, "args": args }));
        }
    }

    #[test]
    fn invalid_macro_fields_keep_the_saved_fallback_and_do_not_scale() {
        let args = json!({ "macro": 1, "id": "b", "macroId": "b", "accountId": false });
        assert!(matches!(Cmd::from_json("editOnGame", &args), Some(Cmd::EditOnGame { account_id: None, id: Some(id), draft: None }) if id == "b"));
        assert!(matches!(Cmd::from_json("macroWatch", &args), Some(Cmd::MacroWatch { account_id: None, macro_id: Some(id), draft: None }) if id == "b"));
        let args = json!({ "recordedSize": { "w": 2147483648_i64, "h": 400 } });
        assert!(matches!(Cmd::from_json("macroTest", &args), Some(Cmd::MacroTest { recorded_size: Some(RecordedSize { w: None, h: Some(400) }), .. })));
    }

    #[test]
    fn arguments_are_read_leniently() {
        let cmd = Cmd::from_json("keepView", &json!({ "view": 3, "restart": "yes" })).unwrap();
        assert_eq!(format!("{cmd:?}"), format!("{:?}", Cmd::KeepView { view: String::new(), restart: false }));
        assert!(Cmd::from_json("noSuchCommand", &Value::Null).is_none());
        assert_eq!(NAMES.len(), NAMES.iter().collect::<std::collections::HashSet<_>>().len());
    }
}
