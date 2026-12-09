// The month's Recap as a picture to keep or share, the page's last card (recap_shape lays it out for both): the
// accounts as round busts as big as their hours, the month's hours huge and the three games played most. Drawn
// off-screen with tiny-skia, the app's own font (Be Vietnam Pro; Windows' fonts for any letter it lacks), written out
// as PNG. The page gives the words, already in the language shown, and the theme's colours.
use std::collections::HashMap;

use serde_json::Value;
use tiny_skia::{FilterQuality, PathBuilder, Pixmap, PixmapPaint, Transform};

use crate::core::base::{Cancel, Fail, Res};
use crate::core::summary_card::{Fonts, Rgb, TextFont, clip_of, decode, draw_text, fill_path, fill_rect, fit, fonts_with, load_avatar, measure, regular, rounded, semibold};
use crate::recap_shape::*;

const REGULAR: &[u8] = include_bytes!("../../assets/fonts/BeVietnamPro-Medium.ttf");
const BOLD: &[u8] = include_bytes!("../../assets/fonts/BeVietnamPro-Bold.ttf");
const LOGO: &[u8] = include_bytes!("../../assets/logo.svg");

fn colour(v: &Value, key: &str, or: Rgb) -> Rgb {
    let text = v.pointer(&format!("/colors/{key}")).and_then(Value::as_str).unwrap_or_default();
    let hex = text.trim_start_matches('#');
    if hex.len() != 6 {
        return or;
    }
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    match (part(0), part(2), part(4)) {
        (Some(r), Some(g), Some(b)) => Rgb { r, g, b },
        _ => or,
    }
}

fn rgb(v: u32) -> Rgb {
    Rgb { r: (v >> 16 & 255) as u8, g: (v >> 8 & 255) as u8, b: (v & 255) as u8 }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Rgb { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b) }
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

fn cut(fonts: &Fonts, f: TextFont, text: &str, room: f32) -> String {
    fit(fonts, text, f, room + f.size / 6.)
}


