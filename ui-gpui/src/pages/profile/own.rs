// ───────────────────────── profile ─────────────────────────
use super::*;

/// The account's avatar or its pictures changed: its profile is read again the next time it shows.
pub fn stale(r: &mut Root, user: i64) {
    if r.profile.of == user && !r.profile.loading {
        r.profile.got = None;
    }
}

pub fn want(r: &mut Root, link: &crate::link::Link, cx: &mut Context<Root>) {
    friends::want_sign(r, link, cx);
    let Some((_, user, _)) = friends::signed(r) else { return };
    // Another account: the last one's profile (and what is on its way for it) goes at once, even mid-load.
    if r.profile.of != user {
        r.profile.of = user;
        r.profile.got = None;
        r.profile.loading = false;
        r.profile.folk = None;
        r.profile.person = None;
        r.profile.closet = None;
    }
    if r.profile.got.is_none() && !r.profile.loading {
        load(r, cx);
    }
    // (A person opened before the sign-in was in: whether they are followed, or blocked, is asked now.)
    ask_follow(r, cx);
    ask_block(r, cx);
    club_asks(r, cx);
    if let Some(user) = r.profile.person.as_ref().map(|p| p.0) {
        ask_where(r, user, cx);
    }
}

/// Where the person whose profile is open is now: asked when their profile is opened or looked at anew, and when
/// Roblox pushes that they moved (moved); never on a timer.
pub(super) fn ask_where(r: &mut Root, user: i64, cx: &mut Context<Root>) {
    let anew = r.profile.where_looked.is_none_or(|t| t.elapsed() > WHERE_LOOK_GAP);
    r.profile.where_looked = Some(std::time::Instant::now());
    if r.profile.where_busy || (r.profile.where_at.is_some_and(|(u, _)| u == user) && !anew) {
        return;
    }
    let Some((_, _, cookie)) = friends::signed(r).filter(|s| !s.2.is_empty() || cfg!(feature = "shot")) else { return };
    r.profile.where_busy = true;
    r.profile.where_at = Some((user, std::time::Instant::now()));
    let rx = crate::requests::whereabouts(cookie, user);
    reply(rx, cx, move |r, got, cx| {
        r.profile.where_busy = false;
        // (A failed ask leaves what was known, and is asked again when it is old.)
        if let Ok(f) = got {
            r.profile.whereabouts = Some((user, f));
        }
        cx.notify();
    });
}

/// Roblox pushed where some friends of the account are now: the person whose profile is open, among them, is asked
/// again (the push has no game picture or name of a place to show; the ask does).
pub fn moved(r: &mut Root, places: &[crate::friends_live::Place], cx: &mut Context<Root>) {
    let Some(user) = r.profile.person.as_ref().map(|p| p.0) else { return };
    if places.iter().any(|p| p.user == user) {
        r.profile.where_at = None;
        r.profile.where_looked = None;
        if r.page == crate::pages::Page::Games && r.games.view == crate::pages::games::View::Profile {
            ask_where(r, user, cx);
        }
    }
}

/// Asks Roblox, once, whether the account looked through follows the person whose profile is open (never itself).
pub(super) fn ask_follow(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, me, cookie)) = friends::signed(r).filter(|s| !s.2.is_empty() || cfg!(feature = "shot")) else { return };
    let Some(f) = r.profile.follow.as_mut().filter(|f| !f.asked && f.user != me) else { return };
    f.asked = true;
    let user = f.user;
    let rx = crate::requests::following(cookie, user);
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(on)) = rx.await {
            let _ = this.update(cx, |r, cx| {
                if let Some(f) = r.profile.follow.as_mut().filter(|f| f.user == user) {
                    f.on = Some(on);
                    cx.notify();
                }
            });
        }
    })
    .detach();
}

/// Asks Roblox, once, whether the account looked through has blocked the person whose profile is open.
pub(super) fn ask_block(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, me, cookie)) = friends::signed(r).filter(|s| !s.2.is_empty() || cfg!(feature = "shot")) else { return };
    let Some(f) = r.profile.block.as_mut().filter(|f| !f.asked && f.user != me) else { return };
    f.asked = true;
    let user = f.user;
    let rx = crate::requests::is_blocked(cookie, user);
    reply(rx, cx, move |r, got, cx| {
        if let (Ok(on), Some(f)) = (got, r.profile.block.as_mut().filter(|f| f.user == user)) {
            f.on = Some(on);
            cx.notify();
        }
    });
}

/// Blocks the person whose profile is open, or unblocks them, after Roblox's own question (its profile asks first too).
pub(super) fn block_move(r: &mut Root, user: i64, on: bool, name: String, window: &mut Window, cx: &mut Context<Root>) {
    if r.profile.block.as_ref().is_none_or(|f| f.user != user || f.busy) {
        return;
    }
    let (title, text, ok) = if on {
        (r.i18n.tv("blk.askTitle", &[("name", &name)]), r.tr("blk.askText"), r.tr("blk.block"))
    } else {
        (r.i18n.tv("blk.unTitle", &[("name", &name)]), r.tr("blk.unText"), r.tr("blk.unblock"))
    };
    r.confirm(title, text, ok, on, None, window, cx, move |r, cx| {
        let Some((_, _, cookie)) = friends::signed(r) else { return };
        let Some(f) = r.profile.block.as_mut().filter(|f| f.user == user && !f.busy) else { return };
        f.busy = true;
        cx.notify();
        let rx = crate::requests::set_blocked(cookie, user, on);
        reply(rx, cx, move |r, got, cx| {
            if let Some(f) = r.profile.block.as_mut().filter(|f| f.user == user) {
                f.busy = false;
                if got.is_ok() {
                    f.on = Some(on);
                }
            }
            r.toast = Some(match got {
                Ok(()) => (r.tr(if on { "blk.done" } else { "blk.undone" }), "ok".into()),
                Err(why) => (r.i18n.tv("blk.failed", &[("why", crate::net::why_words(&r.i18n, &why).as_str())]), "bad".into()),
            });
            r.rset.forget_blocked();
            cx.notify();
        });
    });
}

/// Follows the person whose profile is open, or stops, as the account looked through (the app's friendAct: a check
/// Roblox holds it for is shown to solve). Refused, the button stays as it was and a line says so.
pub(super) fn follow_move(r: &mut Root, user: i64, on: bool, cx: &mut Context<Root>) {
    let (Some(link), Some((id, _, _))) = (r.link.clone(), friends::signed(r)) else { return };
    let Some(f) = r.profile.follow.as_mut().filter(|f| f.user == user && !f.busy) else { return };
    f.busy = true;
    cx.notify();
    let rx = link.typed::<bk_base::reply::FriendAction>(Cmd::FriendAct { id: id.to_string(), user_id: user as i64, act: (if on { "follow" } else { "unfollow" }).to_string() });
    cx.spawn(async move |this, cx| {
        let got = rx.await.ok().and_then(Result::ok);
        let ok = got.as_ref().is_some_and(|v| v.ok);
        let held = got.as_ref().is_some_and(|v| v.held);
        let _ = this.update(cx, |r, cx| {
            if let Some(f) = r.profile.follow.as_mut().filter(|f| f.user == user) {
                f.busy = false;
                if ok {
                    f.on = Some(on);
                }
            }
            if !ok && !held {
                r.toast = Some((r.tr("pf.followNo"), "bad".into()));
            }
            cx.notify();
        });
    })
    .detach();
}

pub(super) fn load(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    r.profile.loading = true;
    let ask = crate::pages::avatar::ticket();
    r.profile.load_ask = ask;
    count_games(r, user, cookie.clone(), cx);
    ask_hours(r, user, cx);
    let rx = crate::requests::profile(cookie.clone(), cookie, user);
    reply(rx, cx, move |r, got, cx| {
        // Overtaken (another account, or asked again since): dropped.
        if r.profile.load_ask != ask || r.profile.of != user {
            return;
        }
        r.profile.loading = false;
        #[cfg(feature = "shot")]
        let got = got.map(shot_roblox_look);
        r.profile.got = Some(got);
        cx.notify();
    });
}

/// BLOXKEEP_SHOT_FRAMED=1 / BLOXKEEP_SHOT_BACKDROP=1: a shot's profile wears a Roblox frame (its own face stands for
/// the framed picture) and an avatar background (its first banner picture, its whole avatar on it), for a shot of an
/// account that has neither.
#[cfg(feature = "shot")]
fn shot_roblox_look(mut p: Profile) -> Profile {
    if std::env::var("BLOXKEEP_SHOT_FRAMED").is_ok() && p.framed.is_empty() {
        p.framed = p.face.clone();
    }
    if std::env::var("BLOXKEEP_SHOT_BACKDROP").is_ok() && p.backdrop.is_empty() {
        if let Some(first) = p.banner.first() {
            p.backdrop = first.clone();
            p.stand = p.body.clone();
        }
    }
    p
}

/// Counts the games `user` has played (their badges, read with `cookie` for their own profile: a private inventory
/// answers its owner), once a run, for the badge under their name (pages::medals).
pub(super) fn count_games(r: &mut Root, user: i64, cookie: String, cx: &mut Context<Root>) {
    if r.profile.played.contains_key(&user) {
        return;
    }
    r.profile.played.insert(user, None);
    let rx = crate::requests::games_played(cookie, user);
    reply(rx, cx, move |r, got, cx| {
        r.profile.played.insert(user, got.ok());
        cx.notify();
    });
}

/// The hours the account has played, as kept from Roblox's Screen time, for the badge under its name.
pub(super) fn ask_hours(r: &mut Root, user: i64, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let rx = link.typed::<bk_base::reply::ScreenTime>(Cmd::ScreenTime { user_id: user as i64 });
    cx.spawn(async move |this, cx| {
        let Some(got) = rx.await.ok().and_then(Result::ok) else { return };
        let minutes = got.minutes;
        let since = got.since;
        let _ = this.update(cx, |r, cx| {
            r.profile.hours.insert(user, (minutes, since));
            cx.notify();
        });
    })
    .detach();
}

/// Opens a Roblox user's profile in the Roblox tab's Hồ sơ (a friend's, from their card), over the account's own.
pub fn open_person(r: &mut Root, user: i64, cx: &mut Context<Root>) {
    if user <= 0 {
        return;
    }
    r.profile.club = None;
    r.profile.folk = None;
    r.profile.closet = None;
    r.profile.person = Some((user, None));
    r.profile.follow = Some(Follow { user, on: None, asked: false, busy: false });
    ask_follow(r, cx);
    r.profile.block = Some(Follow { user, on: None, asked: false, busy: false });
    ask_block(r, cx);
    r.games.view = crate::pages::games::View::Profile;
    count_games(r, user, String::new(), cx);
    let viewer = friends::signed(r).map(|s| s.2).unwrap_or_default();
    let rx = crate::requests::profile("".into(), viewer, user);
    reply(rx, cx, move |r, got, cx| {
        if let Some(p) = r.profile.person.as_mut().filter(|p| p.0 == user) {
            p.1 = Some(got);
            cx.notify();
        }
    });
    cx.notify();
}

/// The Roblox tab's profile of the account its tab looks through, not a person's or a community's over it.
pub fn show_own(r: &mut Root) {
    r.profile.person = None;
    r.profile.club = None;
    r.profile.folk = None;
    r.profile.closet = None;
    r.games.view = crate::pages::games::View::Profile;
}

/// 2006-03-08T… as 08/03/2006.
pub fn day(iso: &str) -> String {
    let d: Vec<&str> = iso.get(..10).unwrap_or_default().split('-').collect();
    // (In the order the language shown writes one.)
    match d.iter().map(|x| x.parse::<i64>()).collect::<Result<Vec<_>, _>>().as_deref() {
        Ok([y, m, d]) => crate::lang::cur().dmy(*d, *m, *y),
        _ => String::new(),
    }
}

/// Opens the friends, the followers or the followed of `of` (the account whose tab is shown, or the person whose
/// profile is open), in the profile's place: those in a game first, then those online, as Roblox's own list has them.
pub(super) fn open_folk(r: &mut Root, which: &'static str, of: i64, cx: &mut Context<Root>) {
    let Some((_, _, cookie)) = friends::signed(r) else { return };
    r.profile.folk = Some((which, None));
    r.profile.folk_of = of;
    let rx = roblox::run(move || {
        let mut l = if which == "friends" { roblox::friends(&cookie, of)? } else { roblox::follows(&cookie, of, which)? };
        l.sort_by_key(|f| match f.kind {
            2 => 0,
            1 | 3 => 1,
            _ => 2,
        });
        Ok(l)
    });
    reply(rx, cx, move |r, got, cx| {
        if r.profile.folk_of == of {
            if let Some(f) = r.profile.folk.as_mut().filter(|f| f.0 == which) {
                f.1 = Some(got);
                cx.notify();
            }
        }
    });
}

/// Where someone is, in a few words and the tone of the Friends page's ring (green in a game, blue online): the game's
/// name when Roblox gives it (their privacy can hide it).
pub(super) fn where_words(root: &Root, kind: i64, game: &str) -> Option<(String, u32)> {
    match kind {
        2 if !game.is_empty() => Some((crate::pages::home::clean(game), OK)),
        2 => Some((root.tr("chip.ingame"), OK)),
        3 => Some((root.tr("fr.studio"), ONLINE)),
        1 => Some((root.tr("chip.online"), ONLINE)),
        _ => None,
    }
}

/// The followers or the followed: each a card that opens their profile on roblox.com.
pub(super) fn folk_page(root: &Root, which: &str, got: &Option<Result<Vec<Friend>, String>>, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let inner = width - 2. * (PAGE_X);
    let cols = ((inner + GAP) / (260. + GAP)).floor().max(1.);
    let card_w = ((inner - GAP * (cols - 1.)) / cols).floor();
    let title = root.tr(match which {
        "friends" => "nav.friends",
        "followers" => "pf.followers",
        _ => "pf.following",
    });
    // (The way back is beside the logo, as on every page opened from the profile.)
    let head = div().flex_none().px(px(PAGE_X)).pb(px(14.)).child(section_head(title, got.as_ref().and_then(|g| g.as_ref().ok()).map(Vec::len)));
    let body: AnyElement = match got {
        None => div().px(px(PAGE_X)).overflow_hidden().child(waiting_rows((cols * 4.) as usize, card_w, 60., GAP)).into_any_element(),
        Some(Err(why)) => friends::blank(
            "alert",
            root.i18n.tv("in.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]),
            Some(Button::new("folk-retry", root.tr("fr.retry")).icon("refresh").on_click(cx.listener(|r, _, _, cx| {
                if let Some(which) = r.profile.folk.as_ref().map(|f| f.0) {
                    let of = r.profile.folk_of;
                    open_folk(r, which, of, cx);
                }
            }))),
        )
        .into_any_element(),
        Some(Ok(l)) if l.is_empty() => friends::blank("users", root.tr("pf.nobody"), None).into_any_element(),
        Some(Ok(l)) => {
            let cards: Vec<AnyElement> = l
                .iter()
                .enumerate()
                .map(|(n, f)| {
                    let user = f.id;
                    let face = (!f.face.is_empty()).then(|| images::pic_sq(&f.face, 34., cx)).flatten();
                    let here = where_words(root, f.kind, &f.game);
                    let game_pic = (f.kind == 2 && !f.game_icon.is_empty()).then(|| images::pic_sq(&f.game_icon, 14., cx)).flatten();
                    // (The face in a ring of where they are, as the Friends page's cards have it.)
                    let ring = match f.kind {
                        2 => c(OK),
                        1 | 3 => c(ONLINE),
                        _ => ca(WHITE, 0.12),
                    };
                    hot(("folk", n))
                        .w(px(card_w))
                        .h(px(60.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .rounded(px(R_L))
                        .bg(ca(WHITE, 0.045))
                        .border_1()
                        .border_color(c(LINE))
                        .cursor_pointer()
                        .on_click(cx.listener(move |r, _, _, cx| open_person(r, user, cx)))
                        .child(div().size(px(38.)).flex_none().rounded_full().p(px(2.)).bg(ring).child(div().relative().size_full().rounded_full().bg(c(RAISED_2)).overflow_hidden().when_some(face, |d, p| d.child(img(p).absolute().inset_0().size_full().rounded_full()))))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).child(f.display.clone()))
                                .map(|d| match here {
                                    Some((words, tone)) => d.child(
                                        div()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.))
                                            .when_some(game_pic, |d, p| d.child(img(p).size(px(14.)).flex_none().rounded(px(R_XS))))
                                            .child(div().truncate().text_size(px(T_S)).text_color(c(tone)).child(words)),
                                    ),
                                    None if !f.name.is_empty() => d.child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(format!("@{}", f.name))),
                                    None => d,
                                }),
                        )
                        .child(icon("chevronRight", 14., c(DIM)))
                        .into_any_element()
                })
                .collect();
            crate::scrolled::body("folk-body", div().px(px(PAGE_X)).pb(px(24.)).flex().flex_wrap().gap(px(GAP)).children(cards)).into_any_element()
        }
    };
    div().flex_1().min_h_0().flex().flex_col().child(head).child(body).into_any_element()
}

