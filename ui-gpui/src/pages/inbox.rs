// The inbox, inside Games (its header's switch): what Roblox keeps for the account whose tab is shown (pages/tabs.rs):
// its chats (read one, say something in it), its messages (opening one marks it read), its notifications and the
// lines of its Robux account, and its trades: each list Roblox keeps them in, a trade's two sides with what each is
// worth by RAP and who comes out ahead (Roblox leaves that sum to the reader), and Accept (two clicks) or Decline.
// All of it answers only that account's own sign-in, lent by the app; asked from here (roblox.rs). Nothing is spent
// from here. Chat isn't live: Refresh reads it again, as does saying something.
use bk_base::cmd::Cmd;
use gpui_kit::{prelude::*, *};
use crate::ask::reply;

use std::collections::HashSet;

use crate::{
    kit::*,
    images,
    pages::{friends, profile::day},
    roblox::{self, Deal, Letter, Line, Notice, Talk, Trade, TradeDetail, TradeSide},
    shell::Root,
    theme::*,
};

#[derive(Default)]
pub struct Data {
    /// The Roblox user these are of, and the tab shown (0 chat, 1 messages, 2 notifications, 3 Robux, 4 trades).
    of: i64,
    pub tab: usize,
    /// Chat: the chats, the one open with its lines (None while they load), and whether something is being said.
    talks: Option<Result<Vec<Talk>, String>>,
    talk_at: Option<String>,
    /// The friend whose chat was asked for from their card (chat_with), until the chats have come.
    want_with: Option<i64>,
    /// The chat shown was put there by the app (the newest, so the pane isn't empty), not picked: Roblox hasn't been
    /// told it was seen, and its unread mark stands until it is picked.
    peek: bool,
    lines: Option<Result<Vec<Line>, String>>,
    saying: bool,
    /// A group being made, or people being added to the open one.
    making: Option<Making>,
    /// The open group's members beside its lines, its name being changed, the member whose Remove waits for a second
    /// click, and a change of the group under way.
    members: bool,
    renaming: bool,
    armed: Option<i64>,
    group_busy: bool,
    /// The party the account is in (Roblox's Party, tied to a chat), as last read, and a party call under way.
    party: Option<roblox::Party>,
    party_busy: bool,
    letters: Option<Result<Vec<Letter>, String>>,
    notices: Option<Result<Vec<Notice>, String>>,
    /// The notification whose button runs (its id).
    notice_busy: Option<String>,
    deals: Option<Result<Vec<Deal>, String>>,
    /// The Robux tab's list: 0 all, 1 spent, 2 earned, 3 pending.
    deal_filter: u8,
    /// The Robux tab's totals over the last month (roblox::robux_totals: Roblox's own names and numbers).
    totals: Option<Result<Vec<(String, i64)>, String>>,
    /// The tabs being read, and the message open.
    reading: [bool; 5],
    open: Option<i64>,
    /// Trades: the list shown (roblox::TRADES), its trades, the one open with its two sides (None while they load),
    /// Accept armed by its first click, an answer being waited for, and why Roblox turned the last one down.
    trade_list: usize,
    trades: Option<Result<Vec<Trade>, String>>,
    trade_at: Option<i64>,
    trade: Option<Result<TradeDetail, String>>,
    trade_armed: bool,
    trade_busy: bool,
    trade_said: Option<String>,
    /// A trade being made, or a counter to one (Roblox's trade window).
    compose: Option<Compose>,
}

/// Roblox's trade window: who with (and the trade countered, if one is), both sides' tradable things (None while
/// read), the copies picked each side (up to four, Roblox's limit) with the Robux a countered trade carried, whether
/// the two can trade (Roblox's reason when not), Send armed by its first click, a sending on its way.
pub struct Compose {
    with: i64,
    name: String,
    counter: Option<i64>,
    mine: Option<Result<Vec<roblox::Tradable>, String>>,
    theirs: Option<Result<Vec<roblox::Tradable>, String>>,
    give: Vec<String>,
    take: Vec<String>,
    robux: (i64, i64),
    can: Option<(bool, String)>,
    armed: bool,
    busy: bool,
}

/// Roblox takes at most four things a side.
const TRADE_MAX: usize = 4;

/// A trade with this person, from their profile: the Inbox's Trades with the trade window open.
pub fn trade_with(r: &mut Root, user: i64, name: String, cx: &mut Context<Root>) {
    r.games.view = crate::pages::games::View::Inbox;
    r.inbox.tab = 4;
    start_compose(r, user, name, None, cx);
}

/// Opens the trade window: both sides' things and whether they can trade are read; a counter starts from the trade's
/// own two sides.
fn start_compose(r: &mut Root, with: i64, name: String, counter: Option<(i64, TradeDetail)>, cx: &mut Context<Root>) {
    let Some((_, me, cookie)) = friends::signed(r) else { return };
    let (give, take, robux) = match &counter {
        Some((_, d)) => (
            d.mine.items.iter().map(|i| i.instance.clone()).filter(|i| !i.is_empty()).collect(),
            d.theirs.items.iter().map(|i| i.instance.clone()).filter(|i| !i.is_empty()).collect(),
            (d.mine.robux, d.theirs.robux),
        ),
        None => (Vec::new(), Vec::new(), (0, 0)),
    };
    r.inbox.compose = Some(Compose { with, name, counter: counter.map(|c| c.0), mine: None, theirs: None, give, take, robux, can: None, armed: false, busy: false });
    cx.notify();
    for (user, theirs) in [(me, false), (with, true)] {
        let c = cookie.clone();
        let rx = crate::requests::tradables(c, user);
        reply(rx, cx, move |r, got, cx| {
            if let Some(t) = r.inbox.compose.as_mut().filter(|t| t.with == with) {
                if theirs { t.theirs = Some(got) } else { t.mine = Some(got) }
                cx.notify();
            }
        });
    }
    let rx = crate::requests::can_trade_with(cookie, with);
    reply(rx, cx, move |r, got, cx| {
        if let (Ok(can), Some(t)) = (got, r.inbox.compose.as_mut().filter(|t| t.with == with)) {
            t.can = Some(can);
            cx.notify();
        }
    });
}

/// Picks a copy for one side, or puts it back.
fn trade_pick(r: &mut Root, theirs: bool, instance: String, cx: &mut Context<Root>) {
    let Some(t) = r.inbox.compose.as_mut().filter(|t| !t.busy) else { return };
    t.armed = false;
    let side = if theirs { &mut t.take } else { &mut t.give };
    if let Some(at) = side.iter().position(|i| *i == instance) {
        side.remove(at);
    } else if side.len() < TRADE_MAX {
        side.push(instance);
    }
    cx.notify();
}

/// Send: the first click arms it, the second sends (or counters).
fn trade_send(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, me, cookie)) = friends::signed(r) else { return };
    let Some(t) = r.inbox.compose.as_mut().filter(|t| !t.busy && !t.give.is_empty() && !t.take.is_empty()) else { return };
    if !t.armed {
        t.armed = true;
        cx.notify();
        return;
    }
    t.busy = true;
    let (with, give, take, robux, counter) = (t.with, t.give.clone(), t.take.clone(), t.robux, t.counter);
    cx.notify();
    let rx = crate::requests::trade_send(cookie, me, with, (give, robux.0), (take, robux.1), counter);
    reply(rx, cx, move |r, got, cx| {
        if r.inbox.of != me {
            return;
        }
        match got {
            Ok(_) => {
                r.inbox.compose = None;
                r.toast = Some((r.tr(if counter.is_some() { "trd.countered" } else { "trd.sent" }), "ok".into()));
                // Where it now is: the account's sent trades.
                r.inbox.trade_at = None;
                r.inbox.trade = None;
                r.inbox.trade_list = 1;
                r.inbox.trades = None;
                r.inbox.reading[4] = false;
                load(r, 4, cx);
            }
            Err(why) => {
                if let Some(t) = r.inbox.compose.as_mut() {
                    t.busy = false;
                    t.armed = false;
                }
                r.toast = Some((r.i18n.tv("blk.failed", &[("why", crate::net::why_words(&r.i18n, &why).as_str())]), "bad".into()));
            }
        }
        cx.notify();
    });
}

/// The picked copies of one side, as a trade's side is drawn.
fn picked_side(list: &Option<Result<Vec<roblox::Tradable>, String>>, picked: &[String], robux: i64) -> TradeSide {
    let all = match list {
        Some(Ok(l)) => l.as_slice(),
        _ => &[],
    };
    TradeSide {
        robux,
        items: picked
            .iter()
            .filter_map(|p| all.iter().find(|t| t.instance == *p))
            .map(|t| roblox::TradeItem { instance: t.instance.clone(), name: t.name.clone(), serial: t.serial, rap: t.rap, pic: t.pic.clone() })
            .collect(),
    }
}

/// One side's things to pick from, as Roblox's trade window lists an inventory: each copy's picture, name, RAP and
/// serial; a picked one in the yellow ring, one on hold dimmed and not pickable.
fn stock(root: &Root, theirs: bool, list: &Option<Result<Vec<roblox::Tradable>, String>>, picked: &[String], width: f32, cx: &mut Context<Root>) -> AnyElement {
    let l = match list {
        None => return empty_note(root.tr("in.loading")).into_any_element(),
        Some(Err(why)) => return empty_note(root.i18n.tv("in.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])).into_any_element(),
        Some(Ok(l)) if l.is_empty() => return empty_note(root.tr("trd.none")).into_any_element(),
        Some(Ok(l)) => l,
    };
    let full = picked.len() >= TRADE_MAX;
    let (_, w) = grid_fit(width, 128., 10.);
    div()
        .flex()
        .flex_wrap()
        .gap(px(10.))
        .children(l.iter().enumerate().map(|(n, t)| {
            let on = picked.contains(&t.instance);
            let usable = !t.hold && (on || !full);
            let pic = (!t.pic.is_empty()).then(|| images::pic_sq(&t.pic, w - 16., cx)).flatten();
            let instance = t.instance.clone();
            let tile = hot((if theirs { "trd-their" } else { "trd-mine" }, n))
                .w(px(w))
                .p(px(8.))
                .rounded(px(R_L))
                .tones(c(INSET), ca(WHITE, 0.06))
                .flex()
                .flex_col()
                .gap(px(4.))
                .when(!usable, |d| d.opacity(0.45))
                .when(usable, |d| d.cursor_pointer().on_click(cx.listener(move |r, _, _, cx| trade_pick(r, theirs, instance.clone(), cx))))
                .child(div().w_full().h(px(w - 16.)).rounded(px(R_M)).overflow_hidden().bg(c(RAISED_2)).flex().items_center().justify_center().map(|d| match pic {
                    Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Contain)),
                    None => d.child(icon("tag", 18., c(MUTED))),
                }))
                .child(div().truncate().text_size(px(T_S)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT)).child(t.name.clone()))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(4.))
                        .text_size(px(T_XS))
                        .font_features(tnum())
                        .child(div().flex().items_center().gap(px(3.)).text_color(c(TEXT_2)).child(icon("robux", 11., c(TEXT_2))).child(thousands(t.rap)))
                        .child(div().text_color(c(MUTED)).child(if t.hold { root.tr("trd.hold") } else if t.serial > 0 { format!("#{}", t.serial) } else { String::new() })),
                );
            on_base(if on { c(FACE_BASE) } else { c(SHADE) }, 0., R_L, tile).into_any_element()
        }))
        .into_any_element()
}

