// The desktop widgets: the accounts playing now (one that dropped first, with its Rejoin), the games to go back into, a
// game's number (Game stats) and how loaded the PC is, as pieces of glass (glass.rs) on the Windows desktop, under every other window. One see-through window for them all, in
// this process, so they cost one window's memory; switched off, it is gone. It is drawn again only when what it shows
// changes (the figures every few seconds at most, the times once a minute), and not at all while something fills its screen.
use std::{
    cell::Cell,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use futures::{
    FutureExt, StreamExt,
    channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
};
use gpui_kit::{prelude::*, *};
use serde_json::json;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow},
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

use crate::{
    glass::{self, Ink, Piece, ROOM},
    i18n::I18n,
    images,
    kit::{LOAD_FULL, Tip, ring_on},
    pages::{accounts, farm, home},
    shell::{AccountDto, Root},
    theme::{T_M, font_name},
};

mod life;
use life::{Life, Stand};

/// The switch, and where they were dragged to (the window's corner on the desktop, in its pixels).
const ON: &str = "widgets";
const PLACE: &str = "widgetsPlace";
/// The number shown: its game and its name, as last picked in Game stats.
const FIGURE: &str = "widgetsFigure";

const WIDE: f32 = 356.;
const GAP: f32 = 14.;
const ROW: f32 = 56.;
const ROWS: usize = 3;
const GAMES: usize = 4;
const TILE: f32 = 74.;
/// The two small pieces side by side, and the PC's alone, across.
const SMALL: f32 = (WIDE - GAP) / 2.;
const LOW: f32 = 96.;
/// How often the figures are looked at.
const EVERY: Duration = Duration::from_secs(5);

/// How long they take to go before their window does.
const GOES: Duration = Duration::from_millis(360);

/// What they show: compared with the last, so a state that changes nothing here draws nothing.
#[derive(Clone, Debug, Default, PartialEq)]
struct View {
    lang: &'static str,
    locked: bool,
    playing: usize,
    rows: Vec<Row>,
    /// Accounts in a game past those with a row.
    more: usize,
    games: Vec<Tile>,
    /// Who Quick play opens a game with.
    who: Vec<String>,
    who_name: String,
    figure: Option<farm::Figure>,
    pc: Pc,
}

/// How loaded the PC is, in percent.
#[derive(Clone, Debug, Default, PartialEq)]
struct Pc {
    cpu: Option<i64>,
    ram: Option<i64>,
    /// Read while Roblox runs.
    gpu: Option<i64>,
    /// The words in front, and those beside them: how many more windows fit, else the RAM free.
    big: String,
    small: String,
    tip: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    id: String,
    name: String,
    /// The game, or how it is.
    sub: String,
    face: String,
    letter: (String, Hsla),
    dropped: bool,
    /// Its Roblox window is open: a click brings it up.
    here: bool,
    since: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
struct Tile {
    place: i64,
    name: String,
    icon: String,
}

/// The widgets as the main window keeps them.
#[derive(Default)]
pub struct Widgets {
    open: Option<WindowHandle<Desk>>,
    /// Switched off, and still on their way out.
    going: Option<WindowHandle<Desk>>,
    shown: View,
    /// When one of them last asked something of the app: a question or a failure that comes back brings the app up.
    asked: Option<Instant>,
    /// The game's number as last worked out: from which reports and picks, when.
    figure: Option<farm::Figure>,
    figure_from: Option<(u64, &'static str, Option<String>, Option<String>)>,
    figure_at: Option<Instant>,
    pc_at: Option<Instant>,
}

/// While something fills their screen nothing is looked at for them.
static COVERED: AtomicBool = AtomicBool::new(false);

/// Their window.
pub struct Desk {
    i18n: I18n,
    root: WeakEntity<Root>,
    view: View,
    /// What came in while something filled the screen: drawn after.
    waiting: Option<View>,
    covered: bool,
    glass: Option<Arc<RenderImage>>,
    dark: bool,
    /// Buttons just clicked, quiet until the app's answer shows.
    pressed: Vec<(String, Instant)>,
    life: Life,
    flow: Flow,
    /// The glass shown is one of those drawn on the way: drawn again where they stand.
    flowed: bool,
    bent: Instant,
}

/// Their glass while they are carried.
#[derive(Default)]
enum Flow {
    #[default]
    None,
    /// The screen's wallpaper is being read, or a frame drawn.
    Busy,
    /// Ready for the next frame; for which screen, scale and pieces it is.
    Ready(Box<glass::Carried>, Ground),
}

/// The screen (x, y, w, h), its scale and the pieces a glass is drawn for.
#[derive(Clone, PartialEq)]
struct Ground {
    screen: (i32, i32, i32, i32),
    scale: f32,
    parts: Vec<Piece>,
    size: (f32, f32),
}

/// What happens to the window from outside.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ev {
    /// The wallpaper may be another.
    Wall,
    /// The screens, their scale, the pieces, or the window's place changed.
    Place,
    /// Another window came to the front.
    Front,
}

static EVENTS: Mutex<Option<UnboundedSender<Ev>>> = Mutex::new(None);

fn tell(ev: Ev) {
    if let Some(tx) = EVENTS.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
        let _ = tx.unbounded_send(ev);
    }
}

/// A shot's or a try's own switch: "show" puts them on the desktop, a file's name draws them unseen into that picture.
#[cfg(feature = "shot")]
fn asked_by_shot() -> Option<String> {
    std::env::var("BLOXKEEP_SHOT_WIDGETS").ok()
}
#[cfg(not(feature = "shot"))]
fn asked_by_shot() -> Option<String> {
    None
}

/// BLOXKEEP_SHOT_WIDGETS_RAM=1: the widgets off, on, off, on, off in one run, the process's memory said after each.
#[cfg(feature = "shot")]
static HELD_OFF: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "shot")]
pub fn measure(r: &Root, cx: &mut Context<Root>) {
    use Ordering::Relaxed;
    static ONCE: std::sync::Once = std::sync::Once::new();
    if std::env::var_os("BLOXKEEP_SHOT_WIDGETS_RAM").is_none() {
        return;
    }
    let main = r.hwnd.unwrap_or(0);
    ONCE.call_once(|| {
        HELD_OFF.store(true, Relaxed);
        cx.spawn(async move |this, cx| {
            // (The app's own window drawing as it does when open, unseen: its share of the card is there from the start.)
            // SAFETY: plain calls on our own window; an int on the stack.
            unsafe {
                use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
                let cloak: i32 = 1;
                DwmSetWindowAttribute(main as HWND, DWMWA_CLOAK as _, &cloak as *const i32 as *const _, 4);
                ShowWindow(main as HWND, SW_SHOWNOACTIVATE);
            }
            for i in 0..5 {
                let off = i % 2 == 0;
                HELD_OFF.store(off, Relaxed);
                let _ = this.update(cx, |r, cx| follow(r, cx));
                cx.background_executor().timer(Duration::from_secs(if i == 0 { 14 } else { 8 })).await;
                eprintln!("widgets {}: {}", if off { "off" } else { "on " }, crate::mem_tally::now());
            }
        })
        .detach();
    });
}

pub fn on() -> bool {
    #[cfg(feature = "shot")]
    if HELD_OFF.load(Ordering::Relaxed) {
        return false;
    }
    match asked_by_shot() {
        // (In a try the switch works too.)
        Some(to) => to != "show" || crate::prefs::get(ON).and_then(|v| v.as_bool()).unwrap_or(true),
        None if cfg!(feature = "shot") => false,
        None => crate::prefs::get(ON).and_then(|v| v.as_bool()).unwrap_or(false),
    }
}

/// The switch, pressed in the app's window `from`. They come up on the screen that one is on: on another, where they
/// stood before, whoever pressed it sees nothing happen.
pub fn toggle(r: &mut Root, from: &Window, cx: &mut Context<Root>) {
    let now = !on();
    crate::prefs::set(ON, json!(now));
    if now && let Some(app) = crate::hwnd_of(from) {
        let (_, size) = pieces(&view_of(r, cx));
        // SAFETY: a query about our own window into this frame's own value.
        let app = unsafe {
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            GetWindowRect(app as HWND, &mut r);
            r
        };
        if let Some((x, y)) = place_beside(kept_place(), ((app.left + app.right) / 2, (app.top + app.bottom) / 2), size) {
            crate::prefs::set(PLACE, json!([x, y]));
        }
    }
    follow(r, cx);
    cx.notify();
}

/// Called whenever what the app knows changed: the widgets made, told or closed.
pub fn follow(r: &mut Root, cx: &mut Context<Root>) {
    if !on() {
        if let Some(h) = r.widgets.open.take() {
            r.widgets = Widgets::default();
            if cx.reduce_motion() || h.update(cx, |d, _, cx| d.leave(cx)).is_err() {
                let _ = h.update(cx, |_, window, _| window.remove_window());
                return;
            }
            r.widgets.going = Some(h);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(GOES).await;
                let _ = this.update(cx, |r, cx| {
                    if r.widgets.going == Some(h) {
                        r.widgets.going = None;
                        let _ = h.update(cx, |_, window, _| window.remove_window());
                    }
                });
            })
            .detach();
        }
        return;
    }
    // (On again already: the window there first, it takes its hook on the desktop with it.)
    if let Some(h) = r.widgets.going.take() {
        let _ = h.update(cx, |_, window, _| window.remove_window());
    }
    look_at_figure(r);
    let mut view = view_of(r, cx);
    // (The load moves at every look: drawn every few seconds, not with each thing the app says.)
    if view.pc != r.widgets.shown.pc {
        if view.lang == r.widgets.shown.lang && r.widgets.shown.pc.ram.is_some() && r.widgets.pc_at.is_some_and(|at| at.elapsed() < EVERY - Duration::from_millis(500)) {
            view.pc = r.widgets.shown.pc.clone();
        } else {
            r.widgets.pc_at = Some(Instant::now());
        }
    }
    if r.widgets.open.is_some() && r.widgets.shown == view {
        return;
    }
    r.widgets.shown = view.clone();
    if let Some(h) = r.widgets.open {
        let i18n = r.i18n.clone();
        if h.update(cx, |d, _, cx| d.set(view.clone(), i18n, cx)).is_ok() {
            return;
        }
        r.widgets.open = None;
    }
    match open(r.i18n.clone(), view, cx) {
        Ok(h) => r.widgets.open = Some(h),
        Err(e) => bk_base::hooks::note_file(&format!("Widgets: their window couldn't be made: {e}")),
    }
}

