// Settings › Appearance (the old page's AppearancePage.tsx): the theme (its groups, a tile per theme in the theme's own
// colours and picture), Custom's colours, picture, fade and blur, saving it by name, the themes kept by name, then the
// language and hidden names. A pick shows at once (theme::preview) and is sent as the web page sent it (setTheme,
// setCustomTheme once the dragging rests, pickThemePicture, saveTheme…); the app's next state confirms it.
// A video picked for Custom plays behind the page (scene.rs, video.rs).
use bk_base::cmd::Cmd;
use bk_base::state::{LookDto, SavedThemeDto};
use std::time::{Duration, Instant};

use gpui_kit::{
    component::input::{InputEvent, InputState},
    prelude::*,
    *,
};
use serde_json::json;

use super::{chips, row, switch, columns, setting};
use crate::ask::answer;
use crate::{
    kit::*,
    shell::Root,
    theme::{self, *},
    theme_table::GROUPS,
};

/// A tile's picture on Home, logical px; in Settings as wide as fills its row (at least TILE_LEAST).
pub(crate) const TILE_W: f32 = 150.;
const TILE_LEAST: f32 = 128.;
const TILE_GAP: f32 = 14.;

/// The custom theme's ready colours (ColorField.tsx's READY).
const READY: [u32; 16] = [0x141a26, 0x0b0d12, 0x1b2a3a, 0x2a1b3d, 0x3a1d2b, 0x123524, 0xf1e9da, 0xffffff, 0x22c55e, 0x3b82f6, 0xa855f7, 0xec4899, 0xef4444, 0xf59e0b, 0x14b8a6, 0xeab308];

pub struct Boxes {
    name: Entity<InputState>,
    hex: Entity<InputState>,
    /// A theme code pasted in (Custom › Theme code).
    code: Entity<InputState>,
}

#[derive(Default)]
pub struct Look {
    /// The group shown (None: the one of the theme in use).
    group: Option<&'static str>,
    boxes: Option<Boxes>,
    /// The colour whose picker is open ("background" or "accent").
    colour: Option<&'static str>,
    /// The custom look being changed (shown at once, sent once the changes rest), and which change is the last.
    preview: Option<LookDto>,
    round: u64,
    /// A theme picked, until the app's state says so.
    picked: Option<(String, Instant)>,
    /// The kept theme whose Delete is being asked about.
    deleting: Option<String>,
    /// The name box is to be emptied (it was saved).
    clear_name: bool,
    /// The language the name box's hint is written in.
    hint_lang: &'static str,
}

/// Root's data changed while on Settings (shell.rs `settle`): the boxes made the first time, the name box emptied once
/// saved.
pub fn settle(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if r.settings.look.boxes.is_none() {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("ct.namePh")));
        let hex = cx.new(|cx| InputState::new(window, cx).placeholder("#1b2a3a"));
        cx.subscribe_in(&hex, window, |r: &mut Root, e, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Change) {
                let typed = e.read(cx).value().trim().to_lowercase();
                let typed = if typed.starts_with('#') { typed } else { format!("#{typed}") };
                if let (Some(which), true) = (r.settings.look.colour, typed.len() == 7 && typed[1..].chars().all(|c| c.is_ascii_hexdigit())) {
                    if custom_now(r).colour(which) != typed {
                        change(r, move |l| l.set_colour(which, typed), cx);
                    }
                }
            }
        })
        .detach();
        cx.subscribe_in(&name, window, |r: &mut Root, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                save(r, cx);
            }
            cx.notify();
        })
        .detach();
        let code = cx.new(|cx| InputState::new(window, cx).placeholder("bloxkeep:141a26-f59e0b-45-0"));
        cx.subscribe_in(&code, window, |r: &mut Root, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                apply_code(r, cx);
            }
            cx.notify();
        })
        .detach();
        r.settings.look.boxes = Some(Boxes { name, hex, code });
    }
    // BLOXKEEP_SHOT_AP=customize | surprise | code:<theme code> | video:<user/file>: a hidden shot
    // presses that control once, through the very code a click runs, so its result can be looked at.
    #[cfg(feature = "shot")]
    {
        static PRESSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if r.has_state()
            && let Ok(what) = std::env::var("BLOXKEEP_SHOT_AP")
            && !PRESSED.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            if what == "customize" {
                let from = current(r);
                customize_from(r, &from, cx);
            } else if what == "surprise" {
                surprise(r, cx);
            } else if let Some(code) = what.strip_prefix("code:") {
                if let Some(bx) = &r.settings.look.boxes {
                    bx.code.update(cx, |s, cx| s.set_value(code.to_string(), window, cx));
                }
                apply_code(r, cx);
            } else if let Some(file) = what.strip_prefix("video:") {
                r.send(bk_base::cmd::Cmd::DebugCustomTheme { picture: file.to_string(), video: true });
            }
        }
    }
    // (The box can be made before the app's language is in, and the language can change after: its hint follows.)
    if r.settings.look.hint_lang != r.i18n.lang {
        r.settings.look.hint_lang = r.i18n.lang;
        let hint = r.tr("ct.namePh");
        if let Some(bx) = &r.settings.look.boxes {
            bx.name.update(cx, |s, cx| s.set_placeholder(hint, window, cx));
        }
    }
    if r.settings.look.clear_name {
        r.settings.look.clear_name = false;
        if let Some(bx) = &r.settings.look.boxes {
            bx.name.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }
}

/// The custom look as it shows now: the one being changed, else the app's.
fn custom_now(r: &Root) -> LookDto {
    r.settings.look.preview.clone().unwrap_or_else(|| r.state.custom_theme.clone())
}

