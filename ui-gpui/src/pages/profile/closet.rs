// ───────────────────────── Closet ─────────────────────────
// The account's own look in Bloxkeep, laid out as Roblox's Closet: what they wear on the left (the picture in its
// room, the theme playing over it, the ring round it), the borders, decorations, rooms and what moves with their song
// to pick from on the right,
// a tab each, with a search. Roblox's own (the profile frame and the avatar background they wear on Roblox) are told
// apart from Bloxkeep's: Roblox's are seen by everyone, everywhere; Bloxkeep's are kept in Bloxkeep (pages/deco.rs) and
// seen in Bloxkeep only. Each tile says whose it is, and a filter lists one or the other. Bloxkeep only shows the Roblox
// ones the account wears: it doesn't put them on in Roblox. Shown in the profile's place until Back.
//
// Only what is picked and the tile under the mouse move: the other tiles stand still, painted once with the page,
// so a tab of twenty moving themes doesn't draw twenty of them at every frame. The rooms show their
// stills in the tiles, and play for the one worn and the one under the mouse.
use super::*;
use bk_base::packs::{Stand, Why};

const TABS: [&str; 4] = ["pf.closet.borders", "pf.closet.decorations", "pf.closet.rooms", "pf.closet.music"];
const GAP: f32 = 12.;

/// Opens the Closet on tab `tab`, the search emptied.
pub(super) fn open_closet(r: &mut Root, tab: u8, cx: &mut Context<Root>) {
    r.profile.closet = Some(tab);
    r.profile.closet_hover = None;
    crate::kit::empty_field(&r.pf_closet_q, cx);
    cx.notify();
}

/// The Closet's tab when it is shown (BLOXKEEP_SHOT_CLOSET=<tab> for a shot of it).
pub(super) fn closet_tab(root: &Root) -> Option<u8> {
    #[cfg(feature = "shot")]
    if let Ok(t) = std::env::var("BLOXKEEP_SHOT_CLOSET") {
        return root.profile.closet.or(Some(t.parse().unwrap_or(0)));
    }
    root.profile.closet
}

/// The picked room's picture (None for none, and until it is drawn); "roblox" is their Roblox avatar background.
pub(super) fn room_picture(room: &str, backdrop: &str, w: f32, h: f32, cx: &mut Context<Root>) -> Option<AnyElement> {
    if room == "none" {
        return None;
    }
    if room == "roblox" {
        let (src, key) = (!backdrop.is_empty()).then(|| images::pic_pair(backdrop, w, h, cx)).flatten()?;
        return Some(div().absolute().inset_0().child(fade_in(img(src).size_full().object_fit(ObjectFit::Cover), &key)).into_any_element());
    }
    moving_room(room, true, cx)
}

/// A room, pixel or painted: its parts playing when `moving`, else still. None for "none" and "roblox", and while a pixel
/// one is read.
fn moving_room(room: &str, moving: bool, cx: &mut Context<Root>) -> Option<AnyElement> {
    match crate::effect::rooms().find(|r| *r == room) {
        Some(id) => crate::effect::room(id, moving),
        None => crate::pixel_room::view(room, moving, cx),
    }
}

/// A room's name in the language shown.
fn room_name(root: &Root, id: &str) -> String {
    let key = format!("pf.room.{id}");
    if root.i18n.has(&key) { root.tr(&key) } else { packed_name(root, id) }
}

/// An effect's or a painted room's name: its words are pf.fx.<id>, or its own file's name until it has them.
fn packed_name(root: &Root, id: &str) -> String {
    let key = format!("pf.fx.{id}");
    if root.i18n.has(&key) { root.tr(&key) } else { crate::effect::name(id, root.i18n.vietnamese).unwrap_or_else(|| id.to_owned()) }
}

/// A theme's name in the language shown.
fn theme_name(root: &Root, id: &str) -> String {
    let key = format!("pf.deco.t.{id}");
    if root.i18n.has(&key) { root.tr(&key) } else { packed_name(root, id) }
}

