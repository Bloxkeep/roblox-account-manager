// ───────────────────────── Marketplace ─────────────────────────
use super::*;

/// The front shelf when nothing was asked yet.
/// The song round the picture, behind it, in the ring's box.
pub(super) fn pulse_box(b: crate::beat::Beat, hex: u32, power: f32, banner_h: f32, avatar_size: f32, grow: f32, at: (f32, f32)) -> AnyElement {
    let room = avatar_size * 0.6;
    div()
        .absolute()
        .left(px(at.0 - room))
        .top(px(banner_h - avatar_size * 0.60 - room + at.1))
        .size(px(avatar_size + room * 2.))
        .child(deco::pulse_ring(b, hex, power, (avatar_size + grow) / 2.))
        .into_any_element()
}

/// A ring's part (behind the picture or over it) in a box round the picture, roomy enough for what flies round it.
pub(super) fn ring_box(id: &'static str, banner_h: f32, avatar_size: f32, front: bool, at: (f32, f32)) -> AnyElement {
    let room = avatar_size * 0.6;
    div()
        .absolute()
        .left(px(at.0 - room))
        .top(px(banner_h - avatar_size * 0.60 - room + at.1))
        .size(px(avatar_size + room * 2.))
        .child(deco::ring(id, avatar_size / 2., front))
        .into_any_element()
}

