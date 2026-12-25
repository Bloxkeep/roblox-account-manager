// The lock screen, as the web page's (ui/src/Lock.tsx, Vaults.tsx; app.js renderLock): the master password, or the first
// time (or for a vault being added) a new one typed twice with its strength; "Restore from a backup" and "Create a new
// vault"; with several vaults, which one this is and Switch vault, or the picker; an update found before the unlock
// installing; and, with no vault yet, Multi-Roblox alone. The app decides which (vaults.pick, vaults.adding,
// vaultExists) and answers "unlock" / "createVault" with the opened vault's state, or with its sentence for why not.
// The picker and the new-vault form also come up over an open vault (Switch vault): Back returns to it.
use bk_base::cmd::Cmd;
use gpui_kit::{prelude::*, *};

use gpui_kit::component::input::{Input, InputState};

use crate::{kit::*, shell::Root, theme::*};
use crate::ask::answer;

mod garland;
mod season_card;

#[derive(Default)]
pub struct Data {
    /// An answer is being waited for, and what the last try came to (the app's words, or this screen's own).
    busy: bool,
    said: Option<String>,
    /// The box the problem is about (1, 2): its edge is red until something is typed again.
    wrong: u8,
    /// The password box has been given the keyboard since the screen came up.
    pub focused: bool,
    /// What is typed shows as it is, not as dots (the eye).
    shown: bool,
    /// How many tries were turned down (each one shakes the form), and how many of those by the app (a wrong
    /// password): from the second, the way on is pointed out.
    noes: u32,
    refused: u32,
    /// An update found before the unlock: taken (the screen shows it installing) or left for later. None until decided.
    pub(super) updating: Option<bool>,
    /// This screen played the opening (below): its card stands as it is, with no second entrance.
    opened: std::cell::Cell<bool>,
}

// ───────────────────────── the opening ───────────────────────── Opening Bloxkeep, once a run, on the first password
// screen, where the window's opening leaves off (entrance.rs: bricks fallen into the logo, which has hopped and stands
// still at BIG in the middle). Bricks fly out from behind it to the card's outline and melt into its edge as the card
// fills in behind them; the logo flies up to its place on the card, shrinking back to its own size; the dots come up,
// and the lines step in under the logo one after another.

const OPENING_MS: f32 = 1300.;
/// The logo's size as the window's opening leaves it (1 = its own 72 px).
const BIG: f32 = crate::entrance::BIG / 72.;

static OPENING_OVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static OPENING_FROM: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
thread_local! {
    /// The card's height as last laid out (the logo's way from the middle to its place depends on it).
    static CARD_H: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    /// Where the card last lay in the window.
    static CARD_AT: std::cell::Cell<Bounds<Pixels>> = std::cell::Cell::new(Bounds::default());
}

/// The card was laid out here.
fn stands(b: Bounds<Pixels>) {
    CARD_H.with(|c| c.set(f32::from(b.size.height)));
    CARD_AT.with(|c| c.set(b));
}

/// The card on its way out.
#[derive(Default)]
pub struct Leaving {
    shown: bool,
    from: Option<std::time::Instant>,
}

const LEAVES_MS: f32 = 340.;

/// The card as it goes, over what comes in its place: its ground with the season's things on it and the logo, going
/// up a little and fading, not gone from one frame to the next with whatever was playing round it.
pub fn leaving(root: &mut Root, lost: bool, window: &mut Window) -> Option<AnyElement> {
    let card = up(root) && !lost && mode(root) != Mode::Pick && super::first::has_password(root);
    let gone = root.card_leaving.shown && !card && !lost;
    root.card_leaving.shown = card;
    if gone {
        root.card_leaving.from = Some(std::time::Instant::now());
    }
    let k = root.card_leaving.from.filter(|_| !card)?.elapsed().as_secs_f32() * 1000. / LEAVES_MS;
    let at = CARD_AT.with(|c| c.get());
    if k >= 1. || at.size.height <= px(0.) {
        root.card_leaving.from = None;
        return None;
    }
    window.request_animation_frame();
    let off = k * k * (3. - 2. * k);
    let card = div()
            .absolute()
            .left(at.origin.x)
            .top(at.origin.y - px(14. * off))
            .w(at.size.width)
            .h(at.size.height)
            .rounded(px(R_HERO))
            .map(card_ground)
            .child(garland::layer(1.))
            .child(div().absolute().left((at.size.width - px(72.)) / 2.).top(px(40.)).child(garland::mascot(crate::crisp::logo(72., window), 72.)))
            .border_1()
            .border_color(ca(WHITE, 0.07))
            .shadow(menu_shadow(0.8 * (1. - off)))
            .opacity(1. - off);
    // (Frosted as it was on its page.)
    Some(div().absolute().inset_0().child(crate::scene::on_page(true)).child(card).child(crate::scene::on_page(false)).into_any_element())
}

/// How far into the opening this draw is, in ms; None when it is over (or was never to play).
fn opening_ms(root: &Root, window: &Window) -> Option<f32> {
    use std::sync::atomic::Ordering::Relaxed;
    if OPENING_OVER.load(Relaxed) {
        return None;
    }
    // BLOXKEEP_SHOT_INTRO=1300: a hidden shot of the opening at that moment; without it a shot has none.
    #[cfg(feature = "shot")]
    {
        let _ = root; // a shot's opening is set by its moment, never marked opened
        let at = std::env::var("BLOXKEEP_SHOT_INTRO").ok().and_then(|v| v.parse::<f32>().ok());
        if at.is_none() {
            OPENING_OVER.store(true, Relaxed);
        } else if CARD_H.with(|h| h.get()) == 0. {
            window.request_animation_frame();
        }
        return at;
    }
    #[cfg(not(feature = "shot"))]
    {
        // Until the window's opening (entrance.rs) hands over, the logo stands where that one leaves it, at its size:
        // this one starts from there, not as the page is first drawn unseen under it.
        if !root.entered {
            return Some(0.);
        }
        let ms = OPENING_FROM.get_or_init(std::time::Instant::now).elapsed().as_secs_f32() * 1000.;
        if ms >= OPENING_MS {
            OPENING_OVER.store(true, Relaxed);
            root.lock.opened.set(true);
            return None;
        }
        window.request_animation_frame();
        Some(ms)
    }
}

/// The opening plays on this screen now (or is about to, under the window's start logo): it brings in everything on it
/// itself, so the page isn't faded in as well (kit::app_in).
pub fn opening_plays(root: &Root) -> bool {
    up(root) && !super::first::up(root) && mode(root) != Mode::Pick && root.lock.updating != Some(true) && !OPENING_OVER.load(std::sync::atomic::Ordering::Relaxed)
}

