// The Roblox web layer (bk-base's roblox_web.rs) both the core and the interface's Roblox client (roblox.rs) send through:
// the headers a request carries, Roblox's CSRF handshake, a renewed sign-in cookie, what each caller does with a 429 or a
// 5xx (its own policy, not the layer's), the VNG host, the body caps. Roblox here is a stand-in answering in this process
// (roblox_api::STAND_IN); the wire itself (the Cookie header as sent, the caps, redirects) is checked against a server on
// 127.0.0.1. No sign-in is real and nothing leaves this PC.
use std::{
    collections::VecDeque,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use super::Checks;
use crate::core::{
    base::Cancel,
    roblox_api::{self, HttpRequest, HttpResponse},
};

/// What a request that reached Roblox's stand-in carried.
#[derive(Clone, Debug)]
struct Seen {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: String,
    like_client: bool,
    /// The interface's calls only (the layer's `cookie_tail`, `agent`): None / false on every core call.
    tail: Option<String>,
    own_agent: bool,
}

impl Seen {
    fn header(&self, name: &str) -> Option<String> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone())
    }
    fn host(&self) -> String {
        self.url.trim_start_matches("https://").split('/').next().unwrap_or("").to_string()
    }
}

fn answer(status: u16, headers: &[(&str, &str)], body: &str) -> HttpResponse {
    HttpResponse { status, headers: headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(), body: body.as_bytes().to_vec() }
}

fn csrf_refusal(token: &str) -> HttpResponse {
    answer(403, &[("x-csrf-token", token)], r#"{"errors":[{"code":0,"message":"Token Validation Failed"}]}"#)
}

/// Roblox answers each request with the next of `answers` ({} with 200 when they are used up); every request is kept.
fn script(answers: Vec<HttpResponse>) -> Arc<Mutex<Vec<Seen>>> {
    let seen: Arc<Mutex<Vec<Seen>>> = Arc::new(Mutex::new(Vec::new()));
    let left = Arc::new(Mutex::new(VecDeque::from(answers)));
    let (log, queue) = (seen.clone(), left);
    *roblox_api::STAND_IN.write().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(move |req: &HttpRequest| {
        log.lock().unwrap().push(Seen {
            method: req.method.to_string(),
            url: req.url.clone(),
            headers: req.headers.clone(),
            body: req.body.as_ref().map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default(),
            like_client: req.like_roblox_client,
            tail: tail_of(req),
            own_agent: agent_of(req),
        });
        Ok(queue.lock().unwrap().pop_front().unwrap_or_else(|| answer(200, &[], "{}")))
    }));
    seen
}

fn taken(seen: &Arc<Mutex<Vec<Seen>>>) -> Vec<Seen> {
    seen.lock().unwrap().clone()
}