/// Their thought bubble's words (kept in Bloxkeep, never sent to Roblox).
pub(super) fn bubble_of(user: i64) -> String {
    #[cfg(feature = "shot")]
    if let Ok(t) = std::env::var("BLOXKEEP_SHOT_BUBBLE") {
        return t;
    }
    crate::prefs::get(&format!("profileBubble:{user}")).and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

pub(super) fn edit_bubble(r: &mut Root, user: i64, window: &mut Window, cx: &mut Context<Root>) {
    r.profile.bubble_edit = true;
    let text = bubble_of(user);
    r.pf_bubble.update(cx, |s, cx| {
        s.set_value(text, window, cx);
        s.focus(window, cx);
    });
    cx.notify();
}

/// Enter in the bubble's box (or its tick): kept; empty words take the bubble away.
pub fn save_bubble(r: &mut Root, cx: &mut Context<Root>) {
    if !r.profile.bubble_edit {
        return;
    }
    let user = r.profile.of;
    let text: String = r.pf_bubble.read(cx).value().trim().chars().take(90).collect();
    crate::prefs::set(&format!("profileBubble:{user}"), if text.is_empty() { serde_json::Value::Null } else { json!(text) });
    r.profile.bubble_edit = false;
    super::emoji::close(r);
    cx.notify();
}

thread_local! {
    /// Banner pictures as uploaded, by id: their file once fetched (None while it comes, or when it can't be had).
    pub(super) static UPLOADED: std::cell::RefCell<std::collections::HashMap<i64, Option<String>>> = Default::default();
    /// When each was first drawn, for the smaller one under it to go once it has faded in.
    pub(super) static SHARP_SINCE: std::cell::RefCell<std::collections::HashMap<i64, std::time::Instant>> = Default::default();
}

/// A banner picture as it was uploaded (1024×576, roblox::uploaded_picture) once it is on this PC, asked for the
/// first time it is wanted; None meanwhile (the 768×432 one shows) or when Roblox names none.
pub(super) fn uploaded(asset: i64, cx: &mut Context<Root>) -> Option<String> {
    if asset <= 0 {
        return None;
    }
    if let Some(known) = UPLOADED.with(|u| u.borrow().get(&asset).cloned()) {
        return known;
    }
    UPLOADED.with(|u| u.borrow_mut().insert(asset, None));
    let dir = images::kept_dir("banners");
    let rx = crate::requests::uploaded_picture(asset, dir);
    cx.spawn(async move |this, cx| {
        if let Some(file) = rx.await.ok().flatten() {
            UPLOADED.with(|u| u.borrow_mut().insert(asset, Some(file.to_string_lossy().replace('\\', "/"))));
            let _ = this.update(cx, |_, cx| cx.notify());
        }
    })
    .detach();
    None
}

/// The thought bubble over their picture, two small rounds trailing down to it; its box while it is written.
pub(super) fn bubble(root: &Root, user: i64, own: bool, banner_h: f32, avatar_size: f32, left: f32, cx: &mut Context<Root>) -> Option<AnyElement> {
    let editing = own && root.profile.bubble_edit;
    #[cfg(feature = "shot")]
    let editing = editing || (own && std::env::var("BLOXKEEP_SHOT_EMOJI").is_ok());
    let text = bubble_of(user);
    if !own || (!editing && text.is_empty()) {
        return None;
    }
    let dot = |size: f32| div().absolute().size(px(size)).rounded_full().bg(c(RAISED)).border_1().border_color(c(LINE));
    let pill = div()
        .id("pf-bubble-text")
        .max_w(px(320.))
        .px(px(16.))
        .py(px(9.))
        .rounded(px(20.))
        .bg(c(RAISED))
        .border_1()
        .border_color(c(LINE))
        .text_size(px(T_M))
        .line_height(px(19.))
        .text_color(c(TEXT))
        .text_center();
    let pill = if editing {
        pill.w(px(300.)).flex().items_center().gap(px(6.)).child(div().flex_1().min_w_0().child(gpui_kit::component::input::Input::new(&root.pf_bubble).appearance(false).px_0())).child(super::emoji::button(root, "bubble", &root.pf_bubble, cx)).child(
            IconButton::new("pf-bubble-save", "check").size(24.).tip(root.tr("pf.bubble.save")).on_click(cx.listener(|r, _, _, cx| save_bubble(r, cx))),
        )
    } else {
        pill.cursor_pointer().child(text).on_click(cx.listener(move |r, _, window, cx| edit_bubble(r, user, window, cx)))
    };
    Some(
        div()
            .absolute()
            .left(px(left + avatar_size * 0.82))
            .top(px((banner_h - avatar_size * 0.60 - 66.).max(8.)))
            .child(div().relative().child(pill).child(dot(10.).left(px(8.)).bottom(px(-13.))).child(dot(6.).left(px(-1.)).bottom(px(-22.))).when(editing, |d| d.child(super::emoji::hanging(root, "bubble", PopAt::BelowRight(48.), cx))))
            .into_any_element(),
    )
}

pub fn want_shop(r: &mut Root, cx: &mut Context<Root>) {
    // An open thing: who owns it and the buyer's Robux, asked for the account whose tab is shown (again for another).
    if let Some(item) = &r.profile.item {
        if let Some((_, user, cookie)) = friends::signed(r).filter(|s| s.1 != item.me) {
            ask_item(r, user, cookie, cx);
        }
    }
    if r.profile.free {
        if r.profile.free_at.is_none_or(|t| t.elapsed() >= FREE_FRESH) && !r.profile.free_reading {
            read_free(r, cx);
        }
        return;
    }
    if r.profile.deals {
        if r.profile.deal_at.is_none_or(|t| t.elapsed() >= DEALS_FRESH) && !r.profile.deal_reading {
            read_deals(r, cx);
        }
        return;
    }
    if r.profile.asked.is_none() && !r.profile.reading {
        r.profile.asked = Some(String::new());
        // BLOXKEEP_SHOT_SHOP_FIND="wings": a hidden shot's Marketplace starts on that search.
        #[cfg(feature = "shot")]
        if let Ok(q) = std::env::var("BLOXKEEP_SHOT_SHOP_FIND") {
            r.profile.asked = Some(q);
        }
        page(r, cx);
    }
}

/// The name the app shows for the account whose tab is shown (the one a purchase is for).
pub fn buyer(root: &Root) -> String {
    friends::signed(root)
        .and_then(|s| root.accounts().iter().find(|a| Some(a.id.as_str()) == Some(s.0.as_str())).cloned())
        .and_then(|a| [a.label.as_str(), a.alias.as_str(), a.display_name.as_str(), a.username.as_str()].into_iter().find(|n| !n.is_empty()).map(str::to_string))
        .unwrap_or_default()
}

/// The app's accounts with a Roblox id, each with the name the app shows for it.
pub fn named(r: &Root) -> Vec<(i64, String)> {
    r.accounts()
        .iter()
        .filter_map(|a| {
            let user = Some(a.user_id as i64).filter(|u| *u > 0)?;
            let name = [a.label.as_str(), a.alias.as_str(), a.display_name.as_str(), a.username.as_str()].into_iter().find(|n| !n.is_empty()).unwrap_or_default().to_string();
            Some((user, name))
        })
        .collect()
}

/// Opens a thing's page in the catalog's place, and asks what its maker sells it for.
pub(super) fn open_item(r: &mut Root, ware: Ware, cx: &mut Context<Root>) {
    let (id, collectible) = (ware.id, ware.collectible.clone());
    r.profile.item = Some(ItemView { ware, offer: None, me: 0, robux: None, owners: None, mine: None, armed: false, busy: false, done: None, tried: None, trying: false, on_me: false, watched: crate::itemwatch::watching(id), resale: None, sellers: None, armed_copy: None, copies: None, pricing: None, arm_off: None, selling: false });
    // Its price history, when it is resold (a Limited): Roblox's own, for the chart under the card.
    if !r.profile.item.as_ref().is_some_and(|i| i.ware.bundle) {
        let c2 = collectible.clone();
        let rx = crate::requests::resale(id, c2);
        reply(rx, cx, move |r, got, cx| {
            if let Some(i) = r.profile.item.as_mut().filter(|i| i.ware.id == id && !i.ware.bundle) {
                i.resale = Some(got);
                cx.notify();
            }
        });
    } else if let Some(i) = r.profile.item.as_mut() {
        i.resale = Some(Ok(None));
    }
    if !collectible.is_empty() {
        return ask_sale(id, collectible, cx);
    }
    // A list that gave only its name and price (Limited deals): the rest is asked first. Taken as an old kind, a thing
    // on sale for 4,999 said it can't be bought.
    let bundle = r.profile.item.as_ref().is_some_and(|i| i.ware.bundle);
    let rx = roblox::run(move || roblox::ware_rest(id, bundle));
    reply(rx, cx, move |r, got, cx| {
        let Some(i) = r.profile.item.as_mut().filter(|i| i.ware.id == id && i.ware.bundle == bundle) else { return };
        cx.notify();
        match got {
            Ok(Some((maker, about, sold_by))) => {
                i.ware.maker = maker;
                i.ware.about = about;
                i.ware.collectible = sold_by.clone();
                // (What the account whose tab is shown has of it is asked again, its own copies too.)
                i.me = 0;
                ask_sale(id, sold_by, cx);
            }
            // (An old kind has no offer to ask for: it opens on roblox.com.)
            Ok(None) => i.offer = Some(Err(String::new())),
            Err(why) => {
                i.offer = Some(Err(String::new()));
                i.sellers = Some(Err(why));
            }
        }
    });
}

/// The offer for a thing opened, and the copies its owners resell.
fn ask_sale(id: i64, collectible: String, cx: &mut Context<Root>) {
    // The copies resold by their owners (a Limited): bought here too, from the cheapest.
    let c3 = collectible.clone();
    let rx = roblox::run(move || roblox::resellers(&c3));
    reply(rx, cx, move |r, got, cx| {
        if let Some(i) = r.profile.item.as_mut().filter(|i| i.ware.id == id) {
            i.sellers = Some(got);
            cx.notify();
        }
    });
    let rx = crate::requests::offer(collectible);
    reply(rx, cx, move |r, got, cx| {
        if let Some(i) = r.profile.item.as_mut().filter(|i| i.ware.id == id) {
            i.offer = Some(got);
            cx.notify();
        }
    });
}

/// The account's Robux and whether it owns the thing open: asked again after a while when Roblox didn't say (Buy stays
/// off until it does).
fn ask_buyer(r: &mut Root, user: i64, cookie: String, cx: &mut Context<Root>) {
    let pf = &mut r.profile;
    let Some(item) = pf.item.as_mut().filter(|i| i.me == user) else { return };
    let (id, bundle) = (item.ware.id, item.ware.bundle);
    let kind = if bundle { "Bundle" } else { "Asset" };
    let mine_cookie = cookie.clone();
    let quick = roblox::run(move || (roblox::robux(&mine_cookie, user), roblox::owns(kind, id, user, &mine_cookie)));
    cx.spawn(async move |this, cx| {
        // (No answer at all: left unknown, so Buy stays off; taking it as "not owned" could buy a second copy.)
        let (robux, mine) = quick.await.unwrap_or((None, None));
        let _ = this.update(cx, |r, cx| {
            let pf = &mut r.profile;
            if let Some(i) = pf.item.as_mut().filter(|i| i.ware.id == id && i.me == user) {
                i.robux = robux.or(i.robux);
                // Roblox didn't say (and not bought here): left unknown, Buy stays off.
                i.mine = if pf.bought.contains(&(user, id, bundle)) { Some(true) } else { mine };
                if i.mine.is_none() {
                    crate::ask::later(crate::pages::games::RETRY, cx, move |r, cx| {
                        if r.profile.item.as_ref().is_some_and(|i| i.ware.id == id && i.ware.bundle == bundle && i.me == user && i.mine.is_none()) {
                            ask_buyer(r, user, cookie, cx);
                        }
                    });
                }
                cx.notify();
            }
        });
    })
    .detach();
}

/// For the thing shown and the account whose tab is shown: that account's Robux, and which accounts own the thing.
pub(super) fn ask_item(r: &mut Root, user: i64, cookie: String, cx: &mut Context<Root>) {
    let users: Vec<i64> = named(r).into_iter().map(|a| a.0).collect();
    let pf = &mut r.profile;
    let Some(item) = pf.item.as_mut() else { return };
    item.me = user;
    item.robux = None;
    item.mine = None;
    // Everything of the account before: what it bought or tried on, a copy it was about to buy or sell.
    item.done = None;
    item.tried = None;
    item.trying = false;
    item.on_me = false;
    item.armed_copy = None;
    item.selling = false;
    item.armed = false;
    let (id, bundle) = (item.ware.id, item.ware.bundle);
    // (A purchase of it for this account still under way keeps Buy away until its answer comes.)
    item.busy = pf.buying.contains(&(user, id, bundle));
    let kind = if bundle { "Bundle" } else { "Asset" };
    // A Limited: this account's own copies, to sell here.
    item.copies = None;
    item.pricing = None;
    item.arm_off = None;
    if !item.ware.collectible.is_empty() {
        let (c, coll) = (cookie.clone(), item.ware.collectible.clone());
        let rx = roblox::run(move || roblox::own_copies(&c, user, &coll));
        reply(rx, cx, move |r, got, cx| {
            if let Some(i) = r.profile.item.as_mut().filter(|i| i.ware.id == id && i.me == user) {
                i.copies = Some(got);
                cx.notify();
            }
        });
    }
    // First this account's Robux and whether it owns it (Buy waits for these only), then every account's.
    ask_buyer(r, user, cookie.clone(), cx);
    let rx = crate::requests::owners(kind.into(), id, users, Some((user, cookie)));
    cx.spawn(async move |this, cx| {
        let Ok(owners) = rx.await else { return };
        let _ = this.update(cx, |r, cx| {
            let pf = &mut r.profile;
            if let Some(i) = pf.item.as_mut().filter(|i| i.ware.id == id && i.me == user) {
                let mut owners = owners;
                // (What this account bought already, though Roblox may not say so yet.)
                if pf.bought.contains(&(user, id, bundle)) && !owners.contains(&user) {
                    owners.push(user);
                }
                i.owners = Some(owners);
                // BLOXKEEP_SHOT_ITEM=armed: a hidden shot shows the page as after the first Buy click.
                #[cfg(feature = "shot")]
                if std::env::var("BLOXKEEP_SHOT_ITEM").as_deref() == Ok("armed") {
                    i.armed = true;
                }
                cx.notify();
            }
        });
    })
    .detach();
}

/// The second click: the thing is bought for the account whose tab is shown, at the price on the page.
pub(super) fn buy(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let pf = &mut r.profile;
    let Some(item) = pf.item.as_mut() else { return };
    let Some(Ok(offer)) = &item.offer else { return };
    let (id, bundle) = (item.ware.id, item.ware.bundle);
    if item.busy || !item.armed || item.me != user || !offer.open || pf.buying.contains(&(user, id, bundle)) {
        return;
    }
    let (collectible, price) = (item.ware.collectible.clone(), offer.price);
    item.busy = true;
    item.armed = false;
    item.done = None;
    pf.buying.push((user, id, bundle));
    let rx = crate::requests::buy(cookie, user, collectible, price);
    cx.spawn(async move |this, cx| {
        let done = rx.await.unwrap_or_else(|_| Err(String::new()));
        let _ = this.update(cx, |r, cx| {
            // Kept whatever is shown now, so it holds when this thing is shown again.
            crate::pages::games::stale_corner(r);
            let pf = &mut r.profile;
            pf.buying.retain(|b| *b != (user, id, bundle));
            if done.is_ok() && !pf.bought.contains(&(user, id, bundle)) {
                pf.bought.push((user, id, bundle));
            }
            // (Shown for another account by now: that one's Buy is its own.)
            if let Some(i) = pf.item.as_mut().filter(|i| i.ware.id == id && i.ware.bundle == bundle && i.me == user) {
                i.busy = false;
                if done.is_ok() {
                    i.robux = i.robux.map(|r| r - price);
                    i.mine = Some(true);
                    if !i.owners.as_ref().is_some_and(|l| l.contains(&user)) {
                        i.owners.get_or_insert_with(Vec::new).push(user);
                    }
                }
                i.done = Some(done);
            }
            cx.notify();
        });
    })
    .detach();
}

/// A thing's page: its picture and what it is, its maker's price, Buy (a first click arms it and says whose Robux, a
/// second buys), and the app's accounts that own it already.
/// Try on: the account shown, wearing the thing open, drawn by Roblox (nothing is changed on the account).
pub(super) fn try_on(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let Some(item) = r.profile.item.as_mut().filter(|i| !i.ware.bundle && !i.trying) else { return };
    // (Asked once per thing and account: shown again from what came.)
    if matches!(item.tried, Some(Ok(_))) && item.me == user {
        item.on_me = !item.on_me;
        return;
    }
    let id = item.ware.id;
    item.trying = true;
    item.on_me = true;
    item.tried = None;
    let rx = crate::requests::try_on(cookie, id);
    reply(rx, cx, move |r, got, cx| {
        if let Some(i) = r.profile.item.as_mut().filter(|i| i.ware.id == id && i.me == user) {
            i.trying = false;
            i.tried = Some(got);
            cx.notify();
        }
    });
}

pub(super) fn item_page(root: &Root, view: &ItemView, inner: f32, cx: &mut Context<Root>) -> AnyElement {
    let w = &view.ware;
    let (id, kind) = (w.id, if w.bundle { "bundle" } else { "asset" });
    let signed = friends::signed(root);
    let accounts = named(root);
    let me = signed.as_ref().map(|s| s.1).unwrap_or(0);
    let my_name = buyer(root);
    let said = |colour: u32, text: String| div().text_size(px(T_M)).text_color(c(colour)).child(text);
    let on_roblox = || Button::new("item-open", root.tr("shop.open")).icon("external").on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenRobloxPage { kind: kind.to_string(), id: id.to_string() })));

    let price_of = |p: i64| {
        if p == 0 {
            div().text_size(px(T_STAGE)).font_weight(FontWeight::BOLD).text_color(c(OK)).child(root.tr("shop.free"))
        } else {
            div().flex().items_center().gap(px(8.)).child(icon("robux", 18., c(TEXT))).child(div().text_size(px(T_TITLE)).font_weight(FontWeight::BOLD).font_features(tnum()).child(thousands(p)))
        }
    };
    let buying: Div = match &view.offer {
        None => div().child(said(MUTED, root.tr("av.reading"))),
        Some(Ok(o)) if o.open => {
            let price = o.price;
            let owned = me > 0 && (view.mine == Some(true) || view.owners.as_ref().is_some_and(|l| l.contains(&me)));
            let short = view.robux.is_some_and(|r| r < price);
            let act: Div = if signed.is_none() {
                // What is missing, and the way to it: an account signed in is added here (the app's own Add account).
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(10.))
                    .child(said(MUTED, root.tr("shop.needAccount")))
                    .child(Button::new("item-add-acc", root.tr("acc.add")).icon("plus").primary().on_click(cx.listener(|r, _, _, cx| r.add_account(cx))))
            } else if matches!(view.done, Some(Ok(()))) {
                div().child(said(OK, root.tr("shop.bought")))
            } else if owned {
                div().child(said(OK, root.tr("shop.have")))
            } else if view.busy {
                div().flex().child(Button::new("item-buying", root.tr("shop.buying")).primary().disabled(true))
            } else if short {
                div().child(said(WARN, root.i18n.tv("shop.short", &[("n", &thousands(view.robux.unwrap_or(0)))])))
            } else if view.armed {
                let whose = if price == 0 { root.i18n.tv("shop.chargeFree", &[("who", &my_name)]) } else { root.i18n.tv("shop.charge", &[("n", &thousands(price)), ("who", &my_name)]) };
                let after = view.robux.filter(|_| price > 0).map(|r| root.i18n.tv("shop.after", &[("n", &thousands(r - price))]));
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().flex().flex_col().gap(px(2.)).child(said(TEXT, whose)).children(after.map(|a| said(MUTED, a))))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(Button::new("item-confirm", root.tr("shop.confirm")).primary().on_click(cx.listener(|r, _, _, cx| {
                                buy(r, cx);
                                cx.notify();
                            })))
                            .child(Button::new("item-cancel", root.tr("gp.cancel")).on_click(cx.listener(|r, _, _, cx| {
                                if let Some(i) = r.profile.item.as_mut() {
                                    i.armed = false;
                                }
                                cx.notify();
                            }))),
                    )
            } else {
                // (Armed only once the account's Robux and what it owns are known: nothing is bought blind.)
                div().flex().child(Button::new("item-buy", root.tr(if price == 0 { "shop.get" } else { "shop.buy" })).primary().disabled(view.me != me || view.mine.is_none()).on_click(cx.listener(|r, _, _, cx| {
                    if let Some(i) = r.profile.item.as_mut() {
                        i.armed = true;
                        i.done = None;
                    }
                    cx.notify();
                })))
            };
            let failed = match &view.done {
                Some(Err(why)) => Some(match why.as_str() {
                    "price" => root.tr("shop.moved"),
                    "off" => root.tr("shop.closed"),
                    why => root.i18n.tv("shop.refused", &[("why", crate::net::why_words(&root.i18n, why).as_str())]),
                }),
                _ => None,
            };
            div().flex().flex_col().gap(px(14.)).child(price_of(price)).child(act).children(failed.map(|f| said(WARN, f)))
        }
        // Off sale, sold only inside a game, resold by owners, or an old kind: Roblox's own page has what there is.
        // Resold by its owners: their copies, bought here.
        Some(_) if matches!(&view.sellers, Some(Ok(l)) if !l.is_empty()) => match &view.sellers {
            Some(Ok(l)) => resale_panel(root, view, l, cx),
            _ => div(),
        },
        // (Its owners' copies not in yet, or not to be had: not the same as nobody selling one.)
        Some(_) if view.sellers.is_none() && !w.collectible.is_empty() => div().child(said(MUTED, root.tr("av.reading"))),
        Some(_) => {
            let words = match &view.sellers {
                Some(Err(why)) => root.i18n.tv("shop.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]),
                _ => root.tr("shop.notHere"),
            };
            div().flex().flex_col().gap(px(12.)).items_start().child(said(MUTED, words)).child(on_roblox())
        }
    };

    // (On the account, once tried: Roblox's drawing of it wearing the thing, in the thing's place.)
    let worn = view.tried.as_ref().and_then(|t| t.as_ref().ok()).filter(|_| view.on_me).cloned();
    let shown = worn.clone().unwrap_or_else(|| w.pic.clone());
    let pic = (!shown.is_empty()).then(|| images::pic_pair(&shown, 200., 200., cx)).flatten();
    let lost = !shown.is_empty() && images::failed(&shown, cx);
    let watch_btn = (!w.bundle).then(|| {
        let ware = w.clone();
        Button::new("item-watch", root.tr(if view.watched { "watch.on" } else { "watch.add" }))
            .icon("bell")
            .small()
            .when(view.watched, |b| b.tint())
            .on_click(cx.listener(move |r, _, _, cx| {
                match crate::itemwatch::toggle(ware.id, &ware.name, &ware.pic, &ware.maker, &ware.collectible) {
                    Ok(on) => {
                        if let Some(i) = r.profile.item.as_mut() {
                            i.watched = on;
                        }
                        r.profile.watch = crate::itemwatch::list();
                        r.toast = Some((r.tr(if on { "watch.added" } else { "watch.removed" }), "ok".into()));
                    }
                    Err(why) => r.toast = Some((if why == "full" { r.i18n.tv("watch.full", &[("n", &crate::itemwatch::MOST.to_string())]) } else { why }, "bad".into())),
                }
                cx.notify();
            }))
    });
    let try_row = (!w.bundle).then(|| {
        let why = view.tried.as_ref().and_then(|t| t.as_ref().err()).filter(|_| !view.trying).map(|_| root.tr("shop.tryFailed"));
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .children(watch_btn)
            .when(signed.is_some(), |d| d.child(
                Button::new("item-try", root.tr(if view.trying { "shop.trying" } else if worn.is_some() { "shop.tryOff" } else { "shop.try" }))
                    .icon("user")
                    .small()
                    .disabled(view.trying)
                    .on_click(cx.listener(|r, _, _, cx| {
                        try_on(r, cx);
                        cx.notify();
                    })),
            ))
            .children(why.map(|t| div().text_size(px(T_S)).text_color(c(WARN)).child(t)))
    });
    // At the right of a wide card, what it is in facts (as a profile's header has them): its kind, its maker, its
    // Roblox ID, and which of the accounts have it. Without them the right 60 % of the card stood empty (review 3f.2).
    let facts_side = (inner >= 1000.).then(|| {
        let mut known: Vec<(String, String)> = Vec::new();
        if w.bundle {
            known.push((root.tr("shop.f.kind"), root.tr("shop.f.bundle")));
        }
        if !w.maker.is_empty() {
            known.push((root.tr("shop.f.maker"), w.maker.clone()));
        }
        known.push((root.tr("pf.id"), w.id.to_string()));
        if let Some(l) = view.owners.as_ref() {
            known.push((root.tr("shop.f.owners"), l.iter().filter(|u| accounts.iter().any(|a| a.0 == **u)).count().to_string()));
        }
        div()
            .w(px(320.))
            .flex_none()
            .self_stretch()
            .pl(px(28.))
            .border_l_1()
            .border_color(c(LINE))
            .flex()
            .flex_wrap()
            .content_start()
            .pt(px(6.))
            .gap_x(px(20.))
            .gap_y(px(18.))
            .children(known.into_iter().map(|(name, value)| {
                div()
                    .w(px(130.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(name))
                    .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).truncate().child(value))
            }))
    });
    let card = surface()
        .p(px(18.))
        .flex()
        .items_start()
        .gap(px(22.))
        // (The thing on a lit square with its hairline, as its tile in the Marketplace is: on the card's own ground it
        // had no edge, review 3f.2.)
        .child(div().size(px(216.)).flex_none().rounded(px(R_L)).bg(c(RAISED)).border_1().border_color(c(LINE)).overflow_hidden().flex().items_center().justify_center().map(|d| match pic {
                Some((src, key)) => d.child(fade_in(img(src).size(px(200.)).object_fit(ObjectFit::Contain), &key)),
                None if lost => d.gap(px(6.)).text_size(px(T_S)).text_color(c(MUTED)).child(icon("image", 13., c(MUTED))).child(root.tr("news.noPicture")),
                None => d.child(icon("image", 28., c(DIM))),
            }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(div().flex().flex_col().gap(px(4.)).child(div().text_size(px(T_TITLE)).font_weight(FontWeight::BOLD).child(w.name.clone())).child(div().text_size(px(T_M)).text_color(c(MUTED)).truncate().child(w.maker.clone())))
                .child(buying)
                .children(own_copies(root, view, cx))
                .children(try_row)
                .when(!w.about.is_empty(), |d| d.child(div().max_h(px(100.)).overflow_hidden().text_size(px(T_M)).text_color(c(TEXT_2)).line_height(px(20.)).child(w.about.clone()))),
        )
        .children(facts_side)
        .when(matches!(&view.offer, Some(Ok(o)) if o.open), |d| d.child(IconButton::new("item-ext", "external").size(H_M).tip(root.tr("shop.open")).on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenRobloxPage { kind: kind.to_string(), id: id.to_string() })))));

    let have: AnyElement = match &view.owners {
        None if signed.is_none() => div().into_any_element(),
        None => said(MUTED, root.tr("av.reading")).into_any_element(),
        Some(l) if l.is_empty() => said(MUTED, root.tr("shop.ownersNone")).into_any_element(),
        Some(l) => div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(l.iter().filter_map(|user| accounts.iter().find(|a| a.0 == *user)).map(|(_, name)| {
                div().h(px(TOOL_H)).px(px(12.)).flex().items_center().gap(px(6.)).rounded(px(R_S)).bg(ca(OK, 0.12)).text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(OK)).child(icon("check", 13., c(OK))).child(name.clone())
            }))
            .into_any_element(),
    };

    // More of what the Marketplace was showing when this was picked (two rows of it), so the next thing is one press
    // away and the page isn't an island.
    let (cols, tile_w) = ware_fit(inner);
    let more: Vec<AnyElement> = match &root.profile.wares {
        Some(Ok(l)) => l.iter().filter(|x| !(x.id == w.id && x.bundle == w.bundle)).take(cols as usize * 2).enumerate().map(|(n, x)| ware_tile(root, "item-more", n, x, tile_w, cx)).collect(),
        _ => Vec::new(),
    };

    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            crate::scrolled::body("item-body", 
                div()
                    .px(px(PAGE_X))
                    .pb(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(SECTION_GAP))
                    .child(card)
                    .when_some(view.resale.as_ref().and_then(|r| r.as_ref().ok()).and_then(Option::as_ref), |d, sales| d.child(crate::pages::price_chart::view(root, sales, inner, cx)))
                    .when(signed.is_some(), |d| d.child(div().flex().flex_col().gap(px(12.)).child(section_head(root.tr("shop.owners"), None)).child(have)))
                    .when(!more.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(12.))
                                .child(section_head(root.tr("shop.more"), None))
                                .child(div().mx(px(-6.)).flex().flex_wrap().gap(px(SGAP)).children(more)),
                        )
                    }),
            ),
        )
        .into_any_element()
}

