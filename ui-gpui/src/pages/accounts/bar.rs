// ───────────────────────── the bar at the foot: play, the server box ─────────────────────────
use super::*;
/// Play for the picked accounts that are free (Root::play reads the Job ID box, as every Play does).
pub(super) fn play_picked(r: &mut Root, ids: &[String], cx: &mut Context<Root>) {
    r.play(ids, cx);
}

/// The picked accounts played (Enter in the game box or the Job ID box, as app.js's launch([...S.selected])).
pub fn play_selected(r: &mut Root, cx: &mut Context<Root>) {
    let own: Vec<String> = r.accounts().iter().filter(|a| r.selected.contains(a.id.as_str()) && !foreign(a)).map(id_of).collect();
    r.play(&own, cx);
}

/// The Job ID box, made once (a box needs the window): Enter in it plays the picked accounts (app.js ~620).
pub(super) fn job_entity(r: &Root, window: &mut Window, cx: &mut Context<Root>) -> Entity<gpui_kit::component::input::InputState> {
    if let Some(e) = cx.try_global::<menu::Ui>().and_then(|u| u.job.clone()) {
        return e;
    }
    let hint = r.tr("dock.job");
    let e = cx.new(|cx| gpui_kit::component::input::InputState::new(window, cx).placeholder(hint));
    cx.subscribe(&e, |r: &mut Root, _, ev: &gpui_kit::component::input::InputEvent, cx| {
        if matches!(ev, gpui_kit::component::input::InputEvent::PressEnter { .. }) {
            play_selected(r, cx);
            cx.notify();
        }
    })
    .detach();
    cx.default_global::<menu::Ui>().job = Some(e.clone());
    e
}

/// What the bar's Job ID box holds while it is out (app.js's #job, read by every Play); empty when put away.
pub fn job_text(cx: &App) -> String {
    cx.try_global::<menu::Ui>().filter(|u| u.job_open).and_then(|u| u.job.clone()).map(|e| e.read(cx).value().trim().to_string()).unwrap_or_default()
}

/// The game in the bar's box changed: a Job ID left from another game no longer goes with it (app.js empties #job in
/// pickGame, pickSaved, the recent-game chips, usePrivateServer and putGame).
pub fn clear_job(window: &mut Window, cx: &mut App) {
    let ui = cx.default_global::<menu::Ui>();
    ui.job_stale = false;
    if let Some(e) = ui.job.clone() {
        e.update(cx, |st, cx| st.set_value("", window, cx));
    }
}

/// The Job ID box emptied where no window is at hand: when Root's data next changes (shell.rs `settle` calls
/// settle_job; the callers' Play and game lookup tell Root at once).
pub fn clear_job_soon(cx: &mut App) {
    let ui = cx.default_global::<menu::Ui>();
    ui.job_stale = true;
}

pub fn settle_job(window: &mut Window, cx: &mut App) {
    if cx.try_global::<menu::Ui>().is_some_and(|u| u.job_stale) {
        clear_job(window, cx);
    }
}

/// The game box's game is known (app.js's resolveGame): a Job ID that went with another game is emptied, and this game
/// is the one the box's Job ID now goes with.
pub fn game_known(place: i64, cx: &mut App) {
    let (at, job) = cx.try_global::<menu::Ui>().map(|u| (u.job_place, u.job.clone())).unwrap_or_default();
    let held = job.is_some_and(|e| !e.read(cx).value().trim().is_empty());
    if held && at.is_some_and(|j| j != place) {
        clear_job_soon(cx);
    }
    cx.default_global::<menu::Ui>().job_place = Some(place);
}

/// The Job ID to send with Play: none when the game box now holds another game than the one it went with (a game
/// typed and played without Enter, before its lookup); that box is then emptied.
pub fn job_for(place_input: &str, cx: &mut App) -> String {
    let job = job_text(cx);
    if job.is_empty() {
        return job;
    }
    let at = cx.try_global::<menu::Ui>().and_then(|u| u.job_place);
    match (at, crate::target::parse(place_input, "")) {
        (Some(j), Ok(t)) if t.place > 0 && t.place != j => {
            clear_job_soon(cx);
            String::new()
        }
        _ => job,
    }
}

