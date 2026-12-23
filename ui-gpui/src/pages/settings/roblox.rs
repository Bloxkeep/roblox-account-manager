// Settings › Roblox version (ui/src/settings/RobloxPage.tsx): Roblox closing windows, the build installed and the newest,
// updating Roblox, what the Multi-Roblox check found, the builds seen here. And the settings Bloxkeep gives Roblox before
// it opens (RobloxConfig), shown at the top of Staying in game. A question the old page asked in a box (update with
// windows open) is asked in place under its row; the accounts picker opens under its row too.
use bk_base::cmd::{Cmd, RobloxConfigPatch, SettingsPatch};
use super::*;
use crate::time::civil;

/// Roblox's id for a build ("version-cec3ad5889b447cf"), its first 8 characters.
fn short_build(b: &str) -> String {
    b.trim_start_matches("version-").chars().take(8).collect()
}

/// "13/10/2026, 20:25" in Vietnamese; "Oct 13, 2026, 8:25 PM" in English.
pub(super) fn when_text(root: &Root, iso: &str) -> String {
    let Some(at) = crate::time::iso_secs(iso) else { return String::new() };
    let local = at + crate::time::utc_offset_secs();
    let (y, m, d) = civil(local.div_euclid(86400));
    let (h, min) = (local.rem_euclid(86400) / 3600, local.rem_euclid(3600) / 60);
    let _ = root;
    let l = crate::lang::cur();
    let day = if l.code == "vi" { l.dmy(d, m, y) } else { l.date_short(d, m, Some(y)) };
    format!("{day}, {}", l.hm(h, min))
}

/// A moment given in seconds since 1970, as when_text writes it.
fn when_at(at: i64) -> String {
    let local = at + crate::time::utc_offset_secs();
    let (y, m, d) = civil(local.div_euclid(86400));
    let (h, min) = (local.rem_euclid(86400) / 3600, local.rem_euclid(3600) / 60);
    let l = crate::lang::cur();
    let day = if l.code == "vi" { l.dmy(d, m, y) } else { l.date_short(d, m, Some(y)) };
    format!("{day}, {}", l.hm(h, min))
}

/// The watch's word on a build: (tone, words); two windows having played together on it here outweigh it; None if unchecked.
fn watch_word(root: &Root, check: &str, worked: bool, at: &str) -> Option<(Tone, String)> {
    let key = if worked {
        "worked"
    } else if check == "same" || check == "first" {
        "same"
    } else if ["changed", "renamed", "gone"].contains(&check) {
        check
    } else {
        return None;
    };
    let tone = if key == "worked" || key == "same" { Tone::Ok } else { Tone::Warn };
    Some((tone, root.tr(&format!("{at}.{key}"))))
}

/// A link in a line of text: words that act.
pub(super) fn link_text(id: impl Into<ElementId>, text: String, cx: &mut Context<Root>, f: impl Fn(&mut Root, &mut Window, &mut Context<Root>) + 'static) -> Stateful<Div> {
    focusable(div().id(id))
        .text_size(px(T_S))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(TEXT))
        .cursor_pointer()
        .hover(|d| d.underline())
        .child(text)
        .on_click(cx.listener(move |r, _, w, cx| f(r, w, cx)))
}

/// Check for a Bloxkeep update, from the Multi-Roblox check: the answer is said in a toast.
fn check_bloxkeep(r: &mut Root, cx: &mut Context<Root>) {
    r.ask_typed::<()>(Cmd::CheckUpdates, cx, |r, _| {
        let u = r.state.update.clone();
        let v = u.version.as_deref().unwrap_or_default().to_string();
        let p = u.progress.to_string();
        let (key, tone) = if !u.supported {
            ("upd.unsupported", "info")
        } else {
            match u.status.as_str() {
                "upToDate" => ("upd.latest", "info"),
                "ready" if u.quiet => ("upd.readyQuiet", "info"),
                "ready" if u.auto => ("upd.readyAuto", "info"),
                "ready" => ("upd.ready", "info"),
                "downloading" => ("upd.downloading", "info"),
                "error" => ("upd.error", "warn"),
                _ => ("upd.checking", "info"),
            }
        };
        let text = r.i18n.tv(key, &[("v", &v), ("p", &p)]);
        r.toast = Some((text, tone.into()));
    });
}

fn update_roblox(r: &mut Root, cx: &mut Context<Root>) {
    let l = r.state.roblox_version.updater.as_ref().map(|v| v.as_str()).unwrap_or_default().to_string();
    r.ask_typed::<()>(Cmd::UpdateRoblox, cx, move |r, _| {
        let text = r.i18n.tv("rbx.updateStarted", &[("l", &l)]);
        r.toast = Some((text, "info".into()));
    });
}

fn status_pill(text: String, tone: Tone) -> Div {
    let (color, mark) = match tone {
        Tone::Ok => (OK, "check"),
        Tone::Warn => (WARN, "clock"),
        Tone::Bad => (BAD, "alert"),
        Tone::Muted => (MUTED, "info"),
    };
    div().flex_none().flex().items_center().gap(px(4.)).rounded_full()
        .bg(ca(color, 0.12)).px(px(10.)).py(px(4.)).text_color(c(color))
        .text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD)
        .child(icon(mark, 14., c(color))).child(text)
}

