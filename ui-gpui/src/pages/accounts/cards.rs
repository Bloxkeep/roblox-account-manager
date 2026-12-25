// ───────────────────────── the cards ─────────────────────────
use super::*;
/// Today's stays of every account (todayStrips: since local midnight), asked once a minute while cards show, and when.
/// (Shared: each card reads it, and a clone of the handle costs nothing next to one of the whole answer.)
pub(super) static STRIPS: std::sync::Mutex<Option<(std::sync::Arc<bk_base::reply::TodayStrips>, std::time::Instant)>> = std::sync::Mutex::new(None);
pub(super) static STRIPS_ASKED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

pub(super) fn want_strips(root: &Root, cx: &mut Context<Root>) {
    let Some(link) = root.link.clone() else { return };
    let mut asked = STRIPS_ASKED.hold();
    if asked.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(60)) {
        return;
    }
    *asked = Some(std::time::Instant::now());
    let rx = link.typed::<bk_base::reply::TodayStrips>(Cmd::TodayStrips);
    cx.spawn(async move |_, cx| {
        if let Some(d) = rx.await.ok().and_then(Result::ok) {
            *STRIPS.hold() = Some((std::sync::Arc::new(d), std::time::Instant::now()));
            let _ = cx.update(|cx| cx.refresh_windows());
        }
    })
    .detach();
}

/// Shared by Activity and Account status. Both use the same local midnight
/// and the same sample of a running session.
pub(super) fn today_totals(id: &str) -> Option<(i64, i64)> {
    let (d, _) = STRIPS.hold().clone()?;
    let stays = d.rows.get(id).map(Vec::as_slice).unwrap_or_default();
    let played: i64 = stays.iter().map(|&[from, to, _]| (i64::from(to) - i64::from(from)).max(0)).sum();
    let drops = stays.iter().filter(|s| s[2] == 1).count() as i64;
    Some((played, drops))
}

/// Today on an account's card, in words (the old DayStrip's thin bar read as noise): how long it played since
/// midnight and how often it dropped, only when it played at all ("Played 2 h 10 min today · 1 drop").
pub(super) fn day_line(root: &Root, id: &str) -> Option<String> {
    let (played, drops) = today_totals(id)?;
    if played < 60 { return None; }
    let mut t = root.i18n.tv("acc.today", &[("t", &crate::pages::stats::played(root, played as i64))]);
    if drops > 0 {
        t = format!("{t}, {}", root.i18n.tn("acc.todayDrops", drops, &[]));
    }
    Some(t)
}

/// Today on a card or tile as a strip from midnight to midnight (the web page's DayStrip, review 2.1): filled green
/// where the account played, a red tick where a stay ended cut off, a light mark at now. Flat: one hairline track, no
/// glow. Its words ("Today: played 2 h · cut off once") are its tip. Every card and tile has one, so they line up.
pub(super) fn day_strip(root: &Root, id: &str) -> Stateful<Div> {
    const DAY: f32 = 86400.;
    let data = STRIPS.hold().clone().map(|(d, _)| d);
    let mut stays: Vec<(f32, f32, bool)> = Vec::new();
    let mut now = None;
    if let Some(d) = data.as_ref() {
        stays = d.rows.get(id).into_iter().flatten()
            .map(|&[from, to, cut]| ((from as f32).clamp(0., DAY), (to as f32).clamp(0., DAY), cut == 1))
            .filter(|(a, b, _)| b > a)
            .collect();
        now = Some(((d.now.unix_secs() - d.since.unix_secs()) as f32).clamp(0., DAY));
    }
    let tip: SharedString = day_line(root, id).unwrap_or_else(|| root.tr("card.dayNone")).into();
    let frac = |s: f32| s / DAY;
    div()
        .id(SharedString::from(format!("day-{id}")))
        .relative()
        .w_full()
        .h(px(12.))
        .flex_none()
        // The track, 4 px, in the middle of a 12 px band (room for the ticks above and below it).
        .child(div().absolute().left_0().right_0().top(px(4.)).h(px(4.)).rounded_full().bg(ca(WHITE, 0.08)))
        .children(stays.into_iter().map(|(from, to, cut)| {
            div()
                .absolute()
                .top(px(4.))
                .h(px(4.))
                .left(relative(frac(from)))
                .w(relative(frac(to - from)))
                .min_w(px(2.))
                .rounded_full()
                .bg(c(OK))
                .when(cut, |d| d.child(div().absolute().right(px(-1.)).top(px(-2.)).w(px(2.)).h(px(8.)).rounded(px(1.)).bg(c(BAD))))
        }))
        // The day so far, a shade lighter than the rest of the track (was a tick standing out of it).
        .when_some(now, |d, n| d.child(div().absolute().left_0().top(px(4.)).h(px(4.)).w(relative(frac(n))).rounded_full().bg(ca(WHITE, 0.07))))
        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
}

