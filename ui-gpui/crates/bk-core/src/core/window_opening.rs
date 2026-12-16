//! The main window's entrance on start (the window itself should come onto the screen with an effect, not just
//! appear). A see-through stand-in, drawn as the window will look (its colour, corners, start logo), grows from the
//! middle to its full size with a little overshoot while fading in. Then the real window, waiting invisible just
//! above it, fades in over it (only its title text and buttons differ) and the stand-in goes
//! (ShellForm.OpenWindowAsync). A stand-in because a real window can fade but not scale, and Windows' own opening
//! animation is off on many PCs (a user's too). Clicks go through it to the real window.
use std::{ffi::c_void, time::Duration};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM},
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HDC, HGDIOBJ, ReleaseDC,
        SelectObject,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SetWindowPos, ShowWindow, TranslateMessage,
        UpdateLayeredWindow, WNDCLASSW,
    },
};

use super::{
    base::{Fail, Res},
    win_kit::{Rect, Size, hwnd, wide},
};

pub const GROW_MS: f64 = 420.0;
const FROM: f64 = 0.86;

pub struct WindowOpening {
    plate: Plate,
    /// The window's frame with room around it for the overshoot (which was cut off at the window's edges).
    frame: Rect,
    dc: isize,
    dib: isize,
    old: isize,
    bits: *mut u32,
    handle: isize,
}

/// The window as it will look at full size: its size, colour, and rounded corners and hairline when `radius` is above
/// 0 (colours premultiplied). Only that: each size of the opening is drawn from it straight into the surface Windows
/// shows (`frame`). It was a picture the window's size, scaled each frame into a second as big before being copied
/// there: some 30 MB held while a big window came up (error.log's heap holders at start).
#[derive(Clone, Copy)]
pub struct Plate {
    size: Size,
    back: [f64; 4],
    line: [f64; 4],
    radius: f64,
}

