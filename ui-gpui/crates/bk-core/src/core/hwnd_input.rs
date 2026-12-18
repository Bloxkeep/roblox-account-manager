//! Hardware-level input into a WebView2 renderer window via PostMessage.
//! Events go through Chromium's real input pipeline, indistinguishable from actual mouse/keyboard.

use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClassNameW, PostMessageW,
};

const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const MK_LBUTTON: usize = 0x0001;

/// Input handle for a WebView2 renderer child window.
pub struct HwndInput {
    renderer: HWND,
}

impl HwndInput {
    /// Find the WebView2 renderer child window inside a Roblox window.
    /// Walks children looking for `Chrome_RenderWidgetHostHWND` (the surface that takes input).
    pub fn find(pid: i32) -> Option<Self> {
        let main = crate::core::roblox_processes::main_window(pid);
        if main == 0 {
            crate::core::log::note(&format!("hwnd_input: no main window for pid {pid}"));
            return None;
        }

        // Collect all descendants (not just direct children) by walking the tree.
        let renderer = find_renderer(main as HWND);
        if renderer.is_null() {
            crate::core::log::note(&format!("hwnd_input: no Chrome_RenderWidgetHostHWND child in pid {pid} window {main:#x}"));
            return None;
        }

        crate::core::log::note(&format!("hwnd_input: found renderer {:#x} for pid {pid}", renderer as usize));
        Some(Self { renderer })
    }

    fn post(&self, msg: u32, w: WPARAM, l: LPARAM) {
        unsafe { PostMessageW(self.renderer, msg, w, l) };
    }

    fn lparam(x: f64, y: f64) -> LPARAM {
        let ix = (x.round() as i32).max(0);
        let iy = (y.round() as i32).max(0);
        ((iy as LPARAM) << 16) | (ix as LPARAM & 0xffff)
    }

    /// Move the mouse (no button held).
    pub fn mouse_move(&self, x: f64, y: f64) {
        self.post(WM_MOUSEMOVE, 0, Self::lparam(x, y));
    }

    /// Move while holding the left button.
    pub fn mouse_move_held(&self, x: f64, y: f64) {
        self.post(WM_MOUSEMOVE, MK_LBUTTON, Self::lparam(x, y));
    }

    /// Press the left button.
    pub fn mouse_down(&self, x: f64, y: f64) {
        self.post(WM_LBUTTONDOWN, MK_LBUTTON, Self::lparam(x, y));
    }

    /// Release the left button.
    pub fn mouse_up(&self, x: f64, y: f64) {
        self.post(WM_LBUTTONUP, 0, Self::lparam(x, y));
    }

    /// Scroll wheel. `delta` is positive for down, negative for up (in notches * 120).
    pub fn wheel(&self, x: f64, y: f64, delta: i32) {
        // WM_MOUSEWHEEL: wParam high word = wheel delta (negative = down), low word = key state
        // lParam = cursor position in screen coordinates, but for PostMessage into a child window
        // the receiver often uses its own client area.
        let wparam = (((-delta as i16) as u16 as usize) << 16) | 0;
        self.post(WM_MOUSEWHEEL, wparam, Self::lparam(x, y));
    }

    /// Key down.
    pub fn key_down(&self, vk: u32) {
        // lParam: repeat=1, scan code in bits 16-23, extended=0
        let scan = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::MapVirtualKeyW(vk, 0) };
        let lparam = 1 | ((scan as LPARAM) << 16);
        self.post(WM_KEYDOWN, vk as WPARAM, lparam);
    }

    /// Key up.
    pub fn key_up(&self, vk: u32) {
        let scan = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::MapVirtualKeyW(vk, 0) };
        // Bits 30 and 31 set for key-up.
        let lparam = 1 | ((scan as LPARAM) << 16) | (1 << 30) | (1 << 31);
        self.post(WM_KEYUP, vk as WPARAM, lparam);
    }
}

/// Walk all descendants of `parent` looking for `Chrome_RenderWidgetHostHWND`.
fn find_renderer(parent: HWND) -> HWND {
    struct Search {
        target: HWND,
        all: Vec<HWND>,
    }
    unsafe extern "system" fn each(child: HWND, data: LPARAM) -> i32 {
        let s = unsafe { &mut *(data as *mut Search) };
        let mut name = [0u16; 64];
        let n = unsafe { GetClassNameW(child, name.as_mut_ptr(), name.len() as i32) };
        let class = String::from_utf16_lossy(&name[..n as usize]);
        if class == "Chrome_RenderWidgetHostHWND" {
            s.target = child;
            return 0; // stop
        }
        // Collect non-matching children to recurse into.
        s.all.push(child);
        1
    }
    let mut search = Search { target: std::ptr::null_mut(), all: Vec::new() };
    unsafe { EnumChildWindows(parent, Some(each), &mut search as *mut Search as LPARAM) };
    if !search.target.is_null() {
        return search.target;
    }
    // EnumChildWindows already enumerates all descendants (not just direct children),
    // so if we didn't find it, it's not there.
    std::ptr::null_mut()
}