/// Roblox's trade window: what the account gives and what it gets (each side's picks and what they come to by RAP,
/// as an open trade shows them), who comes out ahead, Send (twice), and both inventories to pick from.
fn trade_window(root: &Root, t: &Compose, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let give = picked_side(&t.mine, &t.give, t.robux.0);
    let get = picked_side(&t.theirs, &t.take, t.robux.1);
    let gain = worth(&get) - worth(&give);
    let ready = !t.give.is_empty() && !t.take.is_empty();
    let verdict = if !ready {
        div().text_color(c(MUTED)).child(root.tr("trd.pickBoth"))
    } else {
        match gain {
            0 => div().text_color(c(TEXT_2)).child(root.tr("in.tr.even")),
            g if g > 0 => div().text_color(c(OK)).child(root.i18n.tv("in.tr.win", &[("n", &thousands(g))])),
            g => div().text_color(c(WARN)).child(root.i18n.tv("in.tr.lose", &[("n", &thousands(-g))])),
        }
    };
    let blocked = t.can.as_ref().filter(|can| !can.0).map(|can| {
        let key = format!("trd.why.{}", can.1);
        let said = root.tr(&key);
        div().text_size(px(T_M)).text_color(c(WARN)).child(if said == key { root.tr("trd.cant") } else { said })
    });
    let send_words = match (t.busy, t.armed) {
        (true, _) => root.tr("trd.sending"),
        (_, true) => root.tr("trd.confirm"),
        _ => root.tr(if t.counter.is_some() { "trd.counter" } else { "trd.send" }),
    };
    let can_send = ready && !t.busy && t.can.as_ref().is_none_or(|can| can.0);
    let head = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(Button::new("trd-close", root.tr("gp.cancel")).small().quiet().icon("chevronLeft").on_click(cx.listener(|r, _, _, cx| {
            r.inbox.compose = None;
            cx.notify();
        })))
        .child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).child(root.i18n.tv(if t.counter.is_some() { "trd.counterWith" } else { "trd.with" }, &[("name", &t.name)])));
    // (The two inventories side by side, each filled to its edge with tiles; one under the other in a narrow window.)
    let inner = width - 2. * PAGE_X;
    let gap = GRID_GAP * 2.;
    let col_w = if inner >= 600. + gap { ((inner - gap) / 2.).floor() } else { inner };
    let column = |title: String, theirs: bool, list: &Option<Result<Vec<roblox::Tradable>, String>>, picked: &[String], cx: &mut Context<Root>| {
        div()
            .w(px(col_w))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(section_head(title, list.as_ref().and_then(|l| l.as_ref().ok()).map(Vec::len)))
            .child(stock(root, theirs, list, picked, col_w, cx))
    };
    let body = div()
        .px(px(PAGE_X))
        .pt(px(4.))
        .pb(px(24.))
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head)
        .child(div().flex().flex_wrap().items_stretch().gap(px(GRID_GAP))
            .child(side(root, root.i18n.tv("trd.give", &[("n", &t.give.len().to_string())]), &give, cx))
            .child(side(root, root.i18n.tv("trd.get", &[("n", &t.take.len().to_string())]), &get, cx)))
        .child(div().flex().flex_wrap().items_center().gap(px(14.))
            .child(verdict.text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD))
            .child(div().flex_1())
            .child(Button::new("trd-send", send_words).primary().icon("repeat").disabled(!can_send).on_click(cx.listener(|r, _, _, cx| trade_send(r, cx)))))
        .children(blocked)
        .child(div().flex().flex_wrap().items_start().gap(px(GRID_GAP * 2.))
            .child(column(root.tr("trd.yours"), false, &t.mine, &t.give, cx))
            .child(column(root.i18n.tv("trd.theirs", &[("name", &t.name)]), true, &t.theirs, &t.take, cx)));
    crate::scrolled::body("trd-body", body).into_any_element()
}

/// Friends being picked for a group: who, the group they go into (None: a new one), and whether Roblox is being asked.
#[derive(Default)]
pub struct Making {
    picked: Vec<i64>,
    to: Option<String>,
    busy: bool,
}

impl Data {
    /// Put away with its tab (pages/tabs.rs): nothing is on its way any more, so what is missing is asked again.
    pub fn rest(&mut self) {
        self.reading = [false; 5];
        self.saying = false;
        self.group_busy = false;
        self.party_busy = false;
        if let Some(m) = &mut self.making {
            m.busy = false;
        }
        self.trade_busy = false;
        self.trade_armed = false;
        // The open trade's sides are read again when the tab comes back, should their answer have been dropped.
        if self.trade.is_none() {
            self.trade_at = None;
        }
        // The open chat's lines are read again when the tab comes back, should their answer have been dropped.
        if self.lines.is_none() {
            self.talk_at = None;
        }
    }
}

/// The connection is back: each part that failed to load is read again the next time it is shown.
pub fn forget_failed(r: &mut Root) {
    let inbox = &mut r.inbox;
    if matches!(inbox.talks, Some(Err(_))) { inbox.talks = None; }
    if matches!(inbox.letters, Some(Err(_))) { inbox.letters = None; }
    if matches!(inbox.notices, Some(Err(_))) { inbox.notices = None; }
    if matches!(inbox.deals, Some(Err(_))) { inbox.deals = None; }
    if matches!(inbox.trades, Some(Err(_))) { inbox.trades = None; }
}

pub fn want(r: &mut Root, link: &crate::link::Link, cx: &mut Context<Root>) {
    friends::want_sign(r, link, cx);
    let Some((_, user, _)) = friends::signed(r) else { return };
    if r.inbox.of != user {
        r.inbox = Data { of: user, tab: r.inbox.tab, want_with: r.inbox.want_with, ..Default::default() };
    }
    let tab = r.inbox.tab.min(4);
    let have = match tab {
        0 => r.inbox.talks.is_some(),
        1 => r.inbox.letters.is_some(),
        2 => r.inbox.notices.is_some(),
        3 => r.inbox.deals.is_some(),
        _ => r.inbox.trades.is_some(),
    };
    if !have && !r.inbox.reading[tab] {
        load(r, tab, cx);
    }
    // BLOXKEEP_SHOT_CHAT=c1: a hidden shot opens that chat once the chats have come.
    #[cfg(feature = "shot")]
    if let (Ok(id), None, Some(Ok(_))) = (std::env::var("BLOXKEEP_SHOT_CHAT"), &r.inbox.talk_at, &r.inbox.talks) {
        open_talk(r, id, cx);
    }
    // BLOXKEEP_SHOT_GROUP=new|members: a hidden shot shows the group picker (two friends ticked) or the open group's
    // members.
    #[cfg(feature = "shot")]
    if let (Ok(kind), Some(Ok(l))) = (std::env::var("BLOXKEEP_SHOT_GROUP"), &r.friends.list) {
        static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !ONCE.swap(true, std::sync::atomic::Ordering::Relaxed) {
            match kind.as_str() {
                "new" => r.inbox.making = Some(Making { picked: l.iter().take(2).map(|f| f.id).collect(), ..Default::default() }),
                _ => r.inbox.members = true,
            }
        }
    }
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_GROUP").is_ok() {
        friends::want_list(r, cx);
    }
}

fn load(r: &mut Root, tab: usize, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    r.inbox.reading[tab] = true;
    // Each tab's answer goes back into its own place; one for an account no longer looked through is dropped.
    macro_rules! read {
        ($call:expr, $field:ident) => {{
            let rx = roblox::run(move || $call);
            reply(rx, cx, move |r, got, cx| {
                if r.inbox.of == user {
                    r.inbox.$field = Some(got);
                    r.inbox.reading[tab] = false;
                    peek(r, cx);
                    cx.notify();
                }
            });
        }};
    }
    match tab {
        0 => {
            read_party(r, cx);
            read!(roblox::talks(&cookie, user), talks)
        }
        // The messages read: the Inbox button counts what they hold unread, so its number is one to be found here.
        1 => {
            let rx = crate::requests::letters(cookie);
            reply(rx, cx, move |r, got: Result<Vec<Letter>, String>, cx| {
                if r.inbox.of == user {
                    if let Ok(l) = &got {
                        crate::pages::games::letters_unread(r, user, l.iter().filter(|m| !m.read).count() as i64);
                    }
                    r.inbox.letters = Some(got);
                    r.inbox.reading[tab] = false;
                    peek(r, cx);
                    cx.notify();
                }
            });
        }
        // Shown: seen, at Roblox too (its bell's count back to 0, as roblox.com does when its list opens); the bell
        // kept counting them however many were read.
        2 => {
            let rx = roblox::run(move || {
                let got = roblox::notices(&cookie)?;
                Ok::<_, String>((got, roblox::notices_seen(&cookie)))
            });
            reply(rx, cx, move |r, both: Result<(Vec<roblox::Notice>, Result<(), String>), String>, cx| {
                if r.inbox.of == user {
                    let (got, seen) = match both {
                        Ok((l, seen)) => (Ok(l), Some(seen)),
                        Err(e) => (Err(e), None),
                    };
                    r.inbox.notices = Some(got);
                    r.inbox.reading[2] = false;
                    match seen {
                        Some(Ok(())) => crate::pages::games::notes_seen(r, user),
                        Some(Err(why)) => crate::net::note_failed("Marking Roblox notifications seen", "", &why),
                        _ => {}
                    }
                    peek(r, cx);
                    cx.notify();
                }
            });
        }
        3 => {
            let c = cookie.clone();
            let rx = roblox::run(move || roblox::robux_totals(&c, user, "Month"));
            reply(rx, cx, move |r, got, cx| {
                if r.inbox.of == user {
                    r.inbox.totals = Some(got);
                    cx.notify();
                }
            });
            read!(roblox::deals(&cookie, user), deals)
        }
        _ => {
            // (An answer for a list no longer shown is dropped.)
            let list = r.inbox.trade_list.min(roblox::TRADES.len() - 1);
            let rx = crate::requests::trades(cookie, roblox::TRADES[list].into());
            reply(rx, cx, move |r, got, cx| {
                if r.inbox.of == user && r.inbox.trade_list == list {
                    r.inbox.trades = Some(got);
                    r.inbox.reading[4] = false;
                    // BLOXKEEP_SHOT_TRADE=1: a hidden shot opens the first trade (=armed: after Accept's
                    // first click; nothing is accepted).
                    #[cfg(feature = "shot")]
                    if let (Ok(how), Some(Ok(l))) = (std::env::var("BLOXKEEP_SHOT_TRADE"), &r.inbox.trades) {
                        if let Some(first) = l.first().map(|t| t.id) {
                            open_trade(r, first, cx);
                            r.inbox.trade_armed = how == "armed";
                        }
                    }
                    // BLOXKEEP_SHOT_COMPOSE=them[,pick]: the trade window with that person (",pick": two things a side
                    // already picked).
                    #[cfg(feature = "shot")]
                    if let (Ok(v), None) = (std::env::var("BLOXKEEP_SHOT_COMPOSE"), &r.inbox.compose) {
                        if let Some(them) = v.split(',').next().and_then(|x| x.parse().ok()) {
                            start_compose(r, them, "Builderman".into(), None, cx);
                            if let (true, Some(t)) = (v.ends_with(",pick"), r.inbox.compose.as_mut()) {
                                t.give = vec!["i1365767".into(), "i1191125008".into()];
                                t.take = vec!["i1029025".into(), "i20573078".into()];
                            }
                        }
                    }
                    cx.notify();
                }
            });
        }
    }
}

/// Another of the trade lists: read anew, with nothing open.
fn pick_trades(r: &mut Root, list: usize, cx: &mut Context<Root>) {
    if r.inbox.trade_list != list {
        r.inbox.trade_list = list;
        r.inbox.trades = None;
        r.inbox.reading[4] = false;
        r.inbox.trade_at = None;
        r.inbox.trade = None;
        r.inbox.trade_armed = false;
        r.inbox.trade_said = None;
        load(r, 4, cx);
        cx.notify();
    }
}

/// Opens a trade (its two sides are read), or closes the one open.
fn open_trade(r: &mut Root, id: i64, cx: &mut Context<Root>) {
    r.inbox.trade_armed = false;
    r.inbox.trade_said = None;
    r.inbox.trade = None;
    if r.inbox.trade_at == Some(id) {
        r.inbox.trade_at = None;
        return;
    }
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let with = match &r.inbox.trades {
        Some(Ok(l)) => l.iter().find(|t| t.id == id).map(|t| t.who_id).unwrap_or(0),
        _ => 0,
    };
    r.inbox.trade_at = Some(id);
    let rx = crate::requests::trade(cookie, id, with);
    reply(rx, cx, move |r, got, cx| {
        if r.inbox.of == user && r.inbox.trade_at == Some(id) {
            r.inbox.trade = Some(got);
            cx.notify();
        }
    });
}

/// Accept (the second click) or decline the open trade; then its list is read again.
fn trade_act(r: &mut Root, accept: bool, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let Some(id) = r.inbox.trade_at else { return };
    if r.inbox.trade_busy || (accept && !r.inbox.trade_armed) {
        return;
    }
    r.inbox.trade_busy = true;
    r.inbox.trade_armed = false;
    r.inbox.trade_said = None;
    let rx = crate::requests::trade_act(cookie, id, accept);
    reply(rx, cx, move |r, done, cx| {
        if r.inbox.of != user {
            return;
        }
        r.inbox.trade_busy = false;
        match done {
            Ok(()) => {
                r.inbox.trade_at = None;
                r.inbox.trade = None;
                r.inbox.trades = None;
                if !r.inbox.reading[4] {
                    load(r, 4, cx);
                }
            }
            Err(why) => r.inbox.trade_said = Some(if why.is_empty() { "Roblox".into() } else { why }),
        }
        cx.notify();
    });
}

fn again(r: &mut Root, cx: &mut Context<Root>) {
    let tab = r.inbox.tab.min(4);
    if !r.inbox.reading[tab] {
        load(r, tab, cx);
        if tab == 0 {
            read_lines(r, cx);
        }
        cx.notify();
    }
}