/// A list of the Marketplace's that couldn't be read: why (`key`'s words), and Retry.
fn failed(root: &Root, id: &'static str, key: &str, why: &str, retry: fn(&mut Root, &mut Context<Root>), cx: &mut Context<Root>) -> AnyElement {
    friends::blank(
        "alert",
        root.i18n.tv(key, &[("why", crate::net::why_words(&root.i18n, why).as_str())]),
        Some(Button::new(id, root.tr("fr.retry")).icon("refresh").on_click(cx.listener(move |r, _, _, cx| {
            retry(r, cx);
            cx.notify();
        }))),
    )
    .into_any_element()
}

/// Tiles still on their way for a list that takes Roblox many seconds, with what is being done said over them: grey tiles
/// alone looked stuck.
fn long_wait(words: String, tile_w: f32) -> AnyElement {
    div()
        .flex_1()
        .px(px(PAGE_X))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(div().h(px(TOOL_H)).flex().items_center().gap(px(8.)).text_size(px(T_M)).text_color(c(TEXT_2)).child(spinner(15., c(FACE))).child(words))
        .child(waiting_tiles(14, tile_w - 12., 14.))
        .into_any_element()
}

/// Limited deals' list, read (roblox::limited_deals); once it is in, the page is drawn again when it has got old, which
/// reads it again if Limited deals is still what is shown.
pub(super) fn read_deals(r: &mut Root, cx: &mut Context<Root>) {
    r.profile.deal_reading = true;
    let rx = roblox::run(|| roblox::limited_deals(DEAL_LEAST));
    cx.spawn(async move |this, cx| {
        let got = rx.await.unwrap_or_else(|_| Err(String::new()));
        let _ = this.update(cx, |r, cx| {
            let p = &mut r.profile;
            p.deal_reading = false;
            p.deal_at = Some(std::time::Instant::now());
            match got {
                Ok(list) => p.deal_list = Some(Ok(list)),
                // A later read that fails leaves what is shown.
                Err(e) if !matches!(p.deal_list, Some(Ok(_))) => p.deal_list = Some(Err(e)),
                Err(_) => {}
            }
            cx.notify();
        });
        cx.background_executor().timer(DEALS_FRESH + std::time::Duration::from_millis(200)).await;
        let _ = this.update(cx, |r, cx| {
            if r.profile.deals && r.page == crate::pages::Page::Games && r.games.view == crate::pages::games::View::Shop {
                cx.notify();
            }
        });
    })
    .detach();
}

