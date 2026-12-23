// The Game monitor's load: how hard the Roblox windows work this PC, as the monitor's head (a state word, the PC's RAM
// in pieces, CPU and GPU), and a click on it opens what's behind those figures: a ring for each, the whole PC's
// CPU and RAM, Windows' memory handed out, and about how many windows the PC runs (capacity.rs).
// Figures from the app's metrics, every few seconds.
use gpui_kit::{prelude::*, *};

use super::{mb_text, pop_alive, AccountDto};
use crate::{kit::*, shell::Root, theme::*};

const KEY: &str = "mon-load";

/// The metrics' figures for the load, read once a frame.
struct Load {
    windows: i64,
    /// The Roblox windows' share of the CPU and GPU, and their RAM against the PC's (percent).
    cpu: Option<f64>,
    gpu: Option<f64>,
    ram: f64,
    ram_mb: f64,
    system_mb: f64,
    /// The whole PC: CPU busy, RAM in use (percent), memory Windows has handed out (MB).
    pc_cpu: Option<f64>,
    pc_ram: f64,
    commit_mb: f64,
}

impl Load {
    fn of(root: &Root, cx: &App) -> Load {
        let m = root.metrics(cx);
        let (ram_mb, system_mb) = (m.total_mb as f64, m.system_mb as f64);
        Load {
            windows: (m.roblox_count as i64),
            cpu: m.cpu_pct.map(f64::from),
            gpu: m.gpu_pct.map(f64::from),
            ram: if system_mb > 0. { ram_mb * 100. / system_mb } else { 0. },
            ram_mb,
            system_mb,
            pc_cpu: m.pc_cpu_pct,
            pc_ram: m.used_pct as f64,
            commit_mb: m.commit_mb as f64,
        }
    }

    /// The state word, by the fullest of what the PC has (the Roblox windows' GPU share counts: no other figure says
    /// how busy the GPU is): easy, busy, near the limit, at the status bar's figures' steps (kit::load_colour).
    fn state(&self, root: &Root) -> (String, Tone) {
        let worst = [self.pc_cpu.unwrap_or(0.), self.pc_ram, self.gpu.unwrap_or(0.)].into_iter().fold(0., f64::max);
        if worst >= LOAD_FULL {
            (root.tr("mon.load.full"), Tone::Bad)
        } else if worst >= LOAD_BUSY {
            (root.tr("mon.load.busy"), Tone::Warn)
        } else {
            (root.tr("mon.load.easy"), Tone::Ok)
        }
    }
}

fn pct(v: Option<f64>) -> String {
    v.map_or("–".into(), |v| format!("{}%", v.round() as i64))
}

/// The monitor's head: how the PC copes in a word and how many windows are open; the PC's RAM as one thick bar in
/// pieces, a game each, then the other apps, then what is free; the CPU and GPU the windows take. Pressed, the panel
/// under it.
pub fn strip(root: &Root, open: &[AccountDto], w: f32, cx: &mut Context<Root>) -> Div {
    let load = Load::of(root, cx);
    let shown = root.acc_drop == Some(KEY);
    let (word, tone) = load.state(root);
    let tone = match tone {
        Tone::Ok => OK,
        Tone::Warn => WARN,
        Tone::Bad => BAD,
        Tone::Muted => TEXT_2,
    };
    let tip: SharedString = root.tr("mon.load.tip").into();
    // The open windows' RAM by game, the biggest first.
    let mut games: Vec<(String, f64)> = Vec::new();
    let mut n = 0;
    for a in open.iter().filter(|a| super::is_local(a)) {
        n += 1;
        let name = super::game_name(a).filter(|_| !super::in_menu(a)).unwrap_or_else(|| root.tr("mon.noGame"));
        let mb = super::ram_mb(root, a, cx).unwrap_or(0.);
        match games.iter_mut().find(|g| g.0 == name) {
            Some(g) => g.1 += mb,
            None => games.push((name, mb)),
        }
    }
    games.retain(|g| g.1 > 0.);
    games.sort_by(|a, b| b.1.total_cmp(&a.1));
    // A few in the legend, the rest of them together.
    let fits = if w >= 1240. { 3 } else if w >= 900. { 2 } else { 1 };
    if games.len() > fits + 1 {
        let rest = games.split_off(fits);
        games.push((root.i18n.tv("mon.load.moreGames", &[("n", &rest.len().to_string())]), rest.iter().map(|g| g.1).sum()));
    }
    let hues = crate::pages::stats::hues_of(games.iter().map(|g| g.0.as_str()));
    let used = load.system_mb * load.pc_ram / 100.;
    let windows: f64 = games.iter().map(|g| g.1).sum();
    let mut parts: Vec<(String, f64, Hsla)> = games.iter().map(|(name, mb)| (name.clone(), *mb, crate::pages::stats::oklch(0.68, 0.14, hues.get(name).copied().unwrap_or(200.), 1.))).collect();
    if used > windows {
        parts.push((root.tr("ram.others"), used - windows, ca(TEXT, 0.34)));
    }
    if load.system_mb > used {
        parts.push((root.tr("ram.free"), load.system_mb - used, ca(TEXT, 0.12)));
    }
    let bar = div().h(px(10.)).w_full().flex().gap(px(3.)).children(parts.iter().map(|(_, mb, col)| div().flex_basis(px(0.)).flex_grow(*mb as f32).min_w(px(10.)).h_full().rounded_full().bg(*col)));
    let legend = div().w_full().flex().gap(px(16.)).overflow_hidden().children(parts.iter().enumerate().map(|(i, (name, mb, col))| {
        div()
            .min_w_0()
            // (A long game's name gives way first.)
            .when(i >= games.len(), |d| d.flex_none())
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(T_S))
            .line_height(px(16.))
            .child(div().w(px(4.)).h(px(12.)).flex_none().rounded_full().bg(*col))
            .child(div().min_w_0().truncate().text_color(c(TEXT_2)).child(name.clone()))
            .child(div().flex_none().text_color(c(MUTED)).font_features(tnum()).child(mb_text(*mb)))
    }));
    let gauge = |name: &'static str, v: Option<f64>| {
        div().flex_none().flex().items_center().gap(px(8.)).child(ring(v.unwrap_or(0.) as f32, 32., 5., gauge_colour(v.unwrap_or(0.)))).child(
            div()
                .flex()
                .flex_col()
                .child(div().text_size(px(T_XS)).line_height(px(14.)).text_color(c(MUTED)).child(name))
                .child(div().min_w(px(34.)).text_size(px(T_M)).line_height(px(17.)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).text_color(c(TEXT)).child(pct(v))),
        )
    };
    let mut wrap = div().relative().w_full().child(
        hot_block(KEY, R_L)
            .w_full()
            .h(px(STRIP_H))
            .px(px(16.))
            .flex()
            .items_center()
            .gap(px(24.))
            .rounded(px(R_L))
            .cursor_pointer()
            .tones(c(RAISED), c(RAISED_2))
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(T_SEC)).line_height(px(22.)).font_weight(FontWeight::BOLD).text_color(c(tone)).child(word))
                    .child(div().text_size(px(T_S)).line_height(px(16.)).text_color(c(MUTED)).child(root.i18n.tn("mon.windows", n as i64, &[]))),
            )
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(8.)).child(bar).child(legend))
            .child(gauge("CPU", load.cpu))
            .when(load.gpu.is_some(), |d| d.child(gauge("GPU", load.gpu)))
            .child(icon("chevronDown", 14., c(MUTED)))
            .on_click(cx.listener(|r, _, _, cx| {
                // A click outside the open panel closed it just now: this click on its own button only closes it.
                let just = r.acc_drop_closed.is_some_and(|(k, at)| k == KEY && at.elapsed().as_millis() < 300);
                r.acc_drop_closed = None;
                r.acc_drop = if just || r.acc_drop == Some(KEY) { None } else { Some(KEY) };
                cx.notify();
            })),
    );
    if pop_alive(KEY, shown) {
        let panel = panel(root, &load, cx);
        wrap = wrap.child(popup(PopAt::BelowRight(STRIP_H + 6.), "mon-load-pop", shown, panel));
    }
    wrap
}

