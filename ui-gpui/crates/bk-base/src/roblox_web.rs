// The Roblox web layer both the core (core/roblox_api) and the interface (roblox.rs) stand on: a request with its headers,
// its answer, the way a request goes out and what comes back of it (a renewed sign-in cookie, Roblox's CSRF handshake).
// Moved here from core/roblox_api/mod.rs as it was; the core re-exports it, so its paths stay.
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, RwLock};
use std::time::Duration;

use serde_json::Value;

use crate::base::{Cancel, Fail, Res, Stamp};

/// Which Roblox an account signs in to. Roblox VNG (Vietnam) serves the same API under robloxapp.vnggames.com,
/// and its accounts only work there.
pub mod realm {
    pub const GLOBAL: &str = "";
    pub const VNG: &str = "vng";

    pub fn normalize(realm: Option<&str>) -> &'static str {
        if realm == Some(VNG) { VNG } else { GLOBAL }
    }

    /// The API host for a service, e.g. Api(Vng, "auth") = https://auth.robloxapp.vnggames.com.
    pub fn api(realm: &str, service: &str) -> String {
        if realm == VNG { format!("https://{service}.robloxapp.vnggames.com") } else { format!("https://{service}.roblox.com") }
    }

    pub fn website(realm: &str) -> &'static str {
        if realm == VNG { "https://www.robloxapp.vnggames.com" } else { "https://www.roblox.com" }
    }
}

/// A sign-in cookie Roblox replaced: `sent` went out, the answer set `renewed`. Both are secrets, so its Debug and
/// Display leave them out.
#[derive(Clone, PartialEq, Eq)]
pub struct RenewedCookie {
    pub realm: String,
    pub sent: String,
    pub renewed: String,
}

impl std::fmt::Display for RenewedCookie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RenewedCookie ({})", if self.realm == realm::VNG { "Roblox VNG" } else { "Roblox" })
    }
}

impl std::fmt::Debug for RenewedCookie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

/// C#'s RobloxApiException, field for field. It becomes a `Fail::Roblox` when it leaves this layer.
#[derive(Clone, Debug, Default)]
pub struct RobloxApiException {
    pub message: String,
    pub cookie_invalid: bool,
    /// Roblox refused a password sign-in (wrong password, a locked account…): that attempt can't go on, only start over.
    pub attempt_over: bool,
    /// Roblox answered 429: wait a little and try again.
    pub rate_limited: bool,
    /// With `rate_limited`: how long until Roblox takes requests again, when it said.
    pub retry_after: Option<Duration>,
    /// Roblox answered 5xx (down or busy): worth trying again later, unlike a refusal (400, 403).
    pub server_error: bool,
    /// Roblox wouldn't give the account a sign-in ticket (4xx, not 401/429): its roblox.com says why.
    pub sign_in_refused: bool,
    /// Roblox holds the account until a moderation notice (a warning, an ended ban) is accepted on roblox.com:
    /// HTTP 403, "User is moderated" (seen 2026-10-29 on the sign-in check for an account warned that day).
    pub moderated: bool,
}

impl RobloxApiException {
    pub fn new(message: impl Into<String>) -> RobloxApiException {
        RobloxApiException { message: message.into(), ..Default::default() }
    }
}

impl From<RobloxApiException> for Fail {
    fn from(e: RobloxApiException) -> Fail {
        Fail::Roblox {
            message: e.message,
            rate_limited: e.rate_limited,
            cookie_invalid: e.cookie_invalid,
            server_error: e.server_error,
            attempt_over: e.attempt_over,
            retry_after: e.retry_after,
            sign_in_refused: e.sign_in_refused,
            moderated: e.moderated,
        }
    }
}

