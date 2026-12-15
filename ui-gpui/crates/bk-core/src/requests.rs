//! Owned requests from the window. The worker owns all borrowed transport inputs until completion.
use bk_base::roblox::{self, *};
use futures::channel::oneshot::Receiver;
use serde_json::Value;
use std::collections::HashMap;

pub fn accept_agreements(cookie: String, ids: Vec<String>) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::accept_agreements(&cookie, &ids))
}

pub fn account_settings(cookie: String) -> Receiver<Result<AccountSettings, String>> {
    roblox::run(move || roblox::account_settings(&cookie))
}

pub fn appeal_ok(cookie: String, user: i64, id: String) -> Receiver<Result<bool, String>> {
    roblox::run(move || roblox::appeal_ok(&cookie, user, &id))
}

pub fn avatar(user: i64) -> Receiver<Result<Avatar, String>> {
    roblox::run(move || roblox::avatar(user))
}

pub fn badge_owners(
    ids: Vec<i64>,
    users: Vec<i64>,
    cookie: Option<String>,
) -> Receiver<HashMap<i64, HashMap<i64, i64>>> {
    roblox::run(move || roblox::badge_owners(&ids, &users, cookie.as_deref()))
}

pub fn badges(place: i64) -> Receiver<Result<Vec<GameBadge>, String>> {
    roblox::run(move || roblox::badges(place))
}

pub fn blocked(cookie: String) -> Receiver<Result<Vec<Friend>, String>> {
    roblox::run(move || roblox::blocked(&cookie))
}

pub fn buy(
    cookie: String,
    user: i64,
    collectible: String,
    price: i64,
) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::buy(&cookie, user, &collectible, price))
}

pub fn buy_pass(cookie: String, pass: Pass, price: i64) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::buy_pass(&cookie, &pass, price))
}

pub fn can_trade_with(cookie: String, user: i64) -> Receiver<Result<(bool, String), String>> {
    roblox::run(move || roblox::can_trade_with(&cookie, user))
}

pub fn catalog(
    query: String,
    cursor: String,
    filters: String,
) -> Receiver<Result<(Vec<Ware>, String), String>> {
    roblox::run(move || roblox::catalog(&query, &cursor, &filters))
}

pub fn club(id: i64) -> Receiver<Result<Club, String>> {
    roblox::run(move || roblox::club(id))
}

pub fn club_allies(group: i64) -> Receiver<Result<(Vec<ClubHit>, i64), String>> {
    roblox::run(move || roblox::club_allies(group))
}

pub fn club_friends(
    group: i64,
    user: i64,
    cookie: String,
) -> Receiver<Result<Vec<Friend>, String>> {
    roblox::run(move || roblox::club_friends(group, user, &cookie))
}

pub fn club_members(
    group: i64,
    role: i64,
    cursor: String,
    cookie: String,
) -> Receiver<Result<(Vec<Friend>, String, String), String>> {
    roblox::run(move || roblox::club_members(group, role, &cursor, &cookie))
}

pub fn club_mine(id: i64, users: Vec<i64>) -> Receiver<Vec<(i64, String)>> {
    roblox::run(move || roblox::club_mine(id, &users))
}

pub fn club_perms(group: i64, cookie: String) -> Receiver<Result<Option<ClubPerms>, String>> {
    roblox::run(move || roblox::club_perms(group, &cookie))
}

pub fn club_rest(id: i64) -> Receiver<ClubRest> {
    roblox::run(move || roblox::club_rest(id))
}

pub fn club_search(words: String) -> Receiver<Result<Vec<ClubHit>, String>> {
    roblox::run(move || roblox::club_search(&words))
}

pub fn club_store(group: i64, cursor: String) -> Receiver<Result<(Vec<Ware>, String), String>> {
    roblox::run(move || roblox::club_store(group, &cursor))
}

pub fn clubs_of(user: i64) -> Receiver<Result<Vec<Group>, String>> {
    roblox::run(move || roblox::clubs_of(user))
}

pub fn covers(universes: Vec<i64>, size: String) -> Receiver<HashMap<i64, String>> {
    roblox::run(move || roblox::covers(&universes, &size))
}

pub fn following(cookie: String, user: i64) -> Receiver<Result<bool, String>> {
    roblox::run(move || roblox::following(&cookie, user))
}

pub fn game_mine(
    cookie: String,
    universe: i64,
) -> Receiver<Result<(Option<bool>, Option<bool>, Option<bool>), String>> {
    roblox::run(move || roblox::game_mine(&cookie, universe))
}

pub fn games_played(cookie: String, user: i64) -> Receiver<Result<(i64, bool), String>> {
    roblox::run(move || roblox::games_played(&cookie, user))
}

