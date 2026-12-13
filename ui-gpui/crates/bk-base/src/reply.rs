//! What the core answers to a command, where the window reads it: the same type on both sides, so a field renamed on
//! one side no longer compiles on the other. Answers that pass on data from outside (Roblox, a wiki) stay JSON.

use serde::{Deserialize, Serialize};

use crate::base::Guid;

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