// .NET's exception kinds, as the start of a `Fail::Other`'s text, so a `catch (HttpRequestException)` keeps its meaning.
pub const HTTP_REQUEST_EXCEPTION: &str = "HttpRequestException";
pub const TASK_CANCELED_EXCEPTION: &str = "TaskCanceledException";
pub const JSON_EXCEPTION: &str = "JsonException";
pub const KEY_NOT_FOUND_EXCEPTION: &str = "KeyNotFoundException";
pub const INVALID_OPERATION_EXCEPTION: &str = "InvalidOperationException";
pub const FORMAT_EXCEPTION: &str = "FormatException";
pub const ARGUMENT_EXCEPTION: &str = "ArgumentException";

/// A failure of one of .NET's exception kinds.
pub fn fail_of(kind: &str, text: impl std::fmt::Display) -> Fail {
    Fail::Other(format!("{kind}: {text}"))
}

/// Whether a failure is of that .NET exception kind (`Cancel::check`'s "cancelled" counts as a TaskCanceledException).
pub fn is_fail_kind(f: &Fail, kind: &str) -> bool {
    match f {
        Fail::Other(m) => (m.starts_with(kind) && m[kind.len()..].starts_with(':')) || (kind == TASK_CANCELED_EXCEPTION && m == "cancelled"),
        _ => false,
    }
}

/// The .NET type name of a failure, for logs ("RobloxApiException", "HttpRequestException", …).
pub fn fail_type_name(f: &Fail) -> String {
    match f {
        Fail::Roblox { .. } => "RobloxApiException".into(),
        Fail::User(_) => "UserError".into(),
        Fail::Other(m) if m == "cancelled" => TASK_CANCELED_EXCEPTION.into(),
        Fail::Other(m) => match m.split_once(':') {
            Some((kind, _)) if kind.ends_with("Exception") && !kind.contains(' ') => kind.into(),
            _ => "Exception".into(),
        },
    }
}

// ---- the request and answer, as HttpRequestMessage / HttpResponseMessage carried them ----

/// A request about to go out: the headers are set by hand, exactly as the C# did.
#[derive(Clone)]
pub struct HttpRequest {
    pub method: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    /// Sent the way Roblox's own client goes, not through Windows' proxy (net::builder_like_roblox_client): the sign-in
    /// ticket, which Roblox refuses when the client redeems it from another address.
    pub like_roblox_client: bool,
    /// The interface's calls (roblox.rs) only; the core's leave these None, and nothing changes for them. A cookie sent
    /// after the sign-in in the same Cookie header (the browser tracker roblox.com's own pages carry).
    pub cookie_tail: Option<String>,
    /// The agent that sends it, instead of the core's (the interface keeps its own: its redirects and connections).
    pub agent: Option<ureq::Agent>,
    /// The most of the answer read, instead of MAX_BODY.
    pub max_body: Option<u64>,
}

impl HttpRequest {
    pub fn new(method: &'static str, url: impl Into<String>) -> HttpRequest {
        HttpRequest { method, url: url.into(), headers: Vec::new(), body: None, like_roblox_client: false, cookie_tail: None, agent: None, max_body: None }
    }
    /// TryAddWithoutValidation.
    pub fn add_header(&mut self, name: &str, value: &str) {
        self.headers.push((name.to_string(), value.to_string()));
    }
    /// Every value of a header (names compared without case).
    pub fn headers_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.headers.iter().filter(move |(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    /// new StringContent(json, Encoding.UTF8, "application/json").
    pub fn set_json_body(&mut self, json: &str) {
        self.headers.retain(|(n, _)| !n.eq_ignore_ascii_case("Content-Type"));
        self.add_header("Content-Type", "application/json; charset=utf-8");
        self.body = Some(json.as_bytes().to_vec());
    }
}

/// An answer, its body read in full (as HttpClient buffers it).
#[derive(Clone, Default)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Header names and the body's size only: a Set-Cookie carries .ROBLOSECURITY, a body can carry tokens.
impl std::fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpResponse")
            .field("status", &self.status)
            .field("headers", &self.header_names())
            .field("body_len", &self.body.len())
            .finish()
    }
}

