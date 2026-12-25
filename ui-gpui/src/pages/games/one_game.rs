// ───────────────────────── one game ─────────────────────────
use crate::icon_play::Move;
use super::*;

pub(super) fn page(root: &Root, all: &[Game], open: Open, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let game = all.iter().find(|g| g.id == open.id);
    let place = game.map(|g| g.place).filter(|p| *p > 0).unwrap_or(open.place);
    // The game's own colour (from its icon, else its cover) for everything on its page.
    let own = game.and_then(|g| icon_of(root, g)).or_else(|| crate::pages::home::look(root, place, "icon").map(str::to_string)).or_else(|| crate::pages::home::look(root, place, "cover").map(str::to_string));
    set_game_tint(own.as_deref().and_then(|u| images::tone(u, cx)));
    let details = root.games.details.get(&place);
    let name = details.map(|d| d.name.as_str()).filter(|n| !n.is_empty()).map(clean).unwrap_or_else(|| open.name.clone());
    let has_news = game.is_some_and(|g| g.news.is_some());
    let has_prices = game.is_some_and(|g| g.prices);
    let has_wiki = game.is_some_and(|g| g.wiki.is_some());
    let working = |v: &bk_base::reply::GameCodes| Some(v.codes.iter().filter(|c| c.works).count());
    let codes = root.games.codes.get(&place).and_then(Option::as_ref).filter(|v| !v.codes.is_empty());
    let tab = match root.games.tab {
        Tab::Codes if place > 0 => Tab::Codes,
        Tab::News if has_news => Tab::News,
        Tab::Prices if has_prices => Tab::Prices,
        Tab::Passes if place > 0 => Tab::Passes,
        Tab::Badges if place > 0 => Tab::Badges,
        Tab::Servers if place > 0 => Tab::Servers,
        Tab::Wiki if has_wiki => Tab::Wiki,
        _ => Tab::Overview,
    };
    let inner = width - 2. * (PAGE_X);
    // BLOXKEEP_SHOT_SCROLL=700: a shot's page scrolled down that far (asked again until the page is long enough).
    #[cfg(feature = "shot")]
    if let Ok(y) = std::env::var("BLOXKEEP_SHOT_SCROLL").map(|v| v.parse::<f32>().unwrap_or(0.)) {
        if (root.games.page_scroll.offset().y + px(y)).abs() > px(1.) {
            root.games.page_scroll.set_offset(point(px(0.), px(-y)));
        }
    }

    // The tab track has its own surface so the labels stay legible over illustrated themes.
    let compact = inner < 1080.;
    let mut tabs = div().relative().min_w_0().flex().flex_wrap().items_center().gap(px(3.)).child(flow_from("gt-tabs"));
    for (t, icon_name, label, count) in [
        (Tab::Overview, "info", root.tr("gp.overview"), 0),
        (Tab::News, "news", root.tr("games.news"), game.map(unread).unwrap_or(0)),
        (Tab::Prices, "tag", root.tr("prices.tab"), 0),
        (Tab::Passes, "key", root.tr("gp.passes"), 0),
        (Tab::Badges, "award", root.tr("bd.title"), 0),
        (Tab::Servers, "server", root.tr("gp.servers"), 0),
        (Tab::Codes, "gift", root.tr("gc.title"), codes.and_then(working).unwrap_or(0) as i64),
        (Tab::Wiki, "book", root.tr("gp.wiki"), 0),
    ] {
        if (t == Tab::News && !has_news)
            || (t == Tab::Prices && !has_prices)
            || (matches!(t, Tab::Passes | Tab::Badges | Tab::Servers) && place <= 0)
            || (t == Tab::Wiki && !has_wiki)
            // (Codes is there at once, as Passes and Servers: it says it is looking, then what it found.)
            || (t == Tab::Codes && place <= 0)
        {
            continue;
        }
        tabs = tabs.child(
            tab_button(t, icon_name, label, tab == t, compact)
                .when(count > 0, |d| d.child(chip_count(count as usize, tab == t)))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.games.tab = t;
                    cx.notify();
                })),
        );
    }
    let only_overview = !has_news && !has_prices && !has_wiki && place <= 0;
    let tabs = surface().mx(px(PAGE_X)).p(px(6.)).flex().items_center().justify_between().gap(px(10.))
        .child(if only_overview { div() } else { tabs.child(flow_to()) })
        .child(page_keys(root, game, &open, &name, place, cx));

    let content = match tab {
        Tab::Overview => div().flex().flex_col().gap(px(GAP + 2.)).children(stat_tiles(root, details, place, inner, cx)).child(overview(root, details, place, inner, cx)).into_any_element(),
        Tab::News => news(root, game.and_then(|g| g.news.clone()).unwrap_or_default(), inner, cx).into_any_element(),
        Tab::Prices => prices(root, &open.id, inner, cx).into_any_element(),
        Tab::Passes => crate::pages::passes::view(root, width, cx),
        Tab::Badges => crate::pages::badges::view(root, width, cx),
        Tab::Servers => div().flex().flex_col().gap(px(14.)).children(link_row(root, place, cx)).child(crate::pages::servers::view(root, details.map_or(0, |d| d.root_place_id), inner, cx)).into_any_element(),
        Tab::Wiki => crate::pages::wiki::view(root, inner, cx),
        Tab::Codes => codes_block(root, place, cx)
            .unwrap_or_else(|| {
                // (A block with the tab's mark, like the page's other empty blocks: a lone line under a head stood on the
                // theme's picture with nothing around it.)
                let codes = root.games.codes.get(&place).and_then(Option::as_ref);
                let words = match codes {
                    None => root.tr("gc.finding"),
                    Some(v) if !v.failed.is_empty() => root.i18n.tv("in.failed", &[("why", v.failed.as_str())]),
                    Some(_) => root.tr("gc.none"),
                };
                surface()
                    .px(px(22.))
                    .py(px(17.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(icon("gift", 20., c(FACE)))
                    .when(codes.is_none(), |d| d.child(spinner(14., c(MUTED))))
                    .child(div().text_size(px(T_M)).text_color(c(TEXT_2)).child(words))
            })
            .into_any_element(),
    };

    // BLOXKEEP_SHOT_BODY=game-page with BLOXKEEP_SHOT_SCROLL=<px>: a hidden shot of the game page scrolled down that far.
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_BODY").is_ok_and(|b| b == "game-page")
        && let Ok(y) = std::env::var("BLOXKEEP_SHOT_SCROLL").map(|v| v.parse::<f32>().unwrap_or(0.))
        && (root.games.page_scroll.offset().y + px(y)).abs() > px(1.)
    {
        root.games.page_scroll.set_offset(point(px(0.), px(-y)));
    }
    crate::scrolled::with_bar("game-page", &root.games.page_scroll, div().id("game-page").size_full().pb(px(crate::scrolled::foot())).overflow_y_scroll().track_scroll(&root.games.page_scroll).child(
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .pb(px(28.))
            // (Made only near the view: scrolled down to the servers, it was made again on every frame of the scroll.
            // Kept made while one of its menus is open or its link box has the keys.)
            .child({
                let sig = crate::near::sig((open.id.as_str(), width.to_bits()));
                let keep = root.games.region_menu || root.gpv.menu || root.games.switching;
                let focus = root.games.link_box.as_ref().map(|e| e.read(cx).focus_handle(cx));
                crate::near::away_in(&root.games.page_scroll, "gm-hero", sig, keep, focus, || hero(root, all, game, details, &open, &name, place, width, tab, cx).into_any_element())
            })
            .children(details.and_then(|d| community_panel(root, d.creator_group_id.unwrap_or(0), cx))
                .map(|panel| div().px(px(PAGE_X)).child(panel)))
            .when_some(root.games.picking.as_ref().filter(|(g, _)| *g == open.id).map(|(_, p)| p.clone()), |d, ticked| {
                d.child(div().relative().px(px(PAGE_X)).child(join(root, place, ticked, inner, cx)).child(brought_into_view(root)))
            })
            .when(!only_overview || game.is_some_and(|g| g.added), |d| d.child(tabs))
            .child(div().px(px(PAGE_X)).child(content)),
    ))
}

/// The account Play takes first on a game's page: the first ticked for play, else the first that can join.
pub(super) fn first_player(root: &Root) -> Option<String> {
    let pre = preselected_join_accounts(root);
    root.accounts()
        .iter()
        .map(|a| a.id.as_str().to_string())
        .find(|id| pre.contains(id))
        .or_else(|| root.accounts().iter().find(|a| crate::pages::accounts::can_join_game(a)).map(|a| a.id.as_str().to_string()))
}

/// Whether a paid-access game must still be bought by the account Play takes first (asked of the app once its
/// details name the universe). An answer that it must is asked again after a while: bought on Roblox's page meanwhile,
/// Play comes back.
pub(super) fn want_access(r: &mut Root, link: &crate::link::Link, place: i64, cx: &mut Context<Root>) {
    let Some(universe) = r.games.details.get(&place).map(|d| d.universe).filter(|u| *u > 0) else { return };
    let Some(first) = first_player(r) else { return };
    let key = (place, first.clone());
    let fresh = match r.games.access.get(&key) {
        Some((Some((_, Some(true))), at)) => at.elapsed().as_secs() < 20,
        Some((None, at)) => at.elapsed().as_secs() < 10,
        Some(_) => true,
        None => false,
    };
    if fresh {
        return;
    }
    // (Asking: what was known stands meanwhile, and nothing asks again before this answer.)
    let kept = r.games.access.get(&key).and_then(|(v, _)| *v);
    r.games.access.insert(key.clone(), (kept, std::time::Instant::now() + std::time::Duration::from_secs(3600)));
    let rx = link.typed::<bk_base::reply::GameAccess>(Cmd::GameAccess { universe_id: universe as i64, id: first.to_string() });
    cx.spawn(async move |this, cx| {
        let got = rx.await.ok().and_then(Result::ok);
        let _ = this.update(cx, |r, cx| {
            let answer = got.map(|v| (v.price, v.must_buy));
            r.games.access.insert(key, (answer.or(kept), std::time::Instant::now()));
            cx.notify();
        });
    })
    .detach();
}

/// Roblox's "Buy Item" window for a paid-access game: the account that pays, the game and its price, Buy and Cancel.
pub(super) fn open_buy(r: &mut Root, place: i64, price: i64, account: String, window: &mut Window, cx: &mut Context<Root>) {
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::component::dialog::DialogEntrance;
    let Some(universe) = r.games.details.get(&place).map(|d| d.universe).filter(|u| *u > 0) else { return };
    if window.has_active_dialog(cx) || r.games.buying.contains(&place) {
        return;
    }
    let game = r.games.open.as_ref().map(|o| o.name.clone()).unwrap_or_default();
    let who = r.accounts().iter().find(|a| a.id.as_str() == account).map(|a| (crate::pages::accounts::label(a), a.avatar_url.as_deref().unwrap_or_default().to_string()));
    let ask = r.i18n.tv("gp.buyAsk", &[("game", game.as_str()), ("price", thousands(price).as_str())]);
    let words: [SharedString; 4] = [r.tr("gp.buyTitle").into(), r.tr("shop.buy").into(), r.tr("common.cancel").into(), r.tr("common.close").into()];
    let this = cx.weak_entity();
    window.open_dialog(cx, move |dialog, _, cx| {
        let payer = who.as_ref().map(|(name, url)| {
            let face = match images::pic_sq(url, 24., cx) {
                Some(src) => div().size(px(24.)).flex_none().rounded(px(R_S)).overflow_hidden().bg(c(RAISED_2)).child(img(src).size_full()),
                None => face(name, None, 24.),
            };
            div().flex().items_center().gap(px(8.)).child(face).child(div().min_w_0().truncate().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT_2)).child(name.clone()))
        });
        let (go, game, account) = (this.clone(), game.clone(), account.clone());
        let buy = Button::new("gm-buy-yes", words[1].clone()).icon("robux").primary().on_click(move |_, w, cx| {
            w.close_dialog(cx);
            let (game, account) = (game.clone(), account.clone());
            let _ = go.update(cx, |r, cx| buy_access(r, place, universe, price, account, game, cx));
        });
        let cancel = Button::new("gm-buy-no", words[2].clone()).on_click(|_, w, cx| w.close_dialog(cx));
        let body = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .children(payer)
            .child(div().text_size(px(T_L)).line_height(px(22.)).text_color(c(TEXT)).child(ask.clone()))
            .child(div().pt(px(4.)).flex().justify_end().gap(px(8.)).child(cancel).child(buy));
        framed(dialog, words[0].clone(), words[3].clone(), |_, w, cx| w.close_dialog(cx))
            .w(px(DIALOG_AUTH_W))
            .centered()
            .entrance(DialogEntrance::FadeSlide)
            .child(dialog_body(body))
    });
}

/// Buys a paid-access game for the account at the price shown (the app's gameBuy, which checks the price again with
/// Roblox first); bought, Play comes back, else Roblox's reason says why not.
pub(super) fn buy_access(r: &mut Root, place: i64, universe: i64, price: i64, account: String, game: String, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    if !r.games.buying.insert(place) {
        return;
    }
    cx.notify();
    let rx = link.typed::<()>(Cmd::GameBuy { universe_id: universe as i64, price: price as i64, id: account.to_string() });
    cx.spawn(async move |this, cx| {
        let got = rx.await.unwrap_or_else(|_| Err(String::new()));
        let _ = this.update(cx, |r, cx| {
            r.games.buying.remove(&place);
            match got {
                Ok(_) => {
                    // (Owned now: asked again, so Play comes back from Roblox's own answer.)
                    r.games.access.remove(&(place, account));
                    r.toast = Some((r.i18n.tv("gp.buyDone", &[("game", game.as_str())]), "ok".into()));
                }
                Err(why) => {
                    let why = if why.is_empty() { r.tr("gp.buyNoAnswer") } else { why };
                    r.toast = Some((r.i18n.tv("gp.buyFailed", &[("why", why.as_str())]), "warn".into()));
                }
            }
            cx.notify();
        });
    })
    .detach();
}