/// The app has a question or a failure to show: when a widget asked for it, the app's window comes up with it.
pub fn answered(r: &mut Root) {
    if r.widgets.asked.take().is_some_and(|at| at.elapsed() < Duration::from_secs(120)) {
        bring_app("widget");
    }
}

#[cfg(feature = "core")]
fn bring_app(why: &'static str) {
    crate::core::shell_form::with(move |s| s.show_in_front(why));
}
#[cfg(not(any(feature = "core", feature = "shot")))]
fn bring_app(_: &'static str) {}
/// A try's (BLOXKEEP_SHOT_LIVE): its own window comes up, as the app's does.
#[cfg(all(feature = "shot", not(feature = "core")))]
fn bring_app(_: &'static str) {
    unsafe extern "system" fn each(h: HWND, _: LPARAM) -> i32 {
        // SAFETY: plain calls on this thread's own windows.
        unsafe {
            if IsWindowVisible(h) == 0 || GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as isize != 0 {
                return 1;
            }
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
        }
        0
    }
    if std::env::var_os("BLOXKEEP_SHOT_LIVE").is_some() {
        // SAFETY: the callback only uses the windows it is given.
        unsafe { EnumThreadWindows(windows_sys::Win32::System::Threading::GetCurrentThreadId(), Some(each), 0) };
    }
}

/// A click on a piece's own ground (not the end of a drag): Bloxkeep, to unlock it or to look further.
fn open_app() {
    if !DRAGGED.with(Cell::get) {
        bring_app("widget");
    }
}

/// The game's number worked out again when new reports came (not more often than `EVERY`), when another was picked in Game
/// stats, and each minute for its day.
fn look_at_figure(r: &mut Root) {
    #[cfg(feature = "shot")]
    farm::seed_shot(r);
    if r.locked() {
        return;
    }
    let (game, stat) = farm::picked(r);
    let from = (crate::game_stats::version(), crate::lang::known(&r.state.language), game.map(str::to_owned), stat.map(str::to_owned));
    let old = r.widgets.figure_at.map_or(Duration::MAX, |at| at.elapsed());
    let due = match &r.widgets.figure_from {
        Some(was) if (was.1, &was.2, &was.3) == (from.1, &from.2, &from.3) => old >= Duration::from_secs(60) || (was.0 != from.0 && old >= EVERY - Duration::from_millis(500)),
        _ => true,
    };
    if !due {
        return;
    }
    let kept = crate::prefs::get(FIGURE).and_then(|v| Some((v.get(0)?.as_str()?.to_owned(), v.get(1)?.as_str()?.to_owned())));
    let mut figure = farm::figure(r, kept.as_ref().map(|(g, s)| (g.as_str(), s.as_str())));
    if let Some(f) = figure.as_mut() {
        // (Picked by hand: kept for the next run.)
        let by_hand = from.2.as_deref() == Some(f.key.as_str()) || from.3.as_deref() == Some(f.stat.as_str());
        if by_hand && kept.as_ref().is_none_or(|(g, s)| (g, s) != (&f.key, &f.stat)) {
            crate::prefs::set(FIGURE, json!([f.key, f.stat]));
        }
    }
    r.widgets.figure = figure;
    r.widgets.figure_from = Some(from);
    r.widgets.figure_at = Some(Instant::now());
}

/// The PC's first figures shown as soon as they come; the next at each look.
pub fn load_came(r: &mut Root, cx: &mut Context<Root>) {
    if r.widgets.open.is_some() && r.widgets.shown.pc.ram.is_none() && !r.locked() {
        follow(r, cx);
    }
}

fn pc_of(r: &Root, cx: &App) -> Pc {
    let m = r.metrics(cx);
    if m.system_mb == 0 {
        // (Nothing read yet.)
        return Pc { big: "\u{2014}".into(), ..Pc::default() };
    }
    let (big, small, tip) = match &m.fit {
        Some(f) => {
            let more = (f.max - m.roblox_count as i64).max(0);
            let tip = r.i18n.tv("cap.tip", &[("n", &f.max.to_string()), ("each", &crate::lang::cur().mb(f.each_mb)), ("by", &r.tr(&format!("cap.by.{}", f.by)))]);
            if more == 0 { (r.tr("widget.full"), String::new(), tip) } else { (format!("+{more}"), r.i18n.tn("widget.fits", more, &[]), tip) }
        }
        None => (crate::lang::cur().mb(m.available_mb as f64), r.tr("widget.freeRam"), String::new()),
    };
    Pc { cpu: m.pc_cpu_pct.map(|v| v.round() as i64), ram: Some(m.used_pct as i64), gpu: m.pc_gpu_pct.map(i64::from), big, small, tip }
}

fn view_of(r: &Root, cx: &App) -> View {
    let lang = crate::lang::known(&r.state.language);
    if r.locked() {
        return View { lang, locked: true, ..View::default() };
    }
    let now = |a: &AccountDto| {
        let dropped = accounts::is_kicked(a);
        let opening = a.state == "launching";
        let back = a.rejoin.is_some() && !accounts::is_local(a);
        (dropped, opening, back)
    };
    let mut rows: Vec<(u8, i64, Row)> = Vec::new();
    let mut playing = 0;
    for a in r.accounts() {
        let (dropped, opening, back) = now(a);
        if !(accounts::is_local(a) || opening || back) || a.foreign.is_some() {
            continue;
        }
        let menu = accounts::in_menu(a);
        if accounts::is_local(a) && !dropped && !opening && !menu {
            playing += 1;
        }
        let since = a.since().filter(|_| !dropped && !opening && !back);
        let sub = if dropped {
            r.tr("widget.dropped")
        } else if back {
            r.tr("widget.back")
        } else if opening {
            r.tr("widget.opening")
        } else if menu {
            r.tr("mini.inMenu")
        } else {
            a.game().map(|g| home::clean(&g.name)).unwrap_or_default()
        };
        let row = Row {
            id: a.id.clone(),
            name: accounts::label(a),
            sub,
            face: a.avatar_url.clone().unwrap_or_default(),
            letter: accounts::letter_of(a),
            dropped,
            here: accounts::is_local(a),
            since,
        };
        rows.push((if dropped { 0 } else if back || opening { 1 } else { 2 }, since.unwrap_or(0), row));
    }
    // (Those in the longest first: their places change least.)
    rows.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then_with(|| a.2.name.cmp(&b.2.name)));
    let more = rows.len().saturating_sub(ROWS);
    let games = home::game_library(r, false)
        .iter()
        .filter(|g| g.place > 0)
        .take(GAMES)
        .map(|g| Tile { place: g.place, name: g.name.clone(), icon: home::look(r, g.place, "icon").map(str::to_string).or_else(|| g.icon.clone()).unwrap_or_default() })
        .collect();
    let who = who_plays(r);
    let who_name = match who.as_slice() {
        [one] => r.accounts().iter().find(|a| a.id == *one).map(accounts::label).unwrap_or_default(),
        _ => String::new(),
    };
    View { lang, locked: false, playing, rows: rows.into_iter().take(ROWS).map(|(_, _, r)| r).collect(), more, games, who, who_name, figure: r.widgets.figure.clone(), pc: pc_of(r, cx) }
}

/// Who a click on a game plays with: the accounts picked in Bloxkeep that can play, else the main account, else the one
/// used last among those free.
fn who_plays(r: &Root) -> Vec<String> {
    let free: Vec<&AccountDto> = r.accounts().iter().filter(|a| accounts::can_play(a)).collect();
    let picked: Vec<String> = free.iter().filter(|a| r.selected.contains(&a.id)).map(|a| a.id.clone()).collect();
    if !picked.is_empty() {
        return picked;
    }
    free.iter().find(|a| a.is_main).or_else(|| free.iter().max_by_key(|a| a.last_used.map_or(0, |t| t.unix_secs()))).map(|a| vec![a.id.clone()]).unwrap_or_default()
}

/// The pieces of glass for what is shown, and their window's size.
fn pieces(v: &View) -> (Vec<(What, Piece)>, (f32, f32)) {
    let rows = rows_shown(v);
    let mut y = ROOM;
    let mut out = Vec::new();
    let mut put = |what, x: f32, y: f32, w: f32, h: f32| out.push((what, Piece { x, y, w, h }));
    let playing = playing_height(v, rows);
    put(What::Playing, ROOM, y, WIDE, playing);
    y += playing;
    if !v.locked {
        if !v.games.is_empty() {
            put(What::Games, ROOM, y + GAP, WIDE, TILE + 36.);
            y += GAP + TILE + 36.;
        }
        if v.figure.is_some() {
            put(What::Figure, ROOM, y + GAP, SMALL, SMALL);
            put(What::Pc, ROOM + SMALL + GAP, y + GAP, SMALL, SMALL);
            y += GAP + SMALL;
        } else {
            put(What::Pc, ROOM, y + GAP, WIDE, LOW);
            y += GAP + LOW;
        }
    }
    (out, (WIDE + 2. * ROOM, y + ROOM))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Playing,
    Games,
    Figure,
    Pc,
}

fn playing_height(v: &View, rows: usize) -> f32 {
    if v.locked || rows == 0 { 96. } else { 70. + ROW * rows as f32 }
}

