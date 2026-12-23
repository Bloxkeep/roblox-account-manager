// Clean RAM's panel and its buttons: the part that draws. The clean itself (the administrator copies, the task, the areas)
// is bk-base's clean_ram.rs, named here as it always was.
pub use bk_base::clean_ram::*;

use bk_base::cmd::{Cmd, SettingsPatch};
use std::{ffi::c_void, sync::atomic::Ordering::Relaxed};

use windows_sys::Win32::System::{
    LibraryLoader::{GetModuleHandleW, GetProcAddress},
    SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
};

/// The Clean RAM button's press: Windows asks the first time (`clean`), then a toast says how much RAM it freed.
pub fn press(r: &Root, cx: &mut Context<Root>) {
    if RUNNING.swap(true, Relaxed) {
        return;
    }
    cx.notify();
    let areas = areas(&r.state);
    let got = crate::threads::call(move || clean(areas));
    cx.spawn(async move |this, cx| {
        let got = got.await.ok().and_then(|g| g.ok());
        RUNNING.store(false, Relaxed);
        let _ = this.update(cx, |r, cx| {
            match got {
                // With the panel open it shows there (the figure, the bar's old place); else a toast.
                Some(Cleaned::Freed(bytes)) if PANEL.with(std::cell::Cell::get) => FREED.with(|f| f.set(Some(bytes))),
                Some(Cleaned::Freed(bytes)) => {
                    let mb = (bytes / (1 << 20)) as f64;
                    let text = r.i18n.tv("ram.cleaned", &[("n", &crate::lang::cur().mb(mb))]);
                    r.ok(text);
                }
                Some(Cleaned::Refused) => {}
                Some(Cleaned::Failed(why)) => {
                    eprintln!("Clean RAM failed: {why}");
                    r.say(r.tr("ram.cleanFailed"), "bad");
                }
                _ => r.say(r.tr("ram.cleanFailed"), "bad"),
            }
            cx.notify();
        });
    })
    .detach();
}

/// Auto clean picked in Settings: above `at` % or every `every` minutes (one of them; both 0: off). On: the task is
/// added first when it isn't there (Windows asks) and the choice is kept only once it is. Off: kept at once; the task
/// stays, for the button.
pub fn choose_auto(r: &mut Root, cx: &mut Context<Root>, at: i64, every: i64) {
    let keep = move |r: &mut Root, cx: &mut Context<Root>| {
        r.ask_typed::<()>(Cmd::SetSettings(SettingsPatch { auto_clean_at: Some((at) as i64), auto_clean_every: Some((every) as i64), ..Default::default() }), cx, |_, _| {});
    };
    if at <= 0 && every <= 0 {
        keep(r, cx);
        return;
    }
    let got = crate::threads::call(|| if task_there() { Ok(0) } else { elevated(SETUP_ARG) });
    cx.spawn(async move |this, cx| {
        let got = got.await.ok().and_then(|g| g.ok());
        let _ = this.update(cx, |r, cx| {
            match got {
                Some(Ok(0)) => keep(r, cx),
                Some(Err(Cleaned::Refused)) => r.say(r.tr("ram.autoNoAdmin"), "bad"),
                other => {
                    match other {
                        Some(Err(Cleaned::Failed(why))) => eprintln!("Auto clean RAM couldn't be turned on: {why}"),
                        Some(Ok(code)) => eprintln!("Auto clean RAM couldn't be turned on: setup answered {code}"),
                        _ => {}
                    }
                    r.say(r.tr("ram.autoFailed"), "bad");
                }
            }
            cx.notify();
        });
    })
    .detach();
}

// ───────────────────────── the panel ─────────────────────────
// Mem Reduct's window in Bloxkeep's clothes: its three memories (physical, virtual, the system cache), each with how
// full it is, what is in use, free and in all; the clean button at the bottom, auto clean and the areas under the
// figures. RAM leads: it is what a clean is for, so it gets the big figure; the other two sit under it, smaller.

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogEntrance;
use gpui_kit::{prelude::*, *};