/// "Opened 9 days ago" (from Bloxkeep, the last time), or "Never opened".
pub(super) fn opened_of(root: &Root, a: &AccountDto) -> String {
    match a.last_used.map(|t| t.unix_secs()) {
        Some(t) => root.i18n.tv("card.opened", &[("t", &crate::time::ago(crate::time::now_secs() - t, &root.i18n))]),
        None => root.tr("card.never"),
    }
}

/// "@username · Display name" under a name (the display name only when the name shown isn't it already).
pub(super) fn handle_of(a: &AccountDto) -> Option<String> {
    let (user, display, shown) = (a.username.as_str(), a.display_name.as_str(), label(a));
    let mut parts = Vec::new();
    if !user.is_empty() {
        parts.push(format!("@{user}"));
    }
    if !display.is_empty() && display != shown && display != user {
        parts.push(display.to_string());
    }
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// The note a user wrote on an account (Edit), when there is one.
pub(super) fn note_of(a: &AccountDto) -> Option<String> {
    Some(a.note.trim()).filter(|n| !n.is_empty()).map(str::to_string)
}

/// A quiet line of facts under a card's state: an icon, then the words, cut at the card's edge.
pub(super) fn small_line(mark: &'static str, text: String) -> Div {
    div()
        .h(px(18.))
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(T_S))
        .text_color(c(MUTED))
        .font_features(tnum())
        .child(icon(mark, 12., c(MUTED)))
        .child(div().min_w_0().truncate().child(text))
}

/// "Opened 9 days ago" as a quiet line, with "Last launched from this app" under the mouse (Accounts.tsx's title).
pub(super) fn last_line(root: &Root, a: &AccountDto, text: String) -> Stateful<Div> {
    let tip: SharedString = root.tr("card.lastTip").into();
    div().id(SharedString::from(format!("last-{}", id_of(a)))).min_w_0().child(small_line("history", text)).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
}