/// New free's list, read (roblox::free_new); and once it is in, the page is drawn again when the list has got old, which
/// reads it again if New free is still what is shown (nothing is read while it isn't).
pub(super) fn read_free(r: &mut Root, cx: &mut Context<Root>) {
    r.profile.free_reading = true;
    let rx = roblox::run(roblox::free_new);
    cx.spawn(async move |this, cx| {
        let got = rx.await.unwrap_or_else(|_| Err(String::new()));
        let _ = this.update(cx, |r, cx| {
            let p = &mut r.profile;
            p.free_reading = false;
            p.free_at = Some(std::time::Instant::now());
            match got {
                Ok(list) => {
                    match &mut p.free_known {
                        Some(known) => {
                            for f in &list {
                                if known.insert(f.id) {
                                    p.free_fresh.insert(f.id);
                                }
                            }
                        }
                        None => p.free_known = Some(list.iter().map(|f| f.id).collect()),
                    }
                    // What came since the first read leads, then the most left: a real giveaway (many of a thing)
                    // over the one-of-a-kind things that fill Roblox's own order.
                    let mut list = list;
                    list.sort_by_key(|f| (!p.free_fresh.contains(&f.id), std::cmp::Reverse(f.left)));
                    #[cfg(feature = "shot")]
                    crate::near::shot_many(&mut list);
                    p.frees = Some(Ok(list));
                    // BLOXKEEP_SHOT_FREE_OPEN=1: a hidden shot opens the first one's game, as its button does.
                    #[cfg(feature = "shot")]
                    if std::env::var("BLOXKEEP_SHOT_FREE_OPEN").is_ok() {
                        let first = match &r.profile.frees {
                            Some(Ok(l)) => l.iter().find(|f| f.place > 0).map(|f| (f.place, f.game.clone())),
                            _ => None,
                        };
                        if let Some((place, game)) = first {
                            open_game(r, place, &game);
                        }
                    }
                }
                // A later read that fails leaves what is shown.
                Err(e) if !matches!(p.frees, Some(Ok(_))) => p.frees = Some(Err(e)),
                Err(_) => {}
            }
            cx.notify();
        });
        cx.background_executor().timer(FREE_FRESH + std::time::Duration::from_millis(200)).await;
        let _ = this.update(cx, |r, cx| {
            if r.profile.free && r.page == crate::pages::Page::Games && r.games.view == crate::pages::games::View::Shop {
                cx.notify();
            }
        });
    })
    .detach();
}

/// The search box's words (Enter), or the front shelf again when it was emptied.
pub fn shop_find(r: &mut Root, cx: &mut Context<Root>) {
    let q = r.shop_search.read(cx).value().trim().to_string();
    // (The same words again after a failed read ask again.)
    if r.profile.asked.as_deref() == Some(q.as_str()) && !matches!(r.profile.wares, Some(Err(_))) {
        return;
    }
    r.profile.asked = Some(q);
    r.profile.wares = None;
    r.profile.wares_at = 0;
    r.profile.next.clear();
    r.profile.reading = false;
    page(r, cx);
    cx.notify();
}

/// The kinds of thing the Marketplace can be narrowed to (roblox.com's catalog's own): the word, and how the search
/// says it.
pub(super) const CATS: [(&str, &str); 5] = [
    ("shop.all", "&Category=1"),
    ("shop.cat.clothing", "&Category=3"),
    ("shop.cat.accessories", "&Category=11"),
    ("shop.cat.animations", "&Category=12"),
    ("shop.cat.limiteds", "&Category=1&SalesTypeFilter=2"),
];
/// The orders: the word, and how the search says it. The first is Roblox's own: the best sellers on the front shelf,
/// the best match for words.
pub(super) const SORTS: [(&str, &str); 4] = [("shop.sort.top", ""), ("shop.sort.fav", "&SortType=1"), ("shop.sort.new", "&SortType=3"), ("shop.sort.low", "&SortType=4&MinPrice=1")];

/// The filters as the search says them, for words asked (or none), with the price and maker filters (`extra`).
pub(super) fn filters(cat: usize, sort: usize, words: bool, extra: &str) -> String {
    let by = match SORTS.get(sort).map(|s| s.1) {
        Some("") | None if !words => "&SortType=2",
        Some(s) => s,
        None => "",
    };
    // (A price from of its own replaces the lowest-price order's MinPrice=1.)
    let by = if extra.contains("MinPrice") { by.replace("&MinPrice=1", "") } else { by.to_string() };
    format!("{}{by}{extra}", CATS.get(cat).map(|c| c.1).unwrap_or("&Category=1"))
}

/// The price and maker filters as the catalog's search takes them (MinPrice, MaxPrice, CreatorName: the names its search
/// answers to, as roblox.com's catalog filters send them).
pub(super) fn extra_of(pf: &super::Data) -> String {
    let mut s = String::new();
    if let Some(n) = pf.price_from {
        s += &format!("&MinPrice={n}");
    }
    if let Some(n) = pf.price_to {
        s += &format!("&MaxPrice={n}");
    }
    if !pf.maker.is_empty() {
        s += &format!("&CreatorName={}", percent_encoding::utf8_percent_encode(&pf.maker, percent_encoding::NON_ALPHANUMERIC));
    }
    if pf.limited {
        s += "&salesTypeFilter=2";
    }
    s
}

/// How many of the price and maker filters are on.
fn filters_on(pf: &super::Data) -> usize {
    pf.price_from.is_some() as usize + pf.price_to.is_some() as usize + !pf.maker.is_empty() as usize + pf.limited as usize
}

/// The filters' boxes taken in (a price that isn't a number is no filter), and the first page read again.
pub fn apply_filters(r: &mut Root, cx: &mut Context<Root>) {
    let num = |s: String| s.chars().filter(char::is_ascii_digit).collect::<String>().parse::<i64>().ok();
    let from = num(r.shop_min.read(cx).value().to_string());
    let to = num(r.shop_max.read(cx).value().to_string());
    let maker = r.shop_maker.read(cx).value().trim().to_string();
    let pf = &mut r.profile;
    pf.fil_open = false;
    if (pf.price_from, pf.price_to, pf.maker.as_str(), pf.limited) == (from, to, maker.as_str(), pf.limited_pick) {
        cx.notify();
        return;
    }
    (pf.price_from, pf.price_to, pf.maker, pf.limited) = (from, to, maker, pf.limited_pick);
    pf.free = false;
    pf.watch_view = false;
    pf.deals = false;
    pf.wares = None;
    pf.wares_at = 0;
    pf.next.clear();
    pf.reading = false;
    if pf.asked.is_none() {
        pf.asked = Some(String::new());
    }
    page(r, cx);
    cx.notify();
}

/// Every price and maker filter off: the boxes emptied, the first page read again.
fn clear_filters(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    for b in [r.shop_min.clone(), r.shop_max.clone(), r.shop_maker.clone()] {
        b.update(cx, |s, cx| s.set_value("", window, cx));
    }
    r.profile.limited_pick = false;
    apply_filters(r, cx);
}

/// The Marketplace narrowed or ordered another way: what it holds goes, and its first page is read again.
pub(super) fn refilter(r: &mut Root, cat: usize, sort: usize, cx: &mut Context<Root>) {
    r.profile.free = false;
    r.profile.watch_view = false;
    r.profile.deals = false;
    if r.profile.cat == cat && r.profile.sort == sort {
        return;
    }
    r.profile.cat = cat;
    r.profile.sort = sort;
    r.profile.wares = None;
    r.profile.wares_at = 0;
    r.profile.next.clear();
    r.profile.reading = false;
    if r.profile.asked.is_none() {
        r.profile.asked = Some(String::new());
    }
    page(r, cx);
}

/// The next page of what is asked (its first, when nothing is held yet).
pub(super) fn page(r: &mut Root, cx: &mut Context<Root>) {
    let Some(q) = r.profile.asked.clone() else { return };
    let cursor = if r.profile.wares.is_some() { r.profile.next.clone() } else { String::new() };
    r.profile.reading = true;
    let ask = q.clone();
    let ticket = crate::pages::avatar::ticket();
    r.profile.page_ask = ticket;
    let (cat, sort) = (r.profile.cat, r.profile.sort);
    let extra = extra_of(&r.profile);
    let by = filters(cat, sort, !q.is_empty(), &extra);
    let rx = crate::requests::catalog(ask, cursor, by);
    reply(rx, cx, move |r, got, cx| {
        // A page for words, or filters, no longer asked is dropped; so is one overtaken by a newer ask (the same
        // words asked again after others: their first page would come twice).
        if r.profile.asked.as_deref() != Some(q.as_str()) || (r.profile.cat, r.profile.sort) != (cat, sort) || extra_of(&r.profile) != extra || r.profile.page_ask != ticket {
            return;
        }
        r.profile.reading = false;
        match (got, &mut r.profile.wares) {
            (Ok((more, next)), Some(Ok(have))) => {
                have.extend(more);
                r.profile.next = next;
            }
            (Ok((first, next)), _) => {
                // BLOXKEEP_SHOT_ITEM=1: a hidden shot opens the first thing that has a price (the first of
                // all when none has).
                #[cfg(feature = "shot")]
                // (BLOXKEEP_SHOT_ITEM=<asset id>: that one, e.g. 1365767, a Limited with a price history.)
                #[cfg(feature = "shot")]
                let picked = std::env::var("BLOXKEEP_SHOT_ITEM").ok().and_then(|v| v.parse::<i64>().ok()).filter(|id| *id > 1);
                #[cfg(feature = "shot")]
                let shown = picked.map(|id| Ware { id, name: "Valkyrie Helm".into(), maker: "Roblox".into(), ..Default::default() }).or_else(|| std::env::var("BLOXKEEP_SHOT_ITEM").ok().and_then(|_| first.iter().find(|w| w.price.is_some_and(|p| p > 0) && !w.collectible.is_empty()).or(first.iter().find(|w| !w.collectible.is_empty())).cloned()));
                #[cfg(feature = "shot")]
                let mut first = first;
                #[cfg(feature = "shot")]
                crate::near::shot_many(&mut first);
                r.profile.wares = Some(Ok(first));
                r.profile.next = next;
                #[cfg(feature = "shot")]
                if let Some(w) = shown {
                    open_item(r, w, cx);
                }
            }
            // A later page that fails leaves what is shown; More asks for it again.
            (Err(_), Some(Ok(_))) => {}
            (Err(e), _) => r.profile.wares = Some(Err(e)),
        }
        cx.notify();
    });
}