/// The server to join, by its Job ID (the web page's Server box): a button until it is wanted (a box needs the window
/// to be made), then the box with an x that puts it away (and empties it: any server again).
/// A server picked to play in (app.js's useServer): its game in the game box, its Job ID in the bar's server box; the
/// accounts are then picked and played as usual.
/// A game put in the Play box on Accounts, its Job ID box emptied (app.js's putGame).
pub fn put_game(r: &mut Root, place: i64, window: &mut Window, cx: &mut Context<Root>) {
    r.go(crate::pages::Page::Accounts);
    let url = format!("https://www.roblox.com/games/{place}");
    clear_job(window, cx);
    if r.place.read(cx).value().trim() != url {
        r.place.update(cx, |st, cx| st.set_value(url, window, cx));
        r.resolve_place(cx);
    }
    cx.notify();
}

pub fn use_server(r: &mut Root, place: i64, job: String, window: &mut Window, cx: &mut Context<Root>) {
    cx.default_global::<menu::Ui>().job_place = Some(place);
    let url = format!("https://www.roblox.com/games/{place}");
    if r.place.read(cx).value().trim() != url {
        r.place.update(cx, |st, cx| st.set_value(url, window, cx));
        r.resolve_place(cx);
    }
    let e = job_entity(r, window, cx);
    e.update(cx, |st, cx| st.set_value(job, window, cx));
    cx.default_global::<menu::Ui>().job_open = true;
    cx.notify();
}

pub(super) fn job_box(root: &Root, compact: bool, cx: &mut Context<Root>) -> AnyElement {
    let ui = cx.try_global::<menu::Ui>();
    let shown = ui.filter(|u| u.job_open).and_then(|u| u.job.clone());
    match shown {
        Some(e) => div()
            .id("bar-job")
            .w(px(if compact { 170. } else { 230. }))
            .flex_none()
            .child(field(&e, Some("server")).child(IconButton::new("bar-job-x", "x").size(H_S).tip(root.tr("common.close")).on_click(cx.listener(|_, _, window, cx| {
                let ui = cx.default_global::<menu::Ui>();
                ui.job_open = false;
                if let Some(e) = ui.job.clone() {
                    e.update(cx, |st, cx| st.set_value("", window, cx));
                }
                cx.notify();
            }))))
            .tooltip({
                let tip: SharedString = root.tr("dock.jobTip").into();
                move |_, cx| cx.new(|_| Tip(tip.clone())).into()
            })
            .into_any_element(),
        None => {
            let open = cx.listener(|r: &mut Root, _: &ClickEvent, window: &mut Window, cx: &mut Context<Root>| {
                let e = job_entity(r, window, cx);
                cx.default_global::<menu::Ui>().job_open = true;
                e.update(cx, |st, cx| st.focus(window, cx));
                cx.notify();
            });
            if compact {
                IconButton::new("bar-job-open", "server").size(H_L).tip(root.tr("dock.jobTip")).on_click(open).into_any_element()
            } else {
                div().id("bar-job-wrap").flex_none().child(Button::new("bar-job-open", root.tr("dock.job")).icon("server").quiet().on_click(open)).tooltip({
                    let tip: SharedString = root.tr("dock.jobTip").into();
                    move |_, cx| cx.new(|_| Tip(tip.clone())).into()
                }).into_any_element()
            }
        }
    }
}