/// How high their screen is without the taskbar, in logical pixels (an f32's bits; 0 before it is known).
static HIGH: AtomicU32 = AtomicU32::new(0);

/// The accounts with a row: on a low screen fewer, so the pieces under them still stand on it.
fn rows_shown(v: &View) -> usize {
    rows_on(v, f32::from_bits(HIGH.load(Ordering::Relaxed)))
}

fn rows_on(v: &View, high: f32) -> usize {
    let mut rows = v.rows.len();
    let rest = (if v.games.is_empty() { 0. } else { GAP + TILE + 36. }) + GAP + if v.figure.is_some() { SMALL } else { LOW };
    while high > 0. && rows > 1 && playing_height(v, rows) + rest > high {
        rows -= 1;
    }
    rows
}

fn open(i18n: I18n, view: View, cx: &mut Context<Root>) -> anyhow::Result<WindowHandle<Desk>> {
    let (_, (w, h)) = pieces(&view);
    let root = cx.weak_entity();
    let options = WindowOptions {
        kind: WindowKind::PopUp,
        titlebar: None,
        focus: false,
        show: false,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        window_bounds: Some(WindowBounds::Windowed(Bounds { origin: point(px(0.), px(0.)), size: size(px(w), px(h)) })),
        ..Default::default()
    };
    let handle = cx.open_window_sync(options, move |_, cx| {
        cx.new(|_| Desk { i18n, root, view, waiting: None, covered: false, glass: None, dark: true, pressed: Vec::new(), life: Life::new(), flow: Flow::None, flowed: false, bent: Instant::now() })
    })?;
    let hwnd = handle.update(cx, |_, window, _| crate::hwnd_of(window))?.ok_or_else(|| anyhow::anyhow!("it has no handle"))?;
    gpui_windows::draw_when_asked(hwnd);
    let (tx, rx) = unbounded();
    *EVENTS.lock().unwrap_or_else(|p| p.into_inner()) = Some(tx);
    cx.spawn(async move |_, cx| live(handle, hwnd, rx, cx).await).detach();
    // The figures move without the app saying anything else: looked at while the widgets can be seen.
    COVERED.store(false, Ordering::Relaxed);
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(EVERY).await;
            let ours = this.update(cx, |r, cx| {
                let ours = r.widgets.open == Some(handle);
                if ours && !COVERED.load(Ordering::Relaxed) {
                    follow(r, cx);
                }
                ours
            });
            if !matches!(ours, Ok(true)) {
                return;
            }
        }
    })
    .detach();
    Ok(handle)
}

/// The window's life: placed, its glass drawn, shown; then again for each thing that changes one of these.
async fn live(handle: WindowHandle<Desk>, hwnd: isize, mut events: UnboundedReceiver<Ev>, cx: &mut AsyncApp) {
    settle_window(hwnd);
    type Drawn = (glass::Behind, (i32, i32), u32, Vec<Piece>);
    let mut drawn: Option<Drawn> = None;
    let mut shown = false;
    loop {
        let Ok((mut parts, mut size)) = handle.update(cx, |d, _, _| pieces(&d.view)) else { return };
        let mut at = place(hwnd, size);
        // (Another screen, lower or higher: another number of rows on it.)
        if HIGH.swap(at.high.to_bits(), Ordering::Relaxed) != at.high.to_bits() {
            let Ok(again) = handle.update(cx, |d, _, _| pieces(&d.view)) else { return };
            if again.1 != size {
                (parts, size) = again;
                at = place(hwnd, size);
            }
        }
        let parts: Vec<Piece> = parts.into_iter().map(|p| p.1).collect();
        let to = |v: f32| (v * at.scale).round() as i32;
        GROUNDS.with(|g| *g.borrow_mut() = parts.iter().map(|p| RECT { left: to(p.x), top: to(p.y), right: to(p.x + p.w), bottom: to(p.y + p.h) }).collect());
        // (While they are carried the glass is drawn frame by frame, and once more where they are put down.)
        let Ok((moving, flowed)) = handle.update(cx, |d, _, _| {
            let moving = !matches!(d.flow, Flow::None) || dragged_to(hwnd).is_some();
            (moving, !moving && std::mem::take(&mut d.flowed))
        }) else { return };
        if flowed {
            drawn = None;
        }
        let last = drawn.clone();
        let made = if moving && shown { None } else { cx
            .background_executor()
            .spawn(async move {
                let now: Drawn = (glass::behind(at.screen), (at.x, at.y), at.scale.to_bits(), parts);
                if last.as_ref() == Some(&now) {
                    return None;
                }
                let t = Instant::now();
                let g = glass::draw(&now.0, now.1, size, at.scale, &now.3);
                bk_base::hooks::note_file(&format!("Widgets: glass {}x{} drawn in {} ms, words' least contrast {:.1}.", g.w, g.h, t.elapsed().as_millis(), g.contrast));
                Some((now, g))
            })
            .await };
        if let Some((now, g)) = made {
            drawn = Some(now);
            if handle.update(cx, |d, window, cx| d.new_glass(g, window, cx)).is_err() {
                return;
            }
        }
        if !shown {
            shown = true;
            // SAFETY: a plain call on our own window; it takes no keyboard.
            unsafe { ShowWindow(hwnd as HWND, SW_SHOWNOACTIVATE) };
            if handle.update(cx, |d, _, cx| d.enter(cx)).is_err() {
                return;
            }
            #[cfg(feature = "shot")]
            if let Some(to) = std::env::var_os("BLOXKEEP_SHOT_WIDGET_FILM") {
                cx.spawn(async move |cx| film(handle, hwnd, to.into(), cx).await).detach();
            } else {
                picture(handle, cx);
            }
        }
        // Then nothing, until something changes; each minute the times move on, and a wallpaper that changed without
        // Windows saying so (a slideshow) is seen.
        loop {
            let ev = {
                let mut minute = cx.background_executor().timer(Duration::from_secs(60)).fuse();
                futures::select! { e = events.next() => match e { Some(e) => Some(e), None => return }, _ = minute => None }
            };
            match ev {
                Some(Ev::Front) => {
                    // (Windows was seen to let the call go by: asked again, then once a minute.)
                    let mut left = 6;
                    while left > 0 && !keep_seen(hwnd) {
                        left -= 1;
                        cx.background_executor().timer(Duration::from_millis(80)).await;
                    }
                    if left == 0 {
                        bk_base::hooks::note_file(&format!("Widgets: Windows didn't lift them over the desktop ({}).", std::io::Error::last_os_error()));
                    }
                    let covered = is_covered(hwnd);
                    if handle.update(cx, |d, _, cx| d.cover(covered, cx)).is_err() {
                        return;
                    }
                }
                None => {
                    keep_seen(hwnd);
                    let Ok(covered) = handle.update(cx, |d, _, cx| {
                        if !d.covered && d.view.rows.iter().any(|r| r.since.is_some()) {
                            cx.notify();
                        }
                        d.covered
                    }) else {
                        return;
                    };
                    if !covered {
                        break;
                    }
                }
                Some(_) => {
                    // (Windows says it several times over; the last one counts.)
                    cx.background_executor().timer(Duration::from_millis(120)).await;
                    let mut front = false;
                    while let Ok(ev) = events.try_recv() {
                        front |= ev == Ev::Front;
                    }
                    if front {
                        tell(Ev::Front);
                    }
                    break;
                }
            }
        }
    }
}

/// How long the last wallpaper took to read for a glass that is carried, and the last picture of it (µs).
#[cfg(feature = "shot")]
static MADE: AtomicU32 = AtomicU32::new(0);
#[cfg(feature = "shot")]
static BENT: AtomicU32 = AtomicU32::new(0);

#[cfg(feature = "shot")]
thread_local! {
    /// How often they were drawn, and their glass.
    static DRAWN: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
}

