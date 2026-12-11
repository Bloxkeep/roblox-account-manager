// The month's Recap as a picture to keep or share: the last page's player card (recap_shape lays it out for both) on
// the dark ground with its rays and blocks. Drawn off-screen with tiny-skia, the app's own font (Be Vietnam Pro;
// Windows' fonts for any letter it lacks), written out as PNG. The page gives the words, already in the language shown.
use std::collections::HashMap;

use serde_json::Value;
use tiny_skia::{FilterQuality, PathBuilder, Pixmap, PixmapPaint, Transform};

use crate::core::base::{Cancel, Fail, Res};
use crate::core::summary_card::{Fonts, Rgb, TextFont, clip_of, decode, draw_text, fill_path, fonts_with, load_avatar, measure, regular, rounded, semibold};
use crate::recap_shape::*;

const REGULAR: &[u8] = include_bytes!("../../../../assets/fonts/BeVietnamPro-Medium.ttf");
const BOLD: &[u8] = include_bytes!("../../../../assets/fonts/BeVietnamPro-Bold.ttf");
const LOGO_SVG: &[u8] = include_bytes!("../../../../assets/logo.svg");

/// The player types' marks other than the night's moon (drawn as a crescent), by the page's icon names.
fn mark_svg(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "clock" => include_bytes!("../../../../assets/icons/clock.svg"),
        "users" => include_bytes!("../../../../assets/icons/users.svg"),
        "starFill" => include_bytes!("../../../../assets/icons/starFill.svg"),
        "globe" => include_bytes!("../../../../assets/icons/globe.svg"),
        "gamepad" => include_bytes!("../../../../assets/icons/gamepad.svg"),
        _ => return None,
    })
}

fn rgb(v: u32) -> Rgb {
    Rgb { r: (v >> 16 & 255) as u8, g: (v >> 8 & 255) as u8, b: (v & 255) as u8 }
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// An SVG drawn at `size` at (x, y); `ink` takes the place of its black strokes (none: its own colours, the logo).
fn draw_svg(pixmap: &mut Pixmap, svg: &[u8], ink: Option<Rgb>, x: f32, y: f32, size: f32) {
    let source = match ink {
        Some(c) => String::from_utf8_lossy(svg).replace("#000", &format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)).into_bytes(),
        None => svg.to_vec(),
    };
    let Ok(tree) = resvg::usvg::Tree::from_data(&source, &resvg::usvg::Options::default()) else { return };
    let view = tree.size();
    let scale = size / view.width().max(view.height());
    resvg::render(&tree, Transform::from_scale(scale, scale).post_translate(x, y), &mut pixmap.as_mut());
}

/// `picture` drawn over (x, y, w, h), filling it (cut to its middle), inside `clip`.
fn draw_cover(pixmap: &mut Pixmap, picture: &Pixmap, x: f32, y: f32, w: f32, h: f32, clip: Option<&tiny_skia::Mask>) {
    let (pw, ph) = (picture.width() as f32, picture.height() as f32);
    let s = (w / pw).max(h / ph);
    let (dx, dy) = (x + (w - pw * s) / 2., y + (h - ph * s) / 2.);
    let paint = PixmapPaint { quality: FilterQuality::Bicubic, ..PixmapPaint::default() };
    pixmap.draw_pixmap(0, 0, picture.as_ref(), &paint, Transform::from_row(s, 0., 0., s, dx, dy), clip);
}

/// Text placed as the page places it: by its line's top (recap_shape::LINE), its pen at `x` (GDI+'s side padding taken
/// off), and its width the same way.
fn put(pixmap: &mut Pixmap, fonts: &Fonts, f: TextFont, text: &str, color: Rgb, x: f32, y: f32) {
    draw_text(pixmap, fonts, f, text, color, x - f.size / 12., y);
}

fn width(fonts: &Fonts, f: TextFont, text: &str) -> f32 {
    measure(fonts, f, text).0 - f.size / 6.
}

/// `text` bold at `size`, made smaller (not under `least`) to fit `room`, and cut with "…" if it still doesn't.
fn fitted(fonts: &Fonts, text: &str, size: f32, least: f32, room: f32, bold: bool) -> (TextFont, String) {
    let mk = |s: f32| if bold { semibold(s) } else { regular(s) };
    let f = mk(fit_size(size, width(fonts, mk(size), text), room, least));
    (f, crate::core::summary_card::fit(fonts, text, f, room + f.size / 6.))
}