/// Asks for the drawings of what is worn (the theme, the room) and says how that stands, one of them at a time.
pub(super) fn get_note(root: &Root, theme: &'static str, room: &'static str, at: &'static str, cx: &mut Context<Root>) -> Option<AnyElement> {
    // (A drawn room and an effect may share an id: "arcade".)
    let worn = [Some(theme), Some(room).filter(|r| crate::effect::is_room(r))];
    worn.into_iter().flatten().for_each(crate::effect::wear);
    worn.into_iter().flatten().find_map(|id| effect_note(root, id, at, cx))
}

/// An effect's or a painted room's drawings on their way, or why they didn't come with Try again: on the banner and the card that would
/// show it. None while something plays (an older drawing of it stands in), or when there is nothing to say.
fn effect_note(root: &Root, id: &'static str, at: &'static str, cx: &mut Context<Root>) -> Option<AnyElement> {
    if !crate::effect::is_packed(id) || crate::effect::plays(id, cx) {
        return None;
    }
    let (words, failed) = match crate::effect::stand(id) {
        Stand::Coming(pct) => (root.i18n.tv("pf.fxGet.coming", &[("p", &pct.to_string())]), false),
        Stand::Failed(why) => (root.tr(match why {
            Why::Offline => "pf.fxGet.offline",
            Why::Server => "pf.fxGet.server",
            Why::Damaged => "pf.fxGet.damaged",
            Why::Disk => "pf.fxGet.disk",
        }), true),
        Stand::Away | Stand::Here => return None,
    };
    let white = on_glass(0.92);
    Some(
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(12.))
            .px(px(12.))
            .flex()
            .justify_end()
            .child(
                div()
                    .relative()
                    .min_w_0()
                    .min_h(px(32.))
                    .pl(px(12.))
                    .pr(px(if failed { 4. } else { 12. }))
                    .py(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(R_S))
                    .text_size(px(T_S))
                    .text_color(white)
                    .child(picture_glass(R_S))
                    .child(if failed { icon("alert", 14., white).into_any_element() } else { crate::kit::spinner(14., white) })
                    .child(div().min_w_0().child(words))
                    .when(failed, |d| {
                        d.child(Button::new((at, 0usize), root.tr("pf.fxGet.again")).small().on_click(cx.listener(move |_, _, _, cx| {
                            cx.stop_propagation();
                            crate::effect::get_now(id);
                            cx.notify();
                        })))
                    }),
            )
            .into_any_element(),
    )
}

/// The corner of an effect's, a painted room's or a theme's painting's tile whose drawings aren't on this PC: how much there is to get, how far it is, or that a
/// press tries again.
pub(crate) fn tile_get(root: &Root, id: &str) -> Option<AnyElement> {
    if !crate::effect::is_packed(id) {
        return None;
    }
    let (sign, words) = match crate::effect::stand(id) {
        Stand::Here => return None,
        Stand::Away => ("download", crate::lang::cur().size(crate::effect::weight(id) as f64)),
        Stand::Coming(pct) => ("download", format!("{pct}%")),
        Stand::Failed(_) => ("refresh", root.tr("pf.fxGet.again")),
    };
    Some(tag(sign, words).right(px(6.)).bottom(px(6.)).into_any_element())
}

/// The ring worn now: the Roblox frame when they wear one and never picked.
fn ring_now(user: i64, framed: bool) -> &'static str {
    let picked = deco::pick(user);
    if picked.ring == "none" && framed && !deco::chosen(user) { "roblox" } else { picked.ring }
}

