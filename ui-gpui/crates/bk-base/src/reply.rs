//! What the core answers to a command, where the window reads it: the same type on both sides, so a field renamed on
//! one side no longer compiles on the other. Answers that pass on data from outside (Roblox, a wiki) stay JSON.

use serde::{Deserialize, Serialize};

use crate::base::Guid;
use crate::state::State;

/// The first getState reply also carries the view saved when the window was closed.
#[derive(Debug, Serialize, Deserialize)]
pub struct InitialState {
    #[serde(default)]
    pub resume: bool,
    pub view: Option<String>,
    pub state: Box<State>,
}

/// A state can be large. Move it directly to the window and serialize only for JSON callers.
/// The request determines how to decode a pipe reply, since even an empty object can be a State.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum CommandReply {
    Initial(InitialState),
    State(Box<State>),
    Empty,
    Flag(bool),
    Text(String),
    Number(serde_json::Number),
    Id(Guid),
    BrowserAdded(BrowserAdded),
    QuickLoginShown(QuickLoginShown),
    QuickLoginState(QuickLoginState),
    LoginState(LoginState),
    TotpNow(TotpNow),
    CopyResult(CopyResult),
    MacroQueued(MacroQueued),
    MacroPicture(MacroPicture),
    GamePick(GamePick),
    MacroTrial(MacroTrial),
    MacroTemplates(MacroTemplates),
    MacroExport(MacroExport),
    LaunchResult(LaunchResult),
    AddResult(AddResult),
    PlayerFound(PlayerFound),
    AccountsChecked(AccountsChecked),
    PresenceSkipped(PresenceSkipped),
    ThemeExported(ThemeExported),
    RobloxSession(RobloxSession),
    ConsoleSnapshot(ConsoleSnapshot),
    FeedbackPreview(FeedbackPreview),
    ModRestore(ModRestore),
    ModFile(ModFile),
    ScreenTime(ScreenTime),
    FriendAction(FriendAction),
    GameAccess(GameAccess),
    ServerFacts(ServerFacts),
    GameLists(GameLists),
    ServerCode(ServerCode),
    TodayStrips(TodayStrips),
    GameIcons(GameIcons),
    Releases(Vec<crate::state::ReleaseDto>),
    FeedCards(Vec<crate::events::FeedCard>),
    SavedServer(crate::state::SavedServerDto),
    Games(Vec<GameRow>),
    ImportedMacro(crate::macro_doc::MacroDoc),
    ActivityPage(ActivityPage),
    PlayHistory(crate::history::PlayHistory),
    CommunityInfo(CommunityInfo),
    SocialLinks(Vec<SocialLink>),
    ImportPicked(ImportPicked),
    ImportPreview(ImportPreview),
    ImportApplied(ImportApplied),
    OwnedServers(OwnedServers),
    ServerPage(ServerPage),
    RegionsFound(RegionsFound),
    FriendServers(FriendServers),
    PrivateServers(PrivateServers),
    GameDetails(GameDetails),
    GameCodes(GameCodes),
    RecapData(RecapData),
    ReplayData(ReplayData),
    PlayStats(PlayStats),
    RecapMonths(Vec<RecapMonth>),
    Json(serde_json::Value),
}

