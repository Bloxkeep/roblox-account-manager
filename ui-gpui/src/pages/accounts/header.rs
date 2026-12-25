// ───────────────────────── the header: counts, tools and add menus ─────────────────────────
use super::*;
/// What the header counts of the accounts: its chips (for the group picked and the search typed), its summary, and
/// the ones Select all picks. Made again only when what it comes from changes (`shown_key`), not on every frame of a
/// scroll: with 1,000 accounts the passes over them took 4 ms a frame.
pub(super) struct Tally {
    pub(super) playing: usize,
    pub(super) picked_group: Option<String>,
    pub(super) grouped: usize,
    pub(super) in_game: usize,
    pub(super) online: usize,
    pub(super) local: usize,
    pub(super) invalid: usize,
    pub(super) banned: usize,
    pub(super) strays: Vec<AccountDto>,
    pub(super) dropped: usize,
    pub(super) look: usize,
    pub(super) open: usize,
    pub(super) pickable: Vec<String>,
}

thread_local! {
    pub(super) static TALLY: std::cell::RefCell<Option<(ShownKey, std::rc::Rc<Tally>)>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn tally(root: &Root, all: &[AccountDto], typed: String, cx: &App) -> std::rc::Rc<Tally> {
    let key = shown_key(root, typed, Some(root.acc_filter), root.acc_group.clone(), cx);
    if let Some(t) = TALLY.with(|c| c.borrow().as_ref().filter(|(k, _)| *k == key).map(|(_, t)| t.clone())) {
        return t;
    }
    let typed = key.query.as_str();
    // The chips count the group picked and the search typed, as the list shows them ("All 500" over three rows read
    // wrong); in a group, empty ones go.
    let picked_group = root.acc_group.clone().filter(|g| all.iter().any(|a| a.group.as_str() == g));
    let grouped: Vec<&AccountDto> = all.iter().filter(|a| picked_group.as_deref().is_none_or(|g| a.group.as_str() == g) && found(a, typed)).collect();
    let strays = others(root, cx);
    let open = all.iter().filter(|a| is_local(a)).count() + strays.len();
    let names = groups::names(all);
    let now = root.acc_group.clone().filter(|g| names.contains(g));
    let seen: Vec<&AccountDto> = all.iter().filter(|a| passes(a, root.acc_filter, typed)).filter(|a| now.as_deref().is_none_or(|g| a.group.as_str() == g)).collect();
    let farm: Vec<String> = seen.iter().filter(|a| !a.is_main).map(|a| id_of(a)).collect();
    let pickable: Vec<String> = if farm.is_empty() { seen.iter().map(|a| id_of(a)).collect() } else { farm };
    let t = std::rc::Rc::new(Tally {
        playing: all.iter().filter(|a| in_game(a)).count(),
        grouped: grouped.len(),
        in_game: grouped.iter().filter(|a| in_game(a)).count(),
        online: grouped.iter().filter(|a| is_online(a)).count(),
        local: grouped.iter().filter(|a| is_local(a)).count(),
        invalid: grouped.iter().filter(|a| signed_out(a)).count(),
        banned: grouped.iter().filter(|a| banned(a)).count(),
        picked_group,
        dropped: all.iter().filter(|a| is_kicked(a)).count(),
        look: all.iter().filter(|a| !is_local(a) && !launching(a) && (signed_out(a) || banned(a))).count(),
        open,
        strays,
        pickable,
    });
    TALLY.with(|c| *c.borrow_mut() = Some((key, t.clone())));
    t
}

/// The RAM of these accounts' windows on this PC, each as `ram_mb` gives it, with the windows and the app's figures
/// looked up once (`ram_mb` alone looks through them all for every account). The figures change without the state,
/// so the sum isn't kept.
pub(super) fn ram_total<'a>(root: &Root, accounts: impl Iterator<Item = &'a AccountDto>, cx: &App) -> f64 {
    let mut by_id: std::collections::HashMap<&str, &bk_base::events::MonitorTile> = std::collections::HashMap::new();
    let mut by_pid: std::collections::HashMap<i64, &bk_base::events::MonitorTile> = std::collections::HashMap::new();
    let windows = root.windows(cx);
    for w in windows.iter() {
        by_id.entry(w.id.as_str()).or_insert(w);
        by_pid.entry(i64::from(w.pid)).or_insert(w);
    }
    let metrics = root.metrics(cx);
    let mut figures: std::collections::HashMap<&str, i64> = std::collections::HashMap::new();
    for m in &metrics.accounts {
        figures.entry(&m.id).or_insert(m.ram_mb);
    }
    accounts
        .filter(|a| is_local(a))
        .filter_map(|a| {
            // (As window_of: another PC's window by its handle, an account's by its process.)
            let w = if foreign(a) { by_id.get(a.foreign.as_deref().unwrap_or_default()) } else { a.pid().and_then(|p| by_pid.get(&p)) };
            if let Some(mb) = w.map(|w| w.ram_mb as f64).filter(|m| *m > 0.) {
                return Some(mb);
            }
            figures.get(a.id.as_str()).map(|mb| *mb as f64)
        })
        .sum()
}

