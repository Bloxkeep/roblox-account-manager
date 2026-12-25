// Roblox's own services, called from here (the core moves to Rust bit by bit): the charts (explore-api: the rows on
// roblox.com/charts and their games), the game search (search-api: the site's search box) and the games' icons
// (thumbnails). The charts' games come only to a signed-in account: the app hands one account's sign-in over its pipe
// (robloxSignIn), kept in memory only and sent to roblox.com alone (a Roblox VNG account's to VNG's hosts alone:
// routed).
//
// An account's friends (friends, presence, users, thumbnails) are asked with that account's own sign-in: Roblox
// refuses the list to a request that isn't signed in (403, checked 2026-11-10), and names a friend's server only to an
// account that friend lets join.
//
// Each call blocks, so it runs on a thread of its own and answers through a channel the window awaits.
use crate::base::{Cancel, Fail};
use crate::roblox_web::{self as web, HttpRequest, HttpResponse};
use crate::threads::Hold;
use std::{collections::HashMap, io::Read, time::Duration};

use futures::channel::oneshot;
use serde_json::Value;
use crate::val::int;

pub mod account_status;

/// A game in a row or a search: what the card shows.
#[derive(Clone, Debug)]
pub struct Game {
    pub universe: i64,
    pub place: i64,
    pub name: String,
    pub playing: i64,
    pub up: i64,
    pub down: i64,
    /// Roblox's own genre for it (genreL1: Action, Simulation…), as the charts give it; empty where not said.
    pub genre: String,
}

/// One of the charts' filters as Roblox's Charts page has them (get-sorts' "Filters": device, country), its options
/// (Roblox's id, Roblox's name) and the one Roblox picks by itself.
#[derive(Clone, Debug)]
pub struct ChartFilter {
    pub kind: String,
    pub options: Vec<(String, String)>,
    pub picked: String,
}

/// The charts' filters, asked as roblox.com/charts asks before anyone picks one.
pub fn chart_filters() -> Result<Vec<ChartFilter>, String> {
    let d = get(&format!("https://apis.roblox.com/explore-api/v1/get-sorts?sessionId={}&device=computer&country=all", session()), None)?;
    Ok(d.get("sorts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| s.get("contentType").and_then(Value::as_str) == Some("Filters"))
        .flat_map(|s| s.get("filters").and_then(Value::as_array).cloned().unwrap_or_default())
        .filter_map(|f| {
            let kind = f.get("filterType").and_then(Value::as_str)?.to_string();
            let options: Vec<(String, String)> = f
                .get("filterOptions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|o| Some((o.get("optionId").and_then(Value::as_str)?.to_string(), o.get("optionDisplayName").and_then(Value::as_str).unwrap_or_default().to_string())))
                .collect();
            (!options.is_empty()).then(|| ChartFilter { kind, picked: f.get("selectedOptionId").and_then(Value::as_str).unwrap_or_default().to_string(), options })
        })
        .collect())
}

/// A row of the charts (Top Trending, Up-and-Coming…), with what get-sort-content needs to fill it.
#[derive(Clone, Debug)]
pub struct Sort {
    pub id: String,
    pub name: String,
    target: Option<i64>,
    kind: Option<i64>,
    treatment: Option<String>,
}

/// The charts' rows when get-sorts names none (it names only the filters to a request that isn't signed in): the ones
/// roblox.com/charts shows, checked 2026-11-09.
const CHARTS: [(&str, &str); 5] = [
    ("top-trending", "Top Trending"),
    ("up-and-coming", "Up-and-Coming"),
    ("top-playing-now", "Top Playing Now"),
    ("fun-with-friends", "Fun with Friends"),
    ("top-revisited", "Top Revisited"),
];

/// One for every ask: its connections to Roblox stay open between them (a new one each time cost a quarter of every
/// ask, measured 2026-11-11: 0.33 s against 0.25 s).
fn agent() -> ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| crate::net::builder().timeout(Duration::from_secs(20)).user_agent("Bloxkeep").max_idle_connections(64).max_idle_connections_per_host(12).build()).clone()
}

/// Two asks of Roblox at once. Each ask takes Roblox a quarter of a second whatever it is, so a page that asks ten
/// things one after another makes its reader wait ten times that; what doesn't need another's answer is asked together.
pub fn both<A: Send, B: Send>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B + Send) -> (A, B) {
    crate::threads::scope(|s| {
        let a = s.spawn(a);
        let b = b();
        (a.join().expect("an ask of Roblox panicked"), b)
    })
}

/// The same ask for each of several things, all at once, answers in their order.
fn each<T: Send, R: Send>(things: Vec<T>, ask: impl Fn(T) -> R + Sync) -> Vec<R> {
    if things.len() < 2 {
        return things.into_iter().map(ask).collect();
    }
    crate::threads::scope(|s| {
        let ask = &ask;
        let going: Vec<_> = things.into_iter().map(|t| s.spawn(move || ask(t))).collect();
        going.into_iter().map(|g| g.join().expect("an ask of Roblox panicked")).collect()
    })
}

/// The Cookie header of a signed-in ask: the account's sign-in, and a browser tracker id as roblox.com's own pages
/// carry (the RBXEventTrackerV2 cookie's "browserid"). Roblox's settings calls refuse an ask without one: 400 "Request
/// Context BrowserTrackerID is missing or invalid". One id for the whole run, as one browser has one for all the
/// accounts signed in to it.
pub fn signed(cookie: &str) -> String {
    format!(".ROBLOSECURITY={cookie}; {}", tracker())
}

/// The tracker cookie `signed` carries after the sign-in (and `web_request` puts after it in the layer's Cookie header).
fn tracker() -> String {
    static TRACKER: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let id = TRACKER.get_or_init(|| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        100_000_000_000 + (now ^ ((std::process::id() as u64) << 20)) % 899_999_999_999
    });
    format!("RBXEventTrackerV2=&browserid={id}")
}

#[track_caller]
fn get(url: &str, cookie: Option<&str>) -> Result<Value, String> {
    reading("Roblox tab", url, || get_once(url, cookie))
}

/// A read Roblox's API takes as a POST (names, presence, pictures, item details for a list of ids): asked again like
/// any read (`reading`). Not for a write: a purchase or a request is never sent twice by itself.
fn read_post(url: &str, body: &Value, cookie: Option<&str>) -> Result<Value, String> {
    reading("Roblox tab (POST)", url, || send_text_once("POST", url, body, cookie).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())))
}

/// A read, asked again where Roblox's answer says to. A 429 (Roblox's rate limit) waits the time out with every read
/// to that host and asks again (net::wait_cool): a page asks its parts at once, and the first refused one failed the
/// page (a Roblox tab once lost all 176 names of its list to one). Roblox's servers fail a read now and then (500,
/// 502, 503, 504) that a second ask a moment later answers, so that gets one more try before the page shows it.
fn reading(what: &str, url: &str, once: impl Fn() -> Result<Value, String>) -> Result<Value, String> {
    let mut out = Err(String::new());
    // (Presence is asked by the status check too: twice at most, and once while its host rests, net::rest.)
    let tries = match url.contains("//presence.") {
        true if crate::net::resting(url).is_some() => 1,
        true => 2,
        false => crate::net::RATE_TRIES,
    };
    for _ in 0..tries {
        crate::net::wait_cool(url);
        out = once();
        if out.as_ref().is_ok() || out.as_ref().is_err_and(|why| why != "Roblox 429") {
            break;
        }
    }
    if out.as_ref().is_err_and(|why| matches!(why.as_str(), "Roblox 500" | "Roblox 502" | "Roblox 503" | "Roblox 504")) {
        std::thread::sleep(std::time::Duration::from_millis(800));
        out = once();
    }
    // (One that got no answer is in error.log already, with its real error.)
    if let Err(why) = &out {
        if why != crate::net::UNREACHABLE {
            crate::net::note_failed(what, url, why);
        }
    }
    out
}

/// Where a signed-in ask goes: a Roblox VNG account's sign-in works only on VNG's hosts (vng::route), so its calls
/// go there; every other ask goes where it was written for.
fn routed<'a>(url: &'a str, cookie: Option<&str>) -> std::borrow::Cow<'a, str> {
    if cookie.is_some_and(vng::owns) { vng::route(url) } else { url.into() }
}

/// Roblox VNG (Vietnam): the sign-ins of VNG accounts the app has lent (robloxSignIn marks them), by a hash of each,
/// and where their calls go. VNG serves the same Roblox behind another name: the same user ids, and every path the
/// Roblox tab calls answered there as on roblox.com (125 of 129 alike on 2026-11-25, the rest a rate limit and
/// www.roblox.com unreachable from Vietnam).
pub mod vng {
    use std::borrow::Cow;
    use std::collections::HashSet;
    use std::sync::{LazyLock, Mutex};

    static SIGN_INS: LazyLock<Mutex<HashSet<u64>>> = LazyLock::new(Default::default);

    fn hash(cookie: &str) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        cookie.hash(&mut h);
        h.finish()
    }

    /// `cookie` is a VNG account's sign-in.
    pub fn mark(cookie: &str) {
        if !cookie.is_empty() {
            SIGN_INS.lock().unwrap_or_else(|e| e.into_inner()).insert(hash(cookie));
        }
    }

    /// `cookie` was marked as a VNG account's.
    pub fn owns(cookie: &str) -> bool {
        !cookie.is_empty() && SIGN_INS.lock().unwrap_or_else(|e| e.into_inner()).contains(&hash(cookie))
    }

    /// A roblox.com address as VNG serves it: https://avatar.roblox.com/v1/... is
    /// https://avatar.robloxapp.vnggames.com/v1/...; anything not on a roblox.com service stays as it is.
    pub fn route(url: &str) -> Cow<'_, str> {
        let Some(rest) = url.strip_prefix("https://") else { return url.into() };
        let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (host, tail) = rest.split_at(host_end);
        match host.strip_suffix(".roblox.com") {
            Some(service) if !service.is_empty() && !service.contains('.') => format!("https://{service}.robloxapp.vnggames.com{tail}").into(),
            _ => url.into(),
        }
    }
}

fn get_once(url: &str, cookie: Option<&str>) -> Result<Value, String> {
    let url = &*routed(url, cookie);
    let req = get_request(url, cookie);
    match web::send(&req, &Cancel::new()) {
        Ok(r) if r.status < 400 => {
            crate::net::calm(url);
            read_text(&r)
        }
        Ok(r) if r.status == 429 => {
            crate::net::cooled(url, rate_reset(&r));
            Err(refused(url, 429, &r))
        }
        Ok(r) => Err(refused(url, r.status, &r)),
        Err(e) => Err(crate::net::unreachable("Roblox tab", url, &failed_words(e))),
    }
    .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
}

/// The layer's (roblox_web) request for a read of this file: the core's headers and cookie; after the sign-in, in the same
/// Cookie header, the browser tracker (`signed`); sent on this file's own agent, and an answer read up to 8 MiB.
fn get_request(url: &str, cookie: Option<&str>) -> HttpRequest {
    let cookie = cookie.filter(|c| !c.is_empty());
    let mut req = web::request("GET", url, cookie, false, web::realm::GLOBAL);
    plumb(&mut req, cookie);
    req
}

/// A VNG account's sign-in works on VNG's hosts (`routed`): its calls are VNG's (the core's Origin and Referer for it).
fn realm_of(cookie: Option<&str>) -> &'static str {
    if cookie.is_some_and(vng::owns) { web::realm::VNG } else { web::realm::GLOBAL }
}

fn plumb(req: &mut HttpRequest, cookie: Option<&str>) {
    if cookie.is_some() {
        req.cookie_tail = Some(tracker());
    }
    req.agent = Some(agent());
    req.max_body = Some(8 << 20);
}

/// An answer's body as text (read as a stream is: UTF-8 or nothing).
fn read_text(r: &HttpResponse) -> Result<String, String> {
    String::from_utf8(r.body.clone()).map_err(|_| "stream did not contain valid UTF-8".to_string())
}

/// What a call that got no answer says: the transport's words, without the .NET kind the layer put before them.
fn failed_words(f: Fail) -> String {
    match f {
        Fail::Other(m) => m.strip_prefix(&format!("{}: ", web::HTTP_REQUEST_EXCEPTION)).or_else(|| m.strip_prefix(&format!("{}: ", web::TASK_CANCELED_EXCEPTION))).unwrap_or(&m).to_string(),
        Fail::Roblox { message, .. } => message,
        Fail::User(m) => m,
    }
}

/// A call Roblox refused: "Roblox {code}" for the page, and Roblox's own words (its errors[0].message, or the start of
/// the answer) in error.log, so a 400 says why without asking anyone for more.
fn refused(url: &str, code: u16, r: &HttpResponse) -> String {
    let body = String::from_utf8(r.body.iter().copied().take(4096).collect()).unwrap_or_default();
    let said = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| v.pointer("/errors/0/message").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| body.chars().filter(|c| !c.is_control()).take(160).collect());
    crate::net::note_failed("Roblox said", url, &format!("{code}: {}", if said.trim().is_empty() { "no reason given" } else { said.trim() }));
    if code == 403 && (body.contains("\"reason_code\":\"chat_di") || body.contains("Chat is disabled")) {
        return crate::net::CHAT_OFF.into();
    }
    format!("Roblox {code}")
}

fn enc(s: &str) -> String {
    percent_encoding::utf8_percent_encode(s, percent_encoding::NON_ALPHANUMERIC).to_string()
}

fn session() -> String {
    // Any id will do: Roblox ties a page's calls together by it.
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}", (n >> 32) as u32, (n >> 16) as u16, (n >> 4) as u16 & 0xfff, n as u16 & 0xfff, (n as u64) & 0xffff_ffff_ffff)
}

fn game_of(v: &Value) -> Option<Game> {
    let name = v.get("name").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    let place = int(v, "rootPlaceId");
    (place > 0 && !name.is_empty()).then(|| Game {
        universe: int(v, "universeId"),
        place,
        name,
        playing: int(v, "playerCount"),
        up: int(v, "totalUpVotes"),
        down: int(v, "totalDownVotes"),
        genre: v.get("genreL1").and_then(Value::as_str).unwrap_or_default().trim().to_string(),
    })
}

/// The charts' rows, every page of them (as roblox.com asks: up to 25).
pub fn sorts(cookie: Option<&str>) -> Result<Vec<Sort>, String> {
    #[cfg(feature = "shot")]
    if let Some(f) = fixture() {
        return Ok(f.0);
    }
    let s = session();
    let mut out: Vec<Sort> = Vec::new();
    let mut token = String::new();
    for _ in 0..25 {
        let mut url = format!("https://apis.roblox.com/explore-api/v1/get-sorts?sessionId={s}&device=computer&country=all");
        if !token.is_empty() {
            url += &format!("&sortsPageToken={}", enc(&token));
        }
        let d = get(&url, cookie)?;
        for v in d.get("sorts").and_then(Value::as_array).into_iter().flatten() {
            let id = v.get("sortId").and_then(Value::as_str).unwrap_or_default();
            if v.get("contentType").and_then(Value::as_str) != Some("Games") || id.is_empty() || out.iter().any(|x| x.id == id) {
                continue;
            }
            out.push(Sort {
                id: id.into(),
                name: v.get("sortDisplayName").and_then(Value::as_str).unwrap_or(id).into(),
                target: v.get("gameSetTargetId").and_then(Value::as_i64),
                kind: v.get("gameSetTypeId").and_then(Value::as_i64),
                treatment: v.get("treatmentType").and_then(Value::as_str).map(str::to_string),
            });
        }
        token = d.get("nextSortsPageToken").and_then(Value::as_str).unwrap_or_default().to_string();
        if token.is_empty() {
            break;
        }
    }
    if out.is_empty() {
        out = CHARTS.iter().map(|(id, name)| Sort { id: (*id).into(), name: (*name).into(), target: None, kind: None, treatment: None }).collect();
    }
    Ok(out)
}

/// A row's games, all of them (the games get-sorts carries are only its first few), for the device and country picked
/// in the charts' filters (Roblox's option ids; it ranks Top Trending, Up-and-Coming and Top Revisited by them).
pub fn sort_games(cookie: Option<&str>, sort: &Sort, device: &str, country: &str) -> Result<Vec<Game>, String> {
    #[cfg(feature = "shot")]
    if let Some(f) = fixture() {
        return Ok(f.1.get(&sort.id).cloned().unwrap_or_default());
    }
    let s = session();
    let id = |v: &str, or: &'static str| if v.is_empty() || !v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { or.to_string() } else { v.to_string() };
    let (device, country) = (id(device, "computer"), id(country, "all"));
    let mut url = format!(
        "https://apis.roblox.com/explore-api/v1/get-sort-content?sessionId={s}&discoverPageSessionInfo={s}&sortId={}&age=all&country={country}&device={device}&page=chartsPage&position=1&cpuCores=8&maxResolution=1920x1080",
        enc(&sort.id)
    );
    if let Some(t) = sort.target {
        url += &format!("&gameSetTargetId={t}");
    }
    if let Some(k) = sort.kind {
        url += &format!("&gameSetTypeId={k}");
    }
    if let Some(t) = &sort.treatment {
        url += &format!("&treatmentType={}", enc(t));
    }
    // Roblox gives a chart a page at a time (nextPageToken, as its own Charts page loads more on scroll): up to four
    // pages, about a hundred games, so the chart runs on down the page.
    let mut games: Vec<Game> = Vec::new();
    let mut token: Option<String> = None;
    for _ in 0..4 {
        let page = match &token {
            Some(t) => format!("{url}&pageToken={}", enc(t)),
            None => url.clone(),
        };
        let d = match get(&page, cookie) {
            Ok(d) => d,
            // (A later page failing keeps what came.)
            Err(e) if games.is_empty() => return Err(e),
            Err(_) => break,
        };
        let before = games.len();
        for g in d.get("games").and_then(Value::as_array).into_iter().flatten().filter_map(game_of) {
            if !games.iter().any(|x| x.universe == g.universe) {
                games.push(g);
            }
        }
        token = d.get("nextPageToken").and_then(Value::as_str).filter(|t| !t.is_empty() && *t != "e30=").map(str::to_string);
        if token.is_none() || games.len() == before || games.len() >= 100 {
            break;
        }
    }
    Ok(games)
}

/// Roblox's game search, the one on roblox.com (no sign-in needed).
pub fn search(query: &str) -> Result<Vec<Game>, String> {
    let url = format!("https://apis.roblox.com/search-api/omni-search?searchQuery={}&sessionId={}&pageType=all", enc(query), session());
    let d = get(&url, None)?;
    Ok(d.get("searchResults")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|g| g.get("contentGroupType").and_then(Value::as_str) == Some("Game"))
        .flat_map(|g| g.get("contents").and_then(Value::as_array).cloned().unwrap_or_default())
        .filter_map(|v| game_of(&v))
        .collect())
}

#[derive(Default)]
pub struct HomeGames {
    pub continued: Vec<Game>,
    pub recommended: Vec<Game>,
}

fn home_universes(d: &Value, topic: i64, name: &str) -> Vec<i64> {
    let mut seen = std::collections::HashSet::new();
    d
        .get("sorts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| int(s, "topicId") == topic || text_of(s, "topic").eq_ignore_ascii_case(name))
        .flat_map(|s| s.get("recommendationList").and_then(Value::as_array).into_iter().flatten())
        .filter(|i| i.get("contentType").and_then(Value::as_str) == Some("Game"))
        .filter_map(|i| i.get("contentId").and_then(Value::as_i64))
        .filter(|u| *u > 0 && seen.insert(*u))
        .filter(|u| d["contentMetadata"]["Game"][u.to_string()]["isSponsored"].as_bool() != Some(true))
        .collect()
}

/// The account's two personalized Home rows in the order Roblox returns them.
pub fn home_games(cookie: &str) -> Result<HomeGames, String> {
    let d = read_post("https://apis.roblox.com/discovery-api/omni-recommendation", &serde_json::json!({ "pageType": "Home", "sessionId": session() }), Some(cookie))?;
    let continued = home_universes(&d, 100_000_003, "Continue");
    let mut recommended = home_universes(&d, 100_000_000, "Recommended for you");
    recommended.truncate(72);
    let mut ids: Vec<_> = continued.iter().chain(&recommended).copied().collect();
    ids.sort_unstable();
    ids.dedup();
    let mut by: HashMap<i64, Game> = ids.iter().filter_map(|&id| {
        let game = game_of(&d["contentMetadata"]["Game"][id.to_string()])?;
        (game.universe == id).then_some((id, game))
    }).collect();
    let missing: Vec<_> = ids.into_iter().filter(|id| !by.contains_key(id)).collect();
    for chunk in missing.chunks(50) {
        let ids: Vec<String> = chunk.iter().map(i64::to_string).collect();
        let g = get(&format!("https://games.roblox.com/v1/games?universeIds={}", ids.join(",")), None)?;
        for v in g.get("data").and_then(Value::as_array).into_iter().flatten() {
            let (universe, place, name) = (int(v, "id"), int(v, "rootPlaceId"), text_of(v, "name"));
            if place > 0 && !name.is_empty() {
                by.insert(universe, Game { universe, place, name, playing: int(v, "playing"), up: 0, down: 0, genre: String::new() });
            }
        }
    }
    let collect = |ids: Vec<i64>| ids.iter().filter_map(|u| by.get(u).cloned()).collect();
    Ok(HomeGames { continued: collect(continued), recommended: collect(recommended) })
}

fn text_of(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().trim().to_string()
}

/// The games' square icons by universe, 100 a call. WebP, as the covers (a sixth of a PNG's bytes).
pub fn icons(universes: &[i64]) -> HashMap<i64, String> {
    let (mut out, missing) = pics::known("icons-webp", universes);
    let mut learnt = HashMap::new();
    for chunk in missing.chunks(100) {
        let ids: Vec<String> = chunk.iter().map(i64::to_string).collect();
        let url = format!("https://thumbnails.roblox.com/v1/games/icons?universeIds={}&returnPolicy=PlaceHolder&size=150x150&format=Webp&isCircular=false", ids.join(","));
        let Ok(d) = get(&url, None) else { continue };
        for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
            if let Some(u) = v.get("imageUrl").and_then(Value::as_str).filter(|u| !u.is_empty()) {
                learnt.insert(int(v, "targetId"), u.to_string());
            }
        }
    }
    pics::learn("icons-webp", &learnt);
    out.extend(learnt);
    out
}

/// A game's pictures that Roblox shows: those its moderation passed ("Completed"). One it blocked comes as Roblox's
/// grey "unapproved" stand-in on a white ground (`…/UnapprovedImage/…`): Ryujin's first and last of six.
/// Pending and failed ones are left out with them.
fn shown_thumbnails(v: &Value) -> impl Iterator<Item = &Value> {
    v.get("thumbnails").and_then(Value::as_array).into_iter().flatten().filter(|t| {
        t.get("state").and_then(Value::as_str) == Some("Completed") && t.get("imageUrl").and_then(Value::as_str).is_some_and(|u| !u.is_empty() && !u.contains("/UnapprovedImage/"))
    })
}

/// The games' wide pictures (16:9) by universe, in one of Roblox's sizes ("480x270", "768x432"), 50 a call. They need
/// no sign-in (checked 2026-11-11). WebP: 33 KB a 480×270 against the PNG's 183 KB, and Roblox's picture servers take
/// about 1.4 s for a PNG nobody near has asked for lately (measured from Vietnam, 2026-11-13); 0.8 s for the WebP.
pub fn covers(universes: &[i64], size: &str) -> HashMap<i64, String> {
    // (Kept by a name of its own since blocked pictures are left out: the ones learnt before may be the stand-in.)
    let kind = format!("covers-shown-{size}");
    let (mut out, missing) = pics::known(&kind, universes);
    let mut learnt = HashMap::new();
    for chunk in missing.chunks(50) {
        let ids: Vec<String> = chunk.iter().map(i64::to_string).collect();
        let url = format!("https://thumbnails.roblox.com/v1/games/multiget/thumbnails?universeIds={}&countPerUniverse=3&defaults=true&size={size}&format=Webp&isCircular=false", ids.join(","));
        let Ok(d) = get(&url, None) else { continue };
        for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
            let pic = shown_thumbnails(v).next().and_then(|t| t.get("imageUrl")).and_then(Value::as_str);
            if let Some(u) = pic {
                learnt.insert(int(v, "universeId"), u.to_string());
            }
        }
    }
    pics::learn(&kind, &learnt);
    out.extend(learnt);
    out
}

/// A game's own pictures (the ones its Roblox page turns through), wide, each once. No sign-in needed.
pub fn shots(universe: i64) -> Vec<String> {
    shots_with_assets(universe).into_iter().map(|(u, _)| u).collect()
}

/// `shots`, each with the id of the picture as it was uploaded (0 when Roblox names none): what `uploaded_picture`
/// fetches at its own size.
fn shots_with_assets(universe: i64) -> Vec<(String, i64)> {
    let url = format!("https://thumbnails.roblox.com/v1/games/multiget/thumbnails?universeIds={universe}&countPerUniverse=10&defaults=true&size=768x432&format=Webp&isCircular=false");
    let Ok(d) = get(&url, None) else { return Vec::new() };
    let mut out: Vec<(String, i64)> = Vec::new();
    for t in d.pointer("/data/0").into_iter().flat_map(shown_thumbnails) {
        let pic = t.get("imageUrl").and_then(Value::as_str).unwrap_or_default();
        if !pic.is_empty() && !out.iter().any(|(u, _)| u == pic) {
            out.push((pic.to_string(), int(t, "targetId").max(0)));
        }
    }
    out
}

/// The games' first wide pictures (768×432) by universe, each with the id of the picture as uploaded (0: none named).
fn covers_with_assets(universes: &[i64]) -> HashMap<i64, (String, i64)> {
    let mut out = HashMap::new();
    for chunk in universes.chunks(50) {
        let ids: Vec<String> = chunk.iter().map(i64::to_string).collect();
        let url = format!("https://thumbnails.roblox.com/v1/games/multiget/thumbnails?universeIds={}&countPerUniverse=3&defaults=true&size=768x432&format=Webp&isCircular=false", ids.join(","));
        let Ok(d) = get(&url, None) else { continue };
        for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
            let Some(t) = shown_thumbnails(v).next() else { continue };
            let pic = t.get("imageUrl").and_then(Value::as_str).unwrap_or_default();
            if !pic.is_empty() {
                out.insert(int(v, "universeId"), (pic.to_string(), int(t, "targetId").max(0)));
            }
        }
    }
    out
}

/// A game's gameplay clip, when its page has one: the asset of the first "GamePreviewVideo" among its media
/// (games.roblox.com/v1/games/{universe}/media, read 2026-11-13: type 86, the asset's id in `imageId`; Adopt Me has one,
/// most games none).
pub fn preview_video(universe: i64) -> Option<i64> {
    let d = get(&format!("https://games.roblox.com/v1/games/{universe}/media"), None).ok()?;
    d.get("data")?
        .as_array()?
        .iter()
        .find(|m| m.get("assetTypeId").and_then(Value::as_i64) == Some(86) && m.get("approved").and_then(Value::as_bool) != Some(false))?
        .get("imageId")?
        .as_i64()
        .filter(|id| *id > 0)
}

/// The gameplay clip of the game at `place`, its file on this PC (see `video_file`), when it has one.
pub fn place_clip(place: i64, dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let universe = int(&get(&format!("https://apis.roblox.com/universes/v1/places/{place}/universe"), None).ok()?, "universeId");
    if universe <= 0 {
        return None;
    }
    video_file(preview_video(universe)?, dir)
}

/// The clip's file on this PC, fetched the first time, without a sign-in. Roblox's own page plays a clip as HLS, its
/// best picture 1280×720: that one is kept, its parts as `{asset}-N.webm` and the file handed back `{asset}.parts`,
/// their names a line each (video.rs plays them in turn). The plain file its asset delivery names (`{asset}.webm`) is
/// only 640×360 (measured 2026-11-18 on three kept clips: VP9 at 640×360), soft on the Games tab's big tile; it is
/// what plays when Roblox gives no HLS for the clip. The folder keeps the newest clips up to CLIPS_MAX.
pub fn video_file(asset: i64, dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let file = dir.join(format!("{asset}.webm"));
    let list = dir.join(format!("{asset}.parts"));
    if let Ok(names) = std::fs::read_to_string(&list)
        && names.lines().all(|n| dir.join(n).metadata().is_ok_and(|m| m.len() > 0))
    {
        return Some(list);
    }
    std::fs::create_dir_all(dir).ok()?;
    if let Some(kept) = hls_clip(asset, dir, &list) {
        // (The small one kept by an earlier version goes.)
        let _ = std::fs::remove_file(&file);
        sweep_clips(dir, &kept);
        return Some(kept);
    }
    if file.metadata().is_ok_and(|m| m.len() > 0) {
        return Some(file);
    }
    let d = get(&format!("https://assetdelivery.roblox.com/v2/assetId/{asset}"), None).ok()?;
    let at = d.pointer("/locations/0/location")?.as_str()?;
    if !at.starts_with("https://") {
        return None;
    }
    let bytes = fetch(at, 64 << 20)?;
    std::fs::create_dir_all(dir).ok()?;
    let kept = if is_webm(&bytes) {
        keep(dir, &file, &bytes)?;
        file
    } else if bytes.starts_with(b"#EXTM3U") {
        hls_clip(asset, dir, &list)?
    } else {
        // (An error page isn't kept.)
        return None;
    };
    sweep_clips(dir, &kept);
    Some(kept)
}

/// A WebM starts with Matroska's mark.
fn is_webm(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
}

fn fetch(url: &str, most: u64) -> Option<Vec<u8>> {
    fetch_as("Game clip", url, most)
}

/// A file from Roblox's servers, `most` bytes of it at most; a failure is in error.log under `what`.
fn fetch_as(what: &str, url: &str, most: u64) -> Option<Vec<u8>> {
    let r = match agent().get(url).timeout(Duration::from_secs(180)).call() {
        Ok(r) => r,
        Err(e) => {
            crate::net::note_failed(what, url, &e.to_string());
            return None;
        }
    };
    let mut bytes = Vec::new();
    if let Err(e) = r.into_reader().take(most).read_to_end(&mut bytes) {
        crate::net::note_failed(what, url, &e.to_string());
        return None;
    }
    Some(bytes)
}

/// The name and square icon (its address) of the game a place belongs to. No sign-in needed.
pub fn place_game(place: i64) -> Option<(String, Option<String>)> {
    let universe = universe_of(place)?;
    // (games.roblox.com hides a title from a request that isn't signed in, "[TITLE UNAVAILABLE]"; develop.roblox.com
    // gives it, as `resolve` asks.)
    let g = get(&format!("https://develop.roblox.com/v1/universes/multiget?ids={universe}"), None).ok()?;
    let name = text_of(g.pointer("/data/0")?, "name");
    // (A game Roblox took down or made private is named "[TITLE UNAVAILABLE]": no name.)
    (!name.is_empty() && !name.starts_with("[TITLE UNAVAILABLE")).then(|| (name, icons(&[universe]).remove(&universe)))
}

/// The universe (the game) a place belongs to. No sign-in needed.
pub fn universe_of(place: i64) -> Option<i64> {
    let universe = int(&get(&format!("https://apis.roblox.com/universes/v1/places/{place}/universe"), None).ok()?, "universeId");
    (universe > 0).then_some(universe)
}

/// The banner of the game at `place` as it was uploaded, its file on this PC (`dir`/{asset}.img), fetched the first
/// time. Roblox's picture servers give a game's wide picture at 768×432 at most ("The requested size is invalid" to
/// any more, asked 2026-11-18); asset delivery gives the picture itself without a sign-in, 1024×576 (three games
/// asked that day): a third more dots each way, for Home's hero, where the 768 one was blown up and soft.
pub fn place_banner(place: i64, dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let universe = int(&get(&format!("https://apis.roblox.com/universes/v1/places/{place}/universe"), None).ok()?, "universeId");
    if universe <= 0 {
        return None;
    }
    let d = get(&format!("https://thumbnails.roblox.com/v1/games/multiget/thumbnails?universeIds={universe}&countPerUniverse=3&defaults=true&size=768x432&format=Webp&isCircular=false"), None).ok()?;
    let asset = shown_thumbnails(d.pointer("/data/0")?).next()?.get("targetId").and_then(Value::as_i64).filter(|id| *id > 0)?;
    uploaded_picture(asset, dir)
}

/// A game picture as it was uploaded (its asset id, from the picture servers' `targetId`), its file on this PC
/// (`dir`/{asset}.img), fetched the first time from asset delivery, which needs no sign-in: 1024×576 where the picture
/// servers stop at 768×432. Kept with the others in `dir` (Home's hero and the profiles' banners), the oldest going
/// past 150 MB (a picture is about 1 MB).
pub fn uploaded_picture(asset: i64, dir: &std::path::Path) -> Option<std::path::PathBuf> {
    if asset <= 0 {
        return None;
    }
    let file = dir.join(format!("{asset}.img"));
    if file.metadata().is_ok_and(|m| m.len() > 0) {
        return Some(file);
    }
    let d = get(&format!("https://assetdelivery.roblox.com/v2/assetId/{asset}"), None).ok()?;
    let at = d.pointer("/locations/0/location")?.as_str()?;
    if !at.starts_with("https://") {
        return None;
    }
    let bytes = fetch_as("Game banner", at, 16 << 20)?;
    if !crate::hooks::is_picture(&bytes) {
        crate::net::note_failed("Game banner", "https://assetdelivery.roblox.com/v2/assetId", &format!("what came isn't a picture ({} bytes)", bytes.len()));
        return None;
    }
    std::fs::create_dir_all(dir).ok()?;
    keep(dir, &file, &bytes)?;
    sweep_kept(dir, &file, 150 << 20);
    Some(file)
}

/// An emote's motion file (its KeyframeSequence, a binary Roblox file, rbxm.rs): the emote's own asset holds an
/// Animation whose AnimationId names it. Asset delivery gives both without a sign-in (measured 2026-11-20: the Salute
/// emote, 3360689775, and its motion, 10714389988: 89 keyframes of the R15 joints).
pub fn emote_motion(emote: i64) -> Result<Vec<u8>, String> {
    let one = |asset: i64| -> Result<Vec<u8>, String> {
        let d = get(&format!("https://assetdelivery.roblox.com/v2/assetId/{asset}"), None)?;
        let at = d.pointer("/locations/0/location").and_then(|v| v.as_str()).filter(|a| a.starts_with("https://")).ok_or("Roblox gave no file")?;
        fetch_as("Emote", at, 8 << 20).ok_or_else(|| "the file didn't come".to_string())
    };
    let first = one(emote)?;
    let doc = crate::rbxm::read(&first)?;
    if !doc.all("KeyframeSequence").is_empty() {
        return Ok(first);
    }
    let motion = doc.all("Animation").into_iter().find_map(|a| doc.text(a, "AnimationId").and_then(crate::rbxm::asset_id)).ok_or("no animation in it")?;
    one(motion)
}

/// Written whole or not at all.
fn keep(dir: &std::path::Path, file: &std::path::Path, bytes: &[u8]) -> Option<()> {
    // A temp name of its own: two fetches of the same clip at once (Home and Games, a hover again) wrote one temp file,
    // and the loser's rename failed with the clip there all along.
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let part = dir.join(format!("{}.{}-{n}.part", file.file_name()?.to_string_lossy(), std::process::id()));
    std::fs::write(&part, bytes).ok()?;
    if std::fs::rename(&part, file).is_ok() {
        return Some(());
    }
    let _ = std::fs::remove_file(&part);
    file.is_file().then_some(())
}

/// An HLS clip's parts, fetched as roblox.com's own game page does (seen 2026-11-13): asking asset delivery for the "hls" representation
/// gives a signed link on sc*.rbxcdn.com, and every playlist and part under it takes that same signature. The plain `/v2/assetId` link
/// (hls-segments.rbxcdn.com, unsigned) answers 403 to everyone. Each part is a whole WebM of about 6 s; the rendition kept is the tallest
/// Roblox lists (1280×720 today: the highest there is).
fn hls_clip(asset: i64, dir: &std::path::Path, list: &std::path::Path) -> Option<std::path::PathBuf> {
    // [{"format":"hls","majorVersion":"1","fidelity":"main"}], as the page sends it.
    const HLS: &str = "W3siZm9ybWF0IjoiaGxzIiwibWFqb3JWZXJzaW9uIjoiMSIsImZpZGVsaXR5IjoibWFpbiJ9XQ%3D%3D";
    let d = get(&format!("https://assetdelivery.roblox.com/v2/asset?Id={asset}&ContentRepresentationPriorityList={HLS}"), None).ok()?;
    let at = d.pointer("/locations/0/location")?.as_str()?;
    let (head, sign) = at.split_once('?')?;
    let base = head.rsplit_once('/')?.0;
    if !base.starts_with("https://") {
        return None;
    }
    let text = |url: &str| fetch(url, 1 << 20).and_then(|b| String::from_utf8(b).ok());
    let master = text(at)?;
    // #EXT-X-STREAM-INF:…,RESOLUTION=1280x720,… then its playlist on the next line.
    let mut best: Option<(u32, &str)> = None;
    let mut lines = master.lines();
    while let Some(line) = lines.next() {
        let Some(info) = line.strip_prefix("#EXT-X-STREAM-INF:") else { continue };
        let Some(uri) = lines.next() else { break };
        let tall = info
            .split(',')
            .find_map(|p| p.strip_prefix("RESOLUTION="))
            .and_then(|r| r.split_once('x'))
            .and_then(|(_, h)| h.parse::<u32>().ok())
            .unwrap_or(0);
        if best.is_none_or(|(b, _)| tall > b) {
            best = Some((tall, uri));
        }
    }
    let rendition = best?.1.split('?').next()?;
    let folder = rendition.rsplit_once('/').map_or("", |(f, _)| f);
    let playlist = text(&format!("{base}/{rendition}?{sign}"))?;
    let parts: Vec<&str> = playlist.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(|l| l.split('?').next()).collect();
    if parts.is_empty() || parts.len() > 64 {
        return None;
    }
    let mut names = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let url = if folder.is_empty() { format!("{base}/{part}?{sign}") } else { format!("{base}/{folder}/{part}?{sign}") };
        let bytes = fetch(&url, 32 << 20)?;
        if !is_webm(&bytes) {
            return None;
        }
        let name = format!("{asset}-{i}.webm");
        keep(dir, &dir.join(&name), &bytes)?;
        names.push(name);
    }
    keep(dir, list, names.join("\n").as_bytes())?;
    Some(list.to_path_buf())
}

/// The oldest clips go once the folder is past its size (never the one just fetched, nor its parts).
fn sweep_clips(dir: &std::path::Path, fresh: &std::path::Path) {
    sweep_kept(dir, fresh, 300 << 20)
}

/// The oldest files of a folder of kept ones go once it is past `most` bytes (never `fresh`, nor its parts).
fn sweep_kept(dir: &std::path::Path, fresh: &std::path::Path, most: u64) {
    let stem = fresh.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mine = |p: &std::path::Path| p == fresh || p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{stem}-")));
    let mut kept: Vec<(std::time::SystemTime, u64, std::path::PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    kept.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    let mut total = 0u64;
    for (_, len, path) in kept {
        total += len;
        if total > most && !mine(&path) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The avatar as a thing with depth: Roblox's own model of it (what its site turns with three.js), for mesh.rs to draw.
pub struct Solid {
    pub obj: String,
    pub mtl: String,
    /// The MTL's pictures, by the names it gives them.
    pub pictures: HashMap<String, Vec<u8>>,
    /// Where Roblox's camera stands, and the model's box.
    pub eye: [f32; 3],
    pub min: [f32; 3],
    pub max: [f32; 3],
    /// Roblox's address of this model: another look has another.
    pub file: String,
}

/// A file of Roblox's picture servers, by its hash. Which of the eight servers holds it is reckoned from the hash, as
/// Roblox's own page does (DevForum, "Using Roblox's avatar-3d API…", read 2026-11-11); should that reckoning have
/// changed, the others are tried.
fn cdn(hash: &str) -> Option<Vec<u8>> {
    if hash.is_empty() {
        return None;
    }
    // (A file named by its hash is the same file for ever: kept in the cache folder, the next look at the avatar reads
    // it here instead of from Roblox. Only a plain hash names a file.)
    // (Roblox's names may carry dashes and underscores ("30DAY-…"): with letters and digits only, nothing was ever kept,
    // a user's cache had no avatar-3d folder.)
    let kept = KEEP
        .get()
        .cloned()
        .flatten()
        .filter(|_| hash.len() <= 96 && hash.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .map(|d| d.join("avatar-3d").join(hash));
    if let Some(bytes) = kept.as_ref().and_then(|p| std::fs::read(p).ok()).filter(|b| !b.is_empty()) {
        return Some(bytes);
    }
    let got = cdn_fetch(hash);
    if let (Some(p), Some(b)) = (kept, got.as_ref()) {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&p, b);
    }
    got
}

fn cdn_fetch(hash: &str) -> Option<Vec<u8>> {
    let first = hash.bytes().take(38).fold(31u32, |i, b| i ^ b as u32) % 8;
    let found = std::iter::once(first).chain((0..8).filter(|n| *n != first)).find_map(|n| {
        let r = agent().get(&format!("https://t{n}.rbxcdn.com/{hash}")).call().ok()?;
        let mut out = Vec::new();
        r.into_reader().take(32 << 20).read_to_end(&mut out).ok()?;
        (!out.is_empty()).then_some(out)
    });
    if found.is_none() {
        crate::net::note_failed("Avatar 3D", "https://t?.rbxcdn.com/[file]", "none of Roblox's 8 servers gave it");
    }
    found
}

/// A user's avatar as a model. Roblox answers only a signed-in request (403 to any other, checked 2026-11-11), so the
/// answer's shape is the DevForum's, not one seen here with a real sign-in: { state, imageUrl } and, at that address,
/// { camera: { position }, aabb: { min, max }, obj, mtl, textures }. A model Roblox is still making (after a change)
/// is waited for: with `after` (the address of the model before a change) up to 45 s for another than that one, as
/// Roblox answers Pending while it makes the new one and, for a moment, still the one before (one took 10.7 s on a
/// real PC); without it 12 s.
pub fn solid(cookie: &str, user: i64, after: Option<&str>) -> Result<Solid, String> {
    // BLOXKEEP_SHOT_MODEL=dir: a hidden shot's model, from model.obj, model.mtl and the pictures beside them (every
    // other file there, by its name: Roblox's own have no ending).
    #[cfg(feature = "shot")]
    if let Ok(dir) = std::env::var("BLOXKEEP_SHOT_MODEL") {
        let dir = std::path::Path::new(&dir);
        let read = |n: &str| std::fs::read_to_string(dir.join(n)).map_err(|e| e.to_string());
        let mut pictures = HashMap::new();
        for f in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            if name != "model.obj" && name != "model.mtl" {
                pictures.insert(name, std::fs::read(f.path()).map_err(|e| e.to_string())?);
            }
        }
        return Ok(Solid { obj: read("model.obj")?, mtl: read("model.mtl")?, pictures, eye: [0.; 3], min: [0.; 3], max: [0.; 3], file: String::new() });
    }
    let began = std::time::Instant::now();
    let patience = Duration::from_secs(if after.is_some() { 45 } else { 12 });
    let asked = "https://thumbnails.roblox.com/v1/users/avatar-3d";
    let (mut file, mut before) = (String::new(), String::new());
    let state = loop {
        let d = get(&format!("{asked}?userId={user}"), Some(cookie))?;
        let state = text(&d, "state");
        if state == "Completed" {
            let url = text(&d, "imageUrl");
            if after != Some(url.as_str()) {
                file = url;
                break state;
            }
            before = url;
        } else if state != "Pending" {
            // (Error, Blocked, InReview…: Roblox makes none.)
            break state;
        }
        if began.elapsed() >= patience {
            break state;
        }
        std::thread::sleep(Duration::from_millis(1000));
    };
    // (No other model came: the change made none, and the one before stands.)
    if file.is_empty() {
        file = before;
    }
    if file.is_empty() {
        crate::net::note_failed("Avatar 3D", asked, &format!("Roblox gave no model in {:.0} s; its last answer: {}", began.elapsed().as_secs_f32(), if state.is_empty() { "none" } else { &state }));
        return Err(String::new());
    }
    let d = get(&file, None)?;
    let xyz = |path: &str| -> [f32; 3] {
        let at = |k: &str| d.pointer(&format!("{path}/{k}")).and_then(Value::as_f64).unwrap_or(0.) as f32;
        [at("x"), at("y"), at("z")]
    };
    let (obj, mtl) = both(|| cdn(&text(&d, "obj")), || cdn(&text(&d, "mtl")));
    // The newest model's file names, beside the kept files: a look that went wrong (R15 drawn apart from R6) can
    // be read back from the very files Roblox gave.
    if let Some(dir) = KEEP.get().cloned().flatten() {
        let _ = std::fs::write(dir.join("avatar-3d").join("last.json"), d.to_string());
    }
    let obj = String::from_utf8_lossy(&obj.ok_or("obj")?).to_string();
    let mtl = String::from_utf8_lossy(&mtl.ok_or("mtl")?).to_string();
    // The pictures the materials name (each name is the picture's hash).
    let mut names: Vec<_> = mtl.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        if !matches!(words.next(), Some("map_Kd" | "map_d")) {
            return None;
        }
        words.last().and_then(|path| path.rsplit(['/', '\\']).next()).map(str::to_string)
    }).collect();
    names.sort();
    names.dedup();
    let pictures: HashMap<String, Vec<u8>> = each(names, |n| cdn(&n).map(|b| (n, b))).into_iter().flatten().collect();
    // The shape can load even when Roblox failed to serve the clothing or face atlas.
    if mtl.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        if words.next()? != "map_Kd" { return None; }
        words.last()?.rsplit(['/', '\\']).next()
    }).any(|name| !pictures.contains_key(name)) {
        return Err("Avatar texture unavailable".into());
    }
    // (How long it took, when it was slow: error.log says where the time went without asking anyone.)
    let took = began.elapsed().as_secs_f32();
    if took > 4. {
        crate::net::note_worked(&format!("Avatar 3D: slow ({took:.1} s; {} pictures).", pictures.len()));
    }
    Ok(Solid { obj, mtl, pictures, eye: xyz("/camera/position"), min: xyz("/aabb/min"), max: xyz("/aabb/max"), file })
}

// ───────────────────────── moved here from the C# app ─────────────────────────
// Reads of Roblox the C# app made for the interface (its gameLooks and searchGames commands), now made here: they
// need nothing the app holds (no vault, no window), only Roblox's public answers.

/// Where what Roblox said may be kept between runs: the app's cache folder (--cache, from GpuiHost), none in a hidden
/// shot or the mock.
static KEEP: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();

pub fn keep_in(dir: Option<std::path::PathBuf>) {
    let _ = KEEP.set(dir);
}

/// A game's pictures, and when Roblox was asked for them (seconds since 1970).
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct GameLook {
    icon: String,
    cover: String,
    at: u64,
}

/// A week, as the C# app kept them (WikiLook.cs): the Games tab opens with its pictures at once.
const LOOKS_KEPT: u64 = 7 * 24 * 3600;

fn looks_book() -> &'static std::sync::Mutex<HashMap<i64, GameLook>> {
    static BOOK: std::sync::OnceLock<std::sync::Mutex<HashMap<i64, GameLook>>> = std::sync::OnceLock::new();
    BOOK.get_or_init(|| {
        // What was kept last time, when there is a place to keep it and it reads.
        let kept = KEEP.get().cloned().flatten().and_then(|d| std::fs::read_to_string(d.join("ui-game-looks.json")).ok()).and_then(|t| serde_json::from_str::<HashMap<i64, GameLook>>(&t).ok());
        std::sync::Mutex::new(kept.unwrap_or_default())
    })
}

fn now_secs() -> u64 {
    crate::time::now_secs().max(0) as u64
}

/// How each game is drawn, by its place: its square icon and its wide picture (the C# app's gameLooks, without the
/// colour it took from the icon, which this interface doesn't use). Kept a week, in the app's cache folder when there
/// is one; a game Roblox says nothing of is left out, and asked for again the next time.
pub fn looks(places: &[i64]) -> HashMap<i64, Value> {
    let now = now_secs();
    let missing: Vec<i64> = {
        let book = looks_book().hold();
        places.iter().copied().filter(|p| *p > 0 && !book.get(p).is_some_and(|l| now.saturating_sub(l.at) < LOOKS_KEPT)).collect()
    };
    if !missing.is_empty() {
        // Each place's universe (a dozen asks at a time), then the pictures of them all in two asks.
        let mut pairs: Vec<(i64, i64)> = Vec::new();
        for chunk in missing.chunks(12) {
            pairs.extend(each(chunk.to_vec(), |p| (p, get(&format!("https://apis.roblox.com/universes/v1/places/{p}/universe"), None).map(|d| int(&d, "universeId")).unwrap_or(0))));
        }
        let ids: Vec<i64> = pairs.iter().map(|x| x.1).filter(|u| *u > 0).collect();
        let (small, wide) = both(|| icons(&ids), || covers(&ids, "768x432"));
        let mut book = looks_book().hold();
        for (place, universe) in pairs {
            let (icon, cover) = (small.get(&universe).cloned().unwrap_or_default(), wide.get(&universe).cloned().unwrap_or_default());
            if !icon.is_empty() || !cover.is_empty() {
                book.insert(place, GameLook { icon, cover, at: now });
            }
        }
        // Out of date ones go, so the book doesn't grow with every game ever seen.
        book.retain(|_, l| now.saturating_sub(l.at) < LOOKS_KEPT);
        // Kept for the next run (through a file of its own beside the C# app's, written whole then put in place).
        if let Some(dir) = KEEP.get().cloned().flatten() {
            if let Ok(text) = serde_json::to_string(&*book) {
                let _ = std::fs::create_dir_all(&dir);
                let temp = dir.join("ui-game-looks.json.tmp");
                let r = std::fs::write(&temp, text).and_then(|_| std::fs::rename(&temp, dir.join("ui-game-looks.json")));
                crate::net::wrote("Game pictures list", &dir.join("ui-game-looks.json"), r);
            }
        }
    }
    let book = looks_book().hold();
    places.iter().filter_map(|p| book.get(p).map(|l| (*p, serde_json::json!({ "icon": l.icon, "cover": l.cover })))).collect()
}

/// What a game box holds, looked up (the C# app's resolveGame): refused with why ("errorKey", words.json), or a share
/// link, or the place with its name, maker, players now and icon as far as Roblox gives them. Roblox hides titles and
/// player counts from a request that isn't signed in, so names come from develop.roblox.com and the count needs a
/// sign-in (none: no count).
pub fn resolve(input: &str, cookie: Option<&str>) -> Value {
    let t = match crate::target::parse(input, "") {
        Ok(t) => t,
        Err(why) => return serde_json::json!({ "ok": false, "errorKey": why.key() }),
    };
    if t.share.is_some() {
        return serde_json::json!({ "ok": true, "kind": "share" });
    }
    let kind = if t.is_private() { "private" } else if t.job.is_some() { "server" } else { "game" };
    let universe = get(&format!("https://apis.roblox.com/universes/v1/places/{}/universe", t.place), None).map(|d| int(&d, "universeId")).unwrap_or(0);
    let mut out = serde_json::json!({ "ok": true, "kind": kind, "placeId": t.place, "name": null, "creator": null, "playing": null, "iconUrl": null });
    if universe > 0 {
        let (named, (count, pics)) = both(
            || get(&format!("https://develop.roblox.com/v1/universes/multiget?ids={universe}"), None),
            || both(|| get(&format!("https://games.roblox.com/v1/games?universeIds={universe}"), cookie), || icons(&[universe])),
        );
        let first = |d: Result<Value, String>| d.ok().and_then(|d| d.get("data").and_then(Value::as_array).and_then(|l| l.first().cloned()));
        // (A game Roblox names nothing for is left blank, as the app left it out.)
        if let Some(g) = first(named).filter(|g| !text(g, "name").is_empty()) {
            out["name"] = text(&g, "name").into();
            out["creator"] = text(&g, "creatorName").into();
            out["playing"] = first(count).map(|c| int(&c, "playing")).unwrap_or(0).into();
            out["iconUrl"] = pics.get(&universe).cloned().map(Value::from).unwrap_or(Value::Null);
        }
    }
    out
}

/// Games by name for a box that picks one (the C# app's searchGames): Roblox's own search, the first twelve, one row
/// a place, each with its icon. Fewer than two letters find nothing.
pub fn search_rows(query: &str) -> Vec<Value> {
    let query = query.trim();
    if query.chars().count() < 2 {
        return Vec::new();
    }
    let mut seen = std::collections::HashSet::new();
    let found: Vec<Game> = search(query).unwrap_or_default().into_iter().filter(|g| seen.insert(g.place)).take(12).collect();
    let pics = icons(&found.iter().map(|g| g.universe).filter(|u| *u > 0).collect::<Vec<_>>());
    found
        .into_iter()
        .map(|g| serde_json::json!({ "placeId": g.place, "universeId": g.universe, "name": g.name, "playing": g.playing, "iconUrl": pics.get(&g.universe).cloned().unwrap_or_default() }))
        .collect()
}

fn post(url: &str, body: &Value, cookie: Option<&str>) -> Result<Value, String> {
    send("POST", url, body, cookie)
}

/// What the account has done with a game: favourited it, and voted it up (true) or down (None: neither). As Roblox's
/// game page asks (games.roblox.com, both answer only a sign-in: 401 without, checked 2026-11-18). The third: whether
/// Roblox takes a vote from the account at all (`canVote`; false with reasonForNotVoteable set when it hasn't played
/// the game: a vote then answers 403 "Play game required", a real log).
pub fn game_mine(cookie: &str, universe: i64) -> Result<(Option<bool>, Option<bool>, Option<bool>), String> {
    let base = format!("https://games.roblox.com/v1/games/{universe}");
    let (fav, vote) = both(|| get(&format!("{base}/favorites"), Some(cookie)), || get(&format!("{base}/votes/user"), Some(cookie)));
    let vote = vote.ok();
    // Roblox's whole answer when it says this account can't vote (its fields beside canVote say why; none of them names
    // the account), so a "play it first" the person says is wrong can be read from error.log.
    if let Some(d) = vote.as_ref().filter(|d| d.get("canVote").and_then(Value::as_bool) == Some(false)) {
        crate::hooks::note(&format!("Game votes: Roblox says this account can't vote on universe {universe}: {d}"));
    }
    Ok((
        fav.ok().and_then(|d| d.get("isFavorited").and_then(Value::as_bool)),
        vote.as_ref().and_then(|d| d.get("userVote").and_then(Value::as_bool)),
        vote.as_ref().and_then(|d| d.get("canVote").and_then(Value::as_bool)),
    ))
}

/// Favourites the game or takes it out: the call Roblox's game page makes (its GameDetails script, read 2026-11-18).
pub fn set_favorite(cookie: &str, universe: i64, on: bool) -> Result<(), String> {
    post_ok(&format!("https://games.roblox.com/v1/games/{universe}/favorites"), &serde_json::json!({ "isFavorited": on }), Some(cookie))
}

/// Votes the game up or down (games.roblox.com's user-votes; it answers "XSRF token invalid" to a bare call, so it is
/// there, but its body is from Roblox's published games API, not seen with a real sign-in yet).
pub fn set_vote(cookie: &str, universe: i64, up: bool) -> Result<(), String> {
    send_text("PATCH", &format!("https://games.roblox.com/v1/games/{universe}/user-votes"), &serde_json::json!({ "vote": up }), Some(cookie)).map(|_| ())
}

/// Takes the account's vote on a game back. Roblox's own game page does it by voting again with "null": a second click
/// on the thumb already chosen posts /voting/vote?assetId=<place>&vote=null (its GameDetails script, read 2026-11-20).
/// That call first; www.roblox.com is out of reach in some countries (Vietnam), so the games API's user-votes with a
/// null vote after it. What Roblox then holds is read back by the caller, so a wrong answer can't stay on screen.
pub fn clear_vote(cookie: &str, universe: i64, place: i64) -> Result<(), String> {
    post_ok(&format!("https://www.roblox.com/voting/vote?assetId={place}&vote=null"), &serde_json::json!({}), Some(cookie)).or_else(|first| {
        // (Roblox's own answer is the one to tell: from Vietnam www.roblox.com refused the connection, then the games API
        // said 403 "Play game required", yet "can't be reached" was shown.)
        send_text("PATCH", &format!("https://games.roblox.com/v1/games/{universe}/user-votes"), &serde_json::json!({ "vote": null }), Some(cookie))
            .map(|_| ())
            .map_err(|second| if first == crate::net::UNREACHABLE || first.contains("Connection Failed") { second } else { first })
    })
}

/// Tells Roblox the account is on its site now, as roblox.com's own pages do (their PresenceRegistration script, read
/// 2026-11-18: this POST with these three fields every 30 s while the person is active; the interval and "enabled for
/// everyone" from apis.roblox.com/guac-v2/v1/bundles/user-heartbeats). It is what makes an account show online on the
/// website; the older presence.roblox.com register-app-presence is gone (404). `session` stands for the site's
/// session id (its cookie's `sessionid`, a UUID; the site sends "unknown" without one).
pub fn pulse(cookie: &str, session: &str) -> Result<(), String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let body = serde_json::json!({
        "clientSideTimestampEpochMs": now,
        "sessionInfo": { "sessionId": session },
        "locationInfo": { "websiteLocationInfo": { "url": "https://www.roblox.com/home" } },
    });
    post_ok("https://apis.roblox.com/user-heartbeats-api/pulse", &body, Some(cookie))
}

/// A POST whose answer is only its status: an empty or non-JSON 2xx is done (some of Roblox's answer with nothing).
#[track_caller]
fn post_ok(url: &str, body: &Value, cookie: Option<&str>) -> Result<(), String> {
    send_text("POST", url, body, cookie).map(|_| ())
}

/// A write to Roblox (POST, DELETE…), with the token it asks for.
#[track_caller]
fn send(method: &'static str, url: &str, body: &Value, cookie: Option<&str>) -> Result<Value, String> {
    match serde_json::from_str(&send_text(method, url, body, cookie)?) {
        Ok(answer) => Ok(answer),
        Err(e) => {
            crate::net::note_failed("Roblox tab", url, &format!("invalid JSON, line {}, column {}", e.line(), e.column()));
            Err(e.to_string())
        }
    }
}

/// The same write, its answer as it came (some of Roblox's answer with nothing).
fn send_text(method: &'static str, url: &str, body: &Value, cookie: Option<&str>) -> Result<String, String> {
    let out = send_text_once(method, url, body, cookie);
    if let Err(why) = &out {
        if why != crate::net::UNREACHABLE {
            crate::net::note_failed(&format!("Roblox tab ({method})"), url, why);
        }
    }
    out
}

fn send_text_once(method: &'static str, url: &str, body: &Value, cookie: Option<&str>) -> Result<String, String> {
    let url = &*routed(url, cookie);
    let cookie = cookie.filter(|c| !c.is_empty());
    // The core's protocol (roblox_web::send_with_csrf): the token kept for the session goes with the call, and a 403 that is
    // Roblox's CSRF refusal is asked again once with the token it gave.
    let configure = |req: &mut HttpRequest| plumb(req, cookie);
    match web::send_with_csrf(method, url, cookie.unwrap_or(""), Some(&body.to_string()), Some(&configure), &Cancel::new(), realm_of(cookie)) {
        Ok(r) if r.status < 400 => {
            crate::net::calm(url);
            read_text(&r)
        }
        Ok(r) if r.status == 429 => {
            crate::net::cooled(url, rate_reset(&r));
            if url.contains("//presence.") {
                crate::net::rest(url, rate_reset(&r), "the Roblox tab");
            }
            Err(refused(url, 429, &r))
        }
        Ok(r) => Err(refused(url, r.status, &r)),
        Err(e) => Err(crate::net::unreachable("Roblox tab", url, &failed_words(e))),
    }
}

/// A write whose refusal comes back as Roblox's own words (its errors[0].message: "Display name is not appropriate",
/// "You can only change it once a week"…), for a change the person typed; written to error.log as every refusal is.
fn send_said(method: &'static str, url: &str, body: &Value, cookie: &str) -> Result<String, String> {
    let url = &*routed(url, Some(cookie));
    let configure = |req: &mut HttpRequest| plumb(req, Some(cookie));
    match web::send_with_csrf(method, url, cookie, Some(&body.to_string()), Some(&configure), &Cancel::new(), realm_of(Some(cookie))) {
        Ok(r) if r.status < 400 => read_text(&r),
        Ok(r) => {
            let code = refused(url, r.status, &r);
            let said = serde_json::from_slice::<Value>(&r.body)
                .ok()
                .and_then(|v| v.pointer("/errors/0/message").and_then(Value::as_str).map(str::to_string))
                .filter(|m| !m.trim().is_empty());
            Err(said.unwrap_or(code))
        }
        Err(e) => Err(crate::net::unreachable("Roblox tab", url, &failed_words(e))),
    }
}

/// How long a 429 says to wait: its x-ratelimit-reset or Retry-After, in seconds.
fn rate_reset(r: &HttpResponse) -> Option<std::time::Duration> {
    ["x-ratelimit-reset", "Retry-After"]
        .iter()
        .find_map(|h| r.headers_named(h).next().and_then(|v| v.split(',').next()?.trim().parse::<u64>().ok()))
        .map(|s| std::time::Duration::from_secs(s.max(1)))
}

/// A friend as the Friends page shows them: who, and where Roblox says they are (`kind`: 0 offline, 1 online, 2 in a
/// game, 3 in Studio). The game and its server are empty when the friend's privacy hides them from the asking account.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Friend {
    pub id: i64,
    pub name: String,
    pub display: String,
    pub face: String,
    /// Their face with the profile frame they wear on Roblox (Roblox Plus), as Roblox draws it; empty when none.
    pub framed: String,
    pub kind: i64,
    pub game: String,
    pub game_icon: String,
    /// The game's wide picture (16:9), for the lane friends in it stand in.
    pub game_cover: String,
    pub place: i64,
    pub universe: i64,
    pub job: String,
    /// What this PC has kept of them (friend_shifts): when it last saw them online (0: never yet), and the game it has
    /// seen them in most. Roblox shows neither.
    pub seen: i64,
    pub usual: String,
    /// In a game: since when they are in it, as this PC saw them go in (0: not in one, or already in it when first seen:
    /// Roblox doesn't say when they joined).
    pub since: i64,
    /// A friend request: when it was sent (unix seconds, 0: not known).
    pub sent: i64,
}

/// When a request was sent: its friendRequest.sentAt ("2024-03-24T02:25:33.095Z"), as Roblox's own friends
/// store keeps it.
fn sent_at(v: &Value) -> i64 {
    v.pointer("/friendRequest/sentAt").and_then(Value::as_str).and_then(crate::time::iso_secs).unwrap_or(0)
}

fn text(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().trim().to_string()
}

/// The ids of a user's friends: the paged list (Roblox's advice since accounts can have 1,000), else the old whole one.
fn friend_ids(cookie: &str, user: i64) -> Result<Vec<i64>, String> {
    let mut out: Vec<i64> = Vec::new();
    let mut cursor = String::new();
    for page in 0..20 {
        let mut url = format!("https://friends.roblox.com/v1/users/{user}/friends/find?userSort=1&limit=50");
        if !cursor.is_empty() {
            url += &format!("&cursor={}", enc(&cursor));
        }
        let d = match get(&url, Some(cookie)) {
            Ok(d) => d,
            Err(_) if page == 0 => {
                let d = get(&format!("https://friends.roblox.com/v1/users/{user}/friends"), Some(cookie))?;
                return Ok(d.get("data").and_then(Value::as_array).into_iter().flatten().map(|v| int(v, "id")).filter(|i| *i > 0).collect());
            }
            Err(e) => return Err(e),
        };
        out.extend(d.get("PageItems").and_then(Value::as_array).into_iter().flatten().map(|v| int(v, "id")).filter(|i| *i > 0));
        cursor = text(&d, "NextCursor");
        if cursor.is_empty() {
            break;
        }
    }
    out.dedup();
    Ok(out)
}

/// Faces of the players in public servers, by the tokens the server list gives for them (Roblox's own server cards ask
/// the same: the thumbnails batch, type AvatarHeadShot), 100 a call. A face Roblox is still drawing is left out: the
/// card keeps its plain circle.
pub fn token_faces(tokens: &[String]) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for chunk in tokens.chunks(100) {
        let body: Vec<Value> = chunk
            .iter()
            .map(|t| serde_json::json!({ "requestId": t, "token": t, "type": "AvatarHeadShot", "size": "150x150", "format": "Png", "isCircular": false }))
            .collect();
        let Ok(d) = read_post("https://thumbnails.roblox.com/v1/batch", &Value::Array(body), None) else { continue };
        for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
            if v.get("state").and_then(Value::as_str) != Some("Completed") {
                continue;
            }
            if let (Some(t), Some(u)) = (v.get("requestId").and_then(Value::as_str), v.get("imageUrl").and_then(Value::as_str).filter(|u| !u.is_empty())) {
                out.insert(t.to_string(), u.to_string());
            }
        }
    }
    out
}

/// A person found by name on Roblox (Quick search): id, @name, display name, face.
#[derive(Clone, Debug, Default)]
pub struct Person {
    pub id: i64,
    pub name: String,
    pub display: String,
    pub face: String,
}

/// Roblox's people search (its site's search box, users.roblox.com/v1/users/search), the first 10, with their faces.
pub fn search_people(keyword: &str) -> Result<Vec<Person>, String> {
    let k: String = url::form_urlencoded::byte_serialize(keyword.trim().as_bytes()).collect();
    let d = get(&format!("https://users.roblox.com/v1/users/search?keyword={k}&limit=10"), None)?;
    let mut out: Vec<Person> = d
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|v| Person { id: int(v, "id"), name: text(v, "name"), display: text(v, "displayName"), face: String::new() })
        .filter(|p| p.id > 0)
        .collect();
    let ids: Vec<i64> = out.iter().map(|p| p.id).collect();
    let pics = faces(&ids);
    for p in &mut out {
        p.face = pics.get(&p.id).cloned().unwrap_or_default();
    }
    Ok(out)
}

/// The square faces of users, 100 a call.
fn faces(users: &[i64]) -> HashMap<i64, String> {
    let (mut out, missing) = pics::known("faces", users);
    // A face Roblox is still drawing ("Pending": every avatar change, a fitting saved too, has it draw them all again)
    // is asked again, as thumbs_from does and Roblox's own pages do: the profile's ring showed the whole avatar in
    // the face's place after a save.
    let got = each(missing.chunks(100).collect(), |chunk: &[i64]| {
        let ids: Vec<String> = chunk.iter().map(i64::to_string).collect();
        let url = format!("https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={}&size=150x150&format=Png&isCircular=false", ids.join(","));
        let mut kept: Vec<Value> = Vec::new();
        for round in 0..4 {
            let d = get(&url, None)?;
            let all = d.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
            let pending = all.iter().any(|v| v.get("state").and_then(Value::as_str) == Some("Pending"));
            kept.extend(all.into_iter().filter(|v| v.get("state").and_then(Value::as_str) != Some("Pending")));
            if !pending || round == 3 {
                break;
            }
            std::thread::sleep(Duration::from_millis(1500));
        }
        Ok::<Value, String>(serde_json::json!({ "data": kept }))
    });
    let mut learnt = HashMap::new();
    for d in got.into_iter().flatten() {
        // Only a face Roblox has made: a moderated one ("Blocked") comes as Roblox's crossed-out picture, which read as
        // a broken image on a card; without it the card shows the friend's first letter.
        for v in d.get("data").and_then(Value::as_array).into_iter().flatten().filter(|v| v.get("state").and_then(Value::as_str).is_none_or(|s| s == "Completed")) {
            if let Some(u) = v.get("imageUrl").and_then(Value::as_str).filter(|u| !u.is_empty()) {
                learnt.insert(int(v, "targetId"), u.to_string());
            }
        }
    }
    pics::learn("faces", &learnt);
    out.extend(learnt);
    out
}

/// An account's friends with where each is now, as that account may see it. The list and where they are must come;
/// the names, faces and game icons are extras (a friend without them still shows, by id).
pub fn friends(cookie: &str, user: i64) -> Result<Vec<Friend>, String> {
    #[cfg(feature = "shot")]
    if let Some(list) = friends_fixture() {
        return Ok(dress(list));
    }
    let ids = friend_ids(cookie, user)?;
    let mut list: Vec<Friend> = ids.iter().map(|id| Friend { id: *id, ..Default::default() }).collect();
    // Where they are, their names and their faces: asked together (where they are: fifty an ask, the most
    // presence.roblox.com takes, as the core's get_presence asks).
    let fifties = || ids.chunks(PRESENCE_MOST).collect::<Vec<&[i64]>>();
    let ((places, names), pictures) = both(
        || {
            both(
                || each(fifties(), |chunk| read_post("https://presence.roblox.com/v1/presence/users", &serde_json::json!({ "userIds": chunk }), Some(cookie))),
                || names(&ids),
            )
        },
        || both(|| faces(&ids), || framed_faces(cookie, &ids)),
    );
    let (pictures, framed) = pictures;
    for d in places {
        put_places(&mut list, &d?);
    }
    for f in &mut list {
        if let Some((name, display)) = names.get(&f.id) {
            f.name = name.clone();
            f.display = display.clone();
        }
        if let Some(u) = pictures.get(&f.id) {
            f.face = u.clone();
        }
        if let Some(u) = framed.get(&f.id) {
            f.framed = u.clone();
        }
    }
    Ok(dress(list))
}

/// roblox.com's own people lookup (its friends and followers pages ask it): names for 200 people an ask, no sign-in.
/// Roblox allows it 900 asks a minute; users.roblox.com/v1/users refused 8 of 12 asks sent together and, asked one
/// after another, every ask after the third for about 20 s (measured 2026-12-19), so a page of a few hundred people
/// lost every name to its 429s.
const PROFILES: &str = "https://apis.roblox.com/user-profile-api/v1/user/profiles/get-profiles";
/// The most ids one profiles ask takes: 201 or more is answered 200 with no profiles at all (measured 2026-12-19).
const PROFILES_MOST: usize = 200;

/// Each person's (name, display name), as many as Roblox names; asked `PROFILES_MOST` at a time, together. The few
/// it leaves unnamed (an id nobody has, an account it won't show) are asked of users.roblox.com, a hundred an ask.
pub fn names(ids: &[i64]) -> HashMap<i64, (String, String)> {
    let mut out = HashMap::new();
    let chunks: Vec<&[i64]> = ids.chunks(PROFILES_MOST).collect();
    let asks = each(chunks, |chunk| read_post(PROFILES, &serde_json::json!({ "userIds": chunk, "fields": ["names.username", "names.displayName"] }), None));
    for d in asks.into_iter().flatten() {
        put_profile_names(&mut out, &d);
    }
    let left: Vec<i64> = ids.iter().copied().filter(|id| !out.contains_key(id)).collect();
    if !left.is_empty() {
        let chunks: Vec<&[i64]> = left.chunks(100).collect();
        for d in each(chunks, |chunk| read_post("https://users.roblox.com/v1/users", &serde_json::json!({ "userIds": chunk, "excludeBannedUsers": false }), None)).into_iter().flatten() {
            for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
                let name = text(v, "name");
                if !name.is_empty() {
                    out.insert(int(v, "id"), (name, text(v, "displayName")));
                }
            }
        }
    }
    out
}

/// A profiles answer's names into `out`: "profileDetails" [{ userId, names { username, displayName } }]; an id
/// Roblox names no one is there with null names and is left out.
fn put_profile_names(out: &mut HashMap<i64, (String, String)>, d: &Value) {
    for v in d.get("profileDetails").and_then(Value::as_array).into_iter().flatten() {
        let names = v.get("names").cloned().unwrap_or(Value::Null);
        let name = text(&names, "username");
        if name.is_empty() {
            continue;
        }
        let display = text(&names, "displayName");
        out.insert(int(v, "userId"), (name.clone(), if display.is_empty() { name } else { display }));
    }
}

/// The most ids one ask of presence.roblox.com takes: Roblox refuses 51 ("Too many User Ids being sent in the request.",
/// HTTP 400), as the core's get_presence (core/roblox_api/lookups.rs) records.
const PRESENCE_MOST: usize = 50;

/// Where presence.roblox.com says each of the people is (an answer to its users ask), into the list.
fn put_places(list: &mut [Friend], d: &Value) {
    for v in d.get("userPresences").and_then(Value::as_array).into_iter().flatten() {
        let id = int(v, "userId");
        if let Some(f) = list.iter_mut().find(|f| f.id == id) {
            f.kind = int(v, "userPresenceType");
            f.game = if f.kind == 2 { text(v, "lastLocation") } else { String::new() };
            f.place = if int(v, "placeId") > 0 { int(v, "placeId") } else { int(v, "rootPlaceId") };
            f.universe = int(v, "universeId");
            f.job = text(v, "gameId");
        }
    }
}

/// Where Roblox says each of these people is now, as the signed-in account may see it (their privacy can hide the
/// game: in one, with none named), fifty an ask.
fn place_people(cookie: &str, list: &mut [Friend]) -> Result<(), String> {
    let ids: Vec<i64> = list.iter().map(|f| f.id).collect();
    for d in each(ids.chunks(PRESENCE_MOST).collect::<Vec<&[i64]>>(), |chunk| read_post("https://presence.roblox.com/v1/presence/users", &serde_json::json!({ "userIds": chunk }), Some(cookie))) {
        put_places(list, &d?);
    }
    Ok(())
}

/// Where one person is now, for their profile's line: online, in a game (which, with its icon) or in Studio, as the
/// signed-in account may see it. BLOXKEEP_SHOT_WHERE=kind|game|universeId|placeId: a hidden shot's answer.
pub fn whereabouts(cookie: &str, user: i64) -> Result<Friend, String> {
    let mut f = Friend { id: user, ..Default::default() };
    #[cfg(feature = "shot")]
    let shot = std::env::var("BLOXKEEP_SHOT_WHERE").ok();
    #[cfg(not(feature = "shot"))]
    let shot: Option<String> = None;
    if let Some(v) = shot {
        let p: Vec<&str> = v.split('|').collect();
        let num = |i: usize| p.get(i).and_then(|s| s.trim().parse::<i64>().ok()).unwrap_or(0);
        f.kind = num(0);
        f.game = p.get(1).map(|s| s.to_string()).unwrap_or_default();
        f.universe = num(2);
        f.place = num(3);
    } else {
        place_people(cookie, std::slice::from_mut(&mut f))?;
    }
    if f.universe > 0 {
        if let Some(u) = icons(&[f.universe]).remove(&f.universe) {
            f.game_icon = u;
        }
    }
    Ok(f)
}

/// The friend requests waiting for the signed-in account, newest first (the first 50).
pub fn requests(cookie: &str) -> Result<Vec<Friend>, String> {
    #[cfg(feature = "shot")]
    if let Some(list) = fixture_people("requests") {
        return Ok(dress(list));
    }
    let d = get("https://friends.roblox.com/v1/my/friends/requests?limit=50&friendRequestSort=1", Some(cookie))?;
    let list = d
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| int(v, "id") > 0)
        .map(|v| Friend { id: int(v, "id"), name: text(v, "name"), display: text(v, "displayName"), sent: sent_at(v), ..Default::default() })
        .collect();
    Ok(dress(list))
}

/// The people who follow a user ("followers") or whom the user follows ("followings"), newest first (the first 50).
/// Roblox gives these lists only to a signed-in request.
pub fn follows(cookie: &str, user: i64, which: &str) -> Result<Vec<Friend>, String> {
    #[cfg(feature = "shot")]
    if let Some(list) = fixture_people(which) {
        return Ok(dress(list));
    }
    let d = get(&format!("https://friends.roblox.com/v1/users/{user}/{which}?limit=50&sortOrder=Desc"), Some(cookie))?;
    let mut list: Vec<Friend> = d
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| int(v, "id") > 0)
        .map(|v| Friend { id: int(v, "id"), name: text(v, "name"), display: text(v, "displayName"), ..Default::default() })
        .collect();
    // (Where each is, as the Friends page shows it; without it they still show.)
    if let Err(e) = place_people(cookie, &mut list) {
        crate::net::note_worked(&format!("Roblox tab: where the {which} are not given by Roblox ({e})."));
    }
    Ok(dress(list))
}

/// Whether the signed-in account follows `user` (friends.roblox.com's following-exists, as Roblox's own API
/// description gives it). BLOXKEEP_SHOT_FOLLOW=1|0: a hidden shot's answer.
pub fn following(cookie: &str, user: i64) -> Result<bool, String> {
    #[cfg(feature = "shot")]
    if let Ok(v) = std::env::var("BLOXKEEP_SHOT_FOLLOW") {
        return Ok(v == "1");
    }
    let d = read_post("https://friends.roblox.com/v1/user/following-exists", &serde_json::json!({ "targetUserIds": [user] }), Some(cookie))?;
    Ok(d.get("followings").and_then(Value::as_array).into_iter().flatten().any(|f| int(f, "userId") == user && f.get("isFollowing").and_then(Value::as_bool) == Some(true)))
}

/// One of a game's events, with all Roblox's game page shows for it: its picture, its kind ("New content", "Challenge"),
/// its name and the line under it, the longer words, when it starts and ends (seconds), how many said they are going
/// and whether the account did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameEvent {
    pub id: String,
    pub title: String,
    pub sub: String,
    pub about: String,
    pub kind: String,
    pub start: i64,
    pub end: i64,
    pub going: bool,
    /// The event's own picture (its first thumbnail, by rank), else the game's.
    pub media: i64,
    pub pic: String,
    /// "Going" on Roblox's counter; None when it couldn't be read.
    pub count: Option<i64>,
}

/// A game's events that are on or still to come, soonest first, as Roblox's game page lists them: virtual-events v2's
/// experience-events (what RoSeal asks; RoValra asks v1 with the same fields), else v3's game-events. Then each one's
/// picture (thumbnails' assets, the game's own when it has none) and its going count (v1's rsvps/counters).
/// BLOXKEEP_SHOT_EVENTS=file.json: a hidden shot's list (pictures and counts still asked).
pub fn game_events(cookie: &str, universe: i64) -> Result<Vec<GameEvent>, String> {
    let now = crate::time::now_secs();
    #[cfg(feature = "shot")]
    if let Ok(path) = std::env::var("BLOXKEEP_SHOT_EVENTS") {
        let d: Value = serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let mut list = read_events(&d, now);
        event_pictures(&mut list, universe);
        // (A shot's going counts: "goingCount" on its items.)
        for e in &mut list {
            e.count = d.get("data").and_then(Value::as_array).into_iter().flatten().find(|v| text(v, "id") == e.id).and_then(|v| v.get("goingCount")).and_then(Value::as_i64);
        }
        return Ok(list);
    }
    let v2 = format!("https://apis.roblox.com/virtual-events/v2/universes/{universe}/experience-events?endsAfter={}&visibility=public&limit=25", enc(&crate::time::iso(now)));
    let d = match get(&v2, Some(cookie)) {
        Ok(d) => d,
        Err(_) => get(&format!("https://apis.roblox.com/virtual-events/v3/universes/{universe}/game-events?pageSize=20"), Some(cookie))?,
    };
    let mut list = read_events(&d, now);
    event_pictures(&mut list, universe);
    let ids: Vec<String> = list.iter().take(9).map(|e| e.id.clone()).collect();
    let counts: HashMap<String, i64> = each(ids, |id| {
        let n = get(&format!("https://apis.roblox.com/virtual-events/v1/virtual-events/{id}/rsvps/counters"), Some(cookie)).ok()?.pointer("/counters/going")?.as_i64()?;
        Some((id, n))
    })
    .into_iter()
    .flatten()
    .collect();
    for e in &mut list {
        e.count = counts.get(&e.id).copied();
    }
    crate::net::note_worked(&format!("Game events read ({} on or to come, {} with a picture of their own, {} counts).", list.len(), list.iter().filter(|e| e.media > 0).count(), counts.len()));
    Ok(list)
}

/// Each event's picture: its own (thumbnails' assets at 768x432, 420x420 when Roblox refuses that size), else the
/// game's first.
fn event_pictures(list: &mut [GameEvent], universe: i64) {
    let ids: Vec<i64> = list.iter().filter(|e| e.media > 0).map(|e| e.media).collect();
    let mut got: HashMap<i64, String> = HashMap::new();
    if !ids.is_empty() {
        for size in ["768x432", "420x420"] {
            if let Ok(g) = asset_pictures(&ids, size) {
                got = g;
                break;
            }
        }
    }
    let game = if list.iter().any(|e| !got.contains_key(&e.media)) { shots(universe).into_iter().next().unwrap_or_default() } else { String::new() };
    for e in list.iter_mut() {
        e.pic = got.get(&e.media).cloned().unwrap_or_else(|| game.clone());
    }
}

/// Image assets' pictures (thumbnails' assets, Webp at `size`): those Roblox finished; Err when it couldn't be asked.
pub fn asset_pictures(ids: &[i64], size: &str) -> Result<HashMap<i64, String>, String> {
    let mut got = HashMap::new();
    for part in ids.chunks(100) {
        let list: Vec<String> = part.iter().map(i64::to_string).collect();
        let url = format!("https://thumbnails.roblox.com/v1/assets?assetIds={}&returnPolicy=PlaceHolder&size={size}&format=Webp&isCircular=false", list.join(","));
        let d = get(&url, None)?;
        for t in d.get("data").and_then(Value::as_array).into_iter().flatten() {
            let pic = text(t, "imageUrl");
            // (A game's private image comes back "Completed" with Roblox's grey stand-in: no picture at all.)
            if !pic.is_empty() && text(t, "state") == "Completed" && !pic.contains("/PrivateImage/") {
                got.insert(int(t, "targetId"), pic);
            }
        }
    }
    Ok(got)
}

/// Whether Roblox still takes `cookie` as signed in (users' own "authenticated", as the website asks): Ok(true) signed
/// in, Ok(false) Roblox said 401, Err when it couldn't say.
pub fn still_signed_in(cookie: &str) -> Result<bool, String> {
    let url = &*routed("https://users.roblox.com/v1/users/authenticated", Some(cookie));
    let mut req = web::request("GET", url, Some(cookie), false, realm_of(Some(cookie)));
    plumb(&mut req, Some(cookie));
    match web::send(&req, &Cancel::new()) {
        Ok(r) if r.status == 401 => Ok(false),
        Ok(r) if r.status < 400 => Ok(true),
        Ok(r) => Err(format!("Roblox {}", r.status)),
        Err(e) => Err(failed_words(e)),
    }
}

/// Where Roblox keeps pictures a game made private (the thumbnails answer its grey stand-in for them), asked the way
/// Roblox's own client asks while playing it: signed in as an account in that game, with the game's place
/// (Roblox-Place-Id). Each answer is the picture's address on Roblox's servers. Ids it refuses are left out.
pub fn private_pictures(cookie: &str, place: i64, ids: &[i64]) -> Result<HashMap<i64, String>, String> {
    private_assets(cookie, place, ids, "Image")
}

/// `private_pictures` for assets of any kind (`kind`: "Image", "Mesh"…): a 3D view's meshes are asked for the same way.
pub fn private_assets(cookie: &str, place: i64, ids: &[i64], kind: &str) -> Result<HashMap<i64, String>, String> {
    let mut got = HashMap::new();
    for part in ids.chunks(50) {
        let body = Value::Array(part.iter().map(|i| serde_json::json!({ "assetId": i, "requestId": i.to_string(), "assetType": kind })).collect());
        let url = &*routed("https://assetdelivery.roblox.com/v1/assets/batch", Some(cookie));
        let configure = |req: &mut HttpRequest| {
            plumb(req, Some(cookie));
            req.add_header("Roblox-Place-Id", &place.to_string());
            req.add_header("Roblox-Browser-Asset-Request", "false");
        };
        let r = web::send_with_csrf("POST", url, cookie, Some(&body.to_string()), Some(&configure), &Cancel::new(), realm_of(Some(cookie)))
            .map_err(|e| crate::net::unreachable("Game stats pictures", url, &failed_words(e)))?;
        if r.status >= 400 {
            return Err(refused(url, r.status, &r));
        }
        let d: Value = serde_json::from_str(&read_text(&r)?).map_err(|e| e.to_string())?;
        let mut refused: Option<String> = None;
        for one in d.as_array().into_iter().flatten() {
            let id = one.get("requestId").and_then(Value::as_str).and_then(|s| s.parse::<i64>().ok());
            // (The answer's own "location"; an older one listed them under "locations".)
            let at = one
                .get("location")
                .and_then(Value::as_str)
                .or_else(|| one.get("locations").and_then(Value::as_array).and_then(|l| l.first()).and_then(|l| l.get("location")).and_then(Value::as_str));
            match (id, at) {
                (Some(id), Some(at)) if at.starts_with("https://") => {
                    got.insert(id, at.to_string());
                }
                _ => {
                    refused.get_or_insert_with(|| one.get("errors").map(Value::to_string).unwrap_or_default());
                }
            }
        }
        if let Some(why) = refused.filter(|w| !w.is_empty()) {
            crate::hooks::note(&format!("Game stats pictures: Roblox refused some for place {place}: {}", why.chars().take(200).collect::<String>()));
        }
    }
    Ok(got)
}

/// Going to an event or not (v1's rsvps, as RoValra's Notify me sends it).
pub fn set_going(cookie: &str, id: &str, going: bool) -> Result<(), String> {
    let url = format!("https://apis.roblox.com/virtual-events/v1/virtual-events/{id}/rsvps");
    send_text("POST", &url, &serde_json::json!({ "rsvpStatus": if going { "going" } else { "notGoing" } }), Some(cookie)).map(|_| ())
}

/// Roblox's list as the page shows it: an event that is over, or not for everyone (private, cancelled, held by
/// moderation), is left out; its name in the account's language when Roblox gave one. Reads v2's shape (data,
/// eventTime.startUtc, eventVisibility, eventStatus, eventCategories, thumbnails) and v3's (gameEvents, startTime).
pub fn read_events(d: &Value, now: i64) -> Vec<GameEvent> {
    let pick = |v: &Value, own: &str, plain: &str| Some(text(v, own)).filter(|t| !t.is_empty()).unwrap_or_else(|| text(v, plain));
    let first_by_rank = |v: &Value, list: &str, field: &str| -> Option<Value> {
        let mut all: Vec<&Value> = v.get(list).and_then(Value::as_array)?.iter().collect();
        all.sort_by_key(|x| int(x, "rank"));
        all.first().and_then(|x| x.get(field)).cloned()
    };
    let mut out: Vec<GameEvent> = d
        .get("data")
        .or_else(|| d.get("gameEvents"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| matches!(pick(v, "eventVisibility", "visibility").as_str(), "" | "public"))
        .filter(|v| matches!(text(v, "eventStatus").as_str(), "" | "active"))
        .filter_map(|v| {
            let time = |utc: &str, plain: &str| v.pointer(&format!("/eventTime/{utc}")).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| text(v, plain));
            let start = crate::time::iso_secs(&time("startUtc", "startTime"))?;
            let end = crate::time::iso_secs(&time("endUtc", "endTime")).unwrap_or(start);
            let title = pick(v, "displayTitle", "title");
            (end > now && !title.is_empty()).then(|| GameEvent {
                id: text(v, "id"),
                title,
                sub: pick(v, "displaySubtitle", "subtitle"),
                about: pick(v, "displayDescription", "description"),
                kind: first_by_rank(v, "eventCategories", "category").and_then(|c| c.as_str().map(str::to_string)).unwrap_or_default(),
                start,
                end,
                going: text(v, "userRsvpStatus") == "going",
                media: first_by_rank(v, "thumbnails", "mediaId").and_then(|m| m.as_i64().or_else(|| m.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0),
                pic: String::new(),
                count: None,
            })
        })
        .collect();
    out.sort_by_key(|e| e.start);
    out
}

/// Roblox's people search, the one on roblox.com (no sign-in needed): the first dozen.
pub fn people(query: &str) -> Result<Vec<Friend>, String> {
    let url = format!("https://apis.roblox.com/search-api/omni-search?verticalType=user&searchQuery={}&sessionId={}&pageType=all", enc(query), session());
    let d = get(&url, None)?;
    let list = d
        .get("searchResults")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|g| g.get("contentGroupType").and_then(Value::as_str) == Some("User"))
        .flat_map(|g| g.get("contents").and_then(Value::as_array).cloned().unwrap_or_default())
        .filter(|v| int(v, "contentId") > 0)
        .take(12)
        .map(|v| Friend { id: int(&v, "contentId"), name: text(&v, "username"), display: text(&v, "displayName"), ..Default::default() })
        .collect();
    Ok(dress(list))
}

/// The faces and the game icons, and a name for one Roblox named none.
fn dress(mut list: Vec<Friend>) -> Vec<Friend> {
    // Names: Roblox's requests, followers and followings lists now give only ids ("name" and "displayName" empty: the
    // a user's Requests showed numbers and a bare "@"), so they are asked as the friends list asks them (`names`).
    let nameless: Vec<i64> = list.iter().filter(|f| f.name.is_empty()).map(|f| f.id).collect();
    if !nameless.is_empty() {
        let got = names(&nameless);
        let mut named = 0;
        for f in list.iter_mut().filter(|f| f.name.is_empty()) {
            if let Some((name, display)) = got.get(&f.id) {
                f.name = name.clone();
                f.display = display.clone();
                named += 1;
            }
        }
        if named < nameless.len() {
            crate::net::note_worked(&format!("Roblox tab: {} of {} people's names not given by Roblox.", nameless.len() - named, nameless.len()));
        }
    }
    let want: Vec<i64> = list.iter().filter(|f| f.face.is_empty()).map(|f| f.id).collect();
    let got = faces(&want);
    let mut games: Vec<i64> = list.iter().filter(|f| f.universe > 0 && f.game_icon.is_empty()).map(|f| f.universe).collect();
    games.sort_unstable();
    games.dedup();
    let (pics, wide) = both(|| icons(&games), || covers(&games, "480x270"));
    for f in &mut list {
        if let Some(u) = got.get(&f.id) {
            f.face = u.clone();
        }
        if let Some(u) = pics.get(&f.universe) {
            f.game_icon = u.clone();
        }
        if let Some(u) = wide.get(&f.universe) {
            f.game_cover = u.clone();
        }
        if f.display.is_empty() {
            f.display = if f.name.is_empty() { f.id.to_string() } else { f.name.clone() };
        }
    }
    list
}

/// BLOXKEEP_SHOT_FRIENDS=file.json: a hidden shot's friends and requests, { friends: [{ id, name, displayName, kind, game,
/// placeId, universeId, jobId }], requests: [the same] }, since Roblox gives them only to a signed-in account.
#[cfg(feature = "shot")]
pub fn friends_fixture() -> Option<Vec<Friend>> {
    fixture_people("friends")
}

#[cfg(feature = "shot")]
fn fixture_people(key: &str) -> Option<Vec<Friend>> {
    let path = std::env::var("BLOXKEEP_SHOT_FRIENDS").ok()?;
    let d: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    Some(
        d.get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|v| Friend {
                id: int(v, "id"),
                name: text(v, "name"),
                display: text(v, "displayName"),
                kind: int(v, "kind"),
                game: text(v, "game"),
                place: int(v, "placeId"),
                universe: int(v, "universeId"),
                job: text(v, "jobId"),
                game_icon: text(v, "gameIcon"),
                face: text(v, "face"),
                // (In a game for a while: a shot's own spread of times, by id.)
                sent: sent_at(v),
                since: if int(v, "kind") == 2 { crate::time::now_secs() - 60 * (int(v, "id").rem_euclid(150) + 1) } else { 0 },
                ..Default::default()
            })
            .collect(),
    )
}

/// Something worn: its picture and name, and the fitting Roblox keeps with it (sent back as it came).
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub pic: String,
    /// Roblox's number for the kind of thing (8 a hat, 11 a shirt…).
    kind: i64,
    meta: Option<Value>,
}

/// What a worn thing is worth: Robux, whether it is a Limited, and the bundle it is a part of (0: none), whose price
/// this then is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Price {
    pub robux: i64,
    pub limited: bool,
    pub pack: i64,
}

/// What things are worth, by id: None when Roblox has no price for one (never sold, or given away and off sale).
pub type Worth = HashMap<i64, Option<Price>>;

/// Prices read since the app opened: an avatar read again (after a change, or by another tab) asks only for what is new.
fn price_book() -> &'static std::sync::Mutex<Worth> {
    static BOOK: std::sync::OnceLock<std::sync::Mutex<Worth>> = std::sync::OnceLock::new();
    BOOK.get_or_init(Default::default)
}

/// The most bundles looked up in one read (a call each).
const PACKS: usize = 16;

/// What worn things are worth (no sign-in needed), which Roblox doesn't add up. A thing on sale: its price. A Limited:
/// what it has sold for lately (Roblox's recent average price), not what resellers ask. A thing with no price of its
/// own (a body part, an animation): the price of the cheapest bundle it comes in, which the things worn from it share.
pub fn worth(ids: &[i64]) -> Result<Worth, String> {
    let mut book: Worth = price_book().hold().clone();
    let ask: Vec<i64> = ids.iter().copied().filter(|id| !book.contains_key(id)).collect();
    let mut loose: Vec<i64> = Vec::new();
    for part in ask.chunks(100) {
        let items: Vec<Value> = part.iter().map(|id| serde_json::json!({ "itemType": "Asset", "id": id })).collect();
        let d = read_post("https://catalog.roblox.com/v1/catalog/items/details", &serde_json::json!({ "items": items }), None)?;
        for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
            let id = int(v, "id");
            let limited = v.get("itemRestrictions").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).any(|r| r.starts_with("Limited"));
            let price = v.get("price").and_then(Value::as_i64);
            let status = v.get("priceStatus").and_then(Value::as_str).unwrap_or_default();
            let off = status == "Off Sale" || v.get("isOffSale").and_then(Value::as_bool) == Some(true);
            let one = |robux| Some(Price { robux, limited, pack: 0 });
            let got = if limited {
                let sold = get(&format!("https://economy.roblox.com/v1/assets/{id}/resale-data"), None).ok().map(|d| int(&d, "recentAveragePrice")).filter(|p| *p > 0);
                sold.or(price.filter(|p| *p > 0)).and_then(one)
            } else {
                match price {
                    Some(p) if p > 0 => one(p),
                    Some(_) if status == "Free" || !off => one(0),
                    Some(_) => None,
                    None => {
                        loose.push(id);
                        continue;
                    }
                }
            };
            book.insert(id, got);
        }
    }
    for (n, id) in loose.iter().enumerate() {
        // Another part of a bundle already found brought this one's price with it.
        if book.contains_key(id) {
            continue;
        }
        // Past the most, or Roblox not answering: left unknown this time, asked again the next.
        if n >= PACKS {
            break;
        }
        let Ok(d) = get(&format!("https://catalog.roblox.com/v1/assets/{id}/bundles?limit=10"), None) else { continue };
        let best = d
            .get("data")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|b| b.pointer("/product/priceInRobux").and_then(Value::as_i64).filter(|p| *p > 0).map(|p| (p, b)))
            .min_by_key(|(p, _)| *p);
        match best {
            Some((robux, b)) => {
                let price = Some(Price { robux, limited: false, pack: int(b, "id") });
                book.insert(*id, price);
                for it in b.get("items").and_then(Value::as_array).into_iter().flatten() {
                    let part = int(it, "id");
                    // A part looked up before with no bundle of its own to price it (a mood) takes this one's.
                    if text(it, "type") == "Asset" && loose.contains(&part) && !matches!(book.get(&part), Some(Some(_))) {
                        book.insert(part, price);
                    }
                }
            }
            None => {
                book.insert(*id, None);
            }
        }
    }
    let out: Worth = ids.iter().filter_map(|id| book.get(id).map(|p| (*id, *p))).collect();
    price_book().hold().extend(book);
    Ok(out)
}

/// Something owned, on a shelf of the inventory: `kind` is Roblox's name for what it is ("Hat", "ShirtAccessory").
#[derive(Clone, Debug, Default)]
pub struct Owned {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub pic: String,
}

/// The equipped background comes from Roblox's profile, separately from the avatar's worn assets. Asked signed in
/// (`viewer`, empty: not), as Roblox's own profile asks it.
pub fn profile_background(viewer: &str, user: i64) -> Result<Option<Owned>, String> {
    let profile = post(
        "https://apis.roblox.com/profile-platform-api/v1/profiles/get",
        &serde_json::json!({
            "profileType": "User",
            "profileId": user.to_string(),
            "components": [{ "component": "ProfileBackground" }],
        }),
        (!viewer.is_empty()).then_some(viewer),
    )?;
    let components = profile.get("components").and_then(Value::as_object).ok_or("Missing profile components")?;
    let Some(id) = components.get("ProfileBackground").and_then(|v| v.get("assetId")).and_then(Value::as_i64).filter(|id| *id > 0) else {
        return Ok(None);
    };
    let pic = thumbs("assets?size=768x432&assetIds=", &[id]).remove(&id).ok_or("Background image unavailable")?;
    Ok(Some(Owned { id, pic, ..Owned::default() }))
}

/// The inventory's shelves, as the avatar editor groups them: a key, and the kinds asked for together.
pub const SHELVES: [(&str, &str); 6] = [
    ("acc", "Hat,HairAccessory,FaceAccessory,NeckAccessory,ShoulderAccessory,FrontAccessory,BackAccessory,WaistAccessory"),
    ("clothes", "Shirt,Pants,TShirt,TShirtAccessory,ShirtAccessory,PantsAccessory,JacketAccessory,SweaterAccessory,ShortsAccessory,LeftShoeAccessory,RightShoeAccessory,DressSkirtAccessory"),
    ("body", "DynamicHead,Torso,RightArm,LeftArm,LeftLeg,RightLeg"),
    ("anim", "IdleAnimation,WalkAnimation,RunAnimation,JumpAnimation,FallAnimation,ClimbAnimation,SwimAnimation,MoodAnimation"),
    ("emote", "EmoteAnimation"),
    ("background", "AvatarBackground"),
];

/// A page (50) of what a user owns of those kinds, newest first, and the mark for the next page (empty: the last).
/// The sign-in lets an account see its own when its inventory is private.
pub fn inventory(cookie: &str, user: i64, kinds: &str, cursor: &str) -> Result<(Vec<Owned>, String), String> {
    let mut url = format!("https://inventory.roblox.com/v2/users/{user}/inventory?assetTypes={kinds}&limit=50&sortOrder=Desc");
    if !cursor.is_empty() {
        url += &format!("&cursor={}", enc(cursor));
    }
    let d = get(&url, Some(cookie))?;
    let mut list: Vec<Owned> = d
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| int(v, "assetId") > 0)
        .map(|v| Owned { id: int(v, "assetId"), name: text(v, "name"), kind: text(v, "assetType"), pic: String::new() })
        .collect();
    let ids: Vec<i64> = list.iter().map(|o| o.id).collect();
    let size = if kinds == "AvatarBackground" { "768x432" } else { "150x150" };
    let got = thumbs(&format!("assets?size={size}&assetIds="), &ids);
    for o in &mut list {
        o.pic = got.get(&o.id).cloned().unwrap_or_default();
    }
    Ok((list, text(&d, "nextPageCursor")))
}

/// The inventory's shelves past the avatar's, as Roblox's own inventory page lists them (its categories, RoSeal's copy
/// of them: a user found "a heap of shelves" missing): classic faces and heads, then what creators keep.
pub const LIBRARY: [(&str, &str); 7] = [
    ("inv.faces", "Face,Head"),
    ("inv.audio", "Audio"),
    ("inv.decals", "Decal"),
    ("inv.models", "Model"),
    ("inv.plugins", "Plugin"),
    ("inv.meshes", "MeshPart"),
    ("inv.videos", "Video"),
];

/// A page (50) of the bundles a user owns (bodies, animation packs, shoes, heads), newest first: catalog's
/// /v1/users/{id}/bundles, as Roblox's inventory asks it.
pub fn bundles_page(cookie: &str, user: i64, cursor: &str) -> Result<(Vec<Owned>, String), String> {
    let mut url = format!("https://catalog.roblox.com/v1/users/{user}/bundles?limit=50&sortOrder=Desc");
    if !cursor.is_empty() {
        url += &format!("&cursor={}", enc(cursor));
    }
    let d = get(&url, Some(cookie))?;
    let mut list: Vec<Owned> = d
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| int(v, "id") > 0)
        .map(|v| Owned { id: int(v, "id"), name: text(v, "name").trim().to_string(), kind: text(v, "bundleType"), pic: String::new() })
        .collect();
    let ids: Vec<i64> = list.iter().map(|o| o.id).collect();
    let got = thumbs("bundles/thumbnails?size=150x150&bundleIds=", &ids);
    for o in &mut list {
        o.pic = got.get(&o.id).cloned().unwrap_or_default();
    }
    Ok((list, text(&d, "nextPageCursor")))
}

/// A page (100) of the game passes a user owns: apis' game-passes/v1/users/{id}/game-passes, which pages by the last
/// pass's id (the mark for the next page; empty when the page wasn't full). Each pass's picture is its icon's.
pub fn passes_page(cookie: &str, user: i64, after: &str) -> Result<(Vec<Owned>, String), String> {
    let mut url = format!("https://apis.roblox.com/game-passes/v1/users/{user}/game-passes?count=100");
    if !after.is_empty() {
        url += &format!("&exclusiveStartId={}", enc(after));
    }
    let d = get(&url, Some(cookie))?;
    let rows: Vec<&Value> = d.get("gamePasses").and_then(Value::as_array).into_iter().flatten().filter(|v| int(v, "gamePassId") > 0).collect();
    let next = if rows.len() >= 100 { rows.last().map(|v| int(v, "gamePassId").to_string()).unwrap_or_default() } else { String::new() };
    let icons: Vec<i64> = rows.iter().map(|v| int(v, "iconAssetId")).filter(|i| *i > 0).collect();
    let got = thumbs("assets?size=150x150&assetIds=", &icons);
    let list = rows
        .into_iter()
        .map(|v| Owned { id: int(v, "gamePassId"), name: text(v, "name").trim().to_string(), kind: "GamePass".into(), pic: got.get(&int(v, "iconAssetId")).cloned().unwrap_or_default() })
        .collect();
    Ok((list, next))
}

/// A page (50) of the badges a user has won, newest first, and the mark for the next page (empty: the last): the
/// inventory's Badges shelf (badges.roblox.com's /v1/users/{id}/badges, with the sign-in so a private inventory answers
/// its owner).
pub fn badges_page(cookie: &str, user: i64, cursor: &str) -> Result<(Vec<Owned>, String), String> {
    let mut url = format!("https://badges.roblox.com/v1/users/{user}/badges?limit=50&sortOrder=Desc");
    if !cursor.is_empty() {
        url += &format!("&cursor={}", enc(cursor));
    }
    let d = get(&url, Some(cookie))?;
    let mut list: Vec<Owned> =
        d.get("data").and_then(Value::as_array).into_iter().flatten().filter(|v| int(v, "id") > 0).map(|v| Owned { id: int(v, "id"), name: text(v, "name").trim().to_string(), kind: "Badge".into(), pic: String::new() }).collect();
    let ids: Vec<i64> = list.iter().map(|o| o.id).collect();
    let got = thumbs("badges/icons?size=150x150&badgeIds=", &ids);
    for o in &mut list {
        o.pic = got.get(&o.id).cloned().unwrap_or_default();
    }
    Ok((list, text(&d, "nextPageCursor")))
}

/// A badge an account won, for the month's Recap: when (seconds) and the place it came from.
pub struct WonBadge {
    pub id: i64,
    pub name: String,
    pub pic: String,
    pub at: i64,
    pub place: i64,
}

/// The badges a user won from `from` up to `to` (seconds), newest first: their badges newest first (pages of 100, four
/// at most) and when each was won (awarded-dates, which answers only a signed-in call), till one won before `from`.
pub fn badges_won(cookie: &str, user: i64, from: i64, to: i64) -> Result<Vec<WonBadge>, String> {
    let mut out = Vec::new();
    let mut cursor = String::new();
    for _ in 0..4 {
        let mut url = format!("https://badges.roblox.com/v1/users/{user}/badges?limit=100&sortOrder=Desc");
        if !cursor.is_empty() {
            url += &format!("&cursor={}", enc(&cursor));
        }
        let d = get(&url, Some(cookie))?;
        let rows: Vec<(i64, String, i64)> = d
            .get("data")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|v| int(v, "id") > 0)
            .map(|v| (int(v, "id"), text(v, "name").trim().to_string(), v.get("awarder").map_or(0, |a| int(a, "id"))))
            .collect();
        if rows.is_empty() {
            break;
        }
        let list: Vec<String> = rows.iter().map(|r| r.0.to_string()).collect();
        let dates = get(&format!("https://badges.roblox.com/v1/users/{user}/badges/awarded-dates?badgeIds={}", list.join(",")), Some(cookie))?;
        let when: HashMap<i64, i64> =
            dates.get("data").and_then(Value::as_array).into_iter().flatten().map(|v| (int(v, "badgeId"), crate::time::iso_secs(&text(v, "awardedDate")).unwrap_or(0))).collect();
        let mut older = false;
        for (id, name, place) in rows {
            let Some(at) = when.get(&id).copied().filter(|a| *a > 0) else { continue };
            if at < from {
                older = true;
            } else if at < to {
                out.push(WonBadge { id, name, pic: String::new(), at, place });
            }
        }
        cursor = text(&d, "nextPageCursor");
        if older || cursor.is_empty() {
            break;
        }
    }
    let ids: Vec<i64> = out.iter().map(|b| b.id).collect();
    let got = thumbs("badges/icons?size=150x150&badgeIds=", &ids);
    for b in &mut out {
        b.pic = got.get(&b.id).cloned().unwrap_or_default();
    }
    Ok(out)
}

/// `badges_won` for several accounts at once, each (its id, Roblox user and sign-in) asked with its own sign-in; newest
/// first, each with its account's id. An account Roblox refused is left out.
pub fn badges_won_all(list: Vec<(String, i64, String)>, from: i64, to: i64) -> Vec<(String, WonBadge)> {
    let got = each(list, |(id, user, cookie)| badges_won(&cookie, user, from, to).map(|v| v.into_iter().map(|b| (id.clone(), b)).collect::<Vec<_>>()).unwrap_or_default());
    let mut all: Vec<(String, WonBadge)> = got.into_iter().flatten().collect();
    all.sort_by(|a, b| b.1.at.cmp(&a.1.at));
    all
}

/// How many games a user has played, as far as Roblox tells anyone: the games their won badges came from (nearly every
/// game gives one for coming in), counted once each, over all their badges (pages of 100, newest first). With the sign-in
/// a private inventory answers its owner. `true` when every page was read; past PLAYED_PAGES the count is a floor.
pub fn games_played(cookie: &str, user: i64) -> Result<(i64, bool), String> {
    const PLAYED_PAGES: usize = 60;
    let cookie = Some(cookie).filter(|c| !c.is_empty());
    let mut games = std::collections::HashSet::new();
    let mut cursor = String::new();
    for _ in 0..PLAYED_PAGES {
        let mut url = format!("https://badges.roblox.com/v1/users/{user}/badges?limit=100&sortOrder=Desc");
        if !cursor.is_empty() {
            url += &format!("&cursor={}", enc(&cursor));
        }
        let d = get(&url, cookie)?;
        for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
            let from = v.get("awarder").map_or(0, |a| int(a, "id"));
            if from > 0 {
                games.insert(from);
            }
        }
        cursor = text(&d, "nextPageCursor");
        if cursor.is_empty() {
            return Ok((games.len() as i64, true));
        }
    }
    Ok((games.len() as i64, false))
}

/// Where layered clothing sits when it is put on (Roblox wants an order with each): shoes under trousers, a jacket
/// over a shirt. The numbers only say which is over which.
fn layer(kind: &str) -> Option<i64> {
    Some(match kind {
        "LeftShoeAccessory" | "RightShoeAccessory" => 3,
        "PantsAccessory" => 4,
        "ShortsAccessory" => 5,
        "DressSkirtAccessory" => 6,
        "TShirtAccessory" => 7,
        "ShirtAccessory" => 8,
        "SweaterAccessory" => 9,
        "JacketAccessory" => 10,
        _ => return None,
    })
}

/// Rigid accessories (hats, hair, face, neck, shoulder, front, back and waist things) and layered clothes: worn many at
/// once, up to ten of each group, whatever avatar-rules says of one kind (three hats, one hair: the website editor's
/// own limits; its Advanced box, RoValra's and RoSeal's take ten).
pub const ACCESSORY_KINDS: [i64; 8] = [8, 41, 42, 43, 44, 45, 46, 47];
pub const LAYERED_KINDS: [i64; 9] = [64, 65, 66, 67, 68, 69, 70, 71, 72];
pub const MOST_STACKED: usize = 10;

/// How many accessories and layered clothes are worn.
pub fn stacked(items: &[Item]) -> (usize, usize) {
    (items.iter().filter(|i| ACCESSORY_KINDS.contains(&i.kind)).count(), items.iter().filter(|i| LAYERED_KINDS.contains(&i.kind)).count())
}

/// The signed-in account puts one more thing on by its number: an accessory or a layered piece beside those worn (ten of
/// each group at most), anything else in the place of the one of its kind (as put_on), an emote on the wheel. A refusal
/// the page words itself starts with "!": already, notWearable, accessoryLimit, layeredLimit, notFound, notOwned.
pub fn add_worn(cookie: &str, user: i64, asset: i64) -> Result<(), String> {
    let d = get(&format!("https://economy.roblox.com/v2/assets/{asset}/details"), Some(cookie)).map_err(|e| if e.starts_with("Roblox 4") { "!notFound".to_string() } else { e })?;
    let kind = d.get("AssetTypeId").and_then(Value::as_i64).filter(|k| *k > 0).ok_or("!notFound")?;
    // (61: an emote.)
    if kind == 61 {
        return put_emote(cookie, user, asset);
    }
    let rules = get("https://avatar.roblox.com/v1/avatar-rules", None)?;
    let (name, most) = rules
        .get("wearableAssetTypes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|t| int(t, "id") == kind)
        .map(|t| (text(t, "name").replace([' ', '-'], ""), int(t, "maxNumber").max(1)))
        .ok_or("!notWearable")?;
    let a = get(&format!("https://avatar.roblox.com/v4/avatar/users/{user}"), Some(cookie))?;
    // (No model in the answer: setting the list from nothing would take everything off.)
    let mut items = items_of(a.get("avatarModel").filter(|m| m.is_object()).ok_or("Roblox")?);
    if items.iter().any(|i| i.id == asset) {
        return Err("!already".into());
    }
    let (acc, layered) = stacked(&items);
    if ACCESSORY_KINDS.contains(&kind) {
        if acc >= MOST_STACKED {
            return Err("!accessoryLimit".into());
        }
    } else if LAYERED_KINDS.contains(&kind) {
        if layered >= MOST_STACKED {
            return Err("!layeredLimit".into());
        }
    } else {
        while items.iter().filter(|i| i.kind == kind).count() as i64 >= most {
            let at = items.iter().position(|i| i.kind == kind).ok_or("Roblox")?;
            items.remove(at);
        }
    }
    items.push(Item { id: asset, kind, meta: layer(&name).map(|o| serde_json::json!({ "order": o, "version": 1 })), ..Default::default() });
    let said = post("https://avatar.roblox.com/v2/avatar/set-wearing-assets", &serde_json::json!({ "assets": wear_list(&items) }), Some(cookie))?;
    // (A thing the account doesn't own comes back among the invalid ones.)
    let refused = |k: &str| said.get(k).and_then(Value::as_array).is_some_and(|l| l.iter().any(|v| v.as_i64() == Some(asset) || v.get("id").and_then(Value::as_i64) == Some(asset)));
    if refused("invalidAssetIds") || refused("invalidAssets") {
        return Err("!notOwned".into());
    }
    worn(&said)
}

/// The signed-in account puts on every piece of a bundle it owns, as Roblox's avatar editor wears a bundle: the
/// pieces of the bundle's own outfit (catalog bundle details name it; the outfit's details give each piece's kind),
/// each in the place of the one of its kind (accessories beside those worn, ten at most), then the whole list set once.
pub fn put_on_bundle(cookie: &str, user: i64, bundle: i64) -> Result<(), String> {
    let d = get(&format!("https://catalog.roblox.com/v1/bundles/{bundle}/details"), Some(cookie))?;
    let outfit = d
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|i| text(i, "type") == "UserOutfit")
        .map(|i| int(i, "id"))
        .filter(|id| *id > 0)
        .ok_or("!notWearable")?;
    let o = get(&format!("https://avatar.roblox.com/v1/outfits/{outfit}/details"), Some(cookie))?;
    let pieces: Vec<(i64, i64, String)> = o
        .get("assets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let t = a.get("assetType")?;
            Some((int(a, "id"), int(t, "id"), text(t, "name")))
        })
        .filter(|p| p.0 > 0 && p.1 > 0)
        .collect();
    if pieces.is_empty() {
        crate::net::note_worked(&format!("Avatar: bundle {bundle}'s outfit gave no pieces"));
        return Err("!notWearable".into());
    }
    let rules = get("https://avatar.roblox.com/v1/avatar-rules", None)?;
    let most = |kind: i64| {
        rules.get("wearableAssetTypes").and_then(Value::as_array).into_iter().flatten().find(|t| int(t, "id") == kind).map(|t| int(t, "maxNumber").max(1))
    };
    let a = get(&format!("https://avatar.roblox.com/v4/avatar/users/{user}"), Some(cookie))?;
    // (No model in the answer: setting the list from nothing would take everything off.)
    let mut items = items_of(a.get("avatarModel").filter(|m| m.is_object()).ok_or("Roblox")?);
    for (asset, kind, name) in pieces {
        if items.iter().any(|i| i.id == asset) {
            continue;
        }
        let Some(most) = most(kind) else { continue };
        let group: Option<&[i64]> = if ACCESSORY_KINDS.contains(&kind) {
            Some(&ACCESSORY_KINDS)
        } else if LAYERED_KINDS.contains(&kind) {
            Some(&LAYERED_KINDS)
        } else {
            None
        };
        match group {
            Some(g) => {
                while items.iter().filter(|i| g.contains(&i.kind)).count() >= MOST_STACKED {
                    let at = items.iter().position(|i| g.contains(&i.kind)).ok_or("Roblox")?;
                    items.remove(at);
                }
            }
            None => {
                while items.iter().filter(|i| i.kind == kind).count() as i64 >= most {
                    let at = items.iter().position(|i| i.kind == kind).ok_or("Roblox")?;
                    items.remove(at);
                }
            }
        }
        items.push(Item { id: asset, kind, meta: layer(&name).map(|o| serde_json::json!({ "order": o, "version": 1 })), ..Default::default() });
    }
    let said = post("https://avatar.roblox.com/v2/avatar/set-wearing-assets", &serde_json::json!({ "assets": wear_list(&items) }), Some(cookie))?;
    worn(&said).inspect_err(|_| crate::net::note_worked(&format!("Avatar: bundle {bundle} refused by set-wearing-assets: {}", said.to_string().chars().take(300).collect::<String>())))
}

/// Everything the signed-in account owns that can be worn (accessories, clothes, body parts, animations; 300 of each
/// shelf at most), to find one by its name.
pub fn owned_wearables(cookie: &str, user: i64) -> Result<Vec<Owned>, String> {
    let mut out = Vec::new();
    for (_, kinds) in &SHELVES[..4] {
        let mut cursor = String::new();
        for _ in 0..6 {
            let (page, next) = inventory(cookie, user, kinds, &cursor)?;
            out.extend(page);
            if next.is_empty() {
                break;
            }
            cursor = next;
        }
    }
    Ok(out)
}

/// The signed-in account puts one owned thing on. Roblox allows so many of a kind (avatar-rules: one shirt, three
/// hats…): when that kind is full, the one worn longest makes room. Then the whole list is set again.
pub fn put_on(cookie: &str, user: i64, asset: i64, kind: &str) -> Result<(), String> {
    // An emote isn't worn: it goes on the wheel.
    if kind == "EmoteAnimation" {
        return put_emote(cookie, user, asset);
    }
    let rules = get("https://avatar.roblox.com/v1/avatar-rules", None)?;
    let plain = |s: &str| s.replace([' ', '-'], "");
    let (kind_id, most) = rules
        .get("wearableAssetTypes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|t| plain(&text(t, "name")) == kind)
        .map(|t| (int(t, "id"), int(t, "maxNumber").max(1)))
        .ok_or("Roblox")?;
    let d = get(&format!("https://avatar.roblox.com/v4/avatar/users/{user}"), Some(cookie))?;
    // (No model in the answer: setting the list from nothing would take everything off.)
    let mut items = items_of(d.get("avatarModel").filter(|m| m.is_object()).ok_or("Roblox")?);
    if items.iter().any(|i| i.id == asset) {
        return Ok(());
    }
    while items.iter().filter(|i| i.kind == kind_id).count() as i64 >= most {
        let at = items.iter().position(|i| i.kind == kind_id).ok_or("Roblox")?;
        items.remove(at);
    }
    items.push(Item { id: asset, kind: kind_id, meta: layer(kind).map(|o| serde_json::json!({ "order": o, "version": 1 })), ..Default::default() });
    worn(&post("https://avatar.roblox.com/v2/avatar/set-wearing-assets", &serde_json::json!({ "assets": wear_list(&items) }), Some(cookie))?)
}

#[derive(Clone, Debug, Default)]
pub struct Outfit {
    pub id: i64,
    pub name: String,
    pub pic: String,
}

/// An account's avatar as Roblox shows it to anyone: the full picture, the body kind (R6, R15), what it wears and
/// the outfits it has saved.
#[derive(Clone, Debug, Default)]
pub struct Avatar {
    pub pic: String,
    pub rig: String,
    pub items: Vec<Item>,
    pub outfits: Vec<Outfit>,
    /// Why the outfits couldn't be read (they aren't none then).
    pub outfits_failed: Option<String>,
    /// The body: its sizes (SCALES' order), the head's colour (hex), and from Roblox's avatar rules the least and most
    /// each size may be and the skin colours offered.
    pub scales: [f64; 5],
    pub colour: String,
    /// Every body part's colour (hex), the head's first: what a colour change repaints at once.
    pub body: Vec<String>,
    pub ranges: [(f64, f64); 5],
    pub palette: Vec<String>,
    /// The avatar's history kept on this PC, newest first, and which of them is the avatar as it is now.
    pub looks: Vec<Look>,
    pub now: usize,
    /// The emotes on its wheel (eight places at most), by place.
    pub emotes: Vec<Emote>,
    /// The kinds of worn things Roblox lets be fitted, and how far (avatar rules).
    pub fits: Vec<FitRule>,
}

/// An emote on the wheel: its place there (1 to 8).
#[derive(Clone, Debug, Default)]
pub struct Emote {
    pub id: i64,
    pub name: String,
    pub slot: i64,
    pub pic: String,
}

/// The wheel's places.
pub const EMOTES: i64 = 8;

/// The emotes on a user's wheel (Roblox shows them to anyone), without their pictures.
fn emotes_of(user: i64, cookie: Option<&str>) -> Result<Vec<Emote>, String> {
    let d = get(&format!("https://avatar.roblox.com/v2/avatar/users/{user}/avatar"), cookie)?;
    let mut list: Vec<Emote> = d
        .get("emotes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| int(v, "assetId") > 0)
        .map(|v| Emote { id: int(v, "assetId"), name: text(v, "assetName"), slot: int(v, "position"), pic: String::new() })
        .collect();
    list.sort_by_key(|e| e.slot);
    Ok(list)
}

/// The signed-in account puts an emote on its wheel, in the first free place; a full wheel is said, not overwritten.
fn put_emote(cookie: &str, user: i64, asset: i64) -> Result<(), String> {
    let have = emotes_of(user, Some(cookie))?;
    let slot = (1..=EMOTES).find(|s| !have.iter().any(|e| e.slot == *s)).ok_or(format!("{EMOTES}/{EMOTES}"))?;
    let d = post(&format!("https://avatar.roblox.com/v1/emotes/{asset}/{slot}"), &serde_json::json!({}), Some(cookie))?;
    if d.get("success").and_then(Value::as_bool) == Some(false) { Err("Roblox".into()) } else { Ok(()) }
}

/// The signed-in account takes the emote off a place of its wheel.
pub fn clear_emote(cookie: &str, slot: i64) -> Result<(), String> {
    let d = send("DELETE", &format!("https://avatar.roblox.com/v1/emotes/{slot}"), &serde_json::json!({}), Some(cookie))?;
    if d.get("success").and_then(Value::as_bool) == Some(false) { Err("Roblox".into()) } else { Ok(()) }
}

/// A look the avatar had, kept on this PC: when it was first seen, its picture (a file) and everything Roblox said
/// of it then (kind, sizes, colours, what it wore), so it can be put on again. Roblox keeps no such history: a change
/// there loses what was worn before unless it was saved as an outfit first.
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub at: i64,
    pub pic: String,
    model: Value,
}

/// How many looks an account keeps; the oldest goes when another comes.
const LOOKS: usize = 40;

/// What Bloxkeep keeps of Roblox on this PC, that Roblox itself doesn't keep (an avatar's looks, the changes among an
/// account's friends): a folder each under this PC's Bloxkeep data (BLOXKEEP_KEPT: elsewhere, for a hidden shot).
pub fn kept(what: &str) -> std::path::PathBuf {
    crate::data_folder::kept_or_data().join(what)
}

/// Where an account's looks are kept.
fn looks_dir(user: i64) -> std::path::PathBuf {
    kept("avatar-history").join(user.to_string())
}

/// Something that changed among an account's friends between two reads of the list: a friend who is "new", one who is
/// "gone" (no longer a friend: either side ended it, or their account went) or one "renamed" (`was`: the name before).
/// Roblox tells an account none of these.
#[derive(Clone, Debug, Default)]
pub struct Shift {
    pub at: i64,
    pub kind: String,
    pub id: i64,
    pub name: String,
    pub display: String,
    pub was: String,
    pub face: String,
}

/// How many changes an account keeps.
const SHIFTS: usize = 100;

/// The friends just read are held against the ones known on this PC (a file an account), and what differs is kept:
/// returns the changes, newest first. The first read only learns who the friends are. A friend missing from one read
/// isn't gone yet (Roblox's list comes short now and then): one missing from two reads running is.
///
/// Each read also notes who is online and in which game, so a friend carries when this PC last saw them online and the
/// game it has seen them in most (a game counts once in five minutes, however often the list is read).
/// How close the read before must be (seconds) for a friend found in a game to have gone in since: their time in it is
/// then off by at most this much.
const JOIN_WATCH: i64 = 300;

pub fn friend_shifts(user: i64, now: &mut [Friend]) -> Vec<Shift> {
    let dir = kept("friends-history");
    let path = dir.join(format!("{user}.json"));
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    // One read of an account's list at a time holds the file (a tab put away and shown again can start a second while
    // the first is still on its way): read, changed and written whole, else one's changes would be lost to the other's.
    let lock = friends_file_lock(user);
    let held = lock.lock().unwrap_or_else(|e| e.into_inner());
    let old: Option<Value> = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok());
    let mut known: serde_json::Map<String, Value> = old.as_ref().and_then(|o| o.get("known")).and_then(Value::as_object).cloned().unwrap_or_default();
    let mut missing: serde_json::Map<String, Value> = old.as_ref().and_then(|o| o.get("missing")).and_then(Value::as_object).cloned().unwrap_or_default();
    let mut shifts: Vec<Value> = old.as_ref().and_then(|o| o.get("shifts")).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut seen: serde_json::Map<String, Value> = old.as_ref().and_then(|o| o.get("seen")).and_then(Value::as_object).cloned().unwrap_or_default();
    // The read before this one was close enough that a friend found in a game now went in between: their time counts
    // from here. One already in it at a first read (or after a long gap) went in at a moment Roblox doesn't say, so no time.
    let watched = old.as_ref().and_then(|o| o.get("read")).and_then(Value::as_i64).is_some_and(|r| at - r <= JOIN_WATCH);
    for f in now.iter_mut() {
        let key = f.id.to_string();
        let mut rec = seen.get(&key).filter(|r| r.is_object()).cloned().unwrap_or_else(|| serde_json::json!({}));
        if f.kind != 0 {
            rec["at"] = serde_json::json!(at);
        }
        if f.kind == 2 && !f.game.is_empty() && at - int(&rec, "gat") >= 300 {
            // (A spoilt file's "g" that isn't a list of games starts again: indexing into it would panic.)
            if !rec["g"].is_object() {
                rec["g"] = serde_json::json!({});
            }
            let n = rec["g"][f.game.as_str()].as_i64().unwrap_or(0);
            rec["g"][f.game.as_str()] = serde_json::json!(n + 1);
            rec["gat"] = serde_json::json!(at);
        }
        // How long in this game, from the first read that saw them in it: a read that sees them elsewhere, or none for
        // an hour (Bloxkeep was closed: they may have left and come back), starts it again.
        let game_key = if f.universe > 0 { f.universe } else { f.place };
        if f.kind == 2 && game_key > 0 {
            if int(&rec, "u") != game_key || at - int(&rec, "uat") > 3600 || int(&rec, "since") == 0 {
                rec["u"] = serde_json::json!(game_key);
                rec["since"] = serde_json::json!(at);
                rec["joined"] = serde_json::json!(watched);
            }
            rec["uat"] = serde_json::json!(at);
            f.since = if rec["joined"].as_bool() == Some(true) { int(&rec, "since") } else { 0 };
        } else if let Some(o) = rec.as_object_mut() {
            o.remove("u");
            o.remove("uat");
            o.remove("since");
            o.remove("joined");
        }
        f.seen = int(&rec, "at");
        f.usual = rec.get("g").and_then(Value::as_object).into_iter().flatten().max_by_key(|(_, n)| n.as_i64().unwrap_or(0)).map(|(g, _)| g.clone()).unwrap_or_default();
        if rec.as_object().is_some_and(|o| !o.is_empty()) {
            seen.insert(key, rec);
        }
    }
    let first = old.is_none();
    let mut fresh: Vec<Value> = Vec::new();
    let entry = |kind: &str, id: i64, name: &str, display: &str, was: &str| serde_json::json!({ "at": at, "kind": kind, "id": id, "name": name, "display": display, "was": was });
    for f in now.iter() {
        let key = f.id.to_string();
        missing.remove(&key);
        match known.get(&key) {
            None if !first => fresh.push(entry("new", f.id, &f.name, &f.display, "")),
            // A name is compared only when Roblox named the friend this time (the names are an extra that may not come).
            Some(k) if !f.name.is_empty() && !text(k, "display").is_empty() && text(k, "display") != f.display => fresh.push(entry("renamed", f.id, &f.name, &f.display, &text(k, "display"))),
            Some(k) if !f.name.is_empty() && !text(k, "name").is_empty() && text(k, "name") != f.name => fresh.push(entry("renamed", f.id, &f.name, &f.display, &format!("@{}", text(k, "name")))),
            _ => {}
        }
        if !f.name.is_empty() || !known.contains_key(&key) {
            known.insert(key, serde_json::json!({ "name": f.name, "display": f.display }));
        }
    }
    let here: std::collections::HashSet<String> = now.iter().map(|f| f.id.to_string()).collect();
    let absent: Vec<String> = known.keys().filter(|k| !here.contains(*k)).cloned().collect();
    for key in absent {
        if missing.contains_key(&key) {
            let k = known.remove(&key).unwrap_or(Value::Null);
            missing.remove(&key);
            seen.remove(&key);
            fresh.push(entry("gone", key.parse().unwrap_or(0), &text(&k, "name"), &text(&k, "display"), ""));
        } else {
            missing.insert(key, serde_json::json!(at));
        }
    }
    fresh.extend(shifts.drain(..));
    fresh.truncate(SHIFTS);
    let _ = std::fs::create_dir_all(&dir);
    // Written beside it and moved over it: a crash (or the PC going off) mid-write never leaves half a file.
    let tmp = dir.join(format!("{user}.json.tmp"));
    if std::fs::write(&tmp, serde_json::json!({ "known": known, "missing": missing, "shifts": fresh, "seen": seen, "read": at }).to_string()).is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    // The whole list as read, shown at once the next time the account's friends are looked at (kept_friends) while
    // Roblox is asked again: the faces stand where they were instead of coming seconds after the page.
    let list_path = dir.join(format!("{user}-list.json"));
    let list_tmp = dir.join(format!("{user}-list.json.tmp"));
    if serde_json::to_string(&*now).is_ok_and(|t| std::fs::write(&list_tmp, t).is_ok()) && std::fs::rename(&list_tmp, &list_path).is_err() {
        let _ = std::fs::remove_file(&list_tmp);
    }
    drop(held);
    let ids: Vec<i64> = fresh.iter().map(|v| int(v, "id")).filter(|i| *i > 0).collect();
    let got = faces(&ids);
    fresh
        .iter()
        .map(|v| Shift { at: int(v, "at"), kind: text(v, "kind"), id: int(v, "id"), name: text(v, "name"), display: text(v, "display"), was: text(v, "was"), face: got.get(&int(v, "id")).cloned().unwrap_or_default() })
        .collect()
}

/// The account's friends as last read (friend_shifts wrote them), None before the first read.
pub fn kept_friends(user: i64) -> Option<Vec<Friend>> {
    let path = kept("friends-history").join(format!("{user}-list.json"));
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// The lock an account's friends file is changed under (friend_shifts), one an account.
fn friends_file_lock(user: i64) -> std::sync::Arc<std::sync::Mutex<()>> {
    static LOCKS: std::sync::OnceLock<std::sync::Mutex<HashMap<i64, std::sync::Arc<std::sync::Mutex<()>>>>> = std::sync::OnceLock::new();
    LOCKS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner()).entry(user).or_default().clone()
}

/// What makes two looks the same one: its sizes and colours, and what is worn with its fitting. Not R6 or R15: the
/// same clothes on the other body are the same look (each switch was kept as another); the
/// look keeps the body it was last worn with.
fn look_mark(model: &Value) -> String {
    let mut worn: Vec<String> = model.get("assets").and_then(Value::as_array).into_iter().flatten().map(|a| format!("{}{}", int(a, "id"), a.get("meta").filter(|m| !m.is_null()).map(Value::to_string).unwrap_or_default())).collect();
    worn.sort();
    format!("{}|{}|{}", model.get("scales").map(Value::to_string).unwrap_or_default(), model.get("bodyColors").map(Value::to_string).unwrap_or_default(), worn.join(","))
}

/// A look's mark without its things' fittings (moved, turned, sized): two looks the same but for those have the same.
fn unfitted_mark(model: &Value) -> String {
    let mut m = model.clone();
    for a in m.get_mut("assets").and_then(Value::as_array_mut).into_iter().flatten() {
        let Some(meta) = a.get_mut("meta").and_then(Value::as_object_mut) else { continue };
        for key in FIT_KEYS.iter().chain(&["version"]) {
            meta.remove(*key);
        }
        if meta.is_empty() {
            a["meta"] = Value::Null;
        }
    }
    format!("{}|{}", text(&m, "playerAvatarType"), look_mark(&m))
}

impl Avatar {
    /// What names the avatar as it is now among models kept (pages/avatar.rs): its body (R6, R15) and its look.
    pub fn key(&self) -> Option<String> {
        let model = &self.looks.get(self.now)?.model;
        Some(format!("{}|{}", text(model, "playerAvatarType"), look_mark(model)))
    }
}

/// An account's kept looks, newest first, one of each (the newest of looks kept twice before R6 and R15 were one);
/// and whether some were twice.
fn read_looks(user: i64) -> (Vec<Look>, bool) {
    let dir = looks_dir(user);
    let list: Vec<Value> = std::fs::read_to_string(dir.join("index.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    let mut twice = false;
    let looks = list
        .iter()
        .map(|v| Look { at: int(v, "at"), pic: dir.join(text(v, "pic")).to_string_lossy().replace('\\', "/"), model: v.get("model").cloned().unwrap_or(Value::Null) })
        .filter(|l| l.model.is_object())
        .filter(|l| {
            let first = seen.insert(look_mark(&l.model));
            if !first {
                twice = true;
                let _ = std::fs::remove_file(&l.pic);
            }
            first
        })
        .collect();
    (looks, twice)
}

fn write_looks(user: i64, looks: &[Look]) {
    let dir = looks_dir(user);
    let index: Vec<Value> = looks.iter().map(|l| serde_json::json!({ "at": l.at, "pic": std::path::Path::new(&l.pic).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), "model": l.model })).collect();
    crate::net::wrote("Avatar looks list", &dir.join("index.json"), std::fs::write(dir.join("index.json"), serde_json::to_string(&index).unwrap_or_default()));
}

/// The avatar as it was just read joins its history when it is a look not kept yet (so one made in Roblox's own app
/// is kept too, the next time Bloxkeep reads the avatar). Returns the history, newest first, and where this look is
/// in it.
fn keep_look(user: i64, model: &Value, pic_url: &str) -> (Vec<Look>, usize) {
    let (mut looks, twice) = read_looks(user);
    let mark = look_mark(model);
    if let Some(i) = looks.iter().position(|l| look_mark(&l.model) == mark) {
        // (Worn now on the other body: it keeps that one, to be worn back as it was.)
        let other_body = text(&looks[i].model, "playerAvatarType") != text(model, "playerAvatarType");
        if other_body {
            looks[i].model = model.clone();
        }
        if other_body || twice {
            write_looks(user, &looks);
        }
        return (looks, i);
    }
    // No picture yet (Roblox is still drawing it): kept the next time, with one.
    let bytes = (!pic_url.is_empty()).then(|| agent().get(pic_url).call().ok()).flatten().and_then(|r| {
        let mut b = Vec::new();
        r.into_reader().take(8 << 20).read_to_end(&mut b).ok().map(|_| b)
    });
    let Some(bytes) = bytes.filter(|b| !b.is_empty()) else { return (looks, usize::MAX) };
    // Only the fittings changed since the newest look (a worn thing nudged, avatar.rs): that look, refitted, takes its
    // place, not one more look in the history for every nudge.
    if looks.first().is_some_and(|l| unfitted_mark(&l.model) == unfitted_mark(model)) {
        let _ = std::fs::remove_file(&looks.remove(0).pic);
    }
    let dir = looks_dir(user);
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let name = format!("{at}.png");
    if std::fs::create_dir_all(&dir).is_err() || std::fs::write(dir.join(&name), bytes).is_err() {
        return (looks, usize::MAX);
    }
    looks.insert(0, Look { at, pic: dir.join(&name).to_string_lossy().replace('\\', "/"), model: model.clone() });
    for old in looks.drain(LOOKS.min(looks.len())..) {
        let _ = std::fs::remove_file(&old.pic);
    }
    write_looks(user, &looks);
    (looks, 0)
}

/// The signed-in account's avatar becomes what a model says (a kept look, a saved outfit): the kind of body, its sizes
/// and colours, then what it wears.
fn become_model(cookie: &str, rig: &str, scales: Option<&Value>, colours: Option<&Value>, items: &[Item]) -> Result<(), String> {
    let kind = match rig {
        "R6" => Some(1),
        "R15" => Some(3),
        _ => None,
    };
    if let Some(r) = kind {
        post("https://avatar.roblox.com/v1/avatar/set-player-avatar-type", &serde_json::json!({ "playerAvatarType": r }), Some(cookie))?;
    }
    if let Some(sc) = scales.filter(|v| v.is_object()) {
        post("https://avatar.roblox.com/v1/avatar/set-scales", sc, Some(cookie))?;
    }
    if let Some(b) = colours.filter(|v| v.is_object()) {
        let part = |k: &str| text(b, k).trim_start_matches('#').to_string();
        let all = serde_json::json!({
            "headColor3": part("headColor"), "torsoColor3": part("torsoColor"),
            "rightArmColor3": part("rightArmColor"), "leftArmColor3": part("leftArmColor"),
            "rightLegColor3": part("rightLegColor"), "leftLegColor3": part("leftLegColor"),
        });
        post("https://avatar.roblox.com/v2/avatar/set-body-colors", &all, Some(cookie))?;
    }
    worn(&post("https://avatar.roblox.com/v2/avatar/set-wearing-assets", &serde_json::json!({ "assets": wear_list(items) }), Some(cookie))?)
}

/// The signed-in account goes back to a look of its history.
pub fn wear_look(cookie: &str, look: &Look) -> Result<(), String> {
    let m = &look.model;
    become_model(cookie, &text(m, "playerAvatarType"), m.get("scales"), m.get("bodyColors"), &items_of(m))
}

/// The body's sizes as Roblox names them, in the order the page shows them.
pub const SCALES: [&str; 5] = ["height", "width", "head", "proportion", "bodyType"];

/// Roblox's answer to a change of the body: refused when it says so.
fn done(d: &Value) -> Result<(), String> {
    if d.get("success").and_then(Value::as_bool) == Some(false) { Err("Roblox".into()) } else { Ok(()) }
}

/// The signed-in account's body becomes R15 or R6.
pub fn set_rig(cookie: &str, r15: bool) -> Result<(), String> {
    done(&post("https://avatar.roblox.com/v1/avatar/set-player-avatar-type", &serde_json::json!({ "playerAvatarType": if r15 { 3 } else { 1 } }), Some(cookie))?)
}

/// The signed-in account's skin, one colour all over (as the avatar editor's skin tones).
pub fn set_colour(cookie: &str, hex: &str) -> Result<(), String> {
    let h = hex.trim_start_matches('#');
    let all = serde_json::json!({ "headColor3": h, "torsoColor3": h, "rightArmColor3": h, "leftArmColor3": h, "rightLegColor3": h, "leftLegColor3": h });
    done(&post("https://avatar.roblox.com/v2/avatar/set-body-colors", &all, Some(cookie))?)
}

/// One of the signed-in account's sizes changes; the others are sent back as they are now.
pub fn set_scale(cookie: &str, user: i64, which: usize, value: f64) -> Result<(), String> {
    let d = get(&format!("https://avatar.roblox.com/v4/avatar/users/{user}"), Some(cookie))?;
    let mut scales = d.pointer("/avatarModel/scales").filter(|v| v.is_object()).cloned().ok_or("Roblox")?;
    scales[SCALES[which.min(4)]] = serde_json::json!((value * 100.).round() / 100.);
    done(&post("https://avatar.roblox.com/v1/avatar/set-scales", &scales, Some(cookie))?)
}

/// Pictures by id from one of the thumbnail lists, 100 a call; one still being drawn is asked for again a few times.
fn thumbs(path: &str, ids: &[i64]) -> HashMap<i64, String> {
    thumbs_from(path, ids, true)
}

/// `thumbs`, but `kept: false` asks Roblox even for an address kept on this PC (an avatar just changed: its old
/// picture was still trusted for two hours).
fn thumbs_from(path: &str, ids: &[i64], kept: bool) -> HashMap<i64, String> {
    let (mut out, missing) = if kept { pics::known(path, ids) } else { (HashMap::new(), ids.to_vec()) };
    let had: std::collections::HashSet<i64> = out.keys().copied().collect();
    for chunk in missing.chunks(100) {
        let list: Vec<String> = chunk.iter().map(i64::to_string).collect();
        let url = format!("https://thumbnails.roblox.com/v1/{path}{}&format=Png&isCircular=false", list.join(","));
        for round in 0..4 {
            let Ok(d) = get(&url, None) else { break };
            let mut pending = false;
            for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
                match v.get("imageUrl").and_then(Value::as_str).filter(|u| !u.is_empty()) {
                    Some(u) => {
                        out.insert(int(v, "targetId"), u.to_string());
                    }
                    None => pending |= v.get("state").and_then(Value::as_str) == Some("Pending"),
                }
            }
            if !pending || round == 3 {
                break;
            }
            std::thread::sleep(Duration::from_millis(1500));
        }
    }
    let learnt: HashMap<i64, String> = out.iter().filter(|(k, _)| !had.contains(*k)).map(|(k, v)| (*k, v.clone())).collect();
    pics::learn(path, &learnt);
    out
}

/// Picture addresses kept on this PC between runs (`pics`), for the parts that ask for pictures their own way (Game
/// stats): those kept for `kind`, and the ids not kept.
pub fn kept_addresses(kind: &str, ids: &[i64]) -> (HashMap<i64, String>, Vec<i64>) {
    pics::known(kind, ids)
}

/// The addresses kept for `kind` however old (`pics::last`): what to show until Roblox answers again.
pub fn last_addresses(kind: &str, ids: &[i64]) -> HashMap<i64, String> {
    pics::last(kind, ids)
}

/// Addresses just found for `kind`, kept with the rest (`pics`).
pub fn keep_addresses(kind: &str, got: &HashMap<i64, String>) {
    pics::learn(kind, got);
}

/// The pictures' addresses Roblox gave by id, kept on this PC a while (an item's for a week, a game's for a day, a
/// face's for two hours: it changes with the avatar), so a page opened again asks Roblox only for what is new. Asking
/// for an address costs a quarter of a second at least, and a picture still being drawn a second and a half more.
mod pics {
    use std::{
        collections::HashMap,
        sync::{LazyLock, Mutex},
        time::{Duration, Instant},
    };

    use serde_json::{Value, json};

    struct Known {
        /// "kind|id" → (address, when it was learnt, seconds since 1970).
        map: HashMap<String, (String, i64)>,
        saved: Instant,
        dirty: bool,
    }

    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(|| {
        let mut map = HashMap::new();
        if let Ok(t) = std::fs::read_to_string(file())
            && let Ok(Value::Object(o)) = serde_json::from_str::<Value>(&t)
        {
            for (k, v) in o {
                if let (Some(u), Some(at)) = (v.get(0).and_then(Value::as_str), v.get(1).and_then(Value::as_i64)) {
                    map.insert(k, (u.to_string(), at));
                }
            }
        }
        Mutex::new(Known { map, saved: Instant::now() - Duration::from_secs(60), dirty: false })
    });

    fn file() -> std::path::PathBuf {
        super::kept("cache").join("picture-addresses.json")
    }

    use crate::time::now_secs as now;

    /// How long an address of this kind is trusted.
    fn life(kind: &str) -> i64 {
        if kind.starts_with("faces") || kind.starts_with("users/") {
            2 * 3600
        // (A signed address on Roblox's servers, a private picture's, lives about a day and a half.)
        } else if kind.starts_with("icons") || kind.starts_with("covers") || kind.starts_with("groups/") || kind.starts_with("signed") {
            24 * 3600
        } else {
            7 * 24 * 3600
        }
    }

    /// The addresses kept for these ids, and the ids still to ask Roblox for.
    pub fn known(kind: &str, ids: &[i64]) -> (HashMap<i64, String>, Vec<i64>) {
        let (mut out, mut missing) = (HashMap::new(), Vec::new());
        let oldest = now() - life(kind);
        let k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        for id in ids {
            match k.map.get(&format!("{kind}|{id}")) {
                Some((u, at)) if *at >= oldest => {
                    out.insert(*id, u.clone());
                }
                _ => missing.push(*id),
            }
        }
        (out, missing)
    }

    /// The addresses kept for these ids however old (a week at most: older ones aren't kept), for a picture to show
    /// while Roblox is asked again or doesn't answer.
    pub fn last(kind: &str, ids: &[i64]) -> HashMap<i64, String> {
        let k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        ids.iter().filter_map(|id| k.map.get(&format!("{kind}|{id}")).map(|(u, _)| (*id, u.clone()))).collect()
    }

    /// An address no longer trusted (the picture was drawn again): asked for the next time.
    pub fn forget(kind: &str, id: i64) {
        let mut k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        if k.map.remove(&format!("{kind}|{id}")).is_some() {
            k.dirty = true;
        }
    }

    /// Addresses just given by Roblox; written to the PC at most every few seconds.
    pub fn learn(kind: &str, got: &HashMap<i64, String>) {
        let mut k = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        if !got.is_empty() {
            let at = now();
            for (id, u) in got {
                k.map.insert(format!("{kind}|{id}"), (u.clone(), at));
            }
            k.dirty = true;
        }
        if !k.dirty || k.saved.elapsed() < Duration::from_secs(3) {
            return;
        }
        // Older than any kind is trusted: dropped; and the oldest once there are too many.
        let cutoff = now() - 7 * 24 * 3600;
        k.map.retain(|_, (_, at)| *at >= cutoff);
        if k.map.len() > 40_000 {
            let mut ats: Vec<i64> = k.map.values().map(|(_, at)| *at).collect();
            ats.sort_unstable();
            let keep_from = ats[ats.len() - 30_000];
            k.map.retain(|_, (_, at)| *at >= keep_from);
        }
        let body = Value::Object(k.map.iter().map(|(key, (u, at))| (key.clone(), json!([u, at]))).collect());
        let path = file();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, body.to_string()).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
            k.saved = Instant::now();
            k.dirty = false;
        }
    }
}

fn items_of(model: &Value) -> Vec<Item> {
    model
        .get("assets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| int(v, "id") > 0)
        .map(|v| Item {
            id: int(v, "id"),
            name: text(v, "name"),
            pic: String::new(),
            kind: v.pointer("/assetType/id").and_then(Value::as_i64).unwrap_or(0),
            meta: v.get("meta").filter(|m| !m.is_null()).cloned(),
            ..Default::default()
        })
        .collect()
}

/// What set-wearing-assets takes: each id, with its fitting when it has one.
fn wear_list(items: &[Item]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|i| match &i.meta {
                Some(m) => serde_json::json!({ "id": i.id, "meta": m }),
                None => serde_json::json!({ "id": i.id }),
            })
            .collect(),
    )
}

/// A user's avatar (no sign-in needed: Roblox shows avatars to anyone).
pub fn avatar(user: i64) -> Result<Avatar, String> {
    let d = get(&format!("https://avatar.roblox.com/v4/avatar/users/{user}"), None)?;
    let model = d.get("avatarModel").cloned().unwrap_or(Value::Null);
    let mut items = items_of(&model);
    let worn: Vec<i64> = items.iter().map(|i| i.id).collect();
    // The rest doesn't wait for each other: the outfits (then their pictures), the big picture, the wheel (then its
    // pictures; an extra, the avatar shows without it), the pictures of what is worn, and the rules (extras too:
    // without them the body shows, with nothing to pick).
    let (((outfits, outfits_failed), pic), ((emotes, got), rules)) = both(
        || {
            both(
                || {
                    let (answer, failed) = match get(&format!("https://avatar.roblox.com/v2/avatar/users/{user}/outfits?page=1&itemsPerPage=50&isEditable=true"), None) {
                        Ok(d) => (d, None),
                        Err(why) => (Value::Null, Some(why)),
                    };
                    let mut outfits: Vec<Outfit> = answer
                        .get("data")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter(|v| int(v, "id") > 0)
                        .map(|v| Outfit { id: int(v, "id"), name: text(v, "name"), pic: String::new() })
                        .collect();
                    let ids: Vec<i64> = outfits.iter().map(|o| o.id).collect();
                    let got = thumbs("users/outfits?size=150x150&userOutfitIds=", &ids);
                    for o in &mut outfits {
                        o.pic = got.get(&o.id).cloned().unwrap_or_default();
                    }
                    (outfits, failed)
                },
                // (Asked afresh each time: this is read again after every change to the avatar.)
                || thumbs_from("users/avatar?size=420x420&userIds=", &[user], false).remove(&user).unwrap_or_default(),
            )
        },
        || {
            both(
                || {
                    both(
                        || {
                            let mut emotes = emotes_of(user, None).unwrap_or_default();
                            let ids: Vec<i64> = emotes.iter().map(|e| e.id).collect();
                            let got = thumbs("assets?size=150x150&assetIds=", &ids);
                            for e in &mut emotes {
                                e.pic = got.get(&e.id).cloned().unwrap_or_default();
                            }
                            emotes
                        },
                        || thumbs("assets?size=150x150&assetIds=", &worn),
                    )
                },
                || get("https://avatar.roblox.com/v1/avatar-rules", None).unwrap_or(Value::Null),
            )
        },
    );
    for i in &mut items {
        i.pic = got.get(&i.id).cloned().unwrap_or_default();
    }
    let num = |v: Option<&Value>, or: f64| v.and_then(Value::as_f64).unwrap_or(or);
    let mut scales = [1., 1., 1., 0., 0.];
    for (i, k) in SCALES.iter().enumerate() {
        scales[i] = num(model.pointer(&format!("/scales/{k}")), scales[i]);
    }
    let mut ranges = [(0., 0.); 5];
    for (i, k) in SCALES.iter().enumerate() {
        ranges[i] = (num(rules.pointer(&format!("/scales/{k}/min")), 0.), num(rules.pointer(&format!("/scales/{k}/max")), 0.));
    }
    let palette = rules.get("basicBodyColorsPalette").and_then(Value::as_array).into_iter().flatten().map(|c| text(c, "hexColor").trim_start_matches('#').to_uppercase()).filter(|h| h.len() == 6).collect();
    let colour = model.pointer("/bodyColors/headColor").and_then(Value::as_str).unwrap_or_default().trim_start_matches('#').to_uppercase();
    let body: Vec<String> = ["headColor", "torsoColor", "rightArmColor", "leftArmColor", "rightLegColor", "leftLegColor"]
        .iter()
        .filter_map(|k| model.pointer(&format!("/bodyColors/{k}")).and_then(Value::as_str))
        .map(|h| h.trim_start_matches('#').to_uppercase())
        .filter(|h| h.len() == 6)
        .collect();
    let (looks, now) = keep_look(user, &model, &pic);
    let fits = fit_rules(&rules);
    Ok(Avatar { pic, rig: text(&model, "playerAvatarType"), items, outfits, outfits_failed, scales, colour, body, ranges, palette, looks, now, emotes, fits })
}

/// Roblox's answer to a list of things to wear: refused when it says so, or names any it would not put on.
fn worn(d: &Value) -> Result<(), String> {
    let bad = d.get("invalidAssetIds").and_then(Value::as_array).is_some_and(|l| !l.is_empty()) || d.get("invalidAssets").and_then(Value::as_array).is_some_and(|l| !l.is_empty());
    if d.get("success").and_then(Value::as_bool) == Some(false) || bad { Err("Roblox".into()) } else { Ok(()) }
}

/// The signed-in account takes one thing off: what it wears now, without that, set again (Roblox has no call for one).
pub fn take_off(cookie: &str, user: i64, asset: i64) -> Result<(), String> {
    let d = get(&format!("https://avatar.roblox.com/v4/avatar/users/{user}"), Some(cookie))?;
    // (No model in the answer: setting the list from nothing would take everything off.)
    let mut items = items_of(d.get("avatarModel").filter(|m| m.is_object()).ok_or("Roblox")?);
    items.retain(|i| i.id != asset);
    worn(&post("https://avatar.roblox.com/v2/avatar/set-wearing-assets", &serde_json::json!({ "assets": wear_list(&items) }), Some(cookie))?)
}

/// A saved outfit with the things in it (its details), for changing one thing in many outfits at once.
#[derive(Clone, Debug, Default)]
pub struct OutfitParts {
    pub id: i64,
    pub name: String,
    pub pic: String,
    pub items: Vec<Item>,
}

/// Each saved outfit's things (v4 details, eight asked at a time), and the pictures of all of them. An outfit Roblox
/// doesn't answer for is left out.
pub fn outfit_parts(cookie: &str, outfits: &[Outfit]) -> Result<Vec<OutfitParts>, String> {
    let mut parts: Vec<OutfitParts> = Vec::new();
    for chunk in outfits.chunks(8) {
        let got = each(chunk.to_vec(), |o| {
            let d = get(&format!("https://avatar.roblox.com/v4/outfits/{}/details", o.id), Some(cookie)).ok()?;
            let m = d.get("outfitModel")?;
            Some(OutfitParts { id: o.id, name: o.name.clone(), pic: o.pic.clone(), items: items_of(m) })
        });
        parts.extend(got.into_iter().flatten());
    }
    if parts.is_empty() && !outfits.is_empty() {
        return Err("Roblox".into());
    }
    let mut ids: Vec<i64> = parts.iter().flat_map(|p| p.items.iter().map(|i| i.id)).collect();
    ids.sort_unstable();
    ids.dedup();
    let got = thumbs("assets?size=150x150&assetIds=", &ids);
    for p in &mut parts {
        for i in &mut p.items {
            i.pic = got.get(&i.id).cloned().unwrap_or_default();
        }
    }
    Ok(parts)
}

impl Item {
    /// Roblox's number for its kind (8 a hat, 11 a shirt…).
    pub fn kind_id(&self) -> i64 {
        self.kind
    }

    /// How it is fitted where it is worn (its meta's position, rotation and scale; as Roblox puts it on when it has none).
    pub fn fitting(&self) -> Fitting {
        let mut f = FIT_NONE;
        let Some(m) = &self.meta else { return f };
        for (t, key) in FIT_KEYS.iter().enumerate() {
            for (a, axis) in ["X", "Y", "Z"].iter().enumerate() {
                if let Some(v) = m.pointer(&format!("/{key}/{axis}")).and_then(Value::as_f64) {
                    f[t][a] = v;
                }
            }
        }
        f
    }
}

/// How a worn thing is fitted where it is worn (Roblox's accessory adjustment: the meta's position in studs, rotation
/// in degrees, scale), each X, Y, Z.
pub type Fitting = [[f64; 3]; 3];

/// Not moved, not turned, its own size.
pub const FIT_NONE: Fitting = [[0.; 3], [0.; 3], [1.; 3]];

/// The meta's names for a fitting's three parts.
const FIT_KEYS: [&str; 3] = ["position", "rotation", "scale"];

/// A kind of worn thing Roblox lets be fitted, and how far each way (avatar-rules: accessoryRefinementTypes and the
/// lower and upper bounds by the kind's name; read 2026-11-24: hats and face, neck, shoulder, front and back
/// accessories, ±0.25 studs, ±30°, 80 to 120 %).
#[derive(Clone, Debug)]
pub struct FitRule {
    pub kind: i64,
    pub lo: Fitting,
    pub hi: Fitting,
}

/// The kinds Roblox's avatar rules let be fitted.
fn fit_rules(rules: &Value) -> Vec<FitRule> {
    let name_of = |kind: i64| {
        rules.get("wearableAssetTypes").and_then(Value::as_array).into_iter().flatten().find(|t| int(t, "id") == kind).map(|t| text(t, "name").replace([' ', '-'], ""))
    };
    let bound = |b: Option<&Value>| -> Option<Fitting> {
        let b = b?;
        let mut f = FIT_NONE;
        for (t, (key, word)) in [("position", "Position"), ("rotation", "Rotation"), ("scale", "Scale")].iter().enumerate() {
            for (a, axis) in ["x", "y", "z"].iter().enumerate() {
                f[t][a] = b.pointer(&format!("/{key}/{axis}{word}"))?.as_f64()?;
            }
        }
        Some(f)
    };
    rules
        .get("accessoryRefinementTypes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .filter_map(|kind| {
            let name = name_of(kind)?;
            let lo = bound(rules.pointer(&format!("/accessoryRefinementLowerBounds/{name}")))?;
            let hi = bound(rules.pointer(&format!("/accessoryRefinementUpperBounds/{name}")))?;
            Some(FitRule { kind, lo, hi })
        })
        .collect()
}

/// The signed-in account's worn things fitted anew (Roblox's accessory adjustment): what it wears now, read again, with
/// those things' fittings set in their meta (what else the meta holds, a layer's order, kept) and set again.
pub fn set_fits(cookie: &str, user: i64, fits: &[(i64, Fitting)]) -> Result<(), String> {
    let d = get(&format!("https://avatar.roblox.com/v4/avatar/users/{user}"), Some(cookie))?;
    // (No model in the answer: setting the list from nothing would take everything off.)
    let mut items = items_of(d.get("avatarModel").filter(|m| m.is_object()).ok_or("Roblox")?);
    // (Rounded as Roblox's own editor's steps are fine: hundredths of a stud, of a degree, of the size.)
    let round = |v: f64| (v * 1000.).round() / 1000.;
    for it in &mut items {
        let Some((_, f)) = fits.iter().find(|(id, _)| *id == it.id) else { continue };
        let mut m = it.meta.clone().filter(Value::is_object).unwrap_or_else(|| serde_json::json!({}));
        for (t, key) in FIT_KEYS.iter().enumerate() {
            m[*key] = serde_json::json!({ "X": round(f[t][0]), "Y": round(f[t][1]), "Z": round(f[t][2]) });
        }
        if m.get("version").is_none_or(Value::is_null) {
            m["version"] = serde_json::json!(1);
        }
        it.meta = Some(m);
    }
    worn(&post("https://avatar.roblox.com/v2/avatar/set-wearing-assets", &serde_json::json!({ "assets": wear_list(&items) }), Some(cookie))?)
}

/// How many faces one worn thing's own model has: Roblox's 3D picture of the thing alone (assets-thumbnail-3d, a
/// signed-in ask as avatar-3d is), counted from its OBJ. It finds the thing among the avatar model's parts
/// (mesh::Model::handle_with). Kept for the run; None when Roblox gives none in a few seconds.
pub fn item_faces(cookie: &str, asset: i64) -> Option<usize> {
    static KEPT: std::sync::OnceLock<std::sync::Mutex<HashMap<i64, usize>>> = std::sync::OnceLock::new();
    let kept = KEPT.get_or_init(Default::default);
    if let Some(n) = kept.hold().get(&asset).copied() {
        return Some(n);
    }
    let began = std::time::Instant::now();
    let file = loop {
        let d = get(&format!("https://thumbnails.roblox.com/v1/assets-thumbnail-3d?assetId={asset}"), Some(cookie)).ok()?;
        match text(&d, "state").as_str() {
            "Completed" => break text(&d, "imageUrl"),
            "Pending" if began.elapsed() < Duration::from_secs(10) => std::thread::sleep(Duration::from_millis(800)),
            _ => return None,
        }
    };
    let d = get(&file, None).ok()?;
    let obj = cdn(&text(&d, "obj"))?;
    let n = obj.split(|b| *b == b'\n').filter(|line| line.starts_with(b"f ")).count();
    kept.hold().insert(asset, n);
    (n > 0).then_some(n)
}

/// The name Roblox's inventory and avatar rules give a kind (avatar-rules, spaces taken out), by its number.
fn kind_name(kind: i64) -> Result<String, String> {
    let rules = get("https://avatar.roblox.com/v1/avatar-rules", None)?;
    rules
        .get("wearableAssetTypes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|t| int(t, "id") == kind)
        .map(|t| text(t, "name").replace([' ', '-'], ""))
        .ok_or_else(|| "Roblox".into())
}

/// What the signed-in account owns of one kind (its first page, newest first), to put in an outfit in place of
/// another thing of that kind; and the kind's name.
pub fn owned_of_kind(cookie: &str, user: i64, kind: i64) -> Result<(Vec<Owned>, String), String> {
    let name = kind_name(kind)?;
    Ok((inventory(cookie, user, &name, "")?.0, name))
}

/// A saved outfit's things set to `items` (v3: a part of an outfit can be sent alone; here only its things).
pub fn set_outfit_items(cookie: &str, outfit: i64, items: &[Item]) -> Result<(), String> {
    let said = send_text("PATCH", &format!("https://avatar.roblox.com/v3/outfits/{outfit}"), &serde_json::json!({ "assets": wear_list(items) }), Some(cookie))?;
    match serde_json::from_str::<Value>(&said) {
        Ok(d) => worn(&d),
        // (Nothing, or no JSON, with a 200: done.)
        Err(_) => Ok(()),
    }
}

/// One thing changed in a saved outfit: `from` out, and `to` (its number and kind's name) in its place; None just takes
/// it out.
pub fn swap_in_outfit(cookie: &str, outfit: &OutfitParts, from: i64, to: Option<(i64, i64, String)>) -> Result<(), String> {
    let mut items: Vec<Item> = outfit.items.iter().filter(|i| i.id != from).cloned().collect();
    if let Some((id, kind, name)) = to {
        if !items.iter().any(|i| i.id == id) {
            items.push(Item { id, kind, meta: layer(&name).map(|o| serde_json::json!({ "order": o, "version": 1 })), ..Default::default() });
        }
    }
    set_outfit_items(cookie, outfit.id, &items)
}

/// The signed-in account puts a saved outfit on: its body kind, sizes and colours, then what it wears.
pub fn wear_outfit(cookie: &str, outfit: i64) -> Result<(), String> {
    let d = get(&format!("https://avatar.roblox.com/v4/outfits/{outfit}/details"), Some(cookie))?;
    let o = d.get("outfitModel").ok_or("Roblox")?;
    become_model(cookie, &text(o, "playerAvatarType"), o.get("scale"), o.get("bodyColors"), &items_of(o))
}

/// How Roblox draws one of an account's two pictures, the headshot and the full body (what its profile, friends lists
/// and games show): the emote the avatar stands in (0: its idle pose) and the camera, its field of view and turn in
/// degrees and how far it stands (the headshot's alone; -1: Roblox's own camera, nothing customized). Read and sent at
/// avatar.roblox.com/v1/avatar/thumbnail-customization(s), as RoSeal and RoValra do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureLook {
    /// 1 the headshot, 2 the full body.
    pub kind: u8,
    pub emote: i64,
    pub fov: f64,
    pub turn: f64,
    pub distance: f64,
}

impl PictureLook {
    /// Whether the camera is the account's own (Roblox's when not).
    pub fn custom(&self) -> bool {
        self.distance > 0.
    }
}

/// How far each part of a picture's camera may go, least and most: field of view, turn, distance (the full body's stays
/// 1). Roblox's bounds, as RoSeal keeps them.
pub fn picture_bounds(kind: u8) -> [(f64, f64); 3] {
    [(15., 45.), (-60., 60.), if kind == 1 { (0.5, 4.) } else { (1., 1.) }]
}

/// How the signed-in account's pictures are drawn now (a kind not listed: Roblox's own).
pub fn picture_looks(cookie: &str) -> Result<Vec<PictureLook>, String> {
    let d = get("https://avatar.roblox.com/v1/avatar/thumbnail-customizations", Some(cookie))?;
    Ok(d
        .get("avatarThumbnailCustomizations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let kind = u8::try_from(int(v, "thumbnailType")).ok().filter(|k| (1..=2).contains(k))?;
            let cam = v.get("camera");
            let num = |k: &str, or: f64| cam.and_then(|c| c.get(k)).and_then(Value::as_f64).unwrap_or(or);
            Some(PictureLook { kind, emote: int(v, "emoteAssetId"), fov: num("fieldOfViewDeg", 30.), turn: num("yRotDeg", 0.), distance: num("distanceScale", -1.) })
        })
        .collect())
}

/// One of the signed-in account's pictures drawn so from now on (Roblox draws it again a few seconds later).
pub fn set_picture_look(cookie: &str, look: &PictureLook) -> Result<(), String> {
    let round = |v: f64| (v * 100.).round() / 100.;
    let body = serde_json::json!({
        "thumbnailType": look.kind,
        "emoteAssetId": look.emote,
        "camera": { "fieldOfViewDeg": round(look.fov), "yRotDeg": round(look.turn), "distanceScale": round(look.distance) },
    });
    send_text("POST", "https://avatar.roblox.com/v1/avatar/thumbnail-customization", &body, Some(cookie)).map(|_| ())
}

/// A user's face kept on this PC forgotten (its avatar or headshot changed): the pages ask Roblox for it again.
pub fn forget_face(user: i64) {
    pics::forget("faces", user);
}

/// A user's whole-body pictures kept on this PC forgotten (what it wears, its body or its picture's pose changed):
/// the profile's and the lists' are asked for again. A kept one was trusted for hours, so a new pose didn't show.
pub fn forget_body(user: i64) {
    for path in ["users/avatar?size=420x420&userIds=", "users/avatar?size=720x720&userIds="] {
        pics::forget(path, user);
    }
}

/// A user's picture of that kind (1 the headshot, 2 the full body) as Roblox has drawn it now: asked anew, never as kept.
pub fn picture_now(user: i64, kind: u8) -> String {
    // (720×720, the largest Roblox draws: the picture page shows it large, and 420 came out blurred there.)
    let path = if kind == 1 { "users/avatar-headshot?size=720x720&userIds=" } else { "users/avatar?size=720x720&userIds=" };
    thumbs_from(path, &[user], false).remove(&user).unwrap_or_default()
}

/// Users' whole-body pictures (Roblox's 420×420, the avatar standing with room round it), 100 a call.
pub fn bodies(users: &[i64]) -> HashMap<i64, String> {
    thumbs("users/avatar?size=420x420&userIds=", users)
}

/// The same at 720×720, the largest Roblox draws, for a page one avatar stands large on.
pub fn bodies_large(users: &[i64]) -> HashMap<i64, String> {
    thumbs("users/avatar?size=720x720&userIds=", users)
}

/// Wide pictures of Roblox's own by their asset ids, as PNG: `asset_pictures`' Webp shows squares in dark, even ones.
pub fn wide_pictures(ids: &[i64]) -> HashMap<i64, String> {
    thumbs("assets?size=768x432&assetIds=", ids)
}

/// Users' busts (Roblox's 420×420 of the head and shoulders), 100 a call.
pub fn busts(users: &[i64]) -> HashMap<i64, String> {
    thumbs("users/avatar-bust?size=420x420&userIds=", users)
}

/// The emotes the signed-in account owns, newest first (200 at most): what a picture can be posed in.
pub fn owned_emotes(cookie: &str, user: i64) -> Result<Vec<Owned>, String> {
    let (mut out, mut cursor) = (Vec::new(), String::new());
    for _ in 0..4 {
        let (page, next) = inventory(cookie, user, "EmoteAnimation", &cursor)?;
        out.extend(page);
        if next.is_empty() {
            break;
        }
        cursor = next;
    }
    Ok(out)
}

/// A community (group) a user is in, with their rank's name there.
#[derive(Clone, Debug, Default)]
pub struct Group {
    pub id: i64,
    pub name: String,
    pub role: String,
    pub members: i64,
    pub pic: String,
    /// Roblox's verified mark.
    pub verified: bool,
}

/// A role of a community, as its page's members list picks them: how high it stands and how many hold it.
#[derive(Clone, Debug, Default)]
pub struct ClubRole {
    pub id: i64,
    pub name: String,
    pub rank: i64,
    pub members: i64,
}

/// A game a community made.
#[derive(Clone, Debug, Default)]
pub struct ClubGame {
    pub place: i64,
    pub name: String,
    pub visits: i64,
    pub pic: String,
    /// Its wide picture (16:9), for a shelf's tile.
    pub cover: String,
    /// Its universe, for more of its pictures.
    pub universe: i64,
}

/// A community's page, as Roblox shows it to anyone: who owns it, what it says of itself, its shout, its ranks with how
/// many hold each (highest first) and the games it made.
#[derive(Clone, Debug, Default)]
pub struct Club {
    pub name: String,
    pub about: String,
    pub owner: String,
    pub owner_id: i64,
    pub shout: String,
    pub members: i64,
    pub pic: String,
    /// When it was made (Unix seconds; 0: not said) and whether Roblox marks it verified.
    pub created: i64,
    pub verified: bool,
    /// Its cover photo (1440×456; empty: it has none), as Roblox's community page draws it over its top.
    pub cover: String,
    pub roles: Vec<ClubRole>,
    pub games: Vec<ClubGame>,
    /// Its games that aren't public (private, or not open yet), which Roblox's community page leaves out but its games
    /// list gives anyone (accessFilter=1, "All"; checked 2026-11-24: one community 22 games of which 6 public, another
    /// 36 of which 2). Their names, pictures and visits come; who plays them and their game page don't.
    pub hidden: Vec<ClubGame>,
    /// Whether the rest of its page (club_rest: its day of making, cover and games) has come; its head comes first.
    pub rest: bool,
}

/// What a community's page shows past its head, asked once the head is in (club_rest): its day of making, its cover
/// photo and its games.
#[derive(Clone, Debug, Default)]
pub struct ClubRest {
    pub created: i64,
    pub cover: String,
    pub games: Vec<ClubGame>,
    pub hidden: Vec<ClubGame>,
}

impl Answer for ClubRest {}

/// Games as games.roblox.com lists them (a community's, a user's), each with its icon and wide picture.
fn listed_games(all: &[Value]) -> Vec<ClubGame> {
    let universes: Vec<i64> = all.iter().map(|v| int(v, "id")).filter(|u| *u > 0).collect();
    let (pics, wide) = both(|| icons(&universes), || covers(&universes, "480x270"));
    all.iter()
        .filter(|v| v.pointer("/rootPlace/id").and_then(Value::as_i64).unwrap_or(0) > 0)
        .map(|v| ClubGame {
            universe: int(v, "id"),
            place: v.pointer("/rootPlace/id").and_then(Value::as_i64).unwrap_or(0),
            name: text(v, "name").trim().to_string(),
            visits: int(v, "placeVisits"),
            pic: pics.get(&int(v, "id")).cloned().filter(|u| !stand_in(u)).unwrap_or_default(),
            cover: wide.get(&int(v, "id")).cloned().filter(|u| !stand_in(u)).unwrap_or_default(),
        })
        .collect()
}

/// A games list's pages (games.roblox.com, `url` without its cursor), `pages` at most; and whether it goes on past them.
fn games_pages(url: &str, pages: usize) -> (Vec<Value>, bool) {
    let mut out = Vec::new();
    let mut cursor = String::new();
    for _ in 0..pages {
        let page = if cursor.is_empty() { url.to_string() } else { format!("{url}&cursor={cursor}") };
        let Ok(d) = get(&page, None) else { return (out, false) };
        out.extend(d.get("data").and_then(Value::as_array).cloned().unwrap_or_default());
        cursor = text(&d, "nextPageCursor");
        if cursor.is_empty() {
            break;
        }
    }
    (out, !cursor.is_empty())
}

/// A community's head, shown as soon as it comes: what it is, its ranks (its members are asked a rank at a time) and its
/// icon, the three asked at once. The rest of its page (club_rest) is asked after it: the whole page at once kept the
/// head back for eight askings one after another, and the members for longer still.
pub fn club(id: i64) -> Result<Club, String> {
    let (d, (roles, pic)) = both(
        || get(&format!("https://groups.roblox.com/v1/groups/{id}"), None),
        || {
            both(
                || {
                    let mut roles: Vec<ClubRole> = get(&format!("https://groups.roblox.com/v1/groups/{id}/roles"), None)
                        .ok()
                        .and_then(|d| d.get("roles").and_then(Value::as_array).cloned())
                        .unwrap_or_default()
                        .iter()
                        // (Rank 0 is the guest; the "base" role doubles the members' own.)
                        .filter(|v| int(v, "rank") > 0 && v.get("isBase").and_then(Value::as_bool) != Some(true))
                        .map(|v| ClubRole { id: int(v, "id"), name: text(v, "name"), rank: int(v, "rank"), members: int(v, "memberCount") })
                        .collect();
                    roles.sort_by_key(|r| std::cmp::Reverse(r.rank));
                    roles
                },
                || thumbs("groups/icons?size=150x150&groupIds=", &[id]).remove(&id).unwrap_or_default(),
            )
        },
    );
    let d = d?;
    Ok(Club {
        name: text(&d, "name"),
        about: text(&d, "description").trim().to_string(),
        owner: d.pointer("/owner/username").and_then(Value::as_str).unwrap_or_default().to_string(),
        owner_id: d.pointer("/owner/userId").and_then(Value::as_i64).unwrap_or(0),
        shout: d.pointer("/shout/body").and_then(Value::as_str).unwrap_or_default().trim().to_string(),
        members: int(&d, "memberCount"),
        pic,
        verified: d.get("hasVerifiedBadge").and_then(Value::as_bool) == Some(true),
        roles,
        ..Default::default()
    })
}

/// The rest of a community's page, past its head: its day of making and cover photo, and its games, the two asked at
/// once.
pub fn club_rest(id: i64) -> ClubRest {
    let ((created, cover), (games, hidden)) = both(
        || {
            // (Its day of making is only in the v2 list of communities.)
            let made = get(&format!("https://groups.roblox.com/v2/groups?groupIds={id}"), None).ok().and_then(|d| d.pointer("/data/0").cloned()).unwrap_or_default();
            // Its cover photo: the profile platform names it (an image asset), as Roblox's community page asks it.
            let cover = post(
                "https://apis.roblox.com/profile-platform-api/v1/profiles/get",
                &serde_json::json!({ "profileType": "Community", "profileId": id.to_string(), "components": [{ "component": "CoverPhoto" }] }),
                None,
            )
            .ok()
            .and_then(|p| p.pointer("/components/CoverPhoto/coverPhotoId").and_then(Value::as_i64))
            .filter(|a| *a > 0)
            .and_then(|a| thumbs("assets?size=1440x456&assetIds=", &[a]).remove(&a))
            .unwrap_or_default();
            (crate::time::iso_secs(&text(&made, "created")).unwrap_or(0), cover)
        },
        || {
            // The public ones and all of them, asked at once; the rest of "all" is what isn't public. (Two lists, not one:
            // "all" in pages of 100 could leave a public one out past the pages read.)
            let (public, every) = both(
                || games_pages(&format!("https://games.roblox.com/v2/groups/{id}/gamesV2?accessFilter=2&limit=50&sortOrder=Desc"), 1).0,
                || games_pages(&format!("https://games.roblox.com/v2/groups/{id}/gamesV2?accessFilter=1&limit=100&sortOrder=Desc"), 2).0,
            );
            let shown: std::collections::HashSet<i64> = public.iter().map(|v| int(v, "id")).collect();
            let others: Vec<Value> = every.into_iter().filter(|v| !shown.contains(&int(v, "id"))).collect();
            let (mut games, mut hidden) = both(|| listed_games(&public), || listed_games(&others));
            games.sort_by_key(|g| std::cmp::Reverse(g.visits));
            hidden.sort_by_key(|g| std::cmp::Reverse(g.visits));
            (games, hidden)
        },
    );
    ClubRest { created, cover, games, hidden }
}

/// A page of a community's members who hold `role` (10, newest first, as Roblox's community page shows them), with
/// their faces; the marks for the pages before and after it (empty: none). Asked signed in (`cookie`, empty: not), as
/// Roblox's page asks it: newer communities answer a list asked without a sign-in with 400 "The user is invalid or does
/// not exist" (Runworks, 265114249), older ones (Roblox, 7) answer it either way.
pub fn club_members(group: i64, role: i64, cursor: &str, cookie: &str) -> Result<(Vec<Friend>, String, String), String> {
    let mut url = format!("https://groups.roblox.com/v1/groups/{group}/roles/{role}/users?limit=10&sortOrder=Desc");
    if !cursor.is_empty() {
        url += &format!("&cursor={}", enc(cursor));
    }
    let d = get(&url, (!cookie.is_empty()).then_some(cookie))?;
    let mut list: Vec<Friend> = d
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| int(v, "userId") > 0)
        .map(|v| {
            let name = text(v, "username");
            let display = text(v, "displayName");
            Friend { id: int(v, "userId"), display: if display.is_empty() { name.clone() } else { display }, name, ..Default::default() }
        })
        .collect();
    let ids: Vec<i64> = list.iter().map(|f| f.id).collect();
    let mut got = faces(&ids);
    for f in &mut list {
        f.face = got.remove(&f.id).unwrap_or_default();
    }
    Ok((list, text(&d, "previousPageCursor"), text(&d, "nextPageCursor")))
}

/// The communities a community calls its allies (Roblox's Affiliates), as search hits with their icons, and how many
/// there are in all.
pub fn club_allies(group: i64) -> Result<(Vec<ClubHit>, i64), String> {
    let d = get(&format!("https://groups.roblox.com/v1/groups/{group}/relationships/allies?model.startRowIndex=0&model.maxRows=50"), None)?;
    let mut list: Vec<ClubHit> = d
        .get("relatedGroups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| int(v, "id") > 0)
        .map(|v| ClubHit {
            id: int(v, "id"),
            name: text(v, "name"),
            about: text(v, "description").trim().to_string(),
            members: int(v, "memberCount"),
            pic: String::new(),
            verified: v.get("hasVerifiedBadge").and_then(Value::as_bool) == Some(true),
        })
        .collect();
    let ids: Vec<i64> = list.iter().map(|h| h.id).collect();
    let got = thumbs("groups/icons?size=150x150&groupIds=", &ids);
    for h in &mut list {
        h.pic = got.get(&h.id).cloned().unwrap_or_default();
    }
    Ok((list, int(&d, "totalGroupCount")))
}

/// What a community sells (its Store), a page of 30, newest first, as the Marketplace lists things.
pub fn club_store(group: i64, cursor: &str) -> Result<(Vec<Ware>, String), String> {
    catalog("", cursor, &format!("&CreatorTargetId={group}&CreatorType=2&SortType=3"))
}

/// What an account may do in a community it is in: its role's name and rank, and each permission Roblox's API lists
/// for that role (groups.roblox.com/v1/groups/{id}/membership, signed in), by part, in the API's order.
#[derive(Clone, Debug, Default)]
pub struct ClubPerms {
    pub role: String,
    pub rank: i64,
    pub parts: Vec<(&'static str, Vec<(&'static str, bool)>)>,
}

/// The parts of a role's permissions and their names, as GroupPermissionsModel lists them (Roblox's Groups API v1).
pub const CLUB_PERMS: [(&str, &str, &[&str]); 4] = [
    ("members", "groupMembershipPermissions", &["changeRank", "inviteMembers", "removeMembers", "banMembers"]),
    ("posts", "groupPostsPermissions", &["viewStatus", "postToStatus"]),
    ("manage", "groupManagementPermissions", &["manageRelationships", "viewAuditLogs", "bypassSlowmode", "viewCommunityAnalytics"]),
    ("economy", "groupEconomyPermissions", &["spendGroupFunds", "advertiseGroup", "createItems", "manageItems", "addGroupPlaces", "manageGroupGames", "viewGroupPayouts", "viewAnalytics"]),
];

/// The account's role and permissions in a community; None: it isn't in it.
pub fn club_perms(group: i64, cookie: &str) -> Result<Option<ClubPerms>, String> {
    // BLOXKEEP_SHOT_PERMS=1: a hidden shot's account is a member, with some of each part.
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_PERMS").is_ok() {
        let parts = CLUB_PERMS.iter().map(|(part, _, names)| (*part, names.iter().enumerate().map(|(i, n)| (*n, i % 3 == 0)).collect())).collect();
        return Ok(Some(ClubPerms { role: "Member".into(), rank: 1, parts }));
    }
    let d = get(&format!("https://groups.roblox.com/v1/groups/{group}/membership"), Some(cookie))?;
    let Some(role) = d.pointer("/userRole/role").filter(|r| int(r, "rank") > 0) else { return Ok(None) };
    let p = d.get("permissions").cloned().unwrap_or_default();
    // (A permission Roblox doesn't send is left out, and a part with none.)
    let parts = CLUB_PERMS
        .iter()
        .map(|(part, key, names)| (*part, names.iter().filter_map(|n| p.get(*key).and_then(|g| g.get(*n)).and_then(Value::as_bool).map(|on| (*n, on))).collect::<Vec<_>>()))
        .filter(|(_, l)| !l.is_empty())
        .collect();
    Ok(Some(ClubPerms { role: text(role, "name"), rank: int(role, "rank"), parts }))
}

/// The account's Trusted Connections (friends it trusts: Roblox's own list, friends/find with FindTrustedFriends) and
/// who asks it to be one (the trusted-friends requests' senders), each as Roblox user ids.
pub fn trusted(cookie: &str, user: i64) -> Result<(Vec<i64>, Vec<i64>), String> {
    let mut ids: Vec<i64> = Vec::new();
    let mut cursor = String::new();
    for _ in 0..8 {
        let mut url = format!("https://friends.roblox.com/v1/users/{user}/friends/find?findFriendsType=1&limit=50");
        if !cursor.is_empty() {
            url += &format!("&cursor={}", enc(&cursor));
        }
        let d = get(&url, Some(cookie))?;
        ids.extend(d.get("PageItems").and_then(Value::as_array).into_iter().flatten().map(|v| int(v, "id")).filter(|i| *i > 0));
        cursor = text(&d, "NextCursor");
        if cursor.is_empty() || d.get("HasMore").and_then(Value::as_bool) == Some(false) {
            break;
        }
    }
    // (The requests are only asked of the account itself; a refusal leaves the list without them.)
    let asks = get("https://friends.roblox.com/v1/my/trusted-friends/requests?limit=50", Some(cookie))
        .map(|d| d.get("data").and_then(Value::as_array).into_iter().flatten().map(|v| int(v, "senderId")).filter(|i| *i > 0).collect())
        .unwrap_or_default();
    Ok((ids, asks))
}

/// A Trusted Connection move with a friend, as Roblox's own app names them: "send-trusted-friend-request",
/// "accept-trusted-friend-request", "ignore-trusted-friend-request" or "remove-trusted-friend".
pub fn trusted_act(cookie: &str, user: i64, what: &str) -> Result<(), String> {
    if !matches!(what, "send-trusted-friend-request" | "accept-trusted-friend-request" | "ignore-trusted-friend-request" | "remove-trusted-friend") {
        return Err("Invalid".into());
    }
    send_text("POST", &format!("https://friends.roblox.com/v1/users/{user}/{what}"), &serde_json::json!({}), Some(cookie)).map(|_| ())
}

/// A community's join requests (Roblox's Requests: its newest first, up to 25), as people with their faces. Only for an
/// account whose role may let members in.
pub fn club_requests(group: i64, cookie: &str) -> Result<Vec<Friend>, String> {
    let d = get(&format!("https://groups.roblox.com/v1/groups/{group}/join-requests?limit=25&sortOrder=Desc"), Some(cookie))?;
    let mut list: Vec<Friend> = d
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.get("requester"))
        .filter(|u| int(u, "userId") > 0)
        .map(|u| {
            let name = text(u, "username");
            let display = text(u, "displayName");
            Friend { id: int(u, "userId"), display: if display.is_empty() { name.clone() } else { display }, name, ..Default::default() }
        })
        .collect();
    let ids: Vec<i64> = list.iter().map(|f| f.id).collect();
    let mut got = faces(&ids);
    for f in &mut list {
        f.face = got.remove(&f.id).unwrap_or_default();
    }
    Ok(list)
}

/// Lets a join request in (`yes`) or turns it down.
pub fn club_request_answer(group: i64, user: i64, yes: bool, cookie: &str) -> Result<(), String> {
    send_said(if yes { "POST" } else { "DELETE" }, &format!("https://groups.roblox.com/v1/groups/{group}/join-requests/users/{user}"), &serde_json::json!({}), cookie).map(|_| ())
}

/// Posts the community's shout (Roblox filters it; an empty one clears it).
pub fn club_shout(group: i64, message: &str, cookie: &str) -> Result<(), String> {
    send_said("PATCH", &format!("https://groups.roblox.com/v1/groups/{group}/status"), &serde_json::json!({ "message": message }), cookie).map(|_| ())
}

/// Moves a member to another role of the community (its role id).
pub fn club_set_role(group: i64, user: i64, role: i64, cookie: &str) -> Result<(), String> {
    send_said("PATCH", &format!("https://groups.roblox.com/v1/groups/{group}/users/{user}"), &serde_json::json!({ "roleId": role }), cookie).map(|_| ())
}

/// Takes a member out of the community.
pub fn club_kick(group: i64, user: i64, cookie: &str) -> Result<(), String> {
    send_said("DELETE", &format!("https://groups.roblox.com/v1/groups/{group}/users/{user}"), &serde_json::json!({}), cookie).map(|_| ())
}

/// The communities a user is in, with their rank's name there and their icons (Roblox shows anyone's).
pub fn clubs_of(user: i64) -> Result<Vec<Group>, String> {
    let d = get(&format!("https://groups.roblox.com/v2/users/{user}/groups/roles"), None)?;
    let mut groups: Vec<Group> = d
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let g = v.get("group")?;
            Some(Group { id: int(g, "id"), name: text(g, "name"), role: v.get("role").map(|r| text(r, "name")).unwrap_or_default(), members: int(g, "memberCount"), pic: String::new(), verified: g.get("hasVerifiedBadge").and_then(Value::as_bool) == Some(true) })
        })
        .filter(|g| g.id > 0)
        .collect();
    // (The account's primary one first, as its profile lists them.)
    let primary = primary_club(user).ok().flatten();
    groups.sort_by_key(|g| Some(g.id) != primary);
    let ids: Vec<i64> = groups.iter().map(|g| g.id).collect();
    let got = thumbs("groups/icons?size=150x150&groupIds=", &ids);
    for g in &mut groups {
        g.pic = got.get(&g.id).cloned().unwrap_or_default();
    }
    Ok(groups)
}

/// The communities each user is in, with their rank's name there, asked once since the app opened.
fn club_book() -> &'static std::sync::Mutex<HashMap<i64, HashMap<i64, String>>> {
    static BOOK: std::sync::OnceLock<std::sync::Mutex<HashMap<i64, HashMap<i64, String>>>> = std::sync::OnceLock::new();
    BOOK.get_or_init(Default::default)
}

/// An account just joined a community: its communities are asked of Roblox again at the next look.
pub fn club_forget(user: i64) {
    club_book().hold().remove(&user);
}

pub fn club_left(id: i64, user: i64) {
    {
        let mut book = club_book().hold();
        if let Some(groups) = book.get_mut(&user) {
            groups.remove(&id);
        }
    }
}

/// Which of these users are in a community, each with their rank's name (Roblox shows anyone's communities). Roblox's
/// own page tells this of one account at a time.
pub fn club_mine(id: i64, users: &[i64]) -> Vec<(i64, String)> {
    let mut out = Vec::new();
    for &user in users.iter().take(40) {
        let known = club_book().hold().get(&user).cloned();
        let of = match known {
            Some(of) => of,
            None => {
                let Ok(d) = get(&format!("https://groups.roblox.com/v2/users/{user}/groups/roles"), None) else { continue };
                let of: HashMap<i64, String> = d
                    .get("data")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|v| (v.pointer("/group/id").and_then(Value::as_i64).unwrap_or(0), v.pointer("/role/name").and_then(Value::as_str).unwrap_or_default().to_string()))
                    .collect();
                club_book().hold().insert(user, of.clone());
                of
            }
        };
        if let Some(role) = of.get(&id) {
            out.push((user, role.clone()));
        }
    }
    out
}

/// The signed-in user's Roblox connections who joined this community.
pub fn club_friends(group: i64, user: i64, cookie: &str) -> Result<Vec<Friend>, String> {
    let response = get(&format!("https://groups.roblox.com/v1/users/{user}/friends/groups/roles"), Some(cookie))?;
    let rows = response.get("data").and_then(Value::as_array).ok_or_else(String::new)?;
    let mut members: Vec<Friend> = rows.iter().filter_map(|row| {
        let member = row.get("user")?;
        let id = int(member, "userId");
        let groups = row.get("groups").and_then(Value::as_array)?;
        if id <= 0 || !groups.iter().any(|g| g.pointer("/group/id").and_then(Value::as_i64) == Some(group)) {
            return None;
        }
        let name = text(member, "username");
        let display = text(member, "displayName");
        let display = if !display.is_empty() { display } else if !name.is_empty() { name.clone() } else { id.to_string() };
        Some(Friend { id, name, display, ..Default::default() })
    }).collect();
    let ids: Vec<i64> = members.iter().map(|f| f.id).collect();
    let mut pictures = faces(&ids);
    for friend in &mut members {
        friend.face = pictures.remove(&friend.id).unwrap_or_default();
    }
    members.sort_by_cached_key(|f| (f.display.to_lowercase(), f.id));
    Ok(members)
}

/// A user's profile as Roblox shows it to anyone, and what only their own sign-in gets (the Robux).
#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub name: String,
    pub display: String,
    pub about: String,
    /// The day they joined, as Roblox writes it (2006-03-08T…).
    pub joined: String,
    pub face: String,
    /// The whole avatar, standing (the face is the head only).
    pub body: String,
    /// Their face with the profile frame they put on it (Roblox Plus), as Roblox draws it into the picture; empty
    /// when they have none.
    pub framed: String,
    /// The avatar background they put behind their avatar on Roblox (768×432; empty: none), and their whole avatar
    /// drawn large (720×720) to stand on it, as the top of their Roblox profile shows them.
    pub backdrop: String,
    pub stand: String,
    pub friends: i64,
    pub followers: i64,
    pub following: i64,
    pub robux: Option<i64>,
    pub groups: Vec<Group>,
    /// The games they marked as favourites (newest first) and all public ones they made (most played first: the page
    /// shows a shelf of them, See all the rest), as Roblox shows
    /// anyone; and their newest badges, which Roblox gives only to a signed-in request.
    pub favs: Vec<ClubGame>,
    pub made: Vec<ClubGame>,
    /// They made more than `made` holds (Roblox's list goes on past the pages read).
    pub made_more: bool,
    pub badges: Vec<Badge>,
    /// The things they show off on their page (Roblox's Collections: up to six, chosen by them).
    pub collection: Vec<Ware>,
    /// The pictures across the top of their page, sharp (768×432): the games they like, then more of the first one's
    /// own pictures when they like few. One 480×270 cover stretched across the page came out blurred.
    pub banner: Vec<String>,
    /// Each banner picture's id as uploaded (0: none), for the page to swap in the picture at 1024×576
    /// (`uploaded_picture`) once it is fetched.
    pub banner_assets: Vec<i64>,
    /// The marks Roblox puts beside the name at the top of the page: its verified mark, Roblox Plus, and Roblox's own
    /// staff.
    pub verified: bool,
    pub plus: bool,
    pub staff: bool,
}

/// A badge won in a game.
#[derive(Clone, Debug, Default)]
pub struct Badge {
    pub name: String,
    pub pic: String,
}

/// How many games or badges a profile's shelf shows.
pub const SHELF: usize = 14;

/// A list of games as games.roblox.com gives one (a user's favourites, the ones they made), with their icons.
fn games_list(url: &str) -> Vec<ClubGame> {
    listed_games(&games_pages(url, 1).0)
}

/// Roblox's grey stand-in for a game that has no picture of its own (its address names "GameIcon<n>" or
/// "GameMediaItem<n>" where a real one names "Image"; checked 2026-11-12): left out, so its tile shows the game's
/// letter rather than a grey Roblox mark that reads as a broken picture.
pub fn stand_in(url: &str) -> bool {
    url.split('/').any(|part| part.starts_with("GameIcon") || part.starts_with("GameMediaItem"))
}

/// Roblox Plus and Roblox's staff, as the profile page's top asks them of the profile platform. Only a signed-in ask
/// is told: answered without one, Plus is left out and staff reads false. Neither when it doesn't answer.
fn header_marks(viewer: &str, user: i64) -> (bool, bool) {
    if viewer.is_empty() {
        return (false, false);
    }
    let head = post(
        "https://apis.roblox.com/profile-platform-api/v1/profiles/get",
        &serde_json::json!({ "profileType": "User", "profileId": user.to_string(), "components": [{ "component": "UserProfileHeader" }] }),
        Some(viewer),
    )
    .ok();
    let flag = |k: &str| head.as_ref().and_then(|h| h.pointer(&format!("/components/UserProfileHeader/{k}"))).and_then(Value::as_bool) == Some(true);
    (flag("isRobloxPlus"), flag("isRobloxAdmin"))
}

/// A user's profile. The user must come; the counts, the Robux and the communities are left out when Roblox doesn't
/// give them. `cookie` is the user's own sign-in (their own profile; empty for anyone else's); `viewer` is the
/// sign-in that asks for the marks beside the name, which Roblox tells only a signed-in ask.
pub fn profile(cookie: &str, viewer: &str, user: i64) -> Result<Profile, String> {
    let count = |url: String, with: Option<&str>| get(&url, with).ok().map(|d| int(&d, "count")).unwrap_or(0);
    let signed = !cookie.is_empty();
    let communities = || {
        let mut groups: Vec<Group> = get(&format!("https://groups.roblox.com/v2/users/{user}/groups/roles"), None)
            .ok()
            .and_then(|d| d.get("data").and_then(Value::as_array).cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|v| {
                let g = v.get("group")?;
                Some(Group { id: int(g, "id"), name: text(g, "name"), role: v.get("role").map(|r| text(r, "name")).unwrap_or_default(), members: int(g, "memberCount"), pic: String::new(), verified: g.get("hasVerifiedBadge").and_then(Value::as_bool) == Some(true) })
            })
            .filter(|g| g.id > 0)
            .collect();
        let ids: Vec<i64> = groups.iter().map(|g| g.id).collect();
        let got = thumbs("groups/icons?size=150x150&groupIds=", &ids);
        for g in &mut groups {
            g.pic = got.get(&g.id).cloned().unwrap_or_default();
        }
        groups
    };
    let favourites = || {
        let mut favs = games_list(&format!("https://games.roblox.com/v2/users/{user}/favorite/games?limit=25&sortOrder=Desc&accessFilter=2"));
        favs.truncate(SHELF);
        favs
    };
    // All their public games (two pages of 50), most played first: the page shows a shelf of them and the rest on See
    // all. Roblox's own profile shows only the ones they added to it, so the others read as hidden there.
    let creations = || {
        let (all, more) = games_pages(&format!("https://games.roblox.com/v2/users/{user}/games?accessFilter=2&limit=50&sortOrder=Desc"), 2);
        let mut made = listed_games(&all);
        made.sort_by_key(|g| std::cmp::Reverse(g.visits));
        (made, more)
    };
    let won_badges = || {
        if !signed {
            return Vec::new();
        }
        let mut badges: Vec<(i64, Badge)> = get(&format!("https://badges.roblox.com/v1/users/{user}/badges?limit=25&sortOrder=Desc"), Some(cookie))
            .ok()
            .and_then(|d| d.get("data").and_then(Value::as_array).cloned())
            .unwrap_or_default()
            .iter()
            .filter(|v| int(v, "id") > 0)
            .map(|v| (int(v, "id"), Badge { name: text(v, "name").trim().to_string(), pic: String::new() }))
            .take(SHELF)
            .collect();
        let ids: Vec<i64> = badges.iter().map(|b| b.0).collect();
        let got = thumbs("badges/icons?size=150x150&badgeIds=", &ids);
        for (id, b) in &mut badges {
            b.pic = got.get(id).cloned().unwrap_or_default();
        }
        badges.into_iter().map(|b| b.1).collect::<Vec<Badge>>()
    };
    let won = || both(won_badges, || collection(user));
    // Nothing here waits for anything else, so it is all asked at once (ten asks one after another took 3 s).
    let (((d, (plus, staff)), (friends, robux)), ((groups, (favs, made, made_more, banner)), ((badges, collection), (((face, framed), (body, (backdrop, stand))), (followers, following))))) = both(
        || {
            both(
                || both(|| get(&format!("https://users.roblox.com/v1/users/{user}"), None), || header_marks(viewer, user)),
                || {
                    both(
                        // Roblox counts friends only for a signed-in request (it answers 0 to others).
                        || if signed { count("https://friends.roblox.com/v1/my/friends/count".into(), Some(cookie)) } else { count(format!("https://friends.roblox.com/v1/users/{user}/friends/count"), None) },
                        || if signed { robux(cookie, user) } else { None },
                    )
                },
            )
        },
        || {
            both(
                || {
                    let (groups, (favs, (made, made_more))) = both(communities, || both(favourites, creations));
                    let banner = banner_pics(&favs, &made);
                    (groups, (favs, made, made_more, banner))
                },
                || {
                    both(won, || {
                        both(
                            || {
                                both(
                                    || both(|| faces(&[user]).remove(&user).unwrap_or_default(), || framed_face(viewer, user)),
                                    || both(|| thumbs("users/avatar?size=420x420&userIds=", &[user]).remove(&user).unwrap_or_default(), || roblox_look(viewer, user)),
                                )
                            },
                            || both(|| count(format!("https://friends.roblox.com/v1/users/{user}/followers/count"), None), || count(format!("https://friends.roblox.com/v1/users/{user}/followings/count"), None)),
                        )
                    })
                },
            )
        },
    );
    let d = d?;
    // (A hidden shot has no real sign-in to be told the marks: BLOXKEEP_SHOT_MARKS=1 shows all three.)
    #[cfg(feature = "shot")]
    let (plus, staff) = if std::env::var("BLOXKEEP_SHOT_MARKS").is_ok() { (true, true) } else { (plus, staff) };
    Ok(Profile {
        name: text(&d, "name"),
        display: text(&d, "displayName"),
        about: text(&d, "description"),
        joined: text(&d, "created"),
        face,
        body,
        framed,
        backdrop,
        stand,
        friends,
        followers,
        following,
        robux,
        groups,
        favs,
        made,
        made_more,
        badges,
        collection,
        banner_assets: banner.iter().map(|b| b.1).collect(),
        banner: banner.into_iter().map(|b| b.0).collect(),
        verified: d.get("hasVerifiedBadge").and_then(Value::as_bool) == Some(true),
        plus,
        staff,
    })
}

/// A user's face with their profile frame drawn round it by Roblox (`includeProfileFrame`, as Roblox's own avatar
/// pictures ask it: Roblox marks the answer "ProfileFrame" when it put one in); empty when they wear none. Asked
/// signed in (`viewer`), as Roblox's own pages ask it.
fn framed_face(viewer: &str, user: i64) -> String {
    let Ok(d) = get(&format!("https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={user}&size=420x420&format=Png&isCircular=false&includeProfileFrame=true"), (!viewer.is_empty()).then_some(viewer)) else {
        return String::new();
    };
    let Some(v) = d.pointer("/data/0") else { return String::new() };
    let framed = v.get("optionals").and_then(Value::as_array).is_some_and(|o| o.iter().any(|x| x.as_str() == Some("ProfileFrame")));
    if framed && v.get("state").and_then(Value::as_str) == Some("Completed") { text(v, "imageUrl") } else { String::new() }
}

/// `framed_face` for many users, 100 an ask: the faces of those wearing a profile frame (Roblox Plus), by id; the rest
/// are left out. Each answer (a frame or none) is kept for `FRAMED_KEPT`, as faces are: the friends list is read every
/// minute. A face Roblox is still drawing is asked again next time.
fn framed_faces(viewer: &str, users: &[i64]) -> HashMap<i64, String> {
    use std::sync::{LazyLock, Mutex};
    use std::time::Instant;
    const FRAMED_KEPT: Duration = Duration::from_secs(2 * 3600);
    static BOOK: LazyLock<Mutex<HashMap<i64, (String, Instant)>>> = LazyLock::new(Default::default);
    let mut out = HashMap::new();
    let mut missing = Vec::new();
    {
        let book = BOOK.hold();
        for id in users {
            match book.get(id) {
                Some((url, at)) if at.elapsed() < FRAMED_KEPT => {
                    if !url.is_empty() {
                        out.insert(*id, url.clone());
                    }
                }
                _ => missing.push(*id),
            }
        }
    }
    if missing.is_empty() {
        return out;
    }
    let got = each(missing.chunks(100).collect(), |chunk: &[i64]| {
        let ids: Vec<String> = chunk.iter().map(i64::to_string).collect();
        get(
            &format!("https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={}&size=150x150&format=Png&isCircular=false&includeProfileFrame=true", ids.join(",")),
            (!viewer.is_empty()).then_some(viewer),
        )
    });
    let (mut framed, mut answered) = (0, 0);
    let mut book = BOOK.hold();
    if book.len() > 5000 {
        book.clear();
    }
    for d in got.into_iter().flatten() {
        for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
            // (Only a face Roblox is still drawing is asked again; a blocked one has no frame to show either.)
            let state = v.get("state").and_then(Value::as_str).unwrap_or_default();
            if state == "Pending" {
                continue;
            }
            answered += 1;
            let has = state == "Completed" && v.get("optionals").and_then(Value::as_array).is_some_and(|o| o.iter().any(|x| x.as_str() == Some("ProfileFrame")));
            let url = if has { text(v, "imageUrl") } else { String::new() };
            if !url.is_empty() {
                framed += 1;
                out.insert(int(v, "targetId"), url.clone());
            }
            book.insert(int(v, "targetId"), (url, Instant::now()));
        }
    }
    crate::hooks::note(&format!("Friends: profile frames asked for {} people in {} asks, {answered} answered, {framed} wear one.", missing.len(), missing.len().div_ceil(100)));
    out
}

/// The avatar background a user put on (its picture) and, when there is one, their whole avatar drawn large to stand
/// on it; both empty when they have none. Asked signed in (`viewer`).
fn roblox_look(viewer: &str, user: i64) -> (String, String) {
    match profile_background(viewer, user) {
        Ok(Some(b)) if !b.pic.is_empty() => (b.pic, thumbs("users/avatar?size=720x720&userIds=", &[user]).remove(&user).unwrap_or_default()),
        _ => (String::new(), String::new()),
    }
}

/// A profile's banner: the liked and made games' wide pictures at 768×432 (six at most), filled up with the first
/// game's own pictures (its Roblox page's) when there are fewer; each with its id as uploaded (0: none), which the
/// page fetches at 1024×576.
fn banner_pics(favs: &[ClubGame], made: &[ClubGame]) -> Vec<(String, i64)> {
    const MOST: usize = 6;
    let us: Vec<i64> = favs.iter().chain(made.iter()).map(|g| g.universe).filter(|u| *u > 0).take(MOST).collect();
    let big = covers_with_assets(&us);
    let mut out: Vec<(String, i64)> = Vec::new();
    let add = |out: &mut Vec<(String, i64)>, (u, a): (String, i64)| {
        if !stand_in(&u) && !out.iter().any(|(o, _)| *o == u) {
            out.push((u, a));
        }
    };
    for u in &us {
        if let Some(pic) = big.get(u) {
            add(&mut out, pic.clone());
        }
    }
    if out.len() < MOST {
        if let Some(first) = us.first() {
            for pic in shots_with_assets(*first) {
                if out.len() >= MOST {
                    break;
                }
                add(&mut out, pic);
            }
        }
    }
    out
}

/// Something in the Marketplace: an item or a bundle, who made it, and its price (None: not on sale; 0: free).
#[derive(Clone, Debug, Default)]
pub struct Ware {
    pub id: i64,
    pub bundle: bool,
    pub name: String,
    pub maker: String,
    pub price: Option<i64>,
    pub pic: String,
    /// What it says of itself, and Roblox's id for it as a thing sold (empty: an old kind this app can't buy).
    pub about: String,
    pub collectible: String,
}

/// A thing's maker, its own words and the id it is sold by, for one a list gave without them (Limited deals': only its
/// name and price). None: Roblox has no such id for it (an old kind).
pub fn ware_rest(id: i64, bundle: bool) -> Result<Option<(String, String, String)>, String> {
    let kind = if bundle { "Bundle" } else { "Asset" };
    let d = read_post("https://catalog.roblox.com/v1/catalog/items/details", &serde_json::json!({ "items": [{ "itemType": kind, "id": id }] }), None)?;
    let Some(v) = d.pointer("/data/0") else { return Ok(None) };
    let sold_by = text(v, "collectibleItemId");
    Ok((!sold_by.is_empty()).then(|| (text(v, "creatorName"), text(v, "description").trim().to_string(), sold_by)))
}

/// What a thing's maker sells it for on the Marketplace, as Roblox says when its page is opened: the price, and
/// whether it can be bought there now (on sale, not only inside a game, not sold out).
#[derive(Clone, Debug, Default)]
pub struct Offer {
    pub price: i64,
    pub open: bool,
    product: String,
    seller: i64,
    seller_kind: String,
}

pub fn offer(collectible: &str) -> Result<Offer, String> {
    let d = read_post("https://apis.roblox.com/marketplace-items/v1/items/details", &serde_json::json!({ "itemIds": [collectible] }), None)?;
    let v = d.get(0).ok_or("Roblox")?;
    let product = text(v, "collectibleProductId");
    // (productSaleStatus 3: on sale; 0: off sale. A stock of 0 is a thing with no limit.)
    let open = int(v, "productSaleStatus") == 3 && text(v, "saleLocationType").starts_with("Shop") && (int(v, "assetStock") == 0 || int(v, "unitsAvailableForConsumption") > 0) && !product.is_empty();
    Ok(Offer { price: int(v, "price"), open, product, seller: int(v, "creatorId"), seller_kind: text(v, "creatorType") })
}

/// One copy of a Limited offered by its owner (marketplace-sales v1 resellers, as Roblox's app lists them: its
/// collectibleItemInstanceId and collectibleProductId, the seller, the price and the copy's number).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResaleOffer {
    pub price: i64,
    pub seller: String,
    pub seller_id: i64,
    seller_kind: String,
    pub serial: i64,
    instance: String,
    product: String,
}

/// The cheapest copies on resale, cheapest first (no sign-in needed, as Roblox's item page reads them).
pub fn resellers(collectible: &str) -> Result<Vec<ResaleOffer>, String> {
    let d = get(&format!("https://apis.roblox.com/marketplace-sales/v1/item/{}/resellers?limit=10", enc(collectible)), None)?;
    let mut list: Vec<ResaleOffer> = d
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|v| ResaleOffer {
            price: int(v, "price"),
            seller: v.get("seller").map(|x| text(x, "name")).unwrap_or_default(),
            seller_id: v.get("seller").map(|x| int(x, "sellerId")).unwrap_or(0),
            seller_kind: v.get("seller").map(|x| text(x, "sellerType")).unwrap_or_default(),
            serial: int(v, "serialNumber"),
            instance: text(v, "collectibleItemInstanceId"),
            product: text(v, "collectibleProductId"),
        })
        .filter(|o| o.price > 0 && !o.instance.is_empty() && !o.product.is_empty())
        .collect();
    list.sort_by_key(|o| o.price);
    Ok(list)
}

/// The signed-in account buys that copy from its owner, at the price shown. The list is read again first: a copy
/// already sold or offered at another price ("gone") stops it here, and Roblox holds it to the price itself (the same
/// purchase-resale call and fields its app sends). Asked once.
pub fn buy_resale(cookie: &str, user: i64, collectible: &str, offer: &ResaleOffer) -> Result<(), String> {
    if !resellers(collectible)?.iter().any(|o| o == offer) {
        return Err("gone".into());
    }
    let body = serde_json::json!({
        "collectibleItemId": collectible,
        "collectibleItemInstanceId": offer.instance,
        "collectibleProductId": offer.product,
        "expectedCurrency": 1,
        "expectedPrice": offer.price,
        "expectedPurchaserId": user.to_string(),
        "expectedPurchaserType": "User",
        "expectedSellerId": offer.seller_id,
        "expectedSellerType": offer.seller_kind,
        "idempotencyKey": session(),
    });
    let d = post(&format!("https://apis.roblox.com/marketplace-sales/v1/item/{collectible}/purchase-resale"), &body, Some(cookie))?;
    if d.get("purchased").and_then(Value::as_bool) == Some(true) {
        return Ok(());
    }
    Err(["errorMessage", "purchaseResult"].iter().map(|k| text(&d, k)).find(|t| !t.is_empty()).unwrap_or_else(|| "Roblox".into()))
}

/// One copy of a Limited the account owns, as Roblox's own Sell page reads them (marketplace-sales v1
/// resellable-instances: itemInstances[] with collectibleInstanceId, serialNumber, isHeld, saleState OnSale/OffSale):
/// on sale or not, at what price, and held (bought too lately to be resold yet).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnCopy {
    pub serial: i64,
    pub on_sale: bool,
    pub price: i64,
    pub held: bool,
    instance: String,
    product: String,
}

/// The account's own copies of a Limited (signed in: only its owner may read them).
pub fn own_copies(cookie: &str, user: i64, collectible: &str) -> Result<Vec<OwnCopy>, String> {
    let d = get(&format!("https://apis.roblox.com/marketplace-sales/v1/item/{}/resellable-instances?ownerType=User&ownerId={user}&limit=100", enc(collectible)), Some(cookie))?;
    let list = d.get("itemInstances").or(d.get("data")).and_then(Value::as_array).cloned().unwrap_or_default();
    if !list.is_empty() {
        let mut keys = Vec::new();
        shape(&d, "", &mut keys);
        keys.truncate(40);
        crate::net::note_worked(&format!("Resale: own copies answered with {}", keys.join(", ")));
    }
    Ok(list
        .iter()
        .map(|v| OwnCopy {
            serial: int(v, "serialNumber"),
            on_sale: text(v, "saleState") == "OnSale" || v.get("isOnSale").and_then(Value::as_bool) == Some(true),
            price: int(v, "price"),
            held: v.get("isHeld").and_then(Value::as_bool) == Some(true),
            instance: [text(v, "collectibleInstanceId"), text(v, "collectibleItemInstanceId")].into_iter().find(|t| !t.is_empty()).unwrap_or_default(),
            product: text(v, "collectibleProductId"),
        })
        .filter(|c| !c.instance.is_empty())
        .collect())
}

/// Puts the account's copy on sale at `price`, or takes it off (the same resale call and fields Roblox's app sends).
/// Roblox holds the price to its own limits and says why in its own words when it won't.
pub fn set_resale(cookie: &str, user: i64, collectible: &str, copy: &OwnCopy, on_sale: bool, price: i64) -> Result<(), String> {
    let body = serde_json::json!({
        "collectibleProductId": copy.product,
        "isOnSale": on_sale,
        "price": price,
        "sellerId": user,
        "sellerType": "User",
    });
    send_said("PATCH", &format!("https://apis.roblox.com/marketplace-sales/v1/item/{}/instance/{}/resale", enc(collectible), enc(&copy.instance)), &body, cookie).map(|_| ())
}

/// The signed-in account buys a thing from its maker at the price it was shown. The offer is read again first: a sale
/// that closed ("off") or a price that moved ("price") stops it here, and Roblox holds the purchase to the same price
/// itself. Asked once: nothing here sends it a second time.
pub fn buy(cookie: &str, user: i64, collectible: &str, price: i64) -> Result<(), String> {
    let o = offer(collectible)?;
    if !o.open {
        return Err("off".into());
    }
    if o.price != price {
        return Err("price".into());
    }
    let body = serde_json::json!({
        "collectibleItemId": collectible,
        "expectedCurrency": 1,
        "expectedPrice": price,
        "expectedPurchaserId": user.to_string(),
        "expectedPurchaserType": "User",
        "expectedSellerId": o.seller,
        "expectedSellerType": o.seller_kind,
        "idempotencyKey": session(),
        "collectibleProductId": o.product,
    });
    let d = post(&format!("https://apis.roblox.com/marketplace-sales/v1/item/{collectible}/purchase-item"), &body, Some(cookie))?;
    if d.get("purchased").and_then(Value::as_bool) == Some(true) {
        return Ok(());
    }
    Err(["errorMessage", "purchaseResult"].iter().map(|k| text(&d, k)).find(|t| !t.is_empty()).unwrap_or_else(|| "Roblox".into()))
}

/// A game's pass: what it gives, its price (None: not on sale), and whether the signed-in account that asked owns it.
/// (Kept in the cart between runs: pages/passes.rs.)
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Pass {
    pub id: i64,
    product: i64,
    pub name: String,
    pub about: String,
    pub price: Option<i64>,
    pub pic: String,
    pub owned: bool,
}

/// A game's passes, as Roblox lists them to anyone (a sign-in adds which of them its account owns).
pub fn passes(place: i64, cookie: Option<&str>) -> Result<Vec<Pass>, String> {
    let universe = int(&get(&format!("https://apis.roblox.com/universes/v1/places/{place}/universe"), None)?, "universeId");
    if universe == 0 {
        return Err("Roblox".into());
    }
    let d = get(&format!("https://apis.roblox.com/game-passes/v1/universes/{universe}/game-passes?passView=Full&pageSize=100"), cookie)?;
    let mut list: Vec<Pass> = d
        .get("gamePasses")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| int(v, "id") > 0)
        .map(|v| {
            let sold = v.get("isForSale").and_then(Value::as_bool) == Some(true);
            let name = [text(v, "displayName"), text(v, "name")].into_iter().find(|n| !n.trim().is_empty()).unwrap_or_default();
            Pass {
                id: int(v, "id"),
                product: int(v, "productId"),
                name: name.trim().to_string(),
                about: text(v, "displayDescription").trim().to_string(),
                price: v.get("price").and_then(Value::as_i64).filter(|_| sold),
                pic: String::new(),
                owned: v.get("isOwned").and_then(Value::as_bool) == Some(true),
            }
        })
        .collect();
    let ids: Vec<i64> = list.iter().map(|p| p.id).collect();
    let pics = thumbs("game-passes?size=150x150&gamePassIds=", &ids);
    for p in &mut list {
        p.pic = pics.get(&p.id).cloned().unwrap_or_default();
    }
    Ok(list)
}

/// The signed-in account buys a pass at the price it was shown. What Roblox sells it for is read again first: a sale
/// that closed ("off") or a price that moved ("price") stops it here, and Roblox holds the purchase to the same price
/// itself. Asked once: nothing here sends it a second time.
/// Passes as Roblox sells them now (their price, None when off sale): one it doesn't answer for is None.
pub fn passes_now(list: Vec<Pass>) -> Vec<Option<Pass>> {
    each(list, |mut p| {
        let now = get(&format!("https://apis.roblox.com/game-passes/v1/game-passes/{}/product-info", p.id), None).ok()?;
        p.price = now.get("PriceInRobux").and_then(Value::as_i64).filter(|_| now.get("IsForSale").and_then(Value::as_bool) == Some(true));
        p.product = int(&now, "ProductId");
        Some(p)
    })
}

pub fn buy_pass(cookie: &str, pass: &Pass, price: i64) -> Result<(), String> {
    let now = get(&format!("https://apis.roblox.com/game-passes/v1/game-passes/{}/product-info", pass.id), None)?;
    if now.get("IsForSale").and_then(Value::as_bool) != Some(true) {
        return Err("off".into());
    }
    let product = int(&now, "ProductId");
    if now.get("PriceInRobux").and_then(Value::as_i64) != Some(price) || product == 0 || product != pass.product {
        return Err("price".into());
    }
    let d = post(&format!("https://apis.roblox.com/game-passes/v1/game-passes/{product}/purchase"), &serde_json::json!({ "expectedPrice": price }), Some(cookie))?;
    if d.get("purchased").and_then(Value::as_bool) == Some(true) {
        return Ok(());
    }
    Err(["reason", "errorMessage"].iter().map(|k| text(&d, k)).find(|t| !t.is_empty()).unwrap_or_else(|| "Roblox".into()))
}

/// Which of these users own a thing of a kind ("Asset", "Bundle", "GamePass"): Roblox tells it of anyone whose
/// inventory is open; `me`, with its sign-in, of itself whatever its inventory's setting. Asked eight at a time; an
/// answer Roblox gave is kept for the session (a thing bought here is noted by the page itself), one it refused isn't.
pub fn owners(kind: &str, id: i64, users: &[i64], me: Option<(i64, &str)>) -> Vec<i64> {
    owned_by(kind, id, users, me).into_iter().filter(|(_, o)| *o).map(|(u, _)| u).collect()
}

/// Whether one account owns it: None when Roblox didn't say (not taken as "no": Buy waits rather than buy it twice).
pub fn owns(kind: &str, id: i64, user: i64, cookie: &str) -> Option<bool> {
    owned_by(kind, id, &[user], Some((user, cookie))).get(&user).copied()
}

/// What Roblox said of each account, kept for the session; one it didn't answer for is left out (asked again next time).
fn owned_by(kind: &str, id: i64, users: &[i64], me: Option<(i64, &str)>) -> HashMap<i64, bool> {
    type Owns = std::sync::Mutex<HashMap<(String, i64, i64), bool>>;
    static OWNS: std::sync::OnceLock<Owns> = std::sync::OnceLock::new();
    let known = OWNS.get_or_init(Default::default);
    let users: Vec<i64> = users.iter().take(40).copied().collect();
    let mut owns: HashMap<i64, bool> = {
        let k = known.lock().unwrap_or_else(|e| e.into_inner());
        users.iter().filter_map(|u| k.get(&(kind.to_string(), id, *u)).map(|o| (*u, *o))).collect()
    };
    let ask: Vec<i64> = users.iter().copied().filter(|u| !owns.contains_key(u)).collect();
    for group in ask.chunks(8) {
        let got = each(group.to_vec(), |user| {
            let cookie = me.filter(|m| m.0 == user).map(|m| m.1);
            (user, get(&format!("https://inventory.roblox.com/v1/users/{user}/items/{kind}/{id}/is-owned"), cookie).ok().and_then(|v| v.as_bool()))
        });
        let mut k = known.lock().unwrap_or_else(|e| e.into_inner());
        for (user, answer) in got {
            if let Some(o) = answer {
                k.insert((kind.to_string(), id, user), o);
                owns.insert(user, o);
            }
        }
    }
    owns.retain(|u, _| users.contains(u));
    owns
}

/// What is unread for the account: its notifications and its messages, as Roblox's top bar counts them (0 for one
/// Roblox doesn't say).
pub fn unread(cookie: &str) -> (i64, i64) {
    let n = get("https://notifications.roblox.com/v2/stream-notifications/unread-count", Some(cookie)).ok().and_then(|d| d.get("unreadNotifications").and_then(Value::as_i64)).unwrap_or(0);
    let m = get("https://privatemessages.roblox.com/v1/messages/unread/count", Some(cookie)).ok().and_then(|d| d.get("count").and_then(Value::as_i64)).unwrap_or(0);
    (n, m)
}

/// Roblox holding the account (its "not approved" page): the kind as Roblox writes it ("Warn", "Ban 1 Day", "Ban 7
/// Days", "Delete"…), when it began and ends (unix seconds; no end: for good, or a warning), the moderator's note, and
/// whether it can be taken back from here (a warning, or a ban that has run out: Roblox's own "I agree" button).
#[derive(Clone, Debug, Default)]
pub struct Held {
    pub kind: String,
    pub ends: Option<i64>,
    pub note: String,
    pub back: bool,
}

/// None when Roblox has nothing against the account (usermoderation's not-approved, as the website's page asks it).
pub fn held(cookie: &str) -> Result<Option<Held>, String> {
    let d = get("https://usermoderation.roblox.com/v1/not-approved", Some(cookie))?;
    let kind = d.get("punishmentTypeDescription").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    if kind.is_empty() {
        return Ok(None);
    }
    let when = |k: &str| d.get(k).and_then(Value::as_str).and_then(crate::time::iso_secs);
    let ends = when("endDate");
    let now = crate::time::now_secs();
    let warn = kind.to_ascii_lowercase().starts_with("warn") || kind.to_ascii_lowercase().contains("reminder");
    Ok(Some(Held {
        back: warn || ends.is_some_and(|e| e <= now),
        ends,
        note: d.get("messageToUser").and_then(Value::as_str).unwrap_or_default().trim().to_string(),
        kind,
    }))
}

/// One place the account is signed in: Roblox's Settings › Security › Where you're logged in, read the way its own
/// page reads it (token-metadata-service; the page's source, account-security/sessionManagement, 2026-11-18).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    /// What logs it out (Roblox's "token": not the sign-in itself).
    pub token: String,
    /// Roblox's kind of device: "App", "Browser", "Studio" or "Unknown" ("" when Roblox has none).
    pub kind: String,
    /// The browser ("Chrome"…) for a browser, and the system ("Windows", "Android", "Xbox"…), as Roblox names them.
    pub app: String,
    pub os: String,
    /// City, region and country, the ones Roblox has (from the address: a VPN's place shows as the place).
    pub place: Vec<String>,
    pub ip: String,
    /// Last used (unix seconds); None for old ones Roblox knows nothing of.
    pub last: Option<i64>,
    /// Bloxkeep's own sign-in for the account (Roblox's "current session": it can't be logged out from itself).
    pub this: bool,
    /// A device Roblox trusts more (its "Trusted" chip).
    pub trusted: bool,
    /// The sign-in it was made from (a Roblox window opened from a signed-in one), "" for none.
    pub parent: String,
}

/// Every place the account is signed in, page after page (25 a page, as Roblox's page asks; at most 400).
pub fn sessions(cookie: &str) -> Result<Vec<Session>, String> {
    let base = "https://apis.roblox.com/token-metadata-service/v1/sessions?desiredLimit=25";
    let mut out: Vec<Session> = Vec::new();
    let mut cursor = String::new();
    for _ in 0..16 {
        let url = if cursor.is_empty() {
            base.to_string()
        } else {
            format!("{base}&nextCursor={}", percent_encoding::utf8_percent_encode(&cursor, percent_encoding::NON_ALPHANUMERIC))
        };
        let d = ask(&url, cookie, "sessions")?;
        let word = |v: Option<&Value>, k: &str| v.and_then(|v| v.get(k)).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        for s in d.get("sessions").and_then(Value::as_array).into_iter().flatten() {
            let (agent, at) = (s.get("agent"), s.get("location"));
            let token = word(Some(s), "token").unwrap_or_default();
            // (A page can repeat one from the page before: Roblox's own page asks again for short pages.)
            if token.is_empty() || out.iter().any(|o| o.token == token) {
                continue;
            }
            out.push(Session {
                token,
                kind: word(agent, "type").unwrap_or_default(),
                app: word(agent, "value").unwrap_or_default(),
                os: word(agent, "os").unwrap_or_default(),
                place: ["city", "subdivision", "country"].iter().filter_map(|k| word(at, k)).collect(),
                ip: word(Some(s), "lastAccessedIp").unwrap_or_default(),
                // (Milliseconds, as a string.)
                last: s.get("lastAccessedTimestampEpochMilliseconds").and_then(|v| v.as_str().and_then(|t| t.parse::<i64>().ok()).or_else(|| v.as_i64())).filter(|ms| *ms > 0).map(|ms| ms / 1000),
                this: s.get("isCurrentSession").and_then(Value::as_bool).unwrap_or(false),
                trusted: s.get("isTrustedSession").and_then(Value::as_bool).unwrap_or(false),
                parent: word(Some(s), "parentSessionToken").unwrap_or_default(),
            });
        }
        cursor = word(Some(&d), "nextCursor").unwrap_or_default();
        if !d.get("hasMore").and_then(Value::as_bool).unwrap_or(false) || cursor.is_empty() {
            break;
        }
    }
    Ok(out)
}

/// Logs the account out of one place (Roblox's "Log out of session"). Roblox refuses Bloxkeep's own.
pub fn log_out_session(cookie: &str, token: &str) -> Result<(), String> {
    post_ok("https://apis.roblox.com/token-metadata-service/v1/logout", &serde_json::json!({ "token": token }), Some(cookie))
}

/// The places sorted as Roblox's page shows them, and this PC's part apart from the rest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    /// Bloxkeep's own sign-in, and how many Roblox windows were opened from it on this PC (same address): neither is
    /// logged out from here, so logging out every other place never closes a game being played.
    pub this: Option<Session>,
    pub here: usize,
    /// The others, the latest used first.
    pub known: Vec<Session>,
    /// Old ones Roblox knows nothing of (no time): one row on Roblox's page, logged out together.
    pub unknown: Vec<Session>,
}

/// Roblox's page's rules (commonHelpers.ts): one made from another at the same address, and not a different kind of
/// device, shows once (the newer); then the latest used first, the ones with no time last.
pub fn places(all: Vec<Session>) -> Places {
    let this = all.iter().find(|s| s.this).cloned();
    let (mut here, mut rest) = (0, Vec::new());
    for s in all.into_iter().filter(|s| !s.this) {
        match &this {
            Some(t) if s.parent == t.token && s.ip == t.ip => here += 1,
            _ => rest.push(s),
        }
    }
    let same_kind = |a: &Session, b: &Session| a.kind.is_empty() || b.kind.is_empty() || a.kind == b.kind;
    let gone: Vec<String> = rest
        .iter()
        .filter(|s| !s.parent.is_empty())
        .filter_map(|s| rest.iter().find(|p| p.token == s.parent && p.ip == s.ip && !(p.ip.is_empty() && s.ip.is_empty()) && same_kind(p, s)).map(|p| p.token.clone()))
        .collect();
    rest.retain(|s| !gone.contains(&s.token));
    let (mut known, unknown): (Vec<Session>, Vec<Session>) = rest.into_iter().partition(|s| s.last.is_some());
    known.sort_by(|a, b| b.last.cmp(&a.last));
    Places { this, here, known, unknown }
}

/// Takes the account back after a warning or a ban that has run out (the page's "I agree").
pub fn reactivate(cookie: &str) -> Result<(), String> {
    send_text("POST", "https://usermoderation.roblox.com/v1/not-approved/reactivate", &serde_json::json!({}), Some(cookie)).map(|_| ())
}

/// Saves what the account wears now as a new outfit called `name` (Roblox's "Create outfit"): its things, colours,
/// scales and body type, read from the avatar as it is.
pub fn save_outfit(cookie: &str, name: &str) -> Result<(), String> {
    let mut body = look_now(cookie)?;
    body["name"] = name.into();
    body["outfitType"] = "Avatar".into();
    send_text("POST", "https://avatar.roblox.com/v3/outfits/create", &body, Some(cookie)).map(|_| ())
}

/// An outfit made what the account wears now (its things, colours, scales and body type; its name kept).
pub fn update_outfit(cookie: &str, outfit: i64) -> Result<(), String> {
    let body = look_now(cookie)?;
    send_text("PATCH", &format!("https://avatar.roblox.com/v3/outfits/{outfit}"), &body, Some(cookie)).map(|_| ())
}

/// An outfit gone from the account (Roblox's Delete; what it held stays in the inventory).
pub fn delete_outfit(cookie: &str, outfit: i64) -> Result<(), String> {
    send_text("POST", &format!("https://avatar.roblox.com/v1/outfits/{outfit}/delete"), &serde_json::json!({}), Some(cookie)).map(|_| ())
}

/// What the account wears now, as an outfit's body.
fn look_now(cookie: &str) -> Result<Value, String> {
    let a = get("https://avatar.roblox.com/v2/avatar/avatar", Some(cookie))?;
    let assets: Vec<Value> = a
        .get("assets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let id = x.get("id")?.clone();
            let mut o = serde_json::Map::new();
            o.insert("id".into(), id);
            if let Some(m) = x.get("meta").filter(|m| m.is_object()) {
                o.insert("meta".into(), m.clone());
            }
            Some(Value::Object(o))
        })
        .collect();
    let mut body = serde_json::json!({ "assets": assets });
    for (from, to) in [("bodyColor3s", "bodyColor3s"), ("scales", "scale"), ("playerAvatarType", "playerAvatarType")] {
        if let Some(v) = a.get(from) {
            body[to] = v.clone();
        }
    }
    Ok(body)
}

/// The account wearing one more thing, as a picture, without changing what it wears (the Marketplace's "Try on"):
/// what it wears now, that thing put on (in the place of one of its kind, but for accessories, which stack), drawn by
/// Roblox's avatar render. The picture's address, or why not.
pub fn try_on(cookie: &str, asset: i64) -> Result<String, String> {
    // (Kinds worn many at once: hats, hair, face, neck, shoulder, front, back and waist things, layered clothes.)
    const STACK: [i64; 17] = [8, 41, 42, 43, 44, 45, 46, 47, 64, 65, 66, 67, 68, 69, 70, 71, 72];
    let d = get(&format!("https://economy.roblox.com/v2/assets/{asset}/details"), Some(cookie))?;
    let kind = d.get("AssetTypeId").and_then(Value::as_i64).ok_or_else(String::new)?;
    let a = get("https://avatar.roblox.com/v2/avatar/avatar", Some(cookie))?;
    let kind_of = |x: &Value| x.pointer("/assetType/id").and_then(Value::as_i64).unwrap_or(0);
    let mut assets: Vec<Value> = a
        .get("assets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|x| STACK.contains(&kind) || kind_of(x) != kind)
        .filter(|x| x.get("id").and_then(Value::as_i64) != Some(asset))
        .map(|x| {
            let mut o = serde_json::json!({ "id": x.get("id"), "assetType": { "id": kind_of(x), "name": x.pointer("/assetType/name").cloned().unwrap_or_default() } });
            for k in ["name", "currentVersionId", "meta"] {
                if let Some(v) = x.get(k) {
                    o[k] = v.clone();
                }
            }
            o
        })
        .collect();
    assets.push(serde_json::json!({ "id": asset, "name": d.get("Name").cloned().unwrap_or_default(), "assetType": { "id": kind, "name": "" } }));
    let colour = |k: &str| a.pointer(&format!("/bodyColor3s/{k}3")).cloned().unwrap_or_default();
    let body = serde_json::json!({
        "thumbnailConfig": { "thumbnailId": 1, "thumbnailType": "2d", "size": "420x420" },
        "avatarDefinition": {
            "assets": assets,
            "bodyColors": {
                "headColor": colour("headColor"), "torsoColor": colour("torsoColor"),
                "rightArmColor": colour("rightArmColor"), "leftArmColor": colour("leftArmColor"),
                "rightLegColor": colour("rightLegColor"), "leftLegColor": colour("leftLegColor"),
            },
            "scales": a.get("scales").cloned().unwrap_or_default(),
            "playerAvatarType": { "playerAvatarType": a.get("playerAvatarType").cloned().unwrap_or_default() },
        },
    });
    // (Roblox draws it a moment later: asked again until it is done.)
    for _ in 0..10 {
        let said: Value = serde_json::from_str(&send_text("POST", "https://avatar.roblox.com/v1/avatar/render", &body, Some(cookie))?).unwrap_or_default();
        let url = said.get("imageUrl").and_then(Value::as_str).unwrap_or_default();
        match said.get("state").and_then(Value::as_str).unwrap_or_default() {
            "Completed" if !url.is_empty() => return Ok(url.to_string()),
            "Pending" | "" => std::thread::sleep(std::time::Duration::from_millis(1200)),
            other => return Err(other.to_string()),
        }
    }
    Err("Pending".into())
}

/// The signed-in account's Robux.
pub fn robux(cookie: &str, user: i64) -> Option<i64> {
    get(&format!("https://economy.roblox.com/v1/users/{user}/currency"), Some(cookie)).ok().and_then(|d| d.get("robux").and_then(Value::as_i64))
}

/// A free limited that can still be had: how many are left of how many, whether its Marketplace page gives it too
/// (else only the game does), and the game it is given in (0 and empty until Roblox has said which).
#[derive(Clone, Debug, Default)]
pub struct Free {
    pub id: i64,
    pub name: String,
    pub pic: String,
    pub left: i64,
    pub total: i64,
    pub shop: bool,
    pub universe: i64,
    pub place: i64,
    pub game: String,
    /// Roblox has been asked for its game and answered (with no place still: it names none).
    pub known: bool,
}

/// Asked once since the app opened: the game a free limited is given in (0: Roblox names none), and a game's start
/// place and name.
fn free_book() -> &'static std::sync::Mutex<(HashMap<i64, i64>, HashMap<i64, (i64, String)>)> {
    static BOOK: std::sync::OnceLock<std::sync::Mutex<(HashMap<i64, i64>, HashMap<i64, (i64, String)>)>> = std::sync::OnceLock::new();
    BOOK.get_or_init(Default::default)
}

/// A Limited resold below what it is worth: Roblox's cheapest price for it now (`ware.price`), against Rolimons' RAP
/// (what it sold for lately) and Value (Rolimons' own figure; the RAP where it gives none). `projected`: Rolimons says
/// its RAP was pushed up by a few sales, so a "deal" against it isn't one.
#[derive(Clone, Debug, Default)]
pub struct LimitedDeal {
    pub ware: Ware,
    pub rap: i64,
    pub value: i64,
    pub projected: bool,
}

impl LimitedDeal {
    /// How much cheaper than its RAP (or its Value), in %, counted as Rolimons' Deals page counts it: 100 − price ÷ it.
    pub fn off(&self, by_value: bool) -> i64 {
        let base = if by_value { self.value } else { self.rap };
        match self.ware.price {
            Some(p) if p > 0 && base > 0 => 100 - (p * 100 + base / 2) / base,
            _ => 0,
        }
    }
}

/// What Rolimons says of one Limited: (bundle, id, name, RAP, Value or the RAP, projected).
type Rated = (bool, i64, String, i64, i64, bool);

/// Rolimons' figures for every Limited (api.rolimons.com's item details, no sign-in), kept 10 minutes: its figures
/// move slowly and it asks callers to keep their reads few.
fn rolimons_rated() -> Result<Vec<Rated>, String> {
    static KEPT: std::sync::Mutex<Option<(std::time::Instant, Vec<Rated>)>> = std::sync::Mutex::new(None);
    if let Some((at, list)) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
        && at.elapsed() < Duration::from_secs(600)
    {
        return Ok(list.clone());
    }
    let d = get("https://api.rolimons.com/items/v3/itemdetails", None)?;
    let mut list = Vec::new();
    for (bundle, key) in [(false, "assets"), (true, "bundles")] {
        for (id, v) in d.get(key).and_then(Value::as_object).into_iter().flatten() {
            // [name, acronym, rap, value, default value (the value, else the RAP), demand, trend, projected, hyped, …]
            let f = |i: usize| v.get(i).and_then(Value::as_i64).unwrap_or(-1);
            let (Ok(id), Some(name)) = (id.parse::<i64>(), v.get(0).and_then(Value::as_str)) else { continue };
            let rap = f(2);
            if rap > 0 {
                list.push((bundle, id, name.to_string(), rap, if f(4) > 0 { f(4) } else { rap }, f(7) == 1));
            }
        }
    }
    if list.is_empty() {
        return Err("Rolimons sent no items".into());
    }
    *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), list.clone()));
    Ok(list)
}

/// Every Limited's cheapest price now, by (bundle, id): read from Roblox in full at most every PRICES_FULL (its
/// catalog's details, 120 things a call, no sign-in), and in between brought up to date from Rolimons' feed of the last
/// minutes' changes (one call), as Rolimons' own Deals page keeps itself current. RAPs that changed since come with it.
struct Prices {
    full_at: Option<std::time::Instant>,
    price: HashMap<(bool, i64), i64>,
    rap: HashMap<(bool, i64), i64>,
}

static PRICES: std::sync::LazyLock<std::sync::Mutex<Prices>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(Prices { full_at: None, price: HashMap::new(), rap: HashMap::new() }));

/// How often every price is asked of Roblox again (some 22 calls, spaced): Roblox refuses (429) a burst of them.
const PRICES_FULL: Duration = Duration::from_secs(30 * 60);

/// All the prices, asked of Roblox a call at a time with a pause between; one still refused for asking too often after
/// `read_post`'s waits stops the read, and the rest wait for the next full read. Err only when none came.
fn read_all_prices(rated: &[Rated]) -> Result<HashMap<(bool, i64), i64>, String> {
    let mut prices: HashMap<(bool, i64), i64> = HashMap::new();
    let mut failed: Option<String> = None;
    for (n, chunk) in rated.chunks(120).enumerate() {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(400));
        }
        let items: Vec<Value> = chunk.iter().map(|r| serde_json::json!({ "itemType": if r.0 { "Bundle" } else { "Asset" }, "id": r.1 })).collect();
        let body = serde_json::json!({ "items": items });
        match read_post("https://catalog.roblox.com/v1/catalog/items/details", &body, None) {
            Ok(d) => {
                for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
                    let resale = int(v, "lowestResalePrice");
                    let price = if resale > 0 { resale } else { int(v, "lowestPrice") };
                    if price > 0 {
                        prices.insert((text(v, "itemType") == "Bundle", int(v, "id")), price);
                    }
                }
            }
            Err(e) => {
                let stop = e.contains("429");
                failed.get_or_insert(e);
                if stop {
                    break;
                }
            }
        }
    }
    if prices.is_empty() { Err(failed.unwrap_or_else(|| "Roblox sent no prices".into())) } else { Ok(prices) }
}

/// Rolimons' feed of the last minutes: [when, kind (0 the cheapest price, 1 the RAP), id, 1 an item or 2 a bundle,
/// the new figure]; a cheapest price of 0 is none on sale any more.
fn follow_price_feed(p: &mut Prices) {
    let Ok(d) = get("https://api.rolimons.com/market/v2/dealactivity", None) else { return };
    for a in d.get("activities").and_then(Value::as_array).into_iter().flatten() {
        let f = |i: usize| a.get(i).and_then(Value::as_i64).unwrap_or(-1);
        let key = (f(3) == 2, f(2));
        match (f(1), f(4)) {
            (0, 0) => {
                p.price.remove(&key);
            }
            (0, price) if price > 0 => {
                p.price.insert(key, price);
            }
            (1, rap) if rap > 0 => {
                p.rap.insert(key, rap);
            }
            _ => {}
        }
    }
}

/// The Limiteds resold now at least `least` % below their RAP or their Value, the cheapest against the RAP first. The
/// RAP and Value are Rolimons'; the prices Roblox's own (see Prices), so a price is the one the Marketplace sells at.
/// Projected ones are left out, as Rolimons' Deals page hides them.
pub fn limited_deals(least: i64) -> Result<Vec<LimitedDeal>, String> {
    let rated = rolimons_rated()?;
    let full = PRICES.lock().unwrap_or_else(|e| e.into_inner()).full_at.is_none_or(|t| t.elapsed() >= PRICES_FULL);
    if full {
        let read = read_all_prices(&rated);
        let mut p = PRICES.lock().unwrap_or_else(|e| e.into_inner());
        match read {
            Ok(prices) => {
                p.price.extend(prices);
                p.rap.clear();
                p.full_at = Some(std::time::Instant::now());
            }
            Err(e) if p.price.is_empty() => return Err(e),
            Err(_) => {}
        }
    } else {
        follow_price_feed(&mut PRICES.lock().unwrap_or_else(|e| e.into_inner()));
    }
    let (prices, raps) = {
        let p = PRICES.lock().unwrap_or_else(|e| e.into_inner());
        (p.price.clone(), p.rap.clone())
    };
    let mut list: Vec<LimitedDeal> = rated
        .into_iter()
        .filter(|r| !r.5)
        .filter_map(|(bundle, id, name, rap, value, projected)| {
            let price = *prices.get(&(bundle, id))?;
            let rap = raps.get(&(bundle, id)).copied().unwrap_or(rap);
            Some(LimitedDeal { ware: Ware { id, bundle, name, price: Some(price), ..Default::default() }, rap, value, projected })
        })
        .filter(|d| d.off(false) >= least || d.off(true) >= least)
        .collect();
    list.sort_by_key(|d| std::cmp::Reverse(d.off(false)));
    let of = |bundle: bool| list.iter().filter(|d| d.ware.bundle == bundle).map(|d| d.ware.id).collect::<Vec<i64>>();
    let items = thumbs("assets?size=420x420&assetIds=", &of(false));
    let bundles = thumbs("bundles/thumbnails?size=420x420&bundleIds=", &of(true));
    for d in &mut list {
        d.ware.pic = if d.ware.bundle { bundles.get(&d.ware.id) } else { items.get(&d.ware.id) }.cloned().unwrap_or_default();
    }
    Ok(list)
}

/// The most new things asked about in one read (a call each): the rest wait for the next read.
const FREE_ASKS: usize = 12;

/// The free limiteds still in stock among the Marketplace's lately updated free things (its first two pages; no
/// sign-in needed), the most left first. Roblox's own app has no such list. Each one's game is asked once (economy's
/// details name the universe, develop's universe its start place and name: games.roblox.com tells nothing of a game
/// to a request that isn't signed in).
pub fn free_new() -> Result<Vec<Free>, String> {
    let mut list: Vec<Free> = Vec::new();
    let mut cursor = String::new();
    for _ in 0..2 {
        let mut url = String::from("https://catalog.roblox.com/v1/search/items/details?Category=1&MaxPrice=0&SortType=3&Limit=30&IncludeNotForSale=false");
        if !cursor.is_empty() {
            url += &format!("&Cursor={}", enc(&cursor));
        }
        let d = match get(&url, None) {
            Ok(d) => d,
            Err(e) if list.is_empty() => return Err(e),
            Err(_) => break,
        };
        for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
            let (id, left, total) = (int(v, "id"), int(v, "unitsAvailableForConsumption"), int(v, "totalQuantity"));
            if text(v, "itemType") != "Asset" || text(v, "priceStatus") != "Free" || left <= 0 || total <= 0 || list.iter().any(|f| f.id == id) {
                continue;
            }
            list.push(Free { id, name: text(v, "name").trim().to_string(), left, total, shop: text(v, "saleLocationType").starts_with("Shop"), ..Default::default() });
        }
        cursor = text(&d, "nextPageCursor");
        if cursor.is_empty() {
            break;
        }
    }
    let ids: Vec<i64> = list.iter().map(|f| f.id).collect();
    let pics = thumbs("assets?size=420x420&assetIds=", &ids);
    let (mut wheres, mut games) = free_book().hold().clone();
    let mut asks = 0;
    // The ones with the most left are asked about first: those are what is worth going after.
    list.sort_by_key(|f| std::cmp::Reverse(f.left));
    for f in &mut list {
        f.pic = pics.get(&f.id).cloned().unwrap_or_default();
        let universe = match wheres.get(&f.id) {
            Some(u) => *u,
            None if asks >= FREE_ASKS => continue,
            None => {
                asks += 1;
                // Refused (asked too much): no more this read.
                let Ok(d) = get(&format!("https://economy.roblox.com/v2/assets/{}/details", f.id), None) else {
                    asks = FREE_ASKS;
                    continue;
                };
                let u = d.pointer("/SaleLocation/UniverseIds/0").and_then(Value::as_i64).unwrap_or(0);
                wheres.insert(f.id, u);
                u
            }
        };
        if universe == 0 {
            f.known = true;
            continue;
        }
        f.universe = universe;
        let game = match games.get(&universe) {
            Some(g) => g.clone(),
            None if asks >= FREE_ASKS => continue,
            None => {
                asks += 1;
                let Ok(d) = get(&format!("https://develop.roblox.com/v1/universes/{universe}"), None) else {
                    asks = FREE_ASKS;
                    continue;
                };
                let g = (int(&d, "rootPlaceId"), text(&d, "name").trim().to_string());
                games.insert(universe, g.clone());
                g
            }
        };
        (f.place, f.game) = game;
        f.known = true;
    }
    *free_book().hold() = (wheres, games);
    Ok(list)
}

/// A page (30) of the Marketplace, the one on roblox.com/catalog (no sign-in needed): what a search finds, or its
/// front shelf when nothing is asked; and the mark for the next page (empty: the last).
/// Narrowed and ordered as the Marketplace's filters ask: `filters` is the search's own words for them,
/// "&Category=11&SortType=3" and the like (catalog.roblox.com's v1 search: Category 1 all, 3 clothing, 11 accessories,
/// 12 animations; SalesTypeFilter 2 the Limiteds; SortType 1 most favourited, 2 best selling, 3 newest, 4 the lowest
/// price, which wants MinPrice=1 or the free things come first; no SortType with words: the best match).
pub fn catalog(query: &str, cursor: &str, filters: &str) -> Result<(Vec<Ware>, String), String> {
    let mut url = String::from("https://catalog.roblox.com/v1/search/items/details?Limit=30");
    url += filters;
    if !query.is_empty() {
        url += &format!("&Keyword={}", enc(query));
    }
    if !cursor.is_empty() {
        url += &format!("&Cursor={}", enc(cursor));
    }
    let d = get(&url, None)?;
    let mut list: Vec<Ware> = d
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| int(v, "id") > 0)
        .map(|v| {
            let status = text(v, "priceStatus").replace(' ', "").to_lowercase();
            let price = match status.as_str() {
                "free" => Some(0),
                "offsale" | "noresellers" => None,
                _ => Some(if int(v, "lowestPrice") > 0 { int(v, "lowestPrice") } else { int(v, "price") }),
            };
            Ware {
                id: int(v, "id"),
                bundle: text(v, "itemType") == "Bundle",
                name: text(v, "name"),
                maker: text(v, "creatorName"),
                price,
                pic: String::new(),
                about: text(v, "description").trim().to_string(),
                collectible: text(v, "collectibleItemId"),
            }
        })
        .collect();
    let of = |bundle: bool| list.iter().filter(|w| w.bundle == bundle).map(|w| w.id).collect::<Vec<i64>>();
    // (420 px: a tile is about 150 px wide on a 150 % screen and the thing's page 260; Roblox's 150 px came out soft.)
    let items = thumbs("assets?size=420x420&assetIds=", &of(false));
    let bundles = thumbs("bundles/thumbnails?size=420x420&bundleIds=", &of(true));
    for w in &mut list {
        w.pic = if w.bundle { bundles.get(&w.id) } else { items.get(&w.id) }.cloned().unwrap_or_default();
    }
    Ok((list, text(&d, "nextPageCursor")))
}

/// An account's own settings, as Roblox's Settings page shows them (accountinformation and accountsettings, both in
/// Roblox's published API docs): its email (Roblox masks it) and whether it is verified, whether a phone is verified,
/// its birthday, its country, its About words, and who may send it trades and of what worth. Each part is asked on
/// its own; one Roblox doesn't answer is left unknown (None), and only when none answers is it an error.
#[derive(Clone, Debug, Default)]
pub struct AccountSettings {
    pub email: Option<(String, bool)>,
    pub phone: Option<bool>,
    pub birthday: Option<(i64, i64, i64)>,
    pub country: Option<String>,
    pub about: Option<String>,
    pub trade_privacy: Option<String>,
    pub trade_value: Option<String>,
    pub voice: Option<Voice>,
}

/// Voice chat for the account, as voice.roblox.com/v1/settings answers it (the same read Roblox's own client makes,
/// CoreScripts VoiceChatServiceManager): on, or why not; locked with an end (Unix seconds), or locked for good (no end).
#[derive(Clone, Debug, Default)]
pub struct Voice {
    pub on: bool,
    pub opted: bool,
    pub eligible: bool,
    pub banned: bool,
    pub until: Option<i64>,
}

/// Who may send trades (Roblox's names, in the order its page lists them) and the number each is set by.
pub const TRADE_PRIVACY: [(&str, i64); 5] = [("All", 7), ("Followers", 6), ("Following", 5), ("Friends", 3), ("NoOne", 2)];
/// The least a trade sent to it must be worth.
pub const TRADE_VALUE: [(&str, i64); 4] = [("None", 1), ("Low", 2), ("Medium", 3), ("High", 4)];

pub fn account_settings(cookie: &str) -> Result<AccountSettings, String> {
    let info = "https://accountinformation.roblox.com/v1";
    let set = "https://accountsettings.roblox.com/v1";
    let urls = [
        (format!("{set}/email"), "email"),
        (format!("{info}/phone"), "phone"),
        (format!("{info}/birthdate"), "birthdate"),
        (format!("{set}/account/settings/account-country"), "country"),
        (format!("{info}/description"), "description"),
        (format!("{set}/trade-privacy"), "tradePrivacy"),
        (format!("{set}/trade-value"), "tradeValue"),
        ("https://voice.roblox.com/v1/settings".to_string(), "voice"),
    ];
    let got: Vec<Result<Value, String>> = crate::threads::scope(|sc| {
        let jobs: Vec<_> = urls.iter().map(|(u, k)| sc.spawn(move || ask(u, cookie, k))).collect();
        jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| Err(String::new()))).collect()
    });
    if let Some(Err(why)) = got.iter().find(|g| g.is_err()).filter(|_| got.iter().all(|g| g.is_err() || g.as_ref().is_ok_and(Value::is_null))) {
        return Err(why.clone());
    }
    let part = |i: usize| got[i].as_ref().ok().filter(|v| v.is_object());
    let word = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    Ok(AccountSettings {
        email: part(0).map(|v| (text(v, "emailAddress"), v.get("verified").and_then(Value::as_bool).unwrap_or(false))),
        phone: part(1).map(|v| v.get("isVerified").and_then(Value::as_bool).unwrap_or(false) && !text(v, "phone").is_empty()),
        birthday: part(2).map(|v| (int(v, "birthDay"), int(v, "birthMonth"), int(v, "birthYear"))).filter(|b| b.1 > 0 && b.2 > 0),
        country: part(3).and_then(|v| v.get("value")).and_then(|c| word(c, "localizedName").or_else(|| word(c, "countryName"))).filter(|c| !c.is_empty()),
        about: part(4).map(|v| text(v, "description")),
        trade_privacy: part(5).and_then(|v| word(v, "tradePrivacy")),
        trade_value: part(6).and_then(|v| word(v, "tradeValue")),
        voice: part(7).map(|v| {
            let yes = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
            Voice {
                on: yes("isVoiceEnabled"),
                opted: yes("isUserOptIn"),
                eligible: yes("isUserEligible"),
                banned: yes("isBanned"),
                // ({"Seconds": n, "Nanos": n}; null when the lock has no end.)
                until: v.get("bannedUntil").and_then(|b| b.get("Seconds").or_else(|| b.get("seconds"))).and_then(Value::as_i64),
            }
        }),
    })
}

/// The account's About words, saved (Roblox answers with them as kept: it may have hidden some with #).
pub fn set_about(cookie: &str, words: &str) -> Result<String, String> {
    let d = post("https://accountinformation.roblox.com/v1/description", &serde_json::json!({ "description": words }), Some(cookie))?;
    Ok(text(&d, "description"))
}

/// Who may send trades: one of TRADE_PRIVACY's numbers.
pub fn set_trade_privacy(cookie: &str, n: i64) -> Result<(), String> {
    post_ok("https://accountsettings.roblox.com/v1/trade-privacy", &serde_json::json!({ "tradePrivacy": n }), Some(cookie))
}

/// The least a trade must be worth: one of TRADE_VALUE's numbers.
pub fn set_trade_value(cookie: &str, n: i64) -> Result<(), String> {
    post_ok("https://accountsettings.roblox.com/v1/trade-value", &serde_json::json!({ "tradeValue": n }), Some(cookie))
}

/// A call only a signed-in account gets an answer to. BLOXKEEP_SHOT_INBOX=file.json: a hidden shot answers from that
/// file instead ({ messages, notifications, transactions }: each as Roblox sends it), so the reading is exercised.
fn ask(url: &str, cookie: &str, _key: &str) -> Result<Value, String> {
    #[cfg(feature = "shot")]
    if let Ok(path) = std::env::var("BLOXKEEP_SHOT_INBOX") {
        let d: Value = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        return Ok(d.get(_key).cloned().unwrap_or(Value::Null));
    }
    get(url, Some(cookie))
}

/// Words out of Roblox's marked-up text: tags dropped (a line break kept), the common entities read.
fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut tag = String::new();
    let mut inside = false;
    for ch in s.chars() {
        match ch {
            '<' => {
                inside = true;
                tag.clear();
            }
            '>' if inside => {
                inside = false;
                let t = tag.trim_start_matches('/').to_lowercase();
                if t.starts_with("br") || t == "p" || t == "div" {
                    out.push('\n');
                }
            }
            _ if inside => tag.push(ch),
            _ => out.push(ch),
        }
    }
    crate::val::entities(&out).trim().to_string()
}

/// A chat: who it is with (its name, or the other person's), its last words, and the names of those in it.
#[derive(Clone, Debug, Default)]
pub struct Talk {
    pub id: String,
    pub name: String,
    pub face: String,
    pub last: String,
    pub unread: i64,
    pub group: bool,
    pub people: HashMap<i64, String>,
}

/// A line of a chat.
#[derive(Clone, Debug, Default)]
pub struct Line {
    pub sender: i64,
    pub text: String,
    pub when: String,
}

const CHAT: &str = "https://apis.roblox.com/platform-chat-api/v1";

/// The signed-in account's chats, the latest 30 (Roblox has no documentation for these: the names are the ones the
/// open-source roblox-api crate reads, 0.1.8).
pub fn talks(cookie: &str, me: i64) -> Result<Vec<Talk>, String> {
    let d = ask(&format!("{CHAT}/get-user-conversations?include_user_data=true&pageSize=30"), cookie, "conversations")?;
    let mut list: Vec<(Talk, i64)> = d
        .get("conversations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| !text(v, "id").is_empty())
        .map(|v| {
            let people: HashMap<i64, String> = v
                .get("user_data")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(k, u)| {
                    let n = text(u, "display_name");
                    Some((k.parse().ok()?, if n.is_empty() { text(u, "name") } else { n }))
                })
                .collect();
            let other = v.get("participant_user_ids").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64).find(|id| *id != me).unwrap_or(0);
            let group = text(v, "type") == "group";
            let name = text(v, "name");
            let name = if !group || name.is_empty() { people.get(&other).cloned().unwrap_or(name) } else { name };
            let talk = Talk {
                id: text(v, "id"),
                name,
                face: String::new(),
                last: v.pointer("/preview_message/content").and_then(Value::as_str).map(plain).unwrap_or_default(),
                unread: int(v, "unread_message_count"),
                group,
                people,
            };
            (talk, other)
        })
        .collect();
    let ids: Vec<i64> = list.iter().map(|(_, o)| *o).filter(|o| *o > 0).collect();
    let got = faces(&ids);
    for (t, o) in &mut list {
        t.face = got.get(o).cloned().unwrap_or_default();
    }
    Ok(list.into_iter().map(|(t, _)| t).collect())
}

/// A chat's latest lines, oldest first.
pub fn lines(cookie: &str, id: &str) -> Result<Vec<Line>, String> {
    let d = ask(&format!("{CHAT}/get-conversation-messages?conversation_id={}&pageSize=30", enc(id)), cookie, "chatMessages")?;
    let mut out: Vec<Line> = d
        .get("messages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| v.get("is_deleted").and_then(Value::as_bool) != Some(true))
        .map(|v| Line { sender: int(v, "sender_user_id"), text: plain(&text(v, "content")), when: text(v, "created_at") })
        .filter(|l| !l.text.is_empty())
        .collect();
    out.sort_by(|a, b| a.when.cmp(&b.when));
    Ok(out)
}

/// A group chat of the signed-in account and `people`, named `name`: its id.
pub fn make_group(cookie: &str, name: &str, people: &[i64]) -> Result<String, String> {
    let url = format!("{CHAT}/create-conversations");
    let d = post(&url, &serde_json::json!({ "conversations": [{ "type": "group", "name": name, "participant_user_ids": people }], "include_user_data": true }), Some(cookie))?;
    chat_refused(&url, &d)?;
    let id = d.pointer("/conversations/0/id").map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).unwrap_or_default();
    if id.is_empty() {
        let why = format!("no chat in Roblox's answer: {}", d.to_string().chars().take(300).collect::<String>());
        crate::net::note_failed("Roblox tab (group chat)", &url, &why);
        return Err(why);
    }
    Ok(id)
}

/// People added to a group chat.
pub fn add_to_group(cookie: &str, id: &str, people: &[i64]) -> Result<(), String> {
    let url = format!("{CHAT}/add-users");
    chat_refused(&url, &post(&url, &serde_json::json!({ "conversation_id": id, "user_ids": people }), Some(cookie))?)
}

/// People taken out of a group chat.
pub fn remove_from_group(cookie: &str, id: &str, people: &[i64]) -> Result<(), String> {
    let url = format!("{CHAT}/remove-users");
    chat_refused(&url, &post(&url, &serde_json::json!({ "conversation_id": id, "user_ids": people }), Some(cookie))?)
}

/// A group chat's new name.
pub fn rename_group(cookie: &str, id: &str, name: &str) -> Result<(), String> {
    let url = format!("{CHAT}/update-conversations");
    chat_refused(&url, &post(&url, &serde_json::json!({ "conversations": [{ "id": id, "name": name }] }), Some(cookie))?)
}

/// An answer that came back fine but says no in its `status` (the chat calls answer with one): the refusal, in
/// error.log too.
fn chat_refused(url: &str, d: &Value) -> Result<(), String> {
    let status = text(d, "status");
    let low = status.to_ascii_lowercase();
    if ["fail", "error", "denied", "invalid", "forbidden", "not"].iter().any(|w| low.contains(w)) {
        crate::net::note_failed("Roblox tab (group chat)", url, &status);
        return Err(status);
    }
    Ok(())
}

/// The signed-in account says something in a chat.
pub fn say(cookie: &str, id: &str, words: &str) -> Result<(), String> {
    post_ok(&format!("{CHAT}/send-messages"), &serde_json::json!({ "conversation_id": id, "messages": [{ "content": words }] }), Some(cookie))
}

/// The signed-in account has seen a chat.
pub fn seen(cookie: &str, id: &str) -> Result<(), String> {
    post_ok(&format!("{CHAT}/mark-conversations"), &serde_json::json!({ "conversation_ids": [id] }), Some(cookie))
}

// ───────────────────────── party ─────────────────────────
// Roblox's Party ("squads" inside Roblox) is not documented. These calls are the ones the Roblox app itself makes,
// read from the app's scripts shipped with the player (ExtraContent/models/UniversalApp.rbxm, version-70bb79661b974de9):
// the service "group-up/v1/" with "join-or-create-for-channel" (fields leaveExisting, squadLocation, partyAttemptId,
// scheduledGroupUpId), "active-status", "invite" (invitedUserIds), "join", "leave", "reinvite"; a party belongs to a
// chat (its "parent channel"), and its model has squadId, members, invitees, initiatorId, parentChannelId. The shape
// of each answer is written to the log the first time it comes (its keys only, never its values).

const PARTY: &str = "https://apis.roblox.com/group-up/v1";

/// A party: its id, the chat it belongs to, who is in it, who was asked to it, and who started it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Party {
    pub id: String,
    pub channel: String,
    pub members: Vec<i64>,
    pub invited: Vec<i64>,
    pub leader: i64,
}

/// The keys of an answer, nested ("squad.members[].userId"), never its values: how its shape is noted in the log.
fn shape(v: &Value, at: &str, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let here = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
                out.push(here.clone());
                shape(x, &here, out);
            }
        }
        Value::Array(a) => {
            if let Some(first) = a.first() {
                shape(first, &format!("{at}[]"), out);
            }
        }
        _ => {}
    }
}

fn note_shape(what: &str, v: &Value) {
    let mut keys = Vec::new();
    shape(v, "", &mut keys);
    keys.truncate(60);
    crate::net::note_worked(&format!("Party: {what} answered with {}", keys.join(", ")));
}

/// The users of a list, given as numbers or as objects holding one (userId, user_id, id).
fn user_ids(v: Option<&Value>) -> Vec<i64> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|x| {
            x.as_i64()
                .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
                .or_else(|| ["userId", "user_id", "id"].iter().find_map(|k| x.get(*k).and_then(|u| u.as_i64().or_else(|| u.as_str().and_then(|s| s.parse().ok())))))
        })
        .collect()
}

/// A party out of an answer: the object itself or the one under "squad".
fn party_in(v: &Value) -> Option<Party> {
    let s = ["squad", "activeSquad", "currentSquad"].iter().find_map(|k| v.get(*k).filter(|x| x.is_object())).unwrap_or(v);
    let id = ["squadId", "id"].iter().find_map(|k| s.get(*k).map(|x| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string()))).filter(|x| !x.is_empty() && x != "null")?;
    Some(Party {
        id,
        channel: s.get("parentChannelId").map(|x| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string())).unwrap_or_default(),
        members: user_ids(s.get("members")),
        invited: user_ids(s.get("invitees")),
        leader: s.get("initiatorId").and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|t| t.parse().ok()))).unwrap_or(0),
    })
}

/// The party the signed-in account is in now, if any.
pub fn party_now(cookie: &str) -> Result<Option<Party>, String> {
    let d = get(&format!("{PARTY}/active-status"), Some(cookie))?;
    note_shape("active-status", &d);
    Ok(party_in(&d))
}

/// Starts the party of a chat, or joins it when one is going (leaving any other party the account is in).
pub fn party_start(cookie: &str, chat: &str) -> Result<Option<Party>, String> {
    let d: Value = serde_json::from_str(&send_text("POST", &format!("{PARTY}/join-or-create-for-channel"), &serde_json::json!({ "channelId": chat, "leaveExisting": true }), Some(cookie))?).unwrap_or(Value::Null);
    note_shape("join-or-create-for-channel", &d);
    Ok(party_in(&d))
}

/// Asks people to the party.
pub fn party_invite(cookie: &str, party: &str, people: &[i64]) -> Result<(), String> {
    let d: Value = serde_json::from_str(&send_text("POST", &format!("{PARTY}/invite"), &serde_json::json!({ "squadId": party, "invitedUserIds": people }), Some(cookie))?).unwrap_or(Value::Null);
    note_shape("invite", &d);
    Ok(())
}

/// The scheduled parties the account signed up for: only read, its shape noted (the fields Roblox wants to make one
/// are not known yet; they are the ones its list holds).
pub fn party_planned(cookie: &str) -> Result<(), String> {
    let d: Value = serde_json::from_str(&send_text("POST", &format!("{PARTY}/get-subscribed-scheduled-group-ups"), &serde_json::json!({}), Some(cookie))?).unwrap_or(Value::Null);
    note_shape("get-subscribed-scheduled-group-ups", &d);
    Ok(())
}

/// Leaves the party.
pub fn party_leave(cookie: &str, party: &str) -> Result<(), String> {
    post_ok(&format!("{PARTY}/leave"), &serde_json::json!({ "squadId": party }), Some(cookie))
}

/// A message in the account's inbox.
#[derive(Clone, Debug, Default)]
pub struct Letter {
    pub id: i64,
    pub from: String,
    /// The sender's face.
    pub face: String,
    pub subject: String,
    pub body: String,
    pub when: String,
    pub read: bool,
}

/// The newest 30 messages of the signed-in account's inbox, and every one Roblox counts unread besides: older pages of
/// the inbox, then its archive, are read on until as many unread are found as Roblox counts (its count, the Inbox
/// button's, takes in ones past the first 30 and archived ones: 7 were counted with 1 to see in the first 30).
pub fn letters(cookie: &str) -> Result<Vec<Letter>, String> {
    let page = |tab: &str, n: i64| ask(&format!("https://privatemessages.roblox.com/v1/messages?pageNumber={n}&pageSize=30&messageTab={tab}"), cookie, "messages");
    let rows = |d: &Value| d.get("collection").and_then(Value::as_array).cloned().unwrap_or_default();
    let is_unread = |v: &Value| v.get("isRead").and_then(Value::as_bool) == Some(false);
    let first = page("Inbox", 0)?;
    let mut all = rows(&first);
    let counted = get("https://privatemessages.roblox.com/v1/messages/unread/count", Some(cookie)).ok().and_then(|d| d.get("count").and_then(Value::as_i64)).unwrap_or(0);
    let found = |all: &[Value]| all.iter().filter(|v| is_unread(v)).count() as i64;
    // (Ten pages each at most: 300 messages.)
    'tabs: for (tab, start) in [("Inbox", 1), ("Archive", 0)] {
        let mut n = start;
        while found(&all) < counted && n < 10 {
            let Ok(d) = page(tab, n) else { break };
            let got = rows(&d);
            if got.is_empty() {
                continue 'tabs;
            }
            // Past the inbox's first page only its unread ones are kept: what the count is about.
            all.extend(got.into_iter().filter(|v| is_unread(v)));
            n += 1;
            if n >= int(&d, "totalPages") {
                continue 'tabs;
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    all.retain(|v| seen.insert(int(v, "id")));
    let mut list: Vec<(i64, Letter)> = all
        .iter()
        .map(|v| {
            let who = v.get("sender").cloned().unwrap_or(Value::Null);
            let name = text(&who, "displayName");
            (
                int(&who, "id"),
                Letter {
                    id: int(v, "id"),
                    from: if name.is_empty() { text(&who, "name") } else { name },
                    face: String::new(),
                    subject: plain(&text(v, "subject")),
                    body: plain(&text(v, "body")),
                    when: text(v, "created"),
                    read: v.get("isRead").and_then(Value::as_bool).unwrap_or(true),
                },
            )
        })
        .collect();
    // Who each is from, as a face (a face is public: no sign-in goes with the ask).
    let mut ids: Vec<i64> = list.iter().map(|x| x.0).filter(|id| *id > 0).collect();
    ids.sort_unstable();
    ids.dedup();
    let got = faces(&ids);
    for (id, m) in &mut list {
        m.face = got.get(id).cloned().unwrap_or_default();
    }
    Ok(list.into_iter().map(|x| x.1).collect())
}

/// The signed-in account has read that message.
/// The notifications seen: Roblox's count of unread ones (the bell's) back to 0, as its own site does when its
/// notification list is opened (POST, as the roblox-api crate's client calls it).
pub fn notices_seen(cookie: &str) -> Result<(), String> {
    post_ok("https://notifications.roblox.com/v2/stream-notifications/clear-unread", &serde_json::json!({}), Some(cookie))
}

pub fn mark_read(cookie: &str, id: i64) -> Result<(), String> {
    post_ok("https://privatemessages.roblox.com/v1/messages/mark-read", &serde_json::json!({ "messageIds": [id] }), Some(cookie))
}

/// A notification: Roblox's own words when it sends them, else its kind ("FriendRequestReceived"…) and the name it is
/// about, for the page to word; Roblox's title over them, a message's first words, its picture (a person's face, a
/// game's, a community's or an item's: `round` for a face), and whether it hasn't been acted on yet (isInteracted).
#[derive(Clone, Debug, Default)]
pub struct Notice {
    pub text: String,
    pub kind: String,
    pub name: String,
    pub when: String,
    pub title: String,
    pub body: String,
    pub pic: String,
    pub round: bool,
    pub fresh: bool,
    /// A Sendr notification's id, its content (states by name) and the state shown, who sent it (clientEventsPayload's
    /// sender_userid), and what the state offers: its buttons and what a press on its words does.
    pub id: String,
    pub content: Value,
    pub state: String,
    pub sender: i64,
    pub buttons: Vec<NoticeButton>,
    pub tap: Vec<NoticeAction>,
}

/// A button of a notification (visualItems' button): its words, Roblox's style for it ("Primary", "Secondary",
/// "Alert", "Growth") and what it does, in order.
#[derive(Clone, Debug, Default)]
pub struct NoticeButton {
    pub label: String,
    pub style: String,
    pub actions: Vec<NoticeAction>,
}

/// One step of what a notification's button does, as roblox.com runs them: "dismiss", "deeplink" (a roblox://
/// address), "notificationAPI" (asked of Roblox, which answers the notification's new content), "clientTrigger"
/// (roblox.com's own boxes: TrustedFriendsAcceptModal), with the state to show once it went through and the one to
/// show when it didn't.
#[derive(Clone, Debug, Default)]
pub struct NoticeAction {
    pub kind: String,
    pub path: String,
    pub next: String,
    pub fallback: String,
}

/// What a step came to, for the page to apply in order (roblox.com's handleActions): the notification gone, an
/// address to open, a new content, a state to show, or nothing more to do.
#[derive(Clone, Debug)]
pub enum NoticeStep {
    Dismiss,
    Open(String),
    /// Join a game: its place (Roblox's "roblox://placeId=…" deep link, a game update's Join).
    Join(i64),
    Content(Value),
    State(String),
    /// Roblox refused, or couldn't be reached, and the notification has no words of its own for that.
    Failed(String),
}

fn notice_actions(v: Option<&Value>) -> Vec<NoticeAction> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|a| NoticeAction { kind: text(a, "actionType"), path: text(a, "path"), next: text(a, "nextState"), fallback: text(a, "fallbackState") })
        .collect()
}

/// Fills a Sendr notification's words, buttons and tap from its content's state shown (states[state].visualItems).
pub fn notice_state(n: &mut Notice) {
    let items = n.content.pointer(&format!("/states/{}/visualItems", n.state)).cloned();
    let Some(items) = items else { return };
    n.text = items.pointer("/textBody/0/label/text").and_then(Value::as_str).map(plain).unwrap_or_default();
    n.title = items.pointer("/textBody/0/title/text").and_then(Value::as_str).map(plain).unwrap_or_default();
    n.tap = notice_actions(items.pointer("/textBody/0/actions"));
    n.buttons = items
        .get("button")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let label = b.pointer("/label/text").and_then(Value::as_str).map(plain).unwrap_or_default();
            (!label.is_empty()).then(|| NoticeButton { label, style: text(b, "buttonStyle"), actions: notice_actions(b.get("actions")) })
        })
        .collect();
}

/// The place a "roblox://placeId=…" deep link joins (a game update's Join), when it is one.
pub fn deeplink_place(link: &str) -> Option<i64> {
    let rest = link.split_once("://").map(|x| x.1).unwrap_or(link);
    let at = rest.find("placeId=")? + "placeId=".len();
    rest[at..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok().filter(|p: &i64| *p > 0)
}

/// What a notification's button does, sorted as the Inbox shows it: one that ends by taking the notification away
/// (Roblox's "…IgnoreAction > dismiss", "RevokeAction > dismiss") is its ×; one that joins a game is Join.
pub fn notice_dismisses(b: &NoticeButton) -> bool {
    b.actions.last().is_some_and(|a| a.kind == "dismiss")
}

pub fn notice_joins(b: &NoticeButton) -> bool {
    b.actions.iter().any(|a| a.kind == "deeplink" && deeplink_place(&a.path).is_some())
}

/// A roblox:// address as roblox.com's DeepLinkService opens it (CoreUtilities' route table): the roblox.com page it
/// stands for. A game's details are its root place's page (asked of Roblox by its universe).
pub fn deeplink_url(link: &str) -> Option<String> {
    let rest = link.split_once("://").map(|x| x.1).unwrap_or(link);
    let (route, query) = rest.split_once('?').unwrap_or((rest, ""));
    let path: Vec<&str> = route.split('/').filter(|p| !p.is_empty()).collect();
    let params: HashMap<String, String> = query.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    if path.first() != Some(&"navigation") {
        return None;
    }
    let page = *path.get(1)?;
    let at = |p: &str| Some(format!("https://www.roblox.com{p}"));
    let num = |k: &str| params.get(k).and_then(|v| v.parse::<i64>().ok()).filter(|n| *n > 0);
    match page {
        "home" => at("/home"),
        "games" => at("/games"),
        "catalog" => at("/catalog"),
        "friends" => at("/users/friends"),
        "gift_cards" => at("/giftcards"),
        "notification_settings" => at("/my/account#!/notifications"),
        "account_info" => at("/my/account#!/info"),
        "privacy_settings" => at("/my/account#!/privacy"),
        "parental_controls" => at("/my/account#!/parental-controls"),
        "spending_settings" => at("/my/account#!/billing"),
        "robux_settings" => at("/my/account#!/robux"),
        "app_permissions_settings" => at("/my/account#!/app-permissions"),
        "screentime_subsettings" => at("/my/account#!/privacy/Screentime"),
        "blocked_users_subsettings" => at("/my/account#!/privacy/BlockedUsers"),
        "communication_settings" => at("/my/account#!/privacy/Communication"),
        "messages" => at("/my/messages/#!/inbox"),
        "buy_robux" => at("/upgrades/robux"),
        "plus_webview" => at("/plus"),
        "item_details" => {
            let kind = match params.get("itemType").map(String::as_str) {
                Some("Asset") => "/catalog",
                Some("Bundle") => "/bundles",
                Some("Look") => "/looks",
                _ => return None,
            };
            at(&format!("{kind}/{}", num("itemId")?))
        }
        "profile" | "profile_card" => match (num("userId"), num("groupId")) {
            (Some(u), _) => at(&format!("/users/{u}/profile")),
            (None, Some(g)) => at(&format!("/communities/{g}")),
            _ => None,
        },
        "group" => at(&format!("/communities/{}", num("groupId")?)),
        "game_details" => {
            let universe = num("gameId")?;
            let d = get(&format!("https://games.roblox.com/v1/games?universeIds={universe}"), None).ok()?;
            let place = d.pointer("/data/0/rootPlaceId").and_then(Value::as_i64).filter(|p| *p > 0)?;
            at(&format!("/games/{place}"))
        }
        _ => None,
    }
}

/// Runs a notification's steps as roblox.com does, one after another, until one doesn't go through: what each came
/// to, in order, for the page to apply.
pub fn notice_act(cookie: &str, id: &str, sender: i64, actions: &[NoticeAction]) -> Vec<NoticeStep> {
    let mut out = Vec::new();
    for a in actions {
        let went = match a.kind.as_str() {
            "dismiss" => {
                out.push(NoticeStep::Dismiss);
                true
            }
            "deeplink" => {
                if let Some(place) = deeplink_place(&a.path) {
                    out.push(NoticeStep::Join(place));
                } else if let Some(u) = deeplink_url(&a.path) {
                    out.push(NoticeStep::Open(u));
                } else {
                    crate::net::note_worked(&format!("Roblox tab: a notification's link isn't one Bloxkeep opens ({}).", a.path.split('?').next().unwrap_or_default()));
                }
                true
            }
            // (The action's path goes in as Roblox gives it, as roblox.com's notificationActionUrl puts it; only an
            // address's own characters are let through.)
            "notificationAPI" if !a.path.is_empty() && a.path.chars().all(|c| c.is_ascii_alphanumeric() || "/-_.".contains(c)) => {
                let url = format!("https://notifications.roblox.com/v2/stream-notifications/action/{}/{}", enc(id), a.path.trim_start_matches('/'));
                match read_post(&url, &serde_json::json!({}), Some(cookie)) {
                    Ok(d) => {
                        if let Some(c) = d.get("content").filter(|c| c.is_object()) {
                            out.push(NoticeStep::Content(c.clone()));
                        }
                        true
                    }
                    Err(why) => {
                        out.push(if a.fallback.is_empty() { NoticeStep::Failed(why) } else { NoticeStep::State(a.fallback.clone()) });
                        false
                    }
                }
            }
            "clientTrigger" if a.path == "TrustedFriendsAcceptModal" && sender > 0 => match trusted_act(cookie, sender, "accept-trusted-friend-request") {
                Ok(()) => true,
                Err(why) => {
                    out.push(NoticeStep::Failed(why));
                    false
                }
            },
            "clientTrigger" => false,
            _ => true,
        };
        if !went {
            break;
        }
        if !a.next.is_empty() {
            out.push(NoticeStep::State(a.next.clone()));
        }
    }
    out
}

/// The signed-in account's latest notifications: two pages of 20, as roblox.com asks for them (its notification stream's
/// PAGE_SIZE is 20; maxRows=30 was answered 400 and the tab showed nothing). A short page isn't the end (Roblox filters
/// within the window), an empty one is; a second page that fails keeps the first.
pub fn notices(cookie: &str) -> Result<Vec<Notice>, String> {
    const PAGE: usize = 20;
    let mut all: Vec<Value> = Vec::new();
    for page in 0..2 {
        let url = format!("https://notifications.roblox.com/v2/stream-notifications/get-recent?maxRows={PAGE}&startIndex={}", page * PAGE);
        let d = match ask(&url, cookie, "notifications") {
            Ok(d) => d,
            Err(e) if page == 0 => return Err(e),
            Err(_) => break,
        };
        let rows: Vec<Value> = d.as_array().cloned().unwrap_or_default();
        if rows.is_empty() || cfg!(feature = "shot") {
            all.extend(rows);
            break;
        }
        all.extend(rows);
    }
    crate::net::note_worked(&format!("Roblox tab: notifications read ({} at {PAGE} a page).", all.len()));
    // Each one as roblox.com's notification list reads it (its Navigation bundle): a Sendr one is its content's
    // states[currentState].visualItems (textBody's title and label, thumbnail's idType and id); the older kinds carry
    // their details in metadataCollection (AccepterGroupId/Name, AuthorUserId/DisplayName/BodyPreview, UniverseId/GameName).
    let id_of = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok()))).unwrap_or(0);
    let mut wanted: Vec<(String, i64, String)> = Vec::new();
    let mut list: Vec<Notice> = all
        .iter()
        .map(|v| {
            let kind = text(v, "notificationSourceType");
            let meta: Vec<&Value> = v.get("metadataCollection").and_then(Value::as_array).into_iter().flatten().collect();
            let first = meta.first().copied().cloned().unwrap_or_default();
            let mut n = Notice { kind: kind.clone(), when: text(v, "eventDate"), fresh: v.get("isInteracted").and_then(Value::as_bool) == Some(false), id: text(v, "id"), ..Default::default() };
            let mut pic: Option<(String, i64, String)> = None;
            let c = v.get("content").filter(|c| c.is_object());
            if let Some(c) = c {
                let state = Some(text(c, "currentState")).filter(|s| !s.is_empty()).unwrap_or_else(|| "default".into());
                let items = c.pointer(&format!("/states/{state}/visualItems"));
                n.content = c.clone();
                n.state = state.clone();
                n.sender = c.pointer("/clientEventsPayload/sender_userid").map(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse().ok())).unwrap_or(0)).unwrap_or(0);
                notice_state(&mut n);
                // What each button and the row's tap do, by kind and route only (no ids), once per kind seen: the
                // Inbox sorts buttons by what they do, and this is what Roblox really sends.
                let say = |a: &[NoticeAction]| a.iter().map(|x| format!("{}:{}", x.kind, x.path.split(['?', '/']).filter(|p| !p.is_empty() && !p.chars().all(|c| c.is_ascii_digit() || c == '-')).take(3).collect::<Vec<_>>().join("/"))).collect::<Vec<_>>().join(" > ");
                for b in &n.buttons {
                    crate::net::note_worked(&format!("Roblox tab: a {kind} notification's button ({}): {}", b.style, say(&b.actions)));
                }
                if !n.tap.is_empty() {
                    crate::net::note_worked(&format!("Roblox tab: a {kind} notification's tap: {}", say(&n.tap)));
                }
                if let Some(t) = items.and_then(|i| i.pointer("/thumbnail/0")) {
                    let how = text(t, "idType");
                    let raw = t.get("id").map(|x| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string())).unwrap_or_default();
                    pic = Some((how, id_of(t, "id"), raw));
                }
            }
            match kind.as_str() {
                "GroupJoinRequestAccepted" => {
                    n.name = text(&first, "AccepterGroupName");
                    pic = Some(("groupThumbnail".into(), id_of(&first, "AccepterGroupId"), String::new()));
                }
                "PrivateMessageReceived" => {
                    n.name = Some(text(&first, "AuthorDisplayName")).filter(|s| !s.is_empty()).unwrap_or_else(|| text(&first, "AuthorUserName"));
                    n.body = plain(&text(&first, "BodyPreview"));
                    pic = Some(("userThumbnail".into(), id_of(&first, "AuthorUserId"), String::new()));
                }
                "GameUpdate" => {
                    n.name = text(&first, "GameName");
                    pic = Some(("gameThumbnail".into(), id_of(&first, "UniverseId"), String::new()));
                }
                _ => {}
            }
            // The name it is about, otherwise: the first "…UserName" its details carry (and that person's face).
            if n.name.is_empty() {
                let found = meta.iter().filter_map(|m| m.as_object()).flat_map(|o| o.iter()).find(|(k, v)| k.ends_with("UserName") && v.is_string()).map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()));
                if let Some((k, name)) = found {
                    n.name = name;
                    let id_key = k.trim_end_matches("UserName").to_string() + "UserId";
                    let who = meta.iter().map(|m| id_of(m, &id_key)).find(|i| *i > 0).unwrap_or(0);
                    if pic.is_none() && who > 0 {
                        pic = Some(("userThumbnail".into(), who, String::new()));
                    }
                }
            }
            if let Some((how, id, raw)) = pic {
                n.round = how == "userThumbnail" || how == "avatarImageUrlThumbnail";
                wanted.push((how, id, raw));
            } else {
                wanted.push((String::new(), 0, String::new()));
            }
            n
        })
        .collect();
    // Their pictures, each kind asked once (pictures are public: no sign-in goes with them).
    let ids = |k: &str| -> Vec<i64> {
        let mut l: Vec<i64> = wanted.iter().filter(|(h, i, _)| h == k && *i > 0).map(|x| x.1).collect();
        l.sort_unstable();
        l.dedup();
        l
    };
    let users = faces(&ids("userThumbnail"));
    let games = icons(&ids("gameThumbnail"));
    let groups = thumbs("groups/icons?size=150x150&groupIds=", &ids("groupThumbnail"));
    let assets = asset_pictures(&ids("assetThumbnail"), "150x150").unwrap_or_default();
    let bundles = thumbs("bundles/thumbnails?size=150x150&bundleIds=", &ids("bundleThumbnail"));
    let passes = thumbs("game-passes?size=150x150&gamePassIds=", &ids("gamePassThumbnail"));
    for (n, (how, id, raw)) in list.iter_mut().zip(wanted.iter()) {
        n.pic = match how.as_str() {
            "userThumbnail" => users.get(id).cloned(),
            "gameThumbnail" => games.get(id).cloned(),
            "groupThumbnail" => groups.get(id).cloned(),
            "assetThumbnail" => assets.get(id).cloned(),
            "bundleThumbnail" => bundles.get(id).cloned(),
            "gamePassThumbnail" => passes.get(id).cloned(),
            "avatarImageUrlThumbnail" => Some(raw.clone()).filter(|u| u.starts_with("https://")),
            _ => None,
        }
        .unwrap_or_default();
    }
    Ok(list)
}

/// A line of the Robux account: what it was for, with whom, how much (in is above zero) and when.
#[derive(Clone, Debug, Default)]
pub struct Deal {
    pub what: String,
    pub who: String,
    pub amount: i64,
    pub when: String,
    pub pending: bool,
    /// Roblox's transaction type ("Purchase", "Sale", "CurrencyPurchase", "PremiumStipend") and what was bought
    /// (details.type: "Asset", "PrivateServer", "DeveloperProduct", "GamePass"…; empty when Roblox names none).
    pub kind: String,
    pub sort: String,
}

/// A trade in one of the account's lists: who it is with, when it was made and when it lapses, and Roblox's word for
/// where it stands ("Open", "Completed", "Declined"…).
#[derive(Clone, Debug, Default)]
pub struct Trade {
    pub id: i64,
    pub who_id: i64,
    pub who: String,
    pub face: String,
    pub when: String,
    pub until: String,
    pub status: String,
}

/// One thing in a trade: its serial number when it has one (0: none), and what it has sold for lately (RAP).
#[derive(Clone, Debug, Default)]
pub struct TradeItem {
    /// The copy as a trade names it (a counter puts the same ones back in).
    pub instance: String,
    pub name: String,
    pub serial: i64,
    pub rap: i64,
    pub pic: String,
}

/// What one side puts in.
#[derive(Clone, Debug, Default)]
pub struct TradeSide {
    pub robux: i64,
    pub items: Vec<TradeItem>,
}

/// A trade's two sides: the account's own, and the other's.
#[derive(Clone, Debug, Default)]
pub struct TradeDetail {
    pub mine: TradeSide,
    pub theirs: TradeSide,
}

/// The lists Roblox keeps trades in, as its address names them.
pub const TRADES: [&str; 4] = ["inbound", "outbound", "completed", "inactive"];

/// The signed-in account's trades of one list, newest first (trades.roblox.com v1, as Roblox documents it).
pub fn trades(cookie: &str, list: &str) -> Result<Vec<Trade>, String> {
    let d = ask(&format!("https://trades.roblox.com/v1/trades/{list}?limit=25&sortOrder=Desc"), cookie, &format!("trades{list}"))?;
    let mut out: Vec<Trade> = d
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|v| int(v, "id") > 0)
        .map(|v| {
            let u = v.get("user").cloned().unwrap_or(Value::Null);
            let name = [text(&u, "displayName"), text(&u, "name")].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
            Trade { id: int(v, "id"), who_id: int(&u, "id"), who: name, face: String::new(), when: text(v, "created"), until: text(v, "expiration"), status: text(v, "status") }
        })
        .collect();
    let users: Vec<i64> = out.iter().map(|t| t.who_id).filter(|u| *u > 0).collect();
    let got = faces(&users);
    for t in &mut out {
        t.face = got.get(&t.who_id).cloned().unwrap_or_default();
    }
    Ok(out)
}

/// A trade's two sides (v2, which names the things as they are traded now; v1's shape is read when that is what
/// comes). `with`: the other party, which tells the sides apart.
pub fn trade(cookie: &str, id: i64, with: i64) -> Result<TradeDetail, String> {
    let d = ask(&format!("https://trades.roblox.com/v2/trades/{id}"), cookie, "tradeDetail")?;
    // (side, the asset its picture is asked by)
    let mut sides: Vec<(i64, TradeSide, Vec<i64>)> = Vec::new();
    for key in ["participantAOffer", "participantBOffer"] {
        let Some(o) = d.get(key).filter(|o| o.is_object()) else { continue };
        let mut assets = Vec::new();
        let items = o
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|i| {
                let asset = if i.pointer("/itemTarget/itemType").and_then(Value::as_str) == Some("Asset") { i.pointer("/itemTarget/targetId").and_then(Value::as_str).and_then(|t| t.parse().ok()).unwrap_or(0) } else { 0 };
                assets.push(asset);
                TradeItem { instance: text(i, "collectibleItemInstanceId"), name: text(i, "itemName"), serial: int(i, "serialNumber"), rap: int(i, "recentAveragePrice"), pic: String::new() }
            })
            .collect();
        sides.push((o.pointer("/user/id").and_then(Value::as_i64).unwrap_or(0), TradeSide { robux: int(o, "robux"), items }, assets));
    }
    if sides.is_empty() {
        for o in d.get("offers").and_then(Value::as_array).into_iter().flatten() {
            let mut assets = Vec::new();
            let items = o
                .get("userAssets")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|i| {
                    assets.push(int(i, "assetId"));
                    TradeItem { instance: String::new(), name: text(i, "name"), serial: int(i, "serialNumber"), rap: int(i, "recentAveragePrice"), pic: String::new() }
                })
                .collect();
            sides.push((o.pointer("/user/id").and_then(Value::as_i64).unwrap_or(0), TradeSide { robux: int(o, "robux"), items }, assets));
        }
    }
    if sides.len() != 2 {
        return Err("Roblox".into());
    }
    let all: Vec<i64> = sides.iter().flat_map(|s| s.2.iter().copied()).filter(|a| *a > 0).collect();
    let pics = thumbs("assets?size=150x150&assetIds=", &all);
    for s in &mut sides {
        for (item, asset) in s.1.items.iter_mut().zip(&s.2) {
            item.pic = pics.get(asset).cloned().unwrap_or_default();
        }
    }
    let theirs = if sides[0].0 == with { 0 } else { 1 };
    let mut sides = sides.into_iter().map(|s| s.1);
    let (a, b) = (sides.next().unwrap_or_default(), sides.next().unwrap_or_default());
    Ok(if theirs == 0 { TradeDetail { mine: b, theirs: a } } else { TradeDetail { mine: a, theirs: b } })
}

/// The signed-in account accepts a trade, or declines it (its own, sent to someone: takes it back).
pub fn trade_act(cookie: &str, id: i64, accept: bool) -> Result<(), String> {
    post_ok(&format!("https://trades.roblox.com/v1/trades/{id}/{}", if accept { "accept" } else { "decline" }), &serde_json::json!({}), Some(cookie))
}

/// The signed-in account's Robux over a time (Day, Week, Month, Year), as roblox.com's Transactions › Summary reads it
/// (economy v2 transaction-totals, transactionType=summary): each total Roblox gives, by its own name (salesTotal,
/// pendingRobuxTotal…). Its names are noted in error.log the first time.
pub fn robux_totals(cookie: &str, user: i64, frame: &str) -> Result<Vec<(String, i64)>, String> {
    let d = ask(&format!("https://economy.roblox.com/v2/users/{user}/transaction-totals?timeFrame={frame}&transactionType=summary"), cookie, "totals")?;
    let list: Vec<(String, i64)> = d.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_i64()?))).collect();
    crate::net::note_worked(&format!("Robux summary: Roblox gave {}.", list.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>().join(", ")));
    Ok(list)
}

/// The signed-in account's latest Robux lines: purchases, sales, Robux bought and Premium's, newest first. A kind
/// Roblox doesn't answer for is left out; none answered is the error.
pub fn deals(cookie: &str, user: i64) -> Result<Vec<Deal>, String> {
    let mut out: Vec<Deal> = Vec::new();
    let mut failed = None;
    let mut any = false;
    for kind in ["Purchase", "Sale", "CurrencyPurchase", "PremiumStipend"] {
        match ask(&format!("https://economy.roblox.com/v2/users/{user}/transactions?transactionType={kind}&limit=25"), cookie, &format!("transactions{kind}")) {
            Ok(d) => {
                any = true;
                out.extend(d.get("data").and_then(Value::as_array).into_iter().flatten().map(|v| {
                    let what = v.get("details").map(|x| text(x, "name")).unwrap_or_default();
                    Deal {
                        what: if what.is_empty() { kind.to_string() } else { what },
                        who: v.get("agent").map(|x| text(x, "name")).unwrap_or_default(),
                        amount: v.pointer("/currency/amount").and_then(Value::as_i64).unwrap_or(0),
                        when: text(v, "created"),
                        pending: v.get("isPending").and_then(Value::as_bool).unwrap_or(false),
                        kind: kind.to_string(),
                        sort: v.get("details").map(|x| text(x, "type")).unwrap_or_default(),
                    }
                }));
            }
            Err(e) => failed = Some(e),
        }
    }
    if !any {
        return Err(failed.unwrap_or_default());
    }
    out.sort_by(|a, b| b.when.cmp(&a.when));
    Ok(out)
}

/// Runs a call on the shared pool (crate::threads); its answer comes through the channel. A failed answer is written to error.log
/// with the page that asked (every failure a person can meet is in error.log), ids as "#".
pub fn run<T: Answer + Send + 'static, F: FnOnce() -> T + Send + 'static>(f: F) -> oneshot::Receiver<T> {
    let (tx, rx) = oneshot::channel();
    crate::threads::run(move || {
        let answer = f();
        if let Some(why) = answer.failed() {
            crate::net::note_failed(&asker::<F>(), "", if why.is_empty() { "no reason given" } else { why });
        }
        let _ = tx.send(answer);
    });
    rx
}

/// "pages::avatar::wear" from the closure's type name: which page and step asked.
fn asker<F>() -> String {
    let name = std::any::type_name::<F>();
    let name = name.split_once("::").map(|x| x.1).unwrap_or(name);
    name.split("::").filter(|p| !p.starts_with('{') && !p.starts_with('<')).collect::<Vec<_>>().join("::")
}

/// What a background call answered, as far as failing goes: a Result's Err, the first failure in a pair; the rest
/// never fail (an empty list is an answer).
pub trait Answer {
    fn failed(&self) -> Option<&str> {
        None
    }
}
impl<T> Answer for Result<T, String> {
    fn failed(&self) -> Option<&str> {
        self.as_ref().err().map(String::as_str)
    }
}
impl<A: Answer, B: Answer> Answer for (A, B) {
    fn failed(&self) -> Option<&str> {
        self.0.failed().or_else(|| self.1.failed())
    }
}
impl<A: Answer, B: Answer, C: Answer> Answer for (A, B, C) {
    fn failed(&self) -> Option<&str> {
        self.0.failed().or_else(|| self.1.failed()).or_else(|| self.2.failed())
    }
}
impl<T> Answer for Option<T> {}
impl<T> Answer for Vec<T> {}
impl<K, V, S> Answer for HashMap<K, V, S> {}
impl Answer for Value {}
impl Answer for bool {}
impl Answer for () {}
impl Answer for i64 {}
impl Answer for String {}

/// BLOXKEEP_SHOT_EXPLORE=file.json: a hidden shot's charts, { sorts: [{ sortId, sortDisplayName, games: […] }] }, since
/// Roblox fills them only for a signed-in account.
#[cfg(feature = "shot")]
fn fixture() -> Option<(Vec<Sort>, HashMap<String, Vec<Game>>)> {
    let path = std::env::var("BLOXKEEP_SHOT_EXPLORE").ok()?;
    let d: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let mut sorts = Vec::new();
    let mut games = HashMap::new();
    for v in d.get("sorts").and_then(Value::as_array).into_iter().flatten() {
        let id = v.get("sortId").and_then(Value::as_str).unwrap_or_default().to_string();
        sorts.push(Sort { id: id.clone(), name: v.get("sortDisplayName").and_then(Value::as_str).unwrap_or_default().into(), target: None, kind: None, treatment: None });
        games.insert(id, v.get("games").and_then(Value::as_array).into_iter().flatten().filter_map(game_of).collect());
    }
    Some((sorts, games))
}

const USER_SETTINGS: &str = "https://apis.roblox.com/user-settings-api/v1/user-settings";

/// One of the account's privacy settings: Roblox's word for it now, and the words it may be set to for this account,
/// in Roblox's order (a young account is offered fewer).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    pub now: String,
    pub options: Vec<String>,
}

/// Who sees the account online and who may join it in a game (Roblox's Settings › Privacy), each None when Roblox
/// doesn't have it for the account. Roblox's words differ between the two: joining says "All" where online status
/// says "AllUsers" (RoSeal's and RoValra's code, 2026-11-15; Bloxkeep sent "AllUsers" for joining, which did nothing).
/// Read from settings-and-options, which has both with their choices: the plain user-settings answer left online
/// status out for a user's account ("online status missing", their error.log).
pub fn visibility(cookie: &str) -> Result<(Option<Choice>, Option<Choice>), String> {
    // (A hidden shot of the account's Settings: an answer of its own.)
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_RSET").is_ok() {
        let c = |now: &str, o: &[&str]| Some(Choice { now: now.into(), options: o.iter().map(|s| s.to_string()).collect() });
        return Ok((c("Friends", &["AllUsers", "FriendsFollowingAndFollowers", "FriendsAndFollowing", "Friends", "NoOne"]), c("All", &["All", "Followers", "Following", "Friends", "NoOne"])));
    }
    let both = get(&format!("{USER_SETTINGS}/settings-and-options"), Some(cookie));
    let (online, join, from) = match &both {
        Ok(d) => {
            let (online, join) = visibility_full(d);
            (online, join, "settings-and-options")
        }
        // (That answer refused: the plain one, with the choices every account has.)
        Err(_) => {
            let (online, join) = visibility_plain(&get(USER_SETTINGS, Some(cookie))?);
            (online, join, "user-settings")
        }
    };
    let said = |c: &Option<Choice>| c.as_ref().map_or("missing".to_string(), |c| format!("{} choices", c.options.len()));
    crate::net::note_worked(&format!("Roblox tab: privacy settings read from {from} (online status {}, joining {}).", said(&online), said(&join)));
    Ok((online, join))
}

/// Sets them for the account (None leaves one as it is), in Roblox's own words for each. "AllUsers" for joining, the
/// word this used to send, is Roblox's "All".
pub fn set_visibility(cookie: &str, online: Option<&str>, join: Option<&str>) -> Result<(), String> {
    send_text("POST", USER_SETTINGS, &visibility_body(online, join), Some(cookie)).map(|_| ())
}

/// settings-and-options' answer: who sees the account online and who may join it, with the choices it offers.
pub fn visibility_full(d: &Value) -> (Option<Choice>, Option<Choice>) {
    let one = |key: &str| -> Option<Choice> {
        let v = d.get(key)?;
        let now = v.get("currentValue").and_then(Value::as_str).unwrap_or_default().to_string();
        // (An option that needs a parent's consent or an age check can't be set from here.)
        let options: Vec<String> = v
            .get("options")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|o| !matches!(o.get("requirement").and_then(Value::as_str), Some("ParentalConsent" | "ParentConsentInherited" | "ContentAgeRestrictionVerification")))
            .filter_map(|o| o.pointer("/option/optionValue").or(o.get("optionValue")).and_then(Value::as_str).map(str::to_string))
            .collect();
        (!now.is_empty() || !options.is_empty()).then_some(Choice { now, options })
    };
    (one("whoCanSeeMyOnlineStatus"), one("whoCanJoinMeInExperiences"))
}

/// The privacy settings past online status and joining, in Roblox's own names (its app's code shipped with the player,
/// version-70bb79661b974de9: user-settings' whoCan… keys): who may chat with the account, start a party with it (one on
/// one, or as a group), and see its inventory.
pub const MORE_PRIVACY: [&str; 5] = ["whoCanChatWithMe", "whoCanOneOnOnePartyWithMe", "whoCanGroupPartyWithMe", "whoCanSeeMyInventory", "whoCanSeeMySocialNetworks"];

/// One of settings-and-options' settings: its value now and the choices it offers this account (one needing a parent
/// or an age check left out: it can't be set from here).
pub fn choice_in(d: &Value, key: &str) -> Option<Choice> {
    let v = d.get(key)?;
    let now = v.get("currentValue").and_then(Value::as_str).unwrap_or_default().to_string();
    let options: Vec<String> = v
        .get("options")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|o| !matches!(o.get("requirement").and_then(Value::as_str), Some("ParentalConsent" | "ParentConsentInherited" | "ContentAgeRestrictionVerification")))
        .filter_map(|o| o.pointer("/option/optionValue").or(o.get("optionValue")).and_then(Value::as_str).map(str::to_string))
        .collect();
    (!now.is_empty() || !options.is_empty()).then_some(Choice { now, options })
}

/// The account's MORE_PRIVACY settings Roblox has for it, each with its choices.
pub fn privacy_more(cookie: &str) -> Result<Vec<(String, Choice)>, String> {
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_RSET").is_ok() {
        let c = |now: &str| Choice { now: now.into(), options: ["AllUsers", "Friends", "NoOne"].iter().map(|s| s.to_string()).collect() };
        return Ok(MORE_PRIVACY.iter().map(|k| (k.to_string(), c("Friends"))).collect());
    }
    let d = get(&format!("{USER_SETTINGS}/settings-and-options"), Some(cookie))?;
    let list: Vec<(String, Choice)> = MORE_PRIVACY.iter().filter_map(|k| choice_in(&d, k).map(|c| (k.to_string(), c))).collect();
    crate::net::note_worked(&format!(
        "Roblox tab: more privacy settings read ({} of {}: {}).",
        list.len(),
        MORE_PRIVACY.len(),
        list.iter().map(|(k, c)| format!("{k} {}", c.options.join("/"))).collect::<Vec<_>>().join("; ")
    ));
    Ok(list)
}

/// Sets one of them, in Roblox's word for the choice.
pub fn set_privacy(cookie: &str, key: &str, value: &str) -> Result<(), String> {
    set_privacies(cookie, &[(key.to_string(), value.to_string())])
}

/// Sets several of them at once (one user-settings call, as Roblox's settings page saves them).
pub fn set_privacies(cookie: &str, pairs: &[(String, String)]) -> Result<(), String> {
    let body: serde_json::Map<String, Value> = pairs.iter().map(|(k, v)| (k.clone(), Value::from(v.as_str()))).collect();
    send_said("POST", USER_SETTINGS, &Value::Object(body), cookie).map(|_| ())
}

/// The account's social links on its profile (accountinformation v1 promotion-channels, as Roblox's settings page
/// reads and saves them), and who sees them (kept as it is when saved: set with the privacy settings).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Links {
    pub facebook: String,
    pub twitter: String,
    pub youtube: String,
    pub twitch: String,
    seen_by: String,
}

pub fn links(cookie: &str) -> Result<Links, String> {
    let d = get("https://accountinformation.roblox.com/v1/promotion-channels", Some(cookie))?;
    Ok(Links { facebook: text(&d, "facebook"), twitter: text(&d, "twitter"), youtube: text(&d, "youtube"), twitch: text(&d, "twitch"), seen_by: text(&d, "promotionChannelsVisibilityPrivacy") })
}

/// Saves them; Roblox checks each link itself and says which one it won't take.
pub fn set_links(cookie: &str, l: &Links) -> Result<(), String> {
    let mut body = serde_json::json!({ "facebook": l.facebook, "twitter": l.twitter, "youtube": l.youtube, "twitch": l.twitch });
    if !l.seen_by.is_empty() {
        body["promotionChannelsVisibilityPrivacy"] = l.seen_by.clone().into();
    }
    send_said("POST", "https://accountinformation.roblox.com/v1/promotion-channels", &body, cookie).map(|_| ())
}

/// Roblox's own look for the account (accountsettings v1 themes: Light, Dark…) and the looks it offers.
pub fn roblox_theme(cookie: &str, user: i64) -> Result<(String, Vec<String>), String> {
    let now = get(&format!("https://accountsettings.roblox.com/v1/themes/User/{user}"), Some(cookie))?;
    let kinds = get("https://accountsettings.roblox.com/v1/themes/types", Some(cookie))?;
    let list: Vec<String> = kinds.get("data").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    Ok((text(&now, "themeType"), list))
}

pub fn set_roblox_theme(cookie: &str, user: i64, kind: &str) -> Result<(), String> {
    send_said("PATCH", &format!("https://accountsettings.roblox.com/v1/themes/User/{user}"), &serde_json::json!({ "themeType": kind }), cookie).map(|_| ())
}

/// The language Roblox shows the account in (locale v1 user-locale), and every language Roblox offers, each by its
/// code and its own name (supported-locales, in Roblox's order).
pub fn roblox_language(cookie: &str) -> Result<(String, Vec<(String, String)>), String> {
    let now = get("https://locale.roblox.com/v1/locales/user-locale", Some(cookie))?;
    let all = get("https://locale.roblox.com/v1/locales/supported-locales", Some(cookie))?;
    let list = all
        .get("supportedLocales")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let code = text(v, "locale");
            let name = [text(v, "nativeName"), text(v, "name")].into_iter().find(|t| !t.is_empty()).unwrap_or_else(|| code.clone());
            (!code.is_empty()).then_some((code, name))
        })
        .collect();
    Ok((now.get("supportedLocale").map(|l| text(l, "locale")).unwrap_or_default(), list))
}

pub fn set_roblox_language(cookie: &str, code: &str) -> Result<(), String> {
    send_said("POST", "https://locale.roblox.com/v1/locales/set-user-supported-locale", &serde_json::json!({ "supportedLocaleCode": code }), cookie).map(|_| ())
}

/// The account's password changed (auth v2 user/passwords/change, as Roblox's settings page sends it). Roblox checks
/// the current one and the new one itself and says what is wrong in its own words.
pub fn change_password(cookie: &str, current: &str, new: &str) -> Result<(), String> {
    send_said("POST", "https://auth.roblox.com/v2/user/passwords/change", &serde_json::json!({ "currentPassword": current, "newPassword": new }), cookie).map(|_| ())
}

/// The account's email changed (accountsettings v1 email, as Roblox's API reference has it: the password and the new
/// address; Roblox then sends a link to the new address to verify it). Roblox checks both and says what is wrong.
pub fn change_email(cookie: &str, password: &str, email: &str) -> Result<(), String> {
    send_said("POST", "https://accountsettings.roblox.com/v1/email", &serde_json::json!({ "password": password, "emailAddress": email }), cookie).map(|_| ())
}

/// The 2-step ways Roblox has on for the account (twostepverification v1 configuration: methods[], mediaType Email 0,
/// SMS 1, Authenticator 2, RecoveryCode 3, SecurityKey 4, CrossDevice 5, Password 6, Passkey 7), as (mediaType, on).
pub fn two_step(cookie: &str, user: i64) -> Result<Vec<(i64, bool)>, String> {
    const NAMES: [&str; 8] = ["Email", "SMS", "Authenticator", "RecoveryCode", "SecurityKey", "CrossDevice", "Password", "Passkey"];
    let d = get(&format!("https://twostepverification.roblox.com/v1/users/{user}/configuration"), Some(cookie))?;
    Ok(d.get("methods")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let kind = match m.get("mediaType") {
                Some(Value::Number(n)) => n.as_i64()?,
                Some(Value::String(s)) => NAMES.iter().position(|n| n == s)? as i64,
                _ => return None,
            };
            Some((kind, m.get("enabled").and_then(Value::as_bool) == Some(true)))
        })
        .collect())
}

/// Starts turning on 2-step with an authenticator: Roblox's setup token and the key for the authenticator.
pub fn authenticator_start(cookie: &str, user: i64, password: &str) -> Result<(String, String), String> {
    let d = send_said("POST", &format!("https://twostepverification.roblox.com/v1/users/{user}/configuration/authenticator/enable"), &serde_json::json!({ "password": password }), cookie)?;
    let d: Value = serde_json::from_str(&d).unwrap_or_default();
    let (token, key) = (text(&d, "setupToken"), text(&d, "manualEntryKey"));
    if token.is_empty() || key.is_empty() {
        return Err("Roblox".into());
    }
    Ok((token, key))
}

/// Finishes it with the authenticator's code now; Roblox's recovery codes come back (when it makes new ones).
pub fn authenticator_finish(cookie: &str, user: i64, token: &str, code: &str, password: &str) -> Result<Vec<String>, String> {
    let d = send_said("POST", &format!("https://twostepverification.roblox.com/v1/users/{user}/configuration/authenticator/enable-verify"), &serde_json::json!({ "setupToken": token, "code": code, "password": password }), cookie)?;
    let d: Value = serde_json::from_str(&d).unwrap_or_default();
    Ok(d.get("recoveryCodes").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect())
}

/// A 2-step way turned off (Authenticator 2) or Email (0) turned on or off, with the account's password.
pub fn two_step_set(cookie: &str, user: i64, kind: i64, on: bool, password: &str) -> Result<(), String> {
    let way = match kind {
        0 => "email",
        2 if !on => "authenticator",
        _ => return Err("Roblox".into()),
    };
    let what = if on { "enable" } else { "disable" };
    send_said("POST", &format!("https://twostepverification.roblox.com/v1/users/{user}/configuration/{way}/{what}"), &serde_json::json!({ "password": password }), cookie).map(|_| ())
}

/// People Roblox suggests the account befriends (friends v1 friends/recommendations, as Roblox's app's Add friends
/// asks it), with names and faces; its answer's names are noted in error.log the first time.
pub fn friend_suggestions(cookie: &str, user: i64) -> Result<Vec<Friend>, String> {
    let d = get(&format!("https://friends.roblox.com/v1/users/{user}/friends/recommendations"), Some(cookie))?;
    let mut keys = Vec::new();
    shape(&d, "", &mut keys);
    keys.truncate(30);
    crate::net::note_worked(&format!("Friends: suggestions answered with {}", keys.join(", ")));
    let list = d.get("data").or(d.get("recommendations")).and_then(Value::as_array).cloned().unwrap_or_default();
    let ids: Vec<i64> = list
        .iter()
        .filter_map(|v| v.as_i64().or_else(|| ["id", "userId", "recommendedUserId", "targetUserId"].iter().map(|k| int(v, k)).find(|n| *n > 0)))
        .filter(|n| *n > 0 && *n != user)
        .take(24)
        .collect();
    Ok(dress(ids.into_iter().map(|id| Friend { id, ..Default::default() }).collect()))
}

/// The account's display name changed (Roblox's users API, as its app's profile editor sends it: newDisplayName). Roblox
/// checks the name and how long since the last change itself; its refusal comes back in its own words.
pub fn set_display_name(cookie: &str, user: i64, name: &str) -> Result<(), String> {
    send_said("PATCH", &format!("https://users.roblox.com/v1/users/{user}/display-names"), &serde_json::json!({ "newDisplayName": name }), cookie).map(|_| ())
}

/// The plain user-settings answer: the same two, with the choices every account has.
pub fn visibility_plain(d: &Value) -> (Option<Choice>, Option<Choice>) {
    let one = |key: &str, options: &[&str]| -> Option<Choice> {
        let now = match d.get(key)? {
            Value::String(t) => t.clone(),
            o => o.get("currentValue").and_then(Value::as_str).unwrap_or_default().to_string(),
        };
        Some(Choice { now, options: options.iter().map(|s| s.to_string()).collect() })
    };
    (one("whoCanSeeMyOnlineStatus", &["AllUsers", "Friends", "NoOne"]), one("whoCanJoinMeInExperiences", &["All", "Friends", "NoOne"]))
}

/// What user-settings is sent to set them (None leaves one as it is).
pub fn visibility_body(online: Option<&str>, join: Option<&str>) -> Value {
    let mut body = serde_json::Map::new();
    if let Some(v) = online {
        body.insert("whoCanSeeMyOnlineStatus".into(), (if v == "All" { "AllUsers" } else { v }).into());
    }
    if let Some(v) = join {
        body.insert("whoCanJoinMeInExperiences".into(), (if v == "AllUsers" { "All" } else { v }).into());
    }
    Value::Object(body)
}

// ───────────────────────── content maturity, age, PIN and Roblox's notices ─────────────────────────
// All read as Roblox's own website reads them (its code, 2026-11-25: account-settings' ContentMaturitySlider and
// AgeGroup, site-status' UserAgreementsChecker, discovery-common's reminderOfNorms; the PIN from auth's published
// reference).

/// Roblox's content maturity levels, as its Settings slider has them (Minimal, Mild, Moderate, Restricted), in its
/// words for each (user-settings' contentAgeRestriction).
pub const MATURITY: [&str; 4] = ["AllAges", "NinePlus", "ThirteenPlus", "SeventeenPlus"];

/// The account's content maturity: the level now and the ones Roblox offers it, each with what it needs first
/// (Roblox's requirement: "ContentAgeRestrictionVerification" an age check, "ParentalConsent" a parent; None free).
/// `local` when Roblox lets the place's own age ratings decide instead (its page then shows only a note: Vietnam).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Maturity {
    pub now: String,
    pub options: Vec<(String, Option<String>)>,
    pub local: bool,
}

/// None when Roblox has no such setting for the account.
pub fn maturity(cookie: &str) -> Result<Option<Maturity>, String> {
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_RSET").is_ok() {
        let o = |v: &str, r: Option<&str>| (v.to_string(), r.map(str::to_string));
        return Ok(Some(Maturity { now: "ThirteenPlus".into(), options: vec![o("AllAges", None), o("NinePlus", None), o("ThirteenPlus", None), o("SeventeenPlus", Some("ContentAgeRestrictionVerification"))], local: false }));
    }
    let d = get(&format!("{USER_SETTINGS}/settings-and-options"), Some(cookie))?;
    let local = get("https://apis.roblox.com/universal-app-configuration/v1/behaviors/account-settings-ui/content", Some(cookie))
        .ok()
        .and_then(|p| p.get("shouldShowContentMaturityLocalAgeRatingBanner").and_then(Value::as_bool))
        .unwrap_or(false);
    Ok(maturity_of(&d, local))
}

/// settings-and-options' contentAgeRestriction.
pub fn maturity_of(d: &Value, local: bool) -> Option<Maturity> {
    let v = d.get("contentAgeRestriction")?;
    let now = v.get("currentValue").and_then(Value::as_str).unwrap_or("AllAges").to_string();
    let options = v
        .get("options")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|o| {
            let value = o.pointer("/option/optionValue").or(o.get("optionValue")).and_then(Value::as_str)?.to_string();
            let need = o.get("requirement").and_then(Value::as_str).filter(|r| !matches!(*r, "" | "None" | "SelfUpdateSetting")).map(str::to_string);
            MATURITY.contains(&value.as_str()).then_some((value, need))
        })
        .collect();
    Some(Maturity { now, options, local })
}

pub fn set_maturity(cookie: &str, level: &str) -> Result<(), String> {
    send_text("POST", USER_SETTINGS, &serde_json::json!({ "contentAgeRestriction": level }), Some(cookie)).map(|_| ())
}

/// The account's age as Roblox's Settings › Account info shows it: its age group (Roblox's words' key, as
/// "Label.AgeGroup13To15"), whether an age check was done, and when Roblox wants one by ("Verify your age by…").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Age {
    pub group: String,
    pub checked: bool,
    pub deadline: Option<i64>,
    pub soon: bool,
}

pub fn age(cookie: &str) -> Result<Age, String> {
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_RSET").is_ok() {
        return Ok(Age { group: "Label.AgeGroup18Plus".into(), checked: true, deadline: None, soon: false });
    }
    let d = get("https://apis.roblox.com/user-settings-api/v1/account-insights/age-group", Some(cookie))?;
    Ok(Age {
        group: text(&d, "ageGroupTranslationKey"),
        checked: d.get("isChecked").and_then(Value::as_bool).unwrap_or(false),
        deadline: d.get("ageVerificationDeadline").and_then(Value::as_str).and_then(crate::time::iso_secs),
        soon: d.get("isPendingWithUnknownDeadline").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// An age group's key in words: its ages ("Label.AgeGroup13To15" 13–15, "…18Plus" 18+, "…Under9" under 9); "" when
/// the key says none.
pub fn age_words(key: &str) -> String {
    let tail = key.rsplit('.').next().unwrap_or(key).trim_start_matches("AgeGroup").trim_start_matches("Age");
    let nums: Vec<&str> = tail.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).collect();
    let low = tail.to_ascii_lowercase();
    match nums.as_slice() {
        [a, b, ..] => format!("{a}–{b}"),
        [a] if low.contains("under") => format!("<{a}"),
        [a] => format!("{a}+"),
        [] => String::new(),
    }
}

/// The account PIN (Roblox's Settings › Security › Account PIN): on, and while on whether settings may be changed:
/// `left` the seconds the unlock still lasts (None locked).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pin {
    pub on: bool,
    pub left: Option<i64>,
}

fn pin_of(d: &Value) -> Pin {
    // (unlockedUntil: the seconds left, as Roblox's page counts them down; a date in seconds taken as one too.)
    let left = d.get("unlockedUntil").and_then(Value::as_f64).map(|t| t as i64).map(|t| if t > 1_000_000_000 { t - crate::time::now_secs() } else { t }).filter(|t| *t > 0);
    Pin { on: d.get("isEnabled").and_then(Value::as_bool).unwrap_or(false), left }
}

pub fn pin(cookie: &str) -> Result<Pin, String> {
    #[cfg(feature = "shot")]
    if let Ok(v) = std::env::var("BLOXKEEP_SHOT_PIN") {
        return Ok(Pin { on: true, left: v.parse().ok().filter(|n: &i64| *n > 0) });
    }
    get("https://auth.roblox.com/v1/account/pin", Some(cookie)).map(|d| pin_of(&d))
}

/// Settings unlocked with the PIN (Roblox's "Account PIN Required" › Unlock).
pub fn unlock_pin(cookie: &str, pin: &str) -> Result<Pin, String> {
    let t = send_text("POST", "https://auth.roblox.com/v1/account/pin/unlock", &serde_json::json!({ "pin": pin }), Some(cookie))?;
    Ok(serde_json::from_str::<Value>(&t).map(|d| pin_of(&d)).ok().filter(|p| p.left.is_some()).unwrap_or(Pin { on: true, left: Some(600) }))
}

/// Settings locked again before the unlock runs out (Roblox's padlock on its Settings page).
pub fn lock_pin(cookie: &str) -> Result<(), String> {
    send_text("POST", "https://auth.roblox.com/v1/account/pin/lock", &serde_json::json!({}), Some(cookie)).map(|_| ())
}

/// One of Roblox's agreements the account hasn't accepted yet (its "Updated Agreements" window): its kind
/// ("TermsOfService", "PrivacyPolicy"…), where to read it, and Roblox's words over the list (None: its usual ones).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agreement {
    pub id: String,
    pub kind: String,
    pub url: String,
    pub text: Option<String>,
}

/// The agreements waiting for the account's "I Agree" (none: nothing to accept).
pub fn agreements(cookie: &str) -> Result<Vec<Agreement>, String> {
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_NOTICES").is_ok() {
        let a = |id: &str, kind: &str| Agreement { id: id.into(), kind: kind.into(), url: "https://en.help.roblox.com/".into(), text: None };
        return Ok(vec![a("t", "TermsOfService"), a("p", "PrivacyPolicy")]);
    }
    // (Other shots: none, and nothing asked of Roblox with a made-up sign-in.)
    if cfg!(feature = "shot") {
        return Ok(Vec::new());
    }
    let d = get("https://apis.roblox.com/user-agreements/v1/agreements-resolution/web", Some(cookie))?;
    Ok(d.as_array()
        .into_iter()
        .flatten()
        .filter(|a| !text(a, "id").is_empty())
        .map(|a| Agreement { id: text(a, "id"), kind: text(a, "agreementType"), url: text(a, "displayUrl"), text: Some(text(a, "agreementBodyText")).filter(|t| !t.trim().is_empty()) })
        .collect())
}

/// "I Agree" to them, as Roblox's window sends it.
pub fn accept_agreements(cookie: &str, ids: &[String]) -> Result<(), String> {
    let acceptances: Vec<Value> = ids.iter().map(|id| serde_json::json!({ "agreementId": id })).collect();
    send_text("POST", "https://apis.roblox.com/user-agreements/v1/acceptances", &serde_json::json!({ "acceptances": acceptances }), Some(cookie)).map(|_| ())
}

/// Roblox's reminder after a rule was broken ("Remember our Community Guidelines" on its home page): which one, by
/// Roblox's key for it ("Experiment.Reminders.ViolationProfanity"…); `id` tells one reminder from the next. Or, with
/// `lesson`, its chat-filter lesson after it changed or blocked many messages (its TextFilterEducationDialog).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reminder {
    pub id: String,
    pub rule: String,
    pub lesson: Option<Lesson>,
}

/// The chat-filter lesson: `changed` when Roblox says it changed or blocked messages ("change_or_block"), else that
/// chat is close to being lost; `tip` what to keep to ("respect", "spam", "pii", "romance": Roblox's kind_word,
/// no_spam, no_personal_info, no_sexual).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lesson {
    pub changed: bool,
    pub tip: &'static str,
}

/// None when Roblox has none to show.
pub fn reminder(cookie: &str) -> Result<Option<Reminder>, String> {
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_NOTICES").is_ok() {
        return Ok(Some(if std::env::var("BLOXKEEP_SHOT_NOTICES").is_ok_and(|v| v == "lesson") {
            Reminder { id: "l".into(), rule: String::new(), lesson: Some(Lesson { changed: false, tip: "pii" }) }
        } else {
            Reminder { id: "r".into(), rule: "Experiment.Reminders.ViolationProfanity".into(), lesson: None }
        }));
    }
    if cfg!(feature = "shot") {
        return Ok(None);
    }
    let d = get("https://usermoderation.roblox.com/v1/reminder", Some(cookie))?;
    Ok(reminder_of(&d))
}

/// usermoderation's reminder answer: a reminder of the rules (with the rule broken), or the chat-filter lesson.
pub fn reminder_of(d: &Value) -> Option<Reminder> {
    if d.get("shouldSurfaceReminder").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let id = text(d, "interventionId");
    match text(d, "nudgeType").as_str() {
        "TEXT_FILTER_EDUCATION" => {
            let tip = match text(d, "contentVariant").as_str() {
                "no_spam" => "spam",
                "no_personal_info" => "pii",
                "no_sexual" => "romance",
                _ => "respect",
            };
            Some(Reminder { id, rule: String::new(), lesson: Some(Lesson { changed: text(d, "experimentVariant") == "change_or_block", tip }) })
        }
        "" | "REMINDER_OF_NORMS" => {
            let rule = text(d, "policyViolation");
            (!rule.is_empty()).then_some(Reminder { id, rule, lesson: None })
        }
        _ => None,
    }
}

/// A violation on the account, as Roblox's Account status page lists it (moderation-appeal-service v1, the website's
/// SafetyDashboard): what was moderated (`kind`: "behavior" when Roblox gives nothing more, "chat", "avatar", "look",
/// "bundle", or the asset's: "audio", "image", "asset", "model", "experience", "accessory", "mesh", "plugin"), when,
/// where its appeal stands (`state`: "denied", "accepted", "inactive", "unavailable", or "" while open or under
/// appeal, where Roblox's list says nothing either), the rules broken (Roblox's VIOLATION_TYPE_… keys), and until when
/// it may still be appealed, when it may. How (`how`): "inline" (an appeal sent from here: `appeal` and `review` hold
/// Roblox's own words for the two kinds it allows, an appeal with a message, or "ask for review" of an item fixed
/// since), "support" (Roblox has no details of it, and takes its appeal by its support form only), or "".
/// `name` is what an appeal names it by.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Violation {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub at: Option<i64>,
    pub state: &'static str,
    pub rules: Vec<String>,
    pub appeal_by: Option<i64>,
    pub how: &'static str,
    pub appeal: Option<String>,
    pub review: Option<String>,
}

/// The account's violations, newest first (one page of 50; Roblox's page asks the same way).
pub fn violations(cookie: &str, user: i64) -> Result<Vec<Violation>, String> {
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_NOTICES").is_ok() {
        let day = 86_400;
        let now = crate::time::now_secs();
        return Ok(vec![
            Violation {
                id: "1".into(),
                name: "v1".into(),
                kind: "chat",
                at: Some(now - 2 * day),
                rules: vec!["VIOLATION_TYPE_PROFANITY".into()],
                appeal_by: Some(now + 28 * day),
                how: "inline",
                appeal: Some("APPEAL".into()),
                ..Default::default()
            },
            Violation { id: "2".into(), kind: "image", at: Some(now - 40 * day), state: "denied", rules: vec!["VIOLATION_TYPE_SPAM".into()], ..Default::default() },
            Violation { id: "3".into(), kind: "behavior", at: Some(now - 200 * day), state: "inactive", ..Default::default() },
        ]);
    }
    if cfg!(feature = "shot") {
        return Ok(Vec::new());
    }
    let d = get(&format!("https://apis.roblox.com/moderation-appeal-service/v1/users/{user}/violations?page_size=50"), Some(cookie))?;
    Ok(violations_of(&d, crate::time::now_secs()))
}

/// moderation-appeal-service's list answer, read as Roblox's page reads it (violations.ts, violationI18n.tsx), `now`
/// to tell an appeal's time gone.
pub fn violations_of(d: &Value, now: i64) -> Vec<Violation> {
    let mut list: Vec<Violation> = d
        .get("violations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|v| {
            let content = v.get("content").filter(|c| c.is_object());
            // Roblox's own reading: an asset, a bundle, an avatar (a profile too), a look, a chat; with neither content
            // nor evidence it is "Your behavior". Evidence names its kind in words of Roblox's own (not ours): the same.
            let kind = match content.map(|c| text(c, "content_type")).as_deref() {
                Some("CONTENT_TYPE_ASSET") => match text(content.unwrap_or(&Value::Null), "asset_type").as_str() {
                    "ASSET_TYPE_AUDIO" => "audio",
                    "ASSET_TYPE_IMAGE" => "image",
                    "ASSET_TYPE_MODEL" => "model",
                    "ASSET_TYPE_EXPERIENCE" => "experience",
                    "ASSET_TYPE_3D_ACCESSORY" => "accessory",
                    "ASSET_TYPE_MESH" => "mesh",
                    "ASSET_TYPE_PLUGIN" => "plugin",
                    _ => "asset",
                },
                Some("CONTENT_TYPE_BUNDLE") => "bundle",
                Some("CONTENT_TYPE_AVATAR" | "CONTENT_TYPE_USER_PROFILE") => "avatar",
                Some("CONTENT_TYPE_LOOK") => "look",
                Some("CONTENT_TYPE_CHAT") => "chat",
                _ => "behavior",
            };
            let state = text(v, "state");
            let by = v.get("appeal_by_time").and_then(Value::as_str).and_then(crate::time::iso_secs);
            let tries = v.get("remaining_appeal_attempts").and_then(Value::as_i64).unwrap_or(0);
            let open = matches!(state.as_str(), "VIOLATION_STATE_INITIATED" | "VIOLATION_STATE_APPEAL_DENIED");
            let expired = by.is_none_or(|t| t <= now);
            // "Limited": nothing to show of it (no content, no evidence of Roblox's platform with its parts).
            let evidence = v.get("evidence").filter(|e| text(e, "type") == "platform" && e.get("elements").and_then(Value::as_array).is_some_and(|l| !l.is_empty()));
            let limited = content.is_none() && evidence.is_none();
            let how = if open && tries > 0 && !expired && !limited {
                "inline"
            } else if limited && !expired && state != "VIOLATION_STATE_INACTIVE" {
                "support"
            } else {
                ""
            };
            let types: Vec<String> = v.get("allowed_appeal_types").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
            let review = types.iter().find(|t| t.to_ascii_uppercase().contains("FIXED")).cloned();
            let appeal = types.iter().find(|t| { let u = t.to_ascii_uppercase(); u.contains("APPEAL") && !u.contains("FIXED") && !u.contains("UNSPECIFIED") }).cloned();
            let mut rules: Vec<String> = v
                .get("abuse_type_keys")
                .and_then(Value::as_object)
                .map(|m| m.keys().filter(|k| !matches!(k.as_str(), "VIOLATION_TYPE_NONE" | "VIOLATION_TYPE_INVALID")).cloned().collect())
                .unwrap_or_default();
            rules.sort();
            Violation {
                id: text(v, "uid"),
                name: text(v, "name"),
                kind,
                at: v.get("create_time").and_then(Value::as_str).and_then(crate::time::iso_secs),
                state: match state.as_str() {
                    "VIOLATION_STATE_APPEAL_DENIED" => "denied",
                    "VIOLATION_STATE_APPEAL_ACCEPTED" => "accepted",
                    "VIOLATION_STATE_INACTIVE" => "inactive",
                    "VIOLATION_STATE_EDUCATIONAL_PASS" => "unavailable",
                    _ => "",
                },
                rules,
                appeal_by: by.filter(|_| !how.is_empty()),
                how,
                appeal,
                review,
            }
        })
        .collect();
    list.sort_by_key(|v| std::cmp::Reverse(v.at.unwrap_or(0)));
    list
}

/// Whether Roblox takes an appeal of the violation now: false when it wants the account's identity checked first (with
/// an ID, on its own page).
pub fn appeal_ok(cookie: &str, user: i64, id: &str) -> Result<bool, String> {
    if cfg!(feature = "shot") {
        return Ok(true);
    }
    let d = get(&format!("https://apis.roblox.com/moderation-appeal-service/v2/users/{user}/violations/{}/appeal-eligibility", enc(id)), Some(cookie))?;
    Ok(d.get("isEligible").and_then(Value::as_bool).unwrap_or(true))
}

/// Sends an appeal of the violation, as Roblox's appeal box does: `kind` one of the kinds the violation allows (its
/// `appeal` or `review`), `message` why (an appeal's; none to ask for review). Roblox answers 403 when it wants the
/// identity checked first after all.
pub fn send_appeal(cookie: &str, user: i64, name: &str, kind: &str, message: &str) -> Result<(), String> {
    if cfg!(feature = "shot") {
        return Ok(());
    }
    let body = serde_json::json!({ "appeal": { "violation": name, "message": message, "appeal_type": kind } });
    send_text("POST", &format!("https://apis.roblox.com/moderation-appeal-service/v2/users/{user}/appeals"), &body, Some(cookie)).map(|_| ())
}

// ───────────────────────── a game's badges ─────────────────────────

/// A game's badge as Roblox's game page lists it: what it is, its picture, and its figures (badges v1's statistics:
/// the share of the game's players who won it, as a fraction, how many won it yesterday and ever).
#[derive(Clone, Debug)]
pub struct GameBadge {
    pub id: i64,
    pub name: String,
    pub about: String,
    pub pic: String,
    pub rate: f64,
    pub yesterday: i64,
    pub ever: i64,
}

/// A game's badges, every page of them, the ones it has switched off left out (Roblox's page doesn't show them). No
/// sign-in needed (badges v1 universes/{id}/badges, checked 2026-11-21).
pub fn badges(place: i64) -> Result<Vec<GameBadge>, String> {
    let universe = int(&get(&format!("https://apis.roblox.com/universes/v1/places/{place}/universe"), None)?, "universeId");
    if universe == 0 {
        return Err("Roblox".into());
    }
    let mut list: Vec<GameBadge> = Vec::new();
    let mut cursor = String::new();
    for _ in 0..10 {
        let mut url = format!("https://badges.roblox.com/v1/universes/{universe}/badges?limit=100&sortOrder=Asc");
        if !cursor.is_empty() {
            url += &format!("&cursor={}", enc(&cursor));
        }
        let d = match get(&url, None) {
            Ok(d) => d,
            Err(e) if list.is_empty() => return Err(e),
            Err(_) => break,
        };
        for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
            if v.get("enabled").and_then(Value::as_bool) == Some(false) || int(v, "id") <= 0 {
                continue;
            }
            let pick = |a: &str, b: &str| [text(v, a), text(v, b)].into_iter().find(|t| !t.trim().is_empty()).unwrap_or_default().trim().to_string();
            let st = v.get("statistics").cloned().unwrap_or_default();
            list.push(GameBadge {
                id: int(v, "id"),
                name: pick("displayName", "name"),
                about: pick("displayDescription", "description"),
                pic: String::new(),
                rate: st.get("winRatePercentage").and_then(Value::as_f64).unwrap_or(0.),
                yesterday: int(&st, "pastDayAwardedCount"),
                ever: int(&st, "awardedCount"),
            });
        }
        cursor = text(&d, "nextPageCursor");
        if cursor.is_empty() {
            break;
        }
    }
    let ids: Vec<i64> = list.iter().map(|b| b.id).collect();
    let pics = thumbs("badges/icons?size=150x150&badgeIds=", &ids);
    for b in &mut list {
        b.pic = pics.get(&b.id).cloned().unwrap_or_default();
    }
    Ok(list)
}

/// Which of the badges each account has won, and when (seconds; 0 when Roblox said only that it has it). Asked with
/// the signed-in account's sign-in, 100 badges a call (badges v1 users/{id}/badges/awarded-dates, which refuses a call
/// that isn't signed in: "Request Context Failure", checked 2026-11-21); for an account it refuses, or with no sign-in,
/// the inventory's is-owned is asked of its first 40 badges (an open inventory answers it to anyone). An account
/// Roblox answered nothing for is left out: unknown, not "has none".
pub fn badge_owners(ids: &[i64], users: &[i64], cookie: Option<&str>) -> HashMap<i64, HashMap<i64, i64>> {
    let users: Vec<i64> = users.iter().take(40).copied().collect();
    let ids = ids.to_vec();
    let mut out = HashMap::new();
    for group in users.chunks(6) {
        let got = each(group.to_vec(), |user| {
            let dated = cookie.filter(|c| !c.is_empty()).and_then(|ck| {
                let mut won = HashMap::new();
                for chunk in ids.chunks(100) {
                    let list: Vec<String> = chunk.iter().map(i64::to_string).collect();
                    let d = get_once(&format!("https://badges.roblox.com/v1/users/{user}/badges/awarded-dates?badgeIds={}", list.join(",")), Some(ck)).ok()?;
                    for v in d.get("data").and_then(Value::as_array).into_iter().flatten() {
                        won.insert(int(v, "badgeId"), crate::time::iso_secs(&text(v, "awardedDate")).unwrap_or(0));
                    }
                }
                Some(won)
            });
            if let Some(won) = dated {
                return (user, Some(won));
            }
            let asked: Vec<(i64, Option<bool>)> = ids
                .iter()
                .take(40)
                .copied()
                .collect::<Vec<_>>()
                .chunks(8)
                .flat_map(|c| each(c.to_vec(), |id| (id, get_once(&format!("https://inventory.roblox.com/v1/users/{user}/items/Badge/{id}/is-owned"), None).ok().and_then(|v| v.as_bool()))))
                .collect();
            if asked.iter().all(|a| a.1.is_none()) {
                return (user, None);
            }
            (user, Some(asked.into_iter().filter(|a| a.1 == Some(true)).map(|a| (a.0, 0)).collect()))
        });
        for (user, won) in got {
            if let Some(w) = won {
                out.insert(user, w);
            }
        }
    }
    out
}

/// The things a user shows off on their profile (Roblox's Collections, showcases-api: public, checked 2026-11-21), as
/// the Marketplace lists them (its maker, price and id to buy it by come from catalog's items/details), with their
/// pictures at 420 px (the showcase's own are 140).
pub fn collection(user: i64) -> Vec<Ware> {
    let Ok(d) = get(&format!("https://apis.roblox.com/showcases-api/v1/users/profile/robloxcollections-json?userId={user}"), None) else { return Vec::new() };
    let mut list: Vec<Ware> = d
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| int(v, "id") > 0)
        .take(12)
        .map(|v| Ware {
            id: int(v, "id"),
            bundle: false,
            name: text(v, "name").trim().to_string(),
            maker: String::new(),
            price: None,
            pic: v.pointer("/thumbnail/url").and_then(Value::as_str).unwrap_or_default().to_string(),
            about: text(v, "description").trim().to_string(),
            collectible: String::new(),
        })
        .collect();
    if list.is_empty() {
        return list;
    }
    let ids: Vec<i64> = list.iter().map(|w| w.id).collect();
    let items: Vec<Value> = ids.iter().map(|id| serde_json::json!({ "itemType": "Asset", "id": id })).collect();
    let (details, pics) = both(|| read_post("https://catalog.roblox.com/v1/catalog/items/details", &serde_json::json!({ "items": items }), None).ok(), || thumbs("assets?size=420x420&assetIds=", &ids));
    for v in details.as_ref().and_then(|d| d.get("data")).and_then(Value::as_array).into_iter().flatten() {
        if let Some(w) = list.iter_mut().find(|w| w.id == int(v, "id")) {
            let status = text(v, "priceStatus").replace(' ', "").to_lowercase();
            w.price = match status.as_str() {
                "free" => Some(0),
                "offsale" | "noresellers" => None,
                _ => Some(if int(v, "lowestPrice") > 0 { int(v, "lowestPrice") } else { int(v, "price") }).filter(|p| *p > 0),
            };
            w.maker = text(v, "creatorName");
            w.collectible = text(v, "collectibleItemId");
        }
    }
    for w in &mut list {
        if let Some(p) = pics.get(&w.id) {
            w.pic = p.clone();
        }
    }
    list
}

/// A resold thing's sales by day, as Roblox's own item page and its chart read them (marketplace-sales v1
/// item/{collectibleItemId}/resale-data: no sign-in, checked 2026-11-21; economy v1's assets/{id}/resale-data, the old
/// one, stopped at early 2025): Roblox's recent average price, and each day's average price and number sold, oldest
/// first (seconds, price, sold).
#[derive(Clone, Debug, Default)]
pub struct Resale {
    pub rap: i64,
    pub days: Vec<(i64, i64, i64)>,
}

/// The sales of a thing on the Marketplace, by its asset id (its id as a collectible is asked of the catalog when the
/// page doesn't have it). Ok(None): it isn't resold (not a Limited, or no sale yet).
pub fn resale(asset: i64, collectible: &str) -> Result<Option<Resale>, String> {
    let id = if collectible.is_empty() {
        let d = read_post("https://catalog.roblox.com/v1/catalog/items/details", &serde_json::json!({ "items": [{ "itemType": "Asset", "id": asset }] }), None)?;
        let v = d.pointer("/data/0").cloned().unwrap_or_default();
        let limited = v.get("itemRestrictions").and_then(Value::as_array).is_some_and(|l| l.iter().filter_map(Value::as_str).any(|r| r.starts_with("Limited") || r == "Collectible"));
        if !limited {
            return Ok(None);
        }
        text(&v, "collectibleItemId")
    } else {
        collectible.to_string()
    };
    if id.is_empty() {
        return Ok(None);
    }
    let d = match get_once(&format!("https://apis.roblox.com/marketplace-sales/v1/item/{}/resale-data", enc(&id)), None) {
        Ok(d) => d,
        Err(e) if e == "Roblox 400" || e == "Roblox 404" => return Ok(None),
        Err(e) => return Err(e),
    };
    let when = |v: &Value| crate::time::iso_secs(&text(v, "date")).unwrap_or(0);
    let sold: HashMap<i64, i64> = d.get("volumeDataPoints").and_then(Value::as_array).into_iter().flatten().map(|v| (when(v), int(v, "value"))).collect();
    let mut days: Vec<(i64, i64, i64)> = d
        .get("priceDataPoints")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|v| (when(v), int(v, "value")))
        .filter(|(t, p)| *t > 0 && *p > 0)
        .map(|(t, p)| (t, p, sold.get(&t).copied().unwrap_or(0)))
        .collect();
    days.sort_by_key(|d| d.0);
    days.dedup_by_key(|d| d.0);
    let rap = d.get("recentAveragePrice").and_then(Value::as_f64).unwrap_or(0.).round() as i64;
    if days.is_empty() && rap <= 0 {
        return Ok(None);
    }
    Ok(Some(Resale { rap, days }))
}

// ───────────────────────── blocked people ─────────────────────────
// Roblox's user-blocking-api, as its own pages call it (Roblox's friends-common userBlocking service and RoSeal's
// users service, read 2026-11-21): every call answers only a sign-in (401 / 403 XSRF without one).

/// The people the account has blocked (Roblox's Settings › Privacy › Blocked users), with their names and faces.
pub fn blocked(cookie: &str) -> Result<Vec<Friend>, String> {
    #[cfg(feature = "shot")]
    if let Ok(v) = std::env::var("BLOXKEEP_SHOT_BLOCKED") {
        return Ok(dress(v.split(',').filter_map(|x| x.trim().parse().ok()).map(|id| Friend { id, ..Default::default() }).collect()));
    }
    let mut ids: Vec<i64> = Vec::new();
    let mut cursor = String::new();
    for _ in 0..10 {
        let mut url = String::from("https://apis.roblox.com/user-blocking-api/v1/users/get-blocked-users?count=50");
        if !cursor.is_empty() {
            url += &format!("&cursor={}", enc(&cursor));
        }
        let d = get(&url, Some(cookie))?;
        let data = d.get("data").cloned().unwrap_or_default();
        ids.extend(data.get("blockedUserIds").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64).filter(|id| *id > 0));
        cursor = text(&data, "cursor");
        if cursor.is_empty() {
            break;
        }
    }
    ids.dedup();
    Ok(dress(ids.into_iter().map(|id| Friend { id, ..Default::default() }).collect()))
}

/// Whether the account has blocked this person.
pub fn is_blocked(cookie: &str, user: i64) -> Result<bool, String> {
    #[cfg(feature = "shot")]
    if let Ok(v) = std::env::var("BLOXKEEP_SHOT_ISBLOCKED") {
        return Ok(v == "1");
    }
    let d = get(&format!("https://apis.roblox.com/user-blocking-api/v1/users/{user}/is-blocked"), Some(cookie))?;
    Ok(d.as_bool().unwrap_or(false))
}

/// Blocks the person, or unblocks them.
pub fn set_blocked(cookie: &str, user: i64, on: bool) -> Result<(), String> {
    post_ok(&format!("https://apis.roblox.com/user-blocking-api/v1/users/{user}/{}", if on { "block-user" } else { "unblock-user" }), &serde_json::json!({}), Some(cookie))
}

// ───────────────────────── communities: search, primary ─────────────────────────
// Roblox's Search › Communities and a community page's Make Primary (groups v1, read 2026-11-21: groups/search is
// public; users/{id}/groups/primary/role is public and answers null without one; user/groups/primary needs a sign-in).

/// A community found by words, as Roblox's search lists it.
#[derive(Clone, Debug, Default)]
pub struct ClubHit {
    pub id: i64,
    pub name: String,
    pub about: String,
    pub members: i64,
    pub pic: String,
    pub verified: bool,
}

/// The communities Roblox finds for these words (its first page of 10, as its search shows them), with their icons.
pub fn club_search(words: &str) -> Result<Vec<ClubHit>, String> {
    let d = get(&format!("https://groups.roblox.com/v1/groups/search?keyword={}&limit=10&prioritizeExactMatch=true", enc(words)), None)?;
    let mut hits: Vec<ClubHit> = d
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|v| ClubHit {
            id: int(v, "id"),
            name: text(v, "name"),
            about: text(v, "description"),
            members: int(v, "memberCount"),
            pic: String::new(),
            verified: v.get("hasVerifiedBadge").and_then(Value::as_bool).unwrap_or(false),
        })
        .filter(|h| h.id > 0)
        .collect();
    let ids: Vec<i64> = hits.iter().map(|h| h.id).collect();
    let pics = thumbs("groups/icons?size=150x150&groupIds=", &ids);
    for h in &mut hits {
        h.pic = pics.get(&h.id).cloned().unwrap_or_default();
    }
    Ok(hits)
}

/// The community this person shows as their primary one (None: none).
pub fn primary_club(user: i64) -> Result<Option<i64>, String> {
    #[cfg(feature = "shot")]
    if let Ok(v) = std::env::var("BLOXKEEP_SHOT_PRIMARY") {
        return Ok(v.parse().ok());
    }
    let d = get(&format!("https://groups.roblox.com/v1/users/{user}/groups/primary/role"), None)?;
    Ok(d.pointer("/group/id").and_then(Value::as_i64).filter(|id| *id > 0))
}

/// Makes this community the account's primary one, or (None) shows none.
pub fn set_primary_club(cookie: &str, group: Option<i64>) -> Result<(), String> {
    match group {
        Some(id) => post_ok("https://groups.roblox.com/v1/user/groups/primary", &serde_json::json!({ "groupId": id }), Some(cookie)),
        None => send_text("DELETE", "https://groups.roblox.com/v1/user/groups/primary", &serde_json::json!({}), Some(cookie)).map(|_| ()),
    }
}

// ───────────────────────── private servers: create, configure ─────────────────────────
// Roblox's Create Private Server box and its Configure page (games v1 and private-servers-api, shapes as RoSeal's
// privateServers.ts calls them, read 2026-11-21; the price call is public, the rest need the owner's sign-in).

/// The game's universe, and what a private server of it costs a month (Robux; 0: free), or None when it sells none.
pub fn ps_price(place: i64) -> Result<(i64, Option<i64>), String> {
    let universe = int(&get(&format!("https://apis.roblox.com/universes/v1/places/{place}/universe"), None)?, "universeId");
    let d = get(&format!("https://apis.roblox.com/private-servers-api/Universe-Private-Server-Settings?universeId={universe}"), None)?;
    let p = d.get("privateServerData").cloned().unwrap_or_default();
    Ok((universe, (p.get("isAvailable").and_then(Value::as_bool) == Some(true)).then(|| int(&p, "price"))))
}

/// Buys a private server of this game for the account: `price` is what was shown, so Roblox refuses if it changed.
pub fn ps_create(cookie: &str, universe: i64, name: &str, price: i64) -> Result<(), String> {
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_PS").is_ok() {
        return Ok(());
    }
    post(
        &format!("https://games.roblox.com/v1/games/vip-servers/{universe}"),
        &serde_json::json!({ "name": name, "expectedPrice": price, "isPurchaseConfirmed": true }),
        Some(cookie),
    )
    .map(|_| ())
}

/// A private server as its Configure page shows it to its owner.
#[derive(Clone, Debug, Default)]
pub struct PsInfo {
    pub active: bool,
    /// Its invite link (empty: none made yet).
    pub link: String,
    /// The subscription renews by itself; when it ends or renews.
    pub renews: bool,
    pub expires: String,
}

fn ps_info(d: &Value) -> PsInfo {
    let sub = d.get("subscription").cloned().unwrap_or_default();
    PsInfo {
        active: d.get("active").and_then(Value::as_bool).unwrap_or(false),
        link: text(d, "link"),
        renews: sub.get("active").and_then(Value::as_bool).unwrap_or(false),
        expires: text(&sub, "expirationDate"),
    }
}

pub fn ps_details(cookie: &str, id: i64) -> Result<PsInfo, String> {
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_PS").is_ok() {
        return Ok(PsInfo { active: true, link: "https://www.roblox.com/share?code=4f1c0e7d2a&type=Server".into(), renews: true, expires: "2026-12-04T10:00:00Z".into() });
    }
    get(&format!("https://games.roblox.com/v1/vip-servers/{id}"), Some(cookie)).map(|d| ps_info(&d))
}

/// Changes a private server: its name, whether it runs, a new invite link (`body` as Roblox takes it).
pub fn ps_update(cookie: &str, id: i64, body: Value) -> Result<PsInfo, String> {
    send("PATCH", &format!("https://games.roblox.com/v1/vip-servers/{id}"), &body, Some(cookie)).map(|d| ps_info(&d))
}

/// Turns a private server's renewal on or off.
pub fn ps_renew(cookie: &str, id: i64, on: bool) -> Result<(), String> {
    send_text("PATCH", &format!("https://games.roblox.com/v1/vip-servers/{id}/subscription"), &serde_json::json!({ "active": on }), Some(cookie)).map(|_| ())
}

// ───────────────────────── trades: make one, counter one ─────────────────────────
// Roblox's trade window (trades v2, shapes as Roblox's OpenAPI gives them through RoZod's tradesv2.ts, read
// 2026-11-21): each side's tradable collectibles, whether the two can trade, and send or counter with the item
// instances each side puts in.

/// One copy of a collectible a person can put in a trade.
#[derive(Clone, Debug, Default)]
pub struct Tradable {
    pub instance: String,
    pub asset: i64,
    pub name: String,
    pub rap: i64,
    pub serial: i64,
    /// On hold (just bought or traded): Roblox doesn't let it be traded yet.
    pub hold: bool,
    pub pic: String,
}

/// What this person can trade, most valuable first (up to 200 copies).
pub fn tradables(cookie: &str, user: i64) -> Result<Vec<Tradable>, String> {
    let mut out: Vec<Tradable> = Vec::new();
    #[cfg(feature = "shot")]
    // BLOXKEEP_SHOT_COMPOSE=them[,pick]: a hidden shot's trade window with that person, both sides made up here.
    if let Ok(v) = std::env::var("BLOXKEEP_SHOT_COMPOSE") {
        let mine = v.split(',').next().and_then(|x| x.parse::<i64>().ok()) != Some(user);
        let made: &[(i64, &str, i64, i64, bool)] = if mine {
            &[(1365767, "Valkyrie Helm", 300161, 412, false), (1031429, "Domino Crown", 1180000, 77, false), (16630147, "Bluesteel Swordpack", 9200, 1630, true), (1191125008, "Dark Lord of SQL", 54000, 9, false)]
        } else {
            &[(21070012, "Dominus Empyreus", 6100000, 18, false), (1029025, "The Classic ROBLOX Fedora", 64000, 2201, false), (20573078, "Shaggy", 39000, 902, false)]
        };
        out = made.iter().map(|&(asset, name, rap, serial, hold)| Tradable { instance: format!("i{asset}"), asset, name: name.into(), rap, serial, hold, pic: String::new() }).collect();
    }
    #[cfg(feature = "shot")]
    let shot = std::env::var("BLOXKEEP_SHOT_COMPOSE").is_ok();
    #[cfg(not(feature = "shot"))]
    let shot = false;
    let mut cursor = String::new();
    while !shot && out.len() < 200 {
        let mut url = format!("https://trades.roblox.com/v2/users/{user}/tradableItems?limit=50&sortOrder=Desc");
        if !cursor.is_empty() {
            url += &format!("&cursor={}", enc(&cursor));
        }
        let d = get(&url, Some(cookie))?;
        for item in d.get("items").and_then(Value::as_array).into_iter().flatten() {
            let asset = item.pointer("/itemTarget/targetId").and_then(Value::as_str).and_then(|t| t.parse().ok()).unwrap_or(0);
            for i in item.get("instances").and_then(Value::as_array).into_iter().flatten() {
                out.push(Tradable {
                    instance: text(i, "collectibleItemInstanceId"),
                    asset,
                    name: [text(i, "itemName"), text(item, "itemName")].into_iter().find(|n| !n.is_empty()).unwrap_or_default(),
                    rap: [int(i, "recentAveragePrice"), int(item, "recentAveragePrice")].into_iter().max().unwrap_or(0),
                    serial: int(i, "serialNumber"),
                    hold: i.get("isOnHold").and_then(Value::as_bool).unwrap_or(false),
                    pic: String::new(),
                });
            }
        }
        cursor = text(&d, "nextPageCursor");
        if cursor.is_empty() {
            break;
        }
    }
    out.retain(|t| !t.instance.is_empty());
    out.sort_by(|a, b| b.rap.cmp(&a.rap));
    let assets: Vec<i64> = out.iter().map(|t| t.asset).filter(|a| *a > 0).collect();
    let pics = thumbs("assets?size=150x150&assetIds=", &assets);
    for t in &mut out {
        t.pic = pics.get(&t.asset).cloned().unwrap_or_default();
    }
    Ok(out)
}

/// Whether the signed-in account and this person can trade (Roblox's reason when not: its own word for it).
pub fn can_trade_with(cookie: &str, user: i64) -> Result<(bool, String), String> {
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_COMPOSE").is_ok() {
        return Ok((true, String::new()));
    }
    let d = get(&format!("https://trades.roblox.com/v2/users/{user}/can-trade-with"), Some(cookie))?;
    Ok((d.get("canTrade").and_then(Value::as_bool).unwrap_or(false), text(&d, "mutualTradeEligibility")))
}

/// Sends a trade (or, with `counter`, counters that one): what the account puts in and what it asks for, each as
/// item instances and Robux. Roblox's new trade's id.
pub fn trade_send(cookie: &str, me: i64, them: i64, give: (Vec<String>, i64), get_back: (Vec<String>, i64), counter: Option<i64>) -> Result<i64, String> {
    let body = serde_json::json!({
        "senderOffer": { "userId": me, "robux": give.1, "collectibleItemInstanceIds": give.0 },
        "recipientOffer": { "userId": them, "robux": get_back.1, "collectibleItemInstanceIds": get_back.0 },
    });
    let url = match counter {
        Some(id) => format!("https://trades.roblox.com/v2/trades/{id}/counter"),
        None => "https://trades.roblox.com/v2/trades/send".to_string(),
    };
    post(&url, &body, Some(cookie)).map(|d| int(&d, "tradeId"))
}

#[cfg(test)]
mod names_tests {
    use super::*;

    #[test]
    fn a_profiles_answer_gives_names_and_leaves_out_ids_nobody_has() {
        let d = serde_json::json!({ "profileDetails": [
            { "userId": 1, "names": { "username": "Roblox", "displayName": "Roblox", "combinedName": "Roblox" } },
            { "userId": 7, "names": { "username": "seven", "displayName": "Seven Up" } },
            { "userId": 8, "names": { "username": "eight", "displayName": null } },
            { "userId": 99999999999i64, "names": { "username": null, "displayName": null } },
            { "userId": 5 }
        ]});
        let mut out = HashMap::new();
        put_profile_names(&mut out, &d);
        assert_eq!(out.get(&1), Some(&("Roblox".to_string(), "Roblox".to_string())));
        assert_eq!(out.get(&7), Some(&("seven".to_string(), "Seven Up".to_string())));
        assert_eq!(out.get(&8), Some(&("eight".to_string(), "eight".to_string())), "no display name shows the name");
        assert!(!out.contains_key(&99999999999), "an id nobody has stays unnamed, for the fallback");
        assert!(!out.contains_key(&5));
        assert_eq!(out.len(), 3);
    }

    /// Live: 1,200 people at once, twice the burst a Roblox tab asks at start, then again right away; every one
    /// named the first time is named the second (users.roblox.com lost 8 of 12 asks of such a burst).
    #[test]
    #[ignore]
    fn twelve_hundred_people_are_named_twice_in_a_row() {
        let ids: Vec<i64> = (20_000_000..20_001_200).collect();
        let first = names(&ids);
        let again = names(&ids);
        eprintln!("named {} then {} of {}", first.len(), again.len(), ids.len());
        assert!(first.len() > 1000, "named {}", first.len());
        assert_eq!(first.len(), again.len());
    }
}