impl CommandReply {
    pub fn into_json(self) -> serde_json::Result<serde_json::Value> {
        match self {
            Self::Json(v) => Ok(v),
            other => serde_json::to_value(other),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConsoleLine {
    pub id: u64,
    /// Unix seconds: the first time, and the last time when said again.
    pub at: i64,
    pub last: i64,
    /// "error", "warn", "note", or an activity's kind ("launched", "disconnected", "rejoined"…).
    pub kind: String,
    /// Who said it: the part before the first ": " of a short note ("Rejoin", "Bot check"), else "Bloxkeep".
    pub source: String,
    /// The account's name, for an activity line (never written to a file).
    pub account: String,
    /// How it reads: "bad" (an error), "warn" (a drop, signed out), "ok", "info", "note".
    pub tone: String,
    pub text: String,
    pub times: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConsoleSnapshot {
    pub version: u64,
    pub lines: Vec<ConsoleLine>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FeedbackPreview {
    pub preview: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ModRestore {
    pub back: i64,
    pub left: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ModFile {
    pub path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ScreenTime {
    pub minutes: i64,
    pub since: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FriendAction {
    pub ok: bool,
    pub held: bool,
    pub http: i32,
    pub codes: Vec<i32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameAccess {
    pub price: i64,
    pub must_buy: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ServerFacts {
    pub facts: Vec<ServerFact>,
    pub newest: i64,
    pub blocked: bool,
    pub stopped: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ServerFact {
    pub job_id: String,
    pub version: i64,
    pub started: i64,
    pub cc: Option<String>,
    pub city: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameRow {
    pub place_id: i64,
    pub universe_id: i64,
    pub name: String,
    pub playing: i64,
    pub icon_url: Option<String>,
    pub pinned: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameLists {
    pub recent: Vec<GameRow>,
    pub pinned: Vec<GameRow>,
    pub favorites: Vec<GameRow>,
    pub popular: Vec<GameRow>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ServerCode {
    pub code: String,
}


#[derive(Debug, Serialize, Deserialize)]
pub struct TodayStrips {
    pub since: crate::base::Stamp,
    pub now: crate::base::Stamp,
    pub rows: std::collections::BTreeMap<String, Vec<[i32; 3]>>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GameIcons(pub std::collections::BTreeMap<i64, String>);

impl GameLists {
    pub fn rows(&self, key: &str) -> &[GameRow] {
        match key {
            "recent" => &self.recent,
            "pinned" => &self.pinned,
            "favorites" => &self.favorites,
            "popular" => &self.popular,
            _ => &[],
        }
    }
}


#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityPage {
    pub total: usize,
    pub entries: Vec<ActivityRow>,
    pub accounts: Vec<ActivityAccount>,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityAccount {
    pub id: String,
    pub label: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityRow {
    pub at: crate::base::Stamp,
    pub kind: String,
    pub group: String,
    pub tone: String,
    pub account_id: Option<String>,
    pub account: Option<String>,
    pub text: String,
    /// The game it was about, with its icon, when it was about one.
    #[serde(default)]
    pub game: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
    /// The executor it was about (WEAO's word on it), by name.
    #[serde(default)]
    pub executor: Option<String>,
    /// The stay it began or ended: how long it lasted (or has lasted so far, while `playing`), in seconds.
    #[serde(default)]
    pub played_secs: Option<i64>,
    #[serde(default)]
    pub playing: bool,
    /// How many servers that stay went through (a hop or a teleport adds one).
    #[serde(default)]
    pub servers: u32,
    /// The preset whose window it was.
    #[serde(default)]
    pub preset: Option<String>,
    /// Roblox's code in plain words, for a drop.
    #[serde(default)]
    pub reason: Option<String>,
}



#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CommunityInfo {
    pub name: String,
    pub description: String,
    pub members: Option<i64>,
    pub approval: bool,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SocialLink {
    pub url: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub title: Option<String>,
}

/// What a launch (Play, a preset, a join) did. `needs_confirm`: nothing was opened yet: `message` says what to look
/// at before opening anyway. `notice`: something the person should know that isn't an error (no server had room).
/// `skipped`: accounts left as they were because they were already open where asked. `asks`: with needs_confirm, the
/// warning kinds in the message: the page offers each one's fix, and "Don't ask again" for skippable ones. `refused`:
/// accounts Roblox wouldn't sign in, which can be opened on roblox.com.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LaunchResult {
    pub needs_confirm: bool,
    pub message: Option<String>,
    pub launched: i32,
    pub errors: Option<Vec<String>>,
    pub cancelled: bool,
    pub notice: Option<String>,
    pub skipped: Option<Vec<String>>,
    pub asks: Option<Vec<String>>,
    pub refused: Option<Vec<Guid>>,
}

/// An account added by its cookie or sign-in: its id and name, and whether it was one already kept (merged into it).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AddResult {
    pub id: Guid,
    pub label: String,
    pub merged: bool,
}

/// findPlayer: where the player is. `status` "found" (then the server: `place_id`, `job_id`, `game`), "notFound",
/// or why they can't be joined (offline, website, studio, hidden).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayerFound {
    pub status: String,
    /// None when no such name was found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<i64>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
}

/// checkAccounts: how the sign-ins checked went. `refused`: Roblox refused that many (`moderated` of them moderated);
/// `banned`: accounts newly found banned.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountsChecked {
    pub ok: i64,
    pub bad: i64,
    pub failed: i64,
    pub refused: i64,
    pub moderated: i64,
    pub refused_ids: Vec<Guid>,
    pub banned: i64,
}

/// refreshPresence: `skipped` when one was already under way (no answer at all otherwise).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresenceSkipped {
    pub skipped: bool,
}

/// exportTheme: the file's name it was saved as (no answer when the save was called off).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeExported {
    pub saved: String,
}

/// One browser window can add several accounts before it closes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BrowserAdded {
    pub added: Vec<AddResult>,
}

/// quickLoginStart: the code to type on a signed-in phone, its QR picture and how long it lasts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuickLoginShown {
    pub code: String,
    pub qr: Option<String>,
    pub seconds: Option<u64>,
}

/// quickLoginPoll. A linked phone may have neither a name nor a picture to show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum QuickLoginState {
    Waiting { seconds: Option<u64> },
    Linked { name: Option<String>, picture: Option<String> },
    Adding,
    Added { added: AddResult },
    Cancelled,
    Expired,
    None,
}

/// The next step of a password sign-in. A cancelled attempt returns null instead.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum LoginState {
    Login { error: String },
    Finish { error: String },
    Wait { error: String, seconds: u64 },
    Captcha {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        closed: bool,
    },
    TwoStep { media: Option<String>, methods: Vec<String>, autofill: bool },
    Sent,
    Added { added: AddResult },
}

/// totpCode, totpCheck and loginTwoStepCode: only the current code or an error, never the key.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TotpNow {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub period: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// copy: the clipboard contents stay in the core.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CopyResult {
    pub secret: bool,
    pub seconds: Option<i32>,
}

/// The editor's still of the game window and the size it was captured at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MacroPicture {
    pub image: String,
    pub w: i32,
    pub h: i32,
}

/// pickOnGame returns null if the user cancelled without picking.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GamePick {
    pub x: f64,
    pub y: f64,
    pub colour: String,
}

/// runMacro: how many accounts were queued.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MacroQueued {
    pub queued: i32,
}

/// The draft ID follows a trial run even before the macro is saved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroTrial {
    pub queued: i32,
    pub macro_id: Guid,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MacroExport {
    pub saved: String,
}

impl FromReply for i64 {
    fn from_reply(reply: CommandReply) -> Result<Self, String> {
        match reply {
            CommandReply::Number(n) | CommandReply::Json(serde_json::Value::Number(n)) => n.as_i64(),
            _ => None,
        }.ok_or_else(|| "Expected integer reply".into())
    }
}

/// macroTemplates: macros to start from, each new (its id "") with what it does and its icon; a step still to finish
/// on the game carries its to-dos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MacroTemplates {
    pub macros: Vec<MacroTemplate>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacroTemplate {
    pub about: String,
    pub icon: String,
    #[serde(flatten)]
    pub r#macro: crate::macro_doc::MacroDoc,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn round_trip<T: Serialize + serde::de::DeserializeOwned>(wire: Value) {
        let reply: T = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(reply).unwrap(), wire);
    }

    #[test]
    fn state_replies_keep_the_existing_json_shapes() {
        let state = Box::new(State { locked: true, ..State::default() });
        let wire = json!({ "resume": true, "view": null, "state": state });
        let first = InitialState { resume: true, view: None, state: state.clone() };
        assert_eq!(CommandReply::Initial(first).into_json().unwrap(), wire);
        round_trip::<InitialState>(wire);
        let bare = CommandReply::State(state).into_json().unwrap();
        assert_eq!(bare["locked"], true);
        assert_eq!(bare["accounts"], json!([]));
        assert!(bare.get("state").is_none());
        assert_eq!(CommandReply::Json(bare.clone()).into_json().unwrap(), bare);
    }

    #[test]
    fn quick_login_keeps_nulls_and_each_poll_status() {
        round_trip::<QuickLoginShown>(json!({ "code": "ABC", "qr": null, "seconds": 120 }));
        round_trip::<QuickLoginState>(json!({ "status": "waiting", "seconds": 0 }));
        round_trip::<QuickLoginState>(json!({ "status": "linked", "name": null, "picture": null }));
        for status in ["adding", "cancelled", "expired", "none"] {
            round_trip::<QuickLoginState>(json!({ "status": status }));
        }
    }

    #[test]
    fn both_sign_ins_return_the_same_added_account() {
        let wire = json!({ "status": "added", "added": { "id": Guid::from_u128(7), "label": "Player", "merged": true } });
        round_trip::<QuickLoginState>(wire.clone());
        round_trip::<BrowserAdded>(json!({ "added": [wire["added"], wire["added"]] }));
        round_trip::<LoginState>(wire);
        assert!(serde_json::from_value::<QuickLoginState>(json!({ "status": "added" })).is_err());
    }

    #[test]
    fn password_sign_in_keeps_the_puzzle_and_two_step_shapes() {
        round_trip::<Option<LoginState>>(Value::Null);
        round_trip::<LoginState>(json!({ "status": "captcha" }));
        round_trip::<LoginState>(json!({ "status": "captcha", "closed": true }));
        round_trip::<LoginState>(json!({ "status": "twostep", "media": "email", "methods": ["email", "sms"], "autofill": false }));
        round_trip::<LoginState>(json!({ "status": "sent" }));
        round_trip::<LoginState>(json!({ "status": "wait", "error": "wait", "seconds": 60 }));
        for status in ["login", "finish"] {
            round_trip::<LoginState>(json!({ "status": status, "error": "try again" }));
        }
    }

    #[test]
    fn editor_replies_keep_their_wire_fields() {
        round_trip::<MacroQueued>(json!({ "queued": 0 }));
        round_trip::<MacroTrial>(json!({ "queued": 1, "macroId": Guid::from_u128(42) }));
        round_trip::<MacroPicture>(json!({ "image": "data:", "w": 800, "h": 600 }));
        round_trip::<GamePick>(json!({ "x": 0.5, "y": 0.75, "colour": "#ffffff" }));
        round_trip::<Option<GamePick>>(Value::Null);
        let t: MacroTemplates = serde_json::from_value(json!({ "macros": [{ "about": "template", "icon": "mouse", "id": "", "steps": [{ "kind": "click", "todo": ["region"] }] }] })).unwrap();
        assert_eq!((t.macros[0].about.as_str(), t.macros[0].r#macro.steps[0].todo.as_deref()), ("template", Some(&["region".to_string()][..])));
    }

    #[test]
    fn authenticator_keeps_leading_zeroes_and_omits_absent_fields() {
        round_trip::<CopyResult>(json!({ "secret": false, "seconds": null }));
        round_trip::<TotpNow>(json!({ "ok": true, "code": "012345", "seconds": 3, "period": 30 }));
        round_trip::<TotpNow>(json!({ "ok": false, "error": "invalid" }));
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobloxSession {
    pub realm: Option<String>,
    pub id: Option<Guid>,
    pub user_id: i64,
    pub cookie: Option<String>,
}
impl std::fmt::Debug for RobloxSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RobloxSession(REDACTED)")
    }
}

/// vaultImportPick: the file picked, whether it is locked, and the seconds to wait after wrong passwords.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImportPicked {
    pub name: String,
    pub wait: u64,
    pub locked: bool,
}

/// vaultImportOpen and listImportOpen: the accounts of the file opened ("ok"), or a wrong password ("wrong": `error`,
/// and `wait` seconds before the next try).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportPreview {
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub token: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub presets: i64,
    pub accounts: Vec<ImportRow>,
    /// A pasted list's lines left out of the preview.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped: Option<i64>,
}

/// One account of the file, as its list shows it; `key` is its place in the file, sent back to import it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportRow {
    pub key: i64,
    pub label: String,
    pub username: String,
    pub realm: String,
    pub group: String,
    pub has_password: bool,
    pub cookie_valid: Option<bool>,
    /// Already kept here: imported over the one kept.
    pub exists: bool,
    pub avatar_url: Option<String>,
}