/// The title and count with a quiet summary under them (who plays, their RAM, what needs a look), the search and Add on
/// that line; the filters under them, and at their right one row of quiet tools, all of one height.
pub(super) fn header(root: &Root, all: &[AccountDto], width: f32, rows: bool, cx: &mut Context<Root>) -> impl IntoElement {
    // Short of room (a window about 1180 wide): the tools keep the value chosen and drop their names.
    let compact = width < 1300.;
    // Cards or a list (the web page's layout switch): kept by the app with the sort, so it is the same next time.
    // Cards, a list, or the Roblox windows (the Game monitor): the windows one named, with how many are open.
    let n_win = root.windows(cx).len();
    let mut views: Vec<Hot> = [("cards", "grid", false), ("list", "rows", true)]
        .into_iter()
        .map(|(key, mark, list)| {
            let tip: SharedString = root.tr(&format!("layout.{key}")).into();
            view_choice(SharedString::from(format!("acc-layout-{key}")), mark, !root.acc_win && rows == list).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()).on_click(cx.listener(move |r, _, _, cx| {
                cx.default_global::<menu::Ui>().list = Some(list);
                r.send(Cmd::SetSettings(SettingsPatch { layout: Some(key.to_string()), ..Default::default() }));
                set_win_view(r, false);
                cx.notify();
            }))
        })
        .collect();
    views.push(
        segment("acc-layout-windows", root.acc_win)
            .h(px(TOOL_H - 6.))
            .px(px(10.))
            .gap(px(6.))
            .rounded(px(R_S - 2.))
            .text_size(px(T_M))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if root.acc_win { crate::theme::on_text() } else { c(TEXT_2) })
            .child(icon("screens", 15., if root.acc_win { crate::theme::on_text() } else { c(TEXT_2) }))
            .when(!compact, |d| d.child(root.tr("mon.title")))
            .when(n_win > 0, |d| d.child(div().text_color(if root.acc_win { crate::theme::on_text() } else { c(MUTED) }).child(n_win.to_string())))
            .on_click(cx.listener(|r, _, _, cx| {
                set_win_view(r, true);
                cx.notify();
            })),
    );
    let layout = view_switch("acc-layout", views);
    let typed = root.acc_search.read(cx).value().to_string();
    let t = tally(root, all, typed, cx);
    let playing = t.playing;
    let mut chips = vec![(Filter::All, root.tr("chip.all"), t.grouped)];
    for (f, key, n) in [(Filter::Playing, "chip.ingame", t.in_game), (Filter::Online, "chip.online", t.online), (Filter::Offline, "chip.offline", t.grouped - t.online)] {
        if t.picked_group.is_none() || n > 0 || root.acc_filter == f {
            chips.push((f, root.tr(key), n));
        }
    }
    // (Shown only while there are some: open on this PC, needing a sign-in, and banned.)
    for (f, key, n) in [(Filter::Local, "chip.local", t.local), (Filter::Invalid, "chip.invalid", t.invalid), (Filter::Banned, "chip.banned", t.banned)] {
        if n > 0 || root.acc_filter == f {
            chips.push((f, root.tr(key), n));
        }
    }
    // The page at a glance, in muted words: who plays (or that Roblox isn't open), their windows' RAM, who dropped,
    // how many need a look.
    let ram = ram_total(root, all.iter().chain(t.strays.iter()), cx);
    let (dropped, look) = (t.dropped, t.look);
    // (A window open with nobody in a game, or one Bloxkeep didn't open: "Roblox not open" stood over a bar that
    // said "1 Roblox window", a screenshot.)
    let open = t.open;
    let first = if playing > 0 {
        root.i18n.tn("acc.sum.playing", playing as i64, &[])
    } else if open > 0 {
        root.i18n.tn("ui.robloxWindows", open as i64, &[("n", &open.to_string())])
    } else {
        root.tr("acc.sum.idle")
    };
    let mut summary = vec![(first, None)];
    if ram > 0. {
        summary.push((mb_text(ram), None));
    }
    // About how many windows this PC runs at once, measured from the person's own windows (core/capacity.rs).
    if let Some(n) = root.metrics(cx).fit.as_ref().map(|f| f.max) {
        summary.push((root.i18n.tv("cap.fits", &[("n", &n.to_string())]), None));
    }
    if dropped > 0 {
        summary.push((root.i18n.tv("ui.droppedN", &[("n", &dropped.to_string())]), None));
    }
    if look > 0 {
        summary.push((root.i18n.tn("acc.sum.look", look as i64, &[]), None));
    }
    // (Narrow, they go on a line of their own over the whole width: beside the search they took three.)
    let shows_facts = !all.is_empty() && (root.window_h.get() >= 620. || root.selected.is_empty());
    let narrow = width < 1000.;
    let (beside, under) = if !shows_facts { (None, None) } else if narrow { (None, Some(facts(summary))) } else { (Some(facts(summary)), None) };
    // The group shown, when the accounts have any (picked in the Group tool beside Sort: pages/accounts/groups.rs).
    // The order: kept by the app, so it is the same next time; under it, the order Play opens the picked accounts in.
    let how = root.state.settings.as_ref().map(|x| x.sort.as_str()).filter(|v| !v.is_empty()).unwrap_or("name").to_string();
    let mut items: Vec<DropItem> = ["name", "status", "recent", "order"]
        .into_iter()
        .map(|key| {
            let f: DropAct = std::rc::Rc::new(move |r, _, cx| {
                // Shown at once: the app only remembers this one and sends no new state for it (set_settings' "quick"
                // keys: the web page showed it itself), so the list kept its old order until some other change came.
                r.edit_state(cx, |s| {
                    if let Some(st) = s.settings.as_mut() {
                        st.sort = key.to_string();
                    }
                });
                r.send(Cmd::SetSettings(SettingsPatch { sort: Some(key.to_string()), ..Default::default() }));
                cx.notify();
            });
            (root.tr(&format!("sort.{key}")), how == key, f)
        })
        .collect();
    items.push((LINE_ITEM.to_string(), false, std::rc::Rc::new(|_, _, _| {})));
    items.push((root.tr("lo.edit"), false, std::rc::Rc::new(|r, window, cx| open_order(r, window, cx))));
    let shown = root.tr(&format!("sort.{how}"));
    let sorts = drop_list(root, "acc-sort", "sort", Some(root.tr("sort.label")), shown, items, cx);
    // Select all: the ones shown; the main accounts (the ones played on) are left out, unless they are all there is.
    let pickable = &t.pickable;
    let none = pickable.is_empty();
    // (Named at every width: short of room the tools take a line of their own under the filters, review 2.5.)
    // (With all of them picked it unpicks them, and says so.)
    let all_picked = !none && pickable.len() == root.selected.len() && pickable.iter().all(|id| root.selected.contains(id));
    let all_words: SharedString = crate::pages::lock::plain(root.tr(if all_picked { "acc.selectNone" } else { "acc.selectAll" })).into();
    let pick_all = tool("acc-pick-all", Some(if all_picked { "x" } else { "check" }), false).child(all_words).map(|d| {
        if none {
            d.opacity(0.45).cursor_default()
        } else {
            d.on_click(cx.listener(|r, _, window, cx| {
                key(r, Key::All, window, cx);
                cx.notify();
            }))
        }
    });
    let tools = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .child(layout)
        .child(tool_rule())
        .child(sorts)
        // Which group shows, and the group the selected accounts go in (pages/accounts/groups.rs).
        .child(groups::button(root, all, cx))
        // Windows: Open Roblox only, hide or show them all, and Arrange's layouts as pictures (pages/snap.rs).
        .child(crate::pages::snap::button(root, false, cx))
        .child(tool_rule())
        .child(pick_all);
    div()
        .flex_none()
        .px(px(SIDE_PAD))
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
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap(px(10.))
                                .child(div().text_size(px(T_TITLE)).line_height(px(38.)).font_weight(FontWeight::BOLD).child(root.tr("acc.title")))
                                .child(div().text_size(px(T_TITLE)).line_height(px(38.)).text_color(c(MUTED)).font_features(tnum()).child(all.len().to_string())),
                        )
                        // (Not in a low window while the selected accounts' bar is up: its three lines were the
                        // list's last room, 860×500.)
                        .children(beside),
                )
                .child(
                    div()
                        .w(px(if width < 900. { 220. } else { 280. }))
                        .min_w(px(140.))
                        .flex_shrink(1.)
                        .child(field(&root.acc_search, Some("search"))),
                )
                // Online status asked again now (the app's refreshPresence; its icon turns until it answers).
                .child({
                    let busy = cx.try_global::<menu::Ui>().is_some_and(|u| u.refreshing);
                    IconButton::new("acc-refresh", "refresh").size(H_L).busy(busy).tip(root.tr("acc.refreshTip")).on_click(cx.listener(|r, _, _, cx| refresh(r, cx)))
                })
                .child(tools_menu(root, all, cx))
                // Add account, and the other ways to add one beside it: one yellow button split by a hairline, as the C#
                // page's (the arrow was a separate dark square).
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .rounded(px(R_M + 1.))
                        .bg(c(FACE))
                        .child(Button::new("acc-add", root.tr("acc.add")).icon("userPlus").primary().on_click(cx.listener(|r, _, _, cx| r.add_account(cx))))
                        .child(div().w(px(1.)).h(px(22.)).bg(ca(INK, 0.22)))
                        .child(add_menu(root, cx)),
                ),
        )
        .children(under.map(|f| f.mt(px(-10.))))
        // No Roblox on this PC: nothing can open until it is installed (the web page's sidebar card); Get Roblox opens
        // Roblox's download page.
        .when(!root.state.roblox_installed, |d| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(14.))
                    .py(px(8.))
                    .rounded(px(R_M))
                    .bg(tinted(PANEL, BAD, 0.07))
                    .border_1()
                    .border_color(ca(BAD, 0.3))
                    .child(icon("alert", 16., c(BAD)))
                    .child(div().flex_1().min_w_0().text_size(px(T_M)).text_color(c(TEXT_2)).child(root.tr("side.noRoblox")))
                    .child(Button::new("acc-get-roblox", root.tr("acc.getRoblox")).icon("download").small().on_click(|_, _, cx| cx.open_url("https://www.roblox.com/download"))),
            )
        })
        // (No accounts yet: nothing to filter, sort or lay out; the start below says what to do.)
        .when(!all.is_empty(), |d| {
            d.child(
                // One row: the filters take what the tools leave; short of room (about 1180 wide), the tools on a line
                // of their own under them, with their names (icons alone read as "All", "Name" and a picture).
                div()
                    .flex()
                    .when(compact, |d| d.flex_col().items_start().gap(px(10.)))
                    .when(!compact, |d| d.items_center().gap(px(12.)))
                    .child(
                        div().relative().when(compact, |d| d.w_full()).when(!compact, |d| d.flex_1()).min_w_0().flex().flex_wrap().items_center().gap(px(if compact { 2. } else { 4. })).child(flow_from("acc-filters")).children(chips.into_iter().map(|(f, text, count)| {
                            let on = root.acc_filter == f;
                            let dot = match f {
                                Filter::All => None,
                                Filter::Playing => Some(OK),
                                Filter::Online => Some(ONLINE),
                                Filter::Offline => Some(MUTED),
                                Filter::Invalid => Some(BAD),
                                Filter::Banned => Some(MUTED),
                                Filter::Local => Some(OK),
                            };
                            chip(SharedString::from(format!("chip-{text}")), on)
                                .h(px(TOOL_H))
                                .when(compact, |d| d.px(px(8.)))
                                .when_some(dot, |d, col| d.child(div().size(px(7.)).flex_none().rounded_full().bg(c(col))))
                                .child(text)
                                .child(chip_count(count, on))
                                .on_click(cx.listener(move |r, _, _, cx| {
                                    r.acc_filter = f;
                                    cx.notify();
                                }))
                        })).child(flow_to()),
                    )
                    .child(tools),
            )
        })
        // Multi-Roblox off: opening one more account closes the window before it (the web page said so in its
        // sidebar card, "Off: one Roblox window at a time", and in Multi-Roblox's box); said here, where Play is.
        .when(Some(root.state.multi.enabled) == Some(false) && all.len() > 1, |d| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(14.))
                    .py(px(8.))
                    .rounded(px(R_M))
                    .map(|d| glass_ground(d, R_M - 1.))
                    .border_1()
                    .border_color(ca(WARN, 0.3))
                    .child(icon("alert", 16., c(WARN)))
                    .child(div().flex_1().min_w_0().text_size(px(T_M)).text_color(c(TEXT_2)).child(root.tr("mh.off")))
                    .child(Button::new("acc-multi-on", root.tr("mh.enable")).icon("layers").small().on_click(cx.listener(|r, _, window, cx| r.multi_help(window, cx)))),
            )
        })
}

