// Auto: Presets and Macros on one page, a switch between them (the old Presets and Macros tabs, PresetsView.tsx and
// MacrosView.tsx). A preset row: its game's icon, name, game, what it sets, when it runs next and last, its accounts,
// the schedule switch, Run or Close, Duplicate, Delete (a second click to be sure) and its place in the order. Over
// the list, today's scheduled runs on one ruler. A macro row: what it is doing on each account (or when it runs and on
// whom), its steps as small chips, its panel shown or not, Run or Stop, Duplicate, Export, pause or resume (one that runs
// by itself), Delete and its place. New preset and a row's Edit open the preset form (preset_form.rs) here; New macro
// and a macro's Edit open the macro form (macro_form.rs). The
// commands are the app's: runPreset, closePreset, setPresetSchedule, duplicatePreset, deletePreset, setPresetOrder,
// presetIcons, runMacro, stopMacros, showPanel, hidePanel, duplicateMacro, exportMacro, saveMacro, moveMacro, deleteMacro.
use bk_base::cmd::Cmd;
use bk_base::state::{MacroRecordingDto, MacroRunDto};
use std::collections::{HashMap, HashSet};

use gpui_kit::component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit::{prelude::*, *};
use bk_base::macro_doc::{MacroDoc, Val};
use crate::shell::AccountDto;
use bk_base::state::{PresetDto, ScheduleDto};
use crate::time::{civil, day_short, dm, hm, hm_text, weekday};
use crate::pages::macro_form::step_icon;

use crate::{
    images,
    kit::*,

    shell::Root,
    theme::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Presets,
    Macros,
}

#[derive(Default)]
pub struct Data {
    pub tab: Tab,
    /// The row whose Delete was clicked once: its button asks to be clicked again.
    pub confirm: Option<String>,
    /// The preset form, open in place of the list.
    pub form: Option<crate::pages::preset_form::Form>,
    /// The macro form, open in place of the list.
    pub macro_form: Option<crate::pages::macro_form::Form>,
    /// The step kinds the macro form's Add step added lately, newest first (kept while the app runs, across forms).
    pub recent_kinds: Vec<&'static str>,
    /// When the presets' game icons were last asked for (asked again 5 minutes on while one is still missing).
    asked_icons: Option<std::time::Instant>,
    /// The macro whose "…" menu is open, and the one a click outside just closed (so its own button doesn't reopen it).
    menu: Option<String>,
    menu_closed: Option<(String, std::time::Instant)>,
    /// A row dragged by its grip: the list's order as it is now, and the row moving through it (PresetsView.tsx's and
    /// MacrosView.tsx's drag to reorder); let go, the order is saved.
    drag: Option<Drag>,
    pub scroll: ScrollHandle,
}

struct Drag {
    macros: bool,
    /// The section it is in (a row moves within its own).
    group: u8,
    id: String,
    order: Vec<String>,
}

const AVATARS: usize = 4;
/// The page's sides (the Accounts page's).
const SIDE: f32 = PAGE_X;
const SHAPE_MAX: usize = 14;

/// The app's presets, as its state holds them (borrowed: the page is drawn every frame).
fn presets_of(root: &Root) -> &[PresetDto] {
    &root.state.set().presets
}

/// The app's macros, as its state holds them.
fn macros_of(root: &Root) -> &[MacroDoc] {
    &root.state.set().macros
}

/// The Presets tab's search box is on the page (Ctrl+F goes to it; else to the accounts' search, as app.js).
pub fn preset_search_shown(r: &Root) -> bool {
    r.auto.form.is_none() && r.auto.macro_form.is_none() && r.auto.tab == Tab::Presets && !presets_of(r).is_empty()
}

// ───────────────────────── times ─────────────────────────

/// Today on the PC's clock: days since 1970 and minutes after midnight.
fn local_now() -> (i64, i64) {
    let t = crate::time::now_secs() + crate::time::utc_offset_secs();
    (t.div_euclid(86400), t.rem_euclid(86400) / 60)
}

/// "T2–T6 20:00", "Mỗi ngày 20:00", "T4, 24/12 07:30" (a one-off), as app.js's scheduleText.
pub(crate) fn schedule_text(root: &Root, sc: &ScheduleDto) -> String {
    let time = hm_text(&sc.time);
    let date = sc.date.as_str();
    if date.len() == 10 {
        let n = |a: usize, b: usize| date.get(a..b).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
        let (y, m, d) = (n(0, 4), n(5, 7), n(8, 10));
        let days = crate::time::iso_secs(&format!("{y:04}-{m:02}-{d:02}T00:00:00Z")).unwrap_or(0) / 86400;
        return format!("{}, {} {time}", day_short(weekday(days)), dm(d, m));
    }
    let picked: Vec<i64> = sc.days.iter().map(|d| *d as i64).collect();
    let order = [1, 2, 3, 4, 5, 6, 0];
    let days: Vec<i64> = order.iter().copied().filter(|d| picked.contains(d)).collect();
    let pos = |d: i64| order.iter().position(|x| *x == d).unwrap_or(0);
    let in_row = days.len() >= 3 && pos(*days.last().unwrap()) - pos(days[0]) == days.len() - 1;
    let text = if days.len() == 7 {
        root.tr("pv.everyDay")
    } else if in_row {
        format!("{}–{}", day_short(days[0]), day_short(*days.last().unwrap()))
    } else {
        days.iter().map(|d| day_short(*d)).collect::<Vec<_>>().join(", ")
    };
    format!("{text} {time}").trim().to_string()
}

/// "Lần tới: Hôm nay 20:00", as app.js's nextRunText.
pub(crate) fn next_text(root: &Root, p: &PresetDto) -> Option<String> {
    let at = p.next_run?.unix_secs() + crate::time::utc_offset_secs();
    let (today, _) = local_now();
    let day = at.div_euclid(86400);
    let time = hm(at.rem_euclid(86400) / 3600, at.rem_euclid(3600) / 60);
    let when = if day == today {
        root.tr("ps.today")
    } else if day == today + 1 {
        root.tr("ps.tomorrow")
    } else {
        let (_, m, d) = civil(day);
        format!("{}, {}", day_short(weekday(day)), dm(d, m))
    };
    Some(root.i18n.tv("ps.next", &[("when", &format!("{when} {time}"))]))
}

/// The minute after midnight a preset runs today, if it does (its days, or a one-off's date).
fn run_today(p: &PresetDto, today: i64) -> Option<i64> {
    let sc = p.schedule.as_ref()?;
    if !sc.enabled {
        return None;
    }
    let (h, m) = sc.time.split_once(':')?;
    let (h, m) = (h.trim().parse::<i64>().ok()?, m.trim().parse::<i64>().ok()?);
    let date = sc.date.as_str();
    let runs = if date.len() == 10 {
        let (y, mo, d) = civil(today);
        date == format!("{y:04}-{mo:02}-{d:02}")
    } else {
        sc.days.iter().any(|d| *d as i64 == weekday(today))
    };
    runs.then_some(h * 60 + m)
}

// ───────────────────────── the page ─────────────────────────

