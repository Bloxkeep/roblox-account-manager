// ───────────────────────── the windows: lanes and their tiles ─────────────────────────
use super::*;
/// A window in trouble: dropped, held by Roblox's bot check, signed out in its window. It stands on a red base, its
/// state in words on it.
pub(super) fn trouble(a: &AccountDto) -> bool {
    !foreign(a) && (is_kicked(a) || held(a) || (is_local(a) && conn(a) == "signedout"))
}

/// One game's windows as a block on the page's grid, `span` columns wide: its head over its own tiles (the game's icon
/// on the game's own colour, its name, how many windows and their RAM, and the buttons for all of them at its right
/// edge), then its windows, each tile standing on the game's colour.
#[allow(clippy::too_many_arguments)]
pub(super) fn lane(root: &Root, i: usize, l: Lane, col_w: f32, span: usize, lines: usize, multi: bool, compact: bool, cx: &mut Context<Root>) -> impl IntoElement {
    // As wide as its columns; one column wide, its buttons are icons (their words the tips).
    let w = span as f32 * col_w + (span as f32 - 1.) * GRID_GAP;
    let tight = span < 2;
    let n = l.items.len();
    let windows = root.windows(cx);
    // Bloxkeep's accounts by id; the other windows by their handle (closed one by one, as the Game monitor did).
    let ids: Vec<String> = l.items.iter().filter(|a| !foreign(a)).map(id_of).collect();
    let strays: Vec<String> = l.items.iter().filter(|a| foreign(a)).map(|a| a.foreign.as_deref().unwrap_or_default().to_string()).collect();
    let dropped: Vec<AccountDto> = l.items.iter().filter(|a| is_kicked(a) && !foreign(a)).cloned().collect();
    let any_hidden = l.items.iter().any(hidden);
    let gicon = l.icon.as_deref().and_then(|u| images::pic_sq(u, GROUP_PIC, cx));
    // The game's own colour, from its icon: the base its icon and its windows' tiles stand on.
    let game_base = l.icon.as_deref().and_then(|u| images::tone(u, cx)).map(|t| base_of(c(t))).unwrap_or_else(base_dark);
    let mut meta = vec![(root.i18n.tn("mon.windows", n as i64, &[]), None)];
    if l.ram > 0. {
        meta.push((mb_text(l.ram), None));
    }
    if l.kicked > 0 {
        meta.push((root.i18n.tn("mon.nBad", l.kicked as i64, &[]), Some(c(WARN))));
    }
    // How its windows are doing (the old monitor's lane head): still joining, playing.
    let how = |a: &AccountDto| if foreign(a) { window_of(&windows, a).map(|w| w.status.as_str().to_string()).unwrap_or_default() } else { conn(a).to_string() };
    let joining = l.items.iter().filter(|a| how(a) == "joining").count();
    let playing = l.items.iter().filter(|a| how(a) == "ingame").count();
    if joining > 0 {
        meta.push((root.i18n.tn("mon.nJoin", joining as i64, &[]), Some(c(WARN))));
    }
    if playing > 0 && playing < n {
        meta.push((root.i18n.tn("mon.nOk", playing as i64, &[]), Some(c(OK))));
    }
    // A letter for each server two or more of its windows share (MonitorView.tsx's lanes()).
    let mut seen: Vec<(String, usize)> = Vec::new();
    for a in &l.items {
        if let Some(j) = job_of(&windows, a) {
            match seen.iter_mut().find(|(k, _)| *k == j) {
                Some(e) => e.1 += 1,
                None => seen.push((j, 1)),
            }
        }
    }
    let letters: Vec<(String, char)> = seen.into_iter().filter(|(_, n)| *n > 1).enumerate().map(|(k, (j, _))| (j, (b'A' + (k % 26) as u8) as char)).collect();
    let close_ids = ids.clone();
    let win_ids = ids.clone();
    let win_btn = (!win_ids.is_empty()).then(|| {
        let label = root.tr(if any_hidden { "card.showWindow" } else { "ui.hideWin" });
        let mark = if any_hidden { "eye" } else { "eyeOff" };
        let act = cx.listener(move |r: &mut Root, _: &ClickEvent, _, _| {
            let ids = win_ids.clone();
            r.send(if any_hidden { Cmd::ShowWindows { ids } } else { Cmd::HideWindows { ids } })
        });
        // (An icon on every lane, its words the tip: lanes side by side look the same whatever their width.)
        IconButton::new(("lane-win", i), mark).size(H_M).tip(label).on_click(act).into_any_element()
    });
    let close_btn = {
        let label = format!("{} ({n})", root.tr("card.close"));
        // Two windows or more: asked first, as Close all is (its "Don't ask again" covers both), so one stray click
        // doesn't end a farm (critique 2026-11-13, P1).
        let game = crate::pages::home::clean(&l.name);
        let act = cx.listener(move |r: &mut Root, _: &ClickEvent, window, cx| {
            let (ids, hs) = (close_ids.clone(), strays.clone());
            let go = move |r: &mut Root, _: &mut Context<Root>| {
                if !ids.is_empty() {
                    r.send(Cmd::CloseAccounts { force: false, ids: ids.iter().map(|x| x.to_string()).collect() });
                }
                for h in &hs {
                    r.send(Cmd::MonitorAct { id: h.to_string(), what: "close".into() });
                }
            };
            if n < 2 {
                return go(r, cx);
            }
            let title = if game.is_empty() { r.tr("t.closeAllTitle") } else { format!("{} {game}?", r.tr("card.close")) };
            let text = r.i18n.tv("t.closeAllN", &[("n", &n.to_string())]);
            r.confirm(title, text, r.tr("card.close"), true, Some("closeAll"), window, cx, go);
        });
        // (Labelled: it is the lane's main button. A one-column lane short of room keeps its icon, its words the tip,
        // so the game's name isn't cut to "Brookhaven…", review 2.5.)
        if tight && col_w < 400. {
            IconButton::new(("lane-close", i), "power").size(H_M).tip(label).on_click(act).into_any_element()
        } else {
            Button::new(("lane-close", i), label).icon("power").small().on_click(act).into_any_element()
        }
    };
    let picture = on_base(
        game_base,
        3.,
        R_M + 1.,
        div().size(px(GROUP_PIC)).rounded(px(R_M)).overflow_hidden().bg(c(RAISED_2)).flex().items_center().justify_center().map(|d| match gicon {
            Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Cover)),
            None => d.child(icon("gamepad", 20., c(MUTED))),
        }),
    );
    // The old Game monitor's buttons for a game's windows (MonitorView.tsx): to the front, to the back, minimised or
    // open again, this game alone, folded to its head.
    let key = l.name.clone();
    let folded = root.mon_fold.contains(&key);
    let solo = root.mon_solo.as_deref() == Some(key.as_str());
    let wins: Vec<(String, bool)> = l
        .items
        .iter()
        .filter_map(|a| window_of(&windows, a))
        .map(|w| (w.id.as_str().to_string(), w.minimized))
        .filter(|(h, _)| !h.is_empty())
        .collect();
    let any_up = wins.iter().any(|(_, m)| !m);
    let tool = |k: &'static str, mark: &'static str, tip: String| IconButton::new((k, i), mark).size(H_M).tip(tip);
    let mut win_tools: Vec<AnyElement> = Vec::new();
    // The same buttons folded or not, whenever a window of the game is open: with one of two windows still joining
    // (no window yet), they showed only once the game was folded.
    if !wins.is_empty() {
        let hs: Vec<String> = wins.iter().map(|(h, _)| h.clone()).collect();
        let (front, back) = (hs.clone(), hs);
        win_tools.push(tool("lane-front", "winFront", root.tr("mon.frontAll")).on_click(cx.listener(move |r, _, _, _| r.send(Cmd::MonitorLane { ids: front.iter().map(|x| x.to_string()).collect(), what: "front".into() }))).into_any_element());
        win_tools.push(tool("lane-back", "winBack", root.tr("mon.backAll")).on_click(cx.listener(move |r, _, _, _| r.send(Cmd::MonitorLane { ids: back.iter().map(|x| x.to_string()).collect(), what: "back".into() }))).into_any_element());
        let flip: Vec<String> = wins.iter().filter(|(_, m)| *m != any_up).map(|(h, _)| h.clone()).collect();
        let what = if any_up { "minimize" } else { "restore" };
        win_tools.push(
            tool("lane-min", if any_up { "winMin" } else { "winRestore" }, root.tr(if any_up { "mon.minAll" } else { "mon.restoreAll" }))
                .on_click(cx.listener(move |r, _, _, _| {
                    for h in &flip {
                        r.send(Cmd::MonitorAct { id: h.to_string(), what: what.to_string() });
                    }
                }))
                .into_any_element(),
        );
    }
    if multi || solo {
        let k = key.clone();
        win_tools.push(
            if solo {
                Button::new(("lane-solo", i), root.tr("mon.allGames")).icon("chevronLeft").small().quiet().on_click(cx.listener(move |r, _, _, cx| {
                    r.mon_solo = None;
                    cx.notify();
                })).into_any_element()
            } else {
                tool("lane-solo", "focus", root.tr("mon.solo")).on_click(cx.listener(move |r, _, _, cx| {
                    r.mon_solo = Some(k.clone());
                    cx.notify();
                })).into_any_element()
            },
        );
    }
    let fold = {
        let k = key.clone();
        tool("lane-fold", if folded { "chevronRight" } else { "chevronDown" }, root.tr(if folded { "mon.unfold" } else { "mon.fold" })).on_click(cx.listener(move |r, _, _, cx| {
            if !r.mon_fold.remove(&k) {
                r.mon_fold.insert(k.clone());
            }
            cx.notify();
        }))
    };
    let head = group_head(picture, l.name.clone(), facts(meta)).child(
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(if tight { 2. } else { 8. }))
            // One cut off has its own Rejoin on its tile; this is for several at once.
            .when(dropped.len() > 1, |d| {
                let label = root.i18n.tv("ui.rejoinN", &[("n", &dropped.len().to_string())]);
                d.child(Button::new(("lane-rejoin", i), label).icon("refresh").tint().small().on_click(cx.listener(move |r, _, _, cx| r.rejoin(&dropped, cx))))
            })
            .child(div().flex().items_center().gap(px(2.)).children(win_tools).children(win_btn))
            .when(n > 0, |d| d.child(close_btn))
            .child(fold),
    );
    if folded {
        return div().w(px(w)).flex_none().flex().flex_col().child(head);
    }
    let tiles: Vec<AnyElement> = l
        .items
        .iter()
        .map(|a| {
            let base = if root.selected.contains(&id_of(a)) {
                c(FACE_BASE)
            } else if trouble(a) {
                bad_base()
            } else {
                game_base
            };
            let srv = job_of(&windows, a).and_then(|j| letters.iter().find(|(k, _)| *k == j).map(|(_, ch)| *ch));
            on_base(game_base, RISE, R_CARD + 1., tile(root, a, col_w, lines, srv, compact, cx).ring(ring_for(base), R_CARD)).w(px(col_w)).into_any_element()
        })
        .collect();
    div().w(px(w)).flex_none().flex().flex_col().gap(px(16.)).child(head).child(grid(GRID_GAP).pb(px(RISE)).children(tiles))
}