/// Opens a community's page in the profile's place: its page is read, then which of the app's accounts are in it.
pub fn open_club(r: &mut Root, id: i64, name: String, listed: bool, cx: &mut Context<Root>) {
    let ask = crate::pages::avatar::ticket();
    r.profile.club = Some(ClubView { id, ask, name, got: None, mine: None, friends: None, me: None, listed, more: ClubMore::default() });
    // BLOXKEEP_SHOT_CLUB_TAB=1|2|3: a hidden shot's community page opens on that tab.
    #[cfg(feature = "shot")]
    if let (Some(v), Some(tab)) = (r.profile.club.as_mut(), std::env::var("BLOXKEEP_SHOT_CLUB_TAB").ok().and_then(|t| t.parse().ok())) {
        v.more.tab = tab;
    }
    ask_club_me(r, cx);
    // Every account with a Roblox id, whatever its sign-in's state: membership is public.
    let users: Vec<i64> = r.accounts().iter().filter_map(|a| Some(a.user_id).filter(|u| *u > 0)).collect();
    let rx = crate::requests::club(id);
    cx.spawn(async move |this, cx| {
        let got = rx.await.unwrap_or_else(|_| Err(String::new()));
        let shown = this.update(cx, |r, cx| match &mut r.profile.club {
            Some(c) if c.ask == ask => {
                c.got = Some(got);
                club_more(r, cx);
                cx.notify();
                true
            }
            _ => false,
        });
        if !matches!(shown, Ok(true)) {
            return;
        }
        // The head is shown and its members asked; the rest of the page and which of the app's accounts are in it
        // come after it, asked at once.
        let (rest, mine) = (crate::requests::club_rest(id), roblox::run(move || roblox::club_mine(id, &users)));
        let rest = rest.await.unwrap_or_default();
        let _ = this.update(cx, |r, cx| {
            if let Some(Ok(c)) = r.profile.club.as_mut().filter(|c| c.ask == ask).and_then(|c| c.got.as_mut()) {
                (c.created, c.cover, c.games, c.hidden, c.rest) = (rest.created, rest.cover, rest.games, rest.hidden, true);
                cx.notify();
            }
        });
        let mine = mine.await.unwrap_or_default();
        let _ = this.update(cx, |r, cx| {
            if let Some(c) = r.profile.club.as_mut().filter(|c| c.ask == ask) {
                c.mine = Some(mine);
                cx.notify();
            }
        });
    })
    .detach();
}

/// A community's page opened from elsewhere (the Roblox tab's search): over the profile, as its Communities shelf opens it.
pub fn show_club(r: &mut Root, id: i64, name: String, cx: &mut Context<Root>) {
    r.games.open = None;
    r.games.view = crate::pages::games::View::Profile;
    r.profile.person = None;
    r.profile.folk = None;
    open_club(r, id, name, false, cx);
    cx.notify();
}

/// Whether a community is open in the Communities list (`listed`) or over the profile, and which.
pub fn club_shown(r: &Root, listed: bool) -> Option<i64> {
    r.profile.club.as_ref().filter(|c| c.listed == listed).map(|c| c.id)
}

/// What the community open asks for the account looked through: what it is to it, its friends in it, and what the
/// page's tab shows.
pub fn club_asks(r: &mut Root, cx: &mut Context<Root>) {
    ask_club_friends(r, cx);
    ask_club_me(r, cx);
    club_more(r, cx);
}

/// The parts of the community's page its tab shows, each asked once: the members of the role picked and the account's
/// own role (About), what it sells (Store), its allies (Affiliates).
pub(super) fn club_more(r: &mut Root, cx: &mut Context<Root>) {
    let signed = friends::signed(r);
    let Some(ClubView { id, ask, got: Some(Ok(club)), more, .. }) = r.profile.club.as_mut() else { return };
    let (id, ask) = (*id, *ask);
    // (Roblox's page starts on its lowest role, where the members are.)
    if more.role == 0 {
        more.role = club.roles.last().map(|x| x.id).unwrap_or(0);
    }
    let want_members = more.tab == 0 && more.role != 0 && more.members.is_none();
    let want_perms = more.tab == 0 && signed.as_ref().is_some_and(|s| (!s.2.is_empty() || cfg!(feature = "shot")) && more.perms.as_ref().is_none_or(|p| p.0 != s.1));
    let want_store = more.tab == 1 && more.store.is_none();
    let want_allies = more.tab == 3 && more.allies.is_none();
    if want_members {
        ask_members(r, String::new(), 0, cx);
    }
    if want_perms && let Some((_, user, cookie)) = signed {
        if let Some(v) = r.profile.club.as_mut() {
            v.more.perms = Some((user, None));
        }
        let rx = crate::requests::club_perms(id, cookie);
        reply(rx, cx, move |r, got, cx| {
            if let Some(p) = r.profile.club.as_mut().filter(|c| c.ask == ask).and_then(|c| c.more.perms.as_mut().filter(|p| p.0 == user)) {
                p.1 = Some(got);
                cx.notify();
            }
        });
    }
    if want_store {
        if let Some(v) = r.profile.club.as_mut() {
            v.more.store = Some(None);
        }
        store_page(r, cx);
    }
    ask_requests(r, cx);
    if want_allies {
        if let Some(v) = r.profile.club.as_mut() {
            v.more.allies = Some(None);
        }
        let rx = crate::requests::club_allies(id);
        reply(rx, cx, move |r, got, cx| {
            if let Some(v) = r.profile.club.as_mut().filter(|c| c.ask == ask) {
                v.more.allies = Some(Some(got));
                cx.notify();
            }
        });
    }
}

/// A page of the picked role's members: `cursor` Roblox's mark for it (empty: the first), `page` its number.
pub(super) fn ask_members(r: &mut Root, cursor: String, page: usize, cx: &mut Context<Root>) {
    let cookie = friends::signed(r).map(|(_, _, k)| k).unwrap_or_default();
    let Some(v) = r.profile.club.as_mut() else { return };
    let (id, ask, role) = (v.id, v.ask, v.more.role);
    v.more.members = Some(None);
    v.more.page = page;
    let rx = crate::requests::club_members(id, role, cursor, cookie);
    reply(rx, cx, move |r, got, cx| {
        if let Some(v) = r.profile.club.as_mut().filter(|c| c.ask == ask && c.more.role == role && c.more.page == page) {
            v.more.members = Some(Some(got));
            cx.notify();
        }
    });
}

/// The Store's next page (its first while nothing of it is in).
pub(super) fn store_page(r: &mut Root, cx: &mut Context<Root>) {
    let Some(v) = r.profile.club.as_mut() else { return };
    if v.more.store_busy {
        return;
    }
    let cursor = match &v.more.store {
        Some(Some(Ok((_, next)))) if next.is_empty() => return,
        Some(Some(Ok((_, next)))) => next.clone(),
        _ => String::new(),
    };
    let (id, ask) = (v.id, v.ask);
    v.more.store_busy = true;
    let rx = crate::requests::club_store(id, cursor);
    reply(rx, cx, move |r, got, cx| {
        let Some(v) = r.profile.club.as_mut().filter(|c| c.ask == ask) else { return };
        v.more.store_busy = false;
        match (got, &mut v.more.store) {
            (Ok((list, next)), Some(Some(Ok((have, at))))) => {
                have.extend(list);
                *at = next;
            }
            (got, store) => *store = Some(Some(got)),
        }
        cx.notify();
    });
}

/// Another tab of the community's page.
pub(super) fn club_tab(r: &mut Root, tab: u8, cx: &mut Context<Root>) {
    if let Some(v) = r.profile.club.as_mut() {
        v.more.tab = tab;
        v.more.roles_open = false;
    }
    club_more(r, cx);
    cx.notify();
}

/// Asks, once for each account looked through, what that account is to the community open (member, a request
/// waiting, free to join) and whether it is its primary one.
pub(super) fn ask_club_me(r: &mut Root, cx: &mut Context<Root>) {
    let Some((app, user, _)) = friends::signed(r) else { return };
    let Some(link) = r.link.clone() else { return };
    let Some(view) = r.profile.club.as_mut().filter(|c| !c.me.as_ref().is_some_and(|m| m.user == user)) else { return };
    let (id, ask) = (view.id, view.ask);
    view.me = Some(ClubMe { user, state: String::new(), approval: false, primary: None, busy: false });
    // BLOXKEEP_SHOT_CLUB_STATE=join|pending|member: a hidden shot's answer.
    #[cfg(feature = "shot")]
    if let Ok(state) = std::env::var("BLOXKEEP_SHOT_CLUB_STATE") {
        if let Some(m) = view.me.as_mut() {
            m.state = state;
        }
    }
    #[cfg(feature = "shot")]
    let asked_state = std::env::var("BLOXKEEP_SHOT_CLUB_STATE").is_err();
    #[cfg(not(feature = "shot"))]
    let asked_state = true;
    if asked_state {
        let rx = link.typed::<bk_base::reply::CommunityInfo>(Cmd::GameCommunity { action: "".into(), group_id: id as i64, id: app.to_string() });
        answer(rx, cx, move |r, result, cx| {
            let Some(m) = r.profile.club.as_mut().filter(|c| c.ask == ask).and_then(|c| c.me.as_mut().filter(|m| m.user == user)) else { return };
            if let Ok(Ok(v)) = result {
                m.state = v.state.clone();
                m.approval = v.approval;
                cx.notify();
            } else {
                ask_club_me_later(ask, user, cx);
            }
        });
    }
    let rx = crate::requests::primary_club(user);
    reply(rx, cx, move |r, got, cx| {
        let Some(m) = r.profile.club.as_mut().filter(|c| c.ask == ask).and_then(|c| c.me.as_mut().filter(|m| m.user == user)) else { return };
        if let Ok(p) = got {
            m.primary = Some(p == Some(id));
            cx.notify();
        } else {
            ask_club_me_later(ask, user, cx);
        }
    });
}

/// Roblox didn't say (offline a moment): asked again after a while if that community is still open for that account, or
/// Join and Make primary would stay away until it is opened again.
fn ask_club_me_later(ask: u64, user: i64, cx: &mut Context<Root>) {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(crate::pages::games::RETRY).await;
        let _ = this.update(cx, |r, cx| {
            let Some(club) = r.profile.club.as_mut().filter(|c| c.ask == ask) else { return };
            // (Not over a click under way, nor twice when both answers failed.)
            if club.me.as_ref().is_some_and(|m| m.user == user && !m.busy && (m.state.is_empty() || m.primary.is_none())) {
                club.me = None;
                ask_club_me(r, cx);
                cx.notify();
            }
        });
    })
    .detach();
}

/// Joins the community open with the account looked through (or asks to, where its owner says yes first), as
/// Roblox's Join Community button does.
pub(super) fn join_club(r: &mut Root, cx: &mut Context<Root>) {
    let Some((app, user, _)) = friends::signed(r) else { return };
    let Some(link) = r.link.clone() else { return };
    let Some(view) = r.profile.club.as_mut() else { return };
    let (id, ask) = (view.id, view.ask);
    let Some(m) = view.me.as_mut().filter(|m| m.user == user && !m.busy && m.state == "join") else { return };
    m.busy = true;
    cx.notify();
    let users: Vec<i64> = r.accounts().iter().filter_map(|a| Some(a.user_id).filter(|u| *u > 0)).collect();
    let rx = link.typed::<bk_base::reply::CommunityInfo>(Cmd::GameCommunity { action: "join".into(), group_id: id as i64, id: app.to_string() });
    answer(rx, cx, move |r, result, cx| {
        let Some(view) = r.profile.club.as_mut().filter(|c| c.ask == ask) else { return };
        if let Some(m) = view.me.as_mut().filter(|m| m.user == user) {
            m.busy = false;
            if let Ok(Ok(v)) = &result {
                m.state = v.state.clone();
            }
        }
        let state = view.me.as_ref().map(|m| m.state.clone()).unwrap_or_default();
        r.toast = Some(match result {
            Ok(Ok(_)) if state == "member" => (r.tr("club.joined"), "ok".into()),
            Ok(Ok(_)) if state == "pending" => (r.tr("club.requested"), "ok".into()),
            Ok(Ok(_)) => (r.tr("gp.communityError"), "bad".into()),
            Ok(Err(e)) => (e.to_string(), "bad".into()),
            Err(_) => (r.tr("gp.communityError"), "bad".into()),
        });
        cx.notify();
        // Your accounts in it, read again with the one just in.
        if state == "member" {
            roblox::club_forget(user);
            let rx = crate::requests::club_mine(id, users);
            answer(rx, cx, move |r, mine, cx| {
                if let (Ok(mine), Some(view)) = (mine, r.profile.club.as_mut().filter(|c| c.ask == ask)) {
                    view.mine = Some(mine);
                    cx.notify();
                }
            });
        }
    });
}

/// Makes the community open the account's primary one, or stops (Roblox's Make Primary / Remove Primary).
pub(super) fn primary_move(r: &mut Root, on: bool, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let Some(view) = r.profile.club.as_mut() else { return };
    let (id, ask) = (view.id, view.ask);
    let Some(m) = view.me.as_mut().filter(|m| m.user == user && !m.busy) else { return };
    m.busy = true;
    cx.notify();
    let rx = crate::requests::set_primary_club(cookie, on.then_some(id));
    reply(rx, cx, move |r, got, cx| {
        if let Some(m) = r.profile.club.as_mut().filter(|c| c.ask == ask).and_then(|c| c.me.as_mut().filter(|m| m.user == user)) {
            m.busy = false;
            if got.is_ok() {
                m.primary = Some(on);
            }
        }
        r.toast = Some(match got {
            Ok(()) => (r.tr(if on { "club.primarySet" } else { "club.primaryOff" }), "ok".into()),
            Err(why) => (r.i18n.tv("blk.failed", &[("why", crate::net::why_words(&r.i18n, &why).as_str())]), "bad".into()),
        });
        cx.notify();
    });
}