pub fn auto(root: &Root, width: f32, cx: &mut Context<Root>) -> AnyElement {
    if root.auto.macro_form.is_some() {
        return crate::pages::macro_form::form(root, width, cx);
    }
    if root.auto.form.is_some() {
        return crate::pages::preset_form::form(root, width, cx).into_any_element();
    }
    let presets = presets_of(root);
    let macros = macros_of(root);
    let tab = root.auto.tab;
    let narrow = width < 900.;
    let wide = width >= 1300.;
    let runs: Vec<MacroRunDto> = root.state.macro_runs.iter().filter(|r| r.trial != Some(true)).cloned().collect();
    let any_live = runs.iter().any(MacroRunDto::live) || root.state.macro_recording.is_some();

    // The place at a glance, in muted words under the title: how many, what is scheduled or running, and when the
    // next scheduled run is.
    let summary: Vec<(String, Option<Hsla>)> = match tab {
        Tab::Presets => {
            let n = presets.len() as i64;
            let on_schedule = presets.iter().filter(|p| scheduled(p)).count();
            let open: i64 = presets.iter().map(|p| p.running as i64).sum();
            let mut v = vec![(if n == 1 { root.tr("pv.count1") } else { root.i18n.tn("pv.countN", n, &[]) }, None)];
            if n >= 50 {
                v.push((root.tr("pv.atMax"), Some(c(WARN))));
            }
            if on_schedule > 0 {
                v.push((root.i18n.tv("pv.scheduled", &[("n", &on_schedule.to_string())]), None));
            }
            if open > 0 {
                v.push((root.i18n.tn("pv.running", open, &[]), Some(c(OK))));
            }
            // The soonest next run of a repeating schedule.
            let next = presets
                .iter()
                .filter(|p| scheduled(p))
                .filter_map(|p| p.next_run.map(|t| (t.unix_secs(), p)))
                .min_by_key(|(t, _)| *t)
                .and_then(|(_, p)| next_text(root, p));
            if let Some(t) = next {
                v.push((t, None));
            }
            if n == 0 { Vec::new() } else { v }
        }
        Tab::Macros => {
            let n = macros.len();
            let on = runs.iter().filter(|r| r.live()).map(|r| r.macro_id.as_str()).collect::<HashSet<_>>().len();
            let mut v = vec![(if n == 1 { root.tr("macro.count1") } else { root.i18n.tv("macro.countN", &[("n", &n.to_string())]) }, None)];
            if on > 0 {
                v.push((root.i18n.tv("macro.runningN", &[("n", &on.to_string())]), Some(c(OK))));
            }
            if n == 0 { Vec::new() } else { v }
        }
    };

    // Presets | Macros: the page's two lists, as the Accounts page's filters (the chosen one the yellow block).
    let switch = div().relative().flex().items_center().gap(px(4.)).child(flow_from("auto-tabs")).children([(Tab::Presets, root.tr("ps.listTitle"), presets.len(), "layers"), (Tab::Macros, root.tr("macro.title"), macros.len(), "keyboard")].into_iter().map(
        |(t, text, n, mark)| {
            let on = tab == t;
            chip(SharedString::from(format!("auto-tab-{text}")), on)
                .child(icon(mark, 15., if on { crate::theme::on_text() } else { c(MUTED) }))
                .child(text)
                .child(chip_count(n, on))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.auto.tab = t;
                    r.auto.confirm = None;
                    r.auto.menu = None;
                    cx.notify();
                }))
        },
    )).child(flow_to());
    // Macros are still in Beta (MacrosView.tsx's title pill).
    let beta = (tab == Tab::Macros).then(|| {
        let tip: SharedString = format!("{} {}", root.tr("macro.betaTip"), root.tr("macro.honest")).into();
        div()
            .id("mc-beta")
            .flex_none()
            .h(px(22.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(R_XS))
            .bg(ca(WARN, 0.16))
            .text_size(px(T_XS))
            .font_weight(FontWeight::BOLD)
            .text_color(c(WARN))
            .child(root.tr("macro.beta"))
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
    });

    let actions = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(12.))
        .when(tab == Tab::Presets, |d| {
            let full = presets.len() >= 50;
            d.when(!presets.is_empty(), |d| d.child(div().w(px(if narrow { 250. } else { 280. })).min_w(px(140.)).flex_shrink(1.).child(field(&root.preset_search, Some("search")))))
                .when(!presets.is_empty(), |d| d.child(Button::new("pv-new", root.tr("ps.new")).icon("plus").primary().on_click(cx.listener(move |r, _, window, cx| {
                    if full {
                        r.toast = Some((r.i18n.tv("pv.full", &[("n", "50")]), "warn".into()));
                        cx.notify();
                        return;
                    }
                    r.auto.confirm = None;
                    crate::pages::preset_form::open(r, None, window, cx);
                }))))
        })
        .when(tab == Tab::Macros, |d| {
            let full = macros.len() >= 100;
            // Stop all only while something runs; Import and New only once there is a list (the empty one has both).
            d.when(any_live, |d| d.child(Button::new("mc-stop-all", root.tr("macro.stopAll")).icon("stop").tip(root.tr("macro.stopAllTip")).on_click(cx.listener(|r, _, _, cx| {
                r.ask_typed::<()>(Cmd::StopMacros { account_id: String::new(), trial: false, id: String::new() }, cx, |r, _| r.ok(r.tr("macro.stoppedAll")))
            }))))
            .when(!macros.is_empty(), |d| d.child(Button::new("mc-import", root.tr("macro.import")).icon("folder").quiet().on_click(cx.listener(move |r, _, window, cx| {
                if !macros_full(r, full, cx) {
                    import_macro(r, window, cx)
                }
            })))
            .child(Button::new("mc-new", root.tr("macro.new")).icon("plus").primary().on_click(cx.listener(move |r, _, window, cx| {
                if macros_full(r, full, cx) {
                    return;
                }
                r.auto.confirm = None;
                crate::pages::macro_form::open(r, None, window, cx);
            }))))
        });

    let header = div()
        .flex_none()
        .px(px(SIDE))
        .pt(px(22.))
        .pb(px(16.))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(T_TITLE)).line_height(px(38.)).font_weight(FontWeight::BOLD).child(root.tr("nav.auto")))
                        .child(if summary.is_empty() { div().h(px(18.)) } else { facts(summary) }),
                )
                .child(actions),
        )
        .child(div().flex().items_center().gap(px(12.)).child(switch).children(beta));

    let body = match tab {
        Tab::Presets => preset_list(root, &presets, narrow, wide, width, cx).into_any_element(),
        Tab::Macros => macro_list(root, &macros, &runs, narrow, wide, width, cx).into_any_element(),
    };
    // The list scrolls under the head, with a bar at its side that says there is more below.
    div()
        .id("auto")
        .size_full()
        .rounded(px(R_PANEL))
        .bg(c(PANEL))
        .overflow_hidden()
        .relative()
        .flex()
        .flex_col()
        .child(header)
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(div().id("auto-body").size_full().pb(px(crate::scrolled::foot())).overflow_y_scroll().track_scroll(&root.auto.scroll).child(body))
                .child(scroll_bar("auto-bar", &root.auto.scroll).bottom(px(crate::scrolled::foot()))),
        )
        .into_any_element()
}

/// A list's scroll bar: shown while it scrolls, then it fades (a bar always there looked ugly).
pub(crate) fn scroll_bar(id: &'static str, handle: &ScrollHandle) -> Div {
    scroll_bar_named(id, handle)
}

/// [`scroll_bar`] for an id made at run time.
pub(crate) fn scroll_bar_named<H: gpui_kit::component::scroll::ScrollbarHandle + Clone>(id: impl Into<ElementId>, handle: &H) -> Div {
    div().absolute().top_0().bottom_0().right(px(2.)).w(px(10.)).child(Scrollbar::vertical(handle).id(id).mode(ScrollbarMode::Scrolling).viewport_from_layout())
}

/// Asks for the presets' game icons the app doesn't know yet; again after 5 minutes while one is still missing (a
/// preset added later, a first asking that failed offline: PresetsView.tsx).
pub fn want(r: &mut Root) {
    if r.auto.asked_icons.is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(300)) {
        return;
    }
    if presets_of(r).iter().any(|p| !p.place_input.is_empty() && p.icon_url.as_deref().unwrap_or_default().is_empty()) {
        r.auto.asked_icons = Some(std::time::Instant::now());
        r.send(Cmd::PresetIcons);
    }
}

/// At the most macros there may be: says so instead (MacrosView.tsx's full()).
fn macros_full(r: &mut Root, full: bool, cx: &mut Context<Root>) -> bool {
    if full {
        r.toast = Some((r.i18n.tv("macro.full", &[("n", "100")]), "warn".into()));
        cx.notify();
    }
    full
}

/// A macro saved to a file (Export) opens in the form as a new one (MacrosView.tsx's importFile).
fn import_macro(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let rx = link.typed::<Option<MacroDoc>>(Cmd::ImportMacro);
    cx.spawn_in(window, async move |this, cx| {
        let answer = rx.await;
        let _ = this.update_in(cx, |r, window, cx| {
            match answer {
                // (A form opened while the file box was up keeps its edits: the file isn't put over it.)
                Ok(Ok(Some(m))) if r.auto.macro_form.is_none() => {
                    r.auto.confirm = None;
                    crate::pages::macro_form::open(r, Some(m), window, cx);
                }
                Ok(Err(e)) => r.toast = Some((e, "bad".into())),
                _ => {}
            }
            cx.notify();
        });
    })
    .detach();
}

/// No macros yet: three ways to start as cards, Record, From a template, Blank (each with its
/// button), and a file to import (MacrosView.tsx's mc-empty). Record needs a Roblox window open (it says so); a
/// template is picked in the form, on its templates card.
fn macro_start(root: &Root, width: f32, cx: &mut Context<Root>) -> Div {
    let wide = |b: AnyElement| div().relative().flex().flex_col().child(b);
    let record = Button::new("mc-rec-b", root.tr("macro.record")).icon("record").small().on_click(cx.listener(|r, _, window, cx| {
        r.auto.confirm = None;
        // Several windows: which one first (MacrosView.tsx's record menu).
        if crate::pages::macro_form::record_windows(r).len() > 1 {
            let just = r.auto.menu_closed.as_ref().is_some_and(|(k, at)| k == REC_MENU && at.elapsed().as_millis() < 300);
            r.auto.menu_closed = None;
            r.auto.menu = if just || r.auto.menu.as_deref() == Some(REC_MENU) { None } else { Some(REC_MENU.into()) };
            cx.notify();
        } else {
            crate::pages::macro_form::record_new(r, window, cx);
        }
    }));
    let template = Button::new("mc-tpl-b", root.tr("macro.fromTemplate")).icon("layers").small().on_click(cx.listener(|r, _, window, cx| {
        r.auto.confirm = None;
        crate::pages::macro_form::open(r, None, window, cx);
    }));
    let blank = Button::new("mc-blank-b", root.tr("macro.empty")).icon("plus").small().on_click(cx.listener(|r, _, window, cx| {
        r.auto.confirm = None;
        crate::pages::macro_form::open(r, None, window, cx);
    }));
    let blocks = vec![
        start_card("record", BAD, root.tr("macro.record").trim_end_matches(['…', '.']).to_string(), root.tr("macro.tile.record"), Some(wide(record.into_any_element()).children(record_menu(root, cx)))),
        start_card("layers", ONLINE, root.tr("macro.fromTemplate"), root.tr("macro.tile.template"), Some(wide(template.into_any_element()))),
        start_card("plus", OK, root.tr("macro.empty"), root.tr("macro.tile.blank"), Some(wide(blank.into_any_element()))),
    ];
    let import = Button::new("mc-import-link", root.tr("macro.importLink")).icon("folder").quiet().small().on_click(cx.listener(|r, _, window, cx| import_macro(r, window, cx)));
    start_sheet(root.tr("macro.emptyTitle"), root.tr("macro.emptyText"), None, blocks, Some(div().ml(px(-10.)).mb(px(-8.)).flex().child(import).into_any_element()))
}

