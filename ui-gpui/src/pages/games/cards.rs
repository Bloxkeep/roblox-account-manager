// ───────────────────────── the cards ─────────────────────────
use super::*;

pub fn games(root: &Root, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let all = list(root);
    let shell = div().id("games").size_full().rounded(px(R_PANEL)).bg(c(PANEL)).overflow_hidden().flex().flex_col();
    let content = match root.games.open.clone() {
        Some(o) => {
            // (On the panel's own ground: 6 % of the game's colour under it all turned the page brown, see kit::block_tones.)
            shell.child(page(root, &all, o, width, cx)).into_any_element()
        }
        None if crate::pages::tabs::picking(root) => shell.child(crate::pages::tabs::picker(root, cx)).into_any_element(),
        None if root.games.view == View::Friends => crate::pages::friends::friends(root, width, cx).into_any_element(),
        None if root.games.view == View::Avatar => crate::pages::avatar::avatar(root, width, cx).into_any_element(),
        None if root.games.view == View::Profile => crate::pages::profile::profile(root, width, cx).into_any_element(),
        None if root.games.view == View::Shop => crate::pages::profile::shop(root, width, cx).into_any_element(),
        None if root.games.view == View::Inbox => crate::pages::inbox::inbox(root, width, cx).into_any_element(),
        None if root.games.view == View::Settings => crate::pages::rsettings::page(root, width, cx).into_any_element(),
        None if root.games.view == View::Mods => crate::pages::mods::page(root, width, cx).into_any_element(),
        None if root.games.view == View::Servers => crate::pages::owned::page(root, width, cx).into_any_element(),
        None if root.games.view == View::Communities => crate::pages::communities::page(root, width, cx).into_any_element(),
        None => match root.games.home_library {
            Some(tab) => shell.child(super::super::home::library(root, tab, width, cx)).into_any_element(),
            None => shell.child(grid(root, &all, width, cx)).into_any_element(),
        },
    };
    // (The page is built: what is drawn after it, a dialog or another window, is no game's.)
    set_game_tint(None);
    // The account tabs over it all (pages/tabs.rs): what is under them is the tab shown.
    // (Robux and the bell at the strip's right, as Roblox's top bar; over the page, Roblox holding the account.)
    let top = div().w_full().flex_none().flex().items_center().gap(px(8.)).child(crate::pages::tabs::strip(root, width, cx)).child(div().flex_1()).children(corner(root, cx));
    div().size_full().flex().flex_col().gap(px(8.)).child(top)
        .when(crate::pages::tabs::is_vng(root) && (root.games.view == View::Games || root.games.open.is_some()), |d| d.child(div().flex_none().px(px(12.)).py(px(8.)).rounded(px(R_M)).bg(ca(ONLINE, 0.08)).text_size(px(T_S)).text_color(c(TEXT_2)).child(root.tr("tabs.vngBrowse"))))
        .children(held_bar(root, cx)).children(notice_bars(root, cx)).child(div().flex_1().min_h_0().child(content))
}

pub(super) fn grid(root: &Root, all: &[Game], width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let inner = width - 2. * (PAGE_X);
    // (Without accents or case, as the web page's search: "hoang" finds "Hoàng".)
    let query = folded(root.game_search.read(cx).value().trim());
    // (Ranked as the switch's box is: initials, a letter wrong, words run together; best first.)
    #[allow(unused_mut)]
    let mut shown: Vec<&Game> = ranked(all.iter(), &query, |g| g.name.as_str());
    // (BLOXKEEP_SHOT_MANY=N: a hidden shot's games made N, to time the page with many.)
    #[cfg(feature = "shot")]
    crate::near::shot_many(&mut shown);
    let card_w = home_fit(inner).1 + 2. * CPAD;

    let narrow = root.narrow.get();
    let header = div()
        .w_full()
        .flex_none()
        .px(px(PAGE_X))
        .pt(px(18.))
        .pb(px(16.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(crate::pages::games::brand(root))
        .relative().child(island(root, cx))
        // (The "Live from the games' own alerts" line was taken out: "no one needs to know".)
        .child(div().flex_1())
        .child(
            div()
                // (In a window that isn't small the capsule stands in the header's middle: the box ends before it.)
                .w(px(if narrow { 220. } else { beside_island(inner).clamp(super::SEARCH_LEAST, super::SEARCH_MOST) }))
                .min_w(px(150.))
                .flex_shrink(1.)
                .child(field(&root.game_search, Some("search"))),
        );

    let mut body = div().flex().flex_col().gap(px(28.)).px(px(PAGE_X)).pt(px(4.)).pb(px(24.));
    // A search sent to Roblox (Enter): its games first, the bot's that match after.
    if let Some((q, got)) = &root.games.found {
        body = body.child(roblox_section(root, root.i18n.tv("games.results", &[("q", q)]), None, None, got.as_ref(), inner, cx));
        // Its communities (only when there are some: a search for a game rarely wants them, so no empty heading).
        if let Some((_, Some(Ok(hits)))) = root.games.clubs_found.as_ref().filter(|(at, _)| at == q).filter(|f| f.1.as_ref().is_some_and(|g| g.as_ref().is_ok_and(|l| !l.is_empty()))) {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(section_head(root.tr("gp.communityTitle"), Some(hits.len())))
                    .child(crate::pages::profile::club_hits(root, hits, inner, cx)),
            );
        }
        if !shown.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(root.tr("games.withWiki")))
                    .child(game_cards(root, "games-found", &shown, card_w, cx)),
            );
        }
        return div().size_full().flex().flex_col().child(header).child(crate::scrolled::body("games-body", body));
    }
    // As Roblox's home has it: the friends' faces, the games played lately, Roblox's charts; then the bot's games
    // (yours: followed, read or played; then the others).
    let (yours, others): (Vec<&Game>, Vec<&Game>) = shown.iter().copied().partition(|g| mine(g));
    if query.is_empty() {
        // (Each comes when Roblox answers for it: kit::arrive brings in one that comes after the page.)
        use crate::kit::arrive;
        body = body.children(radar_all(root, cx).map(|e| arrive("g-radar", e))).children(friends_strip(root, inner, cx)).children(keep_playing(root, inner, cx).map(|e| arrive("g-keep", e)));
        body = body.children(recommended(root, inner, cx).map(|e| arrive("g-recommended", e))).child(charts(root, inner, cx));
        if !yours.is_empty() {
            body = body.child(section(root, root.tr("games.mine"), "games-mine", &yours, card_w, cx));
        }
        if !others.is_empty() {
            body = body.child(section(root, root.tr("games.withWiki"), "games-wiki", &others, card_w, cx));
        }
        return div().size_full().flex().flex_col().child(header).child(crate::scrolled::body("games-body", body));
    }
    if all.is_empty() {
        let key = if root.games.wiki_games.is_some() { "news.noneTitle" } else { "news.connecting" };
        body = body.child(nothing("gamepad", format!("{}. {}", root.tr(key).trim_end_matches(['.', '…']), root.tr("news.noneText")), None));
    } else if shown.is_empty() {
        body = body.child(nothing("search", root.tr("wiki.nothing"), None));
    } else {
        let split = query.is_empty() && shown.iter().any(|g| mine(g)) && !shown.iter().all(|g| mine(g));
        let parts: Vec<(Option<String>, Vec<&Game>)> = if split {
            vec![
                (Some(root.tr("games.mine")), shown.iter().copied().filter(|g| mine(g)).collect()),
                (Some(root.tr("games.popular")), shown.iter().copied().filter(|g| !mine(g)).collect()),
            ]
        } else {
            vec![(None, shown)]
        };
        for (k, (title, games)) in parts.into_iter().enumerate() {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .when_some(title, |d, t| d.child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(t)))
                    .child(game_cards(root, ["games-part-0", "games-part-1"][k.min(1)], &games, card_w, cx)),
            );
        }
    }
    div().size_full().flex().flex_col().child(header).child(crate::scrolled::body("games-body", body))
}

/// A row's heading that opens more (as Roblox's "Friends (184) ›"): its words, a count, and a chevron.
pub(super) fn more_heading(id: &'static str, title: String) -> Hot {
    hot(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .px(px(6.))
        .mx(px(-6.))
        .h(px(H_S))
        .rounded(px(R_S))
        .cursor_pointer()
        .text_size(px(T_H))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(TEXT_2))
        .hover(|d| d.text_color(c(TEXT)))
        .child(title)
        .child(icon("chevronRight", 15., c(MUTED)))
}

/// The friends of the account whose tab is shown, faces in a row (those in a game first, then online, then the
/// rest), as many as fit: a face opens their profile here, the heading opens Friends, and the first circle adds one.
/// Only once the friends are in (they need the account's sign-in).
/// The Roblox tab's view as a number (kit::page_is), each its own page to what comes late.
pub fn view_key(root: &Root) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    std::mem::discriminant(&root.games.view).hash(&mut h);
    h.finish() % 64
}

