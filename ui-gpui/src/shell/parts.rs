//! The app's parts as views of their own, as Zed builds a GPUI app. Before, all of the app over the theme was one
//! kept view: anything that moved in it (the status bar's card opening, a notice, a menu's fade, a hover's spring, a
//! page coming in) asked for its view to be drawn again, and that was the whole app, the page under it too. The
//! pop-up's frames cost 5.1 ms each on Home and 5.8 on a game's page, past a 240 Hz screen's 4.2: the heavier the
//! page, the choppier anything over it moved.
//!
//! Now Root draws a frame that keeps nothing itself (`Root::frame`), and in it each part is a view kept from frame to
//! frame (`AnyView::cached`): the rail, the top bar, the page, the accounts' column, the status bar, and what floats
//! over them (the status bar's cards, the notices). What moves in one part asks for that part alone (GPUI's
//! `request_animation_frame` notifies the view being drawn, and the views above it, never the ones beside it); the
//! others are put down again as they were. Root notified (its data changed) draws them all again, as before.
//!
//! Rules that come with it:
//! - The frame never animates: an animation there notifies Root, which draws every part again at each of its frames.
//! - A kept view inside a kept view is drawn again whenever its parent is (GPUI draws a kept view's insides with
//!   `refreshing` on), so the parts sit side by side under the frame, never inside each other.
//! - A kept view is laid out by its style alone, not by what it holds: each part's style gives its size, and what it
//!   holds fills it.
//! - What a part notes while it is laid out or painted, for others to read (motion.rs's places, the live pictures'
//!   boxes), is kept per part: a part put down again as it was leaves its notes as they were, a part drawn again
//!   clears its own first (`begin`), and a part not shown any more has its notes dropped (`Root::frame`).
//! - What one part shows from another's state without Root being notified (the status bar's pill hidden under its
//!   open card, capsule.rs) asks for the reading part to be drawn again when that state changes.
//!
//! Inside a part, a block (`block`) is a piece drawn as a view of its own, kept while the part around it is drawn again
//! (GPUI's `cached_alone`), as Zed keeps its panes: what moves or ticks in one block (a hover's spring, a friend's time
//! in their game) draws that block and the part's frame around it, not the part's other blocks. A block is drawn again
//! when Root is notified, when the part itself is (not through another block), when the window is refreshed, or when
//! what the part hands it (`handed`) changes. Its notes (live pictures, motion places) are its own, kept with it.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::{prelude::*, *};

use super::{Live, Root};

macro_rules! part {
    ($name:ident, $draw:ident, $doc:literal) => {
        #[doc = $doc]
        pub struct $name {
            pub(super) root: WeakEntity<Root>,
        }

        impl Render for $name {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                #[cfg(feature = "shot")]
                DRAWN.with(|d| d.borrow_mut().push(stringify!($name)));
                let me = cx.entity_id();
                rendering(me);
                self.root.update(cx, |r, cx| r.$draw(me, window, cx)).unwrap_or_else(|_| div().into_any_element())
            }
        }
    };
}

part!(RailPart, rail_part, "The rail at the left: the logo and the pages' buttons.");
part!(TopPart, top_part, "The top bar: back and forward, the quick search, the window's buttons.");
part!(PagePart, page_part, "The page shown (or the lock screen, or the line lost), with the strip of dropped accounts over it.");
part!(SidePart, side_part, "The accounts' column beside Home.");
part!(StatusPart, status_part, "The status bar's pills.");
part!(RecapPart, recap_part, "The month's Recap over the whole window, while it shows (pages/recap.rs).");
part!(OverPart, over_part, "What floats over the rest: the status bar's cards, the notices (and a shot's tray menu).");