/// The picture of `spec` (see pages/recap.rs `card_spec`) as PNG bytes.
pub fn render(spec: &Value, ct: &Cancel) -> Res<Vec<u8>> {
    let list = |key: &str| -> Vec<&Value> { spec.get(key).and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default() };
    let people = list("faces");
    let games: Vec<&Value> = list("games").into_iter().take(3).collect();
    // Every picture asked for, fetched first (Roblox's own picture servers only: load_avatar).
    let mut pictures: HashMap<String, Pixmap> = HashMap::new();
    let wanted = games.iter().map(|g| text(g, "icon")).chain(people.iter().flat_map(|a| [text(a, "picture"), text(a, "avatarUrl")]));
    for url in wanted.filter(|u| !u.is_empty()) {
        if !pictures.contains_key(&url)
            && let Some(picture) = load_avatar(&url, ct).and_then(|bytes| decode(&bytes))
        {
            pictures.insert(url, picture);
        }
    }
    ct.check()?;
    let fonts = fonts_with(REGULAR, BOLD)?;
    let ground = colour(spec, "ground", Rgb { r: 0x10, g: 0x0f, b: 0x16 });
    let deep = colour(spec, "deep", Rgb { r: 0x6d, g: 0x4d, b: 0xff });
    let light = colour(spec, "light", mix(deep, Rgb { r: 255, g: 255, b: 255 }, 0.5));
    let ink = colour(spec, "ink", mix(deep, Rgb { r: 10, g: 10, b: 15 }, 0.85));
    let white = Rgb { r: 255, g: 255, b: 255 };
    let yellow = rgb(YELLOW);
    let mut pixmap = Pixmap::new(W as u32, H as u32).ok_or_else(|| Fail::other("Recap card: no bitmap"))?;
    fill_rect(&mut pixmap, 0., 0., W, H, ground, None);
    let inner = W - 2. * PAD;
    let circle = |x: f32, y: f32, r: f32| PathBuilder::from_circle(x, y, r);

    // Studs in rows over the top, fading as they go down.
    let cols = (W / STUD_STEP).floor() as usize;
    let x0 = (W - (cols - 1) as f32 * STUD_STEP) / 2.;
    for row in 0.. {
        let y = STUD_STEP / 2. + row as f32 * STUD_STEP;
        let a = 0.2 * (1. - y / STUDS_TO).max(0.).powf(1.4);
        if a < 0.02 {
            break;
        }
        for i in 0..cols {
            let x = x0 + i as f32 * STUD_STEP;
            fill_path(&mut pixmap, &circle(x, y, STUD / 2.), mix(ground, light, a), None);
            fill_path(&mut pixmap, &circle(x, y, STUD / 2. - 2.), mix(ground, light, a * 0.5), None);
        }
    }

    // The head: Bloxkeep's mark and name and RECAP at the left, the month in its frame at the right.
    let head_f = semibold(HEAD);
    let ty = HEAD_Y + (HEAD_H - HEAD * LINE) / 2.;
    draw_svg(&mut pixmap, LOGO, None, PAD, HEAD_Y + (HEAD_H - 44.) / 2., 44.);
    let brand = text(spec, "brand");
    let bx = PAD + 44. + 12.;
    put(&mut pixmap, &fonts, head_f, &brand, white, bx, ty);
    let tag_x = bx + width(&fonts, head_f, &brand) + 12.;
    let tag = text(spec, "tag");
    put(&mut pixmap, &fonts, head_f, &tag, light, tag_x, ty);
    let month_f = semibold(24.);
    let month = cut(&fonts, month_f, &text(spec, "month"), W - PAD - 28. - (tag_x + width(&fonts, head_f, &tag) + 24.));
    let mw = width(&fonts, month_f, &month) + 28.;
    let (mx, my, mh) = (W - PAD - mw, HEAD_Y + 2., HEAD_H - 4.);
    fill_path(&mut pixmap, &rounded(mx, my, mw, mh, 6.), light, None);
    fill_path(&mut pixmap, &rounded(mx + 2., my + 2., mw - 4., mh - 4., 4.), ground, None);
    put(&mut pixmap, &fonts, month_f, &month, light, mx + 14., my + (mh - 24. * LINE) / 2.);

    // The busts, each with its tag.
    let shares: Vec<f32> = people.iter().map(|a| a.get("share").and_then(Value::as_f64).unwrap_or(0.) as f32).collect();
    let spots = faces(&shares);
    for (i, (f, a)) in spots.iter().zip(&people).enumerate() {
        let r = f.d / 2.;
        fill_path(&mut pixmap, &circle(f.x, f.y, r), rgb(CIRCLES[i % CIRCLES.len()]), None);
        let pic = [text(a, "picture"), text(a, "avatarUrl")].into_iter().find_map(|u| pictures.get(&u));
        if let Some(p) = pic {
            let mask = clip_of(&pixmap, &circle(f.x, f.y, r));
            draw_cover(&mut pixmap, p, f.x - r, f.y - r, f.d, f.d, mask.as_ref());
        }
    }
    for (f, a) in spots.iter().zip(&people) {
        let (name_f, hours_f) = (semibold(TAG), regular(TAG_HOURS));
        let hours = text(a, "hours");
        let name = cut(&fonts, name_f, &text(a, "name"), f.tag - 24.);
        let pw = 24. + width(&fonts, name_f, &name).max(width(&fonts, hours_f, &hours));
        let (px, py) = (f.x - pw / 2., tag_top(f));
        fill_rect(&mut pixmap, px + 4., py + 4., pw, TAG_H, deep, None);
        fill_rect(&mut pixmap, px, py, pw, TAG_H, light, None);
        let y = py + (TAG_H - (TAG + TAG_HOURS) * LINE) / 2.;
        put(&mut pixmap, &fonts, name_f, &name, ink, px + 12., y);
        put(&mut pixmap, &fonts, hours_f, &hours, mix(light, ink, 0.62), px + 12., y + TAG * LINE);
    }
    let more = spec.get("more").and_then(Value::as_u64).unwrap_or(0);
    if more > 0 {
        let (cx, cy, r) = (W - PAD - MORE_D / 2., MORE_Y + MORE_D / 2., MORE_D / 2.);
        fill_path(&mut pixmap, &circle(cx, cy, r), light, None);
        fill_path(&mut pixmap, &circle(cx, cy, r - 2.), ground, None);
        let f = semibold(30.);
        let words = format!("+{more}");
        put(&mut pixmap, &fonts, f, &words, light, cx - width(&fonts, f, &words) / 2., cy - 30. * LINE / 2.);
    }

    // The words over the figure, the figure (the month's hours) and its unit on the same line, and what is under them.
    let kf = semibold(KICKER);
    fill_rect(&mut pixmap, PAD, KICKER_Y + (KICKER * LINE - 12.) / 2., 12., 12., yellow, None);
    put(&mut pixmap, &fonts, kf, &cut(&fonts, kf, &text(spec, "kicker"), inner - 24.), yellow, PAD + 24., KICKER_Y);
    let value = text(spec, "value");
    let vx = PAD - 8.;
    put(&mut pixmap, &fonts, semibold(VALUE), &value, yellow, vx, VALUE_Y);
    let ux = vx + width(&fonts, semibold(VALUE), &value) + 18.;
    put(&mut pixmap, &fonts, semibold(UNIT), &cut(&fonts, semibold(UNIT), &text(spec, "unit"), W - PAD - ux), white, ux, VALUE_Y + VALUE - UNIT);
    let change = text(spec, "change");
    let cf = semibold(26.);
    let chip_w = if change.is_empty() { 0. } else { width(&fonts, cf, &change) + 24. };
    let sf = regular(SUB);
    let sub = cut(&fonts, sf, &text(spec, "sub"), inner - if chip_w > 0. { chip_w + 14. } else { 0. });
    put(&mut pixmap, &fonts, sf, &sub, mix(ground, white, 0.84), PAD, SUB_Y + (CHIP_H - SUB * LINE) / 2.);
    if chip_w > 0. {
        let x = PAD + width(&fonts, sf, &sub) + 14.;
        fill_rect(&mut pixmap, x, SUB_Y, chip_w, CHIP_H, yellow, None);
        put(&mut pixmap, &fonts, cf, &change, Rgb { r: 10, g: 10, b: 15 }, x + 12., SUB_Y + (CHIP_H - 26. * LINE) / 2.);
    }

    // The games played most: the rank's tag on the row's top edge, the row filled as far as its share of the hours,
    // its icon, name and hours.
    for (i, g) in games.iter().enumerate() {
        let top = row_top(i);
        let rf = semibold(20.);
        let rank = text(g, "rank");
        fill_rect(&mut pixmap, PAD, top - RANK_H, width(&fonts, rf, &rank) + 20., RANK_H, light, None);
        put(&mut pixmap, &fonts, rf, &rank, ink, PAD + 10., top - RANK_H + (RANK_H - 20. * LINE) / 2.);
        fill_rect(&mut pixmap, PAD + SHADOW, top + SHADOW, inner, ROW_H, deep, None);
        fill_rect(&mut pixmap, PAD, top, inner, ROW_H, light, None);
        fill_rect(&mut pixmap, PAD + ROW_LINE, top + ROW_LINE, inner - 2. * ROW_LINE, ROW_H - 2. * ROW_LINE, ground, None);
        let share = g.get("share").and_then(Value::as_f64).unwrap_or(0.) as f32;
        fill_rect(&mut pixmap, PAD + ROW_LINE, top + ROW_LINE, (inner - 2. * ROW_LINE) * share, ROW_H - 2. * ROW_LINE, mix(ground, light, 0.14), None);
        let ix = PAD + ROW_LINE + 14.;
        let iy = top + (ROW_H - ICON) / 2.;
        let icon_path = rounded(ix, iy, ICON, ICON, 12.);
        match pictures.get(&text(g, "icon")) {
            Some(p) => {
                let mask = clip_of(&pixmap, &icon_path);
                draw_cover(&mut pixmap, p, ix, iy, ICON, ICON, mask.as_ref());
            }
            None => fill_path(&mut pixmap, &icon_path, mix(ground, white, 0.2), None),
        }
        let f = semibold(ROW);
        let hours = text(g, "hours");
        let hw = width(&fonts, f, &hours);
        let right = W - PAD - ROW_LINE - 24.;
        let y = top + (ROW_H - ROW * LINE) / 2.;
        put(&mut pixmap, &fonts, f, &hours, light, right - hw, y);
        let nx = ix + ICON + 18.;
        put(&mut pixmap, &fonts, f, &cut(&fonts, f, &text(g, "name"), right - hw - 18. - nx), white, nx, y);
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