/// A block as the page draws them: a rounded square turned `turn` degrees about its middle, its darker base under it.
fn block(pixmap: &mut Pixmap, x: f32, y: f32, side: f32, turn: f32, face: u32, base: u32) {
    let at = Transform::from_rotate_at(turn, x, y);
    let sq = |dy: f32| rounded(x - side / 2., y - side / 2. + dy, side, side, side * 0.22).and_then(|p| p.transform(at));
    fill_path(pixmap, &sq(side * 0.14), rgb(base), None);
    fill_path(pixmap, &sq(0.), rgb(face), None);
}

/// The picture of `spec` (see pages/recap.rs `card_spec`) as PNG bytes.
pub fn render(spec: &Value, ct: &Cancel) -> Res<Vec<u8>> {
    let mut pictures: HashMap<String, Pixmap> = HashMap::new();
    for url in [text(spec, "art"), text(spec, "face")].into_iter().filter(|u| !u.is_empty()) {
        if let Some(picture) = load_avatar(&url, ct).and_then(|bytes| decode(&bytes)) {
            pictures.insert(url, picture);
        }
    }
    ct.check()?;
    let fonts = fonts_with(REGULAR, BOLD)?;
    let mut pixmap = Pixmap::new(W as u32, H as u32).ok_or_else(|| Fail::other("Recap card: no bitmap"))?;
    pixmap.fill(rgb(GROUND).color());

    // The rays from behind the card, and the blocks round it.
    let (rx, ry) = (W / 2., H / 2. + 20.);
    for k in 0..18 {
        let (a0, a1) = ((k * 20) as f32, (k * 20 + 9) as f32);
        let mut pb = PathBuilder::new();
        pb.move_to(rx, ry);
        for s in 0..=6 {
            let a = (a0 + (a1 - a0) * s as f32 / 6.).to_radians();
            pb.line_to(rx + 1500. * a.cos(), ry + 1500. * a.sin());
        }
        pb.close();
        fill_path(&mut pixmap, &pb.finish(), rgb(RAY), None);
    }
    for (x, y, side, turn, face, base) in [
        (52., 150., 64., 14., YELLOW, YELLOW_BASE),
        (1030., 110., 52., -18., 0x3ddc84, 0x1f8a50),
        (40., 760., 56., 22., 0x5aa2ff, 0x2c6bc2),
        (1040., 690., 70., -10., 0xff6257, 0xa3322b),
        (60., 1300., 44., 30., 0x3ddc84, 0x1f8a50),
        (1020., 1290., 50., -24., YELLOW, YELLOW_BASE),
    ] {
        block(&mut pixmap, x, y, side, turn, face, base);
    }

    // The frame, its base and its dark inside.
    let (cx, cy) = (CARD_X, CARD_Y);
    fill_path(&mut pixmap, &rounded(cx, cy + DEPTH, CARD_W, CARD_H, FRAME_R), rgb(YELLOW_BASE), None);
    fill_path(&mut pixmap, &rounded(cx, cy, CARD_W, CARD_H, FRAME_R), rgb(YELLOW), None);
    fill_path(&mut pixmap, &rounded(cx + RIM, cy + RIM, CARD_W - 2. * RIM, CARD_H - 2. * RIM, BODY_R), rgb(BODY), None);

    // The head.
    draw_svg(&mut pixmap, LOGO_SVG, None, cx + LOGO_X, cy + LOGO_Y, LOGO);
    let brand_f = semibold(BRAND);
    let brand = text(spec, "brand");
    let bw = width(&fonts, brand_f, &brand);
    put(&mut pixmap, &fonts, brand_f, &brand, rgb(YELLOW), cx + CARD_W - PAD - 8. - bw, cy + TITLE_Y + (TITLE - BRAND) * LINE / 2.);
    let (tf, title) = fitted(&fonts, &text(spec, "title"), TITLE, 24., CARD_W - PAD - 8. - bw - 24. - TITLE_X, true);
    put(&mut pixmap, &fonts, tf, &title, rgb(TEXT), cx + TITLE_X, cy + TITLE_Y);

    // The game's picture, the face on its tile over the picture's foot.
    let art = rounded(cx + PAD, cy + ART_Y, inner(), ART_H, ART_R);
    match pictures.get(&text(spec, "art")) {
        Some(p) => {
            let mask = clip_of(&pixmap, &art);
            draw_cover(&mut pixmap, p, cx + PAD, cy + ART_Y, inner(), ART_H, mask.as_ref());
        }
        None => fill_path(&mut pixmap, &art, rgb(RAISED), None),
    }
    let (fx, fy) = (cx + FACE_X, cy + FACE_Y);
    fill_path(&mut pixmap, &rounded(fx, fy + FACE_DEPTH, FACE, FACE, FACE_R), rgb(YELLOW_BASE), None);
    let tile = rounded(fx, fy, FACE, FACE, FACE_R);
    fill_path(&mut pixmap, &tile, rgb(IVORY), None);
    if let Some(p) = pictures.get(&text(spec, "face")) {
        let mask = clip_of(&pixmap, &tile);
        draw_cover(&mut pixmap, p, fx, fy, FACE, FACE, mask.as_ref());
    }
    let room = CARD_W - PAD - NAME_X;
    let (nf, name) = fitted(&fonts, &text(spec, "name"), NAME, 28., room, true);
    put(&mut pixmap, &fonts, nf, &name, rgb(TEXT), cx + NAME_X, cy + NAME_Y);
    let (sf, sub) = fitted(&fonts, &text(spec, "sub"), SUB, 20., room, false);
    put(&mut pixmap, &fonts, sf, &sub, rgb(MUTED), cx + NAME_X, cy + SUB_Y);

    // The player type, its mark before it.
    let (mx, my) = (cx + PAD + 8., cy + TYPE_Y + (TYPE * LINE - MARK) / 2.);
    let mark = text(spec, "mark");
    match mark_svg(&mark) {
        Some(svg) => draw_svg(&mut pixmap, svg, Some(rgb(YELLOW)), mx, my, MARK),
        None => {
            let r = MARK / 2.;
            fill_path(&mut pixmap, &PathBuilder::from_circle(mx + r, my + r, r), rgb(YELLOW), None);
            fill_path(&mut pixmap, &PathBuilder::from_circle(mx + r * 1.45, my + r * 0.7, r * 0.86), rgb(BODY), None);
        }
    }
    let tx = mx + MARK + 20.;
    let (pf, persona) = fitted(&fonts, &text(spec, "persona"), TYPE, 32., cx + CARD_W - PAD - tx, true);
    put(&mut pixmap, &fonts, pf, &persona, rgb(YELLOW), tx, cy + TYPE_Y + (TYPE - pf.size) * LINE / 2.);

    // The month's hours.
    let (gf, big) = fitted(&fonts, &text(spec, "big"), BIG, 80., inner(), true);
    put(&mut pixmap, &fonts, gf, &big, rgb(TEXT), cx + PAD - 6., cy + BIG_Y + (BIG - gf.size) * LINE / 2.);

    // Three figures along the foot.
    let stats: Vec<&Value> = spec.get("stats").and_then(Value::as_array).map(|a| a.iter().take(3).collect()).unwrap_or_default();
    for (i, s) in stats.iter().enumerate() {
        let (x, w) = stat_box(i);
        let (x, y) = (cx + x, cy + STAT_Y);
        fill_path(&mut pixmap, &rounded(x, y, w, STAT_H, STAT_R), rgb(RAISED), None);
        let (vf, value) = fitted(&fonts, &text(s, "value"), STAT_VALUE, 30., w - 48., true);
        put(&mut pixmap, &fonts, vf, &value, rgb(TEXT), x + 26., y + 22. + (STAT_VALUE - vf.size) * LINE / 2.);
        let (lf, label) = fitted(&fonts, &text(s, "label"), STAT_LABEL, 18., w - 50., false);
        put(&mut pixmap, &fonts, lf, &label, rgb(MUTED), x + 28., y + 96.);
    }
    pixmap.encode_png().map_err(|e| Fail::other(format!("Recap card: {e}")))
}

/// Draws the card for a check of how it looks: `bloxkeep-ui --recap-card <spec.json> --out <out.png>`.
#[allow(dead_code)]
pub fn check(spec_file: &str, out: &str) -> Res<()> {
    let spec: Value = serde_json::from_str(&std::fs::read_to_string(spec_file).map_err(|e| Fail::other(e.to_string()))?)
        .map_err(|e| Fail::other(e.to_string()))?;
    let png = render(&spec, &Cancel::new())?;
    std::fs::write(out, png).map_err(|e| Fail::other(e.to_string()))
}