/// The price of a paid-access game the account Play takes first hasn't bought yet (Robux), when known.
pub(super) fn must_buy(root: &Root, place: i64) -> Option<(i64, String)> {
    let first = first_player(root)?;
    match root.games.access.get(&(place, first.clone()))? {
        (Some((price, Some(true))), _) if *price > 0 => Some((*price, first)),
        _ => None,
    }
}

pub(super) fn preselected_join_accounts(root: &Root) -> HashSet<String> {
    root.accounts()
        .iter()
        .filter(|account| crate::pages::accounts::can_join_game(account))
        .filter_map(|account| Some(account.id.as_str()))
        .filter(|id| crate::pages::tabs::play_selected(root, id))
        .map(str::to_owned)
        .collect()
}

/// Play pressed before there was any account: the first one added is ticked in the row that waited for it.
pub fn tick_first(r: &mut Root) {
    let none = r.accounts().is_empty();
    if none || !r.games.pick_first {
        r.games.pick_first = none && r.games.picking.is_some();
        return;
    }
    let came: Vec<String> = r.accounts().iter().filter(|a| crate::pages::accounts::can_join_game(a)).map(|a| a.id.clone()).collect();
    if came.is_empty() {
        return;
    }
    r.games.pick_first = false;
    if let Some((_, ticked)) = r.games.picking.as_mut() {
        ticked.extend(came);
    }
}

/// Over the row Play opens: just opened, the page moves as little as shows it whole (its top first, in a window lower
/// than it), clear of the pills at the foot.
fn brought_into_view(root: &Root) -> impl IntoElement {
    let (scroll, show) = (root.games.page_scroll.clone(), root.games.pick_show.clone());
    // (Read here: it is the page's only while the page is being made.)
    let foot = px(crate::scrolled::foot());
    canvas(
        move |bounds, window, _| {
            if !show.get() {
                return;
            }
            let view = scroll.bounds();
            if view.size.height <= px(1.) {
                window.refresh();
                return;
            }
            show.set(false);
            const ROOM: Pixels = px(14.);
            let (top, bottom) = (bounds.top() - view.top(), bounds.bottom() - view.top());
            let end = view.size.height - foot - ROOM;
            let by = if top < ROOM || bottom - top > end - ROOM {
                ROOM - top
            } else if bottom > end {
                end - bottom
            } else {
                return;
            };
            let off = scroll.offset();
            scroll.set_offset(point(off.x, (off.y + by).min(px(0.)).max(-scroll.max_offset().y)));
            window.refresh();
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// A server picked in the Servers tab: open Play's account picker for that server.
pub fn pick_for_server(r: &mut Root, job: String) {
    let Some(open) = r.games.open.as_ref().map(|o| o.id.clone()) else { return };
    if !r.games.picking.as_ref().is_some_and(|(g, _)| *g == open) {
        r.games.picking = Some((open, preselected_join_accounts(r)));
    }
    // (The row stands over the tabs: from down the list of servers it opened out of sight.)
    r.games.pick_show.set(true);
    r.games.pick_job = Some(job);
    r.games.pick_place = None;
    // (A link pasted before would send the server's Job ID to that link's place.)
    r.games.pick_link = None;
}

/// The country Play joins a server in (ui-prefs "serverRegion", a two-letter code); None: any, Roblox picks.
pub fn region_pref() -> Option<String> {
    crate::prefs::get("serverRegion").and_then(|v| v.as_str().map(str::to_string)).filter(|s| s.len() == 2)
}

/// A country's name for the menu (every ISO code, countries.rs; a code not there by itself).
pub(crate) fn country(root: &Root, cc: &str) -> String {
    // (The languages after Vietnamese have the names Windows' own ICU gives, in assets/lang/<code>.json.)
    let own = root.i18n.own_word(&format!("country.{}", cc.trim().to_ascii_uppercase())).map(str::to_string);
    own.or_else(|| crate::countries::name(cc, root.i18n.vietnamese).map(str::to_string)).unwrap_or_else(|| cc.to_string())
}

/// A country's English name (a city of the same name is left out beside it).
pub(super) fn country_en(cc: &str) -> &'static str {
    crate::countries::english(cc).unwrap_or("")
}

/// A country's flag (flagcdn.com's picture of it), `w` wide at a flag's 4:3; a grey stand-in while it loads.
pub(crate) fn flag(cc: &str, w: f32, cx: &mut App) -> AnyElement {
    let url = format!("https://flagcdn.com/w40/{}.png", cc.to_lowercase());
    match images::pic_at(&url, w, w * 0.75, cx) {
        Some(src) => img(src).w(px(w)).h(px(w * 0.75)).flex_none().rounded(px(2.)).object_fit(ObjectFit::Cover).into_any_element(),
        None => div().w(px(w)).h(px(w * 0.75)).flex_none().rounded(px(2.)).bg(c(RAISED_2)).into_any_element(),
    }
}

/// Where a server of this game runs (country, city), when the country pick has found it.
pub(super) fn server_at(root: &Root, place: i64, job: &str) -> Option<(String, String)> {
    let v = root.games.regions.get(&place)?.as_ref()?.as_ref().ok()?;
    let row = v.servers.iter().find(|s| s.job_id == job)?;
    Some((row.cc.clone()?, row.city.clone().unwrap_or_default()))
}

/// Play's server in a country: the fullest one there that still has room for the accounts picked.
pub(super) fn region_server(r: &Root, place: i64, cc: &str) -> Option<String> {
    let v = r.games.regions.get(&place)?.as_ref()?.as_ref().ok()?;
    let party = r.games.picking.as_ref().map(|(_, t)| t.len()).unwrap_or(1).max(1) as i64;
    v.servers
        .iter()
        .filter(|s| s.cc.as_deref() == Some(cc))
        .filter(|s| s.max_players - s.playing >= party)
        .max_by_key(|s| s.playing)
        .map(|s| s.job_id.clone())
}

/// The open Play row of this game takes a server in the country picked, or says there is none with room.
pub(super) fn region_apply(r: &mut Root, place: i64, cc: &str) {
    r.games.region_note = None;
    if r.games.picking.is_none() {
        return;
    }
    match region_server(r, place, cc) {
        Some(job) => r.games.pick_job = Some(job),
        None => {
            r.games.pick_job = None;
            let name = country(r, cc);
            r.games.region_note = Some(r.i18n.tv("rg.noneThere", &[("c", &name)]));
        }
    }
}

/// Asks the app where this game's servers are (serverRegions); a Play waiting on it takes its server then.
pub fn load_regions(r: &mut Root, place: i64, cx: &mut Context<Root>) {
    if matches!(r.games.regions.get(&place), Some(None)) {
        return;
    }
    r.games.regions.insert(place, None);
    ask_regions(r, place, 0, cx);
}

/// One round of `load_regions`: the first asks of a few servers (8, shown at once: some 3 s), each next one of more
/// while the menu shows what is found, until all are placed or Roblox asks for a pause. Asking all 60 before showing
/// any took half a minute.
pub(super) fn ask_regions(r: &mut Root, place: i64, round: u32, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let ids: Vec<String> = r.games.picking.as_ref().map(|(_, t)| t.iter().cloned().collect()).unwrap_or_else(|| preselected_join_accounts(r).into_iter().collect());
    let rx = link.typed::<bk_base::reply::RegionsFound>(Cmd::ServerRegions { place_id: place, ids, ask: Some((if round == 0 { 8 } else { 16 }) as _) });
    answer(rx, cx, move |r, answer, cx| {
        // (A later round that failed keeps what the earlier ones found.)
        if round > 0 && !matches!(answer, Ok(Ok(_))) {
            if let Some(Some(Ok(v))) = r.games.regions.get_mut(&place) {
                v.more = 0;
            }
            cx.notify();
            return;
        }
        let more = matches!(&answer, Ok(Ok(v)) if v.more > 0 && !v.busy);
        let got = match answer {
            Ok(Ok(v)) if v.busy => Err(r.i18n.tv("srv.wait", &[("n", &v.retry_in.unwrap_or(20).to_string())])),
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(r.tr("srv.loadError")),
        };
        r.games.regions.insert(place, Some(got));
        // (A Play waiting for its country takes a server as soon as one there is found, or when all are asked.)
        if r.games.region_play == Some(place)
            && let Some(cc) = region_pref()
            && (!more || region_server(r, place, &cc).is_some())
        {
            r.games.region_play = None;
            region_apply(r, place, &cc);
        }
        if more && round < 8 {
            ask_regions(r, place, round + 1, cx);
        }
        cx.notify();
    });
}

/// The country pick beside Play (after another launcher's flag key beside its Play): the flag and code of the
/// country Play joins a server in, or Any; its menu lists the countries this game's servers run in now, how many
/// servers each, found through server_regions.rs.
pub(super) fn region_button(root: &Root, place: i64, cx: &mut Context<Root>) -> AnyElement {
    let chosen = region_pref();
    let open = root.games.region_menu;
    let tip: SharedString = root.tr("rg.tip").into();
    let key = div()
        .id("gm-region")
        .h(px(ACT_H))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(7.))
        .rounded(px(R_M))
        .border_1()
        .border_color(c(if open { FACE } else { LINE }))
        .text_size(px(T_M))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(TEXT))
        .cursor_pointer()
        .hover(|d| d.bg(c(RAISED_2)))
        .child(match &chosen {
            Some(cc) => flag(cc, 20., cx),
            None => icon("globe", 16., c(MUTED)).into_any_element(),
        })
        .child(chosen.clone().unwrap_or_else(|| root.tr("rg.any")))
        .child(icon(if open { "chevronUp" } else { "chevronDown" }, 14., c(MUTED)))
        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
        .on_click(cx.listener(move |r, _, _, cx| {
            // (The click that closed it by landing outside the menu doesn't open it again.)
            if r.games.region_closed.is_some_and(|t| t.elapsed().as_millis() < 250) {
                return;
            }
            r.games.region_menu = !r.games.region_menu;
            // (Asked again when it failed, and when Roblox cut the last asking short.)
            let again = match r.games.regions.get(&place) {
                Some(None) => false,
                Some(Some(Ok(v))) => v.stopped,
                _ => true,
            };
            if r.games.region_menu && again {
                load_regions(r, place, cx);
            }
            cx.notify();
        }));
    let pick = move |r: &mut Root, cc: Option<String>| {
        crate::prefs::set("serverRegion", cc.clone().map(Value::String).unwrap_or(Value::Null));
        r.games.region_menu = false;
        r.games.region_closed = Some(std::time::Instant::now());
        match cc {
            Some(cc) => region_apply(r, place, &cc),
            None => {
                r.games.region_note = None;
                r.games.pick_job = None;
            }
        }
    };
    let mut rows = div().flex().flex_col();
    rows = rows.child(div().px(px(10.)).pt(px(6.)).pb(px(4.)).text_size(px(T_XS)).font_weight(FontWeight::SEMIBOLD).text_color(glass_quiet()).child(root.tr("rg.title").to_uppercase()));
    rows = rows.child(
        menu_row("rg-any")
            .h(px(46.))
            .child(div().w(px(20.)).flex_none().flex().justify_center().child(icon("globe", 16., c(MUTED))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().truncate().text_color(c(TEXT)).child(root.tr("rg.anyRow")))
                    .child(div().truncate().text_size(px(T_S)).text_color(glass_quiet()).child(root.tr("rg.anySub"))),
            )
            .when(chosen.is_none(), |d| d.child(tick_mark(16.)))
            .on_click(cx.listener(move |r, _, _, cx| {
                pick(r, None);
                cx.notify();
            })),
    );
    let said = |text: String| div().px(px(10.)).py(px(8.)).text_size(px(T_S)).text_color(glass_quiet()).child(text);
    match root.games.regions.get(&place) {
        None | Some(None) => rows = rows.child(said(root.tr("rg.finding"))),
        Some(Some(Err(e))) => {
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pr(px(6.))
                    .child(div().flex_1().min_w_0().child(said(e.clone())))
                    .child(Button::new("rg-retry", root.tr("srv.retry")).small().on_click(cx.listener(move |r, _, _, cx| {
                        r.games.regions.remove(&place);
                        load_regions(r, place, cx);
                        cx.notify();
                    }))),
            )
        }
        Some(Some(Ok(v))) => {
            let list = &v.regions;
            if v.blocked {
                rows = rows.child(said(root.tr("rg.blocked")));
            } else if list.is_empty() {
                rows = rows.child(said(root.tr("rg.none")));
            }
            for (i, g) in list.iter().enumerate() {
                let cc = g.cc.clone();
                let name = country(root, &cc);
                // (A city named as its country, Singapore or Hong Kong, is said once.)
                let cities: Vec<String> = g.cities.iter().filter(|c| **c != name && **c != country_en(&cc)).cloned().collect();
                let words = if cities.is_empty() { name } else { format!("{name} ({})", cities.join(", ")) };
                let on = chosen.as_deref() == Some(cc.as_str());
                let to = cc.clone();
                rows = rows.child(
                    menu_row(("rg-cc", i))
                        .child(flag(&cc, 20., cx))
                        .child(div().flex_1().min_w_0().truncate().when(on, |d| d.text_color(c(TEXT))).child(words))
                        .child(div().flex_none().text_size(px(T_S)).text_color(glass_quiet()).font_features(tnum()).child(root.i18n.tv("rg.servers", &[("n", &g.servers.to_string())])))
                        .when(on, |d| d.child(tick_mark(16.)))
                        .on_click(cx.listener(move |r, _, _, cx| {
                            pick(r, Some(to.clone()));
                            cx.notify();
                        })),
                );
            }
            if v.more > 0 {
                rows = rows.child(said(root.tr("rg.findingMore")));
            }
            if v.unknown > 0 {
                rows = rows.child(said(root.i18n.tv("rg.unknown", &[("n", &v.unknown.to_string())])));
            }
            if v.stopped {
                rows = rows.child(said(root.tr("rg.limited")));
            }
        }
    }
    let menu = div()
        .id("gm-region-menu")
        .occlude()
        .w(px(300.))
        .p(px(4.))
        .rounded(px(R_L))
        .border_1()
        .border_color(ca(WHITE, 0.))
        .on_mouse_down_out(cx.listener(|r, _, _, cx| {
            if r.games.region_menu {
                r.games.region_menu = false;
                r.games.region_closed = Some(std::time::Instant::now());
                cx.notify();
            }
        }))
        .child(rows);
    div()
        .relative()
        .child(key)
        .child(popup(PopAt::BelowLeft(H_XL + 4.), "gm-region-pop", open, menu))
        .into_any_element()
}