/// The community page's own buttons for the account looked through, where Roblox's page has them: Join (or Request
/// to join, or the request waiting), and for a member Make primary (Primary: click to stop).
pub(super) fn club_actions(root: &Root, view: &ClubView, cx: &mut Context<Root>) -> Option<Div> {
    let (_, user, _) = friends::signed(root)?;
    let m = view.me.as_ref().filter(|m| m.user == user)?;
    let row = div().flex_none().flex().items_center().gap(px(8.));
    let join = match m.state.as_str() {
        "join" => Some(
            Button::new("club-join", root.tr(if m.approval { "gp.communityRequest" } else { "gp.communityJoin" }))
                .primary()
                .small()
                .icon("plus")
                .disabled(m.busy)
                .on_click(cx.listener(|r, _, _, cx| join_club(r, cx)))
                .into_any_element(),
        ),
        "pending" => Some(badge(root.tr("gp.communityPending"), Tone::Warn).into_any_element()),
        _ => None,
    };
    let primary = matches!(m.state.as_str(), "member" | "owner").then_some(m.primary).flatten().map(|on| {
        Button::new("club-primary", root.tr(if on { "club.isPrimary" } else { "club.primary" }))
            .small()
            .quiet()
            .icon(if on { "check" } else { "star" })
            .disabled(m.busy)
            .tip(root.tr(if on { "club.unprimaryTip" } else { "club.primaryTip" }))
            .on_click(cx.listener(move |r, _, _, cx| primary_move(r, !on, cx)))
            .into_any_element()
    });
    (join.is_some() || primary.is_some()).then(|| row.children(join).children(primary))
}

/// The communities a search found (the Roblox tab's search, as Roblox's Search › Communities lists them), as the
/// profile's Communities shelf draws its cards: the icon, the name with Roblox's verified mark, the members and its words.
pub fn club_hits(root: &Root, hits: &[roblox::ClubHit], inner: f32, cx: &mut Context<Root>) -> Div {
    club_cards(root, hits, inner, false, cx)
}

/// `club_hits`; `listed`: a press opens the community in the Communities list (an ally of the one open there).
pub(super) fn club_cards(root: &Root, hits: &[roblox::ClubHit], inner: f32, listed: bool, cx: &mut Context<Root>) -> Div {
    let (_, card_w) = grid_fit(inner, 360., GRID_GAP);
    div().flex().flex_wrap().gap(px(GRID_GAP)).children(hits.iter().map(|h| {
        let (id, name) = (h.id, h.name.clone());
        let pic = (!h.pic.is_empty()).then(|| images::pic_sq(&h.pic, 44., cx)).flatten();
        let about = h.about.split_whitespace().collect::<Vec<_>>().join(" ");
        block_card(("club-hit", id as usize))
            .w(px(card_w))
            .h(px(68.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .cursor_pointer()
            .on_click(cx.listener(move |r, _, _, cx| if listed {
                open_club(r, id, name.clone(), true, cx);
                cx.notify();
            } else {
                show_club(r, id, name.clone(), cx);
            }))
            .child(div().size(px(44.)).flex_none().rounded(px(R_M)).bg(c(RAISED_2)).overflow_hidden().map(|d| match pic {
                Some(f) => d.child(img(f).size_full().object_fit(ObjectFit::Cover)),
                None => d.flex().items_center().justify_center().child(icon("users", 18., c(MUTED))),
            }))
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
                            .items_center()
                            .gap(px(4.))
                            .min_w_0()
                            .child(div().min_w_0().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).truncate().child(h.name.clone()))
                            .when(h.verified, |d| d.child(icon("creatorVerified", 14., rgb(0x335fff).into()))),
                    )
                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).truncate().child(if about.is_empty() {
                        root.i18n.tv("pf.members", &[("n", &thousands(h.members))])
                    } else {
                        format!("{}, {}", root.i18n.tv("pf.members", &[("n", &thousands(h.members))]), about)
                    })),
            )
            .child(icon("chevronRight", 14., c(DIM)))
            .into_any_element()
    }))
}

pub(super) fn ask_club_friends(root: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(root) else { return };
    let Some(view) = root.profile.club.as_mut().filter(|c| !c.friends.as_ref().is_some_and(|f| f.0 == user)) else { return };
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_CLUB_MEMBER").is_ok() {
        view.friends = Some((user, Some(Ok(vec![Friend {
            id: 202, name: "kiwi_runner".into(), display: "Kiwi".into(), ..Default::default()
        }]))));
        cx.notify();
        return;
    }
    if cookie.is_empty() {
        return;
    }
    let (id, ask) = (view.id, view.ask);
    view.friends = Some((user, None));
    let rx = crate::requests::club_friends(id, user, cookie);
    reply(rx, cx, move |r, got, cx| {
        if let Some(f) = r.profile.club.as_mut().filter(|c| c.ask == ask)
            .and_then(|c| c.friends.as_mut().filter(|f| f.0 == user))
        {
            f.1 = Some(got);
            cx.notify();
        }
    });
}

/// Joins the community with each account in `queue` (its id in the app, its Roblox id), one after another with a
/// pause between, as friend requests are sent: a check Roblox asks for is solved in Bloxkeep's window before the next.
/// Stops at the first refusal (or a check closed unsolved), and the rest stay as they were.
pub(super) fn join_clubs(root: &mut Root, id: i64, queue: Vec<(String, i64)>, cx: &mut Context<Root>) {
    let queue: Vec<(String, i64)> = queue.into_iter().filter(|(_, user)| !root.profile.joining_clubs.contains(&(id, *user))).collect();
    if queue.is_empty() || root.link.is_none() {
        return;
    }
    root.profile.joining_clubs.extend(queue.iter().map(|(_, user)| (id, *user)));
    join_next(root, id, queue.into(), cx);
    cx.notify();
}

pub(super) fn join_next(root: &mut Root, id: i64, mut queue: std::collections::VecDeque<(String, i64)>, cx: &mut Context<Root>) {
    let Some(link) = root.link.clone() else { return };
    let Some((account, user)) = queue.pop_front() else { return };
    let rx = link.typed::<bk_base::reply::CommunityInfo>(Cmd::GameCommunity { action: "join".into(), group_id: id as i64, id: account.to_string() });
    answer(rx, cx, move |r, result, cx| {
        r.profile.joining_clubs.remove(&(id, user));
        let state = match &result {
            Ok(Ok(v)) => v.state.clone(),
            _ => String::new(),
        };
        if let Some(m) = r.profile.club.as_mut().filter(|c| c.id == id).and_then(|c| c.me.as_mut()).filter(|m| m.user == user) {
            if !state.is_empty() {
                m.state = state.clone();
            }
        }
        let go_on = match result {
            Ok(Ok(_)) if state == "member" => {
                roblox::club_forget(user);
                true
            }
            Ok(Ok(_)) if state == "pending" => {
                r.profile.sent_clubs.insert((id, user));
                true
            }
            Ok(Ok(_)) => {
                r.toast = Some((r.tr("gp.communityError"), "bad".into()));
                false
            }
            Ok(Err(e)) => {
                r.toast = Some((e.to_string(), "bad".into()));
                false
            }
            Err(_) => {
                r.toast = Some((r.tr("gp.communityError"), "bad".into()));
                false
            }
        };
        if !go_on {
            for (_, rest) in &queue {
                r.profile.joining_clubs.remove(&(id, *rest));
            }
            queue.clear();
        }
        // Your accounts in it, read again with the one just in.
        if state == "member" {
            let users: Vec<i64> = r.accounts().iter().filter_map(|a| Some(a.user_id).filter(|u| *u > 0)).collect();
            let rx = crate::requests::club_mine(id, users);
            answer(rx, cx, move |r, mine, cx| {
                if let (Ok(mine), Some(view)) = (mine, r.profile.club.as_mut().filter(|c| c.id == id)) {
                    view.mine = Some(mine);
                    cx.notify();
                }
            });
        }
        if queue.is_empty() {
            if go_on {
                r.toast = Some((r.tr(if state == "pending" { "club.requested" } else { "club.joined" }), "ok".into()));
            }
        } else {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(1500)).await;
                let _ = this.update(cx, |r, cx| join_next(r, id, queue, cx));
            })
            .detach();
        }
        cx.notify();
    });
}

pub(super) fn leave_club(root: &mut Root, id: i64, user: i64, account: &str, cx: &mut Context<Root>) {
    let Some(link) = root.link.clone() else { return };
    if !root.profile.leaving_clubs.insert((id, user)) {
        return;
    }
    let rx = link.typed::<bk_base::reply::CommunityInfo>(Cmd::GameCommunity { action: "leave".into(), group_id: id as i64, id: account.to_string() });
    answer(rx, cx, move |r, result, cx| {
        r.profile.leaving_clubs.remove(&(id, user));
        match result {
            Ok(Ok(data)) if matches!(data.state.as_str(), "join" | "pending") => {
                roblox::club_left(id, user);
                r.tabs.club_left(id, user);
                if r.profile.of == user {
                    if let Some(Ok(p)) = &mut r.profile.got {
                        p.groups.retain(|g| g.id != id);
                    }
                    if r.profile.loading {
                        load(r, cx);
                    }
                }
                if let Some((_, Some(Ok(p)))) = r.profile.person.as_mut().filter(|p| p.0 == user) {
                    p.groups.retain(|g| g.id != id);
                }
                if let Some(view) = r.profile.club.as_mut().filter(|c| c.id == id) {
                    if let Some((_, Some(Ok(list)))) = &mut view.friends {
                        list.retain(|f| f.id != user);
                    }
                    if let Some(members) = &mut view.mine {
                        members.retain(|(u, _)| *u != user);
                    } else {
                        let (name, listed) = (view.name.clone(), view.listed);
                        open_club(r, id, name, listed, cx);
                    }
                }
                r.toast = Some((r.tr("club.left"), "ok".into()));
            }
            Ok(Err(e)) => r.toast = Some((e.to_string(), "bad".into())),
            _ => r.toast = Some((r.tr("gp.communityError"), "bad".into())),
        }
        cx.notify();
    });
    cx.notify();
}

pub(super) fn club_friends(root: &Root, view: &ClubView, cx: &mut Context<Root>) -> Option<Div> {
    let (_, user, _) = friends::signed(root)?;
    let got = view.friends.as_ref().filter(|f| f.0 == user).and_then(|f| f.1.as_ref());
    let count = got.and_then(|r| r.as_ref().ok()).map(Vec::len);
    let body = match got {
        None => empty_note(root.tr("av.reading")).into_any_element(),
        Some(Err(_)) => div().flex().items_center().gap(px(8.))
            .child(empty_note(root.tr("club.friendsError")))
            .child(Button::new("club-friends-retry", root.tr("srv.retry")).small().on_click(cx.listener(|r, _, _, cx| {
                if let Some(view) = &mut r.profile.club {
                    view.friends = None;
                }
                ask_club_friends(r, cx);
                cx.notify();
            }))).into_any_element(),
        Some(Ok(list)) if list.is_empty() => empty_note(root.tr("club.friendsNone")).into_any_element(),
        Some(Ok(list)) => div().flex().flex_wrap().gap(px(8.)).children(list.iter().map(|f| {
            let face = (!f.face.is_empty()).then(|| images::pic_sq(&f.face, 24., cx)).flatten();
            let initial = f.display.chars().next().unwrap_or('?').to_uppercase().to_string();
            div().flex().items_center().gap(px(8.)).min_h(px(34.)).px(px(10.)).py(px(4.))
                .rounded(px(R_M)).bg(ca(WHITE, 0.04)).border_1().border_color(c(LINE))
                .child(
                    div().relative().size(px(24.)).flex_none().rounded_full().overflow_hidden().bg(c(RAISED_2))
                        .flex().items_center().justify_center().text_size(px(T_S)).child(initial)
                        .when_some(face, |d, pic| d.child(img(pic).absolute().inset_0().size_full())),
                )
                .child(div().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).child(f.display.clone()))
                .when(!f.name.is_empty() && f.name != f.display, |d| {
                    d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(format!("@{}", f.name)))
                })
        })).into_any_element(),
    };
    Some(div().flex().flex_col().gap(px(12.)).child(section_head(root.tr("club.friends"), count)).child(body))
}

/// A game's own colour for its letter tile, from its place ID (the vault faces' colours, lock.rs, with indigo for
/// their red, which says trouble here).
pub(super) fn letter_colour(place: i64) -> u32 {
    const COLORS: [u32; 8] = [0x2563eb, 0x15803d, 0xb45309, 0x4f46e5, 0x7c3aed, 0x0e7490, 0xbe185d, 0x0f766e];
    let mut h = place.unsigned_abs().wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h ^= h >> 29;
    COLORS[(h % 8) as usize]
}

/// Games as a board of their wide pictures (the Games tab's board, games.rs): the picture, the name, how often it was
/// played. A press opens the game's page here. `inner` is the width the board has.
pub(super) fn game_tiles(root: &Root, games: &[roblox::ClubGame], inner: f32, key: &'static str, cx: &mut Context<Root>) -> Vec<AnyElement> {
    game_board(root, games, inner, key, false, cx)
}

/// `game_tiles`; `locked`: games that aren't public (a community's private ones), each with a lock on its picture and
/// no press (they have no game page to open).
pub(super) fn game_board(root: &Root, games: &[roblox::ClubGame], inner: f32, key: &'static str, locked: bool, cx: &mut Context<Root>) -> Vec<AnyElement> {
    const PADT: f32 = 6.;
    const GAPT: f32 = 6.;
    if games.is_empty() {
        return Vec::new();
    }
    let outer = inner + 2. * PADT;
    let cols = ((outer + GAPT) / (232. + 2. * PADT + GAPT)).floor().max(2.);
    let w = ((outer - GAPT * (cols - 1.)) / cols).floor();
    let art_h = ((w - 2. * PADT) * 9. / 16.).round();
    let tiles: Vec<AnyElement> = games
        .iter()
        .enumerate()
        .map(|(n, g)| {
            let (place, name) = (g.place, g.name.clone());
            // Its wide picture at the size it is drawn; a game with none (Roblox's grey stand-in is left out by
            // roblox.rs) shows its icon on the block, else its name; one that couldn't be had says so, quietly.
            let art_w = w - 2. * PADT;
            let wide = !g.cover.is_empty();
            let pic = if wide { images::pic_pair(&g.cover, art_w, art_h, cx) } else { (!g.pic.is_empty()).then(|| images::pic_pair(&g.pic, art_h * 0.6, art_h * 0.6, cx)).flatten() };
            let lost = { let u = if wide { &g.cover } else { &g.pic }; !u.is_empty() && images::failed(u, cx) };
            let lost_text = root.tr("news.noPicture");
            hot((key, n))
                .w(px(w))
                .flex_none()
                .p(px(PADT))
                .flex()
                .flex_col()
                .rounded(px(R_L + 4.))
                // (Where the panel is clear over the theme's picture, the name and the figures stand on the tile.)
                .when(crate::theme::glass_blocks(), |d| d.tones(c(RAISED), c(RAISED_2)))
                .map(|d| if locked {
                    if crate::theme::glass_blocks() { d } else { d.tones(ca(WHITE, 0.), ca(WHITE, 0.)) }
                } else {
                    d.cursor_pointer().lift(2.).on_click(cx.listener(move |r, _, _, cx| {
                        open_game(r, place, &name);
                        cx.notify();
                    }))
                })
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(art_h))
                        .flex_none()
                        .rounded(px(R_L))
                        .overflow_hidden()
                        .bg(c(RAISED))
                        .border_1()
                        .border_color(c(LINE))
                        .flex()
                        .items_center()
                        .justify_center()
                        .map(|d| match pic {
                            Some((src, key)) if wide => d.child(fade_in(img(src).size_full().rounded(px(R_L)).object_fit(ObjectFit::Cover), &key)),
                            Some((src, key)) => d.child(fade_in(img(src).size(px(art_h * 0.6)).rounded(px(R_M)).object_fit(ObjectFit::Cover), &key)),
                            None if lost => d.gap(px(6.)).text_size(px(T_S)).text_color(c(MUTED)).child(icon("image", 13., c(MUTED))).child(lost_text),
                            // No picture at all (old games Roblox has none for): its letter on a colour of its own,
                            // the same one every time, as a vault's face, so it reads as the game's tile and not as a
                            // picture that broke (review 3e.1: grey letters on grey looked like failed thumbnails).
                            // Its whole name on the block, not its first letter: two games starting with "T" side by
                            // side looked like one shown twice (review 3e.2).
                            None => {
                                let col = letter_colour(place);
                                d.bg(tinted(RAISED, col, 0.3))
                                    .border_color(ca(col, 0.35))
                                    .flex_col()
                                    .gap(px(8.))
                                    .px(px(18.))
                                    .child(icon("gamepad", 22., mix(c(col), c(WHITE), 0.45)))
                                    .child(div().max_h(px(44.)).overflow_hidden().text_center().text_size(px(T_L)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(mix(c(col), c(WHITE), 0.6)).child(g.name.clone()))
                            }
                        })
                        .when(locked, |d| {
                            d.child(div().absolute().top(px(8.)).left(px(8.)).size(px(26.)).rounded(px(R_S)).bg(c(PANEL)).border_1().border_color(c(LINE)).flex().items_center().justify_center().child(icon("lock", 13., c(TEXT_2))))
                        }),
                )
                .child(div().mt(px(8.)).h(px(18.)).flex_none().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).line_height(px(18.)).truncate().child(g.name.clone()))
                .child(div().mt(px(3.)).h(px(15.)).flex_none().text_size(px(T_S)).line_height(px(15.)).text_color(c(MUTED)).font_features(tnum()).child(root.i18n.tv("club.visits", &[("n", &thousands(g.visits))])))
                .into_any_element()
        })
        .collect();
    // One thing for the shelf it stands on: the board, its pictures in line with the shelf's title.
    vec![div().ml(px(-PADT)).w(px(outer)).flex_none().flex().flex_wrap().gap(px(GAPT)).children(tiles).into_any_element()]
}