/// The head's height.
pub const STRIP_H: f32 = 72.;

/// A gauge's colour: calm until the PC is busy.
fn gauge_colour(v: f64) -> Hsla {
    c(if v >= LOAD_FULL { BAD } else if v >= LOAD_BUSY { WARN } else { OK })
}

/// What's behind the figures.
fn panel(root: &Root, load: &Load, cx: &mut Context<Root>) -> Stateful<Div> {
    let (word, tone) = load.state(root);
    let together = root.i18n.tv("mon.load.together", &[("n", &load.windows.to_string())]);
    let ram_words = root.i18n.tv(
        "mon.load.ram",
        &[("used", &mb_text(load.ram_mb)), ("total", &mb_text(load.system_mb)), ("commit", &mb_text(load.commit_mb))],
    );
    let row = |name: &'static str, v: Option<f64>, words: String| {
        div()
            .flex()
            .items_center()
            .gap(px(14.))
            .child(
                div()
                    .relative()
                    .size(px(48.))
                    .flex_none()
                    .child(ring(v.unwrap_or(0.) as f32, 48., 6., gauge_colour(v.unwrap_or(0.))))
                    .child(div().absolute().inset_0().flex().items_center().justify_center().text_size(px(T_XS)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).text_color(c(TEXT)).child(pct(v))),
            )
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT)).child(name))
                    .child(div().text_size(px(T_S)).text_color(glass_quiet()).child(words)),
            )
    };
    let pc = root.i18n.tv("mon.load.pc", &[("cpu", &pct(load.pc_cpu)), ("ram", &pct(Some(load.pc_ram)))]);
    // About how many windows this PC runs, and what runs out first (capacity.rs): Bloxkeep's own measure.
    let metrics = root.metrics(cx);
    let fit = metrics.fit.as_ref().map(|f| {
        let max = f.max.to_string();
        let by = f.by.as_str();
        format!("{}, {}", root.i18n.tv("cap.fits", &[("n", &max)]), root.i18n.tv("mon.load.first", &[("by", &root.tr(&format!("cap.by.{by}")))]))
    });
    div()
        .id("mon-load-panel")
        .occlude()
        .relative()
        .w(px(360.))
        .p(px(16.))
        .rounded(px(R_L))
        .child(menu_glass(R_L))
        .flex()
        .flex_col()
        .gap(px(14.))
        // (Windows draws the windows' live pictures over this window: none over the panel.)
        .child(root.live.cover())
        .on_mouse_down_out(cx.listener(|r, _, _, cx| {
            if r.acc_drop == Some(KEY) {
                r.acc_drop = None;
                r.acc_drop_closed = Some((KEY, std::time::Instant::now()));
                cx.notify();
            }
        }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(root.tr("mon.load.head")))
                .child(badge(word, tone)),
        )
        .child(div().text_size(px(T_S)).text_color(c(TEXT_2)).child(pc))
        .child(row("CPU", load.cpu, together.clone()))
        .child(row("RAM", Some(load.ram), ram_words))
        .when(load.gpu.is_some(), |d| d.child(row("GPU", load.gpu, together)))
        .when_some(fit, |d, t| d.child(div().pt(px(10.)).border_t_1().border_color(c(LINE)).text_size(px(T_S)).text_color(glass_quiet()).child(t)))
}