/// A shot's: BLOXKEEP_SHOT_WIDGET_FILM=<a folder>: their coming, being carried and going, frame by frame (<n>.png, and
/// film.txt: when each was taken, and where the window's corner was), unseen.
#[cfg(feature = "shot")]
async fn film(handle: WindowHandle<Desk>, hwnd: isize, to: std::path::PathBuf, cx: &mut AsyncApp) {
    let h = hwnd as HWND;
    let begun = Instant::now();
    let mut frames: Vec<(u128, POINT, image::RgbaImage)> = Vec::new();
    let mut take = |cx: &mut AsyncApp| {
        if let Ok(Ok(p)) = handle.update(cx, |_, window, _| window.render_to_image()) {
            frames.push((begun.elapsed().as_millis(), corner_of(h), p));
        }
    };
    let wait = |ms| Duration::from_millis(ms);
    for _ in 0..32 {
        take(cx);
        cx.background_executor().timer(wait(20)).await;
    }
    cx.background_executor().timer(wait(700)).await;
    let at = corner_of(h);
    DRAG.with(|d| d.set(Some((at, at, true))));
    let _ = handle.update(cx, |d, _, cx| {
        d.life.hold(1);
        cx.notify();
    });
    let went = Instant::now();
    let mut n = 0;
    while went.elapsed().as_secs_f32() < 1.1 {
        let ease = |a: f32| a.clamp(0., 1.).powi(2) * (3. - 2. * a.clamp(0., 1.));
        let t = went.elapsed().as_secs_f32();
        let (a, b) = (ease(t / 0.6), ease((t - 0.6) / 0.4));
        // SAFETY: a plain call on our own window.
        unsafe { SetWindowPos(h, std::ptr::null_mut(), at.x - (a * 1100.) as i32 + (b * 300.) as i32, at.y + (a * 120.) as i32 - (b * 420.) as i32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
        if n % 4 == 0 {
            take(cx);
        }
        n += 1;
        cx.background_executor().timer(wait(7)).await;
    }
    put_down(h);
    for _ in 0..16 {
        take(cx);
        cx.background_executor().timer(wait(26)).await;
    }
    cx.background_executor().timer(wait(900)).await;
    take(cx);
    // (Then carried once more with nobody taking pictures: how often they and their glass are drawn; and lying still.)
    let count = || DRAWN.with(Cell::get);
    let (at, before, went) = (corner_of(h), count(), Instant::now());
    DRAG.with(|d| d.set(Some((at, at, true))));
    let _ = handle.update(cx, |d, _, cx| {
        d.life.hold(1);
        cx.notify();
    });
    while went.elapsed().as_secs_f32() < 1. {
        let t = went.elapsed().as_secs_f32() * 6.;
        // SAFETY: a plain call on our own window.
        unsafe { SetWindowPos(h, std::ptr::null_mut(), at.x + (t.sin() * 300.) as i32, at.y + ((1. - t.cos()) * 90.) as i32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
        cx.background_executor().timer(wait(4)).await;
    }
    let carried = count();
    put_down(h);
    cx.background_executor().timer(wait(1600)).await;
    let still = count();
    cx.background_executor().timer(wait(1000)).await;
    let told = format!("carried: {} pictures, {} glasses in a second; lying still: {} pictures, {} glasses in a second; the wallpaper read in {} us, a glass drawn in {} us", carried.0 - before.0, carried.1 - before.1, count().0 - still.0, count().1 - still.1, MADE.load(Ordering::Relaxed), BENT.load(Ordering::Relaxed));
    let _ = std::fs::create_dir_all(&to);
    let _ = std::fs::write(to.join("count.txt"), told);
    let _ = handle.update(cx, |d, _, cx| d.leave(cx));
    for _ in 0..14 {
        take(cx);
        cx.background_executor().timer(wait(20)).await;
    }
    let said: Vec<String> = frames.iter().map(|(t, c, _)| format!("{t} {} {}", c.x, c.y)).collect();
    let _ = std::fs::create_dir_all(&to);
    for (i, (_, _, p)) in frames.iter().enumerate() {
        let _ = p.save(to.join(format!("{i:03}.png")));
    }
    let _ = std::fs::write(to.join("film.txt"), said.join("\n"));
}

/// A shot's: what the window draws, into a picture.
#[cfg(feature = "shot")]
fn picture(handle: WindowHandle<Desk>, cx: &mut AsyncApp) {
    let Some(to) = asked_by_shot().filter(|t| t != "show") else { return };
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(2500)).await;
        // BLOXKEEP_SHOT_WIDGET_CLICKS="300,150;60,330": clicks there (logical pixels of the unseen window) first.
        for at in std::env::var("BLOXKEEP_SHOT_WIDGET_CLICKS").unwrap_or_default().split(';') {
            let Some((x, y)) = at.split_once(',').and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?))) else { continue };
            let Ok((Some(h), k)) = handle.update(cx, |_, window, _| (crate::hwnd_of(window), window.scale_factor())) else { return };
            let l = (((y * k) as isize) << 16) | (x * k) as isize;
            for (m, w) in [(WM_MOUSEMOVE, 0), (WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] {
                // SAFETY: messages to our own window.
                unsafe { PostMessageW(h as HWND, m, w, l) };
                cx.background_executor().timer(Duration::from_millis(60)).await;
            }
            cx.background_executor().timer(Duration::from_millis(400)).await;
        }
        let _ = handle.update(cx, |_, window, _| match window.render_to_image() {
            Ok(p) => drop(p.save(&to)),
            Err(e) => eprintln!("widgets: no picture: {e}"),
        });
    })
    .detach();
}

struct At {
    x: i32,
    y: i32,
    scale: f32,
    /// Its height without the taskbar, in logical pixels.
    high: f32,
    /// The whole screen it is on: x, y, w, h.
    screen: (i32, i32, i32, i32),
}

fn kept_place() -> Option<(i32, i32)> {
    crate::prefs::get(PLACE).and_then(|v| Some((v.get(0)?.as_i64()? as i32, v.get(1)?.as_i64()? as i32)))
}

/// Where they are to go to be on the same screen as the point `app`: its top right corner. None: they stand on it already.
fn place_beside(kept: Option<(i32, i32)>, app: (i32, i32), size: (f32, f32)) -> Option<(i32, i32)> {
    let of = |r: RECT| (r.left, r.top, r.right, r.bottom);
    let (screen, work, scale) = screen_of(Some(app), (0., 0.));
    if of(screen_of(kept, size).0) == of(screen) {
        return None;
    }
    let px = |v: f32| (v * scale).round() as i32;
    Some(on_screen((work.right - px(size.0), work.top), (px(size.0), px(size.1)), work, px(ROOM)))
}

/// Puts the window where it belongs at its size: where it was dragged to, else the top right corner; its pieces wholly on
/// the screen, off the taskbar.
/// While it is dragged it stays under the mouse, and lifted over the desktop (Win+D) it stays lifted.
fn place(hwnd: isize, size: (f32, f32)) -> At {
    let held = dragged_to(hwnd);
    let kept = held.map(|c| (c.x, c.y)).or_else(kept_place);
    let (screen, work, scale) = screen_of(kept, size);
    let px = |v: f32, k: f32| (v * k).round() as i32;
    let (w, h) = (px(size.0, scale), px(size.1, scale));
    let (x, y) = kept.unwrap_or((work.right - w, work.top));
    let (x, y) = if held.is_some() { (x, y) } else { on_screen((x, y), (w, h), work, px(ROOM, scale)) };
    let order = if LIFTED.with(Cell::get) { SWP_NOZORDER } else { 0 };
    // SAFETY: a plain call on our own window.
    unsafe { SetWindowPos(hwnd as HWND, HWND_BOTTOM, x, y, w, h, SWP_NOACTIVATE | order) };
    At { x, y, scale, high: (work.bottom - work.top) as f32 / scale, screen: (screen.left, screen.top, screen.right - screen.left, screen.bottom - screen.top) }
}

/// The nearest place where a window's pieces are wholly on the screen, off the taskbar.
fn on_screen((x, y): (i32, i32), (w, h): (i32, i32), work: RECT, room: i32) -> (i32, i32) {
    (x.min(work.right - w + room).max(work.left - room), y.min(work.bottom - h + room).max(work.top - room))
}

/// The screen the window belongs to with its corner there (the main one without): all of it, without the taskbar, and
/// its scale.
fn screen_of(corner: Option<(i32, i32)>, size: (f32, f32)) -> (RECT, RECT, f32) {
    let near = |x: i32, y: i32| {
        // SAFETY: plain queries into values on this frame's stack.
        unsafe {
            let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
            GetMonitorInfoW(m, &mut info);
            let (mut dx, mut dy) = (96, 96);
            GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            (info.rcMonitor, info.rcWork, dx.max(96) as f32 / 96.)
        }
    };
    // (By its middle: a corner may lie past the screen's edge.)
    match corner {
        Some((x, y)) => {
            let (_, _, k) = near(x, y);
            near(x + (size.0 / 2. * k).round() as i32, y + (size.1 / 2. * k).round() as i32)
        }
        None => near(0, 0),
    }
}

// ───────────────────────── the window under the others ─────────────────────────

thread_local! {
    /// While it is dragged: where the mouse and the window's corner were, and whether it moved yet.
    static DRAG: Cell<Option<(POINT, POINT, bool)>> = const { Cell::new(None) };
    /// Put down past a screen's edge they glide back onto it: from where, where to, and since when.
    static GLIDE: Cell<Option<(POINT, POINT, Instant)>> = const { Cell::new(None) };
    /// Lifted over the desktop while Windows shows the desktop (Win+D).
    static LIFTED: Cell<bool> = const { Cell::new(false) };
    /// The press that just ended moved them: not a click.
    static DRAGGED: Cell<bool> = const { Cell::new(false) };
    /// The pieces in the window's pixels: the mouse goes through what is around them, to the desktop's icons.
    static GROUNDS: std::cell::RefCell<Vec<RECT>> = const { std::cell::RefCell::new(Vec::new()) };
    static HOOK: Cell<HWINEVENTHOOK> = const { Cell::new(std::ptr::null_mut()) };
}
const SUBCLASS: usize = 0xB10C;
/// While the mouse goes through: where it is now, asked this often (the window itself is told nothing then).
const BACK: usize = 0xB10D;
const BACK_MS: u32 = 40;
/// MK_LBUTTON: the main button is down, in a mouse message of Windows.
const HELD: usize = 1;

/// Makes GPUI's pop-up one that lies on the desktop: under every window, never the active one.
fn settle_window(hwnd: isize) {
    let h = hwnd as HWND;
    // SAFETY: plain calls on our own window, on its own thread; the hook and the subclass go with the window (WM_NCDESTROY).
    unsafe {
        #[cfg(feature = "shot")]
        if asked_by_shot().is_some_and(|t| t != "show") {
            use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
            let cloak: i32 = 1;
            DwmSetWindowAttribute(h, DWMWA_CLOAK as _, &cloak as *const i32 as *const _, 4);
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE as isize);
        SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        SetWindowSubclass(h, Some(under), SUBCLASS, 0);
        SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        HOOK.with(|k| k.set(SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, std::ptr::null_mut(), Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT)));
    }
}

unsafe extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    tell(Ev::Front);
}