/// BLOXKEEP_SHOT_CLUB=34216693: a hidden shot's profile opens on that community; BLOXKEEP_SHOT_FOLK=followers: on
/// that list.
#[cfg(feature = "shot")]
pub fn shot_club(r: &mut Root, cx: &mut Context<Root>) {
    if let (None, Ok(which), true) = (&r.profile.folk, std::env::var("BLOXKEEP_SHOT_FOLK"), friends::signed(r).is_some()) {
        let of = r.profile.of;
        open_folk(r, match which.as_str() {
            "followings" => "followings",
            "friends" => "friends",
            _ => "followers",
        }, of, cx);
    }
    if let (None, Some(id)) = (&r.profile.club, std::env::var("BLOXKEEP_SHOT_CLUB").ok().and_then(|v| v.parse().ok())) {
        if let Some(member) = std::env::var("BLOXKEEP_SHOT_CLUB_MEMBER").ok().and_then(|v| v.parse::<i64>().ok()) {
            let name = "Example Community".to_string();
            r.profile.club = Some(ClubView {
                id,
                ask: crate::pages::avatar::ticket(),
                name: name.clone(),
                got: Some(Ok(Club { name, members: 84, rest: true, ..Default::default() })),
                mine: Some(vec![(member, "Member".into())]),
                friends: None,
                me: None,
                listed: false,
                more: ClubMore::default(),
            });
        } else {
            open_club(r, id, String::new(), false, cx);
        }
    }
    if let (None, Some(id)) = (&r.profile.person, std::env::var("BLOXKEEP_SHOT_PERSON").ok().and_then(|v| v.parse().ok())) {
        open_person(r, id, cx);
    }
}

/// A community's page, as Roblox's own has it: its head (icon, name, owner, when it was made, members, Join), then
/// About (its words, its members a role at a time, the account's own role and what it may do there, the app's
/// accounts in it and the account's friends), Store, Experiences (its games, the ones not public too) and Affiliates.
pub(super) fn club_page(root: &Root, view: &ClubView, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let id = view.id;
    let inner = width - 2. * (PAGE_X);
    let club = match &view.got {
        None => return waiting_page(inner, (inner * 456. / 1440.).round().min(260.) + 104.),
        Some(Err(why)) => {
            let (name, listed) = (view.name.clone(), view.listed);
            return friends::blank(
                "alert",
                root.i18n.tv("club.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]),
                Some(Button::new("club-retry", root.tr("fr.retry")).icon("refresh").on_click(cx.listener(move |r, _, _, cx| {
                    open_club(r, id, name.clone(), listed, cx);
                    cx.notify();
                }))),
            )
            .into_any_element();
        }
        Some(Ok(c)) => c,
    };
    let more = &view.more;
    let pic = (!club.pic.is_empty()).then(|| images::pic_sq(&club.pic, 72., cx)).flatten();
    let mut facts: Vec<String> = Vec::new();
    if !club.owner.is_empty() {
        facts.push(root.i18n.tv("club.by", &[("name", &format!("@{}", club.owner))]));
    }
    if club.created > 0 {
        facts.push(root.i18n.tv("club.since", &[("d", &day(&crate::time::iso(club.created)))]));
    }
    // (How many are in it stands on its own at the right, over Join, as Roblox's page has it.)
    let count = div()
        .flex_none()
        .flex()
        .flex_col()
        .items_end()
        .child(div().text_size(px(T_FIG)).font_weight(FontWeight::BOLD).font_features(tnum()).child(thousands(club.members)))
        .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("club.members")));
    // Its cover photo over the top, where it has one (Roblox's community page has it so), the icon standing over its
    // lower edge.
    let has_cover = !club.cover.is_empty();
    let cover_h = (inner * 456. / 1440.).round().min(260.);
    let cover = has_cover.then(|| images::pic_pair(&club.cover, inner, cover_h, cx)).flatten();
    let head = div()
        .p(px(16.))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(16.))
        .child(
            div()
                .relative()
                .size(px(72.))
                .flex_none()
                .rounded(px(R_L))
                .bg(c(RAISED_2))
                .overflow_hidden()
                .when(has_cover, |d| d.top(px(-40.)).mb(px(-40.)).border_2().border_color(c(PANEL)))
                .when_some(pic, |d, f| d.child(img(f).absolute().inset_0().size_full().object_fit(ObjectFit::Cover))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .min_w_0()
                        .child(div().min_w_0().text_size(px(T_FIG)).font_weight(FontWeight::BOLD).truncate().child(club.name.clone()))
                        .when(club.verified, |d| d.child(icon("creatorVerified", 18., rgb(0x335fff).into()))),
                )
                .child(div().text_size(px(T_M)).text_color(c(MUTED)).truncate().child(facts.join(", "))),
        )
        .child(count)
        .children(club_actions(root, view, cx))
        .child(IconButton::new("club-open", "external").size(H_M).tip(root.tr("shop.open")).on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenRobloxPage { kind: "group".into(), id: id.to_string() }))));
    let who = surface()
        .overflow_hidden()
        .flex()
        .flex_col()
        .when(has_cover, |d| {
            d.child(div().w_full().h(px(cover_h)).flex_none().overflow_hidden().bg(c(RAISED_2)).when_some(cover, |d, (src, key)| d.child(fade_in(img(src).size_full().object_fit(ObjectFit::Cover), &key))))
        })
        .child(head);

    // The tabs, as Roblox's page has them.
    let tabs = div().relative().flex().flex_wrap().gap(px(6.)).child(flow_from("club-tabs")).children(
        [("club.tab.about", None), ("club.tab.store", None), ("club.tab.games", Some(club.games.len() + club.hidden.len())), ("club.tab.allies", match &more.allies {
            Some(Some(Ok((_, n)))) => Some(*n as usize),
            _ => None,
        })]
        .into_iter()
        .enumerate()
        .map(|(i, (key, count))| {
            let on = more.tab as usize == i;
            // The app's chip, the one shown filled yellow as every other row of tabs (a ring was a look of its own).
            crate::kit::chip(("club-tab", i), on)
                .px(px(12.))
                .child(root.tr(key))
                .when_some(count.filter(|n| *n > 0), |d, n| d.child(crate::kit::chip_count(n, on)))
                .on_click(cx.listener(move |r, _, _, cx| club_tab(r, i as u8, cx)))
        }),
    ).child(flow_to());

    let body: Vec<AnyElement> = match more.tab {
        1 => vec![club_store(root, more, inner, cx)],
        2 => club_games(root, club, inner, cx),
        3 => vec![club_allies(root, more, view.listed, inner, cx)],
        _ => club_about(root, view, club, inner, cx),
    };

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            crate::scrolled::body("club-body",
                div()
                    .px(px(PAGE_X))
                    .pb(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(who)
                    .child(tabs)
                    .children(body),
            ),
        )
        .into_any_element()
}

/// The community opened in the Communities list, its page `width` wide (nothing while none is).
pub fn listed_club(root: &Root, width: f32, cx: &mut Context<Root>) -> AnyElement {
    match root.profile.club.as_ref().filter(|c| c.listed) {
        Some(view) => club_page(root, view, width, cx),
        None => div().into_any_element(),
    }
}

/// The About tab: the community's words and shout, its members, the account's role there, the app's accounts in it and
/// the account's friends in it.
pub(super) fn club_about(root: &Root, view: &ClubView, club: &Club, inner: f32, cx: &mut Context<Root>) -> Vec<AnyElement> {
    let id = view.id;
    let title = |key: &str| club_title(root.tr(key));
    // (Each part in a block of its own, as Roblox's page has them; the members' row the width inside one.)
    let inner = inner - 32.;
    let mut out: Vec<AnyElement> = Vec::new();
    out.push(
        club_block()
            .gap(px(10.))
            .child(title("club.desc"))
            .child(if club.about.is_empty() {
                div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("club.descNone"))
            } else {
                div().text_size(px(T_M)).text_color(c(TEXT_2)).line_height(px(21.)).child(club.about.clone())
            })
            .when(!club.shout.is_empty(), |d| d.child(div().px(px(12.)).py(px(8.)).rounded(px(R_M)).bg(c(INSET)).text_size(px(T_M)).text_color(c(TEXT)).line_height(px(20.)).child(club.shout.clone())))
            .into_any_element(),
    );
    if !club.roles.is_empty() {
        out.push(club_members(root, &view.more, club, inner, cx));
    }
    out.extend(club_role(root, &view.more, inner).map(|e| crate::kit::arrive("pf-club-role", e).into_any_element()));
    out.extend(club_manage(root, &view.more, cx).map(|e| crate::kit::arrive("pf-club-manage", e).into_any_element()));

    let mine: AnyElement = match &view.mine {
        None => div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("av.reading")).into_any_element(),
        Some(l) if l.is_empty() => div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("club.mineNone")).into_any_element(),
        Some(l) => div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(l.iter().filter_map(|&(user, ref role)| {
                let account = root.accounts().iter().find(|a| a.user_id == user)?;
                let name = super::super::accounts::label(account);
                let id_in_app = super::super::accounts::id_of(account);
                let can_leave = root.link.is_some()
                    && super::super::tabs::can_open_account(account)
                    && account.realm.is_empty()
                    && club.owner_id != user;
                let busy = root.profile.leaving_clubs.contains(&(id, user));
                let action = can_leave.then(|| {
                    let community = club.name.clone();
                    let name = name.clone();
                    Button::new(("club-leave", user as usize), root.tr(if busy { "club.leaving" } else { "club.leave" }))
                        .small()
                        .disabled(busy)
                        .on_click(cx.listener(move |r, _, window, cx| {
                            let message = r.i18n.tv("club.leaveConfirm", &[("account", &name), ("community", &community)]);
                            let account = id_in_app.clone();
                            r.confirm(r.tr("gp.communityLeave"), message, r.tr("club.leave"), true, None, window, cx, move |r, cx| {
                                leave_club(r, id, user, &account, cx);
                            });
                        }))
                });
                Some(div()
                    .min_h(px(34.))
                    .px(px(12.))
                    .py(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(R_M))
                    .bg(ca(WHITE, 0.04))
                    .border_1()
                    .border_color(c(LINE))
                    .child(super::super::accounts::avatar(account, 24., RAISED, cx))
                    .child(div().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).child(name))
                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(role.clone()))
                    .when_some(action, |d, b| d.child(b)))
            }))
            .into_any_element(),
    };
    // The accounts not in it yet (signed in to roblox.com), each with Join, and all of them at once.
    let outside: Vec<&AccountDto> = match &view.mine {
        Some(l) => friends::able_ref(root)
            .into_iter()
            .filter(|a| {
                let user = a.user_id;
                !l.iter().any(|(u, _)| *u == user) && club.owner_id != user && super::super::tabs::can_open_account(a)
            })
            .collect(),
        None => Vec::new(),
    };
    let free: Vec<(String, i64)> = outside
        .iter()
        .map(|a| (super::super::accounts::id_of(a), a.user_id))
        .filter(|(_, user)| !root.profile.sent_clubs.contains(&(id, *user)) && !root.profile.joining_clubs.contains(&(id, *user)))
        .collect();
    let joining_any = outside.iter().any(|a| root.profile.joining_clubs.contains(&(id, a.user_id)));
    let others = (!outside.is_empty() && root.link.is_some()).then(|| {
        let head = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().flex_1().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("club.outside")))
            .when(free.len() > 1, |d| {
                let all = free.clone();
                d.child(
                    Button::new("club-join-all", root.i18n.tv("club.joinAll", &[("n", &free.len().to_string())]))
                        .small()
                        .icon("plus")
                        .disabled(joining_any)
                        .on_click(cx.listener(move |r, _, _, cx| join_clubs(r, id, all.clone(), cx))),
                )
            });
        let chips = div().flex().flex_wrap().gap(px(8.)).children(outside.iter().map(|account| {
            let user = account.user_id;
            let name = super::super::accounts::label(account);
            let id_in_app = super::super::accounts::id_of(account);
            let joining = root.profile.joining_clubs.contains(&(id, user));
            let sent = root.profile.sent_clubs.contains(&(id, user));
            let action: AnyElement = if sent {
                badge(root.tr("gp.communityPending"), Tone::Warn).into_any_element()
            } else {
                Button::new(("club-join-one", user as usize), root.tr(if joining { "club.joining" } else { "club.join" }))
                    .small()
                    .disabled(joining)
                    .on_click(cx.listener(move |r, _, _, cx| join_clubs(r, id, vec![(id_in_app.clone(), user)], cx)))
                    .into_any_element()
            };
            div()
                .min_h(px(34.))
                .px(px(12.))
                .py(px(4.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(R_M))
                .border_1()
                .border_color(c(LINE))
                .child(super::super::accounts::avatar(account, 24., RAISED, cx))
                .child(div().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT_2)).child(name))
                .child(action)
        }));
        div().pt(px(6.)).flex().flex_col().gap(px(8.)).child(head).child(chips)
    });
    out.push(club_block().child(title("club.mine")).child(mine).children(others).into_any_element());
    out.extend(club_friends(root, view, cx).map(|d| club_block().child(d).into_any_element()));
    out
}

/// A part of a community's page: a block with its title and what it holds.
pub(super) fn club_block() -> Div {
    surface().p(px(16.)).flex().flex_col().gap(px(12.))
}

pub(super) fn club_title(words: String) -> Div {
    div().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).child(words)
}

