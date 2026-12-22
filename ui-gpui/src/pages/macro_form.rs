// The macro form (the old MacroEditor.tsx and MacroPicture.tsx), open in place of Auto's list. Left: the macro's name
// and Try it, a template to start from (a new macro with no steps), the steps (add one by kind, a block with its end;
// open one to set what it does, its note and the values the player may change; move, duplicate, delete), a recording's
// steps, and what the player sees (the panel's settings). Right: the game (a still of a Roblox window from
// macroPicture: each step's numbered dot and each area's box, dragged there; a click sets the open step's point, a drag
// draws its area, a picture step cuts its picture from it; Edit on game draws the same on the window itself), the
// areas, Try it's outcome; then when and where it runs. The macro is held as the app keeps it (saveMacro's "macro"), a
// JSON value edited in place, so what this form doesn't draw (a feature's steps, the panel's tabs) rides along.
// What stops a save is marked on its step; the app checks again on Save (MacroRules.Check).
use bk_base::cmd::Cmd;
use bk_base::macro_doc::{AreaDoc, FeatureDoc, MacroDoc, Marker, OptVal, OptionDoc, Point as XY, Rect, Region, StepDoc, TestDoc, Val, Words};
use bk_base::reply::{GamePick, MacroPicture, MacroTemplate, MacroTemplates, MacroTrial};
use bk_base::state::MacroRunDto;
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
    sync::Arc,
};

use base64::Engine;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{prelude::*, *};
use crate::{i18n::I18n, kit::*, shell::Root, theme::*};
use crate::ask::answer;

mod values;
mod step_boxes;
mod form_boxes;
mod on_game;
mod save_checks;
mod words;
mod drawing;
use values::*;
use step_boxes::*;
pub(crate) use form_boxes::*;
pub(crate) use on_game::*;
use save_checks::*;
pub(crate) use words::*;
pub(crate) use drawing::*;

/// The kinds Add step offers, by group (macros.ts's STEP_GROUPS).
const GROUPS: [(&str, &[&str]); 6] = [
    ("keys", &["key", "down", "up", "type"]),
    ("mouse", &["click", "clickImage", "clickColour", "move", "camera", "scroll", "follow"]),
    ("wait", &["wait", "waitImage", "waitText", "waitColour", "waitStill"]),
    ("check", &["if", "else"]),
    ("flow", &["loop", "loopUntil", "break", "stop", "recover"]),
    ("other", &["setVar", "addVar", "read", "write", "call", "rejoin", "alert"]),
];
const OPS: [&str; 8] = [">=", "<=", "=", ">", "<", "!=", "has", "!has"];
const MAX_STEPS: usize = 5000;
/// From this many steps (a long recording) only the rows near the view are drawn; the rest is empty space of their
/// height (MacroEditor.tsx's DRAW_NEAR_FROM): 5000 rows drawn every frame made the editor crawl.
const DRAW_NEAR_FROM: usize = 600;
/// Drawn above and below the view.
const NEAR_PX: f32 = 900.;
const MAX_AREAS: usize = 8;
const MAX_OPTIONS: usize = 30;
const MAX_NOTE: usize = 80;
/// A picture step's picture, cut from a still: at most this many pixels each way.
const MAX_CUT: u32 = 256;
/// The open step's boxes, at most.
const BOXES: usize = 8;
/// Step pictures kept decoded for their thumbnails.
const THUMBS: usize = 24;
const MOUSE_KEYS: [&str; 3] = ["MouseLeft", "MouseRight", "MouseMiddle"];
const AREA_COLOURS: [&str; 8] = ["#22c55e", "#f59e0b", "#3b82f6", "#ec4899", "#a855f7", "#14b8a6", "#ef4444", "#eab308"];
/// The settings made on the panel, kept while no step names them.
const FREE: [&str; 4] = ["check", "choice", "list", "heading"];
/// The smallest box on the still (a share of the window).
const MIN_BOX: f32 = 0.02;
/// The icons a template may name that this page has.
const ICONS: [&str; 22] = [
    "keyboard", "mouse", "image", "clock", "search", "branch", "repeat", "stop", "refresh", "message", "gauge", "play", "bell", "tag", "palette", "sort", "eye", "edit", "wrench", "layers", "star", "gamepad",
];

