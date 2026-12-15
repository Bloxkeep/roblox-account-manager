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
    let before = meters().0.part();
    let got = crate::threads::call(move || clean(areas));
    cx.spawn(async move |this, cx| {
        let got = got.await.ok().and_then(|g| g.ok());
        RUNNING.store(false, Relaxed);
        let _ = this.update(cx, |r, cx| {
            match got {
                // With the panel open it shows there (the figure, the bar's old place); else a toast.
                Some(Cleaned::Freed(bytes)) if PANEL.with(std::cell::Cell::get) => FREED.with(|f| f.set(Some((bytes, before)))),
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
    /// The last clean from the panel: the bytes it freed, and how full RAM was before (a mark on the bar).
    static FREED: std::cell::Cell<Option<(u64, f32)>> = const { std::cell::Cell::new(None) };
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
        let body = body(r, &this, crate::pages::easy_setup::each_mb(r, cx));
        let foot = foot(r, &this);
        // (Closed by its ×, the dialog's on_close isn't called: close_dialog skips it, so both say it is closed.)
        framed(dialog, title, close, |_, w, cx| {
            PANEL.with(|p| p.set(false));
            w.close_dialog(cx);
        })
            .w(px(500.))
            .centered()
            .entrance(DialogEntrance::FadeSlide)
            .on_close(|_, _, _| PANEL.with(|p| p.set(false)))
            .child(dialog_body(body))
            .footer(foot)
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
        let (ram, _, _) = meters();
        let bytes = mb << 20;
        FREED.with(|f| f.set(Some((bytes, (ram.part() + bytes as f32 / ram.total.max(1) as f32).min(1.)))));
    }
}

/// The figures, auto clean and the areas.
fn body(r: &Root, this: &WeakEntity<Root>, each_mb: f64) -> Div {
    let (ram, virt, cache) = meters();
    let freed = FREED.with(std::cell::Cell::get);

    // RAM: the big figure, the bar, its three facts; after a clean, what it freed and where the bar stood before.
    let fact = |label: String, value: String| {
        div()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(2.))
            .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(label))
            .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).font_features(tnum()).child(value))
    };
    let mut big = div()
        .flex()
        .items_end()
        .gap(px(10.))
        .child(div().text_size(px(40.)).line_height(px(44.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).font_features(tnum()).child(percent(ram.part())));
    if let Some((bytes, _)) = freed {
        big = big.child(
            div()
                .mb(px(7.))
                .px(px(8.))
                .h(px(22.))
                .flex()
                .items_center()
                .rounded_full()
                .bg(ca(OK, 0.14))
                .text_size(px(T_S))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(OK))
                .font_features(tnum())
                .child(r.i18n.tv("ram.freedPill", &[("n", &size(bytes))])),
        );
    }
    let mut bar_box = div().relative().w_full().child(bar("ram-p", ram.part(), None).w_full().h(px(8.)));
    if let Some((_, before)) = freed {
        bar_box = bar_box.child(div().absolute().top(px(-3.)).h(px(14.)).w(px(2.)).rounded_full().left(relative(before.clamp(0., 1.))).bg(ca(TEXT, 0.55)));
    }
    let hero = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .gap(px(16.))
                .child(div().flex().flex_col().gap(px(2.)).child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(r.tr("ram.physical"))).child(big))
                .child(
                    div()
                        .flex()
                        .gap(px(20.))
                        .pb(px(6.))
                        .child(fact(r.tr("ram.used"), size(ram.used)))
                        .child(fact(r.tr("ram.free"), size(ram.total.saturating_sub(ram.used))))
                        .child(fact(r.tr("ram.total"), size(ram.total))),
                ),
        )
        .child(bar_box);

    // The other two: a line each, the bar under it.
    let small = |id: &'static str, name: String, m: Meter| {
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(T_M))
                    .child(div().flex_1().min_w_0().font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(name))
                    .child(div().text_color(c(MUTED)).font_features(tnum()).child(format!("{} / {}", size(m.used), size(m.total))))
                    .child(div().w(px(40.)).flex().justify_end().font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).font_features(tnum()).child(percent(m.part()))),
            )
            .child(bar(id, m.part(), None).w_full())
    };
    let mut others = div().flex().flex_col().gap(px(14.)).child(small("ram-v", r.tr("ram.virtual"), virt));
    if let Some(cache) = cache {
        others = others.child(small("ram-c", r.tr("ram.cache"), cache));
    }

    div()
        .flex()
        .flex_col()
        .pt(px(4.))
        .pb(px(8.))
        .gap(px(20.))
        .child(hero)
        .child(others)
        .child(div().h(px(1.)).bg(c(LINE)))
        .child(auto_part(r, this, ram.total as f64 / (1u64 << 20) as f64, each_mb))
        .child(areas_part(r, this))
}

