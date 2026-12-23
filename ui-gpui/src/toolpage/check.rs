// The check on real windows (--tool-window-check DIR): the shots draw in GPUI's test window, which can't show whether a
// face draws inside a real window of the core's, at what size, on which thread, or whether a click on it reaches the
// core (the lesson of alpha.39's tray). This makes each kind's window as the core does (a borderless pop-up; the
// dialog's on a thread of its own, the overlay's with no surface of its own), off the screen and under DWM's cloak
// (nothing is seen, nothing takes the keyboard), puts the face in it as the app does, and writes what happened: the face's
// window and place, its sizes against the window's, a picture of the window as Windows composes it (DIR/<kind>.png), and
// what a click or a key on it said to the core. Exit 0 when all hold.
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};


use gpui_kit::{AppContext, WindowKind, WindowOptions};
use serde_json::{Value, json};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::{
        Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute},
        Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject},
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetMessageW, GetParent, GetWindowLongPtrW, MSG, PostMessageW, PostQuitMessage,
            RegisterClassExW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos, ShowWindow, TranslateMessage, WM_CLOSE, WM_DESTROY, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN,
            WM_LBUTTONUP, WM_MOUSEMOVE, WNDCLASSEXW, WS_CLIPCHILDREN, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
};

use super::Pages;
use crate::{core::tool_page::{self, FromPage}, i18n::I18n};

#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(hwnd: HWND, hdc: windows_sys::Win32::Graphics::Gdi::HDC, flags: u32) -> i32;
}
const PW_RENDERFULLCONTENT: u32 = 2;

type Inbox = Arc<Mutex<Vec<FromPage>>>;

unsafe extern "system" fn here_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Windows' own default handling.
    unsafe { DefWindowProcW(h, m, w, l) }
}
unsafe extern "system" fn thread_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_DESTROY {
        // SAFETY: ends this (the dialog's own) thread's loop.
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    // SAFETY: Windows' own default handling.
    unsafe { DefWindowProcW(h, m, w, l) }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn class(name: &str, proc_: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT) -> Vec<u16> {
    let n = wide(name);
    // SAFETY: a plain class of this process; the name outlives the call (kept by the caller).
    unsafe {
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc_),
            hInstance: GetModuleHandleW(std::ptr::null()),
            lpszClassName: n.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
    }
    n
}

/// A window as the core makes one: a borderless pop-up off the screen, cloaked, shown without the keyboard.
fn make(cls: &[u16], see_through: bool, w: i32, h: i32) -> isize {
    // SAFETY: plain calls on a window of our own; an int on the stack.
    unsafe {
        let ex = WS_EX_TOOLWINDOW | if see_through { WS_EX_NOREDIRECTIONBITMAP } else { 0 };
        let hwnd = CreateWindowExW(ex, cls.as_ptr(), wide("Bloxkeep check").as_ptr(), WS_POPUP | WS_CLIPCHILDREN, -9000, 100, w, h, std::ptr::null_mut(), std::ptr::null_mut(), GetModuleHandleW(std::ptr::null()), std::ptr::null());
        let cloak: i32 = 1;
        DwmSetWindowAttribute(hwnd, DWMWA_CLOAK as _, &cloak as *const i32 as *const _, 4);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        hwnd as isize
    }
}

fn client(h: isize) -> (i32, i32) {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: plain query into a RECT on the stack.
    unsafe { GetClientRect(h as HWND, &mut r) };
    (r.right - r.left, r.bottom - r.top)
}

fn scale(h: isize) -> f32 {
    // SAFETY: plain query.
    unsafe { GetDpiForWindow(h as HWND) }.max(96) as f32 / 96.
}

/// The window as Windows composes it (DirectComposition included), as a picture; and its share of plain black pixels.
fn picture(h: isize, path: &PathBuf) -> Option<(f32, [u8; 4])> {
    let (w, hh) = client(h);
    if w <= 0 || hh <= 0 {
        return None;
    }
    // SAFETY: a DIB of our own, selected into a memory DC for PrintWindow and read back; everything freed after.
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -hh, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let old = SelectObject(dc, bmp);
        PrintWindow(h as HWND, dc, PW_RENDERFULLCONTENT);
        let n = (w * hh) as usize;
        let px = std::slice::from_raw_parts(bits as *const u8, n * 4).to_vec();
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(std::ptr::null_mut(), screen);
        let black = px.chunks(4).filter(|p| p[0] < 4 && p[1] < 4 && p[2] < 4).count() as f32 / n as f32;
        let mid = ((hh / 2) * w + w / 2) as usize * 4;
        let centre = [px[mid + 2], px[mid + 1], px[mid], 255];
        let mut rgba = px;
        for p in rgba.chunks_mut(4) {
            p.swap(0, 2);
            p[3] = 255;
        }
        if let Some(img) = image::RgbaImage::from_raw(w as u32, hh as u32, rgba) {
            let _ = img.save(path);
        }
        Some((black, centre))
    }
}

fn post_move(child: isize, x: f32, y: f32, s: f32) {
    let l = (((y * s) as isize) << 16) | ((x * s) as isize & 0xFFFF);
    // SAFETY: posted to our own face's window.
    unsafe {
        PostMessageW(child as HWND, WM_MOUSEMOVE, 0, l);
    }
}

fn post_down(child: isize, x: f32, y: f32, s: f32) {
    let l = (((y * s) as isize) << 16) | ((x * s) as isize & 0xFFFF);
    // SAFETY: posted to our own face's window.
    unsafe {
        PostMessageW(child as HWND, WM_LBUTTONDOWN, 1, l);
    }
}

fn post_held(child: isize, x: f32, y: f32, s: f32) {
    let l = (((y * s) as isize) << 16) | ((x * s) as isize & 0xFFFF);
    // SAFETY: posted to our own face's window.
    unsafe {
        PostMessageW(child as HWND, WM_MOUSEMOVE, 1, l);
    }
}

fn post_click(child: isize, x: f32, y: f32, s: f32) {
    let l = (((y * s) as isize) << 16) | ((x * s) as isize & 0xFFFF);
    // SAFETY: posted to our own face's window.
    unsafe {
        PostMessageW(child as HWND, WM_MOUSEMOVE, 0, l);
        PostMessageW(child as HWND, WM_LBUTTONDOWN, 1, l);
        PostMessageW(child as HWND, WM_LBUTTONUP, 0, l);
    }
}