pub(super) fn roblox(root: &Root, wide: bool, cx: &mut Context<Root>) -> Vec<Div> {
    let st = st(root);
    let ru = &root.state.roblox_updates;
    let rv = &root.state.roblox_version;
    let closed = ru.closed.as_ref();
    let installed = rv.installed.as_deref().unwrap_or_default();
    let latest = rv.latest.as_deref().unwrap_or_default();
    let up_to_date = rv.up_to_date;
    let updater = rv.updater.as_deref().unwrap_or_default();
    let updating = rv.updating;
    let can_update = up_to_date == Some(false) && !updater.is_empty();
    let n_open = root.metrics(cx).roblox_count as i64;
    // Bloxkeep's own builds: it updates them itself and no window ever closes for it (core/roblox_builds.rs).
    let own = rv.own;
    let downloading = rv.downloading.clone();
    // (The build picked in the hold row is fetched under its own bar there.)
    let held_fetch = rv.hold.as_ref().is_some_and(|h| downloading.as_ref().is_some_and(|(v, _)| *v == if h.on_old { h.old_version.as_str() } else { h.new_version.as_str() }));
    let rv_text = if let Some((v, p)) = downloading.as_ref().filter(|_| !held_fetch) {
        root.i18n.tv("rbx.ownDownloading", &[("v", v), ("p", &p.to_string())])
    } else if own && rv.hold.as_ref().is_some_and(|h| h.on_old) {
        // (Held back on purpose: not "it'll update next time it opens".)
        root.tr("rbx.ownHeld")
    } else if own && up_to_date != Some(false) {
        root.tr("rbx.own")
    } else if updating && !updater.is_empty() {
        root.i18n.tv("rbx.updateStarted", &[("l", updater)])
    } else if installed.is_empty() {
        root.tr("rbx.notInstalled")
    } else if can_update {
        root.i18n.tv("rbx.outdatedUpdate", &[("v", latest), ("l", updater)])
    } else if up_to_date == Some(false) {
        let k = if rv.store { "rbx.outdatedStore" } else if rv.direct { "rbx.outdatedDirect" } else { "rbx.outdated" };
        root.i18n.tv(k, &[("v", latest)])
    } else if up_to_date == Some(true) {
        root.tr("rbx.latest")
    } else {
        root.tr("rbx.unknown")
    };
    let inst = ru.installed.clone().unwrap_or_default();
    let source = inst.source.as_deref().unwrap_or_default();
    // Roblox closed windows: the check's word is moot meanwhile, so it is greyed.
    let grey = |t: Tone| if closed.is_some() { Tone::Muted } else { t };
    let asking = root.settings.asking;
    let mut out = Vec::new();

    if let Some(cl) = closed {
        let n = i64::from(cl.count);
        let mut text = root.i18n.tn("ru.closed", n, &[("t", &when_text(root, &cl.at.to_iso()))]);
        if let Some(updated) = cl.updated_at {
            text = format!("{text} {}", root.i18n.tv("ru.closedUpdate", &[("t", &when_text(root, &updated.to_iso()))]));
        }
        text = format!("{text} {}", root.tr("rw.todoClosed"));
        out.push(
            div()
                .px(px(ROW_X))
                .py(px(14.))
                .rounded(px(R_L))
                .bg(ca(WARN, 0.07))
                .border_1()
                .border_color(ca(WARN, 0.22))
                .flex()
                .items_start()
                .gap(px(12.))
                .child(div().pt(px(1.)).child(icon("alert", 16., c(WARN))))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(div().text_size(px(T_M)).text_color(c(TEXT_2)).child(text))
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .child(Button::new("rw-check", root.tr("rw.checkBloxkeep")).small().on_click(cx.listener(|r, _, _, cx| check_bloxkeep(r, cx))))
                                .child(Button::new("ru-hide", root.tr("ru.hide")).small().quiet().on_click(cx.listener(|r, _, _, _| r.send(Cmd::HideRobloxClosed)))),
                        ),
                ),
        );
    }

    // ── the status card: what is installed and whether it is the newest; the update; the Multi-Roblox check
    let pill_tone = match up_to_date {
        Some(false) => Tone::Warn,
        Some(true) => Tone::Ok,
        None => Tone::Muted,
    };
    let build_tip = (!inst.build.is_empty()).then(|| root.i18n.tv("ru.build", &[("b", &short_build(&inst.build))]));
    let w = &ru.watch;
    let w_check = w.check.as_deref().unwrap_or_default();
    let word = watch_word(root, w_check, w.worked, "rw").unwrap_or_else(|| (Tone::Muted, root.tr(if w.read_at.is_none() { "rbx.unknown" } else { "rw.unchecked" })));
    let current = if installed.is_empty() { "Roblox".to_string() } else { installed.to_string() };
    let version_label = match up_to_date {
        Some(true) => root.tr("rbx.latest"),
        Some(false) if own && rv.hold.as_ref().is_some_and(|h| h.on_old) => root.tr("rbx.holdOld"),
        Some(false) => root.i18n.tv("set.rbx.newer", &[("v", latest)]),
        None => root.tr(if installed.is_empty() { "rbx.notInstalled" } else { "rbx.unknown" }),
    };
    let details = if !own && !source.is_empty() {
        format!("{}. {} {source}.", rv_text.trim_end_matches('.'), root.tr("set.rbx.source"))
    } else {
        rv_text
    };
    let concise = (downloading.is_none() || held_fetch) && !updating && (up_to_date == Some(true) || own && rv.hold.is_some());
    let inline = !concise && details != version_label;
    let mut head = div().px(px(ROW_X)).py(px(21.)).flex().flex_wrap().items_center().gap(px(16.))
        .child(div().flex_1().min_w(px(260.)).flex().items_center().gap(px(15.))
            .child(div().flex_none().size(px(58.)).rounded(px(R_L)).bg(ca(TEXT, 0.07))
                .flex().items_center().justify_center().child(icon("roblox", 47., c(TEXT))))
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(8.))
                .child(div().flex().flex_wrap().items_center().gap(px(8.))
                    .child(tip(div().id("ru-build").text_size(px(T_FIG)).font_features(tnum()).font_weight(FontWeight::BOLD).child(current), build_tip))
                    .child(div().flex().items_center().gap(px(4.))
                        .child(status_pill(version_label, pill_tone))
                        .when(concise, |d| d.child(explanation(root, "rbx-about", root.tr("set.p.roblox"), details.clone())))))
                .when(inline, |d| d.child(div().text_size(px(T_M)).line_height(px(19.)).text_color(c(TEXT_2)).child(details)))))
        .when(can_update, |d| {
            d.child(
                Button::new("rbx-update", root.tr(if updating { "rbx.updating" } else { "rbx.update" })).icon("download").disabled(updating).on_click(cx.listener(move |r, _, _, cx| {
                    if n_open > 0 {
                        r.settings.asking = Some("rbx-update");
                        cx.notify();
                    } else {
                        update_roblox(r, cx);
                    }
                })),
            )
        });
    let mut card: Vec<AnyElement> = Vec::new();
    let mut update_rows: Vec<AnyElement> = Vec::new();
    // Roblox's own installer can't leave windows open: they close and open again.
    let reopens = rv.reopens as i64;
    let reopen_q = if reopens > 0 {
        root.i18n.tn("rbx.reopenQ", n_open, &[("m", &reopens.to_string())])
    } else {
        root.i18n.tn("rbx.reopenNone", n_open, &[])
    };
    if asking == Some("rbx-update") {
        let q = if updater == "Roblox" { reopen_q.clone() } else { root.i18n.tn("rbx.updateQ", n_open, &[("l", updater)]) };
        card.push(question(root, "rbx-update-q", root.tr("rbx.updateTitle"), q, root.tr("rbx.updateOk"), false, cx, |r, cx| update_roblox(r, cx)));
    }
    let old = rv.old_windows as i64;
    // (On Bloxkeep's builds such a window plays on, and the next one opens on the new build: closing and reopening
    // only moves those open now, when asked.)
    if old > 0 {
        card.push(row(
            root.i18n.tn("rbx.oldWindows", old, &[]),
            Some(root.tr("rbx.oldWindowsDesc")),
            Button::new("rbx-reopen", root.tr("rbx.reopen")).small().disabled(updating).on_click(cx.listener(|r, _, _, cx| {
                r.settings.asking = Some("rbx-reopen");
                cx.notify();
            })),
        ));
        if asking == Some("rbx-reopen") {
            card.push(question(root, "rbx-reopen-q", root.tr("rbx.reopenTitle"), reopen_q, root.tr("rbx.reopenOk"), false, cx, |r, cx| {
                r.ask_typed::<()>(Cmd::UpdateAndReopen, cx, |_, _| {})
            }));
        }
    }
    // ── updating by itself
    let auto = Some(st.auto_update_roblox) != Some(false);
    // When it goes in: once no window is open (accounts opened before then wait, or play on the build running), or at
    // once after closing them all (like Close all).
    let when = match st.roblox_update_when.as_str() {
        "now" => "now",
        "keep" => "keep",
        _ => "idle",
    };
    let mut upd = Vec::new();
    // (Bloxkeep updates its own builds itself: no switch, no "when".)
    if !own && updater.is_empty() {
        // Nothing here updates this Roblox (the Store, Roblox VNG, a hand-picked launcher, Roblox's own install without
        // its installer): the switch would do nothing. What still counts, where a window can be held back for Roblox's
        // update, is what a window opened meanwhile does (roblox_updates::keeps_running_build).
        if rv.may_hold {
            let open_when = if when == "keep" { "keep" } else { "idle" };
            let items = ["idle", "keep"].into_iter().map(|k| (k, root.tr(&format!("rbx.open.{k}")), false)).collect();
            upd.push(setting(root, "rbx.open", "rbx.openDesc", chips(root, cx, "s-rbx-open", items, &open_when, |r, v, cx| set(r, SettingsPatch { roblox_update_when: Some(v.to_string()), ..Default::default() }, cx)),
            ));
        }
    } else if !own {
        upd.push(row(
            root.tr("rbx.auto"),
            Some(root.tr(match when {
                "now" => "rbx.autoDescNow",
                "keep" => "rbx.autoDescKeep",
                _ => "rbx.autoDesc",
            })),
            switch("s-rbx-auto", auto, cx, |r, on, cx| set(r, SettingsPatch { auto_update_roblox: Some(on), ..Default::default() }, cx)),
        ));
        if auto {
            let items = ["idle", "keep", "now"].into_iter().map(|k| (k, root.tr(&format!("rbx.when.{k}")), false)).collect();
            upd.push(row(root.tr("rbx.when"), None, chips(root, cx, "s-rbx-when", items, &when, |r, v, cx| set(r, SettingsPatch { roblox_update_when: Some(v.to_string()), ..Default::default() }, cx))));
        }
    }
    update_rows.extend(upd);

    // ── holding an old build back, on Bloxkeep's own builds
    if own {
        let hours = st.roblox_hold_hours;
        let items = [0u32, 12, 24, 48].into_iter().map(|h| (h, root.tr(&format!("rbx.hold.{h}")), false)).collect();
        update_rows.push(setting(root, "rbx.hold", "rbx.holdDesc", chips(root, cx, "s-rbx-hold", items, &hours, |r, v, cx| set(r, SettingsPatch { roblox_hold_hours: Some(v), ..Default::default() }, cx)),
        ));
        if let Some(h) = rv.hold.clone() {
            // The alternate build, its deadline and the action all follow the active selection.
            let (title, desc, label, old) = if h.on_old {
                (
                    root.tr("rbx.onOld"),
                    h.old_until.map(|t| match &h.waits_for {
                        Some(e) => root.i18n.tv("rbx.onOldWaits", &[("e", e), ("t", &when_at(t))]),
                        None => root.i18n.tv("rbx.onOldUntil", &[("t", &when_at(t))]),
                    }),
                    "rbx.updateNow",
                    false,
                )
            } else {
                (
                    root.tr("rbx.onNew"),
                    Some(root.i18n.tv("rbx.backUntil", &[("t", &when_at(h.back_until))])),
                    "rbx.goBack",
                    true,
                )
            };
            // The build picked is being fetched (a click starts it at once): its bar in the button's place until it is here.
            let fetching = downloading.as_ref().filter(|(v, _)| *v == if h.on_old { h.old_version.as_str() } else { h.new_version.as_str() }).map(|(_, p)| *p);
            let side = match fetching {
                Some(p) => div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(crate::kit::progress("rbx-pick-bar", p as f32 / 100., 140.))
                    .child(div().w(px(36.)).text_size(px(T_M)).text_color(c(TEXT_2)).child(format!("{p}%")))
                    .into_any_element(),
                None => Button::new("rbx-pick", root.tr(label)).icon(if old { "history" } else { "download" })
                    .small()
                    .on_click(cx.listener(move |r, _, _, cx| {
                        r.ask_typed::<()>(Cmd::PickRobloxBuild { old }, cx, |_, _| {});
                        // Windows open keep the build they run: closing them to reopen on the one picked is asked.
                        if n_open > 0 {
                            r.settings.asking = Some("rbx-pick-reopen");
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            };
            // The large number already identifies the active build. Show only its counterpart here.
            let other = if h.on_old { &h.new_version } else { &h.old_version };
            let other_label = root.tr(if h.on_old { "rbx.holdNew" } else { "rbx.holdOld" });
            let words = with_en(format!("{title} {other_label} {other} {}", desc.as_deref().unwrap_or_default()), &[&title, &other_label, desc.as_deref().unwrap_or_default()]);
            let alternate = div().flex().flex_wrap().items_center().gap(px(14.))
                .child(div().flex_1().min_w(px(180.)).flex().flex_col().gap(px(4.))
                    .child(div().flex().flex_wrap().items_center().gap(px(8.)).text_size(px(T_M))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(other_label))
                        .child(div().font_features(tnum()).text_color(c(TEXT_2)).child(other.clone())))
                    .when_some(desc, |d, text| d.child(div().text_size(px(T_S)).line_height(px(17.)).text_color(c(TEXT_2)).child(text))))
                .child(side);
            if finding() {
                let _ = found(&words, div().px(px(ROW_X)).py(px(12.)).child(alternate).into_any_element());
            } else {
                head = head.child(div().min_w(px(280.)).flex_1()
                    .when(wide, |d| d.border_l_1().border_color(c(LINE)).pl(px(20.)))
                    .child(alternate));
            }
            if asking == Some("rbx-pick-reopen") {
                card.push(question(root, "rbx-pick-q", root.tr("rbx.pickTitle"), root.i18n.tn("rbx.pickQ", n_open, &[]), root.tr("rbx.pickOk"), false, cx, |r, cx| {
                    r.ask_typed::<()>(Cmd::UpdateAndReopen, cx, |_, _| {})
                }));
            }
        }
    }

    card.insert(0, head.into_any_element());
    // ── the Multi-Roblox check: what it is, the next build, what to do when it warns
    let mut watch_desc = Vec::new();
    if let Some(v) = w.version.as_deref().filter(|v| w.updates_first && !v.is_empty()) {
        watch_desc.push(root.i18n.tv("rw.updatesTo", &[("v", v)]));
    }
    watch_desc.push(root.tr("rw.desc"));
    let held: Vec<&str> = w.held.iter().map(String::as_str).collect();
    if !held.is_empty() {
        watch_desc.push(root.i18n.tv("rw.held", &[("n", &held.join(", "))]));
    }
    let watch_title = root.tr("rw.title");
    let detail = watch_desc.join(" ");
    let extra = (w.updates_first || !held.is_empty() || finding()).then(|| detail.clone());
    let watch_label = div().flex().items_center().gap(px(8.))
        .child(icon("screens", 17., c(MUTED))).child(watch_title.clone())
        .child(explanation(root, "rw-explain", watch_title.clone(), detail));
    let mut watch = vec![row_el(watch_title, watch_label, extra,
        div().flex().flex_wrap().items_center().gap(px(10.))
            .child(badge(word.1.clone(), grey(word.0)))
            .child(Button::new("rw-how", root.tr("rw.how")).small().quiet().icon_end("external").on_click(cx.listener(|r, _, _, _| r.send(Cmd::OpenRobloxWatch)))),
    )];
    let next = w.next.as_ref();
    if let Some((tone, words)) = next.and_then(|n| watch_word(root, &n.check, false, "rw")) {
        let v = next.map(|n| n.version.as_str()).unwrap_or_default();
        watch.push(row(root.tr("rw.next"), Some(root.i18n.tv("rw.nextDesc", &[("v", v)])), badge(words, grey(tone))));
    }
    let warns = ["changed", "renamed", "gone"].contains(&w_check) && !w.worked;
    if warns && closed.is_none() {
        watch.push(row_el(
            root.tr("rw.todo"),
            div().text_size(px(T_M)).font_weight(FontWeight::NORMAL).text_color(c(TEXT_2)).child(root.tr("rw.todo")),
            None,
            Button::new("rw-check2", root.tr("rw.checkBloxkeep")).small().on_click(cx.listener(|r, _, _, cx| check_bloxkeep(r, cx))),
        ));
    }
    card.extend(watch);
    out.push(group(None, card));

    // ── the executor played with: WEAO's word on it for Roblox's newest build
    let picked = st.executor.clone();
    let mut exe: Vec<AnyElement> = Vec::new();
    // Each choice with its logo (its first letter until the logo has loaded, or when it has none).
    let logo_mark = |name: &str, logo: &str, cx: &mut Context<Root>| match crate::images::pic_sq(logo, 16., cx) {
        Some(p) => Mark::Src(p),
        None => Mark::Letter(name.chars().next().unwrap_or('?').to_ascii_uppercase()),
    };
    let mut items: Vec<(String, String, bool)> = vec![(String::new(), root.tr("exe.none"), false)];
    let mut marks = vec![Mark::Icon("x")];
    for x in &rv.executors {
        items.push((x.name.clone(), x.name.clone(), false));
        marks.push(logo_mark(&x.name, &x.logo, cx));
    }
    if !picked.is_empty() && !rv.executors.iter().any(|x| x.name == picked) {
        items.push((picked.clone(), picked.clone(), false));
        marks.push(logo_mark(&picked, "", cx));
    }
    let selected = rv.executor.as_ref().filter(|e| !picked.is_empty() && e.name == picked);
    let picker = chips_marked(root, cx, "s-exe", items, marks, &picked, |r, v, _, cx| set(r, SettingsPatch { executor: Some(v), ..Default::default() }, cx));
    let label = root.tr("exe.pick");
    let help = root.tr("exe.pickDesc");
    let status = selected.map(|e| root.tr(if e.updated { "exe.updated" } else { "exe.notYet" })).unwrap_or_default();
    let words = with_en(format!("{label} {picked} {help} {status}"), &[&label, &help, &status]);
    let name = div().flex().items_center().gap(px(4.)).child(div().min_w_0().child(label.clone()))
        .when(!finding(), |d| d.child(explanation(root, "exe-about", label, help.clone())));
    let ctl = div().flex().flex_wrap().items_center().justify_end().gap(px(10.))
        .when_some(selected, |d, e| d.child(status_pill(status, if e.updated { Tone::Ok } else { Tone::Warn })))
        .child(picker);
    exe.push(row_el(words, name, finding().then_some(help), ctl));
    if let Some(e) = selected {
        let mut facts = Vec::new();
        if !e.for_version.is_empty() {
            facts.push(match e.at {
                Some(t) => root.i18n.tv("exe.forBuild", &[("v", &e.for_version), ("t", &when_at(t))]),
                None => root.i18n.tv("exe.forBuildNoTime", &[("v", &e.for_version)]),
            });
        }
        if let Some(n) = e.sunc {
            facts.push(root.i18n.tv("exe.sunc", &[("n", &n.to_string())]));
        }
        if !facts.is_empty() {
            let detail = facts.join(" ");
            let more = note("info", detail.clone(), TEXT_2);
            let stamp = e.at.map(|at| super::now_text(when_at(at)));
            exe.push(fold(root, cx, "executor-info", root.tr("set.details"), finding().then_some(detail), stamp, vec![more]));
        }
        if own && st.roblox_hold_hours > 0 {
            let name = root.i18n.tv("exe.waits", &[("e", &e.name)]);
            let desc = root.i18n.tv("exe.waitsDesc", &[("e", &e.name)]);
            update_rows.push(row_el(name.clone(),
                div().flex().items_center().gap(px(4.)).child(div().min_w_0().child(name.clone()))
                    .child(explanation(root, "exe-waits-about", name, desc.clone())),
                finding().then_some(desc),
                switch("s-exe-waits", st.executor_waits, cx, |r, on, cx| set(r, SettingsPatch { executor_waits: Some(on), ..Default::default() }, cx)),
            ));
        }
    }
    let updates = if update_rows.is_empty() { Vec::new() } else { vec![section("refresh", root.tr("upd.title"), update_rows)] };
    out.extend(columns(wide, updates, vec![section("code", root.tr("exe.title"), exe)]));

    // ── builds seen here, newest first
    let hist = &ru.history;
    let mut list: Vec<AnyElement> = Vec::new();
    for (i, h) in hist.iter().enumerate() {
        let older = hist.get(i + 1);
        let note_word = if h.first {
            root.tr("ru.first")
        } else if older.is_some_and(|o| o.version == h.version) {
            root.tr("ru.sameVersion")
        } else {
            String::new()
        };
        // Said once, where it changes: the same "worked here" and the same installer on every row read as noise.
        let same_check = older.is_some_and(|o| o.check == h.check && o.worked == h.worked);
        let check = if i > 0 && same_check { None } else { watch_word(root, h.check.as_deref().unwrap_or_default(), h.worked, "rw.h") };
        let mut sub = when_text(root, &h.at.to_iso());
        if !h.source.is_empty() && older.is_none_or(|o| o.source != h.source) {
            sub = format!("{sub}, {}", h.source);
        }
        if !note_word.is_empty() {
            sub = format!("{sub}, {note_word}");
        }
        let version = h.version.clone();
        list.push(
            div()
                .px(px(ROW_X))
                .py(px(12.))
                .flex()
                .items_center()
                .gap(px(14.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(div().flex().items_center().gap(px(10.)).child(div().text_size(px(T_M)).font_features(tnum()).font_weight(FontWeight::SEMIBOLD).text_color(c(if i == 0 { TEXT } else { TEXT_2 })).child(version.clone())).when_some(check, |d, (tone, words)| d.child(badge(words, tone))))
                        .child(tip(div().id(("ru-sub", i)).text_size(px(T_S)).text_color(c(MUTED)).child(sub), Some(root.i18n.tv("ru.build", &[("b", &short_build(&h.build))])))),
                )
                .child(
                    Button::new(("ru-notes", i), root.tr("ru.notesShort"))
                        .small()
                        .quiet()
                        // (Roblox writes them for game creators, RobloxPage.tsx says.)
                        .tip(format!("{}, {}", root.tr("ru.notes"), root.tr("ru.notesHint")))
                        .icon_end("external")
                        .on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenReleaseNotes { version: version.clone().to_string() }))),
                )
                .into_any_element(),
        );
    }
    if list.is_empty() {
        list.push(note("info", root.tr("ru.none"), MUTED));
    }
    let last_seen = hist.first().map(|h| super::now_text(when_text(root, &h.at.to_iso())));
    // (A list that only grows: folded under its name.)
    out.push(group(None, vec![fold(root, cx, "rbx-history", root.tr("ru.history"), None, last_seen, list)]));
    out
}