pub fn held(cookie: String) -> Receiver<Result<Option<Held>, String>> {
    roblox::run(move || roblox::held(&cookie))
}

pub fn icons(universes: Vec<i64>) -> Receiver<HashMap<i64, String>> {
    roblox::run(move || roblox::icons(&universes))
}

pub fn inventory(
    cookie: String,
    user: i64,
    kinds: String,
    cursor: String,
) -> Receiver<Result<(Vec<Owned>, String), String>> {
    roblox::run(move || roblox::inventory(&cookie, user, &kinds, &cursor))
}

pub fn is_blocked(cookie: String, user: i64) -> Receiver<Result<bool, String>> {
    roblox::run(move || roblox::is_blocked(&cookie, user))
}

pub fn kept_friends(user: i64) -> Receiver<Option<Vec<Friend>>> {
    roblox::run(move || roblox::kept_friends(user))
}

pub fn letters(cookie: String) -> Receiver<Result<Vec<Letter>, String>> {
    roblox::run(move || roblox::letters(&cookie))
}

pub fn lines(cookie: String, id: String) -> Receiver<Result<Vec<Line>, String>> {
    roblox::run(move || roblox::lines(&cookie, &id))
}

pub fn lock_pin(cookie: String) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::lock_pin(&cookie))
}

pub fn looks(places: Vec<i64>) -> Receiver<HashMap<i64, Value>> {
    roblox::run(move || roblox::looks(&places))
}

pub fn mark_read(cookie: String, id: i64) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::mark_read(&cookie, id))
}

pub fn offer(collectible: String) -> Receiver<Result<Offer, String>> {
    roblox::run(move || roblox::offer(&collectible))
}

pub fn outfit_parts(
    cookie: String,
    outfits: Vec<Outfit>,
) -> Receiver<Result<Vec<OutfitParts>, String>> {
    roblox::run(move || roblox::outfit_parts(&cookie, &outfits))
}

pub fn owned_emotes(cookie: String, user: i64) -> Receiver<Result<Vec<Owned>, String>> {
    roblox::run(move || roblox::owned_emotes(&cookie, user))
}

pub fn owned_of_kind(
    cookie: String,
    user: i64,
    kind: i64,
) -> Receiver<Result<(Vec<Owned>, String), String>> {
    roblox::run(move || roblox::owned_of_kind(&cookie, user, kind))
}

pub fn owned_wearables(cookie: String, user: i64) -> Receiver<Result<Vec<Owned>, String>> {
    roblox::run(move || roblox::owned_wearables(&cookie, user))
}

pub fn owners(
    kind: String,
    id: i64,
    users: Vec<i64>,
    me: Option<(i64, String)>,
) -> Receiver<Vec<i64>> {
    roblox::run(move || {
        roblox::owners(
            &kind,
            id,
            &users,
            me.as_ref().map(|(id, v)| (*id, v.as_str())),
        )
    })
}

pub fn passes(place: i64, cookie: Option<String>) -> Receiver<Result<Vec<Pass>, String>> {
    roblox::run(move || roblox::passes(place, cookie.as_deref()))
}

pub fn people(query: String) -> Receiver<Result<Vec<Friend>, String>> {
    roblox::run(move || roblox::people(&query))
}

pub fn picture_looks(cookie: String) -> Receiver<Result<Vec<PictureLook>, String>> {
    roblox::run(move || roblox::picture_looks(&cookie))
}

pub fn place_banner(place: i64, dir: std::path::PathBuf) -> Receiver<Option<std::path::PathBuf>> {
    roblox::run(move || roblox::place_banner(place, &dir))
}

pub fn place_clip(place: i64, dir: std::path::PathBuf) -> Receiver<Option<std::path::PathBuf>> {
    roblox::run(move || roblox::place_clip(place, &dir))
}

pub fn primary_club(user: i64) -> Receiver<Result<Option<i64>, String>> {
    roblox::run(move || roblox::primary_club(user))
}

pub fn profile(cookie: String, viewer: String, user: i64) -> Receiver<Result<Profile, String>> {
    roblox::run(move || roblox::profile(&cookie, &viewer, user))
}

pub fn profile_background(viewer: String, user: i64) -> Receiver<Result<Option<Owned>, String>> {
    roblox::run(move || roblox::profile_background(&viewer, user))
}

pub fn ps_create(
    cookie: String,
    universe: i64,
    name: String,
    price: i64,
) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::ps_create(&cookie, universe, &name, price))
}

pub fn ps_details(cookie: String, id: i64) -> Receiver<Result<PsInfo, String>> {
    roblox::run(move || roblox::ps_details(&cookie, id))
}

pub fn ps_price(place: i64) -> Receiver<Result<(i64, Option<i64>), String>> {
    roblox::run(move || roblox::ps_price(place))
}

