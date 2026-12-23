// Bloxkeep's uninstaller window and the "Updating Bloxkeep" window, drawn here in Bloxkeep.exe (the work under them:
// core/uninstall.rs). They were BloxkeepUninstall.exe's (Installer/Setup/Setup.cs, a .NET program the antivirus
// programs took for a stealer). The same artwork is embedded in both apps so the temporary uninstaller
// still draws when the original install directory has already gone.
//
//   --shot <png> --page <uninstall|delete|removing|removed|failed|updating|updateSlow> [--lang en|vi]
//       draws a page off screen, saves it as a picture and quits (as the old window's --shot did).
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicI32, AtomicIsize, Ordering},
    },
    time::Duration,
};

use futures::StreamExt;
use gpui_kit::{prelude::*, *};

use crate::core::{
    program,
    uninstall::{self as un, UpdateWatch, Watched, s},
};

const BG: u32 = 0x22133f;

const FIELD: u32 = 0x5b3d70;
const FIELD_HOVER: u32 = 0x73508a;
const LINE: u32 = 0x9474a8;
const TEXT: u32 = 0xfff4ee;
const MUTED: u32 = 0xe9d2dc;
const ACCENT: u32 = 0xffa054;
const ACCENT_HOVER: u32 = 0xffba80;
const INK: u32 = 0x341404;
const DANGER: u32 = 0xe5484d;
const DANGER_HOVER: u32 = 0xf25c61;
const DANGER_TEXT: u32 = 0xffb4b6;
const OK: u32 = 0x34d399;
const WHITE: u32 = 0xffffff;

const W: f32 = 700.;
/// The "Updating" window has no buttons: its card, with room under it as at its sides.
const UPDATING_H: f32 = 290.;
const FONT: &str = "Segoe UI";
/// Segoe UI 9.75 pt, as the old window's text, and the line it took.
const T: f32 = 14.;
const LH: f32 = 20.;

fn col(hex: u32) -> Hsla {
    let hex = if DAY.load(Ordering::Relaxed) {
        match hex {
            BG => 0xf9e8f0, TEXT => 0x2b1538, MUTED => 0x563a63, FIELD => 0xe4cce1, FIELD_HOVER => 0xd6b6d3,
            LINE => 0xa988ac, ACCENT => 0x7a3b9e, ACCENT_HOVER => 0x622d81, INK => WHITE,
            DANGER_TEXT => 0xa01935, OK => 0x00865d, _ => hex,
        }
    } else { hex };
    rgb(hex).into()
}

static DAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn backdrop(day: bool) -> Option<Arc<RenderImage>> {
    thread_local! {
        static ART: RefCell<[Option<Arc<RenderImage>>;2]> = const { RefCell::new([None,None]) };
    }
    ART.with(|images| {
        let mut images = images.borrow_mut();
        let slot = &mut images[day as usize];
        if slot.is_none() {
            let data: &[u8] = if day { include_bytes!("../../Installer/Setup/dawn.jpg") } else { include_bytes!("../../Installer/Setup/night.jpg") };
            let mut raw = image::load_from_memory(data).ok()?.into_rgba8();
            for pixel in raw.pixels_mut() { pixel.0.swap(0, 2); }
            *slot = Some(Arc::new(RenderImage::new(vec![image::Frame::new(raw)])));
        }
        slot.clone()
    })
}

fn animations() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| {
            let mut on=1i32;
            // SAFETY: Windows writes a BOOL to the supplied pointer.
            unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut i32 as _, 0); }
            on != 0
        })
    }
    #[cfg(not(windows))]
    { true }
}

/// What the process ends with (the old window's Result: 0 once removed or closed after, 1 cancelled).
static RESULT: AtomicI32 = AtomicI32::new(1);
/// The window, for a second start to bring forward.
static HWND: AtomicIsize = AtomicIsize::new(0);

/// `Bloxkeep.exe --uninstall …` or `--updating …`: the whole run; what the process ends with.
pub fn run(args: &[String]) -> i32 {
    DAY.store(un::has(args, "--light"), Ordering::Relaxed);
    un::set_vi(un::pick_vietnamese(un::arg(args, "--lang").as_deref()));
    let shot = un::arg(args, "--shot").map(PathBuf::from);
    let page = un::arg(args, "--page");
    let silent = un::has(args, "--silent");
    if args.get(1).map(String::as_str) == Some(un::UPDATING_ARG) {
        let watch = UpdateWatch::from_args(args);
        // The update installed in the background: the watch, no window.
        if watch.quiet && shot.is_none() {
            watch.run(|| {}, |_| {});
            return 0;
        }
        return window(Mode::Updating(Arc::new(watch)), shot, page);
    }

    let root = un::arg(args, "--root");
    if root.is_none() && shot.is_none() {
        // Installed apps runs it inside the program folder, which is about to be deleted: carry on from a copy.
        let here = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
        let Some(root) = here.as_deref().and_then(un::root_of).or_else(un::existing_install) else {
            if !silent {
                un::message(&s("Bloxkeep isn't installed on this PC.", "Máy này chưa cài Bloxkeep."));
            }
            return 3;
        };
        return match un::relaunch_from_temp(&root, args) {
            Ok(()) => 0,
            Err(e) => {
                if !silent {
                    un::message(&format!("{} ({e})", s("Bloxkeep's uninstaller couldn't start.", "Không mở được trình gỡ cài đặt Bloxkeep.")));
                }
                5
            }
        };
    }
    let root = PathBuf::from(root.unwrap_or_else(|| r"D:\Bloxkeep".to_string()));
    if shot.is_some() {
        return window(Mode::Uninstall(root), shot, page);
    }

    // Started twice (a double double-click): the second one brings the first window to the front. (The installer's
    // own names, so an installer and an uninstaller never run at once either.)
    let (single, first) = program::create_mutex(r"Local\Bloxkeep.Setup");
    let activate = program::guarded(|| program::create_event(r"Local\Bloxkeep.Setup.Activate", false));
    if !first {
        if let Some(a) = &activate {
            // SAFETY: plain call.
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX) };
            a.set();
        }
        un::remove_temp_copy();
        return 1;
    }
    let code = if silent {
        let told = un::counts_online();
        let (age, app) = (un::install_age(), un::installed_version(&root));
        let code = un::uninstall(&root, un::has(args, "--delete-data")).unwrap_or(-1);
        if code == 0 && told {
            un::say_removed(None, age.as_deref(), app.as_deref());
        }
        code
    } else {
        if let Some(a) = activate {
            let _ = crate::threads::own("setup-activate", move || {
                loop {
                    let (got, _) = a.wait(u32::MAX);
                    if got {
                        bring_up();
                    }
                }
            });
        }
        window(Mode::Uninstall(root), None, None)
    };
    drop(single);
    un::remove_temp_copy();
    code
}