thread_local! {
    /// The part (or block) being laid out or painted anew (between its `begin` and `end` marks), and the ones it sits
    /// in (a block's marks put back the part's when it ends).
    static NOW: Cell<Option<EntityId>> = const { Cell::new(None) };
    static OUTER: RefCell<Vec<Option<EntityId>>> = const { RefCell::new(Vec::new()) };
    /// The part or block being made now (its render): the blocks placed are its.
    static MAKING: Cell<Option<EntityId>> = const { Cell::new(None) };
    /// Each part's and block's blocks: placed at its last making, and at the one before.
    static BLOCKS: RefCell<HashMap<EntityId, (Vec<EntityId>, Vec<EntityId>)>> = RefCell::new(HashMap::new());
    /// Every block's view.
    static BLOCK_IDS: RefCell<Vec<EntityId>> = const { RefCell::new(Vec::new()) };
    /// Every part's view, to tell a part from another view (OverPart last).
    static IDS: RefCell<Vec<EntityId>> = const { RefCell::new(Vec::new()) };
    /// The parts made anew since `take_drawn` was last called (a shot's bench says them for each frame).
    #[cfg(feature = "shot")]
    static DRAWN: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// The parts made anew (not put down again as they were) since this was last called, by name.
#[cfg(feature = "shot")]
pub fn take_drawn() -> Vec<&'static str> {
    DRAWN.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

/// Root's parts, made at its first frame.
#[derive(Clone)]
pub struct Parts {
    pub rail: Entity<RailPart>,
    pub top: Entity<TopPart>,
    pub page: Entity<PagePart>,
    pub side: Entity<SidePart>,
    pub status: Entity<StatusPart>,
    pub recap: Entity<RecapPart>,
    pub over: Entity<OverPart>,
}

impl Parts {
    pub fn new(root: WeakEntity<Root>, cx: &mut App) -> Self {
        let parts = Self {
            rail: cx.new(|_| RailPart { root: root.clone() }),
            top: cx.new(|_| TopPart { root: root.clone() }),
            page: cx.new(|_| PagePart { root: root.clone() }),
            side: cx.new(|_| SidePart { root: root.clone() }),
            status: cx.new(|_| StatusPart { root: root.clone() }),
            recap: cx.new(|_| RecapPart { root: root.clone() }),
            over: cx.new(|_| OverPart { root }),
        };
        IDS.with(|i| {
            *i.borrow_mut() = vec![
                parts.rail.entity_id(),
                parts.top.entity_id(),
                parts.page.entity_id(),
                parts.side.entity_id(),
                parts.status.entity_id(),
                parts.recap.entity_id(),
                parts.over.entity_id(),
            ]
        });
        parts
    }
}

/// What the frame worked out for the parts this frame (they are drawn after it, in the same frame, or kept).
#[derive(Clone, Copy, Default)]
pub struct Frame {
    pub locked: bool,
    pub lost: bool,
    pub with_side: bool,
    /// The accounts' column may slide in over Home (a narrow window): `Root::no_side`.
    pub slide: bool,
    pub main_w: f32,
    /// The top bar has its glass (scene::top_glass): it keeps a gap under it.
    pub top_glass: bool,
}

/// The part that what is laid out or painted now belongs to: the one between its marks, or the one a menu or a
/// popup drawn after everything was made in (GPUI draws those with the view they were made in). None: outside the
/// parts (a dialog over the app).
pub fn owner(window: &Window) -> Option<EntityId> {
    NOW.with(|n| n.get()).or_else(|| {
        let view = window.current_view();
        (IDS.with(|i| i.borrow().contains(&view)) || BLOCK_IDS.with(|i| i.borrow().contains(&view))).then_some(view)
    })
}

/// A part or block is being made: the blocks it places from now are its (the last making's kept to tell which went).
fn rendering(me: EntityId) {
    MAKING.with(|m| m.set(Some(me)));
    BLOCKS.with(|b| {
        let mut b = b.borrow_mut();
        let e = b.entry(me).or_default();
        e.1 = std::mem::take(&mut e.0);
    });
}

/// `shown` and every block in them, and in those.
pub fn with_blocks(shown: &[EntityId]) -> Vec<EntityId> {
    let mut all = shown.to_vec();
    BLOCKS.with(|b| {
        let b = b.borrow();
        let mut i = 0;
        while i < all.len() {
            if let Some((now, _)) = b.get(&all[i]) {
                all.extend(now.iter().copied());
            }
            i += 1;
        }
    });
    all
}

/// The blocks `me` placed at its making before the last and not at the last, and theirs: their notes go.
fn gone(me: EntityId) -> Vec<EntityId> {
    let went: Vec<EntityId> = BLOCKS.with(|b| b.borrow().get(&me).map(|(now, before)| before.iter().copied().filter(|x| !now.contains(x)).collect()).unwrap_or_default());
    let mut all = with_blocks(&went);
    all.retain(|x| *x != me);
    all
}

/// Notes the marks of a part or block: those it noted go (it is laid out and painted anew), and those of its blocks
/// that went.
fn clear_marks(me: EntityId, live: &Live, paint: bool) {
    for o in std::iter::once(me).chain(gone(me)) {
        if paint {
            crate::motion::clear_of(o);
        } else {
            live.clear_of(o);
        }
    }
}

/// A piece of the part being made, drawn as a view of its own and kept while the part is drawn again (see the top of
/// this file). `id`: which block (one view each, for the app's life). `handed`: what `draw` takes from the part (a
/// width, a count), hashed: the block is drawn anew when it changes; all else it reads from Root. `style`: how it sits
/// (its width; its height is its contents'). BLOXKEEP_NO_BLOCKS: drawn in the part as before (to compare).
pub fn block(root: &Root, id: &'static str, handed: u64, style: StyleRefinement, cx: &mut Context<Root>, draw: impl Fn(&Root, &mut Context<Root>) -> AnyElement + 'static) -> AnyElement {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *OFF.get_or_init(|| std::env::var_os("BLOXKEEP_NO_BLOCKS").is_some()) {
        let mut d = div().w_full();
        d.style().refine(&style);
        return d.child(draw(root, cx)).into_any_element();
    }
    let have = root.blocks.borrow().get(id).cloned();
    let view = match have {
        Some(v) => v,
        None => {
            let weak = cx.weak_entity();
            let v = cx.new(|_| Block { root: weak, draw: None, handed: None, id });
            BLOCK_IDS.with(|i| i.borrow_mut().push(v.entity_id()));
            root.blocks.borrow_mut().insert(id, v.clone());
            v
        }
    };
    let draw: Rc<dyn Fn(&Root, &mut Context<Root>) -> AnyElement> = Rc::new(draw);
    let changed = view.update(cx, |b, _| {
        b.draw = Some(draw);
        b.handed.replace(handed) != Some(handed)
    });
    if let Some(making) = MAKING.with(|m| m.get()) {
        BLOCKS.with(|b| b.borrow_mut().entry(making).or_default().0.push(view.entity_id()));
    }
    view.cached_alone(style, changed).into_any_element()
}

/// The part or block being made now: what a handler made in it can tell to draw again (`changed`) when what it changes
/// is shown there alone.
pub fn here() -> Option<EntityId> {
    MAKING.with(|m| m.get())
}

/// What `at` shows changed (`here` when it was made): it alone is drawn again (none known: Root, so all of it).
pub fn changed(at: Option<EntityId>, cx: &mut Context<Root>) {
    match at {
        Some(at) => App::notify(cx, at),
        None => cx.notify(),
    }
}

/// Whether block `id` was placed at its part's last making (the page shows it), and its view.
pub fn placed(root: &Root, id: &'static str) -> Option<EntityId> {
    let v = root.blocks.borrow().get(id)?.entity_id();
    BLOCKS.with(|b| b.borrow().values().any(|(now, _)| now.contains(&v))).then_some(v)
}

/// A block's view: what it draws is handed by the part at each of the part's makings (`block`).
pub struct Block {
    root: WeakEntity<Root>,
    draw: Option<Rc<dyn Fn(&Root, &mut Context<Root>) -> AnyElement>>,
    handed: Option<u64>,
    /// Its name (a shot's bench lists the blocks drawn by it).
    id: &'static str,
}

impl Render for Block {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(feature = "shot")]
        DRAWN.with(|d| d.borrow_mut().push(self.id));
        let me = cx.entity_id();
        rendering(me);
        let Some(draw) = self.draw.clone() else { return div().into_any_element() };
        self.root
            .update(cx, |r, cx| {
                // (What the parts read of the accounts and the app's state, the block reads too: drawn again when
                // they change, as its part is.)
                r.reads_state(cx);
                let inner = draw(r, cx);
                let live = r.live.clone();
                let live2 = r.live.clone();
                div()
                    .w_full()
                    .relative()
                    .child(
                        canvas(
                            move |_, _, _| {
                                OUTER.with(|o| o.borrow_mut().push(NOW.with(|n| n.get())));
                                NOW.with(|n| n.set(Some(me)));
                                clear_marks(me, &live, false);
                            },
                            move |_, _, _, _| {
                                OUTER.with(|o| o.borrow_mut().push(NOW.with(|n| n.get())));
                                NOW.with(|n| n.set(Some(me)));
                                clear_marks(me, &live2, true);
                            },
                        )
                        .absolute()
                        .size_0(),
                    )
                    .child(inner)
                    .child(
                        canvas(
                            |_, _, _| NOW.with(|n| n.set(OUTER.with(|o| o.borrow_mut().pop().flatten()))),
                            |_, _, _, _| NOW.with(|n| n.set(OUTER.with(|o| o.borrow_mut().pop().flatten()))),
                        )
                        .absolute()
                        .size_0(),
                    )
                    .into_any_element()
            })
            .unwrap_or_else(|_| div().into_any_element())
    }
}