/// The card shown has a season's things hung on it.
pub fn decorated(r: &Root) -> bool {
    up(r) && super::first::has_password(r) && !super::deco::season::today().lock.is_empty()
}

/// The opening is over with for this run: the first run's screens (first.rs) come in their own way.
pub fn opening_past() {
    OPENING_OVER.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn out_back(t: f32) -> f32 {
    let (c1, c3) = (1.7, 2.7);
    1. + c3 * (t - 1.).powi(3) + c1 * (t - 1.).powi(2)
}

fn out_cubic(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

/// The bricks that make the card's outline, along its edge (a `w`×`h` box): where each lands, when it leaves the
/// logo (round the logo, so they go out as a ring), and its colour (the logo's slates, a yellow one now and then).
fn edge_bricks(w: f32, h: f32) -> Vec<(f32, f32, f32, u32)> {
    const STEP: f32 = 38.;
    let mut places = Vec::new();
    let mut x = 24.;
    while x <= w - 24. {
        places.push((x, 0.));
        places.push((x, h));
        x += STEP;
    }
    let mut y = 24. + STEP;
    while y <= h - 24. - STEP {
        places.push((0., y));
        places.push((w, y));
        y += STEP;
    }
    places
        .into_iter()
        .enumerate()
        .map(|(i, (x, y))| {
            let ang = (y - h / 2.).atan2(x - w / 2.);
            let at = (ang + std::f32::consts::PI) / std::f32::consts::TAU * 160. + (i % 3) as f32 * 12.;
            let hex = if i % 5 == 0 { 0xf5c933 } else if i % 2 == 1 { 0x3b4250 } else { 0x4a5263 };
            (x, y, at, hex)
        })
        .collect()
}

/// The lock screen at `ms` of the opening: `lines` are the card's lines under the logo.
fn opening(layer: Div, lang: Option<Div>, lines: Vec<AnyElement>, sign: Div, ms: f32, window: &Window) -> AnyElement {
    const W: f32 = 456.;
    let h = CARD_H.with(|c| c.get());
    // The logo: up to its place (a little past it, then back) and back to its own size, from .12 s for .7 s.
    let fly = out_back(((ms - 120.) / 700.).clamp(0., 1.));
    let size = BIG + (1. - BIG) * fly.clamp(0., 1.);
    // (Its slot's middle is 76 px under the card's top; the card's middle is where the window's opening left it.)
    let away = (h / 2. - 76.) * (1. - fly.min(1.05));
    let lw = 72. * size;
    let logo = div().size(px(72.)).flex_none().relative().when(h > 0., |d| {
        // (In its place: the season's scene may begin with it.)
        if ms >= 820. {
            return d.child(garland::mascot(crate::crisp::logo(72., window), 72.));
        }
        d.child(img(crate::crisp::logo(72. * BIG * 1.2, window)).absolute().left(px((72. - lw) / 2.)).top(px((72. - lw) / 2. + away)).w(px(lw)).h(px(lw)).object_fit(ObjectFit::Fill))
    });
    // The card fills in behind the bricks as they land (from .38 s for .42 s).
    let fill = out_cubic(((ms - 380.) / 420.).clamp(0., 1.));
    let chrome = (h > 0. && fill > 0.).then(|| {
        div()
            .absolute()
            .left_0()
            .top_0()
            .w(px(W))
            .h(px(h))
            .rounded(px(R_HERO))
            .map(card_ground)
            .border_1()
            .border_color(ca(WHITE, 0.07))
            .shadow(menu_shadow(0.8 * fill))
            .opacity(fill)
    });
    // Its outline's bricks: out from behind the logo (.52 s each, a little past their place and back), then they
    // shrink into the edge and go (from .65 s for .3 s).
    let melt = ((ms - 650.) / 300.).clamp(0., 1.);
    let edge = (h > 0. && melt < 1.).then(|| {
        edge_bricks(W, h).into_iter().filter_map(move |(x, y, at, hex)| {
            let k = (ms - at) / 520.;
            if k <= 0. {
                return None;
            }
            let p = out_back(k.clamp(0., 1.));
            let (bx, by) = (W / 2. + (x - W / 2.) * p, h / 2. + (y - h / 2.) * p);
            let side = 12. * (1. - melt * 0.7);
            Some(
                div()
                    .absolute()
                    .left(px(bx - side / 2.))
                    .top(px(by - side / 2.))
                    .size(px(side))
                    .rounded(px(2.5))
                    .bg(rgb(hex))
                    .overflow_hidden()
                    .opacity(1. - melt)
                    .child(div().w_full().h(px(2.)).bg(ca(WHITE, 0.16))),
            )
        })
    });
    let mut card = div()
        .relative()
        .w(px(W))
        .pt(px(40.))
        .px(px(40.))
        .pb(px(32.))
        .flex()
        .flex_col()
        .items_center()
        .child(canvas(|b, _, _| stands(b), |_, _, _, _| {}).absolute().inset_0())
        .children(chrome)
        .children(edge.into_iter().flatten())
        .child(garland::layer(((ms - 620.) / 600.).clamp(0., 1.)))
        .child(logo);
    for (i, line) in lines.into_iter().enumerate() {
        // Each .42 s, the first .56 s in, the next every .06 s (six of them).
        let e = out_cubic(((ms - 560. - 60. * i.min(5) as f32) / 420.).clamp(0., 1.));
        card = card.child(div().w_full().flex().flex_col().items_center().relative().top(px((1. - e) * 12.)).opacity(e).child(line));
    }
    let late = ((ms - 450.) / 500.).clamp(0., 1.);
    layer.child(middle(card)).child(sign.opacity(late)).children(lang).into_any_element()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Create,
    Unlock,
    Pick,
}

fn vaults(r: &Root) -> &bk_base::state::VaultsDto {
    &r.state.vaults
}

/// A vault is being added: the form asks its name too.
pub fn adding(r: &Root) -> bool {
    vaults(r).adding
}

pub fn mode(r: &Root) -> Mode {
    if vaults(r).pick {
        Mode::Pick
    } else if adding(r) || !r.state.vault_exists {
        Mode::Create
    } else {
        Mode::Unlock
    }
}

/// This screen is up: the vault is closed, or the picker / the new-vault form is over the open one.
pub fn up(r: &Root) -> bool {
    r.locked() || vaults(r).pick || adding(r)
}

/// Something was typed in a password box: the old problem goes.
pub fn typed(r: &mut Root) {
    r.lock.said = None;
    r.lock.wrong = 0;
}

/// An update found before the unlock takes the screen while it installs, unless something was already typed (they're
/// on their way in); decided once per update offered, and the app keeps the answer (Lock.tsx).
pub fn settle(r: &mut Root, cx: &mut Context<Root>) {
    let offer = mode(r) != Mode::Pick && r.state.lock_update.is_some();
    if !offer {
        r.lock.updating = None;
        return;
    }
    if r.lock.updating.is_some() {
        return;
    }
    let go = r.state.lock_update.as_ref().and_then(|l| l.go);
    let typed = !r.lock_pw.read(cx).value().is_empty() || !r.lock_pw2.read(cx).value().is_empty();
    let take = go.unwrap_or(!typed);
    r.lock.updating = Some(take);
    if go.is_none() {
        r.send(Cmd::UpdateAtLock { go: take });
    }
}

/// A command of this screen's; the app's refusal is said as a notice.
pub(super) fn run(r: &mut Root, cmd: Cmd, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let rx = link.typed::<()>(cmd);
    cx.spawn(async move |this, cx| {
        if let Ok(Err(why)) = rx.await {
            let _ = this.update(cx, |r, cx| {
                r.toast = Some((why.to_string(), "bad".into()));
                cx.notify();
            });
        }
    })
    .detach();
}

/// Enter in a box, or the button.
pub fn submit(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let mode = mode(r);
    if r.lock.busy || mode == Mode::Pick {
        return;
    }
    let Some(link) = r.link.clone() else { return };
    let create = mode == Mode::Create;
    let pw = r.lock_pw.read(cx).value().to_string();
    let refuse = |r: &mut Root, key: &str, wrong: u8, cx: &mut Context<Root>| {
        r.lock.said = Some(r.tr(key));
        r.lock.wrong = wrong;
        r.lock.noes += 1;
        cx.notify();
    };
    if create {
        if pw.chars().count() < 6 {
            return refuse(r, "lock.short", 1, cx);
        }
        if pw.trim().is_empty() {
            return refuse(r, "lock.blank", 1, cx);
        }
        if pw != r.lock_pw2.read(cx).value().as_ref() {
            return refuse(r, "lock.mismatch", 2, cx);
        }
    } else if pw.is_empty() {
        return refuse(r, "lock.empty", 1, cx);
    }
    let first = create && super::first::stage(r) == Some(super::first::Stage::Password);
    let name = if adding(r) { r.vault_name.read(cx).value().to_string() } else { String::new() };
    r.lock.busy = true;
    typed(r);
    cx.notify();
    let rx = link.open_vault(pw, create.then_some(name));
    cx.spawn_in(window, async move |this, cx| {
        let answer = rx.await;
        let _ = this.update_in(cx, |r, window, cx| {
            r.lock.busy = false;
            match answer {
                // The app's state, with the vault open (it sends it again as it goes on loading).
                Ok(Ok(state)) => {
                    if first {
                        super::first::vault_made();
                    }
                    r.set_state(state.into(), window, cx)
                }
                Ok(Err(why)) => {
                    r.lock.said = Some(why);
                    r.lock.wrong = 1;
                    r.lock.noes += 1;
                    r.lock.refused += 1;
                }
                Err(_) => r.lock.said = Some(r.tr("common.noBridge")),
            }
            cx.notify();
        });
    })
    .detach();
}

/// Words with the page's marks taken out (the web page's text has <b>…</b> in it).
pub fn plain(text: String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for ch in text.chars() {
        match ch {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Words people here build passwords from that the estimator's English lists don't hold: Vietnamese favourites and
/// the app's and Roblox's own names.
const OWN_WORDS: &[&str] = &[
    "bloxkeep", "roblox", "blox", "robux", "matkhau", "anhyeuem", "emyeuanh", "yeuem", "yeuanh", "iloveyou", "vietnam", "saigon", "hanoi", "conmeo",
    "concho", "deptrai", "xinhgai", "minhanh", "hoang", "nguyen", "tran", "pham", "huynh", "phan", "trang", "linh", "huong", "tuan", "dung", "khanh",
];

/// A master password's strength: 0 to 4 (zxcvbn's score: how many guesses it would take, from common passwords,
/// dictionary words, keyboard runs, dates and repeats, not from which kinds of characters it has) and its word. Only a
/// guide: any 6+ characters do. The old count of character kinds called "Password1!" strong and a long phrase of plain
/// words weak.
pub fn strength(v: &str) -> (usize, &'static str) {
    if v.is_empty() {
        return (0, "weak");
    }
    // (The estimator is slow past a hundred characters and sure by then.)
    let head: String = v.chars().take(100).collect();
    let score = u8::from(zxcvbn::zxcvbn(&head, OWN_WORDS).score()) as usize;
    // (Strong only at the top: a 3 still fell to names and years, "minhhoang123", "trangxinhgai99".)
    (score, if score <= 1 { "weak" } else if score <= 3 { "ok" } else { "strong" })
}

/// "5 minutes", "1 hour", "2 hours" (app.js autoLockText).
fn auto_text(root: &Root, minutes: i64) -> String {
    if minutes < 60 {
        root.i18n.tv("lock.autoMin", &[("n", &minutes.to_string())])
    } else if minutes == 60 {
        root.tr("lock.autoHour1")
    } else {
        root.i18n.tv("lock.autoHours", &[("n", &(minutes / 60).to_string())])
    }
}

/// A vault's face: its picture, or the first letter of its name on a colour of its own (the same one every time:
/// Vaults.tsx's FNV-1a over its id).
///
/// The picture is drawn from a copy at the box's pixels (images::pic_sq), as other pictures are: drawn from its file
/// (GPUI's `img(path)`), it was decoded whole and its pixels kept for the rest of the run, a user's 2560×1494 vault
/// picture 14.6 MB in memory and as much again on the graphics card for a 30 px face (error.log, 2026-11-20).
pub fn face(id: &str, name: &str, picture: Option<&str>, size: f32, radius: f32, letter: f32, cx: &mut App) -> Div {
    const COLORS: [u32; 8] = [0x2563eb, 0x15803d, 0xb45309, 0xdc2626, 0x7c3aed, 0x0e7490, 0xbe185d, 0x0f766e];
    let mut h: u32 = 2166136261;
    for u in id.encode_utf16() {
        h = (h ^ u as u32).wrapping_mul(16777619);
    }
    h ^= h >> 16;
    h = h.wrapping_mul(0x45d9f3b);
    h ^= h >> 16;
    let base = div().size(px(size)).flex_none().rounded(px(radius)).overflow_hidden().flex().items_center().justify_center();
    let file = picture.and_then(crate::images::user);
    match file {
        Some(file) => {
            let url = format!("file:///{}", file.display());
            base.when_some(crate::images::pic_sq(&url, size, cx), |d, p| d.child(img(p).size_full().object_fit(ObjectFit::Cover)))
        }
        None => {
            let first: String = name.trim().chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
            base.bg(c(COLORS[(h % 8) as usize])).text_color(c(WHITE)).text_size(px(letter)).font_weight(FontWeight::BOLD).child(first)
        }
    }
}

/// The faint dots behind the card: one every 26 px, fading out from the middle (the web page's .dots and its mask).
/// Dots per side of one painted block of the grid.
const DOT_BLOCK: usize = 4;
thread_local! {
    // One white mask for every opacity level. Only the current DPI is kept.
    static DOT_TILE: std::cell::RefCell<Option<(u32, std::sync::Arc<RenderImage>)>> = const { std::cell::RefCell::new(None) };
}

pub fn let_go(window: &mut Window) {
    if let Some((_, old)) = DOT_TILE.with(|t| t.borrow_mut().take()) {
        let _ = window.drop_image(old);
    }
}

fn dot_tile(side: u32, scale: f32) -> Option<RenderImage> {
    let mut px_buf = vec![0u8; (side * side * 4) as usize];
    for i in 0..DOT_BLOCK {
        for j in 0..DOT_BLOCK {
            // Each dot 2 points square around 13 + 26·n, as the grid had them.
            let (x0, y0) = (((12. + 26. * i as f32) * scale).round() as u32, ((12. + 26. * j as f32) * scale).round() as u32);
            let (x1, y1) = (((14. + 26. * i as f32) * scale).round() as u32, ((14. + 26. * j as f32) * scale).round() as u32);
            for y in y0..y1.min(side) {
                for x in x0..x1.min(side) {
                    let at = ((y * side + x) * 4) as usize;
                    px_buf[at..at + 4].copy_from_slice(&[255; 4]);
                }
            }
        }
    }
    let buffer = image::RgbaImage::from_raw(side, side, px_buf)?;
    Some(RenderImage::new(vec![image::Frame::new(buffer)]))
}

/// A faint grid of dots, brightest in the middle. Drawn as blocks of dots made once per window scale (about 350 pictures
/// on a big screen), not one shape a dot (about 5000 every frame).
fn dots() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, _, window, _| {
            let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let reach = 0.7 * (w * w + h * h).sqrt() / 2.;
            let scale = window.scale_factor();
            let block = 26. * DOT_BLOCK as f32;
            let side = (block * scale).round().max(1.) as u32;
            let Some(tile) = DOT_TILE.with(|t| {
                let mut slot = t.borrow_mut();
                if slot.as_ref().is_none_or(|(s, _)| *s != side) {
                    if let Some((_, old)) = slot.take() {
                        let _ = window.drop_image(old);
                    }
                    *slot = Some((side, std::sync::Arc::new(dot_tile(side, scale)?)));
                }
                slot.as_ref().map(|(_, tile)| tile.clone())
            }) else { return };
            let snap = |v: f32| (v * scale).round() / scale;
            let shown = side as f32 / scale;
            let mut by = 0.;
            while by < h {
                let mut bx = 0.;
                while bx < w {
                    // The faintness at the block's middle, in steps.
                    let (cx_, cy_) = (bx + block / 2., by + block / 2.);
                    let far = ((cx_ - w / 2.).powi(2) + (cy_ - h / 2.).powi(2)).sqrt();
                    let a = 0.11 * (1. - far / reach);
                    if a > 0.004 {
                        let x = snap(f32::from(bounds.origin.x) + bx);
                        let y = snap(f32::from(bounds.origin.y) + by);
                        let at = Bounds::new(point(px(x), px(y)), size(px(shown), px(shown)));
                        window.with_element_opacity(Some(a), |w| {
                            let _ = w.paint_image(at, at, Corners::all(px(0.)), tile.clone(), 0, false);
                        });
                    }
                    bx += block;
                }
                by += block;
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The language, top right, before anything is unlocked: the list Settings › Appearance has.
fn lang_switch(root: &Root, cx: &mut Context<Root>) -> Div {
    let pick = super::settings::chips(root, cx, "lock-lang", crate::lang::picker_items(), &root.i18n.lang, |r, v, cx| {
        r.send(Cmd::SetLanguage { language: v.to_string() });
        cx.notify();
    });
    div().absolute().top(px(18.)).right(px(22.)).child(pick)
}

/// A link in the card's last lines.
fn link(id: &'static str, label: String) -> Stateful<Div> {
    focusable(div().id(id)).text_size(px(T_M)).text_color(c(TEXT_2)).cursor_pointer().hover(|s| s.text_color(c(TEXT))).child(label)
}

/// What the lock screen shows, in the middle of its room. Where the window is too low for it (the smallest, 500 px
/// high: the new vault's card is taller than its room), it starts at the top and the rest is a scroll away: laid in
/// the middle whatever its height, its top and its foot were cut with no way to reach them (the shots of every size,
/// 2026-11-18).
fn middle(el: impl IntoElement) -> Stateful<Div> {
    div().id("lock-middle").size_full().overflow_y_scroll().flex().flex_col().items_center().child(div().flex_none().my_auto().py(px(12.)).child(el))
}

fn card() -> Div {
    div()
        .w(px(456.))
        .pt(px(40.))
        .px(px(40.))
        .pb(px(32.))
        .flex()
        .flex_col()
        .items_center()
        .rounded(px(R_HERO))
        .relative()
        .map(card_ground)
        .child(garland::layer(1.))
        // (How tall it stands, for what is laid round it: `signature`.)
        .child(canvas(|b, _, _| stands(b), |_, _, _, _| {}).absolute().inset_0())
        .border_1()
        .border_color(ca(WHITE, 0.07))
        .shadow(menu_shadow(0.8))
}

/// The card's ground: the panel's fill, and on a theme that frosts its picture the frosted picture under it with what
/// the card's words need of the theme's ground (scene::frost_lazy). The fill alone, thin on a custom theme at a low
/// fade, let the sharp picture through behind the words (over a light wallpaper).
pub(super) fn card_ground(card: Div) -> Div {
    if !crate::theme::frosted() {
        return card.bg(c(PANEL));
    }
    // (Its place is the caller's: the card as it opens is laid by hand, absolute, and a `relative` here put it in the
    // card's own flow instead, where it pushed the card's lines out and grew with the card it measures: the opening
    // showed a tall empty pane for its few seconds, alpha.22, a screenshot.)
    card.child(crate::scene::frost_lazy(Corners::all(px(R_HERO - 1.)), |_| c(PANEL)))
}

/// Under the card, near the foot of the window: whose screen this is, quietly (Bloxkeep, what it is, its version).
fn signature(root: &Root, cx: &App) -> Div {
    let version = root.state.update.current.as_str();
    let mut parts = vec![("Bloxkeep".to_string(), None), (root.tr("brand.sub"), None)];
    if !version.is_empty() {
        parts.push((format!("v{version}"), None));
    }
    // No room for it under the card (the smallest window, 500 px high): left out, it lay over the card's last line.
    let room = (root.window_h.get() - CARD_H.with(|c| c.get())) / 2.;
    if room < 64. {
        return div();
    }
    // (On a picture too light along its foot for these words: on the ground the language switch has, as a pill.)
    let line = facts(parts).text_size(px(T_M)).text_color(c(MUTED));
    let line = if crate::scene::foot_reads(cx) { line } else { div().h(px(30.)).px(px(14.)).flex().items_center().rounded_full().bg(c(RAISED)).child(line.text_color(c(TEXT_2))) };
    div().absolute().bottom(px(if crate::scene::foot_reads(cx) { 26. } else { 20. })).left_0().right_0().flex().justify_center().child(line)
}

/// The main button of the card, full width and flat (the raised base under it was taken out, 2026-11-12).
fn go_block(el: impl IntoElement) -> Div {
    div().w_full().child(el)
}

/// Back, top left: to the open vault (the picker is over it), or out of the new vault's form.
fn back(root: &Root, cmd: Cmd, cx: &mut Context<Root>) -> Div {
    div().absolute().top(px(18.)).left(px(18.)).child(
        Button::new("vp-back", root.tr("vault.back")).icon("chevronLeft").on_click(cx.listener(move |r, _, _, cx| run(r, cmd.clone(), cx))),
    )
}

/// The first open asks the language before anything else: no one has picked one yet (Windows' own is shown) and the
/// new vault's form is next.
fn asks_language(root: &Root, mode: Mode) -> bool {
    mode == Mode::Create && !adding(root) && !root.state.language_chosen
}

/// A row of the language step's list.
const LANG_ROW: f32 = H_L;

/// The first open's language step, in the card the password form has: the languages each by its own name, Windows'
/// own first (picked already) and the rest A to Z under a line, a tick on the one shown; a row clicked shows the
/// whole screen in it at once, Continue keeps it. (After elementary OS's installer, which asks the language first with
/// the detected one on top, and WebNovel's language list: names in their own script, a tick on the chosen.)
fn language_lines(root: &Root, cx: &mut Context<Root>) -> Vec<AnyElement> {
    let system = Some(root.state.system_language.as_str()).unwrap_or("en").to_string();
    let shown = root.i18n.lang.to_string();
    let mut items = crate::lang::picker_items();
    if let Some(i) = items.iter().position(|(code, _, _)| *code == system) {
        let first = items.remove(i);
        items.insert(0, first);
    }
    // As tall as the window leaves room for beside the rest of the card (Continue never a scroll away, 500 px high
    // too), at most seven and a half rows: the half row says there are more below.
    let room = (root.window_h.get() - 420.).clamp(LANG_ROW * 2.2, LANG_ROW * 7.5);
    let mut list = div().id("lang-first-list").w_full().max_h(px(room)).overflow_y_scroll().py(px(4.)).flex().flex_col().rounded(px(R_M)).bg(c(INSET)).border_1().border_color(c(LINE));
    for (i, (code, name, _)) in items.into_iter().enumerate() {
        if i == 1 {
            list = list.child(div().flex_none().mx(px(14.)).my(px(4.)).h(px(1.)).bg(c(LINE)));
        }
        let on = code == shown;
        list = list.child(
            focusable(div().id(SharedString::from(format!("lang-first-{code}"))))
                .flex_none()
                .h(px(LANG_ROW))
                .mx(px(4.))
                .px(px(12.))
                .flex()
                .items_center()
                .justify_between()
                .rounded(px(R_S))
                .cursor_pointer()
                .text_size(px(T_L))
                .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                .when(on, |d| d.font_weight(FontWeight::SEMIBOLD).bg(ca(WHITE, 0.05)))
                .hover(|d| d.bg(ca(WHITE, 0.07)).text_color(c(TEXT)))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.send(Cmd::TryLanguage { language: code.to_string() });
                    cx.notify();
                }))
                .child(name)
                .when(on, |d| d.child(icon("check", 16., c(FACE)))),
        );
    }
    let place = format!("{} › {}", root.tr("nav.settings"), root.tr("set.appearance"));
    vec![
        div().mt(px(22.)).text_size(px(T_STAGE)).line_height(px(32.)).font_weight(FontWeight::BOLD).text_center().child(root.tr("lock.langTitle")).into_any_element(),
        div().mt(px(8.)).mb(px(22.)).text_size(px(T_L)).line_height(px(21.)).text_color(c(TEXT_2)).text_center().child(root.i18n.tv("lock.langText", &[("where", &place)])).into_any_element(),
        list.into_any_element(),
        go_block(
            focusable(div().id("lang-first-go"))
                .mt(px(20.))
                .h(px(H_XL))
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(R_M))
                .bg(c(FACE))
                .text_color(c(INK))
                .text_size(px(T_L))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(|d| d.bg(c(FACE_HI)))
                .active(|d| d.bg(c(FACE_DOWN)))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.send(Cmd::SetLanguage { language: shown.clone().to_string() });
                    cx.notify();
                }))
                .child(root.tr("lock.langGo")),
        )
        .into_any_element(),
    ]
}