/// The small words a card or tile carries after the name: Main, and the group it is in.
pub(super) fn tags_of(root: &Root, a: &AccountDto) -> Vec<Div> {
    let mut out = Vec::new();
    // A tag with what it means under the mouse (Accounts.tsx's titles).
    let id = id_of(a);
    let explained = |key: &str, el: Div, tip: String| {
        let tip: SharedString = tip.into();
        div().flex_none().child(div().id(SharedString::from(format!("{key}-{id}"))).child(el).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
    };
    if a.is_main {
        out.push(explained("main-tag", tag(root.tr("card.main"), TEXT_2), root.tr("card.mainTip")));
    }
    // Roblox VNG's, as the list's row says (Accounts.tsx's card).
    if a.realm.as_str() == "vng" {
        out.push(explained("vng-tag", tag("VNG".to_string(), ONLINE), root.tr("card.vngTip")));
    }
    // The Roblox its open window runs ("0.742"), unless it is the old build (that one has its own tag).
    if is_local(a) && !a.session.as_ref().map(|x| x.old_build).unwrap_or(false) {
        if let Some(v) = a.session.as_ref().and_then(|x| x.roblox_version.as_deref()).filter(|v| !v.is_empty()) {
            out.push(tag(v.split('.').take(2).collect::<Vec<_>>().join("."), MUTED));
        }
    }
    // (Its group gives way where the line is short, cut with "…": a long one, at its own width, squeezed the
    // account's name to nothing and pushed its Robux out past the card's edge: the shots with long names, 2026-11-18.)
    if let Some(g) = Some(a.group.as_str().trim()).filter(|g| !g.is_empty()) {
        out.push(tag("", TEXT_2).flex_shrink(1.).min_w(px(36.)).max_w(px(140.)).child(div().min_w_0().truncate().child(g.to_string())));
    }
    // Auto-rejoin on: its mark beside the chips, as the web page's card has (review 2.1).
    if rejoin_on(a) {
        let tip: SharedString = root.tr("card.rejoinTip").into();
        out.push(div().flex_none().child(
            div()
                .id(SharedString::from(format!("rejoin-on-{}", id_of(a))))
                .size(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .child(icon("repeat", 13., c(ONLINE)))
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()),
        ));
    }
    out
}

/// The star: this account is a main account, or no longer (its menu's "Main account" does the same). On the card
/// itself, since people didn't find where a main account is set; lit while it is one.
pub(super) fn main_button(root: &Root, a: &AccountDto, at: &str, size: f32, cx: &mut Context<Root>) -> Div {
    let id = id_of(a);
    let on = a.is_main;
    let key = SharedString::from(format!("{at}-main-{id}"));
    let name: SharedString = format!("main-{id}").into();
    let tip: SharedString = root.tr(if on { "card.mainOn" } else { "card.mainSet" }).into();
    // Its outline alone while it isn't one (the star's inner part left clear), all of it in the face colour once it is:
    // drawn whole in grey, every card looked starred.
    no_pick(
        hot(key)
            .size(px(size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(R_M + 1.))
            .cursor_pointer()
            .child(crate::icon_play::icon(name.clone(), crate::icon_play::Move::Star, (size * 0.48).round().min(20.), c(if on { FACE } else { TEXT_2 }), if on { c(FACE) } else { ca(WHITE, 0.) }))
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
            .on_click(cx.listener(move |r, _, _, _| {
                if !on {
                    crate::icon_play::again(name.clone());
                }
                r.send(Cmd::SetMain { on: !on, ids: vec![id.clone().to_string()] })
            })),
    )
}

/// Edit (the pencil): the account's form, as F2 and its menu's Edit open it.
pub(super) fn edit_button(root: &Root, a: &AccountDto, at: &str, size: f32, cx: &mut Context<Root>) -> Div {
    let id = id_of(a);
    let key = SharedString::from(format!("{at}-edit-{id}"));
    no_pick(IconButton::new(key, "edit").size(size).tip(root.tr("card.editTip")).on_click(cx.listener(move |r, _, window, cx| crate::pages::account_form::open(r, Some(id.clone()), window, cx))))
}

/// What a card says under its name: its state, when Bloxkeep last opened it (when the state doesn't say so already:
/// online, playing elsewhere), and its note. Today is the strip at its foot.
pub(super) fn card_facts(root: &Root, a: &AccountDto) -> (String, u32, Option<String>, Option<String>) {
    let (line, tone) = line_of(root, a);
    let opened = opened_of(root, a);
    let opened = (line != opened && line != root.tr("card.never")).then_some(opened);
    (line, tone, opened, note_of(a))
}

/// The lines a card has under its state: when it was opened, and its note. Every card in the grid takes as many as the
/// fullest one, so the rows stay one height.
pub(super) fn card_lines(root: &Root, a: &AccountDto) -> usize {
    let (_, _, opened, note) = card_facts(root, a);
    opened.is_some() as usize + note.is_some() as usize
}

/// An account not open here: its face, name, @username and Robux; Main and its group; what it does (online, playing
/// elsewhere, last opened…), how long it played today and its note; then its main button (Play, Sign in, Appeal, Cancel
/// rejoin), Edit and its ⋮ at the foot. A click picks it, a double click plays it; picked, warm with a yellow ring.
/// A card's height with `lines` extra lines of facts: its padding, the face's row, the state's line and the extra
/// lines, today's strip, the foot.
pub(super) fn card_h(lines: usize) -> f32 {
    18. + 44. + 12. + 20. + 2. + 24. + lines as f32 * 20. + 12. + 12. + 14. + 1. + 12. + H_M + 14.
}

/// `lines`: the most lines of facts a card in its grid has, so all of them are one height.
pub(super) fn card(root: &Root, a: &AccountDto, w: f32, lines: usize, cx: &mut Context<Root>) -> impl IntoElement {
    want_strips(root, cx);
    let id = id_of(a);
    let on = root.selected.contains(&id);
    let (line, tone, opened, note) = card_facts(root, a);
    let robux = robux_of(a).map(|r| robux_el(root, &id, r));
    let tags = tags_of(root, a);
    let under = handle_of(a);
    let main = action(root, a, "card", cx);
    let pick = id.clone();
    let h = card_h(lines);
    // In a game: the card stands on a ground faintly of that game's colour, and its line starts with the game's icon
    // (accounts in the same game read as one group at a glance; every card was the same grey).
    let playing = game_icon(a);
    let (ground, ground_hot, line_col, line_hot) = toned(if rich() { playing.as_deref().and_then(|u| crate::images::tone(u, cx)) } else { None });
    // The game it is in, else the last it played, on a line of its own under the state (the state says the state
    // alone then: the game isn't said twice).
    let shown = shown_game(root, a);
    let line = if shown.as_ref().is_some_and(|g| g.now) { state_word(root, a) } else { line };
    let game_line = game_cell(root, shown.as_ref(), 22., cx);
    // Playing: the game's wide picture behind the card's right, melting leftward into the card and down before its
    // foot (the buttons stand on the card's own ground). As tall as the part above the foot's hairline, its own 16:9
    // where the card is wide enough, cut from its middle where it isn't.
    let art_h = h - (14. + H_M + 12. + 1.);
    let art_w = (w * 0.64).min(art_h * 16. / 9.).floor();
    let art = playing_cover(root, a).and_then(|u| banner_el(&u, art_w, art_h, banner_fade(82, 0, 0, 34, 70), cx));
    let behind = art.is_some();
    let robux = robux.map(|r| if behind { r.px(px(7.)).h(px(20.)).rounded(px(R_XS)).bg(ca(RAISED, 0.86)) } else { r });
    // (A tag laid on the picture keeps a ground of the card's own under its faint one, so its word reads.)
    let tags: Vec<Div> = if behind { tags.into_iter().map(|t| div().flex_none().rounded(px(R_XS)).bg(ca(RAISED, 0.9)).child(t)).collect() } else { tags };
    let body = hot_block(SharedString::from(format!("card-{id}")), R_CARD)
        .stationary()
        .children(art.map(|p| div().absolute().inset_0().rounded(px(R_CARD)).overflow_hidden().child(p.top_0().right_0())))
        .child(spot(root, &id, R_CARD))
        .w(px(w))
        .h(px(h))
        .pt(px(18.))
        .pb(px(14.))
        .px(px(18.))
        .flex()
        .flex_col()
        .rounded(px(R_CARD))
        .cursor_pointer()
        .map(|d| {
            if on {
                d.tones(ground, ground_hot).edge(c(FACE), c(FACE))
            } else if crate::theme::glass_blocks() {
                // (A glass card keeps the glass's own light edge.)
                d.tones(ground, ground_hot)
            } else {
                d.tones(ground, ground_hot).edge(line_col, line_hot)
            }
        })
        .on_click(cx.listener(move |r, e: &ClickEvent, _, cx| {
            // A double click plays this one alone (the first click already picked it).
            if e.click_count() >= 2 {
                r.selected.clear();
                r.selected.insert(pick.clone());
                r.play(std::slice::from_ref(&pick), cx);
            } else {
                toggle(r, &pick, e.modifiers().shift, cx);
            }
            cx.notify();
        }))
        .on_mouse_down(MouseButton::Right, on_right(a, cx))
        // The face, the name alone on its line (tags beside it cut a short name to a few letters), then its tags,
        // Robux and @username.
        .child(
            div()
                .h(px(44.))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(avatar(a, 44., RAISED, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().min_w_0().truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(label(a)))
                        .child(
                            div()
                                .h(px(20.))
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .children(tags)
                                .children(robux.map(|r| div().flex_none().child(r)))
                                // (@username in the room left, cut first.)
                                .when_some(under, |d, u| d.child(div().min_w_0().flex_shrink(1.).truncate().text_size(px(T_S)).text_color(c(MUTED)).child(u))),
                        ),
                )
                .when(on, |d| d.child(tick_mark(22.))),
        )
        // What it does, then today and the note.
        .child(
            div()
                .mt(px(12.))
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .h(px(20.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(T_M))
                        .child(div().size(px(7.)).flex_none().rounded_full().bg(c(dot_of(a))))
                        .child(div().min_w_0().truncate().text_color(c(if tone == TEXT_2 || tone == OK || tone == ONLINE || tone == MUTED { TEXT_2 } else { tone })).child(line)),
                )
                .child(div().h(px(24.)).mt(px(2.)).flex().items_center().child(game_line))
                .when_some(opened, |d, t| d.child(div().flex().child(last_line(root, a, t))))
                .when_some(note, |d, n| d.child(small_line("message", n)))
                // Today, at the foot of the facts (the room a card with fewer lines keeps is above it, not a gap).
                .child(div().flex_1())
                .child(day_strip(root, &id)),
        )
        // Its main button, Edit, its ⋮, under a hairline that sets the foot apart from the facts.
        .child(div().mt(px(14.)).h(px(1.)).flex_none().bg(ca(WHITE, 0.06)))
        .child(
            div()
                .mt(px(12.))
                .h(px(H_M))
                .flex()
                .items_center()
                .gap(px(4.))
                .children(main.map(no_pick))
                .child(div().flex_1())
                .when(!foreign(a), |d| d.child(super::status::shortcut(root, a, "card", H_M, cx)))
                .child(main_button(root, a, "card", H_M, cx))
                .child(edit_button(root, a, "card", H_M, cx))
                .child(more_button(root, a, "card", H_M, cx)),
        )
        .children(menu::place(root, a, false, cx))
        .relative()
        .ring(if on { ring_for(c(FACE_BASE)) } else { None }, R_CARD);
    on_base(base_dark(), RISE, R_CARD + 1., body).w(px(w))
}