// ───────────────────────── RobloxConfig ─────────────────────────

struct Level {
    id: &'static str,
    mode: &'static str,
    graphics: i64,
    fps: i64,
    volume: i64,
    ram: Option<i64>,
    trim: bool,
    cores: bool,
    /// Roblox's leanest drawing (Fast Flags): on, off, or as the person set it.
    flags: Option<bool>,
}

/// What each mode sets, all of it said on its card. "Play and farm" leaves the RAM limit as the person set it.
const LEVELS: [Level; 3] = [
    Level { id: "light", mode: "all", graphics: 1, fps: 20, volume: 0, ram: Some(512), trim: true, cores: true, flags: Some(true) },
    Level { id: "medium", mode: "all", graphics: 3, fps: 45, volume: -1, ram: None, trim: true, cores: true, flags: None },
    Level { id: "off", mode: "off", graphics: 0, fps: 0, volume: -1, ram: Some(0), trim: false, cores: false, flags: Some(false) },
];

/// The mode the settings match now ("light", "medium", "off"); None for the person's own (Easy setup reads it too).
pub(crate) fn level_now(st: &bk_base::state::SettingsDto) -> Option<&'static str> {
    let rc = &st.roblox_config;
    let mode = { let m = rc.mode.as_str(); if m.is_empty() { "off" } else { m } }.to_string();
    let (graphics, fps, volume) = (rc.graphics as i64, rc.fps as i64, rc.volume as i64);
    LEVELS
        .iter()
        .find(|l| {
            let rc_same = if l.mode == "off" { mode == "off" } else { mode == l.mode && graphics == l.graphics && fps == l.fps && volume == l.volume };
            rc_same
                && l.flags.is_none_or(|f| st.fast_flags == f)
                && l.ram.is_none_or(|r| st.ram_limit_mb as i64 == r)
                && st.trim_background == l.trim
                && st.split_cores == l.cores
        })
        .map(|l| l.id)
}