/// Draws what floats over the rest again on the next frame (what stands over a pill follows where the pill was
/// measured as it was drawn: a frame being drawn can't be refreshed).
pub fn over_next_frame(window: &Window) {
    if let Some(over) = IDS.with(|i| i.borrow().last().copied()) {
        window.on_next_frame(move |_, cx| cx.notify(over));
    }
}

/// A part's box, filling the part, opening with its mark: laid out anew, the part's live pictures' notes are cleared;
/// painted anew, its motion places are. What follows is the part's own until `end`.
pub(super) fn begin(me: EntityId, live: &Live) -> Div {
    let live = live.clone();
    let live2 = live.clone();
    div().size_full().relative().child(
        canvas(
            move |_, _, _| {
                NOW.with(|n| n.set(Some(me)));
                clear_marks(me, &live2, false);
            },
            move |_, _, _, _| {
                NOW.with(|n| n.set(Some(me)));
                clear_marks(me, &live, true);
            },
        )
        .absolute()
        .size_0(),
    )
}

/// The last thing in a part's box (after `begin`).
pub(super) fn end() -> AnyElement {
    canvas(|_, _, _| NOW.with(|n| n.set(None)), |_, _, _, _| NOW.with(|n| n.set(None))).absolute().size_0().into_any_element()
}
