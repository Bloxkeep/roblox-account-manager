// Friends, as the Roblox app has them, inside Games (its header's Games | Friends switch): the friends of the account
// whose tab is shown (pages/tabs.rs), with
// where each is now (in a game, online, offline), what changed among them since this PC first read them (roblox.rs), Join for a friend whose server Roblox shows to that account, the
// requests waiting for it (accept, decline) and Add friend (Roblox's people search, then a request). The lists are asked
// from here (roblox.rs) with that account's own sign-in, lent by the app (robloxSignIn { id }): Roblox gives them only to
// a signed-in request. What changes something goes through the app: friendAct (a request, its answer; the app shows
// Roblox's check when it holds one), joinServer (the usual launch), openProfile.
use bk_base::cmd::Cmd;
use crate::threads::Hold;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use gpui_kit::{prelude::*, *};
use crate::shell::AccountDto;
use crate::ask::reply;

use crate::{
    images,
    kit::*,
    roblox::{self, Friend},
    shell::Root,
    theme::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Playing,
    Online,
    Offline,
}

/// Where a move asked of the app stands, by the Roblox user it is about.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Busy,
    Sent,
    Refused,
}

#[derive(Default)]
pub struct Data {
    /// The account looked through, by its id in the app (None: the app's pick, the main account).
    pub account: Option<String>,
    /// What the app lent for it: that account's id, its Roblox id and its sign-in (None: not answered yet; Some(None):
    /// no account is signed in).
    sign: Option<Option<(String, i64, String)>>,
    asked_sign: bool,
    /// The last asking for the sign-in: which one (an older one's answer is dropped), when, and how many accounts the
    /// app had then. "No account" is asked again after a while, or at once when the accounts change.
    sign_seq: u64,
    sign_at: Option<Instant>,
    sign_count: usize,
    pub list: Option<Result<Vec<Friend>, String>>,
    /// The requests waiting for that account (left empty when Roblox doesn't give them: the friends still show).
    pub requests: Vec<Friend>,
    /// Every request shown, not the first line of them.
    pub requests_all: bool,
    /// What changed among the friends, as this PC has kept it (roblox.rs), newest first.
    pub shifts: Vec<roblox::Shift>,
    loading: bool,
    at: Option<Instant>,
    /// Roblox's live feed for the account looked through (friends_live): whose it is and the feed, which one (an
    /// older one's events are dropped), and whether it is open now.
    live: Option<(String, crate::friends_live::Feed)>,
    live_seq: u64,
    live_open: bool,
    /// Pushes that came while the whole list was being read: put on top of its answer (they are newer).
    held: Vec<crate::friends_live::Place>,
    /// Roblox pushed that the friends or requests changed while the list was being read: read again after it.
    stale: bool,
    /// When a page showing the friends last wanted them: a look after a while away reads the list again while no
    /// feed is open (nothing pushes the changes then).
    looked: Option<Instant>,
    /// The other accounts' live feeds (a game's Servers tab shows the friends of up to three accounts), by account,
    /// the ones whose sign-in is being asked (or gave none), and which round they are of (a sign-in let go drops them
    /// all).
    side: HashMap<String, crate::friends_live::Feed>,
    side_asking: Vec<String>,
    side_seq: u64,
    /// The other accounts whose feed is open now, and the accounts the app's core was last told have one open (a
    /// rejoin following a friend of theirs waits for Roblox's push then, not the clock: report_feeds). The second
    /// outlives a sign-in let go, so the core hears that those feeds closed.
    side_open: Vec<String>,
    reported: Vec<String>,
    pub filter: Filter,
    pub menu: bool,
    /// Add friend: open, and the name asked with Roblox's answer (None while it runs).
    pub adding: bool,
    pub found: Option<(String, Option<Result<Vec<Friend>, String>>)>,
    /// People Roblox suggests to the account looked through (its Roblox id, and the list: None while asked).
    pub suggest: Option<(i64, Option<Result<Vec<Friend>, String>>)>,
    pub acts: HashMap<i64, Act>,
    /// The account's Trusted Connections and who asks it to be one (Roblox user ids), for that account (None while
    /// asked), and the friends a Trusted Connection move is on its way for.
    pub trusted: Option<(i64, Option<(std::collections::HashSet<i64>, std::collections::HashSet<i64>)>)>,
    pub trust_busy: std::collections::HashSet<i64>,
    /// The friend whose card's menu is open, and the one whose Unfriend waits for its second click.
    pub card_menu: Option<i64>,
    /// The card whose menu was open last: still built, so it can close as it opened (kit::pop).
    pub card_menu_was: Option<i64>,
    pub sure: Option<i64>,
    /// A right click on a face in Games' row of faces: whose menu and where the mouse was, and whether it is open
    /// (false: on its way out, still built so it closes as it opened).
    pub face_menu: Option<(i64, Point<Pixels>)>,
    pub face_menu_open: bool,
    /// Only the friends with this label (with the status filter).
    pub label_filter: Option<u32>,
    /// The labels' box (under the Labels button): open, the colour a new label gets, and the friend a new one is for
    /// (opened from that friend's menu).
    pub tags_open: bool,
    pub tag_colour: usize,
    pub tag_for: Option<i64>,
    /// A friend's menu shows the labels to tick.
    pub menu_tags: bool,
}

/// A label of the user's own for friends: a name and a colour (LABEL_COLOURS). Kept on this PC (prefs.rs), the same for
/// every account: a friend is the same person whichever account looks.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Label {
    pub id: u32,
    pub name: String,
    pub colour: u32,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Labels {
    pub list: Vec<Label>,
    /// The labels each friend has, by their Roblox id.
    #[serde(default)]
    pub of: HashMap<i64, Vec<u32>>,
}

pub const LABEL_COLOURS: [u32; 8] = [0xff6257, 0xffab3d, 0xf6c63a, 0x3ddc84, 0x2ec4b6, 0x5aa2ff, 0xa78bfa, 0xf472b6];

static LABELS: LazyLock<Mutex<Labels>> = LazyLock::new(|| Mutex::new(crate::prefs::get("friendLabels").and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()));

pub fn labels() -> Labels {
    LABELS.hold().clone()
}

/// A friend's labels, in the list's order.
pub fn labels_of(user: i64) -> Vec<Label> {
    let l = LABELS.hold();
    let Some(ids) = l.of.get(&user) else { return Vec::new() };
    l.list.iter().filter(|x| ids.contains(&x.id)).cloned().collect()
}

fn change_labels(f: impl FnOnce(&mut Labels)) {
    let mut l = LABELS.hold();
    f(&mut l);
    // (A friend left with none is forgotten.)
    l.of.retain(|_, v| !v.is_empty());
    crate::prefs::set("friendLabels", serde_json::to_value(&*l).unwrap_or_default());
}

fn toggle_label(user: i64, id: u32) {
    change_labels(|l| {
        let v = l.of.entry(user).or_default();
        if let Some(i) = v.iter().position(|x| *x == id) {
            v.remove(i);
        } else {
            v.push(id);
        }
    });
}

/// A new label from the box: its name (one already there isn't made twice), the colour picked, and given to the friend
/// it was opened for.
pub fn add_label(r: &mut Root, cx: &mut Context<Root>) {
    let name: String = r.label_box.read(cx).value().trim().chars().take(24).collect();
    if name.is_empty() {
        return;
    }
    let colour = LABEL_COLOURS[r.friends.tag_colour % LABEL_COLOURS.len()];
    let user = r.friends.tag_for;
    let mut made = false;
    change_labels(|l| {
        let id = match l.list.iter().find(|x| x.name.eq_ignore_ascii_case(&name)) {
            Some(x) => x.id,
            None => {
                let id = l.list.iter().map(|x| x.id).max().unwrap_or(0) + 1;
                l.list.push(Label { id, name: name.clone(), colour });
                made = true;
                id
            }
        };
        if let Some(u) = user {
            let v = l.of.entry(u).or_default();
            if !v.contains(&id) {
                v.push(id);
            }
        }
    });
    // The next one gets the next colour, so labels made one after another differ.
    if made {
        r.friends.tag_colour = (r.friends.tag_colour + 1) % LABEL_COLOURS.len();
    }
    r.friends.tag_for = None;
    empty_field(&r.label_box, cx);
    cx.notify();
}

/// The server the account looked through is in (to invite a friend to), when it is in one.
fn my_server(root: &Root) -> Option<(i64, String)> {
    looking_ref(root).1.and_then(|a| crate::pages::accounts::menu::server_of(a))
}

/// A friend invited to the server the account is in: its link copied and put in their chat's box (Inbox), to send with
/// Enter, so it goes as the user's own words and Roblox's filter shows on it.
fn invite(r: &mut Root, user: i64, window: &mut Window, cx: &mut Context<Root>) {
    let Some((place, job)) = my_server(r) else { return };
    let link = format!("https://www.roblox.com/games/start?placeId={place}&gameInstanceId={job}");
    cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
    r.chat_box.update(cx, |s, cx| s.set_value(link, window, cx));
    r.toast = None;
    crate::pages::inbox::chat_with(r, user, cx);
    if r.toast.is_none() {
        r.toast = Some((r.tr("fr.inviteReady"), "ok".into()));
    }
}

/// A friend's menu's labels part: "Labels ›" and, open, each label to tick for them and "New label…" (the labels' box,
/// for them).
fn tag_rows(root: &Root, user: i64, from_face: bool, close: fn(&mut Root), cx: &mut Context<Root>) -> Vec<AnyElement> {
    let base = |id: ElementId| hot(id).h(px(H_M)).px(px(10.)).rounded(px(R_S)).flex().items_center().gap(px(8.)).text_size(px(T_M)).text_color(c(TEXT_2)).cursor_pointer();
    let k = from_face as usize;
    let open = root.friends.menu_tags;
    let mut out = vec![
        base(("fr-m-tags", k).into())
            .child(icon("tag", 14., c(MUTED)))
            .child(div().flex_1().child(root.tr("tag.labels")))
            .child(icon(if open { "chevronUp" } else { "chevronDown" }, 12., c(MUTED)))
            .on_click(cx.listener(|r, _, _, cx| {
                r.friends.menu_tags = !r.friends.menu_tags;
                cx.notify();
            }))
            .into_any_element(),
    ];
    if !open {
        return out;
    }
    let mine: Vec<u32> = labels_of(user).iter().map(|l| l.id).collect();
    for (i, l) in labels().list.into_iter().enumerate() {
        let on = mine.contains(&l.id);
        let id = l.id;
        out.push(
            base(("fr-m-tag", i * 2 + k).into())
                .pl(px(18.))
                .child(div().size(px(9.)).flex_none().rounded_full().bg(c(l.colour)))
                .child(div().flex_1().min_w_0().truncate().child(l.name))
                .when(on, |d| d.child(icon("check", 14., c(FACE))))
                .on_click(cx.listener(move |_, _, _, cx| {
                    toggle_label(user, id);
                    cx.notify();
                }))
                .into_any_element(),
        );
    }
    out.push(
        base(("fr-m-newtag", k).into())
            .pl(px(18.))
            .text_color(glass_quiet())
            .child(icon("plus", 13., c(MUTED)))
            .child(root.tr("tag.new"))
            .on_click(cx.listener(move |r, _, window, cx| {
                close(r);
                // The labels' box is on Friends, under its Labels button: opened from a friend's face on the Roblox
                // home (the same menu), nothing showed. That page comes first, then its box, open for this friend.
                r.games.open = None;
                r.games.view = crate::pages::games::View::Friends;
                r.friends.tags_open = true;
                r.friends.tag_for = Some(user);
                let h = r.label_box.read(cx).focus_handle(cx);
                window.focus(&h, cx);
                cx.notify();
            }))
            .into_any_element(),
    );
    out
}