/// A friend's chat, from their card on Friends: the Inbox's Chat with theirs open. (Chat was only under Inbox,
/// with no way to it from a friend.)
pub fn chat_with(r: &mut Root, user: i64, cx: &mut Context<Root>) {
    r.games.view = crate::pages::games::View::Inbox;
    r.inbox.tab = 0;
    r.inbox.want_with = Some(user);
    settle_with(r, cx);
    cx.notify();
}

/// Their chat is opened once the chats are here. One never chatted with isn't in Roblox's list: that is said (a new
/// chat isn't started from here: Roblox's call for it isn't one this app has seen answered).
fn settle_with(r: &mut Root, cx: &mut Context<Root>) {
    let Some(user) = r.inbox.want_with else { return };
    // (The chats didn't come: the wish goes with them, so a later visit doesn't jump to that chat, or say it is
    // missing, out of the blue. The Chat tab says why it is empty.)
    if matches!(r.inbox.talks, Some(Err(_))) {
        r.inbox.want_with = None;
        return;
    }
    let Some(Ok(l)) = &r.inbox.talks else { return };
    let found = l.iter().find(|t| !t.group && t.people.contains_key(&user)).map(|t| t.id.clone());
    r.inbox.want_with = None;
    match found {
        Some(id) => open_talk(r, id, cx),
        None => r.toast = Some((r.tr("inbox.noTalk"), "info".into())),
    }
}

/// With no chat picked, the newest one is shown beside the list, so the pane isn't an empty box. Only its lines are
/// read: Roblox is told a chat was seen when it is picked (open_talk).
fn peek(r: &mut Root, cx: &mut Context<Root>) {
    if r.inbox.want_with.is_some() && r.inbox.talks.is_some() {
        settle_with(r, cx);
    }
    if r.inbox.talk_at.is_some() {
        return;
    }
    let Some(Ok(l)) = &r.inbox.talks else { return };
    let Some(first) = l.first().map(|t| t.id.clone()) else { return };
    r.inbox.talk_at = Some(first);
    r.inbox.peek = true;
    r.inbox.lines = None;
    read_lines(r, cx);
}

/// A chat opens beside the list: its lines are read, and Roblox is told it was seen.
fn open_talk(r: &mut Root, id: String, cx: &mut Context<Root>) {
    let same = r.inbox.talk_at.as_deref() == Some(id.as_str());
    if same && !r.inbox.peek {
        return;
    }
    r.inbox.peek = false;
    r.inbox.talk_at = Some(id.clone());
    if !same {
        r.inbox.lines = None;
    }
    let mut was = 0;
    if let Some(Ok(l)) = &mut r.inbox.talks {
        if let Some(t) = l.iter_mut().find(|t| t.id == id) {
            was = std::mem::take(&mut t.unread);
        }
    }
    if !same {
        read_lines(r, cx);
    }
    if let Some((_, user, cookie)) = friends::signed(r).filter(|s| !s.2.is_empty()) {
        let ask = id.clone();
        let rx = crate::requests::seen(cookie, ask);
        // Roblox not told: the chat's unread count comes back (it is still unread there).
        cx.spawn(async move |this, cx| {
            if matches!(rx.await, Ok(Ok(()))) || was == 0 {
                return;
            }
            let _ = this.update(cx, |r, cx| {
                if r.inbox.of != user {
                    return;
                }
                if let Some(Ok(l)) = &mut r.inbox.talks {
                    if let Some(t) = l.iter_mut().find(|t| t.id == id && t.unread == 0) {
                        t.unread = was;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }
    cx.notify();
}

/// The party the account is in now (a failure leaves the last one known).
fn read_party(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r).filter(|s| !s.2.is_empty()) else { return };
    let rx = roblox::run(move || {
        let _ = roblox::party_planned(&cookie);
        roblox::party_now(&cookie)
    });
    reply(rx, cx, move |r, got, cx| {
        if r.inbox.of == user {
            if let Ok(p) = got {
                r.inbox.party = p;
                cx.notify();
            }
        }
    });
}

/// A party call for the open chat: start (or join) its party, ask the chat's people to it, or leave it.
#[derive(Clone, Copy)]
enum PartyMove {
    Start,
    Invite,
    Leave,
}

fn party_move(r: &mut Root, what: PartyMove, cx: &mut Context<Root>) {
    let (Some(chat), Some((_, user, cookie))) = (r.inbox.talk_at.clone(), friends::signed(r).filter(|s| !s.2.is_empty())) else { return };
    if r.inbox.party_busy {
        return;
    }
    let party = r.inbox.party.clone();
    // The chat's people who aren't in the party or asked to it yet.
    let people: Vec<i64> = match (&r.inbox.talks, &party) {
        (Some(Ok(l)), Some(p)) => l.iter().find(|t| t.id == chat).map(|t| t.people.keys().copied().filter(|id| *id != user && !p.members.contains(id) && !p.invited.contains(id)).collect()).unwrap_or_default(),
        _ => Vec::new(),
    };
    r.inbox.party_busy = true;
    cx.notify();
    let rx = roblox::run(move || -> Result<Option<roblox::Party>, String> {
        match what {
            PartyMove::Start => roblox::party_start(&cookie, &chat),
            PartyMove::Invite => {
                let p = party.ok_or_else(String::new)?;
                roblox::party_invite(&cookie, &p.id, &people)?;
                roblox::party_now(&cookie)
            }
            PartyMove::Leave => {
                let p = party.ok_or_else(String::new)?;
                roblox::party_leave(&cookie, &p.id).map(|()| None)
            }
        }
    });
    reply(rx, cx, move |r, got, cx| {
        if r.inbox.of != user {
            return;
        }
        r.inbox.party_busy = false;
        match got {
            Ok(p) => {
                r.inbox.party = p;
                // (An answer without the party in it: read what Roblox holds now.)
                if matches!(what, PartyMove::Start) && r.inbox.party.is_none() {
                    read_party(r, cx);
                }
            }
            Err(why) => r.toast = Some((if why.is_empty() { "Roblox".into() } else { why }, "bad".into())),
        }
        cx.notify();
    });
}

/// The open chat's lines, read (again); an answer for a chat no longer open is dropped.
fn read_lines(r: &mut Root, cx: &mut Context<Root>) {
    let (Some(id), Some((_, user, cookie))) = (r.inbox.talk_at.clone(), friends::signed(r)) else { return };
    let ask = id.clone();
    let rx = crate::requests::lines(cookie, ask);
    reply(rx, cx, move |r, got, cx| {
        if r.inbox.of == user && r.inbox.talk_at.as_deref() == Some(id.as_str()) {
            // Lines that fail to come again leave the ones shown.
            if got.is_ok() || !matches!(r.inbox.lines, Some(Ok(_))) {
                // A chat opens at its last line, and stays there as lines come while it is read at its foot (read
                // further up, it keeps its place).
                let h = crate::scrolled::handle("in-lines");
                if !matches!(r.inbox.lines, Some(Ok(_))) || h.max_offset().y + h.offset().y < px(48.) {
                    h.scroll_to_bottom();
                }
                r.inbox.lines = Some(got);
            }
            cx.notify();
        }
    });
}

/// What the box holds is said in the open chat (Enter); said, the box empties and the lines are read again.
pub fn say(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let words = r.chat_box.read(cx).value().trim().to_string();
    let (Some(id), Some((_, user, cookie))) = (r.inbox.talk_at.clone(), friends::signed(r)) else { return };
    if words.is_empty() || r.inbox.saying || cookie.is_empty() {
        return;
    }
    r.inbox.saying = true;
    crate::pages::profile::emoji::close(r);
    cx.notify();
    let (ask, said) = (id.clone(), words.clone());
    let rx = crate::requests::say(cookie, ask, said);
    cx.spawn_in(window, async move |this, cx| {
        let done = rx.await.unwrap_or_else(|_| Err(String::new()));
        let _ = this.update_in(cx, |r, window, cx| {
            if r.inbox.of != user {
                return;
            }
            r.inbox.saying = false;
            // Said: the box empties (when it still holds those words) and the chat still open reads its lines again.
            // Not said: the words stay in the box to send again, and the chat's lines stay; the failure is a toast.
            let here = r.inbox.talk_at.as_deref() == Some(id.as_str());
            match done {
                Ok(()) => {
                    if here && r.chat_box.read(cx).value().trim() == words {
                        r.chat_box.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                    if here {
                        // (To the foot, where what was said comes.)
                        crate::scrolled::handle("in-lines").scroll_to_bottom();
                        read_lines(r, cx);
                    }
                }
                Err(why) => r.toast = Some((crate::net::why_words(&r.i18n, &why), "bad".into())),
            }
            cx.notify();
        });
    })
    .detach();
}

/// The picker opens: for a new group (`to` None), or for people to add to group `to`.
fn start_making(r: &mut Root, to: Option<String>, window: &mut Window, cx: &mut Context<Root>) {
    if to.is_none() {
        r.group_name.update(cx, |s, cx| s.set_value("", window, cx));
    }
    r.group_q.update(cx, |s, cx| s.set_value("", window, cx));
    r.inbox.making = Some(Making { to, ..Default::default() });
    friends::want_list(r, cx);
    cx.notify();
}

fn toggle_pick(r: &mut Root, id: i64, cx: &mut Context<Root>) {
    if let Some(m) = r.inbox.making.as_mut().filter(|m| !m.busy) {
        match m.picked.iter().position(|p| *p == id) {
            Some(i) => {
                m.picked.remove(i);
            }
            None => m.picked.push(id),
        }
        cx.notify();
    }
}

/// A friend's name as shown, else "?" (one no longer a friend).
fn friend_name(r: &Root, id: i64) -> String {
    match &r.friends.list {
        Some(Ok(l)) => l.iter().find(|f| f.id == id).map(|f| if f.display.is_empty() { f.name.clone() } else { f.display.clone() }).unwrap_or_else(|| "?".into()),
        _ => "?".into(),
    }
}

/// The picked are made a group (named, else by the first three of them, as Roblox names one) or added to theirs; the
/// group opens, and the chats are read again.
fn finish_making(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r).filter(|s| !s.2.is_empty()) else { return };
    let typed = r.group_name.read(cx).value().trim().to_string();
    let Some(m) = r.inbox.making.as_ref().filter(|m| !m.busy && !m.picked.is_empty()) else { return };
    let (picked, to) = (m.picked.clone(), m.to.clone());
    let name = if typed.is_empty() { picked.iter().take(3).map(|id| friend_name(r, *id)).collect::<Vec<_>>().join(", ") } else { typed };
    if let Some(m) = r.inbox.making.as_mut() {
        m.busy = true;
    }
    cx.notify();
    let rx = roblox::run(move || match &to {
        Some(id) => roblox::add_to_group(&cookie, id, &picked).map(|()| id.clone()),
        None => roblox::make_group(&cookie, &name, &picked),
    });
    reply(rx, cx, move |r, got, cx| {
        if r.inbox.of != user {
            return;
        }
        match got {
            Ok(id) => {
                r.inbox.making = None;
                r.inbox.peek = false;
                if r.inbox.talk_at.as_deref() != Some(id.as_str()) {
                    r.inbox.talk_at = Some(id);
                    r.inbox.lines = None;
                }
                load(r, 0, cx);
                read_lines(r, cx);
            }
            Err(why) => {
                if let Some(m) = r.inbox.making.as_mut() {
                    m.busy = false;
                }
                r.toast = Some((if why.is_empty() { "Roblox".into() } else { why }, "bad".into()));
            }
        }
        cx.notify();
    });
}

/// A change of the open group (its name, someone out): done, the chats are read again; refused, a toast says why.
fn group_change(r: &mut Root, call: impl FnOnce(&str, &str) -> Result<(), String> + Send + 'static, then: impl FnOnce(&mut Root) + 'static, cx: &mut Context<Root>) {
    let (Some(id), Some((_, user, cookie))) = (r.inbox.talk_at.clone(), friends::signed(r).filter(|s| !s.2.is_empty())) else { return };
    if r.inbox.group_busy {
        return;
    }
    r.inbox.group_busy = true;
    cx.notify();
    let rx = roblox::run(move || call(&cookie, &id));
    reply(rx, cx, move |r, done, cx| {
        if r.inbox.of != user {
            return;
        }
        r.inbox.group_busy = false;
        match done {
            Ok(()) => {
                then(r);
                load(r, 0, cx);
            }
            Err(why) => r.toast = Some((if why.is_empty() { "Roblox".into() } else { why }, "bad".into())),
        }
        cx.notify();
    });
}

fn rename(r: &mut Root, cx: &mut Context<Root>) {
    let name = r.group_name.read(cx).value().trim().to_string();
    if name.is_empty() {
        return;
    }
    let shown = name.clone();
    group_change(r, move |cookie, id| roblox::rename_group(cookie, id, &name), move |r| {
        r.inbox.renaming = false;
        // (Renamed at once here; the chats read again say it too.)
        if let (Some(Ok(l)), Some(at)) = (&mut r.inbox.talks, &r.inbox.talk_at) {
            if let Some(t) = l.iter_mut().find(|t| t.id == *at) {
                t.name = shown;
            }
        }
    }, cx);
}

/// Someone out of the open group: a first click arms it, the second takes them out.
fn remove_member(r: &mut Root, who: i64, cx: &mut Context<Root>) {
    if r.inbox.armed != Some(who) {
        r.inbox.armed = Some(who);
        cx.notify();
        return;
    }
    r.inbox.armed = None;
    group_change(r, move |cookie, id| roblox::remove_from_group(cookie, id, &[who]), move |r| {
        if let (Some(Ok(l)), Some(at)) = (&mut r.inbox.talks, &r.inbox.talk_at) {
            if let Some(t) = l.iter_mut().find(|t| t.id == *at) {
                t.people.remove(&who);
            }
        }
    }, cx);
}

/// A message opens in place (a second click closes it); one not read yet is marked read, here and at Roblox.
fn open(r: &mut Root, id: i64, cx: &mut Context<Root>) {
    r.inbox.open = Some(id);
    let unread = matches!(&r.inbox.letters, Some(Ok(l)) if l.iter().any(|m| m.id == id && !m.read));
    if let (true, Some(_), Some((_, _, cookie))) = (unread, r.inbox.open, friends::signed(r)) {
        if let Some(Ok(l)) = &mut r.inbox.letters {
            if let Some(m) = l.iter_mut().find(|m| m.id == id) {
                m.read = true;
            }
        }
        // The bell counts it no more, at once (it asked Roblox again only a minute or more later).
        crate::pages::games::letter_read(r);
        // A hidden shot's messages aren't Roblox's to mark (no sign-in there).
        if !cookie.is_empty() {
            drop(crate::requests::mark_read(cookie, id));
        }
    }
    cx.notify();
}

pub fn inbox(root: &Root, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let ib = &root.inbox;
    let tab = ib.tab.min(4);
    let (able, viewer) = friends::looking_ref(root);
    let shell = div().id("inbox").relative().size_full().rounded(px(R_PANEL)).bg(c(PANEL)).overflow_hidden().flex().flex_col();
    let unread = match &ib.letters {
        Some(Ok(l)) => l.iter().filter(|m| !m.read).count(),
        _ => 0,
    };
    let waiting = match &ib.talks {
        Some(Ok(l)) => l.iter().filter(|t| t.unread > 0).count(),
        _ => 0,
    };
    let tabs = [(root.tr("in.chat"), waiting), (root.tr("in.messages"), unread), (root.tr("in.notices"), 0), (root.tr("in.deals"), 0), (root.tr("in.trades"), 0)];
    let header = div()
        .flex_none()
        .px(px(PAGE_X))
        .pt(px(18.))
        .pb(px(18.))
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(crate::pages::games::brand(root))
                .relative().child(crate::pages::games::island(root, cx))
                .child(div().flex_1())
                .when(viewer.is_some(), |d| {
                    d.child(IconButton::new("in-refresh", "refresh").size(H_L).busy(ib.reading[tab]).tip(root.tr("fr.refresh")).on_click(cx.listener(|r, _, _, cx| again(r, cx))))
                }),
        )
        .when(!(able.is_empty() || friends::nobody(root)), |d| d.child(div().relative().flex().flex_wrap().items_center().gap(px(4.)).child(flow_from("in-tabs")).children(tabs.into_iter().enumerate().map(|(i, (text, count))| {
            let on = tab == i;
            chip(("in-tab", i), on)
                .h(px(TOOL_H))
                .px(px(12.))
                .cursor_pointer()
                .child(icon(["message", "news", "bell", "robux", "repeat"][i], 15., c(if on { INK } else { MUTED })))
                .child(text)
                .when(count > 0, |d| d.child(chip_count(count, on)))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.inbox.tab = i;
                    cx.notify();
                }))
        })).child(flow_to())));

    let body: AnyElement = if able.is_empty() || friends::nobody(root) {
        friends::need_account(root, "in-add-acc", "in.noAccount", "message", cx)
    } else {
        let rows: Result<Option<Vec<AnyElement>>, AnyElement> = match tab {
            0 => match &ib.talks {
                None => Ok(None),
                Some(Err(e)) => Err(failed(root, "in-retry", e, again, cx)),
                // (No chat at all: one word for the page and the way to start a group, not an empty list beside an empty
                // pane.)
                Some(Ok(l)) if l.is_empty() && ib.making.is_none() => Err(friends::blank(
                    "message",
                    root.tr("in.noChats"),
                    Some(Button::new("in-first-group", root.tr("in.newGroup")).icon("plus").primary().on_click(cx.listener(|r, _, window, cx| start_making(r, None, window, cx)))),
                )
                .into_any_element()),
                Some(Ok(l)) => Err(chat(root, l, width, cx).into_any_element()),
            },
            1 => match &ib.letters {
                None => Ok(None),
                Some(Err(e)) => Err(failed(root, "in-retry", e, again, cx)),
                Some(Ok(l)) if l.is_empty() => Err(friends::blank("news", root.tr("in.noMessages"), None).into_any_element()),
                Some(Ok(l)) => Err(letters(root, l, cx).into_any_element()),
            },
            2 => match &ib.notices {
                None => Ok(None),
                Some(Err(e)) => Err(failed(root, "in-retry", e, again, cx)),
                Some(Ok(l)) if l.is_empty() => Err(friends::blank("bell", root.tr("in.noNotices"), None).into_any_element()),
                Some(Ok(l)) => {
                    // Newest first, whatever order they came in.
                    let mut by: Vec<&Notice> = l.iter().collect();
                    by.sort_by(|a, b| b.when.cmp(&a.when));
                    // The same notice again and again (a game's update, one person's requests) is one row with how
                    // many times, dated by the newest: five equal rows read as a fault.
                    let mut rows: Vec<(&Notice, usize)> = Vec::new();
                    for n in by {
                        match rows.last_mut() {
                            Some((last, k)) if last.kind == n.kind && last.name == n.name && last.text == n.text && last.title == n.title && last.body == n.body => *k += 1,
                            _ => rows.push((n, 1)),
                        }
                    }
                    // This week's apart from the older ones, as a phone's notification list has them.
                    let week_ago = crate::time::now_secs() - 7 * 86400;
                    let mut out: Vec<AnyElement> = Vec::new();
                    let mut was: Option<bool> = None;
                    for (i, (n, k)) in rows.into_iter().enumerate() {
                        let recent = crate::time::iso_secs(&n.when).is_some_and(|t| t >= week_ago);
                        if was != Some(recent) {
                            was = Some(recent);
                            out.push(list_head(root.tr(if recent { "in.thisWeek" } else { "in.earlier" }), None).into_any_element());
                        }
                        out.push(notice(root, i, n, k, cx).into_any_element());
                    }
                    Ok(Some(out))
                }
            },
            3 => match &ib.deals {
                None => Ok(None),
                Some(Err(e)) => Err(failed(root, "in-retry", e, again, cx)),
                Some(Ok(l)) if l.is_empty() => Err(friends::blank("robux", root.tr("in.noDeals"), None).into_any_element()),
                Some(Ok(l)) => {
                    // The same purchase or sale several times on one day is one row: how many times, and what they come to.
                    let f = root.inbox.deal_filter;
                    let mut rows: Vec<(&Deal, usize)> = Vec::new();
                    for d in l.iter().filter(|d| match f {
                        1 => d.amount < 0 && !d.pending,
                        2 => d.amount > 0 && !d.pending,
                        3 => d.pending,
                        _ => true,
                    }) {
                        match rows.last_mut() {
                            Some((last, k)) if last.what == d.what && last.who == d.who && last.amount == d.amount && last.pending == d.pending && day(&last.when) == day(&d.when) => *k += 1,
                            _ => rows.push((d, 1)),
                        }
                    }
                    let mut out: Vec<AnyElement> = vec![robux_summary(root, l, cx)];
                    if rows.is_empty() {
                        out.push(div().px(px(18.)).py(px(28.)).text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("in.noneHere")).into_any_element());
                    }
                    // A year at a time, what it came to at its right.
                    let mut i = 0;
                    while i < rows.len() {
                        let y = local_ymd(&rows[i].0.when).map(|x| x.0);
                        let end = rows[i..].iter().position(|(d, _)| local_ymd(&d.when).map(|x| x.0) != y).map_or(rows.len(), |n| i + n);
                        let sum: i64 = rows[i..end].iter().filter(|(d, _)| !d.pending).map(|(d, k)| d.amount * *k as i64).sum();
                        if let Some(y) = y {
                            out.push(list_head(y.to_string(), Some((with_sign(sum), if sum < 0 { BAD } else if sum > 0 { OK } else { MUTED }))).into_any_element());
                        }
                        for (j, (d, k)) in rows[i..end].iter().enumerate() {
                            out.push(deal(root, i + j, d, *k).into_any_element());
                        }
                        i = end;
                    }
                    Ok(Some(out))
                }
            },
            _ => Err(trades(root, width, cx)),
        };
        match rows {
            Err(e) => e,
            // (On their way: Chat as its list of chats beside the one open, the rest as their rows, breathing.)
            Ok(None) if tab == 0 => div()
                .flex_1()
                .min_h_0()
                .px(px(PAGE_X))
                .pb(px(18. + crate::scrolled::foot()))
                .flex()
                .gap(px(14.))
                .child(div().w(px(340.)).flex_none().overflow_hidden().child(waiting_rows(9, 340., 46., 6.)))
                .child(surface().flex_1().min_w_0().h_full().overflow_hidden().px(px(18.)).py(px(14.)).child(waiting_talk()))
                .into_any_element(),
            Ok(None) => div().px(px(PAGE_X)).pt(px(4.)).overflow_hidden().child(waiting_rows(8, width - 2. * PAGE_X, 56., 6.)).into_any_element(),
            Ok(Some(rows)) => {
                let lists = surface().w_full().flex().flex_col().overflow_hidden().children(rows);
                crate::scrolled::body("in-body", div().px(px(PAGE_X)).pt(px(4.)).pb(px(24.)).child(lists)).into_any_element()
            }
        }
    };
    shell.child(header).child(body)
}