fn bring_up() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow};
    let h = HWND.load(Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND;
    if h.is_null() {
        return;
    }
    // SAFETY: our own window.
    unsafe {
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
    }
}

enum Mode {
    Uninstall(PathBuf),
    Updating(Arc<UpdateWatch>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Uninstall,
    Removing,
    Removed,
    Failed,
    Updating,
    UpdateSlow,
}

fn title(updating: bool) -> String {
    if updating { "Bloxkeep".to_string() } else { s("Uninstall Bloxkeep", "Gỡ cài đặt Bloxkeep") }
}

fn window(mode: Mode, shot: Option<PathBuf>, page: Option<String>) -> i32 {
    let updating = matches!(mode, Mode::Updating(_));
    let first = match (page.as_deref(), updating) {
        (Some("updateSlow"), true) => Page::UpdateSlow,
        (_, true) => Page::Updating,
        (Some("removing"), _) => Page::Removing,
        (Some("removed"), _) => Page::Removed,
        (Some("failed"), _) => Page::Failed,
        _ => Page::Uninstall,
    };
    let delete = page.as_deref() == Some("delete");
    gpui_kit::application().run(move |cx| {
        let h = match first {
            Page::Updating => UPDATING_H,
            Page::UpdateSlow => 370.,
            _ => 450.,
        };
        let shooting = shot.is_some();
        // (A shot's window is made hidden in the usual place, then moved off screen and shown there: GPUI gives a window
        // asked for off screen its default size instead, 1540 × 1080 on a 1080p screen.)
        let bounds = Bounds::centered(None, size(px(W), px(h)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions { title: Some(title(updating).into()), appears_transparent: false, ..Default::default() }),
            focus: !shooting,
            show: !shooting,
            is_resizable: false,
            is_minimizable: false,
            ..Default::default()
        };
        let made = cx.open_window_sync(options, |window, cx| cx.new(|cx| Setup::new(mode, first, delete, shot, window, cx)));
        if made.is_err() {
            cx.quit();
            return;
        }
        cx.on_window_closed(|cx, _| cx.quit()).detach();
    });
    RESULT.load(Ordering::Relaxed)
}

/// What the watch says back to the window.
enum Said {
    Progress(u8),
    Slow,
    Done(Watched),
}

struct Setup {
    page: Page,
    root: PathBuf,
    watch: Option<Arc<UpdateWatch>>,
    progress: u8,
    displayed: f32,
    last_frame: std::time::Instant,
    delete_data: bool,
    /// Whether this PC counts online (read before uninstalling); whether the removal was told already.
    counts_online: bool,
    removal_told: bool,
    /// "broken" once "It didn't work" was picked, so the Close button still counts it.
    why: Option<String>,
    second_reasons: bool,
    removed_age: Option<String>,
    removed_app: Option<String>,
    log: Option<String>,
    log_sent: bool,
    error: Option<String>,
    /// Whether the failed page's setup log can say why.
    log_helps: bool,
    shooting: bool,
    leaving: bool,
    focus: FocusHandle,
}

impl Setup {
    fn new(mode: Mode, page: Page, delete: bool, shot: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (root, watch) = match mode {
            Mode::Uninstall(root) => (root, None),
            Mode::Updating(w) => (PathBuf::new(), Some(w)),
        };
        let shooting = shot.is_some();
        if let Some(h) = crate::hwnd_of(window) {
            HWND.store(h, Ordering::Relaxed);
            dark_title_bar(h);
            if shooting {
                // (Hidden, GPUI hasn't sized it yet: it does that as it shows it. Sized here, frame and all, off screen.)
                use windows_sys::Win32::{
                    Foundation::RECT,
                    UI::WindowsAndMessaging::{GetClientRect, GetWindowRect, SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, SetWindowPos},
                };
                let k = window.scale_factor();
                let tall = match page {
                    Page::Updating => UPDATING_H,
                    Page::UpdateSlow => 370.,
                    _ => 450.,
                };
                // SAFETY: our own window.
                unsafe {
                    let (mut outer, mut inner): (RECT, RECT) = (std::mem::zeroed(), std::mem::zeroed());
                    GetWindowRect(h as _, &mut outer);
                    GetClientRect(h as _, &mut inner);
                    let fw = (outer.right - outer.left) - (inner.right - inner.left);
                    let fh = (outer.bottom - outer.top) - (inner.bottom - inner.top);
                    let (cw, ch) = ((W * k).round() as i32, (tall * k).round() as i32);
                    SetWindowPos(h as _, std::ptr::null_mut(), -20000, -20000, cw + fw, ch + fh, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                }
            }
        }
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| this.update(cx, |this, cx| this.may_close(window, cx)).unwrap_or(true));
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut me = Setup {
            page,
            root,
            watch,
            progress: if shooting { 62 } else { 0 },
            displayed: if shooting { 62. } else { 0. },
            last_frame: std::time::Instant::now(),
            delete_data: delete,
            counts_online: false,
            removal_told: false,
            why: None,
            second_reasons: false,
            removed_age: None,
            removed_app: None,
            log: None,
            log_sent: false,
            error: None,
            log_helps: true,
            shooting,
            leaving: false,
            focus,
        };
        if shooting && page == Page::Failed {
            me.error = Some(failed_text(1));
        }
        if page == Page::Updating && !shooting {
            me.watch_for_new_version(window, cx);
        }
        if let Some(out) = shot {
            cx.spawn_in(window, async move |_, cx| {
                cx.background_executor().timer(Duration::from_millis(900)).await;
                let _ = cx.update(|window, cx| {
                    if let Some(h) = crate::hwnd_of(window) {
                        save_shot(h, &out);
                    }
                    RESULT.store(0, Ordering::Relaxed);
                    cx.quit();
                });
            })
            .detach();
        }
        me
    }