pub(super) fn friends_strip(root: &Root, width: f32, cx: &mut Context<Root>) -> Option<AnyElement> {
    const FACE: f32 = 72.;
    const CELL: f32 = 92.;
    const GAP_F: f32 = 10.;
    let fit = (((width + GAP_F) / (CELL + GAP_F)).floor() as usize).max(2);
    // On their way: the row stands with empty faces where they will be, so nothing below it moves when they come.
    if crate::pages::friends::coming(root) {
        let blank = |i: usize| {
            div()
                .id(("gf-wait", i))
                .w(px(CELL))
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .child(div().size(px(FACE)).rounded_full().bg(c(RAISED_2)))
                .child(div().w(px(52.)).h(px(10.)).my(px(4.)).rounded(px(5.)).bg(c(RAISED_2)))
        };
        return Some(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(div().flex().child(more_heading("gf-all", root.tr("nav.friends"))))
                .child(div().flex().gap(px(GAP_F)).children((0..fit).map(blank)))
                .into_any_element(),
        );
    }
    // (No friends yet: the row still stands with its Add friend, as Roblox's own home shows it.)
    let Some(Ok(list)) = &root.friends.list else { return None };
    let rank = |k: i64| match k {
        2 => 0,
        1 | 3 => 1,
        _ => 2,
    };
    let mut people: Vec<&roblox::Friend> = list.iter().collect();
    people.sort_by_key(|f| rank(f.kind));
    // Join as the account whose friends these are, for one in a game whose server Roblox shows (the Friends page's Join;
    // Roblox's own row of faces joins from a face).
    let join_as = crate::pages::friends::looking(root).1.and_then(|a| Some(a.id.as_str()).map(str::to_string));
    let face_circle = |inner: AnyElement| div().relative().size(px(FACE)).flex_none().rounded_full().bg(c(RAISED_2)).flex().items_center().justify_center().child(inner);
    let add = hot("gf-add")
        .w(px(CELL))
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .lift(2.)
        .child(face_circle(icon("userPlus", 26., c(TEXT_2)).into_any_element()))
        .child(div().text_size(px(T_S)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT_2)).child(root.tr("games.addFriend")))
        .on_click(cx.listener(|r, _, _, cx| {
            r.games.view = View::Friends;
            r.friends.adding = true;
            cx.notify();
        }));
    let faces = people.into_iter().take(fit - 1).enumerate().map(|(i, f)| {
        // The frame they wear on Roblox (Roblox Plus) is drawn into that picture by Roblox, to its edge, as Roblox's own
        // friends row shows it: no presence ring over it then (the dot or the game still says where they are). Their
        // plain face until the framed one has come.
        let framed = (!f.framed.is_empty()).then(|| images::pic_pair(&f.framed, FACE, FACE, cx)).flatten();
        let has_frame = framed.is_some();
        let pic = framed.or_else(|| (!f.face.is_empty()).then(|| images::pic_pair(&f.face, FACE, FACE, cx)).flatten());
        let dot = match f.kind {
            2 => Some(OK),
            1 | 3 => Some(ONLINE),
            _ => None,
        };
        let who = f.id;
        let shown = if f.display.is_empty() { f.name.clone() } else { f.display.clone() };
        // In a game: its icon on the face in place of the green dot, and for how long under the name.
        let game_pic = (f.kind == 2 && !f.game_icon.is_empty()).then(|| images::pic_pair(&f.game_icon, 26., 26., cx)).flatten();
        // The game badge replaces the small dot; the ring shows presence too, unless they wear a frame.
        let ring = dot.map(c).unwrap_or_else(|| ca(DIM, 0.75));
        let dot = if game_pic.is_some() { None } else { dot };
        let span = (f.kind == 2 && f.since > 0).then(|| crate::time::span(crate::time::now_secs() - f.since));
        let joinable = f.kind == 2 && f.place > 0 && !f.job.is_empty();
        let join = join_as.clone().filter(|_| joinable).map(|acc| {
            let (place, job, name) = (f.place, f.job.clone(), f.name.clone());
            Button::new(("gf-join", i), root.tr("fr.join")).small().on_click(cx.listener(move |r, _, _, cx| {
                cx.stop_propagation();
                r.launch(Cmd::JoinServer { ids: vec![acc.to_string()], place_id: place, job_id: job.to_string(), force: false, follow: None, follow_user_id: who, follow_name: name.to_string() }, false, cx)
            }))
        });
        hot(("gf-face", i))
            .w(px(CELL))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .lift(2.)
            .child(
                face_circle(match pic {
                    Some((p, k)) => fade_in(img(p).size_full().rounded_full().object_fit(ObjectFit::Cover), &k).into_any_element(),
                    None => letter(&shown, 26.).into_any_element(),
                })
                .when(!has_frame, |d| d.child(div().absolute().inset_0().rounded_full().border_2().border_color(ring)))
                .when_some(dot, |d, col| d.child(div().absolute().right(px(2.)).bottom(px(2.)).size(px(16.)).rounded_full().bg(c(PANEL)).flex().items_center().justify_center().child(div().size(px(10.)).rounded_full().bg(c(col)))))
                .when_some(game_pic, |d, (p, k)| {
                    d.child(div().absolute().right(px(-4.)).bottom(px(-2.)).size(px(30.)).rounded(px(R_S)).bg(c(OK)).p(px(2.)).child(div().size_full().rounded(px(R_S - 2.)).overflow_hidden().child(fade_in(img(p).size_full().object_fit(ObjectFit::Cover), &k))))
                }),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(1.))
                    .child(div().max_w_full().truncate().text_size(px(T_S)).font_weight(FontWeight::MEDIUM).child(shown))
                    // (Where they are, when Roblox says: the one thing Roblox's row of faces doesn't show.)
                    .when(f.kind == 2 && !f.game.is_empty(), |d| {
                        d.child(
                            div()
                                .max_w_full()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .text_size(px(T_XS))
                                .when_some(span.clone(), |d, t| d.child(div().flex_none().text_color(c(OK)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(t)))
                                .child(div().min_w_0().truncate().text_color(if span.is_some() { c(MUTED) } else { c(OK) }).child(clean(&f.game))),
                        )
                    })
                    .when_some(join, |d, b| d.child(div().mt(px(4.)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(b))),
            )
            .on_click(cx.listener(move |r, _, _, cx| crate::pages::profile::open_person(r, who, cx)))
            // A right click: the friend's menu where the mouse is (pages/friends.rs).
            .on_mouse_down(MouseButton::Right, cx.listener(move |r, e: &MouseDownEvent, _, cx| {
                crate::pages::friends::open_face_menu(r, who, e.position);
                cx.notify();
            }))
    }).collect::<Vec<_>>();
    let title = root.i18n.tv("games.friendsN", &[("n", &list.len().to_string())]);
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().flex().child(more_heading("gf-all", title).on_click(cx.listener(|r, _, _, cx| {
                r.games.view = View::Friends;
                cx.notify();
            }))))
            .child(crate::kit::arrive("gf-faces", div().flex().gap(px(GAP_F)).child(add).children(faces)))
            .children(crate::pages::friends::face_menu(root, cx))
            .into_any_element(),
    )
}

/// The games this PC's accounts play now and played lately (Home's list), wide pictures on the page's grid (Home's
/// tiles): a click opens the game's page. Running ones say how many windows; the others, the hours played.
/// Keep playing shows open and recently played local games before supplementing them with Roblox's Continue list.
pub(super) fn keep_list(root: &Root) -> Vec<crate::pages::home::Game> {
    use crate::pages::home::{clean, Game as HomeGame};
    let mut here = crate::pages::home::games(root);
    // The hours are the account looked through's own (its list is Roblox's Continue for it): every account's stays
    // summed counted five windows of an evening as five evenings.
    let mine = account_played(root);
    let hours = |place: i64| -> (f64, f64) {
        match &mine {
            Some(list) => list.iter().find(|p| p.0 == place).map_or((0., 0.), |p| (p.1, p.2)),
            None => root.played.iter().flatten().find(|p| p.place == place).map_or((0., 0.), |p| (p.hours, p.last as f64)),
        }
    };
    if mine.is_some() {
        for g in &mut here {
            g.hours = hours(g.place).0;
        }
    }
    let Some(home) = active_home_games(root) else { return here };
    let (mut out, rest): (Vec<HomeGame>, Vec<HomeGame>) = here.into_iter().partition(|g| !g.accounts.is_empty() || g.last > 0.);
    for g in &home.continued {
        if !out.iter().any(|x| x.place == g.place) {
            let (h, last) = hours(g.place);
            out.push(HomeGame { place: g.place, name: clean(&g.name), icon: None, accounts: Vec::new(), hours: h, last });
        }
    }
    for g in rest {
        if !out.iter().any(|x| x.place == g.place) {
            out.push(g);
        }
    }
    out
}

pub(super) fn keep_playing(root: &Root, width: f32, cx: &mut Context<Root>) -> Option<AnyElement> {
    let all = keep_list(root);
    if all.is_empty() {
        return None;
    }
    let (cols, w) = home_fit(width);
    let n = all.len();
    // A wide page: the first game on a spotlight, big and playing its clip, the next ones stacked beside it.
    let wide = width >= 900.;
    let first = if wide { 4 } else { cols };
    // The rest were out of reach: the head counted 12 and four showed. "Show all" lays them out under the first
    // ones.
    let open = root.games.keep_all && n > first;
    let head = section_head(root.tr("games.keepPlaying"), Some(n)).when(n > first, |d| {
        // (Its words end at the page's edge, where the tiles under it do: its own padding stands past it.)
        d.child(div().flex_none().mr(px(-10.)).child(
            Button::new("gk-all", root.tr(if open { "gp.less" } else { "games.keepAll" }))
                .icon_end(if open { "chevronUp" } else { "chevronDown" })
                .quiet()
                .small()
                .on_click(cx.listener(|r, _, _, cx| {
                    r.games.keep_all = !r.games.keep_all;
                    cx.notify();
                })),
        ))
    });
    let tile = |i: usize, g: &crate::pages::home::Game, cx: &mut Context<Root>| -> AnyElement {
        let (place, name) = (g.place, g.name.clone());
        let icon_url = crate::pages::home::look(root, g.place, "icon").map(str::to_string).or(g.icon.clone());
        cascade(
            "gk-in",
            i,
            crate::pages::home::cover_tile(("gk-tile", i), crate::pages::home::look(root, g.place, "cover").map(str::to_string), icon_url, g.name.clone(), played(root, g), g.accounts.len(), false, w, false, crate::pages::clips::tile_clip(root, place, format!("gk-{i}"), cx), cx).on_click(
                cx.listener(move |r, _, _, cx| {
                    open_place(r, place, &name);
                    cx.notify();
                }),
            ),
        )
        .into_any_element()
    };
    let top = if wide {
        spotlight(root, &all, width, cx)
    } else {
        let tiles: Vec<AnyElement> = all.iter().take(first).enumerate().map(|(i, g)| tile(i, g, cx)).collect();
        crate::kit::grid(GRID_GAP).children(tiles).into_any_element()
    };
    let rest: Vec<AnyElement> = if open { all.iter().enumerate().skip(first).map(|(i, g)| tile(i, g, cx)).collect() } else { Vec::new() };
    Some(div().flex().flex_col().gap(px(12.)).child(head).child(top).when(open, |d| d.child(crate::kit::grid(GRID_GAP).children(rest))).into_any_element())
}

/// The games the account looked through played (its stays alone, from the play history): place, hours, last start.
/// Worked out once for each history and account. None while no account is looked through or the history isn't in.
pub(super) fn account_played(root: &Root) -> Option<std::rc::Rc<Vec<(i64, f64, f64)>>> {
    thread_local! {
        static MINE: std::cell::RefCell<Option<(u64, String, std::rc::Rc<Vec<(i64, f64, f64)>>)>> = const { std::cell::RefCell::new(None) };
    }
    let (app, _, _) = crate::pages::friends::signed(root)?;
    let raw = root.games.history.as_ref()?;
    MINE.with(|m| {
        if let Some((ver, who, list)) = &*m.borrow()
            && *ver == root.played_ver
            && *who == app
        {
            return Some(list.clone());
        }
        let (sessions, known, now) = (&raw.sessions, &raw.games, raw.now);
        let own: Vec<crate::history::Session> = sessions.iter().filter(|s| s.account == app).cloned().collect();
        let list = std::rc::Rc::new(crate::history::recently_played(&own, &known, now).into_iter().map(|g| (g.place, g.hours, g.last as f64)).collect::<Vec<_>>());
        *m.borrow_mut() = Some((root.played_ver, app, list.clone()));
        Some(list)
    })
}