pub(super) fn closet_page(root: &Root, p: &Profile, user: i64, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let tab = closet_tab(root).unwrap_or(0).min(3);
    let inner = width - 2. * PAGE_X;
    let stacked = inner < 820.;
    let card_w = if stacked { inner.min(420.) } else { (inner * 0.3).clamp(300., 400.) };
    let right_w = if stacked { inner } else { inner - card_w - 28. };
    let words = root.pf_closet_q.read(cx).value().trim().to_lowercase();
    let framed = !p.framed.is_empty();
    let from = root.profile.closet_from;
    // (Whose a thing is: Roblox's are the frame and the background they wear on Roblox.)
    let shown_from = |roblox: bool| from == 0 || (from == 1) == roblox;

    let head = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(div().text_size(px(T_TITLE)).font_weight(FontWeight::BOLD).child(root.tr("pf.closet")))
        .child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("pf.closet.sub")));

    // The tabs, Roblox's: words on the line, the picked one bright and underlined.
    let tabs = div().flex().items_end().gap(px(28.)).border_b_1().border_color(c(LINE)).children(TABS.iter().enumerate().map(|(i, key)| {
        let on = tab as usize == i;
        focusable(div().id(("pf-closet-tab", i)))
            .relative()
            .pb(px(10.))
            .text_size(px(T_H))
            .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(c(if on { TEXT } else { MUTED }))
            .cursor_pointer()
            .hover(|d| d.text_color(c(TEXT)))
            .child(root.tr(key))
            .when(on, |d| d.child(div().absolute().left_0().right_0().bottom(px(-1.)).h(px(2.)).rounded(px(1.)).bg(c(FACE))))
            .on_click(cx.listener(move |r, _, _, cx| {
                r.profile.closet = Some(i as u8);
                r.profile.closet_hover = None;
                cx.notify();
            }))
    }));
    // Whose things: all, Roblox's or Bloxkeep's (Roblox's chips, in Bloxkeep's look).
    let chips = div().relative().flex().items_center().gap(px(6.)).child(flow_from("pf-closet-whose")).children([root.tr("pf.closet.all"), "Roblox".into(), "Bloxkeep".into()].into_iter().enumerate().map(|(i, label)| {
        crate::kit::chip(("pf-closet-from", i), from as usize == i).child(label).on_click(cx.listener(move |r, _, _, cx| {
            r.profile.closet_from = i as u8;
            r.profile.closet_hover = None;
            cx.notify();
        }))
    })).child(flow_to());
    let search = div().flex().items_center().gap(px(12.)).child(chips).child(div().flex_1()).child(div().w(px((right_w - 300.).clamp(180., 300.))).child(field(&root.pf_closet_q, Some("search")).h(px(H_M))));

    let cols = ((right_w + GAP) / (150. + GAP)).floor().max(2.);
    let tile_w = ((right_w - GAP * (cols - 1.)) / cols).floor();
    let hover = root.profile.closet_hover.filter(|h| h.0 == tab).map(|h| h.1);
    let found = |name: &str| words.is_empty() || name.to_lowercase().contains(&words);

    let mut grid: Vec<AnyElement> = Vec::new();
    // (The Music tab's second list, under its own heading.)
    let mut air: Vec<AnyElement> = Vec::new();
    match tab {
        0 => {
            let now = ring_now(user, framed);
            for (i, &id) in deco::RINGS.iter().enumerate() {
                if (id == "roblox" && !framed) || !shown_from(id == "roblox") {
                    continue;
                }
                let name = root.tr(&format!("pf.deco.r.{id}"));
                if !found(&name) {
                    continue;
                }
                let on = now == id;
                let moving = on || hover == Some(i);
                let side = (tile_w * 0.5).min(76.);
                let pic = match id {
                    "roblox" => div().size(px(side)).children(images::pic_pair(&p.framed, side, side, cx).map(|(src, _)| img(src).size_full().rounded_full().object_fit(ObjectFit::Cover))).into_any_element(),
                    _ => div().relative().size(px(side)).child(if moving { deco::ring_tile(id) } else { deco::ring_tile_still(id) }).into_any_element(),
                };
                grid.push(tile(tab, i, tile_w, on, id == "roblox", name, None, None, div().size_full().flex().items_center().justify_center().child(pic), cx, move |user| {
                    deco::keep(user, deco::Pick { ring: id, season: false, ..deco::pick(user) });
                }, user));
            }
        }
        1 => {
            let picked = deco::pick(user);
            for (i, id) in deco::theme_ids().into_iter().enumerate() {
                let name = theme_name(root, id);
                if !found(&name) || !shown_from(false) {
                    continue;
                }
                let on = picked.theme == id && !picked.season;
                let moving = on || hover == Some(i);
                let pic = div().relative().size_full().bg(rgb(0x221d29)).child(if moving { deco::theme(format!("pf-closet-t-{id}"), id, true) } else { deco::theme_still(id) });
                // (A theme that is a whole place is worn instead of the room, not over it.)
                let place = id != "none" && !deco::over_room(id);
                let note = (place && picked.room != "none").then(|| root.tr("pf.closet.replacesRoom"));
                grid.push(tile(tab, i, tile_w, on, false, name, note, tile_get(root, id), pic, cx, move |user| {
                    crate::effect::get_now(id);
                    let was = deco::pick(user);
                    let room = if place { "none" } else { was.room };
                    deco::keep(user, deco::Pick { theme: id, season: false, room, ..was });
                }, user));
            }
        }
        3 => {
            let now = deco::song::pick(user);
            for (behind, list) in [(true, &deco::song::BACKS[..]), (false, &deco::song::AIRS[..])] {
                for (n, &id) in list.iter().enumerate() {
                    let name = song_name(root, id);
                    let i = if behind { n } else { 50 + n };
                    let on = id == if behind { now.0 } else { now.1 };
                    let pic = song_tile(id, behind, on || hover == Some(i));
                    let one = tile(tab, i, tile_w, on, false, name, None, None, pic, cx, move |user| {
                        if behind { deco::song::keep_back(user, id) } else { deco::song::keep_air(user, id) }
                        // (Picked while nothing moves with the song: it does from now on.)
                        if id != "none" && deco::pulse(user) == "off" {
                            deco::keep_pulse(user, "medium");
                        }
                    }, user);
                    if behind { grid.push(one) } else { air.push(one) }
                }
            }
        }
        _ => {
            let picked = deco::pick(user);
            for (i, id) in deco::room_ids().into_iter().enumerate() {
                let name = room_name(root, id);
                if (id == "roblox" && p.backdrop.is_empty()) || !found(&name) || !shown_from(id == "roblox") {
                    continue;
                }
                let on = picked.room == id;
                let backdrop = (id == "roblox").then(|| images::pic_pair(&p.backdrop, tile_w, tile_w * 0.58, cx)).flatten();
                // (A painted room plays under the mouse only when its drawings are here: they are got when it is picked.)
                let painted = crate::effect::is_room(id);
                let live = moving_room(id, (on || hover == Some(i)) && (!painted || crate::effect::stand(id) == Stand::Here), cx);
                let pic = div().relative().size_full().bg(c(RAISED_2)).flex().items_center().justify_center()
                    .children(live)
                    .when(id == "none", |d| d.child(icon("x", 22., c(MUTED))))
                    .when_some(backdrop, |d, (src, _)| d.child(img(src).absolute().inset_0().size_full().object_fit(ObjectFit::Cover)));
                // (A room takes off a theme that is a whole place: it would cover the room.)
                let place_worn = !picked.season && picked.theme != "none" && !deco::over_room(picked.theme);
                let note = (id != "none" && place_worn).then(|| root.tr("pf.closet.replacesTheme").replace("{theme}", &theme_name(root, picked.theme)));
                grid.push(tile(tab, i, tile_w, on, id == "roblox", name, note, painted.then(|| tile_get(root, id)).flatten(), pic, cx, move |user| {
                    if painted {
                        crate::effect::get_now(id);
                    }
                    let was = deco::pick(user);
                    let theme = if id != "none" && !was.season && !deco::over_room(was.theme) { "none" } else { was.theme };
                    deco::keep(user, deco::Pick { room: id, theme, ..was });
                }, user));
            }
        }
    }
    let list = |some: Vec<AnyElement>| div().flex().flex_wrap().gap(px(GAP)).children(some);
    let grid: AnyElement = if grid.is_empty() && air.is_empty() {
        div().h(px(260.)).flex().child(friends::blank("search", root.tr("pf.closet.nothing"), None)).into_any_element()
    } else if tab == 3 {
        let part = |title: &str, some: Vec<AnyElement>| (!some.is_empty()).then(|| div().flex().flex_col().gap(px(10.)).child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(root.tr(title))).child(list(some)));
        div().flex().flex_col().gap(px(20.)).children(part("pf.song.back", grid)).children(part("pf.song.air", air)).into_any_element()
    } else {
        list(grid).into_any_element()
    };

    let right = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(18.))
        .child(tabs)
        .when(tab == 3, |d| d.child(song_row(root, user)))
        // (All of the Music tab's are Bloxkeep's, and few.)
        .when(tab != 3, |d| d.child(search))
        .child(grid)
        .when(tab == 1, |d| d.child(deco_rows(root, user)));

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(crate::scrolled::body(
            "pf-closet-body",
            div()
                .px(px(PAGE_X))
                .pb(px(24.))
                .flex()
                .flex_col()
                .gap(px(20.))
                .child(head)
                .child(
                    div()
                        .flex()
                        .when(stacked, |d| d.flex_col())
                        .items_start()
                        .gap(px(28.))
                        .child(card(root, p, user, card_w, cx))
                        .child(right),
                ),
        ))
        .into_any_element()
}