/// vaultImportApply: how many accounts were added and updated, presets added and skipped, and the new accounts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportApplied {
    pub added: i64,
    pub updated: i64,
    pub presets: i64,
    pub presets_skipped: i64,
    pub ids: Vec<Guid>,
}

/// ownedServers: the private servers the accounts own (`asked` accounts asked, `failed` of them failed).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnedServers {
    pub asked: i64,
    pub failed: i64,
    pub servers: Vec<OwnedServerRow>,
}

/// One owned server, with the account that owns it (named as it reads now).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OwnedServerRow {
    pub id: i64,
    pub name: String,
    pub place_id: i64,
    pub universe_id: i64,
    pub game: String,
    pub active: bool,
    pub price: i64,
    pub expires: String,
    pub renews: bool,
    pub account: String,
    pub account_id: String,
}

/// One public server of a game, as the server list gives it. `tokens`: Roblox's stand-ins for its players (their faces);
/// `cc` and `city`: where it runs, once serverRegions has found it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ServerRow {
    pub job_id: String,
    pub playing: i64,
    pub max_players: i64,
    pub ping: i64,
    pub fps: f64,
    pub tokens: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
}

impl ServerRow {
    /// No seat left.
    pub fn full(&self) -> bool {
        self.max_players > 0 && self.playing >= self.max_players
    }
}

