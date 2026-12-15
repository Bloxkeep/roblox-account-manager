// StartCover.cs: the window's ground while the interface loads (shell_form::show_start_cover), until the interface's
// first frame. The opening itself (bricks falling into the logo, entrance.rs in ui-gpui) is the interface's, from that
// first frame: its picture lies over this child window as soon as it is drawn, so anything drawn here would vanish at a
// moment no one picks. Here only the ground the bricks fall on, in the theme's colour.
//
// A child window filling the main window's client area (the C# Control docked to fill), on the windows thread.
use std::{cell::Cell, rc::{Rc, Weak}};

use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, DIB_RGB_COLORS, EndPaint, PAINTSTRUCT, SetDIBitsToDevice},
    UI::WindowsAndMessaging::{GetClientRect, HWND_TOP, SWP_NOACTIVATE, SetWindowPos, WM_ERASEBKGND, WM_PAINT, WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE},
};

use super::{
    base::Res,
    themes::Color,
    win_form,
    win_kit::{Picture, Rect, hwnd},
};

pub struct StartCover {
    back: Color,
    handle: Cell<isize>,
}

impl StartCover {
    pub fn new(back: Color) -> Rc<StartCover> {
        Rc::new(StartCover { back, handle: Cell::new(0) })
    }

    /// Controls.Add + BringToFront: a child filling `parent`'s client area, above its other children.
    pub fn attach(self: &Rc<Self>, parent: isize) -> Res<isize> {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: plain query.
        unsafe { GetClientRect(hwnd(parent), &mut r) };
        let weak: Weak<StartCover> = Rc::downgrade(self);
        let handler: win_form::Handler = Rc::new(move |h, msg, _wparam, _lparam| {
            let me = weak.upgrade()?;
            match msg {
                WM_ERASEBKGND => Some(1),
                WM_PAINT => {
                    me.paint(h);
                    Some(0)
                }
                _ => None,
            }
        });
        let h = win_form::create_window("Bloxkeep.StartCover", 0, WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS, 0, Rect::from_win(&r), parent, "", handler)?;
        // SAFETY: plain call on our own child.
        unsafe { SetWindowPos(hwnd(h), HWND_TOP, 0, 0, 0, 0, 0x1 | 0x2 | SWP_NOACTIVATE) };
        self.handle.set(h);
        Ok(h)
    }

    /// The parent was resized (Dock = Fill, ResizeRedraw).
    pub fn fit(&self, parent: isize) {
        let h = self.handle.get();
        if h == 0 {
            return;
        }
        win_form::set_bounds(h, Rect::at(Default::default(), win_form::client_size(parent)));
        win_form::invalidate(h);
    }

    fn paint(&self, h: isize) {
        // SAFETY: BeginPaint/EndPaint pair; the DIB header describes `canvas`' pixels, read during the call.
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd(h), &mut ps);
            let at = ps.rcPaint;
            let mut canvas = Picture::new((at.right - at.left).max(1), (at.bottom - at.top).max(1));
            canvas.fill(0xFF00_0000 | (self.back.r as u32) << 16 | (self.back.g as u32) << 8 | self.back.b as u32);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: canvas.width,
                biHeight: -canvas.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            SetDIBitsToDevice(dc, at.left, at.top, canvas.width as u32, canvas.height as u32, 0, 0, 0, canvas.height as u32, canvas.pixels.as_ptr() as *const _, &info, DIB_RGB_COLORS);
            EndPaint(hwnd(h), &ps);
        }
    }

    pub fn dispose(&self) {
        let h = self.handle.replace(0);
        win_form::destroy(h);
    }
}