use crate::{kit::*, shell::Root, theme::*};

thread_local! {
    /// The panel is open (its figures are read again every second while it is).
    static PANEL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The opening whose once-a-second loop runs.
    static TICK: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The last clean from the panel: the bytes it freed.
    static FREED: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    /// The areas are shown (folded to a count, as Mem Reduct keeps them on a page of their own).
    static AREAS_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// One memory's figures, in bytes.
#[derive(Clone, Copy)]
struct Meter {
    used: u64,
    total: u64,
}

impl Meter {
    fn part(self) -> f32 {
        if self.total == 0 { 0. } else { (self.used as f64 / self.total as f64) as f32 }
    }
}

type NtQuerySystemInformation = unsafe extern "system" fn(i32, *mut c_void, u32, *mut u32) -> i32;
const SYSTEM_FILE_CACHE_INFORMATION: i32 = 21;

/// Physical memory, virtual memory (what is committed against RAM and the page file together) and the system cache
/// (its size now against the largest it has been), as Mem Reduct reads them.
fn meters() -> (Meter, Meter, Option<Meter>) {
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return (Meter { used: 0, total: 0 }, Meter { used: 0, total: 0 }, None);
    }
    let physical = Meter { used: m.ullTotalPhys.saturating_sub(m.ullAvailPhys), total: m.ullTotalPhys };
    let virt = Meter { used: m.ullTotalPageFile.saturating_sub(m.ullAvailPageFile), total: m.ullTotalPageFile };
    let cache = (|| {
        let ntdll = wide("ntdll.dll");
        unsafe {
            let module = GetModuleHandleW(ntdll.as_ptr());
            if module.is_null() {
                return None;
            }
            let f = GetProcAddress(module, c"NtQuerySystemInformation".as_ptr().cast())?;
            let query = std::mem::transmute::<unsafe extern "system" fn() -> isize, NtQuerySystemInformation>(f);
            let mut info: FileCacheInfo = std::mem::zeroed();
            let mut got = 0u32;
            if query(SYSTEM_FILE_CACHE_INFORMATION, (&raw mut info).cast(), size_of::<FileCacheInfo>() as u32, &mut got) < 0 || info.peak_size == 0 {
                return None;
            }
            Some(Meter { used: info.current_size as u64, total: info.peak_size as u64 })
        }
    })();
    (physical, virt, cache)
}

fn size(bytes: u64) -> String {
    crate::lang::cur().mb(bytes as f64 / (1u64 << 20) as f64)
}

fn percent(part: f32) -> String {
    format!("{}%", (part * 100.).round() as i64)
}

/// Opens the panel (Settings' Clean RAM, the RAM pill).
pub fn open(_r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    // Open already: nothing. (The mark alone isn't trusted: a way of closing that missed it would keep it shut for good.)
    if PANEL.with(std::cell::Cell::get) && window.has_active_dialog(cx) {
        return;
    }
    PANEL.with(|p| p.set(true));
    FREED.with(|f| f.set(None));
    // The figures again every second while it is open; one loop at a time (each opening starts its own, the one before
    // ends).
    let mine = TICK.with(|t| {
        t.set(t.get().wrapping_add(1));
        t.get()
    });
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
            if !PANEL.with(std::cell::Cell::get) || TICK.with(std::cell::Cell::get) != mine || this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        }
    })
    .detach();
    let this = cx.weak_entity();
    window.open_dialog(cx, move |dialog, _window, cx| {
        let Some(root) = this.upgrade() else { return dialog };
        let r = root.read(cx);
        let title = r.tr("ram.clean");
        let close = r.tr("common.close");
        let body = body(r, &this, crate::pages::easy_setup::each_mb(r, cx), r.windows_room(cx), (r.metrics(cx).total_mb.max(0) as u64) << 20);
        // (Closed by its ×, the dialog's on_close isn't called: close_dialog skips it, so both say it is closed.)
        framed(dialog, title, close, |_, w, cx| {
            PANEL.with(|p| p.set(false));
            w.close_dialog(cx);
        })
            .w(px(540.))
            .centered()
            .entrance(DialogEntrance::FadeSlide)
            .on_close(|_, _, _| PANEL.with(|p| p.set(false)))
            .child(dialog_body(body).no_foot())
    });
}