/// AFK farming once set the RAM limit to Auto and left the leanest drawing alone; it sets 512 MB and the leanest
/// drawing now. Settings still exactly as it left them are moved
/// to 512 MB, once on this PC, so the card stays picked and means what it says.
pub(crate) fn move_old_afk_farming(r: &mut crate::shell::Root) {
    let Some(set) = r.state.settings.as_ref() else { return };
    if crate::prefs::get("afkFarming512").is_some() {
        return;
    }
    let rc = &set.roblox_config;
    let old = rc.mode == "all"
        && rc.graphics == 1
        && rc.fps == 20
        && rc.volume == 0
        && set.ram_limit_mb == -1
        && set.trim_background
        && set.split_cores;
    crate::prefs::set("afkFarming512", json!(true));
    if old {
        r.send(Cmd::SetSettings(SettingsPatch { ram_limit_mb: Some(512), fast_flags: Some(true), ..Default::default() }));
    }
}

/// What picking a mode sends (setSettings), as its card does.
pub(crate) fn level_settings(id: &str) -> Option<SettingsPatch> {
    let l = LEVELS.iter().find(|l| l.id == id)?;
    Some(SettingsPatch {
        roblox_config: Some(RobloxConfigPatch { mode: Some(l.mode.into()), graphics: Some(l.graphics), fps: Some(l.fps), volume: Some(l.volume) }),
        trim_background: Some(l.trim),
        split_cores: Some(l.cores),
        ram_limit_mb: l.ram,
        fast_flags: l.flags,
        ..Default::default()
    })
}

