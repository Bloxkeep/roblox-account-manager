//! In-process messages. The wire representation is only for the pipe and diagnostic fixtures.
use crate::base::Guid;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "name", content = "data", rename_all = "camelCase")]
pub enum CoreEvent {
    Toast {
        text: String,
        #[serde(default)]
        kind: String,
    },
    Progress {
        text: Option<String>,
    },
    Monitor {
        tiles: Vec<MonitorTile>,
    },
    Metrics(Box<Metrics>),
    FeedCards(Vec<FeedCard>),
    MacroRecorded {
        steps: Vec<crate::macro_doc::TestDraft>,
        w: i32,
        h: i32,
    },
    MacroSeen {
        #[serde(rename = "accountId")]
        account_id: Guid,
        image: Option<String>,
        w: i32,
        h: i32,
        boxes: Vec<WatchBox>,
        numbers: Vec<WatchNumber>,
        note: Option<String>,
    },
    OnGameEdit(GameEdit),
    EditMacro {
        id: Guid,
        step: Option<i32>,
        section: Option<String>,
    },
    Tray(Box<TrayView>),
    ToolPage(ToolEvent),
    Settled,
    AskMulti,
    SaveView,
    LinkClosed,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum ToolEvent {
    Open {
        id: u64,
        kind: ToolKind,
        parent: isize,
    },
    Event {
        id: u64,
        #[serde(flatten)]
        payload: ToolPayload,
    },
    Wake {
        id: u64,
        seq: u64,
    },
    Close {
        id: u64,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "name", content = "data", rename_all = "camelCase")]
pub enum ToolPayload {
    Mini(MiniView),
    Panel(PanelView),
    PanelError(PanelError),
    Overlay(OverlayView),
    Dialog(DialogView),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MiniView {
    pub unlocked: bool,
    pub clients: Vec<MiniRow>,
    pub roblox_count: i32,
    pub ask_close_all: bool,
    pub theme: String,
    pub custom_theme: crate::state::LookDto,
    pub language: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MiniRow {
    pub id: String,
    pub name: String,
    pub game: String,
    pub pid: i32,
    pub ram_mb: i64,
    pub state: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DialogView {
    pub text: String,
    pub heading: Option<String>,
    pub kind: String,
    pub choices: Vec<DialogChoice>,
    pub def: i32,
    pub cancel: i32,
    pub footnote: Option<String>,
    pub remember: Option<String>,
    pub language: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DialogChoice {
    pub text: String,
    pub detail: Option<String>,
    pub danger: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PanelView {
    pub r#macro: Value,
    pub now: Value,
    pub theme: String,
    pub custom_theme: crate::state::LookDto,
    pub language: String,
    pub pill: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PanelError {
    pub name: Option<String>,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OverlayView {
    pub mode: String,
    pub name: String,
    pub dots: Vec<OverlayDot>,
    pub areas: Vec<OverlayArea>,
    pub picture: Option<String>,
    pub theme: String,
    pub custom_theme: Option<Value>,
    pub language: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OverlayDot {
    pub step: i32,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OverlayArea {
    pub name: String,
    pub label: String,
    pub colour: String,
    pub rect: OverlayRect,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OverlayRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TrayView {
    pub mode: String,
    pub opened: i64,
    pub language: String,
    pub state: TrayState,
    pub theme: String,
    pub custom_theme: crate::state::LookDto,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct TrayState {
    pub open: bool,
    pub multi: String,
    pub multi_only: bool,
    pub mini_open: bool,
    pub roblox_count: i64,
    pub ram_mb: i64,
    pub presets: Vec<TrayPreset>,
    pub accounts: Vec<TrayAccount>,
    pub clients: Vec<TrayClient>,
    pub macros: Vec<TrayMacro>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrayPreset {
    pub id: String,
    pub name: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrayAccount {
    pub id: String,
    pub name: String,
    pub running: bool,
    pub avatar: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrayClient {
    pub id: String,
    pub name: String,
    pub game: String,
    pub pid: i32,
    pub ram_mb: i64,
    pub avatar: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrayMacro {
    pub id: String,
    pub name: String,
    pub shown: bool,
    #[serde(default)]
    pub state: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum TrayAction {
    Open,
    Mini,
    MultiAsk,
    Multi { on: bool },
    Account { id: Guid },
    Preset { id: Guid },
    Panel { id: Guid },
    CloseClient { id: Guid },
    NewRoblox,
    CloseAll,
    Show { pid: i32 },
    Quit,
    Hide,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MonitorTile {
    pub id: String,
    pub pid: i32,
    pub name: String,
    pub game: String,
    pub ram_mb: i64,
    pub ours: bool,
    pub minimized: bool,
    pub status: String,
    pub job_id: Option<String>,
    pub icon_url: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AccountMemory {
    pub id: String,
    pub ram_mb: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Capacity {
    pub max: i64,
    pub by: String,
    pub each_mb: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Metrics {
    pub accounts: Vec<AccountMemory>,
    pub play_revision: u64,
    pub fit: Option<Capacity>,
    pub roblox_count: usize,
    pub monitor_count: usize,
    pub total_mb: i64,
    pub system_mb: i64,
    pub available_mb: i64,
    pub used_pct: i32,
    pub cpu_pct: Option<i32>,
    pub gpu_pct: Option<i32>,
    pub pc_cpu_pct: Option<f64>,
    pub commit_mb: i64,
}

/// A box in fractions of the picture (0..1). Kind: area, target, marker, colour, image, text.
/// (Sent to the page in its camelCase shape.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchBox {
    pub kind: String,
    pub label: String,
    pub colour: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchNumber {
    pub label: String,
    pub value: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Region {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum GameEdit {
    Done {
        done: bool,
    },
    Move {
        step: i32,
        x: f64,
        y: f64,
    },
    Area {
        area: String,
        rect: Region,
    },
    Region {
        region: i32,
        test: bool,
        rect: Region,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolKind {
    Mini,
    Panel,
    PanelError,
    Dialog,
    Overlay,
}

impl ToolKind {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "mini" => Some(Self::Mini),
            "panel" => Some(Self::Panel),
            "panelError" => Some(Self::PanelError),
            "dialog" => Some(Self::Dialog),
            "overlay" => Some(Self::Overlay),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FeedCard {
    pub id: String,
    pub src: String,
    pub game: String,
    pub at: i64,
    pub title: String,
    pub text: String,
    pub fields: Vec<FeedField>,
    pub link: Option<String>,
    pub color: Option<i32>,
    pub until: Option<i64>,
    pub picture: Option<String>,
    pub image: Option<String>,
    pub author: Option<FeedAuthor>,
    // Discord blocks are an open schema owned by the feed service.
    pub blocks: Option<Value>,
    pub spoiler: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeedField {
    pub name: String,
    pub value: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FeedAuthor {
    pub name: String,
    pub icon: Option<String>,
    pub url: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn event_wire_compatibility() {
        for wire in [
            json!({"name":"toolPage","data":{"op":"event","id":3,"name":"panelError","data":{"name":null,"text":"oops"}}}),
            json!({"name":"toolPage","data":{"op":"wake","id":9,"seq":4}}),
            json!({"name":"progress","data":{"text":null}}),
            json!({"name":"monitor","data":{"tiles":[]}}),
            json!({"name":"toast","data":{"text":"ok","kind":"info"}}),
            json!({"name":"onGameEdit","data":{"step":3,"x":0.1,"y":0.2}}),
        ] {
            let event: CoreEvent = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(event).unwrap(), wire);
        }
    }
    #[test]
    fn malformed_actions_are_rejected() {
        for wire in [
            json!({"what":"account","id":"bad"}),
            json!({"what":"show"}),
            json!({"what":"unknown"}),
        ] {
            assert!(serde_json::from_value::<TrayAction>(wire).is_err());
        }
    }
}