unsafe extern "system" fn opening_proc(h: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: the default handling of every message (NativeWindow's).
    unsafe { DefWindowProcW(h, msg, wparam, lparam) }
}

impl WindowOpening {
    /// `frame`: where the window shows on screen, without its unseen borders (device pixels).
    /// `plate`: the window as it will look at full size (`plate`).
    pub fn new(frame: Rect, plate: Plate) -> Res<WindowOpening> {
        let frame = frame.inflated((frame.width as f64 * 0.01).ceil() as i32 + 2, (frame.height as f64 * 0.01).ceil() as i32 + 2);
        // SAFETY: a 32-bit top-down DIB section in a memory DC, and a layered popup window; all freed in Drop.
        unsafe {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: frame.width,
                biHeight: -frame.height, // top down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            };
            let screen = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            ReleaseDC(std::ptr::null_mut(), screen);
            if dc.is_null() || dib.is_null() || bits.is_null() {
                if !dib.is_null() {
                    DeleteObject(dib);
                }
                if !dc.is_null() {
                    DeleteDC(dc);
                }
                return Err(Fail::other("No drawing surface for the opening."));
            }
            let old = SelectObject(dc, dib);
            const WS_POPUP: u32 = 0x8000_0000;
            const WS_EX_LAYERED: u32 = 0x80000;
            const WS_EX_TRANSPARENT: u32 = 0x20;
            const WS_EX_TOOLWINDOW: u32 = 0x80;
            const WS_EX_NOACTIVATE: u32 = 0x800_0000;
            let class = wide("BloxkeepOpening");
            let instance = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(opening_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class.as_ptr(),
            };
            RegisterClassW(&wc); // registered already from an earlier opening: fine
            let handle = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                frame.x,
                frame.y,
                frame.width,
                frame.height,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if handle.is_null() {
                SelectObject(dc, old);
                DeleteObject(dib);
                DeleteDC(dc);
                return Err(Fail::other("No window for the opening."));
            }
            Ok(WindowOpening {
                plate,
                frame,
                dc: dc as isize,
                dib: dib as isize,
                old: old as isize,
                bits: bits as *mut u32,
                handle: handle as isize,
            })
        }
    }

    /// The window as it will look: `size`, its colour, and its rounded corners and hairline (when `radius` is above
    /// 0). Colours are 0xAARRGGBB, not premultiplied.
    pub fn plate(size: Size, back: u32, line: u32, radius: i32) -> Plate {
        Plate { size, back: premul(back), line: premul(line), radius: radius.max(0) as f64 }
    }

    /// Size (1 = full) and opacity (0–1) at `ms` into the opening.
    pub fn pose(ms: f64) -> (f64, f64) {
        let t = (ms / GROW_MS).clamp(0.0, 1.0);
        // Grows past its size a touch and settles back (an ease-out with overshoot); solid by 60 % of the way.
        const C: f64 = 1.5;
        let back = 1.0 + (C + 1.0) * (t - 1.0).powi(3) + C * (t - 1.0).powi(2);
        let fade = (t / 0.6).min(1.0);
        (FROM + (1.0 - FROM) * back, 1.0 - (1.0 - fade).powi(3))
    }

    /// Draws the plate at `scale` around the middle of `target` into `canvas` (`target`'s pixels, top down, cleared
    /// first). PORT: GDI+'s anti-aliased FillPath/DrawPath, drawn by each pixel's distance to the rounded edge of the
    /// plate as scaled (it was the plate's picture scaled, bilinear: the same rectangle, its hairline as sharp).
    pub fn frame(canvas: &mut [u32], target: Size, plate: &Plate, scale: f64) {
        canvas.fill(0);
        let (pw, ph) = (plate.size.width as f64, plate.size.height as f64);
        let (w, h) = (pw * scale, ph * scale);
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let (left, top) = ((target.width as f64 - w) / 2.0, (target.height as f64 - h) / 2.0);
        // Rounded(new RectangleF(.5f, .5f, size.Width - 1, size.Height - 1), radius), scaled.
        let (hx, hy) = ((pw - 1.0) * scale / 2.0, (ph - 1.0) * scale / 2.0);
        let (cx, cy) = (left + 0.5 * scale + hx, top + 0.5 * scale + hy);
        let rad = (plate.radius * scale).min(hx).min(hy);
        let round = plate.radius > 0.0;
        let inside = pack(plate.back);
        let x0 = left.floor().max(0.0) as i32;
        let x1 = ((left + w).ceil() as i32).min(target.width);
        let y0 = top.floor().max(0.0) as i32;
        let y1 = ((top + h).ceil() as i32).min(target.height);
        for y in y0..y1 {
            let qy = (y as f64 + 0.5 - cy).abs() - (hy - rad);
            let row = &mut canvas[(y * target.width) as usize..((y + 1) * target.width) as usize];
            for x in x0..x1 {
                let qx = (x as f64 + 0.5 - cx).abs() - (hx - rad);
                // The distance from the pixel's middle to the rounded rectangle's edge (below 0 inside).
                let d = if qx <= 0.0 && qy <= 0.0 { qx.max(qy) - rad } else { (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rad };
                if d <= -1.0 {
                    row[x as usize] = inside;
                    continue;
                }
                let fill = (0.5 - d).clamp(0.0, 1.0);
                let back = plate.back;
                let mut out = [back[0] * fill, back[1] * fill, back[2] * fill, back[3] * fill];
                if round {
                    let stroke = (1.0 - d.abs()).clamp(0.0, 1.0);
                    let la = plate.line[3] * stroke;
                    for k in 0..4 {
                        out[k] = plate.line[k] * stroke + out[k] * (1.0 - la);
                    }
                }
                row[x as usize] = pack(out);
            }
        }
    }

    /// Shows the stand-in just under `window` and plays the opening; done at full size. Blocking, on the thread that
    /// made the stand-in.
    pub fn grow(&mut self, window: isize) {
        // PORT: the WinForms Timer (Interval 1, really every ~15 ms on the window's thread) is a loop on this thread
        // that also hands the stand-in's own messages on.
        let clock = std::time::Instant::now();
        let mut shown = false;
        loop {
            let ms = clock.elapsed().as_secs_f64() * 1000.0;
            let (scale, alpha) = WindowOpening::pose(ms);
            // SAFETY: the DIB section holds frame.width × frame.height pixels, top down, ours until Drop.
            let canvas = unsafe { std::slice::from_raw_parts_mut(self.bits, (self.frame.width * self.frame.height) as usize) };
            WindowOpening::frame(canvas, self.frame.size(), &self.plate, scale);
            self.show((alpha * 255.0).round() as u8);
            if !shown {
                const SW_SHOWNOACTIVATE: i32 = 4;
                const SWP_NOSIZE: u32 = 0x1;
                const SWP_NOMOVE: u32 = 0x2;
                const SWP_NOACTIVATE: u32 = 0x10;
                // SAFETY: plain calls on our own window.
                unsafe {
                    ShowWindow(hwnd(self.handle), SW_SHOWNOACTIVATE);
                    SetWindowPos(hwnd(self.handle), hwnd(window), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); // under the window
                }
                shown = true;
            }
            if ms >= GROW_MS {
                return;
            }
            // SAFETY: the stand-in's own messages only.
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, hwnd(self.handle), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn show(&self, alpha: u8) {
        const ULW_ALPHA: u32 = 2;
        let at = POINT { x: self.frame.x, y: self.frame.y };
        let size = SIZE { cx: self.frame.width, cy: self.frame.height };
        let from = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: 1 }; // AC_SRC_OVER, AC_SRC_ALPHA
        // SAFETY: all arguments live on the stack; the DC holds the DIB section.
        unsafe {
            UpdateLayeredWindow(hwnd(self.handle), std::ptr::null_mut(), &at, &size, self.dc as HDC, &from, 0, &blend, ULW_ALPHA);
        }
    }
}

impl Drop for WindowOpening {
    fn drop(&mut self) {
        // SAFETY: each was made in `new` and is freed once.
        unsafe {
            DestroyWindow(hwnd(self.handle));
            SelectObject(self.dc as HDC, self.old as HGDIOBJ);
            DeleteObject(self.dib as HGDIOBJ);
            DeleteDC(self.dc as HDC);
        }
    }
}

/// A straight 0xAARRGGBB colour as premultiplied [r, g, b, a] in 0–1.
fn premul(argb: u32) -> [f64; 4] {
    let a = ((argb >> 24) & 0xFF) as f64 / 255.0;
    [((argb >> 16) & 0xFF) as f64 / 255.0 * a, ((argb >> 8) & 0xFF) as f64 / 255.0 * a, (argb & 0xFF) as f64 / 255.0 * a, a]
}

fn pack(c: [f64; 4]) -> u32 {
    let b = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (b(c[3]) << 24) | (b(c[0]) << 16) | (b(c[1]) << 8) | b(c[2])
}