/// Refresh: the accounts' online status asked again (app.js's refresh-presence); only a click that did nothing is said.
pub(super) fn refresh(r: &mut Root, cx: &mut Context<Root>) {
    if cx.try_global::<menu::Ui>().is_some_and(|u| u.refreshing) {
        return;
    }
    let Some(link) = r.link.clone() else { return };
    cx.default_global::<menu::Ui>().refreshing = true;
    let rx = link.typed::<Option<bk_base::reply::PresenceSkipped>>(Cmd::RefreshPresence);
    answer(rx, cx, move |r, answer, cx| {
        cx.default_global::<menu::Ui>().refreshing = false;
        match answer {
            Ok(Ok(v)) => {
                if v.is_some_and(|x| x.skipped) {
                    r.toast = Some((r.tr("t.refreshBusy"), "info".into()));
                }
            }
            Ok(Err(e)) => r.toast = Some((e.to_string(), "error".into())),
            Err(_) => {}
        }
        cx.notify();
    });
    cx.notify();
}

/// A line of an icon menu: its icon, words, whether it is a danger (red), and what picking it does; None: a hairline.
/// (None for the act: the line greyed, as a disabled item of the web page's menus.)
pub(super) type MenuLine = Option<(&'static str, String, bool, Option<DropAct>)>;

/// An icon button with a short menu under it (the header's ⋮, Add's other ways), on the same open/closed state as the
/// toolbar's lists, so one of them is open at a time.
pub(super) fn icon_menu(root: &Root, key: &'static str, button: IconButton, width: f32, lines: Vec<MenuLine>, cx: &mut Context<Root>) -> Div {
    let open = root.acc_drop == Some(key);
    let button = if open { button.no_tip() } else { button };
    let mut wrap = div().relative().flex_none().child(button.selected(open).on_click(cx.listener(move |r, _, _, cx| {
        let just = r.acc_drop_closed.is_some_and(|(k, at)| k == key && at.elapsed().as_millis() < 300);
        r.acc_drop_closed = None;
        r.acc_drop = if just || r.acc_drop == Some(key) { None } else { Some(key) };
        cx.notify();
    })));
    if pop_alive(key, open) {
        let mut menu = div()
            .id(SharedString::from(format!("{key}-menu")))
            .occlude()
            .w(px(width))
            .p(px(4.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(move |r, _, _, cx| {
                if r.acc_drop == Some(key) {
                    r.acc_drop = None;
                    r.acc_drop_closed = Some((key, std::time::Instant::now()));
                    cx.notify();
                }
            }));
        for (i, l) in lines.into_iter().enumerate() {
            let Some((mark, text, danger, f)) = l else {
                menu = menu.child(div().h(px(1.)).my(px(4.)).mx(px(6.)).bg(c(LINE)));
                continue;
            };
            let tone = if danger { BAD } else { TEXT };
            let row = menu_row((key, 2000 + i)).child(icon(mark, 14., c(if danger { BAD } else { TEXT_2 }))).child(div().min_w_0().flex_1().truncate().child(text));
            menu = menu.child(match f {
                Some(f) => row.text_color(c(tone)).on_click(cx.listener(move |r, _, window, cx| {
                    r.acc_drop = None;
                    f(r, window, cx);
                    cx.notify();
                })),
                None => row.opacity(0.45).cursor_default(),
            });
        }
        wrap = wrap.child(popup(PopAt::BelowRight(H_L + 10.), SharedString::from(format!("{key}-pop")), open, menu));
    }
    wrap
}

/// The header's ⋮ (app.js's tools-menu): check every sign-in, the launch order, close or end every Roblox, the guide.
pub(super) fn tools_menu(root: &Root, all: &[AccountDto], cx: &mut Context<Root>) -> Div {
    let some = !all.is_empty();
    let act = |f: fn(&mut Root, &mut Window, &mut Context<Root>)| -> Option<DropAct> { Some(std::rc::Rc::new(f)) };
    let mut lines: Vec<MenuLine> = Vec::new();
    if some {
        // (Greyed while a check runs, as app.js's S.app.checking.)
        let checking = root.state.checking;
        lines.push(Some(("refresh", root.tr("m.checkAll"), false, if checking { None } else { act(|r, _, cx| check_accounts(r, Vec::new(), cx)) })));
    }
    if all.len() > 1 {
        lines.push(Some(("sort", root.tr("m.launchOrder"), false, act(|r, window, cx| open_order(r, window, cx)))));
    }
    if !lines.is_empty() {
        lines.push(None);
    }
    lines.push(Some(("power", root.tr("m.closeAll"), true, act(|r, window, cx| r.close_all(false, window, cx)))));
    lines.push(Some(("x", root.tr("m.killAll"), true, act(|r, window, cx| r.close_all(true, window, cx)))));
    lines.push(None);
    lines.push(Some(("book", root.tr("help.title"), false, act(|r, _, _| r.send(Cmd::OpenGuide)))));
    icon_menu(root, "acc-tools", IconButton::new("acc-tools-btn", "more").size(H_L).tip(root.tr("acc.moreTip")), 280., lines, cx)
}

/// Beside Add account (app.js's add-menu): the other ways to add one, from another Bloxkeep file, and roblox.com.
pub(super) fn add_menu(root: &Root, cx: &mut Context<Root>) -> Div {
    let act = |f: fn(&mut Root, &mut Window, &mut Context<Root>)| -> Option<DropAct> { Some(std::rc::Rc::new(f)) };
    let lines: Vec<MenuLine> = vec![
        Some(("qr", root.tr("m.addCode"), false, act(|r, window, cx| crate::pages::quick::open(r, false, window, cx)))),
        Some(("key", root.tr("start.pw"), false, act(|r, window, cx| crate::pages::password::open(r, window, cx)))),
        Some(("globe", root.tr("m.addBrowser"), false, act(|r, _, cx| r.add_browser(cx)))),
        Some(("userPlus", root.tr("pw.create"), false, act(|r, _, cx| r.add_browser_as(true, cx)))),
        Some(("cookie", root.tr("m.addCookie"), false, act(|r, window, cx| crate::pages::account_form::open(r, None, window, cx)))),
        Some(("rows", root.tr("m.importList"), false, act(|r, window, cx| crate::pages::import_vault::open_list(r, window, cx)))),
        None,
        Some(("folder", root.tr("m.importVault"), false, act(|r, window, cx| crate::pages::import_vault::open(r, window, cx)))),
        Some(("download", root.tr("m.importRam"), false, act(|r, window, cx| crate::pages::import_vault::open_ram(r, window, cx)))),
        None,
        Some(("external", root.tr("m.openWeb"), false, act(|r, _, _| r.send(Cmd::OpenWebsiteBlank)))),
    ];
    icon_menu(root, "acc-addmore", IconButton::new("acc-addmore-btn", "chevronDown").size(H_L).primary().tip(root.tr("acc.addMoreTip")), 320., lines, cx)
}

/// What a short list's row does when picked.
pub(crate) type DropAct = std::rc::Rc<dyn Fn(&mut Root, &mut Window, &mut Context<Root>)>;
/// A row of a short list: its words, whether it is the one chosen, what picking it does. Words of `LINE_ITEM` are a
/// hairline between groups of rows.
pub(crate) type DropItem = (String, bool, DropAct);
pub(super) const LINE_ITEM: &str = "-";
/// A list item that is a small head over the items after it (its words after this mark).
pub(super) const HEAD_ITEM: &str = "\u{1}";

/// A quiet tool that opens a short list under it ("Group  All ▾", "Sort  Name ▾"): `name` before the value chosen
/// (none when room is short). The row keeps one bright thing, the chosen filter.
pub(crate) fn drop_list(root: &Root, key: &'static str, mark: &'static str, name: Option<String>, value: String, items: Vec<DropItem>, cx: &mut Context<Root>) -> Div {
    let open = root.acc_drop == Some(key);
    let mut wrap = div().relative().flex_none().child(tool(key, Some(mark), open).child(tool_words(name, value)).child(tool_chev()).on_click(cx.listener(move |r, _, _, cx| {
        // A click outside the open list closed it just now: this click on its own button only closes it.
        let just = r.acc_drop_closed.is_some_and(|(k, at)| k == key && at.elapsed().as_millis() < 300);
        r.acc_drop_closed = None;
        r.acc_drop = if just || r.acc_drop == Some(key) { None } else { Some(key) };
        cx.notify();
    })));
    if pop_alive(key, open) {
        let mut menu = div()
            .id(SharedString::from(format!("{key}-menu")))
            .occlude()
            .min_w(px(200.))
            .p(px(4.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(move |r, _, _, cx| {
                if r.acc_drop == Some(key) {
                    r.acc_drop = None;
                    r.acc_drop_closed = Some((key, std::time::Instant::now()));
                    cx.notify();
                }
            }));
        for (i, (text, on, f)) in items.into_iter().enumerate() {
            if text == LINE_ITEM {
                menu = menu.child(div().h(px(1.)).my(px(4.)).mx(px(6.)).bg(c(LINE)));
                continue;
            }
            if let Some(head) = text.strip_prefix(HEAD_ITEM) {
                menu = menu.child(div().px(px(10.)).pt(px(6.)).pb(px(2.)).text_size(px(T_XS)).font_weight(FontWeight::SEMIBOLD).text_color(glass_quiet()).child(head.to_string()));
                continue;
            }
            menu = menu.child(
                menu_row((key, 1000 + i))
                    .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                    .child(div().min_w_0().flex_1().whitespace_nowrap().child(text))
                    .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
                    .on_click(cx.listener(move |r, _, window, cx| {
                        r.acc_drop = None;
                        f(r, window, cx);
                        cx.notify();
                    })),
            );
        }
        wrap = wrap.child(popup(PopAt::BelowRight(TOOL_H + 4.), SharedString::from(format!("{key}-pop")), open, menu));
    }
    wrap
}