/// On the picture of a thing that is Roblox's own (seen everywhere). The others are Bloxkeep's: the same word on nearly
/// every tile said nothing, and the filter over them parts the two.
fn whose() -> AnyElement {
    div()
        .absolute()
        .left(px(6.))
        .top(px(6.))
        .h(px(20.))
        .px(px(6.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(px(R_XS))
        .bg(hsla(0., 0., 0., 0.62))
        .text_size(px(T_XS))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(on_glass(0.92))
        .child(icon("roblox", 11., on_glass(0.92)))
        .child("Roblox")
        .into_any_element()
}

/// What picking a thing takes off, on its tile's picture (a theme that is a whole place takes the place of the room).
fn tag_note(note: String) -> AnyElement {
    tag("repeat", note).left(px(6.)).bottom(px(6.)).max_w(relative(0.9)).into_any_element()
}

/// A few words with their sign on a tile's picture; the caller puts it in a corner.
fn tag(sign: &'static str, words: String) -> Div {
    let white = on_glass(0.92);
    div()
        .absolute()
        .h(px(20.))
        .px(px(6.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(px(R_XS))
        .bg(hsla(0., 0., 0., 0.62))
        .text_size(px(T_XS))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(white)
        .child(icon(sign, 11., white))
        .child(div().truncate().child(words))
}

/// One thing to pick: its picture (whose it is in its corner) over its name, ringed when picked; the mouse on it sets
/// it moving.
#[allow(clippy::too_many_arguments)]
fn tile(tab: u8, i: usize, w: f32, on: bool, roblox: bool, name: String, note: Option<String>, corner: Option<AnyElement>, pic: impl IntoElement, cx: &mut Context<Root>, pick: impl Fn(i64) + 'static, user: i64) -> AnyElement {
    focusable(div().id(("pf-closet-tile", tab as usize * 100 + i)))
        .w(px(w))
        .p(px(5.))
        .pb(px(8.))
        .flex()
        .flex_col()
        .gap(px(7.))
        .rounded(px(R_M))
        .border_1()
        .border_color(if on { c(FACE) } else { ca(WHITE, 0.) })
        // (Solid: a theme's picture behind the page never shows through and muddles the rings and names.)
        .bg(c(PANEL))
        .hover(|d| d.bg(c(RAISED)))
        .cursor_pointer()
        .child(div().relative().w_full().h(px(((w - 10.) * 0.58).round())).rounded(px(R_S)).overflow_hidden().bg(c(RAISED)).child(pic).when(i > 0 && roblox, |d| d.child(whose())).when_some(note, |d, note| d.child(tag_note(note))).children(corner))
        .child(div().px(px(3.)).text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(if on { TEXT } else { TEXT_2 })).truncate().child(name))
        .on_hover(cx.listener(move |r, over: &bool, _, cx| {
            let me = Some((tab, i));
            if *over && r.profile.closet_hover != me {
                r.profile.closet_hover = me;
                cx.notify();
            } else if !*over && r.profile.closet_hover == me {
                r.profile.closet_hover = None;
                cx.notify();
            }
        }))
        .on_click(cx.listener(move |_, _, _, cx| {
            pick(user);
            cx.notify();
        }))
        .into_any_element()
}

/// A kind of music effect's name in the language shown.
fn song_name(root: &Root, id: &str) -> String {
    if id == "none" { root.tr("pf.deco.t.none") } else { root.tr(&format!("pf.song.{id}")) }
}

/// A kind of music effect on its tile, moving to a sample song or standing still.
fn song_tile(id: &'static str, behind: bool, moving: bool) -> AnyElement {
    let sign = match id {
        "none" => Some("x"),
        "auto" => Some("shuffle"),
        _ => None,
    };
    div()
        .relative()
        .size_full()
        .bg(rgb(0x221d29))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match sign {
            Some(sign) => d.child(icon(sign, 20., on_glass(0.7))),
            None => d.child(deco::song::tile(id, behind, moving)),
        })
        .into_any_element()
}

/// A row's words: what it is, and a line under it.
fn words(root: &Root, title: &str, sub: &str) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(div().text_size(px(T_M)).child(root.tr(title)))
        .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr(sub)))
}