/// How the Marketplace's tiles fit a width: how many a row, and a tile's width (with its padding).
pub(super) fn ware_fit(inner: f32) -> (f32, f32) {
    let cols = ((inner + 12. + SGAP) / (TILE + 12. + SGAP)).floor().max(1.);
    (cols, ((inner + 12. - SGAP * (cols - 1.)) / cols).floor())
}

/// A thing of a profile's Collections, as the Marketplace's tile: a press opens its page in the Marketplace.
pub(super) fn collected_tile(root: &Root, n: usize, w: &Ware, tile_w: f32, cx: &mut Context<Root>) -> AnyElement {
    let ware = w.clone();
    let price = match w.price {
        None => div().text_color(c(MUTED)).child(root.tr("shop.off")),
        Some(0) => div().text_color(c(OK)).child(root.tr("shop.free")),
        Some(r) => div().flex().items_center().gap(px(4.)).text_color(c(TEXT)).font_features(tnum()).child(icon("robux", 13., c(TEXT))).child(thousands(r)),
    };
    hot(("pf-col", n))
        .w(px(tile_w))
        .p(px(6.))
        .cursor_pointer()
        .rounded(px(R_L + 4.))
        .lift(2.)
        .flex()
        .flex_col()
        .on_click(cx.listener(move |r, _, _, cx| {
            r.games.view = crate::pages::games::View::Shop;
            open_item(r, ware.clone(), cx);
            cx.notify();
        }))
        .child(crate::pages::avatar::tile_zoomed(tile_w - 14., &w.pic, w.name.clone(), false, Some(root.tr("news.noPicture").into()), 1., cx).flex_1().child(div().px(px(2.)).pb(px(4.)).text_size(px(T_M)).font_weight(FontWeight::MEDIUM).child(price)))
        .into_any_element()
}

/// A thing on sale as a tile: its picture, name and price. A press opens its page here.
pub(super) fn ware_tile(root: &Root, key: &'static str, n: usize, w: &Ware, tile_w: f32, cx: &mut Context<Root>) -> AnyElement {
    let ware = w.clone();
    let price = match w.price {
        None => div().text_color(c(MUTED)).child(root.tr("shop.off")),
        Some(0) => div().text_color(c(OK)).child(root.tr("shop.free")),
        Some(r) => div().flex().items_center().gap(px(4.)).text_color(c(TEXT)).font_features(tnum()).child(icon("robux", 13., c(TEXT))).child(thousands(r)),
    };
    // (Its own padding is the ground that comes up under the mouse; the focus ring takes a pixel each side.)
    hot((key, n))
        .w(px(tile_w))
        .p(px(6.))
        .cursor_pointer()
        .rounded(px(R_L + 4.))
        .lift(2.)
        // (A column, so the tile stands as tall as its row's tallest and the prices line up under one-line names.)
        .flex()
        .flex_col()
        .on_click(cx.listener(move |r, _, _, cx| {
            open_item(r, ware.clone(), cx);
            cx.notify();
        }))
        .child(crate::pages::avatar::tile_zoomed(tile_w - 14., &w.pic, w.name.clone(), false, Some(root.tr("news.noPicture").into()), if w.bundle { 1.3 } else { 1. }, cx).flex_1().child(div().px(px(2.)).pb(px(4.)).text_size(px(T_M)).font_weight(FontWeight::MEDIUM).child(price)))
        .into_any_element()
}

pub fn shop(root: &Root, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let pf = &root.profile;
    let inner = width - 2. * (PAGE_X);
    let (cols, tile_w) = ware_fit(inner);
    let shell = div().id("shop").relative().size_full().rounded(px(R_PANEL)).bg(c(PANEL)).overflow_hidden().flex().flex_col();
    let header = div()
        .flex_none()
        .px(px(PAGE_X))
        .pt(px(18.))
        .pb(px(18.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(crate::pages::games::brand(root))
        // (Back beside the logo, where the profile's pages have it.)
        .when(pf.item.is_some(), |d| {
            d.child(Button::new("item-back", root.tr("nav.shop")).icon("chevronLeft").small().on_click(cx.listener(|r, _, _, cx| {
                r.profile.item = None;
                cx.notify();
            })))
        })
        .relative().child(crate::pages::games::island(root, cx))
        .child(div().flex_1())
        .when(!pf.free && !pf.deals && pf.item.is_none(), |d| d.child(div().w(px(if width < 900. { 220. } else { 300. })).min_w(px(140.)).flex_shrink(1.).child(field(&root.shop_search, Some("search")))));
    // Under it: the whole catalog, or the free limiteds in stock.
    // The kinds of thing as the page's filters (the one shown the yellow block), then, past a hairline, New free (a list
    // of its own); the order at the right, a quiet tool that opens its short list.
    let sort = pf.sort;
    let kinds = div()
        .flex_none()
        .px(px(PAGE_X))
        .pb(px(16.))
        .flex()
        // (The filters stand on the first line when the kinds take two.)
        .items_start()
        .gap(px(8.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .relative()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(4.))
                .child(flow_from("shop-kinds"))
                .children(CATS.iter().enumerate().map(|(i, (key, _))| {
                    let on = !pf.free && !pf.watch_view && !pf.deals && pf.cat == i;
                    chip(("shop-cat", i), on).child(root.tr(key)).on_click(cx.listener(move |r, _, _, cx| {
                        refilter(r, i, sort, cx);
                        cx.notify();
                    }))
                }))
                // (No rule where the kinds wrap: it would hang at the end of the first line.)
                .when(inner >= 1080., |d| d.child(tool_rule()))
                .child(chip("shop-kind-free", pf.free).child(icon("tag", 15., c(if pf.free { INK } else { MUTED }))).child(root.tr("shop.freeNew")).on_click(cx.listener(|r, _, _, cx| {
                    r.profile.free = true;
                    r.profile.watch_view = false;
                    r.profile.deals = false;
                    cx.notify();
                })))
                .child(chip("shop-kind-deals", pf.deals).child(icon("activity", 15., c(if pf.deals { INK } else { MUTED }))).child(root.tr("shop.deals")).on_click(cx.listener(|r, _, _, cx| {
                    r.profile.deals = true;
                    r.profile.free = false;
                    r.profile.watch_view = false;
                    cx.notify();
                })))
                .child({
                    let on = pf.watch_view;
                    let fresh = pf.watch.iter().any(|w| w.fresh);
                    chip("shop-kind-watch", on)
                        .child(icon("bell", 15., c(if on { INK } else { MUTED })))
                        .child(root.tr("watch.title"))
                        .when(!pf.watch.is_empty(), |d| d.child(chip_count(pf.watch.len(), on)))
                        .when(fresh && !on, |d| d.child(div().size(px(7.)).rounded_full().bg(c(OK))))
                        .on_click(cx.listener(|r, _, _, cx| {
                            r.profile.watch_view = true;
                            r.profile.free = false;
                            r.profile.deals = false;
                            r.profile.watch = crate::itemwatch::list();
                            crate::itemwatch::seen();
                            cx.notify();
                        }))
                })
                .child(flow_to()),
        )
        .when(!pf.free && !pf.watch_view && !pf.deals, |d| {
            // (Their values alone in a window with no room for their names too: the filters wrapped to a second line.)
            let named = inner >= 1080.;
            d.child(filter_drop(root, named, cx)).child(sort_drop(root, named, cx))
        });
    if let Some(view) = &pf.item {
        return shell.child(header).child(item_page(root, view, inner, cx));
    }
    if pf.free {
        return shell.child(header).child(kinds).child(frees(root, tile_w, cx));
    }
    if pf.watch_view {
        return shell.child(header).child(kinds).child(watch_list(root, inner, cx));
    }
    if pf.deals {
        return shell.child(header).child(kinds).child(deals(root, tile_w, cx));
    }

    // BLOXKEEP_SHOT_WAITING=1: a hidden shot keeps the Marketplace as it is while its first page is on its way.
    #[cfg(feature = "shot")]
    let held = std::env::var("BLOXKEEP_SHOT_WAITING").is_ok();
    #[cfg(not(feature = "shot"))]
    let held = false;
    let body: AnyElement = match &pf.wares {
        _ if held => div().flex_1().px(px(PAGE_X)).child(waiting_tiles(cols as usize * 2, tile_w - 12., 14.)).into_any_element(),
        None => div().flex_1().px(px(PAGE_X)).child(waiting_tiles(cols as usize * 2, tile_w - 12., 14.)).into_any_element(),
        Some(Err(why)) => failed(root, "shop-retry", "shop.failed", why, |r, cx| {
            r.profile.wares = None;
            r.profile.next.clear();
            page(r, cx);
        }, cx),
        Some(Ok(l)) if l.is_empty() => friends::blank("search", root.tr("shop.none"), None).into_any_element(),
        Some(Ok(all)) => {
            // A page of them at a time (crate::pages::pager): only its tiles made, its pictures asked for.
            const PER: usize = crate::pages::LIST_PAGE;
            let at = crate::pages::page_in(pf.wares_at, all.len(), PER, pf.reading);
            let off = at * PER;
            let l = &all[off.min(all.len())..(off + PER).min(all.len())];
            let key = crate::near::sig((at, all.len(), l.first().map(|w| w.id)));
            let tiles = if l.is_empty() {
                waiting_tiles(cols as usize * 2, tile_w - 12., 14.)
            } else {
                crate::near::tiles_in(Some(&crate::scrolled::handle("shop-body")), "shop-wares", l.len(), tile_w, SGAP, key, false, tile_w + 80., |n| ware_tile(root, "shop-ware", off + n, &l[n], tile_w, cx)).into_any_element()
            };
            let pager = crate::pages::pager(root, "shop-page", at, PER, all.len(), !pf.next.is_empty(), pf.reading, |r, to, cx| {
                r.profile.wares_at = to;
                let have = r.profile.wares.as_ref().and_then(|w| w.as_ref().ok()).map_or(0, Vec::len);
                if !r.profile.reading && crate::pages::page_wants_more(to, have, PER, !r.profile.next.is_empty()) {
                    page(r, cx);
                }
                crate::scrolled::handle("shop-body").set_offset(point(px(0.), px(0.)));
                cx.notify();
            }, cx);
            crate::scrolled::body("shop-body", 
                    div().px(px(PAGE_X)).pt(px(4.)).pb(px(24.)).flex().flex_col().gap(px(18.)).child(div().mx(px(-6.)).child(tiles)).children(pager),
                )
                .into_any_element()
        }
    };
    shell.child(header).child(kinds).child(body)
}

/// The Marketplace's order: "Sort: Best selling ▾", its short list under it (the one in use ticked).
pub(super) fn sort_drop(root: &Root, named: bool, cx: &mut Context<Root>) -> Div {
    let pf = &root.profile;
    let open = pf.sort_open;
    let words = pf.asked.as_deref().is_some_and(|q| !q.is_empty());
    // (Roblox's own order is the best match for words, the best sellers without.)
    let name_of = |i: usize| if i == 0 && words { root.tr("shop.sort.match") } else { root.tr(SORTS[i].0) };
    let button = tool("shop-sort", Some("sort"), open).child(tool_words(named.then(|| root.tr("shop.sort")), name_of(pf.sort.min(SORTS.len() - 1)))).child(tool_chev()).on_click(cx.listener(|r, _, _, cx| {
        // A click outside the open list closed it just now: this click on its own button only closes it.
        let just = r.profile.sort_closed.is_some_and(|at| at.elapsed().as_millis() < 300);
        r.profile.sort_closed = None;
        r.profile.sort_open = !just && !r.profile.sort_open;
        cx.notify();
    }));
    let mut menu = div()
        .id("shop-sort-menu")
        .occlude()
        .min_w(px(200.))
        .p(px(4.))
        .rounded(px(R_L))
        .border_1()
        .border_color(ca(WHITE, 0.))
        .flex()
        .flex_col()
        .on_mouse_down_out(cx.listener(|r, _, _, cx| {
            if r.profile.sort_open {
                r.profile.sort_open = false;
                r.profile.sort_closed = Some(std::time::Instant::now());
                cx.notify();
            }
        }));
    for i in 0..SORTS.len() {
        let on = pf.sort == i;
        let cat = pf.cat;
        menu = menu.child(
            menu_row(("shop-sort-row", i))
                .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                .child(div().min_w_0().flex_1().whitespace_nowrap().child(name_of(i)))
                .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.profile.sort_open = false;
                    refilter(r, cat, i, cx);
                    cx.notify();
                })),
        );
    }
    div().relative().flex_none().child(button).child(popup(PopAt::BelowRight(TOOL_H + 4.), "shop-sort-pop", open, menu))
}