/// The theme chosen (Follow Windows is "system"), a pick not yet confirmed included.
pub(crate) fn current(r: &Root) -> String {
    let said = Some(r.state.theme.as_str()).unwrap_or("dark");
    match &r.settings.look.picked {
        Some((id, at)) if id != said && at.elapsed() < Duration::from_secs(2) => id.clone(),
        _ => said.to_string(),
    }
}

/// A custom theme started from the colours of the theme in use (its page's ground and its accent), as Windows
/// Terminal's schemes start from a copy of one.
fn customize_from(r: &mut Root, id: &str, cx: &mut Context<Root>) {
    let p = palette_of(id);
    let solid = |h: Hsla| Hsla { a: 1., ..h };
    let background = hex(solid(theme::over(p.get(PANEL), solid(p.get(GROUND)))));
    let accent = hex(solid(p.get(FACE)));
    r.settings.look.group = Some("custom");
    change(
        r,
        |l| {
            l.background = background;
            l.accent = accent;
        },
        cx,
    );
    r.send(Cmd::SetTheme { theme: "custom".into() });
}

/// Two colours by chance: a ground of some hue, dark four times in five, and an accent from across the wheel.
fn surprise(r: &mut Root, cx: &mut Context<Root>) {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) as u64 / 1000;
    let hue = (n % 360) as f32 / 360.;
    let light = (n / 360) % 5 == 0;
    let ground = gpui_kit::hsla(hue, 0.28, if light { 0.94 } else { 0.11 }, 1.);
    let accent = gpui_kit::hsla((hue + 0.42 + ((n / 1800) % 20) as f32 / 100.) % 1., 0.85, if light { 0.40 } else { 0.62 }, 1.);
    change(
        r,
        |l| {
            l.background = hex(ground);
            l.accent = hex(accent);
        },
        cx,
    );
}

/// The custom look as one line to send to someone ("bloxkeep:141a26-f59e0b-45-0": ground, accent, fade, blur; a picture
/// stays on this PC), as Slack shares a theme by its colours.
pub(crate) fn code_of(ct: &LookDto) -> String {
    let colour = |v: &str, or: &str| Some(v).filter(|v| !v.is_empty()).unwrap_or(or).trim_start_matches('#').to_lowercase();
    format!("bloxkeep:{}-{}-{}-{}", colour(&ct.background, "141a26"), colour(&ct.accent, "f59e0b"), ct.fade, ct.blur)
}

/// The look a code says; None when it isn't one.
pub(crate) fn look_of(code: &str) -> Option<LookDto> {
    let parts: Vec<&str> = code.trim().strip_prefix("bloxkeep:")?.split('-').collect();
    let colour = |s: &str| (s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{}", s.to_lowercase()));
    let (background, accent) = (colour(parts.first()?)?, colour(parts.get(1)?)?);
    let fade = parts.get(2).and_then(|s| s.parse::<i32>().ok()).unwrap_or(45).clamp(0, 90);
    let blur = parts.get(3).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0).clamp(0, 30);
    Some(LookDto { background, accent, fade, blur, picture: None, video: false })
}

fn apply_code(r: &mut Root, cx: &mut Context<Root>) {
    let typed = r.settings.look.boxes.as_ref().map(|b| b.code.read(cx).value().to_string()).unwrap_or_default();
    match look_of(&typed) {
        // (The picture in use stays: a code holds only the colours, fade and blur.)
        Some(look) => change(
            r,
            |l| {
                l.background = look.background;
                l.accent = look.accent;
                l.fade = look.fade;
                l.blur = look.blur;
            },
            cx,
        ),
        None => {
            r.toast = Some((r.tr("ct.codeBad"), "warn".into()));
            cx.notify();
        }
    }
}

/// A theme picked: shown at once, then sent.
pub(crate) fn pick(r: &mut Root, id: &str, cx: &mut Context<Root>) {
    r.settings.look.picked = Some((id.to_string(), Instant::now()));
    match id {
        "custom" => {
            let ct = custom_now(r);
            theme::preview("custom", Some(&ct), cx);
        }
        // (Follow Windows: the app works out which, its state shows it.)
        "system" => theme::release(),
        _ => theme::preview(id, None, cx),
    }
    r.send(Cmd::SetTheme { theme: id.to_string() });
    cx.notify();
}

/// A change to the custom look: shown at once, sent once the changes rest (app.js previewCustom).
fn change(r: &mut Root, patch: impl FnOnce(&mut LookDto), cx: &mut Context<Root>) {
    let mut ct = custom_now(r);
    patch(&mut ct);
    theme::preview("custom", Some(&ct), cx);
    r.settings.look.preview = Some(ct);
    r.settings.look.picked = Some(("custom".into(), Instant::now()));
    r.settings.look.round += 1;
    let round = r.settings.look.round;
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(Duration::from_millis(300)).await;
        let _ = this.update(cx, |r, cx| {
            if r.settings.look.round != round {
                return;
            }
            let Some(c) = r.settings.look.preview.clone() else { return };
            let Some(link) = r.link.clone() else { return };
            let rx = link.typed::<()>(Cmd::SetCustomTheme { background: c.background.to_string(), accent: c.accent.to_string(), fade: Some(c.fade as _), blur: Some(c.blur as _) });
            answer(rx, cx, move |r, answer, cx| {
                // Kept or refused, the look shown is the app's again (a refused one doesn't stay as if saved).
                if let Ok(Err(e)) = &answer {
                    r.toast = Some((e.clone(), "bad".into()));
                }
                if r.settings.look.round == round {
                    r.settings.look.preview = None;
                }
                cx.notify();
            });
        });
    })
    .detach();
    cx.notify();
}