/// servers: one page of a game's public servers and the mark for the next; `busy` when Roblox asked for a wait
/// (`retry_in` seconds). `left`: server-list asks left before Roblox's limit.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ServerPage {
    pub servers: Vec<ServerRow>,
    pub next: Option<String>,
    pub busy: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_in: Option<i64>,
    pub left: i64,
}

/// A country the game's servers run in: its cities, how many servers and players there.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RegionCount {
    pub cc: String,
    pub cities: Vec<String>,
    pub servers: i64,
    pub players: i64,
}

/// serverRegions: the servers with where each runs, the countries, how many could not be placed, whether asking
/// stopped (or Roblox blocks it here), and how many are still to ask about. `busy`: Roblox asked for a wait.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RegionsFound {
    pub busy: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_in: Option<i64>,
    pub servers: Vec<ServerRow>,
    pub regions: Vec<RegionCount>,
    pub unknown: i64,
    pub stopped: bool,
    pub blocked: bool,
    pub more: i64,
}

/// friendServers: the accounts' friends in this game (`asked`: how many accounts were asked).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FriendServers {
    pub asked: i64,
    pub friends: Vec<FriendInGame>,
}

/// A friend in the game: their server and place, and the account they are a friend of (named as it reads now).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FriendInGame {
    pub user_id: i64,
    pub name: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub job_id: String,
    pub place_id: i64,
    pub via: String,
}

