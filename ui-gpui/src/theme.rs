// Bloxkeep 1.1's look (layout C,; surfaces and type reworked after a user found the neutral greys flat and small next
// to the old page): blue-slate surfaces in clear layers (the ground darkest, a panel a step up, a card a step above
// that, each step one you can see), the old page's type scale, the face yellow on the main button of a place and on
// whatever is chosen. Colours reworked: the surfaces keep their
// clear steps but lose their blue (charcoal, not slate) and their hairlines go fainter; the words are ivory, not
// blue-white; the face is a soft gold, not the logo's full yellow (that stays the logo's own), kept for a place's one
// main action and a switch that is on: what is merely chosen (the rail's place, a filter, a segment) is a light pill,
// not a yellow one; and the state colours are a shade quieter. The same evening (owner, on that build: "trông app nhợt
// nhạt"): the soft gold, ivory words and quiet states together washed the page out. Kept: charcoal with no blue, the
// face only on a place's one main action, the chosen thing a neutral pill. Back to full strength: the ground deeper
// and the steps wider, the words near white, the face a full gold, the state colours vivid.
use gpui_kit::{Hsla, Rgba, rgb};

// Dark's grounds, a step lighter each: the window, a panel on it, a block on the panel, a block on that. Graphite, and
// the words ivory: near black under near white tires the eyes and leaves no room for the steps between. Black stays a
// theme of its own.
pub const GROUND: u32 = 0x1c1d20;
pub const PANEL: u32 = 0x25262a;
pub const RAISED: u32 = 0x303136;
pub const RAISED_2: u32 = 0x3b3d43;
pub const TEXT: u32 = 0xecebe8;
pub const TEXT_2: u32 = 0xc6c4bf;
/// Meta text (times, "played 12 h"). As light as the old page's (#969cad there, neutral here): the first pick
/// (#86868d) left most of a screen's words dim.
pub const MUTED: u32 = 0xa19f99;
pub const DIM: u32 = 0x75736e;
pub const FACE: u32 = 0xf6c63a;
pub const FACE_HI: u32 = 0xffd75e;
/// The base a yellow block stands on (the main button's, pressed down onto it).
pub const FACE_BASE: u32 = 0x9a7a12;
pub const INK: u32 = 0x171200;
pub const OK: u32 = 0x3ddc84;
pub const WARN: u32 = 0xffab3d;
/// Online on Roblox (its site or app), not playing: the dot on an account's face.
pub const ONLINE: u32 = 0x5aa2ff;
pub const BAD: u32 = 0xff6257;
pub const WHITE: u32 = 0xffffff;
/// The rail's own ground, a shade off the window's, and the hairline around panels and between parts.
pub const RAIL_BG: u32 = 0x1f2024;
pub const LINE: u32 = 0x45474e;
/// A text box's ground: a shade below what it sits on, so it reads as a place to type.
pub const INSET: u32 = 0x1f2023;
/// The face yellow pressed.
pub const FACE_DOWN: u32 = 0xdcae22;
/// A switch's knob while it is off (on, it is the ink on the yellow).
pub const KNOB: u32 = 0xd4d2cc;
/// Black, the same on every theme: what a block's base is darkened toward (kit::base_of), never a ground of its own.
pub const SHADE: u32 = 0x000000;

/// The fonts to choose from (Settings › Appearance): a family's name and its files' (assets/fonts/<file>-<weight>.ttf).
/// Bloxkeep's own is the first; a choice is kept by its place here, so new ones go at the end.
pub const FONTS: &[(&str, &str)] = &[
    ("Be Vietnam Pro", "BeVietnamPro"),
    ("Inter", "Inter"),
    ("Geist", "Geist"),
    ("Google Sans Flex", "GoogleSansFlex"),
    ("Nunito", "Nunito"),
    ("Roboto Flex", "RobotoFlex"),
];

/// The font in use.
pub fn font_name() -> &'static str {
    FONTS.get(usize::from(reading().font)).unwrap_or(&FONTS[0]).0
}