/// An empty list's one card, as tall as what it holds: what is missing and a line on it, its button at their right, and
/// the ways to start (or what it keeps) in a row under them.
pub(crate) fn start_sheet(title: String, text: String, main: Option<AnyElement>, ways: Vec<Div>, after: Option<AnyElement>) -> Div {
    block_of(R_L, crate::kit::block_ground())
        .w_full()
        .p(px(24.))
        .flex()
        .flex_col()
        .gap(px(20.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(16.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(260.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(div().text_size(px(T_FIG)).line_height(px(28.)).font_weight(FontWeight::BOLD).child(title))
                        .child(div().text_size(px(T_M)).line_height(px(19.)).text_color(c(TEXT_2)).child(text)),
                )
                .children(main),
        )
        .when(!ways.is_empty(), |d| d.child(div().flex().flex_wrap().gap(px(12.)).children(ways)))
        .children(after)
}

/// One of a [`start_sheet`]'s ways: its icon in a tile, what it is and a line on it, its button across the foot.
fn start_card(mark: &str, tone: u32, title: String, text: String, foot: Option<Div>) -> Div {
    div()
        .flex_1()
        .min_w(px(200.))
        .p(px(16.))
        .rounded(px(R_M))
        .bg(ca(TEXT, 0.05))
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(
            div()
                .flex_1()
                .flex()
                .items_start()
                .gap(px(12.))
                .child(crate::pages::release_notes::tile(mark, tone, 36.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(div().text_size(px(T_M)).line_height(px(19.)).text_color(c(MUTED)).child(text)),
                ),
        )
        .children(foot)
}

const REC_MENU: &str = "\u{1}record";

/// Record's "On which window?" list under its tile.
fn record_menu(root: &Root, cx: &mut Context<Root>) -> Option<Div> {
    if root.auto.menu.as_deref() != Some(REC_MENU) {
        return None;
    }
    let mut menu = div()
        .id("mc-rec-menu")
        .occlude()
        .min_w(px(200.))
        .p(px(4.))
        .rounded(px(R_L))
        .border_1()
        .border_color(ca(WHITE, 0.))
        .flex()
        .flex_col()
        .on_mouse_down_out(cx.listener(|r, _, _, cx| {
            if r.auto.menu.as_deref() == Some(REC_MENU) {
                r.auto.menu = None;
                r.auto.menu_closed = Some((REC_MENU.into(), std::time::Instant::now()));
                cx.notify();
            }
        }))
        .child(div().px(px(10.)).py(px(6.)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(glass_quiet()).child(root.tr("macro.recordWhich")));
    for (k, (acc, name)) in crate::pages::macro_form::record_windows(root).into_iter().enumerate() {
        menu = menu.child(
            menu_row(("mc-rec-i", k))
                .text_color(c(TEXT_2))
                .child(icon("record", 15., c(TEXT_2)))
                .child(div().flex_1().whitespace_nowrap().child(name))
                .on_click(cx.listener(move |r, _, window, cx| {
                    r.auto.menu = None;
                    crate::pages::macro_form::record_on(r, acc.clone(), window, cx);
                    cx.notify();
                })),
        );
    }
    Some(popup(PopAt::Under, "mc-rec-pop", true, menu).mt(px(6.)))
}

/// A list of rows on one calm panel (a section's presets or macros): rows a hairline apart, each easing in under the
/// mouse, as the Accounts page's panel of what needs a look.
fn list_panel() -> Div {
    block_of(R_L, crate::kit::block_ground()).w_full().flex().flex_col().p(px(4.))
}

/// The hairline between a [`list_panel`]'s rows.
fn row_line() -> Div {
    div().h(px(1.)).mx(px(12.)).flex_none().bg(ca(WHITE, 0.05))
}

/// A row of a [`list_panel`]. (Its ground eases under the mouse; what orders it shows only then: the web page's rows.)
fn row_shell(id: (&'static str, usize)) -> Hot {
    hover_only(id).group("auto-row").w_full().min_h(px(68.)).px(px(12.)).py(px(10.)).flex().items_center().gap(px(14.)).rounded(px(R_L - 4.)).tones(ca(WHITE, 0.), ca(WHITE, 0.04))
}

/// A section of the list: its head (title and count) over its rows on one panel.
fn list_section(title: String, n: usize, rows: Vec<AnyElement>) -> Div {
    let mut panel = list_panel();
    for (k, row) in rows.into_iter().enumerate() {
        if k > 0 {
            panel = panel.child(row_line());
        }
        panel = panel.child(row);
    }
    div().flex().flex_col().gap(px(12.)).child(section_head(title, Some(n))).child(panel)
}

/// A game's picture as a flat block, or a mark on the raised ground.
fn game_block(url: &str, size: f32, fallback: &'static str, cx: &mut App) -> Div {
    let url = Some(url).filter(|u| !u.is_empty());
    let pic = url.and_then(|u| images::pic_sq(u, size, cx));
    div().size(px(size)).flex_none().rounded(px(R_M)).overflow_hidden().bg(c(RAISED_2)).flex().items_center().justify_center().map(|d| match pic {
        Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Cover)),
        None => d.child(icon(fallback, size * 0.42, c(TEXT_2))),
    })
}

/// A row's grip: pressed, the row follows the mouse through its section until it is let go (the web page's ord-grip).
fn grip(root: &Root, key: &'static str, i: usize, held: bool, cx: &mut Context<Root>, start: impl Fn(&mut Root) + 'static) -> Stateful<Div> {
    let tip: SharedString = root.tr("lo.drag").into();
    div()
        .id((key, i))
        .w(px(18.))
        .h(px(44.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_grab()
        .child(icon("grip", 15., if held { c(TEXT) } else { c(DIM) }))
        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |r, _, _, cx| {
                r.auto.menu = None;
                start(r);
                cx.stop_propagation();
                cx.notify();
            }),
        )
}

/// The dragged row passed over row `over`: it takes that row's place at once.
fn drag_over(r: &mut Root, over: &str) -> bool {
    let Some(d) = r.auto.drag.as_mut() else { return false };
    let (Some(from), Some(to)) = (d.order.iter().position(|x| *x == d.id), d.order.iter().position(|x| x == over)) else { return false };
    if from == to {
        return false;
    }
    let moved = d.order.remove(from);
    d.order.insert(to, moved);
    true
}

/// The grip let go: the new order is saved (presets as a whole order, a macro as its new place).
fn drag_end(r: &mut Root, cx: &mut Context<Root>) {
    let Some(d) = r.auto.drag.take() else { return };
    let before: Vec<String> = if d.macros { macros_of(r).iter().map(|v| v.id.clone()).collect() } else { presets_of(r).iter().map(|p| p.id.clone()).collect() };
    if before != d.order {
        if d.macros {
            if let Some(to) = d.order.iter().position(|x| *x == d.id) {
                r.ask_typed::<()>(Cmd::MoveMacro { to: to as i64, id: d.id.to_string() }, cx, |_, _| {});
            }
        } else {
            r.ask_typed::<()>(Cmd::SetPresetOrder { ids: d.order.iter().map(|x| x.to_string()).collect() }, cx, |_, _| {});
        }
    }
    cx.notify();
}

/// While a row is dragged, the rows of its section it passes over make way; a move with the button up (let go
/// outside) ends it.
fn follow_drag<E: InteractiveElement>(el: E, id: String, group: u8, cx: &mut Context<Root>) -> E {
    el.on_mouse_move(cx.listener(move |r, ev: &MouseMoveEvent, _, cx| {
        let Some(d) = r.auto.drag.as_ref() else { return };
        if ev.pressed_button != Some(MouseButton::Left) {
            return drag_end(r, cx);
        }
        if d.group != group {
            return;
        }
        if drag_over(r, &id) {
            cx.notify();
        }
    }))
}

/// Delete: the box asks first (the old page's confirmBox).
#[allow(clippy::too_many_arguments)]
fn delete_button(
    root: &Root,
    key: &'static str,
    i: usize,
    cx: &mut Context<Root>,
    title: String,
    text: String,
    remember: Option<&'static str>,
    del: impl Fn(&mut Root, &mut Context<Root>) + 'static,
) -> AnyElement {
    let del = std::rc::Rc::new(del);
    IconButton::new((key, i), "trash")
        .size(H_M)
        .tip(root.tr("ps.delete"))
        .on_click(cx.listener(move |r, _, window, cx| {
            let del = del.clone();
            r.confirm(title.clone(), text.clone(), r.tr("ps.delete"), true, remember, window, cx, move |r, cx| del(r, cx));
        }))
        .into_any_element()
}

// ───────────────────────── presets ─────────────────────────

/// Its schedule is on.
pub(crate) fn scheduled(p: &PresetDto) -> bool {
    p.schedule.as_ref().is_some_and(|sc| sc.enabled)
}

/// Which section a preset is in: open now, scheduled, the rest.
fn preset_group(p: &PresetDto) -> u8 {
    if p.running > 0 {
        0
    } else if scheduled(p) {
        1
    } else {
        2
    }
}

fn preset_list(root: &Root, presets: &[PresetDto], narrow: bool, wide: bool, width: f32, cx: &mut Context<Root>) -> Div {
    let mut body = div().flex().flex_col().gap(px(SECTION_GAP)).px(px(SIDE)).pt(px(8.)).pb(px(32.));
    if presets.is_empty() {
        // What a preset keeps, a card each.
        let main = Button::new("pv-new-empty", root.tr("ps.new")).icon("plus").primary().on_click(cx.listener(|r, _, window, cx| {
            crate::pages::preset_form::open(r, None, window, cx)
        }));
        let blocks = vec![
            start_card("users", ONLINE, root.tr("pv.w.acc"), root.tr("pv.w.accSub"), None),
            start_card("gamepad", OK, root.tr("pv.w.game"), root.tr("pv.w.gameSub"), None),
            start_card("clock", WARN, root.tr("pv.w.when"), root.tr("pv.w.whenSub"), None),
        ];
        // (With no account there is nothing to make one of: that comes first.)
        let (sub, main) = if root.accounts().is_empty() {
            (root.tr("pv.needAcc"), crate::pages::accounts::start::first_account(root, false, cx).into_any_element())
        } else {
            (root.tr("pv.emptyText"), main.into_any_element())
        };
        return body.child(start_sheet(root.tr("pv.emptyTitle"), sub, Some(main), blocks, None));
    }
    // The search: over each preset's name and its game (accents don't matter), as PresetsView.tsx's.
    let typed = root.preset_search.read(cx).value().trim().to_string();
    let q = folded(&typed);
    let no_game = root.tr("ps.noGame");
    let shown: Vec<&PresetDto> = presets
        .iter()
        .filter(|p| {
            let game = if p.place_input.is_empty() { no_game.as_str() } else if p.game_name.is_empty() { p.place_input.as_str() } else { p.game_name.as_str() };
            q.is_empty() || folded(&format!("{}\n{game}", p.name)).contains(&q)
        })
        .collect();
    if shown.is_empty() {
        return body.child(
            div()
                .py(px(40.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.))
                .child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.i18n.tv("pv.noMatch", &[("q", &typed)])))
                .child(Button::new("pv-clear-search", root.tr("pv.clearSearch")).on_click(cx.listener(|r, _, window, cx| {
                    r.preset_search.update(cx, |s, cx| s.set_value("", window, cx));
                    cx.notify();
                }))),
        );
    }
    // (Today's runs, and the order buttons, only for the whole list.)
    if q.is_empty() {
        if let Some(r) = ruler(root, presets, width, cx) {
            body = body.child(r);
        }
    }
    let by_id: HashMap<&str, &AccountDto> = root.accounts().iter().map(|a| (a.id.as_str(), a)).collect();
    let ids: Vec<String> = if q.is_empty() { presets.iter().map(|p| p.id.clone()).collect() } else { Vec::new() };
    // A row being dragged: the list in the order it has now.
    let mut shown = shown;
    if let Some(d) = root.auto.drag.as_ref().filter(|d| !d.macros && q.is_empty()) {
        shown.sort_by_key(|p| d.order.iter().position(|x| *x == p.id).unwrap_or(usize::MAX));
    }
    // In sections (open now, scheduled, the rest) once there is more than one kind; a row moves within its own.
    let titles = ["au.grp.running", "au.grp.scheduled", "au.grp.rest"];
    let groups: Vec<(u8, Vec<&PresetDto>)> = (0..3u8).map(|g| (g, shown.iter().copied().filter(|p| preset_group(p) == g).collect::<Vec<_>>())).filter(|(_, l)| !l.is_empty()).collect();
    let single = groups.len() == 1;
    let mut k = 0;
    for (g, items) in groups {
        let n = items.len();
        let mut rows = Vec::new();
        for p in items {
            rows.push(preset_row(root, p, k, g, &ids, &by_id, narrow, wide, cx).into_any_element());
            k += 1;
        }
        body = body.child(list_section(if single { root.tr("ps.listTitle") } else { root.tr(titles[g as usize]) }, n, rows));
    }
    body.on_mouse_up(MouseButton::Left, cx.listener(|r, _, _, cx| drag_end(r, cx))).on_mouse_up_out(MouseButton::Left, cx.listener(|r, _, _, cx| drag_end(r, cx)))
}

#[allow(clippy::too_many_arguments)]
fn preset_row(root: &Root, p: &PresetDto, i: usize, group: u8, ids: &[String], by_id: &HashMap<&str, &AccountDto>, narrow: bool, _wide: bool, cx: &mut Context<Root>) -> impl IntoElement {
    let id = p.id.clone();
    let name = p.name.clone();
    let place_input = p.place_input.as_str();
    let server = p.server.as_str();
    let game = if server == "follow" {
        root.i18n.tv("ps.following", &[("name", &p.follow_player)])
    } else if !place_input.is_empty() {
        crate::pages::home::clean(Some(p.game_name.as_str()).filter(|g| !g.is_empty()).unwrap_or(place_input))
    } else {
        root.tr("ps.noGame")
    };
    // (A preset named after its game says the game once.)
    let game = if game.trim().eq_ignore_ascii_case(p.name.trim()) { String::new() } else { game };
    let accounts: Vec<&AccountDto> = p.account_ids.iter().filter_map(|x| by_id.get(x.as_str()).copied()).collect();

    // What it sets: the server, the wait between accounts, the options it sets differently (app.js's presetOptionsText).
    let delay = p.delay_seconds.map(i64::from);
    let default_delay = root.state.settings.as_ref().map(|x| &x.launch_delay_seconds).map(|v| *v as i64).unwrap_or(8).to_string();
    let mut summary: Vec<String> = Vec::new();
    if !place_input.is_empty() && server != "follow" && !server.is_empty() {
        summary.push(root.tr(&format!("ps.srv.{server}")));
    }
    summary.push(match delay {
        None => root.i18n.tv("pv.delayDefault", &[("n", &default_delay)]),
        Some(0) => root.tr("pv.delay0"),
        Some(n) => root.i18n.tv("pv.delayN", &[("n", &n.to_string())]),
    });
    let tri = |k: Option<bool>, on: &str, off: &str| match k {
        Some(true) => root.tr(on),
        Some(false) => root.tr(off),
        None => String::new(),
    };
    summary.push(tri(p.anti_afk, "pv.optAfkOn", "pv.optAfkOff"));
    summary.push(tri(p.auto_rejoin, "pv.optRejoinOn", "pv.optRejoinOff"));
    let with = p.rejoin_with.as_str();
    if with == "any" {
        summary.push(root.tr("pv.optWithAny"));
    } else if let Some(a) = by_id.get(with) {
        summary.push(root.i18n.tv("pv.optWith", &[("name", &crate::pages::accounts::label(a))]));
    }
    if p.restart_hours > 0 && !place_input.is_empty() {
        summary.push(root.i18n.tv("pv.optRestart", &[("n", &p.restart_hours.to_string())]));
    }
    summary.push(tri(p.arrange, "pv.optArrangeOn", "pv.optArrangeOff"));
    if p.discord.as_deref().is_some_and(|x| !x.is_empty()) {
        summary.push(root.tr("pv.optDiscord"));
    }
    let summary = summary.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");

    // Under the name, quieter: what is open, when it is set to run, when next, when last.
    let sc = p.schedule.as_ref();
    let sc_on = sc.is_some_and(|v| v.enabled);
    let has_time = sc.is_some_and(|v| !v.time.is_empty());
    let running = p.running as i64;
    let mut when: Vec<(String, Option<Hsla>)> = Vec::new();
    if running > 0 {
        when.push((root.i18n.tn("pv.running", running, &[]), Some(c(OK))));
    }
    if let Some(sc) = sc.filter(|_| has_time) {
        let at = schedule_text(root, sc);
        // (Off: said as Home says it, the time it would run beside it.)
        // (Off: the time alone, quieter; the switch at the row's right says it is off.)
        when.push((at, if sc_on { Some(c(TEXT_2)) } else { None }));
        if sc_on && sc.date.is_empty() {
            if let Some(t) = next_text(root, p) {
                when.push((t, None));
            }
        }
    }
    // No time set: said so, as the others say theirs (a row with no schedule line read as missing one, review 4.3).
    if !has_time {
        when.push((root.tr("au.noSchedule"), None));
    }
    if let Some(t) = p.last_run.map(|t| t.unix_secs()) {
        let ago = crate::time::ago(crate::time::now_secs() - t, &root.i18n);
        when.push((root.i18n.tv("pv.lastRun", &[("t", &ago)]), None));
    }
    // (Nothing to say: what it sets, in its place.)
    let said_summary = when.is_empty();
    let line = if said_summary { div().text_size(px(T_M)).line_height(px(18.)).text_color(c(MUTED)).child(summary.clone()) } else { facts(when) };

    let tile = game_block(p.icon_url.as_deref().unwrap_or_default(), 44., if place_input.is_empty() { "monitor" } else { "gamepad" }, cx);

    let faces = if accounts.is_empty() {
        let tip: SharedString = root.tr("pv.noAccountsTip").into();
        div()
            .id(("pv-none", i))
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(T_S))
            .text_color(c(WARN))
            .child(icon("alert", 14., c(WARN)))
            .child(root.tr("pv.noAccounts"))
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
    } else {
        let more = accounts.len().saturating_sub(AVATARS);
        let mut names: Vec<String> = accounts.iter().take(AVATARS).map(|a| {
            let name = crate::pages::accounts::label(a);
            let short: String = name.chars().take(36).collect();
            if short.len() < name.len() { format!("{short}…") } else { short }
        }).collect();
        if more > 0 {
            names.push(root.i18n.tv("home.moreN", &[("n", &more.to_string())]));
        }
        let tip: SharedString = names.join(", ").into();
        div()
            .id(("pv-faces", i))
            .flex()
            .items_center()
            .children(accounts.iter().take(AVATARS).enumerate().map(|(k, a)| div().when(k > 0, |d| d.ml(px(-8.))).child(crate::pages::accounts::stacked(a, 28., PANEL, cx))))
            .when(more > 0, |d| d.child(div().ml(px(6.)).text_size(px(T_S)).text_color(c(MUTED)).font_weight(FontWeight::MEDIUM).font_features(tnum()).child(format!("+{more}"))))
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
    };

    // The schedule's switch, its words its tip. No time set: a calendar in its place that opens the editor to set one
    // (an empty place in the column read as a missing switch, review 4.3).
    let sch_add = (!has_time).then(|| {
        let p = p.clone();
        Button::new(("pv-sch-add", i), root.tr("pv.schAdd")).icon("calendar").small().quiet().on_click(cx.listener(move |r, _, window, cx| {
            r.auto.confirm = None;
            crate::pages::preset_form::open(r, Some(p.clone()), window, cx);
        }))
    });
    let sch = has_time.then(|| {
        let (pid, pname) = (id.clone(), name.clone());
        let tip: SharedString = root.tr(if sc_on { "pv.schTurnOff" } else { "pv.schTurnOn" }).into();
        div().id(("pv-sch-tip", i)).flex().items_center().tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()).child(Switch::new(("pv-sch", i), sc_on).on_toggle({
            let this = cx.entity().downgrade();
            move |on, _, cx| {
                let (pid, pname, on) = (pid.clone(), pname.clone(), *on);
                let _ = this.update(cx, |r, cx| {
                    r.ask_typed::<()>(Cmd::SetPresetSchedule { enabled: on, id: pid.to_string() }, cx, move |r, _| {
                        r.ok(r.i18n.tv(if on { "t.schOn" } else { "t.schOff" }, &[("name", &pname)]))
                    })
                });
            }
        }))
    });

    // Run (or Close while its windows are open): quiet, so the page's one yellow block stays New preset.
    let launching = root.state.launching;
    let run = if running > 0 {
        let pid = id.clone();
        Button::new(("pv-close", i), root.tr("pv.close")).icon("power").small().tip(root.i18n.tn("pv.runningTip", running as i64, &[])).on_click(cx.listener(move |r, _, _, cx| {
            r.ask_typed::<i64>(Cmd::ClosePreset { id: pid.to_string() }, cx, |r, n| {
                r.toast = Some(if n > 0 { (r.i18n.tn("t.closing", n, &[]), "ok".into()) } else { (r.tr("t.noneRunning"), "info".into()) });
            })
        }))
    } else {
        let pid = id.clone();
        Button::new(("pv-run", i), root.tr("ps.run")).icon("play").small().disabled(accounts.is_empty() || launching).on_click(cx.listener(move |r, _, _, cx| {
            r.launch(Cmd::RunPreset { force: false, id: pid.to_string(), ids: Vec::new() }, false, cx)
        }))
    };

    // Edit, Duplicate, its place and Delete in its "…": eight buttons a row read as a toolbar repeated down the page.
    let mates: Vec<String> = presets_of(root).iter().filter(|q| preset_group(q) == group).map(|q| q.id.clone()).filter(|x| ids.contains(x)).collect();
    let menu = preset_menu(root, p, i, &mates, cx);
    let held = root.auto.drag.as_ref().is_some_and(|d| !d.macros && d.id == id);
    let handle = (mates.len() > 1).then(|| {
        let (pid, all) = (id.clone(), ids.to_vec());
        grip(root, "pv-grip", i, held, cx, move |r| r.auto.drag = Some(Drag { macros: false, group, id: pid.clone(), order: all.clone() }))
    });
    let tip: SharedString = summary.clone().into();

    // A row alone in its section has no grip, but its picture stays in line with the other sections' rows.
    let gap = (handle.is_none() && ids.len() > 1).then(|| div().w(px(18.)).flex_none());
    follow_drag(row_shell(("pv-row", i)), id.clone(), group, cx)
        .pl(px(if ids.len() > 1 { 4. } else { 12. }))
        .when(held, |d| d.opacity(0.6))
        .children(handle)
        .children(gap)
        .child(tile)
        .child(
            div().flex_1().min_w_0().flex().child(div()
                .id(("pv-info", i))
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(10.))
                        .min_w_0()
                        // (The name keeps its room, the game gives way first.)
                        .child(div().flex_shrink_0().max_w(relative(1.)).truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(name.clone()))
                        .when(!game.is_empty(), |d| d.child(div().flex_shrink(1.).min_w_0().truncate().text_size(px(T_M)).text_color(c(MUTED)).child(game))),
                )
                // When it runs, then what it sets on a line of its own in every row, wrapping rather than cut.
                .child(line)
                .when(!said_summary && !summary.is_empty(), |d| d.child(div().text_size(px(T_S)).line_height(px(17.)).text_color(c(MUTED)).child(summary)))
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())),
        )
        .when(!narrow, |d| d.child(div().flex_none().w(px(128.)).flex().justify_start().child(faces)))
        // (The faces start at one x in every row: right-aligned, a row of one face and a row of four began apart.)
        .child(div().flex_none().w(px(150.)).flex().justify_end().children(sch).children(sch_add))
        .child(div().flex_none().w(px(84.)).flex().justify_end().child(run))
        .child(menu)
}

