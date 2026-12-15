//! A macro as the page edits it (the core's page shape: camelCase, macro_rules::page_json). Typed throughout; a field
//! that may name one of the macro's settings ("$o1"), areas ("@a1") or a formula holds a `Val`, and fields this side
//! doesn't know ride along in `extra`. The core checks every macro again when it is saved (MacroRules.Check).
use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

/// A number, or a text standing in its place: a setting's name ("$o1"), an area's ("@a1"), a formula or a word.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Num(f64),
    Text(String),
}

impl Val {
    pub fn num(&self) -> Option<f64> {
        match self {
            Val::Num(n) => Some(*n),
            Val::Text(_) => None,
        }
    }
    pub fn text(&self) -> Option<&str> {
        match self {
            Val::Text(t) => Some(t),
            Val::Num(_) => None,
        }
    }
    /// The setting it names ("$o1" → "o1").
    pub fn setting(&self) -> Option<&str> {
        self.text().and_then(|t| t.strip_prefix('$'))
    }
}

impl From<f64> for Val {
    fn from(n: f64) -> Val {
        Val::Num(n)
    }
}
impl From<i64> for Val {
    fn from(n: i64) -> Val {
        Val::Num(n as f64)
    }
}
impl From<&str> for Val {
    fn from(t: &str) -> Val {
        Val::Text(t.to_string())
    }
}
impl From<String> for Val {
    fn from(t: String) -> Val {
        Val::Text(t)
    }
}

/// A whole number is written as one (the core reads int fields as ints).
fn write_num<S: Serializer>(n: f64, s: S) -> Result<S::Ok, S::Error> {
    if n.fract() == 0. && n.abs() < 9.0e15 { s.serialize_i64(n as i64) } else { s.serialize_f64(n) }
}

fn num_opt<S: Serializer>(n: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    match n {
        Some(n) => write_num(*n, s),
        None => s.serialize_none(),
    }
}

impl Serialize for Val {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Val::Num(n) => write_num(*n, s),
            Val::Text(t) => s.serialize_str(t),
        }
    }
}

impl<'de> Deserialize<'de> for Val {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Val, D::Error> {
        match Value::deserialize(d)? {
            Value::Number(n) => Ok(Val::Num(n.as_f64().unwrap_or(0.))),
            Value::String(t) => Ok(Val::Text(t)),
            other => Err(serde::de::Error::custom(format!("a number or a name, not {other}"))),
        }
    }
}

/// Part of the window, each value 0..1 of its width or height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn as_array(&self) -> [f32; 4] {
        [self.x as f32, self.y as f32, self.w as f32, self.h as f32]
    }
}

/// Where a step looks: a box of its own, or one of the macro's areas ("@a1").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Region {
    Box(Rect),
    Area(String),
}

impl Region {
    /// The area it names ("@a1" → "a1").
    pub fn area(&self) -> Option<&str> {
        match self {
            Region::Area(t) => t.strip_prefix('@'),
            Region::Box(_) => None,
        }
    }
    pub fn rect(&self) -> Option<Rect> {
        match self {
            Region::Box(r) => Some(*r),
            Region::Area(_) => None,
        }
    }
}

/// Words a step reading text takes: a list, or a list setting ("$o1").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Words {
    List(Vec<String>),
    Setting(String),
}

impl Words {
    pub fn is_empty(&self) -> bool {
        match self {
            Words::List(l) => l.is_empty(),
            Words::Setting(t) => t.is_empty(),
        }
    }
}