impl HttpResponse {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
    pub fn headers_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.headers.iter().filter(move |(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    /// The distinct header names, as they came.
    pub fn header_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for (n, _) in &self.headers {
            if !names.iter().any(|x| x.eq_ignore_ascii_case(n)) {
                names.push(n.clone());
            }
        }
        names
    }
    /// ReadAsStringAsync: the body as text (UTF-8, a byte order mark left out).
    pub fn text(&self) -> String {
        let bytes = self.body.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&self.body);
        String::from_utf8_lossy(bytes).into_owned()
    }
    /// Content.Headers.ContentType?.MediaType.
    pub fn media_type(&self) -> Option<String> {
        let ct = self.headers_named("Content-Type").next()?;
        Some(ct.split(';').next().unwrap_or("").trim().to_string())
    }
}

/// The checks' Roblox (Tests/Bloxkeep.Tests): when set, it answers every request instead of the network. The app never sets it.
pub type StandIn = Box<dyn Fn(&HttpRequest) -> Res<HttpResponse> + Send + Sync>;
pub static STAND_IN: RwLock<Option<StandIn>> = RwLock::new(None);

pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";
pub const COOKIE_NAME: &str = ".ROBLOSECURITY";
/// The most of an answer that is read (HttpClient's own buffer limit is 2 GB; no Roblox answer comes near this).
const MAX_BODY: u64 = 64 * 1024 * 1024;

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn http() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        // PORT: ureq has no PooledConnectionLifetime (5 minutes in the C#); idle connections are kept by its own pool rules.
        crate::net::builder()
            .redirects(0)
            .timeout(Duration::from_secs(20))
            .resolver(like_roblox_client)
            .build()
    })
}

/// http()'s agent, reaching the host as Roblox's client does (no Windows proxy). Made per call: one per launch.
fn http_like_roblox_client(url: &str) -> ureq::Agent {
    let host = url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
    crate::net::builder_like_roblox_client(&host)
        .redirects(0)
        .timeout(Duration::from_secs(20))
        .resolver(like_roblox_client)
        .build()
}

/// A host's addresses in the order Windows gives them, tried in that order, as Roblox's client (libcurl) tries them: a
/// sign-in ticket is bound to the address that asks for it, so it must leave the way the client's redeem will. IPv4
/// only, as before, made every launch fail on a network where Roblox is reached over IPv6 through NAT64 (a user's
/// error.log, 2026-11-22: Roblox's client redeemed at 64:ff9b::8074:7803 and got 403 every time, while the ticket was
/// asked at 128.116.120.3). Where roblox.com has no IPv6 address (most networks) both go over IPv4 still.
fn like_roblox_client(netloc: &str) -> std::io::Result<Vec<SocketAddr>> {
    Ok(netloc.to_socket_addrs()?.collect())
}

/// Where the last request sent the client's way went (send_on): error.log says it with the ticket.
pub static LAST_CLIENT_WAY: Mutex<Option<SocketAddr>> = Mutex::new(None);