    /// The window's close button: not while Velopack is busy (a half-done removal); once removed, the log goes first.
    fn may_close(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.page {
            Page::Removing => false,
            Page::Removed if !self.leaving => {
                let why = self.why.clone();
                self.leave(why, false, cx);
                false
            }
            _ => true,
        }
    }

    /// Leaves the "removed" page: the error log sent (with the reason) and, when `tell`, the removal counted; the
    /// window goes at once and the process when those are done.
    fn leave(&mut self, why: Option<String>, tell: bool, cx: &mut Context<Self>) {
        if self.leaving {
            return;
        }
        self.leaving = true;
        RESULT.store(0, Ordering::Relaxed);
        hide_window();
        let log = if self.log_sent || self.shooting { None } else { self.log.take() };
        self.log_sent = true;
        let tell = tell && self.counts_online && !self.removal_told && !self.shooting;
        self.removal_told |= tell;
        let (age, app) = (self.removed_age.clone(), self.removed_app.clone());
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .spawn(async move {
                    if let Some(log) = log {
                        un::send_log(why.as_deref(), app.as_deref(), &log);
                    }
                    if tell {
                        un::say_removed(why.as_deref(), age.as_deref(), app.as_deref());
                    }
                })
                .await;
            let _ = cx.update(|cx| cx.quit());
        })
        .detach();
    }

    fn remove(&mut self, cx: &mut Context<Self>) {
        let delete = self.delete_data;
        self.counts_online = un::counts_online();
        self.removed_age = un::install_age();
        self.removed_app = un::installed_version(&self.root);
        self.log = if self.shooting { None } else { un::read_log() };
        self.page = Page::Removing;
        cx.notify();
        let root = self.root.clone();
        cx.spawn(async move |this, cx| {
            let done = cx.background_executor().spawn(async move { un::uninstall(&root, delete) }).await;
            let _ = this.update(cx, |this, cx| {
                match done {
                    Ok(0) => this.page = Page::Removed,
                    Ok(code) => {
                        this.error = Some(failed_text(code));
                        this.page = Page::Failed;
                    }
                    Err(e) => {
                        this.error = Some(e.to_string());
                        this.log_helps = false;
                        this.page = Page::Failed;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Closes the "Updating" window once the new version is up, or when the old run didn't quit after all (the app
    /// says why). When it isn't up after a minute, says so while the watch starts it again.
    fn watch_for_new_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(watch) = self.watch.clone() else { return };
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Said>();
        let _ = crate::threads::own("update-watch", move || {
            let slow = tx.clone();
            let progress = tx.clone();
            let result = watch.run(move || {
                let _ = slow.unbounded_send(Said::Slow);
            }, move |pct| { let _ = progress.unbounded_send(Said::Progress(pct)); });
            let _ = tx.unbounded_send(Said::Done(result));
        });
        cx.spawn_in(window, async move |this, cx| {
            while let Some(said) = rx.next().await {
                let _ = this.update_in(cx, |this, window, cx| match said {
                    Said::Progress(pct) => {
                        if this.displayed >= this.progress as f32 {
                            this.last_frame = std::time::Instant::now();
                        }
                        this.progress = this.progress.max(pct);
                        cx.notify();
                    }
                    Said::Slow => {
                        this.page = Page::UpdateSlow;
                        window.resize(size(px(W), px(370.)));
                        cx.notify();
                    }
                    Said::Done(result) => {
                        if result != Watched::NotBack {
                            RESULT.store(0, Ordering::Relaxed);
                            window.remove_window();
                        }
                    }
                });
            }
        })
        .detach();
    }

    fn version_line(&self) -> String {
        format!("{}{}", s("Version ", "Phiên bản "), un::own_version())
    }
}

/// A folder as the text shows it: kept whole after its drive's colon (the line breaker otherwise ends a line at
/// "C:" and starts the next with "\Users…"; a word joiner, drawn as nothing, holds them together).
fn path_text(path: &Path) -> String {
    path.display().to_string().replacen(":\\", ":\u{2060}\\", 1)
}

fn failed_text(code: i32) -> String {
    let t = s("Uninstalling stopped with code {0}. The setup log below says why.", "Gỡ cài đặt dừng lại với mã {0}. Nhật ký cài đặt bên dưới ghi lý do.");
    t.replace("{0}", &code.to_string())
}

fn hide_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};
    let h = HWND.load(Ordering::Relaxed);
    if h != 0 {
        // SAFETY: our own window.
        unsafe { ShowWindow(h as windows_sys::Win32::Foundation::HWND, SW_HIDE) };
    }
}

/// A dark title bar to go with the window (Windows 10 2004+ and 11; ignored elsewhere).
fn dark_title_bar(h: isize) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    let on: i32 = (!DAY.load(Ordering::Relaxed)) as i32;
    let hwnd = h as windows_sys::Win32::Foundation::HWND;
    // SAFETY: our own window; a 4-byte BOOL.
    unsafe {
        let tint: u32 = if on != 0 { 0x4f2037 } else { 0xcfa4b2 };
        DwmSetWindowAttribute(hwnd, 35, &tint as *const u32 as _, 4);
        if DwmSetWindowAttribute(hwnd, 20, &on as *const i32 as _, 4) != 0 {
            DwmSetWindowAttribute(hwnd, 19, &on as *const i32 as _, 4);
        }
    }
}

fn open_in_notepad(path: PathBuf) {
    let _ = std::process::Command::new("notepad.exe").arg(path).spawn();
}

// ---- drawing --------------------------------------------------------------------------------------------------------

/// Text at a place on the page, as the old window's labels.
fn para(text: impl Into<SharedString>, x: f32, y: f32, w: f32, color: u32) -> Div {
    div().absolute().left(px(x)).top(px(y)).w(px(w)).text_size(px(T)).line_height(px(LH)).text_color(col(color)).child(text.into())
}

/// The same text in a column, under what came before.
fn line(text: impl Into<SharedString>, color: u32) -> Div {
    div().w_full().text_size(px(T)).line_height(px(LH)).text_color(col(color)).child(text.into())
}

/// A link: the accent, or muted for the language switch; underlined under the pointer.
fn link(id: &'static str, text: impl Into<SharedString>, color: u32, over: u32) -> Stateful<Div> {
    div().id(id).text_size(px(T)).line_height(px(LH)).text_color(col(color)).cursor_pointer().hover(move |s| s.underline().text_color(col(over))).child(text.into())
}

/// A footer button: the accent, the danger red or the field colour.
fn button(id: &'static str, text: String, fill: u32, over: u32, ink: u32) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(43.))
        .min_w(px(120.))
        .px(px(18.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(12.))
        .bg(col(fill))
        .hover(move |s| s.bg(col(over)))
        .cursor_pointer()
        .text_size(px(T))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(col(ink))
        .child(text)
}

thread_local! {
    static PICTURES: RefCell<HashMap<(String, u32), Arc<RenderImage>>> = RefCell::new(HashMap::new());
}

/// An SVG drawn at the exact pixels it takes, `side` logical px across (kept per size).
fn picture(svg: String, side: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let scale = window.scale_factor();
            let dots = (side * scale).round().clamp(1., 1024.) as u32;
            let key = (svg.clone(), dots);
            let pic = PICTURES.with(|p| p.borrow().get(&key).cloned()).or_else(|| {
                let made = Arc::new(draw_svg(svg.as_bytes(), dots)?);
                PICTURES.with(|p| p.borrow_mut().insert(key, made.clone()));
                Some(made)
            });
            let Some(pic) = pic else { return };
            let snap = |v: f32| (v * scale).round() / scale;
            let shown = dots as f32 / scale;
            let at = Bounds::new(point(px(snap(f32::from(bounds.origin.x))), px(snap(f32::from(bounds.origin.y)))), size(px(shown), px(shown)));
            let _ = window.paint_image(at, at, Corners::all(px(0.)), pic, 0, false);
        },
    )
    .size(px(side))
    .flex_none()
}

fn draw_svg(svg: &[u8], dots: u32) -> Option<RenderImage> {
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(dots, dots)?;
    let s = dots as f32 / tree.size().width();
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(s, s), &mut pixmap.as_mut());
    let mut px = pixmap.take();
    for p in px.chunks_exact_mut(4) {
        p.swap(0, 2);
        let a = p[3];
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
            }
        }
    }
    let buffer = image::RgbaImage::from_raw(dots, dots, px)?;
    Some(RenderImage::new(vec![image::Frame::new(buffer)]))
}

