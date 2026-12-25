//! Small things that move inside the page (the playing bars, the live mark's ring), drawn in a layer of their own over
//! the app instead of inside it. Inside it, each of their frames (30 a second) made the part of the app they are in
//! over again: each part is kept as it was drawn (shell/parts.rs) only while nothing in it asks to be drawn again, and
//! anything that moves in it asks every frame. Measured 2026-11-20 on Home with two accounts playing: 4.4 ms a frame for the bars
//! alone (13 % of a core), 6.5 ms with an animated theme under them (where the theme alone costs 3.3).
//!
//! In the app each one is a place of its own size (`spot`), noted as it is drawn: where it is, what it is clipped to,
//! how faded. The layer (`layer`, in the root over the app) draws them all at every frame, at the time of that frame,
//! and asks for the next frame on the shared clock (`on_frame_step`), with the animated theme's. What covers a place (a
//! dialog, a menu over it: something that keeps the mouse from it) hides its motion too.
//!
//! What lies under other things in its part (a profile's decorations under the banner's buttons, a game's clip under
//! its sound button) can't be drawn over the app: it is painted where it lies instead (`here`), anew at every frame
//! while its part is kept as drawn (Window::paint_live), asking for its frames on the same clock.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use gpui_kit::*;

/// How many frames a second the page's motion, the pets and the animated theme are drawn at: one of FPS_CHOICES, the
/// person's (Settings › Appearance; 30 looked stepped on a fast screen, so 60 until they choose). 0: not read yet.
static FPS: AtomicU32 = AtomicU32::new(0);
/// What it can be: each a whole share of the next, so what keeps a slower step of its own falls on the same frames.
pub const FPS_CHOICES: [u32; 3] = [30, 60, 120];
const FPS_USUAL: u32 = 60;

/// The choice a kept value stands for (one that isn't on offer: the usual).
fn fps_of(kept: Option<u64>) -> u32 {
    FPS_CHOICES.into_iter().find(|n| kept == Some(u64::from(*n))).unwrap_or(FPS_USUAL)
}

/// The person's choice.
pub fn fps_chosen() -> u32 {
    match FPS.load(Ordering::Relaxed) {
        0 => {
            let n = fps_of(crate::prefs::get("fps").and_then(|v| v.as_u64()));
            FPS.store(n, Ordering::Relaxed);
            n
        }
        n => n,
    }
}

/// Chosen: from the next step on.
pub fn choose_fps(n: u32) {
    FPS.store(fps_of(Some(u64::from(n))), Ordering::Relaxed);
    crate::prefs::set("fps", serde_json::json!(fps_chosen()));
}

pub fn fps() -> f32 {
    #[cfg(feature = "shot")]
    {
        static ASKED: std::sync::LazyLock<Option<f32>> = std::sync::LazyLock::new(|| std::env::var("BLOXKEEP_SHOT_FPS").ok()?.parse().ok());
        if let Some(n) = *ASKED {
            return n;
        }
    }
    fps_chosen() as f32
}

/// The step of the shared clock at that many.
pub fn step() -> Duration {
    Duration::from_secs_f32(1. / fps())
}

/// How a place's motion is drawn: in its bounds, at `t` seconds of the motion's clock, or standing still (`None`: the
/// window behind, or motion turned down in Windows).
type Paint = Rc<dyn Fn(Bounds<Pixels>, Option<f32>, &mut Window, &mut App)>;

struct Place {
    bounds: Bounds<Pixels>,
    mask: ContentMask<Pixels>,
    opacity: f32,
    /// The rounded boxes it lies in (a tile's round corners), rounded again when the layer draws it.
    rounded: Vec<(Bounds<Pixels>, Corners<Pixels>)>,
    hitbox: HitboxId,
    paint: Paint,
    /// The part of the app it was painted in (shell/parts.rs): kept while that part is, cleared when it is painted
    /// anew. None: painted outside the parts (a dialog), anew at every frame, so it is drawn once and dropped.
    owner: Option<EntityId>,
}

thread_local! {
    /// The places in the main window as last drawn, each part's noted again each time that part is painted anew.
    static PLACES: RefCell<Vec<Place>> = const { RefCell::new(Vec::new()) };
    /// The main window (the one with the layer); a place in another window draws itself still.
    static MAIN: Cell<Option<WindowId>> = const { Cell::new(None) };
    /// The windows a frame is asked for at the next step.
    static ASKED: RefCell<Vec<WindowId>> = const { RefCell::new(Vec::new()) };
    static START: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The page's part, whose places are drawn right over it (`page_layer`), and how much of the window's foot the
    /// status bar's pills float over (0: the page ends over them).
    static PAGE: Cell<(Option<EntityId>, f32)> = const { Cell::new((None, 0.)) };
    /// The windows (and after how long, in µs) a frame is asked for by a box with its own steps (`here_every`).
    static ASKED_AFTER: RefCell<Vec<(WindowId, u64)>> = const { RefCell::new(Vec::new()) };
}

