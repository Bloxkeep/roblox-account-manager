//! What a tool page (the mini window, a macro panel, the overlay, a dialog) says to its window in the core, typed.
//! In this process it goes over as it is; written out it is the old `{"cmd": ..., "args": {...}}`, an act's args
//! carrying `"what"`.

use serde::Serialize;
use crate::macro_doc::OptVal;

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "cmd", content = "args", rename_all = "camelCase")]
pub enum PageMsg {
    /// What it drew (w, h), the window it drew in (vw, vh), the showing it drew for, and whether a panel is a pill.
    Size { w: f32, h: f32, vw: f32, vh: f32, seq: u64, pill: bool },
    /// The mini window's bar in its window: how far its middle is from the window's, and its width (in the page's
    /// pixels). Clicks past it go to what is behind.
    Shape { x: f32, w: f32 },
    /// Something clicked.
    Act(PageAct),
    /// The title row dragged: the core's window moves with the pointer.
    Drag,
}

/// A click, by the page it came from.
#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum PageAct {
    Dialog(DialogAct),
    Mini(MiniAct),
    Overlay(OverlayAct),
    Panel(PanelAct),
}

/// A dialog's buttons.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum DialogAct {
    /// The button at `index`, with its "don't ask again" tick.
    Pick { index: i64, remember: bool },
    Cancel,
}

/// The mini window's.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum MiniAct {
    Hide,
    Open,
    /// An account's window to the front / closed.
    Show { id: String },
    Close { id: String },
    /// Every Roblox window closed; `remember`: don't ask again.
    CloseAll { remember: bool },
}

/// The overlay's (a point, a dot of a step, an area picked on the game's window), as shares of its size.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum OverlayAct {
    Done,
    Cancel,
    Pick { x: f64, y: f64 },
    Dot { step: i64, x: f64, y: f64 },
    Draw { x: f64, y: f64, w: f64, h: f64 },
    Area { name: String, x: f64, y: f64, w: f64, h: f64 },
}

/// A macro panel's.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "what", rename_all = "camelCase")]
pub enum PanelAct {
    Target { id: String },
    Pause { paused: bool },
    Opacity { percent: u8 },
    Run,
    Stop,
    /// An option given a value (a number, a colour, on or off as 1 or 0).
    #[serde(rename = "set")]
    SetValue { name: String, value: OptVal },
    /// An option given a key.
    #[serde(rename = "set")]
    SetKey { name: String, key: String },
    Nudge { name: String, by: f64 },
    Typed { name: String, text: String },
    Reset,
    UndoReset,
    PickColour { name: String },
    PickPoint { name: String },
    Areas,
    Hide,
    Snap,
    Away,
    /// The macro opened in its editor, at a step and section when one is named.
    Edit { step: Option<i64>, section: Option<String> },
}

impl From<DialogAct> for PageAct {
    fn from(a: DialogAct) -> Self {
        PageAct::Dialog(a)
    }
}
impl From<MiniAct> for PageAct {
    fn from(a: MiniAct) -> Self {
        PageAct::Mini(a)
    }
}
impl From<OverlayAct> for PageAct {
    fn from(a: OverlayAct) -> Self {
        PageAct::Overlay(a)
    }
}
impl From<PanelAct> for PageAct {
    fn from(a: PanelAct) -> Self {
        PageAct::Panel(a)
    }
}

impl PanelAct {
    /// The option it is about ("" for the panel's own buttons).
    pub fn name(&self) -> &str {
        match self {
            PanelAct::SetValue { name, .. }
            | PanelAct::SetKey { name, .. }
            | PanelAct::Nudge { name, .. }
            | PanelAct::Typed { name, .. }
            | PanelAct::PickColour { name }
            | PanelAct::PickPoint { name } => name,
            _ => "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn written_out_as_the_page_wrote_it() {
        let v = serde_json::to_value(PageMsg::Act(PanelAct::SetKey { name: "k".into(), key: "F".into() }.into())).unwrap();
        assert_eq!(v, json!({ "cmd": "act", "args": { "what": "set", "name": "k", "key": "F" } }));
        let v = serde_json::to_value(PageMsg::Act(MiniAct::CloseAll { remember: true }.into())).unwrap();
        assert_eq!(v, json!({ "cmd": "act", "args": { "what": "closeAll", "remember": true } }));
        assert_eq!(serde_json::to_value(PageMsg::Drag).unwrap(), json!({ "cmd": "drag" }));
        let v = serde_json::to_value(PageMsg::Act(PanelAct::SetValue { name: "on".into(), value: OptVal::One(1.into()) }.into())).unwrap();
        assert_eq!(v, json!({ "cmd": "act", "args": { "what": "set", "name": "on", "value": 1 } }));
        let v = serde_json::to_value(PageMsg::Act(PanelAct::SetValue { name: "z".into(), value: OptVal::List(vec!["A".into()]) }.into())).unwrap();
        assert_eq!(v, json!({ "cmd": "act", "args": { "what": "set", "name": "z", "value": ["A"] } }));
    }
}
