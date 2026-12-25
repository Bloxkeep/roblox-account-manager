// A page with nothing in it yet: what is missing and what to do about it, over the page's own shapes, faint and still,
// so it is plain what will stand there.
use gpui_kit::{prelude::*, *};

use crate::theme::*;

fn bone(w: f32, h: f32, tone: u32, a: f32) -> Div {
    div().flex_none().w(px(w)).h(px(h)).rounded(px((h / 2.).min(R_S))).bg(ca(tone, a))
}

/// Game stats': the figures, and their course under them.
pub fn stats() -> Div {
    const COURSE: [f32; 28] = [
        0.18, 0.22, 0.2, 0.27, 0.31, 0.29, 0.36, 0.42, 0.4, 0.38, 0.46, 0.52, 0.49, 0.57, 0.6, 0.55, 0.62, 0.7, 0.68, 0.66, 0.74, 0.79, 0.76, 0.83, 0.88, 0.85, 0.93, 1.,
    ];
    let tile = |label: f32, figure: f32| {
        div().flex_1().min_w_0().overflow_hidden().p(px(16.)).rounded(px(R_M)).bg(ca(TEXT, 0.05)).flex().flex_col().gap(px(12.)).child(bone(label, 8., TEXT, 0.14)).child(bone(figure, 18., TEXT, 0.18))
    };
    div().flex().flex_col().gap(px(12.)).child(div().flex().gap(px(12.)).child(tile(64., 116.)).child(tile(82., 84.)).child(tile(56., 132.))).child(
        div()
            .h(px(168.))
            .p(px(16.))
            .rounded(px(R_M))
            .bg(ca(TEXT, 0.05))
            .flex()
            .items_end()
            .gap(px(6.))
            .children(COURSE.iter().enumerate().map(|(i, h)| div().flex_1().h(relative(*h)).rounded(px(3.)).bg(ca(FACE, 0.14 + 0.24 * i as f32 / COURSE.len() as f32)))),
    )
}

/// Find items': the things found, a row each, going out down the list.
pub fn found() -> Div {
    const ROWS: [(f32, f32, f32); 5] = [(168., 96., 46.), (124., 132., 34.), (196., 84., 52.), (142., 110., 28.), (176., 92., 40.)];
    div().flex().flex_col().gap(px(8.)).children(ROWS.iter().enumerate().map(|(i, (name, sub, count))| {
        let left = 1. - i as f32 * 0.19;
        div()
            .h(px(56.))
            .px(px(12.))
            .rounded(px(R_M))
            .bg(ca(TEXT, 0.05 * left))
            .flex()
            .items_center()
            .gap(px(14.))
            .child(div().size(px(34.)).flex_none().rounded(px(R_S)).bg(ca(if i == 0 { FACE } else { TEXT }, if i == 0 { 0.34 } else { 0.14 * left })))
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(8.)).child(bone(*name, 9., TEXT, 0.18 * left)).child(bone(*sub, 7., TEXT, 0.1 * left)))
            .child(bone(*count, 14., TEXT, 0.16 * left))
    }))
}