/// Play's row: the free accounts as ticks, then Join with those ticked.
pub(super) fn join(root: &Root, place: i64, ticked: HashSet<String>, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    use crate::pages::accounts::can_join_game;
    // Not the ones this game has banned (its Overview says Banned for them).
    let banned: HashSet<String> = root
        .games
        .stays
        .get(&place)
        .map(|l| l.iter().filter(|a| s(a, "now") == "banned").map(|a| s(a, "id").to_string()).collect())
        .unwrap_or_default();
    let eligible: Vec<&AccountDto> = root.accounts().iter().filter(|a| can_join_game(a) && !banned.contains(a.id.as_str())).collect();
    let ids: Vec<String> = eligible.iter().filter_map(|a| Some(a.id.as_str())).map(str::to_string).collect();
    // The others stay in sight after them with what keeps them out, those one sign-in away first: left out, they
    // looked lost.
    let mut kept_out: Vec<(&AccountDto, Out)> = root.accounts().iter().filter_map(|a| kept_out(a, &banned).map(|why| (a, why))).collect();
    kept_out.sort_by_key(|(_, why)| *why as u8);
    let everyone = ids.len() + kept_out.len();
    let n = ids.iter().filter(|i| ticked.contains(*i)).count();
    let query = root.games.join_search.as_ref().map(|search| search.read(cx).value().trim().to_string()).unwrap_or_default();
    let rows: Vec<_> = eligible.into_iter().filter(|account| crate::pages::accounts::found(account, &query)).collect();
    let visible: Vec<String> = rows.iter().map(|account| account.id.as_str().to_string()).collect();
    let out: Vec<(AccountDto, Out)> = kept_out.into_iter().filter(|(a, _)| crate::pages::accounts::found(a, &query)).map(|(a, why)| (a.clone(), why)).collect();
    let all_on = !visible.is_empty() && visible.iter().all(|id| ticked.contains(id));
    let head = div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(div().flex_1().min_w_0().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).child(root.tr("gp.pickWho")))
        .flex_wrap()
        .when(ids.len() > 1 && !visible.is_empty(), |d| {
            let all = visible.clone();
            let filtered = !query.is_empty();
            d.child(Check::new("gm-pick-all", all_on).label(root.tr(if query.is_empty() { "gp.pickAll" } else { "gp.pickMatches" })).on_toggle({
                let this = cx.entity().downgrade();
                move |on, _, cx| {
                    let all = all.clone();
                    let on = *on;
                    let _ = this.update(cx, |r, cx| {
                        if let Some((_, t)) = r.games.picking.as_mut() {
                            if !filtered {
                                *t = if on { all.into_iter().collect() } else { HashSet::new() };
                            } else if on {
                                t.extend(all);
                            } else {
                                t.retain(|id| !all.contains(id));
                            }
                        }
                        cx.notify();
                    });
                }
            }))
        })
        // (Opened from the Servers tab: which server it joins.)
        .when_some(root.games.pick_job.clone().filter(|j| !j.is_empty()), |d, job| {
            // (With the country pick: the server's flag and city before its id.)
            let short: String = job.chars().take(8).collect();
            let line = div().flex().items_center().gap(px(6.)).text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum());
            d.child(match server_at(root, place, &job) {
                Some((cc, city)) => line.child(flag(&cc, 16., cx)).child(if city.is_empty() { short } else { format!("{city}, {short}") }),
                None => line.child(icon("server", 13., c(MUTED))).child(short),
            })
        })
        .when(root.games.region_play == Some(place), |d| {
            let name = region_pref().map(|cc| country(root, &cc)).unwrap_or_default();
            d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.i18n.tv("rg.findingRow", &[("c", &name)])))
        })
        .when_some(root.games.region_note.clone(), |d, note| d.child(div().text_size(px(T_S)).text_color(c(WARN)).child(note)))
        // (Through a pasted link: which kind.)
        .when(root.games.pick_link.is_some(), |d| {
            d.child(div().flex().items_center().gap(px(6.)).text_size(px(T_S)).text_color(c(MUTED)).child(icon("link", 13., c(MUTED))).child(root.tr("gp.linkUsed")))
        })
        .child(Button::new("gm-pick-cancel", root.tr("gp.cancel")).quiet().on_click(cx.listener(|r, _, _, cx| {
            r.games.picking = None;
            r.games.pick_job = None;
            r.games.pick_link = None;
            r.games.pick_place = None;
            cx.notify();
        })))
        .when(!ids.is_empty(), |d| {
            let go: Vec<String> = ids.iter().filter(|i| ticked.contains(*i)).cloned().collect();
            d.child(Button::new("gm-join", root.i18n.tv("gp.joinN", &[("n", &n.to_string())])).icon("play").primary().disabled(n == 0).on_click(cx.listener(
                move |r, _, _, cx| {
                    if go.is_empty() {
                        return;
                    }
                    r.games.picking = None;
                    let at = r.games.pick_place.take().unwrap_or(place);
                    let link = r.games.pick_link.take().unwrap_or_else(|| format!("https://www.roblox.com/games/{at}"));
                    match r.games.pick_job.take().filter(|j| !j.is_empty()) {
                        Some(job) => r.launch(Cmd::Launch { ids: go.iter().map(|x| x.to_string()).collect(), app_only: false, force: false, place_input: link.to_string(), job_id: job.to_string() }, false, cx),
                        None => r.play_at(&go, link, cx),
                    }
                    cx.notify();
                },
            )))
        });
    let body = if everyone > 0 && visible.is_empty() && out.is_empty() {
        div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gp.pickNoMatch")).into_any_element()
    } else if everyone > 0 {
        let this = cx.weak_entity();
        let rows: Vec<_> = rows.into_iter().cloned().collect();
        let space = (width - 52.).max(0.);
        let columns = grid_fit(space, 220., 8.).0.min(4);
        let tile = ((space - (columns - 1) as f32 * 8.) / columns as f32).floor();
        let whole = rows.len() + out.len();
        let count = whole.div_ceil(columns);
        let max_rows = ((root.window_h.get() * 0.31) / 56.).floor().clamp(2., 4.) as usize;
        let height = (count.min(max_rows) * 56) as f32;
        let out_words = OutWords {
            why: [root.tr("card.expired"), root.tr("act.opening"), root.tr("act.bannedByGame"), root.tr("card.banned")],
            sign_in: root.tr("card.relogin"),
        };
        let list = uniform_list("gm-pick-accounts", count, move |range, _, cx| {
            range.map(|row| {
                let first = row * columns;
                div().h(px(56.)).w_full().flex().gap(px(8.)).children(
                    (first..(first + columns).min(whole)).map(|i| {
                        div().w(px(tile)).flex_none().child(match rows.get(i) {
                            Some(account) => join_account(i, account, &ticked, this.clone(), cx),
                            None => out_account(i, &out[i - rows.len()], &out_words, this.clone(), cx),
                        })
                    }),
                )
            }).collect::<Vec<_>>()
        }).track_scroll(&root.games.join_scroll).h(px(height)).w_full();
        div().id("gm-pick-area").relative()
            .on_scroll(move |_, _, cx| {
                if count > max_rows {
                    cx.stop_propagation();
                }
            })
            .h(px(height)).overflow_hidden().child(list)
            .child(crate::pages::auto::scroll_bar("gm-pick-scroll", &root.games.join_scroll.0.borrow().base_handle))
            .into_any_element()
    } else if root.accounts().is_empty() {
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(div().text_size(px(T_M)).line_height(px(19.)).text_color(c(TEXT_2)).child(root.tr("gp.needAcc")))
            .child(crate::pages::accounts::start::first_account(root, false, cx))
            .into_any_element()
    } else {
        div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gp.noneCanJoin")).into_any_element()
    };
    surface().p(px(18.)).flex().flex_col().gap(px(12.)).child(head)
        .when(everyone > 8 || !query.is_empty(), |d| {
            d.children(root.games.join_search.as_ref().map(|search| {
                div().max_w(px(320.)).w_full().child(field(search, Some("search")))
            }))
        })
        .child(body)
}

/// What keeps an account out of the game being chosen for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Out {
    /// Its sign-in is gone: one sign-in away.
    SignedOut,
    Opening,
    BannedByGame,
    Banned,
}

/// Why `a` can't be ticked for a game that has banned `banned`; None when it can.
pub(super) fn kept_out(a: &AccountDto, banned: &HashSet<String>) -> Option<Out> {
    if a.banned {
        Some(Out::Banned)
    } else if a.cookie_valid == Some(false) {
        Some(Out::SignedOut)
    } else if a.state == "launching" {
        Some(Out::Opening)
    } else if banned.contains(a.id.as_str()) {
        Some(Out::BannedByGame)
    } else {
        None
    }
}

pub(super) struct OutWords {
    why: [String; 4],
    sign_in: String,
}

/// An account that can't be ticked: faint, with why under its name; one signed out opens its sign-in.
fn out_account(i: usize, (account, why): &(AccountDto, Out), words: &OutWords, root: WeakEntity<Root>, cx: &mut App) -> Hot {
    use crate::pages::accounts::{avatar, label};
    let id = account.id.as_str().to_string();
    let name = label(account);
    let signs = *why == Out::SignedOut;
    let tooltip: SharedString = format!("{name}, @{}", account.username.as_str()).into();
    hot(("gm-pick", i))
        .h(px(48.)).w_full().px(px(8.)).rounded(px(R_M)).flex().items_center().gap(px(8.))
        .border_1().border_color(c(LINE))
        .tones(ca(WHITE, 0.), if signs { c(RAISED_2) } else { ca(WHITE, 0.) })
        .child(div().flex_none().opacity(0.5).child(avatar(account, 28., RAISED, cx)))
        .child(div().min_w_0().flex_1().flex().flex_col()
            .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).text_color(c(if signs { TEXT_2 } else { MUTED })).child(name))
            .child(div().truncate().text_size(px(T_S)).text_color(c(if signs { BAD } else { MUTED })).child(words.why[*why as usize].clone())))
        .tooltip(move |_, cx| cx.new(|_| Tip(tooltip.clone())).into())
        .when(signs, |d| {
            d.cursor_pointer()
                .child(div().flex_none().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(words.sign_in.clone()))
                .on_click(move |_, window, cx| {
                    let _ = root.update(cx, |r, cx| crate::pages::quick::open_for(r, &id, window, cx));
                })
        })
}

pub(super) fn join_account(i: usize, account: &AccountDto, ticked: &HashSet<String>, root: WeakEntity<Root>, cx: &mut App) -> Hot {
    use crate::pages::accounts::{avatar, is_local, label};
    let id = account.id.as_str().to_string();
    let on = ticked.contains(&id);
    let name = label(account);
    let group = account.group.as_str();
    let tooltip: SharedString = format!("{name}, @{}", account.username.as_str()).into();
    hot(("gm-pick", i))
        .h(px(48.)).w_full().px(px(8.)).rounded(px(R_M)).flex().items_center().gap(px(8.))
        .cursor_pointer()
        .border_1().border_color(if on { ca(FACE, 0.55) } else { c(LINE) })
        .tones(if on { tinted(RAISED, FACE, 0.12) } else { c(INSET) }, c(RAISED_2))
        .child(avatar(account, 28., RAISED, cx))
        .child(div().min_w_0().flex_1().flex().flex_col()
            .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT)).child(name))
            .when(!group.is_empty(), |d| d.child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(group.to_string()))))
        .when(is_local(account), |d| d.child(div().flex_none().child(icon("monitor", 14., c(ONLINE)))))
        .child(div().size(px(16.)).flex_none().rounded(px(R_XS)).border_1()
            .border_color(if on { c(FACE) } else { c(LINE) }).flex().items_center().justify_center()
            .when(on, |d| d.bg(c(FACE)).child(icon("check", 12., c(INK)))))
        .tooltip(move |_, cx| cx.new(|_| Tip(tooltip.clone())).into())
        .on_click(move |_, _, cx| {
            let _ = root.update(cx, |r, cx| {
                if let Some((_, selection)) = r.games.picking.as_mut() {
                    if !selection.remove(&id) {
                        selection.insert(id.clone());
                    }
                }
                cx.notify();
            });
        })
}

pub(super) fn tab_button(t: Tab, icon_name: &'static str, label: String, on: bool, compact: bool) -> Hot {
    let id = match t {
        Tab::Overview => "gt-overview",
        Tab::News => "gt-news",
        Tab::Prices => "gt-prices",
        Tab::Passes => "gt-passes",
        Tab::Badges => "gt-badges",
        Tab::Servers => "gt-servers",
        Tab::Wiki => "gt-wiki",
        Tab::Codes => "gt-codes",
    };
    // (The tab shown: a Bloxkeep-yellow block in the row's dark track, as every chosen chip of the app is.)
    let base = hot(id).h(px(H_M)).px(px(if compact { 8. } else { 12. })).flex().flex_none().items_center().gap(px(6.)).rounded(px(R_M)).text_size(px(if compact { T_S } else { T_M })).font_weight(FontWeight::SEMIBOLD).cursor_pointer();
    let base = if on { base.relative().tones(ca(WHITE, 0.), ca(WHITE, 0.)).child(chosen_mark(id, R_M)).text_color(chosen_ink(&id.into())) } else { base.tones(ca(WHITE, 0.), ca(WHITE, 0.06)).text_color(c(TEXT_2)) };
    // (The row's own icons: Lucide's, in assets/icons/tab, for this row only; the rail and the rest of the app keep
    // Bloxkeep's set.)
    let glyph = svg().path(SharedString::from(format!("icons/tab/{icon_name}.svg"))).size(px(15.)).flex_none().text_color(if on { chosen_ink(&id.into()) } else { c(MUTED) });
    base.child(glyph).child(label)
}

