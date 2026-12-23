// The mini window: one bar over everything that says how many accounts play and opens to them (its face:
// ui-gpui/src/toolpage/mini.rs). It keeps working while the main window is in the tray. Esc or its cross hides it; where
// it stands is kept in prefs' mini_window. The page is let go 60 s after it hides.
//
// The window is wider than the bar and see-through: the bar grows inside it. Only the bar's part of it is Windows' region
// for it (`on_page_shape`); a click past that goes to what is behind.
//
// It lives on the windows thread; what it asks of the App goes through rt::post, and the App's answer comes back with
// win_form::invoke to the one mini window (`current`).
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

use bk_base::page_msg::{MiniAct, PageAct};
use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn};

use super::{
    app::App,
    base::Guid,
    log, prefs, rt,
    themes::Color,
    web_tool_window::{WebTool, WebToolWindow, scale_at, scaled},
    win_form::{self, Timer},
    win_kit::{Point, Rect, Size, all_screens},
    window_report,
};

/// In the page's pixels (the window is these times its screen's scale): the window until the page says what it needs, the
/// bar's height and the room above it (toolpage/strip.rs), how far from the screen's edges it first stands, and how near
/// to them its middle may go.
const PAGE: Size = Size { width: 1920, height: 82 };
const BAR: i32 = 54;
const ROOM: i32 = 14;
const GAP: i32 = 16;
const NEAR: i32 = 60;
/// The width of the window it was before it was a bar, which a place kept then is the corner of.
const LIST_WIDTH: i32 = 300;
/// How long the bar takes to go before its window is hidden (toolpage/life.rs).
const GOES: u32 = 360;

thread_local! {
    static CURRENT: RefCell<Weak<MiniWindow>> = RefCell::new(Weak::new());
}

pub struct MiniWindow {
    tool: WebToolWindow,
    open_app: Box<dyn Fn()>,
    timer: Timer,
    showing: Cell<bool>,
    failed: Cell<bool>,
    placed: Cell<bool>,
    /// What the page was last sent: the two-second refresh sends only a change.
    sent: RefCell<Option<bk_base::events::MiniView>>,
    /// The size the page needs.
    page: Cell<Size>,
    /// Where the middle of the window's width is on the screen, and the bar's top.
    at: Cell<Point>,
    /// The bar in the window, as the page last said it: its middle from the window's, and its width.
    shape: Cell<(f32, f32)>,
    /// Hidden already for everyone but the eye: its bar is still going.
    leaving: Cell<bool>,
    goes: Timer,
    /// While it is dragged: where the mouse took hold of it, from the window's corner.
    grip: Cell<Option<(i32, i32)>>,
    /// Dismissed, or its page couldn't start.
    pub on_dismissed: RefCell<Option<Box<dyn Fn()>>>,
    /// On screen (its page has drawn).
    pub on_shown: RefCell<Option<Box<dyn Fn()>>>,
}

impl MiniWindow {
    pub fn new(open_app: impl Fn() + 'static) -> Rc<MiniWindow> {
        let me = Rc::new(MiniWindow {
            tool: WebToolWindow::new(),
            open_app: Box::new(open_app),
            timer: Timer::new(2000),
            showing: Cell::new(false),
            failed: Cell::new(false),
            placed: Cell::new(false),
            sent: RefCell::new(None),
            page: Cell::new(PAGE),
            at: Cell::new(Point::new(0, 0)),
            shape: Cell::new((0., 0.)),
            leaving: Cell::new(false),
            goes: Timer::new(GOES),
            grip: Cell::new(None),
            on_dismissed: RefCell::new(None),
            on_shown: RefCell::new(None),
        });
        let weak: Weak<dyn WebTool> = Rc::downgrade(&me) as Weak<dyn WebTool>;
        me.tool.bind(weak);
        // A message box lowers it meanwhile, so it opens in front (ui::modal).
        super::ui::note_on_top(me.tool.form_ref());
        let w = Rc::downgrade(&me);
        me.timer.on_tick(move || {
            if let Some(m) = w.upgrade() {
                m.tick();
            }
        });
        let w = Rc::downgrade(&me);
        me.goes.on_tick(move || {
            if let Some(m) = w.upgrade() {
                m.gone();
            }
        });
        CURRENT.with(|c| *c.borrow_mut() = Rc::downgrade(&me));
        me
    }