/// A round "done" tick or "problem" mark, as the old window drew them (44 units across).
fn mark_svg(ok: bool) -> String {
    // (Darker by day, as the installer's.)
    let c = if !ok { DANGER } else if DAY.load(Ordering::Relaxed) { 0x00865d } else { OK };
    let inside = if ok {
        r#"<polyline points="13.2,22.88 19.36,28.6 30.8,16.28" fill="none"/>"#.to_string()
    } else {
        r#"<line x1="21.56" y1="13.2" x2="21.56" y2="24.2"/><line x1="21.56" y1="30.36" x2="21.56" y2="30.8"/>"#.to_string()
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 44 44"><circle cx="21.5" cy="21.5" r="20.5" fill="#{c:06x}" fill-opacity="0.157"/><g stroke="#{c:06x}" stroke-width="3.08" stroke-linecap="round" stroke-linejoin="round" fill="none"><circle cx="21.56" cy="21.56" r="18.92"/>{inside}</g></svg>"##
    )
}

/// The progress bar's moving stripe while the length is unknown: 30 % of the bar crossing it, then a pause.
fn bar(x: f32, y: f32, w: f32) -> impl IntoElement {
    let stripe = w * 0.3;
    div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(8.)).rounded(px(4.)).bg(col(FIELD)).overflow_hidden().child(
        div().absolute().top_0().h(px(8.)).w(px(stripe)).rounded(px(4.)).bg(col(ACCENT)).with_animation(
            "stripe",
            Animation::new(Duration::from_millis(2333)).repeat(),
            move |d, t| d.left(px(if animations() { (w + stripe) * (t * 1.4) - stripe } else { (w - stripe) * 0.5 })),
        ),
    )
}