/// The main window: said each time it is drawn (the root's render, before anything is painted).
pub fn main_window(window: &Window) {
    MAIN.with(|m| m.set(Some(window.window_handle().window_id())));
}

/// Part `owner` is painted anew: its places are noted again as it is.
pub fn clear_of(owner: EntityId) {
    PLACES.with(|p| p.borrow_mut().retain(|p| p.owner != Some(owner)));
}

/// Only the parts `shown` are in the app this frame: the places of any other part go with it.
pub fn keep(shown: &[EntityId]) {
    PLACES.with(|p| p.borrow_mut().retain(|p| p.owner.is_none_or(|o| shown.contains(&o))));
}

/// Whether `window` is the main one (the one with the layer).
pub fn is_main(window: &Window) -> bool {
    MAIN.with(|m| m.get()) == Some(window.window_handle().window_id())
}

/// The main window shown again with every part kept as drawn (`Window::redraw`): what changed is only in a texture it
/// paints (the 3D avatar's, pages/avatar.rs) or in this layer.
pub fn redraw_main(cx: &mut App) {
    for handle in cx.windows() {
        let _ = handle.update(cx, |_, window, _| {
            if is_main(window) {
                window.redraw();
            }
        });
    }
}

/// Every window but the main one drawn anew.
pub fn refresh_others(cx: &mut App) {
    for handle in cx.windows() {
        let _ = handle.update(cx, |_, window, _| {
            if !is_main(window) {
                window.refresh();
            }
        });
    }
}

/// A place `w` × `h` whose motion `paint` draws (see `Paint`).
pub fn spot(w: f32, h: f32, paint: impl Fn(Bounds<Pixels>, Option<f32>, &mut Window, &mut App) + 'static) -> Div {
    div().w(px(w)).h(px(h)).flex_none().child(placed(Rc::new(paint)))
}

/// A place filling its box, whose motion `paint` draws (see `Paint`).
pub fn place(paint: impl Fn(Bounds<Pixels>, Option<f32>, &mut Window, &mut App) + 'static) -> Div {
    div().size_full().child(placed(Rc::new(paint)))
}

/// A box whose `paint` paints it where it lies, in the order of what is painted round it in its part (what lies over
/// it there stays over it), at every frame the window draws: its part kept as drawn, it is painted anew alone
/// (Window::paint_live). `paint` is given the box, whether it is seen (nothing that keeps the mouse from it over its
/// middle: a dialog's backdrop, a menu) and says whether it moves on: then the next frame is asked for at the next
/// step of the shared clock, which draws the window again, not its part. A clip's texture (video.rs) asks for its own.
pub fn here(paint: impl Fn(Bounds<Pixels>, bool, &mut Window, &mut App) -> bool + 'static) -> Canvas<Hitbox> {
    let paint = Rc::new(paint);
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            let (paint, id) = (paint.clone(), hitbox.id);
            window.paint_live(
                Rc::new(move |window, cx| {
                    let seen = !covered(window, id, bounds.center());
                    if paint(bounds, seen, window, cx) {
                        ask_step(window, cx);
                    }
                }),
                cx,
            );
        },
    )
}

/// As `here`, for a box that changes only every `step` (a pixel room's frames, ten a second): while `paint` says it
/// moves on, the window is drawn again after `step`, not at every step of the shared clock.
pub fn here_every(step: Duration, paint: impl Fn(Bounds<Pixels>, bool, &mut Window, &mut App) -> bool + 'static) -> Canvas<Hitbox> {
    let paint = Rc::new(paint);
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            let (paint, id) = (paint.clone(), hitbox.id);
            window.paint_live(
                Rc::new(move |window, cx| {
                    let seen = !covered(window, id, bounds.center());
                    if paint(bounds, seen, window, cx) {
                        ask_after(window, step, cx);
                    }
                }),
                cx,
            );
        },
    )
}

/// As `here_every`, for a box that knows its step only once it is painted: `paint` gives it while it moves on.
pub fn here_every_as(paint: impl Fn(Bounds<Pixels>, bool, &mut Window, &mut App) -> Option<Duration> + 'static) -> Canvas<Hitbox> {
    let paint = Rc::new(paint);
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            let (paint, id) = (paint.clone(), hitbox.id);
            window.paint_live(
                Rc::new(move |window, cx| {
                    let seen = !covered(window, id, bounds.center());
                    if let Some(step) = paint(bounds, seen, window, cx) {
                        ask_after(window, step, cx);
                    }
                }),
                cx,
            );
        },
    )
}

