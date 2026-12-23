//! What a live paint painted (`Window::paint_live`: a kitten, an effect, a scene) goes when it paints anew, while the view
//! it is in is kept as drawn: a frame counts only the pictures it shows, and one let go of leaves the card.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use ::gpui::TestAppContext;
use gpui_kit::{prelude::*, *};

type Shown = Rc<RefCell<Arc<RenderImage>>>;

fn picture() -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![image::Frame::new(image::RgbaImage::from_pixel(8, 8, image::Rgba([9, 9, 9, 255])))]))
}

fn paint(window: &mut Window, x: f32, pic: Arc<RenderImage>) {
    let b = Bounds::new(point(px(x), px(0.)), size(px(8.), px(8.)));
    window.paint_image(b, b, Corners::default(), pic, 0, false).unwrap();
}

/// A still picture, a live one that changes, and a still one over it.
struct Part {
    renders: Rc<Cell<usize>>,
    still: Arc<RenderImage>,
    live: Shown,
}

impl Render for Part {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let (still, live) = (self.still.clone(), self.live.clone());
        canvas(
            |_, _, _| (),
            move |_, _, window, cx| {
                paint(window, 0., still.clone());
                window.paint_live(Rc::new(move |window, _| paint(window, 20., live.borrow().clone())), cx);
                paint(window, 40., still);
            },
        )
        .size_full()
    }
}

struct Whole(Entity<Part>);

impl Render for Whole {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(AnyView::from(self.0.clone()).cached(StyleRefinement::default().size_full()))
    }
}

#[::core::prelude::v1::test] // (gpui_kit::* brings GPUI's own `test` macro, which shadows the built-in one.)
fn a_live_paint_leaves_nothing_of_the_frame_before() {
    let mut cx = TestAppContext::single();
    let (renders, live): (_, Shown) = (Rc::new(Cell::new(0)), Rc::new(RefCell::new(picture())));
    let window: AnyWindowHandle = cx
        .add_window({
            let (renders, live) = (renders.clone(), live.clone());
            move |_, cx| Whole(cx.new(|_| Part { renders, still: picture(), live }))
        })
        .into();
    let draw = |cx: &mut TestAppContext| {
        cx.update_window(window, |_, w, cx| {
            w.redraw();
            w.draw(cx).clear(cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    draw(&mut cx);
    draw(&mut cx);
    let drawn = renders.get();
    let first = live.borrow().id;
    for _ in 0..50 {
        *live.borrow_mut() = picture();
        draw(&mut cx);
    }
    assert_eq!(renders.get(), drawn, "the part is kept as drawn all along");
    let last = live.borrow().id;
    draw(&mut cx);
    cx.update_window(window, |_, w, _| {
        assert_eq!(w.painted_image_count(), 3, "only what the frame shows is painted");
        assert!(w.has_image_frame_atlas_entry(last, 0));
        assert!(!w.has_image_frame_atlas_entry(first, 0), "one let go of leaves the card");
    })
    .unwrap();
}