/// BLOXKEEP_SHOT_ASK=ram: the panel (=BLOXKEEP_SHOT_RAM_AREAS: its areas open; BLOXKEEP_SHOT_RAM_FREED=MB: as after a
/// clean that freed that much).
#[cfg(feature = "shot")]
pub fn shot_open(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if std::env::var("BLOXKEEP_SHOT_RAM_AREAS").is_ok() {
        AREAS_OPEN.with(|o| o.set(true));
    }
    open(r, window, cx);
    if let Ok(mb) = std::env::var("BLOXKEEP_SHOT_RAM_FREED").map(|v| v.parse::<u64>().unwrap_or(0)) {
        FREED.with(|f| f.set(Some(mb << 20)));
    }
}

/// The figures, auto clean and the areas.
fn body(r: &Root, this: &WeakEntity<Root>, each_mb: f64, room: Option<String>, roblox: u64) -> Div {
    let (ram, virt, cache) = meters();
    let freed = FREED.with(std::cell::Cell::get);
    let busy = running();
    let at = r.state.settings.as_ref().map_or(0, |x| x.auto_clean_at as i64);
    let part = ram.part();
    let tone = if part as f64 * 100. >= LOAD_FULL { c(BAD) } else if part as f64 * 100. >= LOAD_BUSY { c(WARN) } else { c(TEXT) };

    // RAM as a ring in pieces: Roblox's windows, everything else, and what is free, which a clean makes grow. Where
    // auto clean starts is a mark across it.
    let of_roblox = if ram.used > 0 { (roblox as f64 / ram.used as f64).min(1.) as f32 } else { 0. };
    let gauge = div()
        .relative()
        .flex_none()
        .size(px(RING))
        .child(div().absolute().inset_0().with_spring("ram-ring", SpringAnimation::new(crate::kit::EASE).to(part), move |d, v| {
            let v = v.clamp(0., 1.);
            d.child(pieces([(v * of_roblox, c(ROBLOX_TONE)), (v * (1. - of_roblox), c(OTHER_TONE)), (1. - v, c(FREE_TONE))], at as f32 / 100.))
        }))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(div().text_size(px(T_TITLE)).line_height(px(34.)).font_weight(FontWeight::BOLD).text_color(tone).font_features(tnum()).child(percent(part)))
                .child(div().text_size(px(T_S)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(r.tr("ram.used"))),
        );
    let me = this.clone();
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_start()
        .child(div().text_size(px(T_M)).line_height(px(18.)).text_color(c(TEXT_2)).child(r.tr("ram.free")))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().text_size(px(T_STAGE)).line_height(px(36.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).font_features(tnum()).child(size(ram.total.saturating_sub(ram.used))))
                .when_some(freed, |d, bytes| {
                    d.child(
                        div()
                            .px(px(9.))
                            .h(px(24.))
                            .flex()
                            .items_center()
                            .rounded_full()
                            .bg(ca(OK, 0.15))
                            .text_size(px(T_M))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(OK))
                            .font_features(tnum())
                            .child(format!("+{}", size(bytes))),
                    )
                }),
        )
        .child(div().text_size(px(T_M)).line_height(px(20.)).text_color(c(MUTED)).font_features(tnum()).child(format!("{} {} / {}", r.tr("ram.physical"), size(ram.used), size(ram.total))))
        .children(room.map(|t| div().text_size(px(T_M)).line_height(px(20.)).text_color(c(MUTED)).child(t)))
        .child(div().mt(px(12.)).child(Button::new("ram-clean", r.tr(if busy { "ram.cleaning" } else { "ram.cleanNow" })).icon("shield").primary().disabled(busy).on_click(move |_, _, cx| {
            let _ = me.update(cx, |r, cx| press(r, cx));
        })));
    let hero = div().py(px(6.)).flex().items_center().gap(px(26.)).child(gauge).child(words);

    // The ring's pieces, told: a name, its colour as a bar of its share, and how much it is.
    let share = |name: String, bytes: u64, tone: u32| {
        let part = if ram.total > 0 { (bytes as f64 / ram.total as f64).min(1.) as f32 } else { 0. };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(7.))
            .child(div().truncate().text_size(px(T_M)).line_height(px(16.)).text_color(c(TEXT_2)).child(name))
            .child(div().h(px(5.)).w_full().rounded_full().bg(ca(TEXT, 0.09)).child(div().h_full().rounded_full().w(relative(part)).when(part > 0., |d| d.min_w(px(5.))).bg(c(tone))))
            .child(div().text_size(px(T_L)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).font_features(tnum()).child(size(bytes)))
    };
    let roblox = roblox.min(ram.used);
    let told = card()
        .flex()
        .gap(px(18.))
        .child(share("Roblox".into(), roblox, ROBLOX_TONE))
        .child(share(r.tr("ram.others"), ram.used - roblox, OTHER_TONE))
        .child(share(r.tr("ram.free"), ram.total.saturating_sub(ram.used), FREE_TONE));

    // Virtual memory and the system cache, side by side.
    let small = |id: &'static str, name: String, m: Meter| {
        card()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(name))
                    .child(div().flex_none().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).font_features(tnum()).child(percent(m.part()))),
            )
            .child(bar(id, m.part(), None).w_full().bg(ca(TEXT, 0.09)))
            .child(div().text_size(px(T_S)).line_height(px(16.)).text_color(c(MUTED)).font_features(tnum()).child(format!("{} / {}", size(m.used), size(m.total))))
    };
    let others = div().flex().gap(px(10.)).child(small("ram-v", r.tr("ram.virtual"), virt)).children(cache.map(|m| small("ram-c", r.tr("ram.cache"), m)));

    div()
        .flex()
        .flex_col()
        .pb(px(4.))
        .gap(px(10.))
        .child(hero.mb(px(8.)))
        .child(told)
        .child(others)
        .child(auto_part(r, this, ram.total as f64 / (1u64 << 20) as f64, each_mb))
        .child(areas_part(r, this))
}