pub fn lock(root: &Root, window: &mut Window, cx: &mut Context<Root>) -> AnyElement {
    let mode = mode(root);
    // The first run's password step (first.rs): the same card, its words beside it where there is room.
    let first = mode == Mode::Create && super::first::up(root);
    let beside = first && super::first::words_beside(window);
    // (The language step has the languages in its card: no switch in the corner over it.)
    let asking = !first && asks_language(root, mode);
    // The opening plays on the first password screen only (not over the vault picker, nor an update installing).
    let intro = if first || mode == Mode::Pick || root.lock.updating == Some(true) { None } else { opening_ms(root, window) };
    // The dots dress a plain ground; over a painting they lay on its walls and water as specks.
    let unpainted = crate::theme::backdrop().is_none();
    let layer = match intro {
        // (The dots come up .1 s after the card starts, over .6 s; the language switch with the last lines.)
        Some(ms) => div()
            .size_full()
            .relative()
            .when(unpainted, |d| d.child(div().absolute().top_0().left_0().size_full().opacity(((ms - 100.) / 600.).clamp(0., 1.)).child(dots()))),
        None => div().size_full().relative().when(unpainted, |d| d.child(dots())),
    };
    // (Put down last: in a narrow window the season's flowers and lanterns reach the corner, and lay over its words.)
    let lang = (!asking && !first).then(|| lang_switch(root, cx).opacity(intro.map_or(1., |ms| ((ms - 450.) / 500.).clamp(0., 1.))));
    let v = vaults(root);
    let current = v.current.as_deref().unwrap_or_default();
    if mode == Mode::Pick {
        return layer
            .when(!current.is_empty(), |d| d.child(back(root, Cmd::CloseVaultPicker, cx)))
            .child(middle(picker(root, window, cx)))
            .children(lang)
            .into_any_element();
    }
    let adding = adding(root);
    let layer = layer.when(adding, |d| d.child(back(root, Cmd::CancelAddVault, cx)));
    if root.lock.updating == Some(true) {
        return layer.child(middle(update(root, window, cx))).child(signature(root, cx)).children(lang).into_any_element();
    }

    if asking {
        let lines = language_lines(root, cx);
        return finish(root, layer, lang, lines, intro, window, cx);
    }
    let create = mode == Mode::Create;
    let busy = root.lock.busy;
    let screen_lock = root.state.screen_lock.is_some();
    let listed = v.list.len();
    let boxed = |state: &Entity<InputState>, bad: bool| {
        div()
            .w_full()
            .h(px(H_XL))
            .pl(px(14.))
            .pr(px(6.))
            .flex()
            .items_center()
            .gap(px(4.))
            .rounded(px(R_M))
            .bg(c(INSET))
            .border_1()
            // As the kit's fields: a border that can be seen at rest, stronger under the pointer.
            .border_color(if bad { c(BAD) } else { ca(TEXT, 0.26) })
            .when(!bad, |d| d.hover(|s| s.border_color(ca(TEXT, 0.5))))
            .text_size(px(T_L))
            .text_color(c(TEXT))
            .child(div().flex_1().min_w_0().child(Input::new(state).appearance(false).px_0()))
    };
    // The eye, in the first box: both boxes show what is typed, or hide it again.
    let eye = IconButton::new("lock-eye", if root.lock.shown { "eyeOff" } else { "eye" })
        .size(H_M)
        .tip(root.tr(if root.lock.shown { "lock.hidePw" } else { "lock.showPw" }))
        .on_click(cx.listener(|r, _, window, cx| {
            r.lock.shown = !r.lock.shown;
            let masked = !r.lock.shown;
            r.lock_pw.update(cx, |s, cx| s.set_masked(masked, window, cx));
            r.lock_pw2.update(cx, |s, cx| s.set_masked(masked, window, cx));
            cx.notify();
        }));
    // Locked by itself after the PC sat unused, or while it was in use: what kept running.
    let notice = if create {
        None
    } else if let Some(m) = root.state.screen_lock.as_ref().map(|x| &x.minutes).map(|v| *v as i64) {
        Some(root.i18n.tv("lock.auto", &[("t", &auto_text(root, m))]))
    } else if root.seen_open && root.locked() {
        Some(root.tr("lock.paused"))
    } else {
        None
    };
    let typed = root.lock_pw.read(cx).value().to_string();
    // (Only while a new password is made: unlocking, the estimator ran on every redraw as the password was typed and
    // kept its 3 MB of word lists for good, a real error.log.)
    let (score, level) = if create { strength(&typed) } else { (0, "weak") };
    // Shots never show the PC's own Caps Lock.
    let caps = window.capslock().on && !(cfg!(feature = "shot") && std::env::var("BLOXKEEP_KEPT").is_ok());

    let mut lines: Vec<AnyElement> = Vec::new();
    // Which vault this is, once there are several (or one is being added), and the way to another.
    if !current.is_empty() && (listed > 1 || adding) {
        let name = v.name.as_deref().unwrap_or_default().to_string();
        lines.push(
            div()
                .mt(px(18.))
                .pl(px(4.))
                .pr(px(14.))
                .py(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(10.))
                .rounded(px(R_L))
                .bg(ca(WHITE, 0.045))
                .border_1()
                .border_color(c(LINE))
                .child(face(current, &name, v.picture.as_deref(), 30., R_S, 14., cx))
                .child(div().max_w(px(180.)).truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(name))
                .when(!adding && !screen_lock, |d| {
                    d.child(div().w(px(1.)).h(px(14.)).bg(c(LINE))).child(link("lock-switch", root.tr("vault.switch")).on_click(cx.listener(|r, _, _, cx| run(r, Cmd::PickVault, cx))))
                })
                .into_any_element(),
        );
    }
    if beside {
        lines.push(div().h(px(28.)).into_any_element());
    }
    lines.extend((!beside).then(|| {
        div()
            .mt(px(22.))
            .text_size(px(T_STAGE))
            .line_height(px(32.))
            .font_weight(FontWeight::BOLD)
            .text_center()
            .child(root.tr(if adding { "vault.newTitle" } else if create { "lock.createTitle" } else { "lock.unlockTitle" }))
            .into_any_element()
    }));
    lines.extend((!beside).then(|| {
        div()
            .mt(px(8.))
            .mb(px(if notice.is_some() { 14. } else { 26. }))
            .text_size(px(T_L))
            .line_height(px(21.))
            .text_color(c(TEXT_2))
            .text_center()
            .child(plain(root.tr(if adding { "vault.newText" } else if create { "lock.createText" } else { "lock.unlockText" })))
            .into_any_element()
    }));
    if let Some(n) = notice {
        lines.push(div().mb(px(24.)).px(px(12.)).py(px(8.)).rounded(px(R_M)).bg(ca(WHITE, 0.04)).text_size(px(T_S)).line_height(px(17.)).text_color(c(MUTED)).text_center().child(n).into_any_element());
    }
    // (A try turned down shakes the boxes.)
    let mut stack = div().w_full().flex().flex_col().gap(px(10.));
    if adding {
        stack = stack.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(root.tr("vault.name")))
                .child(boxed(&root.vault_name, false)),
        );
    }
    stack = stack.child(boxed(&root.lock_pw, root.lock.wrong == 1).child(eye));
    if create {
        let part = if typed.is_empty() { 0. } else { (score as f32 + 1.) * 0.2 };
        let tone = match level {
            "weak" => BAD,
            "ok" => WARN,
            _ => OK,
        };
        stack = stack.child(boxed(&root.lock_pw2, root.lock.wrong == 2)).child(
            div()
                .h(px(16.))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().flex_1().h(px(4.)).rounded_full().bg(c(RAISED_2)).child(div().h_full().rounded_full().bg(c(tone)).with_spring("pw-meter", SpringAnimation::new(EASE).to(part), |d, w| d.w(relative(w.clamp(0., 1.))))))
                // Before anything is typed the bar says what it is for (an empty bar with no word, review 8.2).
                .child(div().w(px(64.)).flex_none().text_size(px(T_S)).text_color(if typed.is_empty() { c(MUTED) } else { c(tone) }).child(root.tr(if typed.is_empty() { "lock.strength.none".to_string() } else { format!("lock.strength.{level}") }.as_str()))),
        );
    }
    lines.push(div().w_full().child(shake(root.lock.noes, stack)).into_any_element());
    if caps {
        lines.push(div().mt(px(10.)).flex().items_center().justify_center().gap(px(6.)).text_size(px(T_M)).text_color(c(WARN)).child(icon("alert", 14., c(WARN))).child(root.tr("lock.caps")).into_any_element());
    }
    lines.push(
        div()
            .w_full()
            .min_h(px(18.))
            .mt(px(6.))
            .mb(px(8.))
            .text_size(px(T_M))
            .line_height(px(18.))
            .text_color(c(BAD))
            .text_center()
            .child(root.lock.said.clone().unwrap_or_default())
            .into_any_element(),
    );
    // From the second refused password: the way on (the two links below; not when it locked by itself).
    if root.lock.refused >= 2 && !create && !screen_lock {
        lines.push(div().mb(px(10.)).text_size(px(T_M)).line_height(px(17.)).text_color(c(MUTED)).text_center().child(root.tr("lock.forgot")).into_any_element());
    }
    lines.push(go_block(
        focusable(div().id("lock-go"))
            .h(px(H_XL))
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(R_M))
            .bg(c(FACE))
            .text_color(c(INK))
            .text_size(px(T_L))
            .font_weight(FontWeight::SEMIBOLD)
            .gap(px(8.))
            .map(|d| if busy { d.opacity(0.75).child(spinner(15., c(INK))) } else { d.cursor_pointer().hover(|d| d.bg(c(FACE_HI))).active(|d| d.bg(c(FACE_DOWN))) })
            .on_click(cx.listener(|r, _, window, cx| submit(r, window, cx)))
            .child(root.tr(if first { "lock.langGo" } else if create { "lock.create" } else { "lock.unlock" })),
    )
    .into_any_element());
    // Set up: a backup instead. Unlock: a backup (a forgotten master password can't be recovered) or another vault.
    // (The first run has it on its welcome.)
    if !screen_lock && !adding && !first {
        lines.push(
            div()
                .mt(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(10.))
                .child(link("lock-restore", root.tr("lock.restore")).on_click(cx.listener(|r, _, _, cx| run(r, Cmd::RestoreBackup, cx))))
                .when(!create, |d| {
                    d.child(crate::kit::sep())
                        .child(link("lock-new-vault", root.tr("vault.new")).on_click(cx.listener(|r, _, _, cx| run(r, Cmd::AddVault, cx))))
                })
                .into_any_element(),
        );
    }
    // For someone who signs in to Roblox only in their own browser: Multi-Roblox without a vault or accounts.
    if create && !adding {
        let on = root.state.multi_at_start;
        let line = div().mt(px(16.)).flex().flex_col().items_center().gap(px(8.));
        let armed = Some(root.state.multi.armed).unwrap_or(false);
        lines.push(if on {
            line.when(armed, |d| d.child(div().text_size(px(T_M)).line_height(px(17.)).text_color(c(TEXT_2)).text_center().child(root.tr("lock.multiOnlyOn"))))
                // Roblox was open when it was turned on: it starts once every Roblox is closed.
                .when(!armed, |d| d.child(root.multi_blocked_note(cx).max_w(px(460.)).px(px(14.)).py(px(10.)).rounded(px(R_M)).bg(ca(WARN, 0.1))))
                .child(link("lock-multi-off", root.tr("lock.multiOnlyOff")).on_click(cx.listener(|r, _, _, cx| run(r, Cmd::MultiOnly { on: false }, cx))))
                .when(root.state.close_to_tray, |d| {
                    d.child(Button::new("lock-close", root.tr("lock.closeWin")).on_click(cx.listener(|r, _, _, _| r.send(Cmd::Window { action: "close".into() }))))
                })
                .into_any_element()
        } else {
            line.child(link("lock-multi", root.tr("lock.multiOnly")).on_click(cx.listener(|r, _, window, cx| {
                r.confirm(r.tr("set.multiConfirmTitle"), r.tr("set.multiConfirm"), r.tr("set.multiOk"), false, None, window, cx, |r, cx| {
                    let Some(link) = r.link.clone() else { return };
                    let rx = link.typed::<()>(Cmd::MultiOnly { on: true });
                    answer(rx, cx, move |r, answer, cx| {
                        r.toast = Some(match answer {
                            Ok(Ok(_)) => (r.tr("lock.multiOnlyDone"), "ok".into()),
                            Ok(Err(why)) => (why.to_string(), "bad".into()),
                            Err(_) => return,
                        });
                        cx.notify();
                    });
                });
            })))
            .into_any_element()
        });
    }

    if first {
        let card = filled(root, lines, window);
        return super::first::beside(root, card, window, cx);
    }
    finish(root, layer, lang, lines, intro, window, cx)
}