/// The open game's name, as a button to any other game (GamesView.tsx's Switcher): a list of them, found by name in a
/// box above 6, the one open ticked; one picked opens. Alone (no other game), the name is only words.
pub(super) fn switcher(root: &Root, all: &[Game], open: &Open, name: &str, width: f32, cx: &mut Context<Root>) -> AnyElement {
    // The title belongs to the experience, while wiki artwork belongs on its own tab.
    let own = all.iter().find(|g| g.id == open.id).and_then(|g| icon_of(root, g)).or_else(|| crate::pages::home::look(root, open.place, "icon").map(str::to_string));
    let title = div().min_w_0().text_size(px(if width < 900. { T_FIG } else { T_TITLE })).font_weight(FontWeight::BOLD)
        .line_height(px(if width < 900. { 30. } else { 36. })).truncate().child(game_name(name.to_string(), own.as_deref(), cx));
    if !all.iter().any(|g| g.id != open.id) {
        return title.into_any_element();
    }
    let on = root.games.switching;
    let tip = SharedString::from(root.tr("games.switch"));
    let button = hot("gm-switch")
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(6.))
        .ml(px(-6.))
        .rounded(px(R_M))
        .cursor_pointer()
        // (No "Other games" tip while the list is open: it sat on the list's search box.)
        .when(!on, |d| d.tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
        .child(title)
        .child(icon(if on { "chevronUp" } else { "chevronDown" }, 20., c(MUTED)))
        .on_click(cx.listener(|r, _, _, cx| {
            // (A click on the name while it is open closes it: the click outside the list closed it a moment ago.)
            let just = r.games.switch_closed.take().is_some_and(|at| at.elapsed().as_millis() < 300);
            r.games.switching = !just && !r.games.switching;
            cx.notify();
        }));
    let mut wrap = div().relative().min_w_0().child(button);
    if on {
        let shown = switch_list(root, cx);
        let mut rows = div().id("gm-switch-list").flex().flex_col().max_h(px(360.)).overflow_y_scroll();
        for (i, g) in shown.iter().enumerate() {
            let here = g.id == open.id;
            let (id, n) = (g.id.clone(), unread(g));
            rows = rows.child(
                menu_row(("gm-sw", i))
                    .flex_none()
                    .when(here, |d| d.text_color(c(TEXT)))
                    .child(div().w(px(14.)).flex_none().when(here, |d| d.child(icon("check", 14., c(TEXT)))))
                    .child(game_icon(icon_of(root, g), &g.name, 22., cx))
                    .child(div().flex_1().min_w_0().truncate().child(g.name.clone()))
                    .when(n > 0, |d| d.child(chip_count(n as usize, false)))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        switch_to(r, &id);
                        cx.notify();
                    })),
            );
        }
        // Roblox's own answer for the words, under yours: any game, not only the ones in the list.
        let typed = switch_words(root, cx);
        let theirs = switch_roblox(root);
        let looking = root.games.switch_found.as_ref().is_some_and(|(_, got)| got.is_none());
        let label = |t: String| div().px(px(10.)).pt(px(10.)).pb(px(4.)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(glass_quiet()).child(t);
        if !theirs.is_empty() || (looking && typed.chars().count() >= 2) {
            rows = rows.child(label(root.tr("gp.swRoblox")).flex_none());
        }
        for (i, g) in theirs.iter().enumerate() {
            let (place, name) = (g.place, g.name.clone());
            let pic = root.games.icons.get(&g.universe).cloned();
            rows = rows.child(
                menu_row(("gm-sw-rx", i))
                    .flex_none()
                    .child(div().w(px(14.)).flex_none())
                    .child(game_icon(pic, &g.name, 22., cx))
                    .child(div().flex_1().min_w_0().truncate().child(g.name.clone()))
                    .when(g.playing > 0, |d| d.child(div().flex_none().text_size(px(T_S)).text_color(glass_quiet()).font_features(tnum()).child(big(root, g.playing as f64))))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        r.games.switching = false;
                        open_place(r, place, &name);
                        cx.notify();
                    })),
            );
        }
        if theirs.is_empty() && looking && typed.chars().count() >= 2 {
            rows = rows.child(div().flex_none().px(px(10.)).py(px(6.)).text_size(px(T_M)).text_color(glass_quiet()).child(root.tr("gp.swLooking")));
        }
        if shown.is_empty() && theirs.is_empty() && !looking {
            rows = rows.child(div().px(px(10.)).py(px(8.)).text_size(px(T_M)).text_color(glass_quiet()).child(root.tr("gp.swNone")));
        }
        let menu = div()
            .id("gm-switch-menu")
            .occlude()
            .w(px(320.))
            .p(px(4.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .on_mouse_down_out(cx.listener(|r, _, _, cx| {
                if r.games.switching {
                    r.games.switching = false;
                    r.games.switch_closed = Some(std::time::Instant::now());
                    cx.notify();
                }
            }))
            .when_some(root.games.switch_q.as_ref(), |d, e| d.child(div().p(px(4.)).child(field(e, Some("search")))))
            .child(rows);
        wrap = wrap.child(popup(PopAt::BelowLeft(40.), "gm-switch-pop", on, menu));
    }
    wrap.into_any_element()
}

/// How many of the game's pictures stand abreast across the top of its page.
pub(super) fn strip_per(width: f32) -> usize {
    if width >= 1100. {
        3
    } else if width >= 620. {
        2
    } else {
        1
    }
}

/// Yours in the game now (their ids), from the Overview's rows.
pub(super) fn mine_in_now(root: &Root, place: i64) -> Vec<String> {
    if place <= 0 {
        return Vec::new();
    }
    root.games
        .stays
        .get(&place)
        .map(|rows| {
            rows.iter()
                .filter(|a| s(a, "now") == "ingame")
                .map(|a| s(a, "id").to_string())
                .filter(|id| root.accounts().iter().any(|x| x.id.as_str() == id))
                .collect()
        })
        .unwrap_or_default()
}

/// Keep the artwork, title and play controls in one frame. All text sits on a theme surface.
#[allow(clippy::too_many_arguments)]
pub(super) fn hero(root: &Root, all: &[Game], game: Option<&Game>, details: Option<&GameDetails>, open: &Open, name: &str, place: i64, width: f32, tab: Tab, cx: &mut Context<Root>) -> impl IntoElement {
    let strip_w = width - 2. * PAGE_X;
    let per = strip_per(strip_w);
    let gap = 2.;
    let pic_w = (strip_w - gap * (per as f32 - 1.)) / per as f32;
    let badge = crate::pages::home::look(root, place, "icon").map(str::to_string)
        .or_else(|| game.and_then(|g| g.icon.clone()))
        .or_else(|| details.and_then(|d| d.icon_url.clone()).filter(|u| !u.is_empty()));
    // While the pictures aren't there: the game's own colour from its icon, not a blank dark band.
    let ground = badge.as_deref().and_then(|u| images::tone(u, cx));

    // The game's gameplay clip first (Roblox's page plays it first in its row), then its pictures; none of them yet,
    // its wide cover.
    enum Slot {
        Clip,
        Pic(String),
    }
    let clip = root.games.shot_clips.get(&place);
    let mut slots: Vec<Slot> = Vec::new();
    if clip.is_some() {
        slots.push(Slot::Clip);
    }
    match root.games.shots.get(&place).map(|(p, _)| p).filter(|p| !p.is_empty()) {
        Some(pics) => slots.extend(pics.iter().cloned().map(Slot::Pic)),
        None => slots.extend(crate::pages::home::look(root, place, "cover").map(|u| Slot::Pic(u.to_string()))),
    }
    let pages = slots.len().div_ceil(per).max(1);
    let at = if root.games.strip.0 == place { root.games.strip.1.min(pages - 1) } else { 0 };
    // (The last page shows the last few whole, not one picture beside empty room.)
    let first = (at * per).min(slots.len().saturating_sub(per));
    // Do not reserve an empty gallery for a game without media. Back and Favourite stay available.
    let few = slots.len().clamp(1, per);
    let cell_w = (strip_w - gap * (few as f32 - 1.)) / few as f32;
    let strip_h = if slots.is_empty() { 50. } else { (pic_w * 9. / 16.).round() };
    let mut row = div().absolute().inset_0().flex().justify_end().gap(px(gap));
    for slot in slots.iter().skip(first).take(per) {
        // (Its ground only under a picture still coming in; room with no picture stays the panel.)
        let cell = div().w(px(cell_w)).h_full().flex_none().relative().overflow_hidden().bg(ground.map(|t| ca(t, 0.35)).unwrap_or(ca(WHITE, 0.04)));
        row = row.child(match slot {
            Slot::Clip => {
                let video = clip.cloned();
                let has_sound = video.as_ref().is_some_and(|v| v.read(cx).has_sound());
                let sound = has_sound.then(|| crate::pages::clips::sound_button(root, ("gp-shot-sound", place as u64), cx));
                cell.bg(gpui_kit::hsla(0., 0., 0., 1.)).children(video).children(sound.map(|b| div().absolute().top(px(56.)).right(px(14.)).child(b)))
            }
            Slot::Pic(url) => {
                let pic = images::pic_pair(url, cell_w, strip_h, cx);
                cell.when_some(pic, |d, p| d.child(fade_in(img(p.0).size_full().object_fit(ObjectFit::Cover), &p.1)))
            }
        });
    }
    let strip = div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(strip_h))
        .rounded_t(px(R_L)).overflow_hidden().child(row);

    // Back to where the game was opened from, at the pictures' top left.
    let back = Button::new("gm-back", root.tr(match (root.games.back_to, root.games.home_library) {
        (Some(View::Shop), _) => "nav.shop",
        (Some(View::Profile), _) => "nav.profile",
        (Some(View::Friends), _) => "nav.friends",
        (Some(View::Communities), _) => "nav.communities",
        (_, Some(HomeTab::Games)) => "ui.myGames",
        (_, Some(HomeTab::Community)) => "ui.community",
        _ => "news.title",
    }))
    .icon("chevronLeft")
    .small()
    .smoke()
    .on_click(cx.listener(|r, _, _, cx| {
        r.games.open = None;
        if let Some(view) = r.games.back_to.take() {
            r.games.view = view;
        }
        cx.notify();
    }));

    // At the top right: which page of the pictures (a dot each, the one shown long and yellow), and Favourite with
    // how many have, pressed for the account.
    // (Dark glass on every theme: the words on it are white on a light one too.)
    // (A light theme's own accent is too dark there.)
    let lit = if crate::theme::light() { on_glass(1.) } else { c(FACE) };
    let plate = || div().relative().h(px(H_M)).flex().items_center().child(picture_glass(R_M));
    let dots = (pages > 1).then(|| {
        plate().px(px(6.)).gap(px(1.)).children((0..pages).map(|i| {
            let on = i == at;
            div()
                .id(("gm-dot", i))
                .h(px(H_M - 2.)).px(px(4.)).flex().items_center()
                .child(div().w(px(if on { 18. } else { 6. })).h(px(6.)).rounded_full()
                    .bg(if on { lit } else { ca(WHITE, 0.65) }))
                .cursor_pointer()
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.games.strip = (place, i);
                    cx.notify();
                }))
        }))
    });
    let universe = details.map(|d| d.universe).unwrap_or(0);
    let fav = details.map(|d| d.favorites).filter(|v| *v >= 0).map(|n| {
        let on = root.games.mine.get(&universe).is_some_and(|m| m.fav == Some(true));
        let tip: SharedString = root.tr(if on { "gp.unfavorite" } else { "gp.favorite" }).into();
        plate()
            .id("gp-fav")
            .px(px(10.))
            .gap(px(6.))
            .cursor_pointer()
            .text_size(px(T_S))
            .font_weight(FontWeight::SEMIBOLD)
            .font_features(tnum())
            .text_color(if on { lit } else { ca(WHITE, 1.) })
            .child(if on { crate::icon_play::icon(format!("fav-{universe}"), Move::StarFill, 15., lit, lit).into_any_element() } else { icon("star", 15., ca(WHITE, 1.)).into_any_element() })
            .child(big(root, n as f64))
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
            .on_click(cx.listener(move |r, _, _, cx| set_mine(r, place, universe, None, cx)))
    });

    // Overview has its own vote and player counts. Keep those figures in the header on other tabs.
    let mut facts: Vec<AnyElement> = Vec::new();
    if let Some(d) = details {
        let creator = d.creator.as_str();
        if !creator.is_empty() {
            let group = d.creator_group_id.unwrap_or(0);
            let author = div().flex().items_center().gap(px(5.)).text_color(c(FACE)).font_weight(FontWeight::SEMIBOLD).child(creator.to_string())
                .when(d.creator_verified, |row| {
                    let tip: SharedString = root.tr("gp.creatorVerified").into();
                    row.child(div().id("gm-creator-verified").flex_none().size(px(16.)).flex().items_center().justify_center()
                        .child(div().absolute().size(px(8.)).bg(c(WHITE)))
                        .child(icon("creatorVerified", 16., rgb(0x335fff).into()))
                        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
                });
            facts.push(if group > 0 {
                let tip: SharedString = root.tr("gp.openCommunity").into();
                hot("gm-creator-community").flex().items_center().gap(px(4.)).rounded(px(R_S)).tab_index(0)
                    .cursor_pointer().hover(|d| d.opacity(0.85))
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                    .on_click(cx.listener(move |r, _, _, cx| open_community(r, group, cx)))
                    .child(author).child(icon("chevronRight", 12., c(MUTED)))
                    .into_any_element()
            } else {
                author.into_any_element()
            });
        }
        if tab != Tab::Overview && let Some(pct) = d.liked() {
            facts.push(div().flex().items_center().gap(px(5.)).text_color(c(OK)).font_weight(FontWeight::SEMIBOLD).child(icon("like", 15., c(OK))).child(format!("{pct:.0}%")).into_any_element());
        }
        if tab != Tab::Overview && let Some(n) = Some(d.playing).filter(|n| *n >= 0) {
            facts.push(div().child(root.i18n.tv("gp.nPlaying", &[("n", &short_count(n))])).into_any_element());
        }
    }
    let in_now = mine_in_now(root, place);
    if !in_now.is_empty() {
        facts.push(div().flex().items_center().gap(px(7.)).text_color(c(TEXT)).child(div().size(px(7.)).rounded_full().bg(c(OK))).child(root.i18n.tv("gp.mineNow", &[("n", &in_now.len().to_string())])).into_any_element());
    } else if let Some(ms) = root.games.stays.get(&place).and_then(|rows| rows.iter().filter_map(|a| a.get("lastMs").and_then(Value::as_i64)).max()) {
        let ago = crate::time::ago(crate::time::now_secs() - ms / 1000, &root.i18n);
        facts.push(div().child(root.i18n.tv("gp.mineLast", &[("t", &ago)])).into_any_element());
    }
    if let Some(g) = game.filter(|g| g.playing > 0) {
        facts.push(div().child(root.i18n.tv("gp.nPcs", &[("n", &thousands(g.playing))])).into_any_element());
    }
    if let Some((ago, message)) = details.and_then(|d| fresh(root, d)) {
        use gpui_kit::component::WindowExt as _;
        let title = root.tr("gp.updated");
        let close = root.tr("common.close");
        let tip = SharedString::from(message.clone());
        facts.push(hot("gm-fresh").flex().items_center().gap(px(5.)).cursor_pointer().tab_index(0)
            .rounded(px(R_S)).px(px(7.)).py(px(3.)).bg(ca(WARN, 0.11)).text_color(c(WARN))
            .child(icon("refresh", 13., c(WARN))).child(format!("{title}, {ago}")).child(icon("info", 13., c(WARN)))
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
            .on_click(move |_, window, cx| {
                let (title, close, message) = (title.clone(), close.clone(), message.clone());
                window.open_dialog(cx, move |dialog, _, _| {
                    framed(dialog, title.clone(), close.clone(), |_, w, cx| w.close_dialog(cx))
                        .w(px(430.)).centered()
                        .child(dialog_body(div().w_full().text_size(px(T_L)).line_height(px(22.)).text_color(c(TEXT_2)).child(message.clone())))
                });
            }).into_any_element());
    }
    let line = div().flex().flex_wrap().items_center().gap_x(px(15.)).gap_y(px(5.))
        .text_size(px(T_M)).text_color(c(TEXT_2)).font_features(tnum()).children(facts);

    // At the right of the head: where to play, then Play (or the price, for a game the account must buy first).
    let news = game.and_then(|g| g.news.clone());
    let follow_on = news.as_ref().is_some_and(|n| n.followed);
    let mut acts = div().flex().flex_none().items_center().gap(px(8.));
    if place > 0 {
        acts = acts.child(region_button(root, place, cx));
    }
    let buy = (place > 0).then(|| must_buy(root, place)).flatten();
    if let Some((price, account)) = buy.clone() {
        let tip: SharedString = root.tr("gp.buyTip").into();
        let busy = root.games.buying.contains(&place);
        acts = acts.child(
            Button::new("gm-buy", if busy { root.tr("shop.buying") } else { thousands(price) })
                .icon("robux")
                .primary()
                .big()
                .disabled(busy)
                .tip(tip)
                .on_click(cx.listener(move |r, _, window, cx| open_buy(r, place, price, account.clone(), window, cx))),
        );
    }
    if place > 0 && buy.is_none() {
        let (id, picking) = (open.id.clone(), root.games.picking.as_ref().is_some_and(|(g, _)| *g == open.id));
        acts = acts.child(div().w(px(150.)).flex().child(Button::new("gm-play", root.tr("gp.play")).icon("play").primary().big().wide().on_click(cx.listener(move |r, _, _, cx| {
            r.games.picking = if picking { None } else { Some((id.clone(), preselected_join_accounts(r))) };
            r.games.pick_show.set(!picking);
            r.games.pick_job = None;
            r.games.pick_link = None;
            r.games.pick_place = None;
            r.games.region_note = None;
            // A country picked: the row opens with a server there (asked first when this game's aren't known yet).
            if !picking && let Some(cc) = region_pref() {
                match r.games.regions.get(&place) {
                    // (Still finding the rest, none there yet: waits for them.)
                    Some(Some(Ok(v))) if v.more > 0 && region_server(r, place, &cc).is_none() => r.games.region_play = Some(place),
                    Some(Some(Ok(_))) => region_apply(r, place, &cc),
                    Some(None) => r.games.region_play = Some(place),
                    _ => {
                        r.games.region_play = Some(place);
                        load_regions(r, place, cx);
                    }
                }
            }
            cx.notify();
        }))));
    }
    // A game with no place to play keeps Follow in words: it is the page's one act.
    if place <= 0 && news.is_some() {
        let game_id = open.id.clone();
        let b = Button::new("gm-follow", root.tr(if follow_on { "news.following" } else { "news.follow" })).icon(if follow_on { "check" } else { "bell" }).big();
        acts = acts.child(if follow_on { b } else { b.primary() }.on_click(cx.listener(move |r, _, _, _| r.send(Cmd::FeedFollow { game: game_id.clone().to_string(), on: !follow_on }))));
    }

    let narrow = strip_w < 710.;
    let icon_size = if strip_w < 900. { 54. } else { 66. };
    let head = div().flex().items_center().gap(px(15.))
        .child(game_icon(badge, name, icon_size, cx))
        .child(div().flex_1().min_w_0().flex().flex_col().gap(px(4.))
            .child(div().flex().min_w_0().child(switcher(root, all, open, name, width, cx))).child(line));
    let pictures = div().relative().w_full().h(px(strip_h)).flex_none().child(strip)
        .child(div().absolute().top(px(10.)).left(px(12.)).child(back))
        .child(div().absolute().top(px(10.)).right(px(12.)).flex().items_center().gap(px(8.)).children(dots).children(fav));
    surface().mx(px(PAGE_X)).mt(px(10.)).flex_none().flex().flex_col()
        .child(pictures)
        .child(div().px(px(16.)).py(px(13.)).flex().gap(px(12.))
            .map(|d| if narrow { d.flex_col().child(head) } else { d.items_center().child(head.flex_1().min_w_0()) })
            .when(place > 0 || news.is_some(), |d| d.child(acts)))
        .when(place > 0, |d| d.child(act_tiles(root, details, place, cx)))
}