fn forget_tokens() {
    roblox_api::CSRF_TOKENS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

fn drain_renewals() {
    while roblox_api::try_take_renewed_cookie().is_some() {}
}

const CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";
const ACCEPT: &str = "application/json, text/plain, */*";

// ---- what the core's own calls do: the same on every build of the layer ----

fn core_side(c: &mut Checks) {
    let ct = Cancel::new();
    forget_tokens();
    drain_renewals();

    // A signed-in read of the core's: its headers, its cookie alone, no Origin.
    let seen = script(vec![answer(200, &[], r#"{"id":7,"name":"n","displayName":"d"}"#)]);
    let user = roblox_api::get_authenticated_user("core-ck", "", &ct);
    let s = taken(&seen);
    c.check("core read: one request, to users.roblox.com", s.len() == 1 && s[0].url == "https://users.roblox.com/v1/users/authenticated", &s);
    c.check("core read: User-Agent is Chrome 141's", s.first().and_then(|r| r.header("User-Agent")).as_deref() == Some(CHROME), &s);
    c.check("core read: Accept is the core's", s.first().and_then(|r| r.header("Accept")).as_deref() == Some(ACCEPT), &s);
    c.check("core read: the Cookie is the sign-in alone (no browser tracker)", s.first().and_then(|r| r.header("Cookie")).as_deref() == Some(".ROBLOSECURITY=core-ck"), &s);
    c.check("core read: no Origin, no Referer", s.first().is_some_and(|r| r.header("Origin").is_none() && r.header("Referer").is_none()), &s);
    c.check("core read: answered", user.is_ok_and(|u| u.is_some_and(|u| u.id == 7)), "user");

    // The same on Roblox VNG's hosts.
    let seen = script(vec![answer(200, &[], r#"{"id":7,"name":"n","displayName":"d"}"#)]);
    let _ = roblox_api::get_authenticated_user("core-vng", "vng", &ct);
    let s = taken(&seen);
    c.check("core read, VNG: goes to users.robloxapp.vnggames.com", s.first().map(|r| r.host()).as_deref() == Some("users.robloxapp.vnggames.com"), &s);
    c.check("core read, VNG: the Cookie is still the sign-in alone", s.first().and_then(|r| r.header("Cookie")).as_deref() == Some(".ROBLOSECURITY=core-vng"), &s);

    // A core write with the CSRF handshake (presence is asked as a POST).
    forget_tokens();
    let seen = script(vec![csrf_refusal("core-tok"), answer(200, &[], r#"{"userPresences":[]}"#)]);
    let _ = roblox_api::get_presence(Some("core-ck"), &[7], "", &ct);
    let s = taken(&seen);
    c.check(
        "core write: a CSRF refusal is asked again once, with the token Roblox gave",
        s.len() == 2 && s[0].header("x-csrf-token").is_none() && s[1].header("x-csrf-token").as_deref() == Some("core-tok"),
        &s,
    );
    c.check(
        "core write: Origin and Referer are roblox.com's, the body JSON with a charset",
        s.first().is_some_and(|r| {
            r.header("Origin").as_deref() == Some("https://www.roblox.com")
                && r.header("Referer").as_deref() == Some("https://www.roblox.com/")
                && r.header("Content-Type").as_deref() == Some("application/json; charset=utf-8")
        }),
        &s,
    );
    c.check("core write: the Cookie is the sign-in alone", s.iter().all(|r| r.header("Cookie").as_deref() == Some(".ROBLOSECURITY=core-ck")), &s);
    c.check("core calls: no browser tracker, the core's own agent, on every request", taken(&seen).iter().all(|r| r.tail.is_none() && !r.own_agent), taken(&seen));

    // A renewed cookie in a core read's answer is kept for the app to save.
    drain_renewals();
    let set = ".ROBLOSECURITY=core-new; domain=.roblox.com; path=/; secure; httponly";
    let _seen = script(vec![answer(200, &[("Set-Cookie", set)], r#"{"id":7,"name":"n","displayName":"d"}"#)]);
    let _ = roblox_api::get_authenticated_user("core-old", "", &ct);
    let renewed = roblox_api::try_take_renewed_cookie();
    c.check(
        "core read: a renewed .ROBLOSECURITY in Set-Cookie is queued (sent, renewed, Roblox)",
        renewed.as_ref().is_some_and(|r| r.sent == "core-old" && r.renewed == "core-new" && r.realm.is_empty()),
        renewed.map(|r| (r.sent, r.renewed, r.realm)),
    );
    c.check("core read: and only once", roblox_api::try_take_renewed_cookie().is_none(), "queue");

    *roblox_api::STAND_IN.write().unwrap_or_else(|e| e.into_inner()) = None;
}

// ---- the interface's calls through the layer, and the wire ----
// (UNIFY-ONLY BELOW: the layer's `cookie_tail` and `agent`, and the interface's own calls, are in the build after the union.)

fn tail_of(req: &HttpRequest) -> Option<String> {
    req.cookie_tail.clone()
}

fn agent_of(req: &HttpRequest) -> bool {
    req.agent.is_some()
}

/// The interface's Roblox client (roblox.rs), asked through public calls: is_blocked (a signed-in read), set_blocked (a
/// signed-in write), following (a read the API takes as a POST), universe_of (a read with no sign-in).
fn ui_side(c: &mut Checks) {
    use crate::roblox;
    forget_tokens();
    drain_renewals();
    let tracker = "RBXEventTrackerV2=&browserid=";

    // Headers: the core's, with the browser tracker after the sign-in, on the interface's own agent.
    let seen = script(vec![answer(200, &[], "false")]);
    let first = roblox::is_blocked("ui-ck", 5);
    let s = taken(&seen);
    c.check("ui read: one request, to apis.roblox.com", s.len() == 1 && s[0].url == "https://apis.roblox.com/user-blocking-api/v1/users/5/is-blocked", &s);
    c.check("ui read: answered false", first == Ok(false), &first);
    c.check("ui read: User-Agent is Chrome 141's (the core's)", s.first().and_then(|r| r.header("User-Agent")).as_deref() == Some(CHROME), &s);
    c.check("ui read: Accept is the core's", s.first().and_then(|r| r.header("Accept")).as_deref() == Some(ACCEPT), &s);
    c.check("ui read: no Origin", s.first().is_some_and(|r| r.header("Origin").is_none()), &s);
    c.check(
        "ui read: the Cookie is the sign-in; the tracker rides after it (joined on the wire)",
        s.first().is_some_and(|r| r.header("Cookie").as_deref() == Some(".ROBLOSECURITY=ui-ck") && r.tail.as_deref().is_some_and(|x| x.starts_with(tracker))),
        &s,
    );
    c.check("ui read: on the interface's own agent", s.first().is_some_and(|r| r.own_agent && !r.like_client), &s);
    let one_id = s.first().and_then(|r| r.tail.clone());
    let seen = script(vec![]);
    let _ = roblox::is_blocked("ui-ck-2", 5);
    let again = taken(&seen).first().and_then(|r| r.tail.clone());
    c.check("ui read: one tracker id for the whole run", again == one_id && one_id.is_some(), (&one_id, &again));

    // No sign-in: no Cookie at all, no tracker.
    let seen = script(vec![answer(200, &[], r#"{"universeId":9}"#)]);
    let _ = roblox::universe_of(1234);
    let s = taken(&seen);
    c.check("ui read, signed out: no Cookie header", s.first().is_some_and(|r| r.header("Cookie").is_none()), &s);
    c.check("ui read, signed out: the same core headers", s.first().is_some_and(|r| r.header("User-Agent").as_deref() == Some(CHROME) && r.header("Accept").as_deref() == Some(ACCEPT)), &s);
    c.check("ui read, signed out: no tracker", s.first().is_some_and(|r| r.tail.is_none()), &s);

    // A write: Origin and Referer, the JSON body with a charset, the tracker.
    forget_tokens();
    let seen = script(vec![]);
    let wrote = roblox::set_blocked("ui-ck", 5, true);
    let s = taken(&seen);
    c.check("ui write: sent as POST with the JSON body", wrote.is_ok() && s.len() == 1 && s[0].method == "POST" && s[0].body == "{}", (&wrote, &s));
    c.check(
        "ui write: Origin, Referer and Content-Type are the core's",
        s.first().is_some_and(|r| {
            r.header("Origin").as_deref() == Some("https://www.roblox.com")
                && r.header("Referer").as_deref() == Some("https://www.roblox.com/")
                && r.header("Content-Type").as_deref() == Some("application/json; charset=utf-8")
        }),
        &s,
    );
    c.check("ui write: the Cookie is the sign-in; the tracker rides after it", s.first().is_some_and(|r| r.header("Cookie").as_deref() == Some(".ROBLOSECURITY=ui-ck") && r.tail.as_deref().is_some_and(|x| x.starts_with(tracker))), &s);

    // CSRF: the core's protocol. A refusal is asked again once; the token is kept and goes with the next call up front.
    forget_tokens();
    let seen = script(vec![csrf_refusal("tok-1"), answer(200, &[], "{}")]);
    let r = roblox::set_blocked("ui-ck", 5, true);
    let s = taken(&seen);
    c.check("ui csrf: refusal then success: two requests, the second with the token", r.is_ok() && s.len() == 2 && s[0].header("x-csrf-token").is_none() && s[1].header("x-csrf-token").as_deref() == Some("tok-1"), (&r, &s));
    let seen = script(vec![]);
    let r = roblox::set_blocked("ui-ck", 5, false);
    let s = taken(&seen);
    c.check("ui csrf: the next call sends the token up front, one request", r.is_ok() && s.len() == 1 && s[0].header("x-csrf-token").as_deref() == Some("tok-1"), (&r, &s));
    let seen = script(vec![csrf_refusal("tok-2"), answer(200, &[], "{}")]);
    let r = roblox::set_blocked("ui-ck", 5, false);
    let s = taken(&seen);
    c.check("ui csrf: a stale token is replaced: refusal, asked again with the new one", r.is_ok() && s.len() == 2 && s[1].header("x-csrf-token").as_deref() == Some("tok-2"), (&r, &s));
    // Refusals that are not CSRF's are never asked again.
    forget_tokens();
    let seen = script(vec![answer(403, &[("x-csrf-token", "t"), ("rblx-challenge-id", "c-1")], r#"{"errors":[{"code":0,"message":"Token Validation Failed"}]}"#)]);
    let r = roblox::set_blocked("ui-ck", 5, true);
    c.check("ui csrf: a 403 with a challenge id is not asked again", r == Err("Roblox 403".to_string()) && taken(&seen).len() == 1, (&r, taken(&seen).len()));
    let seen = script(vec![answer(403, &[("x-csrf-token", "t")], r#"{"errors":[{"code":4,"message":"Forbidden"}]}"#)]);
    let r = roblox::set_blocked("ui-ck", 5, true);
    c.check("ui csrf: a 403 with an error code is not asked again", r == Err("Roblox 403".to_string()) && taken(&seen).len() == 1, (&r, taken(&seen).len()));
    forget_tokens();
    let _ = script(vec![csrf_refusal("tok-3")]);
    let _ = roblox::set_blocked("ui-ck", 5, true);
    let seen = script(vec![answer(403, &[("x-csrf-token", "tok-4")], r#"{"errors":[{"code":0,"message":"Forbidden"}]}"#)]);
    let r = roblox::set_blocked("ui-ck", 5, true);
    c.check("ui csrf: with a token sent, a 403 that does not say the token failed is not asked again", r == Err("Roblox 403".to_string()) && taken(&seen).len() == 1, (&r, taken(&seen).len()));
    forget_tokens();

    // A read the API takes as a POST goes the same way (anonymous: the token is shared per Roblox, not per account).
    let seen = script(vec![csrf_refusal("tok-5"), answer(200, &[], r#"{"followings":[{"userId":5,"isFollowing":true}]}"#)]);
    let r = roblox::following("ui-ck", 5);
    let s = taken(&seen);
    c.check("ui read-as-POST: refusal then success, the answer read", r == Ok(true) && s.len() == 2 && s[1].header("x-csrf-token").as_deref() == Some("tok-5"), (&r, &s));
    forget_tokens();

    // Renewed cookies: captured as the core's are, from the interface's calls too.
    drain_renewals();
    let set = ".ROBLOSECURITY=ui-new; domain=.roblox.com; path=/; secure; httponly";
    let _ = script(vec![answer(200, &[("Set-Cookie", set)], "false")]);
    let _ = roblox::is_blocked("ui-old", 5);
    let renewed = roblox_api::try_take_renewed_cookie();
    c.check(
        "ui read: a renewed .ROBLOSECURITY is queued as the core's is (sent, renewed, Roblox)",
        renewed.as_ref().is_some_and(|r| r.sent == "ui-old" && r.renewed == "ui-new" && r.realm.is_empty()),
        renewed.map(|r| (r.sent, r.renewed, r.realm)),
    );
    let _ = script(vec![answer(200, &[("Set-Cookie", ".ROBLOSECURITY=ui-new2; path=/")], "{}")]);
    let _ = roblox::set_blocked("ui-old2", 5, true);
    let renewed = roblox_api::try_take_renewed_cookie();
    c.check("ui write: a renewed cookie is queued too", renewed.as_ref().is_some_and(|r| r.sent == "ui-old2" && r.renewed == "ui-new2"), renewed.map(|r| (r.sent, r.renewed)));
    let _ = script(vec![answer(200, &[("Set-Cookie", ".ROBLOSECURITY=ui-same; path=/")], "false")]);
    let _ = roblox::is_blocked("ui-same", 5);
    c.check("ui read: the same cookie back is no renewal", roblox_api::try_take_renewed_cookie().is_none(), "queue");
    let _ = script(vec![answer(200, &[("Set-Cookie", ".ROBLOSECURITY=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/")], "false")]);
    let _ = roblox::is_blocked("ui-out", 5);
    c.check("ui read: a deleted cookie (signing out) is no renewal", roblox_api::try_take_renewed_cookie().is_none(), "queue");

    // Roblox VNG: a marked sign-in goes to VNG's hosts; one that is not marked stays on roblox.com.
    roblox::vng::mark("ui-vng");
    let seen = script(vec![answer(200, &[("Set-Cookie", ".ROBLOSECURITY=ui-vng-new; path=/")], "false")]);
    let _ = roblox::is_blocked("ui-vng", 5);
    let s = taken(&seen);
    c.check("ui VNG read: goes to apis.robloxapp.vnggames.com", s.first().map(|r| r.host()).as_deref() == Some("apis.robloxapp.vnggames.com"), &s);
    let renewed = roblox_api::try_take_renewed_cookie();
    c.check("ui VNG read: its renewed cookie is VNG's", renewed.as_ref().is_some_and(|r| r.realm == "vng" && r.renewed == "ui-vng-new"), renewed.map(|r| (r.sent, r.realm)));
    let seen = script(vec![]);
    let _ = roblox::set_blocked("ui-vng", 5, true);
    let s = taken(&seen);
    c.check(
        "ui VNG write: to VNG's host, Origin and Referer VNG's",
        s.first().is_some_and(|r| r.host() == "apis.robloxapp.vnggames.com" && r.header("Origin").as_deref() == Some("https://www.robloxapp.vnggames.com") && r.header("Referer").as_deref() == Some("https://www.robloxapp.vnggames.com/")),
        &s,
    );
    c.check("ui VNG: the tracker still rides after the sign-in", s.first().is_some_and(|r| r.tail.as_deref().is_some_and(|x| x.starts_with(tracker))), &s);
    let seen = script(vec![]);
    let _ = roblox::is_blocked("ui-global", 5);
    c.check("ui read, not marked: stays on apis.roblox.com", taken(&seen).first().map(|r| r.host()).as_deref() == Some("apis.roblox.com"), taken(&seen));
    let seen = script(vec![]);
    let _ = roblox::universe_of(77);
    c.check("ui read, signed out: stays on apis.roblox.com", taken(&seen).first().map(|r| r.host()).as_deref() == Some("apis.roblox.com"), taken(&seen));

    // A damaged sign-in never goes out (the layer's check), said as a sign-in to redo.
    let seen = script(vec![]);
    let r = roblox::is_blocked("damaged cookie with spaces", 5);
    c.check("ui read: a damaged cookie sends nothing and fails in words", r.is_err() && taken(&seen).is_empty(), (&r, taken(&seen).len()));

    // The caller's own policy on 5xx and 429 (roblox.rs), not the layer's.
    let seen = script(vec![answer(503, &[], "{}"), answer(200, &[], "true")]);
    let r = roblox::is_blocked("ui-ck", 5);
    c.check("ui read: a 503 is asked once more", r == Ok(true) && taken(&seen).len() == 2, (&r, taken(&seen).len()));
    let seen = script(vec![answer(502, &[], "{}"), answer(504, &[], "{}"), answer(200, &[], "true")]);
    let r = roblox::is_blocked("ui-ck", 5);
    c.check("ui read: only once more, then the failure is shown", r == Err("Roblox 504".to_string()) && taken(&seen).len() == 2, (&r, taken(&seen).len()));
    let seen = script(vec![answer(400, &[], "{}"), answer(200, &[], "true")]);
    let r = roblox::is_blocked("ui-ck", 5);
    c.check("ui read: a 400 is not asked again", r == Err("Roblox 400".to_string()) && taken(&seen).len() == 1, (&r, taken(&seen).len()));
    let seen = script(vec![answer(503, &[], "{}"), answer(200, &[], "{}")]);
    let r = roblox::set_blocked("ui-ck", 5, true);
    c.check("ui write: a 503 is not asked again", r == Err("Roblox 503".to_string()) && taken(&seen).len() == 1, (&r, taken(&seen).len()));
    let seen = script(vec![answer(503, &[], "{}"), answer(200, &[], r#"{"followings":[]}"#)]);
    let r = roblox::following("ui-ck", 5);
    c.check("ui read-as-POST: a 503 is asked once more", r == Ok(false) && taken(&seen).len() == 2, (&r, taken(&seen).len()));
    let seen = script(vec![answer(429, &[("x-ratelimit-reset", "1"), ("Retry-After", "30")], "{}"), answer(200, &[], "true")]);
    let t = Instant::now();
    let r = roblox::is_blocked("ui-ck", 5);
    let waited = t.elapsed();
    c.check(
        "ui read: a 429 waits x-ratelimit-reset (1 s, not Retry-After's 30) and asks again",
        r == Ok(true) && taken(&seen).len() == 2 && waited >= Duration::from_millis(900) && waited < Duration::from_secs(6),
        (&r, taken(&seen).len(), waited),
    );
    let seen = script(vec![answer(429, &[("Retry-After", "1")], "{}"), answer(200, &[], "true")]);
    let t = Instant::now();
    let r = roblox::is_blocked("ui-ck", 5);
    let waited = t.elapsed();
    c.check("ui read: a 429 with only Retry-After waits that", r == Ok(true) && taken(&seen).len() == 2 && waited >= Duration::from_millis(900) && waited < Duration::from_secs(6), (&r, taken(&seen).len(), waited));
    let seen = script((0..6).map(|_| answer(429, &[("x-ratelimit-reset", "1")], "{}")).collect());
    let r = roblox::is_blocked("ui-ck", 5);
    c.check("ui read: 429s are asked 4 times in all, then shown", r == Err("Roblox 429".to_string()) && taken(&seen).len() == 4, (&r, taken(&seen).len()));
    let _ = script(vec![]);
    let _ = roblox::is_blocked("ui-ck", 5);
    let seen = script(vec![answer(429, &[("x-ratelimit-reset", "1")], "{}"), answer(200, &[], "{}")]);
    let r = roblox::set_blocked("ui-ck", 5, true);
    c.check("ui write: a 429 is not asked again", r == Err("Roblox 429".to_string()) && taken(&seen).len() == 1, (&r, taken(&seen).len()));
    let _ = script(vec![]);
    let _ = roblox::is_blocked("ui-ck", 5);

    // Nothing answers: said as unreachable, not as a refusal.
    *roblox_api::STAND_IN.write().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(|_| Err(roblox_api::fail_of(roblox_api::HTTP_REQUEST_EXCEPTION, "no way in the checks"))));
    let r = roblox::is_blocked("ui-ck", 5);
    c.check("ui read: no answer is 'Roblox can't be reached'", r == Err(crate::net::UNREACHABLE.to_string()), &r);
    *roblox_api::STAND_IN.write().unwrap_or_else(|e| e.into_inner()) = None;
}

// ---- the wire: a server on 127.0.0.1 ----

/// A server that answers each connection with the next of `answers` (raw HTTP), keeping what it was sent.
fn serve(answers: Vec<Vec<u8>>) -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("addr").port();
    let got: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let keep = got.clone();
    std::thread::spawn(move || {
        for answer in answers {
            let Ok((mut s, _)) = listener.accept() else { return };
            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
            keep.lock().unwrap().push(read_head(&mut s));
            let _ = s.write_all(&answer);
            let _ = s.flush();
        }
    });
    (port, got)
}

fn read_head(s: &mut TcpStream) -> String {
    let mut buf = Vec::new();
    let mut one = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        match s.read(&mut one) {
            Ok(1) => buf.push(one[0]),
            _ => break,
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

fn raw(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body);
    out
}

fn wire(c: &mut Checks) {
    *roblox_api::STAND_IN.write().unwrap_or_else(|e| e.into_inner()) = None;
    let ct = Cancel::new();

    // The Cookie header as it leaves: the sign-in alone for the core's request; with the tracker after it for the interface's.
    let (port, got) = serve(vec![raw("200 OK", "", b"{}"), raw("200 OK", "", b"{}")]);
    let mut req = roblox_api::request("GET", &format!("http://127.0.0.1:{port}/a"), Some("wire-ck"), false, roblox_api::realm::GLOBAL);
    let r1 = roblox_api::send(&req, &ct);
    req.cookie_tail = Some("RBXEventTrackerV2=&browserid=42".to_string());
    let (port2, got2) = serve(vec![raw("200 OK", "", b"{}")]);
    req.url = format!("http://127.0.0.1:{port2}/b");
    let r2 = roblox_api::send(&req, &ct);
    let (h1, h2) = (got.lock().unwrap().join(""), got2.lock().unwrap().join(""));
    let line = |h: &str, name: &str| h.lines().find(|l| l.to_ascii_lowercase().starts_with(&format!("{name}:"))).map(|l| l[name.len() + 1..].trim().to_string());
    c.check("wire: both answered", r1.is_ok_and(|r| r.status == 200) && r2.is_ok_and(|r| r.status == 200), (&h1, &h2));
    c.check("wire, core's request: Cookie is the sign-in alone", line(&h1, "cookie").as_deref() == Some(".ROBLOSECURITY=wire-ck"), &h1);
    c.check("wire, with the tracker: Cookie is the sign-in, then the tracker, in one header", line(&h2, "cookie").as_deref() == Some(".ROBLOSECURITY=wire-ck; RBXEventTrackerV2=&browserid=42"), &h2);
    c.check("wire: one Cookie header only", h2.to_ascii_lowercase().matches("\r\ncookie:").count() == 1, &h2);
    c.check("wire: Chrome 141's User-Agent and the core's Accept", line(&h1, "user-agent").as_deref() == Some(CHROME) && line(&h1, "accept").as_deref() == Some(ACCEPT), &h1);
    drop(got);

    // The caps: the layer's own 64 MiB; a request's `max_body` instead.
    let big = vec![b'a'; 5000];
    let (port, _g) = serve(vec![raw("200 OK", "", &big), raw("200 OK", "", &big)]);
    let mut req = roblox_api::request("GET", &format!("http://127.0.0.1:{port}/cap"), None, false, roblox_api::realm::GLOBAL);
    let whole = roblox_api::send(&req, &ct).map(|r| r.body.len());
    req.max_body = Some(1000);
    let cut = roblox_api::send(&req, &ct).map(|r| r.body.len());
    c.check("wire: without max_body the whole answer is read", whole.as_ref().is_ok_and(|n| *n == 5000), &whole);
    c.check("wire: max_body cuts the answer", cut.as_ref().is_ok_and(|n| *n == 1000), &cut);
    let huge = vec![b'b'; 64 * 1024 * 1024 + 500];
    let (port, _g) = serve(vec![raw("200 OK", "", &huge)]);
    let req = roblox_api::request("GET", &format!("http://127.0.0.1:{port}/huge"), None, false, roblox_api::realm::GLOBAL);
    let r = roblox_api::send(&req, &ct).map(|r| r.body.len());
    c.check("wire: the layer's cap is 64 MiB", r.as_ref().is_ok_and(|n| *n == 64 * 1024 * 1024), r.map_err(|_| ()));
    drop(huge);

    // Redirects belong to the agent: the core's follows none; a request's own agent follows (the interface's).
    let (port, _g) = serve(vec![raw("302 Found", "Location: /next\r\n", b""), raw("200 OK", "", b"{}")]);
    let req = roblox_api::request("GET", &format!("http://127.0.0.1:{port}/go"), None, false, roblox_api::realm::GLOBAL);
    let r = roblox_api::send(&req, &ct).map(|r| r.status).map_err(|_| ());
    c.check("wire, core's agent: a redirect is not followed", r == Ok(302), &r);
    let (port, _g) = serve(vec![raw("302 Found", "Location: /next\r\n", b""), raw("200 OK", "", b"{}")]);
    let mut req = roblox_api::request("GET", &format!("http://127.0.0.1:{port}/go"), None, false, roblox_api::realm::GLOBAL);
    req.agent = Some(crate::net::builder_direct().redirects(5).build());
    let r = roblox_api::send(&req, &ct).map(|r| r.status).map_err(|_| ());
    c.check("wire, a request's own agent: its redirect rule is used", r == Ok(200), &r);

    // The layer never asks again by itself: a 503 and a 429 are the caller's to deal with.
    let (port, got) = serve(vec![raw("503 Service Unavailable", "", b"{}"), raw("200 OK", "", b"{}")]);
    let req = roblox_api::request("GET", &format!("http://127.0.0.1:{port}/down"), None, false, roblox_api::realm::GLOBAL);
    let r = roblox_api::send(&req, &ct).map(|r| r.status).map_err(|_| ());
    c.check("wire: a 503 comes back as it is, asked once", r == Ok(503) && got.lock().unwrap().len() == 1, (&r, got.lock().unwrap().len()));
}

pub async fn run(c: &mut Checks, _dir: &str) {
    core_side(c);
    ui_side(c);
    wire(c);
}