/// What a game in Keep playing says under its name: its windows now, else its hours, else "lately".
pub(super) fn played(root: &Root, g: &crate::pages::home::Game) -> (String, bool) {
    let running = !g.accounts.is_empty();
    let sub = if running {
        root.i18n.tv("home.runningN", &[("n", &g.accounts.len().to_string())])
    } else if g.hours > 0. {
        crate::pages::home::played_time(root, g.hours)
    } else {
        root.tr("home.recentShort")
    };
    (sub, running)
}

/// The first game big, its gameplay clip playing on its picture while the mouse rests there, as on every other tile
/// (muted, pages/clips.rs; it played on its own at first: only under the mouse), its name large on a plate at its
/// foot; the next three stacked at its right, each a picture and its name.
pub(super) fn spotlight(root: &Root, all: &[crate::pages::home::Game], width: f32, cx: &mut Context<Root>) -> AnyElement {
    const GAP_S: f32 = 16.;
    // The picture whole: Roblox's cover is 16:9 and says things at its edges (a title, a price), so the art is 16:9 too.
    // A 3:1 band cut the top and bottom off it; a 16:9 one as wide as 64 % of the page stood taller than the window
    // (2026-11-13), so its height is capped and its width follows.
    const PLATE_H: f32 = 84.;
    let art_h = ((width - GAP_S) * 0.64 * 9. / 16.).clamp(200., 420.).round();
    let big_w = (art_h * 16. / 9.).round();
    let big_h = art_h + PLATE_H;
    let side_w = width - big_w - GAP_S;
    let Some(g) = all.first() else { return div().into_any_element() };
    let (place, name) = (g.place, g.name.clone());
    let clip = crate::pages::clips::tile_clip(root, place, "gk-big", cx);
    let (sub, running) = played(root, g);
    let cover = crate::pages::home::look(root, place, "cover").map(str::to_string);
    let picture = cover.as_deref().and_then(|u| crate::images::pic_pair(u, big_w, art_h, cx));
    let icon_url = crate::pages::home::look(root, place, "icon").map(str::to_string).or(g.icon.clone());
    let badge = icon_url.as_deref().and_then(|u| crate::images::pic_sq(u, 44., cx));
    // No wide picture (not come yet, or none): the game's own icon on its colour, not an empty slab.
    let stand_in = picture.is_none().then(|| (icon_url.as_deref().and_then(|u| images::tone(u, cx)), game_icon(icon_url.clone(), &name, 128., cx)));
    let n = g.accounts.len();
    let mut acts = div().flex().gap(px(8.));
    if running {
        acts = acts.child(Button::new("gs-windows", root.i18n.tn("home.windowsN", n as i64, &[])).icon("screens").primary().on_click(cx.listener(|r, _, _, cx| {
            r.go(crate::pages::Page::Accounts);
            cx.notify();
        })));
    }
    let (p2, n2) = (place, name.clone());
    acts = acts.child(Button::new("gs-page", root.tr("home.gamePage")).icon("info").map(|b| if running { b.quiet() } else { b.primary() }).on_click(cx.listener(move |r, _, _, cx| {
        open_place(r, p2, &n2);
        cx.notify();
    })));
    // One card: the picture whole at the top, its name and buttons on a quiet footer under it (no plate over the
    // picture: the words under the picture). The only game there is has the page's width: its words stand beside the
    // picture instead, where the next ones would be.
    let alone = all.len() == 1;
    let plate = div()
        .flex()
        .gap(px(16.))
        .map(|d| if alone {
            d.flex_1().min_w_0().h_full().px(px(28.)).py(px(24.)).flex_col().justify_center().items_start().border_l_1()
        } else {
            d.h(px(PLATE_H)).flex_none().px(px(22.)).items_center().border_t_1()
        })
        .border_color(ca(WHITE, 0.06))
        .children(badge.map(|b| {
            div()
                .size(px(44.))
                .flex_none()
                .relative()
                .rounded(px(R_M))
                .overflow_hidden()
                .child(img(b).size_full().object_fit(ObjectFit::Cover))
                .child(div().absolute().inset_0().rounded(px(R_M)).border_1().border_color(ca(WHITE, 0.10)))
        }))
        .child(
            div()
                .map(|d| if alone { d.w_full().flex_none() } else { d.flex_1() })
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(match logo_img(root, place, &name, 40., 220., cx) {
                    Some(logo) => div().flex().child(logo),
                    None => div().truncate().text_size(px(T_GROUP)).line_height(px(26.)).font_weight(FontWeight::SEMIBOLD).child(game_name(name.clone(), crate::pages::home::look(root, place, "icon").map(str::to_string).or(g.icon.clone()).as_deref(), cx)),
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .text_size(px(T_S))
                        .text_color(c(MUTED))
                        .child(state_mark("game-state", running, 6., c(MUTED)))
                        .child(sub),
                ),
        )
        .child(div().flex_none().child(if alone { acts.flex_wrap() } else { acts }));
    let art = div()
        .id("gs-big-art")
        .on_hover(clip.hover)
        .relative()
        .map(|d| if alone { d.w(px(big_w)).rounded_l(px(R_L)) } else { d.w_full().rounded_t(px(R_L)) })
        .h(px(art_h))
        .flex_none()
        .overflow_hidden()
        .bg(c(RAISED_2))
        .when_some(stand_in, |d, (tone, own)| d.when_some(tone, |d, t| d.bg(ca(t, 0.35))).flex().items_center().justify_center().child(own))
        // (A picture is cut to its own corners, not to its box's: the card's.)
        .children(picture.map(|(p, k)| fade_in(img(p).size_full().map(|d| if alone { d.rounded_l(px(R_L)) } else { d.rounded_t(px(R_L)) }).object_fit(ObjectFit::Cover), &k).into_any_element()))
        .children(clip.layer);
    let big = hot("gs-big")
        .tones(c(RAISED), c(RAISED_2))
        .map(|d| if alone { d.w(px(width)).h(px(art_h)).flex_row() } else { d.w(px(big_w)).h(px(big_h)).flex_col() })
        .flex_none()
        .flex()
        .rounded(px(R_L))
        .overflow_hidden()
        .border_1()
        .border_color(ca(WHITE, 0.07))
        .cursor_pointer()
        .child(art)
        .child(plate)
        .on_click(cx.listener(move |r, _, _, cx| {
            open_place(r, place, &name);
            cx.notify();
        }));

    if alone {
        return big.into_any_element();
    }

    // The next ones, a picture and words each, filling the spotlight's height.
    // Two across when there is room for them (a wide window left the right half of this column empty, the spotlight
    // being as wide as its 16:9 picture now): up to six games, three rows.
    // (Only with more than three to show: three games stay one under the other, as before.)
    let more = all.len().saturating_sub(1);
    let across: usize = if side_w >= 640. && more > 3 { 2 } else { 1 };
    let shown = more.min(3 * across);
    let rows = shown.div_ceil(across);
    let row_h = if rows == 0 { 0. } else { ((big_h - GAP_S * (rows as f32 - 1.)) / rows as f32).min(big_h / 2.).floor() };
    let cell_w = ((side_w - GAP_S * (across as f32 - 1.)) / across as f32).floor();
    // The picture stays 16:9 whatever room the row has (a cover cut to a tall strip lost its words).
    let pic_w = (row_h * 16. / 9.).min(cell_w * 0.6).round();
    let pic_h = (pic_w * 9. / 16.).round();
    // Pictures a little lower than their rows: the rows close up to them and the gaps take the rest, so the first one
    // starts and the last one ends level with the spotlight.
    let spread = if rows > 1 { (big_h - pic_h * rows as f32) / (rows as f32 - 1.) } else { f32::MAX };
    let (row_h, gap_y) = if spread <= 44. { (pic_h, spread) } else { (row_h, GAP_S) };
    let caption = GameCaption::new();
    let side = all.iter().skip(1).take(shown).enumerate().map(|(i, g)| {
        let (place, name) = (g.place, g.name.clone());
        let (sub, running) = played(root, g);
        let pic = crate::pages::home::look(root, place, "cover").map(str::to_string).and_then(|u| crate::images::pic_pair(&u, pic_w, pic_h, cx));
        let icon_url = crate::pages::home::look(root, place, "icon").map(str::to_string).or(g.icon.clone());
        let stand_in = pic.is_none().then(|| (icon_url.as_deref().and_then(|u| images::tone(u, cx)), game_icon(icon_url.clone(), &name, (pic_h * 0.42).clamp(28., 72.).round(), cx)));
        let clip = crate::pages::clips::tile_clip(root, place, format!("gk-side-{i}"), cx);
        let art = div()
            .id(SharedString::from(format!("gs-side-art-{place}")))
            .on_hover(clip.hover)
            .relative()
            .w(px(pic_w))
            .h(px(pic_h))
            .flex_none()
            .rounded(px(R_L))
            .overflow_hidden()
            .bg(c(RAISED))
            .when_some(stand_in, |d, (tone, own)| d.when_some(tone, |d, t| d.bg(ca(t, 0.35))).flex().items_center().justify_center().child(own))
            .children(pic.map(|(p, k)| fade_in(img(p).size_full().rounded(px(R_L)).object_fit(ObjectFit::Cover), &k).into_any_element()))
            .children(clip.layer);
        let title = div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD);
        let title = if caption.ground.is_some() {
            title.text_color(on_picture(1.)).line_height(px(20.)).line_clamp(2).child(name.clone())
        } else {
            title.truncate().child(game_name(name.clone(), crate::pages::home::look(root, place, "icon").map(str::to_string).as_deref(), cx))
        };
        cascade(
            "gs-in",
            i,
            hot(("gs-side", i))
                .w(px(cell_w))
                .h(px(row_h))
                .rounded(px(R_L))
                .flex()
                .items_center()
                .gap(px(if caption.ground.is_some() { caption.inset } else { 14. }))
                // Match the cover, even when a wide row leaves space above and below it.
                .relative()
                .children(caption.ground.map(|ground| {
                    div().absolute().left(px(pic_w - R_L)).right_0().top(px((row_h - pic_h) / 2.))
                        .h(px(pic_h)).rounded_r(px(R_L)).bg(ground)
                }))
                .cursor_pointer()
                .child(art)
                .child(
                    div()
                        .min_w_0()
                        .when(caption.ground.is_some(), |d| d.flex_1().pr(px(caption.inset)))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(title)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(T_S))
                                .text_color(caption.secondary)
                                .when(running, |d| d.child(div().size(px(6.)).rounded_full().bg(c(OK))))
                                .child(div().min_w_0().truncate().child(sub)),
                        ),
                )
                .on_click(cx.listener(move |r, _, _, cx| {
                    open_place(r, place, &name);
                    cx.notify();
                })),
        )
        .into_any_element()
    });
    div().flex().gap(px(GAP_S)).child(big).child(div().w(px(side_w)).min_w_0().flex().flex_wrap().content_start().gap_x(px(GAP_S)).gap_y(px(gap_y)).children(side)).into_any_element()
}