/// Browse servers: the game in the box, on its page's Servers tab (the friends' servers, the public ones and the
/// private ones); a server picked there joins with these accounts. There once the box holds a game Roblox knows.
/// Always in the bar (a button that came and went with the box read as missing, review 2.4): greyed, with why, until
/// the box holds a game.
pub(super) fn browse_servers(root: &Root, compact: bool, cx: &mut Context<Root>) -> Option<AnyElement> {
    let known = root
        .game
        .as_ref()
        .filter(|g| g.get("ok").and_then(Value::as_bool) == Some(true))
        .and_then(|g| g.get("placeId").and_then(Value::as_i64).filter(|p| *p > 0).map(|p| (p, s(g, "name").to_string())));
    let off = known.is_none();
    let go = cx.listener(move |r: &mut Root, _: &ClickEvent, _: &mut Window, cx: &mut Context<Root>| {
        let Some((place, name)) = known.as_ref() else { return };
        // (As the account picked, not the one the Roblox tab was last on: the private servers and friends there are its.)
        let picked: Vec<String> = r.accounts().iter().filter(|a| r.selected.contains(a.id.as_str()) && !foreign(a) && a.realm.is_empty() && a.cookie_valid != Some(false)).map(id_of).collect();
        if let Some(first) = picked.first().filter(|_| r.friends.account.as_ref().is_none_or(|on| !picked.contains(on))) {
            crate::pages::tabs::open(r, first.clone());
        }
        crate::pages::games::open_place(r, *place, name);
        r.games.view = crate::pages::games::View::Games;
        r.games.tab = crate::pages::games::Tab::Servers;
        cx.notify();
    });
    let tip: SharedString = root.tr(if off { "dock.serversFirst" } else { "dock.servers" }).into();
    Some(if compact {
        IconButton::new("bar-servers", "screens").size(H_L).disabled(off).tip(tip).on_click(go).into_any_element()
    } else {
        div()
            .id("bar-servers-wrap")
            .flex_none()
            .child(Button::new("bar-servers", root.tr("dock.servers")).icon("screens").quiet().disabled(off).on_click(go))
            .when(off, |d| d.tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
            .into_any_element()
    })
}

/// At the foot while some are picked: their faces and count, then what can be done for them: play (the game box,
/// games played lately, Play), rejoin those cut off, close those open; the profile when one is picked.
pub(super) fn bar(root: &Root, picked: &[AccountDto], width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    // Short of room (a window about 1180 wide): the bar's tools keep their icons, their words the tips.
    let compact = width < 1300.;
    let n = picked.len();
    let dropped: Vec<AccountDto> = picked.iter().filter(|a| is_kicked(a)).cloned().collect();
    let open: Vec<String> = picked.iter().filter(|a| is_local(a) || launching(a)).map(id_of).collect();
    let profile = (n == 1).then(|| Some(picked[0].user_id as i64)).flatten().filter(|u| *u > 0);
    let game = root.game.as_ref().filter(|g| g.get("ok").and_then(Value::as_bool) == Some(true));
    let gpic = game.and_then(|g| g.get("iconUrl").and_then(Value::as_str)).filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(u, H_L, cx));
    let has_game = !root.place.read(cx).value().trim().is_empty();
    // Into a game, the open ones go too: one on Roblox's home screen (a launch stopped halfway) is sent into it, one in
    // another game switches (the launch asks first), one already there is left as it is. To the home screen, only the
    // ones not open.
    let playable: Vec<String> = picked.iter().filter(|a| can_play(a) || (has_game && is_local(a) && can_join_game(a))).map(id_of).collect();
    let current = game.and_then(|g| g.get("placeId").and_then(Value::as_i64));
    // (With the Job ID box out in a narrow window, the games played lately leave their room to it: Play ran off the bar.
    // They are in the picker too.)
    let tight = width < 880.;
    let job_out = cx.try_global::<menu::Ui>().is_some_and(|u| u.job_open);
    let recents: Vec<bk_base::state::SavedGameDto> = root.state.set().recent_games.iter().filter(|r| Some(r.place_id) != current).take(if tight && job_out { 0 } else { 3 }).cloned().collect();
    let verb = root.tr(if has_game { "dock.play" } else { "dock.openHome" });
    let k = playable.len();
    let expired = picked.iter().filter(|a| a.cookie_valid == Some(false)).count();

    let who = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(12.))
        .child(div().flex().children(picked.iter().take(4).enumerate().map(|(i, a)| {
            div().when(i > 0, |d| d.ml(px(-10.))).child(stacked(a, 28., RAISED, cx))
        })))
        .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(root.i18n.tv("ui.nPicked", &[("n", &n.to_string())])))
        // (Why Play counts fewer than are picked.)
        .when(expired > 0, |d| d.child(div().text_size(px(T_S)).text_color(c(WARN)).child(format!("{} {expired}", root.tr("chip.invalid")))))
        .when_some(profile, |d, user_id| {
            d.child(IconButton::new("bar-profile", "external").size(H_L).tip(root.tr("ui.profile")).on_click(cx.listener(move |r, _, _, _| {
                r.send(Cmd::OpenProfile { user_id: user_id as i64 })
            })))
        });

    // (Also while opening: the ones picked are then all opening, and Stop stands in Play's place.)
    let opening = root.state.launching;
    // (And for Ctrl+L or "/" with none picked: the bar is there for its game box, which they focus.)
    let wanted = cx.try_global::<menu::Ui>().is_some_and(|u| u.place_wanted == Some(root.nav));
    let play = (k > 0 || opening || wanted).then(|| {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .size(px(H_L))
                    .flex_none()
                    .rounded(px(R_M))
                    .overflow_hidden()
                    .bg(ca(WHITE, 0.06))
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match gpic {
                        Some(i) => d.child(img(i).size_full().object_fit(ObjectFit::Cover)),
                        None => d.child(icon("gamepad", 16., c(MUTED))),
                    }),
            )
            // Choose a game: the ones played lately, the pinned, the saved servers, favourites, popular.
            .child(crate::pages::picker::button(root, cx))
            .children(crate::pages::picker::save_button(root, cx))
            .child(div().id("bar-place").flex_1().min_w(px(if tight { 130. } else { 200. })).child(field(&root.place, None)).tooltip({
                // What the box takes (Accounts.tsx's title).
                let tip: SharedString = root.tr("dock.placeTip").into();
                move |_, cx| cx.new(|_| Tip(tip.clone())).into()
            }))
            .child(job_box(root, compact, cx))
            .children(browse_servers(root, compact, cx))
            .children(recents.into_iter().enumerate().map(|(i, r)| {
                let place = r.place_id;
                let pic = r.icon_url.as_deref().filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(u, H_L, cx));
                let name: SharedString = crate::pages::home::clean(&r.name).into();
                focusable(div().id(("recent", i)))
                    .size(px(H_L))
                    .flex_none()
                    .rounded(px(R_M))
                    .overflow_hidden()
                    .bg(ca(WHITE, 0.06))
                    .cursor_pointer()
                    .hover(|d| d.opacity(0.85))
                    .when_some(pic, |d, p| d.child(img(p).size_full().object_fit(ObjectFit::Cover)))
                    .tooltip(move |_, cx| cx.new(|_| Tip(name.clone())).into())
                    .on_click(cx.listener(move |r, _, window, cx| {
                        let url = format!("https://www.roblox.com/games/{place}");
                        clear_job(window, cx);
                        r.place.update(cx, |st, cx| st.set_value(url, window, cx));
                        r.resolve_place(cx);
                    }))
            }))
            // While accounts are being opened one after another: Stop, in Play's place.
            .child(div().flex_none().child(if opening {
                Button::new("bar-stop", root.tr("dock.stop")).icon("stop").danger().on_click(cx.listener(|r, _, _, _| r.send(Cmd::CancelLaunch)))
            } else {
                Button::new("bar-play", if k > 1 { format!("{verb} ({k})") } else { verb })
                    .icon(if has_game { "play" } else { "screens" })
                    .primary()
                    .on_click(cx.listener(move |r, _, _, cx| play_picked(r, &playable, cx)))
            }))
    });

    let acts = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .when(!dropped.is_empty(), |d| {
            let label = root.i18n.tv("ui.rejoinN", &[("n", &dropped.len().to_string())]);
            d.child(Button::new("bar-rejoin", label).icon("refresh").tint().on_click(cx.listener(move |r, _, _, cx| r.rejoin(&dropped, cx))))
        })
        .when(!open.is_empty(), |d| {
            let label = format!("{} ({})", root.tr("card.close"), open.len());
            d.child(Button::new("bar-close", label).icon("power").on_click(cx.listener(move |r, _, _, cx| close(r, open.clone(), false, cx))))
        })
        // Join a player: these accounts into the server someone is in.
        .child({
            let ids: Vec<String> = picked.iter().filter(|a| !foreign(a)).map(id_of).collect();
            let go = cx.listener(move |r: &mut Root, _: &ClickEvent, window: &mut Window, cx: &mut Context<Root>| crate::pages::join::open(r, ids.clone(), window, cx));
            if compact {
                IconButton::new("bar-join-player", "userGo").size(H_L).tip(root.tr("jp.buttonTip")).on_click(go).into_any_element()
            } else {
                div().id("bar-join-wrap").flex_none().child(Button::new("bar-join-player", root.tr("jp.button")).icon("userGo").quiet().on_click(go)).tooltip({
                    let tip: SharedString = root.tr("jp.buttonTip").into();
                    move |_, cx| cx.new(|_| Tip(tip.clone())).into()
                }).into_any_element()
            }
        })
        // The presets to run, and Save as preset… with these accounts (pages/preset_menu.rs). (Named while
        // there is any room: as an icon among the others nobody found it.)
        .child(groups::bar_button(root, tight, cx))
        .child(crate::pages::preset_menu::button(root, !compact, cx))
        .child(more(root, picked, cx))
        .child(IconButton::new("bar-clear", "x").size(H_L).tip(root.tr("ui.clearPick")).on_click(cx.listener(|r, _, _, cx| {
            r.selected.clear();
            cx.notify();
        })));

    // What the game box holds (Accounts.tsx's DockInfo): looking it up, why not, a private-server link, or the game's
    // name (its page on a click), the kind of server, its maker and how many play it.
    // (In a low window the line that only says how to use the box is left out: the bar took what was left of the
    // list's room, 860×500 with accounts selected.)
    let info = (k > 0 || opening || wanted).then(|| dock_info(root, has_game, cx)).filter(|_| has_game || root.window_h.get() >= 620.);
    // Two lines at any width: who and what to do with them, then where to play (one line ran out of room).
    div()
        .flex_none()
        .mx(px(PAD))
        // (Clear of the cards: the scrolling part ends a gap above it, with a hairline round the bar, so a card cut
        // at that edge reads as "more above", not as the bar lying over it.)
        .mt(px(8.))
        .mb(px(PAD))
        .p(px(10.))
        .pl(px(14.))
        .rounded(px(R_L))
        .bg(c(RAISED))
        .border_1()
        .border_color(c(LINE))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(div().flex().items_center().gap(px(12.)).child(who).child(div().flex_1()).child(acts))
        .children(play)
        .children(info)
}