#[derive(Clone, Copy)]
enum Icon {
    Logo,
    Ok,
    Problem,
}

impl Render for Setup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let day = DAY.load(Ordering::Relaxed);
        let panel = div().absolute().left(px(36.)).right(px(36.)).top(px(126.)).bottom(px(if self.page == Page::Updating { 30. } else { 6. }))
            .rounded(px(22.)).border_1().border_color(hsla(0.,0.,1.,if day {0.65} else {0.22}))
            .bg(if day { Hsla::from(rgba(0xfff8fbd6)) } else { Hsla::from(rgba(0x221130cc)) });
        let mut body = div().relative().w(px(W)).flex_1().child(panel);
        let mut buttons: Vec<AnyElement> = Vec::new();
        let page = self.page;
        let root = path_text(&self.root);
        let data_dir = path_text(&un::data_dir());
        match page {
            Page::Uninstall => {
                body = self.header(body, Icon::Logo, s("Uninstall Bloxkeep", "Gỡ cài đặt Bloxkeep"), self.version_line(), true, window, cx);
                let what = s(
                    "Removes the app and shortcuts from this PC.\n{0}",
                    "Gỡ ứng dụng và lối tắt trên máy này.\n{0}",
                )
                .replace("{0}", &root);
                let mut column = div().absolute().left(px(58.)).top(px(148.)).w(px(W - 116.)).flex().flex_col().child(line(what, TEXT));
                let delete = self.delete_data;
                if un::data_dir().is_dir() || self.shooting {
                    let detail = if delete {
                        s(
                            "Permanently deletes saved accounts, settings and logs in {0}. This cannot be undone. Backups elsewhere are kept.",
                            "Xóa vĩnh viễn tài khoản đã lưu, cài đặt và nhật ký trong {0}. Không thể hoàn tác. Bản sao lưu ở nơi khác vẫn còn.",
                        )
                    } else {
                        s("Kept in {0}, so installing Bloxkeep again picks up where you left off.", "Được giữ trong {0}, cài lại Bloxkeep là dùng tiếp như cũ.")
                    }
                    .replace("{0}", &data_dir);
                    column = column
                        .child(self.check(s("Also delete my accounts and settings", "Xóa luôn tài khoản và cài đặt"), delete, cx))
                        .child(div().mt(px(4.)).pr(px(12.)).child(line(detail, if delete { DANGER_TEXT } else { MUTED })));
                } else {
                    column = column.child(div().mt(px(14.)).child(line(s("No accounts are saved on this PC.", "Máy này không có tài khoản nào được lưu."), MUTED)));
                }
                body = body.child(column);
                if un::app_running() && !self.shooting {
                    body = body.child(para(s("Bloxkeep is running; it will be closed.", "Bloxkeep đang chạy; nó sẽ được đóng lại."), 58., 329., W - 116., MUTED));
                }
                let (fill, over, ink, text) = if delete {
                    (DANGER, DANGER_HOVER, WHITE, s("Uninstall and delete", "Gỡ và xóa dữ liệu"))
                } else {
                    (ACCENT, ACCENT_HOVER, INK, s("Uninstall", "Gỡ cài đặt"))
                };
                buttons.push(button("go", text, fill, over, ink).on_click(cx.listener(|this, _, _, cx| this.remove(cx))).into_any_element());
                buttons.push(button("cancel", s("Cancel", "Hủy"), FIELD, FIELD_HOVER, TEXT).on_click(|_, window, _| window.remove_window()).into_any_element());
            }
            Page::Removing => {
                body = self.header(body, Icon::Logo, s("Removing Bloxkeep", "Đang gỡ Bloxkeep"), root.clone(), false, window, cx);
                let status = if self.delete_data {
                    s("Removing the program and your data…", "Đang gỡ chương trình và xóa dữ liệu…")
                } else {
                    s("Removing the program…", "Đang gỡ chương trình…")
                };
                body = body.child(para(status, 58., 180., W - 116., TEXT)).child(bar(58., 222., W - 116.));
            }
            Page::Removed => {
                body = self.header(body, Icon::Ok, s("Bloxkeep was removed", "Đã gỡ Bloxkeep"), root.clone(), true, window, cx);
                let said = if un::has_data() || (self.shooting && !self.delete_data) {
                    s(
                        "Your accounts and settings are still in {0}, so installing Bloxkeep again picks up where you left off.",
                        "Tài khoản và cài đặt vẫn còn trong {0}, cài lại Bloxkeep là dùng tiếp như cũ.",
                    )
                    .replace("{0}", &data_dir)
                } else if self.delete_data {
                    s("Your accounts and settings were deleted too.", "Tài khoản và cài đặt cũng đã được xóa.")
                } else {
                    s("Thanks for using Bloxkeep.", "Cảm ơn bạn đã dùng Bloxkeep.")
                };
                body = body.child(para(said, 58., 148., W - 116., TEXT));
                // The error log (names taken out) goes with the window closing, with the reason picked; said here, not asked.
                if self.log.is_some() || self.shooting {
                    body = body.child(para(
                        s("Bloxkeep's error log (no account names) is sent to help fix what went wrong.", "Nhật ký lỗi của Bloxkeep (đã bỏ tên tài khoản) được gửi đi để sửa lỗi."),
                        58.,
                        312.,
                        W - 116.,
                        MUTED,
                    ));
                }
                // Why, if they like (only asked of someone who counts online): one click, then the window closes.
                if self.counts_online || self.shooting {
                    body = body.child(self.reasons(cx));
                }
                buttons.push(
                    button("close", s("Close", "Đóng"), ACCENT, ACCENT_HOVER, INK)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let why = this.why.clone();
                            this.leave(why, true, cx)
                        }))
                        .into_any_element(),
                );
            }
            Page::Failed => {
                body = self.header(body, Icon::Problem, s("Bloxkeep wasn't removed", "Chưa gỡ được Bloxkeep"), root.clone(), true, window, cx);
                let mut column = div().absolute().left(px(58.)).top(px(148.)).w(px(W - 116.)).flex().flex_col().child(line(self.error.clone().unwrap_or_default(), TEXT));
                if self.log_helps {
                    column = column
                        .child(div().mt(px(14.)).flex().child(link("setupLog", s("Open the setup log", "Mở nhật ký cài đặt"), ACCENT, ACCENT_HOVER).on_click(|_, _, _| open_in_notepad(un::velopack_log()))))
                        .child(div().mt(px(6.)).child(line(un::velopack_log().display().to_string(), MUTED)));
                }
                body = body.child(column);
                buttons.push(button("close", s("Close", "Đóng"), ACCENT, ACCENT_HOVER, INK).on_click(|_, window, _| window.remove_window()).into_any_element());
            }
            Page::Updating => {
                let to = s("To version {0}", "Lên phiên bản {0}").replace("{0}", self.watch.as_ref().map(|w| w.version()).unwrap_or(""));
                body = self.header(body, Icon::Logo, s("Updating Bloxkeep", "Đang cập nhật Bloxkeep"), to, false, window, cx);
                // Both the label and fill use a single continuous measurement. This is
                // feedback for an operation, independent of decorative motion settings.
                let now = std::time::Instant::now();
                self.displayed = un::display_progress(self.displayed, self.progress, now.duration_since(self.last_frame).as_secs_f32());
                self.last_frame = now;
                if self.displayed < self.progress as f32 {
                    window.request_animation_frame();
                }
                let progress = self.displayed.floor() as u8;
                let phase = match if progress == 100 { 100 } else { self.progress.min(99) } {
                    0 => s("Closing Bloxkeep…", "Đang đóng Bloxkeep…"),
                    1..=88 => s("Installing files…", "Đang cài các tệp…"),
                    89..=93 => s("Applying the update…", "Đang áp dụng bản cập nhật…"),
                    94..=99 => s("Opening Bloxkeep…", "Đang mở lại Bloxkeep…"),
                    _ => s("Update complete", "Cập nhật xong"),
                };
                body = body
                    .child(div().absolute().left(px(58.)).right(px(58.)).top(px(147.)).flex().justify_between()
                        .font_weight(FontWeight::SEMIBOLD).child(phase).child(format!("{progress}%")))
                    .child(div().absolute().left(px(58.)).right(px(58.)).top(px(184.)).h(px(8.)).rounded_full().bg(col(FIELD))
                        .child(div().h_full().rounded_full().bg(col(ACCENT))
                            .w(relative(self.displayed / 100.))))
                    .child(para(s("Bloxkeep reopens automatically. Your Roblox windows stay open.",
                        "Bloxkeep sẽ tự mở lại. Các cửa sổ Roblox vẫn chạy bình thường."),58.,211.,W-116.,MUTED));
            }
            Page::UpdateSlow => {
                let version = s("Version {0}", "Phiên bản {0}").replace("{0}", self.watch.as_ref().map(|w| w.version()).unwrap_or(""));
                body = self.header(body, Icon::Problem, s("Bloxkeep hasn't opened again yet", "Bloxkeep chưa mở lại"), version, false, window, cx);
                let text = s(
                    "It's taking longer than usual, so it's being started again. If it still doesn't open, start it from the Start menu or the Desktop shortcut; your accounts are safe.",
                    "Lâu hơn bình thường nên Bloxkeep đang được mở lại. Nếu vẫn chưa mở, hãy mở từ Start menu hoặc shortcut trên Desktop; tài khoản của bạn vẫn an toàn.",
                );
                body = body.child(
                    div()
                        .absolute()
                        .left(px(58.))
                        .top(px(146.))
                        .w(px(W - 116.))
                        .flex()
                        .flex_col()
                        .child(line(text, TEXT))
                        .child(div().mt(px(12.)).flex().child(link("updateLog", s("Open the update log", "Mở nhật ký cập nhật"), ACCENT, ACCENT_HOVER).on_click(|_, _, _| open_in_notepad(un::update_log())))),
                );
                buttons.push(button("close", s("Close", "Đóng"), ACCENT, ACCENT_HOVER, INK).on_click(|_, window, _| window.remove_window()).into_any_element());
            }
        }
        buttons.reverse();
        let footer = (page != Page::Updating).then(|| {
            div().h(px(79.)).w_full().flex_none().flex().items_center().justify_end().gap(px(12.)).pr(px(36.)).children(buttons)
        });
        div()
            .track_focus(&self.focus)
            .key_context("Setup")
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.key(&e.keystroke.key, window, cx)))
            .size_full()
            .flex()
            .flex_col()
            .relative().bg(col(BG)).overflow_hidden()
            .children(backdrop(day).map(|pic| {
                div().absolute().inset_0().child(img(pic).size_full().object_fit(ObjectFit::Cover))
                    .with_animation(("mountains", day as usize), Animation::new(Duration::from_millis(310)),
                        |d,t| if animations() { d.opacity(0.7+0.3*t) } else { d })
            }))
            .font_family(FONT)
            .text_size(px(T))
            .text_color(col(TEXT))
            .child(body.with_animation(("setup-step",page as usize), Animation::new(Duration::from_millis(240)),
                |d,t| if animations() { let u=(1.-t).powi(3); d.top(px(8.*u)).opacity(1.-u) } else { d }))
            .children(footer)
    }
}