/// The labels' box, under the Labels button: each label (its colour turns on a click, the bin deletes it from every
/// friend) and a new one's name, colour and Add.
fn tags_box(root: &Root, cx: &mut Context<Root>) -> impl IntoElement {
    let lb = labels();
    let count = |id: u32| lb.of.values().filter(|v| v.contains(&id)).count();
    let for_name = root.friends.tag_for.and_then(|u| match &root.friends.list {
        Some(Ok(l)) => l.iter().find(|f| f.id == u).map(|f| f.display.clone()),
        _ => None,
    });
    let picked = root.friends.tag_colour % LABEL_COLOURS.len();
    let typed = !root.label_box.read(cx).value().trim().is_empty();
    div()
        .id("fr-tags-box")
        .occlude()
        .w(px(300.))
        .p(px(14.))
        .rounded(px(R_L))
        .relative()
        .child(menu_glass(R_L))
        .flex()
        .flex_col()
        .gap(px(10.))
        .on_mouse_down_out(cx.listener(|r, _, _, cx| {
            r.friends.tags_open = false;
            r.friends.tag_for = None;
            cx.notify();
        }))
        .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(root.tr("tag.yours")))
        .map(|d| {
            if lb.list.is_empty() {
                return d.child(div().text_size(px(T_S)).line_height(px(18.)).text_color(c(MUTED)).child(root.tr("tag.none")));
            }
            d.child(div().flex().flex_col().gap(px(2.)).children(lb.list.iter().enumerate().map(|(i, l)| {
                let id = l.id;
                div()
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .id(("fr-tag-col", i))
                            .size(px(16.))
                            .flex_none()
                            .rounded_full()
                            .bg(c(l.colour))
                            .cursor_pointer()
                            .hover(|d| d.opacity(0.8))
                            .tooltip({
                                let t: SharedString = root.tr("tag.recolour").into();
                                move |_, cx| cx.new(|_| Tip(t.clone())).into()
                            })
                            .on_click(cx.listener(move |_, _, _, cx| {
                                change_labels(|lb| {
                                    if let Some(x) = lb.list.iter_mut().find(|x| x.id == id) {
                                        let at = LABEL_COLOURS.iter().position(|c| *c == x.colour).unwrap_or(0);
                                        x.colour = LABEL_COLOURS[(at + 1) % LABEL_COLOURS.len()];
                                    }
                                });
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1().min_w_0().truncate().text_size(px(T_M)).child(l.name.clone()))
                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(count(id).to_string()))
                    .child(IconButton::new(("fr-tag-del", i), "trash").size(H_S).tip(root.tr("tag.delete")).on_click(cx.listener(move |r, _, _, cx| {
                        change_labels(|lb| {
                            lb.list.retain(|x| x.id != id);
                            for v in lb.of.values_mut() {
                                v.retain(|x| *x != id);
                            }
                        });
                        if r.friends.label_filter == Some(id) {
                            r.friends.label_filter = None;
                        }
                        cx.notify();
                    })))
            })))
        })
        .child(div().h(px(1.)).bg(c(LINE)))
        .when_some(for_name, |d, n| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.i18n.tv("tag.forWho", &[("name", &n)]))))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().child(field(&root.label_box, Some("tag"))))
                .child(Button::new("fr-tag-add", root.tr("tag.add")).primary().disabled(!typed).on_click(cx.listener(|r, _, _, cx| add_label(r, cx)))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .children(LABEL_COLOURS.iter().enumerate().map(|(i, col)| {
                    div()
                        .id(("fr-tag-pick", i))
                        .size(px(26.))
                        .flex_none()
                        .p(px(3.))
                        .rounded_full()
                        .border_2()
                        .border_color(if i == picked { c(FACE) } else { gpui_kit::transparent_black() })
                        .cursor_pointer()
                        .child(div().size_full().rounded_full().bg(c(*col)))
                        .on_click(cx.listener(move |r, _, _, cx| {
                            r.friends.tag_colour = i;
                            cx.notify();
                        }))
                })),
        )
}

/// A page showing the friends that wasn't asking for them this long is looked at anew when it asks again (pages ask
/// each second while they are seen).
const LOOK_GAP: Duration = Duration::from_secs(3);
/// "No account is signed in" is asked again at most this often (at once when the app's accounts change).
const NOBODY_AGAIN: Duration = Duration::from_secs(5);
const CARD_W: f32 = 300.;
/// A friend's card's height (its words are one line each: the card never grows).
const FRIEND_H: f32 = 70.;

/// The accounts whose friends can be asked: signed in, on roblox.com (a shot's copy of them).
#[cfg(feature = "shot")]
pub fn able(root: &Root) -> Vec<AccountDto> {
    able_ref(root).into_iter().cloned().collect()
}

/// `able`, borrowed from the app's state (what a page drawn every frame asks for: no copy of every account).
pub fn able_ref(root: &Root) -> Vec<&AccountDto> {
    root.accounts()
        .iter()
        .filter(|a| a.cookie_valid != Some(false) && a.realm.as_str().is_empty() && a.user_id as i64 > 0)
        .collect()
}

/// The account looked through, when the app has lent its sign-in: its id in the app, its Roblox id, the sign-in.
pub fn signed(r: &Root) -> Option<(String, i64, String)> {
    r.friends.sign.clone().flatten()
}

/// No account is signed in (the app answered so).
pub fn nobody(r: &Root) -> bool {
    matches!(r.friends.sign, Some(None))
}

/// What a Roblox tab shows before there is a signed-in account: the tab's own mark, what it needs it for, and Add account.
/// With accounts here that were all signed out, it asks for that instead: adding another was not what they lacked.
pub fn need_account(root: &Root, id: &'static str, key: &str, mark: &'static str, cx: &mut Context<Root>) -> AnyElement {
    let out: Vec<String> = root.accounts().iter().filter(|a| a.realm.is_empty() && !a.banned && a.cookie_valid == Some(false)).map(|a| a.id.clone()).collect();
    if !out.is_empty() && able_ref(root).is_empty() {
        let button = Button::new(id, root.tr("card.relogin")).icon("logIn").primary().on_click(cx.listener(move |r, _, window, cx| match out.as_slice() {
            [one] => crate::pages::quick::open_for(r, one, window, cx),
            // (Several: the list of them, each with its own Sign in.)
            _ => {
                r.acc_filter = crate::pages::accounts::Filter::Invalid;
                r.go(crate::pages::Page::Accounts);
                cx.notify();
            }
        }));
        return blank(mark, root.tr("acc.allOut"), Some(button)).into_any_element();
    }
    blank(mark, root.tr(key), Some(Button::new(id, root.tr("acc.add")).icon("plus").primary().on_click(cx.listener(|r, _, _, cx| r.add_account(cx))))).into_any_element()
}

/// A page (or a part of one) with nothing to show, in its middle: its mark in a ring, why, and what to do about it.
pub fn blank(mark: &'static str, words: String, button: Option<Button>) -> Div {
    div().flex_1().w_full().flex().items_center().justify_center().pb(px(40.)).child(note_ground(
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(16.))
            .child(div().size(px(56.)).flex_none().rounded_full().border_1().border_color(c(LINE)).flex().items_center().justify_center().child(icon(mark, 24., c(MUTED))))
            .child(div().max_w(px(420.)).text_center().text_size(px(T_M)).line_height(px(21.)).text_color(c(TEXT_2)).child(words))
            .children(button),
    ))
}

/// The accounts that can be looked through, and the one that is: the one the app answered for, else the one picked.
pub fn looking(root: &Root) -> (Vec<AccountDto>, Option<AccountDto>) {
    let (able, viewer) = looking_ref(root);
    (able.into_iter().cloned().collect(), viewer.cloned())
}

/// `looking`, borrowed from the app's state.
pub fn looking_ref(root: &Root) -> (Vec<&AccountDto>, Option<&AccountDto>) {
    let able = crate::pages::tabs::available(root);
    let at = root.friends.sign.as_ref().and_then(|s| s.as_ref()).map(|s| s.0.as_str()).or(root.friends.account.as_deref());
    let viewer = at.and_then(|id| able.iter().find(|a| a.id.as_str() == id)).copied();
    (able, viewer)
}

/// The sign-in first, then the friends; again when the answer is old.
pub fn want(r: &mut Root, link: &crate::link::Link, cx: &mut Context<Root>) {
    want_sign(r, link, cx);
    want_list(r, cx);
    want_trusted(r, cx);
}

/// The account's Trusted Connections, asked once for it.
fn want_trusted(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = signed(r).filter(|s| !s.2.is_empty()) else { return };
    if r.friends.trusted.as_ref().is_some_and(|t| t.0 == user) {
        return;
    }
    r.friends.trusted = Some((user, None));
    let rx = crate::roblox::run(move || crate::roblox::trusted(&cookie, user));
    reply(rx, cx, move |r, got, cx| {
        let Some(t) = r.friends.trusted.as_mut().filter(|t| t.0 == user) else { return };
        match got {
            Ok((on, asks)) => {
                t.1 = Some((on.into_iter().collect(), asks.into_iter().collect()));
                cx.notify();
            }
            // (Not known: a friend's menu offers none of its moves, rather than "Add" for one that is on already.)
            Err(_) => crate::pages::games::ask_later(format!("trusted:{user}"), cx, move |r, _| {
                r.friends.trusted.take_if(|t| t.0 == user && t.1.is_none());
            }),
        }
    });
}