/// follow: what is kept on the line: one colour, or a box's edges (each a colour or "$name").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Marker {
    Colour(String),
    Edges(Edges),
    /// Anything else the file had, kept as it was (the core's check refuses it).
    Other(Value),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edges {
    pub left: String,
    pub right: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// What an "if" or "loopUntil" asks: "image", "text", "colour" (on the window's picture) or "var".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TestDoc {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<Region>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<Words>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Val>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One step; which fields it has depends on `kind` (macro_model.rs's MacroStep). `note`, `todo` and the form's own
/// marks (`fold`, `todo_was`, never saved) are the page's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StepDoc {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ms: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub double: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<Region>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dx: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dy: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notches: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gone: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test: Option<TestDoc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub times: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expr: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub macro_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker: Option<Marker>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until_gone_ms: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kp: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kd: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub predict: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold_ms: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat_key_ms: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_size: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat_until_gone_ms: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub each_after_ms: Option<Val>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<Words>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<bool>,
    /// The step's note, shown under it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// A template's to-dos: the fields still to set ("region", "image", "ms"…).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub todo: Option<Vec<String>>,
    /// The form's: a block folded shut.
    #[serde(rename = "_fold", skip_serializing_if = "std::ops::Not::not")]
    pub fold: bool,
    /// The form's: each to-do's field as it was when the template came, to tell when it is done.
    #[serde(rename = "_todoWas", skip_serializing_if = "Option::is_none")]
    pub todo_was: Option<BTreeMap<String, String>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl StepDoc {
    pub fn new(kind: &str) -> StepDoc {
        StepDoc { kind: kind.to_string(), ..Default::default() }
    }
}

/// A field's value by its page name, for the editor's boxes: a number field's `Val`, a text field's text as
/// `Val::Text`. Both sides of a step's or a test's fields go through these.
macro_rules! fields {
    ($t:ty { vals: [$($vf:ident = $vn:literal),*], texts: [$($tf:ident = $tn:literal),*], flags: [$($bf:ident = $bn:literal),*] }) => {
        impl $t {
            /// Every field `val` reads, by its page name.
            pub const PATHS: &'static [&'static str] = &[$($vn,)* $($tn,)*];
            fn own_val(&self, name: &str) -> Option<Option<Val>> {
                Some(match name {
                    $($vn => self.$vf.clone(),)*
                    $($tn => self.$tf.clone().map(Val::Text),)*
                    _ => return None,
                })
            }
            fn own_set(&mut self, name: &str, v: Option<Val>) -> bool {
                match name {
                    $($vn => self.$vf = v,)*
                    $($tn => self.$tf = v.map(|v| match v { Val::Text(t) => t, Val::Num(n) => num_text(n) }),)*
                    _ => return false,
                }
                true
            }
            /// A yes/no field by its page name.
            pub fn flag(&self, name: &str) -> Option<bool> {
                match name {
                    $($bn => self.$bf,)*
                    _ => self.extra.get(name).and_then(Value::as_bool),
                }
            }
            pub fn set_flag(&mut self, name: &str, v: Option<bool>) {
                match name {
                    $($bn => self.$bf = v,)*
                    _ => {
                        match v {
                            Some(b) => self.extra.insert(name.to_string(), Value::Bool(b)),
                            None => self.extra.remove(name),
                        };
                    }
                }
            }
        }
    };
}

/// A number as the page writes it: "3", "0.25".
pub fn num_text(n: f64) -> String {
    if n.fract() == 0. && n.abs() < 9.0e15 { format!("{}", n as i64) } else { format!("{n}") }
}

fn extra_val(extra: &Map<String, Value>, name: &str) -> Option<Val> {
    match extra.get(name)? {
        Value::Number(n) => n.as_f64().map(Val::Num),
        Value::String(t) => Some(Val::Text(t.clone())),
        _ => None,
    }
}

fn set_extra(extra: &mut Map<String, Value>, name: &str, v: Option<Val>) {
    match v {
        Some(v) => {
            extra.insert(name.to_string(), serde_json::to_value(v).unwrap_or(Value::Null));
        }
        None => {
            extra.remove(name);
        }
    }
}

fields!(TestDoc {
    vals: [threshold = "threshold", x = "x", y = "y", tolerance = "tolerance", value = "value"],
    texts: [image = "image", text = "text", colour = "colour", name = "name", op = "op"],
    flags: [not = "not"]
});

impl TestDoc {
    pub fn new(kind: &str) -> TestDoc {
        TestDoc { kind: kind.to_string(), ..Default::default() }
    }
    /// A field by its page name ("x", "colour"); a field this side doesn't know, from `extra`.
    pub fn val(&self, name: &str) -> Option<Val> {
        if name == "kind" {
            return Some(Val::Text(self.kind.clone()));
        }
        self.own_val(name).unwrap_or_else(|| extra_val(&self.extra, name))
    }
    pub fn set_val(&mut self, name: &str, v: Option<Val>) {
        if name == "kind" {
            self.kind = v.and_then(|v| v.text().map(str::to_string)).unwrap_or_default();
        } else if !self.own_set(name, v.clone()) {
            set_extra(&mut self.extra, name, v);
        }
    }
}