fn save(r: &mut Root, cx: &mut Context<Root>) {
    let typed = r.settings.look.boxes.as_ref().map(|b| b.name.read(cx).value().trim().to_string()).unwrap_or_default();
    let name = if typed.is_empty() { in_use(r).map(|s| s.name).unwrap_or_default() } else { typed };
    if name.is_empty() {
        return;
    }
    r.ask_typed::<()>(Cmd::SaveTheme { name: name.to_string() }, cx, move |r, _| {
        r.settings.look.clear_name = true;
        let text = r.i18n.tv("ct.savedToast", &[("name", &name)]);
        r.ok(text);
    });
}

/// The kept theme with the same look as the custom one in use (its name is what Save keeps it under again).
fn in_use(r: &Root) -> Option<SavedThemeDto> {
    if current(r) != "custom" {
        return None;
    }
    let ct = custom_now(r);
    let same = |a: &LookDto| a.background == ct.background && a.accent == ct.accent && a.picture == ct.picture && a.fade == ct.fade && a.blur == ct.blur;
    r.state.saved_themes.iter().find(|s| same(&s.look)).cloned()
}

fn hex(h: Hsla) -> String {
    let c = h.to_rgb();
    let b = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
    format!("#{:02x}{:02x}{:02x}", b(c.r), b(c.g), b(c.b))
}

fn colour_of(text: &str) -> Hsla {
    text.strip_prefix('#').and_then(|s| u32::from_str_radix(s, 16).ok()).map(c).unwrap_or(c(0x000000))
}