/// A Trusted Connection move with a friend (Roblox's own names, roblox::trusted_act); what came of it said, and the
/// lists changed to match.
fn trust_act(r: &mut Root, friend: i64, what: &'static str, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = signed(r).filter(|s| !s.2.is_empty()) else { return };
    r.friends.card_menu = None;
    if !r.friends.trust_busy.insert(friend) {
        return;
    }
    cx.notify();
    let rx = crate::roblox::run(move || crate::roblox::trusted_act(&cookie, friend, what));
    reply(rx, cx, move |r, got, cx| {
        r.friends.trust_busy.remove(&friend);
        let ok = got.is_ok();
        if ok && let Some((_, Some((on, asks)))) = r.friends.trusted.as_mut().filter(|t| t.0 == user) {
            asks.remove(&friend);
            match what {
                "accept-trusted-friend-request" => {
                    on.insert(friend);
                }
                "remove-trusted-friend" => {
                    on.remove(&friend);
                }
                _ => {}
            }
        }
        r.toast = Some(match got {
            Ok(()) => (
                r.tr(match what {
                    "send-trusted-friend-request" => "fr.trustedSent",
                    "accept-trusted-friend-request" => "fr.trustedOn",
                    "ignore-trusted-friend-request" => "fr.trustedIgnored",
                    _ => "fr.trustedOff",
                }),
                "ok".into(),
            ),
            Err(why) => (r.i18n.tv("rs.failed", &[("why", crate::net::why_words(&r.i18n, &why).as_str())]), "bad".into()),
        });
        cx.notify();
    });
}

/// The friends' list (the Friends tab, Inbox's group picker, Games' faces). Nothing is asked on a timer: Roblox's live
/// feed pushes where friends are and when the friends change (friends_live). The whole list is read when it was never
/// read, when Roblox pushes a change of friends, when the feed (re)opens (what passed while it was shut isn't pushed
/// again), and, while no feed is open, when a page showing the friends is looked at anew.
pub fn want_list(r: &mut Root, cx: &mut Context<Root>) {
    want_live(r, cx);
    let anew = r.friends.looked.is_none_or(|t| t.elapsed() > LOOK_GAP);
    r.friends.looked = Some(Instant::now());
    if !r.friends.loading && (r.friends.at.is_none() || r.friends.stale || (anew && !r.friends.live_open)) {
        r.friends.stale = false;
        load(r, cx);
    }
}

/// The live feed of the account looked through, opened once for it (Roblox's hub is roblox.com's: none for VNG's).
pub fn want_live(r: &mut Root, cx: &mut Context<Root>) {
    let Some(Some((id, _, cookie))) = r.friends.sign.clone() else { return };
    if r.friends.live.as_ref().is_some_and(|(a, _)| *a == id) || r.accounts().iter().any(|a| a.id.as_str() == id && !a.realm.as_str().is_empty()) {
        return;
    }
    r.friends.live_seq = r.friends.live_seq.wrapping_add(1);
    r.friends.live_open = false;
    // (One feed an account: one opened for the Servers tab gives way.)
    r.friends.side.remove(&id);
    let seq = r.friends.live_seq;
    let (feed, mut events) = crate::friends_live::start(cookie);
    r.friends.live = Some((id.clone(), feed));
    cx.spawn(async move |this, cx| {
        use futures::StreamExt;
        while let Some(ev) = events.next().await {
            let kept = this.update(cx, |r, cx| {
                if r.friends.live_seq != seq {
                    return false;
                }
                on_live(r, &id, ev, cx);
                true
            });
            if !matches!(kept, Ok(true)) {
                break;
            }
        }
    })
    .detach();
}

/// What the live feed said.
fn on_live(r: &mut Root, id: &str, ev: crate::friends_live::Event, cx: &mut Context<Root>) {
    use crate::friends_live::Event;
    match ev {
        Event::Open => {
            r.friends.live_open = true;
            crate::net::note_worked("Friends: Roblox's live feed is open.");
            crate::pages::servers::feed_opened(r);
            report_feeds(r);
            // What changed while it was shut: read once (not when the list is being read, or was just now).
            if r.friends.at.is_some_and(|t| t.elapsed() > Duration::from_secs(10)) {
                if r.friends.loading {
                    r.friends.stale = true;
                } else {
                    load(r, cx);
                }
            }
        }
        Event::Lost(why) => {
            r.friends.live_open = false;
            crate::net::note_failed("Friends: Roblox's live feed", "", &why);
            report_feeds(r);
        }
        Event::Friendship => {
            crate::net::note_worked("Friends: Roblox pushed a change of friends.");
            crate::pages::servers::friends_changed(r);
            if r.friends.loading {
                r.friends.stale = true;
            } else if r.friends.at.is_some() {
                load(r, cx);
            }
        }
        Event::Owned => {
            crate::net::note_worked("Inventory: Roblox pushed a change of the account's items.");
            crate::pages::owned::items_changed(r, cx);
        }
        Event::Other(kind) => crate::net::note_worked(&format!("Roblox's live feed also sends {kind}.")),
        Event::Moved(places) => {
            crate::net::note_worked("Friends: Roblox pushed where a friend is.");
            crate::pages::servers::friends_moved(r, &places);
            followed_moved(r, &places);
            crate::pages::profile::moved(r, &places, cx);
            if r.friends.loading {
                r.friends.held.extend(places);
            } else {
                moved(r, id, &places, cx);
            }
        }
    }
}