thread_local! {
    /// The pictures of hidden and minimized windows drawn last, by window: the core's serial, the picture, when asked.
    pub(super) static STILLS: std::cell::RefCell<std::collections::HashMap<isize, (u64, std::sync::Arc<RenderImage>, std::time::Instant)>> = Default::default();
}

/// Window `h`'s latest picture while it is hidden or minimized (asking keeps it pictured); None until the first.
#[cfg(feature = "core")]
pub(super) fn still_of(h: &str, cx: &mut Context<Root>) -> Option<std::sync::Arc<RenderImage>> {
    let h: isize = h.parse().ok()?;
    let now = std::time::Instant::now();
    let fresh = crate::core::hidden_stills::want(h);
    STILLS.with(|m| {
        let mut m = m.borrow_mut();
        // (Windows no tile asked for lately: their pictures off the graphics card.)
        m.retain(|k, (_, p, at)| {
            let keep = *k == h || now.duration_since(*at).as_secs() < 10;
            if !keep {
                cx.drop_image(p.clone(), None);
            }
            keep
        });
        let fresh = fresh?;
        let made = m.get(&h).filter(|(serial, p, _)| *serial == fresh.serial && !images::made_lost(p)).map(|(_, p, _)| p.clone());
        let pic = match made {
            Some(p) => p,
            None => {
                let (w, h2) = (fresh.picture.width as u32, fresh.picture.height as u32);
                // (Picture's pixels are 0xAARRGGBB: as bytes blue, green, red, alpha, what GPUI keeps.)
                let bytes: Vec<u8> = fresh.picture.pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
                let buffer = image::RgbaImage::from_raw(w, h2, bytes)?;
                let p = images::made("window still", RenderImage::new(vec![image::Frame::new(buffer)]));
                if let Some((_, old, _)) = m.insert(h, (fresh.serial, p.clone(), now)) {
                    cx.drop_image(old, None);
                }
                p
            }
        };
        if let Some(e) = m.get_mut(&h) {
            e.2 = now;
        }
        Some(pic)
    })
}