type Spec = (&'static str, &'static str, Bx);

/// A still of the game: the picture, and its size in the window's pixels.
struct Pic {
    image: Arc<Image>,
    w: f32,
    h: f32,
}

/// What the app saw on the window while Try it ran (macroSeen): its frame and the boxes where things were found.
struct Seen {
    pic: Pic,
    boxes: Vec<[f32; 4]>,
}

struct Trial {
    id: String,
    account: String,
    since: i64,
    /// The steps it plays: a feature's (its id), or the main ones.
    sec: Option<String>,
}

/// A line of Try it's results (MacroPicture.tsx's TryLines): a step it got past ("Step 2 found it: …"), or where it
/// found nothing.
struct TryLine {
    step: usize,
    ok: bool,
    text: String,
}

#[derive(Clone, PartialEq)]
enum DragKind {
    /// A step's dot.
    Dot(usize),
    /// An area moved by its box, or sized by its corner.
    Move(String),
    Size(String),
    /// Around the thing a picture step looks for.
    Cut,
    /// The open step's area drawn.
    Draw(Option<usize>),
}

struct Drag {
    kind: DragKind,
    from: (f32, f32),
    to: (f32, f32),
    /// The dot's point or the box as it was ([x, y, w, h], shares of the window).
    orig: [f32; 4],
}

#[derive(Clone, Copy)]
enum ListBox {
    Area,
    Label,
    Choices,
    /// What the panel calls a counter (panel.counterLabels).
    Counter,
}