/// How strongly the profile moves with its song (the Music tab's head).
fn song_row(root: &Root, user: i64) -> AnyElement {
    surface()
        .rounded(px(R_L))
        .px(px(16.))
        .py(px(12.))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(words(root, "pf.deco.pulse", "pf.deco.pulseSub"))
        .child(deco::PULSES.iter().fold(Segmented::new("pf-closet-pulse", deco::pulse(user)), |s, &v| s.item(v, root.tr(&format!("pf.deco.pulse.{v}")))).on_select(move |v, _, cx| {
            deco::keep_pulse(user, v);
            cx.refresh_windows();
        }))
        .into_any_element()
}

/// Following the season (the Decorations tab's foot).
fn deco_rows(root: &Root, user: i64) -> AnyElement {
    let picked = deco::pick(user);
    surface()
        .rounded(px(R_L))
        .px(px(16.))
        .py(px(4.))
        .flex()
        .flex_col()
        .child(
            div().py(px(12.)).flex().items_center().gap(px(12.)).child(words(root, "pf.deco.season", "pf.deco.seasonSub")).child(Switch::new("pf-closet-season", picked.season).on_toggle(move |on, _, cx| {
                deco::keep(user, deco::Pick { season: *on, ..deco::pick(user) });
                cx.refresh_windows();
            })),
        )
        .into_any_element()
}