/// Roblox's Members, as its page has them: the title with how many are in it, the role picked (a list of the roles,
/// each with how many hold it) and which ten of how many are shown, a row of ten faces (a press opens their profile),
/// and the page's number between the pages before and after.
pub(super) fn club_members(root: &Root, more: &ClubMore, club: &Club, inner: f32, cx: &mut Context<Root>) -> AnyElement {
    let role = club.roles.iter().find(|x| x.id == more.role).or(club.roles.last());
    let open = more.roles_open;
    let words = role.map(|x| format!("{} ({})", x.name, thousands(x.members))).unwrap_or_default();
    let mut picker = div().relative().flex_none().child(
        tool("club-role", None, open).child(div().max_w(px(240.)).truncate().child(words)).child(tool_chev()).on_click(cx.listener(|r, _, _, cx| {
            if let Some(v) = r.profile.club.as_mut() {
                v.more.roles_open = !v.more.roles_open;
            }
            cx.notify();
        })),
    );
    if super::super::accounts::pop_alive("club-role", open) {
        let mut rows = div().id("club-role-list").max_h(px(300.)).overflow_y_scroll().flex().flex_col();
        for (i, x) in club.roles.iter().enumerate() {
            let (on, rid) = (Some(x.id) == role.map(|r| r.id), x.id);
            rows = rows.child(
                menu_row(("club-role-row", i))
                    .flex_none()
                    .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                    .child(div().min_w_0().flex_1().truncate().child(x.name.clone()))
                    .child(div().flex_none().text_size(px(T_S)).text_color(glass_quiet()).font_features(tnum()).child(thousands(x.members)))
                    .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        if let Some(v) = r.profile.club.as_mut() {
                            v.more.roles_open = false;
                            if v.more.role != rid {
                                v.more.role = rid;
                                v.more.members = None;
                            }
                        }
                        club_more(r, cx);
                        cx.notify();
                    })),
            );
        }
        let panel = div()
            .id("club-role-box")
            .occlude()
            .w(px(280.))
            .p(px(6.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .on_mouse_down_out(cx.listener(|r, _, _, cx| {
                if let Some(v) = r.profile.club.as_mut().filter(|v| v.more.roles_open) {
                    v.more.roles_open = false;
                    cx.notify();
                }
            }))
            .child(rows);
        picker = picker.child(popup(PopAt::BelowLeft(TOOL_H + 4.), "club-role-pop", open, panel));
    }

    let got = more.members.as_ref().and_then(|m| m.as_ref());
    let (prev, next, shown) = match got {
        Some(Ok((list, prev, next))) => (prev.clone(), next.clone(), list.len()),
        _ => (String::new(), String::new(), 0),
    };
    let page = more.page;
    let total = role.map(|x| x.members).unwrap_or(0).max((page * 10 + shown) as i64);
    let showing = (shown > 0).then(|| {
        div().flex_none().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(root.i18n.tv("club.showing", &[("a", &thousands((page * 10 + 1) as i64)), ("b", &thousands((page * 10 + shown) as i64)), ("n", &thousands(total))]))
    });
    let head = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(div().flex().items_center().gap(px(8.)).child(club_title(root.tr("club.members"))).child(badge(thousands(club.members), Tone::Muted)))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.))
                .child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("club.role")))
                .child(picker)
                .child(div().flex_1())
                .children(showing),
        );

    // A row of ten faces as Roblox's page has them: small, their names under them.
    const FACE_W: f32 = 72.;
    let body: AnyElement = match got {
        None => {
            let fit = ((inner - 12. + 4.) / (FACE_W + 4.)).floor().clamp(1., 10.);
            let gap = if fit >= 2. { ((inner - 12. - fit * FACE_W) / (fit - 1.)).floor().clamp(4., 40.) } else { 4. };
            waiting_rows(fit as usize, FACE_W, 88., gap)
        }
        Some(Err(why)) => club_failed(root, "club-members-retry", "club.membersFailed", why, |r, cx| ask_members(r, String::new(), 0, cx), cx),
        Some(Ok((list, _, _))) if list.is_empty() => div().h(px(80.)).flex().child(empty_note(root.tr("club.membersNone"))).into_any_element(),
        Some(Ok((list, _, _))) => {
            // (As many to a row as fit, ten at most: the gaps share what is left, so a full row reaches both edges.)
            // (A few pixels kept back: the scroll bar's lane and rounding must not push the last one down a row.)
            let room = inner - 12.;
            let fit = ((room + 4.) / (FACE_W + 4.)).floor().clamp(1., 10.);
            // (Ten that don't fit one row share the rows evenly: five and five, not nine and one.)
            let cols = (10. / (10. / fit).ceil()).ceil();
            let gap = if cols >= 2. { ((room - cols * FACE_W) / (cols - 1.)).floor().clamp(4., 40.) } else { 4. };
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(gap))
                .gap_y(px(12.))
                .children(list.iter().enumerate().map(|(n, f)| {
                    let user = f.id;
                    let face = (!f.face.is_empty()).then(|| images::pic_sq(&f.face, 48., cx)).flatten();
                    let initial = f.display.chars().next().unwrap_or('?').to_uppercase().to_string();
                    // (Its menu for an account that may manage members; not on the account itself.)
                    let menu = (friends::signed(root).is_some_and(|s| s.1 != user)).then(|| member_menu(root, more, club, user, cx)).flatten();
                    hot(("club-member", n))
                        .relative()
                        .children(menu)
                        .w(px(FACE_W))
                        .py(px(8.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(6.))
                        .rounded(px(R_M))
                        .cursor_pointer()
                        .tones(ca(WHITE, 0.), ca(WHITE, 0.06))
                        .on_click(cx.listener(move |r, _, _, cx| {
                            open_person(r, user, cx);
                            cx.notify();
                        }))
                        .child(
                            div().relative().size(px(48.)).flex_none().rounded_full().overflow_hidden().bg(c(RAISED_2))
                                .flex().items_center().justify_center().text_size(px(T_M)).text_color(c(MUTED)).child(initial)
                                .when_some(face, |d, pic| d.child(img(pic).absolute().inset_0().size_full())),
                        )
                        .child(div().w_full().px(px(4.)).text_center().text_size(px(T_S)).text_color(c(TEXT_2)).truncate().child(f.display.clone()))
                }))
                .into_any_element()
        }
    };
    // The page's number between the pages before and after (Roblox's own marks for them).
    let pages = (total + 9) / 10;
    let pager = (shown > 0).then(|| {
        div()
            .flex()
            .justify_center()
            .items_center()
            .gap(px(8.))
            .child(IconButton::new("club-members-prev", "chevronLeft").size(28.).disabled(prev.is_empty()).on_click(cx.listener(move |r, _, _, cx| {
                ask_members(r, prev.clone(), page.saturating_sub(1), cx);
                cx.notify();
            })))
            .child(div().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(root.i18n.tv("club.pageOf", &[("p", &thousands(page as i64 + 1)), ("n", &thousands(pages.max(1)))])))
            .child(IconButton::new("club-members-next", "chevronRight").size(28.).disabled(next.is_empty()).on_click(cx.listener(move |r, _, _, cx| {
                ask_members(r, next.clone(), page + 1, cx);
                cx.notify();
            })))
    });
    club_block().child(head).child(body).children(pager).into_any_element()
}

/// Whether the account's role there may do `what` (a name of CLUB_PERMS).
fn may(p: &ClubPerms, what: &str) -> bool {
    p.parts.iter().any(|(_, l)| l.iter().any(|(n, on)| *n == what && *on))
}

/// The account's role and permissions in the community shown, when read and it is in it.
fn my_perms(more: &ClubMore) -> Option<&ClubPerms> {
    match &more.perms {
        Some((_, Some(Ok(Some(p))))) => Some(p),
        _ => None,
    }
}

/// The join requests, asked once the account's role is known to let members in.
fn ask_requests(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, _, cookie)) = friends::signed(r).filter(|s| !s.2.is_empty()) else { return };
    let Some(v) = r.profile.club.as_mut() else { return };
    if v.more.tab != 0 || v.more.requests.is_some() || !my_perms(&v.more).is_some_and(|p| may(p, "inviteMembers")) {
        return;
    }
    v.more.requests = Some(None);
    let (id, ask) = (v.id, v.ask);
    let rx = crate::roblox::run(move || crate::roblox::club_requests(id, &cookie));
    reply(rx, cx, move |r, got, cx| {
        if let Some(v) = r.profile.club.as_mut().filter(|c| c.ask == ask) {
            v.more.requests = Some(Some(got));
            cx.notify();
        }
    });
}

/// A change to the community made as the account shown (a request answered, a role, a kick, the shout): `user` busy
/// while it goes, and what came of it said, `done` run on it going through.
fn club_change(r: &mut Root, user: i64, work: impl FnOnce(i64, &str) -> Result<(), String> + Send + 'static, ok: &'static str, done: impl FnOnce(&mut Root, &mut Context<Root>) + 'static, cx: &mut Context<Root>) {
    let Some((_, _, cookie)) = friends::signed(r).filter(|s| !s.2.is_empty()) else { return };
    let Some(v) = r.profile.club.as_mut() else { return };
    if !v.more.busy.insert(user) {
        return;
    }
    let (id, ask) = (v.id, v.ask);
    cx.notify();
    let rx = crate::roblox::run(move || work(id, &cookie));
    reply(rx, cx, move |r, got, cx| {
        if let Some(v) = r.profile.club.as_mut().filter(|c| c.ask == ask) {
            v.more.busy.remove(&user);
        }
        r.toast = Some(match got {
            Ok(()) => {
                done(r, cx);
                (r.tr(ok), "ok".into())
            }
            Err(why) => (r.i18n.tv("rs.failed", &[("why", crate::net::why_words(&r.i18n, &why).as_str())]), "bad".into()),
        });
        cx.notify();
    });
}

/// A join request let in or turned down: it leaves the list.
fn answer_request(r: &mut Root, user: i64, yes: bool, cx: &mut Context<Root>) {
    let gone = move |r: &mut Root, _: &mut Context<Root>| {
        if let Some(Some(Some(Ok(l)))) = r.profile.club.as_mut().map(|v| v.more.requests.as_mut()) {
            l.retain(|f| f.id != user);
        }
    };
    club_change(r, user, move |g, c| crate::roblox::club_request_answer(g, user, yes, c), if yes { "club.accepted" } else { "club.declined" }, gone, cx);
}

/// A member moved to another role, or taken out: the members shown are asked again.
fn member_change(r: &mut Root, user: i64, role: Option<i64>, cx: &mut Context<Root>) {
    if let Some(v) = r.profile.club.as_mut() {
        v.more.member_menu = None;
        v.more.kick_armed = None;
    }
    let again = |r: &mut Root, cx: &mut Context<Root>| ask_members(r, String::new(), 0, cx);
    match role {
        Some(role) => club_change(r, user, move |g, c| crate::roblox::club_set_role(g, user, role, c), "club.rankDone", again, cx),
        None => club_change(r, user, move |g, c| crate::roblox::club_kick(g, user, c), "club.kickDone", again, cx),
    }
}

/// The shout typed posted: it stands on the page at once, the box empties.
fn post_shout(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let words = input_text(&r.club_shout, cx).trim().to_string();
    if words.is_empty() || r.profile.club.as_ref().is_none_or(|v| v.more.busy.contains(&0)) {
        return;
    }
    r.club_shout.update(cx, |s, cx| s.set_value("", window, cx));
    let said = words.clone();
    let shown = move |r: &mut Root, _: &mut Context<Root>| {
        if let Some(Ok(c)) = r.profile.club.as_mut().and_then(|v| v.got.as_mut()) {
            c.shout = said;
        }
    };
    club_change(r, 0, move |g, c| crate::roblox::club_shout(g, &words, c), "club.posted", shown, cx);
}

/// Manage, for an account whose role may: a new shout, and the join requests with Accept and Decline. Nothing when its
/// role may do neither.
pub(super) fn club_manage(root: &Root, more: &ClubMore, cx: &mut Context<Root>) -> Option<AnyElement> {
    let p = my_perms(more)?;
    let (shout, let_in) = (may(p, "postToStatus"), may(p, "inviteMembers"));
    if !shout && !let_in {
        return None;
    }
    let mut block = club_block().gap(px(16.));
    if shout {
        let busy = more.busy.contains(&0);
        let empty = input_text(&root.club_shout, cx).trim().is_empty();
        block = block.child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(club_title(root.tr("club.shoutTitle")))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(div().flex_1().min_w_0().child(field(&root.club_shout, Some("message")).h(px(H_M)).pr(px(6.)).child(super::emoji::corner(root, "shout", &root.club_shout, false, cx))))
                        .child(Button::new("club-shout-post", root.tr("club.post")).primary().small().disabled(busy || empty).on_click(cx.listener(|r, _, window, cx| post_shout(r, window, cx)))),
                ),
        );
    }
    if let_in {
        let list: AnyElement = match more.requests.as_ref().and_then(|g| g.as_ref()) {
            None => div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("av.reading")).into_any_element(),
            Some(Err(why)) => div().text_size(px(T_M)).text_color(c(MUTED)).child(root.i18n.tv("club.requestsFailed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])).into_any_element(),
            Some(Ok(l)) if l.is_empty() => div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("club.requestsNone")).into_any_element(),
            Some(Ok(l)) => div()
                .flex()
                .flex_col()
                .children(l.iter().enumerate().map(|(n, f)| {
                    let user = f.id;
                    let busy = more.busy.contains(&user);
                    let face = (!f.face.is_empty()).then(|| images::pic_sq(&f.face, 32., cx)).flatten();
                    div()
                        .py(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .when(n > 0, |d| d.border_t_1().border_color(c(LINE)))
                        .child(div().size(px(32.)).flex_none().rounded_full().overflow_hidden().bg(c(RAISED_2)).when_some(face, |d, pic| d.child(img(pic).size_full())))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).child(f.display.clone()))
                                .child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(format!("@{}", f.name))),
                        )
                        .child(Button::new(("club-req-no", n), root.tr("club.decline")).small().disabled(busy).on_click(cx.listener(move |r, _, _, cx| answer_request(r, user, false, cx))))
                        .child(Button::new(("club-req-yes", n), root.tr("club.accept")).primary().small().disabled(busy).on_click(cx.listener(move |r, _, _, cx| answer_request(r, user, true, cx))))
                }))
                .into_any_element(),
        };
        let count = more.requests.as_ref().and_then(|g| g.as_ref()).and_then(|g| g.as_ref().ok()).map(Vec::len).filter(|n| *n > 0);
        block = block.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(div().flex().items_center().gap(px(8.)).child(club_title(root.tr("club.requests"))).when_some(count, |d, n| d.child(badge(n.to_string(), Tone::Muted))))
                .child(list),
        );
    }
    Some(block.into_any_element())
}

