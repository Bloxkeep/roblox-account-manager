// Profile and Marketplace, as the Roblox app has them, inside Games (its header's switch).
// Profile: the account Friends looks through (the same pick, pages/friends.rs): who it is, its friends and followers,
// its Robux (what only its own sign-in gets) and the communities it is in. Marketplace: Roblox's catalog, its front
// shelf or a search (Enter); an item opens on its page here: what it is, which of the app's accounts own it already
// (Roblox tells that of one account at a time), and Buy for the account whose tab is shown, in two clicks, at the price
// shown (roblox::buy); what Roblox sells another way (a resold Limited, an old kind) opens on roblox.com. And, what
// Roblox has not, New free: the free limiteds still in stock, read again every few seconds while it is shown, each
// with the game that gives it (Open game: that game's page here, to start it with the accounts wanted).
// Asked from here (roblox.rs); the pages on roblox.com are opened by the app (openProfile, openRobloxPage).
use std::collections::HashSet;

use gpui_kit::{prelude::*, *};
use serde_json::json;

use crate::{
    images,
    kit::*,
    pages::{
        avatar::tile_said,
        deco,
        friends,
    },
    roblox::{self, Club, ClubHit, ClubPerms, Free, LimitedDeal, Friend, Offer, Profile, Ware},
    shell::Root,
    theme::*,
};
use super::profile_media::{self, Kind as MediaKind};
use crate::ask::{answer, reply};

struct Follow {
    user: i64,
    on: Option<bool>,
    asked: bool,
    busy: bool,
}

#[derive(Default)]
pub struct Data {
    /// The Roblox user the profile is of, and the profile (None while it loads).
    of: i64,
    pub got: Option<Result<Profile, String>>,
    loading: bool,
    pub(super) song: Option<profile_media::Player>,
    /// The banner picture is being moved (its Move button): where it is held meanwhile, and the grab under way (where
    /// the mouse took it, and where it was held then).
    pub(super) banner_move: bool,
    pub(super) banner_at: Option<[f32; 2]>,
    pub(super) banner_grab: Option<(f32, f32, [f32; 2])>,
    pub(super) song_menu: Option<i64>,
    /// The thought bubble over their picture being written (own profile, kept in Bloxkeep only).
    pub(crate) bubble_edit: bool,
    /// The decorations' panel is open (own profile), and when a click outside last shut it (so the click on its button
    /// that shut it doesn't open it again).
    pub(super) deco_open: bool,
    pub(super) deco_closed: Option<std::time::Instant>,
    /// The tickets (avatar::ticket) of the profile's read and the Marketplace's page under way: an answer with
    /// another is old.
    load_ask: u64,
    page_ask: u64,
    /// The Marketplace: what was asked ("" the front shelf), what it holds so far (None while its first page loads),
    /// the mark for its next page, and whether a page is being read.
    asked: Option<String>,
    wares: Option<Result<Vec<Ware>, String>>,
    next: String,
    /// The Marketplace's page shown (crate::pages::LIST_PAGE tiles each).
    wares_at: usize,
    reading: bool,
    /// The Marketplace's filters (roblox.com's catalog has them): the kind of thing (CATS) and the order (SORTS); the
    /// order's list open, and when a click outside closed it (so a click on its own button only closes it).
    cat: usize,
    sort: usize,
    sort_open: bool,
    sort_closed: Option<std::time::Instant>,
    /// New free, shown in place of the catalog: the free limiteds in stock (None while the first read runs), when
    /// they were read, whether a read is under way, the ones seen on the first read (None before it) and the ones
    /// that came after it, which carry a New mark.
    pub free: bool,
    /// Watching, shown in place of the catalog (itemwatch.rs): the list as last read from disk.
    pub watch_view: bool,
    /// Limited deals, shown in place of the catalog: the Limiteds resold below their RAP or Value (roblox::limited_deals;
    /// None while the first read runs), when they were read, whether a read is under way, and whether the deal is
    /// counted against the Value instead of the RAP.
    pub deals: bool,
    deal_list: Option<Result<Vec<LimitedDeal>, String>>,
    deal_at: Option<std::time::Instant>,
    deal_reading: bool,
    deal_value: bool,
    pub watch: Vec<crate::itemwatch::Watched>,
    frees: Option<Result<Vec<Free>, String>>,
    free_at: Option<std::time::Instant>,
    free_reading: bool,
    free_known: Option<std::collections::HashSet<i64>>,
    free_fresh: std::collections::HashSet<i64>,
    /// A community opened from the profile, shown in its place until Back.
    club: Option<ClubView>,
    leaving_clubs: HashSet<(i64, i64)>,
    /// (community, account) joining now, or waiting their turn in "Join with all".
    joining_clubs: HashSet<(i64, i64)>,
    /// (community, account) whose request to join waits for the community's say.
    sent_clubs: HashSet<(i64, i64)>,
    /// A thing of the Marketplace opened from its tile, shown in the catalog's place until Back.
    item: Option<ItemView>,
    /// The friends, the followers or the followed, opened from their count: which ("friends", "followers",
    /// "followings"), and the people with where each is (None while they load); whose they are (the account's, or the
    /// person's whose profile is open). Shown in the profile's place until Back.
    folk: Option<(&'static str, Option<Result<Vec<Friend>, String>>)>,
    folk_of: i64,
    /// Where the person whose profile is open is now (the line under their name): Roblox's answer, by whom it is of;
    /// when it was asked last, of whom, and whether an ask is under way; when the profile last asked (a look after a
    /// while away asks again). Never asked on a timer: Roblox's live feed pushes where a friend goes (moved).
    whereabouts: Option<(i64, Friend)>,
    where_at: Option<(i64, std::time::Instant)>,
    where_busy: bool,
    where_looked: Option<std::time::Instant>,
    /// Someone else's profile (a friend's, from their card): their Roblox id and the profile (None while it loads).
    /// Shown in the profile's place until Back; read without a sign-in, so it has no Robux and no badges.
    person: Option<(i64, Option<Result<Profile, String>>)>,
    /// Whether the account looked through follows that person: who, Roblox's answer (None until it comes; the button
    /// shows once it has), whether it was asked, and whether a move of the button is under way.
    follow: Option<Follow>,
    /// Whether the account looked through has blocked the person whose profile is open (Roblox's Block on a profile).
    block: Option<Follow>,
    /// Purchases under way and bought, by account (its Roblox id), thing and whether it is a bundle: kept when the thing
    /// is closed (Back), so an answer that comes meanwhile isn't lost and Buy doesn't come back while one is under way.
    buying: Vec<(i64, i64, bool)>,
    bought: Vec<(i64, i64, bool)>,
    /// Whose games made are all shown (See all on their Creations): the shelf shows the first SHELF otherwise.
    made_all: Option<i64>,
    /// The games each user has played, by their Roblox id, as their badges tell (roblox::games_played): the count and
    /// whether all their badges were read; None while counted or when Roblox didn't tell. Counted once a run.
    played: std::collections::HashMap<i64, Option<(i64, bool)>>,
    /// The minutes the account played as Bloxkeep has kept them from Roblox's Screen time (core screen_time.rs), and
    /// the first day kept ("2026-11-25"), by Roblox id: asked each time its own profile is read.
    hours: std::collections::HashMap<i64, (i64, String)>,
}

impl Data {
    pub(super) fn showing_own(&self, user: i64) -> bool {
        self.of == user && self.club.is_none() && self.folk.is_none() && self.person.is_none()
    }
}

/// The thing shown: what its maker sells it for (None while that is asked), the account the rest was asked for (its
/// Roblox id; 0: not asked yet), that account's Robux, the app's accounts that own it (None while asked), and the
/// buying: armed by the first click, under way, and how it ended.
struct ItemView {
    ware: Ware,
    offer: Option<Result<Offer, String>>,
    me: i64,
    robux: Option<i64>,
    owners: Option<Vec<i64>>,
    /// Whether the account whose tab is shown owns it (None while asked): asked alone and first, so Buy needn't wait
    /// for every account's answer (a user waited seconds on "Get for free" with 8 accounts).
    mine: Option<bool>,
    armed: bool,
    busy: bool,
    done: Option<Result<(), String>>,
    /// Try on: the account wearing it, as a picture (None until asked; Err: why not), whether it is being drawn, and
    /// whether the picture shows it on the account (else the thing itself).
    tried: Option<Result<String, String>>,
    trying: bool,
    on_me: bool,
    /// On the Watching list.
    watched: bool,
    /// A resold thing's sales by day (None while asked; Ok(None): it isn't resold), for its price chart.
    resale: Option<Result<Option<roblox::Resale>, String>>,
}

/// The community shown: its id and name (known before it loads), its page (None while it loads), and which of the
/// app's accounts are in it, each with its rank's name (None while that is asked).
struct ClubView {
    id: i64,
    ask: u64,
    name: String,
    got: Option<Result<Club, String>>,
    mine: Option<Vec<(i64, String)>>,
    friends: Option<(i64, Option<Result<Vec<Friend>, String>>)>,
    /// What the account looked through is to it (Roblox's own Join button), for that account.
    me: Option<ClubMe>,
    /// Opened from the Communities list (shown there, beside it), not over the profile.
    listed: bool,
    more: ClubMore,
}

/// What a community's page reads as it is looked at, each part once (None: not asked; Some(None): on its way).
#[derive(Default)]
struct ClubMore {
    /// The page's tab: 0 About, 1 Store, 2 Experiences, 3 Affiliates (Roblox's community page has the same).
    tab: u8,
    /// The members list (Roblox's Members, a role at a time): the role picked (its id; 0 until the page is in), which
    /// page of it is shown (0: the first) and that page with the marks for the pages before and after it.
    role: i64,
    page: usize,
    members: Option<Option<Result<(Vec<Friend>, String, String), String>>>,
    /// The role picker's list is open.
    roles_open: bool,
    store: Option<Option<Result<(Vec<Ware>, String), String>>>,
    store_busy: bool,
    /// The Store's page shown (crate::pages::LIST_PAGE tiles each).
    store_at: usize,
    allies: Option<Option<Result<(Vec<ClubHit>, i64), String>>>,
    /// The signed account's role there and what it may do, for that account.
    perms: Option<(i64, Option<Result<Option<ClubPerms>, String>>)>,
}

/// An account's standing in a community as Roblox's community page shows it to that account: "join", "pending",
/// "member" or "owner" (empty while asked), whether joining needs the owner's yes, whether it is the account's primary
/// community (Make Primary in the page's menu; None while asked), and a change on its way.
struct ClubMe {
    user: i64,
    state: String,
    approval: bool,
    primary: Option<bool>,
    busy: bool,
}

/// The profile's share of Data, which goes away with its account's tab (pages/tabs.rs); the Marketplace's stays, being
/// no account's.
pub type Kept = (i64, Option<Result<Profile, String>>);

impl Data {
    /// Which page stands in the profile's or the Marketplace's place, as a name (shell.rs: a place steps in when what
    /// it shows changes).
    pub fn part(&self) -> String {
        match (&self.club, &self.item, &self.folk) {
            (Some(c), _, _) => format!("club{}", c.id),
            _ if self.person.is_some() => format!("person{}", self.person.as_ref().map(|p| p.0).unwrap_or(0)),
            (_, Some(i), _) => format!("item{}", i.ware.id),
            (_, _, Some(f)) => f.0.to_string(),
            _ => if self.free { "free".into() } else { String::new() },
        }
    }