thread_local! {
    /// The fonts read from their files so far, by their place in `FONTS`.
    static FONTS_IN: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// A font's files read in, once: Bloxkeep's own and the chosen one as the app starts, another when it is chosen.
pub fn load_font(n: usize, cx: &gpui_kit::App) {
    let Some((_, file)) = FONTS.get(n) else { return };
    if FONTS_IN.with(|f| f.replace(f.get() | 1 << n)) & (1 << n) != 0 {
        return;
    }
    let Some(assets) = ASSETS.get() else { return };
    let files = ["Regular", "Medium", "SemiBold", "Bold"]
        .iter()
        .filter_map(|w| std::fs::read(assets.join(format!("fonts/{file}-{w}.ttf"))).ok())
        .map(std::borrow::Cow::Owned)
        .collect::<Vec<_>>();
    cx.text_system().add_fonts(files).ok();
}

/// Where the font files are (`load_fonts`).
static ASSETS: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// The fonts a program of Bloxkeep's needs as it starts.
pub fn load_fonts(assets: &std::path::Path, cx: &gpui_kit::App) {
    let _ = ASSETS.set(assets.to_path_buf());
    load_font(0, cx);
    load_font(usize::from(reading().font), cx);
}

/// The app's font, and for Japanese, Korean, Thai and Lao the Windows font made for that language for the characters
/// it lacks: Windows' own fallback goes by the PC's region, so a Vietnamese or English PC drew Japanese
/// kanji in a Chinese font's shapes. Set at each window's root (and on tooltips, drawn apart from it).
pub fn ui_font() -> gpui_kit::Font {
    let mut f = gpui_kit::font(font_name());
    let list: &[&str] = match crate::lang::cur().code {
        "ja" => &["Yu Gothic UI", "Meiryo UI", "Meiryo"],
        "ko" => &["Malgun Gothic"],
        "th" => &["Leelawadee UI"],
        "lo" => &["Leelawadee UI", "Lao UI"],
        _ => &[],
    };
    if !list.is_empty() {
        f.fallbacks = Some(gpui_kit::FontFallbacks::from_fonts(list.iter().map(|s| s.to_string()).collect()));
    }
    f
}

/// The frame: the icon rail, the gap between panels, the accounts column, a panel's inner padding.
pub const RAIL: f32 = 68.;
/// The top bar's height (it is the window's title bar too).
pub const TOP: f32 = 52.;
pub const GAP: f32 = 12.;
pub const SIDE: f32 = 300.;
pub const PAD: f32 = 16.;
/// A page's left and right margin inside its panel, the same on every page and every Roblox tab part (they were 20
/// on some, 24 on others).
pub const PAGE_X: f32 = 24.;
/// Below this width the accounts column folds away; a strip on top of the place then says who dropped.
pub const NARROW: f32 = 1080.;

/// Type sizes, px: the old page's scale (app.css --fs-2..5: 12 meta, 13 body, 14 a row's main words, 15 sections
/// and big buttons), then the figures and titles. The first scale here (11 / 12.5 / 14 / 22) read small and thin
/// next to the old page at a user's window size.
pub const T_XS: f32 = 11.;
pub const T_S: f32 = 12.;
pub const T_M: f32 = 13.;
pub const T_L: f32 = 14.;
pub const T_H: f32 = 15.;
/// A section's title on a page ("Needs a look", "Not open"), and a group's own name over its tiles (a game's).
pub const T_SEC: f32 = 16.;
pub const T_GROUP: f32 = 18.;
pub const T_FIG: f32 = 22.;
pub const T_TITLE: f32 = 30.;
pub const T_STAGE: f32 = 28.;

/// Corners, px: tags, key caps and tick boxes; controls; tiles and rows; cards and menus; panels. (A box inside
/// another takes the outer one's less the gap between them: `R_S - 2.`. A bar's ends are half its thickness.)
pub const R_XS: f32 = 5.;
pub const R_S: f32 = 8.;
pub const R_M: f32 = 10.;
pub const R_L: f32 = 12.;
pub const R_PANEL: f32 = 16.;
/// A page's big blocks (the profile's header and its song): rounder than its small cards.
pub const R_HERO: f32 = 22.;

/// A control's height, px: inside a list's row; toolbars, chips and menu rows; buttons and text boxes; a page's one
/// main button.
pub const H_S: f32 = 28.;
pub const H_M: f32 = 32.;
pub const H_L: f32 = 36.;
pub const H_XL: f32 = 44.;

// ───────────────────────── the theme in use ─────────────────────────
//
// The colours above are Dark's, Bloxkeep 1.1's own look. Every other theme is the web page's (app.css, resolved into
// theme_table.rs): `c(GROUND)` and the rest look up the theme in use, keyed by the constant's value
// (no two constants share one). A picture theme (a scene behind the window) has see-through panels over it; the
// picture itself is scene.rs's.

/// The slots a theme fills, in this order (WHITE is not one: `ca(WHITE, a)` below a half is the theme's tint).
const SLOTS: [u32; 21] = [GROUND, PANEL, RAISED, RAISED_2, TEXT, TEXT_2, MUTED, DIM, FACE, FACE_HI, FACE_BASE, INK, OK, WARN, ONLINE, BAD, RAIL_BG, LINE, INSET, FACE_DOWN, KNOB];

fn slot(hex: u32) -> Option<usize> {
    Some(match hex {
        GROUND => 0,
        PANEL => 1,
        RAISED => 2,
        RAISED_2 => 3,
        TEXT => 4,
        TEXT_2 => 5,
        MUTED => 6,
        DIM => 7,
        FACE => 8,
        FACE_HI => 9,
        FACE_BASE => 10,
        INK => 11,
        OK => 12,
        WARN => 13,
        ONLINE => 14,
        BAD => 15,
        RAIL_BG => 16,
        LINE => 17,
        INSET => 18,
        FACE_DOWN => 19,
        KNOB => 20,
        _ => return None,
    })
}

/// The web tokens theme_table.rs keeps, by place (the order its rows keep).
mod web {
    pub const BG: usize = 0;
    pub const BG_2: usize = 1;
    pub const SURFACE: usize = 2;
    pub const SURFACE_2: usize = 3;
    pub const SURFACE_3: usize = 4;
    pub const RAISED: usize = 5;
    pub const FIELD: usize = 6;
    pub const LINE_2: usize = 8;
    pub const TEXT: usize = 9;
    pub const TEXT_2: usize = 10;
    pub const MUTED: usize = 11;
    pub const DIM: usize = 12;
    pub const ACCENT: usize = 13;
    pub const ACCENT_HOVER: usize = 14;
    pub const ACCENT_INK: usize = 15;
    pub const OK: usize = 16;
    pub const WARN: usize = 17;
    pub const ONLINE: usize = 18;
    pub const BAD: usize = 19;
    pub const KNOB: usize = 20;
    pub const N: usize = 21;
}

/// What is behind the window on a picture theme: the file (a scene's name, or the custom theme's "user/…" picture; empty
/// for a video, which plays in its place: `video`), the colour under it, a veil over it, how much it is blurred (logical px), the
/// theme's wash over all of it, and what the panels show of it (the web's backdrop-filter: blur in logical px and
/// saturate, 1 = as is; None: the picture as it is).
#[derive(Clone, Debug, PartialEq)]
pub struct Backdrop {
    pub file: String,
    pub under: Hsla,
    pub veil: Option<Hsla>,
    pub blur: f32,
    pub wash: Hsla,
    pub frost: Option<(f32, f32)>,
    /// A video instead of a picture (the custom theme's "user/…" .mp4 or .webm): played behind the page (scene.rs).
    pub video: Option<String>,
}

#[derive(Clone)]
pub struct Palette {
    slots: [Hsla; 21],
    tint: Hsla,
    pub dark: bool,
    pub backdrop: Option<Backdrop>,
    /// Its quiet and coloured words were made to read on the glass the picture gives (`fit_glass`); a theme without a
    /// picture is fitted as it is built.
    fitted: bool,
}

impl Palette {
    /// Dark: the constants as they are.
    fn own() -> Palette {
        #[allow(unused_mut)]
        let mut slots: [Hsla; 21] = SLOTS.map(|h| rgb(h).into());
        // BLOXKEEP_SHOT_TONES="ground=0c0d10,panel=121317,…": a hidden shot of Dark with other grounds and words, to
        // lay candidates side by side before any is taken.
        #[cfg(feature = "shot")]
        if let Ok(list) = std::env::var("BLOXKEEP_SHOT_TONES") {
            for part in list.split(',') {
                let Some((k, v)) = part.split_once('=') else { continue };
                let i = match k.trim() {
                    "ground" => 0,
                    "panel" => 1,
                    "raised" => 2,
                    "raised2" => 3,
                    "text" => 4,
                    "text2" => 5,
                    "muted" => 6,
                    "dim" => 7,
                    "rail" => 16,
                    "line" => 17,
                    "inset" => 18,
                    _ => continue,
                };
                if let Ok(h) = u32::from_str_radix(v.trim(), 16) {
                    slots[i] = rgb(h).into();
                }
            }
        }
        let under_panel = over(slots[1], slots[0]);
        let grounds = [under_panel, over(slots[2], under_panel)];
        fit_words(&mut slots, &grounds);
        Palette { slots, tint: rgb(WHITE).into(), dark: true, backdrop: None, fitted: true }
    }

    /// A colour of this palette (for a theme's preview tile, drawn in its own colours).
    pub fn get(&self, hex: u32) -> Hsla {
        slot(hex).map(|i| self.slots[i]).unwrap_or_else(|| rgb(hex).into())
    }
    /// The colour of its hairlines and faint grounds (`ca(WHITE, a)` under a half), without its strength.
    pub fn tint(&self) -> Hsla {
        Hsla { a: 1., ..self.tint }
    }
}

thread_local! {
    static PAL: std::cell::RefCell<Palette> = std::cell::RefCell::new(Palette::own());
    /// The theme shown (its id, and the custom theme's look when it is that one): a state that says the same changes nothing.
    static SHOWN: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Local accessibility preferences follow this PC, independently of imported themes.
/// Opacity 0 means follow the theme. Dynamic backgrounds get a stable contrast floor.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Reading {
    pub focus: bool,
    pub size: u8,
    pub bold: bool,
    pub panel: u8,
    pub cards: u8,
    pub rail: u8,
    pub still_gif: bool,
    /// Its place in `FONTS`.
    pub font: u8,
}

thread_local! {
    static READING: std::cell::Cell<Reading> = std::cell::Cell::new({
        let kept: Reading = crate::prefs::get("reading").and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        // BLOXKEEP_SHOT_FONT=<n>: a hidden shot in that font.
        #[cfg(feature = "shot")]
        let kept = Reading { font: std::env::var("BLOXKEEP_SHOT_FONT").ok().and_then(|v| v.parse().ok()).unwrap_or(kept.font), ..kept };
        kept
    });
}

pub fn reading() -> Reading {
    READING.with(|v| v.get())
}

pub fn save_reading(prefs: Reading) {
    READING.with(|v| v.set(prefs));
    crate::prefs::set("reading", serde_json::json!(prefs));
}

pub fn card_opacity() -> Option<f32> {
    let r = reading();
    if !r.focus && r.cards == 0 { return None; }
    PAL.with(|p| p.borrow().backdrop.as_ref().map(|_| {
        if r.focus { 0.96 } else { f32::from(r.cards.min(100)) * 0.01 }
    }))
}

fn adjust_reading(p: &mut Palette) {
    let r = reading();
    let dark = p.dark;
    let text = if dark { 0xffffff } else { 0x0a1020 };
    if r.focus {
        p.slots[4] = rgb(text).into();
        p.slots[5] = rgb(if dark { 0xeff3fc } else { 0x181f30 }).into();
        p.slots[6] = rgb(if dark { 0xd5ddef } else { 0x344058 }).into();
        p.slots[7] = rgb(if dark { 0xbac4d9 } else { 0x44516b }).into();
    }
    let Some(b) = p.backdrop.as_mut() else { return };
    let dynamic = b.video.is_some() || following_wallpaper_engine() && showing_custom();
    if r.focus {
        b.wash.a = b.wash.a.max(0.55);
    }
    if dynamic {
        // Keep the text stable over motion. Use the brightest/darkest possible frame
        // instead of recolouring every glyph as a highlight passes behind the page.
        let extreme: Hsla = rgb(if dark { 0xffffff } else { 0 }).into();
        let mut wash = b.wash;
        while wash.a < 0.94 && contrast(p.slots[4], over(wash, extreme)) < 3.0 {
            wash.a = (wash.a + 0.04).min(0.94);
        }
        b.wash = wash;
    }
    for (i, setting) in [(1, r.panel), (16, r.rail)] {
        if setting > 0 { p.slots[i].a = f32::from(setting.min(100)) / 100.; }
        if r.focus { p.slots[i].a = p.slots[i].a.max(0.93); }
        if dynamic {
            let wall = over(b.wash, rgb(if dark { 0xffffff } else { 0 }).into());
            while p.slots[i].a < 0.98 && contrast(p.slots[5], over(p.slots[i], wall)) < 4.5 {
                p.slots[i].a = (p.slots[i].a + 0.04).min(0.98);
            }
        }
    }
    if dynamic {
        let wall = over(b.wash, rgb(if dark { 0xffffff } else { 0 }).into());
        let pane = over(p.slots[1], wall);
        let grounds = [pane, over(p.slots[2], pane)];
        fit_words(&mut p.slots, &grounds);
        p.fitted = true;
    }
}

pub fn c(hex: u32) -> Hsla {
    // (Glass on the blocks only: the panels and the rail are clear, the picture shows sharp between the blocks.)
    if (hex == PANEL || hex == RAIL_BG) && BLOCKS.with(|b| b.get()) {
        return Hsla { a: 0., ..PAL.with(|p| p.borrow().slots[slot(hex).unwrap_or(0)]) };
    }
    match slot(hex) {
        Some(i) => PAL.with(|p| p.borrow().slots[i]),
        None => rgb(hex).into(),
    }
}

thread_local! {
    /// Glass on the blocks only, for this frame (`set_glass_blocks`).
    static BLOCKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The picture theme in use is shown with glass on its blocks only (Settings > Appearance; a hidden shot:
/// BLOXKEEP_SHOT_GLASS=blocks). Worked out once a frame by the window (`set_glass_blocks`).
pub fn glass_blocks() -> bool {
    BLOCKS.with(|b| b.get())
}

/// The picture themes shown with glass on the blocks until the person sets the switch.
pub const GLASS_FIRST: [&str; 2] = ["sunset", "aurora"];

/// Glass on the blocks only is asked for (the switch, whatever the picture lets it do). Until the person sets the
/// switch it is on with Sunset, the default theme, and Aurora (2026-11-19: "aurora theme cũng đẹp nha, nên đưa nó vào
/// dạng đặc biệt"), off with every other.
pub fn glass_blocks_asked() -> bool {
    let asked = crate::prefs::get("glassBlocks").and_then(|v| v.as_bool()).unwrap_or_else(|| SHOWN.with(|s| GLASS_FIRST.iter().any(|t| s.borrow().starts_with(&format!("{t}|")))));
    #[cfg(feature = "shot")]
    let asked = asked || std::env::var("BLOXKEEP_SHOT_GLASS").is_ok_and(|v| v == "blocks");
    asked
}

/// `carries_words`: the words outside the blocks read on the picture itself (scene::carries_words). Where they don't
/// (white words on a sunlit wallpaper; a screenshot), the panels keep their glass.
pub fn set_glass_blocks(carries_words: bool) {
    BLOCKS.with(|b| b.set(!reading().focus && glass_blocks_asked() && frosted() && carries_words));
}

/// A colour at `a`. White under a half is a faint ground or hairline: the theme's tint (dark on a light theme).
pub fn ca(hex: u32, a: f32) -> Hsla {
    if hex == WHITE && a < 0.5 {
        let mut t = PAL.with(|p| p.borrow().tint);
        t.a = a;
        return t;
    }
    let mut h = c(hex);
    h.a *= a;
    h
}

/// The theme in use is a light one.
pub fn light() -> bool {
    PAL.with(|p| !p.borrow().dark)
}

/// The picture behind the window, when the theme has one.
pub fn backdrop() -> Option<Backdrop> {
    PAL.with(|p| p.borrow().backdrop.clone())
}

fn hx((rgb_, a): (u32, f32)) -> Hsla {
    let mut h: Hsla = rgb(rgb_).into();
    h.a = a;
    h
}

/// `top` laid over `under` (straight alpha).
pub fn over(top: Hsla, under: Hsla) -> Hsla {
    let (t, u) = (top.to_rgb(), under.to_rgb());
    let a = t.a + u.a * (1. - t.a);
    if a <= 0. {
        return Hsla::transparent_black();
    }
    let ch = |x: f32, y: f32| (x * t.a + y * u.a * (1. - t.a)) / a;
    Rgba { r: ch(t.r, u.r), g: ch(t.g, u.g), b: ch(t.b, u.b), a }.into()
}

/// How light a colour looks (CIE L*, 0 to 100).
pub fn lightness(h: Hsla) -> f32 {
    let c = h.to_rgb();
    let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let y = 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
    if y > 0.008856 { 116. * y.cbrt() - 16. } else { 903.3 * y }
}

/// `block` at least `step` L* away from what it stands on: left as it is when it already is, else made lighter
/// (`lighter`) or darker a little at a time, keeping its hue. (The other way when it runs out of room.)
fn apart(block: Hsla, on: Hsla, step: f32, lighter: bool) -> Hsla {
    let base = lightness(Hsla { a: 1., ..on });
    let far = |h: Hsla| (lightness(Hsla { a: 1., ..h }) - base).abs() >= step;
    if far(block) {
        return block;
    }
    for way in [lighter, !lighter] {
        let mut h = block;
        for _ in 0..24 {
            h.l = (h.l + if way { 0.006 } else { -0.006 }).clamp(0., 1.);
            if far(h) {
                return h;
            }
        }
    }
    block
}

fn darker(h: Hsla, by: f32) -> Hsla {
    over(hx((0x000000, by)), h)
}

/// A theme's slots from its web tokens: see-through panels over a picture (frosted as the web page's were, scene.rs
/// draws that; at least 72 % thick where the web left the picture sharp), solid ones laid over the ground otherwise.
fn build(dark: bool, w: &[(u32, f32); web::N], tint: u32, picture: Option<(String, Hsla, Option<Hsla>, f32, Option<(f32, f32)>)>) -> Palette {
    let v = |i: usize| hx(w[i]);
    let mut s = Palette::own().slots;
    let (ground, panel, rail, raised, raised_2);
    let backdrop = match picture {
        Some((file, under, veil, blur, frost)) => {
            let under = Hsla { a: 1., ..under };
            // Frosted glass lets the picture show (2026-12-11, owner: the picture was all but hidden): the wash over
            // the whole window at 35 % of the web page's, the panels at 55 % of theirs and frosted less. Where the
            // picture behind a panel is too busy for its words, scene::reading_veil still thickens it just enough.
            let thin = |h: Hsla, by: f32| if frost.is_some() { Hsla { a: h.a * by, ..h } } else { h };
            let wash = thin(v(web::BG), 0.35);
            let frost = frost.map(|(r, sat)| (r * 0.6, sat));
            let base = over(wash, over(veil.unwrap_or(Hsla::transparent_black()), under));
            let floor = if frost.is_some() { 0. } else { 0.72 };
            let thick = |h: Hsla| Hsla { a: h.a.max(floor), ..h };
            ground = base;
            panel = thick(thin(v(web::BG_2), 0.55));
            rail = thick(thin(v(web::BG_2), 0.55));
            raised = over(v(web::RAISED), base);
            raised_2 = over(v(web::SURFACE_3), raised);
            Some(Backdrop { file, under, veil, blur, wash, frost, video: None })
        }
        None => {
            ground = Hsla { a: 1., ..v(web::BG) };
            panel = over(v(web::SURFACE), ground);
            rail = over(v(web::BG_2), ground);
            raised = over(v(web::SURFACE_2), panel);
            raised_2 = over(v(web::SURFACE_3), panel);
            None
        }
    };
    // Blocks must read as blocks on every theme: a third of the web page's themes had a block within 2.5 L* of the
    // panel it stands on, and a fifth a panel within 2 of the window's ground (measured over all 98, 2026-11-15), so
    // a card or a button melted into its page. Each is moved just far enough from what is under it, the way it
    // already leans (lighter on a dark theme, darker on a light one).
    let under_panel = over(panel, ground);
    let raised = apart(raised, under_panel, 3., dark);
    let raised_2 = apart(raised_2, raised, 2.5, dark);
    let ground = if backdrop.is_none() { apart(ground, panel, 2., false) } else { ground };
    let face = v(web::ACCENT);
    for (hex, value) in [
        (GROUND, ground),
        (PANEL, panel),
        (RAISED, raised),
        (RAISED_2, raised_2),
        (RAIL_BG, rail),
        (TEXT, v(web::TEXT)),
        (TEXT_2, v(web::TEXT_2)),
        (MUTED, v(web::MUTED)),
        (DIM, v(web::DIM)),
        (FACE, face),
        (FACE_HI, v(web::ACCENT_HOVER)),
        (FACE_DOWN, darker(face, 0.085)),
        (FACE_BASE, darker(face, 0.35)),
        (INK, v(web::ACCENT_INK)),
        (OK, v(web::OK)),
        (WARN, v(web::WARN)),
        (ONLINE, v(web::ONLINE)),
        (BAD, v(web::BAD)),
        (LINE, v(web::LINE_2)),
        (INSET, v(web::FIELD)),
        (KNOB, v(web::KNOB)),
    ] {
        if let Some(i) = slot(hex) {
            s[i] = value;
        }
    }
    // Quiet and coloured words that read where they stand: on a theme without a picture its panels and raised blocks
    // are known now; on a picture theme the glass is known once the picture is drawn (`fit_glass`).
    let fitted = backdrop.is_none();
    if fitted {
        let under_panel = over(s[1], s[0]);
        let grounds = [under_panel, over(s[2], under_panel)];
        fit_words(&mut s, &grounds);
    }
    Palette { slots: s, tint: rgb(tint).into(), dark, backdrop, fitted }
}

/// `h` moved in lightness, its hue and strength kept, just far enough from every one of `on` to read `min`:1 on it
/// (WCAG), the way that gets there (darker on a light ground); as it is when it already reads.
fn readable(h: Hsla, on: &[Hsla], min: f32) -> Hsla {
    let worst = |x: Hsla| on.iter().map(|g| contrast(x, *g)).fold(f32::MAX, f32::min);
    if worst(h) >= min {
        return h;
    }
    let ground_light = on.iter().map(|g| lightness(Hsla { a: 1., ..*g })).sum::<f32>() / on.len().max(1) as f32 > 50.;
    let mut best = h;
    for darker in [ground_light, !ground_light] {
        let mut x = Hsla { a: 1., ..h };
        for _ in 0..100 {
            x.l = (x.l + if darker { -0.01 } else { 0.01 }).clamp(0., 1.);
            if worst(x) >= min {
                return Hsla { a: h.a, ..x };
            }
            if worst(x) > worst(best) {
                best = Hsla { a: h.a, ..x };
            }
            if x.l <= 0. || x.l >= 1. {
                break;
            }
        }
    }
    best
}

/// The theme's second words (an icon button's icon, a quiet label) and its coloured words (Needs sign-in, a Sign in
/// button, VNG, Online) made to read on the grounds they stand on: 4.5:1, the quiet ones 3:1. Taken as the web theme
/// gave them, a third of the picture themes had an orange or a grey that sank into their glass (the owner's
/// screenshot, 2026-12-16: Sign in, the star, the pencil and ⋮ all but gone on a light misty theme). A coloured
/// button's words stand on its own faint tint (Kind::Tint, Kind::Danger), so the warning and danger colours read on that.
fn fit_words(s: &mut [Hsla; 21], on: &[Hsla]) {
    let secondary = if reading().focus { 4.5 } else { 3. };
    for (i, min) in [(5, 4.5), (6, secondary), (12, 4.5), (14, 4.5)] {
        s[i] = readable(s[i], on, min);
    }
    // (Its tint is of the colour itself: moved, the ground under it moves a little too, so it is fitted again.)
    for (i, tint) in [(13, 0.16), (15, 0.12)] {
        for _ in 0..4 {
            let tinted: Vec<Hsla> = on.iter().flat_map(|g| [*g, over(Hsla { a: tint, ..s[i] }, *g)]).collect();
            s[i] = readable(s[i], &tinted, 4.52);
        }
    }
}

/// The picture theme's glass is known (scene.rs: the picture drawn, `ground` what a block's glass shows at its worst):
/// its quiet and coloured words fitted to it, once per theme shown.
pub fn fit_glass(ground: Hsla, cx: &mut gpui_kit::App) {
    let done = PAL.with(|p| {
        let mut p = p.borrow_mut();
        if p.fitted || p.backdrop.is_none() {
            return false;
        }
        let mut s = p.slots;
        let grounds = [ground, over(s[2], ground)];
        fit_words(&mut s, &grounds);
        p.slots = s;
        p.fitted = true;
        true
    });
    if done {
        dress(cx);
        cx.refresh_windows();
    }
}

#[cfg(test)]
impl Palette {
    /// `fit_glass` on this palette, for the test of every theme (scene.rs).
    pub fn fit_for_test(&mut self, ground: Hsla) {
        let mut s = self.slots;
        let grounds = [ground, over(s[2], ground)];
        fit_words(&mut s, &grounds);
        self.slots = s;
    }
}

/// Whether the theme shown still waits for `fit_glass`.
pub fn wants_fit() -> bool {
    PAL.with(|p| {
        let p = p.borrow();
        !p.fitted && p.backdrop.is_some()
    })
}

/// The panels' own see-through fill, whatever glass the blocks show (`c(PANEL)` is clear with glass on the blocks
/// only).
pub fn panel_pane() -> Hsla {
    PAL.with(|p| p.borrow().slots[1])
}

/// Bloxkeep's own picture themes (assets/scenes/scene-<id>.svg), glass as the web page's sceneries are: the page
/// frosted over the picture, no veil. Each one's colours start from the web theme nearest to it, the accent its own.
/// (Their ids are not "sky" and "candy": those are two of the web page's colour themes already.)
///
/// Music, a listening room at night over the city (from Night city): a pink accent, the words a little warmer.
pub const MUSIC: crate::theme_table::Look = crate::theme_table::Look {
    id: "music",
    dark: true,
    scene: Some("scene-music.svg"),
    under: (0x140a26, 1.),
    veil: None,
    frost: Some((18., 1.5)),
    tint: 0xffe1ee,
    web: [
        (0x0c0716, 0.3),
        (0x0c0716, 0.55),
        (0x160c24, 0.68),
        (0xffffff, 0.08),
        (0xffffff, 0.15),
        (0x180e26, 0.92),
        (0x000000, 0.3),
        (0x100a1e, 0.58),
        (0xffe1ee, 0.16),
        (0xf6f1f8, 1.),
        (0xe2d6e6, 1.),
        (0xc2b4c8, 1.),
        (0x8a7a94, 1.),
        (0xff5a8a, 1.),
        (0xff7ba2, 1.),
        (0x2a0614, 1.),
        (0x34d399, 1.),
        (0xfbbf24, 1.),
        (0x9db4ff, 1.),
        (0xfb7185, 1.),
        (0xd8cde2, 1.),
    ],
};
/// Garden, flowers under a spring sky (from Meadow): a leaf-green accent.
pub const GARDEN: crate::theme_table::Look = crate::theme_table::Look {
    id: "garden",
    dark: false,
    scene: Some("scene-garden.svg"),
    under: (0xcfe8ee, 1.),
    veil: None,
    frost: Some((18., 1.5)),
    tint: 0x1c3a1a,
    web: [
        (0xffffff, 0.42),
        (0xffffff, 0.72),
        (0xffffff, 0.74),
        (0xffffff, 0.6),
        (0x1c3a1a, 0.1),
        (0xffffff, 0.94),
        (0xffffff, 0.65),
        (0xffffff, 0.72),
        (0x1c3a1a, 0.16),
        (0x13240f, 1.),
        (0x344b2e, 1.),
        (0x41563b, 1.),
        (0x6b7f64, 1.),
        (0x2e8540, 1.),
        (0x276f36, 1.),
        (0xffffff, 1.),
        (0x059669, 1.),
        (0xb45309, 1.),
        (0x2563eb, 1.),
        (0xe11d48, 1.),
        (0xffffff, 1.),
    ],
};
/// Sky, clouds on a clear day (from Sky islands): a sky-blue accent.
pub const SKIES: crate::theme_table::Look = crate::theme_table::Look {
    id: "skies",
    dark: false,
    scene: Some("scene-skies.svg"),
    under: (0xb4ddf5, 1.),
    veil: None,
    frost: Some((18., 1.5)),
    tint: 0x143e62,
    web: [
        (0xffffff, 0.42),
        (0xffffff, 0.55),
        (0xffffff, 0.74),
        (0xffffff, 0.6),
        (0x143e62, 0.1),
        (0xffffff, 0.95),
        (0xffffff, 0.65),
        (0xffffff, 0.72),
        (0x143e62, 0.16),
        (0x0f2a3a, 1.),
        (0x2e4d5e, 1.),
        (0x38566a, 1.),
        (0x64808f, 1.),
        (0x1f74c4, 1.),
        (0x1a64aa, 1.),
        (0xffffff, 1.),
        (0x059669, 1.),
        (0xb45309, 1.),
        (0x2563eb, 1.),
        (0xe11d48, 1.),
        (0xffffff, 1.),
    ],
};
/// Candy, a land of sweets (from Mount Fuji's pink sky): a candy-pink accent, the words a little rosier.
pub const CANDIES: crate::theme_table::Look = crate::theme_table::Look {
    id: "candies",
    dark: false,
    scene: Some("scene-candies.svg"),
    under: (0xfbdbe8, 1.),
    veil: None,
    frost: Some((18., 1.5)),
    tint: 0x4a1e3a,
    web: [
        (0xffffff, 0.42),
        (0xffffff, 0.72),
        (0xffffff, 0.74),
        (0xffffff, 0.6),
        (0x4a1e3a, 0.1),
        (0xffffff, 0.95),
        (0xffffff, 0.65),
        (0xffffff, 0.72),
        (0x4a1e3a, 0.16),
        (0x2c1a26, 1.),
        (0x5c4052, 1.),
        (0x654a5c, 1.),
        (0x8c7082, 1.),
        (0xc93578, 1.),
        (0xb02c68, 1.),
        (0xffffff, 1.),
        (0x059669, 1.),
        (0xb45309, 1.),
        (0x2563eb, 1.),
        (0xe11d48, 1.),
        (0xffffff, 1.),
    ],
};

/// A painted theme on a dark picture: the panels the picture's own night colour (`panel`, `panel2` for the raised
/// ones), its words, an accent from a light in the painting and the words on that accent.
const fn painted_dark(id: &'static str, scene: &'static str, under: u32, panel: u32, panel2: u32, tint: u32, words: [u32; 4], accent: u32, accent_hi: u32, on_accent: u32) -> crate::theme_table::Look {
    crate::theme_table::Look {
        id,
        dark: true,
        scene: Some(scene),
        under: (under, 1.),
        veil: None,
        frost: Some((18., 1.4)),
        tint,
        web: [
            (panel, 0.34),
            (panel, 0.72),
            (panel2, 0.7),
            (0xffffff, 0.08),
            (0xffffff, 0.15),
            (panel2, 0.93),
            (0x000000, 0.3),
            (panel, 0.58),
            (tint, 0.16),
            (words[0], 1.),
            (words[1], 1.),
            (words[2], 1.),
            (words[3], 1.),
            (accent, 1.),
            (accent_hi, 1.),
            (on_accent, 1.),
            (0x34d399, 1.),
            (0xfbbf24, 1.),
            (0x60a5fa, 1.),
            (0xfb7185, 1.),
            (0xcbd2e1, 1.),
        ],
    }
}

/// A painted theme on a light picture: white panels, the words in the picture's own dark, an accent from the painting.
const fn painted_light(id: &'static str, scene: &'static str, under: u32, tint: u32, words: [u32; 4], accent: u32, accent_hi: u32) -> crate::theme_table::Look {
    crate::theme_table::Look {
        id,
        dark: false,
        scene: Some(scene),
        under: (under, 1.),
        veil: None,
        frost: Some((18., 1.5)),
        tint,
        web: [
            (0xffffff, 0.42),
            (0xffffff, 0.55),
            (0xffffff, 0.74),
            (0xffffff, 0.6),
            (tint, 0.1),
            (0xffffff, 0.95),
            (0xffffff, 0.65),
            (0xffffff, 0.72),
            (tint, 0.16),
            (words[0], 1.),
            (words[1], 1.),
            (words[2], 1.),
            (words[3], 1.),
            (accent, 1.),
            (accent_hi, 1.),
            (0xffffff, 1.),
            (0x059669, 1.),
            (0xb45309, 1.),
            (0x2563eb, 1.),
            (0xe11d48, 1.),
            (0xffffff, 1.),
        ],
    }
}

/// Episode 24's cottage in the snow under three moons; its lamp's gold accent.
pub const SNOWCOTTAGE: crate::theme_table::Look =
    painted_dark("snowcottage", "scene-snowcottage.jpg", 0x3f4d6e, 0x0c1024, 0x14182e, 0xe2ecff, [0xf1f5fc, 0xcdd6e8, 0xadb8ce, 0x8290aa], 0xf2c94c, 0xf6d672, 0x2a2004);

/// Komona at dusk, the flying city in a red sky; a coral accent.
pub const DUSKISLAND: crate::theme_table::Look =
    painted_dark("duskisland", "scene-duskisland.jpg", 0x5a2420, 0x1e0a0c, 0x261012, 0xffe2d6, [0xfff1ea, 0xf0cfc4, 0xd6aea6, 0xb08c86], 0xff9a6a, 0xffb48c, 0x3a1405);

/// Episode 30's village at night; its lit window's amber accent.
pub const NIGHTVILLAGE: crate::theme_table::Look =
    painted_dark("nightvillage", "scene-nightvillage.jpg", 0x22365a, 0x080e22, 0x0e1630, 0xd6e0ff, [0xeef2fc, 0xc6cfe6, 0xa8b2cc, 0x7c87a4], 0xf5b25e, 0xf8c47e, 0x2e1a04);

/// The spooky cute house in a blue-violet night; a lilac accent.
pub const WITCHHOUSE: crate::theme_table::Look =
    painted_dark("witchhouse", "scene-witchhouse.jpg", 0x353d55, 0x0a0c16, 0x12141f, 0xe4e2fa, [0xf1f0fb, 0xd0cde6, 0xb2aecc, 0x8a86a6], 0xb9a4f0, 0xcbbaf5, 0x1e1236);

/// Episode 36's temple of Ah on its cliff under crescent moons; a moon-blue accent.
pub const MOONTEMPLE: crate::theme_table::Look =
    painted_dark("moontemple", "scene-moontemple.jpg", 0x1a2d3b, 0x061018, 0x0a1620, 0xd8ecf6, [0xeef5fa, 0xc4d4e0, 0xa6b8c6, 0x7a8e9e], 0x8fd3ea, 0xaee0f0, 0x05242e);

/// Episode 38's town of spires and bridges in the mountains; its lanterns' orange accent.
pub const SPIRECITY: crate::theme_table::Look =
    painted_dark("spirecity", "scene-spirecity.jpg", 0x3a5266, 0x060c16, 0x0b1420, 0xdde8f2, [0xeef4f9, 0xc6d4e0, 0xa8b8c6, 0x7c8e9e], 0xffb066, 0xffc488, 0x341804);

/// Only Komona: the flying city over a sea of clouds; a grass-green accent.
pub const SKYISLAND: crate::theme_table::Look = painted_light("skyisland", "scene-skyisland.jpg", 0x9fdbe8, 0x123e52, [0x0c2a38, 0x2a4a58, 0x365664, 0x5e7e8c], 0x0d7a5f, 0x0a684f);

/// Komona at sunset, the flying city in an orange sky; a burnt-orange accent.
pub const SUNSETISLE: crate::theme_table::Look = painted_light("sunsetisle", "scene-sunsetisle.jpg", 0xf0b07a, 0x4a1e10, [0x2e140b, 0x4e2e20, 0x5c3a2c, 0x856050], 0xb4400e, 0x98350b);

/// Episode 27's castle city on its rock in a mint sky; its roofs' red accent.
pub const FLOATCASTLE: crate::theme_table::Look = painted_light("floatcastle", "scene-floatcastle.jpg", 0xbfe3d2, 0x1f4a44, [0x11302b, 0x2c4a44, 0x3a5650, 0x637d76], 0xb93a22, 0x9e301b);

/// Episode 37's port under the volcano; a sea-teal accent.
pub const VOLCANOPORT: crate::theme_table::Look = painted_light("volcanoport", "scene-volcanoport.jpg", 0x8fc3c9, 0x123a44, [0x0c2830, 0x284650, 0x34525c, 0x5c7a84], 0x0e6f8a, 0x0b5d74);

/// Raghukamath's sunset over the sea, a lighthouse on the point; a violet accent.
pub const LIGHTHOUSE: crate::theme_table::Look = painted_light("lighthouse", "scene-lighthouse.jpg", 0xc9b4d4, 0x3a2a4c, [0x221a30, 0x40344e, 0x4e425c, 0x766a84], 0x6a42b8, 0x58359e);

/// Bloxkeep's own picture themes, not the web page's (so not in the generated table); the paintings are other
/// artists' (assets/scenes/CREDITS.md).
pub const OWN: [crate::theme_table::Look; 15] = [
    MUSIC, GARDEN, SKIES, CANDIES, SKYISLAND, SUNSETISLE, FLOATCASTLE, VOLCANOPORT, LIGHTHOUSE, SNOWCOTTAGE, DUSKISLAND, NIGHTVILLAGE, WITCHHOUSE, MOONTEMPLE, SPIRECITY,
];

/// Who painted a theme's picture and its licence, for the themes whose picture is another artist's painting
/// (assets/scenes/CREDITS.md): shown beside the theme's name, as the licence asks.
pub fn painted_by(id: &str) -> Option<&'static str> {
    match id {
        "skyisland" | "sunsetisle" | "duskisland" | "floatcastle" | "volcanoport" | "snowcottage" | "nightvillage" | "witchhouse" | "moontemple" | "spirecity" => {
            Some("David Revoy, CC BY 4.0")
        }
        "lighthouse" => Some("Raghukamath, CC BY-SA 4.0"),
        _ => None,
    }
}

/// The Settings › Appearance group one of Bloxkeep's own themes is in.
fn own_group(id: &str) -> Option<&'static str> {
    match id {
        "music" | "garden" | "skies" => Some("scenery"),
        "candies" => Some("season"),
        "skyisland" | "sunsetisle" | "floatcastle" | "volcanoport" | "lighthouse" | "snowcottage" | "duskisland" | "nightvillage" | "witchhouse" | "moontemple" | "spirecity" => Some("art"),
        _ => None,
    }
}

/// A Settings › Appearance group's themes in order: the web page's, then Bloxkeep's own in theirs.
pub fn group_ids(group: &str) -> Vec<&'static str> {
    let own = OWN.iter().filter(move |l| own_group(l.id) == Some(group)).map(|l| l.id);
    let web = crate::theme_table::GROUPS.iter().filter(|(g, _)| *g == group).flat_map(|(_, l)| l.iter().copied());
    web.chain(own).collect()
}