/// A notch of the wheel, away from the start.
fn post_wheel(child: isize, x: f32, y: f32, s: f32) {
    use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::ClientToScreen, UI::WindowsAndMessaging::WM_MOUSEWHEEL};
    let mut at = POINT { x: (x * s) as i32, y: (y * s) as i32 };
    // SAFETY: posted to our own face's window (a wheel message carries the screen's place).
    unsafe {
        ClientToScreen(child as HWND, &mut at);
        PostMessageW(child as HWND, WM_MOUSEWHEEL, ((-120i16 as u16 as usize) << 16) as WPARAM, ((at.y as isize) << 16) | (at.x as isize & 0xFFFF));
    }
}

fn post_drag(child: isize, from: (f32, f32), to: (f32, f32), scale: f32) {
    let at = |(x, y): (f32, f32)| (((y * scale) as isize) << 16) | ((x * scale) as isize & 0xffff);
    // SAFETY: only posted to this test fixture's own GPUI child.
    unsafe {
        PostMessageW(child as HWND, WM_MOUSEMOVE, 0, at(from));
        PostMessageW(child as HWND, WM_LBUTTONDOWN, 1, at(from));
        PostMessageW(child as HWND, WM_MOUSEMOVE, 1, at(((from.0 + to.0) / 2., (from.1 + to.1) / 2.)));
        PostMessageW(child as HWND, WM_LBUTTONUP, 0, at(to));
    }
}

fn post_key(child: isize, vk: usize) {
    // SAFETY: posted to our own face's window; first, as the core does when its window is activated, the face is told.
    unsafe {
        PostMessageW(child as HWND, windows_sys::Win32::UI::WindowsAndMessaging::WM_ACTIVATE, 1, 0);
        PostMessageW(child as HWND, WM_KEYDOWN, vk, 1);
        PostMessageW(child as HWND, WM_KEYUP, vk, (1 | (3 << 30)) as isize);
    }
}