/// Secondary actions share one row. Full server names and the destination URL are available on hover.
pub(super) fn act_tiles(root: &Root, details: Option<&GameDetails>, place: i64, cx: &mut Context<Root>) -> Div {
    let universe = details.map(|d| d.universe).unwrap_or(0);
    let tile = |id: &'static str, lead: AnyElement, title: String, sub: String, end: &'static str, live: bool| {
        div()
            .id(id)
            .flex_1()
            .min_w_0()
            .h(px(50.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(R_M))
            .when(live, |d| d.cursor_pointer().hover(|d| d.bg(c(RAISED_2))))
            .when(!live, |d| d.opacity(0.83))
            .child(lead)
            // (Its words in full under the mouse, over the words alone: a narrow page cuts them.)
            .child(div().flex_1().min_w_0().flex().child({
                let hint = SharedString::from(sub.clone());
                div()
                    .id(SharedString::from(format!("{id}-words")))
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .tooltip(move |_, cx| cx.new(|_| Tip(hint.clone())).into())
                    .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(title))
                    .when(id != "gm-copy-link", |d| d.child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(sub)))
            }))
            .when(live, |d| d.child(icon(end, 16., c(MUTED))))
    };
    let mark = |name: &'static str| div().size(px(32.)).flex_none().rounded(px(R_S)).bg(ca(FACE, 0.09)).flex().items_center().justify_center().child(icon(name, 16., c(FACE))).into_any_element();

    // Friends in it now: their faces (three at most), how many; their list, each with Join.
    let here = friends_here(root, place, universe);
    let n = here.len();
    let faces: Vec<AnyElement> = here
        .iter()
        .take(3)
        .enumerate()
        .map(|(i, f)| div().size(px(30.)).flex_none().rounded_full().p(px(2.)).bg(block_ground()).when(i > 0, |d| d.ml(px(-10.))).child(friend_face(f, 26., cx)).into_any_element())
        .collect();
    let lead = if faces.is_empty() { mark("users") } else { div().flex_none().flex().items_center().children(faces).into_any_element() };
    let friends = tile(
        "gm-join-friends",
        lead,
        root.tr("gp.joinFriends"),
        if n > 0 { root.i18n.tv("gp.friendsHere", &[("n", &n.to_string())]) } else { root.tr(if root.accounts().is_empty() { "gp.noAccounts" } else { "gp.noFriends" }) },
        "chevronRight",
        n > 0,
    )
    .when(n > 0, |d| d.on_click(cx.listener(move |r, _, window, cx| open_friends_here(r, place, universe, window, cx))));

    // The server yours were in last here: when, and who; pressed, Play's picker opens for that server.
    let last = root.games.recent_servers.get(&place).and_then(|l| l.first()).cloned();
    let (sub, live) = match &last {
        Some(v) => {
            let here = v.get("now").and_then(Value::as_bool).unwrap_or(false);
            let at = v.get("at").and_then(Value::as_i64).unwrap_or(0) / 1000;
            let when = if here { root.tr("srv.inNow") } else { crate::time::ago_far(crate::time::now_secs() - at, &root.i18n) };
            let who: Vec<String> = v.get("accounts").and_then(Value::as_array).into_iter().flatten().map(|w| s(w, "name").to_string()).collect();
            let who = match who.len() {
                0 => String::new(),
                1 => who[0].clone(),
                k => format!("{} +{}", who[0], k - 1),
            };
            (if who.is_empty() { when } else { format!("{when}, {who}") }, !s(v, "job").is_empty())
        }
        None => (root.tr("gp.noRecent"), false),
    };
    let server = tile("gm-last-server", mark("history"), root.tr("gp.lastServer"), sub, "chevronRight", live).when_some(last.filter(|_| live), |d, v| {
        let job = s(&v, "job").to_string();
        let at_place = v.get("place").and_then(Value::as_i64).filter(|p| *p > 0 && *p != place);
        d.on_click(cx.listener(move |r, _, _, cx| {
            pick_for_server(r, job.clone());
            r.games.pick_place = at_place;
            cx.notify();
        }))
    });

    // The game's link on Roblox, copied.
    let link = format!("https://www.roblox.com/games/{place}");
    let copy = tile("gm-copy-link", mark("link"), root.tr("gp.copyLink"), format!("roblox.com/games/{place}"), "copy", true).on_click(cx.listener(move |r, _, _, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
        r.toast = Some((r.tr("gp.linkCopied"), "ok".into()));
        cx.notify();
    }));
    let divider = || div().flex_none().w(px(1.)).h(px(26.)).bg(c(LINE));
    div().border_t_1().border_color(c(LINE)).px(px(6.)).py(px(4.)).flex().items_center().gap(px(5.))
        .child(friends).child(divider()).child(server).child(divider()).child(copy.max_w(px(235.)))
}

/// The keys at the right of the tabs: privacy for this game, closing yours in it, following its news, taking it off
/// the list, and its page on Roblox.
pub(super) fn page_keys(root: &Root, game: Option<&Game>, open: &Open, name: &str, place: i64, cx: &mut Context<Root>) -> Div {
    let mut keys = div().flex().flex_none().items_center().gap(px(8.));
    if place > 0 {
        let first = first_player(root);
        keys = keys.child(crate::pages::game_privacy::button(root, place, first, cx));
    }
    // Your windows in it, closed from here (asked first for two or more, as a lane's Close is).
    let in_now = mine_in_now(root, place);
    if !in_now.is_empty() {
        let n = in_now.len();
        let ids = in_now.clone();
        let game_name = name.to_string();
        keys = keys.child(act_key("gm-stop", "power", Some(n.to_string()), false, root.tr("card.close").into()).on_click(cx.listener(move |r, _, window, cx| {
            let ids = ids.clone();
            let go = move |r: &mut Root, _: &mut Context<Root>| r.send(Cmd::CloseAccounts { force: false, ids: ids.iter().map(|x| x.to_string()).collect() });
            if n < 2 {
                return go(r, cx);
            }
            let title = format!("{} {game_name}?", r.tr("card.close"));
            let text = r.i18n.tv("t.closeAllN", &[("n", &n.to_string())]);
            r.confirm(title, text, r.tr("card.close"), true, Some("closeAll"), window, cx, go);
        })));
    }
    let news = game.and_then(|g| g.news.clone());
    if place > 0 && news.is_some() {
        let follow_on = news.as_ref().is_some_and(|n| n.followed);
        let game_id = open.id.clone();
        let ink = c(if follow_on { FACE } else { TEXT_2 });
        let words = root.tr(if follow_on { "news.following" } else { "news.follow" });
        keys = keys.child(act_key_with("gm-follow", crate::icon_play::icon("follow", Move::Bell, 17., ink, ink), None, follow_on, words.into()).on_click(cx.listener(move |r, _, _, _| {
            if !follow_on {
                crate::icon_play::again("follow");
            }
            r.send(Cmd::FeedFollow { game: game_id.clone().to_string(), on: !follow_on })
        })));
    }
    // One added here (no news to follow): Remove, which drops it from the list (GamesView.tsx's Hero).
    if news.is_none() && let Some(g) = game.filter(|g| g.added) {
        let id = g.id.clone();
        keys = keys.child(act_key("gm-remove", "x", None, false, root.tr("games.remove").into()).on_click(cx.listener(move |r, _, _, cx| {
            r.send(Cmd::WikiPick { id: id.to_string(), site: "".into(), img: None, name: String::new(), place: 0, added: false });
            r.games.open = None;
            cx.notify();
        })));
    }
    if place > 0 {
        keys = keys.child(act_key("gm-roblox", "external", None, false, root.tr("gp.roblox").into()).on_click(cx.listener(move |r, _, _, _| {
            r.send(Cmd::OpenGamePage { place_id: place as i64 })
        })));
    }
    keys
}