    pub fn take_profile(&mut self) -> Kept {
        self.loading = false;
        self.folk = None;
        self.person = None;
        (std::mem::take(&mut self.of), self.got.take())
    }

    pub fn put_profile(&mut self, kept: Kept) {
        self.of = kept.0;
        self.got = kept.1;
        self.loading = false;
    }
}

/// A Marketplace tile's picture is about this wide. A tile carries its own padding (the ground that comes up under the
/// mouse), so tiles stand this close and their row is reckoned 6 px wider each side.
const TILE: f32 = 164.;
const SGAP: f32 = 2.;
const GAP: f32 = 14.;
/// How old New free's list may get while it is shown.
const FREE_FRESH: std::time::Duration = std::time::Duration::from_secs(10);
/// Limited deals are read again after this long while shown: Rolimons' feed of the last minutes' price changes (one
/// call; every price is asked of Roblox again only every half hour, roblox::limited_deals).
const DEALS_FRESH: std::time::Duration = std::time::Duration::from_secs(60);
/// A Limited shows in Limited deals from this much below its RAP or Value, Rolimons' Deals page's own first step.
const DEAL_LEAST: i64 = 10;
/// A profile that wasn't asking where its person is this long asks again when it is looked at anew (pages ask each
/// second while they are seen).
const WHERE_LOOK_GAP: std::time::Duration = std::time::Duration::from_secs(3);

// ───────────────────────── profile ─────────────────────────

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
fn ask_where(r: &mut Root, user: i64, cx: &mut Context<Root>) {
    let anew = r.profile.where_looked.is_none_or(|t| t.elapsed() > WHERE_LOOK_GAP);
    r.profile.where_looked = Some(std::time::Instant::now());
    if r.profile.where_busy || (r.profile.where_at.is_some_and(|(u, _)| u == user) && !anew) {
        return;
    }
    let Some((_, _, cookie)) = friends::signed(r).filter(|s| !s.2.is_empty() || cfg!(feature = "shot")) else { return };
    r.profile.where_busy = true;
    r.profile.where_at = Some((user, std::time::Instant::now()));
    let rx = roblox::run(move || roblox::whereabouts(&cookie, user));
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
fn ask_follow(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, me, cookie)) = friends::signed(r).filter(|s| !s.2.is_empty() || cfg!(feature = "shot")) else { return };
    let Some(f) = r.profile.follow.as_mut().filter(|f| !f.asked && f.user != me) else { return };
    f.asked = true;
    let user = f.user;
    let rx = roblox::run(move || roblox::following(&cookie, user));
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
fn ask_block(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, me, cookie)) = friends::signed(r).filter(|s| !s.2.is_empty() || cfg!(feature = "shot")) else { return };
    let Some(f) = r.profile.block.as_mut().filter(|f| !f.asked && f.user != me) else { return };
    f.asked = true;
    let user = f.user;
    let rx = roblox::run(move || roblox::is_blocked(&cookie, user));
    reply(rx, cx, move |r, got, cx| {
        if let (Ok(on), Some(f)) = (got, r.profile.block.as_mut().filter(|f| f.user == user)) {
            f.on = Some(on);
            cx.notify();
        }
    });
}