/// Every theme Settings › Appearance offers, group by group (with "system" and "custom").
pub fn all_ids() -> Vec<&'static str> {
    crate::theme_table::GROUPS.iter().flat_map(|(g, _)| group_ids(g)).collect()
}

/// Whether a theme is no longer offered (theme_table's RETIRED): only a PC already in it still shows it.
pub fn retired(id: &str) -> Option<&'static str> {
    crate::theme_table::RETIRED.iter().map(|(r, _)| *r).find(|r| *r == id)
}

/// Every theme there is, the ones no longer offered too.
pub fn every_id() -> Vec<&'static str> {
    all_ids().into_iter().chain(crate::theme_table::RETIRED.iter().map(|(id, _)| *id)).collect()
}

/// The Settings › Appearance group a theme is in.
pub fn group_of(id: &str) -> Option<&'static str> {
    own_group(id)
        .or_else(|| crate::theme_table::GROUPS.iter().find(|(_, l)| l.contains(&id)).map(|(g, _)| *g))
        .or_else(|| crate::theme_table::RETIRED.iter().find(|(r, _)| *r == id).map(|(_, g)| *g))
}

/// A picture's file, built into the program: Bloxkeep's own (the profile's rooms among them), else one of the web page's (an SVG gzipped by build.rs).
pub fn scene_bytes(name: &str) -> Option<&'static [u8]> {
    match name {
        "scene-music.svg" => Some(include_bytes!(concat!(env!("OUT_DIR"), "/scenes/scene-music.svg"))),
        "scene-garden.svg" => Some(include_bytes!(concat!(env!("OUT_DIR"), "/scenes/scene-garden.svg"))),
        "scene-skies.svg" => Some(include_bytes!(concat!(env!("OUT_DIR"), "/scenes/scene-skies.svg"))),
        "scene-candies.svg" => Some(include_bytes!(concat!(env!("OUT_DIR"), "/scenes/scene-candies.svg"))),
        "room-closet.svg" => Some(include_bytes!(concat!(env!("OUT_DIR"), "/scenes/room-closet.svg"))),
        "room-bedroom.svg" => Some(include_bytes!(concat!(env!("OUT_DIR"), "/scenes/room-bedroom.svg"))),
        "room-gaming.svg" => Some(include_bytes!(concat!(env!("OUT_DIR"), "/scenes/room-gaming.svg"))),
        "room-library.svg" => Some(include_bytes!(concat!(env!("OUT_DIR"), "/scenes/room-library.svg"))),
        "room-cafe.svg" => Some(include_bytes!(concat!(env!("OUT_DIR"), "/scenes/room-cafe.svg"))),
        "room-greenhouse.svg" => Some(include_bytes!(concat!(env!("OUT_DIR"), "/scenes/room-greenhouse.svg"))),
        "scene-snowcottage.jpg" => Some(include_bytes!("../assets/scenes/scene-snowcottage.jpg")),
        "scene-duskisland.jpg" => Some(include_bytes!("../assets/scenes/scene-duskisland.jpg")),
        "scene-nightvillage.jpg" => Some(include_bytes!("../assets/scenes/scene-nightvillage.jpg")),
        "scene-witchhouse.jpg" => Some(include_bytes!("../assets/scenes/scene-witchhouse.jpg")),
        "scene-moontemple.jpg" => Some(include_bytes!("../assets/scenes/scene-moontemple.jpg")),
        "scene-spirecity.jpg" => Some(include_bytes!("../assets/scenes/scene-spirecity.jpg")),
        "scene-skyisland.jpg" => Some(include_bytes!("../assets/scenes/scene-skyisland.jpg")),
        "scene-sunsetisle.jpg" => Some(include_bytes!("../assets/scenes/scene-sunsetisle.jpg")),
        "scene-floatcastle.jpg" => Some(include_bytes!("../assets/scenes/scene-floatcastle.jpg")),
        "scene-volcanoport.jpg" => Some(include_bytes!("../assets/scenes/scene-volcanoport.jpg")),
        "scene-lighthouse.jpg" => Some(include_bytes!("../assets/scenes/scene-lighthouse.jpg")),
        // (A theme that only ever was a painting: its small still, until its pack is here.)
        _ => crate::theme_table::scene_bytes(name).or_else(|| crate::effect::painting(name).and_then(crate::effect::still)),
    }
}