/// "No limit" for Roblox's frame rate (core's FPS_UNLIMITED).
pub(crate) const FPS_MAX: i64 = 9999;

/// A Roblox setting (robloxConfig) picked by hand: one picked while nobody gets them gives them to every account again,
/// since picking it means wanting it.
pub(crate) fn set_rc(r: &mut Root, mut rc: RobloxConfigPatch, cx: &mut Context<Root>) {
    let off = r.state.settings.as_ref().map(|x| &x.roblox_config).map(|x| &x.mode).map(|v| v.as_str()).is_none_or(|m| m.is_empty() || m == "off");
    if off && rc.mode.is_none() {
        rc.mode = Some("all".into());
    }
    set(r, SettingsPatch { roblox_config: Some(rc), ..Default::default() }, cx);
}

/// A small head inside the card, over the rows of one kind.
fn sub_head(title: String) -> AnyElement {
    div()
        .px(px(ROW_X))
        .pt(px(16.))
        .pb(px(6.))
        .text_size(px(T_S))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(MUTED))
        .child(title)
        .into_any_element()
}

/// The mode picked last (for Custom's way back to it).
fn last_level() -> Option<&'static str> {
    let v = crate::prefs::get("rcLastLevel")?;
    let id = v.as_str()?.to_string();
    LEVELS.iter().map(|l| l.id).find(|l| *l == id)
}

fn st_of(r: &Root) -> &bk_base::state::SettingsDto {
    r.state.set()
}