unsafe extern "system" fn under(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    match m {
        // A click on it works without making it the active window (which Windows would bring to the front).
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_WINDOWPOSCHANGING if !LIFTED.with(Cell::get) => {
            // SAFETY: for this message l is Windows' WINDOWPOS, ours to change.
            let p = unsafe { &mut *(l as *mut WINDOWPOS) };
            if p.flags & SWP_NOZORDER == 0 && p.hwndInsertAfter != HWND_NOTOPMOST {
                p.hwndInsertAfter = HWND_BOTTOM;
            }
        }
        WM_SETTINGCHANGE => tell(Ev::Wall),
        WM_DISPLAYCHANGE | WM_DPICHANGED => tell(Ev::Place),
        // (The button is up although its release was never told here, let go over a prompt of Windows' own: put down.)
        WM_MOUSEMOVE if w & HELD == 0 => {
            put_down(h);
            if beside((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32) {
                through(h, true);
            }
        }
        WM_TIMER if w == BACK => {
            let (mut now, c) = (POINT { x: 0, y: 0 }, corner_of(h));
            // SAFETY: a query into this frame's own value.
            unsafe { GetCursorPos(&mut now) };
            if !beside(now.x - c.x, now.y - c.y) {
                through(h, false);
            }
            return 0;
        }
        WM_MOUSEMOVE => {
            if let Some((from, corner, moved)) = DRAG.with(Cell::get) {
                let mut now = POINT { x: 0, y: 0 };
                // SAFETY: a query into this frame's own value, and a plain call on our own window.
                unsafe {
                    GetCursorPos(&mut now);
                    let (dx, dy) = (now.x - from.x, now.y - from.y);
                    if moved || dx.abs() + dy.abs() > 6 {
                        DRAG.with(|d| d.set(Some((from, corner, true))));
                        SetWindowPos(h, std::ptr::null_mut(), corner.x + dx, corner.y + dy, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => put_down(h),
        WM_NCDESTROY => {
            // SAFETY: the hook and the subclass this window's thread made.
            unsafe {
                UnhookWinEvent(HOOK.with(|k| k.replace(std::ptr::null_mut())));
                RemoveWindowSubclass(h, Some(under), SUBCLASS);
            }
            LIFTED.with(|l| l.set(false));
            DRAG.with(|d| d.set(None));
            GLIDE.with(|g| g.set(None));
        }
        _ => {}
    }
    // SAFETY: what is not ours goes on to the window's own handling.
    unsafe { DefSubclassProc(h, m, w, l) }
}

/// Within the window, on none of its pieces.
fn beside(x: i32, y: i32) -> bool {
    GROUNDS.with(|g| {
        let g = g.borrow();
        let (w, h) = g.iter().fold((0, 0), |(w, h), r| (w.max(r.right), h.max(r.bottom)));
        let room = g.iter().map(|r| r.left).min().unwrap_or(0);
        !g.is_empty() && x >= 0 && y >= 0 && x < w + room && y < h + room && !g.iter().any(|r| (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y))
    })
}

/// Clicks go through the window to what is under it, or land on it again. What it draws stays as it is.
fn through(h: HWND, on: bool) {
    let clear = (WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize;
    // SAFETY: plain calls on our own window.
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        if on {
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex | clear);
            SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
            SetTimer(h, BACK, BACK_MS, None);
        } else {
            KillTimer(h, BACK);
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !clear);
        }
    }
}

/// The drag is over: where they are is kept.
fn put_down(h: HWND) {
    if let Some((_, _, true)) = DRAG.with(Cell::take) {
        DRAGGED.with(|d| d.set(true));
        let c = corner_of(h);
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: a query into this frame's own value.
        unsafe { GetClientRect(h, &mut r) };
        let (_, work, scale) = screen_of(Some((c.x + r.right / 2, c.y + r.bottom / 2)), (0., 0.));
        let (x, y) = on_screen((c.x, c.y), (r.right, r.bottom), work, (ROOM * scale).round() as i32);
        crate::prefs::set(PLACE, json!([x, y]));
        if (x, y) != (c.x, c.y) && !STILL.load(Ordering::Relaxed) {
            GLIDE.with(|g| g.set(Some((c, POINT { x, y }, Instant::now()))));
        }
        tell(Ev::Place);
    }
}

/// Motion turned down in Windows: they are where they belong at once.
static STILL: AtomicBool = AtomicBool::new(false);

/// On their way back onto the screen (never for long: a window that isn't drawn meanwhile is just put there).
fn gliding() -> bool {
    GLIDE.with(Cell::get).is_some_and(|(_, _, since)| since.elapsed() < Duration::from_millis(1200))
}

fn corner_of(h: HWND) -> POINT {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: a query into this frame's own value.
    unsafe { GetWindowRect(h, &mut r) };
    POINT { x: r.left, y: r.top }
}

/// Where the mouse has them now, while they are dragged.
fn dragged_to(hwnd: isize) -> Option<POINT> {
    (DRAG.with(Cell::get).is_some_and(|d| d.2) || gliding()).then(|| corner_of(hwnd as HWND))
}

fn start_drag(hwnd: isize) {
    let mut now = POINT { x: 0, y: 0 };
    // SAFETY: a query into this frame's own value.
    unsafe { GetCursorPos(&mut now) };
    DRAGGED.with(|d| d.set(false));
    GLIDE.with(|g| g.set(None));
    DRAG.with(|d| d.set(Some((now, corner_of(hwnd as HWND), false))));
}

/// The desktop's own windows.
fn is_desktop(h: HWND) -> bool {
    let mut name = [0u16; 32];
    // SAFETY: the buffer's own length is given.
    let n = unsafe { GetClassNameW(h, name.as_mut_ptr(), name.len() as i32) }.max(0) as usize;
    matches!(String::from_utf16_lossy(&name[..n]).as_str(), "Progman" | "WorkerW")
}

/// Over every window; whether Windows did it.
fn lift(h: HWND) -> bool {
    LIFTED.with(|l| l.set(true));
    // SAFETY: plain calls on our own window.
    let up = unsafe {
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TOPMOST as isize != 0
    };
    LIFTED.with(|l| l.set(up));
    up
}

/// "Show desktop" puts the desktop itself over every window, the widgets too: they are lifted over it, and go back under
/// the others as soon as another window comes up. (A plain click on the desktop leaves it at the bottom: nothing to do.)
/// False: Windows didn't lift them.
fn keep_seen(hwnd: isize) -> bool {
    let h = hwnd as HWND;
    // SAFETY: plain queries and calls; a window gone meanwhile only makes them fail.
    unsafe {
        let front = GetForegroundWindow();
        let desktop = is_desktop(front);
        let over_us = || {
            let mut at = GetWindow(h, GW_HWNDPREV);
            while !at.is_null() {
                if at == front {
                    return true;
                }
                at = GetWindow(at, GW_HWNDPREV);
            }
            false
        };
        let lifted = LIFTED.with(Cell::get);
        let same = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        if desktop && !lifted && over_us() {
            return lift(h);
        } else if !desktop && lifted {
            SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, same);
            LIFTED.with(|l| l.set(false));
            SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, same);
        }
    }
    true
}

/// Whether the window in front fills the whole screen the widgets are on (a game full screen).
fn is_covered(hwnd: isize) -> bool {
    // SAFETY: plain queries into this frame's own values.
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null() || is_desktop(front) {
            return false;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetMonitorInfoW(MonitorFromWindow(hwnd as HWND, MONITOR_DEFAULTTONEAREST), &mut info);
        GetWindowRect(front, &mut r);
        let s = info.rcMonitor;
        r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom
    }
}

// ───────────────────────── what they draw ─────────────────────────

impl Desk {
    fn set(&mut self, view: View, i18n: I18n, cx: &mut Context<Self>) {
        self.i18n = i18n;
        if self.covered {
            self.waiting = Some(view);
            return;
        }
        let other_shape = pieces(&self.view) != pieces(&view);
        self.pressed.retain(|(_, at)| at.elapsed() < Duration::from_secs(3));
        self.view = view;
        if other_shape {
            tell(Ev::Place);
        }
        cx.notify();
    }

    fn cover(&mut self, covered: bool, cx: &mut Context<Self>) {
        if self.covered == covered {
            return;
        }
        self.covered = covered;
        COVERED.store(covered, Ordering::Relaxed);
        if !covered {
            if let Some(v) = self.waiting.take() {
                let i18n = self.i18n.clone();
                self.set(v, i18n, cx);
            } else {
                cx.notify();
            }
        }
    }

    fn enter(&mut self, cx: &mut Context<Self>) {
        self.life.come();
        cx.notify();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.life.go();
        cx.notify();
    }

    /// Their motion on to this frame, the next one asked for while there is any; whether there is.
    fn live(&mut self, hwnd: isize, whats: &[What], ground: Ground, window: &mut Window, cx: &mut Context<Self>) -> bool {
        STILL.store(cx.reduce_motion(), Ordering::Relaxed);
        if cx.reduce_motion() {
            self.life.settle(whats);
            self.flow = Flow::None;
            return false;
        }
        let drag = DRAG.with(Cell::get);
        if self.life.held() && drag.is_none() {
            self.life.let_go();
        }
        let c = corner_of(hwnd as HWND);
        // (Their window is put where it goes after this drawing, not in the middle of it.)
        let mut glides = false;
        if let Some((from, to, since)) = GLIDE.with(Cell::get).filter(|_| gliding()) {
            let t = 1. - (1. - since.elapsed().as_secs_f32() / 0.42).max(0.).powi(3);
            let on = |a: i32, b: i32| a + ((b - a) as f32 * t).round() as i32;
            let next = POINT { x: on(from.x, to.x), y: on(from.y, to.y) };
            glides = true;
            cx.spawn(async move |_, _| {
                // SAFETY: a plain call on our own window (gone meanwhile, it does nothing).
                unsafe { SetWindowPos(hwnd as HWND, std::ptr::null_mut(), next.x, next.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
                if (next.x, next.y) == (to.x, to.y) {
                    GLIDE.with(|g| g.set(None));
                }
            })
            .detach();
        }
        let k = window.scale_factor();
        // (Put down, the glass first takes the tone its place asks for.)
        let tones = match &self.flow {
            Flow::Busy => true,
            Flow::Ready(g, of) => *of == ground && !g.settled(),
            Flow::None => false,
        };
        let moving = self.life.step(whats, (c.x as f32 / k, c.y as f32 / k)) || glides || tones;
        if moving {
            window.request_animation_frame();
        }
        let carried = drag.is_some_and(|d| d.2) || (self.flowed && moving);
        if carried || glides {
            self.bend(hwnd, whats.len(), ground, window, cx);
        } else if !moving && !matches!(self.flow, Flow::None) {
            self.flow = Flow::None;
            tell(Ev::Place);
        }
        moving
    }

    /// The next frame of their glass on the way, off this thread: what lies behind it where they are now.
    fn bend(&mut self, hwnd: isize, n: usize, ground: Ground, window: &mut Window, cx: &mut Context<Self>) {
        self.flowed = true;
        let had = match std::mem::replace(&mut self.flow, Flow::Busy) {
            Flow::Busy => return,
            Flow::Ready(g, of) if of == ground => Some(g),
            _ => None,
        };
        let c = corner_of(hwnd as HWND);
        let off: Vec<(i32, i32)> = (0..n).map(|i| self.life.stand(i).off).map(|(x, y)| ((x * ground.scale).round() as i32, (y * ground.scale).round() as i32)).collect();
        let dt = std::mem::replace(&mut self.bent, Instant::now()).elapsed().as_secs_f32().min(0.1);
        cx.spawn_in(window, async move |this, cx| {
            let of = ground.clone();
            let (kept, glass) = cx
                .background_executor()
                .spawn(async move {
                    #[cfg(feature = "shot")]
                    let (t, anew) = (Instant::now(), had.is_none());
                    let mut g = had.unwrap_or_else(|| Box::new(glass::Carried::new(&glass::behind(of.screen), of.screen, of.size, of.scale, &of.parts)));
                    #[cfg(feature = "shot")]
                    let t = if anew {
                        MADE.store(t.elapsed().as_micros() as u32, Ordering::Relaxed);
                        Instant::now()
                    } else {
                        t
                    };
                    let picture = g.draw((c.x, c.y), &off, dt);
                    #[cfg(feature = "shot")]
                    BENT.store(t.elapsed().as_micros() as u32, Ordering::Relaxed);
                    (g, picture)
                })
                .await;
            let _ = this.update_in(cx, |d, window, cx| {
                // (They came to rest meanwhile, and what they stand on is being drawn.)
                if matches!(d.flow, Flow::Busy) {
                    d.flow = Flow::Ready(kept, ground);
                    d.new_glass(glass, window, cx);
                }
            });
        })
        .detach();
    }

    fn new_glass(&mut self, g: glass::Glass, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(feature = "shot")]
        DRAWN.with(|d| d.set((d.get().0, d.get().1 + 1)));
        self.dark = g.dark;
        let Some(pixels) = image::RgbaImage::from_raw(g.w, g.h, g.bgra) else { return };
        if let Some(old) = self.glass.replace(images::made("widget glass", RenderImage::new(vec![image::Frame::new(pixels)]))) {
            let _ = window.drop_image(old);
        }
        cx.notify();
    }

    fn t(&self, key: &str) -> String {
        self.i18n.t(key)
    }

    /// Something asked of the app, once a click; `key` names the button, quiet until the answer shows.
    fn ask(&mut self, key: &str, cx: &mut Context<Self>, f: impl FnOnce(&mut Root, &mut Context<Root>) + 'static) {
        if self.is_pressed(key) {
            return;
        }
        self.pressed.push((key.to_string(), Instant::now()));
        let root = self.root.clone();
        // (After this click: the app's answer comes back into this very window.)
        cx.defer(move |cx| {
            let _ = root.update(cx, |r, cx| {
                r.widgets.asked = Some(Instant::now());
                f(r, cx);
            });
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(3050)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn is_pressed(&self, key: &str) -> bool {
        self.pressed.iter().any(|(k, at)| k == key && at.elapsed() < Duration::from_secs(3))
    }

    fn playing(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let v = &self.view;
        let quiet = Hsla { a: ink.quiet, ..Hsla::from(rgb(ink.words)) };
        let card = div().size_full().px(px(20.)).pt(px(17.)).flex().flex_col();
        let line = |text: String| div().mt(px(6.)).text_size(px(13.)).text_color(quiet).child(text);
        if v.locked {
            return card.child(div().text_size(px(17.)).line_height(px(33.)).font_weight(FontWeight::SEMIBOLD).child("Bloxkeep")).child(line(self.t("mini.locked")));
        }
        let n = v.playing as i64;
        let rows = rows_shown(v);
        let hidden = v.more + v.rows.len() - rows;
        let head = div()
            .h(px(33.))
            .mb(px(5.))
            .flex()
            .flex_none()
            .items_baseline()
            .gap(px(8.))
            .child(div().text_size(px(30.)).line_height(px(33.)).font_weight(FontWeight::BOLD).child(crate::lang::cur().thousands(n)))
            .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(self.i18n.tn("widget.playing", n, &[])))
            .child(div().flex_1())
            .when(hidden > 0, |d| {
                let more = hidden.to_string();
                d.child(
                    div()
                        .id("widget-more")
                        .cursor_pointer()
                        .text_size(px(13.))
                        .text_color(quiet)
                        .hover(|s| s.text_color(rgb(ink.words)))
                        .child(self.i18n.tv("widget.more", &[("n", &more)]))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(|_, _, _| bring_app("widget")),
                )
            });
        if v.rows.is_empty() {
            return card.child(head).child(line(self.t("mini.none")).mt(px(0.)));
        }
        let mut card = card.child(head);
        for (i, row) in v.rows.iter().take(rows).enumerate() {
            card = card.child(self.row(i, row, ink, quiet, cx));
        }
        card
    }

    fn row(&self, i: usize, row: &Row, ink: &Ink, quiet: Hsla, cx: &mut Context<Self>) -> impl IntoElement {
        let id = row.id.clone();
        let face = images::pic_sq(&row.face, 40., cx);
        let key = format!("rejoin {id}");
        let resting = self.is_pressed(&key);
        let time = row.since.map(|t| {
            let m = (crate::time::now_secs() - t).max(0) / 60;
            let (h, r) = (m / 60, m % 60);
            match (h, r) {
                (0, _) => self.i18n.tv("dur.min", &[("m", &m.to_string())]),
                (_, 0) => self.i18n.tv("dur.hours", &[("h", &h.to_string())]),
                _ => self.i18n.tv("dur.hour", &[("h", &h.to_string()), ("m", &r.to_string())]),
            }
        });
        let show = id.clone();
        div()
            .id(("widget-row", i))
            .h(px(ROW))
            .mx(px(-8.))
            .px(px(8.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(16.))
            .when(row.here, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(Hsla { a: 0.09, ..Hsla::from(rgb(ink.words)) }))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let (root, id) = (cx.entity().read(cx).root.clone(), show.clone());
                        cx.defer(move |cx| {
                            let _ = root.update(cx, |r, _| r.send(bk_base::cmd::Cmd::ShowWindows { ids: vec![id] }));
                        });
                    }))
            })
            .child(
                div()
                    .size(px(40.))
                    .flex_none()
                    .rounded(px(11.))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(row.letter.1)
                    .text_color(rgb(0xffffff))
                    .text_size(px(17.))
                    .font_weight(FontWeight::BOLD)
                    .map(|d| match face {
                        Some(f) => d.child(img(f).size_full().object_fit(ObjectFit::Cover).rounded(px(11.))),
                        None => d.child(row.letter.0.clone()),
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().truncate().text_size(px(15.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).child(row.name.clone()))
                    .child(div().truncate().text_size(px(12.5)).line_height(px(17.)).text_color(if row.dropped { rgb(ink.bad).into() } else { quiet }).child(row.sub.clone())),
            )
            .children(time.map(|t| div().flex_none().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(t)))
            .when(row.dropped, |d| {
                d.child(
                    div()
                        .id(("widget-rejoin", i))
                        .flex_none()
                        .h(px(34.))
                        .px(px(16.))
                        .flex()
                        .items_center()
                        .rounded(px(17.))
                        .bg(rgb(ink.button))
                        .text_color(rgb(ink.on_button))
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .map(|d| if resting { d.opacity(0.55) } else { d.cursor_pointer().hover(|s| s.opacity(0.88)) })
                        .child(self.t("card.rejoinNow"))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |d, _, _, cx| {
                            cx.stop_propagation();
                            let id = id.clone();
                            d.ask(&key, cx, move |r, cx| {
                                let who: Vec<_> = r.accounts().iter().filter(|a| a.id == id).cloned().collect();
                                r.rejoin(&who, cx);
                            });
                        })),
                )
            })
    }

    fn games(&self, ink: &Ink, cx: &mut Context<Self>) -> Div {
        let v = &self.view;
        let mut line = div().size_full().px(px(18.)).flex().items_center().gap(px((WIDE - 36. - TILE * GAMES as f32) / (GAMES - 1) as f32));
        for (i, g) in v.games.iter().enumerate() {
            let pic = images::pic_sq(&g.icon, TILE, cx);
            let (place, who) = (g.place, v.who.clone());
            let key = format!("play {place}");
            let resting = self.is_pressed(&key);
            let tip: SharedString = match who.len() {
                0 => self.i18n.tv("widget.nobody", &[("game", &g.name)]),
                1 => self.i18n.tv("widget.play", &[("game", &g.name), ("name", &v.who_name)]),
                n => self.i18n.tv("widget.playMany", &[("game", &g.name), ("n", &n.to_string())]),
            }
            .into();
            let letter: String = g.name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            line = line.child(
                div()
                    .id(("widget-game", i))
                    .size(px(TILE))
                    .flex_none()
                    .rounded(px(17.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(Hsla { a: 0.12, ..Hsla::from(rgb(ink.words)) })
                    .text_size(px(26.))
                    .font_weight(FontWeight::BOLD)
                    .map(|d| match pic {
                        Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Cover).rounded(px(17.))),
                        None => d.child(letter),
                    })
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .map(|d| if resting || who.is_empty() { d.opacity(0.5) } else { d.cursor_pointer().hover(|s| s.opacity(0.86)) })
                    .when(!who.is_empty(), |d| {
                        d.on_click(cx.listener(move |d, _, _, cx| {
                            let who = who.clone();
                            d.ask(&key, cx, move |r, cx| r.play_at(&who, place.to_string(), cx));
                        }))
                    }),
            );
        }
        line
    }

    /// A game's number: what it is, how much, what the last day brought, its line. A click opens its page.
    fn figure(&self, ink: &Ink, cx: &mut Context<Self>) -> AnyElement {
        let Some(f) = &self.view.figure else { return div().into_any_element() };
        let quiet = Hsla { a: ink.quiet, ..Hsla::from(rgb(ink.words)) };
        let icon = images::pic_sq(&f.icon, 22., cx);
        let (under, tone) = match &f.change {
            Some((by, up)) => (self.i18n.tv("widget.day", &[("n", by)]), rgb(if *up { ink.good } else { ink.bad }).into()),
            None if f.still => (self.t("stats.noChange"), quiet),
            None => (f.game.clone(), quiet),
        };
        // (A number toward a goal is a long one: smaller, so it is read whole.)
        let big = match f.value.chars().count() {
            0..=7 => 29.,
            8..=10 => 22.,
            _ => 17.,
        };
        let tip: SharedString = format!("{}: {}", f.game, f.label).into();
        let (key, stat) = (f.key.clone(), f.stat.clone());
        div()
            .id("widget-figure")
            .size_full()
            .p(px(17.))
            .flex()
            .flex_col()
            .cursor_pointer()
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
            .on_click(cx.listener(move |d, _, _, cx| {
                if DRAGGED.with(Cell::get) {
                    return;
                }
                let (root, key, stat) = (d.root.clone(), key.clone(), stat.clone());
                cx.defer(move |cx| {
                    let _ = root.update(cx, |r, cx| {
                        farm::open_stat(r, &key, &stat);
                        cx.notify();
                    });
                    bring_app("widget");
                });
            }))
            .child(
                div()
                    .h(px(22.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .children(icon.map(|p| img(p).size(px(22.)).flex_none().object_fit(ObjectFit::Cover).rounded(px(6.))))
                    .child(div().min_w_0().truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(f.label.clone())),
            )
            .child(div().mt(px(5.)).h(px(35.)).flex_none().flex().items_center().text_size(px(big)).font_weight(FontWeight::BOLD).child(div().min_w_0().truncate().child(f.value.clone())))
            .child(div().flex_none().truncate().text_size(px(12.5)).line_height(px(17.)).font_weight(FontWeight::SEMIBOLD).text_color(tone).child(under))
            .child(div().mt(px(9.)).flex_1().min_h_0().child(line(f.line.clone(), rgb(ink.button).into())))
            .into_any_element()
    }

    /// The PC: how many more windows fit, and its load. `wide`: across the whole width, its rings beside the words.
    fn pc(&self, ink: &Ink, wide: bool, window: &Window) -> AnyElement {
        let p = &self.view.pc;
        let quiet = Hsla { a: ink.quiet, ..Hsla::from(rgb(ink.words)) };
        let track = Hsla { a: 0.2, ..Hsla::from(rgb(ink.words)) };
        let gauge = |name: &'static str, v: Option<i64>| {
            v.map(|v| {
                let v = v.clamp(0, 100);
                let tone = rgb(if v as f64 >= LOAD_FULL { ink.bad } else { ink.button });
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .relative()
                            .size(px(40.))
                            .child(ring_on(v as f32, 40., 4.5, tone.into(), track))
                            .child(div().absolute().inset_0().flex().items_center().justify_center().text_size(px(12.5)).font_weight(FontWeight::BOLD).child(v.to_string())),
                    )
                    .child(div().text_size(px(11.)).line_height(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(quiet).child(name))
            })
        };
        let rings = div().flex().flex_none().children(gauge("CPU", p.cpu)).children(gauge("RAM", p.ram)).children(gauge("GPU", p.gpu));
        // The number as big as it can be with its words whole beside it, whatever the language.
        let width = |text: &str, size: f32, weight| {
            let run = TextRun { len: text.len(), font: Font { weight, ..font(font_name()) }, color: quiet, background_color: None, underline: None, strikethrough: None };
            f32::from(window.text_system().shape_line(SharedString::from(text.to_string()), px(size), &[run], None).width).ceil()
        };
        let gauges = [p.cpu, p.ram, p.gpu].iter().flatten().count() as f32;
        let room = if wide { WIDE - 40. - 14. - (gauges * 40. + (gauges - 1.).max(0.) * 14.) } else { SMALL - 34. };
        let left = room - 6. - width(&p.small, 12.5, FontWeight::SEMIBOLD) - 1.;
        let big = [29., 27., 25., 23., 21., 19.].into_iter().find(|&s| width(&p.big, s, FontWeight::BOLD) <= left).unwrap_or(18.);
        let words = div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(div().h(px(22.)).flex().flex_none().items_center().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(self.t("cm.you")))
            .child(
                div()
                    .mt(px(5.))
                    .h(px(35.))
                    .flex()
                    .flex_none()
                    .items_baseline()
                    .gap(px(6.))
                    .child(div().flex_none().text_size(px(big)).line_height(px(35.)).font_weight(FontWeight::BOLD).child(p.big.clone()))
                    .child(div().min_w_0().truncate().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(quiet).child(p.small.clone())),
            );
        let tip: SharedString = p.tip.clone().into();
        div()
            .id("widget-pc")
            .size_full()
            .cursor_pointer()
            .on_click(|_, _, _| open_app())
            .when(!tip.is_empty(), |d| d.tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
            .flex()
            .map(|d| if wide { d.px(px(20.)).items_center().justify_between().gap(px(14.)).child(words).child(rings.gap(px(14.))) } else { d.p(px(17.)).flex_col().justify_between().child(words).child(rings.justify_between()) })
            .into_any_element()
    }
}

/// A number's line, its last point marked.
fn line(points: Vec<f32>, tone: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            if points.is_empty() {
                return;
            }
            let (x0, y0, w, h) = (f32::from(b.origin.x) + 1.5, f32::from(b.origin.y) + 4., f32::from(b.size.width) - 6., f32::from(b.size.height) - 8.);
            let n = (points.len() - 1).max(1) as f32;
            let at = |i: usize| point(px(x0 + w * i as f32 / n), px(y0 + h * (1. - points[i])));
            let mut pb = PathBuilder::stroke(px(2.4));
            pb.move_to(at(0));
            for i in 1..points.len() {
                pb.line_to(at(i));
            }
            if let Ok(p) = pb.build() {
                window.paint_path(p, tone);
            }
            let end = at(points.len() - 1);
            window.paint_quad(fill(Bounds::new(point(end.x - px(4.), end.y - px(4.)), size(px(8.), px(8.))), tone).corner_radii(px(4.)));
        },
    )
    .size_full()
}

#[cfg(test)]
mod tests {
    // (By name: gpui_kit has a `test` of its own.)
    use super::*;
    use std::prelude::rust_2024::test;

    /// A window never shown, treated as the widgets' own.
    fn window() -> HWND {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: a hidden window of this test's thread.
        unsafe {
            let h = CreateWindowExW(WS_EX_NOACTIVATE, class.as_ptr(), std::ptr::null(), WS_POPUP, 300, 200, 200, 100, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            assert!(!h.is_null());
            SetWindowSubclass(h, Some(under), SUBCLASS, 0);
            h
        }
    }

    fn at(h: HWND) -> (i32, i32) {
        let c = corner_of(h);
        (c.x, c.y)
    }

    fn held_at(h: HWND, x: i32, y: i32) {
        let mut now = POINT { x: 0, y: 0 };
        // SAFETY: a query, and a plain call on the test's own window.
        unsafe {
            GetCursorPos(&mut now);
            SetWindowPos(h, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        DRAG.with(|d| d.set(Some((now, POINT { x, y }, true))));
    }

    #[test]
    fn a_release_never_told_ends_the_drag() {
        let h = window();
        held_at(h, 310, 210);
        // SAFETY: messages to the test's own window.
        unsafe {
            SendMessageW(h, WM_MOUSEMOVE, HELD, 0);
            assert!(DRAG.with(Cell::get).is_some(), "held: it goes on");
            SendMessageW(h, WM_MOUSEMOVE, 0, 0);
            assert!(DRAG.with(Cell::get).is_none(), "the button is up: put down");
            assert_eq!(kept_place(), Some(at(h)));
            let was = at(h);
            SendMessageW(h, WM_MOUSEMOVE, 0, 0);
            assert_eq!(at(h), was);
            // Another window takes the mouse in the middle of it.
            held_at(h, 320, 220);
            SendMessageW(h, WM_CAPTURECHANGED, 0, 0);
            assert!(DRAG.with(Cell::get).is_none());
            DestroyWindow(h);
        }
    }

    #[test]
    fn clicks_beside_the_pieces_go_through() {
        let h = window();
        GROUNDS.with(|g| *g.borrow_mut() = vec![RECT { left: 20, top: 20, right: 180, bottom: 40 }, RECT { left: 20, top: 50, right: 180, bottom: 80 }]);
        let clear = || {
            // SAFETY: a query on the test's own window.
            let ex = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32;
            ex & (WS_EX_LAYERED | WS_EX_TRANSPARENT) == WS_EX_LAYERED | WS_EX_TRANSPARENT
        };
        assert!(beside(5, 30) && beside(100, 45) && beside(199, 99), "round them and between them");
        assert!(!beside(20, 20) && !beside(100, 79) && !beside(-1, 30) && !beside(200, 30));
        let lay = |x: isize, y: isize| y << 16 | x;
        // SAFETY: messages to the test's own window, far from the mouse.
        unsafe {
            SetWindowPos(h, std::ptr::null_mut(), -9000, -9000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            SendMessageW(h, WM_MOUSEMOVE, 0, lay(100, 30));
            assert!(!clear(), "on a piece");
            SendMessageW(h, WM_MOUSEMOVE, 0, lay(100, 45));
            assert!(clear(), "between two");
            SendMessageW(h, WM_TIMER, BACK, 0);
            assert!(!clear(), "the mouse is no longer there: it takes clicks again");
            // Held (a drag, however fast): never through.
            SendMessageW(h, WM_MOUSEMOVE, HELD, lay(100, 45));
            assert!(!clear());
            DestroyWindow(h);
        }
    }

    #[test]
    fn placed_again_while_dragged_it_stays_under_the_mouse() {
        let h = window();
        held_at(h, 333, 244);
        place(h as isize, (300., 200.));
        assert_eq!(at(h), (333, 244));
        // SAFETY: the test's own window.
        unsafe { DestroyWindow(h) };
        assert!(DRAG.with(Cell::get).is_none(), "gone in the middle of a drag");
    }

    /// Win+D lifts them; the minute's look must not send them under the desktop.
    #[test]
    fn placed_again_while_lifted_it_stays_over_the_desktop() {
        let h = window();
        // SAFETY: plain calls on the test's own window.
        unsafe {
            let up = (0..6).any(|_| lift(h) || { std::thread::sleep(Duration::from_millis(80)); false });
            assert_eq!(up, LIFTED.with(Cell::get), "what is kept is what Windows did");
            let top = || GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TOPMOST as isize != 0;
            // (On a PC busy building, Windows was seen to refuse it.)
            place(h as isize, (300., 200.));
            assert_eq!(top(), up);
            DestroyWindow(h);
        }
        assert!(!LIFTED.with(Cell::get));
    }

    /// Switched on they come up on the screen the app is on, and stay where they were dragged to on that one.
    #[test]
    fn they_come_up_on_the_apps_screen() {
        unsafe extern "system" fn each(_: windows_sys::Win32::Graphics::Gdi::HMONITOR, _: windows_sys::Win32::Graphics::Gdi::HDC, r: *mut RECT, to: LPARAM) -> i32 {
            // SAFETY: `to` is the list below, for as long as the call lasts; `r` is Windows' own.
            unsafe { (*(to as *mut Vec<RECT>)).push(*r) };
            1
        }
        let mut screens: Vec<RECT> = Vec::new();
        // SAFETY: the list outlives the call.
        unsafe { windows_sys::Win32::Graphics::Gdi::EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &mut screens as *mut _ as LPARAM) };
        let size = (300., 200.);
        let middle = |r: &RECT| ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        for app in &screens {
            for stood in &screens {
                let kept = (stood.left + 40, stood.top + 60);
                let same = (app.left, app.top) == (stood.left, stood.top);
                match place_beside(Some(kept), middle(app), size) {
                    None => assert!(same, "on another screen they are fetched"),
                    Some((x, y)) => {
                        assert!(!same, "where they were dragged to on the app's own screen they stay");
                        let (on, _, _) = screen_of(Some((x, y)), size);
                        assert_eq!((on.left, on.top), (app.left, app.top));
                    }
                }
            }
        }
    }

    #[test]
    fn they_stand_on_a_low_screen() {
        let row = Row { id: String::new(), name: String::new(), sub: String::new(), face: String::new(), letter: (String::new(), Hsla::default()), dropped: false, here: true, since: None };
        let v = View { rows: vec![row; 3], games: vec![Tile { place: 1, name: String::new(), icon: String::new() }], ..View::default() };
        assert_eq!(rows_on(&v, 0.), 3);
        assert_eq!(rows_on(&v, 1040.), 3);
        // 1366×768 at 125 %, without the taskbar: 574 high.
        let v = View { figure: Some(farm::Figure { key: String::new(), stat: String::new(), game: String::new(), icon: String::new(), label: String::new(), value: String::new(), change: None, still: false, line: Vec::new() }), ..v };
        let high = 574.;
        let rows = rows_on(&v, high);
        assert!(rows >= 1 && playing_height(&v, rows) + GAP + TILE + 36. + GAP + SMALL <= high, "{rows}");
    }
}

impl Render for Desk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ink = if self.dark { &glass::ON_DARK } else { &glass::ON_LIGHT };
        // (Its pixels wanted again after the graphics card started over: drawn again.)
        if self.glass.as_ref().is_some_and(images::made_lost) {
            self.glass = None;
            tell(Ev::Wall);
        }
        let hwnd = crate::hwnd_of(window).unwrap_or(0);
        #[cfg(feature = "shot")]
        DRAWN.with(|d| d.set((d.get().0 + 1, d.get().1)));
        let (parts, size) = pieces(&self.view);
        let k = window.scale_factor();
        let whats: Vec<What> = parts.iter().map(|p| p.0).collect();
        let ground = Ground { screen: screen_there(hwnd), scale: k, parts: parts.iter().map(|p| p.1).collect(), size };
        let grounds = ground.parts.clone();
        let moving = self.live(hwnd, &whats, ground, window, cx);
        let mut body = Vec::new();
        // (No words on the bare desktop before their glass is there.)
        if self.glass.is_some() {
            for (i, (what, p)) in parts.iter().enumerate() {
                let inside = match what {
                    What::Playing => self.playing(ink, cx).id("widget-playing").cursor_pointer().on_click(|_, _, _| open_app()).into_any_element(),
                    What::Games => self.games(ink, cx).into_any_element(),
                    What::Figure => self.figure(ink, cx).into_any_element(),
                    What::Pc => self.pc(ink, p.w > SMALL, window).into_any_element(),
                };
                let stand = if moving { self.life.stand(i) } else { Stand::REST };
                // (Whole pixels: words between two of them would tremble.)
                let whole = |v: f32| (v * k).round() / k;
                let off = (whole(stand.off.0), whole(stand.off.1));
                if moving {
                    body.push(part_of(self.glass.clone(), &grounds, i, size, off, stand, k));
                }
                body.push(
                    div()
                        .absolute()
                        .left(px(p.x + off.0))
                        .top(px(p.y + off.1))
                        .w(px(p.w))
                        .h(px(p.h))
                        .when(stand.words < 1., |d| d.opacity(stand.words))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |d, _, _, cx| {
                                start_drag(hwnd);
                                d.life.hold(i);
                                cx.notify();
                            }),
                        )
                        .child(inside)
                        .into_any_element(),
                );
            }
        }
        div()
            .size_full()
            .relative()
            .font(crate::theme::ui_font())
            .text_size(px(T_M))
            .text_color(rgb(ink.words))
            .children(self.glass.clone().filter(|_| !moving).map(|g| img(ImageSource::Render(g)).absolute().inset_0().size_full()))
            .children(body)
    }
}

