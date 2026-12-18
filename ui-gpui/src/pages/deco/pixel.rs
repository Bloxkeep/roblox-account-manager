//! Banner themes drawn as pixel art: a small looping scene (480×54, 8 frames at 8 a second) blown up to fill the
//! banner, each of its pixels a sharp block (Window::paint_image_pixelated). The frames are kept at their own size, all
//! eight about 0.8 MB, however large the banner: a GIF made at the banner's size would hold every frame at that size.
//!
//! The sheets (assets/deco/banner-*.png, the frames stacked from the top) are made by dev/make_banner.py.
//! Their scene stands at the right end; what lies left of it fills wide banners and the foot under the profile's picture.

use std::{cell::RefCell, collections::HashMap, sync::Arc};

use gpui_kit::*;

const W: u32 = 480;
const H: u32 = 54;
const FRAMES: u32 = 8;
const PER_SECOND: f32 = 8.;

/// The pixel themes, their sheet and the spot (in the scene's pixels) kept in sight when the box is narrower than it.
const SHEETS: [(&str, &[u8], f32); 2] = [
    ("rain", include_bytes!("../../../assets/deco/banner-rain.png"), 374.),
    ("lighthouse", include_bytes!("../../../assets/deco/banner-lighthouse.png"), 390.),
];

thread_local! {
    static MADE: RefCell<HashMap<&'static str, Option<Arc<RenderImage>>>> = RefCell::default();
}

/// The frames let go (no theme drawn for a while: deco::sweep).
pub(crate) fn drop_frames() {
    MADE.with(|m| m.borrow_mut().clear());
}

/// Whether `theme` is one of these.
pub(crate) fn is(theme: &str) -> bool {
    SHEETS.iter().any(|s| s.0 == theme)
}

/// The theme's frames, made from its sheet the first time it is drawn (BGRA, as GPUI keeps pictures).
fn frames(theme: &'static str) -> Option<Arc<RenderImage>> {
    MADE.with(|m| {
        m.borrow_mut()
            .entry(theme)
            .or_insert_with(|| {
                let bytes = SHEETS.iter().find(|s| s.0 == theme)?.1;
                let sheet = image::load_from_memory(bytes).ok()?.to_rgba8();
                if sheet.width() != W || sheet.height() != H * FRAMES {
                    return None;
                }
                let frames: Vec<image::Frame> = (0..FRAMES)
                    .map(|f| {
                        let mut one = image::imageops::crop_imm(&sheet, 0, f * H, W, H).to_image();
                        for p in one.pixels_mut() {
                            p.0.swap(0, 2);
                        }
                        image::Frame::new(one)
                    })
                    .collect();
                Some(Arc::new(RenderImage::new(frames)))
            })
            .clone()
    })
}

/// Draws `theme` at `t` seconds over `bounds`, filling it: as large as the box's height or width asks, its bottom on
/// the box's bottom, the scene's spot in the middle where the box is narrower, never leaving a side bare.
pub(crate) fn paint(theme: &'static str, bounds: Bounds<Pixels>, t: f32, window: &mut Window) {
    let Some(img) = frames(theme) else { return };
    let spot = SHEETS.iter().find(|s| s.0 == theme).map_or(W as f32 / 2., |s| s.2);
    let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let k = (bh / H as f32).max(bw / W as f32);
    let (sw, sh) = (W as f32 * k, H as f32 * k);
    let x = (bw / 2. - spot * k).clamp(bw - sw, 0.);
    let at = Bounds { origin: point(bounds.origin.x + px(x), bounds.origin.y + px(bh - sh)), size: size(px(sw), px(sh)) };
    let frame = (t * PER_SECOND) as usize % FRAMES as usize;
    window.with_content_mask(Some(ContentMask { bounds }), |win| {
        let _ = win.paint_image_pixelated(at, img, frame);
    });
}