/// The Roblox settings group, first in Staying in game: one mode in a row of four, what it sets under it, and
/// Custom with every setting it is made of.
pub(super) fn config(root: &Root, cx: &mut Context<Root>) -> Div {
    let st = st(root);
    let rc = &st.roblox_config;
    let mode = { let m = rc.mode.as_str(); if m.is_empty() { "off" } else { m } }.to_string();
    let (graphics, fps, volume) = (rc.graphics as i64, rc.fps as i64, rc.volume as i64);
    let accounts = root.accounts();
    let chosen = accounts.iter().filter(|a| a.use_roblox_config).count() as i64;
    let own_fps = accounts.iter().filter(|a| a.fps_cap > 0).count() as i64;
    let level = level_now(st);
    // Custom is shown on request, or by itself once the settings match no mode.
    let shown = if root.settings.rc_custom || level.is_none() { "own" } else { level.unwrap_or("own") };

    // The four modes as cards, an icon over each name; the one picked in the accent colour. Two by two where four
    // don't fit in a row.
    let mut cards: Vec<AnyElement> = Vec::new();
    let mut words = String::new();
    for (i, (id, ic)) in [("off", "roblox"), ("medium", "gamepad"), ("light", "moon"), ("own", "sliders")].into_iter().enumerate() {
        let on = id == shown;
        let name = root.tr(&format!("rc.level.{id}"));
        words.push_str(&format!("{name} {} ", root.tr(&format!("rc.level.{id}.says")).replace(" · ", ", ")));
        cards.push(
            hot(("rc-level", i))
                .flex_1()
                .min_w(px(108.))
                .p(px(12.))
                .flex()
                .flex_col()
                .items_start()
                .gap(px(10.))
                .rounded(px(R_M))
                .border_1()
                .map(|d| if on {
                    d.tones(ca(FACE, 0.12), ca(FACE, 0.12)).edge(ca(FACE, 0.55), ca(FACE, 0.55)).cursor_default()
                } else {
                    d.tones(ca(TEXT, 0.03), ca(TEXT, 0.07)).edge(ca(TEXT, 0.08), ca(TEXT, 0.18)).cursor_pointer()
                })
                .child(icon(ic, 20., if on { c(FACE) } else { c(MUTED) }))
                .child(
                    div()
                        .max_w_full()
                        .text_size(px(T_M))
                        .line_height(px(18.))
                        .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                        .child(name),
                )
                .on_click(cx.listener(move |r, _, _, cx| {
                    if id == "own" {
                        if let Some(l) = level {
                            crate::prefs::set("rcLastLevel", json!(l));
                        }
                        r.settings.rc_custom = true;
                        cx.notify();
                        return;
                    }
                    r.settings.rc_custom = false;
                    crate::prefs::set("rcLastLevel", json!(id));
                    if Some(id) == level {
                        cx.notify();
                        return;
                    }
                    if let Some(v) = level_settings(id) {
                        set(r, v, cx);
                    }
                }))
                .into_any_element(),
        );
    }
    let mut cards = cards.into_iter();
    let mut bar = div().px(px(ROW_X)).pt(px(16.)).flex().flex_wrap().gap(px(8.));
    for _ in 0..2 {
        bar = bar.child(div().flex_1().min_w(px(224.)).flex().gap(px(8.)).children(cards.by_ref().take(2)));
    }

    // Under the row: what the mode sets, a word each, and who gets it.
    let mut about = div().flex_1().min_w(px(200.)).flex().flex_col().gap(px(10.));
    let mut side = div().flex_none().flex().flex_wrap().items_center().gap(px(8.));
    if shown == "off" {
        about = about.child(div().text_size(px(T_M)).text_color(c(TEXT_2)).child(root.tr("rc.level.off.says")));
    } else if shown != "own" {
        let says = root.tr(&format!("rc.level.{shown}.says"));
        about = about
            .child(div().flex().flex_wrap().gap(px(6.)).children(says.split(" · ").map(|w| {
                div()
                    .px(px(10.))
                    .py(px(4.))
                    .rounded(px(R_S))
                    .bg(ca(WHITE, 0.05))
                    .border_1()
                    .border_color(c(LINE))
                    .text_size(px(T_S))
                    .text_color(c(TEXT_2))
                    .child(w.to_string())
            })))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.))
                    .text_size(px(T_S))
                    .text_color(c(MUTED))
                    .child(div().pt(px(1.)).child(icon("star", 13., c(MUTED))))
                    .child(div().flex_1().min_w_0().child(format!("{} {}", root.tr("rc.whoAll"), root.tr("rc.reopen")))),
            );
    } else {
        // The way back to the mode picked last, while the settings aren't that mode.
        let back = last_level().filter(|l| Some(*l) != level || root.settings.rc_custom);
        let says = root.tr("rc.level.own.says");
        about = about.child(div().text_size(px(T_M)).line_height(px(19.)).text_color(c(TEXT_2)).child(format!("{}. {}", says.trim_end_matches('.'), root.tr("rc.reopen"))));
        side = side.when_some(back, |d, l| {
                    d.child(Button::new("rc-back", root.i18n.tv("rc.back", &[("m", &root.tr(&format!("rc.level.{l}")))])).icon("refresh").small().quiet().on_click(cx.listener(move |r, _, _, cx| {
                        r.settings.rc_custom = false;
                        if level_now(st_of(r)) != Some(l) {
                            if let Some(v) = level_settings(l) {
                                set(r, v, cx);
                            }
                        }
                        cx.notify();
                    })))
                });
    }
    if own_fps > 0 {
        about = about.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.i18n.tn("rc.ownFps", own_fps, &[])));
    }
    // What the mode sets on the left, the ways to another set of settings at the right edge, as in every row.
    side = side.child(Button::new("rc-easy", root.tr("es.open")).icon("bulb").small().on_click(cx.listener(|r, _, window, cx| crate::pages::easy_setup::open(r, window, cx))));
    let foot = div().px(px(ROW_X)).pt(px(14.)).pb(px(16.)).flex().flex_wrap().items_center().gap(px(12.)).child(about).child(side);
    let head = div().flex().flex_col().child(bar).child(foot).into_any_element();
    let mut rows: Vec<AnyElement> = vec![found(&words, head)];

    if shown == "own" {
        // In game: what Roblox draws and plays.
        rows.push(sub_head(root.tr("rc.g.game")));
        let keep = root.tr("rc.keep");
        let off = mode == "off";
        let pick = |list: &[i64], v: i64| if list.contains(&v) { v } else { list[0] };
        let gl: Vec<i64> = std::iter::once(0).chain(1..=10).collect();
        let mut fl: Vec<i64> = vec![0, 15, 20, 30, 45, 60, 120, 144, 240, FPS_MAX];
        // A limit of the person's own (17, 18…: typed in the box) is in the list while it is the one set.
        if fps > 0 && !fl.contains(&fps) {
            fl.push(fps);
            fl.sort_unstable();
        }
        let vl: Vec<i64> = vec![-1, 0, 25, 50, 75, 100];
        // (With nobody getting them, each shows as Roblox has it.)
        let (graphics, fps, volume) = if off { (0, 0, -1) } else { (graphics, fps, volume) };
        let g_items = gl.iter().map(|&n| (n, if n == 0 { keep.clone() } else { n.to_string() }, false)).collect();
        let f_items = fl.iter().map(|&n| (n, if n == 0 { keep.clone() } else if n == FPS_MAX { root.tr("rc.fpsMax") } else { format!("{n} FPS") }, false)).collect();
        let v_items = vl.iter().map(|&n| (n, if n == -1 { keep.clone() } else if n == 0 { root.tr("rc.mute") } else { format!("{n}%") }, false)).collect();
        // ONE box: the number is typed in it, and its chevron opens the usual ones. What is typed is kept on Enter or
        // on leaving the box (shell.rs).
        let open = root.settings.menu == Some("s-rc-fps");
        let mut fps_box = field(&root.fps_box, None).w(px(150.)).h(px(H_M));
        if fps > 0 && fps != FPS_MAX {
            fps_box = fps_box.child(div().flex_none().text_color(c(MUTED)).child("FPS"));
        }
        fps_box = fps_box.child(
            hot("s-rc-fps")
                .size(px(24.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(R_S - 2.))
                .cursor_pointer()
                .child(icon(if open { "chevronUp" } else { "chevronDown" }, 14., c(MUTED)))
                .on_click(cx.listener(|r, _, _, cx| {
                    toggle_menu(r, "s-rc-fps");
                    cx.notify();
                })),
        );
        let mut fps_ctl = div().relative().flex_none().child(fps_box);
        let chosen_fps: std::rc::Rc<dyn Fn(&mut Root, i64, &mut Window, &mut Context<Root>)> = std::rc::Rc::new(|r, v, _, cx| set_rc(r, RobloxConfigPatch { fps: Some(v), ..Default::default() }, cx));
        if let Some(menu) = menu_pop(root, cx, "s-rc-fps", f_items, Vec::new(), &pick(&fl, fps), chosen_fps) {
            fps_ctl = fps_ctl.child(menu);
        }
        rows.push(setting(root, "rc.fps", "rc.fpsDesc", fps_ctl));
        rows.push(row_below(root.tr("rc.graphics"), None, chips(root, cx, "s-rc-graphics", g_items, &pick(&gl, graphics), |r, v, cx| set_rc(r, RobloxConfigPatch { graphics: Some(v), ..Default::default() }, cx))));
        rows.push(row_below(root.tr("rc.volume"), None, chips(root, cx, "s-rc-volume", v_items, &pick(&vl, volume), |r, v, cx| set_rc(r, RobloxConfigPatch { volume: Some(v), ..Default::default() }, cx))));
        // Fast Flags go to the same accounts as the rest; a Bloxstrap-style launcher writes its own over Bloxkeep's: said here.
        let updater = root.state.roblox_version.updater.as_ref().map(|v| v.as_str()).unwrap_or_default();
        let overridden = !updater.is_empty() && updater != "Roblox" && st.launch_via.as_str() != "direct";
        let mut flags_desc = root.tr("rc.flagsDesc");
        if overridden {
            flags_desc = format!("{flags_desc} {}", root.i18n.tv("rc.flagsOver", &[("l", updater)]));
        }
        rows.push(row(
            root.tr("rc.noEffects"),
            Some(flags_desc),
            switch("s-rc-flags", st.fast_flags && !off, cx, move |r, on, cx| {
                let mut v = SettingsPatch { fast_flags: Some(on), ..Default::default() };
                if on && off {
                    v.roblox_config = Some(RobloxConfigPatch { mode: Some("all".into()), ..Default::default() });
                }
                set(r, v, cx);
            }),
        ));

        // RAM and CPU: what Bloxkeep does to the windows.
        rows.push(sub_head(root.tr("set.g.memory")));
        rows.extend(memory_rows(root, st, cx));

        // Who gets them.
        rows.push(sub_head(root.tr("rc.mode")));
        let modes = ["off", "all", "marked"].into_iter().map(|m| (m.to_string(), root.tr(&format!("rc.mode.{m}")), false)).collect();
        let hint = match mode.as_str() {
            "off" => None,
            "all" => Some(root.tr("rc.hint.all")),
            _ => Some(root.i18n.tn("rc.hint.chosen", chosen, &[])),
        };
        let picking = root.settings.rc_pick.is_some();
        let pick_link = (mode == "marked" && !picking).then(|| {
            link_text("rc-pick", root.tr("rc.pick"), cx, |r, _, cx| {
                if r.accounts().is_empty() {
                    r.toast = Some((r.tr("rc.noAccounts"), "info".into()));
                } else {
                    r.settings.rc_pick = Some(r.accounts().iter().filter(|a| a.use_roblox_config).map(|a| a.id.as_str().to_string()).collect());
                }
                cx.notify();
            })
        });
        let desc = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .when_some(hint, |d, h| d.child(div().text_size(px(T_S)).font_weight(FontWeight::NORMAL).text_color(c(MUTED)).child(h)))
            .children(pick_link);
        rows.push(row_el(
            root.tr("rc.mode"),
            div().flex().flex_col().gap(px(3.)).child(root.tr("rc.mode")).child(desc),
            None,
            chips(root, cx, "s-rc-mode", modes, &mode, |r, v, cx| set(r, SettingsPatch { roblox_config: Some(RobloxConfigPatch { mode: Some(v.to_string()), ..Default::default() }), ..Default::default() }, cx)),
        ));
        if picking {
            rows.push(rc_picker(root, cx));
        }
    }
    // The main account: which ones are, and a way to choose them, beside the settings that leave it out (people
    // didn't find the ⋮ menu's line). The star on an account's card sets it too.
    let mains: Vec<String> = root.accounts().iter().filter(|a| a.is_main).map(crate::pages::accounts::label).collect();
    let now = if mains.is_empty() { root.tr("main.none") } else { mains.join(", ") };
    let picking = root.settings.main_pick.is_some();
    rows.push(setting(root, "m.main", "main.desc",
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().max_w(px(260.)).truncate().text_size(px(T_M)).text_color(c(if mains.is_empty() { MUTED } else { TEXT_2 })).child(now))
            .when(!picking, |d| {
                d.child(Button::new("s-main-pick", root.tr("main.choose")).icon("star").small().on_click(cx.listener(|r, _, _, cx| {
                    if r.accounts().is_empty() {
                        r.toast = Some((r.tr("rc.noAccounts"), "info".into()));
                    } else {
                        r.settings.main_pick = Some(r.accounts().iter().filter(|a| a.is_main).map(|a| a.id.as_str().to_string()).collect());
                    }
                    cx.notify();
                })))
            }),
    ));
    if picking {
        rows.push(main_picker(root, cx));
    }
    section("gamepad", root.tr("rcfg.title"), rows)
}