/// A list that couldn't be read: why, and Retry.
fn failed(root: &Root, id: &'static str, why: &str, retry: fn(&mut Root, &mut Context<Root>), cx: &mut Context<Root>) -> AnyElement {
    friends::blank(
        "alert",
        root.i18n.tv("in.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]),
        Some(Button::new(id, root.tr("fr.retry")).icon("refresh").on_click(cx.listener(move |r, _, _, cx| retry(r, cx)))),
    )
    .into_any_element()
}

/// Chat: the chats on the left, the one open on the right with the box to say something under its lines.
fn chat(root: &Root, talks: &[Talk], width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let ib = &root.inbox;
    let me = ib.of;
    let tight = width < 960.;
    let open = ib.talk_at.as_ref().and_then(|id| talks.iter().find(|t| t.id == *id));
    let list = div().id("in-talks").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(2.)).children(talks.iter().enumerate().map(|(i, t)| {
        let id = t.id.clone();
        let on = ib.talk_at.as_deref() == Some(t.id.as_str());
        let face = (!t.face.is_empty()).then(|| images::pic(&t.face, cx)).flatten();
        hot(("in-talk", i))
            .h(px(60.))
            .flex_none()
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(R_M))
            .cursor_pointer()
            .map(|d| if on { d.tones(ca(WHITE, 0.08), ca(WHITE, 0.10)) } else { d.tones(ca(WHITE, 0.), ca(WHITE, 0.05)) })
            .on_click(cx.listener(move |r, _, _, cx| open_talk(r, id.clone(), cx)))
            .child(round_face(face, &t.name, 40.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().truncate().text_size(px(T_M)).font_weight(if t.unread > 0 { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).child(t.name.clone()))
                    .child(div().truncate().text_size(px(T_S)).text_color(c(if t.unread > 0 { TEXT_2 } else { MUTED })).child(t.last.clone())),
            )
            .when(t.unread > 0, |d| {
                d.child(
                    div()
                        .h(px(18.))
                        .min_w(px(18.))
                        .px(px(6.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(c(FACE))
                        .text_size(px(T_XS))
                        .font_weight(FontWeight::BOLD)
                        .font_features(tnum())
                        .text_color(crate::theme::on_text())
                        .child(if t.unread > 99 { "99+".to_string() } else { t.unread.to_string() }),
                )
            })
    }));

    let making = ib.making.is_some();
    // (A block as the open talk beside it is: on the bare picture the talks' names and last lines stood on the trees
    // and flowers, as the Communities page's own list doesn't.)
    // (A third of a small window at most: the talk itself is what needs the room.)
    let list = surface()
        .w(relative(0.36))
        .min_w(px(270.))
        .max_w(px(340.))
        .flex_none()
        .h_full()
        .p(px(6.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex_none()
                .pl(px(10.))
                .pr(px(2.))
                .pt(px(4.))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(T_H))
                .font_weight(FontWeight::SEMIBOLD)
                .child(div().flex_1().min_w_0().flex().items_baseline().gap(px(8.)).child(div().truncate().child(root.tr("in.chat"))).child(div().flex_none().font_weight(FontWeight::NORMAL).text_color(c(MUTED)).font_features(tnum()).child(talks.len().to_string())))
                .child(Button::new("in-new-group", root.tr("in.newGroup")).icon("plus").small().quiet().disabled(making).on_click(cx.listener(|r, _, window, cx| start_making(r, None, window, cx)))),
        )
        .child(list);

    let pane: AnyElement = match (open, &ib.lines) {
        _ if making => composer(root, open, cx).into_any_element(),
        (None, _) => friends::blank("message", root.tr("in.pickChat"), None).into_any_element(),
        (Some(_), None) => div().size_full().px(px(18.)).py(px(14.)).overflow_hidden().child(waiting_talk()).into_any_element(),
        (Some(_), Some(Err(why))) => failed(root, "in-lines-retry", why, read_lines, cx),
        (Some(t), Some(Ok(lines))) => {
            // What one person says within minutes stands together, the time under the last of it; a new day has its
            // date over it.
            const RUN: i64 = 10 * 60;
            let at: Vec<Option<i64>> = lines.iter().map(|l| crate::time::iso_secs(&l.when)).collect();
            let day_of = |i: usize| at[i].map(|t| (t + crate::time::utc_offset_secs()).div_euclid(86400));
            let joined = |a: usize, b: usize| {
                lines[a].sender == lines[b].sender && day_of(a) == day_of(b) && at[a].zip(at[b]).is_none_or(|(x, y)| y - x < RUN)
            };
            let today = (crate::time::now_secs() + crate::time::utc_offset_secs()).div_euclid(86400);
            let bubbles = lines.iter().enumerate().map(|(i, l)| {
                let mine = l.sender == me;
                let first = i == 0 || !joined(i - 1, i);
                let last = i + 1 == lines.len() || !joined(i, i + 1);
                let date = day_of(i).filter(|d| i == 0 || day_of(i - 1) != Some(*d)).map(|d| match today - d {
                    0 => root.tr("alog.today"),
                    1 => root.tr("alog.yesterday"),
                    _ => short_day(&l.when),
                });
                let time = at[i].filter(|_| last).map(|t| {
                    let s = (t + crate::time::utc_offset_secs()).rem_euclid(86400);
                    crate::time::hm(s / 3600, s % 3600 / 60)
                });
                let line = div().flex().when(mine, |d| d.justify_end()).child(
                    div()
                        .min_w_0()
                        .max_w(px(560.))
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .when(mine, |d| d.items_end())
                        .when(!mine, |d| d.items_start())
                        // In a group, who said it stands over their words.
                        .when(t.group && !mine && first, |d| d.child(div().px(px(4.)).text_size(px(T_S)).text_color(c(MUTED)).child(t.people.get(&l.sender).cloned().unwrap_or_default())))
                        .child(div().max_w_full().px(px(14.)).py(px(8.)).rounded(px(R_L)).bg(if mine { tinted(RAISED, FACE, 0.2) } else { c(RAISED_2) }).text_size(px(T_M)).line_height(px(21.)).text_color(c(TEXT)).child(l.text.clone()))
                        .children(time.map(|t| div().px(px(4.)).text_size(px(T_XS)).text_color(c(MUTED)).font_features(tnum()).child(t))),
                );
                div()
                    .flex()
                    .flex_col()
                    .when(i > 0, |d| d.pt(px(if first { 12. } else { 3. })))
                    .children(date.map(|t| div().pt(px(if i == 0 { 0. } else { 6. })).pb(px(12.)).flex().justify_center().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(t)))
                    .child(line)
            });
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_none()
                        .px(px(18.))
                        .py(px(12.))
                        .border_b_1()
                        .border_color(c(LINE))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(round_face((!t.face.is_empty()).then(|| images::pic(&t.face, cx)).flatten(), &t.name, 36.))
                        .child(div().flex_1().min_w_0().text_size(px(T_GROUP)).font_weight(FontWeight::SEMIBOLD).truncate().child(t.name.clone()))
                        .child(party_bar(root, t, cx))
                        .when(t.group, |d| {
                            d.child(
                                IconButton::new("in-members", "users")
                                    .size(H_M)
                                    .when(ib.members, |b| b.filled())
                                    .tip(root.tr("in.members"))
                                    .on_click(cx.listener(|r, _, _, cx| {
                                        r.inbox.members = !r.inbox.members;
                                        r.inbox.armed = None;
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        // (In a small window the people stand in the talk's place, not beside a sliver of it.)
                        .when(!(tight && t.group && ib.members), |d| d.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .flex()
                                .flex_col()
                                .child(crate::scrolled::boxed("in-lines", div().px(px(18.)).py(px(14.)).flex().flex_col().children(bubbles)))
                                .child(
                                    div()
                                        .flex_none()
                                        .p(px(12.))
                                        .border_t_1()
                                        .border_color(c(LINE))
                                        .when(ib.saying, |d| d.opacity(0.6))
                                        // (The picker opens above: the box is at the window's foot.)
                                        .child(field(&root.chat_box, Some("message")).pl(px(14.)).pr(px(6.)).child(crate::pages::profile::emoji::corner(root, "chat", &root.chat_box, true, cx))),
                                ),
                        ))
                        .when(t.group && ib.members, |d| d.child(members(root, t, tight, cx))),
                )
                .into_any_element()
        }
    };
    div().flex_1().min_h_0().px(px(PAGE_X)).pb(px(18. + crate::scrolled::foot())).flex().gap(px(14.)).child(list).child(surface().flex_1().min_w_0().h_full().overflow_hidden().flex().flex_col().child(pane))
}

/// The open chat's party: Start party when the account is in none of this chat's, else how many are in it, Invite (the
/// chat's people not in it or asked yet) and Leave.
fn party_bar(root: &Root, t: &Talk, cx: &mut Context<Root>) -> Div {
    let ib = &root.inbox;
    let here = ib.party.as_ref().filter(|p| p.channel.is_empty() || p.channel == t.id);
    let row = div().flex_none().flex().items_center().gap(px(8.)).when(ib.party_busy, |d| d.opacity(0.6));
    match here {
        None => row.child(Button::new("in-party-start", root.tr("party.start")).icon("users").small().disabled(ib.party_busy).on_click(cx.listener(|r, _, _, cx| party_move(r, PartyMove::Start, cx)))),
        Some(p) => {
            let others = t.people.keys().filter(|id| !p.members.contains(id) && !p.invited.contains(id)).count();
            row.child(tint_pill(root.i18n.tv("party.in", &[("n", &p.members.len().max(1).to_string())]), OK))
                .when(others > 0 && t.people.len() > 1, |d| {
                    d.child(Button::new("in-party-invite", root.tr("party.invite")).icon("userPlus").small().disabled(ib.party_busy).on_click(cx.listener(|r, _, _, cx| party_move(r, PartyMove::Invite, cx))))
                })
                .child(Button::new("in-party-leave", root.tr("party.leave")).quiet().small().disabled(ib.party_busy).on_click(cx.listener(|r, _, _, cx| party_move(r, PartyMove::Leave, cx))))
        }
    }
}

/// The picker in the chat's place: friends to tick (found by name), and for a new group its name; then Create (two
/// friends at least: one is a chat, not a group) or Add.
fn composer(root: &Root, open: Option<&Talk>, cx: &mut Context<Root>) -> impl IntoElement {
    let Some(m) = &root.inbox.making else { return div() };
    let adding = m.to.is_some();
    let members: HashSet<i64> = if adding { open.map(|t| t.people.keys().copied().collect()).unwrap_or_default() } else { HashSet::new() };
    let need = if adding { 1 } else { 2 };
    let q = root.group_q.read(cx).value().trim().to_lowercase();
    let picks: AnyElement = match &root.friends.list {
        None => empty_note(root.tr("in.loading")).into_any_element(),
        Some(Err(why)) => failed(root, "in-picks-retry", why, |r, cx| {
            r.friends.list = None;
            friends::want_list(r, cx);
            cx.notify();
        }, cx),
        Some(Ok(l)) => {
            let rows: Vec<AnyElement> = l
                .iter()
                .filter(|f| !members.contains(&f.id))
                .filter(|f| q.is_empty() || f.display.to_lowercase().contains(&q) || f.name.to_lowercase().contains(&q))
                .enumerate()
                .map(|(i, f)| {
                    let on = m.picked.contains(&f.id);
                    let id = f.id;
                    let shown = if f.display.is_empty() { f.name.clone() } else { f.display.clone() };
                    hot(("in-pick", i))
                        .h(px(52.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .rounded(px(R_M))
                        .cursor_pointer()
                        .map(|d| if on { d.tones(ca(WHITE, 0.08), ca(WHITE, 0.10)) } else { d.tones(ca(WHITE, 0.), ca(WHITE, 0.05)) })
                        .child(round_face((!f.face.is_empty()).then(|| images::pic(&f.face, cx)).flatten(), &shown, 36.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).child(shown))
                                .child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(format!("@{}", f.name))),
                        )
                        .child(if on { tick_mark(20.) } else { div().size(px(20.)).flex_none().rounded(px(R_XS)).border_1().border_color(ca(TEXT, 0.3)) })
                        .on_click(cx.listener(move |r, _, _, cx| toggle_pick(r, id, cx)))
                        .into_any_element()
                })
                .collect();
            if rows.is_empty() {
                empty_note(root.tr("in.noFriends")).into_any_element()
            } else {
                crate::scrolled::boxed("in-picks", div().px(px(8.)).py(px(6.)).flex().flex_col().gap(px(2.)).children(rows)).into_any_element()
            }
        }
    };
    let n = m.picked.len();
    let title = match (adding, open) {
        (true, Some(t)) => root.i18n.tv("in.addTo", &[("name", &t.name)]),
        _ => root.tr("in.newGroup"),
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .when(m.busy, |d| d.opacity(0.7))
        .child(
            div()
                .flex_none()
                .px(px(18.))
                .pt(px(14.))
                .pb(px(12.))
                .border_b_1()
                .border_color(c(LINE))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(div().text_size(px(T_GROUP)).font_weight(FontWeight::SEMIBOLD).truncate().child(title))
                .when(!adding, |d| d.child(field(&root.group_name, Some("edit")).px(px(14.))))
                .child(field(&root.group_q, Some("search")).px(px(14.))),
        )
        .child(div().flex_1().min_h_0().flex().flex_col().child(picks))
        .child(
            div()
                .flex_none()
                .p(px(12.))
                .border_t_1()
                .border_color(c(LINE))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().truncate().text_size(px(T_S)).text_color(c(MUTED)).when(n < need, |d| d.child(root.tr(if adding { "in.pickOne" } else { "in.pickTwo" }))))
                .child(Button::new("in-make-cancel", root.tr("gp.cancel")).quiet().on_click(cx.listener(|r, _, _, cx| {
                    r.inbox.making = None;
                    cx.notify();
                })))
                .child(
                    Button::new("in-make-go", format!("{} ({n})", root.tr(if adding { "in.add" } else { "in.create" })))
                        .primary()
                        .disabled(n < need || m.busy)
                        .on_click(cx.listener(|r, _, _, cx| finish_making(r, cx))),
                ),
        )
}

/// A group's members beside its lines: its name (changed here), Add people, and each member (a second click on the
/// mark beside one takes them out).
fn members(root: &Root, t: &Talk, alone: bool, cx: &mut Context<Root>) -> impl IntoElement {
    let ib = &root.inbox;
    let me = ib.of;
    let faces: std::collections::HashMap<i64, String> = match &root.friends.list {
        Some(Ok(l)) => l.iter().map(|f| (f.id, f.face.clone())).collect(),
        _ => Default::default(),
    };
    let mut people: Vec<(i64, String)> = t.people.iter().map(|(id, n)| (*id, n.clone())).collect();
    // You first, then by name.
    people.sort_by(|a, b| (a.0 != me).cmp(&(b.0 != me)).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    let name_row = if ib.renaming {
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(field(&root.group_name, Some("edit")))
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(Button::new("in-rename-go", root.tr("rs.save")).primary().small().disabled(ib.group_busy).on_click(cx.listener(|r, _, _, cx| rename(r, cx))))
                    .child(Button::new("in-rename-no", root.tr("gp.cancel")).quiet().small().on_click(cx.listener(|r, _, _, cx| {
                        r.inbox.renaming = false;
                        cx.notify();
                    }))),
            )
    } else {
        let now = t.name.clone();
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().flex_1().min_w_0().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(t.name.clone()))
            .child(IconButton::new("in-rename", "edit").size(H_S).tip(root.tr("in.rename")).on_click(cx.listener(move |r, _, window, cx| {
                let now = now.clone();
                r.group_name.update(cx, |s, cx| s.set_value(now, window, cx));
                r.inbox.renaming = true;
                cx.notify();
            })))
    };
    let id = t.id.clone();
    let rows = people.into_iter().enumerate().map(|(i, (who, name))| {
        let face = faces.get(&who).filter(|f| !f.is_empty()).and_then(|f| images::pic(f, cx));
        let armed = ib.armed == Some(who);
        div()
            .h(px(44.))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(round_face(face, &name, 30.))
            .child(div().flex_1().min_w_0().truncate().text_size(px(T_M)).child(name))
            .when(who == me, |d| d.child(div().flex_none().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("in.you"))))
            .when(who != me, |d| {
                d.child(if armed {
                    Button::new(("in-out-sure", i), root.tr("in.removeSure")).danger().small().disabled(ib.group_busy).on_click(cx.listener(move |r, _, _, cx| remove_member(r, who, cx))).into_any_element()
                } else {
                    IconButton::new(("in-out", i), "x").size(H_S).tip(root.tr("in.remove")).on_click(cx.listener(move |r, _, _, cx| remove_member(r, who, cx))).into_any_element()
                })
            })
    }).collect::<Vec<_>>();
    div()
        .map(|d| if alone { d.flex_1().min_w_0() } else { d.w(px(270.)).flex_none().border_l_1().border_color(c(LINE)) })
        .h_full()
        .flex()
        .flex_col()
        .when(ib.group_busy, |d| d.opacity(0.7))
        .child(
            div()
                .flex_none()
                .p(px(14.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(name_row)
                .child(Button::new("in-add-people", root.tr("in.addPeople")).icon("userPlus").small().on_click(cx.listener(move |r, _, window, cx| start_making(r, Some(id.clone()), window, cx))))
                .child(div().flex().items_center().gap(px(6.)).text_size(px(T_S)).child(div().font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(root.tr("in.members"))).child(div().text_color(c(MUTED)).font_features(tnum()).child(t.people.len().to_string()))),
        )
        .child(crate::scrolled::boxed("in-members-list", div().px(px(14.)).pb(px(12.)).flex().flex_col().children(rows)))
}

/// Trades: the four lists Roblox keeps, and under them the list shown; a trade opens in its row.
fn trades(root: &Root, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let ib = &root.inbox;
    if let Some(t) = &ib.compose {
        return div().flex_1().min_h_0().flex().flex_col().child(trade_window(root, t, width, cx)).into_any_element();
    }
    let list = ib.trade_list.min(roblox::TRADES.len() - 1);
    let kinds = div().relative().flex().flex_wrap().items_center().gap(px(4.)).child(flow_from("in-trade-kinds")).children((0..roblox::TRADES.len()).map(|i| {
        chip(("in-trades", i), list == i).h(px(TOOL_H)).px(px(12.)).cursor_pointer().child(root.tr(&format!("in.tr.{i}"))).on_click(cx.listener(move |r, _, _, cx| pick_trades(r, i, cx)))
    })).child(flow_to());
    let body: AnyElement = match &ib.trades {
        None => div().px(px(PAGE_X)).pt(px(4.)).overflow_hidden().child(waiting_rows(6, width - 2. * PAGE_X, 68., GRID_GAP)).into_any_element(),
        Some(Err(why)) => failed(root, "in-trades-retry", why, again, cx),
        Some(Ok(l)) if l.is_empty() => friends::blank(
            "repeat",
            format!("{} {}", root.tr("in.noTrades"), root.i18n.tv("in.noTradesHow", &[("b", &root.tr("trd.open"))])),
            Some(Button::new("in-trade-who", root.tr("in.tradeWho")).icon("users").primary().on_click(cx.listener(|r, _, _, cx| {
                r.games.view = crate::pages::games::View::Friends;
                cx.notify();
            }))),
        )
        .into_any_element(),
        Some(Ok(l)) => {
            let rows: Vec<AnyElement> = l.iter().enumerate().map(|(i, t)| trade(root, i, t, list, cx).into_any_element()).collect();
            crate::scrolled::body("in-trades-body", div().px(px(PAGE_X)).pt(px(4.)).pb(px(24.)).flex().flex_col().gap(px(GRID_GAP)).children(rows))
                .into_any_element()
        }
    };
    div().flex_1().min_h_0().flex().flex_col().child(div().flex_none().px(px(PAGE_X)).pb(px(14.)).flex().child(kinds)).child(body).into_any_element()
}

/// What a side is worth: its things by RAP, and its Robux.
fn worth(s: &TradeSide) -> i64 {
    s.items.iter().map(|i| i.rap).sum::<i64>() + s.robux
}

/// One side of a trade: each thing with its serial number and RAP, the Robux put in, and what it all comes to.
fn side(root: &Root, title: String, s: &TradeSide, cx: &mut Context<Root>) -> Div {
    let amount = |n: i64, strong: bool| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(T_M))
            .font_features(tnum())
            .text_color(c(if strong { TEXT } else { TEXT_2 }))
            .when(strong, |d| d.font_weight(FontWeight::SEMIBOLD))
            .child(icon("robux", 13., c(if strong { TEXT } else { TEXT_2 })))
            .child(thousands(n))
    };
    let items: Vec<Div> = s
        .items
        .iter()
        .map(|i| {
            let pic = (!i.pic.is_empty()).then(|| images::pic_sq(&i.pic, 44., cx)).flatten();
            let tone = (!i.pic.is_empty()).then(|| images::tone(&i.pic, cx)).flatten();
            div()
                .h(px(52.))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().size(px(44.)).flex_none().rounded(px(R_M)).bg(match tone { Some(t) => mix(c(t), c(RAISED), 0.6), None => c(RAISED_2) }).overflow_hidden().flex().items_center().justify_center().map(|d| match pic { Some(p) => d.child(img(p).size(px(44.)).object_fit(ObjectFit::Contain)), None => d.child(icon("tag", 16., c(MUTED))) }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().text_size(px(T_M)).text_color(c(TEXT)).child(i.name.clone()))
                        .when(i.serial > 0, |d| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(format!("#{}", i.serial)))),
                )
                .child(amount(i.rap, false))
        })
        .collect();
    div()
        .flex_1()
        .min_w(px(280.))
        .p(px(14.))
        .rounded(px(R_L))
        .bg(c(INSET))
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(div().pb(px(4.)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(title))
        .children(items)
        .when(s.robux > 0, |d| d.child(div().h(px(36.)).flex().items_center().justify_between().child(div().text_size(px(T_M)).text_color(c(TEXT)).child("Robux")).child(amount(s.robux, false))))
        .when(s.items.is_empty() && s.robux == 0, |d| d.child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("in.tr.nothing"))))
        // (The two sides stand as tall as each other, their totals on one line at the foot.)
        .child(div().flex_1())
        .child(div().mt(px(4.)).pt(px(8.)).border_t_1().border_color(c(LINE)).flex().justify_end().child(amount(worth(s), true)))
}

/// A trade's row: who it is with, when, where it stands; open, its two sides, who comes out ahead by RAP, and for one
/// still open Accept (a first click arms it) and Decline, or for one the account sent, taking it back.
fn trade(root: &Root, i: usize, t: &Trade, list: usize, cx: &mut Context<Root>) -> impl IntoElement {
    let ib = &root.inbox;
    let id = t.id;
    let open = ib.trade_at == Some(id);
    let face = (!t.face.is_empty()).then(|| images::pic(&t.face, cx)).flatten();
    let status = {
        let key = format!("in.ts.{}", t.status);
        let said = root.tr(&key);
        if said == key { t.status.clone() } else { said }
    };
    let dates = if t.until.is_empty() || list > 1 { day(&t.when) } else { format!("{}, {}", day(&t.when), root.i18n.tv("in.tr.until", &[("d", &day(&t.until))])) };
    let head = focusable(div().id(("in-trade", i)))
        .flex()
        .items_center()
        .gap(px(12.))
        .cursor_pointer()
        .on_click(cx.listener(move |r, _, _, cx| {
            open_trade(r, id, cx);
            cx.notify();
        }))
        .child(round_face(face, &t.who, 40.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT)).child(t.who.clone()))
                .child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(dates)),
        )
        .child(badge(status, match t.status.as_str() {
            "Completed" => Tone::Ok,
            "Declined" | "RejectedDueToError" => Tone::Bad,
            _ => Tone::Muted,
        }))
        .child(icon(if open { "chevronUp" } else { "chevronDown" }, 14., c(DIM)));

    let detail: Option<Div> = open.then(|| match &ib.trade {
        None => div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("in.loading")),
        Some(Err(why)) => div().text_size(px(T_M)).text_color(c(MUTED)).child(root.i18n.tv("in.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])),
        Some(Ok(d)) => {
            let gain = worth(&d.theirs) - worth(&d.mine);
            let verdict = match gain {
                0 => div().text_color(c(TEXT_2)).child(root.tr("in.tr.even")),
                g if g > 0 => div().text_color(c(OK)).child(root.i18n.tv("in.tr.win", &[("n", &thousands(g))])),
                g => div().text_color(c(WARN)).child(root.i18n.tv("in.tr.lose", &[("n", &thousands(-g))])),
            };
            // Only a trade still open can be answered: one that came in, or one this account sent (taken back).
            let live = t.status == "Open" && list < 2;
            let acts: Option<Div> = live.then(|| {
                if ib.trade_busy {
                    div().flex().child(Button::new("tr-busy", root.tr("in.loading")).disabled(true))
                } else if list == 1 {
                    div().flex().child(Button::new("tr-take", root.tr("in.tr.cancel")).on_click(cx.listener(|r, _, _, cx| trade_act(r, false, cx))))
                } else if ib.trade_armed {
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(Button::new("tr-confirm", root.tr("shop.confirm")).primary().on_click(cx.listener(|r, _, _, cx| trade_act(r, true, cx))))
                        .child(Button::new("tr-back", root.tr("gp.cancel")).on_click(cx.listener(|r, _, _, cx| {
                            r.inbox.trade_armed = false;
                            cx.notify();
                        })))
                } else {
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(Button::new("tr-accept", root.tr("in.tr.accept")).primary().on_click(cx.listener(|r, _, _, cx| {
                            r.inbox.trade_armed = true;
                            r.inbox.trade_said = None;
                            cx.notify();
                        })))
                        .child(Button::new("tr-decline", root.tr("in.tr.decline")).on_click(cx.listener(|r, _, _, cx| trade_act(r, false, cx))))
                        // Counter: the trade window with this trade's two sides in it (Roblox's own Counter).
                        .child(Button::new("tr-counter", root.tr("trd.counter")).quiet().icon("repeat").on_click(cx.listener({
                            let (who, name, detail) = (t.who_id, t.who.clone(), d.clone());
                            move |r, _, _, cx| start_compose(r, who, name.clone(), Some((id, detail.clone())), cx)
                        })))
                }
            });
            // Turned down (Roblox may want its own check first): said, with the way to its page.
            let said = ib.trade_said.as_ref().map(|why| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().text_size(px(T_M)).text_color(c(WARN)).child(root.i18n.tv("shop.refused", &[("why", why)])))
                    .child(Button::new("tr-web", root.tr("shop.open")).small().icon("external").on_click(cx.listener(|r, _, _, _| r.send(Cmd::OpenRobloxPage { kind: "trades".into(), id: String::new() }))))
            });
            div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(div().flex().flex_wrap().items_stretch().gap(px(GRID_GAP)).child(side(root, root.tr("in.tr.give"), &d.mine, cx)).child(side(root, root.tr("in.tr.get"), &d.theirs, cx)))
                .child(verdict.text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD))
                .children(acts)
                .children(said)
        }
    });
    // (Open is not "picked": the yellow ring means chosen elsewhere in the app, so an open trade only stands out by a
    // hairline round it and one under its head.)
    block()
        .w_full()
        .px(px(18.))
        .py(px(14.))
        .border_1()
        .border_color(if open { ca(WHITE, 0.12) } else { ca(WHITE, 0.) })
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(head)
        .when(open, |d| d.child(div().h(px(1.)).mx(px(-18.)).bg(c(LINE))))
        .children(detail)
}

