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