pub fn appearance(root: &Root, wide: bool, room: f32, cx: &mut Context<Root>) -> Vec<Div> {
    let cur = current(root);
    // Popular first (AppearancePage.tsx): the themes most PCs with Bloxkeep open are in now, as the online count's bot
    // sums them (2 PCs or more each, most first); only themes this app has. None said: no such group.
    let known_ids = crate::theme::all_ids();
    let popular: Vec<(&'static str, i64)> = root
        .state
        .community
        .iter()
        .flat_map(|c| &c.data.themes)
        .filter_map(|t| {
            let known = known_ids.iter().find(|k| **k == t.id)?;
            Some((*known, t.pcs))
        })
        .collect();
    let mut groups: Vec<&'static str> = Vec::new();
    if !popular.is_empty() {
        groups.push("popular");
    }
    groups.extend(GROUPS.iter().map(|(g, _)| *g));
    // BLOXKEEP_SHOT_THEMES=popular: a hidden shot opens on that group.
    #[cfg(feature = "shot")]
    let asked: Option<&'static str> = root.settings.look.group.or_else(|| std::env::var("BLOXKEEP_SHOT_THEMES").ok().and_then(|g| groups.iter().copied().find(|k| *k == g)));
    #[cfg(not(feature = "shot"))]
    let asked = root.settings.look.group;
    let shown_group = asked
        .filter(|g| groups.contains(g))
        .unwrap_or_else(|| crate::theme::group_of(&cur).unwrap_or("basic"));
    let mut tabs = div().relative().flex().flex_wrap().gap(px(4.)).child(flow_from("ap-groups"));
    for (i, g) in groups.iter().copied().enumerate() {
        tabs = tabs.child(chip(("ap-group", i), g == shown_group).child(root.tr(&format!("theme.group.{g}"))).on_click(cx.listener(move |r, _, _, cx| {
            r.settings.look.group = Some(g);
            cx.notify();
        })));
    }
    let ids: Vec<(&'static str, Option<i64>)> = if shown_group == "popular" {
        popular.iter().map(|(id, n)| (*id, Some(*n))).collect()
    } else {
        // (Bloxkeep's own picture themes are among them, after the web page's.)
        // (A theme no longer offered stays in its group while it is the one in use.)
        let kept = crate::theme::retired(&cur).filter(|id| crate::theme::group_of(id) == Some(shown_group));
        crate::theme::group_ids(shown_group).into_iter().chain(kept).map(|id| (id, None)).collect()
    };
    // (The card's own margins and border off its column.)
    let card = if wide { (room - super::SETTINGS_GAP) / 2. } else { room };
    let (_, tile_w) = grid_fit(card - 42., TILE_LEAST, TILE_GAP);
    let mut grid = div().flex().flex_wrap().gap(px(TILE_GAP));
    for (i, (id, uses)) in ids.into_iter().enumerate() {
        grid = grid.child(tile(root, id, i, id == cur, uses, tile_w, cx));
    }
    // The theme: its groups as chips, its tiles under them, in one card under "Theme" and the name of the one in use.
    let themes = div().px(px(20.)).py(px(18.)).flex().flex_col().gap(px(18.)).child(tabs.child(flow_to())).child(grid).into_any_element();
    let mut rows = vec![themes];
    if cur == "system" {
        // Which theme for Windows' light apps and which for its dark ones (VS Code keeps a preferred light and a
        // preferred dark theme the same way).
        let kept: std::collections::BTreeSet<_> = [&root.state.theme_light, &root.state.theme_dark].into_iter().filter_map(|id| crate::theme::retired(id)).collect();
        let all: Vec<(String, String, bool)> = known_ids
            .iter()
            .copied()
            .chain(kept)
            .filter(|id| !matches!(*id, "system" | "custom"))
            .map(|id| (id.to_string(), root.tr(&format!("theme.{id}")), false))
            .collect();
        let (light, dark) = (root.state.theme_light.clone(), root.state.theme_dark.clone());
        let (dark_2, light_2) = (dark.clone(), light.clone());
        rows.push(row(root.tr("th.sysLight"), None, chips(root, cx, "ap-sys-light", all.clone(), &light, move |r, v: String, cx| r.ask_typed::<()>(Cmd::SetSystemThemes { light: v.to_string(), dark: dark_2.to_string() }, cx, |_, _| {}))));
        rows.push(row(root.tr("th.sysDark"), None, chips(root, cx, "ap-sys-dark", all, &dark, move |r, v: String, cx| r.ask_typed::<()>(Cmd::SetSystemThemes { light: light_2.to_string(), dark: v.to_string() }, cx, |_, _| {}))));
    } else if cur != "custom" {
        let from = cur.clone();
        rows.push(setting(root, "ct.fromThis", "ct.fromThisDesc", Button::new("ct-from", root.tr("ct.fromThisBtn")).small().icon("palette").on_click(cx.listener(move |r, _, _, cx| customize_from(r, &from, cx))),
        ));
    }
    if shown_group == "custom" {
        // Follow Wallpaper Engine (wallpaper_engine.rs): only on a PC that has it. On, the theme becomes the custom one
        // with the wallpaper's picture (or video) and colour, again each time Wallpaper Engine's wallpaper changes.
        if crate::wallpaper_engine::config().is_some() {
            let on = crate::prefs::get("followWallpaperEngine").and_then(|v| v.as_bool()).unwrap_or(false);
            rows.push(row(
                root.tr("we.follow"),
                Some(root.tr("we.followDesc")),
                switch("we-follow", on, cx, |r, v, cx| {
                    crate::prefs::set("followWallpaperEngine", json!(v));
                    // (Read again at once: on, the wallpaper shown now is taken without waiting for a change, and from
                    // another theme too.)
                    r.we_last = None;
                    r.we_wake = v;
                    cx.notify();
                }),
            ));
        }
        if cur == "custom" {
            rows.extend(custom_rows(root, cx));
        }
        rows.extend(saved_rows(root, cx));
    }
    let theme_name = match crate::theme::painted_by(&cur) {
        Some(who) => root.tr("set.paintedBy").replace("{theme}", &root.tr(&format!("theme.{cur}"))).replace("{who}", who),
        None => root.tr(&format!("theme.{cur}")),
    };
    let langs = super::chips(root, cx, "s-lang", crate::lang::picker_items(), &root.i18n.lang, |r, v, _| r.send(Cmd::SetLanguage { language: v.to_string() }));
    let hide = root.state.hide_names;
    let mut more = vec![super::spotted(root, "language", row(root.tr("set.language"), None, langs))];
    more.push(row(root.tr("read.font"), None, chips(root, cx, "read-font",
        theme::FONTS.iter().enumerate().map(|(i, (name, _))| (i as u8, name.to_string(), false)).collect(),
        &theme::reading().font, |root, n, cx| {
            theme::load_font(usize::from(n), cx);
            update_reading(root, cx, |r| r.font = n);
        })));
    more.push(setting(root, "set.hideNames", "set.hideNamesDesc", switch("s-hidenames", hide, cx, |r, on, cx| r.ask_typed::<()>(Cmd::SetHideNames { enabled: on }, cx, |_, _| {})),
    ));
    more.push(reading_options(root, cx));
    let mut effects = Vec::new();
    // Only where there is a picture to see through: glass on everything (the panels), or on the blocks alone.
    if crate::theme::frosted() {
        // (As the theme reads it: on with Sunset until the person sets it.)
        let on = crate::theme::glass_blocks_asked();
        // (On, and the picture too light or too dark for the words outside the blocks: said, as nothing changes.)
        let held = on && !crate::theme::glass_blocks();
        effects.push(row(
            root.tr("set.glassBlocks"),
            Some(root.tr(if held { "set.glassBlocksHeld" } else { "set.glassBlocksDesc" })),
            switch("s-glass-blocks", on, cx, |_, on, cx| {
                crate::prefs::set("glassBlocks", json!(on));
                cx.notify();
            }),
        ));
    }
    effects.push(row(root.tr("set.popupMotion"), None, switch("s-popup-motion", crate::kit::motion_allowed(), cx, |_, on, cx| {
        crate::prefs::set("popupMotion", json!(on));
        crate::theme::dress(cx);
        cx.notify();
    })));
    effects.push(setting(root, "set.motionFps", "set.motionFpsDesc", chips(root, cx, "motion-fps",
        crate::motion::FPS_CHOICES.iter().map(|&n| (n, format!("{n} FPS"), false)).collect(),
        &crate::motion::fps_chosen(), |_, n, cx| {
            crate::motion::choose_fps(n);
            cx.notify();
        }),
    ));
    let still = crate::kit::still_behind();
    effects.push(setting(root, "set.stillBehind", "set.stillBehindDesc", switch("s-still", still, cx, |_, on, cx| {
            crate::prefs::set("stillBehind", json!(on));
            cx.notify();
        }),
    ));
    more.push(row(root.tr("set.pet"), Some(root.tr("set.petDesc")), switch("s-pet", crate::pet::on(), cx, |_, on, cx| {
        crate::pet::set_on(on);
        cx.notify();
    })));
    if crate::pet::on() {
        more.push(row(root.tr("set.petWho"), None, pets(cx)));
    }
    more.push(super::fold(root, cx, "effects", root.tr("set.effects"), Some(root.tr("set.effectsDesc")), None, effects));
    let library = super::section_now("image", root.tr("set.theme"), theme_name, rows);
    columns(wide, vec![library], vec![super::section("globe", root.tr("set.g.app"), more)])
}

/// The pets there are, each to be let out or put away.
fn pets(cx: &mut Context<Root>) -> Div {
    let out = crate::pet::out();
    div().flex().flex_wrap().justify_end().gap(px(8.)).children(crate::pet::kinds().map(|k| {
        let on = out.contains(&k);
        hot(("s-pet-kind", k))
            .relative()
            .w(px(92.))
            .pt(px(6.))
            .pb(px(8.))
            .rounded(px(R_M))
            .border_1()
            .border_color(if on { c(FACE) } else { ca(WHITE, 0.14) })
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .cursor_pointer()
            .child(canvas(|_, _, _| (), move |b, _, window, _| crate::pet::portrait(k, b, window)).w_full().h(px(70.)))
            .child(div().w_full().px(px(6.)).text_center().truncate().text_size(px(T_S)).text_color(if on { c(TEXT) } else { c(TEXT_2) }).child(crate::pet::name(k)))
            .when(on, |d| d.child(tick_mark(18.).absolute().top(px(5.)).right(px(5.))))
            .on_click(cx.listener(move |_, _, _, cx| {
                crate::pet::set_out(k, !on);
                cx.notify();
            }))
    }))
}

/// A little window of the theme; `half` is one of Sync with Windows' two: its own whole window in half the tile (cut
/// out of a whole one, the split went through the title line and left the dark half a lone bar, review 7.2).
pub(crate) fn mini(p: &Palette, half: bool, (w, h): (u32, u32), cx: &mut Context<Root>) -> Div {
    let mut ground = div().absolute().inset_0().bg(p.get(GROUND));
    if let Some(b) = &p.backdrop {
        let pic = crate::scene::thumb(&b.file, b.under, b.veil, w, h, cx);
        ground = div()
            .absolute()
            .inset_0()
            .bg(b.under)
            .when_some(pic, |d, pic| d.child(img(ImageSource::Render(pic)).absolute().inset_0().size_full().object_fit(ObjectFit::Cover)))
            .child(div().absolute().inset_0().bg(b.wash));
    }
    div()
        .absolute()
        .inset_0()
        .child(ground)
        .child(
            div()
                .absolute()
                .left(px(if half { 8. } else { 12. }))
                .right(px(if half { 8. } else { 12. }))
                .top(px(12.))
                .bottom(px(12.))
                .rounded(px(R_S))
                .bg(p.get(PANEL))
                .child(div().absolute().left(px(10.)).top(px(11.)).w(px(if half { 34. } else { 58. })).h(px(4.)).rounded_full().bg(p.get(TEXT)))
                .child(div().absolute().left(px(10.)).top(px(25.)).w(px(if half { 24. } else { 34. })).h(px(12.)).rounded_full().bg(p.get(FACE))),
        )
}

/// A theme's tile: a small window in its colours (its picture behind), a line of words and its accent, its name under.
pub(crate) fn tile(root: &Root, id: &'static str, i: usize, on: bool, uses: Option<i64>, tile_w: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let tile_h = (tile_w * 0.507).round();
    let scale = crate::kit::screen_scale();
    let (w, h) = ((tile_w * scale).round() as u32, (tile_h * scale).round() as u32);
    let picture = match id {
        "system" => div()
            .absolute()
            .inset_0()
            .child(div().absolute().left_0().top_0().bottom_0().w(relative(0.5)).overflow_hidden().child(mini(&palette_of("light"), true, (w, h), cx)))
            .child(div().absolute().right_0().top_0().bottom_0().w(relative(0.5)).overflow_hidden().child(mini(&palette_of("dark"), true, (w, h), cx))),
        "custom" => {
            let ct = custom_now(root);
            mini(&custom_palette(&ct), false, (w, h), cx)
        }
        _ => mini(&palette_of(id), false, (w, h), cx),
    };
    // (Its painting: got when it is picked, the old picture showing until then.)
    let painting = palette_of(id).backdrop.and_then(|b| crate::effect::painting(&b.file)).filter(|_| id != "custom");
    div()
        .id(("ap-tile", i))
        .w(px(tile_w))
        .flex()
        .flex_col()
        .gap(px(7.))
        .cursor_pointer()
        .child(
            div()
                .relative()
                .w(px(tile_w))
                .h(px(tile_h))
                .rounded(px(R_M))
                .overflow_hidden()
                .border_1()
                .border_color(if on { c(FACE) } else { ca(WHITE, 0.14) })
                .child(picture)
                .when(on, |d| d.child(tick_mark(20.).absolute().top(px(6.)).right(px(6.))))
                .children(painting.and_then(|p| crate::pages::profile::closet::tile_get(root, p))),
        )
        .child(
            div()
                .px(px(2.))
                .truncate()
                .text_size(px(T_S))
                .when(on, |d| d.font_weight(FontWeight::SEMIBOLD))
                .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                .child(root.tr(&format!("theme.{id}"))),
        )
        // (Under Popular: how many PCs are in it now.)
        .when_some(uses, |d, n| d.child(div().mt(px(-5.)).px(px(2.)).text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(root.i18n.tn("set.themeUses", n, &[]))))
        .when(on, |d| d.child(div().absolute().top(px(-3.)).left(px(-3.)).w(px(tile_w + 6.)).h(px(tile_h + 6.)).rounded(px(R_M + 3.)).border_2().border_color(c(FACE))))
        .relative()
        .hover(|d| d.opacity(0.92))
        // (Its picture drawn ahead while the mouse rests here: the pick then shows it at once.)
        .on_hover(cx.listener(move |r, over: &bool, window, cx| {
            if *over && current(r) != id {
                crate::scene::warm(id, window, cx);
            }
        }))
        .on_click(cx.listener(move |r, _, _, cx| {
            // (Pressed again where its painting didn't come: tried again.)
            if let Some(p) = painting {
                crate::effect::get_now(p);
            }
            if current(r) != id {
                pick(r, id, cx);
            }
        }))
}

fn update_reading(root: &mut Root, cx: &mut Context<Root>, edit: impl FnOnce(&mut Reading)) {
    let mut r = theme::reading();
    edit(&mut r);
    theme::save_reading(r);
    let selected = current(root);
    let applied = if selected == "system" { root.state.theme_applied.as_str() } else { &selected };
    theme::preview(applied, Some(&custom_now(root)), cx);
    cx.notify();
}

fn reading_options(root: &Root, cx: &mut Context<Root>) -> AnyElement {
    let r = theme::reading();
    let mut rows = vec![
        setting(root, "read.focus", "read.focusHelp", switch("read-focus", r.focus, cx, |root, on, cx| {
            update_reading(root, cx, |r| r.focus = on);
        })),
        row(root.tr("read.size"), None, chips(root, cx, "read-size",
            vec![(0, root.tr("read.normal"), false), (1, "+1 px".into(), false), (2, "+2 px".into(), false)],
            &r.size, |root, n, cx| update_reading(root, cx, |r| r.size = n))),
        row(root.tr("read.bold"), None, switch("read-bold", r.bold, cx, |root, on, cx| {
            update_reading(root, cx, |r| r.bold = on);
        })),
    ];
    if theme::backdrop().is_some() || super::finding() {
        for (key, chosen) in [("read.panel", r.panel), ("read.cards", r.cards), ("read.rail", r.rail)] {
            let options = [0u8, 20, 40, 60, 80, 100].into_iter().map(|n| {
                (n, if n == 0 { root.tr("read.auto") } else { format!("{n}%") }, false)
            }).collect();
            rows.push(setting(root, key, "read.glassHelp", chips(root, cx, key, options, &chosen, move |root, n, cx| {
                update_reading(root, cx, |r| match key {
                    "read.panel" => r.panel = n,
                    "read.cards" => r.cards = n,
                    _ => r.rail = n,
                });
            })));
        }
    }
    if custom_now(root).picture.as_deref().is_some_and(|s| s.to_ascii_lowercase().ends_with(".gif")) || super::finding() {
        rows.push(row(root.tr("read.gif"), None, switch("read-gif", !r.still_gif, cx, |root, on, cx| {
            update_reading(root, cx, |r| r.still_gif = !on);
        })));
    }
    let reset = Button::new("read-reset", root.tr("read.reset")).small().quiet()
        .on_click(cx.listener(|root, _, _, cx| update_reading(root, cx, |r| *r = Reading::default())));
    rows.push(row(root.tr("read.preview"), None, reset));
    let plain = Reading { font: r.font, ..Reading::default() };
    let same = (r.focus, r.size, r.bold, r.panel, r.cards, r.rail, r.still_gif) == (plain.focus, plain.size, plain.bold, plain.panel, plain.cards, plain.rail, plain.still_gif);
    let now = super::now_text(root.tr(if same { "read.normal" } else { "rc.level.own" }));
    super::fold(root, cx, "readability", root.tr("read.title"), None, Some(now), rows)
}

/// Custom chosen: its two colours, its picture (fade and blur with one), saving it by name.
fn custom_rows(root: &Root, cx: &mut Context<Root>) -> Vec<AnyElement> {
    let ct = custom_now(root);
    let has_pic = ct.picture.as_deref().is_some_and(|p| !p.is_empty());
    let mut rows = vec![
        setting(root, "ct.background", "ct.backgroundDesc", colour_field(root, "background", &ct.background, cx)),
        setting(root, "ct.accent", "ct.accentDesc", colour_field(root, "accent", &ct.accent, cx)),
    ];
    let this = cx.entity().downgrade();
    let mut pic_btns = div().flex().gap(px(8.));
    if has_pic {
        let t = this.clone();
        pic_btns = pic_btns.child(Button::new("ct-clear", root.tr("ct.remove")).small().quiet().on_click(move |_, _, cx| {
            let _ = t.update(cx, |r, _| r.send(Cmd::ClearThemePicture));
        }));
    }
    let t = this.clone();
    pic_btns = pic_btns.child(Button::new("ct-pick", root.tr(if has_pic { "ct.change" } else { "ct.pick" })).small().icon("image").on_click(move |_, _, cx| {
        let _ = t.update(cx, |r, cx| r.ask_typed::<()>(Cmd::PickThemePicture, cx, |_, _| {}));
    }));
    rows.push(setting(root, "ct.picture", "ct.pictureDesc", pic_btns));
    if has_pic {
        let fade = i64::from(ct.fade);
        rows.push(setting(root, "ct.fade", "ct.fadeDesc", slider("ct-fade", fade, 0, 90, 5, format!("{fade} %"), cx, |r, v, cx| change(r, |l| l.fade = v as i32, cx))));
        let blur = i64::from(ct.blur);
        rows.push(setting(root, "ct.blur", "ct.blurDesc", slider("ct-blur", blur, 0, 30, 1, format!("{blur} px"), cx, |r, v, cx| change(r, |l| l.blur = v as i32, cx))));
    }
    rows.insert(
        2,
        setting(root, "ct.surprise", "ct.surpriseDesc", Button::new("ct-surprise", root.tr("ct.surpriseBtn")).small().icon("shuffle").on_click(cx.listener(|r, _, _, cx| surprise(r, cx)))),
    );
    if let Some(bx) = &root.settings.look.boxes {
        let code = code_of(&ct);
        let t = this.clone();
        rows.push(row(
            root.tr("ct.code"),
            Some(root.tr("ct.codeDesc")),
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(Button::new("ct-code-copy", root.tr("ct.codeCopy")).small().icon("copy").on_click(cx.listener(move |r, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                    let text = r.tr("ct.codeCopied");
                    r.ok(text);
                    cx.notify();
                })))
                .child(field(&bx.code, None).w(px(230.)).h(px(H_M)))
                .child(Button::new("ct-code-apply", root.tr("ct.codeApply")).small().on_click(move |_, _, cx| {
                    let _ = t.update(cx, |r, cx| apply_code(r, cx));
                })),
        ));
    }
    if let Some(bx) = &root.settings.look.boxes {
        let typed = !bx.name.read(cx).value().trim().is_empty();
        let can = typed || in_use(root).is_some();
        let t = this.clone();
        rows.push(row(
            root.tr("ct.save"),
            Some(root.tr("ct.saveDesc")),
            div().flex().items_center().gap(px(8.)).child(field(&bx.name, None).w(px(210.)).h(px(H_M))).child(Button::new("ct-save", root.tr("ct.saveBtn")).small().disabled(!can).on_click(move |_, _, cx| {
                let _ = t.update(cx, |r, cx| save(r, cx));
            })),
        ));
    }
    rows
}