/// The friends of the account looked through (the Friends tab's list, read again each minute) who are in this game now.
/// Roblox's presence names the experience, so a friend in another of its places (another sea, a lobby) counts too.
pub(super) fn friends_here(root: &Root, place: i64, universe: i64) -> Vec<&roblox::Friend> {
    let Some(Ok(list)) = &root.friends.list else { return Vec::new() };
    let mut here: Vec<&roblox::Friend> = list
        .iter()
        .filter(|f| f.kind == 2 && ((universe > 0 && f.universe == universe) || (place > 0 && f.place == place)))
        .collect();
    // (The longest in it first, as this PC saw them come in; those it hasn't timed after, by name.)
    here.sort_by(|a, b| (a.since == 0, a.since, &a.name).cmp(&(b.since == 0, b.since, &b.name)));
    here
}


/// A friend's round face for the pill and the list: the picture, else the first letter.
pub(super) fn friend_face(f: &roblox::Friend, size: f32, cx: &mut App) -> AnyElement {
    let shown = if f.display.is_empty() { f.name.as_str() } else { f.display.as_str() };
    let pic = (!f.face.is_empty()).then(|| images::pic_pair(&f.face, size, size, cx)).flatten();
    div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .overflow_hidden()
        .bg(c(RAISED_2))
        .flex()
        .items_center()
        .justify_center()
        .child(match pic {
            Some((p, k)) => fade_in(img(p).size_full().rounded_full().object_fit(ObjectFit::Cover), &k),
            None => letter(shown, (size * 0.45).round()).into_any_element(),
        })
        .into_any_element()
}

/// The friends in this game now, listed as Roblox's "Friends played this experience" window lists them (face, name,
/// @name), each with how long this PC has seen them in it and Join when Roblox shows their server. Read again as the
/// list changes; a row opens their profile here.
pub(super) fn open_friends_here(r: &mut Root, place: i64, universe: i64, window: &mut Window, cx: &mut Context<Root>) {
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::component::dialog::DialogEntrance;
    if window.has_active_dialog(cx) {
        return;
    }
    let close: SharedString = r.tr("common.close").into();
    let this = cx.weak_entity();
    window.open_dialog(cx, move |dialog, _, cx| {
        // (What the app knows now, each time the window draws: a friend who left goes from it.)
        let (people, join_as, title, join_word) = match this.upgrade() {
            Some(e) => {
                let r = e.read(cx);
                // (Opened before the game's details came, the experience is read from them once they have.)
                let universe = if universe > 0 { universe } else { r.games.details.get(&place).map(|d| d.universe).unwrap_or(0) };
                let people: Vec<roblox::Friend> = friends_here(r, place, universe).into_iter().cloned().collect();
                let join_as = crate::pages::friends::looking_ref(r).1.map(|a| a.id.as_str().to_string()).filter(|id| !id.is_empty());
                let title = r.i18n.tv("gp.friendsHereTitle", &[("n", &people.len().to_string())]);
                (people, join_as, title, SharedString::from(r.tr("fr.join")))
            }
            None => (Vec::new(), None, String::new(), SharedString::default()),
        };
        let now = crate::time::now_secs();
        let rows = people
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let shown = if f.display.is_empty() { f.name.clone() } else { f.display.clone() };
                let span = (f.since > 0).then(|| crate::time::span(now - f.since));
                let who = f.id;
                let join = join_as.clone().filter(|_| f.place > 0 && !f.job.is_empty()).map(|acc| {
                    let (go, job, name, at) = (this.clone(), f.job.clone(), f.name.clone(), f.place);
                    Button::new(("gm-fh-join", i), join_word.clone()).small().on_click(move |_, w, cx| {
                        w.close_dialog(cx);
                        let args = Cmd::JoinServer { ids: vec![acc.to_string()], place_id: at, job_id: job.to_string(), force: false, follow: None, follow_user_id: who, follow_name: name.to_string() };
                        let _ = go.update(cx, |r, cx| r.launch(args, false, cx));
                    })
                });
                let open = this.clone();
                div()
                    .id(("gm-fh", i))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(8.))
                    .py(px(8.))
                    .rounded(px(R_M))
                    .cursor_pointer()
                    .hover(|d| d.bg(ca(WHITE, 0.05)))
                    .child(friend_face(f, 40., cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(shown))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .text_size(px(T_S))
                                    .text_color(c(MUTED))
                                    .child(div().min_w_0().truncate().child(format!("@{}", f.name)))
                                    .when_some(span, |d, t| d.child(sep()).child(div().flex_none().font_features(tnum()).child(t))),
                            ),
                    )
                    .children(join)
                    .on_click(move |_, w, cx| {
                        w.close_dialog(cx);
                        let _ = open.update(cx, |r, cx| crate::pages::profile::open_person(r, who, cx));
                    })
            })
            .collect::<Vec<_>>();
        let list = div().id("gm-fh-list").flex().flex_col().gap(px(2.)).max_h(px(440.)).overflow_y_scroll().children(rows);
        framed(dialog, title, close.clone(), |_, w, cx| w.close_dialog(cx))
            .w(px(DIALOG_AUTH_W))
            .centered()
            .entrance(DialogEntrance::FadeSlide)
            .child(dialog_body(list))
    });
}

/// A shot's list of friends in the game, open (BLOXKEEP_SHOT_FRIENDS_HERE).
#[cfg(feature = "shot")]
pub fn shot_friends_here(r: &mut Root, place: i64, window: &mut Window, cx: &mut Context<Root>) {
    open_friends_here(r, place, 0, window, cx);
}

/// 48.2 billion, 8.7 million, 412,873 (in the app's words for billion and million).
pub(super) fn big(root: &Root, n: f64) -> String {
    let one = |x: f64| {
        let t = format!("{:.1}", x);
        crate::lang::cur().decimal(t.trim_end_matches(".0"))
    };
    if n >= 1e9 {
        format!("{} {}", one(n / 1e9), root.tr("gp.billion"))
    } else if n >= 1e6 {
        format!("{} {}", one(n / 1e6), root.tr("gp.million"))
    } else {
        thousands(n.round() as i64)
    }
}

pub(super) fn ago_iso(root: &Root, iso: &str) -> Option<String> {
    crate::time::iso_secs(iso).map(|t| crate::time::ago(crate::time::now_secs() - t, &root.i18n))
}

/// The game's figures as four blocks abreast (two by two when narrow): its visits, who plays it now and the year it
/// came out, each its mark over its value over its word; then the likes against the dislikes on a bar, each pressed
/// for the account (lit when it has, as Roblox's page lights them).
pub(super) fn stat_tiles(root: &Root, details: Option<&GameDetails>, place: i64, width: f32, cx: &mut Context<Root>) -> Option<Div> {
    let d = details?;
    let compact = width < 950.;
    let count = |n: i64| Some(n).filter(|v| *v >= 0);
    let word = |t: String| div().max_w_full().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(t);
    let mut tiles: Vec<AnyElement> = Vec::new();
    let mut figure = |mark: &'static str, value: String, label: String| {
        let glyph = div().flex_none().size(px(if compact { 28. } else { 36. })).rounded(px(R_S))
            .flex().items_center().justify_center().bg(ca(FACE, 0.10)).child(icon(mark, 17., c(FACE)));
        let number = div().max_w_full().truncate().text_size(px(if compact { T_GROUP } else { T_FIG }))
            .line_height(px(26.)).font_weight(FontWeight::BOLD).font_features(tnum()).child(value);
        tiles.push(div().flex_1().min_w_0().flex().items_center().justify_center().gap(px(if compact { 7. } else { 12. }))
            .child(glyph).child(div().min_w_0().flex().flex_col().gap(px(2.)).child(number).child(word(label)))
            .into_any_element());
    };
    if let Some(n) = count(d.visits) {
        figure("globe", big(root, n as f64), root.tr("gp.visits"));
    }
    if let Some(n) = count(d.playing) {
        figure("users", big(root, n as f64), root.tr("gp.playing"));
    }
    if let Some(year) = d.created.map(|t| t.to_iso()).and_then(|t| t.get(0..4).map(str::to_string)).filter(|y| y.parse::<i32>().is_ok_and(|y| y > 2000)) {
        figure("calendar", year, root.tr("gp.created"));
    }

    let universe = d.universe;
    let mine = root.games.mine.get(&universe).copied().unwrap_or_default();
    let no_vote = mine.no_vote;
    let (up, down) = (count(d.up_votes), count(d.down_votes));
    let liked = d.liked();
    if up.is_some() || down.is_some() || liked.is_some() {
        // Like and Dislike are the account's own, pressed here; greyed until it has played (Roblox's own rule).
        let press = |id: &'static str, m: Move, n: Option<i64>, vote: bool, tone: u32, cx: &mut Context<Root>| {
            let on = mine.vote == Some(vote);
            let thumb = || crate::icon_play::icon(format!("vote-{vote}-{universe}"), m, 17., c(tone), c(tone));
            let tip: SharedString = if no_vote {
                root.tr(mine.no_vote_words())
            } else {
                root.tr(match (vote, on) {
                    (true, true) => "gp.unlike",
                    (true, false) => "gp.like",
                    (false, true) => "gp.undislike",
                    (false, false) => "gp.dislike",
                })
            }
            .into();
            div()
                .id(id)
                .h(px(H_M))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(5.))
                .rounded(px(R_S))
                .when(on, |d| d.bg(ca(tone, 0.14)))
                .when(no_vote, |d| d.opacity(0.5))
                .when(!no_vote, |d| d.cursor_pointer().hover(|d| d.bg(ca(WHITE, 0.07))))
                .text_size(px(if compact { T_S } else { T_M }))
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(tnum())
                .when(vote, |d| d.child(thumb()))
                .children(n.map(|n| short_count(n)))
                .when(!vote, |d| d.child(thumb()))
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                .on_click(cx.listener(move |r, _, _, cx| set_mine(r, place, universe, Some(vote), cx)))
        };
        let like = press("gp-like", Move::Like, up, true, OK, cx);
        let dislike = press("gp-dislike", Move::Dislike, down, false, BAD, cx);
        let pct = liked.unwrap_or(0.).clamp(0., 100.) as f32 / 100.;
        let label = match liked {
            Some(p) => root.i18n.tv("gp.likedPct", &[("n", &format!("{p:.0}"))]),
            None => root.tr("gp.likes"),
        };
        // Give the vote count row and the bar one coordinate system. A percentage-sized
        // child inside an auto-sized, clipped row can cause its first half to be clipped.
        let tile_w = (width * 0.30).clamp(248., 380.).floor();
        let content_w = tile_w - 20.;
        // (The share alone where its words have no room between the two counts.)
        let label = match liked {
            Some(p) if crate::kit::text_w(cx, &label, T_S, false) > content_w - 150. => format!("{p:.0}%"),
            _ => label,
        };
        let votes = div().w(px(content_w)).flex().items_center()
            .child(div().flex_1().min_w_0().flex().justify_start().child(like))
            .child(div().max_w(px(content_w - 148.)).min_w_0().child(word(label)))
            .child(div().flex_1().min_w_0().flex().justify_end().child(dislike));
        let track = content_w - 16.;
        let gap = if pct > 0. && pct < 1. { 2. } else { 0. };
        let up_w = ((track - gap) * pct).round();
        let down_w = track - gap - up_w;
        let bar = div().w(px(content_w)).px(px(8.)).flex().items_center().gap(px(gap))
            .when(up_w > 0., |d| d.child(div().flex_none().w(px(up_w)).h(px(5.)).rounded_full().bg(c(OK))))
            .when(down_w > 0., |d| d.child(div().flex_none().w(px(down_w)).h(px(5.)).rounded_full().bg(c(BAD))));
        tiles.push(div().w(px(tile_w)).flex_none().px(px(10.))
            .flex().flex_col().justify_center().gap(px(4.)).child(votes).when(liked.is_some(), |d| d.child(bar))
            .into_any_element());
    }
    if tiles.is_empty() { return None; }
    let mut strip = surface().flex().items_center().py(px(13.)).px(px(6.));
    for (i, item) in tiles.into_iter().enumerate() {
        if i > 0 {
            strip = strip.child(div().w(px(1.)).h(px(32.)).flex_none().bg(c(LINE)));
        }
        strip = strip.child(item);
    }
    Some(strip)
}

/// The height of Play and the keys beside it.
pub(super) const ACT_H: f32 = H_XL;

/// A key of the row beside Play (Roblox's page has its acts so): an icon in a hairline square, with a number when it
/// has one, its words in a tip; in the face colour when on.
pub(super) fn act_key(id: &'static str, mark: &'static str, count: Option<String>, lit: bool, tip: SharedString) -> Stateful<Div> {
    act_key_with(id, icon(mark, 17., c(if lit { FACE } else { TEXT_2 })), count, lit, tip)
}

/// The same with an icon made elsewhere (one that moves: icon_play.rs).
fn act_key_with(id: &'static str, mark: impl IntoElement, count: Option<String>, lit: bool, tip: SharedString) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(ACT_H))
        .min_w(px(ACT_H))
        .px(px(if count.is_some() { 13. } else { 0. }))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .rounded(px(R_M))
        .border_1()
        .border_color(if lit { ca(FACE, 0.45) } else { c(LINE) })
        .text_size(px(T_M))
        .font_weight(FontWeight::SEMIBOLD)
        .font_features(tnum())
        .text_color(c(TEXT))
        .cursor_pointer()
        .hover(|d| d.bg(c(RAISED_2)))
        .child(mark)
        .children(count)
        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
}