/// The card with its lines on the screen: the opening while it plays, else the card as it stands (or coming in).
fn finish(root: &Root, layer: Div, lang: Option<Div>, lines: Vec<AnyElement>, intro: Option<f32>, window: &mut Window, cx: &mut Context<Root>) -> AnyElement {
    if let Some(ms) = intro {
        return opening(layer, lang, lines, signature(root, cx), ms, window);
    }
    let box_ = filled(root, lines, window);
    layer.child(middle(box_)).child(signature(root, cx)).children(lang).into_any_element()
}

/// The card, its logo and its lines, coming in.
fn filled(root: &Root, lines: Vec<AnyElement>, window: &mut Window) -> Div {
    // The screen that played the opening stands as it is (the page's .opened: no second entrance once it is over).
    // Any later one (after a lock): the logo pops out, and the lines under it come in one after another.
    let mut box_ = if root.lock.opened.get() {
        card().child(garland::mascot(crate::crisp::logo(72., window),72.))
    } else {
        let logo = crate::crisp::logo(72. * 1.2, window);
        card().child(pop_out("lock-logo", 72., move |s| garland::mascot(logo.clone(),s)))
    };
    for (i, line) in lines.into_iter().enumerate() {
        let line = div().w_full().flex().flex_col().items_center().child(line);
        box_ = if root.lock.opened.get() { box_.child(line) } else { box_.child(line_in("lock-line", i.min(6), line)) };
    }
    box_
}

