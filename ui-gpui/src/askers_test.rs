//! Something fetched that comes has only the views that asked for it drawn again (`images::Askers`), not the whole window.

use std::cell::Cell;
use std::rc::Rc;

use ::gpui::TestAppContext;
use gpui_kit::{prelude::*, *};

use crate::images::Askers;

/// A kept part that asks for `picture` as it is drawn.
struct Part {
    drawn: Rc<Cell<usize>>,
    picture: Option<Askers>,
}

impl Render for Part {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.drawn.set(self.drawn.get() + 1);
        if let Some(p) = &self.picture {
            p.note();
        }
        // (And one asked for as it is painted, as a picture's sized copy is.)
        let picture = self.picture.clone();
        canvas(|_, _, _| (), move |_, _, _, _| picture.iter().for_each(Askers::note)).size_full()
    }
}

struct Whole(Vec<Entity<Part>>);

impl Render for Whole {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().children(self.0.iter().map(|p| AnyView::from(p.clone()).cached(StyleRefinement::default().w_full().h(px(20.)))))
    }
}

#[::core::prelude::v1::test] // (gpui_kit::* brings GPUI's own `test` macro, which shadows the built-in one.)
fn only_who_asked_is_drawn_again() {
    let mut cx = TestAppContext::single();
    let picture = Askers::default();
    let counts: Vec<Rc<Cell<usize>>> = (0..3).map(|_| Default::default()).collect();
    let window: AnyWindowHandle = cx
        .add_window({
            let (picture, counts) = (picture.clone(), counts.clone());
            // (The first and the last show it, the one between doesn't.)
            move |_, cx| Whole(counts.into_iter().enumerate().map(|(i, drawn)| cx.new(|_| Part { drawn, picture: (i != 1).then(|| picture.clone()) })).collect())
        })
        .into();
    let draw = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.update_window(window, |_, w, cx| {
            w.redraw();
            w.draw(cx).clear(cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let since = |before: &[usize]| counts.iter().zip(before).map(|(c, b)| c.get() - b).collect::<Vec<_>>();
    let now = || counts.iter().map(|c| c.get()).collect::<Vec<_>>();
    draw(&mut cx);
    draw(&mut cx);
    let before = now();
    draw(&mut cx);
    assert_eq!(since(&before), [0, 0, 0], "kept as drawn while nothing comes");
    cx.update(|cx| picture.tell(cx));
    draw(&mut cx);
    assert_eq!(since(&before), [1, 0, 1], "who asked, and no other");

    // Asked for outside a draw: whoever shows it isn't known, so all are drawn.
    let before = now();
    picture.note();
    cx.update(|cx| picture.tell(cx));
    draw(&mut cx);
    assert_eq!(since(&before), [1, 1, 1]);
}