/// The live feeds of these accounts (besides the one looked through, whose feed is `live`): each account's sign-in is
/// asked of the app once, then its feed stays open while the app's sign-ins hold. What they push reaches the pages that
/// show those accounts' friends (a game's Servers tab); a VNG account has no feed (Roblox's hub is roblox.com's).
pub fn want_feeds(r: &mut Root, ids: &[String], cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let viewed = r.friends.live.as_ref().map(|(a, _)| a.clone());
    for id in ids {
        if viewed.as_deref() == Some(id.as_str()) || r.friends.side.contains_key(id) || r.friends.side_asking.contains(id) {
            continue;
        }
        if r.accounts().iter().any(|a| a.id.as_str() == id && !a.realm.as_str().is_empty()) {
            continue;
        }
        r.friends.side_asking.push(id.clone());
        let seq = r.friends.side_seq;
        let id = id.clone();
        let rx = link.typed::<bk_base::reply::RobloxSession>(Cmd::RobloxSignIn { id: Some(id.to_string()) });
        cx.spawn(async move |this, cx| {
            let cookie = rx.await.ok().and_then(Result::ok).filter(|v| v.id.is_some_and(|a| a.to_string() == id)).and_then(|v| v.cookie).filter(|c| !c.is_empty());
            let events = this.update(cx, |r, _| {
                // (No sign-in: it stays asked, not asked again each second, until the app's sign-ins change.)
                let cookie = cookie.filter(|_| r.friends.side_seq == seq)?;
                r.friends.side_asking.retain(|a| *a != id);
                let (feed, events) = crate::friends_live::start(cookie);
                r.friends.side.insert(id.clone(), feed);
                Some(events)
            });
            let Ok(Some(mut events)) = events else { return };
            use futures::StreamExt;
            while let Some(ev) = events.next().await {
                let kept = this.update(cx, |r, cx| {
                    if r.friends.side_seq != seq || !r.friends.side.contains_key(&id) {
                        return false;
                    }
                    on_side(r, &id, ev, cx);
                    true
                });
                if !matches!(kept, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }
}

/// What another account's live feed said (only where its friends are matters: a game's Servers tab, a rejoin
/// following one of them).
fn on_side(r: &mut Root, id: &str, ev: crate::friends_live::Event, _cx: &mut Context<Root>) {
    use crate::friends_live::Event;
    match ev {
        // (Opened again: what passed while it was shut is read once.)
        Event::Open => {
            if !r.friends.side_open.iter().any(|a| a == id) {
                r.friends.side_open.push(id.to_string());
            }
            crate::pages::servers::feed_opened(r);
            report_feeds(r);
        }
        Event::Friendship => crate::pages::servers::friends_changed(r),
        Event::Moved(places) => {
            crate::pages::servers::friends_moved(r, &places);
            followed_moved(r, &places);
        }
        Event::Lost(why) => {
            r.friends.side_open.retain(|a| a != id);
            crate::net::note_failed("Friends: another account's live feed", "", &why);
            report_feeds(r);
        }
        Event::Owned | Event::Other(_) => {}
    }
}

/// The app's state came: the accounts whose rejoin follows a player get their live feed (Roblox pushes where their
/// friends go), and the core hears which feeds are open (a sign-in let go closes them all).
pub fn follow_feeds(r: &mut Root, cx: &mut Context<Root>) {
    let ids: Vec<String> = followers(r).into_iter().map(|(id, _)| id).collect();
    if !ids.is_empty() && !r.locked() {
        want_feeds(r, &ids, cx);
    }
    report_feeds(r);
}

/// The accounts whose rejoin follows a player, and the player (the app's state: rejoin.follow).
fn followers(r: &Root) -> Vec<(String, i64)> {
    r.accounts()
        .iter()
        .filter_map(|a| {
            let follow = a.rejoin.as_ref().map_or(0, |j| j.follow);
            (follow > 0).then(|| (a.id.as_str().to_string(), follow))
        })
        .collect()
}

/// Tells the app's core which accounts' feeds opened or closed since it was last told (core: live_feed).
fn report_feeds(r: &mut Root) {
    let Some(link) = r.link.clone() else { return };
    let mut open: Vec<String> = r.friends.side_open.iter().filter(|id| r.friends.side.contains_key(*id)).cloned().collect();
    if r.friends.live_open && let Some((id, _)) = &r.friends.live {
        open.push(id.clone());
    }
    for id in open.iter().filter(|id| !r.friends.reported.contains(id)) {
        link.send(Cmd::LiveFeed { open: true, id: id.to_string() });
    }
    for id in r.friends.reported.iter().filter(|id| !open.contains(id)) {
        link.send(Cmd::LiveFeed { open: false, id: id.to_string() });
    }
    r.friends.reported = open;
}

/// Roblox pushed where friends are: a rejoin following one of them looks at once (core: friend_moved).
fn followed_moved(r: &mut Root, places: &[crate::friends_live::Place]) {
    let followed = followers(r);
    if followed.is_empty() {
        return;
    }
    let Some(link) = r.link.clone() else { return };
    let mut told: Vec<i64> = Vec::new();
    for p in places.iter().filter(|p| followed.iter().any(|(_, f)| *f == p.user)) {
        if !told.contains(&p.user) {
            told.push(p.user);
            link.send(Cmd::FriendMoved { user_id: p.user as i64 });
        }
    }
}

/// Friends Roblox pushed somewhere else: shown at once; the pictures of a game not shown yet and what this PC keeps of
/// them (since when in a game, last seen) follow.
fn moved(r: &mut Root, id: &str, places: &[crate::friends_live::Place], cx: &mut Context<Root>) {
    let Some(Ok(list)) = &r.friends.list else { return };
    let mut new = list.clone();
    let mut changed = false;
    for p in places {
        let Some(f) = new.iter_mut().find(|f| f.id == p.user) else { continue };
        if (f.kind, f.game.as_str(), f.place, f.universe, f.job.as_str()) == (p.kind, p.game.as_str(), p.place, p.universe, p.job.as_str()) {
            continue;
        }
        if f.universe != p.universe {
            f.game_icon.clear();
            f.game_cover.clear();
        }
        f.kind = p.kind;
        f.game = p.game.clone();
        f.place = p.place;
        f.universe = p.universe;
        f.job = p.job.clone();
        if p.kind != 2 {
            f.since = 0;
        }
        changed = true;
    }
    if !changed {
        return;
    }
    arrivals(r, id, &new, cx);
    r.friends.list = Some(Ok(new.clone()));
    r.page_changed(cx);
    let Some(Some((_, user, _))) = r.friends.sign.clone() else { return };
    let id = id.to_string();
    let rx = roblox::run(move || {
        let mut list = new;
        let mut games: Vec<i64> = list.iter().filter(|f| f.universe > 0 && f.game_icon.is_empty()).map(|f| f.universe).collect();
        games.sort_unstable();
        games.dedup();
        let (pics, wide) = if games.is_empty() { Default::default() } else { roblox::both(|| roblox::icons(&games), || roblox::covers(&games, "480x270")) };
        let shifts = roblox::friend_shifts(user, &mut list);
        (list, (pics, wide), shifts)
    });
    cx.spawn(async move |this, cx| {
        let Ok((dressed, (pics, wide), shifts)) = rx.await else { return };
        let _ = this.update(cx, |r, cx| {
            if !r.friends.sign.as_ref().and_then(|s| s.as_ref()).is_some_and(|s| s.0 == id) {
                return;
            }
            let Some(Ok(list)) = &mut r.friends.list else { return };
            for f in list.iter_mut() {
                let Some(d) = dressed.iter().find(|d| d.id == f.id) else { continue };
                // (Only while they are still where the push put them: a later push has the say.)
                if (d.kind, d.universe) != (f.kind, f.universe) {
                    continue;
                }
                if f.game_icon.is_empty() && let Some(u) = pics.get(&f.universe) {
                    f.game_icon = u.clone();
                }
                if f.game_cover.is_empty() && let Some(u) = wide.get(&f.universe) {
                    f.game_cover = u.clone();
                }
                f.since = d.since;
                f.seen = d.seen;
                f.usual = d.usual.clone();
            }
            r.friends.shifts = shifts;
            r.page_changed(cx);
        });
    })
    .detach();
}

/// A friend in a game now who wasn't (or was in another) at the last reading: the capsule opens for them.
fn arrivals(r: &mut Root, id: &str, new: &[Friend], cx: &mut Context<Root>) {
    let Some(Ok(old)) = &r.friends.list else { return };
    let went = new.iter().find(|f| f.kind == 2 && !f.game.is_empty() && old.iter().any(|o| o.id == f.id && (o.kind != 2 || o.place != f.place)));
    if let Some(f) = went.cloned() {
        let act = (f.place > 0 && !f.job.is_empty()).then(|| crate::pages::games::LiveAct::Join { acc: id.to_string(), place: f.place, job: f.job.clone(), user: f.id, name: f.name.clone() });
        let l = crate::pages::games::Live {
            key: format!("friend:{}:{}", f.id, f.place),
            pic: f.face.clone(),
            round: true,
            icon: "users",
            tone: OK,
            title: if f.display.is_empty() { f.name.clone() } else { f.display.clone() },
            sub: r.i18n.tv("live.inGame", &[("game", &f.game)]),
            act,
            busy: false,
            at: Instant::now(),
        };
        crate::pages::games::live_show(r, l, cx);
    }
}

/// The sign-in of the account looked through, asked of the app once (Friends and Avatar share it).
pub fn want_sign(r: &mut Root, link: &crate::link::Link, cx: &mut Context<Root>) {
    // A VNG-only vault still gets its account tab. A VNG account's sign-in is lent for its own tab only, and its calls
    // go to VNG's hosts (roblox.rs, routed).
    if r.friends.account.is_none() && able_ref(r).is_empty()
        && let Some(id) = crate::pages::tabs::available(r).first().map(|a| a.id.as_str().to_string())
        && !crate::pages::tabs::picking(r)
    {
        crate::pages::tabs::bind_default(r, &id);
    }
    // (Several accounts and none picked for this tab: the choice is shown, tabs::picker; nobody's sign-in is asked.)
    if crate::pages::tabs::picking(r) {
        return;
    }
    #[cfg(feature = "shot")]
    if r.friends.sign.is_none() && (std::env::var("BLOXKEEP_SHOT_FRIENDS").is_ok() || std::env::var("BLOXKEEP_SHOT_AVATAR").is_ok() || std::env::var("BLOXKEEP_SHOT_PROFILE").is_ok() || std::env::var("BLOXKEEP_SHOT_INBOX").is_ok() || std::env::var("BLOXKEEP_SHOT_CART").is_ok() || std::env::var("BLOXKEEP_SHOT_CLUBS").is_ok()) {
        // A hidden shot: the mock's first account, with the friends from the file (roblox.rs) or the avatar of the
        // Roblox user BLOXKEEP_SHOT_AVATAR names (an avatar is public).
        let first = r.friends.account.clone().or(able_ref(r).first().map(|a| a.id.clone())).unwrap_or_default();
        let user = std::env::var("BLOXKEEP_SHOT_AVATAR").or(std::env::var("BLOXKEEP_SHOT_PROFILE")).or(std::env::var("BLOXKEEP_SHOT_CLUBS")).ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        r.friends.asked_sign = true;
        r.friends.sign = Some(Some((first, user, String::new())));
    }
    // "No account" isn't kept for good: one may have been added or signed in since. (The answer stays shown while it is
    // asked again.)
    if r.friends.asked_sign && matches!(r.friends.sign, Some(None)) {
        let count = r.accounts().len();
        if count != r.friends.sign_count || r.friends.sign_at.is_none_or(|t| t.elapsed() >= NOBODY_AGAIN) {
            r.friends.asked_sign = false;
        }
    }
    if !r.friends.asked_sign {
        r.friends.asked_sign = true;
        r.friends.sign_seq = r.friends.sign_seq.wrapping_add(1);
        r.friends.sign_at = Some(Instant::now());
        r.friends.sign_count = r.accounts().len();
        let seq = r.friends.sign_seq;
        let asked = r.friends.account.clone();
        let rx = link.typed::<bk_base::reply::RobloxSession>(Cmd::RobloxSignIn { id: asked.as_deref().map(str::to_string) });
        cx.spawn(async move |this, cx| {
            let got = rx.await.ok().and_then(Result::ok);
            let _ = this.update(cx, |r, cx| {
                // Another tab is shown by now: this one asks again when it comes back (Data::rest). A later asking
                // (or a sign-in forgotten since) has the say; a sign-in held already stays.
                if r.friends.account != asked || r.friends.sign_seq != seq || matches!(r.friends.sign, Some(Some(_))) {
                    return;
                }
                let sign = got.and_then(|v| {
                    let cookie = v.cookie?;
                    let id = v.id?.to_string();
                    let user = v.user_id;
                    (!cookie.is_empty() && user > 0 && !id.is_empty()
                        && asked.as_ref().is_none_or(|expected| *expected == id)).then_some((id, user, cookie))
                });
                if let Some((id, _, _)) = &sign
                    && asked.is_none()
                    && !crate::pages::tabs::bind_default(r, id)
                {
                    cx.notify();
                    return;
                }
                r.friends.sign = Some(sign);
                // (Every page of the account's tab hears Roblox's pushes: the inventory too, not only the friends.)
                want_live(r, cx);
                cx.notify();
            });
        })
        .detach();
    }
}

/// The account's friends are on their way (signed in, or its sign-in asked) and none shown yet: the page keeps their
/// place.
pub fn coming(r: &Root) -> bool {
    r.friends.list.is_none() && !matches!(r.friends.sign, Some(None))
}

fn load(r: &mut Root, cx: &mut Context<Root>) {
    let Some(Some((id, user, _))) = r.friends.sign.clone() else { return };
    r.friends.loading = true;
    // Nothing shown yet: the list as last read stands in until Roblox answers.
    if r.friends.list.is_none() {
        let kept = crate::requests::kept_friends(user);
        let for_id = id.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Some(list)) = kept.await else { return };
            let _ = this.update(cx, |r, cx| {
                if r.friends.list.is_none() && r.friends.sign.as_ref().and_then(|s| s.as_ref()).is_some_and(|s| s.0 == for_id) {
                    r.friends.list = Some(Ok(list));
                    r.page_changed(cx);
                }
            });
        })
        .detach();
    }
    let rx = crate::catalog::friends(id.clone(), user);
    cx.spawn(async move |this, cx| {
        let (got, asks, shifts) = rx.await.unwrap_or_else(|_| (Err(String::new()), Vec::new(), Vec::new()));
        let _ = this.update(cx, |r, cx| {
            // An answer for the account looked through before is dropped.
            if r.friends.sign.as_ref().and_then(|s| s.as_ref()).is_some_and(|s| s.0 == id) {
                if got.is_ok() {
                    r.friends.shifts = shifts;
                }
                if let Ok(new) = &got {
                    arrivals(r, &id, new, cx);
                }
                // (A read that failed leaves the list shown as it was, the kept one too.)
                if got.is_ok() || !matches!(r.friends.list, Some(Ok(_))) {
                    r.friends.list = Some(got);
                }
                r.friends.requests = asks;
                r.friends.loading = false;
                r.friends.at = Some(Instant::now());
                // Pushes that came meanwhile are newer than this answer; a change of friends pushed meanwhile reads it again.
                let held = std::mem::take(&mut r.friends.held);
                if !held.is_empty() {
                    moved(r, &id, &held, cx);
                }
                if std::mem::take(&mut r.friends.stale) {
                    load(r, cx);
                }
                // (Only pages show them, Friends, a game's and the inbox's: the page is drawn again, not the app.)
                r.page_changed(cx);
            }
        });
    })
    .detach();
}

impl Data {
    /// A tab's, for the account it is opened for (pages/tabs.rs).
    pub fn of(account: String) -> Data {
        Data { account: Some(account), ..Default::default() }
    }

    /// Put away with its tab: nothing is on its way any more (an answer that comes is dropped), so what is missing
    /// is asked again when the tab is shown; its menus close.
    pub fn rest(&mut self) {
        self.loading = false;
        self.held.clear();
        if self.sign.is_none() {
            self.asked_sign = false;
        }
        self.menu = false;
        self.card_menu = None;
        self.face_menu_open = false;
        self.sure = None;
        // A move or a search still under way is dropped with its answer: its button and the box come back.
        self.acts.retain(|_, a| *a != Act::Busy);
        if matches!(self.found, Some((_, None))) {
            self.found = None;
        }
    }

    /// The sign-in held is let go (the open vault or the app's accounts changed): it is asked again, and what was read
    /// with it goes, as for another account.
    pub fn forget_sign_in(&mut self) {
        self.rest();
        self.sign = None;
        self.asked_sign = false;
        // (An answer still on its way for the old sign-in is dropped.)
        self.sign_seq = self.sign_seq.wrapping_add(1);
        self.sign_at = None;
        self.list = None;
        self.requests.clear();
        self.shifts.clear();
        self.at = None;
        // (The feed was that sign-in's: it closes, and an event still on its way is dropped.)
        self.live = None;
        self.live_seq = self.live_seq.wrapping_add(1);
        self.live_open = false;
        self.side.clear();
        self.side_asking.clear();
        self.side_open.clear();
        self.side_seq = self.side_seq.wrapping_add(1);
        self.stale = false;
        self.looked = None;
        self.acts.clear();
        self.found = None;
        self.card_menu_was = None;
        self.face_menu = None;
    }
}

/// A right click on a friend's face (Games' row of faces): its menu opens where the mouse is.
pub fn open_face_menu(r: &mut Root, user: i64, at: Point<Pixels>) {
    r.friends.face_menu = Some((user, at));
    r.friends.face_menu_open = true;
    r.friends.sure = None;
    r.friends.menu_tags = false;
}

/// The menu of a friend's face: what the Friends page does for a friend, where the right click was. Join (as the
/// account whose friends these are) and their game only while Roblox shows where they play; Unfriend takes a second
/// click, as on the card's menu.
pub fn face_menu(root: &Root, cx: &mut Context<Root>) -> Option<AnyElement> {
    let (user, at) = root.friends.face_menu?;
    let Some(Ok(list)) = &root.friends.list else { return None };
    let f = list.iter().find(|f| f.id == user)?;
    let open = root.friends.face_menu_open;
    let join_as = looking(root).1.and_then(|a| Some(a.id.as_str()).map(str::to_string));
    let joinable = f.kind == 2 && f.place > 0 && !f.job.is_empty();
    let in_game = f.kind == 2 && f.place > 0;
    let sure = root.friends.sure == Some(user);
    fn close(r: &mut Root) {
        r.friends.face_menu_open = false;
        r.friends.sure = None;
        r.friends.menu_tags = false;
    }
    let row = |id: &'static str, glyph: &'static str, text: String| {
        hot(id).h(px(H_M)).px(px(10.)).rounded(px(R_S)).flex().items_center().gap(px(8.)).text_size(px(T_M)).text_color(c(TEXT_2)).cursor_pointer().child(icon(glyph, 14., c(MUTED))).child(text)
    };
    let (place, job, name, game) = (f.place, f.job.clone(), f.name.clone(), f.game.clone());
    let mut menu = div()
        .id("ff-menu")
        .occlude()
        .w(px(220.))
        .p(px(4.))
        .rounded(px(R_L))
        .border_1()
        .border_color(ca(WHITE, 0.))
        .flex()
        .flex_col()
        .on_mouse_down_out(cx.listener(move |r, _, _, cx| {
            // (Only the menu this one was built for: a right click on another face has just opened its own.)
            if r.friends.face_menu_open && r.friends.face_menu == Some((user, at)) {
                close(r);
                cx.notify();
            }
        }));
    if let Some(acc) = join_as.filter(|_| joinable) {
        let (job, name) = (job.clone(), name.clone());
        menu = menu.child(row("ff-join", "play", root.tr("fr.join")).on_click(cx.listener(move |r, _, _, cx| {
            close(r);
            r.launch(Cmd::JoinServer { ids: vec![acc.to_string()], place_id: place, job_id: job.to_string(), force: false, follow: None, follow_user_id: user, follow_name: name.to_string() }, false, cx)
        })));
    }
    if in_game {
        menu = menu.child(row("ff-game", "gamepad", root.tr("fr.seeGame")).on_click(cx.listener(move |r, _, _, cx| {
            close(r);
            crate::pages::games::open_place(r, place, &game);
            cx.notify();
        })));
    }
    if my_server(root).is_some() {
        menu = menu.child(row("ff-invite", "link", root.tr("fr.invite")).on_click(cx.listener(move |r, _, window, cx| {
            close(r);
            invite(r, user, window, cx);
            cx.notify();
        })));
    }
    let copied = root.tr("t.copiedUser");
    menu = menu
        .child(row("ff-profile", "user", root.tr("ui.profile")).on_click(cx.listener(move |r, _, _, cx| {
            close(r);
            crate::pages::profile::open_person(r, user, cx);
        })))
        .child(row("ff-chat", "message", root.tr("fr.chat")).on_click(cx.listener(move |r, _, _, cx| {
            close(r);
            crate::pages::inbox::chat_with(r, user, cx);
        })))
        .child(row("ff-copy", "copy", root.tr("m.copyUser")).on_click(cx.listener(move |r, _, _, cx| {
            close(r);
            cx.write_to_clipboard(ClipboardItem::new_string(name.clone()));
            r.toast = Some((copied.clone(), "ok".into()));
            cx.notify();
        })))
        .children(tag_rows(root, user, true, close, cx))
        .child(div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(c(LINE)))
        .child(
            hot("ff-unfriend")
                .h(px(H_M))
                .px(px(10.))
                .rounded(px(R_S))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(T_M))
                .cursor_pointer()
                .text_color(c(if sure { BAD } else { TEXT_2 }))
                .child(icon("x", 14., c(if sure { BAD } else { MUTED })))
                .child(root.tr(if sure { "fr.sure" } else { "fr.unfriend" }))
                .on_click(cx.listener(move |r, _, _, cx| {
                    if r.friends.sure == Some(user) {
                        close(r);
                        act(r, user, "unfriend", cx);
                    } else {
                        r.friends.sure = Some(user);
                    }
                    cx.notify();
                })),
        );
    Some(at_pointer(at, pop(format!("ff-pop-{user}"), open, menu)))
}