/// A row of a list in one card: a hairline above every row but the first.
fn row(i: usize) -> Div {
    div().px(px(18.)).py(px(12.)).when(i > 0, |d| d.border_t_1().border_color(c(LINE)))
}

/// Who something is from, round: their picture, or the first letter of their name.
fn round_face(pic: Option<std::sync::Arc<Image>>, name: &str, size: f32) -> Div {
    let first: String = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
    div().size(px(size)).flex_none().rounded_full().bg(c(RAISED_2)).overflow_hidden().flex().items_center().justify_center().map(|d| match pic {
        Some(p) => d.child(img(p).size_full().rounded_full()),
        None => d.child(div().text_size(px(size * 0.42)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(first)),
    })
}

/// A date's day in this PC's time: (year, month, day) out of Roblox's ISO time.
fn local_ymd(iso: &str) -> Option<(i64, i64, i64)> {
    crate::time::iso_secs(iso).map(|t| crate::time::civil((t + crate::time::utc_offset_secs()).div_euclid(86400)))
}

/// A day without its year (the list says the year above it): "November 16", "16 tháng 11".
fn short_day(iso: &str) -> String {
    local_ymd(iso).map(|(_, m, d)| crate::lang::cur().day_month(d, m)).unwrap_or_else(|| day(iso))
}

/// A sum with its sign: +1,200, −75.
fn with_sign(n: i64) -> String {
    match n {
        0 => "0".into(),
        n if n > 0 => format!("+{}", thousands(n)),
        n => format!("\u{2212}{}", thousands(-n)),
    }
}

/// A list's group name (a year, This week), what the group comes to at its right.
fn list_head(title: String, right: Option<(String, u32)>) -> Div {
    div()
        .px(px(18.))
        .pt(px(14.))
        .pb(px(6.))
        .flex()
        .items_center()
        .justify_between()
        .text_size(px(T_S))
        .font_weight(FontWeight::SEMIBOLD)
        .child(div().text_color(c(MUTED)).child(title))
        .when_some(right, |d, (t, tone)| d.child(div().font_features(tnum()).text_color(c(tone)).child(t)))
}

/// Messages, as mail is read: the list on the left on its own block (on the bare picture the rows stood on the trees
/// and flowers), a year at a time; the one picked in full on the right. Until one is picked the newest is shown there
/// (so the pane isn't an empty box); it is marked read only when it is picked.
fn letters(root: &Root, list: &[Letter], cx: &mut Context<Root>) -> impl IntoElement {
    let ib = &root.inbox;
    let shown = ib.open.and_then(|id| list.iter().find(|m| m.id == id)).or(list.first());
    let at = shown.map(|m| m.id);
    let mut items: Vec<AnyElement> = Vec::new();
    let mut year = None;
    for (i, m) in list.iter().enumerate() {
        let y = local_ymd(&m.when).map(|x| x.0);
        if y != year {
            year = y;
            if let Some(y) = y {
                items.push(div().px(px(10.)).pt(px(if items.is_empty() { 6. } else { 14. })).pb(px(4.)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(y.to_string()).into_any_element());
            }
        }
        items.push(letter(root, i, m, at == Some(m.id), cx).into_any_element());
    }
    let rows = surface().w(relative(0.42)).min_w(px(290.)).max_w(px(420.)).flex_none().h_full().overflow_hidden().child(div().id("in-letters").size_full().overflow_y_scroll().p(px(6.)).flex().flex_col().gap(px(2.)).children(items));
    let pane: AnyElement = match shown {
        None => div().into_any_element(),
        Some(m) => {
            let face = (!m.face.is_empty()).then(|| images::pic(&m.face, cx)).flatten();
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_none()
                        .px(px(22.))
                        .py(px(18.))
                        .border_b_1()
                        .border_color(c(LINE))
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .child(round_face(face, &m.from, 44.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(3.))
                                .child(div().text_size(px(T_GROUP)).font_weight(FontWeight::BOLD).line_height(px(24.)).truncate().child(m.subject.clone()))
                                .child(div().text_size(px(T_M)).text_color(c(MUTED)).truncate().child(format!("{}, {}", m.from, day(&m.when)))),
                        ),
                )
                .child(crate::scrolled::boxed("in-letter-body", div().px(px(22.)).py(px(18.)).max_w(px(760.)).text_size(px(T_M)).text_color(c(TEXT_2)).line_height(px(22.)).children(m.body.lines().enumerate().map(|(k, l)| body_line(k, l, cx)))))
                .into_any_element()
        }
    };
    div().flex_1().min_h_0().px(px(PAGE_X)).pb(px(18. + crate::scrolled::foot())).flex().gap(px(14.)).child(rows).child(surface().flex_1().min_w_0().h_full().overflow_hidden().child(pane))
}

/// A line of a message: its words, and each web address in it as a button that opens it (an address in the words
/// broke mid-word at the line's end and couldn't be opened).
fn body_line(k: usize, line: &str, cx: &mut Context<Root>) -> AnyElement {
    let mut words: Vec<String> = Vec::new();
    let mut links: Vec<String> = Vec::new();
    for w in line.split_whitespace() {
        if w.starts_with("https://") || w.starts_with("http://") {
            links.push(w.trim_end_matches(['.', ',', ')', ';']).to_string());
        } else {
            words.push(w.to_string());
        }
    }
    let text = words.join(" ");
    div()
        .min_h(px(22.))
        .flex()
        .flex_col()
        .gap(px(10.))
        .when(!text.is_empty(), |d| d.child(text))
        .children(links.into_iter().enumerate().map(|(j, url)| {
            let shown = url.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").trim_end_matches('/').to_string();
            div().flex().child(
                hot(SharedString::from(format!("in-url-{k}-{j}")))
                    .h(px(H_L))
                    .max_w_full()
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(px(R_M))
                    .tones(c(RAISED_2), tinted(RAISED_2, WHITE, 0.06))
                    .cursor_pointer()
                    .text_color(c(TEXT))
                    .font_weight(FontWeight::MEDIUM)
                    .child(icon("link", 14., c(TEXT_2)))
                    .child(div().min_w_0().truncate().child(shown))
                    .child(icon("external", 13., c(MUTED)))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        if url.contains("roblox.com") {
                            if let Some((account, _, _)) = friends::signed(r) {
                                open_link(r, &account, &url, cx);
                            }
                        } else {
                            r.send(Cmd::WikiOpen { url: url.clone() });
                        }
                    })),
            )
        }))
        .into_any_element()
}