/// A preset's "…": Edit, Duplicate, its place among its section's rows, Delete (as a macro's has them).
fn preset_menu(root: &Root, p: &PresetDto, i: usize, mates: &[String], cx: &mut Context<Root>) -> Div {
    let id = p.id.clone();
    let open = root.auto.menu.as_deref() == Some(id.as_str());
    let button = {
        let pid = id.clone();
        IconButton::new(("pv-more", i), "more").size(H_M).selected(open).tip(root.tr("macro.moreActs")).on_click(cx.listener(move |r, _, _, cx| {
            let just = r.auto.menu_closed.as_ref().is_some_and(|(k, at)| *k == pid && at.elapsed().as_millis() < 300);
            r.auto.menu_closed = None;
            r.auto.menu = if just || r.auto.menu.as_deref() == Some(pid.as_str()) { None } else { Some(pid.clone()) };
            cx.notify();
        }))
    };
    let wrap = div().relative().flex_none().child(button);
    if !open {
        return wrap;
    }
    let mut items: Vec<Option<(&'static str, String, bool, bool, MenuAct)>> = Vec::new();
    {
        let whole = p.clone();
        items.push(Some(("edit", root.tr("ps.edit"), false, false, Box::new(move |r, window, cx| crate::pages::preset_form::open(r, Some(whole.clone()), window, cx)))));
    }
    {
        let (pid, was_on) = (id.clone(), scheduled(p));
        items.push(Some((
            "copy",
            root.tr("pv.duplicate"),
            false,
            false,
            Box::new(move |r, _, cx| r.ask_once("duplicatePreset", Cmd::DuplicatePreset { id: pid.to_string() }, cx, move |r, _| r.ok(r.tr(if was_on { "pv.duplicatedOff" } else { "pv.duplicated" })))),
        )));
    }
    if mates.len() > 1 {
        items.push(None);
        let at = mates.iter().position(|x| *x == id).unwrap_or(0);
        for (to, mark, key) in [(at.checked_sub(1), "chevronUp", "lo.up"), (Some(at + 1).filter(|j| *j < mates.len()), "chevronDown", "lo.down")] {
            let (pid, other) = (id.clone(), to.and_then(|j| mates.get(j)).cloned());
            items.push(Some((
                mark,
                root.tr(key),
                other.is_none(),
                false,
                Box::new(move |r, _, cx| {
                    if let Some(other) = other.clone() {
                        swap_presets(r, &pid, &other, cx);
                    }
                }),
            )));
        }
    }
    items.push(None);
    {
        let pid = id.clone();
        let (title, text) = (root.tr("ps.deleteTitle"), root.i18n.tv("ps.deleteQ", &[("name", &p.name)]));
        items.push(Some((
            "trash",
            root.tr("ps.delete"),
            false,
            true,
            Box::new(move |r, window, cx| {
                let pid = pid.clone();
                let yes = r.tr("ps.delete");
                r.confirm(title.clone(), text.clone(), yes, true, Some("deletePreset"), window, cx, move |r, cx| r.ask_once("deletePreset", Cmd::DeletePreset { id: pid.to_string() }, cx, |r, _| r.ok(r.tr("ps.deleted"))));
            }),
        )));
    }
    wrap.child(popup(PopAt::BelowRight(36.), SharedString::from(format!("pv-pop-{id}")), open, menu_list(id, "pv-menu", i, items, cx)))
}

/// A row's "…" list: its lines (None: a hairline between groups), closed by a click outside it.
fn menu_list(id: String, key: &'static str, i: usize, items: Vec<Option<(&'static str, String, bool, bool, MenuAct)>>, cx: &mut Context<Root>) -> Stateful<Div> {
    let mut menu = div()
        .id((key, i))
        .occlude()
        .min_w(px(200.))
        .p(px(4.))
        .rounded(px(R_L))
        .border_1()
        .border_color(ca(WHITE, 0.))
        .flex()
        .flex_col()
        .on_mouse_down_out(cx.listener(move |r, _, _, cx| {
            if r.auto.menu.as_deref() == Some(id.as_str()) {
                r.auto.menu = None;
                r.auto.menu_closed = Some((id.clone(), std::time::Instant::now()));
                cx.notify();
            }
        }));
    for (k, item) in items.into_iter().enumerate() {
        let Some((mark, label, off, danger, act)) = item else {
            menu = menu.child(div().my(px(4.)).mx(px(6.)).h(px(1.)).bg(c(LINE)));
            continue;
        };
        let tone = if danger { c(BAD) } else if off { c(DIM) } else { c(TEXT_2) };
        let row = menu_row(SharedString::from(format!("{key}-i-{i}-{k}"))).text_color(tone).child(icon(mark, 15., tone)).child(div().flex_1().whitespace_nowrap().child(label));
        menu = menu.child(if off {
            row.tones(ca(WHITE, 0.), ca(WHITE, 0.)).cursor_default().hover(|d| d.text_color(c(DIM))).into_any_element()
        } else {
            row.when(danger, |d| d.hover(|d| d.text_color(c(BAD))))
                .on_click(cx.listener(move |r, _, window, cx| {
                    r.auto.menu = None;
                    r.auto.confirm = None;
                    act(r, window, cx);
                    cx.notify();
                }))
                .into_any_element()
        });
    }
    menu
}