/// A server's link or Job ID pasted, then Join: a friend's private server, a server someone shared. At the head of the
/// Servers tab (beside the game's name it took a row of its own).
pub(super) fn link_row(root: &Root, place: i64, cx: &mut Context<Root>) -> Option<Stateful<Div>> {
    let e = (place > 0).then(|| root.games.link_box.clone()).flatten()?;
    Some({
        let tip: SharedString = root.tr("gp.linkTip").into();
        div()
            .id("gm-link")
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(8.))
            .child(div().id("gm-link-box").w(px(260.)).min_w_0().child(field(&e, Some("link"))).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
            .child(Button::new("gm-link-join", root.tr("gp.linkJoin")).icon("logIn").on_click(cx.listener(|r, _, _, cx| {
                join_link(r, cx);
                cx.notify();
            })))
    })
}

/// 2019-01-16T03:29:19Z as a day: 16/01/2019, or Jan 16, 2019.
pub(super) fn day_of(root: &Root, iso: &str) -> Option<String> {
    let (y, m, d) = (iso.get(0..4)?, iso.get(5..7)?.parse::<usize>().ok()?, iso.get(8..10)?);
    if !(1..=12).contains(&m) || y.starts_with("000") {
        return None;
    }
    let (y, d) = (y.parse::<i64>().ok()?, d.parse::<i64>().ok()?);
    let _ = root;
    let l = crate::lang::cur();
    Some(if l.code == "vi" { format!("{d}/{m:02}/{y}") } else { l.date_short(d, m as i64, Some(y)) })
}

/// The game's details, each its word over its value, two to a row (as Roblox's About lists them): who makes it, its genre, when it came
/// out, players a server and its Place ID. Only what Roblox said.
pub(super) fn info(root: &Root, d: &GameDetails, place: i64) -> Div {
    let mut rows: Vec<(String, String)> = Vec::new();
    // (Roblox says "All" for a game it has no genre for: not a genre, not shown.)
    for (key, value) in [("gp.creator", d.creator.clone()), ("gp.genre", d.genre.clone().unwrap_or_default())] {
        if !value.is_empty() && !(key == "gp.genre" && value == "All") {
            rows.push((root.tr(key), value));
        }
    }
    if let Some(day) = d.created.and_then(|t| day_of(root, &t.to_iso())) {
        rows.push((root.tr("gp.created"), day));
    }
    if d.max_players > 0 {
        rows.push((root.tr("gp.maxPlayers"), d.max_players.to_string()));
    }
    if place > 0 {
        rows.push((root.tr("gp.placeId"), place.to_string()));
    }
    div().flex().flex_col().gap(px(14.)).child(heading(root.tr("gp.info"), None)).child(div().flex().flex_wrap().gap_y(px(16.)).children(rows.into_iter().map(|(k, v)| {
        div()
            .w(relative(0.5))
            .pr(px(12.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(div().text_size(px(T_S)).text_color(c(MUTED)).truncate().child(k))
            .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).truncate().child(v))
    })))
}

/// More of Roblox's games under the page (the chart the Game page shows, this game left out): one row of them, when
/// that chart is in.
pub(super) fn more_games(root: &Root, place: i64, width: f32, cx: &mut Context<Root>) -> Option<AnyElement> {
    let sort = shown_sort(root)?;
    let list = root.games.rows.get(&sort.id)?.as_ref().ok()?;
    let (cols, w, art_h, tile_h) = board_fit(width);
    let games: Vec<&roblox::Game> = list.iter().filter(|g| g.place != place).take(cols).collect();
    if games.is_empty() {
        return None;
    }
    let key = format!("rx.{}", sort.id);
    let chart = if root.i18n.has(&key) { root.tr(&key) } else { sort.name.clone() };
    Some(
        div()
            .pt(px(10.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(heading(root.tr("gp.trending"), Some(chart)))
            .child(div().mx(px(-TPAD)).flex().gap(px(TGAP)).children(games.into_iter().enumerate().map(|(i, g)| tile(root, 1000 + i, g, false, w, art_h, tile_h, cx))))
            .into_any_element(),
    )
}

/// A game updated in the last day: Roblox may be shutting old servers down.
pub(super) fn fresh(root: &Root, d: &GameDetails) -> Option<(String, String)> {
    let t = crate::time::iso_secs(&d.updated?.to_iso())?;
    let age = crate::time::now_secs() - t;
    if !(0..24 * 3600).contains(&age) {
        return None;
    }
    // The hour as the PC's clock says it: the offset the app's own times carry is UTC, so the PC's is asked of Windows.
    let local = t + crate::time::utc_offset_secs();
    let time = format!("{:02}:{:02}", local.rem_euclid(86400) / 3600, local.rem_euclid(3600) / 60);
    let ago = crate::time::ago(age, &root.i18n);
    let message = root.i18n.tv("gp.fresh", &[("time", &time), ("ago", &ago)]);
    Some((ago, message))
}

/// The game's About, as Google Play's "About this game" lays it out (a user picked it, over a plain paragraph that
/// "only has words"): the description's first line as a lead, the rest three lines high with Show more, a row of when
/// it was updated, its genre and players a server, then chips: each code the description gives (click to copy, a thing
/// Roblox's page doesn't do) and Roblox's genre and subgenre.
pub(super) fn about_block(root: &Root, d: &GameDetails, place: i64, about: &str, cx: &mut Context<Root>) -> Div {
    let open = root.games.about;
    let (lead, rest) = about_lead(about);
    // (Folded at three lines when longer; cut by hand: a clamp counts wrapped lines, not the description's own breaks.)
    // (Blank lines don't count: folded, the three lines are three lines of words.)
    let filled: Vec<&str> = rest.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
    let long = filled.len() > 3 || rest.chars().count() > 300;
    let shown = if long && !open {
        let head: String = filled.iter().take(3).copied().collect::<Vec<_>>().join("\n").chars().take(300).collect();
        format!("{}…", head.trim_end())
    } else {
        rest.clone()
    };
    let mut meta: Vec<(String, String)> = Vec::new();
    if let Some(day) = d.updated.and_then(|t| day_of(root, &t.to_iso())) {
        meta.push((root.tr("gp.updatedOn"), day));
    }
    let genres = d.genres.clone();
    // (With Roblox's genre chips below, the genre isn't said twice.)
    let genre = d.genre.clone().filter(|g| genres.is_empty() && !g.is_empty() && g != "All");
    if let Some(g) = genre {
        meta.push((root.tr("gp.genre"), g));
    }
    // (Players a server is in Details beside it: not said twice.)
    // (A code the Codes block above lists already isn't shown twice.)
    let listed: Vec<String> = root
        .games
        .codes
        .get(&place)
        .and_then(Option::as_ref)
        .map(|v| v.codes.iter().map(|c| c.code.to_lowercase()).collect())
        .unwrap_or_default();
    let codes: Vec<String> = about_codes(about).into_iter().filter(|c| !listed.contains(&c.to_lowercase())).collect();
    let mut chips = div().flex().flex_wrap().gap(px(8.));
    for (i, code) in codes.iter().enumerate() {
        chips = chips.child(code_chip(root, ("gp-code", i), code, true, cx));
    }
    for g in &genres {
        chips = chips.child(div().h(px(H_M)).px(px(14.)).flex().items_center().gap(px(7.)).rounded_full().bg(c(RAISED_2)).text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(icon("gamepad", 15., c(TEXT_2))).child(g.clone()));
    }
    let any_chip = !codes.is_empty() || !genres.is_empty();
    div()
        .flex()
        .flex_col()
        .child(heading(root.tr("gp.aboutTitle"), None))
        .when_some(lead, |dv, lead| dv.child(div().mt(px(14.)).max_w(px(780.)).text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(lead)))
        .when(!shown.is_empty(), |dv| dv.child(div().mt(px(6.)).max_w(px(780.)).text_size(px(T_M)).line_height(px(22.)).text_color(c(TEXT_2)).child(shown)))
        .when(long, |dv| {
            dv.child(
                // Show more as words in the accent, level with the text (Google Play's and the App Store's "more").
                div().mt(px(6.)).flex().child(
                    div()
                        .id("gp-about")
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .text_size(px(T_M))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(FACE))
                        .hover(|d| d.opacity(0.8))
                        .child(root.tr(if open { "gp.less" } else { "gp.more" }))
                        .child(icon(if open { "chevronUp" } else { "chevronDown" }, 14., c(FACE)))
                        .on_click(cx.listener(|r, _, _, cx| {
                            r.games.about = !r.games.about;
                            cx.notify();
                        })),
                ),
            )
        })
        .when(!meta.is_empty(), |dv| {
            let mut row = div().mt(px(18.)).flex().flex_wrap().gap_x(px(34.)).gap_y(px(10.));
            for (k, v) in meta {
                row = row.child(div().flex().flex_col().gap(px(3.)).child(div().text_size(px(T_S)).text_color(c(MUTED)).child(k)).child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(v)));
            }
            dv.child(row)
        })
        .when(any_chip, |dv| dv.child(chips.mt(px(14.))))
}

/// The description's lead: its first line when that is short and more follows (as Google Play shows a store text's
/// first line apart), else its first sentence when short; and the rest.
pub(super) fn about_lead(about: &str) -> (Option<String>, String) {
    let about = about.trim();
    let (first, after) = about.split_once('\n').map_or((about, ""), |(a, b)| (a.trim(), b.trim()));
    if !after.is_empty() && !first.is_empty() && first.chars().count() <= 140 {
        return (Some(first.to_string()), after.to_string());
    }
    // (A sentence ends at ". ", "! " or "? ".)
    let mut end = None;
    for (i, ch) in first.char_indices() {
        if matches!(ch, '.' | '!' | '?') && first[i + ch.len_utf8()..].starts_with(' ') {
            end = Some(i + ch.len_utf8());
            break;
        }
    }
    match end {
        Some(i) if first[..i].chars().count() <= 140 => {
            let rest = format!("{}{}{}", first[i..].trim(), if after.is_empty() { "" } else { "\n" }, after);
            (Some(first[..i].to_string()), rest.trim().to_string())
        }
        _ => (None, about.to_string()),
    }
}

/// The codes a game's description gives ("Use this code: FirstCodeEver", "CODES: GEMS100, LUCKY"): the word or words
/// after "code"/"codes", when they look like a code (a colon before them, or a digit or capital in them), at most six.
pub(super) fn about_codes(about: &str) -> Vec<String> {
    const NOT: [&str; 22] = ["to", "for", "in", "and", "the", "is", "are", "of", "on", "at", "with", "from", "a", "an", "or", "will", "can", "you", "your", "here", "below", "redeem"];
    let mut out: Vec<String> = Vec::new();
    let lower = about.to_lowercase();
    let bytes = about.as_bytes();
    let mut at = 0;
    while let Some(i) = lower[at..].find("code") {
        let start = at + i;
        at = start + 4;
        // A word of its own ("code" or "codes"), not "barcode" or "coded".
        if start > 0 && (bytes[start - 1] as char).is_ascii_alphanumeric() {
            continue;
        }
        let mut j = at;
        let many = lower[j..].starts_with('s');
        if many {
            j += 1;
        }
        if lower[j..].chars().next().is_some_and(|ch| ch.is_alphanumeric()) {
            continue;
        }
        let tail = &about[j..];
        let skipped = tail.trim_start_matches([' ', '\t']);
        let colon = skipped.starts_with([':', '-', '–', '=']);
        let mut rest = skipped.trim_start_matches([':', '-', '–', '=', ' ', '\t', '"', '\'', '“']);
        loop {
            let word: String = rest.chars().take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_').collect();
            let n = word.chars().count();
            let looks = (3..=30).contains(&n)
                && !NOT.contains(&word.to_lowercase().as_str())
                && (colon || word.chars().skip(1).any(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit()));
            if !looks {
                break;
            }
            if !out.contains(&word) {
                out.push(word.clone());
            }
            if !many || out.len() >= 6 {
                break;
            }
            rest = rest[word.len()..].trim_start_matches(['"', '\'', '”']);
            let next = rest.trim_start_matches([',', ';', '/', '|', ' ']).trim_start();
            if next.len() == rest.len() {
                break;
            }
            rest = next;
        }
        if out.len() >= 6 {
            break;
        }
    }
    out
}

/// A part's head on the game page: its name, large, and its note in quiet words after it (under it when long). No
/// icon square and no pill: every block had the same square, name and pill.
pub(super) fn heading(title: String, sub: Option<String>) -> Div {
    // A long note goes under the title, wrapping in its column ("When it is quiet" in its narrow column ran off the
    // edge on one line).
    let under = sub.as_ref().is_some_and(|s| s.chars().count() > 36);
    div()
        .flex()
        .map(|d| if under { d.flex_col().gap(px(3.)) } else { d.items_baseline().gap(px(12.)) })
        .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).line_height(px(20.)).text_color(c(TEXT)).child(title))
        .when_some(sub, |d, s| d.child(div().min_w_0().text_size(px(T_S)).text_color(c(MUTED)).child(s)))
}

/// The social links Roblox returned for the viewer of this experience.
pub(super) fn social_media(root: &Root, universe: i64) -> Option<Div> {
    let viewer = social_viewer(root)?;
    let social = root.games.social.as_ref().filter(|social| {
        social.viewer == viewer && social.universe == universe && !social.links.is_empty()
    })?;
    let buttons = social.links.iter().enumerate().map(|(i, link)| {
        let (label, mark) = match link.kind.as_deref().unwrap_or_default() {
            "Twitter" | "X" => ("X", "x"),
            "YouTube" | "Youtube" => ("YouTube", "play"),
            "Discord" => ("Discord", "discord"),
            "Facebook" => ("Facebook", "external"),
            "Twitch" => ("Twitch", "external"),
            _ => (link.title.as_deref().unwrap_or_default(), "external"),
        };
        let url = link.url.clone();
        Button::new(("gp-social", i), if label.is_empty() { root.tr("gp.openRobloxLink") } else { label.to_string() })
            .icon(mark).small().tip(link.title.as_deref().unwrap_or_default().to_string())
            .on_click(move |_, _, cx| cx.open_url(&url))
    });
    Some(div().flex().flex_col().gap(px(12.))
        .child(heading(root.tr("gp.socialMedia"), None))
        .child(div().flex().flex_wrap().gap(px(8.)).children(buttons)))
}