pub(super) fn section(root: &Root, title: String, id: &'static str, games: &[&Game], card_w: f32, cx: &mut Context<Root>) -> impl IntoElement {
    div().flex().flex_col().gap(px(12.)).child(section_head(title, Some(games.len()))).child(game_cards(root, id, games, card_w, cx))
}

/// The bot's games as cards in lines, only the lines in view made once there are many (crate::near).
pub(super) fn game_cards(root: &Root, id: &'static str, games: &[&Game], card_w: f32, cx: &mut Context<Root>) -> Div {
    let key = crate::near::sig((games.len(), games.first().map(|g| g.id.as_str()), card_w.to_bits()));
    // (A card: its picture, 16:9, and the name and line beside the 36 px icon under it.)
    let guess = (card_w - 2. * CPAD) * 9. / 16. + 2. * CPAD + 12. + 40.;
    let scroll = crate::scrolled::handle("games-body");
    div().mx(px(-CPAD)).child(crate::near::tiles_in(Some(&scroll), id, games.len(), card_w, CGAP, key, false, guess, |i| card(root, games[i], card_w, cx).into_any_element()))
}

/// Roblox's charts: a pill a row (Trending, Up-and-coming…), and the row's games.
pub(super) fn recommended(root: &Root, width: f32, cx: &mut Context<Root>) -> Option<AnyElement> {
    let games = &active_home_games(root)?.recommended;
    if games.is_empty() {
        return None;
    }
    // (Four rows before Show all.)
    let visible = board_fit(width).0 * 4;
    let open = root.games.recommended_all;
    let shown = if open { games.len() } else { visible.min(games.len()) };
    Some(div().id("recommended-games").flex().flex_col().gap(px(12.))
        .child(div().flex().items_center().justify_between().gap(px(8.))
            .child(section_head(root.tr("games.recommended"), None))
            .when(games.len() > visible, |d| d.child(div().flex_none().mr(px(-10.)).child(
                Button::new("recommended-all", root.tr(if open { "gp.less" } else { "games.keepAll" }))
                    .small().quiet().icon_end(if open { "chevronUp" } else { "chevronDown" })
                    .on_click(cx.listener(|r, _, _, cx| {
                        r.games.recommended_all = !r.games.recommended_all;
                        cx.notify();
                    }))
            ))))
        .child(board(root, &games[..shown], None, width, cx))
        .into_any_element())
}

/// How many of Roblox's charts are rows here.
pub(super) const CHART_ROWS: usize = 12;
/// A square tile's picture (the rows after the first).
pub(super) const SQUARE: f32 = 132.;

/// Roblox's charts, each a row of its own that steps sideways with its arrows, as Roblox's charts page has them (from
/// a page made that way): the first row's games wide, the others' square. A row Roblox gave nothing for is left out;
/// no sign-in, or the charts failed: one line saying so.
pub(super) fn charts(root: &Root, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let sorts = match &root.games.sorts {
        Some(Ok(sorts)) if !sorts.is_empty() => sorts,
        other => {
            let got = other.as_ref().map(|r| r.clone().map(|_| Vec::new()));
            return roblox_section(root, root.tr("games.charts"), None, None, got.as_ref(), width, cx);
        }
    };
    let label = |s: &roblox::Sort| {
        let key = format!("rx.{}", s.id);
        if root.i18n.has(&key) { root.tr(&key) } else { s.name.clone() }
    };
    // The charts to pick at the left, Roblox's filters (device, country) and the genre at the right; a narrow window
    // puts the filters on a line of their own.
    let filters_w = if width >= 980. { 380. } else { 0. };
    let pills = div().flex().flex_wrap().items_center().gap(px(8.)).child(chart_pills(root, sorts, width - filters_w, cx)).child(div().flex_1()).child(chart_filters(root, width, cx));
    // One chart picked in the filter: it alone, every game of it, as before the rows (its leader big).
    if let Some(picked) = root.games.sort_at.as_ref().and_then(|id| sorts.iter().find(|s| s.id == *id)) {
        let got = root.games.rows.get(&picked.id).map(|g| g.clone().map(|l| genre_cut(root, &l).into_owned()));
        if matches!(&got, Some(Ok(l)) if l.is_empty()) && root.games.chart_genre.is_some() {
            return div().flex().flex_col().gap(px(12.)).child(section_head(root.tr("games.charts"), None)).child(pills).child(div().h(px(120.)).flex().child(empty_note(root.tr("chart.genreNone")))).into_any_element();
        }
        return roblox_section(root, root.tr("games.charts"), Some(pills), Some(label(picked)), got.as_ref(), width, cx);
    }
    // Re-activation redraws the page. Preserve measured space for distant charts without
    // reconstructing every tile, tooltip and image on that first frame.
    let scroll = crate::scrolled::handle("games-body");
    let rows: Vec<AnyElement> = sorts
        .iter()
        .take(CHART_ROWS)
        .enumerate()
        .filter_map(|(k, s)| {
            let state = match root.games.rows.get(&s.id) {
                Some(Ok(games)) if genre_cut(root, games).is_empty() => return None,
                Some(Ok(games)) => Some(Ok(genre_cut(root, games).len())),
                Some(Err(_)) => Some(Err(())),
                None => None,
            };
            let key = crate::near::named("games-chart-row-", &k.to_string());
            let sig = crate::near::sig((s.id.as_str(), width.to_bits(), state));
            let row = crate::near::away_in(&scroll, key, sig, false, None, || {
                chart_row(root, k == 0, s, label(s), width, cx).unwrap_or_else(|| div().into_any_element())
            });
            Some(crate::kit::arrive(("g-chart", k), row).into_any_element())
        })
        .collect();
    if rows.is_empty() && root.games.chart_genre.is_some() && sorts.iter().take(CHART_ROWS).any(|s| matches!(root.games.rows.get(&s.id), Some(Ok(_)))) {
        return div().flex().flex_col().gap(px(12.)).child(section_head(root.tr("games.charts"), None)).child(pills).child(div().h(px(120.)).flex().child(empty_note(root.tr("chart.genreNone")))).into_any_element();
    }
    if rows.is_empty() {
        // (Every row empty with no account to ask with: Roblox's rule, the line with Add account.)
        if matches!(root.games.chart_signed_in, Some(false)) && let Some(first) = root.games.rows.get(&sorts[0].id).cloned() {
            return roblox_section(root, root.tr("games.charts"), Some(div()), None, Some(&first), width, cx);
        }
        let failed = sorts.iter().take(CHART_ROWS).all(|s| matches!(root.games.rows.get(&s.id), Some(Err(_))));
        let got: Option<Result<Vec<roblox::Game>, String>> = failed.then(|| Err(String::new()));
        return roblox_section(root, root.tr("games.charts"), None, None, got.as_ref(), width, cx);
    }
    div().flex().flex_col().gap(px(12.))
        .child(section_head(root.tr("games.charts"), None))
        .child(pills)
        .child(div().mt(px(8.)).flex().flex_col().gap(px(28.)).children(rows))
        .into_any_element()
}

/// A chart's games of the genre picked in the charts' filters (all of them when none is).
pub(super) fn genre_cut<'a>(root: &Root, list: &'a [roblox::Game]) -> std::borrow::Cow<'a, [roblox::Game]> {
    match root.games.chart_genre.as_deref() {
        None => std::borrow::Cow::Borrowed(list),
        Some(g) => std::borrow::Cow::Owned(list.iter().filter(|x| x.genre == g).cloned().collect()),
    }
}

/// The charts' filters at the right of the charts: Device and Location as Roblox's Charts page has them (its options,
/// asked of Roblox), then Genre (the genres the charts shown carry, the most common first). Each a menu.
fn chart_filters(root: &Root, width: f32, cx: &mut Context<Root>) -> Div {
    let filters = root.games.chart_filters.clone().unwrap_or_default();
    let mut bar = div().flex().flex_none().items_center().gap(px(6.));
    for f in &filters {
        let kind: &'static str = match f.kind.as_str() {
            "device" => "device",
            "country" => "country",
            _ => continue,
        };
        let now = if kind == "device" { &root.games.chart_device } else { &root.games.chart_country };
        let now = if now.is_empty() { f.picked.clone() } else { now.clone() };
        let name = |id: &str, roblox: &str| -> String {
            if kind == "country" {
                if id == "all" {
                    root.tr("chart.allPlaces")
                } else {
                    // (Roblox's own name for the few the app has none for, not their bare two letters.)
                    let own = super::one_game::country(root, id);
                    if own.eq_ignore_ascii_case(id) && !roblox.is_empty() { roblox.to_string() } else { own }
                }
            } else {
                let key = format!("chart.dev.{id}");
                if root.i18n.has(&key) { root.tr(&key) } else { roblox.to_string() }
            }
        };
        let mut options: Vec<(Option<String>, String)> = f.options.iter().map(|(id, n)| (Some(id.clone()), name(id, n))).collect();
        // (Countries by their name in the app's language, All first.)
        if kind == "country" {
            options.sort_by(|a, b| (a.0.as_deref() != Some("all")).cmp(&(b.0.as_deref() != Some("all"))).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
        }
        let shown = options.iter().find(|o| o.0.as_deref() == Some(now.as_str())).map(|o| o.1.clone()).unwrap_or_else(|| now.clone());
        let mark = if kind == "device" { "monitor" } else { "globe" };
        bar = bar.child(filter_menu(root, kind, mark, shown, Some(now), options, width, cx));
    }
    // Genre: what the charts that came carry, the most common first.
    let mut count: Vec<(String, usize)> = Vec::new();
    for list in root.games.rows.values().filter_map(|g| g.as_ref().ok()) {
        for g in list.iter().filter(|g| !g.genre.is_empty()) {
            match count.iter_mut().find(|(n, _)| *n == g.genre) {
                Some(c) => c.1 += 1,
                None => count.push((g.genre.clone(), 1)),
            }
        }
    }
    if let Some(g) = &root.games.chart_genre && !count.iter().any(|(n, _)| n == g) {
        count.push((g.clone(), 0));
    }
    count.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if !count.is_empty() {
        let genre = |g: &str| {
            let key = format!("chart.genre.{}", g.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>());
            if root.i18n.has(&key) { root.tr(&key) } else { g.to_string() }
        };
        let mut options: Vec<(Option<String>, String)> = vec![(None, root.tr("chart.allGenres"))];
        options.extend(count.iter().map(|(g, _)| (Some(g.clone()), genre(g))));
        let shown = root.games.chart_genre.as_deref().map(genre).unwrap_or_else(|| root.tr("chart.allGenres"));
        bar = bar.child(filter_menu(root, "genre", "tag", shown, root.games.chart_genre.clone(), options, width, cx));
    }
    bar
}