fields!(StepDoc {
    vals: [ms = "ms", x = "x", y = "y", threshold = "threshold", timeout_ms = "timeoutMs", dx = "dx", dy = "dy", notches = "notches",
        tolerance = "tolerance", times = "times", max = "max", value = "value", fps = "fps", until_gone_ms = "untilGoneMs",
        kp = "kp", kd = "kd", hold_ms = "holdMs", repeat_key_ms = "repeatKeyMs", min_size = "minSize",
        repeat_until_gone_ms = "repeatUntilGoneMs", each_after_ms = "eachAfterMs"],
    texts: [key = "key", button = "button", image = "image", text = "text", colour = "colour", name = "name", expr = "expr",
        macro_id = "macroId", from = "from", to = "to", file_name = "fileName", url = "url", target = "target", mode = "mode",
        note = "note"],
    flags: [double = "double", gone = "gone", predict = "predict", picture = "picture"]
});

impl StepDoc {
    /// A field by its page name: "ms", "colour", the marker's colour ("marker", or an edge's: "marker.left") or the
    /// test's ("test.x"); one this side doesn't know, from `extra`.
    pub fn val(&self, path: &str) -> Option<Val> {
        match path.split_once('.') {
            Some(("test", f)) => self.test.as_ref()?.val(f),
            Some(("marker", edge)) => match self.marker.as_ref()? {
                Marker::Edges(e) => match edge {
                    "left" => Some(Val::Text(e.left.clone())),
                    "right" => Some(Val::Text(e.right.clone())),
                    _ => extra_val(&e.extra, edge),
                },
                _ => None,
            },
            Some(_) => None,
            None if path == "kind" => Some(Val::Text(self.kind.clone())),
            None if path == "marker" => match self.marker.as_ref()? {
                Marker::Colour(t) => Some(Val::Text(t.clone())),
                _ => None,
            },
            None => self.own_val(path).unwrap_or_else(|| extra_val(&self.extra, path)),
        }
    }

    /// A field set by its page name (None takes it off); a test's field gives the step a test, an edge's the marker
    /// its edges.
    pub fn set_val(&mut self, path: &str, v: Option<Val>) {
        let text = |v: Option<Val>| v.map(|v| match v { Val::Text(t) => t, Val::Num(n) => num_text(n) });
        match path.split_once('.') {
            Some(("test", f)) => self.test.get_or_insert_with(TestDoc::default).set_val(f, v),
            Some(("marker", edge)) => {
                if !matches!(self.marker, Some(Marker::Edges(_))) {
                    self.marker = Some(Marker::Edges(Edges::default()));
                }
                if let Some(Marker::Edges(e)) = self.marker.as_mut() {
                    match edge {
                        "left" => e.left = text(v).unwrap_or_default(),
                        "right" => e.right = text(v).unwrap_or_default(),
                        _ => set_extra(&mut e.extra, edge, v),
                    }
                }
            }
            Some(_) => {}
            None if path == "kind" => self.kind = text(v).unwrap_or_default(),
            None if path == "marker" => self.marker = text(v).map(Marker::Colour),
            None => {
                if !self.own_set(path, v.clone()) {
                    set_extra(&mut self.extra, path, v);
                }
            }
        }
    }

    /// Whether a field is set.
    pub fn has(&self, path: &str) -> bool {
        match path {
            "region" => self.region.is_some(),
            "test" => self.test.is_some(),
            "words" => self.words.is_some(),
            "test.region" => self.test.as_ref().is_some_and(|t| t.region.is_some()),
            "test.words" => self.test.as_ref().is_some_and(|t| t.words.is_some()),
            "marker" => self.marker.is_some(),
            _ => self.val(path).is_some() || self.flag(path).is_some(),
        }
    }

    /// Every field that may name one of the macro's settings ("$o1"), with the step's test's ("test.x") and the
    /// marker's edges.
    pub fn paths(&self) -> Vec<String> {
        let mut out: Vec<String> = Self::PATHS.iter().map(|p| p.to_string()).collect();
        out.push("marker".into());
        if matches!(self.marker, Some(Marker::Edges(_))) {
            out.extend(["marker.left".to_string(), "marker.right".to_string()]);
        }
        if self.test.is_some() {
            out.extend(TestDoc::PATHS.iter().map(|p| format!("test.{p}")));
        }
        out
    }