/// A theme by its id, Bloxkeep's own or the web page's; Dark (and anything unknown) is Bloxkeep's own palette.
pub fn palette_of(id: &str) -> Palette {
    let Some(l) = OWN.iter().chain(crate::theme_table::LOOKS.iter()).find(|l| l.id == id && id != "dark") else {
        return Palette::own();
    };
    let picture = l.scene.map(|f| (f.to_string(), hx(l.under), l.veil.map(hx), 0., l.frost));
    build(l.dark, &l.web, l.tint, picture)
}

/// The custom theme (Settings › Appearance › Custom) from its two colours, as shared.js's customVars works it out: dark or
/// light by the background, surfaces a step from it, words in its own hue, controls in the accent; with a picture the
/// page goes behind glass.
pub fn custom_palette(ct: &bk_base::state::LookDto) -> Palette {
    let hex_of = |v: &str, or: u32| v.strip_prefix('#').filter(|s| s.len() == 6).and_then(|s| u32::from_str_radix(s, 16).ok()).unwrap_or(or);
    let (bg, ac) = (hex_of(&ct.background, 0x1b2a3a), hex_of(&ct.accent, 0xf59e0b));
    let ch = |h: u32| [((h >> 16) & 255) as f32, ((h >> 8) & 255) as f32, (h & 255) as f32];
    let pack = |c: [f32; 3]| c.iter().fold(0u32, |n, v| (n << 8) | v.round().clamp(0., 255.) as u32);
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
    let lum = |c: [f32; 3]| {
        let l = |v: f32| {
            let s = v / 255.;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2])
    };
    const W: [f32; 3] = [255., 255., 255.];
    const K: [f32; 3] = [0., 0., 0.];
    let (b, a) = (ch(bg), ch(ac));
    let dark = lum(b) < 0.179;
    let words = if dark { W } else { K };
    let surface = if dark { mix(b, W, 0.05) } else { mix(b, W, 0.75) };
    let raised = if dark { mix(b, W, 0.07) } else { mix(b, W, 0.9) };
    let accent_hover = mix(a, if dark { W } else { K }, 0.14);
    let accent_ink = if lum(a) < 0.179 { 0xffffff } else { 0x0b0d12 };
    // What the custom theme doesn't set (the status colours, the knob, the hairlines) is Dark's or Light's (app.css's
    // [data-theme="custom"][data-tone="light"] shares Light's block).
    let rest = crate::theme_table::LOOKS.iter().find(|l| l.id == if dark { "dark" } else { "light" }).map(|l| l.web);
    let mut w = rest.unwrap_or([(0, 1.); web::N]);
    let o = |c: [f32; 3]| (pack(c), 1.);
    w[web::BG] = (bg, 1.);
    w[web::BG_2] = o(if dark { mix(b, W, 0.02) } else { mix(b, K, 0.03) });
    w[web::SURFACE] = o(surface);
    w[web::SURFACE_2] = o(if dark { mix(b, W, 0.08) } else { mix(b, W, 0.5) });
    w[web::SURFACE_3] = o(if dark { mix(b, W, 0.13) } else { mix(b, K, 0.07) });
    w[web::RAISED] = o(raised);
    w[web::FIELD] = o(if dark { mix(b, K, 0.3) } else { mix(b, W, 0.9) });
    w[web::TEXT] = o(mix(words, b, 0.08));
    w[web::TEXT_2] = o(mix(words, b, 0.28));
    w[web::MUTED] = o(mix(words, b, 0.4));
    w[web::DIM] = o(mix(words, b, 0.55));
    w[web::ACCENT] = (ac, 1.);
    w[web::ACCENT_HOVER] = o(accent_hover);
    w[web::ACCENT_INK] = (accent_ink, 1.);
    let gif = ct.picture.as_deref().is_some_and(|name| name.to_ascii_lowercase().ends_with(".gif"));
    let video = ct.video || (gif && !reading().still_gif);
    let picture = ct.picture.as_deref().filter(|p| !p.is_empty()).map(|file| {
        let fade = (f64::from(ct.fade).clamp(0., 90.) / 100.) as f32;
        w[web::BG] = (bg, fade);
        w[web::BG_2] = (bg, (fade + 0.25).min(0.95));
        w[web::SURFACE_3] = (pack(words), 0.15);
        w[web::RAISED] = (pack(raised), 0.94);
        w[web::FIELD] = if dark { (0x000000, 0.3) } else { (0xffffff, 0.6) };
        (if video { String::new() } else { file.to_string() }, hx((bg, 1.)), None, f64::from(ct.blur).clamp(0., 30.) as f32, if video { None } else { Some((18., 1.4)) })
    });
    // The custom glass is as see-through as the fade the user chose: its panels are the background at that fade + 25 %
    // (shared.js), frosted. A video can't play here (only its colour shows), so its panels keep at least half.
    let video_glass = picture.is_some() && video;
    let mut p = build(dark, &w, pack(words), picture);
    if video_glass && let (Some(b), Some(name)) = (p.backdrop.as_mut(), ct.picture.as_deref()) {
        b.video = Some(name.to_string());
    }
    if video_glass {
        for hex in [PANEL, RAIL_BG] {
            if let Some(i) = slot(hex) {
                p.slots[i] = Hsla { a: w[web::BG_2].1.max(0.5), ..p.slots[i] };
            }
        }
    }
    // (No floor for the panels here, following Wallpaper Engine or not: the glass takes what its words need from the
    // picture itself as it is drawn, scene::reading_veil. A fixed 65 %, then 50 %, stood here: too thick
    // on a dark wallpaper.)
    p
}