/// Roblox's people search for the name in Add friend's box (Enter).
pub fn find(r: &mut Root, cx: &mut Context<Root>) {
    let q = r.friend_search.read(cx).value().trim().to_string();
    if q.is_empty() {
        r.friends.found = None;
        cx.notify();
        return;
    }
    r.friends.found = Some((q.clone(), None));
    cx.notify();
    let ask = q.clone();
    let rx = crate::requests::people(ask);
    reply(rx, cx, move |r, got, cx| {
        if r.friends.found.as_ref().is_some_and(|(at, _)| *at == q) {
            r.friends.found = Some((q, Some(got)));
            cx.notify();
        }
    });
}

/// People Roblox suggests to the account looked through, asked once for each account.
fn read_suggestions(r: &mut Root, cx: &mut Context<Root>) {
    let Some(Some((_, user, cookie))) = r.friends.sign.clone() else { return };
    if r.friends.suggest.as_ref().is_some_and(|s| s.0 == user) {
        return;
    }
    r.friends.suggest = Some((user, None));
    let rx = roblox::run(move || roblox::friend_suggestions(&cookie, user));
    reply(rx, cx, move |r, got, cx| {
        if r.friends.suggest.as_ref().is_some_and(|s| s.0 == user) {
            r.friends.suggest = Some((user, Some(got)));
            cx.notify();
        }
    });
}

/// A move for the account looked through, asked of the app: "request", "accept", "decline" or "unfriend" that Roblox
/// user. Done, the lists are asked again (an accepted request is a friend now).
fn act(r: &mut Root, user: i64, what: &'static str, cx: &mut Context<Root>) {
    let (Some(link), Some(Some((id, _, _)))) = (r.link.clone(), r.friends.sign.clone()) else { return };
    if r.friends.acts.get(&user) == Some(&Act::Busy) {
        return;
    }
    r.friends.acts.insert(user, Act::Busy);
    cx.notify();
    let rx = link.typed::<bk_base::reply::FriendAction>(Cmd::FriendAct { id: id.to_string(), user_id: user as i64, act: what.to_string() });
    cx.spawn(async move |this, cx| {
        let got = rx.await.ok().and_then(Result::ok);
        let ok = got.as_ref().is_some_and(|v| v.ok);
        // A check closed unsolved isn't Roblox's refusal: the button comes back as it was.
        let held = got.as_ref().is_some_and(|v| v.held);
        let _ = this.update(cx, |r, cx| {
            if !r.friends.sign.as_ref().and_then(|s| s.as_ref()).is_some_and(|s| s.0 == id) {
                return;
            }
            if ok {
                r.friends.requests.retain(|f| f.id != user);
                if what == "request" {
                    r.friends.acts.insert(user, Act::Sent);
                } else {
                    r.friends.acts.remove(&user);
                }
                if what == "accept" {
                    r.again(cx, |r| (r.friends.loading, &mut r.friends.list), load);
                }
                if what == "unfriend" {
                    if let Some(Ok(l)) = &mut r.friends.list {
                        l.retain(|f| f.id != user);
                    }
                }
            } else if held {
                r.friends.acts.remove(&user);
            } else {
                r.friends.acts.insert(user, Act::Refused);
            }
            cx.notify();
        });
    })
    .detach();
}

fn passes(f: &Friend, by: Filter) -> bool {
    match by {
        Filter::All => true,
        Filter::Playing => f.kind == 2,
        Filter::Online => f.kind != 0,
        Filter::Offline => f.kind == 0,
    }
}

/// Passes the status filter and the label filter.
fn shown(f: &Friend, fr: &Data, lb: &Labels) -> bool {
    passes(f, fr.filter) && fr.label_filter.is_none_or(|id| lb.of.get(&f.id).is_some_and(|v| v.contains(&id)))
}