pub struct Form {
    /// The macro as the app keeps it.
    m: MacroDoc,
    is_new: bool,
    /// What the form held as it opened (`snapshot`): leaving with something else asks "Discard changes?" first.
    start: Option<Snap>,
    history: RefCell<History>,
    recovery: Option<Snap>,
    simple: bool,
    debug: bool,
    breakpoints: HashSet<(Option<String>, usize)>,
    name: Entity<InputState>,
    /// "Every": the number, and whether it counts minutes (else seconds).
    every: Entity<InputState>,
    every_min: bool,
    /// Stop after (minutes); the random extra wait (seconds) and click offset (px).
    max: Entity<InputState>,
    jit_ms: Entity<InputState>,
    jit_px: Entity<InputState>,
    /// A join's wait in the game before it runs (seconds), and the most of a random one.
    wait: Entity<InputState>,
    wait_up: Entity<InputState>,
    /// The step open, its boxes (what each holds is the step's to say: `specs`) and its note.
    open: Option<usize>,
    boxes: Vec<Entity<InputState>>,
    note: Entity<InputState>,
    /// Add step's kinds shown; the open step's key list shown; its "Press a key" box listening.
    adding: bool,
    keys: bool,
    capture: bool,
    key_focus: FocusHandle,
    pub error: Option<String>,
    /// Save or Try was pressed: the form's own problems are said at its foot too.
    tried: bool,
    saving: bool,
    pub scroll: ScrollHandle,
    // ── the game ──
    /// The account whose window the still, Edit on game, Try it and Record use.
    account: String,
    picture: Option<Pic>,
    seen: Option<Seen>,
    taking: bool,
    /// The picture step being cut, and a drag on the still.
    cutting: Option<usize>,
    drag: Option<Drag>,
    frame: Rc<Cell<Option<Bounds<Pixels>>>>,
    picking: bool,
    /// The step a point or colour picked on the game goes to when the click comes (moved with the steps; None once
    /// that step is gone).
    pick_at: Option<usize>,
    on_game: bool,
    /// A line under the still (what to do now).
    say: Option<String>,
    // ── areas and settings: their name boxes, by name ──
    area_boxes: Vec<(String, Entity<InputState>)>,
    opt_boxes: Vec<(String, Entity<InputState>)>,
    choice_boxes: Vec<(String, Entity<InputState>)>,
    place: Entity<InputState>,
    /// "Area {n}" in the page's language.
    area_n: String,
    // ── templates, Try it, recording ──
    templates: Option<Vec<MacroTemplate>>,
    trial: Option<Trial>,
    recording: bool,
    /// Recorded steps waiting: added to the end, in place of the steps, or thrown away.
    pending: Option<(Vec<StepDoc>, bk_base::macro_doc::Size)>,
    thumbs: RefCell<Vec<(u64, Arc<Image>)>>,
    // ── features, the panel's tabs, counters ──
    /// The list of steps shown: a feature's (its id), or the main steps (None).
    sec: Option<String>,
    feat_name: Entity<InputState>,
    feat_every: Entity<InputState>,
    feat_every_min: bool,
    /// The panel's tab shown, the shown tab's name box, and the setting whose "Move to tab" row is open.
    tab_sel: Option<String>,
    tab_name: Entity<InputState>,
    tab_menu: Option<String>,
    /// "Add to panel" open, and when it last closed (a click on its button then does not open it again at once).
    add_menu: bool,
    add_closed: Option<std::time::Instant>,
    /// New name… open on a step's counter (the step, where its name goes), and its two boxes.
    naming: Option<(usize, &'static str)>,
    counter_name: Entity<InputState>,
    counter_label: Entity<InputState>,
    counter_boxes: Vec<(String, Entity<InputState>)>,
    /// A step (an If or a Repeat with its block) dragged by its handle: where it is now and how many rows it takes.
    step_drag: Option<(usize, usize)>,
    /// How it runs shown in full under its one-line summary (closed at first, so a new macro's templates stay in view).
    run_open: bool,
    /// The step whose ⋮ menu is open, and the one a click outside just closed (its own ⋮ must not open it again).
    step_menu: Option<usize>,
    step_menu_shut: Option<(usize, std::time::Instant)>,
    /// Add step's search box (MacroEditor.tsx's AddList), and the place a row's "+" chose for the next step (None:
    /// after the open one, else at the end).
    search: Entity<InputState>,
    add_here: Option<usize>,
    /// Try it's lines so far, the step it was on when last drawn, and whether its end was seen (MacroEditor.tsx's
    /// lines, lastStep: written while drawing, as the web editor's effect did on each change of the run).
    lines: RefCell<Vec<TryLine>>,
    /// A long list (DRAW_NEAR_FROM steps on): where the rows' list stood in the window and the window's height, as the
    /// last frame measured them, and each step's rows' height once drawn (by its index).
    near_at: Rc<Cell<(f32, f32)>>,
    near_tall: Rc<RefCell<std::collections::HashMap<usize, f32>>>,
    last_step: Cell<Option<usize>>,
    trial_over: Cell<bool>,
    /// This form's number: a late reply (save, still, Try it, Record) for a form since closed is dropped.
    id: u64,
    /// The problems as last worked out, and the fingerprint of what they were worked out from.
    probs: RefCell<Option<(u64, Rc<Vec<Prob>>)>>,
}

/// The next form's number.
static FORMS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The form open now, when it is still the one with this number.
fn form_of(r: &mut Root, id: u64) -> Option<&mut Form> {
    r.auto.macro_form.as_mut().filter(|f| f.id == id)
}

/// What the form holds as typed (the macro and the boxes' text): leaving with something else asks first. Not checked
/// for problems, so a macro that can't be saved yet still asks.
#[derive(Default)]
struct History {
    current: Option<Snap>,
    past: Vec<Snap>,
    next: Vec<Snap>,
    hash: Option<u64>,
    dirty: bool,
    changed_at: Option<std::time::Instant>,
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Snap {
    m: MacroDoc,
    boxes: [String; 7],
    every_min: bool,
}

fn snapshot(f: &Form, cx: &App) -> Snap {
    // Without the form's own marks: a block folded or unfolded is the view, not a change to the macro, and asked
    // "Discard changes?" on Back with nothing changed.
    let mut m = f.m.clone();
    strip_marks(&mut m);
    Snap {
        m,
        boxes: [text(&f.name, cx), text(&f.every, cx), text(&f.max, cx), text(&f.jit_ms, cx), text(&f.jit_px, cx), text(&f.wait, cx), text(&f.wait_up, cx)],
        every_min: f.every_min,
    }
}

/// Whether leaving now would lose something.
fn changed(r: &Root, cx: &App) -> bool {
    r.auto.macro_form.as_ref().is_some_and(|f| Some(snapshot(f, cx)) != f.start)
}

const MAX_FEATURES: usize = 10;
const MAX_TABS: usize = 6;
/// The kinds Add step lists as used lately (MacroEditor.tsx's RECENT).
const RECENT: usize = 5;

/// `kind` added by Add step: first in its recent list (`auto::Data::recent_kinds`).
fn remember(r: &mut Root, kind: &'static str) {
    let l = &mut r.auto.recent_kinds;
    l.retain(|k| *k != kind);
    l.insert(0, kind);
    l.truncate(RECENT);
}

/// Other words a search finds a kind by (macros.ts's SYNONYMS).
fn synonyms(kind: &str) -> &'static [&'static str] {
    match kind {
        "key" => &["press", "hit", "bấm", "nhấn", "phím"],
        "down" => &["press", "bấm", "nhấn"],
        "click" => &["tap", "mouse", "bấm", "nhấn", "chuột"],
        "setVar" => &["variable", "formula", "math", "random", "biến", "công thức", "tính"],
        "addVar" => &["variable", "biến", "cộng"],
        "read" => &["ocr", "number", "coins", "money", "clipboard", "file", "web", "đọc", "số", "tiền"],
        "write" => &["clipboard", "file", "web", "webhook", "log", "save", "ghi", "lưu", "chép"],
        "call" => &["function", "sub", "run", "macro", "gọi", "chạy"],
        "wait" => &["sleep", "delay", "pause", "chờ", "đợi"],
        "waitImage" | "waitText" | "waitColour" | "waitStill" => &["chờ", "đợi"],
        "loop" => &["loop", "again", "lặp"],
        "loopUntil" => &["loop", "lặp"],
        "break" => &["exit", "leave", "thoát"],
        "if" => &["when", "check", "nếu"],
        "else" => &["otherwise", "ngược lại"],
        _ => &[],
    }
}

/// The kinds that fit where a step would go in (macros.ts's kindsAt): an Otherwise straight inside an If without one,
/// Leave the repeat inside a repeat, one If stuck, in the main steps only; in Add step's order.
fn kinds_fit(steps: &[StepDoc], at: usize, feature: bool) -> Vec<&'static str> {
    let mut stack: Vec<(bool, bool)> = Vec::new();
    for st in steps.get(..at.min(steps.len())).unwrap_or(&[]) {
        match st.kind.as_str() {
            "if" => stack.push((true, false)),
            "loop" | "loopUntil" => stack.push((false, false)),
            "else" => {
                if let Some(top) = stack.last_mut() {
                    top.1 = true;
                }
            }
            k if ender(k) => {
                stack.pop();
            }
            _ => {}
        }
    }
    let fits = |kind: &str| match kind {
        "else" => stack.last().is_some_and(|(is_if, has_else)| *is_if && !*has_else),
        "break" => stack.iter().any(|(is_if, _)| !*is_if),
        "recover" => !feature && !steps.iter().any(|st| st.kind == "recover"),
        _ => true,
    };
    GROUPS.iter().flat_map(|(_, kinds)| kinds.iter().copied()).filter(|k| fits(k)).collect()
}