/// privateServers: the game's private servers the accounts can join (`asked` accounts; `failed` when every one failed).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivateServers {
    pub asked: i64,
    pub failed: bool,
    pub servers: Vec<PrivateServerRow>,
}

/// One private server. `owner`: the owner's display name (or name); `running`: someone is in it now; `via` and
/// `via_ids`: the accounts that can join it, names and ids side by side.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrivateServerRow {
    pub id: i64,
    pub name: String,
    pub owner: String,
    pub owner_name: String,
    pub owner_id: i64,
    pub owner_picture: String,
    pub running: bool,
    pub access_code: String,
    pub playing: i64,
    pub max_players: i64,
    pub via: Vec<String>,
    pub via_ids: Vec<String>,
}

/// One account's week in a game (gameDetails): minutes played, kicks (`kick_why` "AFK" for an idle kick) and other
/// drops, "ingame" / "banned" / "" now, and when it last played when not in it now.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameAccountRow {
    pub id: crate::base::Guid,
    pub name: String,
    pub minutes: i32,
    pub kicks: i32,
    pub kick_why: Option<String>,
    pub drops: i32,
    pub now: String,
    pub last_played: Option<crate::base::Stamp>,
}

/// gameDetails: a game's page on Roblox (0 / None for what Roblox didn't say), the accounts' week in it, and its
/// players by hour (24, None where not known).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameDetails {
    pub place_id: i64,
    pub universe: i64,
    pub name: String,
    pub creator: String,
    pub genre: Option<String>,
    pub genres: Vec<String>,
    pub icon_url: Option<String>,
    pub creator_group_id: Option<i64>,
    pub creator_verified: bool,
    pub root_place_id: i64,
    pub description: Option<String>,
    pub playing: i64,
    pub visits: i64,
    pub favorites: i64,
    pub likes: Option<i32>,
    pub created: Option<crate::base::Stamp>,
    pub updated: Option<crate::base::Stamp>,
    pub up_votes: i64,
    pub down_votes: i64,
    pub max_players: i64,
    pub accounts: Vec<GameAccountRow>,
    pub hours: Option<Vec<Option<i64>>>,
}

impl GameDetails {
    /// How many like it, in %: Roblox's own figure, else from the votes (None with no votes).
    pub fn liked(&self) -> Option<f64> {
        self.likes.map(f64::from).or_else(|| {
            let (up, down) = (self.up_votes.max(0) as f64, self.down_votes.max(0) as f64);
            (up + down > 0.).then(|| 100. * up / (up + down))
        })
    }
}

/// A game's code: what it gives, whether it still works, when it was added (ISO, may be empty).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameCode {
    pub code: String,
    pub reward: String,
    pub works: bool,
    pub added: String,
}

/// Where a game's codes came from: the list's name and its page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CodeSource {
    pub name: String,
    pub page: String,
}