/// An update found before the unlock, installing: its bar, and the way to unlock now instead (Lock.tsx's lock-update).
fn update(root: &Root, window: &Window, cx: &mut Context<Root>) -> Div {
    let u = &root.state.update;
    let ready = Some(u.status.as_str()) == Some("ready");
    let percent = if ready { 100. } else { f64::from(u.progress).round().clamp(0., 100.) };
    let version = u.version.as_deref().unwrap_or_default();
    // A quiet fix shows no number: it is the version it fixes, as the app shows it.
    let title = if u.quiet || version.is_empty() { root.tr("lock.upd.title") } else { root.i18n.tv("lock.upd.titleV", &[("v", version)]) };
    card()
        .child(img(crate::crisp::logo(72., window)).size(px(72.)))
        .child(div().mt(px(22.)).text_size(px(T_STAGE)).line_height(px(32.)).font_weight(FontWeight::BOLD).text_center().child(title))
        .child(div().mt(px(8.)).mb(px(26.)).text_size(px(T_L)).line_height(px(21.)).text_color(c(TEXT_2)).text_center().child(root.tr("lock.upd.note")))
        .child(
            div()
                .w_full()
                .p(px(16.))
                .rounded(px(R_L))
                .bg(c(INSET))
                .border_1()
                .border_color(c(LINE))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .text_size(px(T_M))
                        .child(if ready { spinner(14., c(FACE)).into_any_element() } else { icon("download", 15., c(MUTED)).into_any_element() })
                        .child(div().flex_1().min_w_0().truncate().text_color(c(TEXT_2)).font_features(tnum()).child(if ready { root.tr("lock.upd.install") } else { root.i18n.tv("lock.upd.get", &[("p", &(percent as i64).to_string())]) })),
                )
                .child(div().w_full().h(px(6.)).rounded_full().bg(c(RAISED_2)).child(div().h_full().rounded_full().bg(c(FACE)).with_spring("lock-upd", SpringAnimation::new(EASE).to(percent as f32 / 100.), |d, w| d.w(relative(w.clamp(0., 1.)))))),
        )
        .when(!ready, |d| {
            d.child(div().mt(px(20.)).child(Button::new("lock-update-later", root.tr("lock.upd.later")).quiet().tip(root.tr("lock.upd.laterTip")).on_click(cx.listener(|r, _, _, cx| {
                r.lock.updating = Some(false);
                r.lock.focused = false;
                r.send(Cmd::UpdateAtLock { go: false });
                cx.notify();
            }))))
        })
}