    /// The mini window, on the windows thread.
    pub fn current() -> Option<Rc<MiniWindow>> {
        CURRENT.with(|c| c.borrow().upgrade())
    }

    /// Its window, its page's window, and the bar in it (its middle from the window's, its width): for its check.
    pub fn handle(&self) -> isize {
        self.tool.handle()
    }
    pub fn face(&self) -> isize {
        self.tool.page_window()
    }
    pub fn bar(&self) -> (f32, f32) {
        self.shape.get()
    }

    pub fn visible(&self) -> bool {
        self.tool.visible() && !self.leaving.get()
    }

    /// Its bar has gone: the window too.
    fn gone(&self) {
        self.goes.stop();
        if self.leaving.replace(false) {
            self.tool.hide();
        }
    }

    /// `activate`: false when reopened at start, so the lock screen keeps the keyboard.
    pub fn open(self: &Rc<Self>, activate: bool) {
        let me = self.clone();
        win_form::spawn(async move {
            let was_open = std::mem::replace(&mut prefs::lock().mini_open, true);
            prefs::save();
            if me.tool.visible() {
                if me.leaving.replace(false) {
                    me.goes.stop();
                    me.tool.page_leaves(false);
                    if let Some(f) = me.on_shown.borrow().as_ref() {
                        f();
                    }
                }
                me.push();
                if activate {
                    log::note("Mini window: brought to the front (already open).");
                    me.tool.activate();
                }
                return;
            }
            if me.showing.get() {
                return;
            }
            me.tool.set_activate_on_show(activate);
            me.showing.set(true);
            let dynme: Rc<dyn WebTool> = me.clone();
            if !WebToolWindow::ensure_browser(dynme).await || me.tool.is_disposed() {
                me.showing.set(false);
                if !me.tool.is_disposed() {
                    log::note("Mini window: not shown, its page couldn't start.");
                    // Not open after all: kept as it was, and the button shows it closed.
                    if !was_open {
                        prefs::lock().mini_open = false;
                        prefs::save();
                    }
                    if let Some(f) = me.on_dismissed.borrow().as_ref() {
                        f();
                    }
                }
                return;
            }
            me.push(); // the page answers with its size once it has drawn, and the window shows then (on_page_size)
        });
    }

    /// Hidden at the person's request (✕, Esc, Alt+F4, the page's button); forgotten as open, unlike the app's exit.
    pub fn dismiss(&self) {
        if self.leaving.get() {
            return;
        }
        let was_showing = self.showing.replace(false);
        if !self.tool.visible() {
            // Closed while still opening (its page not drawn yet): open() had already noted it open, so the next
            // start would bring it back though the person turned it off.
            if was_showing {
                prefs::lock().mini_open = false;
                prefs::save();
            }
            return;
        }
        self.save_bounds();
        prefs::lock().mini_open = false;
        prefs::save();
        self.leaving.set(true);
        self.tool.page_leaves(true);
        self.goes.start();
        log::note("Mini window: hidden by the person.");
        if let Some(f) = self.on_dismissed.borrow().as_ref() {
            f();
        }
    }

    /// A new theme or language: drawn again at once.
    pub fn apply_theme(&self) {
        if !self.tool.visible() {
            return;
        }
        self.tool.frame();
        self.push();
    }

    /// A refresh that fails is logged (the first of a run of failures), not shown: the next tick tries again.
    fn tick(&self) {
        self.push();
    }