/// gameCodes: the game's codes (working ones first, newest first), where they came from, and whether case matters.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameCodes {
    pub codes: Vec<GameCode>,
    pub sources: Vec<CodeSource>,
    pub case_sensitive: bool,
    /// No code found and a list couldn't be read: which ("none" isn't known then).
    pub failed: String,
}

/// A month with play to look back on ("2026-11"); `done` once it has ended.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecapMonth {
    pub key: String,
    pub year: i32,
    pub month: u32,
    pub done: bool,
}

/// A game an account played most in the month, and how long.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecapTopGame {
    pub key: String,
    pub name: String,
    pub icon_url: Option<String>,
    pub seconds: i64,
}

/// An account and its time: a game's top player, a new game's first, a streak's or a stay's own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecapWho {
    pub id: Guid,
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<i64>,
}

/// An account's month: hours, longest stay, top game, drops, days played through, night hours; `daily` (seconds each
/// day) for the first few accounts only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecapAccount {
    pub id: Guid,
    pub label: Option<String>,
    pub deleted: bool,
    pub user_id: Option<i64>,
    pub avatar_url: Option<String>,
    pub seconds: i64,
    pub longest_seconds: i64,
    pub top_game: Option<RecapTopGame>,
    pub drops: i32,
    pub full_days: i32,
    pub night_seconds: i64,
    pub daily: Option<Vec<i64>>,
}

/// A game's month: its hours and who played it most. A new game's also says on which day and by whom it came.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecapGame {
    pub key: String,
    pub place_id: i64,
    pub universe_id: i64,
    pub name: String,
    pub icon_url: Option<String>,
    pub seconds: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_account: Option<RecapWho>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_day: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_account: Option<RecapWho>,
}

/// The month before, to compare with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecapBefore {
    pub month: String,
    pub month_number: u32,
    pub total_seconds: i64,
    pub night_seconds: i64,
}

/// The most accounts playing at once, and when that was first reached.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecapPeak {
    pub accounts: i64,
    pub at: Option<crate::base::Stamp>,
}

/// A kind of drop (play_losses) and how many times.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecapDropKind {
    pub kind: String,
    pub times: i32,
}

/// The longest run of days one account played through.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecapStreak {
    pub days: i32,
    pub account: Option<Guid>,
    pub label: Option<String>,
    pub last_day: Option<String>,
}

/// The day with the most play ("2026-11-05").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecapDay {
    pub day: Option<String>,
    pub seconds: i64,
}

/// The longest stay (a month's, a period's): how long, whose, in which game.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LongestStay {
    pub seconds: i64,
    pub account: Guid,
    pub label: Option<String>,
    pub game: Option<String>,
}

/// replay: Roblox's yearly Replay of the accounts that have one, in the accounts' order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReplayData {
    /// The year they are of (0: none known).
    pub year: i32,
    pub accounts: Vec<ReplayAccount>,
    /// Accounts Roblox has no Replay for, and those it can't be asked for (signed out, banned, Roblox VNG's).
    pub without: i64,
    pub unasked: i64,
    /// Roblox is being asked now, and for how many accounts still.
    pub asking: bool,
    pub left: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReplayAccount {
    pub id: Guid,
    pub label: String,
    pub user_id: i64,
    pub avatar_url: Option<String>,
    pub story: crate::replay::ReplayStory,
}

/// recap: one local month's figures (stays counted for their part inside it), and the months there are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecapData {
    pub month: String,
    pub year: i32,
    pub month_number: u32,
    pub done: bool,
    pub from: Option<crate::base::Stamp>,
    pub to: Option<crate::base::Stamp>,
    pub days_in_month: i64,
    pub total_seconds: i64,
    pub account_count: i64,
    pub accounts: Vec<RecapAccount>,
    pub game_count: i64,
    pub games: Vec<RecapGame>,
    pub peak: RecapPeak,
    pub night_seconds: i64,
    pub before: Option<RecapBefore>,
    pub new_games: Vec<RecapGame>,
    pub drops: i32,
    pub drop_kinds: Vec<RecapDropKind>,
    pub rejoins: i64,
    pub days_played: i64,
    pub play_streak: i64,
    pub full_days: i64,
    /// Each day of the month: some account played it through.
    pub full_day_list: Vec<bool>,
    pub daily_seconds: Vec<i64>,
    /// Each hour of the day (0 = midnight to 1, local), every day and account together.
    pub hour_seconds: Vec<i64>,
    pub full_streak: RecapStreak,
    pub busiest_day: Option<RecapDay>,
    pub longest: Option<LongestStay>,
    pub months: Vec<RecapMonth>,
}