impl Setup {
    /// Enter is the main button, Escape the cancel one (the old window's AcceptButton and CancelButton).
    fn key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        match (key, self.page) {
            ("enter", Page::Uninstall) => self.remove(cx),
            ("enter" | "escape", Page::Removed) => {
                let why = self.why.clone();
                self.leave(why, key == "enter", cx)
            }
            ("escape", Page::Uninstall) | ("enter" | "escape", Page::Failed | Page::UpdateSlow) => window.remove_window(),
            _ => {}
        }
    }

    /// The top of every page: an icon, the title and a line under it, and the language switch.
    #[allow(clippy::too_many_arguments)]
    fn header(&self, body: Div, icon: Icon, title_text: String, sub: String, language: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let pic: AnyElement = match icon {
            Icon::Logo => img(crate::crisp::logo(44., window)).size(px(44.)).into_any_element(),
            Icon::Ok => picture(mark_svg(true), 44.).into_any_element(),
            Icon::Problem => picture(mark_svg(false), 44.).into_any_element(),
        };
        let day = DAY.load(Ordering::Relaxed);
        let mut body = body
            .child(div().absolute().left(px(38.)).top(px(42.)).size(px(44.)).child(pic))
            .child(div().absolute().left(px(97.)).top(px(39.)).max_w(px(540.)).text_size(px(if title_text.chars().count()>27 {24.}else{29.})).line_height(px(37.)).font_weight(FontWeight::BOLD).text_color(col(TEXT)).child(title_text))
            .child(div().absolute().left(px(99.)).top(px(82.)).w(px(535.)).truncate().text_size(px(T)).line_height(px(LH)).text_color(col(TEXT)).child(sub))
            .child(div().id("setup-theme").absolute().top(px(18.)).right(px(36.)).size(px(35.)).rounded(px(10.))
                .flex().items_center().justify_center().cursor_pointer().bg(col(FIELD)).hover(|d|d.bg(col(FIELD_HOVER)))
                // (Segoe UI Symbol: in the window's own font the sun comes out as a coloured emoji.)
                .font_family("Segoe UI Symbol").text_size(px(20.)).text_color(col(TEXT)).child(if day {"☀"} else {"☾"})
                .on_click(cx.listener(move |_,_,window,cx| {
                    DAY.store(!day,Ordering::Relaxed);
                    if let Some(h)=crate::hwnd_of(window){dark_title_bar(h);}
                    cx.notify();
                })));
        if language {
            let updating = self.watch.is_some();
            body = body.child(
                div().absolute().top(px(18.)).right(px(79.)).child(
                    // (On a ground of its own: over the light scene's blossoms bare words could hardly be read.)
                    div().id("language").h(px(35.)).px(px(12.)).flex().items_center().rounded(px(10.)).cursor_pointer()
                        .bg(col(FIELD)).hover(|d| d.bg(col(FIELD_HOVER))).text_size(px(T)).text_color(col(TEXT))
                        .child(if un::vi() { "English" } else { "Tiếng Việt" }).on_click(cx.listener(
                    move |_, _, window, cx| {
                        un::set_vi(!un::vi());
                        window.set_window_title(&title(updating));
                        cx.notify();
                    },
                ))),
            );
        }
        body
    }

    /// Red only when explicitly selecting permanent deletion. The default keeps the vault.
    fn check(&self, text: String, on: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let knob = div().absolute().top(px(3.)).size(px(20.)).rounded_full().bg(col(WHITE))
            .with_spring("setup-switch", SpringAnimation::new(crate::kit::EASE).to(on), move |d,p| {
                let x=if animations(){p.0}else if on{1.}else{0.};
                d.left(px(3.+20.*x))
            });
        div().id("delete").w_full().mt(px(14.)).py(px(10.)).border_t_1().border_color(hsla(0.,0.,0.6,0.28))
            .flex().items_center().justify_between().gap(px(12.)).cursor_pointer()
            .child(div().min_w_0().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(col(if on{DANGER_TEXT}else{TEXT})).child(text))
            .child(div().w(px(46.)).h(px(26.)).relative().flex_none().rounded_full()
                .bg(if on {col(DANGER)}else{rgb(0x806c8f).into()}).child(knob))
            .on_click(cx.listener(|this, _, _, cx| {this.delete_data = !this.delete_data;cx.notify();}))
    }

    /// "Why did you remove it?" and a row of reasons under it: a click picks one.
    fn reasons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (ask, reasons): (String, Vec<(&'static str, String)>) = if self.second_reasons {
            (
                s("What didn't work?", "Phần nào không dùng được?"),
                vec![
                    ("signin", s("Couldn't sign in", "Không đăng nhập được")),
                    ("launch", s("Roblox didn't open or join", "Roblox không mở, không vào game")),
                    ("antivirus", s("Antivirus blocked or deleted it", "Bị diệt virus chặn hoặc xoá")),
                    ("broken", s("Something else", "Lỗi khác")),
                ],
            )
        } else {
            (
                s("Why did you remove it? (optional)", "Vì sao bạn gỡ Bloxkeep? (không bắt buộc)"),
                vec![
                    ("broken", s("It didn't work for me", "Không dùng được")),
                    ("unneeded", s("I don't need it any more", "Không cần nữa")),
                    ("hard", s("Too hard to use", "Khó dùng quá")),
                    ("other", s("Something else", "Lý do khác")),
                ],
            )
        };
        let second = self.second_reasons;
        let chips = reasons.into_iter().map(|(why, text)| {
            div()
                .id(SharedString::from(format!("why-{why}-{second}")))
                .h(px(32.))
                .px(px(14.))
                .flex()
                .items_center()
                .rounded(px(7.))
                .bg(col(FIELD))
                .hover(|s| s.bg(col(FIELD_HOVER)))
                .cursor_pointer()
                .text_size(px(12.3))
                .text_color(col(TEXT))
                .child(text)
                .on_click(cx.listener(move |this, _, _, cx| {
                    // "It didn't work": what didn't, in one more click ("Something else" there stays plain "broken").
                    if why == "broken" && !this.second_reasons {
                        this.why = Some("broken".to_string());
                        this.second_reasons = true;
                        cx.notify();
                        return;
                    }
                    this.leave(Some(why.to_string()), true, cx);
                }))
        });
        div()
            .absolute()
            .left(px(58.))
            .top(px(202.))
            .w(px(W - 116.))
            .flex()
            .flex_col()
            .child(line(ask, MUTED))
            .child(div().mt(px(10.)).flex().flex_wrap().gap(px(8.)).children(chips))
    }
}