const RING: f32 = 148.;
const RING_W: f32 = 13.;
/// The ring's pieces and their columns under it.
const ROBLOX_TONE: u32 = crate::shell::capsule::TONES[1];
const OTHER_TONE: u32 = ONLINE;
const FREE_TONE: u32 = OK;

/// A ring of round-ended pieces with gaps between, clockwise from the top, each its share of the whole (one of nothing
/// left out, a small one still a full dot), and a mark across it at `at` (0: none).
fn pieces(of: [(f32, Hsla); 3], at: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let r = (RING - RING_W) / 2. - 3.;
            let (x, y) = (f32::from(b.origin.x) + RING / 2., f32::from(b.origin.y) + RING / 2.);
            let spot = |t: f32, r: f32| {
                let a = t * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                point(px(x + r * a.cos()), px(y + r * a.sin()))
            };
            let round = |w: f32| PathStyle::Stroke(StrokeOptions { line_width: w, line_cap: LineCap::Round, ..Default::default() });
            // (A piece's round end and half the gap, as a share of the turn.)
            let end = (RING_W / 2. + 2.) / (r * std::f32::consts::TAU);
            let least = 2. * end + 0.002;
            let shown = of.iter().filter(|(s, _)| *s > 0.002);
            let few = shown.clone().filter(|(s, _)| *s < least).count() as f32;
            let rest: f32 = shown.clone().filter(|(s, _)| *s >= least).map(|(s, _)| s).sum();
            let mut from = 0.;
            for (share, col) in shown {
                let share = if *share < least { least } else { share * (1. - few * least) / rest };
                let (a, z) = (from + end, from + share - end);
                from += share;
                let mut line = PathBuilder::stroke(px(RING_W)).with_style(round(RING_W));
                line.move_to(spot(a, r));
                // (In halves: an arc of over half a turn draws wrong.)
                for to in [(a + z) / 2., z] {
                    line.arc_to(point(px(r), px(r)), px(0.), false, true, spot(to, r));
                }
                if let Ok(line) = line.build() {
                    window.paint_path(line, *col);
                }
            }
            if at > 0. {
                let mut line = PathBuilder::stroke(px(3.)).with_style(round(3.));
                line.move_to(spot(at, r - RING_W / 2. - 2.));
                line.line_to(spot(at, r + RING_W / 2. + 2.));
                if let Ok(line) = line.build() {
                    window.paint_path(line, c(TEXT));
                }
            }
        },
    )
    .absolute()
    .inset_0()
}