/// Two presets change places in the whole order.
fn swap_presets(r: &mut Root, a: &str, b: &str, cx: &mut Context<Root>) {
    let mut order: Vec<String> = presets_of(r).iter().map(|v| v.id.clone()).collect();
    let (Some(i), Some(j)) = (order.iter().position(|x| x == a), order.iter().position(|x| x == b)) else { return };
    order.swap(i, j);
    r.ask_once("setPresetOrder", Cmd::SetPresetOrder { ids: order.iter().map(|x| x.to_string()).collect() }, cx, |_, _| {});
}

/// Today on one ruler, midnight to midnight: each preset that runs today as its game's icon at its time (those gone by
/// faded), and now. None on a day nothing is scheduled.
fn ruler(root: &Root, presets: &[PresetDto], width: f32, cx: &mut Context<Root>) -> Option<Div> {
    let (today, now) = local_now();
    let mut runs: Vec<(i64, &PresetDto)> = presets.iter().filter_map(|p| run_today(p, today).map(|at| (at, p))).collect();
    if runs.is_empty() {
        return None;
    }
    runs.sort_by_key(|(at, _)| *at);
    let pct = |m: i64| relative(m as f32 / 1440.);
    // What runs next, big, at the left; the day at its right.
    let next = runs.iter().find(|(at, _)| *at >= now).copied();
    let next_w = if next.is_none() { 0. } else if width < 900. { 210. } else { 260. };
    let mut track = div().relative().h(px(78.)).mx(px(20.));
    // The day as a round-ended bar, the part gone by filled.
    track = track
        .child(div().absolute().left_0().right_0().top(px(33.)).h(px(10.)).rounded_full().bg(ca(TEXT, 0.09)))
        .child(div().absolute().left_0().top(px(33.)).h(px(10.)).min_w(px(10.)).w(pct(now)).rounded_full().bg(ca(OK, if crate::theme::light() { 0.42 } else { 0.34 })));
    // (An hour's words give way to the time now only where they would touch it, in pixels: an hour's words start at
    // its tick, about 48 px wide; now's time is centred on its line, about 56 px.)
    let per_min = ((width - 2. * SIDE - 48. - next_w).max(300.)) / 1440.;
    let near_now = |m: i64| {
        let gap = (m - now) as f32 * per_min;
        gap > -(48. + 28. + 6.) && gap < 28. + 6.
    };
    // (On a narrow window every other hour is named, and 21:00 only where it stands clear of the day's end.)
    let step = 180. * per_min;
    let named = |h: i64| (step >= 54. || h % 6 == 0) && (h != 21 || step >= 48. + 48. + 6.);
    for h in [0, 3, 6, 9, 12, 15, 18, 21] {
        let mark = crate::lang::cur().hour(h);
        track = track
            .child(div().absolute().left(pct(h * 60)).top(px(48.)).w(px(1.)).h(px(5.)).bg(ca(TEXT, 0.2)))
            .when(named(h) && !near_now(h * 60), |d| d.child(div().absolute().left(pct(h * 60)).top(px(56.)).text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(mark)));
    }
    // (The day's end, so the ruler doesn't stop at 9 PM.)
    let l = crate::lang::cur();
    let end = if l.meridiem.is_some() { l.hour(0) } else { format!("24{}00", l.time_sep) };
    track = track
        .child(div().absolute().right_0().top(px(48.)).w(px(1.)).h(px(5.)).bg(ca(TEXT, 0.2)))
        .when((1440 - now) as f32 * per_min > 48. + 28. + 6., |d| d.child(div().absolute().right_0().top(px(56.)).text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(end)));
    // Runs close together take turns above and below the line.
    let (mut last, mut lift) = (i64::MIN / 2, false);
    for (k, (at, p)) in runs.into_iter().enumerate() {
        lift = if at - last < 58 { !lift } else { false };
        last = at;
        let pic = p.icon_url.as_deref().filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(u, 32., cx));
        let tip: SharedString = format!("{}, {}", p.name, hm(at / 60, at % 60)).into();
        track = track.child(
            div()
                .id(("pvr", k))
                .absolute()
                .left(pct(at))
                .ml(px(-18.))
                .top(px(if lift { 0. } else { 20. }))
                .size(px(36.))
                .rounded(px(R_S))
                .overflow_hidden()
                .border_2()
                .border_color(c(PANEL))
                .bg(c(RAISED_2))
                .flex()
                .items_center()
                .justify_center()
                .when(at < now, |d| d.opacity(0.55))
                .map(|d| match pic {
                    Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Cover)),
                    None => d.child(icon("layers", 16., c(TEXT_2))),
                })
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()),
        );
    }
    // Now: its mark across the bar and, under it on the hours' row, its time in its colour (centred on the mark, kept
    // inside the ruler at the day's two ends).
    let shift = if now < 40 { 0. } else if now > 1400 { -84. } else { -42. };
    track = track
        .child(div().absolute().left(pct(now)).top(px(25.)).h(px(26.)).w(px(4.)).ml(px(-2.)).rounded_full().bg(c(OK)))
        .child(
            div()
                .absolute()
                .left(pct(now))
                .ml(px(shift))
                .w(px(84.))
                .top(px(56.))
                .flex()
                .justify_center()
                .when(now < 40, |d| d.justify_start())
                .when(now > 1400, |d| d.justify_end())
                .text_size(px(T_S))
                .font_weight(FontWeight::BOLD)
                .text_color(c(OK))
                .font_features(tnum())
                .child(hm(now / 60, now % 60)),
        );
    let coming = next.map(|(at, p)| {
        // ("Next: 20:00": its words over the time, the time as the figure.)
        let words = root.i18n.tv("ps.next", &[("when", "")]).trim().trim_end_matches([':', '：']).trim().to_string();
        div()
            .flex_none()
            .w(px(next_w))
            .pl(px(16.))
            .pr(px(20.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(game_block(p.icon_url.as_deref().unwrap_or_default(), 48., if p.place_input.is_empty() { "monitor" } else { "gamepad" }, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(words))
                    .child(div().text_size(px(T_FIG)).line_height(px(27.)).font_weight(FontWeight::BOLD).font_features(tnum()).child(hm(at / 60, at % 60)))
                    .child(div().truncate().text_size(px(T_S)).text_color(c(TEXT_2)).child(p.name.clone())),
            )
    });
    let day = list_panel().flex_row().items_center().py(px(10.)).children(coming).child(div().flex_1().min_w_0().child(track));
    Some(div().flex().flex_col().gap(px(12.)).child(section_head(root.tr("pv.today"), None)).child(day))
}

// ───────────────────────── macros ─────────────────────────

/// Why a run stopped, in words: a known reason's (macro.why.*), else as it came (a Fail step's own text).
pub(crate) fn why_text(root: &Root, reason: &str) -> String {
    let key = format!("macro.why.{reason}");
    if root.i18n.has(&key) { root.tr(&key) } else { reason.to_string() }
}

/// One account's run in words: "Main: running", "Farm 1: waiting its turn", "Farm 2: stopped (didn't see it)".
fn run_text(root: &Root, r: &MacroRunDto, name: &str) -> String {
    let (status, reason) = (r.status.as_str(), r.reason.as_deref().unwrap_or_default());
    let why = if reason.is_empty() { String::new() } else { why_text(root, reason) };
    if status == "waiting" && (reason.is_empty() || reason == "busy") {
        return root.i18n.tv("macro.line.turn", &[("a", name)]);
    }
    if status == "running" && reason == "recovering" {
        return root.i18n.tv("macro.line.recovering", &[("a", name)]);
    }
    let key = if !why.is_empty() && status != "running" && status != "done" { format!("macro.line.{status}Why") } else { format!("macro.line.{status}") };
    root.i18n.tv(&key, &[("a", name), ("why", &why)])
}

fn dur_text(root: &Root, secs: i64) -> String {
    if secs < 60 {
        return root.i18n.tv("macro.dur.s", &[("n", &secs.to_string())]);
    }
    let (h, m, r) = (secs / 3600, secs % 3600 / 60, secs % 60);
    let mut v = Vec::new();
    if h > 0 {
        v.push(root.i18n.tv("macro.dur.h", &[("n", &h.to_string())]));
    }
    if m > 0 {
        v.push(root.i18n.tv("macro.dur.min", &[("n", &m.to_string())]));
    }
    if r > 0 {
        v.push(root.i18n.tv("macro.dur.s", &[("n", &r.to_string())]));
    }
    v.join(" ")
}

/// When it runs and on whom, as one line of words: "Khi bạn bấm Chạy, Tài khoản đang chọn, Ctrl+Alt+2".
pub(crate) fn when_text(root: &Root, m: &MacroDoc) -> String {
    when_parts(root, m).join(", ")
}

/// When it runs and on whom, each a part of its own.
fn when_parts(root: &Root, m: &MacroDoc) -> Vec<String> {
    let kind = m.trigger.kind.as_str();
    let when = if kind == "interval" {
        let every = m.trigger.every_seconds.unwrap_or(60);
        root.i18n.tv("macro.trig.every", &[("d", &dur_text(root, every))])
    } else {
        root.tr(&format!("macro.when.{kind}"))
    };
    let targets = m.targets.as_str();
    let who = if targets == "accounts" {
        let n = m.account_ids.len();
        if n == 1 { root.tr("macro.tg.n1") } else { root.i18n.tv("macro.tg.n", &[("n", &n.to_string())]) }
    } else {
        root.tr(&format!("macro.tg.{targets}"))
    };
    let mut v = vec![when, who];
    if let Some(k) = m.hotkey {
        v.push(format!("Ctrl+Alt+{k}"));
    }
    v
}

/// Which section a macro is in: running now, running by itself (a join, a rejoin, a time), by hand.
fn macro_group(m: &MacroDoc, live_runs: bool) -> u8 {
    if live_runs {
        0
    } else if m.trigger.kind != "manual" {
        1
    } else {
        2
    }
}

fn macro_list(root: &Root, macros: &[MacroDoc], runs: &[MacroRunDto], narrow: bool, wide: bool, width: f32, cx: &mut Context<Root>) -> Div {
    let mut body = div().flex().flex_col().gap(px(SECTION_GAP)).px(px(SIDE)).pt(px(8.)).pb(px(32.));
    if let Some(rec) = &root.state.macro_recording {
        body = body.child(recording(root, rec, cx));
    }
    if macros.is_empty() {
        return body.child(macro_start(root, width, cx));
    }
    let by_id: HashMap<&str, &AccountDto> = root.accounts().iter().map(|a| (a.id.as_str(), a)).collect();
    let panels: HashSet<&str> = root.state.panels_shown.iter().map(String::as_str).collect();
    let can_run: HashSet<&str> = root.state.macro_can_run.iter().map(String::as_str).collect();
    // A row being dragged: the list in the order it has now.
    let mut order: Vec<&MacroDoc> = macros.iter().collect();
    if let Some(d) = root.auto.drag.as_ref().filter(|d| d.macros) {
        order.sort_by_key(|m| d.order.iter().position(|x| *x == m.id).unwrap_or(usize::MAX));
    }
    let ids: Vec<String> = macros.iter().map(|m| m.id.clone()).collect();
    let mine = |id: &str| -> Vec<&MacroRunDto> { runs.iter().filter(|r| r.macro_id == id).collect() };
    // In sections (running now, by itself, by hand) once there is more than one kind; a row moves within its own.
    let titles = ["au.grp.running", "au.grp.auto", "macro.trig.manual"];
    let groups: Vec<(u8, Vec<&MacroDoc>)> = (0..3u8)
        .map(|g| (g, order.iter().copied().filter(|m| macro_group(m, mine(&m.id).iter().any(|r| r.live())) == g).collect::<Vec<_>>()))
        .filter(|(_, l)| !l.is_empty())
        .collect();
    let single = groups.len() == 1;
    let mut k = 0;
    for (g, items) in groups {
        let n = items.len();
        let mut rows = Vec::new();
        for m in items {
            let id = m.id.as_str();
            rows.push(macro_row(root, m, k, g, &ids, &mine(id), &by_id, panels.contains(id), can_run.contains(id), narrow, wide, cx).into_any_element());
            k += 1;
        }
        body = body.child(list_section(if single { root.tr("macro.title") } else { root.tr(titles[g as usize]) }, n, rows));
    }
    body.on_mouse_up(MouseButton::Left, cx.listener(|r, _, _, cx| drag_end(r, cx))).on_mouse_up_out(MouseButton::Left, cx.listener(|r, _, _, cx| drag_end(r, cx)))
}

/// The recording under way: its countdown, then how many steps so far; F8 or Stop ends it.
fn recording(root: &Root, rec: &MacroRecordingDto, cx: &mut Context<Root>) -> impl IntoElement {
    let name = root.accounts().iter().find(|a| a.id == rec.account_id).map(crate::pages::accounts::label).unwrap_or_default();
    let left = rec.starts_at.map_or(0, |t| t.unix_secs() - crate::time::now_secs());
    let text = if left > 0 {
        root.i18n.tv("macro.rec.starting", &[("name", &name), ("n", &left.to_string())])
    } else {
        root.i18n.tv("macro.rec.on", &[("name", &name), ("n", &rec.steps.to_string())])
    };
    div()
        .min_h(px(56.))
        .px(px(16.))
        .py(px(10.))
        .rounded(px(R_L))
        .bg(tinted(PANEL, BAD, 0.08))
        .border_1()
        .border_color(ca(BAD, 0.28))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(div().size(px(10.)).flex_none().rounded_full().bg(c(BAD)))
        .child(div().flex_none().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(text))
        .child(div().flex_1().min_w_0().truncate().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("macro.rec.hint")))
        .child(Button::new("mc-rec-stop", root.tr("macro.rec.stop")).icon("stop").small().on_click(cx.listener(|r, _, _, cx| {
            r.ask_typed::<()>(Cmd::StopRecording, cx, |_, _| {})
        })))
}