/// The window as Windows draws it (its own title bar, dark), cut to the visible frame, saved as a PNG.
fn save_shot(h: isize, out: &Path) {
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::{
            Dwm::DwmGetWindowAttribute,
            Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject},
        },
        UI::WindowsAndMessaging::GetWindowRect,
    };
    #[link(name = "user32")]
    unsafe extern "system" {
        fn PrintWindow(hwnd: windows_sys::Win32::Foundation::HWND, hdc: windows_sys::Win32::Graphics::Gdi::HDC, flags: u32) -> i32;
    }
    let hwnd = h as windows_sys::Win32::Foundation::HWND;
    // SAFETY: our own window; a DIB of our own, freed after.
    unsafe {
        let mut whole: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut whole);
        let mut visible: RECT = std::mem::zeroed();
        if DwmGetWindowAttribute(hwnd, 9, &mut visible as *mut RECT as _, std::mem::size_of::<RECT>() as u32) != 0 {
            visible = whole;
        }
        let (w, hh) = (whole.right - whole.left, whole.bottom - whole.top);
        if w <= 0 || hh <= 0 {
            return;
        }
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -hh, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let old = SelectObject(dc, bmp);
        PrintWindow(hwnd, dc, 2); // PW_RENDERFULLCONTENT
        let mut px = std::slice::from_raw_parts(bits as *const u8, (w * hh) as usize * 4).to_vec();
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(std::ptr::null_mut(), screen);
        for p in px.chunks_mut(4) {
            p.swap(0, 2);
            p[3] = 255;
        }
        let Some(full) = image::RgbaImage::from_raw(w as u32, hh as u32, px) else { return };
        let (x, y) = ((visible.left - whole.left).max(0) as u32, (visible.top - whole.top).max(0) as u32);
        let (cw, ch) = ((visible.right - visible.left).min(w) as u32, (visible.bottom - visible.top).min(hh) as u32);
        let cut = image::imageops::crop_imm(&full, x, y, cw, ch).to_image();
        let _ = cut.save(out);
    }
}