/// Filters: the price from and to (Robux) and the maker's name, as roblox.com's catalog has them; Apply (or Enter in a
/// box) reads the first page again, Clear takes them all off. The tool says how many are on.
pub(super) fn filter_drop(root: &Root, named: bool, cx: &mut Context<Root>) -> Div {
    let pf = &root.profile;
    let open = pf.fil_open;
    let on = filters_on(pf);
    let value = if on == 0 { root.tr("shop.fil.none") } else { root.i18n.tv("shop.fil.on", &[("n", &on.to_string())]) };
    let button = tool("shop-fil", Some("sliders"), open).child(tool_words((named || on == 0).then(|| root.tr("shop.fil")), value)).child(tool_chev()).on_click(cx.listener(|r, _, _, cx| {
        let just = r.profile.fil_closed.is_some_and(|at| at.elapsed().as_millis() < 300);
        r.profile.fil_closed = None;
        r.profile.fil_open = !just && !r.profile.fil_open;
        r.profile.limited_pick = r.profile.limited;
        cx.notify();
    }));
    let label = |key: &str| div().text_size(px(T_S)).text_color(glass_quiet()).child(root.tr(key));
    let menu = div()
        .id("shop-fil-menu")
        .occlude()
        .w(px(300.))
        .p(px(14.))
        .rounded(px(R_L))
        .border_1()
        .border_color(ca(WHITE, 0.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .on_mouse_down_out(cx.listener(|r, _, _, cx| {
            if r.profile.fil_open {
                r.profile.fil_open = false;
                r.profile.fil_closed = Some(std::time::Instant::now());
                cx.notify();
            }
        }))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(label("shop.fil.price"))
                .child(div().flex().items_center().gap(px(8.)).child(div().flex_1().child(field(&root.shop_min, Some("robux")))).child(div().flex_1().child(field(&root.shop_max, Some("robux"))))),
        )
        .child(div().flex().flex_col().gap(px(6.)).child(label("shop.fil.maker")).child(field(&root.shop_maker, Some("user"))))
        .child(
            div().flex().flex_col().gap(px(6.)).child(label("shop.fil.kind")).child(
                div()
                    .relative()
                    .flex()
                    .gap(px(6.))
                    .child(flow_from("shop-fil-kind"))
                    .child(flow_pill("shop-fil-all", !pf.limited_pick, true).child(root.tr("shop.fil.any")).on_click(cx.listener(|r, _, _, cx| {
                        r.profile.limited_pick = false;
                        cx.notify();
                    })))
                    .child(flow_pill("shop-fil-lim", pf.limited_pick, true).child(root.tr("shop.fil.limited")).on_click(cx.listener(|r, _, _, cx| {
                        r.profile.limited_pick = true;
                        cx.notify();
                    })))
                    .child(flow_to()),
            ),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(Button::new("shop-fil-clear", root.tr("shop.fil.clear")).quiet().small().disabled(on == 0).on_click(cx.listener(|r, _, window, cx| clear_filters(r, window, cx))))
                .child(Button::new("shop-fil-apply", root.tr("shop.fil.apply")).primary().small().on_click(cx.listener(|r, _, _, cx| apply_filters(r, cx)))),
        );
    div().relative().flex_none().child(button).child(popup(PopAt::BelowRight(TOOL_H + 4.), "shop-fil-pop", open, menu))
}

/// The price typed for copy `k`, asked about before it goes on sale: whoever buys has it at once, and a missing zero
/// can't be taken back. The cheapest copy others offer is said beside it, and a price under half of it in a warning.
fn ask_sell(r: &mut Root, k: usize, window: &mut Window, cx: &mut Context<Root>) {
    let typed: Option<i64> = r.shop_sell.read(cx).value().chars().filter(char::is_ascii_digit).collect::<String>().parse().ok();
    let Some(price) = typed.filter(|p| *p > 0) else { return };
    let Some(item) = r.profile.item.as_ref().filter(|i| !i.selling) else { return };
    let Some(Ok(list)) = &item.copies else { return };
    let Some(copy) = list.get(k).cloned() else { return };
    let (id, serial) = (item.ware.id, copy.serial);
    let own: Vec<i64> = list.iter().filter(|c| c.on_sale).map(|c| c.serial).collect();
    let cheapest = item.sellers.as_ref().and_then(|s| s.as_ref().ok()).and_then(|l| l.iter().filter(|o| !own.contains(&o.serial)).map(|o| o.price).min());
    let name = if serial > 0 { format!("{} #{}", item.ware.name, thousands(serial)) } else { item.ware.name.clone() };
    let mut text = r.i18n.tv("shop.sellAsk", &[("name", &name), ("n", &thousands(price))]);
    let low = cheapest.is_some_and(|c| price < c / 2);
    if let Some(c) = cheapest {
        text = format!("{text}\n{}", r.i18n.tv(if low { "shop.sellLow" } else { "shop.sellOthers" }, &[("n", &thousands(c))]));
    }
    r.confirm(r.tr("shop.putOnSale"), text, r.i18n.tv("shop.sellFor", &[("n", &thousands(price))]), low, None, window, cx, move |r, cx| {
        // (The same copy still: the list may have been read again under the question.)
        let at = r.profile.item.as_ref().filter(|i| i.ware.id == id).and_then(|i| i.copies.as_ref()?.as_ref().ok()?.iter().position(|c| *c == copy));
        if let Some(k) = at {
            sell_copy(r, k, Some(price), cx);
        }
    });
}

/// BLOXKEEP_SHOT_SELL=900: that price typed for a made-up copy, the cheapest of the others at 5,000, and Sell pressed.
#[cfg(feature = "shot")]
pub fn shot_sell(r: &mut Root, price: &str, window: &mut Window, cx: &mut Context<Root>) {
    open_item(r, Ware { id: 1, name: "Valkyrie Helm".into(), maker: "Roblox".into(), ..Default::default() }, cx);
    let Some(item) = r.profile.item.as_mut() else { return };
    let mut copy = roblox::OwnCopy::default();
    copy.serial = 1204;
    let mut other = roblox::ResaleOffer::default();
    (other.serial, other.price) = (77, 5_000);
    (item.copies, item.sellers) = (Some(Ok(vec![copy])), Some(Ok(vec![other])));
    r.shop_sell.update(cx, |s, cx| s.set_value(price.to_string(), window, cx));
    ask_sell(r, 0, window, cx);
}

/// Copy `k` of the account's own put on sale at the price `on`, or (None) taken off sale.
fn sell_copy(r: &mut Root, k: usize, on: Option<i64>, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let Some(item) = r.profile.item.as_mut() else { return };
    let Some(Ok(list)) = &item.copies else { return };
    let Some(copy) = list.get(k).cloned() else { return };
    if item.selling || item.me != user {
        return;
    }
    let (price, on) = (on.unwrap_or(copy.price), on.is_some());
    let (id, coll) = (item.ware.id, item.ware.collectible.clone());
    item.selling = true;
    item.arm_off = None;
    cx.notify();
    let c2 = cookie.clone();
    let rx = roblox::run(move || roblox::set_resale(&c2, user, &coll, &copy, on, price).and_then(|_| roblox::own_copies(&c2, user, &coll)));
    reply(rx, cx, move |r, done, cx| {
        let Some(i) = r.profile.item.as_mut().filter(|i| i.ware.id == id && i.me == user) else { return };
        i.selling = false;
        match done {
            Ok(list) => {
                i.copies = Some(Ok(list));
                i.pricing = None;
                r.toast = Some((r.tr(if on { "shop.sellDone" } else { "shop.offDone" }), "ok".into()));
            }
            Err(why) => r.toast = Some((r.i18n.tv("shop.refused", &[("why", crate::net::why_words(&r.i18n, &why).as_str())]), "bad".into())),
        }
        cx.notify();
    });
}

/// The account's own copies of a Limited: each copy's number, whether it is on sale and at what price, and Sell (a price
/// box, then Put on sale, asked about first) or Change price / Take off sale (a second click). A copy Roblox still holds can't be sold yet.
fn own_copies(root: &Root, view: &ItemView, cx: &mut Context<Root>) -> Option<Div> {
    let list = match &view.copies {
        Some(Ok(l)) if !l.is_empty() => l,
        _ => return None,
    };
    let busy = view.selling;
    let rows = list.iter().enumerate().map(|(k, cp)| {
        let state: Div = if cp.held {
            div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("shop.held"))
        } else if cp.on_sale {
            div().flex().items_center().gap(px(4.)).text_size(px(T_S)).text_color(c(OK)).child(root.tr("shop.onSale")).child(icon("robux", 12., c(OK))).child(div().font_features(tnum()).child(thousands(cp.price)))
        } else {
            div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("shop.offSale"))
        };
        let act: AnyElement = if cp.held {
            div().into_any_element()
        } else if view.pricing == Some(k) {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().w(px(120.)).child(field(&root.shop_sell, Some("robux")).h(px(H_M))))
                .child(Button::new(("sell-go", k), root.tr("shop.putOnSale")).small().primary().disabled(busy).on_click(cx.listener(move |r, _, window, cx| ask_sell(r, k, window, cx))))
                .child(Button::new(("sell-no", k), root.tr("gp.cancel")).small().quiet().on_click(cx.listener(|r, _, _, cx| {
                    if let Some(i) = r.profile.item.as_mut() {
                        i.pricing = None;
                    }
                    cx.notify();
                })))
                .into_any_element()
        } else if view.arm_off == Some(k) {
            div()
                .flex()
                .gap(px(6.))
                .child(Button::new(("off-go", k), root.tr("shop.takeOff")).small().primary().disabled(busy).on_click(cx.listener(move |r, _, _, cx| sell_copy(r, k, None, cx))))
                .child(Button::new(("off-no", k), root.tr("gp.cancel")).small().quiet().on_click(cx.listener(|r, _, _, cx| {
                    if let Some(i) = r.profile.item.as_mut() {
                        i.arm_off = None;
                    }
                    cx.notify();
                })))
                .into_any_element()
        } else {
            let price = cp.price;
            let open_price = cx.listener(move |r, _, window, cx| {
                if let Some(i) = r.profile.item.as_mut() {
                    i.pricing = Some(k);
                    i.arm_off = None;
                }
                let v = if price > 0 { price.to_string() } else { String::new() };
                r.shop_sell.update(cx, |s, cx| s.set_value(v, window, cx));
                cx.notify();
            });
            div()
                .flex()
                .gap(px(6.))
                .child(Button::new(("sell-open", k), root.tr(if cp.on_sale { "shop.changePrice" } else { "shop.sell" })).small().disabled(busy).on_click(open_price))
                .when(cp.on_sale, |d| {
                    d.child(Button::new(("off-arm", k), root.tr("shop.takeOff")).small().quiet().disabled(busy).on_click(cx.listener(move |r, _, _, cx| {
                        if let Some(i) = r.profile.item.as_mut() {
                            i.arm_off = Some(k);
                            i.pricing = None;
                        }
                        cx.notify();
                    })))
                })
                .into_any_element()
        };
        div()
            .py(px(8.))
            .when(k > 0, |d| d.border_t_1().border_color(c(LINE)))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(div().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).font_features(tnum()).child(if cp.serial > 0 { format!("#{}", thousands(cp.serial)) } else { root.tr("shop.copy") })).child(state))
            .child(act)
    });
    Some(div().flex().flex_col().gap(px(8.)).child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("shop.yours"))).child(div().flex().flex_col().children(rows)))
}