/// The next frame of `window` asked for after `step` (once per window and step, however many ask).
pub fn ask_after(window: &Window, step: Duration, cx: &mut App) {
    let handle = window.window_handle();
    let key = (handle.window_id(), step.as_micros() as u64);
    if ASKED_AFTER.with(|a| a.borrow().contains(&key)) {
        return;
    }
    ASKED_AFTER.with(|a| a.borrow_mut().push(key));
    on_frame_step(cx, step, move |cx| {
        ASKED_AFTER.with(|a| a.borrow_mut().retain(|k| *k != key));
        let _ = handle.update(cx, |_, window, _| window.redraw());
    });
}

/// The motion's clock now, in seconds, for a box that keeps its own steps; None while motion stands (the window
/// behind, or motion turned down in Windows).
pub fn clock(cx: &App) -> Option<f32> {
    now(cx)
}

/// The next frame of `window` asked for at the next step of the shared clock (once, however many ask).
pub fn ask_step(window: &Window, cx: &mut App) {
    let handle = window.window_handle();
    let id = handle.window_id();
    if ASKED.with(|a| a.borrow().contains(&id)) {
        return;
    }
    ASKED.with(|a| a.borrow_mut().push(id));
    on_frame_step(cx, step(), move |cx| {
        ASKED.with(|a| a.borrow_mut().retain(|w| *w != id));
        let _ = handle.update(cx, |_, window, _| window.redraw());
    });
}

fn placed(paint: Paint) -> impl IntoElement {
    {
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                // (In another window, still. Covered (a dialog's dimmed backdrop over it): drawn here, where what
                // covers it dims it, standing still until the cover goes. Not on the running clock: drawn only when
                // something else made its part over (the mouse moving on the dialog), the status bar's song title
                // jumped ahead in steps behind the update box.)
                if MAIN.with(|m| m.get()) != Some(window.window_handle().window_id()) || covered(window, hitbox.id, seen_at(bounds, crate::shell::parts::owner(window), window)) {
                    paint(bounds, None, window, cx);
                    return;
                }
                let owner = crate::shell::parts::owner(window);
                // (Outside the page's parts, a dialog or a menu: painted here, where it lies among what is painted
                // round it. The layer lies under the dialogs: a waiting spinner in one was drawn behind it, and only
                // the room it took showed, pushing its words aside.)
                if owner.is_none() {
                    let paint = paint.clone();
                    window.paint_live(
                        Rc::new(move |window, cx| {
                            let t = now(cx);
                            paint(bounds, t, window, cx);
                            if t.is_some() {
                                ask_step(window, cx);
                            }
                        }),
                        cx,
                    );
                    return;
                }
                let place = Place { bounds, mask: window.content_mask(), opacity: window.element_opacity(), rounded: window.rounded_clips(), hitbox: hitbox.id, paint: paint.clone(), owner };
                PLACES.with(|p| p.borrow_mut().push(place));
            },
        )
        .size_full()
    }
}

/// The page's own places, drawn right over `page` and under what floats over it (the status bar's pills, at their
/// place or carried over the page): in the layer over the app, what waits on the page was drawn over the pills' glass.
/// `foot`: how much of the window's foot the pills float over.
pub fn page_layer(page: EntityId, foot: f32) -> impl IntoElement {
    PAGE.with(|p| p.set((Some(page), foot)));
    places_layer(Some(page))
}

/// The layer over the app that draws every other place's motion (see the top of the file).
pub fn layer() -> impl IntoElement {
    places_layer(None)
}

/// Where a place is asked whether it is covered: its middle, or for the page's the middle of what shows over the pills
/// (a block half behind them still moves, its lower half seen through their glass).
fn seen_at(bounds: Bounds<Pixels>, owner: Option<EntityId>, window: &Window) -> Point<Pixels> {
    let (page, foot) = PAGE.with(|p| p.get());
    let line = window.viewport_size().height - px(foot);
    if owner.is_none() || owner != page || bounds.origin.y >= line {
        return bounds.center();
    }
    point(bounds.center().x, (bounds.origin.y + bounds.bottom().min(line)) / 2.)
}