    /// What the page draws now: every two seconds while shown, and after each click; sent only when it changed,
    /// except while it opens (the page answers with its size, and the window shows then).
    pub fn push(&self) {
        if self.tool.is_disposed() || !self.tool.browser_ready() || (!self.tool.visible() && !self.showing.get()) {
            return;
        }
        rt::post(|| {
            App::with(|app| {
                // A failure is caught here as the C#'s catch (Exception) in Tick was.
                let message = crate::core::program::catch_unwind(std::panic::AssertUnwindSafe(|| app.mini_message()));
                win_form::invoke(move || {
                    if let Some(me) = MiniWindow::current() {
                        match message {
                            Ok(m) => {
                                me.send(m);
                                me.failed.set(false);
                            }
                            Err(_) => {
                                if !me.failed.get() {
                                    log::note("Mini window: its refresh failed.");
                                }
                                me.failed.set(true);
                            }
                        }
                    }
                });
            });
        });
    }

    pub fn send(&self, message: bk_base::events::MiniView) {
        if self.tool.is_disposed() || !self.tool.browser_ready() || (!self.tool.visible() && !self.showing.get()) {
            return;
        }
        if self.sent.borrow().as_ref() == Some(&message) && self.tool.visible() && !self.showing.get() {
            return;
        }
        *self.sent.borrow_mut() = Some(message.clone());
        self.tool.send_event(bk_base::events::ToolPayload::Mini(message));
        // Opening: shown (unseen until its page has drawn, WebToolWindow::show) once the page has what to draw, not
        // when the page says its size. A page kept from the last showing sits in a hidden window, which GPUI doesn't
        // draw, so it never said it: opened again within a minute of hiding, the window stayed away and the button
        // stuck on "on".
        if self.showing.get() && !self.tool.visible() {
            self.place_and_show();
        }
    }

    /// At the bottom right of the main screen (the page keeps the bar on the screen).
    fn default_place(&self) -> Point {
        let area = win_form::primary_screen().working_area;
        let by = |n: i32| px(n, scale_at(area.location()));
        Point::new(area.right() - by(GAP + NEAR), area.bottom() - by(GAP + BAR))
    }

    /// Where it was left, unless no screen shows that place any more (a monitor unplugged).
    fn saved_place(&self) -> Option<Point> {
        let at = kept_place(prefs::lock().mini_window.as_deref()?, |p| scale_at(p))?;
        all_screens().iter().any(|s| win_form::intersects(s.working_area, Rect::new(at.x - 1, at.y, 2, px(BAR, scale_at(at))))).then_some(at)
    }

    /// Noted, not written: the callers save prefs once they are done.
    fn save_bounds(&self) {
        if !self.tool.visible() || !self.placed.get() {
            return;
        }
        let at = self.at.get();
        prefs::lock().mini_window = Some(format!("{},{},0,0", at.x, at.y));
    }

    /// The window round the place it stands at, at that screen's scale.
    fn lay(&self) {
        let at = self.at.get();
        let scale = scale_at(at);
        let size = scaled(self.page.get(), scale);
        let to = Rect::new(at.x - size.width / 2, at.y - px(ROOM, scale), size.width, size.height);
        // The place first, then the size: set together on a screen at another scale, Windows' scale change resized it
        // again by the ratio (TrayWindow, 2026-10-30).
        self.tool.set_location(to.location());
        self.tool.set_bounds(to);
        self.cut();
    }

    /// The bar's middle and top on the screen with the window there.
    fn bar_at(&self, window: Rect) -> Point {
        let scale = self.tool.scale_now();
        Point::new(window.x + window.width / 2 + (self.shape.get().0 * scale).round() as i32, window.y + px(ROOM, scale))
    }

    /// The nearest place where the bar's middle and all its height are on a screen.
    fn kept_on(&self, bar: Point) -> Point {
        let scale = self.tool.scale_now();
        let area = win_form::screen_from_point(bar).working_area;
        let near = px(NEAR, scale);
        Point::new(bar.x.clamp(area.left() + near, area.right() - near), bar.y.clamp(area.top(), area.bottom() - px(BAR, scale)))
    }

