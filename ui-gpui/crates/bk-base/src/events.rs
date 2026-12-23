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
        steps: Vec<crate::macro_doc::StepDoc>,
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
    /// Its window stands somewhere else now: put this far to the right of where the page last knew it (the page's
    /// pixels) with what it draws staying where it was.
    Moved {
        id: u64,
        by: f32,
    },
    /// Its window is about to be hidden (the page goes in its own way first), or stays after all.
    Leave {
        id: u64,
        leaves: bool,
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
    /// Its Roblox picture (none while names are hidden).
    pub avatar_url: Option<String>,
    /// The picture of the game it is in.
    pub icon_url: Option<String>,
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
    /// None: the macro is gone.
    pub r#macro: Option<PanelMacro>,
    pub now: PanelNow,
    pub theme: String,
    pub custom_theme: crate::state::LookDto,
    pub language: String,
    pub pill: bool,
}

/// The macro as its panel shows it: its settings with their values, as shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PanelMacro {
    pub id: String,
    pub name: String,
    pub hotkey: Option<i64>,
    pub tabs: Vec<String>,
    pub areas_count: i64,
    pub counters: Vec<PanelCounter>,
    pub options: Vec<PanelOption>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelCounter {
    pub name: String,
    pub label: String,
}

/// One of the macro's settings on its panel. A number's range, step and unit come as the panel shows them while −
/// and + are held (the host's text replaces it after).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PanelOption {
    pub name: String,
    pub label: String,
    pub kind: String,
    pub tab: Option<String>,
    /// None for a heading.
    pub value: Option<crate::macro_doc::OptVal>,
    pub choices: Option<Vec<String>>,
    pub shown: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub scale: Option<f64>,
    pub suffix: Option<String>,
    pub min_shown: Option<String>,
    pub max_shown: Option<String>,
}

impl PanelOption {
    /// The value as a number (a check's 1 or 0).
    pub fn num(&self) -> Option<f64> {
        self.value.as_ref().and_then(crate::macro_doc::OptVal::num)
    }
    /// The value as text (a choice, a key, a colour).
    pub fn text(&self) -> String {
        self.value.as_ref().and_then(crate::macro_doc::OptVal::text).unwrap_or_default().to_string()
    }
    /// A list's ticked words.
    pub fn ticked(&self) -> Vec<String> {
        match &self.value {
            Some(crate::macro_doc::OptVal::List(l)) => l.clone(),
            _ => Vec::new(),
        }
    }
}

/// What the macro does now, for its panel.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PanelNow {
    pub choices: Vec<(String, String)>,
    pub selected: Option<String>,
    pub manual_pause: bool,
    pub current_step: Option<i32>,
    pub targets: Vec<String>,
    pub avatar_url: Option<String>,
    /// "recording", "running", "paused", "stopped", "ready" or "noGame".
    pub state: String,
    pub runs: Vec<PanelRun>,
    /// Each counter's sum over the accounts.
    pub counters: std::collections::BTreeMap<String, f64>,
    pub started_at: Option<crate::base::Stamp>,
    pub last_error: Option<PanelLastError>,
    pub editing_areas: bool,
    pub hotkeys_on: bool,
    pub has_game: bool,
    pub has_window: bool,
    pub recording: Option<PanelRecording>,
    pub undoable: bool,
    pub changed: bool,
    /// While it runs: each feature switched on, by its switch.
    pub features: Option<std::collections::BTreeMap<String, FeatureNow>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelRun {
    pub name: String,
    pub status: String,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelLastError {
    pub text: String,
    pub step: i64,
    pub section: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelRecording {
    pub account: String,
}

/// A feature while the macro runs: playing (at its step), due at this safe point, stopped last time (why), its next
/// time, or at the end of a round.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum FeatureNow {
    Playing { step: i64, of: i64 },
    Due,
    Failed { why: String },
    Next { at: crate::base::Stamp },
    Round,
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
    pub custom_theme: Option<crate::state::LookDto>,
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
    pub pc_gpu_pct: Option<i32>,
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
    Draw { drawn: Region },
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
    fn panel_reads_each_kind_of_setting() {
        let view: PanelView = serde_json::from_value(json!({
            "macro": {
                "id": "m1", "name": "Auto farm", "hotkey": 1, "tabs": ["Main"], "areasCount": 2,
                "counters": [{ "name": "kills", "label": "Kills" }],
                "options": [
                    { "name": "speed", "kind": "number", "value": 500, "shown": "0,5 s", "min": 100, "step": 100, "scale": 1000, "minShown": "0,1 s" },
                    { "name": "loot", "kind": "check", "value": 1, "shown": "On" },
                    { "name": "mode", "kind": "choice", "value": "Fast", "choices": ["Fast", "Safe"] },
                    { "name": "spot", "kind": "point", "value": { "x": 0.25, "y": 0.6 } },
                    { "name": "zones", "kind": "list", "value": ["A"], "choices": ["A", "B"] },
                    { "name": "h", "kind": "heading", "value": null }
                ]
            },
            "now": { "state": "running", "counters": { "kills": 12.0 }, "startedAt": "2026-12-15T10:00:00Z", "lastError": { "text": "x", "step": 3, "section": null },
                     "features": { "loot": { "state": "playing", "step": 2, "of": 5 }, "mode": { "state": "next", "at": "2026-12-15T10:05:00Z" } } }
        }))
        .unwrap();
        let m = view.r#macro.as_ref().unwrap();
        let o = &m.options;
        assert_eq!((o[0].num(), o[0].step, o[0].min_shown.as_deref()), (Some(500.), Some(100.), Some("0,1 s")));
        assert_eq!(o[1].num(), Some(1.));
        assert_eq!(o[2].text(), "Fast");
        assert!(matches!(o[3].value, Some(crate::macro_doc::OptVal::Point(p)) if p.x == 0.25 && p.y == 0.6));
        assert_eq!(o[4].ticked(), vec!["A".to_string()]);
        assert!(o[5].value.is_none());
        assert_eq!((m.areas_count, m.hotkey, view.now.counters["kills"].to_string()), (2, Some(1), "12".to_string()));
        assert!(view.now.started_at.is_some() && view.now.last_error.as_ref().is_some_and(|e| e.step == 3));
        let f = view.now.features.as_ref().unwrap();
        assert_eq!(f["loot"], FeatureNow::Playing { step: 2, of: 5 });
        assert!(matches!(f["mode"], FeatureNow::Next { .. }));
    }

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