/// "Choose a vault": a tile each (the one used last marked), + to add one, x to take one off this PC, and whether to
/// ask each time Bloxkeep starts (Vaults.tsx's VaultPicker).
fn picker(root: &Root, window: &Window, cx: &mut Context<Root>) -> Div {
    let v = vaults(root);
    let current = v.current.as_deref().unwrap_or_default();
    let open = v.open.as_deref().unwrap_or_default();
    let list = &v.list;
    let name_under = |name: String| div().w(px(132.)).truncate().text_center().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(name);
    let mut tiles = div().flex().flex_wrap().justify_center().gap(px(22.));
    for (i, one) in list.iter().enumerate() {
        let (id, name) = (one.id.clone(), one.name.clone());
        let last = id == current;
        let pick = id.clone();
        // A picture of the app's own scenes (not a file of the user's) is drawn as the theme tiles draw it.
        let picture = one.picture.as_deref();
        let px_size = (128. * window.scale_factor()).round() as u32;
        let scene_pic = picture.filter(|p| p.starts_with("scene-") && crate::images::user(p).is_none()).and_then(|p| crate::scene::thumb(p, c(RAISED_2), None, px_size, px_size, cx));
        let tile = hot(("vp-tile", i))
            .size(px(132.))
            .rounded(px(R_L))
            .overflow_hidden()
            .border_2()
            .tones(c(PANEL), c(PANEL))
            .edge(if last { c(FACE) } else { ca(WHITE, 0.14) }, if last { c(FACE_HI) } else { c(TEXT) })
            .lift(2.)
            .cursor_pointer()
            .child(match scene_pic {
                Some(p) => div().size(px(128.)).bg(c(RAISED_2)).child(img(ImageSource::Render(p)).size_full().object_fit(ObjectFit::Cover)),
                None => face(&id, &name, picture, 128., 0., 56., cx),
            })
            .on_click(cx.listener(move |r, _, _, cx| run(r, Cmd::SelectVault { id: pick.to_string() }, cx)));
        // Not the vault open behind the picker: switch away from it first.
        let remove = (id != open).then(|| {
            let (id, name) = (id.clone(), name.clone());
            div().absolute().top(px(-10.)).right(px(-10.)).opacity(0.85).group_hover("vp-item", |s| s.opacity(1.)).child(
                IconButton::new(("vp-remove", i), "x").size(H_S).filled().round().tip(root.tr("vault.remove")).on_click(cx.listener(move |r, _, window, cx| {
                    let id = id.clone();
                    r.confirm(r.i18n.tv("vault.removeTitle", &[("name", &name)]), r.tr("vault.removeText"), r.tr("vault.removeOk"), true, None, window, cx, move |r, cx| {
                        run(r, Cmd::RemoveVault { id: id.to_string() }, cx)
                    });
                })),
            )
        });
        tiles = tiles.child(div().group("vp-item").relative().w(px(132.)).flex().flex_col().items_center().gap(px(10.)).child(tile).children(remove).child(name_under(name)));
    }
    tiles = tiles.child(
        div().w(px(132.)).flex().flex_col().items_center().gap(px(10.)).child(
            hot("vp-add")
                .size(px(132.))
                .rounded(px(R_L))
                .border_2()
                .border_dashed()
                .tones(ca(WHITE, 0.), ca(WHITE, 0.04))
                .edge(ca(WHITE, 0.14), c(TEXT))
                .lift(2.)
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .child(icon("plus", 44., c(TEXT_2)))
                .on_click(cx.listener(|r, _, _, cx| run(r, Cmd::AddVault, cx))),
        )
        .child(name_under(root.tr("vault.add"))),
    );
    div()
        .max_w(px(920.))
        .p(px(24.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(22.))
        .child(img(crate::crisp::logo(56., window)).size(px(56.)))
        .child(div().text_size(px(T_STAGE)).line_height(px(32.)).font_weight(FontWeight::BOLD).text_center().child(root.tr("vault.who")))
        .child(tiles)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .text_size(px(T_M))
                .text_color(c(TEXT_2))
                .child(root.tr("vault.ask"))
                .child(Switch::new("vault-ask", v.ask).on_toggle(cx.listener(|r, on: &bool, _, cx| run(r, Cmd::SetAskVault { enabled: *on }, cx)))),
        )
}