    /// Only the bar takes clicks.
    fn cut(&self) {
        let h = self.tool.handle();
        let (x, w) = self.shape.get();
        if h == 0 || w <= 0. {
            return;
        }
        let size = win_form::client_size(h);
        let scale = self.tool.scale_now();
        let half = ((w / 2. + ROOM as f32) * scale).ceil() as i32;
        let mid = size.width / 2 + (x * scale).round() as i32;
        // SAFETY: a region made here, taken over by Windows with the call (let go here when the call fails).
        unsafe {
            let rgn = CreateRoundRectRgn(mid - half, 0, mid + half + 1, size.height + 1, size.height, size.height);
            if SetWindowRgn(h as _, rgn, 1) == 0 {
                DeleteObject(rgn);
            }
        }
    }

    /// Shown where it was left (or at the bottom right of the main screen), once, while it opens.
    fn place_and_show(&self) {
        if !self.showing.get() || self.tool.visible() {
            return;
        }
        self.showing.set(false);
        self.at.set(self.saved_place().unwrap_or_else(|| self.default_place()));
        self.lay();
        self.placed.set(true);
        self.tool.show();
        let activated = self.tool.activate_on_show();
        if activated {
            self.tool.activate();
        }
        if let Some(f) = self.on_shown.borrow().as_ref() {
            f();
        }
        log::note(&format!(
            "Mini window: shown always on top{}, {}.",
            if activated { " and activated" } else { " without the keyboard (reopened at start)" },
            window_report::describe(self.tool.handle())
        ));
    }

}

fn px(css: i32, scale: f32) -> i32 {
    (css as f32 * scale).round() as i32
}

/// A kept place: the bar's middle and top ("x,y,0,0"), or the corner of the list it was before (its height kept then).
fn kept_place(kept: &str, scale: impl Fn(Point) -> f32) -> Option<Point> {
    let n: Vec<i32> = kept.split(',').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
    let [x, y, _, h] = n[..] else { return None };
    let at = Point::new(x, y);
    Some(if h > 0 { Point::new(x + px(LIST_WIDTH / 2, scale(at)), y) } else { at })
}