/// A message in the list: who it is from (a face), its subject and when, how it begins. Unread: a dot, the subject
/// bold. (Who sent it is said only when it isn't Roblox, which sends nearly all of them.)
fn letter(_root: &Root, i: usize, m: &Letter, on: bool, cx: &mut Context<Root>) -> impl IntoElement {
    let id = m.id;
    let first = m.body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_string();
    let first = if m.from.eq_ignore_ascii_case("roblox") || m.from.is_empty() { first } else { format!("{}: {first}", m.from) };
    let face = (!m.face.is_empty()).then(|| images::pic(&m.face, cx)).flatten();
    hot(("in-letter", i))
        .h(px(62.))
        .flex_none()
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(12.))
        .rounded(px(R_M))
        .cursor_pointer()
        .map(|d| if on { d.tones(ca(WHITE, 0.08), ca(WHITE, 0.10)) } else { d.tones(ca(WHITE, 0.), ca(WHITE, 0.05)) })
        .on_click(cx.listener(move |r, _, _, cx| open(r, id, cx)))
        .child(round_face(face, &m.from, 40.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().flex_1().min_w_0().truncate().text_size(px(T_M)).font_weight(if m.read { FontWeight::MEDIUM } else { FontWeight::BOLD }).text_color(c(TEXT)).child(m.subject.clone()))
                        .child(div().flex_none().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(short_day(&m.when))),
                )
                .child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(first)),
        )
        .when(!m.read, |d| d.child(div().size(px(8.)).flex_none().rounded_full().bg(c(FACE))))
}

