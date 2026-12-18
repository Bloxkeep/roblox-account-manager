//! Input into a WebView2 renderer window by window message (PostMessage), so it enters the browser the
//! way the system's own mouse messages do instead of being injected through DevTools. The page and the
//! DevTools box model speak CSS pixels; the window speaks its own, so every position is scaled first.

use std::cell::Cell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumChildWindows, GetClassNameW, PostMessageW};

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
    /// Window pixels per CSS pixel (see CdpSession::pixel_scale).
    scale: Cell<f64>,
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
        Some(Self { renderer, scale: Cell::new(1.0) })
    }

    pub fn set_scale(&self, window_pixels_per_css_pixel: f64) {
        self.scale.set(window_pixels_per_css_pixel);
    }

    fn post(&self, msg: u32, w: WPARAM, l: LPARAM) {
        unsafe { PostMessageW(self.renderer, msg, w, l) };
    }

    /// A position in the page's CSS pixels as the window's own client pixels.
    fn client(&self, x: f64, y: f64) -> (i32, i32) {
        let k = self.scale.get();
        (((x * k).round() as i32).max(0), ((y * k).round() as i32).max(0))
    }

    fn lparam(&self, x: f64, y: f64) -> LPARAM {
        let (ix, iy) = self.client(x, y);
        (((iy & 0xffff) as LPARAM) << 16) | (ix & 0xffff) as LPARAM
    }

    /// Move the mouse (no button held).
    pub fn mouse_move(&self, x: f64, y: f64) {
        self.post(WM_MOUSEMOVE, 0, self.lparam(x, y));
    }

    /// Move while holding the left button.
    pub fn mouse_move_held(&self, x: f64, y: f64) {
        self.post(WM_MOUSEMOVE, MK_LBUTTON, self.lparam(x, y));
    }

    /// Press the left button.
    pub fn mouse_down(&self, x: f64, y: f64) {
        self.post(WM_LBUTTONDOWN, MK_LBUTTON, self.lparam(x, y));
    }

    /// Release the left button.
    pub fn mouse_up(&self, x: f64, y: f64) {
        self.post(WM_LBUTTONUP, 0, self.lparam(x, y));
    }

    /// Scroll wheel. `delta` is positive for down, negative for up (in notches * 120).
    pub fn wheel(&self, x: f64, y: f64, delta: i32) {
        // WM_MOUSEWHEEL: wParam high word = wheel delta (negative = down); lParam = the cursor in SCREEN
        // coordinates (unlike the other mouse messages, which take client ones).
        let wparam = ((-delta as i16) as u16 as usize) << 16;
        let (cx, cy) = self.client(x, y);
        let mut at = POINT { x: cx, y: cy };
        unsafe { ClientToScreen(self.renderer, &mut at) };
        let lparam = (((at.y & 0xffff) as LPARAM) << 16) | (at.x & 0xffff) as LPARAM;
        self.post(WM_MOUSEWHEEL, wparam, lparam);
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
        1
    }
    let mut search = Search { target: std::ptr::null_mut() };
    unsafe { EnumChildWindows(parent, Some(each), &mut search as *mut Search as LPARAM) };
    if !search.target.is_null() {
        return search.target;
    }
    // EnumChildWindows already enumerates all descendants (not just direct children),
    // so if we didn't find it, it's not there.
    std::ptr::null_mut()
}