struct Case {
    kind: &'static str,
    name: &'static str,
    data: Value,
    /// The window's size before the face says its own (the core's first guess), in its pixels.
    size: (f32, f32),
    /// Sized to what it drew (a dialog, a panel), or filling the window it was given (the mini window, the overlay).
    sized: bool,
    other_thread: bool,
    see_through: bool,
    /// A click (x, y in the face's pixels) or a key, and the act the core should hear from it.
    poke: Option<(Poke, &'static str)>,
}

#[derive(Clone, Copy)]
enum Poke {
    Click(f32, f32),
    Key(usize),
}

fn cases() -> Vec<Case> {
    let panel = json!({
        "macro": {
            "id": "m1", "name": "Auto farm", "hotkey": 1, "tabs": ["Main", "Extra"], "areasCount": 2,
            "counters": [{ "name": "kills", "label": "Kills" }],
            "options": [
                { "name": "speed", "label": "Speed", "kind": "number", "tab": "Main", "value": 500, "shown": "0,5 s", "min": 100, "max": 5000, "step": 100, "scale": 1000, "suffix": " s", "minShown": "0,1 s", "maxShown": "5 s" },
                { "name": "loot", "label": "Pick up loot", "kind": "check", "tab": "Main", "value": 1, "shown": "On" },
                { "name": "mode", "label": "Mode", "kind": "choice", "tab": "Main", "value": "Fast", "choices": ["Fast", "Safe", "Quiet"], "shown": "Fast" },
                { "name": "key", "label": "Attack key", "kind": "key", "tab": "Main", "value": "E", "shown": "E" },
                { "name": "colour", "label": "Enemy colour", "kind": "colour", "tab": "Main", "value": "#ff3b30", "shown": "#ff3b30" },
                { "name": "spot", "label": "Shop spot", "kind": "point", "tab": "Main", "value": { "x": 0.25, "y": 0.6 }, "shown": "25 %, 60 %" },
                { "name": "zones", "label": "Zones", "kind": "list", "tab": "Extra", "value": ["A"], "choices": ["A", "B", "C"], "shown": "1 of 3" }
            ]
        },
        "now": { "targets": ["Nova", "Luma", "Cloud"], "choices":[["A","Nova"],["B","Luma"],["C","Cloud"]], "state": "ready", "runs": [], "counters": { "kills": 12 }, "startedAt": null, "lastError": null, "editingAreas": false, "hotkeysOn": true, "hasGame": true, "hasWindow": true, "recording": null, "undoable": false, "changed": true },
        "pill": false, "language": "en"
    });
    vec![
        Case {
            kind: "dialog",
            name: "dialog",
            data: json!({ "text": "Close every Roblox window? Anything not saved in the games is lost.", "heading": null, "kind": "warning", "choices": [{ "text": "Close all", "danger": true }, { "text": "Cancel" }], "def": 1, "cancel": 1, "footnote": null, "remember": "Don't ask again", "language": "en" }),
            size: (1., 1.),
            sized: true,
            other_thread: true,
            see_through: false,
            poke: Some((Poke::Key(0x1B), "cancel")),
        },
        Case {
            kind: "dialog",
            name: "dialog-click",
            data: json!({ "text": "Delete this preset?", "heading": null, "kind": "info", "choices": [{ "text": "Delete" }, { "text": "Keep" }], "def": 0, "cancel": 1, "footnote": null, "remember": null, "language": "en" }),
            size: (1., 1.),
            sized: true,
            other_thread: true,
            see_through: false,
            // (The main button is the right one: "Delete", the first choice, drawn last.)
            poke: Some((Poke::Click(400., 0.), "pick")),
        },
        Case {
            kind: "mini",
            name: "mini",
            data: json!({ "unlocked": true, "robloxCount": 2, "askCloseAll": true, "language": "en", "clients": [
                { "id": "a1", "name": "player_one", "game": "Blox Fruits", "pid": 11, "ramMb": 1180, "state": "game" },
                { "id": "a2", "name": "second_alt", "game": "Pet Simulator 99", "pid": 12, "ramMb": 960, "state": "menu" }] }),
            size: (1280., 82.),
            sized: true,
            other_thread: false,
            see_through: true,
            poke: Some((Poke::Key(0x1B), "hide")),
        },
        Case {
            kind: "mini",
            name: "mini-many",
            data: json!({ "unlocked": true, "robloxCount": 30, "askCloseAll": true, "language": "en", "clients": (0..30).map(|i| json!(
                { "id": format!("a{i}"), "name": format!("alt_{i}"), "game": "Blox Fruits", "pid": 100 + i, "ramMb": 900, "state": if i == 20 { "disconnected" } else { "game" } })).collect::<Vec<_>>() }),
            size: (1280., 82.),
            sized: true,
            other_thread: false,
            see_through: true,
            poke: Some((Poke::Key(0x1B), "hide")),
        },
        Case {
            kind: "panel", name:"panel-paused",
            data: {
                let mut v=panel.clone();
                v["now"]["state"]=json!("paused");
                v["now"]["manualPause"]=json!(true);
                v["now"]["currentStep"]=json!(7);
                v
            },
            size:(360.,200.),sized:true,other_thread:false,see_through:false,poke:None
        },
        Case {kind:"panel", name:"panel-settings",data:panel.clone(),size:(360.,200.),sized:true,other_thread:false,see_through:false,poke:None},
        Case { kind: "panel", name: "panel", data: panel.clone(), size: (360., 200.), sized: true, other_thread: false, see_through: false, poke: Some((Poke::Click(240., 29.), "run")) },
        Case {
            kind: "panel",
            name: "panel-pill",
            data: {
                let mut p = panel;
                p["pill"] = json!(true);
                p
            },
            size: (360., 200.),
            sized: true,
            other_thread: false,
            see_through: false,
            poke: None,
        },
        Case {
            kind: "overlay",
            name: "overlay",
            data: json!({ "mode": "edit", "name": "Auto farm", "language": "en", "dots": [{ "step": 0, "x": 0.3, "y": 0.4 }, { "step": 1, "x": 0.6, "y": 0.55 }],
                "areas": [{ "name": "hp", "label": "Health bar", "colour": "#22c55e", "rect": { "x": 0.1, "y": 0.7, "w": 0.3, "h": 0.1 } }] }),
            size: (800., 500.),
            sized: false,
            other_thread: false,
            see_through: true,
            poke: Some((Poke::Key(0x1B), "done")),
        },
        Case {
            kind: "overlay",
            name: "areas",
            data: json!({ "mode": "areas", "name": "Auto farm", "language": "en", "dots": [],
                "areas": [{ "name": "hp", "label": "Health bar", "colour": "#22c55e", "rect": { "x": 0.1, "y": 0.7, "w": 0.3, "h": 0.1 } }] }),
            size: (800., 500.),
            sized: false,
            other_thread: false,
            see_through: true,
            poke: Some((Poke::Key(0x1B), "done")),
        },
    ]
}

pub fn window_check(out: PathBuf, assets: PathBuf) {
    let _ = std::fs::create_dir_all(&out);
    gpui_kit::application().with_assets(crate::assets::FsAssets(assets.clone())).run(move |cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(false);
        crate::theme::dress(cx);
        // (BLOXKEEP_CHECK_THEME: in that theme, as the app shows it: "sunset", the one most people have.)
        if let Ok(theme) = std::env::var("BLOXKEEP_CHECK_THEME") {
            crate::theme::show(&theme, None, cx);
        }
        crate::images::init(cx);
        crate::theme::load_fonts(&assets, cx);
        let words = I18n::from_assets(&assets);
        let here_class = class("BloxkeepToolCheck", here_proc);
        // A hidden window of the interface's own kept open all along (the app's main window, here): GPUI ends its loop
        // when its last window goes, and each face's window goes after its case.
        let keeper = cx.open_window_sync(
            WindowOptions { kind: WindowKind::PopUp, titlebar: None, focus: false, show: false, ..Default::default() },
            |_, cx| cx.new(|_| gpui_kit::EmptyView),
        );
        cx.spawn(async move |cx| {
            let _keeper = keeper;
            let mut pages = Pages::default();
            let mut lines: Vec<String> = Vec::new();
            let mut all_ok = true;
            for case in cases() {
                let mut ok = true;
                let mut say = |ok_now: bool, line: String, lines: &mut Vec<String>| {
                    if !ok_now {
                        ok = false;
                    }
                    lines.push(format!("{}{line}", if ok_now { "  " } else { "  FAIL " }));
                };
                lines.push(format!("── {} ({}{})", case.name, if case.other_thread { "its window on a thread of its own" } else { "its window on the interface's thread" }, if case.see_through { ", no surface of its own" } else { "" }));
                // The core's window.
                let (pw, ph) = (case.size.0.ceil() as i32, case.size.1.ceil() as i32);
                let parent = if case.other_thread {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let _ = crate::threads::own("tool check window", move || {
                        let cls = class("BloxkeepToolCheckThread", thread_proc);
                        let h = make(&cls, false, pw, ph);
                        let _ = tx.send(h);
                        let mut msg: MSG = unsafe { std::mem::zeroed() };
                        // SAFETY: this thread's own loop, until its window goes.
                        unsafe {
                            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                                TranslateMessage(&msg);
                                DispatchMessageW(&msg);
                            }
                        }
                    });
                    rx.recv().unwrap_or(0)
                } else {
                    make(&here_class, case.see_through, pw, ph)
                };
                let s = scale(parent);
                if !case.other_thread {
                    // SAFETY: plain call on our own window (its size at the screen's scale).
                    unsafe { SetWindowPos(parent as HWND, std::ptr::null_mut(), 0, 0, (case.size.0 * s).ceil() as i32, (case.size.1 * s).ceil() as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) };
                }
                let inbox: Inbox = Arc::new(Mutex::new(Vec::new()));
                let sink = inbox.clone();
                let id = tool_page::register(move |_, m| sink.lock().unwrap_or_else(|e| e.into_inner()).push(m));
                let take = |inbox: &Inbox| std::mem::take(&mut *inbox.lock().unwrap_or_else(|e| e.into_inner()));
                let _ = cx.update(|cx| super::on_event(&mut pages, &words, bk_base::events::ToolEvent::Open { id, kind: bk_base::events::ToolKind::parse(case.kind).unwrap(), parent }, cx));
                let mut child = 0isize;
                let mut sizes: Vec<(i32, i32, i32, i32)> = Vec::new();
                let mut acts: Vec<String> = Vec::new();
                let shapes = std::cell::RefCell::new(Vec::<(f32, f32)>::new());
                let read = |inbox: &Inbox, child: &mut isize, sizes: &mut Vec<(i32, i32, i32, i32)>, acts: &mut Vec<String>| {
                    for m in take(inbox) {
                        match m {
                            FromPage::Attached(c) => *child = c,
                            FromPage::Message(m) => match m {
                                bk_base::page_msg::PageMsg::Size { w, h, vw, vh, .. } => sizes.push(tool_page::drawn(w, h, vw, vh)),
                                bk_base::page_msg::PageMsg::Shape { x, w } => shapes.borrow_mut().push((x, w)),
                                act @ bk_base::page_msg::PageMsg::Act(_) => {
                                    let v = serde_json::to_value(&act).unwrap_or_default();
                                    let what = v["args"]["what"].as_str().unwrap_or("");
                                    acts.push(if matches!(what, "area" | "draw") { v["args"].to_string() } else { what.to_string() });
                                }
                                _ => {}
                            },
                            FromPage::Gone => acts.push("(gone)".into()),
                        }
                    }
                };
                read(&inbox, &mut child, &mut sizes, &mut acts);
                say(child != 0, format!("its face's window: {child:#x}"), &mut lines);
                if child == 0 {
                    all_ok = false;
                    continue;
                }
                // SAFETY: plain queries of the face's window.
                let (style, ex, up) = unsafe { (GetWindowLongPtrW(child as HWND, GWL_STYLE) as u32, GetWindowLongPtrW(child as HWND, GWL_EXSTYLE) as u32, GetParent(child as HWND) as isize) };
                say(style & 0x4000_0000 != 0 && up == parent, format!("a child of the core's window: style {style:#010x}, ex {ex:#010x}, parent {up:#x}"), &mut lines);
                say(client(child) == client(parent), format!("fills it: face {:?}, window {:?}", client(child), client(parent)), &mut lines);

                // (What was said before its data came, the empty face, doesn't count.)
                cx.background_executor().timer(Duration::from_millis(100)).await;
                read(&inbox, &mut child, &mut sizes, &mut acts);
                sizes.clear();
                let _ = cx.update(|cx| super::on_event(&mut pages, &words, bk_base::events::ToolEvent::Event { id, payload: serde_json::from_value(serde_json::json!({"name":case.kind, "data":case.data})).expect("typed tool fixture") }, cx));
                let (cw0, ch0) = client(parent);
                let at_window = move |r: &[(i32, i32, i32, i32)]| r.last().is_some_and(|&(w, h, vw, vh)| (vw - (cw0 as f32 / s).round() as i32).abs() <= 1 && (vh - (ch0 as f32 / s).round() as i32).abs() <= 1 && w > 1 && h > 1);
                let mut ms = 0;
                while ms < 3000 && !at_window(&sizes) {
                    cx.background_executor().timer(Duration::from_millis(25)).await;
                    ms += 25;
                    read(&inbox, &mut child, &mut sizes, &mut acts);
                }
                say(at_window(&sizes), format!("its data drawn under the cloak after {ms} ms: {:?} (drawn w, h, window w, h)", sizes.last()), &mut lines);
                if case.sized {
                    if let Some(&(w, h, _, _)) = sizes.last() {
                        let (gw, gh) = ((w as f32 * s).ceil() as i32, (h as f32 * s).ceil() as i32);
                        // The core sizes its window to what was drawn, then the face to the window.
                        // SAFETY: plain call on our own window.
                        unsafe { SetWindowPos(parent as HWND, std::ptr::null_mut(), 0, 0, gw, gh, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) };
                        tool_page::fit(parent, child, case.other_thread);
                        let fits = |r: &[(i32, i32, i32, i32)]| r.last().is_some_and(|&(w, hh, vw, vh)| (w - vw).abs() <= 1 && (hh - vh).abs() <= 1);
                        let mut ms = 0;
                        while ms < 2000 && !fits(&sizes) {
                            cx.background_executor().timer(Duration::from_millis(25)).await;
                            ms += 25;
                            read(&inbox, &mut child, &mut sizes, &mut acts);
                        }
                        say(fits(&sizes), format!("given {gw}x{gh} (scale {s}); drawn again after {ms} ms: {:?}", sizes.last()), &mut lines);
                        let want = if case.kind == "dialog" { 460 } else if case.name == "panel-pill" { 260 } else { 360 };
                        // (The mini window's: its bar, open, on either side of its middle.)
                        say(if case.kind == "mini" { h == 82 && w >= 1280 } else { w == want }, format!("as wide as its own design ({want}): {w}"), &mut lines);
                    }
                } else {
                    let (cw, chh) = client(parent);
                    let fits = sizes.last().is_some_and(|&(w, h, vw, vh)| (vw - (cw as f32 / s).round() as i32).abs() <= 1 && (vh - (chh as f32 / s).round() as i32).abs() <= 1 && w == vw && h == vh);
                    say(fits, format!("drawn at the window's size {:?} (window {}x{} at scale {s})", sizes.last(), cw, chh), &mut lines);
                }
                cx.background_executor().timer(Duration::from_millis(400)).await;
                if case.name=="panel-settings" {
                    post_click(child,333.,84.,s);
                    cx.background_executor().timer(Duration::from_millis(250)).await;
                    read(&inbox,&mut child,&mut sizes,&mut acts);
                    if let Some(&(w,h,_,vh))=sizes.last() {
                        say(h>vh, format!("Settings opened: {h} vs {vh}"),&mut lines);
                        unsafe { SetWindowPos(parent as HWND,std::ptr::null_mut(),0,0,(w as f32*s).ceil() as i32,(h as f32*s).ceil() as i32,SWP_NOMOVE|SWP_NOZORDER|SWP_NOACTIVATE); }
                        tool_page::fit(parent,child,false);
                        cx.background_executor().timer(Duration::from_millis(350)).await;
                    }
                }
                // Optional local visual test. Only the fixture is moved or clicked. The game keeps focus.
                if matches!(case.name, "panel-pill" | "areas") && std::env::var_os("BLOXKEEP_TEST_HUD").is_some() {
                    use crate::core::{roblox_processes,win_form,win_kit::{Rect,Size},panel_window};
                    let mut seen=0;
                    let mut last=None;
                    let mut visible=false;
                    for _ in 0..200 {
                        let game=win_form::foreground_window();
                        let pid=win_form::window_pid(game) as i32;
                        if last.is_none() && game!=0 && roblox_processes::get_player_pids().contains(&pid) {
                            last=Some((game,pid));
                        }
                        let show=last==Some((game,pid)) && !win_form::is_iconic(game);
                        if show {
                            let g=Rect::at(win_form::client_origin(game),win_form::client_size(game));
                            let (w,h)=client(parent);
                            let r=panel_window::by_game(Some(g),Size::new(w,h),&[]);
                            // SAFETY: only positions our own non-activating popup.
                            unsafe { SetWindowPos(parent as HWND,windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOPMOST,r.x,r.y,w,h,SWP_NOACTIVATE); }
                            if g.contains_rect(win_form::bounds(parent)) && win_form::foreground_window()==game {seen+=1;}
                        }
                        if show!=visible {
                            visible=show;
                            let hide=i32::from(!show);
                            unsafe {DwmSetWindowAttribute(parent as HWND,DWMWA_CLOAK as _,&hide as *const i32 as *const _,4);}
                        }
                        cx.background_executor().timer(Duration::from_millis(50)).await;
                        if seen>=80 {break;}
                    }
                    say(seen>=40,format!("HUD inside Roblox with game focus for {seen} samples"),&mut lines);
                }
                if case.kind == "overlay" {
                    let draw = if case.name == "areas" { "area" } else { "draw" };
                    for (label, from, to, what, expected) in [
                        ("move", (160., 370.), (240., 320.), "area", [0.2, 0.6, 0.3, 0.1]),
                        ("resize", (400., 350.), (480., 400.), "area", [0.2, 0.6, 0.4, 0.2]),
                        ("reverse drag", (720., 250.), (560., 100.), draw, [0.7, 0.2, 0.2, 0.3]),
                    ] {
                        acts.clear();
                        post_drag(child, from, to, s);
                        for _ in 0..30 {
                            cx.background_executor().timer(Duration::from_millis(20)).await;
                            read(&inbox, &mut child, &mut sizes, &mut acts);
                            if !acts.is_empty() { break; }
                        }
                        let v: serde_json::Value = serde_json::from_str(acts.first().map(String::as_str).unwrap_or("")).unwrap_or_default();
                        let ok = acts.len() == 1 && v["what"] == what && (what == "draw" || v["name"] == "hp")
                            && ["x", "y", "w", "h"].into_iter().zip(expected).all(|(k, n)| (v[k].as_f64().unwrap_or(-1.) - n).abs() < 0.004);
                        say(ok, format!("{} {label} -> {acts:?}", case.name), &mut lines);
                    }
                    acts.clear();
                }
                let shot = out.join(format!("{}.png", case.name));
                match picture(parent, &shot) {
                    Some((black, centre)) => {
                        let drawn = if case.see_through { centre[0] < 120 && centre[1] < 120 && centre[2] < 120 } else { black < 0.9 };
                        say(drawn, format!("composed picture {}: {:.0} % plain black, centre {:?}", shot.display(), black * 100., centre), &mut lines);
                    }
                    None => say(false, "no picture of the window".into(), &mut lines),
                }
                if case.kind == "mini" {
                    // The bar in the middle of its window: pressed, it opens and says at once that it takes more; the
                    // buttons at its end say what they do; pressed again, it says it takes less once it rests.
                    let rest = shapes.borrow().last().copied().unwrap_or_default();
                    let (w, h) = client(parent);
                    let mid = (w as f32 / s / 2., h as f32 / s / 2.);
                    let end = |x: f32| (mid.0 + rest.0 + rest.1 / 2. - x, mid.1);
                    let (x, y) = end(24.);
                    post_click(child, x, y, s);
                    cx.background_executor().timer(Duration::from_millis(1200)).await;
                    read(&inbox, &mut child, &mut sizes, &mut acts);
                    let open = shapes.borrow().last().copied().unwrap_or_default();
                    say(rest.1 > 100. && open.1 > rest.1 + 200., format!("pressed, the bar goes from {rest:?} to {open:?} (its middle, its width)"), &mut lines);
                    say(open.1 < 1050., format!("no wider than with a few accounts: {}", open.1), &mut lines);
                    let _ = picture(parent, &out.join(format!("{}-open.png", case.name)));
                    if case.name == "mini-many" {
                        // The wheel rolls the faces on; the one under the mouse is another then, and a click shows it.
                        let first = (mid.0 + open.0 - open.1 / 2. + 32., mid.1);
                        let mut shown = Vec::new();
                        for turns in [0, 3, 40] {
                            for _ in 0..turns {
                                post_wheel(child, first.0, first.1, s);
                            }
                            cx.background_executor().timer(Duration::from_millis(700)).await;
                            post_click(child, first.0, first.1, s);
                            cx.background_executor().timer(Duration::from_millis(300)).await;
                            for m in take(&inbox) {
                                if let FromPage::Message(bk_base::page_msg::PageMsg::Act(bk_base::page_msg::PageAct::Mini(bk_base::page_msg::MiniAct::Show { id }))) = m {
                                    shown.push(id);
                                }
                            }
                        }
                        // (The dropped one first; three notches are nine faces; and never past the last ones.)
                        say(shown == ["a20", "a8", "a17"], format!("the first face clicked as the wheel turns: {shown:?}"), &mut lines);
                        let _ = picture(parent, &out.join("mini-many-rolled.png"));
                    }
                    let right = mid.0 + open.0 + open.1 / 2.;
                    acts.clear();
                    for (from_end, what) in [(100., "open"), (28., "hide")] {
                        post_click(child, right - from_end, mid.1, s);
                        cx.background_executor().timer(Duration::from_millis(1100)).await;
                        read(&inbox, &mut child, &mut sizes, &mut acts);
                        say(acts.last().map(String::as_str) == Some(what), format!("its button {from_end} px from its end said {acts:?} (want {what:?})"), &mut lines);
                        acts.clear();
                    }
                    let shut = shapes.borrow().last().copied().unwrap_or_default();
                    say(shut == rest, format!("hidden, it is shut again: {shut:?}"), &mut lines);
                    // (Open, then everything closed: asked in the bar first.)
                    post_click(child, x, y, s);
                    cx.background_executor().timer(Duration::from_millis(1100)).await;
                    post_click(child, right - 64., mid.1, s);
                    cx.background_executor().timer(Duration::from_millis(1100)).await;
                    read(&inbox, &mut child, &mut sizes, &mut acts);
                    let ask = shapes.borrow().last().copied().unwrap_or_default();
                    say(acts.is_empty() && ask.1 != open.1, format!("Close all asks first: {ask:?}, said {acts:?}"), &mut lines);
                    let _ = picture(parent, &out.join(format!("{}-ask.png", case.name)));
                    post_click(child, mid.0 + ask.0 + ask.1 / 2. - 40., mid.1, s);
                    cx.background_executor().timer(Duration::from_millis(1100)).await;
                    read(&inbox, &mut child, &mut sizes, &mut acts);
                    say(acts.last().map(String::as_str) == Some("closeAll"), format!("its yes said {acts:?} (want \"closeAll\")"), &mut lines);
                    acts.clear();
                    post_key(child, 0x1B);
                    cx.background_executor().timer(Duration::from_millis(900)).await;
                    read(&inbox, &mut child, &mut sizes, &mut acts);
                    let shut = shapes.borrow().last().copied().unwrap_or_default();
                    say(acts.is_empty() && shut == rest, format!("Esc shuts it first: {shut:?}, said {acts:?}"), &mut lines);
                }
                if let Some((poke, want)) = case.poke {
                    let what = match poke {
                        Poke::Click(x, mut y) => {
                            if y == 0. {
                                // (The dialog's buttons: 30 px from its foot.)
                                y = sizes.last().map(|&(_, h, _, _)| h as f32 - 31.).unwrap_or(0.);
                            }
                            post_click(child, x, y, s);
                            format!("a click at {x}, {y}")
                        }
                        Poke::Key(vk) => {
                            post_key(child, vk);
                            format!("key {vk:#x}")
                        }
                    };
                    let mut ms = 0;
                    while ms < 1500 && acts.is_empty() {
                        cx.background_executor().timer(Duration::from_millis(25)).await;
                        ms += 25;
                        read(&inbox, &mut child, &mut sizes, &mut acts);
                    }
                    say(acts.first().map(String::as_str) == Some(want), format!("{what} said {acts:?} to the core (want {want:?})"), &mut lines);
                }
                if matches!(case.kind, "mini" | "panel") && !case.other_thread {
                    // Hidden, then opened again with its page kept (the core lets it go a minute after hiding): a
                    // mini window that would not turn on or off was a reopen whose page never said its
                    // size, so the window waited for good. A hidden window isn't drawn: sending it news says nothing;
                    // shown under the cloak and woken, as WebToolWindow::show does, it draws and says its size.
                    // SAFETY: plain calls on our own window.
                    unsafe { ShowWindow(parent as HWND, windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE) };
                    cx.background_executor().timer(Duration::from_millis(150)).await;
                    read(&inbox, &mut child, &mut sizes, &mut acts);
                    sizes.clear();
                    let _ = cx.update(|cx| super::on_event(&mut pages, &words, bk_base::events::ToolEvent::Event { id, payload: serde_json::from_value(serde_json::json!({"name":case.kind, "data":case.data})).expect("typed tool fixture") }, cx));
                    cx.background_executor().timer(Duration::from_millis(700)).await;
                    read(&inbox, &mut child, &mut sizes, &mut acts);
                    lines.push(format!("  (hidden, sent its data again: {} size reports in 700 ms)", sizes.len()));
                    sizes.clear();
                    // SAFETY: as make() shows it: cloaked already, without the keyboard.
                    unsafe { ShowWindow(parent as HWND, SW_SHOWNOACTIVATE) };
                    let _ = cx.update(|cx| super::on_event(&mut pages, &words, bk_base::events::ToolEvent::Wake { id, seq: 2 }, cx));
                    let mut ms = 0;
                    while ms < 2000 && sizes.is_empty() {
                        cx.background_executor().timer(Duration::from_millis(25)).await;
                        ms += 25;
                        read(&inbox, &mut child, &mut sizes, &mut acts);
                    }
                    say(!sizes.is_empty(), format!("shown again under the cloak with its page kept: its size said after {ms} ms: {:?}", sizes.last()), &mut lines);
                }
                let _ = cx.update(|cx| super::on_event(&mut pages, &words, bk_base::events::ToolEvent::Close { id }, cx));
                tool_page::unregister(id);
                // SAFETY: our own windows; the other thread's goes on its own thread.
                unsafe {
                    if case.other_thread {
                        PostMessageW(parent as HWND, WM_CLOSE, 0, 0);
                    } else {
                        DestroyWindow(parent as HWND);
                    }
                }
                cx.background_executor().timer(Duration::from_millis(150)).await;
                lines.push(format!("  {}", if ok { "pass" } else { "FAILED" }));
                all_ok &= ok;
                let _ = std::fs::write(out.join("result.txt"), lines.join("
") + "
");
            }
            lines.push(if all_ok { "ALL PASS".into() } else { "FAILED".into() });
            let _ = std::fs::write(out.join("result.txt"), lines.join("\n") + "\n");
            let _ = cx.update(|cx| cx.quit());
            if !all_ok {
                std::process::exit(1);
            }
        })
        .detach();
    });
}

/// The mini window as the app shows it (core/mini_window.rs), fed from `file` (a MiniView) in place of the core: what is
/// clicked does nothing to Roblox. Ends when it is hidden, or after `seconds`. With BLOXKEEP_TRY_BEHIND=<picture> that
/// picture stands behind it in a window of its own and what the screen shows there is written beside `file`, shut
/// (<file>.shut.png) and open (<file>.open.png), and its coming, being carried and going frame by frame: how Windows puts the two together, which no picture of one window shows.
pub fn mini_window_try(file: PathBuf, assets: PathBuf, seconds: Option<u64>) {
    use crate::core::{gpui_host, mini_window::MiniWindow, win_form};
    use bk_base::events::{CoreEvent, MiniView};
    let Some(view) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<MiniView>(&t).ok()) else {
        eprintln!("{}: no accounts in it", file.display());
        std::process::exit(2);
    };
    let behind = std::env::var_os("BLOXKEEP_TRY_BEHIND").map(PathBuf::from);
    gpui_kit::application().with_assets(crate::assets::FsAssets(assets.clone())).run(move |cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(false);
        crate::theme::dress(cx);
        crate::images::init(cx);
        crate::theme::load_fonts(&assets, cx);
        let words = I18n::from_assets(&assets);
        win_form::attach();
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        gpui_host::set_receiver(move |m| {
            let _ = tx.unbounded_send(m);
        });
        cx.spawn(async move |cx| {
            use futures::StreamExt;
            let mut pages = Pages::default();
            while let Some(m) = rx.next().await {
                if let gpui_host::Message::Event(CoreEvent::ToolPage(e)) = m {
                    let _ = cx.update(|cx| super::on_event(&mut pages, &words, e, cx));
                }
            }
        })
        .detach();
        let keeper = cx.open_window_sync(
            WindowOptions { kind: WindowKind::PopUp, titlebar: None, focus: false, show: false, ..Default::default() },
            |_, cx| cx.new(|_| gpui_kit::EmptyView),
        );
        let under = behind.as_ref().map(|pic| under(pic, cx));
        cx.spawn(async move |cx| {
            let _keeper = keeper;
            let mini = MiniWindow::new(|| ());
            mini.open(false);
            let begun = std::time::Instant::now();
            // Its coming, frame by frame: from the first picture it is in.
            if let Some((x, y, w, h)) = under {
                mini.send(view.clone());
                while !mini.visible() && begun.elapsed().as_secs() < 20 {
                    cx.background_executor().timer(Duration::from_millis(4)).await;
                    mini.send(view.clone());
                }
                let mut film = Film::new((x + w - 520, y + h - 100, 520, 100));
                for _ in 0..34 {
                    film.take();
                    cx.background_executor().timer(Duration::from_millis(26)).await;
                }
                film.save(&file.with_extension("comes.png"));
            }
            let mut shown = false;
            let mut step = 0;
            // (By hand: hidden, it comes back twice, so that its coming and going are seen; the third time it is over.)
            let (mut hides, mut asked) = (0, begun);
            loop {
                mini.send(view.clone());
                cx.background_executor().timer(Duration::from_millis(500)).await;
                shown |= mini.visible();
                let at = begun.elapsed().as_secs_f32();
                if let Some((x, y, w, h)) = under.filter(|_| mini.visible()) {
                    let face = mini.face();
                    if step == 0 && at > 3. {
                        grab((x, y, w, h), &file.with_extension("shut.png"));
                        let (cw, ch) = client(face);
                        println!("window {:?}, page {cw}x{ch}, bar {:?}", win_form::bounds(mini.handle()), mini.bar());
                        let s = scale(face);
                        let (mid, wide) = mini.bar();
                        let drawn = || super::mini::DRAWN.swap(0, std::sync::atomic::Ordering::Relaxed);
                        for _ in 0..3 {
                            drawn();
                            cx.background_executor().timer(Duration::from_millis(1000)).await;
                            println!("at rest: drawn {} times in a second", drawn());
                        }
                        post_click(face, cw as f32 / s / 2. + mid + wide / 2. - 24., ch as f32 / s / 2., s);
                        cx.background_executor().timer(Duration::from_millis(250)).await;
                        println!("opening: drawn {} times in the first quarter of a second", drawn());
                        step = 1;
                    } else if step == 1 && at > 5. {
                        grab((x, y, w, h), &file.with_extension("open.png"));
                        println!("open: bar {:?}", mini.bar());
                        step = 2;
                        // The mouse on the first account, then on the third: the glass flows there, and lies still.
                        {
                            let s = scale(face);
                            let (cw, ch) = client(face);
                            let (mid, wide) = mini.bar();
                            let left = cw as f32 / s / 2. + mid - wide / 2.;
                            let drawn = || super::mini::DRAWN.swap(0, std::sync::atomic::Ordering::Relaxed);
                            let on = |x: f32| post_move(face, left + x, ch as f32 / s / 2., s);
                            on(100.);
                            cx.background_executor().timer(Duration::from_millis(900)).await;
                            grab((x, y, w, h), &file.with_extension("on.png"));
                            drawn();
                            on(484.);
                            cx.background_executor().timer(Duration::from_millis(90)).await;
                            grab((x, y, w, h), &file.with_extension("flow.png"));
                            cx.background_executor().timer(Duration::from_millis(1100)).await;
                            println!("the glass on its way: drawn {} times", drawn());
                            grab((x, y, w, h), &file.with_extension("there.png"));
                            cx.background_executor().timer(Duration::from_millis(1000)).await;
                            println!("the glass lying still: drawn {} times in a second", drawn());
                        }
                        // Carried away while open, as a drag leaves it: the bar stays where it was put, and a click
                        // beside it is not the window's.
                        let k = scale(face);
                        let b = win_form::bounds(mini.handle());
                        let stood = b.x + b.width / 2 + (mini.bar().0 * k) as i32;
                        win_form::set_location(mini.handle(), crate::core::win_kit::Point::new(b.x - 200, b.y - 120));
                        crate::core::web_tool_window::WebTool::on_dragged(&*mini);
                        cx.background_executor().timer(Duration::from_millis(1300)).await;
                        grab((x, y, w, h), &file.with_extension("moved.png"));
                        let b = win_form::bounds(mini.handle());
                        let (mid, wide) = mini.bar();
                        let stands = b.x + b.width / 2 + (mid * k) as i32;
                        let ours = |px: i32| {
                            use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::WindowFromPoint};
                            // SAFETY: a plain query.
                            let at = unsafe { WindowFromPoint(POINT { x: px, y: b.y + b.height / 2 }) } as isize;
                            at == mini.handle() || at == face
                        };
                        let half = (wide * k / 2.) as i32;
                        println!("moved: bar's middle from {stood} to {stands} (200 to the left), window {b:?}, bar {:?}", mini.bar());
                        println!("clicks are its own in the bar: {}, 40 px left of it: {}, 40 px right of it: {}", ours(stands), ours(stands - half - 40), ours(stands + half + 40));
                        // Shut again and carried, as a hand carries it: off, round a corner, stopped and let go.
                        let s = scale(face);
                        let (cw, ch) = client(face);
                        let (mid, wide) = mini.bar();
                        post_click(face, cw as f32 / s / 2. + mid + wide / 2. - 190., ch as f32 / s / 2., s);
                        cx.background_executor().timer(Duration::from_millis(1500)).await;
                        let middle = cw as f32 / s / 2. + mini.bar().0;
                        super::mini::CARRIED.store(true, std::sync::atomic::Ordering::Relaxed);
                        post_down(face, middle, ch as f32 / s / 2., s);
                        post_held(face, middle + 6., ch as f32 / s / 2., s);
                        cx.background_executor().timer(Duration::from_millis(60)).await;
                        let b = win_form::bounds(mini.handle());
                        let mut film = Film::new((x + w - 1300, y, 1300, h));
                        let drawn = || super::mini::DRAWN.swap(0, std::sync::atomic::Ordering::Relaxed);
                        drawn();
                        let began = std::time::Instant::now();
                        let mut n = 0;
                        while began.elapsed().as_millis() < 1300 {
                            let t = began.elapsed().as_secs_f32();
                            let ease = |a: f32| { let a = a.clamp(0., 1.); a * a * (3. - 2. * a) };
                            let (go, back) = (ease(t / 0.55), ease((t - 0.6) / 0.4));
                            let to = crate::core::win_kit::Point::new(b.x - (go * 620.) as i32 + (back * 260.) as i32, b.y - (back * 110.) as i32);
                            win_form::set_location(mini.handle(), to);
                            if n % 5 == 0 {
                                film.take();
                            }
                            n += 1;
                            if t > 1.0 && super::mini::CARRIED.swap(false, std::sync::atomic::Ordering::Relaxed) {
                                // (Windows' own move keeps the button's release to itself.)
                                crate::core::web_tool_window::WebTool::on_dragged(&*mini);
                                break;
                            }
                            cx.background_executor().timer(Duration::from_millis(7)).await;
                        }
                        println!("carried: drawn {} times in a second, its window put {n} times", drawn());
                        for _ in 0..8 {
                            film.take();
                            cx.background_executor().timer(Duration::from_millis(40)).await;
                        }
                        film.save(&file.with_extension("carried.png"));
                        cx.background_executor().timer(Duration::from_millis(1500)).await;
                        drawn();
                        cx.background_executor().timer(Duration::from_millis(1000)).await;
                        println!("put down: drawn {} times in a second", drawn());
                        // And gone.
                        let b = win_form::bounds(mini.handle());
                        let mut film = Film::new((b.x + b.width / 2 + mini.bar().0 as i32 - 260, b.y - 9, 520, 100));
                        mini.dismiss();
                        let at = std::time::Instant::now();
                        let mut hidden = None;
                        for _ in 0..16 {
                            film.take();
                            cx.background_executor().timer(Duration::from_millis(26)).await;
                            if hidden.is_none() && !crate::core::win_form::is_visible(mini.handle()) {
                                hidden = Some(at.elapsed().as_millis());
                            }
                        }
                        film.save(&file.with_extension("goes.png"));
                        println!("gone: its window hidden after {hidden:?} ms");
                        break;
                    }
                }
                if seconds.is_some_and(|s| at > s as f32) || (!shown && asked.elapsed().as_secs() > 20) {
                    break;
                }
                if shown && !mini.visible() {
                    hides += 1;
                    cx.background_executor().timer(Duration::from_millis(900)).await;
                    if hides == 3 {
                        break;
                    }
                    mini.open(false);
                    (shown, asked) = (false, std::time::Instant::now());
                }
            }
            println!("shown: {shown}");
            let _ = cx.update(|cx| cx.quit());
        })
        .detach();
    });
}