/// A member's menu (for an account whose role may change ranks or take members out): the roles under the account's
/// own to move them to, then Kick, which asks for a second press.
fn member_menu(root: &Root, more: &ClubMore, club: &Club, user: i64, cx: &mut Context<Root>) -> Option<AnyElement> {
    let p = my_perms(more)?;
    let (rank, kick) = (may(p, "changeRank"), may(p, "removeMembers"));
    if !rank && !kick {
        return None;
    }
    let open = more.member_menu == Some(user);
    let busy = more.busy.contains(&user);
    let button = IconButton::new(("club-mem-more", user as u64), "more").size(24.).disabled(busy).on_click(cx.listener(move |r, _, _, cx| {
        cx.stop_propagation();
        if let Some(v) = r.profile.club.as_mut() {
            v.more.member_menu = if v.more.member_menu == Some(user) { None } else { Some(user) };
            v.more.kick_armed = None;
        }
        cx.notify();
    }));
    let mut d = div().absolute().top(px(2.)).right(px(2.)).child(button);
    let key = format!("club-mem-pop-{user}");
    if crate::pages::accounts::pop_alive(&key, open) {
        let mut rows = div().id(SharedString::from(format!("club-mem-list-{user}"))).max_h(px(300.)).overflow_y_scroll().flex().flex_col();
        if rank {
            rows = rows.child(div().px(px(8.)).pt(px(4.)).pb(px(6.)).text_size(px(T_XS)).font_weight(FontWeight::SEMIBOLD).text_color(glass_quiet()).child(root.tr("club.setRank")));
            for (i, x) in club.roles.iter().filter(|x| x.rank > 0 && x.rank < p.rank).enumerate() {
                let (on, role) = (x.id == more.role, x.id);
                rows = rows.child(
                    menu_row((SharedString::from(format!("club-mem-role-{user}")), i))
                        .flex_none()
                        .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                        .child(div().min_w_0().flex_1().truncate().child(x.name.clone()))
                        .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
                        .on_click(cx.listener(move |r, _, _, cx| {
                            cx.stop_propagation();
                            if !on {
                                member_change(r, user, Some(role), cx);
                            }
                        })),
                );
            }
        }
        if kick {
            let armed = more.kick_armed == Some(user);
            rows = rows.child(
                menu_row(SharedString::from(format!("club-mem-kick-{user}")))
                    .flex_none()
                    .when(rank, |d| d.mt(px(4.)).border_t_1().border_color(c(LINE)))
                    .text_color(c(BAD))
                    .child(icon("x", 14., c(BAD)))
                    .child(div().min_w_0().flex_1().truncate().child(root.tr(if armed { "club.kickSure" } else { "club.kick" })))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        cx.stop_propagation();
                        let armed = r.profile.club.as_ref().is_some_and(|v| v.more.kick_armed == Some(user));
                        if armed {
                            member_change(r, user, None, cx);
                        } else if let Some(v) = r.profile.club.as_mut() {
                            v.more.kick_armed = Some(user);
                            cx.notify();
                        }
                    })),
            );
        }
        let panel = div()
            .id(SharedString::from(format!("club-mem-box-{user}")))
            .occlude()
            .w(px(220.))
            .p(px(6.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .on_mouse_down_out(cx.listener(move |r, _, _, cx| {
                if let Some(v) = r.profile.club.as_mut().filter(|v| v.more.member_menu == Some(user)) {
                    v.more.member_menu = None;
                    v.more.kick_armed = None;
                    cx.notify();
                }
            }))
            .child(rows);
        d = d.child(popup(PopAt::BelowRight(28.), key, open, panel));
    }
    Some(d.into_any_element())
}

/// Your Role & Permissions: the signed account's role in the community, then each of its permissions there in columns
/// by part (a tick or a cross), as Roblox's API lists them for that role. Nothing when it isn't in it (or it couldn't be
/// read).
pub(super) fn club_role(root: &Root, more: &ClubMore, inner: f32) -> Option<AnyElement> {
    let (_, user, _) = friends::signed(root)?;
    let perms = more.perms.as_ref().filter(|p| p.0 == user)?;
    let Some(Ok(Some(p))) = &perms.1 else { return None };
    let head = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(club_title(root.tr("club.yourRole")))
        .child(badge(p.role.clone(), Tone::Ok))
        .child(div().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(root.i18n.tv("club.rank", &[("n", &p.rank.to_string())])));
    // (Columns side by side, as many as fit, four at most.)
    let room = inner - 12.;
    let cols = ((room + 32.) / (210. + 32.)).floor().clamp(1., 4.);
    let col_w = ((room - 32. * (cols - 1.)) / cols).floor();
    let parts = div().flex().flex_wrap().gap_x(px(32.)).gap_y(px(16.)).children(p.parts.iter().map(|(part, list)| {
        div()
            .w(px(col_w))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(OK)).child(root.tr(&format!("club.part.{part}"))))
            .children(list.iter().map(|(name, on)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(T_S))
                    .text_color(if *on { c(TEXT) } else { c(MUTED) })
                    .child(icon(if *on { "check" } else { "x" }, 12., if *on { c(OK) } else { c(DIM) }))
                    .child(div().min_w_0().truncate().child(root.tr(&format!("club.p.{name}"))))
            }))
    }));
    Some(club_block().child(head).child(parts).into_any_element())
}

/// A part of the community's page that couldn't be read: why, and the button that asks Roblox for it again.
fn club_failed(root: &Root, id: &'static str, key: &str, why: &str, retry: fn(&mut Root, &mut Context<Root>), cx: &mut Context<Root>) -> AnyElement {
    let words = root.i18n.tv(key, &[("why", crate::net::why_words(&root.i18n, why).as_str())]);
    div()
        .py(px(28.))
        .px(px(12.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.))
        .child(div().max_w(px(420.)).text_center().text_size(px(T_M)).line_height(px(21.)).text_color(c(TEXT_2)).child(words))
        .child(Button::new(id, root.tr("fr.retry")).icon("refresh").small().on_click(cx.listener(move |r, _, _, cx| {
            retry(r, cx);
            cx.notify();
        })))
        .into_any_element()
}

/// The Store tab: what the community sells, as the Marketplace's tiles (a press opens it there), and Show more while
/// Roblox has another page.
pub(super) fn club_store(root: &Root, more: &ClubMore, inner: f32, cx: &mut Context<Root>) -> AnyElement {
    match more.store.as_ref().and_then(|s| s.as_ref()) {
        None => {
            let (cols, tile_w) = ware_fit(inner);
            waiting_tiles(cols as usize, tile_w - 12., 14.)
        }
        Some(Err(why)) => club_failed(root, "club-store-retry", "club.storeFailed", why, |r, cx| {
            if let Some(v) = &mut r.profile.club {
                v.more.store = None;
            }
            club_more(r, cx);
        }, cx),
        Some(Ok((list, _))) if list.is_empty() => div().h(px(160.)).flex().child(empty_note(root.tr("club.storeNone"))).into_any_element(),
        Some(Ok((list, next))) => {
            let (_, tile_w) = ware_fit(inner);
            // A page of them at a time (crate::pages::pager): only its tiles made, its pictures asked for.
            const PER: usize = crate::pages::LIST_PAGE;
            let at = crate::pages::page_in(more.store_at, list.len(), PER, more.store_busy);
            let off = at * PER;
            let shown = &list[off.min(list.len())..(off + PER).min(list.len())];
            div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(if shown.is_empty() {
                    div().h(px(160.)).flex().child(empty_note(root.tr("av.reading")))
                } else {
                    div().ml(px(-6.)).flex().flex_wrap().gap(px(SGAP)).children(shown.iter().enumerate().map(|(n, w)| collected_tile(root, off + n, w, tile_w, cx)))
                })
                .children(crate::pages::pager(root, "club-store-page", at, PER, list.len(), !next.is_empty(), more.store_busy, |r, to, cx| {
                    let Some(v) = r.profile.club.as_mut() else { return };
                    v.more.store_at = to;
                    let (have, more) = match &v.more.store {
                        Some(Some(Ok((l, next)))) => (l.len(), !next.is_empty()),
                        _ => (0, false),
                    };
                    if crate::pages::page_wants_more(to, have, PER, more) {
                        store_page(r, cx);
                    }
                    cx.notify();
                }, cx))
                .into_any_element()
        }
    }
}

/// The Experiences tab: the community's games, then the ones that aren't public.
pub(super) fn club_games(root: &Root, club: &Club, inner: f32, cx: &mut Context<Root>) -> Vec<AnyElement> {
    // (Its games come with the rest of its page, after its head: their tiles on their way till then.)
    if !club.rest {
        return vec![waiting_tiles(4, ((inner - 3. * GAP) / 4.).floor(), GAP)];
    }
    let title = |key: &str| div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).child(root.tr(key));
    let games = game_tiles(root, &club.games, inner, "club-game", cx);
    let hidden = game_board(root, &club.hidden, inner, "club-hidden", true, cx);
    let mut out: Vec<AnyElement> = Vec::new();
    if games.is_empty() && hidden.is_empty() {
        out.push(div().h(px(160.)).flex().child(empty_note(root.tr("club.gamesNone"))).into_any_element());
    }
    if !games.is_empty() {
        out.push(div().flex().flex_wrap().gap(px(GAP)).children(games).into_any_element());
    }
    // Its games that aren't public: Roblox's community page leaves them out (RoValra and others show them the same
    // way, from the same list).
    if !hidden.is_empty() {
        out.push(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().flex().items_center().gap(px(8.)).child(title("club.hidden")).child(div().text_size(px(T_H)).text_color(c(MUTED)).font_features(tnum()).child(club.hidden.len().to_string())))
                        .child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("club.hiddenNote"))),
                )
                .child(div().flex().flex_wrap().gap(px(GAP)).children(hidden))
                .into_any_element(),
        );
    }
    out
}

/// The Affiliates tab: the communities it calls its allies, as the search's community cards (a press opens one here).
pub(super) fn club_allies(root: &Root, more: &ClubMore, listed: bool, inner: f32, cx: &mut Context<Root>) -> AnyElement {
    match more.allies.as_ref().and_then(|s| s.as_ref()) {
        None => waiting_rows(2, ((inner - GRID_GAP) / 2.).floor(), 84., GRID_GAP),
        Some(Err(why)) => club_failed(root, "club-allies-retry", "club.alliesFailed", why, |r, cx| {
            if let Some(v) = &mut r.profile.club {
                v.more.allies = None;
            }
            club_more(r, cx);
        }, cx),
        Some(Ok((list, _))) if list.is_empty() => div().h(px(160.)).flex().child(empty_note(root.tr("club.alliesNone"))).into_any_element(),
        Some(Ok((list, _))) => club_cards(root, list, inner, listed, cx).into_any_element(),
    }
}

pub fn profile(root: &Root, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let pf = &root.profile;
    let closet = closet_tab(root);
    // (One opened in the Communities list stays there.)
    let over = pf.club.as_ref().filter(|c| !c.listed);
    let (able, viewer) = friends::looking_ref(root);
    // Roblox's own page of what is shown: the person's when one is open.
    let user = pf.person.as_ref().map(|p| p.0).unwrap_or(pf.of);
    let shell = div().id("profile").relative().size_full().rounded(px(R_PANEL)).bg(c(PANEL)).overflow_hidden().flex().flex_col();
    let header = div()
        .flex_none()
        .px(px(PAGE_X))
        .pt(px(18.))
        .pb(px(18.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(crate::pages::games::brand(root))
        // Back, beside the logo while a person's page or a community's is over the profile (a user's mock-up,:
        // it was a row of its own under the header, pushing the page down).
        .when(pf.person.is_some() || over.is_some() || closet.is_some() || pf.folk.is_some(), |d| {
            d.child(Button::new("pf-back", root.tr("wiki.back")).icon("chevronLeft").small().on_click(cx.listener(|r, _, _, cx| {
                // (The community first: it may have been opened from the person's page.)
                if r.profile.club.as_ref().is_some_and(|c| !c.listed) {
                    r.profile.club = None;
                } else if r.profile.closet.is_some() {
                    r.profile.closet = None;
                } else if r.profile.folk.is_some() {
                    r.profile.folk = None;
                } else {
                    r.profile.person = None;
                }
                cx.notify();
            })))
        })
        .relative().child(crate::pages::games::island(root, cx))
        .child(div().flex_1())
        // (A community's page has its own way out to roblox.com, and nothing of the profile's to read again.)
        .when(viewer.is_some() && over.is_none() && pf.folk.is_none() && pf.person.is_none() && closet.is_none(), |d| {
            d.child(IconButton::new("pf-refresh", "refresh").size(H_M).busy(pf.loading).tip(root.tr("fr.refresh")).on_click(cx.listener(|r, _, _, cx| r.again(cx, |r| (r.profile.loading, &mut r.profile.got), load))))
        })
        // A person's profile: follow them, or no longer (shown once Roblox said which it is).
        .when_some(pf.follow.as_ref().filter(|f| pf.person.as_ref().is_some_and(|p| p.0 == f.user && matches!(p.1, Some(Ok(_))))).and_then(|f| f.on.map(|on| (f.user, on, f.busy))), |d, (who, on, busy)| {
            d.child(
                Button::new("pf-follow", root.tr(if on { "pf.followed" } else { "pf.follow" }))
                    .icon(if on { "check" } else { "plus" })
                    .small()
                    .disabled(busy)
                    .tip(root.tr(if on { "pf.unfollowTip" } else { "pf.followTip" }))
                    .on_click(cx.listener(move |r, _, _, cx| follow_move(r, who, !on, cx))),
            )
        })
        // Trade with them (Roblox's profile menu has Trade Items): the Inbox's trade window.
        .when_some(pf.person.as_ref().filter(|p| matches!(p.1, Some(Ok(_))) && friends::signed(root).is_some_and(|s| s.1 != p.0)).map(|p| p.0), |d, who| {
            let name = match &pf.person {
                Some((_, Some(Ok(p)))) => if p.display.is_empty() { p.name.clone() } else { p.display.clone() },
                _ => String::new(),
            };
            d.child(
                Button::new("pf-trade", root.tr("trd.open"))
                    .icon("repeat")
                    .small()
                    .quiet()
                    .on_click(cx.listener(move |r, _, _, cx| crate::pages::inbox::trade_with(r, who, name.clone(), cx))),
            )
        })
        // And block them, or unblock (Roblox asks first; so does this).
        .when_some(pf.block.as_ref().filter(|f| pf.person.as_ref().is_some_and(|p| p.0 == f.user && matches!(p.1, Some(Ok(_))))).and_then(|f| f.on.map(|on| (f.user, on, f.busy))), |d, (who, on, busy)| {
            let name = match &pf.person {
                Some((_, Some(Ok(p)))) => if p.display.is_empty() { p.name.clone() } else { p.display.clone() },
                _ => String::new(),
            };
            d.child(
                Button::new("pf-block", root.tr(if on { "blk.blocked" } else { "blk.block" }))
                    .icon(if on { "check" } else { "eyeOff" })
                    .small()
                    .quiet()
                    .disabled(busy)
                    .tip(root.tr(if on { "blk.unTip" } else { "blk.tip" }))
                    .on_click(cx.listener(move |r, _, window, cx| block_move(r, who, !on, name.clone(), window, cx))),
            )
        })
        .when((matches!(pf.got, Some(Ok(_))) || matches!(pf.person, Some((_, Some(Ok(_)))))) && over.is_none() && pf.folk.is_none() && closet.is_none(), |d| {
            d.child(IconButton::new("pf-open", "external").size(H_M).tip(root.tr("shop.open")).on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenProfile { user_id: user as i64 }))))
        });

    let body: AnyElement = if let Some(view) = over {
        club_page(root, view, width, cx)
    } else if let Some((which, got)) = &pf.folk {
        folk_page(root, which, got, width, cx)
    } else if let (Some(_), None, Some(Ok(p))) = (closet, &pf.person, &pf.got) {
        closet_page(root, p, pf.of, width, cx)
    } else if let Some((_, got)) = &pf.person {
        let content = match got {
            None => waiting_page(width - 2. * PAGE_X, ((width - 2. * PAGE_X) * 0.25).clamp(162., 290.) + 96.),
            Some(Err(why)) => friends::blank(
                "alert",
                root.i18n.tv("pf.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]),
                Some(Button::new("pf-person-retry", root.tr("fr.retry")).icon("refresh").on_click(cx.listener(move |r, _, _, cx| open_person(r, user, cx)))),
            )
            .into_any_element(),
            Some(Ok(p)) => filled(root, p, user, width, false, cx).into_any_element(),
        };
        div().flex_1().min_h_0().flex().flex_col().child(content).into_any_element()
    } else if able.is_empty() || friends::nobody(root) {
        friends::need_account(root, "pf-add-acc", "pf.noAccount", "user", cx)
    } else {
        match &pf.got {
            None => waiting_page(width - 2. * PAGE_X, ((width - 2. * PAGE_X) * 0.25).clamp(162., 290.) + 96.),
            Some(Err(why)) => friends::blank(
                "alert",
                root.i18n.tv("pf.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]),
                Some(Button::new("pf-retry", root.tr("fr.retry")).icon("refresh").on_click(cx.listener(|r, _, _, cx| r.again(cx, |r| (r.profile.loading, &mut r.profile.got), load)))),
            )
            .into_any_element(),
            Some(Ok(p)) => filled(root, p, pf.of, width, true, cx).into_any_element(),
        }
    };
    shell.child(header).child(body)
}

/// Where the profile's user is now, under their name: in a game (its icon and name, which opens its page here), online
/// or in Studio; offline when Roblox says so. The account's own is what the app keeps of it (its Accounts card's);
/// a person's is asked of Roblox while their profile is shown. Nothing while it isn't known.
pub(super) fn here_line(root: &Root, user: i64, own: bool, cx: &mut Context<Root>) -> Option<AnyElement> {
    let (kind, game, place, pic) = if own {
        let a = friends::looking_ref(root).1?;
        use crate::pages::accounts as ac;
        let kind = if ac::in_game(a) {
            2
        } else if ac::presence(a) == "studio" {
            3
        } else if ac::is_online(a) {
            1
        } else if ac::presence(a) == "offline" {
            0
        } else {
            return None;
        };
        (kind, if kind == 2 { ac::game_name(a).unwrap_or_default() } else { String::new() }, ac::game_place(a).unwrap_or(0), ac::game_icon(a).unwrap_or_default())
    } else {
        let (_, f) = root.profile.whereabouts.as_ref().filter(|w| w.0 == user)?;
        (f.kind, f.game.clone(), f.place, f.game_icon.clone())
    };
    let row = div().pt(px(6.)).flex().items_center().gap(px(8.)).text_size(px(T_M));
    let Some((words, tone)) = where_words(root, kind, &game) else {
        return Some(row.child(div().text_color(c(MUTED)).child(root.tr("chip.offline"))).into_any_element());
    };
    if kind != 2 || game.is_empty() {
        return Some(row.child(div().font_weight(FontWeight::MEDIUM).text_color(c(tone)).child(words)).into_any_element());
    }
    // In a game: "Playing" and the game, its icon and name, which opens the game's page here.
    let pic = (!pic.is_empty()).then(|| images::pic_sq(&pic, 20., cx)).flatten();
    let name = game.clone();
    Some(
        row.child(div().flex_none().font_weight(FontWeight::MEDIUM).text_color(c(OK)).child(root.tr("chip.ingame")))
            .child(
                focusable(div().id("pf-here-game"))
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded(px(R_S))
                    .when(place > 0, |d| d.cursor_pointer().hover(|d| d.opacity(0.8)).on_click(cx.listener(move |r, _, _, _| open_game(r, place, &name))))
                    .when_some(pic, |d, p| d.child(img(p).size(px(20.)).flex_none().rounded(px(R_XS))))
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).text_color(c(TEXT)).child(words)),
            )
            .into_any_element(),
    )
}