/// How many accounts "Your accounts here" shows before its Show all (the most played first).
pub(super) const YOURS_FIRST: usize = 8;

/// Your accounts in it over 7 days, the hours it is quiet, and what it is.
pub(super) fn overview(root: &Root, details: Option<&GameDetails>, place: i64, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let accounts = root.games.stays.get(&place);
    if accounts.is_none() && details.is_none() {
        if place <= 0 {
            return nothing("gamepad", root.tr("gp.noneYet"), None);
        }
        // (Its figures and two blocks on their way, in the places they will have.)
        let half = ((width - GAP - 2.) / 2.).floor();
        return div().flex().flex_col().gap(px(GAP + 2.)).child(waiting_rows(1, width, 76., 0.)).child(waiting_rows(2, half, 220., GAP + 2.));
    }
    let accounts = accounts.map(Vec::as_slice).unwrap_or_default();
    let none = GameDetails::default();
    let d = details.unwrap_or(&none);
    // Each account a row of the block, lines between: its face, its name with how it is now under it, and at the right
    // its time in the game this week with its kicks and drops under it (the block stands in a narrow column beside
    // About).
    let mut table = div().flex().flex_col();
    let yours_open = root.games.yours_all == Some(place);
    for (i, a) in accounts.iter().take(if yours_open { usize::MAX } else { YOURS_FIRST }).enumerate() {
        let minutes = int(a, "minutes");
        let played = if minutes >= 60 {
            root.i18n.tv("gp.hours", &[("n", &((minutes as f64 / 60.).round() as i64).to_string())])
        } else {
            root.i18n.tv("gp.minutes", &[("n", &minutes.to_string())])
        };
        let (kicks, drops) = (int(a, "kicks"), int(a, "drops"));
        let mut under: Vec<String> = Vec::new();
        if kicks > 0 {
            under.push(format!("{} {kicks}", root.tr("gp.kicks")));
        }
        if drops > 0 {
            under.push(format!("{} {drops}", root.tr("gp.drops")));
        }
        let under = if under.is_empty() { root.tr("gp.week") } else { under.join(", ") };
        let why: SharedString = s(a, "kickWhy").to_string().into();
        let now = match s(a, "now") {
            "ingame" => div().flex().child(tint_pill(root.tr("gp.inGame"), OK)),
            "banned" => div().flex().child(tint_pill(root.tr("gp.banned"), BAD)),
            _ => div().text_size(px(T_S)).text_color(c(MUTED)).truncate().child(
                a.get("lastMs")
                    .and_then(Value::as_i64)
                    .map(|ms| crate::time::ago(crate::time::now_secs() - ms / 1000, &root.i18n))
                    .or_else(|| a.get("lastPlayed").and_then(Value::as_str).and_then(|t| ago_iso(root, t)))
                    .map(|t| root.i18n.tv("gp.mineLast", &[("t", &t)]))
                    .unwrap_or_else(|| "–".into()),
            ),
        };
        // (Its face, when the account is still in the app.)
        let face = root.accounts().iter().find(|x| x.id.as_str() == s(a, "id")).map(|x| crate::pages::accounts::avatar(x, 38., RAISED, cx));
        table = table.child(
            div()
                .id(("gp-yours-row", i))
                .h(px(62.))
                .flex()
                .items_center()
                .gap(px(12.))
                .when(i > 0, |d| d.border_t_1().border_color(ca(WHITE, 0.06)))
                .text_size(px(T_M))
                .children(face)
                .child(div().flex_1().min_w_0().flex().flex_col().gap(px(4.)).child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(s(a, "name").to_string())).child(now))
                .child(
                    div()
                        .flex_none()
                        .max_w(px(150.))
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(1.))
                        .child(div().text_size(px(T_H)).font_weight(FontWeight::BOLD).font_features(tnum()).child(played))
                        .child(div().max_w_full().truncate().text_size(px(T_XS)).text_color(c(MUTED)).font_features(tnum()).child(under)),
                )
                .when(!why.is_empty(), |d| d.tooltip(move |_, cx| cx.new(|_| Tip(why.clone())).into())),
        );
    }

    let hours: Option<Vec<Option<f64>>> = d
        .hours
        .as_ref()
        .map(|l| l.iter().map(|h| h.map(|h| h as f64)).collect::<Vec<_>>())
        .filter(|l| l.len() == 24 && l.iter().filter(|h| h.is_some()).count() >= 12);
    let about = d.description.as_deref().unwrap_or_default().trim().to_string();
    let words = (!about.is_empty()).then(|| about_block(root, d, place, &about, cx));

    // Its head: its name, and at the right how many of them are in it now (Show all, past the first few).
    let in_game = accounts.iter().filter(|a| s(a, "now") == "ingame").count();
    let yours_head = div().flex().items_center().justify_between().gap(px(12.)).child(heading(root.tr("gp.yours"), None)).map(|d| {
        if accounts.len() > YOURS_FIRST {
            d.child(
                Button::new("gp-yours-all", if yours_open { root.tr("gp.less") } else { format!("{} ({})", root.tr("games.keepAll"), accounts.len()) })
                    .icon_end(if yours_open { "chevronUp" } else { "chevronDown" })
                    .quiet()
                    .small()
                    .on_click(cx.listener(move |r, _, _, cx| {
                        r.games.yours_all = if r.games.yours_all == Some(place) { None } else { Some(place) };
                        cx.notify();
                    })),
            )
        } else if in_game > 0 {
            d.child(div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(OK)).child(root.i18n.tv("gp.nInGame", &[("n", &in_game.to_string())])))
        } else {
            d
        }
    });
    let yours = surface().px(px(18.)).pt(px(16.)).pb(px(12.)).flex().flex_col().gap(px(8.)).child(yours_head).child(if accounts.is_empty() {
        div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gp.noneYet"))
    } else {
        table
    });
    let hush_head = heading(root.tr("gp.quiet"), Some(root.tr("gp.quietFrom")));
    let hush = div().flex().flex_col().gap(px(16.)).child(hush_head).child(match hours {
        Some(h) => quiet(root, &h).into_any_element(),
        None => div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gp.quietNotYet")).into_any_element(),
    });
    // Wide: what it is (About), its events and links in the main column; your accounts in it and its details in a
    // column beside. (Its pictures are at the page's top.)
    let beside = width >= 980.;
    let side = (width * 0.32).clamp(335., 400.);
    let main_w = if beside { width - side - GAP - 2. } else { width };
    let about = words.map(|w| surface().p(px(18.)).child(w));
    let events = events_block(root, place, main_w, cx);
    // The quiet hours go where there is room: under About when the game has no events (beside a short About they made
    // the column beside run on far past it, a bare hole of the theme's picture left between), else under its details.
    let hush_main = beside && events.is_none();
    let side_panel = surface().p(px(18.)).flex().flex_col().gap(px(30.)).child(info(root, d, place));
    let (side_panel, hush_main) = if hush_main { (side_panel, Some(surface().p(px(18.)).child(hush))) } else { (side_panel.child(hush), None) };
    let main = div()
        .flex()
        .flex_col()
        .gap(px(GAP + 2.))
        .children(radar_strip(root, place, &d.name))
        .children(about)
        .children(hush_main)
        .children(events.map(|e| crate::kit::arrive("gp-events", e)))
        .children(social_media(root, d.universe).map(|e| surface().p(px(18.)).child(e)));
    let column = div().flex().flex_col().gap(px(GAP + 2.)).child(yours).child(side_panel);
    div()
        .flex()
        .flex_col()
        .gap(px(GAP + 2.))
        .child(if details.is_none() {
            column.child(waiting_rows(1, width, 220., 0.))
        } else if beside {
            div()
                .flex()
                .items_start()
                .gap(px(GAP + 2.))
                .child(main.w(px(main_w)).flex_none())
                .child(column.w(px(side)).flex_none())
        } else {
            div().flex().flex_col().gap(px(GAP + 2.)).child(main).child(column)
        })
        .children(more_games(root, place, width, cx).map(|e| crate::kit::arrive("gp-more", e)))
}

/// The three hours in a row with the fewest players (past midnight too): from, to.
pub(super) fn quietest(h: &[Option<f64>]) -> Option<(usize, usize)> {
    let mut best = f64::INFINITY;
    let mut at = None;
    for i in 0..24 {
        let span: Option<Vec<f64>> = (0..3).map(|k| h[(i + k) % 24]).collect();
        if let Some(span) = span {
            let sum: f64 = span.iter().sum();
            if sum < best {
                best = sum;
                at = Some(i);
            }
        }
    }
    at.map(|i| (i, (i + 3) % 24))
}

/// Players by hour of the day as Bloxkeep saw them: a bar an hour, the quiet three hours in green.
pub(super) fn quiet(root: &Root, h: &[Option<f64>]) -> impl IntoElement {
    let peak = h.iter().flatten().copied().fold(0., f64::max).max(1.);
    let span = quietest(h);
    let in_span = |i: usize| span.is_some_and(|(from, _)| (0..3).any(|k| (from + k) % 24 == i));
    let bars: Vec<AnyElement> = h
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let part = v.map(|v| (v / peak) as f32).unwrap_or(0.);
            div()
                .flex_1()
                .h_full()
                .flex()
                .flex_col()
                .justify_end()
                .child(grow_in("quiet-bar", i, part.max(0.04), div().rounded_full().bg(if v.is_none() { ca(WHITE, 0.05) } else if in_span(i) { c(OK) } else { ca(TEXT, 0.16 + 0.5 * part) })))
                .into_any_element()
        })
        .collect();
    let axis = div()
        .flex()
        .justify_between()
        .text_size(px(T_S))
        .text_color(c(MUTED))
        .font_features(tnum())
        .children(["0h", "6h", "12h", "18h", "23h"].map(|t| div().child(t)));
    // The quietest and the busiest hour, each with its count, under its own bar (the web page's marks, review 3b.2).
    let seen: Vec<(usize, f64)> = h.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, v))).collect();
    let low = seen.iter().copied().min_by(|a, b| a.1.total_cmp(&b.1));
    let high = seen.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1));
    let marks = low.zip(high).filter(|(l, h)| l.0 != h.0).map(|(l, hi)| {
        let mark = |(i, v): (usize, f64), key: &str, tone: Hsla| {
            let at = (i as f32 + 0.5) / 24.;
            let words = div()
                .flex()
                .items_center()
                .gap(px(4.))
                .whitespace_nowrap()
                .child(div().font_weight(FontWeight::SEMIBOLD).text_color(tone).child(root.tr(key)))
                .child(thousands(v.round() as i64));
            // (Near an end it keeps inside the chart; elsewhere centred on its bar.)
            let place = div().absolute().top_0().flex();
            if i < 3 {
                place.left(relative(at)).ml(px(-6.)).child(words)
            } else if i > 20 {
                place.right(relative(1. - at)).mr(px(-6.)).child(words)
            } else {
                place.left(relative(at)).ml(px(-80.)).w(px(160.)).justify_center().child(words)
            }
        };
        // (Ten hours apart or more they share one line; closer, each has its own line: under 10 hours apart in a narrow
        // column, "quiet 5,387" at 17h and "busy 8,879" at 22h were drawn over each other.)
        let row = || div().relative().h(px(18.));
        let quiet_mark = mark(l, "gp.quietEnd", c(OK));
        let busy_mark = mark(hi, "gp.busyEnd", c(TEXT));
        let marks = div().flex().flex_col().text_size(px(T_S)).text_color(c(TEXT_2)).font_features(tnum());
        if l.0.abs_diff(hi.0) >= 10 {
            marks.child(row().child(quiet_mark).child(busy_mark))
        } else {
            marks.child(row().child(quiet_mark)).child(row().child(busy_mark))
        }
    });
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(div().h(px(110.)).flex().items_end().gap(px(4.)).children(bars))
        .children(marks)
        .child(axis)
        .when_some(span, |d, (from, to)| {
            d.child(div().mt(px(4.)).text_size(px(T_M)).text_color(c(TEXT_2)).child(root.i18n.tv("gp.quietSpan", &[("from", &from.to_string()), ("to", &to.to_string())])))
        })
}


#[cfg(test)]
mod kept_out_tests {
    use super::{HashSet, Out, kept_out};
    use crate::pages::accounts::can_join_game;
    use crate::shell::AccountDto;

    #[test]
    fn every_account_is_either_ticked_or_says_why_not() {
        let mut signed_out = AccountDto { id: "a".into(), cookie_valid: Some(false), ..Default::default() };
        let opening = AccountDto { id: "b".into(), state: "launching".into(), ..Default::default() };
        let fine = AccountDto { id: "c".into(), ..Default::default() };
        let banned: HashSet<String> = ["c".to_string()].into();
        assert_eq!(kept_out(&signed_out, &banned), Some(Out::SignedOut));
        assert_eq!(kept_out(&opening, &banned), Some(Out::Opening));
        assert_eq!(kept_out(&fine, &banned), Some(Out::BannedByGame));
        assert_eq!(kept_out(&fine, &HashSet::new()), None);
        for a in [&signed_out, &opening, &fine] {
            assert_eq!(can_join_game(a) && !banned.contains(&a.id), kept_out(a, &banned).is_none(), "{}", a.id);
        }
        // (Banned by Roblox: signing in again would not help.)
        signed_out.banned = true;
        assert_eq!(kept_out(&signed_out, &HashSet::new()), Some(Out::Banned));
    }
}