/// Custom's RAM and CPU rows: the RAM limit, Save RAM, the played window first, the CPU limit, the CPU limit for all
/// Roblox (and putting them on windows already open, with a limit picked).
fn memory_rows(root: &Root, st: &bk_base::state::SettingsDto, cx: &mut Context<Root>) -> Vec<AnyElement> {
    let ram = st.ram_limit_mb as i64;
    let mb = |n: f64| crate::lang::cur().mb(n);
    let rams: Vec<(i64, String, bool)> = vec![
        (0, root.tr("set.ramLimitOff"), false),
        (-1, root.tr("set.ramLimitAuto"), false),
        (512, mb(512.), false),
        (768, mb(768.), false),
        (1024, mb(1024.), false),
        (1536, mb(1536.), false),
        (2048, mb(2048.), false),
    ];
    let cpu = st.cpu_limit as i64;
    let cpus: Vec<(i64, String, bool)> = [0, 1, 2, 3, 5, 10, 15, 20, 30, 50].into_iter().map(|n| (n, if n == 0 { root.tr("set.ramLimitOff") } else { format!("{n} %") }, false)).collect();
    let total = st.cpu_total as i64;
    let totals: Vec<(i64, String, bool)> = [0, 10, 20, 30, 40, 50, 60, 75].into_iter().map(|n| (n, if n == 0 { root.tr("set.ramLimitOff") } else { format!("{n} %") }, false)).collect();
    let cores = &st.cores;
    let cores_desc = if cores.hybrid {
        root.i18n.tv("set.coresDesc", &[("e", &cores.efficient.to_string())])
    } else {
        root.tr("set.coresDescOne")
    };
    let mut rows = vec![
        setting(root, "set.ramLimit", "set.ramLimitDesc", chips(root, cx, "s-ram", rams, &ram, |r, v, cx| set(r, SettingsPatch { ram_limit_mb: Some((v) as i64), ..Default::default() }, cx))),
        setting(root, "set.trim", "set.trimDesc", switch("s-trim", st.trim_background, cx, |r, on, cx| set(r, SettingsPatch { trim_background: Some(on), ..Default::default() }, cx))),
        setting(root, "set.mute", "set.muteDesc", switch("s-mute", st.mute_background, cx, |r, on, cx| set(r, SettingsPatch { mute_background: Some(on), ..Default::default() }, cx))),
        row(root.tr("set.cores"), Some(cores_desc), switch("s-cores", st.split_cores, cx, |r, on, cx| set(r, SettingsPatch { split_cores: Some(on), ..Default::default() }, cx))),
        setting(root, "set.cpuLimit", "set.cpuLimitDesc", chips(root, cx, "s-cpu", cpus, &cpu, |r, v, cx| set(r, SettingsPatch { cpu_limit: Some((v) as i64), ..Default::default() }, cx))),
        setting(root, "set.cpuTotal", "set.cpuTotalDesc", chips(root, cx, "s-cpu-total", totals, &total, |r, v, cx| set(r, SettingsPatch { cpu_total: Some((v) as i64), ..Default::default() }, cx))),
    ];
    // Only with a limit picked (RAM or CPU: the switch covers both): with none, there is nothing to put on open windows.
    if ram != 0 || cpu != 0 {
        rows.push(setting(root, "set.ramLimitOpen", "set.ramLimitOpenDesc", switch("s-ram-open", st.ram_limit_open, cx, |r, on, cx| set(r, SettingsPatch { ram_limit_open: Some(on), ..Default::default() }, cx))));
    }
    rows
}