/// A shot: the picture in BLOXKEEP_SHOT_STILL for every hidden or minimized window.
#[cfg(not(feature = "core"))]
pub(super) fn still_of(_h: &str, _cx: &mut Context<Root>) -> Option<std::sync::Arc<RenderImage>> {
    thread_local! {
        static SHOT: Option<std::sync::Arc<RenderImage>> = std::env::var("BLOXKEEP_SHOT_STILL").ok().and_then(|f| {
            let mut rgba = image::open(f).ok()?.into_rgba8();
            // (GPUI keeps blue, green, red, alpha.)
            for p in rgba.pixels_mut() {
                p.0.swap(0, 2);
            }
            Some(std::sync::Arc::new(RenderImage::new(vec![image::Frame::new(rgba)])))
        });
    }
    SHOT.with(Clone::clone)
}

/// The lines of facts a tile has under its state: its chips and Robux, its note.
pub(super) fn tile_lines(root: &Root, a: &AccountDto) -> usize {
    if foreign(a) {
        return 0;
    }
    let chips = !tags_of(root, a).is_empty() || old_build(a) || fps_limit(a).is_some() || robux_of(a).is_some();
    chips as usize + note_of(a).is_some() as usize
}

/// `lines`: the most lines of facts a tile on the page has (`tile_lines`), so all of them are one height.
/// The server a window is in (Roblox's job id), from its log for an account, from the window list for another window.
pub(super) fn job_of(windows: &[bk_base::events::MonitorTile], a: &AccountDto) -> Option<String> {
    let j = if foreign(a) { window_of(windows, a).and_then(|w| w.job_id.as_deref()) } else { a.session.as_ref().and_then(|x| x.job_id.as_deref()) };
    j.filter(|j| !j.is_empty()).map(str::to_string)
}