pub fn friends(root: &Root, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let fr = &root.friends;
    let inner = width - 2. * (PAGE_X);
    let (cols, card_w) = grid_fit(inner, CARD_W, GRID_GAP);
    // BLOXKEEP_SHOT_SCROLL=<px>: a shot of the page scrolled down that far (asked again until the page is long enough).
    #[cfg(feature = "shot")]
    if let Ok(y) = std::env::var("BLOXKEEP_SHOT_SCROLL").map(|v| v.parse::<f32>().unwrap_or(0.)) {
        let h = crate::scrolled::handle("fr-body");
        if (h.offset().y + px(y)).abs() > px(1.) {
            h.set_offset(point(px(0.), px(-y)));
        }
    }
    let (able, viewer) = looking_ref(root);
    let list: &[Friend] = match &fr.list {
        Some(Ok(l)) => l,
        _ => &[],
    };
    let lb = labels();

    let shell = div().id("friends").relative().size_full().rounded(px(R_PANEL)).bg(c(PANEL)).overflow_hidden().flex().flex_col();
    let body: AnyElement = if able.is_empty() || matches!(fr.sign, Some(None)) {
        need_account(root, "fr-add-acc", "fr.noAccount", "users", cx)
    } else {
        match &fr.list {
            None => empty_note(root.tr("fr.loading")).into_any_element(),
            Some(Err(why)) => blank(
                "alert",
                root.i18n.tv("fr.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]),
                Some(Button::new("fr-retry", root.tr("fr.retry")).icon("refresh").on_click(cx.listener(|r, _, _, cx| r.again(cx, |r| (r.friends.loading, &mut r.friends.list), load)))),
            )
            .into_any_element(),
            // No friends at all: the page says so and offers the one thing to do.
            Some(Ok(l)) if l.is_empty() && fr.requests.is_empty() && fr.shifts.is_empty() && !fr.adding => blank(
                "users",
                root.tr("fr.none"),
                Some(Button::new("fr-add-first", root.tr("fr.add")).icon("userPlus").primary().on_click(cx.listener(|r, _, window, cx| open_add(r, window, cx)))),
            )
            .into_any_element(),
            Some(Ok(l)) => {
                let join_as = viewer.as_ref().map(|a| a.id.as_str().to_string());
                let mut rows = div().flex().flex_col().gap(px(SECTION_GAP)).px(px(PAGE_X)).pt(px(4.)).pb(px(24.));
                if fr.adding {
                    rows = rows.child(add(root, l, inner, cx));
                }
                // A group a line, the page's width, its head over its cards on the page's fixed grid (critique
                // 2026-11-13, P2: groups flowing side by side ran Requests, a game and Online into one ragged row and
                // the reading order was lost).
                let mut blocks: Vec<AnyElement> = Vec::new();
                let block_with = |head: AnyElement, grid: Div| {
                    div()
                        .w_full()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(div().w_full().flex().items_center().child(head))
                        .child(grid)
                        .into_any_element()
                };
                let block = |head: AnyElement, cards: Vec<AnyElement>| {
                    div()
                        .w_full()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        // (A head its own height now the groups stack: a game's picture, or a line of words.)
                        .child(div().w_full().flex().items_center().child(head))
                        .child(grid(GRID_GAP).children(cards))
                        .into_any_element()
                };
                if !fr.requests.is_empty() && fr.filter == Filter::All && fr.label_filter.is_none() {
                    // One line of them, then Show all: 23 requests filled the first screen before any friend.
                    let n = fr.requests.len();
                    let first = if fr.requests_all { n } else { cols.max(1) };
                    let cards: Vec<AnyElement> = fr.requests.iter().take(first).map(|f| card(root, f, card_w, Kind::Request, cx).into_any_element()).collect();
                    let head = div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(text_head(root.tr("fr.requests"), n, None).flex_1())
                        .when(n > cols.max(1), |d| {
                            let words = if fr.requests_all { root.tr("gp.less") } else { root.tr("games.keepAll") };
                            d.child(Button::new("fr-req-all", words).small().quiet().on_click(cx.listener(|r, _, _, cx| {
                                r.friends.requests_all = !r.friends.requests_all;
                                cx.notify();
                            })))
                        });
                    blocks.push(block(head.into_any_element(), cards));
                }
                let mut any = false;
                // Friends in a game stand by game, a group each (as Accounts lays out its windows), the fullest first:
                // where everyone is shows at a glance, which Roblox's one row of faces doesn't.
                let playing: Vec<&Friend> = l.iter().filter(|f| f.kind == 2 && shown(f, fr, &lb)).collect();
                let mut lanes: Vec<(String, String, Vec<&Friend>)> = Vec::new();
                for f in playing {
                    match lanes.iter_mut().find(|(name, _, _)| *name == f.game) {
                        Some(lane) => lane.2.push(f),
                        // (The game's wide picture; its square icon until that is known.)
                        None => lanes.push((f.game.clone(), if f.game_cover.is_empty() { f.game_icon.clone() } else { f.game_cover.clone() }, vec![f])),
                    }
                }
                lanes.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then(b.2.len().cmp(&a.2.len())));
                let playing_n: usize = lanes.iter().map(|l| l.2.len()).sum();
                // Games stand beside each other, each as many columns wide as it has friends in it: one friend a game
                // took a whole line, and three of them the window. A game goes in the first line with room for it.
                let mut lines: Vec<(usize, Vec<AnyElement>)> = Vec::new();
                for (name, pic, of) in lanes {
                    any = true;
                    const PIC_W: f32 = 78.;
                    let icon_pic = (!pic.is_empty()).then(|| images::pic_at(&pic, PIC_W, GROUP_PIC, cx)).flatten();
                    // (The picture itself keys its fade-in.)
                    let icon_key = (!pic.is_empty()).then(|| images::pic(&pic, cx)).flatten();
                    let n = of.len();
                    let cards: Vec<AnyElement> = of.into_iter().map(|f| card(root, f, card_w, Kind::Friend(join_as.clone(), true), cx).into_any_element()).collect();
                    // The game's picture, wide: the group is seen for the game it is before its words are read. No
                    // picture (a game Roblox doesn't name: private, or not known yet): a game mark on a block.
                    let picture = div()
                        .relative()
                        .w(px(PIC_W))
                        .h(px(GROUP_PIC))
                        .rounded(px(R_M))
                        .bg(c(RAISED_2))
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .justify_center()
                        .map(|d| match (icon_pic, icon_key) {
                            (Some(p), Some(k)) => d.child(fade_in(img(p).absolute().inset_0().size_full().rounded(px(R_M)).object_fit(ObjectFit::Cover), &k)),
                            (Some(p), None) => d.child(img(p).absolute().inset_0().size_full().rounded(px(R_M)).object_fit(ObjectFit::Cover)),
                            (None, _) => d.child(icon(if pic.is_empty() { "lock" } else { "gamepad" }, 18., c(MUTED))),
                        });
                    let title = if name.is_empty() { root.tr("fr.someGame") } else { name };
                    let head = group_head(picture, title, facts(vec![(root.i18n.tv("fr.playingHere", &[("n", &n.to_string())]), Some(c(OK)))]));
                    let span = n.min(cols.max(1));
                    let lane = block(head.into_any_element(), cards);
                    let lane = div().flex_none().w(px(span as f32 * (card_w + GRID_GAP) - GRID_GAP)).child(lane).into_any_element();
                    match lines.iter_mut().find(|l| l.0 + span <= cols) {
                        Some(l) => {
                            l.0 += span;
                            l.1.push(lane);
                        }
                        None => lines.push((span, vec![lane])),
                    }
                }
                if !lines.is_empty() {
                    let lines = lines.into_iter().map(|(_, lanes)| div().w_full().flex().items_start().gap(px(GRID_GAP)).children(lanes));
                    blocks.push(block_with(text_head(root.tr("chip.ingame"), playing_n, None).into_any_element(), div().w_full().flex().flex_col().gap(px(24.)).children(lines)));
                }
                for (g, key) in [(1, "chip.online"), (0, "chip.offline")] {
                    // Studio sits with Online: there, but not in a game to join.
                    let mut of: Vec<&Friend> = l.iter().filter(|f| shown(f, fr, &lb)).filter(|f| if g == 1 { f.kind == 1 || f.kind == 3 } else { f.kind == g }).collect();
                    // Offline: those seen online latest come first.
                    if g == 0 {
                        of.sort_by(|a, b| b.seen.cmp(&a.seen));
                    }
                    if of.is_empty() {
                        continue;
                    }
                    any = true;
                    let n = of.len();
                    // Hundreds of friends: only the rows near the view are made (crate::near), each card one height.
                    let id = if g == 1 { "fr-online" } else { "fr-offline" };
                    let grid = crate::near::grid_in(Some(&crate::scrolled::handle("fr-body")), n >= crate::near::FROM, id, n, cols, FRIEND_H, GRID_GAP, None, |i| {
                        card(root, of[i], card_w, Kind::Friend(join_as.clone(), false), cx).h(px(FRIEND_H)).into_any_element()
                    });
                    blocks.push(block_with(text_head(root.tr(key), n, None).into_any_element(), grid));
                }
                // What changed among the friends, the latest dozen: who is new, who is no longer a friend, who took
                // another name. Kept on this PC: Roblox tells none of it.
                if !fr.shifts.is_empty() && fr.filter == Filter::All && fr.label_filter.is_none() {
                    let cards: Vec<AnyElement> = fr
                        .shifts
                        .iter()
                        .take(12)
                        .map(|sh| {
                            let day = crate::time::day_time(sh.at);
                            let (mark, words) = match sh.kind.as_str() {
                                "new" => (OK, root.i18n.tv("fr.s.new", &[("d", &day)])),
                                "gone" => (BAD, root.i18n.tv("fr.s.gone", &[("d", &day)])),
                                _ => (MUTED, root.i18n.tv("fr.s.renamed", &[("was", &sh.was), ("d", &day)])),
                            };
                            let who = Friend { id: sh.id, name: sh.name.clone(), display: if sh.display.is_empty() { sh.name.clone() } else { sh.display.clone() }, face: sh.face.clone(), ..Default::default() };
                            card(root, &who, card_w, Kind::Note(mark, words), cx).into_any_element()
                        })
                        .collect();
                    let head = text_head(root.tr("fr.shifts"), fr.shifts.len(), Some(root.tr("fr.shiftsNote")));
                    blocks.push(block(head.into_any_element(), cards));
                }
                if !blocks.is_empty() {
                    rows = rows.child(div().w_full().flex().flex_col().gap(px(SECTION_GAP)).children(blocks));
                }
                if !any {
                    // (In the middle of the page, as every page's "nothing here": tucked at the top left it read as
                    // left over.)
                    rows = rows.child(blank("users", root.tr(if l.is_empty() { "fr.none" } else { "fr.noneHere" }), None).py(px(72.)));
                }
                crate::scrolled::body("fr-body", rows).into_any_element()
            }
        }
    };
    shell.child(header(root, list, viewer, cx)).child(body)
}

/// Opens Add friend, its box ready to type in.
fn open_add(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    r.friends.adding = true;
    read_suggestions(r, cx);
    let h = r.friend_search.read(cx).focus_handle(cx);
    window.focus(&h, cx);
    cx.notify();
}