fn places_layer(of: Option<EntityId>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, cx| {
            let t = now(cx);
            let moving = t.is_some();
            let page = PAGE.with(|p| p.get().0);
            let mine = |owner: Option<EntityId>| if of.is_some() { owner == of } else { owner.is_none() || owner != page };
            let places: Vec<_> = PLACES.with(|p| p.borrow().iter().filter(|p| mine(p.owner)).map(|p| (seen_at(p.bounds, p.owner, window), p.bounds, p.mask.clone(), p.opacity, p.rounded.clone(), p.hitbox, p.paint.clone())).collect());
            for (at, bounds, mask, opacity, rounded, hitbox, paint) in &places {
                if covered(window, *hitbox, *at) {
                    continue;
                }
                window.with_content_mask(Some(mask.clone()), |window| {
                    within_rounded(window, rounded, &mut |window| window.with_element_opacity(Some(*opacity), |window| paint(*bounds, t, window, cx)))
                });
            }
            // (Those painted outside the parts are painted again before the next frame's layer.)
            if of.is_none() {
                PLACES.with(|p| p.borrow_mut().retain(|p| p.owner.is_some()));
            }
            // (Every place moves on the clock, the marquee's words too: they moved only while another place asked
            // for frames, so with nothing else moving (a paused song's bars stand low) they stood still.)
            if moving && !places.is_empty() {
                ask_step(window, cx);
            }
        },
    )
    .absolute()
    .inset_0()
}

/// Whether something over a place keeps the mouse from its middle and hides it (a dialog's backdrop, a menu): its motion
/// stands then.
fn covered(window: &Window, hitbox: HitboxId, at: Point<Pixels>) -> bool {
    !window.hitbox_reached(hitbox, at)
}

/// `f` painted inside each of `rounded` (outermost first), as it would be where its place lies.
fn within_rounded(window: &mut Window, rounded: &[(Bounds<Pixels>, Corners<Pixels>)], f: &mut dyn FnMut(&mut Window)) {
    match rounded.split_first() {
        None => f(window),
        Some(((bounds, radii), rest)) => window.with_rounded_content_mask(Some(ContentMask { bounds: *bounds }), *radii, |window| within_rounded(window, rest, f)),
    }
}

/// The motion's clock now, in seconds; `None` while it stands still (the window behind, or motion turned down).
fn now(cx: &App) -> Option<f32> {
    (crate::kit::looping() && !cx.reduce_motion()).then(|| {
        START.with(|s| {
            let start = s.get().unwrap_or_else(Instant::now);
            s.set(Some(start));
            start.elapsed().as_secs_f32()
        })
    })
}

/// A rounded box filled with `color`.
pub fn fill_round(window: &mut Window, bounds: Bounds<Pixels>, radius: f32, color: Hsla) {
    window.paint_quad(fill(bounds, color).corner_radii(px(radius)));
}

/// Apple's spring (a duration and a bounce) as a thing with a speed: sent somewhere else it turns, it doesn't restart.
#[derive(Clone, Copy, Debug)]
pub struct Sp {
    pub x: f32,
    pub to: f32,
    pub v: f32,
    d: f32,
    b: f32,
}

impl Sp {
    pub fn new(x: f32, d: f32, b: f32) -> Self {
        Self { x, to: x, v: 0., d, b }
    }
    /// On its way back to 0 from `x`.
    pub fn home(x: f32, d: f32, b: f32) -> Self {
        Self { x, to: 0., v: 0., d, b }
    }
    pub fn go(&mut self, to: f32, d: f32, b: f32) {
        (self.to, self.d, self.b) = (to, d, b);
    }
    pub fn step(&mut self, dt: f32) {
        let w = std::f32::consts::TAU / self.d;
        let c = 2. * std::f32::consts::TAU * (1. - self.b) / self.d;
        self.v += (-w * w * (self.x - self.to) - c * self.v) * dt;
        self.x += self.v * dt;
    }
    pub fn still(&self) -> bool {
        (self.x - self.to).abs() < 0.05 && self.v.abs() < 2.
    }
    pub fn snap(&mut self, x: f32) {
        (self.x, self.to, self.v) = (x, x, 0.);
    }
}

/// Whether the mouse's main button is down now, wherever the mouse is and whichever window is in front. A window is not
/// told of a button let go over another one once the mouse is no longer its own (Alt+Tab, a prompt over everything).
pub fn button_down() -> bool {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
        WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON},
    };
    // SAFETY: plain queries.
    unsafe {
        let main = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(main as i32) < 0
    }
}

#[cfg(test)]
mod tests {
    #[::core::prelude::v1::test]
    fn only_a_rate_on_offer_is_taken() {
        for (kept, n) in [(None, 60), (Some(30), 30), (Some(60), 60), (Some(120), 120), (Some(0), 60), (Some(240), 60)] {
            assert_eq!(super::fps_of(kept), n);
        }
    }
}