/// Your themes: Add from file, then each kept theme (use it, save it as a file, delete it).
fn saved_rows(root: &Root, cx: &mut Context<Root>) -> Vec<AnyElement> {
    let saved = &root.state.saved_themes;
    let this = cx.entity().downgrade();
    let t = this.clone();
    let mut rows = vec![row(
        root.tr("ct.yours"),
        Some(root.tr(if saved.is_empty() { "ct.yoursNone" } else { "ct.yoursDesc" })),
        Button::new("ct-import", root.tr("ct.import")).small().icon("folder").on_click(move |_, _, cx| {
            let _ = t.update(cx, |r, cx| r.ask_typed::<()>(Cmd::ImportTheme, cx, |_, _| {}));
        }),
    )];
    if saved.is_empty() {
        return rows;
    }
    let using = in_use(root).map(|s| s.id);
    let mut list = div().px(px(12.)).py(px(8.)).flex().flex_col().gap(px(2.));
    for (i, s) in saved.iter().enumerate() {
        let (id, name) = (s.id.clone(), s.name.clone());
        let video = s.look.video;
        let p = custom_palette(&s.look);
        let on = using.as_deref() == Some(id.as_str());
        let mut dot = div().relative().w(px(34.)).h(px(24.)).flex_none().rounded(px(R_XS)).overflow_hidden().border_1().border_color(ca(WHITE, 0.14)).bg(p.get(GROUND));
        if let Some(bk) = &p.backdrop {
            let scale = crate::kit::screen_scale();
            if let Some(pic) = crate::scene::thumb(&bk.file, bk.under, bk.veil, (34. * scale) as u32, (24. * scale) as u32, cx) {
                dot = dot.child(img(ImageSource::Render(pic)).absolute().inset_0().size_full().object_fit(ObjectFit::Cover));
            }
        }
        dot = dot.child(div().absolute().right(px(4.)).bottom(px(4.)).size(px(9.)).rounded_full().bg(p.get(FACE)));
        let (use_id, ex_id, del_id) = (id.clone(), id.clone(), id.clone());
        let deleting = root.settings.look.deleting.as_deref() == Some(id.as_str());
        let t = this.clone();
        let t2 = this.clone();
        list = list.child(
            hover_only(("ct-saved", i))
                .h(px(42.))
                .px(px(8.))
                .rounded(px(R_M))
                .flex()
                .items_center()
                .gap(px(10.))
                .when(on, |d| d.bg(ca(WHITE, 0.06)))
                .child(
                    div()
                        .id(("ct-use", i))
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .cursor_pointer()
                        .child(dot)
                        .child(div().min_w_0().truncate().text_size(px(T_M)).font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).child(name.clone()))
                        .when(video, |d| d.child(badge(root.tr("ct.video"), Tone::Muted)))
                        .on_click(cx.listener(move |r, _, _, cx| {
                            r.settings.look.picked = Some(("custom".into(), Instant::now()));
                            // (A change still waiting to be sent would undo the pick: it goes.)
                            r.settings.look.preview = None;
                            r.settings.look.round += 1;
                            r.send(Cmd::UseSavedTheme { id: use_id.to_string() });
                            cx.notify();
                        })),
                )
                .child(IconButton::new(("ct-export", i), "download").tip(root.tr("ct.export")).on_click(move |_, _, cx| {
                    let id = ex_id.clone();
                    let _ = t.update(cx, |r, cx| {
                        r.ask_typed::<Option<bk_base::reply::ThemeExported>>(Cmd::ExportTheme { id: id.to_string() }, cx, |r, v| {
                            if let Some(done) = v {
                                let text = r.i18n.tv("ct.exported", &[("file", &done.saved)]);
                                r.ok(text);
                            }
                        })
                    });
                }))
                .child(if deleting {
                    Button::new(("ct-del-sure", i), root.tr("ct.deleteSure")).small().danger().on_click(move |_, _, cx| {
                        let id = del_id.clone();
                        let _ = t2.update(cx, |r, cx| {
                            r.settings.look.deleting = None;
                            r.send(Cmd::DeleteSavedTheme { id: id.to_string() });
                            cx.notify();
                        });
                    }).into_any_element()
                } else {
                    IconButton::new(("ct-del", i), "trash").tip(root.tr("ct.delete")).on_click(move |_, _, cx| {
                        let id = del_id.clone();
                        let _ = t2.update(cx, |r, cx| {
                            r.settings.look.deleting = Some(id);
                            cx.notify();
                        });
                    }).into_any_element()
                }),
        );
    }
    rows.push(list.into_any_element());
    rows
}