/// Add step's search (MacroEditor.tsx's AddList): the kinds whose name, group or other words hold every word typed
/// (case and Vietnamese marks aside), those whose name starts with the first word first.
fn step_matches(root: &Root, q: &str, fit: &[&'static str]) -> Vec<&'static str> {
    let words: Vec<String> = crate::kit::folded(q.trim()).split_whitespace().map(str::to_string).collect();
    let Some(first) = words.first() else { return Vec::new() };
    let name = |k: &str| root.tr(&format!("macro.kind.{k}"));
    let mut out: Vec<&'static str> = Vec::new();
    for (g, kinds) in GROUPS {
        for k in kinds.iter().copied().filter(|k| fit.contains(k)) {
            let mut hay = vec![name(k), root.tr(&format!("macro.grp.{g}"))];
            hay.extend(synonyms(k).iter().map(|x| x.to_string()));
            let hay = crate::kit::folded(&hay.join(" "));
            if words.iter().all(|w| hay.contains(w.as_str())) {
                out.push(k);
            }
        }
    }
    out.sort_by_key(|k| !crate::kit::folded(&name(k)).starts_with(first.as_str()));
    out
}

// ── the form's own marks on a step, never saved: a folded block, a template's to-dos as they were when it opened ──

fn is_folded(st: &StepDoc) -> bool {
    st.fold
}

/// A to-do's field as it is now (MacroEditor.tsx's sig): an area by its box on the game, a setting by its value.
fn todo_sig(m: &MacroDoc, st: &StepDoc, field: &str) -> String {
    fn sig<T: serde::Serialize>(v: &T) -> String {
        serde_json::to_string(v).unwrap_or_default()
    }
    if field == "region" {
        return match area_ref(st.region.as_ref()).and_then(|n| m.area(n)) {
            Some(a) => sig(&a.rect),
            None => sig(&st.region),
        };
    }
    let v = st.val(field);
    match opt_ref(v.as_ref()).and_then(|n| m.option(n)) {
        Some(o) => sig(&o.value),
        None => sig(&v),
    }
}

/// A template's to-dos (the fields it marked on its steps, "todo") noted as they are now: each is done once changed.
fn mark_todos(m: &mut MacroDoc) {
    let was: Vec<Option<std::collections::BTreeMap<String, String>>> = m
        .steps
        .iter()
        .map(|st| {
            let fields = st.todo.as_deref().unwrap_or_default();
            (!fields.is_empty() && st.todo_was.is_none()).then(|| fields.iter().map(|f| (f.clone(), todo_sig(m, st, f))).collect())
        })
        .collect();
    for (st, w) in m.steps.iter_mut().zip(was) {
        if w.is_some() {
            st.todo_was = w;
        }
    }
}

/// The template's to-dos: the step each is on, its field, and whether it is done (MacroEditor.tsx's todoList).
fn todo_items(m: &MacroDoc) -> Vec<(usize, String, bool)> {
    let mut out = Vec::new();
    for (i, st) in m.steps.iter().enumerate() {
        let Some(was) = st.todo_was.as_ref() else { continue };
        for field in st.todo.as_deref().unwrap_or_default() {
            let done = was.get(field).is_none_or(|w| *w != todo_sig(m, st, field));
            out.push((i, field.clone(), done));
        }
    }
    out
}

/// The macro as saved: each step keeps only the to-dos not done yet (MacroEditor.tsx's clean), the form's marks go.
fn finish_marks(m: &mut MacroDoc) {
    let still: Vec<Option<Vec<String>>> = m
        .steps
        .iter()
        .map(|st| {
            let was = st.todo_was.as_ref()?;
            Some(st.todo.as_deref().unwrap_or_default().iter().filter(|f| was.get(*f).is_some_and(|w| *w == todo_sig(m, st, f))).cloned().collect())
        })
        .collect();
    for (st, left) in m.steps.iter_mut().zip(still) {
        match left {
            Some(l) if l.is_empty() => st.todo = None,
            Some(l) => st.todo = Some(l),
            None => {}
        }
    }
    strip_marks(m);
}

/// The form's marks off every step (the main ones and each feature's).
fn strip_marks(m: &mut MacroDoc) {
    for st in m.steps.iter_mut().chain(m.features.iter_mut().flat_map(|f| f.steps.iter_mut())) {
        st.fold = false;
        st.todo_was = None;
    }
}

/// What a template needs from the game before it works (MacrosView.tsx's needsText): a picture of the button, an area
/// on it, or that it is ready as it is.
fn needs_text(root: &Root, tp: &MacroDoc) -> String {
    let todo: HashSet<&str> = tp.steps.iter().flat_map(|x| x.todo.as_deref().unwrap_or_default().iter().map(String::as_str)).collect();
    let pic = todo.contains("image");
    let area = todo.contains("region") || !tp.areas.is_empty();
    let what: Vec<String> = [(pic, "macro.tpl.needs.pic"), (area, "macro.tpl.needs.area")].into_iter().filter(|(on, _)| *on).map(|(_, k)| root.tr(k)).collect();
    match what.as_slice() {
        [] => root.tr("macro.tpl.needs.none"),
        [one] => root.i18n.tv("macro.tpl.needs", &[("what", one)]),
        [a, b, ..] => root.i18n.tv("macro.tpl.needs", &[("what", &root.i18n.tv("macro.tpl.both", &[("a", a), ("b", b)]))]),
    }
}