/// The screen the window stands on: x, y, w, h.
fn screen_there(hwnd: isize) -> (i32, i32, i32, i32) {
    // SAFETY: plain queries into this frame's own value.
    let r = unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..std::mem::zeroed() };
        GetMonitorInfoW(MonitorFromWindow(hwnd as HWND, MONITOR_DEFAULTTONEAREST), &mut info);
        info.rcMonitor
    };
    (r.left, r.top, r.right - r.left, r.bottom - r.top)
}

/// The part of the glass's picture a piece takes with it: as far as halfway to the pieces beside it, else to the edge.
fn share(parts: &[Piece], i: usize, size: (f32, f32), k: f32) -> (f32, f32, f32, f32) {
    let p = parts[i];
    let half = |a: f32, b: f32| ((a + b) / 2. * k).round() / k;
    let (mut x0, mut y0, mut x1, mut y1) = (0f32, 0f32, size.0, size.1);
    for (j, q) in parts.iter().enumerate() {
        if i == j {
            continue;
        }
        let (across, down) = (q.x < p.x + p.w && p.x < q.x + q.w, q.y < p.y + p.h && p.y < q.y + q.h);
        if across && q.y >= p.y + p.h {
            y1 = y1.min(half(p.y + p.h, q.y));
        } else if across && q.y + q.h <= p.y {
            y0 = y0.max(half(q.y + q.h, p.y));
        } else if down && q.x >= p.x + p.w {
            x1 = x1.min(half(p.x + p.w, q.x));
        } else if down && q.x + q.w <= p.x {
            x0 = x0.max(half(q.x + q.w, p.x));
        }
    }
    (x0, y0, x1, y1)
}

/// A piece's glass on its own, on its way.
fn part_of(glass: Option<Arc<RenderImage>>, parts: &[Piece], i: usize, size: (f32, f32), off: (f32, f32), stand: Stand, k: f32) -> AnyElement {
    let (p, (x0, y0, x1, y1)) = (parts[i], share(parts, i, size, k));
    let (cx, cy) = (p.x + p.w / 2., p.y + p.h / 2.);
    let grown = stand.size;
    let picture = canvas(|_, _, _| {}, move |b, _, window, _| {
        let Some(glass) = glass else { return };
        let to = |x: f32, y: f32| point(b.origin.x + px(cx + off.0 + (x - cx) * grown), b.origin.y + px(cy + off.1 + (y - cy) * grown));
        let _ = window.paint_image(Bounds::from_corners(to(x0, y0), to(x1, y1)), Bounds::from_corners(to(0., 0.), to(size.0, size.1)), Corners::default(), glass, 0, false);
    })
    .size_full();
    // (Only an element around it hands a picture its opacity.)
    div().absolute().inset_0().when(stand.glass < 1., |d| d.opacity(stand.glass)).child(picture).into_any_element()
}