/// One request on an agent, its answer read whole: any HTTP status is an answer; no answer is an HttpRequestException
/// (or a TaskCanceledException when it timed out), as HttpClient threw them.
pub fn send_on(agent: &ureq::Agent, req: &HttpRequest) -> Res<HttpResponse> {
    let mut r = agent.request(req.method, &req.url);
    for (name, value) in &req.headers {
        match &req.cookie_tail {
            Some(tail) if name.eq_ignore_ascii_case("Cookie") => r = r.set(name, &format!("{value}; {tail}")),
            _ => r = r.set(name, value),
        }
    }
    let result = match &req.body {
        Some(body) => r.send_bytes(body),
        None => r.call(),
    };
    let res = match result {
        Ok(res) | Err(ureq::Error::Status(_, res)) => {
            if req.like_roblox_client {
                *lock(&LAST_CLIENT_WAY) = Some(res.remote_addr());
            }
            res
        }
        Err(ureq::Error::Transport(t)) => {
            let text = t.to_string();
            let timed_out = t.kind() == ureq::ErrorKind::Io && (text.contains("timed out") || text.contains("timeout"));
            return Err(fail_of(if timed_out { TASK_CANCELED_EXCEPTION } else { HTTP_REQUEST_EXCEPTION }, text));
        }
    };
    let status = res.status();
    let mut headers = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for name in res.headers_names() {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    for name in &names {
        for value in res.all(name) {
            headers.push((name.clone(), value.to_string()));
        }
    }
    let mut body = Vec::new();
    res.into_reader().take(req.max_body.unwrap_or(MAX_BODY)).read_to_end(&mut body).map_err(|e| {
        if e.kind() == std::io::ErrorKind::TimedOut { fail_of(TASK_CANCELED_EXCEPTION, e) } else { fail_of(HTTP_REQUEST_EXCEPTION, e) }
    })?;
    Ok(HttpResponse { status, headers, body })
}

/// Cookies Roblox renewed, waiting for the app to save them (AppController.SignIns.cs). Roblox sends a new
/// .ROBLOSECURITY every few hours to days and months later refuses the one it replaced (devforum.roblox.com/t/4328913,
/// announced 2026-02-03, enforced from 2026-05-01).
static RENEWALS: Mutex<VecDeque<RenewedCookie>> = Mutex::new(VecDeque::new());

pub fn try_take_renewed_cookie() -> Option<RenewedCookie> {
    lock(&RENEWALS).pop_front()
}

pub fn renewed_cookies_waiting() -> bool {
    !lock(&RENEWALS).is_empty()
}

/// Every answer from Roblox passes here (C#'s CookieWatch): one to a request that carried a sign-in cookie may set a
/// new one.
#[track_caller]
pub fn send(req: &HttpRequest, ct: &Cancel) -> Res<HttpResponse> {
    let result = send_once(req, ct);
    if !ct.is_cancelled() {
        observed(req, &result);
    }
    result
}

/// A call Roblox rate-limited, failed on its side, or never answered, in error.log at most once a minute per address and
/// place: the method, the address (net::loggable_address) and the status or kind of failure. Never the answer's body or
/// the failure's text, which may carry a sign-in. Other refusals are said by the caller, which knows what they mean.
#[track_caller]
fn observed(req: &HttpRequest, result: &Res<HttpResponse>) {
    let what = match result {
        Ok(r) if r.status == 429 || r.status >= 500 => format!("returned {}", r.status),
        Err(e) if is_fail_kind(e, TASK_CANCELED_EXCEPTION) => "timed out".into(),
        Err(e @ Fail::Other(m)) if is_fail_kind(e, HTTP_REQUEST_EXCEPTION) => format!("got no answer ({})", crate::net::network_reason(m)),
        _ => return,
    };
    crate::hooks::warning_file(&format!("HTTP: {} {} {what}", req.method, crate::net::loggable_address(&req.url)));
}

fn send_once(req: &HttpRequest, ct: &Cancel) -> Res<HttpResponse> {
    if ct.is_cancelled() {
        return Err(fail_of(TASK_CANCELED_EXCEPTION, "The request was canceled."));
    }
    // A damaged saved cookie (it never signed in): said as a sign-in to redo, not as a network error.
    let named = format!("{COOKIE_NAME}=");
    if req.headers_named("Cookie").any(|c| c.strip_prefix(named.as_str()).is_some_and(|v| !cookie_text_valid(v))) {
        return Err(RobloxApiException { cookie_invalid: true, ..RobloxApiException::new(crate::hooks::translate("This account's saved sign-in is damaged — sign in to it again.")) }.into());
    }
    let res = {
        let stand_in = STAND_IN.read().unwrap_or_else(|e| e.into_inner());
        match stand_in.as_ref() {
            Some(answer) => answer(req)?,
            None if req.agent.is_some() => send_on(req.agent.as_ref().expect("checked"), req)?,
            None if req.like_roblox_client => send_on(&http_like_roblox_client(&req.url), req)?,
            None => send_on(http(), req)?,
        }
    };
    if let Some(renewed) = renewed_by(req, &res) {
        lock(&RENEWALS).push_back(renewed);
    }
    // PORT: a blocking request can't be called off half way as HttpClient's can; a call cancelled meanwhile fails here,
    // after its answer came (a renewed cookie in it is kept above).
    if ct.is_cancelled() {
        return Err(fail_of(TASK_CANCELED_EXCEPTION, "The request was canceled."));
    }
    Ok(res)
}

/// The cookie an answer sets in place of the request's; None when none went or came back, the same came back,
/// or the answer deletes it (signing out sets an empty one, expired in 1970).
pub fn renewed_by(req: &HttpRequest, res: &HttpResponse) -> Option<RenewedCookie> {
    let host = url::Url::parse(&req.url).ok()?.host_str()?.to_string();
    let set_cookies: Vec<&str> = res.headers_named("Set-Cookie").collect();
    if set_cookies.is_empty() {
        return None;
    }
    let carried = req.headers_named("Cookie").find(|c| c.contains(&format!("{COOKIE_NAME}=")))?;
    // Only Roblox's own hosts set its sign-in cookie (and every request here goes to them anyway).
    let realm = if ends_with_ci(&host, ".robloxapp.vnggames.com") {
        Some(realm::VNG)
    } else if ends_with_ci(&host, ".roblox.com") {
        Some(realm::GLOBAL)
    } else {
        None
    };
    let sent = normalize_cookie(carried);
    // The last one wins, as in a browser.
    let renewed = set_cookies.iter().filter_map(|h| sets_cookie(h)).last();
    match (realm, renewed) {
        (Some(realm), Some(renewed)) if !sent.is_empty() && renewed != sent => Some(RenewedCookie { realm: realm.into(), sent, renewed }),
        _ => None,
    }
}

/// The value a Set-Cookie header gives .ROBLOSECURITY; None for another cookie, an empty value, or one already expired.
fn sets_cookie(header: &str) -> Option<String> {
    let parts: Vec<&str> = header.split(';').collect();
    let eq = parts[0].find('=')?;
    if parts[0][..eq].trim() != COOKIE_NAME {
        return None;
    }
    for part in parts.iter().skip(1) {
        let Some(at) = part.find('=') else { continue };
        let (name, value) = (part[..at].trim(), part[at + 1..].trim());
        if name.eq_ignore_ascii_case("max-age") && value.parse::<i64>().is_ok_and(|age| age <= 0) {
            return None;
        }
        if name.eq_ignore_ascii_case("expires") && parse_cookie_date(value).is_some_and(|expires| expires <= Stamp::utc_now()) {
            return None;
        }
    }
    let cookie = parts[0][eq + 1..].trim().trim_matches('"');
    if cookie.is_empty() { None } else { Some(cookie.to_string()) }
}

/// "ddd, dd-MMM-yyyy HH:mm:ss 'GMT'", "ddd, dd MMM yyyy HH:mm:ss 'GMT'" or "r" (RFC 1123), read exactly as .NET's
/// ParseExact reads them: two-digit day and clock, four-digit year, the weekday matching the date.
fn parse_cookie_date(text: &str) -> Option<Stamp> {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (day_name, rest) = text.split_once(", ")?;
    let weekday = DAYS.iter().position(|d| d.eq_ignore_ascii_case(day_name))?;
    let b = rest.as_bytes();
    // "dd-MMM-yyyy HH:mm:ss GMT" or "dd MMM yyyy HH:mm:ss GMT": 24 characters either way.
    if b.len() != 24 || !(b[2] == b'-' && b[6] == b'-' || b[2] == b' ' && b[6] == b' ') || b[11] != b' ' || b[14] != b':' || b[17] != b':' || rest.get(20..) != Some(" GMT") {
        return None;
    }
    let num = |from: usize, len: usize| -> Option<u32> {
        let s = rest.get(from..from + len)?;
        if s.bytes().all(|c| c.is_ascii_digit()) { s.parse().ok() } else { None }
    };
    let day = num(0, 2)?;
    let month_name = rest.get(3..6)?;
    let month = MONTHS.iter().position(|m| m.eq_ignore_ascii_case(month_name))? as u32 + 1;
    let (year, hour, minute, second) = (num(7, 4)?, num(12, 2)?, num(15, 2)?, num(18, 2)?);
    if day == 0 || day > 31 || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let stamp = Stamp::parse(&format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"))?;
    let c = stamp.utc();
    (c.day == day && c.month == month && c.weekday as usize == weekday).then_some(stamp)
}

/// Accepts a bare value, "name=value", or a whole Cookie header pasted from DevTools.
pub fn normalize_cookie(raw: &str) -> String {
    let mut c = raw.trim().trim_matches(|ch| ch == '"' || ch == '\'').trim().to_string();
    if let Some(i) = find_ci(&c, &format!("{COOKIE_NAME}=")) {
        c = c[i + COOKIE_NAME.len() + 1..].to_string();
    }
    if let Some(semi) = c.find(';') {
        c.truncate(semi);
    }
    // A cookie has no spaces: a paste wrapped over lines (a chat, a text file) is joined back.
    c.chars().filter(|ch| !ch.is_whitespace()).collect()
}

/// Only what a header can carry (visible ASCII), as every real cookie is. "…" (a cut-off copy), curly quotes or accents
/// made the request fail, which Bloxkeep then called a network error (RoALT checks the same).
pub fn cookie_text_valid(cookie: &str) -> bool {
    cookie.chars().all(|ch| ch > ' ' && ch < '\u{7f}')
}

pub fn request(method: &'static str, url: &str, cookie: Option<&str>, from_website: bool, realm: &str) -> HttpRequest {
    let mut req = HttpRequest::new(method, url);
    req.add_header("User-Agent", USER_AGENT);
    req.add_header("Accept", "application/json, text/plain, */*");
    if let Some(cookie) = cookie.filter(|c| !c.is_empty()) {
        req.add_header("Cookie", &format!("{COOKIE_NAME}={cookie}"));
    }
    if from_website {
        req.add_header("Origin", realm::website(realm));
        req.add_header("Referer", &format!("{}/", realm::website(realm)));
    }
    req
}

pub fn header(res: &HttpResponse, name: &str) -> Option<String> {
    res.headers_named(name).next().map(str::to_string)
}

/// Roblox's error codes, and for the log its error messages: never the rest of a reply (it may name the account).
pub fn errors(body: &str) -> (Vec<i32>, String) {
    let mut codes = Vec::new();
    let mut parts = Vec::new();
    if let Some(Value::Object(root)) = decode_json(body)
        && let Some(Value::Array(errors)) = root.get("errors")
    {
        for e in errors.iter().filter(|e| e.is_object()) {
            let code = match e.get("code") {
                Some(c @ Value::Number(_)) => c.as_i64().and_then(|n| i32::try_from(n).ok()).unwrap_or(-1),
                _ => -1,
            };
            let message = match e.get("message") {
                Some(Value::String(m)) => m.clone(),
                _ => String::new(),
            };
            codes.push(code);
            parts.push(format!("{code} '{}'", if message.chars().count() > 120 { format!("{}…", message.chars().take(120).collect::<String>()) } else { message }));
        }
    }
    let summary = if parts.is_empty() { format!("none listed ({} chars)", body.encode_utf16().count()) } else { parts.join(", ") };
    (codes, summary)
}

/// Last CSRF token per signed-in session (keyed by a hash of the cookie, never the cookie itself).
pub static CSRF_TOKENS: LazyLock<Mutex<HashMap<(String, u64), String>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn send_with_csrf(method: &'static str, url: &str, cookie: &str, json_body: Option<&str>, configure: Option<&dyn Fn(&mut HttpRequest)>, ct: &Cancel, realm: &str) -> Res<HttpResponse> {
    // The token stays valid for a while, so it is reused for the same session instead of paying the 403 each time. Calls
    // without a sign-in share one per Roblox: Quick Login's status, polled every 2.5 s, paid a 403 and a replay on each
    // (review, 2026-10-30). A stale one is only that same 403 and replay.
    let session = (realm.to_string(), if cookie.is_empty() { 0 } else { hash_of(cookie) });
    let mut token = lock(&CSRF_TOKENS).get(&session).cloned();
    let mut attempt = 0;
    loop {
        let mut req = request(method, url, Some(cookie), true, realm);
        if let Some(token) = &token {
            req.add_header("x-csrf-token", token);
        }
        if let Some(configure) = configure {
            configure(&mut req);
        }
        if let Some(json_body) = json_body {
            req.set_json_body(json_body);
        }
        // Cancelled meanwhile: nothing more goes out; the same failure a cancelled request gives.
        if ct.is_cancelled() {
            return Err(fail_of(TASK_CANCELED_EXCEPTION, "The request was canceled."));
        }
        let res = send(&req, ct)?;
        let fresh = header(&res, "x-csrf-token");
        // The body is buffered, so reading it here leaves it for the caller.
        if attempt == 0
            && res.status == 403
            && let Some(fresh) = fresh.filter(|f| !f.is_empty() && Some(f) != token.as_ref())
            && is_csrf_refusal(res.status, Some(&fresh), token.as_deref(), header(&res, "rblx-challenge-id").as_deref(), &res.text())
        {
            lock(&CSRF_TOKENS).insert(session.clone(), fresh.clone());
            token = Some(fresh);
            attempt += 1;
            continue;
        }
        return Ok(res);
    }
}

pub fn hash_of(text: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// Roblox's CSRF refusal and nothing else: 403, a new x-csrf-token, no challenge, no error code but 0, and the
/// "Token Validation Failed" message (apis.roblox.com's services say "XSRF token invalid") — which may be missing only
/// when no token was sent at all: then the request can't have got past the token check to the password. Without the
/// second wording a stale token kept for the session was never replaced there: every private server link failed with
/// that 403 until Bloxkeep restarted (a user's error log, 2026-11-06).
pub fn is_csrf_refusal(status: u16, fresh: Option<&str>, sent: Option<&str>, challenge_id: Option<&str>, body: &str) -> bool {
    if status != 403 || fresh.is_none_or(str::is_empty) || fresh == sent || challenge_id.is_some_and(|c| !c.is_empty()) {
        return false;
    }
    errors(body).0.iter().all(|c| *c == 0)
        && (sent.is_none() || contains_ci(body, "Token Validation Failed") || contains_ci(body, "XSRF token invalid"))
}

/// IndexOf(…, OrdinalIgnoreCase) for an ASCII needle: the byte position in `hay`.
pub fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    hay.to_ascii_lowercase().find(&needle.to_ascii_lowercase())
}

pub fn contains_ci(hay: &str, needle: &str) -> bool {
    hay.to_lowercase().contains(&needle.to_lowercase())
}

pub fn starts_with_ci(s: &str, prefix: &str) -> bool {
    s.to_lowercase().starts_with(&prefix.to_lowercase())
}

pub fn ends_with_ci(s: &str, suffix: &str) -> bool {
    s.to_lowercase().ends_with(&suffix.to_lowercase())
}

pub fn eq_ci(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Text that is JSON, or None.
pub fn decode_json(json: &str) -> Option<Value> {
    serde_json::from_str(json).ok()
}