/// `pic` in a window at the bottom right of the main screen, without the keyboard; where that is.
fn under(pic: &std::path::Path, cx: &mut gpui_kit::App) -> (i32, i32, i32, i32) {
    use gpui_kit::*;
    struct Picture(PathBuf);
    impl Render for Picture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            img(self.0.clone()).size_full().object_fit(ObjectFit::Cover)
        }
    }
    let area = crate::core::win_form::primary_screen().working_area;
    let (w, h) = (area.width.min(1620), area.height.min(420));
    let (x, y) = (area.right() - w, area.bottom() - h);
    let pic = pic.to_path_buf();
    let made = cx.open_window_sync(WindowOptions { kind: WindowKind::PopUp, titlebar: None, focus: false, show: true, ..Default::default() }, |_, cx| cx.new(|_| Picture(pic)));
    if let Some(face) = made.ok().and_then(|m| m.update(cx, |_, window, _| crate::hwnd_of(window)).ok().flatten()) {
        // SAFETY: plain call on our own window.
        unsafe { SetWindowPos(face as HWND, windows_sys::Win32::UI::WindowsAndMessaging::HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE) };
    }
    (x, y, w, h)
}

/// Pictures of one place on the screen, one after another, under each other in one picture (only ever over the window
/// `under` made).
struct Film {
    at: (i32, i32, i32, i32),
    begun: std::time::Instant,
    frames: Vec<(u128, Vec<u8>)>,
}