/// One of the charts' filters: a tool with what is picked, its menu of options under it (a long one scrolls).
#[allow(clippy::too_many_arguments)]
fn filter_menu(root: &Root, kind: &'static str, mark: &'static str, shown: String, picked: Option<String>, options: Vec<(Option<String>, String)>, width: f32, cx: &mut Context<Root>) -> Div {
    let open = root.games.chart_menu == Some(kind);
    // The trigger owns its second click. Closing on mouse-down here would
    // cause the subsequent click to open the same menu again.
    let trigger = std::rc::Rc::new(std::cell::Cell::new(None::<Bounds<Pixels>>));
    let at = trigger.clone();
    let mut d = div().relative().flex_none().child(
        tool(SharedString::from(format!("rx-f-{kind}")), Some(mark), open).child(div().max_w(px(150.)).truncate().child(shown)).child(tool_chev()).on_click(cx.listener(move |r, _, _, cx| {
            r.games.chart_menu = if r.games.chart_menu == Some(kind) { None } else { Some(kind) };
            cx.notify();
        })),
    ).child(canvas(move |bounds, _, _| at.set(Some(bounds)), |_, _, _, _| {}).absolute().inset_0());
    let key = format!("rx-f-pop-{kind}");
    if crate::pages::accounts::pop_alive(&key, open) {
        let mut rows = div().id(SharedString::from(format!("rx-f-list-{kind}"))).max_h(px(340.)).overflow_y_scroll().flex().flex_col();
        for (i, (value, label)) in options.into_iter().enumerate() {
            let on = value == picked;
            rows = rows.child(
                menu_row((SharedString::from(format!("rx-f-row-{kind}")), i))
                    .flex_none()
                    .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                    .child(div().min_w_0().flex_1().truncate().child(label))
                    .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
                    .on_click(cx.listener(move |r, _, _, cx| super::pick_chart_filter(r, kind, value.clone(), cx))),
            );
        }
        let panel = div()
            .id(SharedString::from(format!("rx-f-box-{kind}")))
            .occlude()
            .w(px(240f32.min((width - 14.).max(165.))))
            .p(px(6.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .on_mouse_down_out(cx.listener(move |r, event: &MouseDownEvent, _, cx| {
                if r.games.chart_menu == Some(kind) && !trigger.get().is_some_and(|b| b.contains(&event.position)) {
                    r.games.chart_menu = None;
                    cx.notify();
                }
            }))
            .child(rows);
        d = d.child(popup(PopAt::BelowRight(TOOL_H + 4.), key, open, panel));
    }
    d
}

/// The charts' filter: All (every chart, a row each), then the charts that fit, the rest under More.
pub(super) fn chart_pills(root: &Root, sorts: &[roblox::Sort], width: f32, cx: &mut Context<Root>) -> Div {
    let label = |s: &roblox::Sort| {
        let key = format!("rx.{}", s.id);
        if root.i18n.has(&key) { root.tr(&key) } else { s.name.clone() }
    };
    let picked = root.games.sort_at.clone().filter(|id| sorts.iter().any(|s| s.id == *id));
    let active = picked.as_ref().and_then(|id| sorts.iter().find(|s| s.id == *id));
    let cap = (width * 0.46).clamp(100., 194.);
    let wide = |t: &str| (t.chars().count() as f32 * 8. + 26.).min(cap) + 6.;
    let all = root.tr("games.allCharts");
    let room = (width - 116.).max(0.);
    let mut used = wide(&all) + active.map_or(0., |s| wide(&label(s)));
    let mut shown: Vec<&roblox::Sort> = Vec::new();
    for s in sorts {
        if active.is_some_and(|a| a.id == s.id) {
            shown.push(s);
        } else if shown.len() < 5 && used + wide(&label(s)) <= room {
            used += wide(&label(s));
            shown.push(s);
        }
    }
    let rest: Vec<&roblox::Sort> = sorts.iter().filter(|s| !shown.iter().any(|x| x.id == s.id)).collect();
    let pick = |id: Option<String>| {
        move |r: &mut Root, _: &ClickEvent, _: &mut Window, cx: &mut Context<Root>| {
            r.games.sort_at = id.clone();
            r.games.more_sorts = false;
            cx.notify();
        }
    };
    let mut row = div().relative().flex().flex_none().items_center().gap(px(4.)).child(flow_from("rx-sorts"));
    row = row.child(
        chip("rx-all", picked.is_none())
            .h(px(TOOL_H))
            .px(px(12.))
            .cursor_pointer()
            .child(all)
            .on_click(cx.listener(pick(None))),
    );
    for s in shown {
        let on = picked.as_deref() == Some(s.id.as_str());
        row = row.child(
            chip(SharedString::from(format!("rx-{}", s.id)), on)
                .h(px(TOOL_H))
                .px(px(12.))
                .max_w(px(cap))
                .min_w_0()
                .cursor_pointer()
                .child(div().truncate().child(label(s)))
                .on_click(cx.listener(pick(Some(s.id.clone())))),
        );
    }
    if !rest.is_empty() {
        let open = root.games.more_sorts;
        let columns: f32 = if rest.len() > 10 && width >= 560. { 2. } else { 1. };
        let menu_w = (columns * 232. + 8.).min((width - 14.).max(165.));
        let trigger = std::rc::Rc::new(std::cell::Cell::new(None::<Bounds<Pixels>>));
        let at = trigger.clone();
        let mut more = div().relative().flex_none().child(
            tool("rx-more", None, open)
                .h(px(TOOL_H))
                .px(px(10.))
                .gap(px(4.))
                .cursor_pointer()
                .child(root.tr("games.moreSorts"))
                .child(icon(if open { "chevronUp" } else { "chevronDown" }, 13., c(MUTED)))
                .on_click(cx.listener(|r, _, _, cx| {
                    r.games.more_sorts = !r.games.more_sorts;
                    cx.notify();
                })),
        ).child(canvas(move |bounds, _, _| at.set(Some(bounds)), |_, _, _, _| {}).absolute().inset_0());
        if crate::pages::accounts::pop_alive("rx-more-pop", open) {
            let menu = div()
                .id("rx-more-menu")
                .occlude()
                .w(px(menu_w))
                .p(px(4.))
                .rounded(px(R_L))
                .border_1()
                .border_color(ca(WHITE, 0.))
                .flex()
                .flex_wrap()
                .on_mouse_down_out(cx.listener(move |r, event: &MouseDownEvent, _, cx| {
                    if r.games.more_sorts && !trigger.get().is_some_and(|b| b.contains(&event.position)) {
                        r.games.more_sorts = false;
                        cx.notify();
                    }
                }))
                .children(rest.into_iter().map(|s| {
                    menu_row(SharedString::from(format!("rxm-{}", s.id)))
                        .w(px(((menu_w - 10.) / columns).floor()))
                        .child(div().truncate().child(label(s)))
                        .on_click(cx.listener(pick(Some(s.id.clone()))))
                }));
            more = more.child(popup(PopAt::BelowRight(34.), "rx-more-pop", open, menu));
        }
        row = row.child(more);
    }
    div().flex().child(row.child(flow_to()))
}

/// How a row of square tiles fits a width: tiles a page, a tile's width (with its padding).
pub(super) fn square_fit(width: f32) -> (usize, f32) {
    let outer = width + 2. * TPAD;
    let cols = ((outer + TGAP) / (SQUARE + 2. * TPAD + TGAP)).floor().max(2.) as usize;
    (cols, ((outer - TGAP * (cols as f32 - 1.)) / cols as f32).floor())
}

/// One chart: its name, the arrows at the right (greyed at either end), and a page of its games that slides in the
/// way it was stepped. Still loading: the tiles' shapes breathing; failed: one quiet line; empty: left out.
pub(super) fn chart_row(root: &Root, wide: bool, sort: &roblox::Sort, title: String, width: f32, cx: &mut Context<Root>) -> Option<AnyElement> {
    let (cols, w, art_h) = if wide {
        let (cols, w, art_h, _) = board_fit(width);
        (cols, w, art_h)
    } else {
        let (cols, w) = square_fit(width);
        (cols, w, w - 2. * TPAD)
    };
    // Name on one line under a wide picture, on up to two under a square one; then the figures.
    let tile_h = art_h + 2. * TPAD + GAME_PAD_TOP + if wide { 18. } else { 36. } + 4. + 15. + GAME_PAD_BOTTOM;
    let got = root.games.rows.get(&sort.id);
    let cut = match got {
        Some(Ok(l)) => genre_cut(root, l),
        _ => std::borrow::Cow::Borrowed(&[][..]),
    };
    if matches!(got, Some(Ok(_))) && cut.is_empty() {
        return None;
    }
    let list: &[roblox::Game] = &cut[..cut.len().min(120)];
    let (at, dir, step) = root.games.row_at.get(&sort.id).copied().unwrap_or((0, 0., 0));
    // (The window grew since: the last page stays full.)
    let at = at.min(list.len().saturating_sub(cols));
    let can_back = at > 0;
    let can_on = at + cols < list.len();
    let go = |on: bool| {
        let id = sort.id.clone();
        move |r: &mut Root, _: &ClickEvent, _: &mut Window, cx: &mut Context<Root>| {
            let (now, _, n) = r.games.row_at.get(&id).copied().unwrap_or((0, 0., 0));
            let len = match r.games.rows.get(&id) {
                Some(Ok(l)) => l.len().min(120),
                _ => 0,
            };
            let now = now.min(len.saturating_sub(cols));
            let to = if on { (now + cols).min(len.saturating_sub(cols)) } else { now.saturating_sub(cols) };
            if to != now {
                r.games.row_at.insert(id.clone(), (to, if on { 1. } else { -1. }, n + 1));
                cx.notify();
            }
        }
    };
    let arrows = (list.len() > cols).then(|| {
        div().flex().flex_none().items_center().gap(px(6.)).mr(px(-9.))
            .child(IconButton::new(SharedString::from(format!("rxr-back-{}", sort.id)), "chevronLeft").size(32.).tip(root.tr("rx.prev")).disabled(!can_back).on_click(cx.listener(go(false))))
            .child(IconButton::new(SharedString::from(format!("rxr-on-{}", sort.id)), "chevronRight").size(32.).tip(root.tr("rx.next")).disabled(!can_on).on_click(cx.listener(go(true))))
    });
    let head = div().flex().items_center().justify_between().gap(px(8.)).child(section_head(title, None)).children(arrows);
    let body = match got {
        None => waiting_rows(cols, w - 2. * TPAD, tile_h - 2. * TPAD, TGAP + 2. * TPAD),
        Some(Err(_)) => div().h(px(36.)).flex().items_center().gap(px(8.)).text_size(px(T_M)).text_color(c(MUTED))
            .child(icon("info", 14., c(MUTED))).child(root.tr("games.chartsFailed")).into_any_element(),
        Some(Ok(_)) => {
            let page = div().mx(px(-TPAD)).flex().gap(px(TGAP)).children(list[at..(at + cols).min(list.len())].iter().enumerate().map(|(n, g)| {
                chart_tile(root, &sort.id, at + n, g, wide, w, art_h, tile_h, cx).into_any_element()
            }).collect::<Vec<_>>());
            if step == 0 {
                page.into_any_element()
            } else {
                page.with_animation(SharedString::from(format!("rxr-slide-{}-{step}", sort.id)), Animation::new(std::time::Duration::from_millis(260)).with_easing(ease_out_quint()), move |d, t| d.left(px(dir * 48. * (1. - t))).opacity(0.35 + 0.65 * t)).into_any_element()
            }
        }
    };
    Some(div().id(SharedString::from(format!("rxr-{}", sort.id))).flex().flex_col().gap(px(12.)).child(head).child(div().relative().child(body)).into_any_element())
}

/// A part with nothing to show, in the middle of its place: its mark, why, and what to do about it. Half a page tall at
/// most, so what stands under it stays in view.
pub(crate) fn nothing(mark: &'static str, words: String, act: Option<Button>) -> Div {
    div().w_full().min_h(px(240.)).pt(px(40.)).flex().flex_col().child(crate::pages::friends::blank(mark, words, act))
}

/// Players as Roblox's charts write them: 301.5K, 1.2M (the decimal mark is the language's).
pub(super) fn short_count(n: i64) -> String {
    let f = n as f64;
    let (v, unit) = if f >= 1e9 {
        (f / 1e9, "B")
    } else if f >= 1e6 {
        (f / 1e6, "M")
    } else if f >= 1e3 {
        (f / 1e3, "K")
    } else {
        return n.to_string();
    };
    let t = if v >= 100. { format!("{v:.0}") } else { format!("{v:.1}") };
    format!("{}{unit}", crate::lang::cur().decimal(t.trim_end_matches(".0")))
}

/// A game in a chart row: its picture (wide in the first row, its square icon in the others), its name, and who plays
/// it now and how many like it, each with its mark. A click opens its page here.
#[allow(clippy::too_many_arguments)]
pub(super) fn chart_tile(root: &Root, row: &str, i: usize, g: &roblox::Game, wide: bool, w: f32, art_h: f32, tile_h: f32, cx: &mut Context<Root>) -> Hot {
    let pic_w = w - 2. * TPAD;
    let image = if wide {
        art(root, g, false, pic_w, art_h, cx)
    } else {
        let u = &g.universe;
        root.games.icons.get(u).cloned().or_else(|| crate::pages::home::look(root, g.place, "icon").map(str::to_string)).and_then(|u| images::pic_pair(&u, pic_w, art_h, cx))
    };
    let tone = art_tone(root, g, cx);
    let votes = g.up + g.down;
    let (place, name) = (g.place, g.name.clone());
    let clip = crate::pages::clips::tile_clip(root, place, format!("rxt-{row}-{i}"), cx);
    let figure = |mark: &'static str, text: String| div().flex().items_center().gap(px(4.)).child(icon(mark, 12., GAME_INK_2)).child(text);
    // (The block stands where the tile's padding was, so rows keep their places and gaps.)
    game_block(SharedString::from(format!("rxt-{row}-{i}-{place}")), tone)
        .w(px(pic_w))
        .h(px(tile_h - 2. * TPAD))
        .m(px(TPAD))
        .flex_none()
        .flex()
        .flex_col()
        .cursor_pointer()
        .on_click(cx.listener(move |r, _, _, cx| {
            open_place(r, place, &name);
            cx.notify();
        }))
        .child(
            div()
                .id(SharedString::from(format!("rxt-art-{row}-{i}-{place}")))
                .on_hover(clip.hover)
                .relative()
                .w_full()
                .h(px(art_h))
                .flex_none()
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match image {
                    Some((p, k)) => d.child(fade_in(img(p).size_full().object_fit(ObjectFit::Cover), &k)),
                    None => d.child(letter(&g.name, if wide { 34. } else { 30. })),
                })
                .children(clip.layer),
        )
        .child(
            div()
                .mt(px(GAME_PAD_TOP))
                .px(px(GAME_PAD_X))
                // (As tall as the name is, one line or two, and the figures right under it.)
                .max_h(px(if wide { 18. } else { 36. }))
                .flex_none()
                .text_size(px(T_M))
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(px(18.))
                .overflow_hidden()
                .map(|d| if wide { d.truncate() } else { d.line_clamp(2) })
                .child(clean(&g.name)),
        )
        .child(
            div()
                .mt(px(4.))
                .px(px(GAME_PAD_X))
                .h(px(15.))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(px(T_S))
                .line_height(px(15.))
                .text_color(GAME_INK_2)
                .font_features(tnum())
                .when(g.playing > 0, |d| d.child(figure("user", short_count(g.playing))))
                .when(votes > 0, |d| d.child(figure("like", format!("{}%", (g.up * 100 + votes / 2) / votes)))),
        )
}

/// A heading, what to pick under it (the charts' rows), and Roblox's games as a board of pictures: loading (the
/// tiles' shapes, breathing), failed, or empty said in words. An empty row with no sign-in to send is Roblox's rule,
/// said so. `chart` is the name of the chart shown (none for a search's answer): its games are numbered, and the
/// first one leads, big.
pub(super) fn roblox_section(root: &Root, title: String, pills: Option<Div>, chart: Option<String>, got: Option<&Result<Vec<roblox::Game>, String>>, width: f32, cx: &mut Context<Root>) -> AnyElement {
    // What there is instead of games, on one quiet line of its own (not a grey sentence over an empty stretch).
    let note = |t: String, add: Option<AnyElement>| {
        div()
            .min_h(px(52.))
            .px(px(16.))
            .py(px(12.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(R_L))
            .bg(c(RAISED))
            .border_1()
            .border_color(c(LINE))
            .text_size(px(T_M))
            .text_color(c(TEXT_2))
            .child(icon("info", 15., c(MUTED)))
            .child(div().flex_1().min_w_0().child(t))
            .children(add)
            .into_any_element()
    };
    let charts = pills.is_some();
    // No account signed in to ask with: the charts' pills would pick among nothing. The heading and one line that says
    // why, with Add account in it (five pills over an info line looked unfinished, review 3a.1).
    let locked = charts && matches!(got, Some(Ok(l)) if l.is_empty()) && matches!(root.games.chart_signed_in, Some(false));
    let pills = if locked { None } else { pills };
    let body = match got {
        None => {
            let (cols, w, art_h, tile_h) = board_fit(width);
            let _ = art_h;
            waiting_rows(cols * 2, w - 2. * TPAD, tile_h - 2. * TPAD, TGAP + 2. * TPAD).into_any_element()
        }
        Some(Err(_)) if charts => note(root.tr("games.chartsFailed"), None),
        Some(Err(_)) => nothing("search", root.tr("games.noResults"), None).into_any_element(),
        Some(Ok(_)) if locked => note(
            root.tr("games.chartsSignIn"),
            Some(Button::new("rx-add-acc", root.tr("acc.add")).icon("plus").small().on_click(cx.listener(|r, _, _, cx| r.add_account(cx))).into_any_element()),
        ),
        Some(Ok(list)) if list.is_empty() && charts => note(root.tr("games.chartsFailed"), None),
        Some(Ok(list)) if list.is_empty() => nothing("search", root.tr("games.noResults"), None).into_any_element(),
        Some(Ok(list)) => board(root, list, chart, width, cx),
    };
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(section_head(title, None))
        .children(pills)
        .child(body)
        .into_any_element()
}

/// A tile's picture is about this wide; a tile has its own padding (the ground that comes up under the mouse), and
/// tiles stand this far apart.
pub(super) const TILE: f32 = 232.;
pub(super) const TPAD: f32 = 6.;
pub(super) const TGAP: f32 = GRID_GAP - 2. * TPAD;

/// How the board fits a width: tiles a row, a tile's width (with its padding), its picture's height, its height.
pub(super) fn board_fit(width: f32) -> (usize, f32, f32, f32) {
    let outer = width + 2. * TPAD;
    let cols = ((outer + TGAP) / (TILE + 2. * TPAD + TGAP)).floor().max(2.) as usize;
    let w = ((outer - TGAP * (cols as f32 - 1.)) / cols as f32).floor();
    let art_h = ((w - 2. * TPAD) * 9. / 16.).round();
    (cols, w, art_h, art_h + 2. * TPAD + GAME_PAD_TOP + 18. + 3. + 15. + GAME_PAD_BOTTOM)
}

/// The leading game's name and figures, under its picture.
const LEAD_FOOT: f32 = 76.;

/// The leading game and the next four ranks set the pace of the chart. The rest use the search grid.
pub(super) fn board(root: &Root, list: &[roblox::Game], chart: Option<String>, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let (cols, w, art_h, tile_h) = board_fit(width);
    let list = &list[..list.len().min(120)];
    let ranked = chart.is_some();
    let scope: SharedString = format!("rx-in-{}", chart.unwrap_or_default()).into();
    let mut out = div().flex().flex_col().gap(px(16.));
    let mut from = 0;
    if ranked && let Some(leader) = list.first() {
        from = list.len().min(5);
        let gap = 12.;
        let side_by_side = width >= 868. && from > 1;
        let hero_w = if side_by_side { (width * 0.62).floor() } else { width };
        let hero_h = (hero_w * 9. / 16.).round().clamp(224., 372.) + LEAD_FOOT;
        let side_w = if side_by_side { width - hero_w - gap } else { width };
        let rail_cols = if !side_by_side && side_w >= 560. { 2 } else { 1 };
        let row_h = if side_by_side { ((hero_h - 8. * (from - 2) as f32) / (from - 1) as f32).clamp(55., 132.) } else { 64. };
        let row_w = ((side_w - gap * (rail_cols - 1) as f32) / rail_cols as f32).floor();
        let rail = div().w(px(side_w)).min_w_0().flex_none().flex().flex_col().gap(px(8.)).children(
            list[1..from].chunks(rail_cols).enumerate().map(|(row, games)| {
                div().flex().gap(px(gap)).children(games.iter().enumerate().map(|(col, game)| {
                    rank_row(root, row * rail_cols + col + 2, game, row_w, row_h, cx)
                }).collect::<Vec<_>>())
            }).collect::<Vec<_>>(),
        );
        out = out.child(div().flex().when(!side_by_side, |d| d.flex_col()).gap(px(gap))
            .child(lead(root, leader, hero_w, hero_h, cx))
            .when(from > 1, |d| d.child(rail)));
    }
    let scroll = crate::scrolled::handle("games-body");
    let key = if ranked { "games-ranked-grid" } else { "games-recommended-grid" };
    let rows = list[from..].chunks(cols);
    let near = crate::near::Near::new_in(Some(&scroll), true, key, rows.len(), tile_h, TGAP, None);
    let mut grid = div().mx(px(-TPAD)).flex().flex_col().children(near.mark());
    for part in near.parts {
        grid = grid.child(match part {
            crate::near::Part::Space(h) => crate::near::space(h),
            crate::near::Part::Rows(range) => div().flex().flex_col().gap(px(TGAP)).children(range.map(|row| {
                let first = from + row * cols;
                div().flex().gap(px(TGAP)).children((first..(first + cols).min(list.len())).map(|i| {
                    cascade(scope.clone(), i, tile(root, i, &list[i], ranked, w, art_h, tile_h, cx))
                }).collect::<Vec<_>>())
            }).collect::<Vec<_>>()).into_any_element(),
        });
    }
    out.child(grid).into_any_element()
}

pub(super) fn rank_row(root: &Root, rank: usize, game: &roblox::Game, width: f32, height: f32, cx: &mut Context<Root>) -> Hot {
    // (Whole at 16:9 whatever room the row has: cut square, a cover lost its words.)
    let image_w = ((height - 8.) * 16. / 9.).min((width * 0.4).max(54.)).round();
    let image_h = (image_w * 9. / 16.).round();
    let picture = art(root, game, false, image_w, image_h, cx);
    let (place, name) = (game.place, game.name.clone());
    hot(SharedString::from(format!("rx-rank-{rank}-{place}")))
        .w(px(width)).h(px(height)).flex_none().rounded(px(R_L)).bg(c(RAISED))
        .border_1().border_color(c(LINE)).hover(|d| d.bg(c(RAISED_2)))
        .flex().items_center().gap(px(10.)).px(px(8.)).cursor_pointer()
        .child(div().w(px(20.)).flex_none().text_center().text_size(px(T_S)).font_features(tnum()).text_color(c(MUTED)).child(rank.to_string()))
        .child(div().w(px(image_w)).h(px(image_h)).flex_none().rounded(px(R_S)).overflow_hidden().bg(c(INSET))
            .flex().items_center().justify_center()
            .map(|d| match picture {
                Some((picture, key)) => d.child(fade_in(img(picture).size_full().rounded(px(R_S)).object_fit(ObjectFit::Cover), &key)),
                None => d.child(letter(&game.name, 22.)),
            }))
        .child(div().flex_1().min_w_0().flex().flex_col().gap(px(4.))
            .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(clean(&game.name)))
            .child(chart_stats(root, game, false)))
        .on_click(cx.listener(move |root, _, _, cx| { open_place(root, place, &name); cx.notify(); }))
}

pub(super) fn chart_stats(root: &Root, game: &roblox::Game, full: bool) -> Div {
    let votes = game.up + game.down;
    let players = thousands(game.playing);
    div().flex().items_center().gap(px(7.)).text_size(px(T_S)).font_features(tnum())
        .text_color(c(if full { TEXT_2 } else { MUTED }))
        .when(game.playing > 0, |d| d.child(div().flex_none().size(px(6.)).rounded_full().bg(c(OK)))
            .child(if full { root.i18n.tv("rx.playingN", &[("n", &players)]) } else { players }))
        .when(game.playing > 0 && votes > 0, |d| d.child(sep()))
        .when(votes > 0, |d| d.child(root.i18n.tv("games.likesP", &[("n", &((game.up * 100 + votes / 2) / votes).to_string())])))
}

/// A game's wide picture (its square icon until that has come), or the first letter of its name.
/// (Made at the `w`×`h` it is shown at, and with the picture itself, which keys its fade-in.)
pub(super) fn art(root: &Root, g: &roblox::Game, sharp: bool, w: f32, h: f32, cx: &mut Context<Root>) -> Option<(ImageSource, std::sync::Arc<Image>)> {
    let u = &g.universe;
    let wide = if sharp { root.games.covers_big.get(u).or_else(|| root.games.covers.get(u)) } else { root.games.covers.get(u) };
    if wide.is_none() {
        need_cover(root, *u, cx);
    }
    let pic = wide.or_else(|| root.games.icons.get(u)).cloned().or_else(|| crate::pages::home::look(root, g.place, "icon").map(str::to_string));
    pic.as_deref().and_then(|u| images::pic_pair(u, w, h, cx))
}

/// Notes a game drawn wide with no cover yet. The first one noted in a frame asks for all of them once the frame is
/// made (one call to Roblox for the frame's tiles). Until it comes, the tile shows the icon (150×150) as a stand-in.
pub(super) fn need_cover(root: &Root, universe: i64, cx: &mut Context<Root>) {
    if universe <= 0 || root.games.asked_covers.contains(&universe) {
        return;
    }
    let mut need = root.games.need_covers.borrow_mut();
    let first = need.is_empty();
    if need.insert(universe) && first {
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |r, cx| ask_covers(r, cx));
        })
        .detach();
    }
}