    /// Where the step looks ("region", or its test's "test.region").
    pub fn region_at(&self, path: &str) -> Option<&Region> {
        match path {
            "test.region" => self.test.as_ref()?.region.as_ref(),
            _ => self.region.as_ref(),
        }
    }
    pub fn set_region(&mut self, path: &str, r: Option<Region>) {
        match path {
            "test.region" => self.test.get_or_insert_with(TestDoc::default).region = r,
            _ => self.region = r,
        }
    }
    pub fn words_at(&self, path: &str) -> Option<&Words> {
        match path {
            "test.words" => self.test.as_ref()?.words.as_ref(),
            _ => self.words.as_ref(),
        }
    }
    pub fn set_words(&mut self, path: &str, w: Option<Words>) {
        match path {
            "test.words" => self.test.get_or_insert_with(TestDoc::default).words = w,
            _ => self.words = w,
        }
    }
}

/// A value a macro setting holds: a number or text, a check, a list's ticks, or a point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OptVal {
    Check(bool),
    One(Val),
    List(Vec<String>),
    Point(Point),
    /// Anything else the file had, kept as it was (the core's check refuses it).
    Other(Value),
}

impl OptVal {
    pub fn num(&self) -> Option<f64> {
        match self {
            OptVal::One(v) => v.num(),
            OptVal::Check(b) => Some(if *b { 1. } else { 0. }),
            _ => None,
        }
    }
    pub fn text(&self) -> Option<&str> {
        match self {
            OptVal::One(v) => v.text(),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// A value the player may change on the macro's panel (macro_panel.rs's MacroOption).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OptionDoc {
    pub name: String,
    pub label: String,
    /// "number", "colour", "check", "key", "choice", "point", "list" or "heading".
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<OptVal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<OptVal>,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "num_opt")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "num_opt")]
    pub max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choices: Option<Vec<String>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for OptionDoc {
    fn default() -> OptionDoc {
        OptionDoc {
            name: String::new(),
            label: String::new(),
            kind: "number".into(),
            tab: None,
            value: None,
            default: None,
            min: None,
            max: None,
            unit: None,
            choices: None,
            extra: Map::new(),
        }
    }
}