/// A card of the panel's.
fn card() -> Div {
    div().p(px(14.)).rounded(px(R_L)).bg(crate::pages::release_notes::on_dialog())
}

/// A row of choices as wide as its card, each as wide as the next.
fn choices(id: &'static str, now: i64, items: Vec<(i64, String)>, pick: impl Fn(i64, &mut App) + 'static) -> Div {
    let pick = std::rc::Rc::new(pick);
    div()
        .relative()
        .w_full()
        .h(px(H_M))
        .p(px(2.))
        .flex()
        .gap(px(2.))
        .rounded(px(R_S))
        .bg(c(INSET))
        .child(flow_from(id))
        .children(items.into_iter().map(|(n, label)| {
            let (on, pick) = (n == now, pick.clone());
            segment((id, n as usize), on).flex_1().min_w_0().h_full().justify_center().whitespace_nowrap().text_size(px(T_S)).child(label).when(!on, |d| d.on_click(move |_, _, cx| pick(n, cx)))
        }))
        .child(flow_to())
}

/// Auto clean, as Mem Reduct has it: above a RAM level, every so many minutes, or both. Turning one on asks Windows
/// once, unless a clean already did (choose_auto).
fn auto_part(r: &Root, this: &WeakEntity<Root>, total_mb: f64, each_mb: f64) -> Div {
    let at = r.state.settings.as_ref().map(|x| &x.auto_clean_at).map(|v| *v as i64).unwrap_or(0);
    let every = r.state.settings.as_ref().map(|x| &x.auto_clean_every).map(|v| *v as i64).unwrap_or(0);
    let areas = areas(&r.state);
    let off = r.tr("ram.autoOff");
    let mut levels = vec![(0, off.clone())];
    levels.extend([80, 85, 90, 95].map(|n| (n, format!("{n}%"))));
    let me = this.clone();
    let ats = choices("ram-at", at, levels, move |v, cx| {
        let _ = me.update(cx, |r, cx| choose_auto(r, cx, v, every));
    });
    let mut times = vec![(0, off)];
    times.extend([5, 10, 15, 30].map(|n| (n, r.i18n.tv("ram.min", &[("n", &n.to_string())]))));
    times.push((60, r.tr("ram.hour")));
    let me = this.clone();
    let everys = choices("ram-every", every, times, move |v, cx| {
        let _ = me.update(cx, |r, cx| choose_auto(r, cx, at, v));
    });
    let line = |label: String, ctl: Div| div().flex().flex_col().gap(px(6.)).child(div().text_size(px(T_S)).line_height(px(16.)).text_color(c(TEXT_2)).child(label)).child(ctl);
    // The recommended setting in one press, worked out for this PC (best_at): no timer, Mem Reduct's default areas
    // (the standby cache, Windows' copy of what was read lately, kept). Its tip says why, in this PC's own figures.
    let best_at = best_at(total_mb, each_mb);
    let best = at == best_at && every == 0 && areas == DEFAULT_AREAS;
    let mb = |v: f64| crate::lang::cur().mb(v);
    let best_tip = r.i18n.tv(
        "ram.useBestTip",
        &[("n", &best_at.to_string()), ("left", &mb(total_mb * (100 - best_at) as f64 / 100.)), ("each", &mb(each_mb))],
    );
    let me = this.clone();
    let head = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .h(px(H_S))
        .child(crate::pages::release_notes::tile("clock", WARN, 28.))
        .child(div().flex_1().min_w_0().truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(r.tr("ram.auto")))
        .when(!best, |d| {
            d.child(Button::new("ram-best", r.tr("ram.useBest")).small().quiet().tip(best_tip).on_click(move |_, _, cx| {
                let _ = me.update(cx, |r, cx| {
                    r.ask_typed::<()>(Cmd::SetSettings(SettingsPatch { clean_areas: Some((DEFAULT_AREAS) as u64), ..Default::default() }), cx, |_, _| {});
                    choose_auto(r, cx, best_at, 0);
                });
            }))
        });
    card()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(head)
        .child(line(r.tr("ram.whenAbove"), ats))
        .child(line(r.tr("ram.onTimer"), everys))
        .child(div().text_size(px(T_S)).line_height(px(17.)).text_color(c(MUTED)).child(r.tr("ram.autoDesc")))
}