/// The wide pictures (480×270) of the games noted by need_cover, once each; one Roblox didn't answer is let go after a
/// while, so it is noted again if it is still drawn.
pub(super) fn ask_covers(r: &mut Root, cx: &mut Context<Root>) {
    let need = r.games.need_covers.take();
    let mut want: Vec<i64> = need.into_iter().filter(|u| !r.games.covers.contains_key(u)).collect();
    want.retain(|u| r.games.asked_covers.insert(*u));
    if want.is_empty() {
        return;
    }
    let asked = want.clone();
    let rx = crate::requests::covers(want, "480x270".into());
    cx.spawn(async move |this, cx| {
        let covers = rx.await.unwrap_or_default();
        let missed: Vec<i64> = asked.into_iter().filter(|u| !covers.contains_key(u)).collect();
        let _ = this.update(cx, |r, cx| {
            r.games.covers.extend(covers);
            cx.notify();
        });
        if !missed.is_empty() {
            cx.background_executor().timer(RETRY).await;
            let _ = this.update(cx, |r, cx| {
                for u in &missed {
                    if may_retry(r, format!("cover:{u}")) {
                        r.games.asked_covers.remove(u);
                    }
                }
                cx.notify();
            });
        }
    })
    .detach();
}

/// A chart game's own colour, from its icon (else its cover): the ground of its picture.
pub(super) fn art_tone(root: &Root, g: &roblox::Game, cx: &mut App) -> Option<u32> {
    let u = &g.universe;
    let pic = root.games.icons.get(u).or_else(|| root.games.covers.get(u)).cloned().or_else(|| crate::pages::home::look(root, g.place, "icon").map(str::to_string));
    pic.as_deref().and_then(|u| images::tone(u, cx))
}