/// A colour's box: its colour, and under it Bloxkeep's own picker (ready colours, the hues, shades of the one chosen,
/// the #rrggbb), never Windows'.
fn colour_field(root: &Root, which: &'static str, value: &str, cx: &mut Context<Root>) -> Div {
    let open = root.settings.look.colour == Some(which);
    let shown = colour_of(value);
    let v = value.to_string();
    let mut wrap = div().relative().flex_none().child(
        hot(SharedString::from(format!("ct-colour-{which}")))
            .w(px(46.))
            .h(px(H_M))
            .p(px(3.))
            .rounded(px(R_M))
            .border_1()
            .tones(c(INSET), c(INSET))
            .edge(ca(TEXT, if open { 0.5 } else { 0.16 }), ca(TEXT, 0.4))
            .cursor_pointer()
            .child(div().size_full().rounded(px(R_M - 4.)).bg(shown).border_1().border_color(ca(WHITE, 0.12)))
            .on_click(cx.listener(move |r, _, window, cx| {
                r.settings.look.colour = if r.settings.look.colour == Some(which) { None } else { Some(which) };
                if let Some(bx) = &r.settings.look.boxes {
                    bx.hex.update(cx, |s, cx| s.set_value(v.clone(), window, cx));
                }
                cx.notify();
            })),
    );
    if !open {
        return wrap;
    }
    let square = |id: (&'static str, usize), col: Hsla, chosen: bool| {
        div().id(id).size(px(22.)).flex_none().rounded(px(R_XS)).bg(col).border_1().border_color(if chosen { c(TEXT) } else { ca(WHITE, 0.14) }).cursor_pointer().hover(|d| d.border_color(ca(TEXT, 0.7)))
    };
    let mut ready = div().flex().flex_wrap().gap(px(6.));
    for (i, h) in READY.iter().enumerate() {
        let col = c(*h);
        let hv = hex(col);
        ready = ready.child(square(("ct-ready", i), col, hv == value).on_click(pick_colour(which, hv, cx)));
    }
    // The hues, then shades of the one shown (at its own strength; a grey's shades stay grey).
    let mut hues = div().flex().h(px(16.)).rounded(px(R_XS)).overflow_hidden();
    for i in 0..24usize {
        let col = hsla(i as f32 / 24., 0.78, 0.52, 1.);
        hues = hues.child(div().id(("ct-hue", i)).flex_1().h_full().bg(col).cursor_pointer().on_click(pick_colour(which, hex(col), cx)));
    }
    let base = shown;
    let mut shades = div().flex().gap(px(4.));
    for i in 0..10 {
        let col = hsla(base.h, if base.s < 0.04 { 0. } else { base.s }, 0.08 + i as f32 * 0.093, 1.);
        let hv = hex(col);
        shades = shades.child(square(("ct-shade", i), col, hv == value).flex_1().w_auto().h(px(20.)).on_click(pick_colour(which, hv, cx)));
    }
    let hex_box = root.settings.look.boxes.as_ref().map(|bx| field(&bx.hex, None));
    let panel = div()
        .id(SharedString::from(format!("ct-{which}-pop")))
        .occlude()
        .w(px(250.))
        .p(px(12.))
        .rounded(px(R_L))
        .relative()
        .child(menu_glass(R_L))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(ready)
        .child(hues)
        .child(shades)
        .children(hex_box)
        .on_mouse_down_out(cx.listener(move |r, _, _, cx| {
            if r.settings.look.colour == Some(which) {
                r.settings.look.colour = None;
                cx.notify();
            }
        }));
    wrap = wrap.child(float(PopAt::BelowRight(38.), 1, panel));
    wrap
}