impl Film {
    fn new(at: (i32, i32, i32, i32)) -> Film {
        Film { at, begun: std::time::Instant::now(), frames: Vec::new() }
    }
    fn take(&mut self) {
        self.frames.push((self.begun.elapsed().as_millis(), look(self.at)));
    }
    fn save(self, to: &std::path::Path) {
        let (_, _, w, h) = self.at;
        println!("{}: at {:?} ms", to.display(), self.frames.iter().map(|f| f.0).collect::<Vec<_>>());
        let n = self.frames.len() as u32;
        if let Some(img) = image::RgbaImage::from_raw(w as u32, h as u32 * n, self.frames.into_iter().flat_map(|f| f.1).collect()) {
            let _ = img.save(to);
        }
    }
}

/// What the screen shows there, as a picture (only ever over the window `under` made).
fn grab(at: (i32, i32, i32, i32), to: &std::path::Path) {
    if let Some(img) = image::RgbaImage::from_raw(at.2 as u32, at.3 as u32, look(at)) {
        let _ = img.save(to);
    }
}

fn look((x, y, w, h): (i32, i32, i32, i32)) -> Vec<u8> {
    use windows_sys::Win32::Graphics::Gdi::{BitBlt, SRCCOPY};
    // SAFETY: a DIB of our own, filled from the screen and read back; everything freed after.
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let old = SelectObject(dc, bmp);
        BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY);
        let mut rgba = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec();
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(std::ptr::null_mut(), screen);
        for p in rgba.chunks_mut(4) {
            p.swap(0, 2);
            p[3] = 255;
        }
        rgba
    }
}