/// Add friend, open over the lists: the name box, then the people Roblox found for it.
fn add(root: &Root, friends: &[Friend], inner: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let fr = &root.friends;
    let top = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).child(root.tr("fr.add")))
        .child(div().w(px(300.)).min_w(px(160.)).flex_shrink(1.).child(field(&root.friend_search, Some("search"))))
        .child(div().flex_1())
        .child(IconButton::new("fr-add-close", "x").size(H_L).tip(root.tr("fr.close")).on_click(cx.listener(|r, _, _, cx| {
            r.friends.adding = false;
            cx.notify();
        })));
    let mut panel = surface().p(px(18.)).flex().flex_col().gap(px(14.)).child(top);
    match &fr.found {
        // Nothing typed: the people Roblox suggests (when it suggests some).
        None => {
            if let Some((_, Some(Ok(l)))) = fr.suggest.as_ref().filter(|s| matches!(&s.1, Some(Ok(l)) if !l.is_empty())) {
                let inside = inner - 38.;
                let (_, w) = grid_fit(inside, CARD_W, GRID_GAP);
                let cards: Vec<AnyElement> = l.iter().map(|f| card(root, f, w, Kind::Found(friends.iter().any(|x| x.id == f.id)), cx).into_any_element()).collect();
                panel = panel.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("fr.suggest"))).child(grid(GRID_GAP).children(cards));
            }
        }
        Some((_, None)) => panel = panel.child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("games.searching"))),
        Some((_, Some(Err(why)))) => {
            panel = panel.child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.i18n.tv("fr.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])))
        }
        Some((_, Some(Ok(l)))) if l.is_empty() => panel = panel.child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("fr.nobody"))),
        Some((_, Some(Ok(l)))) => {
            // The cards share the panel's inside (its padding and hairline off), as the lists below share the page.
            let inside = inner - 38.;
            let (_, w) = grid_fit(inside, CARD_W, GRID_GAP);
            let cards: Vec<AnyElement> = l.iter().map(|f| card(root, f, w, Kind::Found(friends.iter().any(|x| x.id == f.id)), cx).into_any_element()).collect();
            panel = panel.child(grid(GRID_GAP).children(cards));
        }
    }
    panel
}