/// An account's most played game in the period.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StatsTopGame {
    pub key: String,
    pub name: String,
    pub icon_url: Option<String>,
}

/// An account's period: time, stays, kicks, top game, its play per bucket, and its days in a row played through.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StatsAccount {
    pub id: Guid,
    pub label: Option<String>,
    pub deleted: bool,
    pub username: Option<String>,
    pub avatar_url: Option<String>,
    pub seconds: i64,
    pub sessions: i32,
    pub kicks: i32,
    pub top_game: Option<StatsTopGame>,
    pub buckets: Option<Vec<i64>>,
    pub streak: i32,
}

/// A stay on the timeline: when, which game (its key and name), and the drop that ended it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatsSegment {
    pub from: Option<crate::base::Stamp>,
    pub to: Option<crate::base::Stamp>,
    pub game: String,
    pub name: Option<String>,
    pub reason: Option<String>,
}

/// One account's row on the timeline.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatsTimelineRow {
    pub id: Guid,
    pub segments: Vec<StatsSegment>,
}

/// A kind of drop in the period: how many, the time lost, the accounts it hit.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatsLoss {
    pub kind: String,
    pub times: i32,
    pub seconds: i64,
    pub accounts: Vec<Guid>,
}

/// A game's period.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StatsGame {
    pub key: String,
    pub place_id: i64,
    pub name: String,
    pub icon_url: Option<String>,
    pub seconds: i64,
    pub sessions: i32,
}

/// An hour's or a day's play.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StatsBucket {
    pub start: Option<crate::base::Stamp>,
    pub seconds: i64,
}

/// A preset's period (the nil id: windows opened otherwise).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StatsPreset {
    pub id: Guid,
    pub name: String,
    pub icon_url: Option<String>,
    pub seconds: i64,
    pub sessions: i32,
    pub kicks: i32,
    pub accounts: i64,
}

/// The period before, as far into it as this one has gone.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StatsPrevious {
    pub total_seconds: i64,
    pub kicks: i32,
}

/// playStats: today (by hour) or the last 7 or 30 days (by day), in local time. `heat`: 7 and 30 days, hours of play
/// in each hour of each day. `icons`: every game's icon by its key.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayStats {
    pub days: i32,
    pub hourly: bool,
    pub since: Option<crate::base::Stamp>,
    pub previous: Option<StatsPrevious>,
    pub icons: std::collections::BTreeMap<String, String>,
    pub ends: Option<crate::base::Stamp>,
    pub recorded: bool,
    pub total_seconds: i64,
    /// Every game's, for the map's shares while one game is picked (the total is then that game's).
    pub games_seconds: i64,
    pub sessions: i32,
    pub kicks: i32,
    pub accounts: Vec<StatsAccount>,
    pub timeline: Vec<StatsTimelineRow>,
    pub losses: Vec<StatsLoss>,
    pub games: Vec<StatsGame>,
    pub buckets: Vec<StatsBucket>,
    pub heat: Option<Vec<Vec<f64>>>,
    pub presets: Vec<StatsPreset>,
    pub longest: Option<LongestStay>,
}

