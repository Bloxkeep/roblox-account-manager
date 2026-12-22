// Profile and Marketplace, as the Roblox app has them, inside Games (its header's switch).
// Profile: the account Friends looks through (the same pick, pages/friends.rs): who it is, its friends and followers,
// its Robux (what only its own sign-in gets) and the communities it is in. Marketplace: Roblox's catalog, its front
// shelf or a search (Enter); an item opens on its page here: what it is, which of the app's accounts own it already
// (Roblox tells that of one account at a time), and Buy for the account whose tab is shown, in two clicks, at the price
// shown (roblox::buy); what Roblox sells another way (a resold Limited, an old kind) opens on roblox.com. And, what
// Roblox has not, New free: the free limiteds still in stock, read again every few seconds while it is shown, each
// with the game that gives it (Open game: that game's page here, to start it with the accounts wanted).
// Asked from here (roblox.rs); the pages on roblox.com are opened by the app (openProfile, openRobloxPage).
use bk_base::cmd::Cmd;
use std::collections::HashSet;

use gpui_kit::{prelude::*, *};
use serde_json::json;
use crate::shell::AccountDto;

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

mod own;
mod market;
pub(crate) mod closet;
pub(crate) mod emoji;
pub use emoji::pick_first as emoji_pick_first;
pub(crate) use own::*;
pub(crate) use market::*;
use closet::*;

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
    /// The Closet (own profile's look: borders, decorations, rooms) shown in the profile's place, on its tab, until
    /// Back; and the tile under the mouse (tab, place), the only one of its tab that moves besides the picked one.
    pub(super) closet: Option<u8>,
    pub(super) closet_hover: Option<(u8, usize)>,
    /// Whose things the Closet lists: all, Roblox's (seen everywhere) or Bloxkeep's (seen in Bloxkeep only).
    pub(super) closet_from: u8,
    /// The emoji picker under the bubble's box while it is written.
    pub(super) emoji: emoji::Picker,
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
    /// Filters past the kind and the order, as applied (the boxes hold what is typed): the price from and to, in Robux,
    /// and the maker's name; their list open, and when a click outside closed it.
    price_from: Option<i64>,
    price_to: Option<i64>,
    maker: String,
    /// Limiteds only (the catalog's salesTypeFilter=2, "Collectibles"), as applied, and as picked in the open list.
    limited: bool,
    limited_pick: bool,
    fil_open: bool,
    fil_closed: Option<std::time::Instant>,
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
    /// A Marketplace thing's own page is open.
    pub fn item_open(&self) -> bool {
        self.item.is_some()
    }
    pub fn close_item(&mut self) {
        self.item = None;
    }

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
    /// The copies its owners offer, cheapest first (None while asked), and the one whose Buy waits for a second click.
    sellers: Option<Result<Vec<roblox::ResaleOffer>, String>>,
    armed_copy: Option<usize>,
    /// The account's own copies of it (a Limited), None while asked; the copy whose price box is open, the copy whose
    /// Take off sale waits for a second click, and a change on its way.
    copies: Option<Result<Vec<roblox::OwnCopy>, String>>,
    pricing: Option<usize>,
    arm_off: Option<usize>,
    selling: bool,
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
    /// Managing it, for an account whose role may: the join requests (asked once), the people a change is on its way
    /// for (0: the shout), the member whose menu (role, kick) is open and the one Kick was pressed for once.
    requests: Option<Option<Result<Vec<Friend>, String>>>,
    busy: std::collections::HashSet<i64>,
    member_menu: Option<i64>,
    kick_armed: Option<i64>,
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