/// What they wear: their picture in its room, the theme over it and the ring round it, their name, and the four
/// picks (each opens its tab).
fn card(root: &Root, p: &Profile, user: i64, w: f32, cx: &mut Context<Root>) -> AnyElement {
    let (theme, _) = deco::shown(user);
    let picked = deco::pick(user);
    let note = get_note(root, theme, picked.room, "pf-closet-fx-again", cx);
    let ring = ring_now(user, !p.framed.is_empty());
    let top_h = (w * 0.78).round();
    let av = (top_h * 0.5).round();
    let room = av * 0.6;
    let (cx0, cy0) = (w / 2., top_h * 0.5);
    let ring_drawn = if ring == "roblox" { "none" } else { ring };
    let face_src = if ring == "roblox" { &p.framed } else { &p.face };
    let face = [face_src, &p.body].into_iter().find(|u| !u.is_empty()).and_then(|u| images::pic_pair(u, av, av, cx));
    let ring_box = |front: bool| div().absolute().left(px(cx0 - av / 2. - room)).top(px(cy0 - av / 2. - room)).size(px(av + room * 2.)).child(deco::ring(ring_drawn, av / 2., front));
    let name = if root.hides_names() { crate::val::first_only(&p.display) } else { p.display.clone() };

    let worn = |i: usize, label: &str, value: String, pic: AnyElement, tab: u8, roblox: Option<bool>, cx: &mut Context<Root>| {
        focusable(div().id(("pf-closet-worn", i)))
            .p(px(8.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(R_M))
            .bg(ca(WHITE, 0.04))
            .hover(|d| d.bg(ca(WHITE, 0.08)))
            .cursor_pointer()
            .child(div().relative().size(px(40.)).flex_none().rounded(px(R_S)).overflow_hidden().bg(c(RAISED_2)).child(pic))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr(label)))
                    .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).truncate().child(value))
                    .when_some(roblox, |d, roblox| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).truncate().child(root.tr(if roblox { "pf.closet.everyone" } else { "pf.closet.onlyHere" })))),
            )
            .on_click(cx.listener(move |r, _, _, cx| {
                r.profile.closet = Some(tab);
                r.profile.closet_hover = None;
                cx.notify();
            }))
    };
    let small_live = moving_room(picked.room, false, cx);
    let big_room = room_picture(picked.room, &p.backdrop, w, top_h, cx);
    let on_room = big_room.is_some();
    let small_backdrop = (picked.room == "roblox" && !p.backdrop.is_empty()).then(|| images::pic_pair(&p.backdrop, 40., 40., cx)).flatten();
    // The ring drawn for the theme they wear, when they wear another: one press puts the pair on.
    let set_ring = deco::THEMES.iter().find(|t| t.0 == theme).map(|t| t.1).filter(|&r| !picked.season && r != "none" && r != ring);
    let ring_pic = match ring {
        "roblox" => div().size_full().children(images::pic_pair(&p.framed, 40., 40., cx).map(|(src, _)| img(src).size_full().rounded_full().object_fit(ObjectFit::Cover))).into_any_element(),
        _ => deco::ring_tile_still(ring),
    };

    surface()
        .w(px(w))
        .flex_none()
        .rounded(px(R_HERO))
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .relative()
                .w_full()
                .h(px(top_h))
                .overflow_hidden()
                .bg(c(RAISED_2))
                .children(big_room)
                .when(theme != "none" && !crate::effect::is_effect(theme), |d| d.child(deco::theme("pf-closet-card", theme, !on_room)))
                .when(crate::effect::is_effect(theme), |d| d.child(crate::effect::view_in("pf-closet-card", theme, true, 0., Some((crate::effect::BANNER_WIDE, 0.6)), on_room, None)))
                .children(note)
                .when(ring_drawn != "none", |d| d.child(ring_box(false)))
                .child(
                    div()
                        .absolute()
                        .left(px(cx0 - av / 2.))
                        .top(px(cy0 - av / 2.))
                        .size(px(av))
                        .rounded_full()
                        .when(ring != "roblox", |d| d.border_4().border_color(c(RAISED)))
                        .bg(c(RAISED_2))
                        .overflow_hidden()
                        .when_some(face, |d, (src, key)| d.child(fade_in(img(src).size_full().rounded_full().object_fit(ObjectFit::Cover), &key))),
                )
                .when(ring_drawn != "none", |d| d.child(ring_box(true))),
        )
        .child(div().pt(px(16.)).pb(px(18.)).px(px(16.)).text_center().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).truncate().child(name))
        .child(
            div()
                .border_t_1()
                .border_color(c(LINE))
                .px(px(16.))
                .pt(px(14.))
                .pb(px(16.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(root.tr("pf.closet.wear")))
                .child(worn(0, "pf.closet.frame", root.tr(&format!("pf.deco.r.{ring}")), ring_pic, 0, (ring != "none").then_some(ring == "roblox"), cx))
                .child(worn(1, "pf.closet.deco", theme_name(root, theme), div().size_full().bg(rgb(0x221d29)).child(deco::theme_still(theme)).into_any_element(), 1, (theme != "none").then_some(false), cx))
                .child(worn(
                    2,
                    "pf.closet.room",
                    room_name(root, picked.room),
                    div().size_full().flex().items_center().justify_center()
                        .when(picked.room == "none", |d| d.child(icon("x", 16., c(MUTED))))
                        .children(small_live)
                        .when_some(small_backdrop, |d, (src, _)| d.child(img(src).absolute().inset_0().size_full().object_fit(ObjectFit::Cover)))
                        .into_any_element(),
                    2,
                    (picked.room != "none").then_some(picked.room == "roblox"),
                    cx,
                ))
                .child({
                    let (back, air) = deco::song::pick(user);
                    let value = if deco::pulse(user) == "off" { root.tr("pf.deco.pulse.off") } else if back == air { song_name(root, back) } else { format!("{}, {}", song_name(root, back), song_name(root, air)) };
                    worn(3, "pf.closet.music", value, song_tile(back, true, false), 3, Some(false), cx)
                })
                .when_some(set_ring, |d, set| {
                    d.child(
                        div()
                            .mt(px(4.))
                            .p(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .rounded(px(R_M))
                            .border_1()
                            .border_color(c(LINE))
                            .child(div().relative().size(px(40.)).flex_none().rounded(px(R_S)).overflow_hidden().bg(c(RAISED_2)).child(deco::ring_tile_still(set)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.))
                                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).truncate().child(root.tr("pf.closet.goesWith").replace("{theme}", &theme_name(root, theme))))
                                    .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).truncate().child(root.tr(&format!("pf.deco.r.{set}")))),
                            )
                            .child(Button::new("pf-closet-set", root.tr("pf.closet.wearSet")).small().primary().on_click(cx.listener(move |_, _, _, cx| {
                                deco::keep(user, deco::Pick { ring: set, ..deco::pick(user) });
                                cx.notify();
                            }))),
                    )
                }),
        )
        .into_any_element()
}