pub(super) fn dock_info(root: &Root, has_game: bool, cx: &mut Context<Root>) -> Div {
    let line = div().h(px(18.)).min_w_0().flex().items_center().gap(px(8.)).pl(px(H_L + 8.)).text_size(px(T_S)).text_color(c(TEXT_2));
    let g = root.game.as_ref();
    if !has_game {
        // (With accounts picked, what the button does without a game; else how the bar is used.)
        let words = if root.selected.is_empty() { crate::i18n::plain(&root.tr("dock.hint")) } else { root.tr("dock.noGame") };
        return line.text_color(c(MUTED)).child(words);
    }
    if root.place_asking {
        return line.child(icon("refresh", 12., c(MUTED))).child(root.tr("dock.finding"));
    }
    let Some(g) = g else { return line };
    if g.get("ok").and_then(Value::as_bool) != Some(true) {
        let why = s(g, "error").to_string();
        return line.text_color(c(WARN)).child(icon("alert", 12., c(WARN))).child(div().truncate().child(why));
    }
    let kind = s(g, "kind");
    if kind == "share" {
        return line.child(tag(root.tr("dock.share"), FACE)).child(div().truncate().child(root.tr("dock.shareNote")));
    }
    let place = g.get("placeId").and_then(Value::as_i64).unwrap_or(0);
    let name = Some(crate::pages::home::clean(s(g, "name"))).filter(|n| !n.is_empty()).unwrap_or_else(|| root.i18n.tv("dock.placeN", &[("id", &place.to_string())]));
    let public = place > 0 && kind != "private" && kind != "server";
    let tip: SharedString = root.tr("gp.open").into();
    let (n2, p2) = (name.clone(), place);
    line.child(
        div()
            .id("dock-game")
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(TEXT))
            .child(name)
            .when(public, |d| {
                d.cursor_pointer().hover(|d| d.underline()).tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()).on_click(cx.listener(move |r, _, _, cx| {
                    crate::pages::games::open_place(r, p2, &n2);
                    cx.notify();
                }))
            }),
    )
    .when(kind == "private", |d| d.child(tag(root.tr("dock.private"), FACE)))
    .when(kind == "server", |d| d.child(tag(root.tr("dock.server"), FACE)))
    .when(!s(g, "creator").is_empty(), |d| d.child(div().flex_none().text_color(c(MUTED)).child(root.i18n.tv("dock.by", &[("c", s(g, "creator"))]))))
    .when_some(g.get("playing").and_then(Value::as_i64).filter(|n| *n > 0), |d, n| {
        d.child(div().flex_none().text_color(c(MUTED)).child(root.i18n.tv("dock.playing", &[("n", &crate::kit::thousands(n))])))
    })
}

/// An account's name as the page shows it, by its id (None when it is gone).
pub(crate) fn label_by_id(root: &Root, id: &str) -> Option<String> {
    root.accounts().iter().find(|a| a.id.as_str() == id).map(label)
}