/// Buys copy `k` of the resold ones (its second click): the account shown pays its owner's price.
pub(super) fn buy_copy(r: &mut Root, k: usize, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let pf = &mut r.profile;
    let Some(item) = pf.item.as_mut() else { return };
    let Some(Ok(list)) = &item.sellers else { return };
    let Some(copy) = list.get(k).cloned() else { return };
    let (id, bundle) = (item.ware.id, item.ware.bundle);
    if item.busy || item.armed_copy != Some(k) || item.me != user || pf.buying.contains(&(user, id, bundle)) {
        return;
    }
    let collectible = item.ware.collectible.clone();
    item.busy = true;
    item.armed_copy = None;
    item.done = None;
    pf.buying.push((user, id, bundle));
    let price = copy.price;
    let rx = roblox::run(move || roblox::buy_resale(&cookie, user, &collectible, &copy));
    reply(rx, cx, move |r, done, cx| {
        crate::pages::games::stale_corner(r);
        let pf = &mut r.profile;
        pf.buying.retain(|b| *b != (user, id, bundle));
        if done.is_ok() && !pf.bought.contains(&(user, id, bundle)) {
            pf.bought.push((user, id, bundle));
        }
        if let Some(i) = pf.item.as_mut().filter(|i| i.ware.id == id && i.me == user) {
            i.busy = false;
            if done.is_ok() {
                i.robux = i.robux.map(|r| r - price);
                i.mine = Some(true);
                if !i.owners.as_ref().is_some_and(|l| l.contains(&user)) {
                    i.owners.get_or_insert_with(Vec::new).push(user);
                }
                // (The copy bought is gone from the list: read again.)
                i.sellers = None;
            }
            i.done = Some(done);
        }
        if let Some(i) = r.profile.item.as_ref().filter(|i| i.ware.id == id && i.sellers.is_none()) {
            let c3 = i.ware.collectible.clone();
            let rx = roblox::run(move || roblox::resellers(&c3));
            reply(rx, cx, move |r, got, cx| {
                if let Some(i) = r.profile.item.as_mut().filter(|i| i.ware.id == id) {
                    i.sellers = Some(got);
                    cx.notify();
                }
            });
        }
        cx.notify();
    });
}

/// The copies on resale, cheapest five: each copy's price, its number and its owner, and Buy (a first click arms it and
/// says whose Robux, a second buys). Bought with the account shown, as the maker's Buy is.
fn resale_panel(root: &Root, view: &ItemView, list: &[roblox::ResaleOffer], cx: &mut Context<Root>) -> Div {
    let signed = friends::signed(root);
    let me = signed.as_ref().map(|s| s.1).unwrap_or(0);
    let my_name = buyer(root);
    let said = |colour: u32, text: String| div().text_size(px(T_M)).text_color(c(colour)).child(text);
    let rows = list.iter().take(5).enumerate().map(|(k, o)| {
        let short = view.robux.is_some_and(|r| r < o.price);
        let act: AnyElement = if signed.is_none() {
            div().into_any_element()
        } else if view.busy {
            Button::new(("copy-buy", k), root.tr("shop.buying")).small().primary().disabled(true).into_any_element()
        } else if view.armed_copy == Some(k) {
            div()
                .flex()
                .gap(px(6.))
                .child(Button::new(("copy-confirm", k), root.tr("shop.confirm")).small().primary().on_click(cx.listener(move |r, _, _, cx| {
                    buy_copy(r, k, cx);
                    cx.notify();
                })))
                .child(Button::new(("copy-cancel", k), root.tr("gp.cancel")).small().quiet().on_click(cx.listener(|r, _, _, cx| {
                    if let Some(i) = r.profile.item.as_mut() {
                        i.armed_copy = None;
                    }
                    cx.notify();
                })))
                .into_any_element()
        } else {
            Button::new(("copy-buy", k), root.tr("shop.buy"))
                .small()
                .disabled(short || view.me != me || view.mine.is_none())
                .on_click(cx.listener(move |r, _, _, cx| {
                    if let Some(i) = r.profile.item.as_mut() {
                        i.armed_copy = Some(k);
                        i.done = None;
                    }
                    cx.notify();
                }))
                .into_any_element()
        };
        div()
            .py(px(8.))
            .when(k > 0, |d| d.border_t_1().border_color(c(LINE)))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().w(px(96.)).flex_none().flex().items_center().gap(px(4.)).child(icon("robux", 14., c(TEXT))).child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(thousands(o.price))))
            .child(div().flex_1().min_w_0().flex().flex_col().gap(px(1.)).child(div().truncate().text_size(px(T_M)).child(o.seller.clone())).when(o.serial > 0, |d| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(format!("#{}", thousands(o.serial))))))
            .child(act)
    });
    let armed = view.armed_copy.and_then(|k| list.get(k)).map(|o| {
        let after = view.robux.map(|r| root.i18n.tv("shop.after", &[("n", &thousands(r - o.price))]));
        div().flex().flex_col().gap(px(2.)).child(said(TEXT, root.i18n.tv("shop.charge", &[("n", &thousands(o.price)), ("who", &my_name)]))).children(after.map(|a| said(MUTED, a)))
    });
    let failed = match &view.done {
        Some(Err(why)) if why == "gone" => Some(root.tr("shop.copyGone")),
        Some(Err(why)) => Some(root.i18n.tv("shop.refused", &[("why", crate::net::why_words(&root.i18n, why).as_str())])),
        _ => None,
    };
    let short = list.first().is_some_and(|o| view.robux.is_some_and(|r| r < o.price));
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("shop.resale")))
        .child(div().flex().flex_col().children(rows))
        .children(armed)
        .when(signed.is_none(), |d| d.child(said(MUTED, root.tr("shop.needAccount"))))
        .when(matches!(view.done, Some(Ok(()))), |d| d.child(said(OK, root.tr("shop.bought"))))
        .when(short, |d| d.child(said(WARN, root.i18n.tv("shop.short", &[("n", &thousands(view.robux.unwrap_or(0)))]))))
        .children(failed.map(|f| said(WARN, f)))
}

/// The game that gives a free thing, opened on its page here (Games' own view), where it is started with the accounts
/// wanted.
pub(super) fn open_game(r: &mut Root, place: i64, game: &str) {
    crate::pages::games::open_place_from(r, place, game);
}