/// Auto clean, as Mem Reduct has it: above a RAM level, every so many minutes, or both. Turning one on asks Windows
/// once, unless a clean already did (choose_auto).
fn auto_part(r: &Root, this: &WeakEntity<Root>, total_mb: f64, each_mb: f64) -> Div {
    let at = r.state.settings.as_ref().map(|x| &x.auto_clean_at).map(|v| *v as i64).unwrap_or(0);
    let every = r.state.settings.as_ref().map(|x| &x.auto_clean_every).map(|v| *v as i64).unwrap_or(0);
    let areas = areas(&r.state);
    let off = r.tr("ram.autoOff");
    let mut ats = Segmented::new("ram-at", at.to_string()).item("0", off.clone());
    for n in [80, 85, 90, 95] {
        ats = ats.item(n.to_string(), format!("{n}%"));
    }
    let me = this.clone();
    let ats = ats.on_select(move |v, _, cx| {
        let v = v.parse::<i64>().unwrap_or(0);
        let _ = me.update(cx, |r, cx| choose_auto(r, cx, v, every));
    });
    let mut everys = Segmented::new("ram-every", every.to_string()).item("0", off);
    for n in [5, 10, 15, 30] {
        everys = everys.item(n.to_string(), r.i18n.tv("ram.min", &[("n", &n.to_string())]));
    }
    everys = everys.item("60", r.tr("ram.hour"));
    let me = this.clone();
    let everys = everys.on_select(move |v, _, cx| {
        let v = v.parse::<i64>().unwrap_or(0);
        let _ = me.update(cx, |r, cx| choose_auto(r, cx, at, v));
    });
    // (A row whose choices don't fit beside its label, in a long language or the timer's six, puts them under it.)
    let line = |label: String, ctl: Segmented| {
        div().flex().flex_wrap().items_center().justify_between().gap_x(px(12.)).gap_y(px(8.)).child(div().flex_none().whitespace_nowrap().text_size(px(T_M)).text_color(c(TEXT_2)).child(label)).child(ctl)
    };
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
        .justify_between()
        .h(px(28.))
        .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(r.tr("ram.auto")))
        .when(!best, |d| {
            d.child(Button::new("ram-best", r.tr("ram.useBest")).small().quiet().tip(best_tip).on_click(move |_, _, cx| {
                let _ = me.update(cx, |r, cx| {
                    r.ask_typed::<()>(Cmd::SetSettings(SettingsPatch { clean_areas: Some((DEFAULT_AREAS) as u64), ..Default::default() }), cx, |_, _| {});
                    choose_auto(r, cx, best_at, 0);
                });
            }))
        });
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(head)
        .child(line(r.tr("ram.whenAbove"), ats))
        .child(line(r.tr("ram.onTimer"), everys))
        .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(r.tr("ram.autoDesc")))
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
        .h(px(28.))
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .child(div().flex_1().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(r.tr("ram.areas")))
        .child(div().text_size(px(T_M)).text_color(c(MUTED)).font_features(tnum()).child(r.i18n.tv("ram.areasCount", &[("n", &count.to_string())])))
        .child(icon(if open { "chevronUp" } else { "chevronDown" }, 14., c(MUTED)))
        .on_click(|_, w, _| {
            AREAS_OPEN.with(|o| o.set(!o.get()));
            w.refresh();
        });
    let mut part = div().flex().flex_col().gap(px(12.)).child(toggle);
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

/// Mem Reduct's page at the left (where the idea is from), the clean at the right.
fn foot(r: &Root, this: &WeakEntity<Root>) -> Div {
    let busy = running();
    let me = this.clone();
    dialog_foot()
        .justify_between()
        .child(Button::new("ram-mr", r.tr("ram.fromMemReduct")).icon("external").small().quiet().tip(r.tr("ram.memReductTip")).on_click(|_, _, cx| cx.open_url(MEM_REDUCT)))
        .child(
            Button::new("ram-clean", r.tr(if busy { "ram.cleaning" } else { "ram.cleanNow" }))
                .icon("shield")
                .primary()
                .disabled(busy)
                .on_click(move |_, _, cx| {
                    let _ = me.update(cx, |r, cx| press(r, cx));
                }),
        )
}