pub(super) fn letter(name: &str, size: f32) -> Div {
    let first: String = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
    div().text_size(px(size)).font_weight(FontWeight::BOLD).text_color(c(MUTED)).child(first)
}

/// Who plays it now, on its picture: a green dot and the number.
pub(super) fn playing_pill(n: i64) -> Div {
    div()
        .h(px(22.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(R_XS))
        .bg(ca(GROUND, 0.8))
        .text_size(px(T_S))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(TEXT))
        .font_features(tnum())
        .child(div().size(px(6.)).flex_none().rounded_full().bg(c(OK)))
        .child(thousands(n))
}

/// One of Roblox's games on the board: its picture with its place in the chart and who plays it now on it, its name,
/// and how many like it. A click opens its page here.
#[allow(clippy::too_many_arguments)]
pub(super) fn tile(root: &Root, i: usize, g: &roblox::Game, ranked: bool, w: f32, art_h: f32, tile_h: f32, cx: &mut Context<Root>) -> Hot {
    let image = art(root, g, false, w - 2. * TPAD, art_h, cx);
    let tone = art_tone(root, g, cx);
    let votes = g.up + g.down;
    let (place, name) = (g.place, g.name.clone());
    let clip = crate::pages::clips::tile_clip(root, place, format!("rxg-{i}"), cx);
    game_block(SharedString::from(format!("rxg-{i}-{}", g.place)), tone)
        .w(px(w - 2. * TPAD))
        .h(px(tile_h - 2. * TPAD))
        .m(px(TPAD))
        .flex_none()
        .flex()
        .flex_col()
        .cursor_pointer()
        .on_click(cx.listener(move |r, _, _, cx| {
            open_place(r, place, &name);
            cx.notify();
        }))
        .child(
            div()
                .id(SharedString::from(format!("rxg-art-{i}-{place}")))
                .on_hover(clip.hover)
                .relative()
                .w_full()
                .h(px(art_h))
                .flex_none()
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match image {
                    Some((p, k)) => d.child(fade_in(img(p).size_full().object_fit(ObjectFit::Cover), &k)),
                    None => d.child(letter(&g.name, 34.)),
                })
                .children(clip.layer)
                .when(ranked, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(8.))
                            .left(px(8.))
                            .h(px(22.))
                            .min_w(px(22.))
                            .px(px(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(R_XS))
                            .bg(ca(GROUND, 0.8))
                            .text_size(px(T_S))
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(TEXT))
                            .font_features(tnum())
                            .child((i + 1).to_string()),
                    )
                })
                .when(!ranked && g.playing > 0, |d| d.child(div().absolute().left(px(8.)).bottom(px(8.)).child(playing_pill(g.playing)))),
        )
        .child(div().mt(px(GAME_PAD_TOP)).px(px(GAME_PAD_X)).h(px(18.)).flex_none().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).line_height(px(18.)).truncate().child(clean(&g.name)))
        .child(
            div()
                .mt(px(3.))
                .px(px(GAME_PAD_X))
                .h(px(15.))
                .flex_none()
                .text_size(px(T_S))
                .line_height(px(15.))
                .text_color(GAME_INK_2)
                .font_features(tnum())
                .when(ranked, |d| d.child(chart_stats(root, g, false).text_color(GAME_INK_2)))
                .when(!ranked && votes > 0, |d| d.child(root.i18n.tv("games.likesP", &[("n", &((g.up * 100 + votes / 2) / votes).to_string())]))),
        )
}