/// A colour picked in the picker: in its #rrggbb box and on the theme at once.
fn pick_colour(which: &'static str, hexv: String, cx: &mut Context<Root>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
    let this = cx.entity().downgrade();
    move |_, window, cx| {
        let _ = this.update(cx, |r, cx| {
            if let Some(bx) = &r.settings.look.boxes {
                bx.hex.update(cx, |s, cx| s.set_value(hexv.clone(), window, cx));
            }
            let hexv = hexv.clone();
            change(r, move |l| l.set_colour(which, hexv), cx);
        });
    }
}

/// A value on a track, dragged or clicked (the old page's range input): `step`s from `min` to `max`, its value beside it.
#[allow(clippy::too_many_arguments)]
fn slider(key: &'static str, value: i64, min: i64, max: i64, step: i64, label: String, cx: &mut Context<Root>, f: impl Fn(&mut Root, i64, &mut Context<Root>) + 'static) -> Div {
    let f = std::rc::Rc::new(f);
    let part = ((value - min) as f32 / (max - min).max(1) as f32).clamp(0., 1.);
    let n = ((max - min) / step.max(1)) as usize + 1;
    let mut zones = div().absolute().inset_0().flex();
    for i in 0..n {
        let v = min + i as i64 * step;
        let (f1, f2) = (f.clone(), f.clone());
        zones = zones.child(
            div()
                .id((key, i))
                .flex_1()
                .h_full()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |r, _, _, cx| {
                        if v != value {
                            f1(r, v, cx);
                        }
                    }),
                )
                .on_mouse_move(cx.listener(move |r, e: &MouseMoveEvent, _, cx| {
                    if e.pressed_button == Some(MouseButton::Left) && v != value {
                        f2(r, v, cx);
                    }
                })),
        );
    }
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .child(
            div()
                .relative()
                .w(px(180.))
                .h(px(22.))
                .child(div().absolute().left_0().right_0().top(px(9.)).h(px(4.)).rounded_full().bg(ca(WHITE, 0.14)))
                .child(div().absolute().left_0().top(px(9.)).h(px(4.)).w(px(180. * part)).rounded_full().bg(c(FACE)))
                .child(div().absolute().top(px(2.)).left(px(180. * part - 9.)).size(px(18.)).rounded_full().bg(c(FACE)).border_2().border_color(c(INK)))
                .child(zones),
        )
        .child(div().w(px(46.)).text_size(px(T_M)).font_features(tnum()).text_color(c(TEXT_2)).flex().justify_end().child(label))
}