fn notice(root: &Root, i: usize, n: &Notice, times: usize, cx: &mut Context<Root>) -> impl IntoElement {
    // Roblox's own words when it sent them; else worded here by its kind, with the name it is about.
    let words = if !n.text.is_empty() {
        n.text.clone()
    } else {
        let key = format!("in.n.{}", n.kind);
        let known = ["FriendRequestReceived", "FriendRequestAccepted", "PrivateMessageReceived", "ExperienceInvitation", "GroupJoinRequestAccepted", "GameUpdate"].contains(&n.kind.as_str()) && !n.name.is_empty();
        if known { root.i18n.tv(&key, &[("name", &n.name)]) } else { root.tr("in.n.other") }
    };
    // Its picture as Roblox's list has it (a face round, the rest with soft corners), else a mark for its kind.
    let pic = (!n.pic.is_empty()).then(|| images::pic(&n.pic, cx)).flatten();
    let mark = div().size(px(40.)).flex_none().overflow_hidden().bg(ca(WHITE, 0.05)).flex().items_center().justify_center().map(|d| if n.round { d.rounded_full() } else { d.rounded(px(R_S)) });
    let mark = match pic {
        Some(p) => mark.child(img(p).size_full().object_fit(ObjectFit::Cover)),
        None => mark.child(icon(
            match n.kind.as_str() {
                "FriendRequestReceived" => "userPlus",
                "FriendRequestAccepted" => "users",
                "PrivateMessageReceived" => "message",
                "ExperienceInvitation" => "gamepad",
                "GroupJoinRequestAccepted" => "users",
                "GameUpdate" => "gamepad",
                _ => "bell",
            },
            16.,
            c(TEXT_2),
        )),
    };
    // (Not acted on yet: a dot and its words in full ink; acted on: a step quieter, as Roblox's list has them.)
    let ink = if n.fresh { c(TEXT) } else { c(TEXT_2) };
    // Roblox's buttons, sorted out: Dismiss is the × that shows under the mouse; a button that only opens a page
    // ("Read") is what a press on the row does; the rest (Join, Accept…) stay, quiet. Every row's orange Read and
    // Dismiss read as a wall of buttons.
    let dismiss = n.buttons.iter().find(|b| roblox::notice_dismisses(b)).map(|b| b.actions.clone());
    // (No tap of its own: the first button that opens something is what a press on the row does.)
    let tap = if !n.tap.is_empty() { n.tap.clone() } else { n.buttons.iter().find(|b| !roblox::notice_dismisses(b) && !roblox::notice_joins(b)).map(|b| b.actions.clone()).unwrap_or_default() };
    let busy = root.inbox.notice_busy.as_deref() == Some(n.id.as_str());
    let (nid, sender) = (n.id.clone(), n.sender);
    let buttons: Vec<AnyElement> = n
        .buttons
        .iter()
        .enumerate()
        // (A button doing what the row's press does is that press: Roblox's View, Open and Visit.)
        .filter(|(_, b)| !roblox::notice_dismisses(b) && b.actions.iter().map(|a| (&a.kind, &a.path)).ne(tap.iter().map(|a| (&a.kind, &a.path))))
        .take(2)
        .map(|(b, x)| {
            let (nid, actions) = (nid.clone(), x.actions.clone());
            let button = Button::new(SharedString::from(format!("in-nb-{i}-{b}")), x.label.clone()).small().disabled(busy || root.inbox.notice_busy.is_some());
            let button = match x.style.as_str() {
                "Alert" => button.danger(),
                _ if roblox::notice_joins(x) => button.icon("userGo"),
                _ => button,
            };
            button.on_click(cx.listener(move |r, _, _, cx| notice_press(r, nid.clone(), sender, actions.clone(), cx))).into_any_element()
        })
        .collect();
    let tappable = !tap.is_empty() && !n.id.is_empty();
    let group: SharedString = format!("in-n-{i}").into();
    let x = dismiss.filter(|_| !n.id.is_empty()).map(|actions| {
        let nid = nid.clone();
        div().opacity(0.).group_hover(group.clone(), |s| s.opacity(1.)).child(IconButton::new(("in-n-x", i), "x").size(H_S).tip(root.tr("in.dismiss")).on_click(cx.listener(move |r, _, _, cx| {
            cx.stop_propagation();
            notice_press(r, nid.clone(), sender, actions.clone(), cx)
        })))
    });
    hot(("in-notice", i))
        .group(group.clone())
        .mx(px(6.))
        .pl(px(12.))
        .pr(px(10.))
        .py(px(10.))
        .flex()
        .items_center()
        .gap(px(12.))
        .rounded(px(R_M))
        .tones(ca(WHITE, 0.), ca(WHITE, if tappable { 0.06 } else { 0. }))
        .when(tappable, |d| d.cursor_pointer().on_click(cx.listener(move |r, _, _, cx| notice_press(r, nid.clone(), sender, tap.clone(), cx))))
        .child(div().size(px(7.)).flex_none().rounded_full().when(n.fresh, |d| d.bg(c(FACE))))
        .child(mark)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .when(!n.title.is_empty(), |d| d.child(div().text_size(px(T_M)).font_weight(if n.fresh { FontWeight::BOLD } else { FontWeight::SEMIBOLD }).text_color(ink).child(n.title.clone())))
                .child(div().text_size(px(if n.title.is_empty() { T_M } else { T_S })).text_color(if n.title.is_empty() { ink } else { c(MUTED) }).when(n.fresh && n.title.is_empty(), |d| d.font_weight(FontWeight::SEMIBOLD)).child(words))
                .when(!n.body.is_empty(), |d| d.child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(n.body.clone()))),
        )
        .when(!buttons.is_empty(), |d| d.child(div().flex_none().flex().items_center().gap(px(8.)).children(buttons)))
        .when(times > 1, |d| d.child(times_pill(times)))
        .child(
            div()
                .flex_none()
                .w(px(96.))
                .text_right()
                .text_size(px(T_S))
                .text_color(c(MUTED))
                .child(crate::time::iso_secs(&n.when).map(|t| crate::time::ago_far(crate::time::now_secs() - t, &root.i18n)).unwrap_or_else(|| day(&n.when))),
        )
        .child(div().w(px(28.)).flex_none().children(x))
}