/// The custom theme is the one shown now (picked, or being looked at while it is changed).
pub fn showing_custom() -> bool {
    SHOWN.with(|s| s.borrow().starts_with("custom|"))
}

/// Settings › Appearance › Follow Wallpaper Engine is on.
fn following_wallpaper_engine() -> bool {
    crate::prefs::get("followWallpaperEngine").and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Shows a theme: its colours on every slot, GPUI Component's parts dressed in them, every window drawn again.
pub fn show(id: &str, custom: Option<&bk_base::state::LookDto>, cx: &mut gpui_kit::App) {
    let key = format!("{id}|{:?}|{}|{}", reading(), if id == "custom" { custom.map(|c| format!("{c:?}")).unwrap_or_default() } else { String::new() }, id == "custom" && following_wallpaper_engine());
    if SHOWN.with(|s| *s.borrow() == key) {
        return;
    }
    SHOWN.with(|s| *s.borrow_mut() = key);
    // A theme coming in over another fades in (the window takes the old look as its next frame begins: `take_fade`),
    // as the C# app's page did: not the first theme of a start, and not the custom look while its colours, fade or
    // blur are being changed (the same picture under it).
    let picture = custom.filter(|_| id == "custom").and_then(|c| c.picture.as_deref()).unwrap_or_default().to_string();
    let was = LOOK.with(|l| l.replace((id.to_string(), picture.clone())));
    if !was.0.is_empty() && !(was.0 == "custom" && id == "custom" && was.1 == picture) {
        FADE_DUE.with(|f| f.set(true));
    }
    let mut p = match (id, custom) {
        ("custom", Some(ct)) => custom_palette(ct),
        _ => palette_of(id),
    };
    adjust_reading(&mut p);
    PAL.with(|cur| *cur.borrow_mut() = p);
    dress(cx);
    cx.refresh_windows();
}

thread_local! {
    /// The theme shown and, for the custom one, its picture: what `show` compares the next one with.
    static LOOK: std::cell::RefCell<(String, String)> = const { std::cell::RefCell::new((String::new(), String::new())) };
    /// A theme came in over another since the window last asked (`take_fade`).
    static FADE_DUE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a theme came in over another since the last call: the window then keeps its old look to fade out over the
/// new one (scene::fade_from).
pub fn take_fade() -> bool {
    FADE_DUE.with(|f| f.replace(false))
}

thread_local! {
    /// A theme shown before the app has said so (a tile clicked, a colour being dragged): until then, a state that
    /// still has the old one doesn't put it back.
    static HELD: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// Shows a theme at once, ahead of the app's answer (Settings › Appearance).
pub fn preview(id: &str, custom: Option<&bk_base::state::LookDto>, cx: &mut gpui_kit::App) {
    HELD.with(|h| h.set(Some(std::time::Instant::now() + std::time::Duration::from_millis(1500))));
    show(id, custom, cx);
}

/// How far two colours stand apart (WCAG contrast, 1 to 21), see-through ones taken as solid.
pub fn contrast(a: Hsla, b: Hsla) -> f32 {
    let y = |h: Hsla| {
        let c = Hsla { a: 1., ..h }.to_rgb();
        let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    };
    let (la, lb) = (y(a), y(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// What is written or drawn on a chosen pill (a segment's, a chip's), whose ground is Bloxkeep's yellow: the dark ink
/// of the yellow buttons. (The chosen pill was the light one, white on charcoal.)
pub fn on_text() -> Hsla {
    c(INK)
}

/// The ground the top bar and the status bar stand on when the window's own can't carry their words (Retro's teal
/// under grey words): the rail's, which every theme draws its icons on. None when the window's ground does.
pub fn bars_ground() -> Option<Hsla> {
    let ground = Hsla { a: 1., ..c(GROUND) };
    if backdrop().is_some() || contrast(c(TEXT_2), ground) >= 4.5 {
        return None;
    }
    Some(Hsla { a: 1., ..over(c(RAIL_BG), ground) })
}

/// A panel's ground made solid, for a window of its own with no picture under it (the tray's panel and menu): the
/// theme's panel colour on its window colour, whatever glass the main window shows.
pub fn solid_panel() -> Hsla {
    let panel = PAL.with(|p| p.borrow().slots[slot(PANEL).unwrap_or(0)]);
    Hsla { a: 1., ..over(panel, Hsla { a: 1., ..c(GROUND) }) }
}

/// The Roblox tab's view capsule: solid, for the page may pass under it, and of the theme's own shade: a step below a
/// dark panel, above a light one.
pub fn island_ground() -> Hsla {
    let panel = solid_panel();
    if light() { over(Hsla { a: 0.62, ..hx((WHITE, 1.)) }, panel) } else { over(Hsla { a: 0.34, ..hx((SHADE, 1.)) }, panel) }
}

/// The theme has a picture its panels are frosted glass over (scene::frost).
pub fn frosted() -> bool {
    backdrop().is_some_and(|b| b.frost.is_some())
}

/// Lets the app's next state through at once (Sync with Windows: only the app knows which of light and dark it is, so
/// nothing is shown ahead; a theme clicked a moment before must not hold its answer back, which left that theme's
/// colours on while Sync with Windows was the one ticked).
pub fn release() {
    HELD.with(|h| h.set(None));
}

/// The theme the app's state says is in use (Follow Windows already worked out, as themeApplied).
pub fn follow(state: &bk_base::state::State, cx: &mut gpui_kit::App) {
    if HELD.with(|h| h.get()).is_some_and(|t| std::time::Instant::now() < t) {
        return;
    }
    // (A state read from JSON that doesn't say which theme is applied: the theme picked, else Dark.)
    let id = [state.theme_applied.as_str(), state.theme.as_str()].into_iter().find(|t| !t.is_empty()).unwrap_or("dark").to_string();
    show(&id, Some(&state.custom_theme), cx);
}

/// Figures that change while you look (times, percents) keep their width: tabular digits.
pub fn tnum() -> gpui_kit::FontFeatures {
    gpui_kit::FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
}

/// GPUI Component's own parts (its dialog, chart, carousel, text box) in the theme's colours: its surfaces, lines,
/// accent and font, dark or light as the theme is. Run again when the theme changes (`show`).
pub fn dress(cx: &mut gpui_kit::App) {
    use gpui_kit::component::{Theme, ThemeMode};
    use gpui_kit::px;
    // (Every scrolling box fades at an edge it goes on past: scrolled::EDGE.)
    gpui_kit::set_scroll_fade(Some(px(crate::scrolled::EDGE)));
    Theme::change(if light() { ThemeMode::Light } else { ThemeMode::Dark }, None, cx);
    Theme::update(cx, |t| {
        let motion = crate::kit::motion_allowed();
        t.motion.duration_normal = std::time::Duration::from_millis(if motion { 285 } else { 0 });
        t.motion.distance_short = gpui_kit::rems(if motion { 1.65 } else { 0. });
        if let Ok(ease) = gpui_kit::base::Easing::cubic_bezier(0.22, 0.64, 0.25, 1.) {
            t.motion.easing_enter = ease;
        }
        t.font_family = font_name().into();
        t.radius = px(R_M);
        t.radius_lg = px(R_PANEL);
        let k = &mut t.colors;
        k.background = c(RAISED);
        k.foreground = c(TEXT);
        k.popover = c(RAISED_2);
        k.popover_foreground = c(TEXT);
        k.border = ca(WHITE, 0.1);
        k.muted = c(RAISED_2);
        k.muted_foreground = c(MUTED);
        k.primary = c(FACE);
        k.primary_hover = c(FACE_HI);
        k.primary_active = c(FACE_DOWN);
        k.primary_foreground = c(INK);
        k.ring = ca(FACE, 0.6);
        k.overlay = ca(0x000000, 0.6);
        k.danger = c(BAD);
    });
}

/// Words laid on a game's picture under the theme's own veil (Home's stage, a game's page): white on a dark theme,
/// the theme's words on a light one, whose veil is light.
pub fn on_picture(a: f32) -> Hsla {
    if light() { ca(TEXT, a) } else { ca(WHITE, a) }
}