impl WebTool for MiniWindow {
    fn tool(&self) -> &WebToolWindow {
        &self.tool
    }
    fn type_name(&self) -> &'static str {
        "MiniWindow"
    }
    fn page_file(&self) -> &'static str {
        "mini.html"
    }
    fn starts_top_most(&self) -> bool {
        true
    }
    fn rounded(&self) -> bool {
        false
    }
    fn shadow(&self) -> bool {
        false
    }
    fn see_through(&self) -> bool {
        true
    }
    fn backdrop(&self) -> Color {
        Color::BLACK
    }
    fn keep_browser(&self) -> Duration {
        Duration::from_secs(60)
    }

    fn on_visible_changed(&self) {
        self.tool.visible_changed_base();
        if self.tool.visible() {
            self.timer.start();
        } else {
            self.timer.stop();
        }
    }

    fn on_page_ready(&self) {
        *self.sent.borrow_mut() = None; // a new page: it has nothing yet
        if self.tool.visible() || self.showing.get() {
            self.push();
        }
    }

    /// The page has drawn: shown now, where it was left (or at the bottom right of the main screen), at the size it needs.
    fn on_page_size(&self, css: Size, _pill: bool) {
        let other = self.page.replace(css) != css;
        if other && self.placed.get() {
            self.lay();
        }
        self.place_and_show();
    }

    fn on_page_shape(&self, x: f32, w: f32) {
        self.shape.set((x, w));
        self.cut();
    }

    /// Moved to a screen with another scale: the same page size there, round the same place.
    fn on_dpi_changed(&self, _new_dpi: u32, suggested: Rect) {
        self.tool.set_bounds(suggested);
        if self.placed.get() {
            self.at.set(Point::new(suggested.x + suggested.width / 2, suggested.y + px(ROOM, self.tool.scale_now())));
            self.tool.set_size(scaled(self.page.get(), self.tool.scale_now()));
            self.cut();
        }
    }

    /// Carried, it stops at the screen's edges as it would stand there put down: it never jumps back afterwards.
    fn on_moving(&self, to: Rect) -> Rect {
        let mouse = win_form::cursor_position();
        // (From the mouse, not from `to`, which goes on from wherever it was last held back.)
        let grip = self.grip.get().unwrap_or_else(|| {
            let grip = (mouse.x - to.x, mouse.y - to.y);
            self.grip.set(Some(grip));
            grip
        });
        let to = Rect::new(mouse.x - grip.0, mouse.y - grip.1, to.width, to.height);
        let bar = self.bar_at(to);
        let at = self.kept_on(bar);
        Rect::new(to.x + at.x - bar.x, to.y + at.y - bar.y, to.width, to.height)
    }

    /// Put down: the window is laid round the bar where it now stands (an open bar near an edge stands beside its middle),
    /// its middle on a screen and all its height.
    fn on_dragged(&self) {
        self.grip.set(None);
        let b = self.tool.bounds();
        let scale = self.tool.scale_now();
        let was = b.x + b.width / 2;
        self.at.set(self.kept_on(self.bar_at(b)));
        let by = (self.at.get().x - was) as f32 / scale;
        let (x, w) = self.shape.get();
        self.shape.set((x - by, w));
        self.lay();
        self.tool.page_moved(by);
        self.save_bounds();
        prefs::save();
    }

    fn on_act(&self, act: PageAct) {
        match act {
            PageAct::Mini(MiniAct::Hide) => {
                self.dismiss();
                return;
            }
            PageAct::Mini(MiniAct::Open) => {
                (self.open_app)();
                return;
            }
            PageAct::Mini(MiniAct::Show { id }) => {
                if let Ok(id) = Guid::parse_str(&id) {
                    rt::post(move || App::with(|app| app.show_client(id)));
                }
            }
            PageAct::Mini(MiniAct::Close { id }) => {
                if let Ok(id) = Guid::parse_str(&id) {
                    rt::post(move || App::with(|app| app.close_client(id)));
                }
            }
            PageAct::Mini(MiniAct::CloseAll { remember }) => {
                rt::post(move || {
                    App::with(|app| {
                        if remember {
                            let _ = app.skip_confirm("closeAll"); // a known key: never refused
                        }
                        app.close_all_clients();
                    })
                });
            }
            _ => {}
        }
        // PORT: the C# pushed right after the (synchronous) call; here the App's answer arrives in its turn after the
        // posted call above, as the push's own request is queued behind it on the core's thread.
        self.push();
    }

    fn on_browser_failed(&self) {
        let shown = self.visible();
        self.leaving.set(false);
        self.goes.stop();
        self.tool.browser_failed_base(self.type_name());
        if shown {
            log::note("Mini window: opened again after its page crashed.");
            if let Some(me) = MiniWindow::current() {
                me.open(false);
            }
        }
    }

    fn on_form_closing(&self, reason: win_form::CloseReason) -> bool {
        // Alt+F4 hides, like Esc; the app's own exit disposes it.
        if reason == win_form::CloseReason::UserClosing {
            self.dismiss();
            return true;
        }
        self.save_bounds();
        prefs::save();
        false
    }

    fn on_disposing(&self) {
        // Closed for the exit (not dismissed): its place is kept, and it comes back next start if it was open.
        self.save_bounds();
        self.timer.dispose();
        self.goes.dispose();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_place_is_the_bars_middle_or_the_old_lists_corner() {
        let at = |s: &str| kept_place(s, |_| 1.5).map(|p| (p.x, p.y));
        assert_eq!(at("800,40,0,0"), Some((800, 40)));
        assert_eq!(at("-1200,40,0,0"), Some((-1200, 40)));
        assert_eq!(at("1000,200,300,360"), Some((1225, 200)));
        for broken in ["", "1,2,3", "a,b,0,0", "1,2,3,4,5"] {
            assert_eq!(at(broken), None, "{broken}");
        }
    }
}