pub fn pulse(cookie: String, session: String) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::pulse(&cookie, &session))
}

pub fn reactivate(cookie: String) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::reactivate(&cookie))
}

pub fn resale(asset: i64, collectible: String) -> Receiver<Result<Option<Resale>, String>> {
    roblox::run(move || roblox::resale(asset, &collectible))
}

pub fn resolve(input: String, cookie: Option<String>) -> Receiver<Value> {
    roblox::run(move || roblox::resolve(&input, cookie.as_deref()))
}

pub fn save_outfit(cookie: String, name: String) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::save_outfit(&cookie, &name))
}

pub fn say(cookie: String, id: String, words: String) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::say(&cookie, &id, &words))
}

pub fn search_rows(query: String) -> Receiver<Vec<Value>> {
    roblox::run(move || roblox::search_rows(&query))
}

pub fn seen(cookie: String, id: String) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::seen(&cookie, &id))
}

pub fn send_appeal(
    cookie: String,
    user: i64,
    name: String,
    kind: String,
    message: String,
) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::send_appeal(&cookie, user, &name, &kind, &message))
}

pub fn set_about(cookie: String, words: String) -> Receiver<Result<String, String>> {
    roblox::run(move || roblox::set_about(&cookie, &words))
}

pub fn set_blocked(cookie: String, user: i64, on: bool) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::set_blocked(&cookie, user, on))
}

pub fn set_going(cookie: String, id: String, going: bool) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::set_going(&cookie, &id, going))
}

pub fn set_maturity(cookie: String, level: String) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::set_maturity(&cookie, &level))
}

pub fn set_outfit_items(
    cookie: String,
    outfit: i64,
    items: Vec<Item>,
) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::set_outfit_items(&cookie, outfit, &items))
}

pub fn set_picture_look(cookie: String, look: PictureLook) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::set_picture_look(&cookie, &look))
}

pub fn set_primary_club(cookie: String, group: Option<i64>) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::set_primary_club(&cookie, group))
}

pub fn shots(universe: i64) -> Receiver<Vec<String>> {
    roblox::run(move || roblox::shots(universe))
}

pub fn swap_in_outfit(
    cookie: String,
    outfit: OutfitParts,
    from: i64,
    to: Option<(i64, i64, String)>,
) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::swap_in_outfit(&cookie, &outfit, from, to))
}

pub fn token_faces(tokens: Vec<String>) -> Receiver<HashMap<String, String>> {
    roblox::run(move || roblox::token_faces(&tokens))
}

pub fn tradables(cookie: String, user: i64) -> Receiver<Result<Vec<Tradable>, String>> {
    roblox::run(move || roblox::tradables(&cookie, user))
}

pub fn trade(cookie: String, id: i64, with: i64) -> Receiver<Result<TradeDetail, String>> {
    roblox::run(move || roblox::trade(&cookie, id, with))
}

pub fn trade_act(cookie: String, id: i64, accept: bool) -> Receiver<Result<(), String>> {
    roblox::run(move || roblox::trade_act(&cookie, id, accept))
}

pub fn trade_send(
    cookie: String,
    me: i64,
    them: i64,
    give: (Vec<String>, i64),
    get_back: (Vec<String>, i64),
    counter: Option<i64>,
) -> Receiver<Result<i64, String>> {
    roblox::run(move || roblox::trade_send(&cookie, me, them, give, get_back, counter))
}

pub fn trades(cookie: String, list: String) -> Receiver<Result<Vec<Trade>, String>> {
    roblox::run(move || roblox::trades(&cookie, &list))
}

pub fn try_on(cookie: String, asset: i64) -> Receiver<Result<String, String>> {
    roblox::run(move || roblox::try_on(&cookie, asset))
}

pub fn unlock_pin(cookie: String, pin: String) -> Receiver<Result<Pin, String>> {
    roblox::run(move || roblox::unlock_pin(&cookie, &pin))
}

pub fn uploaded_picture(
    asset: i64,
    dir: std::path::PathBuf,
) -> Receiver<Option<std::path::PathBuf>> {
    roblox::run(move || roblox::uploaded_picture(asset, &dir))
}

pub fn violations(cookie: String, user: i64) -> Receiver<Result<Vec<Violation>, String>> {
    roblox::run(move || roblox::violations(&cookie, user))
}

pub fn visibility(cookie: String) -> Receiver<Result<(Option<Choice>, Option<Choice>), String>> {
    roblox::run(move || roblox::visibility(&cookie))
}

pub fn whereabouts(cookie: String, user: i64) -> Receiver<Result<Friend, String>> {
    roblox::run(move || roblox::whereabouts(&cookie, user))
}

pub fn worth(ids: Vec<i64>) -> Receiver<Result<Worth, String>> {
    roblox::run(move || roblox::worth(&ids))
}