/// The accounts ticked as main ones, then kept (the app's setMain, the ticked on and the rest off).
fn main_picker(root: &Root, cx: &mut Context<Root>) -> AnyElement {
    let ticked = root.settings.main_pick.clone().unwrap_or_default();
    let mut list: Vec<crate::shell::AccountDto> = root.accounts().to_vec();
    list.sort_by_key(|a| crate::pages::accounts::label(a).to_lowercase());
    let all: Vec<String> = list.iter().map(|a| a.id.as_str().to_string()).collect();
    picker(
        root,
        "main-pick",
        root.tr("main.pickText"),
        list.iter().map(|a| (a.id.clone(), crate::pages::accounts::label(a), at_name(a))).collect(),
        &ticked,
        cx,
        |r, id, on| {
            if let Some(set) = r.settings.main_pick.as_mut() {
                if on { set.insert(id) } else { set.remove(&id) };
            }
        },
        vec![],
        move |r, cx| {
            let on: Vec<String> = r.settings.main_pick.clone().unwrap_or_default().into_iter().collect();
            let off: Vec<String> = all.iter().filter(|id| !on.contains(id)).cloned().collect();
            let Some(link) = r.link.clone() else { return };
            let calls = [(on, true), (off, false)];
            cx.spawn(async move |this, cx| {
                for (ids, enabled) in calls {
                    if ids.is_empty() {
                        continue;
                    }
                    match link.typed::<()>(Cmd::SetMain { on: enabled, ids: ids.iter().map(|x| x.to_string()).collect() }).await {
                        Ok(Ok(_)) => {}
                        Ok(Err(e)) => {
                            let _ = this.update(cx, |r, cx| {
                                r.toast = Some((e, "bad".into()));
                                cx.notify();
                            });
                            return;
                        }
                        // No answer (the app's pipe dropped): the picker stays open, nothing said kept.
                        Err(_) => return,
                    }
                }
                let _ = this.update(cx, |r, cx| {
                    r.settings.main_pick = None;
                    let text = r.tr("main.saved");
                    r.ok(text);
                    cx.notify();
                });
            })
            .detach();
        },
        |r| r.settings.main_pick = None,
    )
}

/// The accounts that get the settings, ticked in place under the row; Done saves them.
fn rc_picker(root: &Root, cx: &mut Context<Root>) -> AnyElement {
    let ticked = root.settings.rc_pick.clone().unwrap_or_default();
    let mut list: Vec<crate::shell::AccountDto> = root.accounts().to_vec();
    list.sort_by_key(|a| crate::pages::accounts::label(a).to_lowercase());
    let all: Vec<String> = list.iter().map(|a| a.id.as_str().to_string()).collect();
    picker(
        root,
        "rc-pick",
        root.tr("rc.pickText"),
        list.iter().map(|a| (a.id.clone(), crate::pages::accounts::label(a), at_name(a))).collect(),
        &ticked,
        cx,
        |r, id, on| {
            if let Some(set) = r.settings.rc_pick.as_mut() {
                if on { set.insert(id) } else { set.remove(&id) };
            }
        },
        vec![],
        move |r, cx| {
            let on: Vec<String> = r.settings.rc_pick.clone().unwrap_or_default().into_iter().collect();
            let off: Vec<String> = all.iter().filter(|id| !on.contains(id)).cloned().collect();
            let n = on.len() as i64;
            let Some(link) = r.link.clone() else { return };
            let calls = [(on, true), (off, false)];
            cx.spawn(async move |this, cx| {
                for (ids, enabled) in calls {
                    if ids.is_empty() {
                        continue;
                    }
                    match link.typed::<()>(Cmd::SetUseRobloxConfig { enabled, ids: ids.iter().map(|x| x.to_string()).collect() }).await {
                        Ok(Ok(_)) => {}
                        Ok(Err(e)) => {
                            let _ = this.update(cx, |r, cx| {
                                r.toast = Some((e, "bad".into()));
                                cx.notify();
                            });
                            return;
                        }
                        // No answer (the app's pipe dropped): the picker stays open, nothing said picked.
                        Err(_) => return,
                    }
                }
                let _ = this.update(cx, |r, cx| {
                    r.settings.rc_pick = None;
                    let text = r.i18n.tn("rc.picked", n, &[]);
                    r.ok(text);
                    cx.notify();
                });
            })
            .detach();
        },
        |r| r.settings.rc_pick = None,
    )
}

/// "@name" under an account's label in a picker.
pub(super) fn at_name(a: &crate::shell::AccountDto) -> String {
    let u = a.username.as_str();
    if u.is_empty() { String::new() } else { format!("@{u}") }
}