/// Blocks the person whose profile is open, or unblocks them, after Roblox's own question (its profile asks first too).
fn block_move(r: &mut Root, user: i64, on: bool, name: String, window: &mut Window, cx: &mut Context<Root>) {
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
        let rx = roblox::run(move || roblox::set_blocked(&cookie, user, on));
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
fn follow_move(r: &mut Root, user: i64, on: bool, cx: &mut Context<Root>) {
    let (Some(link), Some((id, _, _))) = (r.link.clone(), friends::signed(r)) else { return };
    let Some(f) = r.profile.follow.as_mut().filter(|f| f.user == user && !f.busy) else { return };
    f.busy = true;
    cx.notify();
    let rx = link.call("friendAct", json!({ "id": id, "userId": user, "act": if on { "follow" } else { "unfollow" } }));
    cx.spawn(async move |this, cx| {
        let got = rx.await.ok().and_then(Result::ok);
        let ok = got.as_ref().and_then(|v| v.get("ok")).and_then(serde_json::Value::as_bool).unwrap_or(false);
        let held = got.as_ref().and_then(|v| v.get("held")).and_then(serde_json::Value::as_bool).unwrap_or(false);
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

fn load(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    r.profile.loading = true;
    let ask = crate::pages::avatar::ticket();
    r.profile.load_ask = ask;
    count_games(r, user, cookie.clone(), cx);
    ask_hours(r, user, cx);
    let rx = roblox::run(move || roblox::profile(&cookie, &cookie, user));
    reply(rx, cx, move |r, got, cx| {
        // Overtaken (another account, or asked again since): dropped.
        if r.profile.load_ask != ask || r.profile.of != user {
            return;
        }
        r.profile.loading = false;
        r.profile.got = Some(got);
        cx.notify();
    });
}

/// Counts the games `user` has played (their badges, read with `cookie` for their own profile: a private inventory
/// answers its owner), once a run, for the badge under their name (pages::medals).
fn count_games(r: &mut Root, user: i64, cookie: String, cx: &mut Context<Root>) {
    if r.profile.played.contains_key(&user) {
        return;
    }
    r.profile.played.insert(user, None);
    let rx = roblox::run(move || roblox::games_played(&cookie, user));
    reply(rx, cx, move |r, got, cx| {
        r.profile.played.insert(user, got.ok());
        cx.notify();
    });
}

/// The hours the account has played, as kept from Roblox's Screen time, for the badge under its name.
fn ask_hours(r: &mut Root, user: i64, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let rx = link.call("screenTime", json!({ "userId": user }));
    cx.spawn(async move |this, cx| {
        let Some(got) = rx.await.ok().and_then(Result::ok) else { return };
        let minutes = got.get("minutes").and_then(serde_json::Value::as_i64).unwrap_or(0);
        let since = got.get("since").and_then(serde_json::Value::as_str).unwrap_or_default().to_string();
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
    r.profile.person = Some((user, None));
    r.profile.follow = Some(Follow { user, on: None, asked: false, busy: false });
    ask_follow(r, cx);
    r.profile.block = Some(Follow { user, on: None, asked: false, busy: false });
    ask_block(r, cx);
    r.games.view = crate::pages::games::View::Profile;
    count_games(r, user, String::new(), cx);
    let viewer = friends::signed(r).map(|s| s.2).unwrap_or_default();
    let rx = roblox::run(move || roblox::profile("", &viewer, user));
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
    r.games.view = crate::pages::games::View::Profile;
}

/// 2006-03-08T… as 08/03/2006.
pub fn day(iso: &str) -> String {
    let d: Vec<&str> = iso.get(..10).unwrap_or_default().split('-').collect();
    if d.len() == 3 { format!("{}/{}/{}", d[2], d[1], d[0]) } else { String::new() }
}

/// Opens the friends, the followers or the followed of `of` (the account whose tab is shown, or the person whose
/// profile is open), in the profile's place: those in a game first, then those online, as Roblox's own list has them.
fn open_folk(r: &mut Root, which: &'static str, of: i64, cx: &mut Context<Root>) {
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
fn where_words(root: &Root, kind: i64, game: &str) -> Option<(String, u32)> {
    match kind {
        2 if !game.is_empty() => Some((crate::pages::home::clean(game), OK)),
        2 => Some((root.tr("chip.ingame"), OK)),
        3 => Some((root.tr("fr.studio"), ONLINE)),
        1 => Some((root.tr("chip.online"), ONLINE)),
        _ => None,
    }
}

/// The followers or the followed: each a card that opens their profile on roblox.com.
fn folk_page(root: &Root, which: &str, got: &Option<Result<Vec<Friend>, String>>, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let inner = width - 2. * (PAGE_X);
    let cols = ((inner + GAP) / (260. + GAP)).floor().max(1.);
    let card_w = ((inner - GAP * (cols - 1.)) / cols).floor();
    let title = root.tr(match which {
        "friends" => "nav.friends",
        "followers" => "pf.followers",
        _ => "pf.following",
    });
    let back = div()
        .flex_none()
        .px(px(PAGE_X))
        .pb(px(14.))
        .flex()
        .items_center()
        .gap(px(14.))
        .child(Button::new("folk-back", root.tr("nav.profile")).icon("chevronLeft").small().on_click(cx.listener(|r, _, _, cx| {
            r.profile.folk = None;
            cx.notify();
        })))
        .child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).child(match got {
            Some(Ok(l)) => format!("{title} ({})", l.len()),
            _ => title,
        }));
    let body: AnyElement = match got {
        None => empty_note(root.tr("av.reading")).into_any_element(),
        Some(Err(why)) => empty_note(root.i18n.tv("in.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])).into_any_element(),
        Some(Ok(l)) if l.is_empty() => empty_note(root.tr("pf.nobody")).into_any_element(),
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
                                            .gap(px(5.))
                                            .when_some(game_pic, |d, p| d.child(img(p).size(px(14.)).flex_none().rounded(px(3.))))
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
    div().flex_1().min_h_0().flex().flex_col().child(back).child(body).into_any_element()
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
    let users: Vec<i64> = r.accounts().iter().filter_map(|a| a["userId"].as_i64().filter(|u| *u > 0)).collect();
    let rx = roblox::run(move || roblox::club(id));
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
        let (rest, mine) = (roblox::run(move || roblox::club_rest(id)), roblox::run(move || roblox::club_mine(id, &users)));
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
fn club_more(r: &mut Root, cx: &mut Context<Root>) {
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
        let rx = roblox::run(move || roblox::club_perms(id, &cookie));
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
    if want_allies {
        if let Some(v) = r.profile.club.as_mut() {
            v.more.allies = Some(None);
        }
        let rx = roblox::run(move || roblox::club_allies(id));
        reply(rx, cx, move |r, got, cx| {
            if let Some(v) = r.profile.club.as_mut().filter(|c| c.ask == ask) {
                v.more.allies = Some(Some(got));
                cx.notify();
            }
        });
    }
}

/// A page of the picked role's members: `cursor` Roblox's mark for it (empty: the first), `page` its number.
fn ask_members(r: &mut Root, cursor: String, page: usize, cx: &mut Context<Root>) {
    let cookie = friends::signed(r).map(|(_, _, k)| k).unwrap_or_default();
    let Some(v) = r.profile.club.as_mut() else { return };
    let (id, ask, role) = (v.id, v.ask, v.more.role);
    v.more.members = Some(None);
    v.more.page = page;
    let rx = roblox::run(move || roblox::club_members(id, role, &cursor, &cookie));
    reply(rx, cx, move |r, got, cx| {
        if let Some(v) = r.profile.club.as_mut().filter(|c| c.ask == ask && c.more.role == role && c.more.page == page) {
            v.more.members = Some(Some(got));
            cx.notify();
        }
    });
}

/// The Store's next page (its first while nothing of it is in).
fn store_page(r: &mut Root, cx: &mut Context<Root>) {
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
    let rx = roblox::run(move || roblox::club_store(id, &cursor));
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
fn club_tab(r: &mut Root, tab: u8, cx: &mut Context<Root>) {
    if let Some(v) = r.profile.club.as_mut() {
        v.more.tab = tab;
        v.more.roles_open = false;
    }
    club_more(r, cx);
    cx.notify();
}

/// Asks, once for each account looked through, what that account is to the community open (member, a request
/// waiting, free to join) and whether it is its primary one.
fn ask_club_me(r: &mut Root, cx: &mut Context<Root>) {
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
        let rx = link.call("gameCommunity", json!({ "id": app, "groupId": id, "action": "" }));
        answer(rx, cx, move |r, result, cx| {
            let Some(m) = r.profile.club.as_mut().filter(|c| c.ask == ask).and_then(|c| c.me.as_mut().filter(|m| m.user == user)) else { return };
            if let Ok(Ok(v)) = result {
                m.state = v["state"].as_str().unwrap_or_default().to_string();
                m.approval = v["approval"] == true;
                cx.notify();
            }
        });
    }
    let rx = roblox::run(move || roblox::primary_club(user));
    reply(rx, cx, move |r, got, cx| {
        let Some(m) = r.profile.club.as_mut().filter(|c| c.ask == ask).and_then(|c| c.me.as_mut().filter(|m| m.user == user)) else { return };
        if let Ok(p) = got {
            m.primary = Some(p == Some(id));
            cx.notify();
        }
    });
}

/// Joins the community open with the account looked through (or asks to, where its owner says yes first), as
/// Roblox's Join Community button does.
fn join_club(r: &mut Root, cx: &mut Context<Root>) {
    let Some((app, user, _)) = friends::signed(r) else { return };
    let Some(link) = r.link.clone() else { return };
    let Some(view) = r.profile.club.as_mut() else { return };
    let (id, ask) = (view.id, view.ask);
    let Some(m) = view.me.as_mut().filter(|m| m.user == user && !m.busy && m.state == "join") else { return };
    m.busy = true;
    cx.notify();
    let users: Vec<i64> = r.accounts().iter().filter_map(|a| a["userId"].as_i64().filter(|u| *u > 0)).collect();
    let rx = link.call("gameCommunity", json!({ "id": app, "groupId": id, "action": "join" }));
    answer(rx, cx, move |r, result, cx| {
        let Some(view) = r.profile.club.as_mut().filter(|c| c.ask == ask) else { return };
        if let Some(m) = view.me.as_mut().filter(|m| m.user == user) {
            m.busy = false;
            if let Ok(Ok(v)) = &result {
                m.state = v["state"].as_str().unwrap_or_default().to_string();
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
            let rx = roblox::run(move || roblox::club_mine(id, &users));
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
fn primary_move(r: &mut Root, on: bool, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let Some(view) = r.profile.club.as_mut() else { return };
    let (id, ask) = (view.id, view.ask);
    let Some(m) = view.me.as_mut().filter(|m| m.user == user && !m.busy) else { return };
    m.busy = true;
    cx.notify();
    let rx = roblox::run(move || roblox::set_primary_club(&cookie, on.then_some(id)));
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
fn club_actions(root: &Root, view: &ClubView, cx: &mut Context<Root>) -> Option<Div> {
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
fn club_cards(root: &Root, hits: &[roblox::ClubHit], inner: f32, listed: bool, cx: &mut Context<Root>) -> Div {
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
                            .gap(px(5.))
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

fn ask_club_friends(root: &mut Root, cx: &mut Context<Root>) {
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
    let rx = roblox::run(move || roblox::club_friends(id, user, &cookie));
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
fn join_clubs(root: &mut Root, id: i64, queue: Vec<(String, i64)>, cx: &mut Context<Root>) {
    let queue: Vec<(String, i64)> = queue.into_iter().filter(|(_, user)| !root.profile.joining_clubs.contains(&(id, *user))).collect();
    if queue.is_empty() || root.link.is_none() {
        return;
    }
    root.profile.joining_clubs.extend(queue.iter().map(|(_, user)| (id, *user)));
    join_next(root, id, queue.into(), cx);
    cx.notify();
}

fn join_next(root: &mut Root, id: i64, mut queue: std::collections::VecDeque<(String, i64)>, cx: &mut Context<Root>) {
    let Some(link) = root.link.clone() else { return };
    let Some((account, user)) = queue.pop_front() else { return };
    let rx = link.call("gameCommunity", json!({ "id": account, "groupId": id, "action": "join" }));
    answer(rx, cx, move |r, result, cx| {
        r.profile.joining_clubs.remove(&(id, user));
        let state = match &result {
            Ok(Ok(v)) => v["state"].as_str().unwrap_or_default().to_string(),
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
            let users: Vec<i64> = r.accounts().iter().filter_map(|a| a["userId"].as_i64().filter(|u| *u > 0)).collect();
            let rx = roblox::run(move || roblox::club_mine(id, &users));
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

fn leave_club(root: &mut Root, id: i64, user: i64, account: &str, cx: &mut Context<Root>) {
    let Some(link) = root.link.clone() else { return };
    if !root.profile.leaving_clubs.insert((id, user)) {
        return;
    }
    let rx = link.call("gameCommunity", json!({ "id": account, "groupId": id, "action": "leave" }));
    answer(rx, cx, move |r, result, cx| {
        r.profile.leaving_clubs.remove(&(id, user));
        match result {
            Ok(Ok(data)) if matches!(data["state"].as_str(), Some("join" | "pending")) => {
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

fn club_friends(root: &Root, view: &ClubView, cx: &mut Context<Root>) -> Option<Div> {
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
fn letter_colour(place: i64) -> u32 {
    const COLORS: [u32; 8] = [0x2563eb, 0x15803d, 0xb45309, 0x4f46e5, 0x7c3aed, 0x0e7490, 0xbe185d, 0x0f766e];
    let mut h = place.unsigned_abs().wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h ^= h >> 29;
    COLORS[(h % 8) as usize]
}

/// Games as a board of their wide pictures (the Games tab's board, games.rs): the picture, the name, how often it was
/// played. A press opens the game's page here. `inner` is the width the board has.
fn game_tiles(root: &Root, games: &[roblox::ClubGame], inner: f32, key: &'static str, cx: &mut Context<Root>) -> Vec<AnyElement> {
    game_board(root, games, inner, key, false, cx)
}

/// `game_tiles`; `locked`: games that aren't public (a community's private ones), each with a lock on its picture and
/// no press (they have no game page to open).
fn game_board(root: &Root, games: &[roblox::ClubGame], inner: f32, key: &'static str, locked: bool, cx: &mut Context<Root>) -> Vec<AnyElement> {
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
                .map(|d| if locked {
                    d.tones(ca(WHITE, 0.), ca(WHITE, 0.))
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
                            d.child(div().absolute().top(px(8.)).left(px(8.)).size(px(26.)).rounded(px(R_M)).bg(c(PANEL)).border_1().border_color(c(LINE)).flex().items_center().justify_center().child(icon("lock", 13., c(TEXT_2))))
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
fn club_page(root: &Root, view: &ClubView, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let id = view.id;
    let inner = width - 2. * (PAGE_X);
    let club = match &view.got {
        None => return waiting_page(inner, (inner * 456. / 1440.).round().min(260.) + 104.),
        Some(Err(why)) => return div().flex_1().flex().flex_col().child(empty_note(root.i18n.tv("club.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]))).into_any_element(),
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
        .child(IconButton::new("club-open", "external").size(34.).tip(root.tr("shop.open")).on_click(cx.listener(move |r, _, _, _| r.send("openRobloxPage", json!({ "kind": "group", "id": id })))));
    let who = surface()
        .overflow_hidden()
        .flex()
        .flex_col()
        .when(has_cover, |d| {
            d.child(div().w_full().h(px(cover_h)).flex_none().overflow_hidden().bg(c(RAISED_2)).when_some(cover, |d, (src, key)| d.child(fade_in(img(src).size_full().object_fit(ObjectFit::Cover), &key))))
        })
        .child(head);

    // The tabs, as Roblox's page has them.
    let tabs = div().flex().flex_wrap().gap(px(6.)).children(
        [("club.tab.about", None), ("club.tab.store", None), ("club.tab.games", Some(club.games.len() + club.hidden.len())), ("club.tab.allies", match &more.allies {
            Some(Some(Ok((_, n)))) => Some(*n as usize),
            _ => None,
        })]
        .into_iter()
        .enumerate()
        .map(|(i, (key, count))| {
            let on = more.tab as usize == i;
            // (The game page's tabs: the one shown a yellow ring on a faint yellow ground.)
            let base = hot(("club-tab", i)).h(px(TOOL_H)).px(px(12.)).flex().flex_none().items_center().gap(px(8.)).rounded(px(R_M)).border_1().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).cursor_pointer();
            let base = if on { base.tones(ca(FACE, 0.10), ca(FACE, 0.14)).edge(c(FACE), c(FACE)).text_color(c(TEXT)) } else { base.tones(ca(WHITE, 0.), ca(WHITE, 0.06)).edge(ca(WHITE, 0.), ca(WHITE, 0.)).text_color(c(TEXT_2)) };
            base.child(root.tr(key))
                .when_some(count.filter(|n| *n > 0), |d, n| d.child(div().font_features(tnum()).opacity(0.6).child(thousands(n as i64))))
                .on_click(cx.listener(move |r, _, _, cx| club_tab(r, i as u8, cx)))
        }),
    );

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
fn club_about(root: &Root, view: &ClubView, club: &Club, inner: f32, cx: &mut Context<Root>) -> Vec<AnyElement> {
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
            .when(!club.shout.is_empty(), |d| d.child(div().px(px(12.)).py(px(9.)).rounded(px(R_M)).bg(c(INSET)).text_size(px(T_M)).text_color(c(TEXT)).line_height(px(20.)).child(club.shout.clone())))
            .into_any_element(),
    );
    if !club.roles.is_empty() {
        out.push(club_members(root, &view.more, club, inner, cx));
    }
    out.extend(club_role(root, &view.more, inner).map(|e| crate::kit::arrive("pf-club-role", e).into_any_element()));

    let mine: AnyElement = match &view.mine {
        None => div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("av.reading")).into_any_element(),
        Some(l) if l.is_empty() => div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("club.mineNone")).into_any_element(),
        Some(l) => div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(l.iter().filter_map(|&(user, ref role)| {
                let account = root.accounts().iter().find(|a| a["userId"].as_i64() == Some(user))?;
                let name = super::accounts::label(account);
                let id_in_app = super::accounts::id_of(account);
                let can_leave = root.link.is_some()
                    && super::tabs::can_open_account(account)
                    && account["realm"].as_str().unwrap_or_default().is_empty()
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
                    .child(super::accounts::avatar(account, 24., RAISED, cx))
                    .child(div().text_size(px(T_M)).font_weight(FontWeight::MEDIUM).child(name))
                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(role.clone()))
                    .when_some(action, |d, b| d.child(b)))
            }))
            .into_any_element(),
    };
    // The accounts not in it yet (signed in to roblox.com), each with Join, and all of them at once.
    let outside: Vec<&serde_json::Value> = match &view.mine {
        Some(l) => friends::able_ref(root)
            .into_iter()
            .filter(|a| {
                let user = a["userId"].as_i64().unwrap_or(0);
                !l.iter().any(|(u, _)| *u == user) && club.owner_id != user && super::tabs::can_open_account(a)
            })
            .collect(),
        None => Vec::new(),
    };
    let free: Vec<(String, i64)> = outside
        .iter()
        .map(|a| (super::accounts::id_of(a), a["userId"].as_i64().unwrap_or(0)))
        .filter(|(_, user)| !root.profile.sent_clubs.contains(&(id, *user)) && !root.profile.joining_clubs.contains(&(id, *user)))
        .collect();
    let joining_any = outside.iter().any(|a| root.profile.joining_clubs.contains(&(id, a["userId"].as_i64().unwrap_or(0))));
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
            let user = account["userId"].as_i64().unwrap_or(0);
            let name = super::accounts::label(account);
            let id_in_app = super::accounts::id_of(account);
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
                .child(super::accounts::avatar(account, 24., RAISED, cx))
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
fn club_block() -> Div {
    surface().p(px(16.)).flex().flex_col().gap(px(12.))
}

fn club_title(words: String) -> Div {
    div().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).child(words)
}

/// Roblox's Members, as its page has them: the title with how many are in it, the role picked (a list of the roles,
/// each with how many hold it) and which ten of how many are shown, a row of ten faces (a press opens their profile),
/// and the page's number between the pages before and after.
fn club_members(root: &Root, more: &ClubMore, club: &Club, inner: f32, cx: &mut Context<Root>) -> AnyElement {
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
    if super::accounts::pop_alive("club-role", open) {
        let mut rows = div().id("club-role-list").max_h(px(300.)).overflow_y_scroll().flex().flex_col();
        for (i, x) in club.roles.iter().enumerate() {
            let (on, rid) = (Some(x.id) == role.map(|r| r.id), x.id);
            rows = rows.child(
                menu_row(("club-role-row", i))
                    .flex_none()
                    .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                    .child(div().min_w_0().flex_1().truncate().child(x.name.clone()))
                    .child(div().flex_none().text_size(px(T_S)).text_color(c(MUTED)).font_features(tnum()).child(thousands(x.members)))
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
            .rounded(px(R_M))
            .bg(c(RAISED))
            .border_1()
            .border_color(c(LINE))
            .shadow_lg()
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
        Some(Err(why)) => div().h(px(104.)).flex().child(empty_note(root.i18n.tv("club.membersFailed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]))).into_any_element(),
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
                    hot(("club-member", n))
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

/// Your Role & Permissions: the signed account's role in the community, then each of its permissions there in columns
/// by part (a tick or a cross), as Roblox's API lists them for that role. Nothing when it isn't in it (or it couldn't be
/// read).
fn club_role(root: &Root, more: &ClubMore, inner: f32) -> Option<AnyElement> {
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
                    .child(icon(if *on { "check" } else { "x" }, 12., if *on { c(OK) } else { c(BAD) }))
                    .child(div().min_w_0().truncate().child(root.tr(&format!("club.p.{name}"))))
            }))
    }));
    Some(club_block().child(head).child(parts).into_any_element())
}

/// The Store tab: what the community sells, as the Marketplace's tiles (a press opens it there), and Show more while
/// Roblox has another page.
fn club_store(root: &Root, more: &ClubMore, inner: f32, cx: &mut Context<Root>) -> AnyElement {
    match more.store.as_ref().and_then(|s| s.as_ref()) {
        None => {
            let (cols, tile_w) = ware_fit(inner);
            waiting_tiles(cols as usize, tile_w - 12., 14.)
        }
        Some(Err(why)) => div().h(px(160.)).flex().child(empty_note(root.i18n.tv("club.storeFailed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]))).into_any_element(),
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
fn club_games(root: &Root, club: &Club, inner: f32, cx: &mut Context<Root>) -> Vec<AnyElement> {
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
fn club_allies(root: &Root, more: &ClubMore, listed: bool, inner: f32, cx: &mut Context<Root>) -> AnyElement {
    match more.allies.as_ref().and_then(|s| s.as_ref()) {
        None => waiting_rows(2, ((inner - GRID_GAP) / 2.).floor(), 84., GRID_GAP),
        Some(Err(why)) => div().h(px(160.)).flex().child(empty_note(root.i18n.tv("club.alliesFailed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]))).into_any_element(),
        Some(Ok((list, _))) if list.is_empty() => div().h(px(160.)).flex().child(empty_note(root.tr("club.alliesNone"))).into_any_element(),
        Some(Ok((list, _))) => club_cards(root, list, inner, listed, cx).into_any_element(),
    }
}

pub fn profile(root: &Root, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let pf = &root.profile;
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
        .when(pf.person.is_some() || over.is_some(), |d| {
            d.child(Button::new("pf-back", root.tr("wiki.back")).icon("chevronLeft").small().on_click(cx.listener(|r, _, _, cx| {
                // (The community first: it may have been opened from the person's page.)
                if r.profile.club.as_ref().is_some_and(|c| !c.listed) {
                    r.profile.club = None;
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
        .when(viewer.is_some() && over.is_none() && pf.folk.is_none() && pf.person.is_none(), |d| {
            d.child(IconButton::new("pf-refresh", "refresh").size(34.).busy(pf.loading).tip(root.tr("fr.refresh")).on_click(cx.listener(|r, _, _, cx| r.again(cx, |r| (r.profile.loading, &mut r.profile.got), load))))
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
        .when((matches!(pf.got, Some(Ok(_))) || matches!(pf.person, Some((_, Some(Ok(_)))))) && over.is_none() && pf.folk.is_none(), |d| {
            d.child(IconButton::new("pf-open", "external").size(34.).tip(root.tr("shop.open")).on_click(cx.listener(move |r, _, _, _| r.send("openProfile", json!({ "userId": user })))))
        });

    let body: AnyElement = if let Some(view) = over {
        club_page(root, view, width, cx)
    } else if let Some((which, got)) = &pf.folk {
        folk_page(root, which, got, width, cx)
    } else if let Some((_, got)) = &pf.person {
        let content = match got {
            None => waiting_page(width - 2. * PAGE_X, ((width - 2. * PAGE_X) * 0.25).clamp(162., 290.) + 96.),
            Some(Err(why)) => empty_note(root.i18n.tv("pf.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])).into_any_element(),
            Some(Ok(p)) => filled(root, p, user, width, false, cx).into_any_element(),
        };
        div().flex_1().min_h_0().flex().flex_col().child(content).into_any_element()
    } else if able.is_empty() || friends::nobody(root) {
        friends::need_account(root, "pf-add-acc", "pf.noAccount", "user", cx)
    } else {
        match &pf.got {
            None => waiting_page(width - 2. * PAGE_X, ((width - 2. * PAGE_X) * 0.25).clamp(162., 290.) + 96.),
            Some(Err(why)) => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(14.))
                .child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.i18n.tv("pf.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])))
                .child(Button::new("pf-retry", root.tr("fr.retry")).icon("refresh").on_click(cx.listener(|r, _, _, cx| r.again(cx, |r| (r.profile.loading, &mut r.profile.got), load))))
                .into_any_element(),
            Some(Ok(p)) => filled(root, p, pf.of, width, true, cx).into_any_element(),
        }
    };
    shell.child(header).child(body)
}

/// Where the profile's user is now, under their name: in a game (its icon and name, which opens its page here), online
/// or in Studio; offline when Roblox says so. The account's own is what the app keeps of it (its Accounts card's);
/// a person's is asked of Roblox while their profile is shown. Nothing while it isn't known.
fn here_line(root: &Root, user: i64, own: bool, cx: &mut Context<Root>) -> Option<AnyElement> {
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
                    .when_some(pic, |d, p| d.child(img(p).size(px(20.)).flex_none().rounded(px(5.))))
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).text_color(c(TEXT)).child(words)),
            )
            .into_any_element(),
    )
}

/// A profile: the account's own (`own`: its Robux shows), or someone else's.
fn filled(root: &Root, p: &Profile, user: i64, width: f32, own: bool, cx: &mut Context<Root>) -> impl IntoElement {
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
    // Moving with their song (own profile, its pulse on, motion not turned down in Windows): beat.rs reads the song's
    // sound only while this is drawn and a song plays.
    let power = if own && !cx.reduce_motion() { deco::power(deco::pulse(user)) } else { 0. };
    let beat_now = (power > 0.).then(|| profile_media::playing_now(root, user, cx)).flatten().map(|(src, hex)| (crate::beat::listen(src), hex, power));
    // With the bass: the banner's picture leans in (drawn a little larger than the banner) and everything shakes, and
    // the profile's picture swells.
    let (sx, sy) = beat_now.map_or((0., 0.), |(b, _, power)| deco::shake(b.punch, power));
    let shake = beat_now.map(|(b, _, power)| (5. + 16. * b.punch * power, sx, sy));
    let grow = beat_now.map_or(0., |(b, _, power)| avatar_size * 0.14 * b.punch * power);
    let flash = beat_now.map_or(0., |(b, _, power)| deco::picture_flash(b, power));
    let shaken = move |el: AnyElement| match shake {
        Some((z, sx, sy)) => div().absolute().left(px(-z + sx)).right(px(-z - sx)).top(px(-z * 0.6 + sy)).bottom(px(-z * 0.6 - sy)).child(el).into_any_element(),
        None => el,
    };
    #[cfg(feature = "shot")]
    let deco_open = own && (root.profile.deco_open || std::env::var("BLOXKEEP_SHOT_DECO_OPEN").is_ok());
    #[cfg(not(feature = "shot"))]
    let deco_open = own && root.profile.deco_open;
    let local_banner = own.then(|| profile_media::path(MediaKind::Banner, user)).flatten();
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
    let banner = local_banner.as_deref().filter(|path| std::path::Path::new(path).is_file()).map(str::to_string)
        .or_else(|| p.favs.iter().chain(p.made.iter()).find(|g| !g.cover.is_empty()).map(|g| g.cover.clone()))
        .or_else(|| crate::pages::home::wash(root, cx).map(|(u, _)| u));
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
    let tiles: Vec<(String, i64)> = if own_banner {
        Vec::new()
    } else {
        p.banner.iter().enumerate().map(|(i, u)| (u.clone(), p.banner_assets.get(i).copied().unwrap_or(0))).collect()
    };
    // The avatar background they put on in Roblox, their whole avatar standing on it as their Roblox profile shows
    // them: the first of the pictures, at its own size like the others (it is 768×432 at most).
    let backdrop = (!own_banner && !p.backdrop.is_empty()).then(|| (p.backdrop.clone(), p.stand.clone()));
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
                        div().flex().items_center().gap(px(10.)).pl(px(12.)).pr(px(6.)).py(px(6.)).rounded(px(R_M)).bg(ca(GROUND, 0.78)).text_size(px(T_S)).text_color(on_picture(0.92))
                            .child(icon("grip", 14., on_picture(0.92)))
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
            .when(deco_theme != "none", |d| d.child(deco::theme("pf-deco-banner", deco_theme, 0.)))
            .when_some(beat_now, |d, (b, hex, power)| d.child(deco::pulse_banner(b, hex, power, (22. + avatar_size / 2. + sx, banner_h - avatar_size * 0.1 + sy), (avatar_size + grow) / 2.)))
            .when(beat_now.is_some(), |d| d.child(deco::clock("pf-deco-clock")))
            .when(own, |d| d.child(div().absolute().right(px(12.)).top(px(12.)).flex().gap(px(6.))
                .when(can_move && !moving, |d| d.child(IconButton::new("pf-move-banner", "grip").glass().tip(root.tr("pf.media.move"))
                    .on_click(cx.listener(move |r, _, _, cx| { r.profile.banner_move = true; cx.notify(); }))))
                .when(local_banner.is_some(), |d| d.child(IconButton::new("pf-default-cover", "refresh").glass().tip(root.tr("pf.media.coverReset"))
                    .on_click(cx.listener(move |_, _, _, cx| { profile_media::clear(MediaKind::Banner, user); cx.notify(); }))))
                .child(IconButton::new("pf-bubble", "message").glass().tip(root.tr("pf.bubble.tip"))
                    .on_click(cx.listener(move |r, _, window, cx| edit_bubble(r, user, window, cx))))
                .child(deco_button(root, user, deco_open, (!p.framed.is_empty()).then(|| p.framed.clone()), cx))
                .when(face_set, |d| d.child(IconButton::new("pf-face-reset", "x").glass().tip(root.tr("pf.media.faceReset"))
                    .on_click(cx.listener(move |_, _, _, cx| { profile_media::clear(MediaKind::Face, user); cx.notify(); }))))
                .child(IconButton::new("pf-pick-face", "user").glass().tip(root.tr("pf.media.face"))
                    .on_click(cx.listener(move |r, _, _, cx| profile_media::choose(r, MediaKind::Face, user, cx))))
                .child(IconButton::new("pf-pick-banner", "image").glass().tip(root.tr("pf.media.banner"))
                    .on_click(cx.listener(move |r, _, _, cx| profile_media::choose(r, MediaKind::Banner, user, cx)))))))
        // (The song's rings under the name and the rest, which stay readable over them.)
        .when_some(beat_now, |d, (b, hex, power)| d.child(pulse_box(b, hex, power, banner_h, avatar_size, grow, (sx, sy))))
        .child(
            div()
                .pl(px(24. + avatar_size + 20.))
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
        .when(deco_ring != "none", |d| d.child(ring_box(deco_ring, banner_h, avatar_size, false, (sx, sy))))
        .child(
            div()
                .absolute()
                .left(px(22. - grow / 2. + sx))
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
        .when(deco_ring != "none", |d| d.child(ring_box(deco_ring, banner_h, avatar_size, true, (sx, sy))))
        .children(bubble(root, user, own, banner_h, avatar_size, cx));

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

// ───────────────────────── Marketplace ─────────────────────────

/// The front shelf when nothing was asked yet.
/// The song round the picture, behind it, in the ring's box.
fn pulse_box(b: crate::beat::Beat, hex: u32, power: f32, banner_h: f32, avatar_size: f32, grow: f32, at: (f32, f32)) -> AnyElement {
    let room = avatar_size * 0.6;
    div()
        .absolute()
        .left(px(22. - room + at.0))
        .top(px(banner_h - avatar_size * 0.60 - room + at.1))
        .size(px(avatar_size + room * 2.))
        .child(deco::pulse_ring(b, hex, power, (avatar_size + grow) / 2.))
        .into_any_element()
}

/// A ring's part (behind the picture or over it) in a box round the picture, roomy enough for what flies round it.
fn ring_box(id: &'static str, banner_h: f32, avatar_size: f32, front: bool, at: (f32, f32)) -> AnyElement {
    let room = avatar_size * 0.6;
    div()
        .absolute()
        .left(px(22. - room + at.0))
        .top(px(banner_h - avatar_size * 0.60 - room + at.1))
        .size(px(avatar_size + room * 2.))
        .child(deco::ring(id, avatar_size / 2., front))
        .into_any_element()
}

/// The decorations' button on the banner and its panel (a user's approved mock-up): the banner's theme (each one
/// playing in its tile), the ring round the picture, and following the season. A theme picked brings its ring; a pick
/// by hand stops following the season.
fn deco_button(root: &Root, user: i64, open: bool, framed: Option<String>, cx: &mut Context<Root>) -> AnyElement {
    let picked = deco::pick(user);
    // (Wearing a Roblox frame and never having picked: the Roblox one is what shows.)
    let ring_now = if picked.ring == "none" && framed.is_some() && !deco::chosen(user) { "roblox" } else { picked.ring };
    let title = |key: &str| div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).mb(px(8.)).child(root.tr(key));
    let line = || div().h(px(1.)).bg(c(LINE)).my(px(12.));
    let themes: Vec<AnyElement> = deco::THEMES.iter().enumerate().map(|(i, &(id, ring))| {
        let on = picked.theme == id && !picked.season;
        div()
            .id(("pf-deco-theme", i))
            .w(px(100.))
            .p(px(4.))
            .pb(px(6.))
            .rounded(px(R_M))
            .border_1()
            .border_color(if on { c(FACE) } else { ca(FACE, 0.) })
            .bg(if on { ca(FACE, 0.08) } else { ca(WHITE, 0.04) })
            .hover(|d| d.bg(ca(WHITE, 0.08)))
            .cursor_pointer()
            .child(div().relative().w_full().h(px(50.)).rounded(px(R_S)).overflow_hidden().bg(rgb(0x221d29)).child(deco::theme(format!("pf-deco-mini-{id}"), id, 0.36)))
            .child(div().mt(px(6.)).mx(px(2.)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).truncate().child(root.tr(&format!("pf.deco.t.{id}"))))
            .on_click(cx.listener(move |_, _, _, cx| {
                deco::keep(user, deco::Pick { theme: id, ring, season: false });
                cx.notify();
            }))
            .into_any_element()
    }).collect();
    // (Roblox's frame is offered only to an account that wears one: its own picture with the frame in it.)
    let rings: Vec<AnyElement> = deco::RINGS.iter().enumerate().filter(|(_, id)| **id != "roblox" || framed.is_some()).map(|(i, &id)| {
        let on = ring_now == id && !picked.season;
        let tile = match (&framed, id) {
            (Some(u), "roblox") => div().relative().size(px(46.)).children(images::pic_pair(u, 46., 46., cx).map(|(src, _)| img(src).size_full().rounded_full().object_fit(ObjectFit::Cover))),
            _ => div().relative().size(px(46.)).child(deco::ring_tile(id)),
        };
        div()
            .id(("pf-deco-ring", i))
            .w(px(56.))
            .py(px(5.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.))
            .rounded(px(R_M))
            .border_1()
            .border_color(if on { c(FACE) } else { ca(FACE, 0.) })
            .bg(if on { ca(FACE, 0.08) } else { ca(WHITE, 0.) })
            .hover(|d| d.bg(ca(WHITE, 0.06)))
            .cursor_pointer()
            .child(tile)
            .child(div().text_size(px(11.)).text_color(c(if on { TEXT } else { MUTED })).truncate().child(root.tr(&format!("pf.deco.r.{id}"))))
            .on_click(cx.listener(move |_, _, _, cx| {
                deco::keep(user, deco::Pick { ring: id, season: false, ..deco::pick(user) });
                cx.notify();
            }))
            .into_any_element()
    }).collect();
    let menu = div()
        .id("pf-deco-menu")
        .occlude()
        .w(px(560.))
        .px(px(16.))
        .pt(px(14.))
        .pb(px(16.))
        .rounded(px(R_PANEL))
        .bg(c(RAISED_2))
        .border_1()
        .border_color(ca(WHITE, 0.1))
        .shadow_lg()
        .on_mouse_down_out(cx.listener(|r, _, _, cx| {
            if r.profile.deco_open {
                r.profile.deco_open = false;
                r.profile.deco_closed = Some(std::time::Instant::now());
                cx.notify();
            }
        }))
        .child(title("pf.deco.themes"))
        .child(div().flex().flex_wrap().gap(px(7.)).children(themes))
        .child(line())
        .child(title("pf.deco.rings"))
        .child(div().flex().flex_wrap().gap(px(2.)).children(rings))
        .child(line())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(T_M)).child(root.tr("pf.deco.season")))
                        .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("pf.deco.seasonSub"))),
                )
                .child(Switch::new("pf-deco-season", picked.season).on_toggle(move |on, _, cx| {
                    deco::keep(user, deco::Pick { season: *on, ..deco::pick(user) });
                    cx.refresh_windows();
                })),
        )
        .child(line())
        // Moving with the song: off, or how strongly.
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(T_M)).child(root.tr("pf.deco.pulse")))
                        .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("pf.deco.pulseSub"))),
                )
                .child(deco::PULSES.iter().fold(Segmented::new("pf-deco-pulse", deco::pulse(user)), |s, &v| s.item(v, root.tr(&format!("pf.deco.pulse.{v}"))))
                    .on_select(move |v, _, cx| {
                        deco::keep_pulse(user, v);
                        cx.refresh_windows();
                    })),
        );
    div()
        .relative()
        .child(IconButton::new("pf-deco", "palette").glass().on(open).tip(root.tr("pf.deco.tip")).on_click(cx.listener(|r, _, _, cx| {
            // (The click outside that shut it was this one.)
            if r.profile.deco_closed.is_some_and(|t| t.elapsed().as_millis() < 300) {
                return;
            }
            r.profile.deco_open = !r.profile.deco_open;
            cx.notify();
        })))
        .child(popup(PopAt::BelowRight(40.), "pf-deco-pop", open, menu))
        .into_any_element()
}

/// Their thought bubble's words (kept in Bloxkeep, never sent to Roblox).
fn bubble_of(user: i64) -> String {
    #[cfg(feature = "shot")]
    if let Ok(t) = std::env::var("BLOXKEEP_SHOT_BUBBLE") {
        return t;
    }
    crate::prefs::get(&format!("profileBubble:{user}")).and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

fn edit_bubble(r: &mut Root, user: i64, window: &mut Window, cx: &mut Context<Root>) {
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
    cx.notify();
}

thread_local! {
    /// Banner pictures as uploaded, by id: their file once fetched (None while it comes, or when it can't be had).
    static UPLOADED: std::cell::RefCell<std::collections::HashMap<i64, Option<String>>> = Default::default();
    /// When each was first drawn, for the smaller one under it to go once it has faded in.
    static SHARP_SINCE: std::cell::RefCell<std::collections::HashMap<i64, std::time::Instant>> = Default::default();
}

/// A banner picture as it was uploaded (1024×576, roblox::uploaded_picture) once it is on this PC, asked for the
/// first time it is wanted; None meanwhile (the 768×432 one shows) or when Roblox names none.
fn uploaded(asset: i64, cx: &mut Context<Root>) -> Option<String> {
    if asset <= 0 {
        return None;
    }
    if let Some(known) = UPLOADED.with(|u| u.borrow().get(&asset).cloned()) {
        return known;
    }
    UPLOADED.with(|u| u.borrow_mut().insert(asset, None));
    let dir = images::kept_dir("banners");
    let rx = crate::roblox::run(move || crate::roblox::uploaded_picture(asset, &dir));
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
fn bubble(root: &Root, user: i64, own: bool, banner_h: f32, avatar_size: f32, cx: &mut Context<Root>) -> Option<AnyElement> {
    let editing = own && root.profile.bubble_edit;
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
        pill.w(px(300.)).flex().items_center().gap(px(6.)).child(div().flex_1().min_w_0().child(gpui_kit::component::input::Input::new(&root.pf_bubble).appearance(false).px_0())).child(
            IconButton::new("pf-bubble-save", "check").size(24.).tip(root.tr("pf.bubble.save")).on_click(cx.listener(|r, _, _, cx| save_bubble(r, cx))),
        )
    } else {
        pill.cursor_pointer().child(text).on_click(cx.listener(move |r, _, window, cx| edit_bubble(r, user, window, cx)))
    };
    Some(
        div()
            .absolute()
            .left(px(22. + avatar_size * 0.82))
            .top(px((banner_h - avatar_size * 0.60 - 66.).max(8.)))
            .child(div().relative().child(pill).child(dot(10.).left(px(8.)).bottom(px(-13.))).child(dot(6.).left(px(-1.)).bottom(px(-22.))))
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
        .and_then(|s| root.accounts().iter().find(|a| a.get("id").and_then(serde_json::Value::as_str) == Some(s.0.as_str())).cloned())
        .and_then(|a| ["label", "alias", "displayName", "username"].iter().filter_map(|k| a.get(*k).and_then(serde_json::Value::as_str)).find(|n| !n.is_empty()).map(str::to_string))
        .unwrap_or_default()
}

/// The app's accounts with a Roblox id, each with the name the app shows for it.
pub fn named(r: &Root) -> Vec<(i64, String)> {
    r.accounts()
        .iter()
        .filter_map(|a| {
            let user = a.get("userId").and_then(serde_json::Value::as_i64).filter(|u| *u > 0)?;
            let name = ["label", "alias", "displayName", "username"].iter().filter_map(|k| a.get(*k).and_then(serde_json::Value::as_str)).find(|n| !n.is_empty()).unwrap_or_default().to_string();
            Some((user, name))
        })
        .collect()
}

/// Opens a thing's page in the catalog's place, and asks what its maker sells it for.
fn open_item(r: &mut Root, ware: Ware, cx: &mut Context<Root>) {
    let (id, collectible) = (ware.id, ware.collectible.clone());
    // (An old kind has no offer to ask for: it opens on roblox.com.)
    let offer = collectible.is_empty().then(|| Err(String::new()));
    r.profile.item = Some(ItemView { ware, offer, me: 0, robux: None, owners: None, mine: None, armed: false, busy: false, done: None, tried: None, trying: false, on_me: false, watched: crate::itemwatch::watching(id), resale: None });
    // Its price history, when it is resold (a Limited): Roblox's own, for the chart under the card.
    if !r.profile.item.as_ref().is_some_and(|i| i.ware.bundle) {
        let c2 = collectible.clone();
        let rx = roblox::run(move || roblox::resale(id, &c2));
        reply(rx, cx, move |r, got, cx| {
            if let Some(i) = r.profile.item.as_mut().filter(|i| i.ware.id == id && !i.ware.bundle) {
                i.resale = Some(got);
                cx.notify();
            }
        });
    } else if let Some(i) = r.profile.item.as_mut() {
        i.resale = Some(Ok(None));
    }
    if collectible.is_empty() {
        return;
    }
    let rx = roblox::run(move || roblox::offer(&collectible));
    reply(rx, cx, move |r, got, cx| {
        if let Some(i) = r.profile.item.as_mut().filter(|i| i.ware.id == id) {
            i.offer = Some(got);
            cx.notify();
        }
    });
}

/// For the thing shown and the account whose tab is shown: that account's Robux, and which accounts own the thing.
fn ask_item(r: &mut Root, user: i64, cookie: String, cx: &mut Context<Root>) {
    let users: Vec<i64> = named(r).into_iter().map(|a| a.0).collect();
    let pf = &mut r.profile;
    let Some(item) = pf.item.as_mut() else { return };
    item.me = user;
    item.robux = None;
    item.mine = None;
    item.armed = false;
    let (id, bundle) = (item.ware.id, item.ware.bundle);
    // (A purchase of it for this account still under way keeps Buy away until its answer comes.)
    item.busy = pf.buying.contains(&(user, id, bundle));
    let kind = if bundle { "Bundle" } else { "Asset" };
    // First this account's Robux and whether it owns it (Buy waits for these only), then every account's.
    let mine_cookie = cookie.clone();
    let quick = roblox::run(move || (roblox::robux(&mine_cookie, user), roblox::owns(kind, id, user, &mine_cookie)));
    cx.spawn(async move |this, cx| {
        // (No answer at all: left unknown, so Buy stays off; taking it as "not owned" could buy a second copy.)
        let Ok((robux, mine)) = quick.await else { return };
        let _ = this.update(cx, |r, cx| {
            let pf = &mut r.profile;
            if let Some(i) = pf.item.as_mut().filter(|i| i.ware.id == id && i.me == user) {
                i.robux = robux;
                // Roblox didn't say (and not bought here): left unknown, Buy stays off.
                i.mine = if pf.bought.contains(&(user, id, bundle)) { Some(true) } else { mine };
                cx.notify();
            }
        });
    })
    .detach();
    let rx = roblox::run(move || roblox::owners(kind, id, &users, Some((user, &cookie))));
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
fn buy(r: &mut Root, cx: &mut Context<Root>) {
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
    let rx = roblox::run(move || roblox::buy(&cookie, user, &collectible, price));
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
fn try_on(r: &mut Root, cx: &mut Context<Root>) {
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
    let rx = roblox::run(move || roblox::try_on(&cookie, id));
    reply(rx, cx, move |r, got, cx| {
        if let Some(i) = r.profile.item.as_mut().filter(|i| i.ware.id == id) {
            i.trying = false;
            i.tried = Some(got);
            cx.notify();
        }
    });
}

fn item_page(root: &Root, view: &ItemView, inner: f32, cx: &mut Context<Root>) -> AnyElement {
    let w = &view.ware;
    let (id, kind) = (w.id, if w.bundle { "bundle" } else { "asset" });
    let back = div().flex_none().px(px(PAGE_X)).pb(px(14.)).flex().child(Button::new("item-back", root.tr("nav.shop")).icon("chevronLeft").small().on_click(cx.listener(|r, _, _, cx| {
        r.profile.item = None;
        cx.notify();
    })));
    let signed = friends::signed(root);
    let accounts = named(root);
    let me = signed.as_ref().map(|s| s.1).unwrap_or(0);
    let my_name = buyer(root);
    let said = |colour: u32, text: String| div().text_size(px(T_M)).text_color(c(colour)).child(text);
    let on_roblox = || Button::new("item-open", root.tr("shop.open")).icon("external").on_click(cx.listener(move |r, _, _, _| r.send("openRobloxPage", json!({ "kind": kind, "id": id }))));

    let price_of = |p: i64| {
        if p == 0 {
            div().text_size(px(T_STAGE)).font_weight(FontWeight::BOLD).text_color(c(OK)).child(root.tr("shop.free"))
        } else {
            div().flex().items_center().gap(px(7.)).child(icon("robux", 18., c(TEXT))).child(div().text_size(px(T_TITLE)).font_weight(FontWeight::BOLD).font_features(tnum()).child(thousands(p)))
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
        Some(_) => div().flex().flex_col().gap(px(12.)).items_start().child(said(MUTED, root.tr("shop.notHere"))).child(on_roblox()),
    };

    // (On the account, once tried: Roblox's drawing of it wearing the thing, in the thing's place.)
    let worn = view.tried.as_ref().and_then(|t| t.as_ref().ok()).filter(|_| view.on_me).cloned();
    let shown = worn.clone().unwrap_or_else(|| w.pic.clone());
    let pic = (!shown.is_empty()).then(|| images::pic_pair(&shown, 260., 260., cx)).flatten();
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
        let mut known: Vec<(String, String)> = vec![(root.tr("shop.f.kind"), root.tr(if w.bundle { "shop.f.bundle" } else { "shop.f.item" }))];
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
            .content_center()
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
        .child(div().size(px(280.)).flex_none().rounded(px(R_L)).bg(c(RAISED)).border_1().border_color(c(LINE)).overflow_hidden().flex().items_center().justify_center().map(|d| match pic {
                Some((src, key)) => d.child(fade_in(img(src).size(px(260.)).object_fit(ObjectFit::Contain), &key)),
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
                .children(try_row)
                .when(!w.about.is_empty(), |d| d.child(div().max_h(px(100.)).overflow_hidden().text_size(px(T_M)).text_color(c(TEXT_2)).line_height(px(20.)).child(w.about.clone()))),
        )
        .children(facts_side)
        .when(matches!(&view.offer, Some(Ok(o)) if o.open), |d| d.child(IconButton::new("item-ext", "external").size(34.).tip(root.tr("shop.open")).on_click(cx.listener(move |r, _, _, _| r.send("openRobloxPage", json!({ "kind": kind, "id": id }))))));

    let have: AnyElement = match &view.owners {
        None if signed.is_none() => div().into_any_element(),
        None => said(MUTED, root.tr("av.reading")).into_any_element(),
        Some(l) if l.is_empty() => said(MUTED, root.tr("shop.ownersNone")).into_any_element(),
        Some(l) => div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(l.iter().filter_map(|user| accounts.iter().find(|a| a.0 == *user)).map(|(_, name)| {
                div().h(px(TOOL_H)).px(px(12.)).flex().items_center().gap(px(6.)).rounded(px(R_M)).bg(ca(OK, 0.12)).text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(OK)).child(icon("check", 13., c(OK))).child(name.clone())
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
        .child(back)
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

/// Limited deals' list, read (roblox::limited_deals); once it is in, the page is drawn again when it has got old, which
/// reads it again if Limited deals is still what is shown.
fn read_deals(r: &mut Root, cx: &mut Context<Root>) {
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
fn read_free(r: &mut Root, cx: &mut Context<Root>) {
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
const CATS: [(&str, &str); 5] = [
    ("shop.all", "&Category=1"),
    ("shop.cat.clothing", "&Category=3"),
    ("shop.cat.accessories", "&Category=11"),
    ("shop.cat.animations", "&Category=12"),
    ("shop.cat.limiteds", "&Category=1&SalesTypeFilter=2"),
];
/// The orders: the word, and how the search says it. The first is Roblox's own: the best sellers on the front shelf,
/// the best match for words.
const SORTS: [(&str, &str); 4] = [("shop.sort.top", ""), ("shop.sort.fav", "&SortType=1"), ("shop.sort.new", "&SortType=3"), ("shop.sort.low", "&SortType=4&MinPrice=1")];

/// The filters as the search says them, for words asked (or none).
fn filters(cat: usize, sort: usize, words: bool) -> String {
    let by = match SORTS.get(sort).map(|s| s.1) {
        Some("") | None if !words => "&SortType=2",
        Some(s) => s,
        None => "",
    };
    format!("{}{by}", CATS.get(cat).map(|c| c.1).unwrap_or("&Category=1"))
}

/// The Marketplace narrowed or ordered another way: what it holds goes, and its first page is read again.
fn refilter(r: &mut Root, cat: usize, sort: usize, cx: &mut Context<Root>) {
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
fn page(r: &mut Root, cx: &mut Context<Root>) {
    let Some(q) = r.profile.asked.clone() else { return };
    let cursor = if r.profile.wares.is_some() { r.profile.next.clone() } else { String::new() };
    r.profile.reading = true;
    let ask = q.clone();
    let ticket = crate::pages::avatar::ticket();
    r.profile.page_ask = ticket;
    let (cat, sort) = (r.profile.cat, r.profile.sort);
    let by = filters(cat, sort, !q.is_empty());
    let rx = roblox::run(move || roblox::catalog(&ask, &cursor, &by));
    reply(rx, cx, move |r, got, cx| {
        // A page for words, or filters, no longer asked is dropped; so is one overtaken by a newer ask (the same
        // words asked again after others: their first page would come twice).
        if r.profile.asked.as_deref() != Some(q.as_str()) || (r.profile.cat, r.profile.sort) != (cat, sort) || r.profile.page_ask != ticket {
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
fn ware_fit(inner: f32) -> (f32, f32) {
    let cols = ((inner + 12. + SGAP) / (TILE + 12. + SGAP)).floor().max(1.);
    (cols, ((inner + 12. - SGAP * (cols - 1.)) / cols).floor())
}

/// A thing of a profile's Collections, as the Marketplace's tile: a press opens its page in the Marketplace.
fn collected_tile(root: &Root, n: usize, w: &Ware, tile_w: f32, cx: &mut Context<Root>) -> AnyElement {
    let ware = w.clone();
    let price = match w.price {
        None => div().text_color(c(MUTED)).child(root.tr("shop.off")),
        Some(0) => div().text_color(c(OK)).child(root.tr("shop.free")),
        Some(r) => div().flex().items_center().gap(px(5.)).text_color(c(TEXT)).font_features(tnum()).child(icon("robux", 13., c(TEXT))).child(thousands(r)),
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
fn ware_tile(root: &Root, key: &'static str, n: usize, w: &Ware, tile_w: f32, cx: &mut Context<Root>) -> AnyElement {
    let ware = w.clone();
    let price = match w.price {
        None => div().text_color(c(MUTED)).child(root.tr("shop.off")),
        Some(0) => div().text_color(c(OK)).child(root.tr("shop.free")),
        Some(r) => div().flex().items_center().gap(px(5.)).text_color(c(TEXT)).font_features(tnum()).child(icon("robux", 13., c(TEXT))).child(thousands(r)),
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
        .items_center()
        .gap(px(8.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(4.))
                .children(CATS.iter().enumerate().map(|(i, (key, _))| {
                    let on = !pf.free && !pf.watch_view && !pf.deals && pf.cat == i;
                    chip(("shop-cat", i), on).h(px(TOOL_H)).px(px(12.)).child(root.tr(key)).on_click(cx.listener(move |r, _, _, cx| {
                        refilter(r, i, sort, cx);
                        cx.notify();
                    }))
                }))
                .child(tool_rule())
                .child(chip("shop-kind-free", pf.free).h(px(TOOL_H)).px(px(12.)).child(icon("tag", 15., c(if pf.free { INK } else { MUTED }))).child(root.tr("shop.freeNew")).on_click(cx.listener(|r, _, _, cx| {
                    r.profile.free = true;
                    r.profile.watch_view = false;
                    r.profile.deals = false;
                    cx.notify();
                })))
                .child(chip("shop-kind-deals", pf.deals).h(px(TOOL_H)).px(px(12.)).child(icon("activity", 15., c(if pf.deals { INK } else { MUTED }))).child(root.tr("shop.deals")).on_click(cx.listener(|r, _, _, cx| {
                    r.profile.deals = true;
                    r.profile.free = false;
                    r.profile.watch_view = false;
                    cx.notify();
                })))
                .child({
                    let on = pf.watch_view;
                    let fresh = pf.watch.iter().any(|w| w.fresh);
                    chip("shop-kind-watch", on)
                        .h(px(TOOL_H))
                        .px(px(12.))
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
                }),
        )
        .when(!pf.free && !pf.watch_view && !pf.deals, |d| d.child(sort_drop(root, cx)));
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
        Some(Err(why)) => empty_note(root.i18n.tv("shop.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])).into_any_element(),
        Some(Ok(l)) if l.is_empty() => empty_note(root.tr("shop.none")).into_any_element(),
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
fn sort_drop(root: &Root, cx: &mut Context<Root>) -> Div {
    let pf = &root.profile;
    let open = pf.sort_open;
    let words = pf.asked.as_deref().is_some_and(|q| !q.is_empty());
    // (Roblox's own order is the best match for words, the best sellers without.)
    let name_of = |i: usize| if i == 0 && words { root.tr("shop.sort.match") } else { root.tr(SORTS[i].0) };
    let button = tool("shop-sort", Some("sort"), open).child(tool_words(Some(root.tr("shop.sort")), name_of(pf.sort.min(SORTS.len() - 1)))).child(tool_chev()).on_click(cx.listener(|r, _, _, cx| {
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
        .rounded(px(R_M))
        .bg(c(RAISED))
        .border_1()
        .border_color(c(LINE))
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

/// The game that gives a free thing, opened on its page here (Games' own view), where it is started with the accounts
/// wanted.
fn open_game(r: &mut Root, place: i64, game: &str) {
    crate::pages::games::open_place_from(r, place, game);
}

/// Limited deals' tiles, as Rolimons' Deals page shows them: the thing, its price now, how much below its RAP (or Value)
/// that is, and the RAP (or Value) itself; above them, which of the two the deal is counted against, and whose figures
/// they are. The tile opens the thing's page here (to buy it).
fn deals(root: &Root, tile_w: f32, cx: &mut Context<Root>) -> AnyElement {
    let pf = &root.profile;
    let by_value = pf.deal_value;
    let all = match &pf.deal_list {
        None => return div().flex_1().px(px(PAGE_X)).child(waiting_tiles(14, tile_w - 12., 14.)).into_any_element(),
        Some(Err(why)) => return empty_note(root.i18n.tv("shop.dealsFailed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])).into_any_element(),
        Some(Ok(l)) => l,
    };
    let mut list: Vec<&LimitedDeal> = all.iter().filter(|d| d.off(by_value) >= DEAL_LEAST).collect();
    list.sort_by_key(|d| std::cmp::Reverse(d.off(by_value)));
    let bar = div()
        .flex()
        .items_center()
        .gap(px(4.))
        .pb(px(12.))
        .child(div().pr(px(6.)).text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("shop.dealsBy")))
        .child(chip("deals-rap", !by_value).h(px(TOOL_H)).px(px(12.)).child("RAP").on_click(cx.listener(|r, _, _, cx| {
            r.profile.deal_value = false;
            cx.notify();
        })))
        .child(chip("deals-value", by_value).h(px(TOOL_H)).px(px(12.)).child(root.tr("shop.dealsValue")).on_click(cx.listener(|r, _, _, cx| {
            r.profile.deal_value = true;
            cx.notify();
        })))
        .child(div().flex_1())
        .child(div().text_size(px(T_S)).text_color(c(DIM)).child(root.tr("shop.dealsFrom")));
    if list.is_empty() {
        return div().flex_1().flex().flex_col().child(div().px(px(PAGE_X)).child(bar)).child(empty_note(root.tr("shop.dealsNone"))).into_any_element();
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
                            .child(div().flex().items_center().gap(px(5.)).text_size(px(T_M)).font_weight(FontWeight::MEDIUM).font_features(tnum()).text_color(c(TEXT)).child(icon("robux", 13., c(TEXT))).child(thousands(price)))
                            .child(div().text_size(px(T_S)).font_features(tnum()).text_color(c(MUTED)).truncate().child(worth)),
                    )
                    .child(div().absolute().top(px(8.)).left(px(8.)).px(px(7.)).h(px(20.)).flex().items_center().rounded(px(6.)).bg(c(OK)).text_color(c(INK)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(format!("−{off}%"))),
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
fn frees(root: &Root, tile_w: f32, cx: &mut Context<Root>) -> AnyElement {
    let pf = &root.profile;
    let list = match &pf.frees {
        None => return div().flex_1().px(px(PAGE_X)).child(waiting_tiles(14, tile_w - 12., 14.)).into_any_element(),
        Some(Err(why)) => return empty_note(root.i18n.tv("shop.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])).into_any_element(),
        Some(Ok(l)) if l.is_empty() => return empty_note(root.tr("shop.freeNone")).into_any_element(),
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
                    r.send("openRobloxPage", json!({ "kind": "asset", "id": id }));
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
                .on_click(cx.listener(move |r, _, _, _| r.send("openRobloxPage", json!({ "kind": "asset", "id": id }))))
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
                            d.child(div().absolute().top(px(8.)).left(px(8.)).px(px(7.)).h(px(20.)).flex().items_center().rounded(px(6.)).bg(c(FACE)).text_color(c(INK)).text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).child(root.tr("shop.new")))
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
fn watch_list(root: &Root, inner: f32, cx: &mut Context<Root>) -> AnyElement {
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
    let robux: Vec<i64> = root.accounts().iter().filter_map(|a| a.get("robux").and_then(serde_json::Value::as_i64)).collect();
    let now = crate::time::now_secs();
    let rows = list.iter().enumerate().map(|(i, w)| {
        let pic = (!w.pic.is_empty()).then(|| images::pic_pair(&w.pic, 56., 56., cx)).flatten();
        let cost = match (w.price.filter(|_| w.sale), w.resale) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let state = match cost {
            Some(0) => div().text_color(c(OK)).child(root.tr("shop.free")),
            Some(p) => div().flex().items_center().gap(px(5.)).font_features(tnum()).child(icon("robux", 13., c(TEXT))).child(thousands(p)),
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