/// Server colours for the letters, as app.css's .mon-srv s0–s3.
pub(super) const SRV_TONES: [u32; 4] = [0x60a5fa, 0xf472b6, 0x34d399, 0xfbbf24];

/// One Roblox window. Its picture first, across the top at 16:9: the live one the app lays there (Windows draws it
/// over this window, so nothing of ours goes on it), for a hidden or minimised window its picture taken every
/// half minute, else the game's own while there's none (opening, or not sent yet). Under it the face, name and time on one line, then a line of facts: the state's dot and
/// words at the left, RAM and PID at the right; its chips and note, today's strip, then its main button (Close, or the
/// way back in: Rejoin, Verify), Edit and its menu at the foot. A click brings the window to the
/// front, as the old Game monitor did; the round tick (or Ctrl+click) picks the account for the bar.
/// `compact`: one of many windows (MON_MANY): the picture, the name, the state, the RAM and Close with the menu; the
/// handle, playing time, PID, chips, note, day strip, Main and Edit go (Edit stays in the menu).
pub(super) fn tile(root: &Root, a: &AccountDto, w: f32, lines: usize, srv: Option<char>, compact: bool, cx: &mut Context<Root>) -> Hot {
    const INSET_PAD: f32 = 6.;
    let lines = if compact { 0 } else { lines };
    want_strips(root, cx);
    let id = id_of(a);
    let other = foreign(a);
    let on = root.selected.contains(&id);
    let bad = trouble(a);
    let (state, tone, _) = state_of(root, a);
    let windows = root.windows(cx);
    let win = window_of(&windows, a);
    let hwnd = win.map(|w| w.id.as_str().to_string()).filter(|h| !h.is_empty());
    let minimized = win.is_some_and(|w| w.minimized);
    let live = hwnd.clone().filter(|_| !minimized && !hidden(a));
    // A hidden or minimized window: its picture taken every half minute (hidden_stills.rs), instead of the game's only.
    let still = (minimized || hidden(a)).then(|| still_of(hwnd.as_deref().unwrap_or_default(), cx)).flatten();
    // (The tile's hairline is inside its width.)
    let pic_w = w - MON_PIC_INSET;
    let h = (pic_w * 9. / 16.).floor();
    // No game picture for a window back on the menu: its session still names the game it left.
    let cover = cover_of(root, if in_menu(a) { None } else { game_place(a) }).and_then(|u| images::pic_at(&u, pic_w, h, cx));
    // Its main button at the foot, as a not-open card has Play there: Close, or the way back in (Rejoin, Verify) when
    // dropped or held on Roblox's bot check; then Edit and its menu (review 2.2: a playing tile had no Edit).
    let main = action(root, a, "tile", cx);
    let ram = ram_mb(root, a, cx).map(|m| mb_text(m));
    let pid = (!compact).then(|| pid_el(root, a, cx)).flatten();
    // A pared-down tile keeps its PID too, in the room beside Close (farms tell windows apart by it).
    let pid_foot = compact.then(|| pid_el(root, a, cx)).flatten();
    let both = ram.is_some() && pid.is_some();
    let old = old_build(a).then(|| old_tag(root, a, cx));
    let fps = fps_limit(a);
    // Who it is and what it holds (a window not opened by Bloxkeep is no account: none of these).
    let under = (!other && !compact).then(|| handle_of(a)).flatten();
    let tags = if other { Vec::new() } else { tags_of(root, a) };
    let robux = (!other).then(|| robux_of(a).map(|r| robux_el(root, &id, r))).flatten();
    let note = (!other).then(|| note_of(a)).flatten();
    // Over the game's picture while there is no live one: why not.
    let why = if hidden(a) {
        Some(("eyeOff", root.tr("ui.winHidden")))
    } else if minimized {
        Some(("screens", root.tr("mon.minimized")))
    } else {
        None
    };
    let pick = id.clone();
    let tick_id = id.clone();
    let front = hwnd.clone();
    // Minimise it or open it again, beside Edit (the old monitor had it on the picture, where Windows draws now).
    let min_btn = hwnd.clone().map(|h| {
        let what = if minimized { "restore" } else { "minimize" };
        no_pick(
            IconButton::new(SharedString::from(format!("tile-min-{id}")), if minimized { "winRestore" } else { "winMin" })
                .size(H_M)
                .tip(root.tr(if minimized { "mon.restore" } else { "mon.minimize" }))
                .on_click(cx.listener(move |r, _, _, _| r.send(Cmd::MonitorAct { id: h.to_string(), what: what.to_string() }))),
        )
    });
    let group = SharedString::from(format!("tile-{id}"));
    hot_block(group.clone(), R_CARD)
        .stationary()
        .group(group.clone())
        .child(spot(root, &id, R_CARD))
        .w(px(w))
        .p(px(INSET_PAD))
        .flex()
        .flex_col()
        .rounded(px(R_CARD))
        .cursor_pointer()
        .map(|d| {
            if on {
                // (The plain ground and the yellow ring: yellow mixed into the ground read olive, against tinted
                // grounds.)
                d.tones(c(RAISED), c(RAISED_2)).edge(c(FACE), c(FACE))
            } else if bad {
                d.tones(tinted(RAISED, BAD, 0.09), tinted(RAISED_2, BAD, 0.11)).edge(ca(BAD, 0.38), ca(BAD, 0.52))
            } else if crate::theme::glass_blocks() {
                // (A glass tile keeps the glass's own light edge.)
                d.tones(c(RAISED), c(RAISED_2))
            } else {
                d.tones(c(RAISED), c(RAISED_2)).edge(ca(WHITE, 0.), ca(WHITE, 0.17))
            }
        })
        .on_click(cx.listener(move |r, e: &ClickEvent, _, cx| {
            if (e.modifiers().control || e.modifiers().shift) && !other {
                toggle(r, &pick, e.modifiers().shift, cx);
                cx.notify();
            } else if let Some(h) = &front {
                r.send(Cmd::MonitorAct { id: h.to_string(), what: "show".into() });
            } else if !other {
                toggle(r, &pick, false, cx);
                cx.notify();
            }
        }))
        .when(!other, |d| d.on_mouse_down(MouseButton::Right, on_right(a, cx)).children(menu::place(root, a, false, cx)))
        .child(
            div()
                .relative()
                .w_full()
                .h(px(h))
                .rounded(px(R_CARD - INSET_PAD + 1.))
                .overflow_hidden()
                .bg(ca(WHITE, 0.05))
                .when_some(cover, |d, p| d.child(div().absolute().inset_0().child(img(p).size_full().object_fit(ObjectFit::Cover))))
                .when_some(still.clone(), |d, p| d.child(div().absolute().inset_0().child(img(ImageSource::Render(p)).size_full().object_fit(ObjectFit::Cover))))
                .when(still.is_none() && (why.is_some() || launching(a) || conn(a) == "menu"), |d| d.child(div().absolute().inset_0().bg(ca(GROUND, 0.6))))
                // (Over its picture, why it isn't live: a small label in the corner.)
                .when_some(why.clone().filter(|_| still.is_some()), |d, (glyph, text)| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(8.))
                            .bottom(px(8.))
                            .max_w(px(pic_w - 16.))
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(R_S))
                            .bg(ca(GROUND, 0.78))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(T_S))
                            .text_color(c(TEXT_2))
                            .child(icon(glyph, 13., c(TEXT_2)))
                            .child(div().truncate().child(text)),
                    )
                })
                .when_some(why.filter(|_| still.is_none()), |d, (glyph, text)| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.))
                            .text_size(px(T_M))
                            .text_color(c(TEXT_2))
                            .child(icon(glyph, 15., c(TEXT_2)))
                            .child(div().truncate().child(text)),
                    )
                })
                .when_some(live, |d, h| d.child(root.live.picture(h))),
        )
        .child(
            div()
                .px(px(if compact { 4. } else { 8. }))
                .pt(px(if compact { 10. } else { 13. }))
                .pb(px(if compact { 2. } else { 6. }))
                .flex()
                .flex_col()
                .gap(px(if compact { 8. } else { 10. }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(if compact { 8. } else { 10. }))
                        .child(avatar(a, if compact { 28. } else { 36. }, RAISED, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(div().min_w_0().text_size(px(if compact { T_M } else { T_L })).line_height(px(20.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).truncate().child(label(a))),
                                )
                                .when_some(under, |d, u| d.child(div().min_w_0().truncate().text_size(px(T_S)).line_height(px(16.)).text_color(c(MUTED)).child(u))),
                        )
                        .when_some(up_of(a).filter(|_| !compact), |d, t| {
                            let tip: SharedString = root.tr("card.upTip").into();
                            d.child(div().id(SharedString::from(format!("up-{}", id_of(a)))).flex_none().text_size(px(T_S)).text_color(c(TEXT_2)).px(px(7.)).py(px(4.)).rounded(px(R_S)).bg(c(INSET)).font_features(tnum()).child(t).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
                        })
                        // The round tick: picks the account for the bar below (a window not opened by Bloxkeep has none).
                        .when(!other, |d| {
                            d.child(
                                div()
                                    .id(SharedString::from(format!("tick-{id}")))
                                    .size(px(20.))
                                    .flex_none()
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .border_1()
                                    .map(|d| {
                                        if on {
                                            d.bg(c(FACE)).border_color(c(FACE)).child(icon("check", 13., c(INK)))
                                        } else {
                                            d.border_color(ca(WHITE, 0.18)).group_hover(group.clone(), |s| s.border_color(ca(WHITE, 0.45)))
                                        }
                                    })
                                    .tooltip({
                                        let t: SharedString = root.tr("ui.pickOne").into();
                                        move |_, cx| cx.new(|_| Tip(t.clone())).into()
                                    })
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .on_click(cx.listener(move |r, e: &ClickEvent, _, cx| {
                                        toggle(r, &tick_id, e.modifiers().shift, cx);
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                // The facts: the state at the left, RAM and PID at the right in tabular figures.
                .child(
                    div()
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(T_M))
                        .child(div().min_w_0().flex().items_center().gap(px(6.)).h(px(25.)).px(px(8.)).rounded(px(R_S)).bg(c(INSET))
                            .child(div().size(px(6.)).flex_none().rounded_full().bg(c(tone)))
                            .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).text_color(if tone == TEXT_2 { c(TEXT) } else { c(tone) }).child(state)))
                        .child(div().flex_1())
                        // Windows with the same letter are in the same server.
                        .when_some(srv, |d, ch| {
                            let tip: SharedString = root.tr("mon.serverTip").into();
                            let tone = SRV_TONES[((ch as u8 - b'A') % 4) as usize];
                            d.child(
                                div()
                                    .id(SharedString::from(format!("srv-{id}")))
                                    .flex_none()
                                    .child(tag(root.i18n.tv("mon.server", &[("s", &ch.to_string())]), tone))
                                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .gap(px(6.))
                                .text_color(c(TEXT_2))
                                .font_features(tnum())
                                .when_some(ram, |d, r| {
                                    // "RAM in use", with the FPS limit it was opened with when there is one (Accounts.tsx).
                                    let tip: SharedString = match fps {
                                        Some(f) => format!("{}, {f} FPS. {}", root.tr("card.ramTip"), root.tr("card.fpsTip")),
                                        None => root.tr("card.ramTip"),
                                    }
                                    .into();
                                    d.child(div().id(SharedString::from(format!("tile-ram-{id}"))).child(r).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
                                })
                                .when(both, |d| d.child(sep()))
                                .children(pid),
                        ),
                )
                // Main and its group, an older Roblox than the newest, the FPS limit it was opened with, and its Robux
                // at the right: a line of their own, so the state and the RAM keep their room.
                // (Held at the height of the fullest tile's lines, so tiles in a row end together.)
                .when(lines > 0, |d| {
                    let tip: SharedString = root.tr("card.fpsTip").into();
                    let chips = !tags.is_empty() || old.is_some() || fps.is_some() || robux.is_some();
                    d.child(
                        div()
                            .h(px(lines as f32 * 20. + (lines as f32 - 1.) * 10.))
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .when(chips, |d| {
                                d.child(
                                    div()
                                        .h(px(20.))
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .children(tags)
                                        .children(old)
                                        .when_some(fps, |d, f| {
                                            d.child(div().id(SharedString::from(format!("fps-{id}"))).flex_none().child(tag(format!("{f} FPS"), TEXT_2)).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
                                        })
                                        .child(div().flex_1())
                                        .children(robux),
                                )
                            })
                            .when_some(note, |d, n| d.child(small_line("message", n).h(px(20.)))),
                    )
                })
                // Today, as a strip (a window not opened by Bloxkeep: its room, empty).
                .when(!compact, |d| d.child(if other { div().h(px(12.)).into_any_element() } else { day_strip(root, &id).into_any_element() }))
                // Its main button, Edit, its menu (also a right click); a window not opened by Bloxkeep keeps the room.
                .child(
                    div()
                        .h(px(H_M + 6.)).pt(px(6.)).border_t_1().border_color(c(LINE))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .children(main.map(no_pick))
                        .child(div().flex_1().min_w_0().overflow_hidden().flex().pl(px(6.)).text_size(px(T_S)).children(pid_foot))
                        .children(min_btn)
                        .when(!other && !compact, |d| d.child(main_button(root, a, "tile", H_M, cx)).child(edit_button(root, a, "tile", H_M, cx)))
                        .when(!other, |d| d.child(more_button(root, a, "tile", H_M, cx)))
                        // A window Bloxkeep didn't open has no account menu: its Close here (MonitorView.tsx's tile menu).
                        .when_some(hwnd.clone().filter(|_| other), |d, h| {
                            d.child(no_pick(
                                IconButton::new(SharedString::from(format!("tile-close-{id}")), "power")
                                    .size(H_M)
                                    .tip(root.tr("mon.close"))
                                    .on_click(cx.listener(move |r, _, _, _| r.send(Cmd::MonitorAct { id: h.to_string(), what: "close".into() }))),
                            ))
                        }),
                ),
        )
}