/// The areas, Mem Reduct's list: folded to a count; open, a tick each in two columns (the last one can't be
/// unticked).
fn areas_part(r: &Root, this: &WeakEntity<Root>) -> Div {
    let areas = areas(&r.state);
    let list = [
        (WORKING_SETS, "ram.area.workingSets"),
        (FILE_CACHE, "ram.area.fileCache"),
        (STANDBY_LOW, "ram.area.standbyLow"),
        (VOLUMES, "ram.area.volumes"),
        (REGISTRY, "ram.area.registry"),
        (COMBINE, "ram.area.combine"),
        (STANDBY_ALL, "ram.area.standbyAll"),
        (MODIFIED_LIST, "ram.area.modified"),
    ];
    let open = AREAS_OPEN.with(std::cell::Cell::get);
    let count = list.iter().filter(|(bit, _)| areas & bit != 0).count();
    let toggle = div()
        .id("ram-areas")
        .h(px(H_S))
        .flex()
        .items_center()
        .gap(px(10.))
        .cursor_pointer()
        .child(crate::pages::release_notes::tile("layers", ONLINE, 28.))
        .child(div().flex_1().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(r.tr("ram.areas")))
        .child(div().text_size(px(T_M)).text_color(c(MUTED)).font_features(tnum()).child(r.i18n.tv("ram.areasCount", &[("n", &count.to_string())])))
        .child(icon(if open { "chevronUp" } else { "chevronDown" }, 14., c(MUTED)))
        .on_click(|_, w, _| {
            AREAS_OPEN.with(|o| o.set(!o.get()));
            w.refresh();
        });
    let mut part = card().flex().flex_col().gap(px(12.)).child(toggle);
    if open {
        let mut grid = div().w_full().grid().grid_cols(2).gap_x(px(16.)).gap_y(px(10.));
        for (bit, key) in list {
            let me = this.clone();
            grid = grid.child(Check::new(("ram-area", bit as usize), areas & bit != 0).label(r.tr(key)).on_toggle(move |now, w, cx| {
                let next = if *now { areas | bit } else { areas & !bit };
                if next != 0 {
                    let _ = me.update(cx, |r, cx| r.ask_typed::<()>(Cmd::SetSettings(SettingsPatch { clean_areas: Some((next) as u64), ..Default::default() }), cx, |_, _| {}));
                }
                w.refresh();
            }));
        }
        part = part.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(r.tr("ram.areasDesc"))).child(grid);
    }
    part
}