#[allow(clippy::too_many_arguments)]
fn macro_row(
    root: &Root,
    m: &MacroDoc,
    i: usize,
    group: u8,
    ids: &[String],
    runs: &[&MacroRunDto],
    by_id: &HashMap<&str, &AccountDto>,
    shown: bool,
    can_run: bool,
    narrow: bool,
    wide: bool,
    cx: &mut Context<Root>,
) -> impl IntoElement {
    let id = m.id.clone();
    let auto = m.trigger.kind != "manual";
    let enabled = m.enabled;
    let live_runs = runs.iter().filter(|r| r.live()).count();
    let failed = runs.iter().any(|r| r.status == "failed");
    let targets = m.targets.as_str();
    let accs = m.account_ids.iter().filter(|x| by_id.contains_key(x.as_str())).count();
    let sel: Vec<String> = root.selected.iter().filter(|x| by_id.contains_key(x.as_str())).cloned().collect();
    // On the selected accounts with none selected, and none the app can tell is meant: asked, among those open.
    let which = targets == "selected" && sel.is_empty() && !can_run;
    let nobody = targets == "accounts" && accs == 0;

    // One line: each account's run with a dot in its colour, or (none) when it runs and on whom.
    let line = if runs.is_empty() {
        let mut parts: Vec<(String, Option<Hsla>)> = when_parts(root, m).into_iter().map(|x| (x, None)).collect();
        if auto && !enabled {
            parts.push((root.tr("macro.autoOff"), Some(c(WARN))));
        }
        if shown {
            parts.push((root.tr("macro.panelOn"), Some(c(OK))));
        }
        facts(parts)
    } else {
        let mut d = div().flex().items_center().gap(px(14.)).overflow_hidden().text_size(px(T_M));
        for r in runs {
            let name = by_id.get(r.account_id.as_str()).map(|a| crate::pages::accounts::label(a)).unwrap_or_else(|| "?".into());
            let col = match r.status.as_str() {
                "running" => OK,
                "paused" | "waiting" => WARN,
                "failed" => BAD,
                _ => DIM,
            };
            d = d.child(
                div()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(if r.status == "failed" { c(BAD) } else { c(TEXT_2) })
                    .child(div().flex_none().size(px(7.)).rounded_full().bg(c(col)))
                    .child(div().min_w_0().truncate().child(run_text(root, r, &name))),
            );
        }
        d
    };

    // Its block: a running one green, a stopped run's red dot on its corner.
    let tile = {
        div()
            .relative()
            .flex_none()
            .child(crate::pages::release_notes::tile(if auto { "repeat" } else { "keyboard" }, if live_runs > 0 { OK } else { TEXT_2 }, 40.))
            .when(failed, |d| {
                let tip: SharedString = root.tr("macro.fixTip").into();
                d.child(div().id(("mc-bad", i)).absolute().top(px(-3.)).right(px(-3.)).size(px(11.)).rounded_full().border_2().border_color(c(PANEL)).bg(c(BAD)).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
            })
    };
    // Where its run stopped, for the menu's Fix (MacrosView.tsx's editAt: the step, in its list).
    let stopped_at = runs.iter().find(|r| r.status == "failed").map(|r| {
        let step = r.last_step.or(r.step).and_then(|x| usize::try_from(x).ok());
        (step, r.section.clone().filter(|x| !x.is_empty()))
    });

    // Its panel beside the game, shown or not: an icon, green while the panel is up (its words are the tooltip's, and
    // the row's line says it too). With words it weighed as much as Run beside it.
    let panel = {
        let mid = id.clone();
        IconButton::new(("mc-panel", i), "screens")
            .size(H_M)
            .on(shown)
            .tip(root.tr(if shown { "macro.panelHide" } else { "macro.panelShow" }))
            .on_click(cx.listener(move |r, _, _, cx| {
                let id = mid.clone();
                r.ask_typed::<()>(if shown { Cmd::HidePanel { id } } else { Cmd::ShowPanel { id } }, cx, |_, _| {})
            }))
    };
    let run = if live_runs > 0 {
        let mid = id.clone();
        Button::new(("mc-stop", i), root.tr("macro.stop")).icon("stop").small().on_click(cx.listener(move |r, _, _, cx| {
            r.ask_typed::<()>(Cmd::StopMacros { account_id: String::new(), trial: false, id: mid.to_string() }, cx, |r, _| r.ok(r.tr("macro.stopped")))
        }))
    } else {
        let mid = id.clone();
        let on = (targets == "selected" && !sel.is_empty()).then(|| sel.clone());
        Button::new(("mc-run", i), root.tr("macro.run")).icon("play").small().on_click(cx.listener(move |r, _, _, cx| {
            if nobody {
                r.toast = Some((r.tr("macro.noAccounts"), "warn".into()));
                cx.notify();
            } else if which {
                run_where(r, &mid, cx);
            } else {
                r.run_macro(mid.clone(), on.clone(), cx)
            }
        }))
    };
    let run = div().relative().child(run).children(run_menu(root, &id, i, cx));

    let count = ids.len();
    let held = root.auto.drag.as_ref().is_some_and(|d| d.macros && d.id == id);
    let handle = (count > 1).then(|| {
        let (mid, all) = (id.clone(), ids.to_vec());
        grip(root, "mc-grip", i, held, cx, move |r| r.auto.drag = Some(Drag { macros: true, group, id: mid.clone(), order: all.clone() }))
    });
    let steps = m.steps.len() as i64;
    // (As wide as the longer of Run and Stop in this language, so the icons before it stay in one column.)
    let run_w = ["macro.run", "macro.stop"].iter().map(|w| text_w(cx, &root.tr(w), T_M, true)).fold(0., f32::max).max(36.) + 50.;
    // (Shorter where the window is narrower and its runs are told: each account's state needs the room more.)
    let track_w = if wide { 380. } else if runs.is_empty() { 270. } else { 180. };

    follow_drag(row_shell(("mc-row", i)), id.clone(), group, cx)
        .pl(px(if handle.is_some() { 4. } else { 12. }))
        .when(held, |d| d.opacity(0.6))
        .children(handle)
        .child(tile)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(10.))
                        .min_w_0()
                        .child(div().flex_shrink(1.).min_w_0().truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(m.name.clone()))
                        .child(div().flex_none().text_size(px(T_M)).text_color(c(MUTED)).font_features(tnum()).child(root.i18n.tn("au.stepsN", steps, &[]))),
                )
                .child(line),
        )
        .when(!narrow, |d| d.child(div().flex_none().w(px(track_w)).flex().justify_start().overflow_hidden().child(shape(root, m, i, track_w, cx, runs.iter().find(|r| r.status == "running").and_then(|r| r.step).and_then(|x| usize::try_from(x).ok())))))
        .child(div().flex_none().child(panel))
        .child(div().flex_none().w(px(run_w)).flex().justify_end().child(run))
        // (Its place in the whole list, not in its section: Up and Down move it there.)
        .child(more_menu(root, m, ids.iter().position(|x| *x == id).unwrap_or(i), count, stopped_at, cx))
}