/// A named box on the game ("a1"; steps name it "@a1").
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AreaDoc {
    pub name: String,
    pub label: String,
    pub colour: String,
    pub rect: Rect,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// What the player sees: the panel shown by itself, for which game, its tabs, and the counters' words.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PanelDoc {
    pub auto_show: bool,
    pub place_id: Option<i64>,
    pub tabs: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counter_labels: Option<BTreeMap<String, String>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A switch on the panel with steps of its own (macro_model.rs's MacroFeature).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FeatureDoc {
    pub id: String,
    pub option: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub every_ms: Option<i64>,
    pub on_fail: String,
    pub steps: Vec<StepDoc>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for FeatureDoc {
    fn default() -> FeatureDoc {
        FeatureDoc { id: String::new(), option: String::new(), every_ms: None, on_fail: "skip".into(), steps: Vec::new(), extra: Map::new() }
    }
}

/// When it runs by itself: "manual", "interval", "join" or "rejoin".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TriggerDoc {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub every_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_up_to: Option<i64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for TriggerDoc {
    fn default() -> TriggerDoc {
        TriggerDoc { kind: "manual".into(), every_seconds: None, wait_seconds: None, wait_up_to: None, extra: Map::new() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Size {
    pub w: i64,
    pub h: i64,
}

/// A macro (macro_model.rs's Macro, in the page's shape).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MacroDoc {
    /// Empty for one not saved yet.
    pub id: String,
    pub name: String,
    pub steps: Vec<StepDoc>,
    /// "selected", "all" or "accounts" (`account_ids`).
    pub targets: String,
    pub account_ids: Vec<String>,
    pub trigger: TriggerDoc,
    pub enabled: bool,
    pub hotkey: Option<i64>,
    pub jitter_ms: i64,
    pub jitter_px: i64,
    pub max_minutes: i64,
    /// "stop", "skip", "restart", "rejoin" or "alert".
    pub on_fail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stuck_minutes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorded_size: Option<Size>,
    pub options: Vec<OptionDoc>,
    pub areas: Vec<AreaDoc>,
    pub panel: PanelDoc,
    pub features: Vec<FeatureDoc>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for MacroDoc {
    fn default() -> MacroDoc {
        MacroDoc {
            id: String::new(),
            name: String::new(),
            steps: Vec::new(),
            targets: "selected".into(),
            account_ids: Vec::new(),
            trigger: TriggerDoc::default(),
            enabled: false,
            hotkey: None,
            jitter_ms: 40,
            jitter_px: 3,
            max_minutes: 10,
            on_fail: "stop".into(),
            stuck_minutes: None,
            recorded_size: None,
            options: Vec::new(),
            areas: Vec::new(),
            panel: PanelDoc::default(),
            features: Vec::new(),
            extra: Map::new(),
        }
    }
}

impl MacroDoc {
    pub fn option(&self, name: &str) -> Option<&OptionDoc> {
        self.options.iter().find(|o| o.name == name)
    }
    pub fn area(&self, name: &str) -> Option<&AreaDoc> {
        self.areas.iter().find(|a| a.name == name)
    }
    pub fn feature(&self, id: &str) -> Option<&FeatureDoc> {
        self.features.iter().find(|f| f.id == id)
    }
}

/// What a command carries: the page's macro, or (only from outside the window: the control door, the checks) input
/// that isn't one, passed on as it is for the core's checks to refuse.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Draft<T> {
    Document(T),
    Legacy(Value),
}

impl<T: serde::de::DeserializeOwned + Serialize> From<Value> for Draft<T> {
    fn from(value: Value) -> Self {
        if let Ok(doc) = serde_json::from_value::<T>(value.clone())
            && serde_json::to_value(&doc).ok().as_ref() == Some(&value)
        {
            return Self::Document(doc);
        }
        Self::Legacy(value)
    }
}

impl From<MacroDoc> for Draft<MacroDoc> {
    fn from(m: MacroDoc) -> Self {
        Self::Document(m)
    }
}
impl From<TestDoc> for Draft<TestDoc> {
    fn from(t: TestDoc) -> Self {
        Self::Document(t)
    }
}

pub type MacroDraft = Draft<MacroDoc>;
pub type TestDraft = Draft<TestDoc>;

/// A list of macros where one that can't be read is left out (and said in error.log) rather than the whole state.
pub fn lenient_list<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<MacroDoc>, D::Error> {
    let raw: Vec<Value> = Vec::deserialize(d)?;
    Ok(raw
        .into_iter()
        .filter_map(|v| match serde_json::from_value::<MacroDoc>(v) {
            Ok(m) => Some(m),
            Err(e) => {
                crate::hooks::note_file(&format!("Macros: one couldn't be read ({e}); left out of the list."));
                None
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn page_shape_round_trips() {
        let raw = json!({
            "id": "a", "name": "x", "targets": "selected", "accountIds": [], "enabled": false, "hotkey": null,
            "jitterMs": 40, "jitterPx": 3, "maxMinutes": 10, "onFail": "stop",
            "trigger": { "kind": "manual" },
            "steps": [
                { "kind": "wait", "ms": "$o1", "note": "hi", "future": true },
                { "kind": "click", "x": 0.5, "y": 0.25, "region": "@a1" },
                { "kind": "if", "test": { "kind": "colour", "colour": "#ff0000", "region": { "x": 0.1, "y": 0.2, "w": 0.3, "h": 0.4 } } },
                { "kind": "follow", "marker": { "left": "#00ff00", "right": "$o2" }, "words": ["a", "b"] },
                { "kind": "waitText", "words": "$o3", "timeoutMs": 5000 }
            ],
            "options": [
                { "name": "o1", "label": "Wait", "kind": "number", "value": 300 },
                { "name": "o2", "label": "Edge", "kind": "colour", "value": "#123456" },
                { "name": "o3", "label": "Words", "kind": "list", "value": ["x"] },
                { "name": "o4", "label": "Spot", "kind": "point", "value": { "x": 0.5, "y": 0.5 } },
                { "name": "o5", "label": "On", "kind": "check", "value": true }
            ],
            "areas": [{ "name": "a1", "label": "Bar", "colour": "#22c55e", "rect": { "x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2 } }],
            "panel": { "autoShow": false, "placeId": null, "tabs": [], "counterLabels": { "coins": "Coins" } },
            "features": [{ "id": "f1", "option": "o5", "onFail": "skip", "steps": [{ "kind": "key", "key": "E" }] }],
            "extra": 2
        });
        let doc: MacroDoc = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(doc.steps[0].ms, Some(Val::Text("$o1".into())));
        assert_eq!(doc.steps[1].region.as_ref().and_then(Region::area), Some("a1"));
        assert_eq!(doc.steps[0].extra.get("future"), Some(&json!(true)));
        assert_eq!(serde_json::to_value(&doc).unwrap(), raw);
    }

    #[test]
    fn malformed_input_rides_as_legacy() {
        for raw in [json!({ "id": 17 }), Value::Null, json!({ "steps": [{ "kind": "wait", "ms": true }] })] {
            assert!(matches!(MacroDraft::from(raw.clone()), Draft::Legacy(_)));
        }
    }
}