/// A profile: the account's own (`own`: its Robux shows), or someone else's.
pub(super) fn filled(root: &Root, p: &Profile, user: i64, width: f32, own: bool, cx: &mut Context<Root>) -> impl IntoElement {
    let inner = width - 2. * (PAGE_X);
    // (Wide enough for a rank and a member count side by side: "ROBLOX Staff · 303,126 members".)
    let (_, card_w) = grid_fit(inner, 360., GRID_GAP);
    let figure = |label: String, value: String| div().flex().flex_col().gap(px(2.)).child(div().text_size(px(T_S)).text_color(c(MUTED)).child(label)).child(div().text_size(px(T_FIG)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(value));

    // At the right of a wide header, what Roblox's page says of them in facts: how long they have been on Roblox, their
    // Roblox ID, the visits to the games they made, the communities they are in.
    let mut known: Vec<(String, String)> = Vec::new();
    if let Some(at) = crate::time::iso_secs(&p.joined) {
        let days = ((crate::time::now_secs() - at) / 86_400).max(0);
        let age = if days >= 365 { root.i18n.tn("pf.years", days / 365, &[]) } else { root.i18n.tn("pf.months", (days / 30).max(1), &[]) };
        known.push((root.tr("pf.age"), age));
    }
    // (Names hidden: the account's own number names it as well as its name does.)
    if user > 0 && !(own && root.hides_names()) {
        known.push((root.tr("pf.id"), user.to_string()));
    }
    if !p.made.is_empty() {
        known.push((root.tr("pf.visits"), thousands(p.made.iter().map(|g| g.visits).sum())));
    }
    known.push((root.tr("pf.groups"), p.groups.len().to_string()));
    // (The facts take the rest of the header's width, spread over it: at a fixed 380 px at the far right they left
    // some 600 px empty between them and the numbers, review 3e.1.)
    let wide_head = inner >= 1100.;
    // (Two by two, beside the numbers, behind a hairline: spread in one row over the rest of the width they read as
    // a second header; a user's mock-up.)
    let side = wide_head.then(|| {
        div()
            .flex_none()
            .w(px(380.))
            .self_stretch()
            .pl(px(40.))
            .border_l_1()
            .border_color(c(LINE))
            .flex()
            .flex_wrap()
            .content_center()
            .gap_x(px(20.))
            .gap_y(px(18.))
            .children(known.into_iter().map(|(name, value)| {
                div()
                    .w(px(140.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(name))
                    .child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).truncate().child(value))
            }))
    });
    let banner_h = (inner * 0.25).clamp(162., 290.);
    let avatar_size = if inner < 620. { 92. } else { 136. };
    // Their decorations (own profile): the theme over the banner and the ring round the picture (pages/deco.rs).
    let (deco_theme, deco_ring) = if own { deco::shown(user) } else { ("none", "none") };
    // The room they picked in the Closet stands in the banner's place, over their own picture and the games'.
    let room = if own { deco::pick(user).room } else { "none" };
    let get_note = closet::get_note(root, deco_theme, room, "pf-banner-fx-again", cx);
    // Moving with their song (own profile, its pulse on, motion not turned down in Windows): beat.rs reads the song's
    // sound only while this is drawn and a song plays.
    let power = if own && !cx.reduce_motion() { deco::power(deco::pulse(user)) } else { 0. };
    let beat_now = (power > 0.).then(|| profile_media::playing_now(root, user, cx)).flatten().map(|(src, hex)| (crate::beat::listen(src), hex, power));
    // With the bass: the banner's picture leans in (drawn a little larger than the banner) and everything shakes, and
    // the profile's picture swells.
    let (sx, sy) = beat_now.map_or((0., 0.), |(b, _, power)| deco::shake(b.punch, power));
    let shake = beat_now.map(|(b, _, power)| (5. + 16. * b.punch * power, sx, sy));
    // (A drawn ring stands out past the picture on all sides: room for it before the card's edge.)
    let left = 22_f32.max(deco::past(deco_ring) * avatar_size / 2. + 4.);
    let grow = beat_now.map_or(0., |(b, _, power)| avatar_size * 0.14 * b.punch * power);
    let flash = beat_now.map_or(0., |(b, _, power)| deco::picture_flash(b, power));
    let shaken = move |el: AnyElement| match shake {
        Some((z, sx, sy)) => div().absolute().left(px(-z + sx)).right(px(-z - sx)).top(px(-z * 0.6 + sy)).bottom(px(-z * 0.6 - sy)).child(el).into_any_element(),
        None => el,
    };
    // (Over a room the theme plays without its sky.)
    let room_pic = room_picture(room, &p.backdrop, inner, banner_h, cx);
    let on_room = room_pic.is_some();
    let local_banner = (own && room == "none").then(|| profile_media::path(MediaKind::Banner, user)).flatten();
    // Their own moving banner or picture (a GIF, which GPUI's picture element plays), on their own profile only.
    let gif = |p: &str| p.to_ascii_lowercase().ends_with(".gif") && std::path::Path::new(p).is_file();
    let banner_gif = local_banner.clone().filter(|p| gif(p));
    let own_face = own.then(|| profile_media::path(MediaKind::Face, user)).flatten().filter(|p| std::path::Path::new(p).is_file());
    let face_set = own_face.is_some();
    // The frame they wear on Roblox (Roblox Plus), which Roblox draws into their picture: always on someone else's
    // profile, as Roblox shows it; on their own when they pick it among the rings (or never picked any), and not
    // over a picture of their own.
    let roblox_frame = !p.framed.is_empty() && own_face.is_none() && (!own || deco_ring == "roblox" || (deco_ring == "none" && !deco::chosen(user)));
    let deco_ring = if deco_ring == "roblox" { "none" } else { deco_ring };
    let banner = if room != "none" { None } else { local_banner.as_deref().filter(|path| std::path::Path::new(path).is_file()).map(str::to_string)
        .or_else(|| p.favs.iter().chain(p.made.iter()).find(|g| !g.cover.is_empty()).map(|g| g.cover.clone()))
        .or_else(|| crate::pages::home::wash(root, cx).map(|(u, _)| u)) };
    // The song's picture when its file carries none: the banner, else their face.
    let song_art = banner.clone().or_else(|| [&p.face, &p.body].into_iter().find(|u| !u.is_empty()).cloned());
    // (In the header only where the name, the card and the facts all have their room.)
    let song_in_head = own && inner >= 1380.;
    // Their own picture fills the banner; Roblox's game pictures go side by side instead, each near its own size: one
    // 480×270 cover stretched across the page came out blurred. The profile's banner pictures are sharp (768×432) and
    // filled up with the first game's own pictures when they like few. None is wider than its own 16:9 at the
    // banner's height: one picture alone was still blown up across the whole page (a 768 one 1.6× over 1220 px), so
    // too few sit at the right at their size and the ground shows at the left. Each is swapped for the picture as
    // uploaded (1024×576) once that is fetched.
    let own_banner = local_banner.as_deref().is_some_and(|path| std::path::Path::new(path).is_file());
    let tiles: Vec<(String, i64)> = if own_banner || room != "none" {
        Vec::new()
    } else {
        p.banner.iter().enumerate().map(|(i, u)| (u.clone(), p.banner_assets.get(i).copied().unwrap_or(0))).collect()
    };
    // The avatar background they put on in Roblox, their whole avatar standing on it as their Roblox profile shows
    // them: the first of the pictures, at its own size like the others (it is 768×432 at most).
    let backdrop = (!own_banner && room == "none" && !p.backdrop.is_empty()).then(|| (p.backdrop.clone(), p.stand.clone()));
    let lead = usize::from(backdrop.is_some());
    let slot = banner_h * 16. / 9.;
    let k = (tiles.len() + lead).min((inner / slot).ceil().max(1.) as usize);
    let tile_w = if k > 0 { ((inner - 2. * (k as f32 - 1.)) / k as f32).floor().min(slot.ceil()) } else { inner };
    let mut tiles: Vec<AnyElement> = tiles
        .iter()
        .take(k - lead)
        .map(|(u, asset)| {
            let sharp = uploaded(*asset, cx).and_then(|f| images::pic_pair(&f, tile_w, banner_h, cx));
            // (The smaller one stays under it while it fades in, then goes, so nothing blinks and it isn't kept twice.)
            let under = match &sharp {
                Some(_) => SHARP_SINCE.with(|s| *s.borrow_mut().entry(*asset).or_insert_with(std::time::Instant::now)).elapsed() < std::time::Duration::from_millis(1500),
                None => true,
            };
            div()
                .relative()
                .w(px(tile_w))
                .flex_none()
                .h_full()
                .overflow_hidden()
                .bg(c(RAISED_2))
                .children(under.then(|| images::pic_pair(u, tile_w, banner_h, cx)).flatten().map(|(src, key)| fade_in(img(src).size_full().object_fit(ObjectFit::Cover), &key).into_any_element()))
                .children(sharp.map(|(src, key)| div().absolute().inset_0().child(fade_in(img(src).size_full().object_fit(ObjectFit::Cover), &key)).into_any_element()))
                .into_any_element()
        })
        .collect();
    if let Some((ground, stand)) = backdrop {
        let side = tile_w.min(banner_h);
        let standing = (!stand.is_empty()).then(|| images::pic_pair(&stand, side, side, cx)).flatten();
        tiles.insert(
            0,
            div()
                .relative()
                .w(px(tile_w))
                .flex_none()
                .h_full()
                .overflow_hidden()
                .bg(c(RAISED_2))
                .children(images::pic_pair(&ground, tile_w, banner_h, cx).map(|(src, key)| fade_in(img(src).size_full().object_fit(ObjectFit::Cover), &key).into_any_element()))
                .children(standing.map(|(src, key)| {
                    div().absolute().top_0().left(px((tile_w - side) / 2.)).size(px(side)).child(fade_in(img(src).size_full().object_fit(ObjectFit::Contain), &key)).into_any_element()
                }))
                .into_any_element(),
        );
    }
    // Their own picture is laid as they placed it (profile_media::placed_banner), at its own cover size.
    let placed = local_banner.as_deref().filter(|path| tiles.is_empty() && banner_gif.is_none() && std::path::Path::new(path).is_file())
        .and_then(|u| profile_media::placed_banner(root, u, user, inner, banner_h, cx));
    let moving = root.profile.banner_move && placed.is_some();
    let can_move = placed.is_some();
    let (over, small) = placed.as_ref().map_or(((0., 0.), None), |p| (p.over, p.small));
    let banner = if tiles.is_empty() && banner_gif.is_none() && placed.is_none() { banner.as_deref().and_then(|u| images::pic_pair(u, inner, banner_h, cx)) } else { None };
    let face = [if roblox_frame { &p.framed } else { &p.face }, &p.body].into_iter().find(|u| !u.is_empty()).and_then(|u| images::pic_pair(u, avatar_size, avatar_size, cx));
    let hour = ((crate::time::now_secs() + crate::time::utc_offset_secs()).rem_euclid(86_400)) / 3600;
    let hello = root.tr(match hour {
        5..=11 => "pf.hiMorning",
        12..=17 => "pf.hiAfternoon",
        _ => "pf.hiEvening",
    });
    let title = div()
        .min_w_0()
        .text_size(px(T_STAGE))
        .font_weight(FontWeight::BOLD)
        .line_height(px(36.))
        // (Names hidden, Settings › Appearance: the account's own profile goes by its first letter too, and without
        // its @name: only the names in the app's own list were shortened.)
        .truncate().child(if own && root.hides_names() { crate::val::first_only(&p.display) } else { p.display.clone() });
    // Roblox's marks after the name, in Roblox's order and size: verified (a blue plate, its tick white), Roblox Plus,
    // Roblox's staff (the last two in the words' colour).
    let title = div()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(4.))
        .child(title)
        .when(p.verified || p.plus || p.staff, |d| {
            d.child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .when(p.verified, |d| {
                        d.child(div().relative().size(px(24.)).flex_none().child(icon("verifiedPlate", 24., rgb(0x335fff).into())).child(div().absolute().inset_0().child(icon("verifiedCheck", 24., rgb(0xffffff).into()))))
                    })
                    .when(p.plus, |d| d.child(icon("robloxPlus", 24., c(TEXT))))
                    .when(p.staff, |d| d.child(icon("robloxStaff", 24., c(TEXT)))),
            )
        });
    // Their "About", its first line, under their name (Roblox has no status any more; this is theirs).
    let about = p.about.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_string);
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .when(own, |d| d.child(div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(FACE)).child(hello.trim_end_matches([',', ' ']).to_string())))
                .child(title)
                .child(div().text_size(px(T_M)).text_color(c(MUTED)).child(if own && root.hides_names() { root.i18n.tv("pf.joined", &[("d", &day(&p.joined))]) } else { format!("@{}, {}", p.name, root.i18n.tv("pf.joined", &[("d", &day(&p.joined))])) }))
                .when_some(crate::pages::medals::row(root, &p.joined, own.then(|| root.profile.hours.get(&user)).flatten(), root.profile.played.get(&user).copied().flatten(), cx), |d, m| d.child(m))
                .when_some(here_line(root, user, own, cx), |d, l| d.child(crate::kit::arrive("pf-here", l)))
                .when_some(about, |d, t| d.child(div().pt(px(4.)).text_size(px(T_M)).text_color(c(TEXT_2)).truncate().child(t))),
        )
        .child(
            div()
                .pt(px(4.))
                .flex()
                .flex_wrap()
                .gap_x(px(40.))
                .gap_y(px(10.))
                // (Roblox counts someone else's friends only for a signed-in ask: 0 is left out.)
                // (Each count opens its list, where each one is shown with where they are.)
                .when(own || p.friends > 0, |d| d.child(focusable(div().id("pf-friends")).cursor_pointer().rounded(px(R_S)).hover(|d| d.opacity(0.8)).on_click(cx.listener(move |r, _, _, cx| open_folk(r, "friends", user, cx))).child(figure(root.tr("nav.friends"), thousands(p.friends)))))
                .child(focusable(div().id("pf-followers")).cursor_pointer().rounded(px(R_S)).hover(|d| d.opacity(0.8)).on_click(cx.listener(move |r, _, _, cx| open_folk(r, "followers", user, cx))).child(figure(root.tr("pf.followers"), thousands(p.followers))))
                .child(focusable(div().id("pf-following")).cursor_pointer().rounded(px(R_S)).hover(|d| d.opacity(0.8)).on_click(cx.listener(move |r, _, _, cx| open_folk(r, "followings", user, cx))).child(figure(root.tr("pf.following"), thousands(p.following))))
                .when_some(p.robux, |d, r| {
                    d.child(div().flex().flex_col().gap(px(2.)).child(div().text_size(px(T_S)).text_color(c(MUTED)).child("Robux")).child(
                        div().flex().items_center().gap(px(6.)).child(icon("robux", 18., c(TEXT))).child(div().text_size(px(T_FIG)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(thousands(r))),
                    ))
                }),
        );
    let who = div()
        .relative()
        .rounded(px(R_HERO))
        .overflow_hidden()
        .bg(c(RAISED))
        .border_1()
        .border_color(c(LINE))
        .child(div().relative().w_full().h(px(banner_h)).overflow_hidden()
            .bg(c(RAISED_2))
            .when_some(banner, |d, (src, key)| d.child(shaken(fade_in(img(src).size_full().object_fit(ObjectFit::Cover), &key).into_any_element())))
            .when_some(placed, |d, p| d.child(p.el))
            // Being moved: a drag slides the picture under the banner, as far as it runs past it each way.
            .when(moving, |d| {
                d.cursor(if root.profile.banner_grab.is_some() { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
                    .on_mouse_down(MouseButton::Left, cx.listener(move |r, e: &MouseDownEvent, _, _| {
                        let at = profile_media::banner_at(r, user);
                        r.profile.banner_grab = Some((f32::from(e.position.x), f32::from(e.position.y), at));
                    }))
                    .on_mouse_move(cx.listener(move |r, e: &MouseMoveEvent, _, cx| {
                        let Some((x0, y0, held)) = r.profile.banner_grab else { return };
                        if e.pressed_button != Some(MouseButton::Left) {
                            r.profile.banner_grab = None;
                            return;
                        }
                        let slide = |held: f32, moved: f32, over: f32| if over > 0.5 { (held - moved / over).clamp(0., 1.) } else { held };
                        r.profile.banner_at = Some([slide(held[0], f32::from(e.position.x) - x0, over.0), slide(held[1], f32::from(e.position.y) - y0, over.1)]);
                        cx.notify();
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|r, _, _, cx| {
                        r.profile.banner_grab = None;
                        cx.notify();
                    }))
                    .child(div().absolute().left_0().right_0().bottom(px(12.)).flex().justify_center().child(
                        div().flex().items_center().gap(px(10.)).pl(px(12.)).pr(px(6.)).py(px(6.)).relative().rounded(px(R_M)).text_size(px(T_S)).text_color(on_glass(0.92))
                            .child(picture_glass(R_M))
                            .child(icon("grip", 14., on_glass(0.92)))
                            .child(match small {
                                Some((w, h)) => root.i18n.tv("pf.media.small", &[("w", &w.to_string()), ("h", &h.to_string()), ("nw", &((inner * crate::kit::screen_scale()).round() as i64).to_string()), ("nh", &((banner_h * crate::kit::screen_scale()).round() as i64).to_string())]),
                                None => root.tr("pf.media.moveHint"),
                            })
                            .child(Button::new("pf-move-done", root.tr("common.done")).small().primary().on_click(cx.listener(move |r, _, _, cx| {
                                profile_media::keep_banner_at(r, user);
                                r.profile.banner_move = false;
                                cx.notify();
                            }))),
                    ))
            })
            .when_some(banner_gif, |d, path| d.child(shaken(img(std::path::PathBuf::from(path)).size_full().object_fit(ObjectFit::Cover).into_any_element())))
            .when(!tiles.is_empty(), |d| d.child(div().absolute().inset_0().flex().justify_end().gap(px(2.)).children(tiles)))
            .children(room_pic.map(shaken))
            // (The song's figure and lights: behind whoever stands in the banner.)
            .when_some(beat_now, |d, (b, hex, power)| d.child(deco::song::back(user, b, hex, power, (left + avatar_size / 2. + sx, banner_h - avatar_size * 0.1 + sy), (avatar_size + grow) / 2.)))
            .when(deco_theme != "none" && !crate::effect::is_effect(deco_theme), |d| d.child(deco::theme("pf-deco-banner", deco_theme, !on_room)))
            // (An effect plays in the banner, over its pictures, under the picture of the face; the mouse goes through it.)
            .when(crate::effect::is_effect(deco_theme), |d| d.child(crate::effect::view_in("pf-effect-banner", deco_theme, true, R_HERO, None, on_room, beat_now.map(|(b, _, power)| crate::effect::Dance { shift: (sx, sy), up: deco::hop(&b, power) }))))
            .children(get_note)
            .when_some(beat_now, |d, (b, hex, power)| d.child(deco::song::air(user, b, hex, power, (left + avatar_size / 2. + sx, banner_h - avatar_size * 0.1 + sy), (avatar_size + grow) / 2.)))
            .when(beat_now.is_some(), |d| d.child(deco::clock("pf-deco-clock")))
            .when(own, |d| d.child(div().absolute().right(px(12.)).top(px(12.)).flex().gap(px(6.))
                .when(can_move && !moving, |d| d.child(IconButton::new("pf-move-banner", "grip").glass().tip(root.tr("pf.media.move"))
                    .on_click(cx.listener(move |r, _, _, cx| { r.profile.banner_move = true; cx.notify(); }))))
                .when(local_banner.is_some(), |d| d.child(IconButton::new("pf-default-cover", "refresh").glass().tip(root.tr("pf.media.coverReset"))
                    .on_click(cx.listener(move |_, _, _, cx| { profile_media::clear(MediaKind::Banner, user); cx.notify(); }))))
                .child(IconButton::new("pf-bubble", "message").glass().tip(root.tr("pf.bubble.tip"))
                    .on_click(cx.listener(move |r, _, window, cx| edit_bubble(r, user, window, cx))))
                .child(IconButton::new("pf-deco", "palette").glass().tip(root.tr("pf.closet")).on_click(cx.listener(|r, _, _, cx| open_closet(r, 0, cx))))
                .when(face_set, |d| d.child(IconButton::new("pf-face-reset", "x").glass().tip(root.tr("pf.media.faceReset"))
                    .on_click(cx.listener(move |_, _, _, cx| { profile_media::clear(MediaKind::Face, user); cx.notify(); }))))
                .child(IconButton::new("pf-pick-face", "user").glass().tip(root.tr("pf.media.face"))
                    .on_click(cx.listener(move |r, _, _, cx| profile_media::choose(r, MediaKind::Face, user, cx))))
                .child(IconButton::new("pf-pick-banner", "image").glass().tip(root.tr("pf.media.banner"))
                    .on_click(cx.listener(move |r, _, _, cx| profile_media::choose(r, MediaKind::Banner, user, cx)))))))
        // (The song's rings under the name and the rest, which stay readable over them.)
        .when_some(beat_now, |d, (b, hex, power)| d.child(pulse_box(b, hex, power, banner_h, avatar_size, grow, (left + sx, sy))))
        .child(
            div()
                .pl(px(left + avatar_size + 22.))
                .pr(px(24.))
                .pt(px(14.))
                .pb(px(22.))
                .min_h(px(avatar_size * 0.45 + 40.))
                .flex()
                .items_start()
                .gap(px(24.))
                .child(words)
                .when(song_in_head, |d| d.child(profile_media::card(root, user, 400., PANEL, song_art.clone(), cx)))
                .children(side),
        )
        .when(deco_ring != "none", |d| d.child(ring_box(deco_ring, banner_h, avatar_size, false, (left + sx, sy))))
        .child(
            div()
                .absolute()
                .left(px(left - grow / 2. + sx))
                .top(px(banner_h - avatar_size * 0.60 - grow / 2. + sy))
                .size(px(avatar_size + grow))
                .rounded_full()
                // (Roblox's frame runs to the picture's edge: no edge of ours round it.)
                .when(!roblox_frame, |d| d.border_4().border_color(c(RAISED)))
                .bg(c(RAISED_2))
                .overflow_hidden()
                // (GPUI cuts children to the box, not to its round corners: the picture is rounded itself.)
                .when_some(own_face.clone(), |d, path| d.child(img(std::path::PathBuf::from(path)).size_full().rounded_full().object_fit(ObjectFit::Cover)))
                .when_some(face.filter(|_| own_face.is_none()), |d, (src, key)| d.child(fade_in(img(src).size_full().rounded_full().object_fit(ObjectFit::Cover), &key)))
                .when(flash > 0.01, |d| d.child(div().absolute().inset_0().rounded_full().bg(hsla(0., 0., 1., flash)))),
        )
        .when(deco_ring != "none", |d| d.child(ring_box(deco_ring, banner_h, avatar_size, true, (left + sx, sy))))
        .children(bubble(root, user, own, banner_h, avatar_size, left, cx));

    let groups: Vec<AnyElement> = p
        .groups
        .iter()
        .map(|g| {
            let (id, name) = (g.id, g.name.clone());
            let pic = (!g.pic.is_empty()).then(|| images::pic_sq(&g.pic, 44., cx)).flatten();
            block_card(("pf-group", id as usize))
                .w(px(card_w))
                .h(px(68.))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(12.))
                .cursor_pointer()
                .on_click(cx.listener(move |r, _, _, cx| {
                    open_club(r, id, name.clone(), false, cx);
                    cx.notify();
                }))
                .child(div().size(px(44.)).flex_none().rounded(px(R_M)).bg(c(RAISED_2)).overflow_hidden().map(|d| match pic {
                    Some(f) => d.child(img(f).size_full().object_fit(ObjectFit::Cover)),
                    None => d.flex().items_center().justify_center().child(icon("users", 18., c(MUTED))),
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).truncate().child(g.name.clone()))
                        .child(div().text_size(px(T_S)).text_color(c(MUTED)).truncate().child(format!("{}, {}", g.role, root.i18n.tv("pf.members", &[("n", &thousands(g.members))])))),
                )
                .child(icon("chevronRight", 14., c(DIM)))
                .into_any_element()
        })
        .collect();

    // The shelves under the communities, each only when it holds something: favourites, the games they made, badges.
    let shelf = |key: &str, count: usize, tiles: Vec<AnyElement>| {
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(section_head(root.tr(key), Some(count)))
            .child(div().flex().flex_wrap().gap(px(GRID_GAP)).children(tiles))
    };
    let favs = game_tiles(root, &p.favs, inner, "pf-fav", cx);
    // Their games made: a shelf of the most played, See all for the rest (all their public ones, also those Roblox's
    // profile doesn't show because they didn't add them to it).
    let made_all = root.profile.made_all == Some(user);
    let made = game_tiles(root, if made_all { &p.made } else { &p.made[..p.made.len().min(roblox::SHELF)] }, inner, "pf-made", cx);
    // (The count as the shelves' heads have it, with a + when Roblox's list goes on past what was read.)
    let made_count = format!("{}{}", p.made.len(), if p.made_more { "+" } else { "" });
    let made_head = div()
        .w_full()
        .min_h(px(32.))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().flex_none().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(root.tr("pf.made")))
        .child(div().flex_none().text_size(px(T_SEC)).text_color(c(MUTED)).font_features(tnum()).child(made_count))
        .child(div().flex_1().min_w_0())
        .when(p.made.len() > roblox::SHELF, |d| {
        d.child(Button::new("pf-made-all", root.tr(if made_all { "gp.less" } else { "games.keepAll" })).small().on_click(cx.listener(move |r, _, _, cx| {
            r.profile.made_all = if r.profile.made_all == Some(user) { None } else { Some(user) };
            cx.notify();
        })))
    });
    let badges: Vec<AnyElement> = p
        .badges
        .iter()
        .map(|b| {
            let pic = (!b.pic.is_empty()).then(|| images::pic_sq(&b.pic, 40., cx)).flatten();
            div()
                .w(px(card_w))
                .h(px(60.))
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(R_L))
                .bg(c(RAISED))
                .border_1()
                .border_color(c(LINE))
                .child(div().size(px(40.)).flex_none().rounded_full().bg(c(RAISED_2)).overflow_hidden().when_some(pic, |d, f| d.child(img(f).size_full().object_fit(ObjectFit::Cover))))
                .child(div().flex_1().min_w_0().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).truncate().child(b.name.clone()))
                .into_any_element()
        })
        .collect();

    // Their Collections (what they show off, as Roblox's profile has it between their friends and communities): each
    // thing as the Marketplace's tile; a press opens its page in the Marketplace here.
    let (_, ware_w) = ware_fit(inner);
    let collection: Vec<AnyElement> = p.collection.iter().enumerate().map(|(n, w)| collected_tile(root, n, w, ware_w, cx)).collect();

    crate::scrolled::body("pf-body", 
        div()
            .px(px(PAGE_X))
            .pt(px(if power > 0. { deco::EDGE_ROOM } else { 4. }))
            .pb(px(24.))
            .flex()
            .flex_col()
            .gap(px(SECTION_GAP))
            // (With the song, its edge lit and the light thrown out behind it: deco::pulse_rim, deco::pulse_edges.)
            .child(div().flex().flex_col().gap(px(12.)).child(
                div()
                    .relative()
                    .when_some(beat_now, |d, (b, hex, power)| d.child(deco::pulse_edges(b, hex, power, R_HERO)))
                    .child(who)
                    .when_some(beat_now, |d, (b, hex, power)| d.child(deco::pulse_rim(b, hex, power, R_HERO))),
            )
                .when(own && !song_in_head, |d| d.child(profile_media::row(root, user, inner, song_art, cx))))
            // Their game collection (own profile; kept in Bloxkeep: pages/collection.rs).
            .when(own, |d| d.child(crate::pages::collection::section(root, user, inner, cx)))
            .when(!collection.is_empty(), |d| d.child(shelf("pf.collection", p.collection.len(), collection)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(section_head(root.tr("pf.groups"), Some(p.groups.len())))
                    .map(|d| if groups.is_empty() { d.child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("pf.noGroups"))) } else { d.child(div().flex().flex_wrap().gap(px(GRID_GAP)).children(groups)) }),
            )
            .when(!favs.is_empty(), |d| d.child(shelf("pf.favs", p.favs.len(), favs)))
            .when(!made.is_empty(), |d| d.child(div().flex().flex_col().gap(px(12.)).child(made_head).child(div().flex().flex_wrap().gap(px(GRID_GAP)).children(made))))
            .when(!badges.is_empty(), |d| d.child(shelf("pf.badges", p.badges.len(), badges))),
    )
}