/// Limited deals' tiles, as Rolimons' Deals page shows them: the thing, its price now, how much below its RAP (or Value)
/// that is, and the RAP (or Value) itself; above them, which of the two the deal is counted against, and whose figures
/// they are. The tile opens the thing's page here (to buy it).
pub(super) fn deals(root: &Root, tile_w: f32, cx: &mut Context<Root>) -> AnyElement {
    let pf = &root.profile;
    let by_value = pf.deal_value;
    let all = match &pf.deal_list {
        None => return long_wait(root.tr("shop.dealsWait"), tile_w),
        Some(Err(why)) => return failed(root, "deals-retry", "shop.dealsFailed", why, |r, cx| {
            r.profile.deal_list = None;
            if !r.profile.deal_reading {
                read_deals(r, cx);
            }
        }, cx),
        Some(Ok(l)) => l,
    };
    let mut list: Vec<&LimitedDeal> = all.iter().filter(|d| d.off(by_value) >= DEAL_LEAST).collect();
    list.sort_by_key(|d| std::cmp::Reverse(d.off(by_value)));
    let bar = div()
        .relative()
        .flex()
        .items_center()
        .gap(px(4.))
        .pb(px(12.))
        .child(flow_from("deals-by"))
        .child(div().pr(px(6.)).text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("shop.dealsBy")))
        .child(chip("deals-rap", !by_value).px(px(12.)).child("RAP").on_click(cx.listener(|r, _, _, cx| {
            r.profile.deal_value = false;
            cx.notify();
        })))
        .child(chip("deals-value", by_value).px(px(12.)).child(root.tr("shop.dealsValue")).on_click(cx.listener(|r, _, _, cx| {
            r.profile.deal_value = true;
            cx.notify();
        })))
        .child(div().flex_1())
        .child(div().text_size(px(T_S)).text_color(c(DIM)).child(root.tr("shop.dealsFrom")))
        .child(flow_to());
    if list.is_empty() {
        return div().flex_1().flex().flex_col().child(div().px(px(PAGE_X)).child(bar)).child(friends::blank("activity", root.tr("shop.dealsNone"), None)).into_any_element();
    }
    let key = crate::near::sig((list.len(), list.first().map(|d| d.ware.id), by_value));
    let tile = |n: usize| {
        let d = list[n];
        let ware = d.ware.clone();
        let price = d.ware.price.unwrap_or(0);
        let base = if by_value { d.value } else { d.rap };
        let off = d.off(by_value);
        let worth = root.i18n.tv(if by_value { "shop.dealsValueN" } else { "shop.dealsRapN" }, &[("n", &thousands(base))]);
        hot(("deal", n))
            .w(px(tile_w))
            .p(px(6.))
            .cursor_pointer()
            .rounded(px(R_L + 4.))
            .lift(2.)
            .flex()
            .flex_col()
            .on_click(cx.listener(move |r, _, _, cx| {
                open_item(r, ware.clone(), cx);
                cx.notify();
            }))
            .child(
                crate::pages::avatar::tile_zoomed(tile_w - 14., &d.ware.pic, d.ware.name.clone(), false, Some(root.tr("news.noPicture").into()), if d.ware.bundle { 1.3 } else { 1. }, cx)
                    .relative()
                    .flex_1()
                    .child(
                        div()
                            .px(px(2.))
                            .pb(px(4.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(div().flex().items_center().gap(px(4.)).text_size(px(T_M)).font_weight(FontWeight::MEDIUM).font_features(tnum()).text_color(c(TEXT)).child(icon("robux", 13., c(TEXT))).child(thousands(price)))
                            .child(div().text_size(px(T_S)).font_features(tnum()).text_color(c(MUTED)).truncate().child(worth)),
                    )
                    .child(div().absolute().top(px(8.)).left(px(8.)).px(px(6.)).h(px(20.)).flex().items_center().rounded(px(R_XS)).bg(c(OK)).text_color(c(INK)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(format!("−{off}%"))),
            )
            .into_any_element()
    };
    let tiles = crate::near::tiles_in(Some(&crate::scrolled::handle("deals-body")), "deal-tiles", list.len(), tile_w, SGAP, key, false, tile_w + 70., tile);
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(div().flex_none().px(px(PAGE_X)).child(bar))
        .child(crate::scrolled::body("deals-body", div().px(px(PAGE_X - 6.)).pt(px(4.)).pb(px(24.)).child(tiles)))
        .into_any_element()
}

/// New free's tiles: the thing, how many are left, the game that gives it, and Open game (the game's page here) or,
/// for one its Marketplace page gives too, Open on Roblox. The tile itself opens its page on roblox.com.
pub(super) fn frees(root: &Root, tile_w: f32, cx: &mut Context<Root>) -> AnyElement {
    let pf = &root.profile;
    let list = match &pf.frees {
        None => return long_wait(root.tr("shop.freeWait"), tile_w),
        Some(Err(why)) => return failed(root, "free-retry", "shop.failed", why, |r, cx| {
            r.profile.frees = None;
            if !r.profile.free_reading {
                read_free(r, cx);
            }
        }, cx),
        Some(Ok(l)) if l.is_empty() => return friends::blank("tag", root.tr("shop.freeNone"), None).into_any_element(),
        Some(Ok(l)) => l,
    };
    let key = crate::near::sig((list.len(), list.first().map(|f| f.id)));
    let tile = |n: usize| {
            let f = &list[n];
            let id = f.id;
            let few = f.left * 4 <= f.total || f.left <= 2;
            let left = root.i18n.tv("shop.left", &[("n", &thousands(f.left)), ("m", &thousands(f.total))]);
            // Its Marketplace page gives it too, or Roblox names no game for it: its page on roblox.com.
            let act = if f.shop || (f.known && f.place == 0) {
                Button::new(("free-shop", n), root.tr("shop.open")).small().on_click(cx.listener(move |r, _, _, cx| {
                    cx.stop_propagation();
                    r.send(Cmd::OpenRobloxPage { kind: "asset".into(), id: id.to_string() });
                }))
            } else {
                let (place, game) = (f.place, f.game.clone());
                Button::new(("free-game", n), root.tr("shop.openGame")).small().disabled(place == 0).on_click(cx.listener(move |r, _, _, cx| {
                    cx.stop_propagation();
                    open_game(r, place, &game);
                    cx.notify();
                }))
            };
            hot(("free", n))
                .w(px(tile_w))
                .p(px(6.))
                .cursor_pointer()
                .rounded(px(R_L + 4.))
                .flex()
                .flex_col()
                .on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenRobloxPage { kind: "asset".into(), id: id.to_string() })))
                .child(
                    tile_said(tile_w - 14., &f.pic, f.name.clone(), false, Some(root.tr("news.noPicture").into()), cx)
                        .flex_1()
                        .child(
                            div()
                                .px(px(2.))
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(div().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).font_features(tnum()).text_color(c(if few { WARN } else { TEXT })).child(left))
                                .child(div().h(px(18.)).text_size(px(T_S)).text_color(c(MUTED)).truncate().child(f.game.clone())),
                        )
                        .child(div().pt(px(8.)).pb(px(4.)).flex().child(act))
                        .when(pf.free_fresh.contains(&id), |d| {
                            d.child(div().absolute().top(px(8.)).left(px(8.)).px(px(6.)).h(px(20.)).flex().items_center().rounded(px(R_XS)).bg(c(FACE)).text_color(c(INK)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).child(root.tr("shop.new")))
                        }),
                )
                .into_any_element()
        };
    let tiles = crate::near::tiles_in(Some(&crate::scrolled::handle("free-body")), "free-tiles", list.len(), tile_w, SGAP, key, false, tile_w + 90., tile);
    crate::scrolled::body("free-body", div().px(px(PAGE_X - 6.)).pt(px(4.)).pb(px(24.)).child(tiles))
        .into_any_element()
}

/// A change to a watched thing in words: "Cheaper: 120 → 90 R$".
pub fn change_words(root: &Root, ch: &crate::itemwatch::Change) -> String {
    let n = |x: i64| thousands(x);
    match ch.kind.as_str() {
        "sale" if ch.to == 0 => root.tr("watch.c.saleFree"),
        "sale" => root.i18n.tv("watch.c.sale", &[("to", &n(ch.to))]),
        "off" => root.tr("watch.c.off"),
        "price" => root.i18n.tv("watch.c.price", &[("from", &n(ch.from)), ("to", &n(ch.to))]),
        "resale" if ch.from == 0 => root.i18n.tv("watch.c.resaleNew", &[("to", &n(ch.to))]),
        "resale" => root.i18n.tv("watch.c.resale", &[("from", &n(ch.from)), ("to", &n(ch.to))]),
        "stock" => root.i18n.tv("watch.c.stock", &[("to", &n(ch.to))]),
        _ => String::new(),
    }
}

/// Marketplace › Watching: each thing with its numbers now, its last change, and how many of the accounts here have the
/// Robux for it (the thing Roblox's own page can't say: it only knows the one signed in).
pub(super) fn watch_list(root: &Root, inner: f32, cx: &mut Context<Root>) -> AnyElement {
    let list = &root.profile.watch;
    if list.is_empty() {
        return div()
            .flex_1()
            .px(px(PAGE_X))
            .py(px(60.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(icon("bell", 26., c(DIM)))
            .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(root.tr("watch.empty")))
            .child(div().max_w(px(420.)).text_center().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("watch.emptySub")))
            .into_any_element();
    }
    let robux: Vec<i64> = root.accounts().iter().filter_map(|a| a.robux.map(i64::from)).collect();
    let now = crate::time::now_secs();
    let rows = list.iter().enumerate().map(|(i, w)| {
        let pic = (!w.pic.is_empty()).then(|| images::pic_pair(&w.pic, 56., 56., cx)).flatten();
        let cost = match (w.price.filter(|_| w.sale), w.resale) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let state = match cost {
            Some(0) => div().text_color(c(OK)).child(root.tr("shop.free")),
            Some(p) => div().flex().items_center().gap(px(4.)).font_features(tnum()).child(icon("robux", 13., c(TEXT))).child(thousands(p)),
            None => div().text_color(c(MUTED)).child(root.tr("shop.off")),
        };
        let can = cost.filter(|p| *p > 0).map(|p| robux.iter().filter(|r| **r >= p).count());
        let last = w.log.first().map(|ch| format!("{}, {}", change_words(root, ch), crate::time::ago(now - ch.at, &root.i18n)));
        let ware = Ware { id: w.id, bundle: false, name: w.name.clone(), maker: w.maker.clone(), price: w.price, pic: w.pic.clone(), about: String::new(), collectible: w.collectible.clone() };
        let id = w.id;
        hot(("watch-row", i))
            .px(px(12.))
            .py(px(10.))
            .flex()
            .items_center()
            .gap(px(14.))
            .rounded(px(R_L))
            .tones(c(RAISED), c(RAISED_2))
            .border_1()
            .border_color(if w.fresh { ca(OK, 0.5) } else { c(LINE) })
            .cursor_pointer()
            .child(div().size(px(56.)).flex_none().rounded(px(R_M)).bg(c(INSET)).overflow_hidden().flex().items_center().justify_center().map(|d| match pic {
                Some((p, k)) => d.child(fade_in(img(p).size_full().object_fit(ObjectFit::Contain), &k)),
                None => d.child(icon("image", 18., c(DIM))),
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).truncate().child(w.name.clone()))
                    .child(div().text_size(px(T_S)).text_color(if w.fresh { c(OK) } else { c(MUTED) }).truncate().child(last.unwrap_or_else(|| root.tr("watch.noChange")))),
            )
            .children(w.left.map(|n| div().flex_none().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(root.i18n.tv("watch.left", &[("n", &thousands(n))]))))
            .children(can.filter(|_| !robux.is_empty()).map(|n| {
                div().flex_none().text_size(px(T_S)).text_color(if n > 0 { c(TEXT_2) } else { c(MUTED) }).child(if n > 0 { root.i18n.tv("watch.canPay", &[("n", &n.to_string())]) } else { root.tr("watch.nonePay") })
            }))
            .child(div().flex_none().w(px(90.)).flex().justify_end().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(state))
            .child(IconButton::new(("watch-x", i), "x").size(28.).tip(root.tr("watch.stop")).on_click(cx.listener(move |r, _, _, cx| {
                cx.stop_propagation();
                if let Ok(false) = crate::itemwatch::toggle(id, "", "", "", "") {
                    r.profile.watch = crate::itemwatch::list();
                }
                cx.notify();
            })))
            .on_click(cx.listener(move |r, _, _, cx| {
                open_item(r, ware.clone(), cx);
                cx.notify();
            }))
    });
    let _ = inner;
    crate::scrolled::body(
        "watch-body",
        div()
            .px(px(PAGE_X))
            .pt(px(4.))
            .pb(px(24.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .children(rows)
            .child(div().pt(px(8.)).text_size(px(T_S)).text_color(c(DIM)).child(root.i18n.tv("watch.how", &[("n", &(crate::itemwatch::EVERY.as_secs() / 60).to_string())]))),
    )
    .into_any_element()
}