/// The chart's first game: its picture whole, and under it its place, name and figures, as the spotlight over it has them.
pub(super) fn lead(root: &Root, g: &roblox::Game, w: f32, h: f32, cx: &mut Context<Root>) -> Hot {
    let art_h = h - LEAD_FOOT;
    let image = art(root, g, true, w, art_h, cx);
    let (place, name) = (g.place, g.name.clone());
    let clip = crate::pages::clips::tile_clip(root, place, "rxg-lead", cx);
    let open = name.clone();
    hot(SharedString::from(format!("rxg-lead-{}", g.place)))
        .tones(c(RAISED), c(RAISED_2))
        .w(px(w))
        .h(px(h))
        .flex_none()
        .flex()
        .flex_col()
        .rounded(px(R_L))
        .overflow_hidden()
        .border_1()
        .border_color(c(LINE))
        .cursor_pointer()
        // (No lift: a band this big rising off its place read as a gap under it.)
        .lift(0.)
        .on_click(cx.listener(move |r, _, _, cx| {
            open_place(r, place, &name);
            cx.notify();
        }))
        .child(
            div()
                .id(SharedString::from(format!("rxg-lead-art-{}", g.place)))
                .on_hover(clip.hover)
                .relative()
                .w_full()
                .flex_1()
                .min_h_0()
                .rounded_t(px(R_L))
                .overflow_hidden()
                .bg(c(RAISED_2))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match image {
                    Some((p, k)) => d.child(fade_in(img(p).size_full().rounded_t(px(R_L)).object_fit(ObjectFit::Cover), &k)),
                    None => d.child(letter(&g.name, 64.)),
                })
                .children(clip.layer),
        )
        .child(
            div()
                .h(px(LEAD_FOOT))
                .flex_none()
                .px(px(18.))
                .flex()
                .items_center()
                .gap(px(14.))
                .child(div().h(px(H_S)).px(px(10.)).flex().flex_none().items_center().rounded(px(R_S)).bg(c(FACE)).text_size(px(T_L)).font_weight(FontWeight::BOLD).text_color(crate::theme::on_text()).child("#1"))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(div().truncate().text_size(px(T_GROUP)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).child(clean(&g.name)))
                        .child(chart_stats(root, g, true)),
                )
                .child(div().flex_none().child(Button::new("rxg-lead-page", root.tr("home.gamePage")).icon_end("chevronRight").on_click(cx.listener(move |r, _, _, cx| {
                    open_place(r, place, &open);
                    cx.notify();
                })))),
        )
}

/// The little that says what a game has here, on one line: news (how many new), your hours, who plays it, prices.
/// "Radar": the games where several Bloxkeep users dropped out the same way just now (the community's figures).
pub(super) fn radar(root: &Root, place: i64, name: &str) -> Vec<RadarDto> {
    radar_all_lines(root).iter().filter(|r| same(r.place.unwrap_or(0), r.name.as_deref().unwrap_or_default(), place, name)).cloned().collect()
}

pub(super) fn radar_all_lines(root: &Root) -> &[RadarDto] {
    root.state.community.as_ref().map_or(&[], |c| &c.data.radar)
}

/// Those warnings for one game, on its page: what happened, to how many PCs, in how many minutes.
pub(super) fn radar_strip(root: &Root, place: i64, name: &str) -> Option<Div> {
    // (On the game's page the lines stand open under its tabs, no box: one box was all its parts.)
    radar_lines(root, radar(root, place, name), false).map(|d| d.px(px(0.)).py(px(0.)).bg(gpui::transparent_black()).border_0())
}

/// All of them over the games' list: a small card for each, side by side, its game's picture and name over what
/// happened (a bar across the page held one line of words and a stretch of nothing).
pub(super) fn radar_all(root: &Root, cx: &mut App) -> Option<Div> {
    let lines = radar_all_lines(root);
    if lines.is_empty() {
        return None;
    }
    let known = super::list(root);
    let mut row = div().flex().flex_wrap().gap(px(10.));
    for r in lines {
        let name = r.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| root.tr("cm.aGame"));
        let place = r.place.unwrap_or(0);
        let pic = known.iter().find(|g| same(g.place, &g.name, place, &name)).and_then(|g| g.icon.clone());
        let what = root.i18n.tv(&format!("cm.radar.{}", r.why), &[("n", &r.pcs.to_string()), ("m", &r.minutes.to_string())]);
        row = row.child(
            glass_ground(div().max_w(px(460.)).min_w_0().pl(px(8.)).pr(px(14.)).py(px(8.)).rounded(px(R_L)), R_L - 1.)
                .border_1()
                .border_color(ca(WARN, 0.3))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(game_icon(pic, &name, 38., cx))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().truncate().text_size(px(T_M)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(clean(&name)))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(icon("alert", 13., c(WARN)).flex_none())
                                .child(div().min_w_0().truncate().text_size(px(T_S)).line_height(px(16.)).text_color(c(TEXT_2)).child(what)),
                        ),
                ),
        );
    }
    Some(row)
}

pub(super) fn radar_lines(root: &Root, lines: Vec<RadarDto>, named: bool) -> Option<Div> {
    if lines.is_empty() {
        return None;
    }
    // The Accounts page's calm panel for what needs a look: a faint ground of the warning's colour, the mark on its
    // own small block, the words in plain text.
    let mut strip = glass_ground(div().px(px(12.)).py(px(8.)).rounded(px(R_L)), R_L - 1.).border_1().border_color(ca(WARN, 0.3)).flex().flex_col().gap(px(4.));
    for r in &lines {
        let mut text = root.i18n.tv(&format!("cm.radar.{}", r.why), &[("n", &r.pcs.to_string()), ("m", &r.minutes.to_string())]);
        if named {
            let name = r.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| root.tr("cm.aGame"));
            text = format!("{name}: {text}");
        }
        strip = strip.child(
            div()
                .min_h(px(32.))
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(px(T_M))
                .line_height(px(19.))
                .text_color(c(TEXT))
                .child(icon("alert", 15., c(WARN)).flex_none())
                .child(div().min_w_0().flex_1().child(text)),
        );
    }
    Some(strip)
}

/// What a card says it has: its words, whether they need a look, and what they mean under the mouse (GamesView.tsx's
/// gm-tag titles).
pub(super) fn tags(root: &Root, g: &Game) -> Vec<(String, bool, Option<String>)> {
    let mut v = Vec::new();
    if !radar(root, g.place, &g.name).is_empty() {
        v.push((root.tr("cm.radarTag"), true, Some(root.tr("cm.radarTip"))));
    }
    if g.news.is_some() {
        let n = unread(g);
        v.push(if n > 0 { (root.i18n.tv("news.unreadN", &[("n", &n.to_string())]), true, None) } else { (root.tr("games.news"), false, None) });
    }
    if let Some(h) = g.played {
        let n = if h < 1. { "<1".to_string() } else { format!("{:.0}", h) };
        v.push((root.i18n.tv("games.playedH", &[("n", &n)]), false, Some(root.tr("games.playedTip"))));
    }
    if g.playing > 0 {
        v.push((root.i18n.tv("cm.playingN", &[("n", &g.playing.to_string())]), false, Some(root.tr("cm.playingTip"))));
    }
    if g.prices {
        v.push((root.tr("prices.tab"), false, None));
    }
    // Two fit a card's line at any width; the game's page says the rest.
    v.truncate(2);
    v
}

pub(super) fn game_icon(pic: Option<String>, name: &str, size: f32, cx: &mut App) -> Div {
    let image = pic.as_deref().and_then(|u| images::pic_sq(u, size, cx));
    let first: String = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(if size > 40. { R_L } else { R_S }))
        .overflow_hidden()
        .bg(c(RAISED_2))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match image {
            Some(i) => d.child(img(i).size_full().object_fit(ObjectFit::Cover)),
            None => d.text_size(px(size * 0.42)).font_weight(FontWeight::BOLD).text_color(c(MUTED)).child(first),
        })
}

/// A game: its picture, then its icon, name and what it has; a tick when followed, "New" when the bot just added it.
pub(super) fn card(root: &Root, g: &Game, w: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let cover_url = crate::pages::home::look(root, g.place, "cover").map(str::to_string);
    let cover = cover_url.as_deref().and_then(|u| images::pic_at(u, w - 12., (w - 12.) * 9. / 16., cx));
    // The game's own colour (from its icon, a PNG; else its cover): the ground under its icon when no cover came.
    let tone = icon_of(root, g).as_deref().and_then(|u| images::tone(u, cx)).or_else(|| cover_url.as_deref().and_then(|u| images::tone(u, cx)));
    let h = (w - 12.) * 9. / 16.;
    let is_new = g.news.as_ref().is_some_and(|n| n.is_new);
    let open = Open { id: g.id.clone(), place: g.place, name: g.name.clone() };
    let group = SharedString::from(format!("gm-{}", g.id));
    let tags = tags(root, g);
    let caption = GameCaption::new();
    let mut line = div().flex().items_center().gap(px(7.)).overflow_hidden().text_size(px(T_S)).text_color(caption.secondary);
    // Followed: said in words at the head of the line (a lone round tick at the card's edge had no label, review 3a.2).
    let follows = followed(g);
    if follows {
        line = line.child(div().flex_none().flex().items_center().gap(px(4.)).text_color(c(TEXT_2)).child(icon("check", 12., c(TEXT_2))).child(root.tr("news.following")));
    }
    for (i, (t, hot, tip)) in tags.into_iter().enumerate() {
        if i > 0 || follows {
            line = line.child(sep());
        }
        let tag = div().flex_none().when(hot, |d| d.text_color(c(TEXT)).font_weight(FontWeight::SEMIBOLD)).child(t);
        line = match tip {
            Some(tip) => {
                let tip = SharedString::from(tip);
                line.child(tag.id(SharedString::from(format!("gm-tag-{}-{i}", g.id))).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
            }
            None => line.child(tag),
        };
    }
    caption.tile(group.clone(), h, CPAD)
        .group(group.clone())
        .w(px(w))
        .p(px(CPAD))
        .flex()
        .flex_col()
        // (The text under the picture as Keep playing's tiles have it: the same gaps and line heights, so the rows of
        // Games home share one rhythm, review 3a.2.)
        .gap(px(caption.gap(12.)))
        .rounded(px(R_L))
        .cursor_pointer()
        .on_click(cx.listener(move |r, _, _, cx| {
            r.games.open = Some(open.clone());
            r.games.tab = Tab::Overview;
            r.games.about = false;
            cx.notify();
        }))
        .lift(3.)
        .child(
            div()
                .w_full()
                .h(px(h))
                .rounded(px(R_M))
                .overflow_hidden()
                .bg(c(RAISED))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match cover {
                    Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Cover)),
                    // No wide picture (not come yet, or none): the game's own icon on its colour, not an empty slab.
                    None => d.when_some(tone, |d, t| d.bg(ca(t, 0.35))).child(game_icon(icon_of(root, g), &g.name, (h * 0.42).min(96.), cx)),
                }),
        )
        .child(
            div()
                .px(px(caption.inset.max(2.)))
                .pb(px(12. - caption.gap(12.)))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(game_icon(icon_of(root, g), &g.name, 36., cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(T_L)).line_height(px(19.)).font_weight(FontWeight::SEMIBOLD).truncate().child(game_name(g.name.clone(), icon_of(root, g).as_deref(), cx)))
                        .child(line),
                )
                .when(is_new && !follows, |d| d.child(div().flex_none().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(FACE)).child(root.tr("news.new")))),
        )
}