pub trait FromReply: Sized + Send + 'static {
    fn from_reply(reply: CommandReply) -> Result<Self, String>;
}
/// The caller only needs success or failure. Delivery already checked the error channel.
impl FromReply for () {
    fn from_reply(_: CommandReply) -> Result<Self, String> { Ok(()) }
}
impl<T: FromReply> FromReply for Option<T> {
    fn from_reply(reply: CommandReply) -> Result<Self, String> {
        match reply {
            CommandReply::Empty | CommandReply::Json(serde_json::Value::Null) => Ok(None),
            other => T::from_reply(other).map(Some),
        }
    }
}
macro_rules! native {
    ($($variant:ident : $ty:ty),* $(,)?) => {$(
        impl From<$ty> for CommandReply {
            fn from(value: $ty) -> Self { Self::$variant(value) }
        }
        impl FromReply for $ty {
            fn from_reply(reply: CommandReply) -> Result<Self, String> {
                match reply {
                    CommandReply::$variant(value) => Ok(value),
                    CommandReply::Json(data) => serde_json::from_value(data).map_err(|_| concat!("Invalid ", stringify!($variant), " reply").into()),
                    _ => Err(concat!("Expected ", stringify!($variant), " reply").into()),
                }
            }
        }
    )*}
}
native! {
    Flag: bool, Text: String, Id: Guid,
    CommunityInfo: CommunityInfo,
    SocialLinks: Vec<SocialLink>,

    PlayHistory: crate::history::PlayHistory,

    ActivityPage: ActivityPage,

    ConsoleSnapshot: ConsoleSnapshot,
    FeedbackPreview: FeedbackPreview,
    ModRestore: ModRestore,
    ModFile: ModFile,
    ScreenTime: ScreenTime,
    FriendAction: FriendAction,
    GameAccess: GameAccess,
    ServerFacts: ServerFacts,
    GameLists: GameLists,
    ServerCode: ServerCode,
    TodayStrips: TodayStrips,
    GameIcons: GameIcons,
    Releases: Vec<crate::state::ReleaseDto>,
    FeedCards: Vec<crate::events::FeedCard>,
    SavedServer: crate::state::SavedServerDto,
    Games: Vec<GameRow>,
    ImportedMacro: crate::macro_doc::MacroDoc,

    BrowserAdded: BrowserAdded,
    QuickLoginShown: QuickLoginShown,
    QuickLoginState: QuickLoginState,
    LoginState: LoginState,
    TotpNow: TotpNow,
    CopyResult: CopyResult,
    MacroQueued: MacroQueued,
    MacroPicture: MacroPicture,
    GamePick: GamePick,
    MacroTrial: MacroTrial,
    MacroTemplates: MacroTemplates,
    MacroExport: MacroExport,
    LaunchResult: LaunchResult,
    AddResult: AddResult,
    PlayerFound: PlayerFound,
    AccountsChecked: AccountsChecked,
    PresenceSkipped: PresenceSkipped,
    ThemeExported: ThemeExported,
    RobloxSession: RobloxSession,
    PlayStats: PlayStats,
    RecapData: RecapData,
    ReplayData: ReplayData,
    RecapMonths: Vec<RecapMonth>,
    GameCodes: GameCodes,
    GameDetails: GameDetails,
    ServerPage: ServerPage,
    RegionsFound: RegionsFound,
    FriendServers: FriendServers,
    PrivateServers: PrivateServers,
    OwnedServers: OwnedServers,
    ImportPicked: ImportPicked,
    ImportPreview: ImportPreview,
    ImportApplied: ImportApplied,
}

#[cfg(test)]
mod native_tests {
    use super::*;
    #[test]
    fn typed_and_wire_replies_agree_and_unrelated_replies_fail() {
        let typed = CommandReply::from(MacroQueued { queued: 3 });
        let json = serde_json::to_value(&typed).unwrap();
        assert_eq!(MacroQueued::from_reply(typed).unwrap().queued, 3);
        assert_eq!(MacroQueued::from_reply(CommandReply::Json(json)).unwrap().queued, 3);
        assert!(MacroQueued::from_reply(CommandReply::Flag(false)).is_err());
        assert!(Option::<MacroQueued>::from_reply(CommandReply::Empty).unwrap().is_none());
        assert_eq!(CommandReply::Empty.into_json().unwrap(), serde_json::Value::Null);
    }
    #[test]
    fn game_lists_move_rows_and_keep_the_legacy_wire_names() {
        let row = GameRow { place_id: 3, universe_id: 7, name: "Demo".into(), ..GameRow::default() };
        let lists = GameLists { recent: vec![row], ..GameLists::default() };
        let before = lists.recent.as_ptr();
        let reply = CommandReply::from(lists);
        let wire = serde_json::to_value(&reply).unwrap();
        let native = GameLists::from_reply(reply).unwrap();
        assert_eq!(native.recent.as_ptr(), before);
        assert_eq!(wire["recent"][0]["placeId"], 3);
        assert_eq!(wire["recent"][0]["universeId"], 7);
        assert_eq!(GameLists::from_reply(CommandReply::Json(wire)).unwrap(), native);
    }

    #[test]
    fn game_icons_and_optional_console_replies_decode_from_the_pipe() {
        let icons = GameIcons::from_reply(CommandReply::Json(serde_json::json!({"23":"image"}))).unwrap();
        assert_eq!(icons.0[&23], "image");
        assert!(Option::<ConsoleSnapshot>::from_reply(CommandReply::Empty).unwrap().is_none());
        let snapshot = serde_json::json!({"version":99,"lines":[{"id":2,"text":"hello"}]});
        let got = ConsoleSnapshot::from_reply(CommandReply::Json(snapshot)).unwrap();
        assert_eq!(got.lines[0].id, 2);
        assert_eq!(got.version, 99);
    }

}