/// The title and count, the Games | Friends switch, then Add friend, whose friends these are and Refresh; the filters
/// under them.
fn header(root: &Root, list: &[Friend], viewer: Option<&AccountDto>, cx: &mut Context<Root>) -> impl IntoElement {
    let fr = &root.friends;
    let playing = list.iter().filter(|f| f.kind == 2).count();
    let online = list.iter().filter(|f| f.kind != 0).count();
    let chips = [
        (Filter::All, root.tr("chip.all"), list.len()),
        (Filter::Playing, root.tr("chip.ingame"), playing),
        (Filter::Online, root.tr("chip.online"), online),
        (Filter::Offline, root.tr("chip.offline"), list.len() - online),
    ];

    div()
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
                .when(matches!(fr.list, Some(Ok(_))), |d| {
                    d.child(Button::new("fr-add", root.tr("fr.add")).icon("userPlus").on_click(cx.listener(|r, _, window, cx| {
                        if r.friends.adding {
                            r.friends.adding = false;
                            cx.notify();
                        } else {
                            open_add(r, window, cx);
                        }
                    })))
                })
                .when(viewer.is_some(), |d| {
                    d.child(IconButton::new("fr-refresh", "refresh").size(H_L).busy(fr.loading).tip(root.tr("fr.refresh")).on_click(cx.listener(|r, _, _, cx| r.again(cx, |r| (r.friends.loading, &mut r.friends.list), load))))
                }),
        )
        // The filters as the Accounts page's: no track, a dot of where they are, the count; the one shown a yellow block.
        // Then the user's own labels, the same way, and the Labels button (its box under it).
        .when(!list.is_empty(), |d| {
            let lb = labels();
            let tag_chips: Vec<AnyElement> = lb
                .list
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let id = l.id;
                    let on = fr.label_filter == Some(id);
                    let n = list.iter().filter(|f| lb.of.get(&f.id).is_some_and(|v| v.contains(&id))).count();
                    chip(("fr-tag-chip", i), on)
                        .h(px(TOOL_H))
                        .child(div().size(px(8.)).flex_none().rounded_full().bg(c(l.colour)))
                        .child(l.name.clone())
                        .child(chip_count(n, on))
                        .on_click(cx.listener(move |r, _, _, cx| {
                            r.friends.label_filter = if r.friends.label_filter == Some(id) { None } else { Some(id) };
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .collect();
            let has_tags = !tag_chips.is_empty();
            let tags_button = div()
                .relative()
                .child(
                    // (A tool that opens a box, not a filter: no yellow beside the filter that is chosen.)
                    tool("fr-tags", Some("tag"), fr.tags_open)
                        .child(root.tr(if has_tags { "tag.labels" } else { "tag.addFirst" }))
                        .on_click(cx.listener(|r, _, window, cx| {
                            r.friends.tags_open = !r.friends.tags_open;
                            r.friends.tag_for = None;
                            if r.friends.tags_open {
                                let h = r.label_box.read(cx).focus_handle(cx);
                                window.focus(&h, cx);
                            }
                            cx.notify();
                        })),
                )
                .when(fr.tags_open, |d| d.child(float(PopAt::BelowLeft(TOOL_H + 6.), 2, tags_box(root, cx))));
            d.child(div().relative().flex().flex_wrap().items_center().gap(px(4.)).child(flow_from("fr-filters")).children(chips.into_iter().enumerate().map(|(i, (f, text, count))| {
                let on = fr.filter == f;
                let dot = match f {
                    Filter::All => None,
                    Filter::Playing => Some(OK),
                    Filter::Online => Some(ONLINE),
                    Filter::Offline => Some(MUTED),
                };
                chip(("fr-chip", i), on)
                    .h(px(TOOL_H))
                    .when_some(dot, |d, col| d.child(div().size(px(7.)).flex_none().rounded_full().bg(c(col))))
                    .child(text)
                    .child(chip_count(count, on))
                    .on_click(cx.listener(move |r, _, _, cx| {
                        r.friends.filter = f;
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .chain(std::iter::once(flow_to()))
            .chain(has_tags.then(|| div().w(px(1.)).h(px(18.)).mx(px(6.)).bg(c(LINE)).into_any_element()))
            .chain(tag_chips)
            .chain(std::iter::once(div().ml(px(4.)).child(tags_button).into_any_element()))))
        })
}

/// What a card is for, which decides its buttons: a friend (Join as that account, when the server shows), a request
/// waiting (accept, decline), someone found by Add friend (already a friend or not).
enum Kind {
    /// (Join as that account; and whether the card stands in its game's lane, where the game needn't be said again.)
    Friend(Option<String>, bool),
    Request,
    Found(bool),
    /// A change kept of this person: a dot of that colour and the words for it, in place of where they are.
    Note(u32, String),
}

/// A person: face with a dot for where they are, name, then the game or their Roblox name; the buttons for what the
/// card is, and the profile.
fn card(root: &Root, f: &Friend, w: f32, kind: Kind, cx: &mut Context<Root>) -> Div {
    const FACE: f32 = 46.;
    let face = (!f.face.is_empty()).then(|| images::pic_sq(&f.face, FACE - 8., cx)).flatten();
    let in_lane = matches!(kind, Kind::Friend(_, true));
    let game_pic = (!f.game_icon.is_empty() && !in_lane).then(|| images::pic_sq(&f.game_icon, 14., cx)).flatten();
    let is_friend = matches!(kind, Kind::Friend(..));
    // One person can show twice (found by Add friend, and in the list): each card's buttons get ids of their own.
    let tag = match kind {
        Kind::Friend(..) => 0usize,
        Kind::Request => 1,
        Kind::Found(_) => 2,
        Kind::Note(..) => 3,
    };
    let noted = if let Kind::Note(mark, words) = &kind { Some((*mark, words.clone())) } else { None };
    let dot = match f.kind {
        2 => OK,
        1 | 3 => ONLINE,
        _ => DIM,
    };
    let line = match f.kind {
        _ if matches!(kind, Kind::Request) => format!("@{}", f.name),
        2 if in_lane => format!("@{}", f.name),
        2 if !f.game.is_empty() && f.since > 0 => format!("{}, {}", f.game, crate::time::span(crate::time::now_secs() - f.since)),
        2 if !f.game.is_empty() => f.game.clone(),
        2 => root.tr("chip.ingame"),
        3 => root.tr("fr.studio"),
        1 => root.tr("chip.online"),
        // Offline: when this PC last saw them online and the game it sees them in most (kept here; Roblox shows neither).
        _ if f.seen > 0 => {
            let on = root.i18n.tv("fr.lastOn", &[("ago", &crate::time::ago(crate::time::now_secs() - f.seen, &root.i18n))]);
            if f.usual.is_empty() { on } else { format!("{on}, {}", root.i18n.tv("fr.usual", &[("game", &f.usual)])) }
        }
        _ => format!("@{}", f.name),
    };
    let (mark, line) = match noted {
        Some((m, w)) => (Some(m), w),
        None => (None, line),
    };
    let user = f.id;
    let key = (user as usize).wrapping_mul(4) + tag;
    let state = root.friends.acts.get(&user).copied();
    let busy = state == Some(Act::Busy);
    let said = |key: &str| div().flex_none().px(px(6.)).text_size(px(T_S)).text_color(c(MUTED)).child(root.tr(key));
    // A request's Accept and Decline go under its name, so the name and @name keep the card's width.
    // (Beside the name on a wide card: under it, the card stood half as tall again with its right side empty.)
    let request_buttons = matches!(kind, Kind::Request) && state != Some(Act::Refused);
    let beside = w >= 350.;
    let first: String = f.display.trim().chars().next().or_else(|| f.name.chars().next()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
    let hue = (f.id.unsigned_abs() % 360) as f32 / 360.;
    let ring = match f.kind {
        _ if !is_friend => ca(WHITE, 0.12),
        2 => c(OK),
        1 | 3 => c(ONLINE),
        _ => ca(WHITE, 0.12),
    };
    // Offline: the card sits on the page ground, faded.
    let dim = is_friend && f.kind == 0 && root.friends.card_menu != Some(user);
    // Its ground is a block's (kit::block_of): with glass on the blocks, the frosted picture. The theme's plain PANEL or
    // RAISED was see-through on a picture theme, and the whole card faded for an offline friend: the sharp picture (its
    // trees, flowers and water lines) showed through the words as if drawn over them. Offline then fades only the face
    // and the words, never the glass.
    let glass = crate::theme::glass_blocks();
    let fade = dim && glass;
    let base = crate::kit::block_of(R_L, c(if dim { PANEL } else { RAISED }))
        .w(px(w))
        .min_h(px(FRIEND_H))
        .py(px(10.))
        .pl(px(12.))
        .pr(px(8.))
        .flex()
        .items_center()
        .gap(px(12.))
        // (A card with its menu open stays whole: the menu would fade with it.)
        .when(dim && !glass, |d| d.opacity(0.7))
        // The face in a ring of where they are (green in a game, blue online), the web page's .avatar; their first
        // letter on a colour of their own while Roblox gives no picture.
        // (A click on the face opens their profile, on every card: the request cards' lone person icon at the right
        // read as an unlabelled mark, review 3c.2.)
        .child(
            div()
                .id(("fr-face", key))
                .relative()
                .size(px(FACE))
                .flex_none()
                .rounded_full()
                .p(px(2.))
                .bg(ring)
                .when(fade, |d| d.opacity(0.7))
                .cursor_pointer()
                .hover(|d| d.opacity(0.85))
                .tooltip({
                    let t: SharedString = root.tr("ui.profile").into();
                    move |_, cx| cx.new(|_| Tip(t.clone())).into()
                })
                .on_click(cx.listener(move |r, _, _, cx| crate::pages::profile::open_person(r, user, cx)))
                .child(
                    div()
                        .size_full()
                        .rounded_full()
                        .border_2()
                        .border_color(c(PANEL))
                        .bg(c(RAISED_2))
                        .flex()
                        .items_center()
                        .justify_center()
                        .map(|x| match face {
                            Some(p) => x.child(img(p).size_full().rounded_full().object_fit(ObjectFit::Cover)),
                            None => x.bg(hsla(hue, 0.38, 0.40, 1.)).text_color(c(WHITE)).text_size(px(17.)).font_weight(FontWeight::BOLD).child(first.clone()),
                        }),
                )
                .when(is_friend, |x| x.child(div().absolute().right(px(-1.)).bottom(px(-1.)).size(px(12.)).rounded_full().border_2().border_color(c(PANEL)).bg(c(dot)))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .when(fade, |d| d.opacity(0.7))
                .child({
                    // (Labels as their colour dots after the name, their names on hover: a pill took the name's room on
                    // a card this narrow; the chips over the list say which colour is which.)
                    let tags = if is_friend { labels_of(user) } else { Vec::new() };
                    let names: SharedString = tags.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join(", ").into();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .min_w_0()
                        .child(div().min_w_0().flex_shrink(1.).text_size(px(T_L)).font_weight(FontWeight::MEDIUM).truncate().child(f.display.clone()))
                        .when(!tags.is_empty(), |d| {
                            d.child(
                                div()
                                    .id(("fr-dots", user as u64 as usize))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .gap(px(3.))
                                    .children(tags.iter().take(4).map(|l| div().size(px(8.)).rounded_full().bg(c(l.colour))))
                                    .tooltip(move |_, cx| cx.new(|_| Tip(names.clone())).into()),
                            )
                        })
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(T_S))
                        .text_color(c(MUTED))
                        .when_some(mark, |d, col| d.child(div().size(px(7.)).flex_none().rounded_full().bg(c(col))))
                        .when_some(game_pic, |d, p| d.child(img(p).size(px(14.)).flex_none().rounded(px(R_XS))))
                        // A request: how long ago it was sent, after the @name and never cut. The comma ends the
                        // @name's own text (as a piece of its own it stood the row's gap away: "@name , 6 days ago").
                        .child(div().min_w_0().truncate().child(if matches!(kind, Kind::Request) && f.sent > 0 { format!("{line},") } else { line.to_string() }))
                        .when(matches!(kind, Kind::Request) && f.sent > 0, |d| {
                            d.child(div().flex_none().child(crate::time::ago_far(crate::time::now_secs() - f.sent, &root.i18n)))
                        }),
                )
                .when(request_buttons && !beside, |d| d.child(answer(root, key, user, busy, cx).pt(px(6.)))),
        );
    // A friend's buttons stand close together, so the name keeps the width.
    let mut tools = div().flex_none().flex().items_center().gap(px(2.));
    let with = match kind {
        Kind::Friend(join_as, _) => {
            let joinable = f.kind == 2 && f.place > 0 && !f.job.is_empty();
            let (place, job, name) = (f.place, f.job.clone(), f.name.clone());
            tools = tools.when_some(join_as.filter(|_| joinable), |d, acc| {
                d.child(div().pr(px(4.)).child(Button::new(("fr-join", key), root.tr("fr.join")).small().on_click(cx.listener(move |r, _, _, cx| {
                    r.launch(Cmd::JoinServer { ids: vec![acc.to_string()], place_id: place, job_id: job.to_string(), force: false, follow: None, follow_user_id: user, follow_name: name.to_string() }, false, cx)
                }))))
            });
            base
        }
        Kind::Request => match state {
            Some(Act::Refused) => base.child(said("fr.refused")),
            _ if beside => base.child(answer(root, key, user, busy, cx)),
            _ => base,
        },
        Kind::Note(..) => base,
        Kind::Found(true) => base.child(said("nav.friends")),
        Kind::Found(false) => match state {
            Some(Act::Sent) => base.child(said("fr.sent")),
            Some(Act::Refused) => base.child(said("fr.refused")),
            _ => base.child(Button::new(("fr-request", key), root.tr("fr.request")).small().disabled(busy).on_click(cx.listener(move |r, _, _, cx| act(r, user, "request", cx)))),
        },
    };
    if !is_friend {
        return with;
    }
    // A friend's card: Chat (their chat in the Inbox), and a menu with the profile and Unfriend (a second click does it).
    let tools = tools.child(IconButton::new(("fr-chat", key), "message").size(H_M).tip(root.tr("fr.chat")).on_click(cx.listener(move |r, _, _, cx| crate::pages::inbox::chat_with(r, user, cx))));
    let mut more = div().relative().flex_none().child(IconButton::new(("fr-more", key), "more").size(H_M).on_click(cx.listener(move |r, _, _, cx| {
        r.friends.card_menu = if r.friends.card_menu == Some(user) { None } else { Some(user) };
        r.friends.card_menu_was = Some(user);
        r.friends.sure = None;
        r.friends.menu_tags = false;
        cx.notify();
    })));
    if root.friends.card_menu == Some(user) || root.friends.card_menu_was == Some(user) {
        let sure = root.friends.sure == Some(user);
        let row = |id: &'static str| hot((id, key)).h(px(H_M)).px(px(10.)).rounded(px(R_S)).flex().items_center().gap(px(8.)).text_size(px(T_M)).cursor_pointer();
        let menu = div()
            .id(("fr-card-menu", key))
            .occlude()
            .w(px(270.))
            .p(px(4.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(|r, _, _, cx| {
                r.friends.card_menu = None;
                r.friends.sure = None;
                r.friends.menu_tags = false;
                cx.notify();
            }))
            .when(my_server(root).is_some(), |d| {
                d.child(row("fr-m-invite").text_color(c(TEXT_2)).child(icon("link", 14., c(MUTED))).child(root.tr("fr.invite")).on_click(cx.listener(move |r, _, window, cx| {
                    r.friends.card_menu = None;
                    invite(r, user, window, cx);
                    cx.notify();
                })))
            })
            .child(row("fr-m-profile").text_color(c(TEXT_2)).child(icon("user", 14., c(MUTED))).child(root.tr("ui.profile")).on_click(cx.listener(move |r, _, _, cx| {
                r.friends.card_menu = None;
                crate::pages::profile::open_person(r, user, cx);
            })))
            .children(tag_rows(root, user, false, |r| {
                r.friends.card_menu = None;
                r.friends.menu_tags = false;
            }, cx))
            .children(trust_rows(root, user, key, cx))
            .child(div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(c(LINE)))
            .child(row("fr-m-unfriend").text_color(c(if sure { BAD } else { TEXT_2 })).child(icon("x", 14., c(if sure { BAD } else { MUTED }))).child(root.tr(if sure { "fr.sure" } else { "fr.unfriend" })).on_click(
                cx.listener(move |r, _, _, cx| {
                    if r.friends.sure == Some(user) {
                        r.friends.card_menu = None;
                        r.friends.sure = None;
                        act(r, user, "unfriend", cx);
                    } else {
                        r.friends.sure = Some(user);
                    }
                    cx.notify();
                }),
            ));
        more = more.child(popup(PopAt::BelowRight(H_M + 4.), format!("fr-card-pop-{user}"), root.friends.card_menu == Some(user), menu));
    }
    with.child(tools.child(more))
}

/// A request's two answers: Accept, and Decline.
fn answer(root: &Root, key: usize, user: i64, busy: bool, cx: &mut Context<Root>) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(4.))
        .child(Button::new(("fr-accept", key), root.tr("fr.accept")).small().disabled(busy).on_click(cx.listener(move |r, _, _, cx| act(r, user, "accept", cx))))
        .child(IconButton::new(("fr-decline", key), "x").size(H_M).disabled(busy).tip(root.tr("fr.decline")).on_click(cx.listener(move |r, _, _, cx| act(r, user, "decline", cx))))
}

/// A friend's Trusted Connection rows in its card's menu: Accept and Ignore when they ask the account to be one, else
/// Remove when they are one, else Add (Roblox sends them a request). Nothing until the list is read.
fn trust_rows(root: &Root, user: i64, key: usize, cx: &mut Context<Root>) -> Vec<AnyElement> {
    let Some((_, Some((on, asks)))) = root.friends.trusted.as_ref().filter(|t| signed(root).is_some_and(|s| s.1 == t.0)) else { return Vec::new() };
    let busy = root.friends.trust_busy.contains(&user);
    let row = |id: &'static str, label: String, what: &'static str| -> AnyElement {
        hot((id, key))
            .h(px(H_M))
            .px(px(10.))
            .rounded(px(R_S))
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(T_M))
            .text_color(c(TEXT_2))
            .when(!busy, |d| d.cursor_pointer())
            .child(icon("shieldCheck", 14., c(MUTED)))
            .child(div().min_w_0().flex_1().truncate().child(label))
            .on_click(cx.listener(move |r, _, _, cx| {
                if !r.friends.trust_busy.contains(&user) {
                    trust_act(r, user, what, cx);
                }
            }))
            .into_any_element()
    };
    if asks.contains(&user) {
        vec![row("fr-m-trust-yes", root.tr("fr.trustedAccept"), "accept-trusted-friend-request"), row("fr-m-trust-no", root.tr("fr.trustedIgnore"), "ignore-trusted-friend-request")]
    } else if on.contains(&user) {
        vec![row("fr-m-trust-off", root.tr("fr.trustedRemove"), "remove-trusted-friend")]
    } else {
        vec![row("fr-m-trust-add", root.tr("fr.trustedAdd"), "send-trusted-friend-request")]
    }
}

/// A group's head with no picture (Requests, Online, Offline): its title and count set as a game's head sets its name,
/// and its note, when it has one, a line under it.
fn text_head(title: String, n: usize, note: Option<String>) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(8.))
                .text_size(px(T_GROUP))
                .line_height(px(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(div().flex_none().text_color(c(TEXT)).child(title))
                .child(div().flex_none().text_color(c(MUTED)).font_weight(FontWeight::NORMAL).font_features(tnum()).child(n.to_string())),
        )
        .children(note.map(|n| facts(vec![(n, None)])))
}