type MenuAct = Box<dyn Fn(&mut Root, &mut Window, &mut Context<Root>)>;

/// The accounts with a Roblox window open here, as Run's menu lists them.
fn open_here(root: &Root) -> Vec<(String, String)> {
    root.accounts().iter().filter(|a| crate::pages::accounts::is_local(a)).map(|a| (a.id.clone(), crate::pages::accounts::label(a))).collect()
}

/// Run pressed with no account selected: which of the open windows it is for is asked under the button; none open is said.
fn run_where(r: &mut Root, id: &str, cx: &mut Context<Root>) {
    let key = format!("run:{id}");
    let just = r.auto.menu_closed.take().is_some_and(|(k, at)| k == key && at.elapsed().as_millis() < 300);
    if open_here(r).is_empty() {
        r.toast = Some((r.tr("macro.queuedNone"), "warn".into()));
    } else {
        r.auto.menu = (!just && r.auto.menu.as_deref() != Some(key.as_str())).then_some(key);
    }
    cx.notify();
}

fn run_menu(root: &Root, id: &str, i: usize, cx: &mut Context<Root>) -> Option<Div> {
    let key = format!("run:{id}");
    if root.auto.menu.as_deref() != Some(key.as_str()) {
        return None;
    }
    let open = open_here(root);
    let go = |ids: Vec<String>| -> MenuAct {
        let id = id.to_string();
        Box::new(move |r, _, cx| r.run_macro(id.clone(), Some(ids.clone()), cx))
    };
    let mut items: Vec<Option<(&'static str, String, bool, bool, MenuAct)>> = Vec::new();
    if open.len() > 1 {
        items.push(Some(("users", root.i18n.tn("macro.runAll", open.len() as i64, &[]), false, false, go(open.iter().map(|(id, _)| id.clone()).collect()))));
        items.push(None);
    }
    items.extend(open.into_iter().map(|(id, name)| Some(("user", name, false, false, go(vec![id])))));
    let list = menu_list(key.clone(), "mc-run-menu", i, items, cx).max_h(px(320.)).overflow_y_scroll();
    Some(popup(PopAt::BelowRight(36.), SharedString::from(format!("mc-pop-{key}")), true, list))
}

/// A macro's "…": Fix (its last run stopped: the editor at that step), Edit, Duplicate, Export, pause or resume (one
/// that runs by itself), its place, Delete (MacrosView.tsx's row menu). A second click on the button, or a click
/// outside, closes it.
fn more_menu(root: &Root, m: &MacroDoc, i: usize, count: usize, stopped_at: Option<(Option<usize>, Option<String>)>, cx: &mut Context<Root>) -> Div {
    let id = m.id.clone();
    let open = root.auto.menu.as_deref() == Some(id.as_str());
    let auto = m.trigger.kind != "manual";
    let enabled = m.enabled;
    let button = {
        let mid = id.clone();
        IconButton::new(("mc-more", i), "more").size(H_M).selected(open).tip(root.tr("macro.moreActs")).on_click(cx.listener(move |r, _, _, cx| {
            let just = r.auto.menu_closed.as_ref().is_some_and(|(k, at)| *k == mid && at.elapsed().as_millis() < 300);
            r.auto.menu_closed = None;
            r.auto.menu = if just || r.auto.menu.as_deref() == Some(mid.as_str()) { None } else { Some(mid.clone()) };
            cx.notify();
        }))
    };
    let wrap = div().relative().flex_none().child(button);
    if !open {
        return wrap;
    }
    // (None: a hairline between groups.)
    let mut items: Vec<Option<(&'static str, String, bool, bool, MenuAct)>> = Vec::new();
    if let Some((step, sec)) = stopped_at {
        let whole = m.clone();
        items.push(Some(("wrench", root.tr("macro.fix"), false, false, Box::new(move |r, window, cx| crate::pages::macro_form::open_at(r, whole.clone(), step, sec.clone(), window, cx)))));
    }
    {
        let whole = m.clone();
        items.push(Some(("edit", root.tr("macro.edit"), false, false, Box::new(move |r, window, cx| crate::pages::macro_form::open(r, Some(whole.clone()), window, cx)))));
    }
    {
        let mid = id.clone();
        items.push(Some(("copy", root.tr("macro.duplicate"), false, false, Box::new(move |r, _, cx| r.ask_typed::<()>(Cmd::DuplicateMacro { id: mid.to_string() }, cx, |r, _| r.ok(r.tr("macro.duplicated")))))));
    }
    {
        let mid = id.clone();
        items.push(Some((
            "download",
            root.tr("macro.export"),
            false,
            false,
            Box::new(move |r, _, cx| {
                r.ask_typed::<Option<bk_base::reply::MacroExport>>(Cmd::ExportMacro { id: mid.to_string() }, cx, |r, v| {
                    if v.is_some() {
                        r.ok(r.tr("macro.exported"));
                    }
                })
            }),
        )));
    }
    if auto {
        let mut changed = m.clone();
        changed.enabled = !enabled;
        items.push(Some((
            if enabled { "pause" } else { "play" },
            root.tr(if enabled { "macro.autoPause" } else { "macro.autoResume" }),
            false,
            false,
            Box::new(move |r, _, cx| r.ask_typed::<()>(Cmd::SaveMacro { draft: changed.clone().into() }, cx, |_, _| {})),
        )));
    }
    if count > 1 {
        items.push(None);
        for (dir, mark, key) in [(-1_i32, "chevronUp", "lo.up"), (1, "chevronDown", "lo.down")] {
            let mid = id.clone();
            let to = i as i32 + dir;
            let off = to < 0 || to as usize >= count;
            items.push(Some((mark, root.tr(key), off, false, Box::new(move |r, _, cx| r.ask_typed::<()>(Cmd::MoveMacro { to: to as i64, id: mid.to_string() }, cx, |_, _| {})))));
        }
    }
    items.push(None);
    {
        let mid = id.clone();
        let (title, text) = (root.tr("macro.deleteTitle"), root.i18n.tv("macro.deleteQ", &[("name", &m.name)]));
        items.push(Some((
            "trash",
            root.tr("macro.delete"),
            false,
            true,
            Box::new(move |r, window, cx| {
                let mid = mid.clone();
                let yes = r.tr("ps.delete");
                r.confirm(title.clone(), text.clone(), yes, true, None, window, cx, move |r, cx| r.ask_typed::<()>(Cmd::DeleteMacro { id: mid.to_string() }, cx, |r, _| r.ok(r.tr("macro.deleted"))));
            }),
        )));
    }
    wrap.child(popup(PopAt::BelowRight(36.), SharedString::from(format!("mc-pop-{id}")), open, menu_list(id.clone(), "mc-menu", i, items, cx)))
}

/// A macro at a glance, as a track: its steps in order on one line, a key's own label, the others their mark, joined by
/// a thread; a wait is no chip of its own but the thread's length between them (longer for a longer wait, its seconds
/// on it), so the macro's rhythm shows: a burst of keys, then a long pause. A block's end a short blue bar. The step a
/// run is on is ringed green.
/// Each mark says what it is under the mouse ("Press a key: W", "Wait: 2s").
fn shape(root: &Root, m: &MacroDoc, row_i: usize, max_w: f32, cx: &App, at: Option<usize>) -> Div {
    let steps = m.steps.as_slice();
    // A value set by one of the macro's choices ("$o2") shows the choice's value.
    let num = |v: Option<&Val>| -> Option<f64> {
        match v? {
            Val::Text(t) => m.option(t.strip_prefix('$')?)?.value.as_ref()?.num(),
            Val::Num(n) => Some(*n),
        }
    };
    let key = |k: Option<&String>| -> Option<String> {
        let k = k?;
        match k.strip_prefix('$') {
            Some(name) => m.option(name)?.value.as_ref()?.text().map(str::to_string),
            None => Some(k.clone()),
        }
    };
    let thread = |w: f32| div().flex_none().w(px(w)).h(px(26.)).flex().items_center().child(div().w_full().h(px(1.)).bg(ca(TEXT, 0.22)));
    let mut row = div().flex_none().max_w(px(max_w)).flex().items_center().overflow_hidden();
    // Whether the last thing put down was a mark (the next mark is joined to it by a short thread).
    let mut after_mark = false;
    // How far along the line is, and how many steps are on it: one that would run past the end (or into the "+12" that
    // stands for the rest) is not begun, so no mark is ever cut in half beside the row's buttons.
    let (mut used, mut drawn) = (0., 0);
    let mut fits = |w: f32, k: usize| {
        let room = if k + 1 < steps.len() { max_w - 44. } else { max_w };
        used += w;
        if used <= room {
            drawn = k + 1;
        }
        used <= room
    };
    for (k, st) in steps.iter().take(SHAPE_MAX).enumerate() {
        let kind = st.kind.as_str();
        let chip_id = SharedString::from(format!("mc-sh-{row_i}-{k}"));
        let what = root.tr(&format!("macro.kind.{kind}"));
        if kind == "wait" {
            let ms = num(st.ms.as_ref()).unwrap_or(0.);
            let secs = format!("{}s", (ms / 100.).round() / 10.);
            // 0.5 s a short thread, each doubling a little longer (a 30 s wait doesn't take the whole line).
            let w = (18. + 9. * (1. + ms as f32 / 500.).log2()).clamp(18., 64.);
            if !fits(w, k) {
                break;
            }
            let tip: SharedString = format!("{}: {secs}", what.trim_end_matches('…')).into();
            row = row.child(
                div()
                    .id(chip_id)
                    .flex_none()
                    .w(px(w))
                    .h(px(26.))
                    .relative()
                    .child(thread(w))
                    .child(
                        div()
                            .absolute()
                            .top(px(-3.))
                            .left_0()
                            .right_0()
                            .flex()
                            .justify_center()
                            .text_size(px(T_XS))
                            .font_features(tnum())
                            .text_color(c(MUTED))
                            .child(secs),
                    )
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()),
            );
            after_mark = false;
            continue;
        }
        let joined = if after_mark { 8. } else { 0. };
        if kind == "endIf" || kind == "endLoop" {
            if !fits(joined + 5., k) {
                break;
            }
            if after_mark {
                row = row.child(thread(8.));
            }
            after_mark = true;
            let tip: SharedString = what.into();
            row = row.child(
                div()
                    .id(chip_id)
                    .px(px(1.))
                    .h(px(26.))
                    .flex()
                    .items_center()
                    .child(div().w(px(3.)).h(px(16.)).rounded(px(2.)).bg(ca(ONLINE, 0.6)))
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()),
            );
            continue;
        }
        let label = match kind {
            "key" | "down" | "up" => key(st.key.as_ref()).map(|k| key_name(root, &k)),
            "loop" => Some(match st.times.as_ref().and_then(Val::num) {
                Some(n) if n > 0. => format!("×{n}"),
                _ => "∞".into(),
            }),
            _ => None,
        };
        let words = label.as_deref().map_or(0., |l| text_w(cx, l, T_S, true));
        let mark = if label.is_none() || kind == "loop" { 13. + if label.is_some() { 3. } else { 0. } } else { 0. };
        if !fits(joined + (words + mark + 12.).max(24.), k) {
            break;
        }
        if after_mark {
            row = row.child(thread(8.));
        }
        after_mark = true;
        let opens = matches!(kind, "if" | "loop" | "loopUntil");
        let now = at == Some(k);
        let tip: SharedString = match &label {
            Some(l) => format!("{}: {l}", what.trim_end_matches('…')),
            None => what,
        }
        .into();
        let tone = if now {
            c(OK)
        } else if opens {
            c(ONLINE)
        } else {
            c(TEXT_2)
        };
        row = row.child(
            div()
                .id(chip_id)
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                .h(px(24.))
                .min_w(px(24.))
                .px(px(5.))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .gap(px(3.))
                .rounded(px(R_XS))
                .bg(ca(WHITE, 0.06))
                .when(now, |d| d.border_1().border_color(c(OK)))
                .text_size(px(T_S))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tone)
                .when(label.is_none() || kind == "loop", |d| d.child(icon(step_icon(kind), 13., tone)))
                .when_some(label, |d, l| d.child(l)),
        );
    }
    if steps.len() > drawn {
        row = row.child(thread(8.)).child(div().flex_none().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(format!("+{}", steps.len() - drawn)));
    }
    row
}

fn key_name(root: &Root, k: &str) -> String {
    if matches!(k, "LButton" | "RButton" | "MButton") {
        return root.tr(&format!("macro.mk.{k}"));
    }
    k.to_string()
}