/// A notification's button pressed (or its words, for what they do): Roblox's steps run in order, then what they came
/// to applied as roblox.com does (gone, a page opened, its new content or state shown).
fn notice_press(r: &mut Root, id: String, sender: i64, actions: Vec<roblox::NoticeAction>, cx: &mut Context<Root>) {
    let Some((account, _, cookie)) = crate::pages::friends::signed(r).filter(|s| !s.2.is_empty()) else { return };
    if actions.is_empty() || r.inbox.notice_busy.is_some() {
        return;
    }
    r.inbox.notice_busy = Some(id.clone());
    cx.notify();
    let ask = id.clone();
    let rx = roblox::run(move || Ok::<_, String>(roblox::notice_act(&cookie, &ask, sender, &actions)));
    reply(rx, cx, move |r, steps: Result<Vec<roblox::NoticeStep>, String>, cx| {
        r.inbox.notice_busy = None;
        let steps = steps.unwrap_or_default();
        for step in steps {
            match step {
                roblox::NoticeStep::Dismiss => {
                    if let Some(Ok(l)) = r.inbox.notices.as_mut() {
                        l.retain(|n| n.id != id);
                    }
                }
                roblox::NoticeStep::Open(url) => open_link(r, &account, &url, cx),
                roblox::NoticeStep::Join(place) => {
                    r.launch(Cmd::Launch { ids: vec![account.clone()], app_only: false, force: false, place_input: place.to_string(), job_id: String::new() }, false, cx);
                }
                roblox::NoticeStep::Content(c) => {
                    if let Some(n) = r.inbox.notices.as_mut().and_then(|l| l.as_mut().ok()).and_then(|l| l.iter_mut().find(|n| n.id == id)) {
                        n.state = c.get("currentState").and_then(|s| s.as_str()).filter(|s| !s.is_empty()).unwrap_or(&n.state).to_string();
                        n.content = c;
                        n.fresh = false;
                        roblox::notice_state(n);
                    }
                }
                roblox::NoticeStep::Failed(why) => r.say(r.i18n.tv("rs.failed", &[("why", crate::net::why_words(&r.i18n, &why).as_str())]), "bad"),
                roblox::NoticeStep::State(s) => {
                    if let Some(n) = r.inbox.notices.as_mut().and_then(|l| l.as_mut().ok()).and_then(|l| l.iter_mut().find(|n| n.id == id)) {
                        n.state = s;
                        n.fresh = false;
                        roblox::notice_state(n);
                    }
                }
            }
        }
        cx.notify();
    });
}

/// A roblox.com page a notification points at: a person's profile and the Inbox's messages in the app, the rest in
/// the account's website window.
fn open_link(r: &mut Root, account: &str, url: &str, cx: &mut Context<Root>) {
    let tail = url.trim_start_matches("https://www.roblox.com");
    if let Some(user) = tail.strip_prefix("/users/").and_then(|t| t.strip_suffix("/profile")).and_then(|u| u.parse::<i64>().ok()) {
        crate::pages::profile::open_person(r, user, cx);
    } else if tail.starts_with("/my/messages") {
        r.inbox.tab = 1;
    } else {
        r.ask_typed::<()>(Cmd::OpenWebsite { page: url.to_string(), place_id: 0, id: account.to_string() }, cx, |_, _| {});
    }
}

/// How many times the same line came, as ×5: the × drawn as an icon at the number's size (the font's own × came out
/// a dot smaller than the figure beside it).
fn times_pill(times: usize) -> Div {
    div()
        .flex_none()
        .h(px(20.))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(2.))
        .rounded_full()
        .bg(ca(WHITE, 0.07))
        .text_size(px(T_S))
        .font_weight(FontWeight::SEMIBOLD)
        .font_features(tnum())
        .text_color(c(TEXT_2))
        .child(icon("x", 11., c(TEXT_2)))
        .child(times.to_string())
}

/// The Robux tab's head: the balance, and the last 30 days as roblox.com's Transactions › Summary has them (in, out,
/// pending, then each kind that isn't zero); a month with none said in words, with the last spend. Then the list's
/// filter.
fn robux_summary(root: &Root, list: &[Deal], cx: &mut Context<Root>) -> AnyElement {
    let totals = match &root.inbox.totals {
        Some(Ok(t)) => Some(t),
        _ => None,
    };
    let get = |k: &str| totals.and_then(|t| t.iter().find(|(n, _)| n == k).map(|x| x.1));
    const PARTS: [(&str, &str); 10] = [
        ("salesTotal", "rbx.sales"),
        ("purchasesTotal", "rbx.purchases"),
        ("currencyPurchasesTotal", "rbx.bought"),
        ("premiumStipendsTotal", "rbx.stipend"),
        ("tradeSystemEarningsTotal", "rbx.tradeIn"),
        ("tradeSystemCostsTotal", "rbx.tradeOut"),
        ("groupPayoutsTotal", "rbx.payouts"),
        ("affiliateSalesTotal", "rbx.commission"),
        ("premiumPayoutsTotal", "rbx.premiumPay"),
        ("developerExchangeTotal", "rbx.devex"),
    ];
    let (came, went, pending) = (get("incomingRobuxTotal"), get("outgoingRobuxTotal"), get("pendingRobuxTotal"));
    let quiet = totals.is_some() && came.unwrap_or(0) == 0 && went.unwrap_or(0) == 0 && pending.unwrap_or(0) == 0;
    let note = quiet.then(|| {
        let last = list.iter().find(|d| d.amount < 0 && !d.pending).and_then(|d| local_ymd(&d.when)).map(|(y, m, d)| crate::lang::cur().date_long(d, m, y));
        match last {
            Some(t) => format!("{} {}", root.tr("rbx.quiet"), root.i18n.tv("rbx.lastSpend", &[("d", &t)])),
            None => root.tr("rbx.quiet"),
        }
    });
    // The month as one bar, its three sums the pieces and under it what each is; a month with none, the bare track.
    let flows = [("rbx.in", came, OK), ("rbx.out", went, BAD), ("rbx.pending", pending, WARN)];
    // (Roblox gives what was spent as a minus: its piece is as long as its size.)
    let size = |n: Option<i64>| n.unwrap_or(0).saturating_abs();
    let whole = flows.iter().map(|f| size(f.1)).sum::<i64>();
    let track = div().w_full().h(px(12.)).flex().gap(px(4.)).map(|d| {
        if whole == 0 {
            return d.child(div().size_full().rounded_full().bg(ca(TEXT, 0.10)));
        }
        d.children(flows.iter().filter(|f| size(f.1) > 0).map(|f| {
            div().h_full().min_w(px(12.)).flex_shrink(1.).flex_basis(relative(size(f.1) as f32 / whole as f32)).rounded_full().bg(c(f.2))
        }))
    });
    let legend = div().flex().flex_wrap().gap_x(px(28.)).gap_y(px(10.)).children(flows.iter().map(|(w, n, tone)| {
        div()
            .flex()
            .gap(px(8.))
            .child(div().mt(px(3.)).w(px(4.)).h(px(34.)).flex_none().rounded_full().bg(c(*tone)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr(w)))
                    .child(div().text_size(px(T_GROUP)).font_weight(FontWeight::BOLD).font_features(tnum()).text_color(c(TEXT)).child(n.map(thousands).unwrap_or_else(|| "–".into()))),
            )
    }));
    let balance = div()
        .flex_none()
        .min_w(px(190.))
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("rbx.balance")))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(icon("robux", 22., c(TEXT)))
                .child(div().text_size(px(T_TITLE)).line_height(px(38.)).font_weight(FontWeight::BOLD).font_features(tnum()).text_color(c(TEXT)).child(root.games.corner.robux.map(thousands).unwrap_or_else(|| "–".into()))),
        );
    let parts: Vec<Div> = PARTS
        .iter()
        .filter_map(|(k, w)| get(k).filter(|n| *n != 0).map(|n| (w, n)))
        .map(|(w, n)| {
            div()
                .px(px(10.))
                .py(px(6.))
                .rounded(px(R_S))
                .bg(c(RAISED_2))
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(T_S))
                .child(div().text_color(c(MUTED)).child(root.tr(w)))
                .child(div().font_features(tnum()).text_color(c(TEXT)).child(thousands(n)))
        })
        .collect();
    let f = root.inbox.deal_filter;
    let filters = div().relative().flex().flex_wrap().items_center().gap(px(4.)).child(flow_from("in-rbx-filters")).children(["rbx.all", "rbx.spent", "rbx.earned", "rbx.pending"].into_iter().enumerate().map(|(k, w)| {
        let on = f as usize == k;
        chip(("in-rbx-f", k), on).h(px(TOOL_H)).px(px(12.)).cursor_pointer().child(root.tr(w)).on_click(cx.listener(move |r, _, _, cx| {
            r.inbox.deal_filter = k as u8;
            cx.notify();
        }))
    })).child(flow_to());
    div()
        .px(px(18.))
        .pt(px(16.))
        .pb(px(6.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div().flex().flex_wrap().items_start().gap_x(px(36.)).gap_y(px(16.)).pb(px(6.)).child(balance).child(
                div()
                    .flex_1()
                    .min_w(px(360.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(root.tr("rbx.month")))
                            .when_some(note, |d, t| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(t))),
                    )
                    .child(track)
                    .child(legend),
            ),
        )
        .when(!parts.is_empty(), |d| d.child(div().flex().flex_wrap().gap(px(6.)).children(parts)))
        .child(div().pt(px(4.)).child(filters))
        .into_any_element()
}

/// What a deal was, as a mark: a server, an avatar item, something bought in a game, Robux bought, Premium's Robux.
fn deal_mark(d: &Deal) -> &'static str {
    match (d.kind.as_str(), d.sort.as_str()) {
        (_, "PrivateServer") => "server",
        (_, "Asset" | "Bundle") => "tag",
        (_, "DeveloperProduct" | "GamePass") => "gamepad",
        ("PremiumStipend", _) => "robloxPlus",
        ("CurrencyPurchase", _) => "plus",
        _ => "robux",
    }
}

fn deal(root: &Root, i: usize, d: &Deal, times: usize) -> impl IntoElement {
    let sum = d.amount * times as i64;
    let tone = if d.pending { MUTED } else if sum > 0 { OK } else if sum < 0 { BAD } else { TEXT };
    div()
        .h(px(52.))
        .px(px(18.))
        .border_t_1()
        .border_color(c(LINE))
        .flex()
        .items_center()
        .gap(px(14.))
        .child(div().size(px(30.)).flex_none().rounded(px(R_S)).bg(c(RAISED_2)).flex().items_center().justify_center().child(icon(deal_mark(d), 15., c(TEXT_2))))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_baseline()
                .gap(px(10.))
                .child(div().flex_shrink_0().max_w(relative(0.7)).truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(d.what.clone()))
                .child(div().min_w_0().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(d.who.clone())),
        )
        .when(times > 1, |x| x.child(times_pill(times)))
        .when(d.pending, |x| x.child(badge(root.tr("in.pending"), Tone::Muted)))
        .child(div().flex_none().w(px(110.)).text_size(px(T_S)).text_color(c(MUTED)).child(short_day(&d.when)))
        .child(
            div()
                .flex_none()
                .w(px(100.))
                .flex()
                .items_center()
                .justify_end()
                .gap(px(6.))
                .text_size(px(T_M))
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(tnum())
                .text_color(c(tone))
                .child(icon("robux", 14., c(tone)))
                .child(with_sign(sum)),
        )
}
