// RobloxApi.cs: the Roblox web layer (one partial static class over six files: this one, login.rs, lookups.rs, play.rs,
// quick_login.rs, friends.rs), with the records it hands out, Realm and the shape of RobloxApiException.
use std::sync::LazyLock;
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::core::base::{Cancel, Fail, Res, Stamp, new_guid};
use crate::core::{l, log};

pub mod friends;
pub(crate) mod community;
pub mod login;
pub mod lookups;
pub mod play;
pub mod quick_login;
pub mod replay;

pub use bk_base::roblox_web::*;
pub use friends::*;
pub use login::*;
pub use lookups::*;
pub use play::*;
pub use quick_login::*;
pub use replay::*;

use login::{decode_metadata, field, safe_name, with_field};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RobloxUser {
    pub id: i64,
    pub name: String,
    pub display_name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct GameInfo {
    pub place_id: i64,
    pub universe_id: i64,
    pub name: String,
    pub creator: String,
    pub playing: i64,
    pub icon_url: Option<String>,
}

/// A game's page (RobloxApi.GetGameDetailsAsync): 0 / null for what Roblox didn't say.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct GameDetailsInfo {
    pub name: String,
    pub creator: String,
    pub creator_group_id: Option<i64>,
    pub creator_verified: bool,
    pub description: Option<String>,
    pub genre: Option<String>,
    /// Roblox's newer genre and subgenre (games API `genre_l1`, `genre_l2`, e.g. "Roleplay & Avatar Sim", "Pet Care";
    /// only to a signed-in ask), the ones its own page shows; the old `genre` is "All" for most games.
    pub genres: Vec<String>,
    pub playing: i64,
    pub visits: i64,
    pub favorites: i64,
    pub likes_percent: Option<i32>,
    pub created: Option<Stamp>,
    pub updated: Option<Stamp>,
    pub root_place_id: i64,
    /// Roblox's thumbs up and down (public), and how many players a server holds (a signed-in ask only; 0 unknown).
    pub up_votes: i64,
    pub down_votes: i64,
    pub max_players: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct GameSummary {
    pub place_id: i64,
    pub universe_id: i64,
    pub name: String,
    pub playing: i64,
}


/// Whether an account can play a game (multiget-playability-status, asked by Roblox's client before joining):
/// `status` is its PlayabilityStatus (1 playable, 11 account restricted, 26 age check required…),
/// `text` Roblox's own words for why not.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Playability {
    pub playable: bool,
    pub status: Option<i32>,
    pub text: Option<String>,
}

impl Playability {
    /// The names of Roblox's PlayabilityStatus numbers, as its games API documents them: its live answer gives the name.
    const NAMES: &'static [&'static str] = &[
        "UnplayableOtherReason", "Playable", "GuestProhibited", "GameUnapproved", "IncorrectConfiguration", "UniverseRootPlaceIsPrivate",
        "InsufficientPermissionFriendsOnly", "InsufficientPermissionGroupOnly", "DeviceRestricted", "UnderReview", "PurchaseRequired",
        "AccountRestricted", "TemporarilyUnavailable", "PlaceHasNoPublishedVersion", "ComplianceBlocked",
        "ContextualPlayabilityRegionalAvailability", "ContextualPlayabilityRegionalCompliance",
        "ContextualPlayabilityAgeRecommendationParentalControls", "ContextualPlayabilityExperienceBlockedParentalControls",
        "ContextualPlayabilityAgeGated", "ContextualPlayabilityUnverifiedSeventeenPlusUser", "FiatPurchaseRequired",
        "FiatPurchaseDeviceRestricted", "ContextualPlayabilityUnrated", "ContextualPlayabilityAgeGatedByDescriptor",
        "ContextualPlayabilityGeneral", "ContextualPlayabilityAgeCheckRequired", "ContextualPlayabilityRequireParentApproval",
        "ContextualPlayabilityCoreGated", "ContextualPlayabilityTrustedFriendRequired", "PlusSubscriptionRequired",
        "ContextualPlayabilityPlaytestDisabled", "InsufficientPermissionEditorsOnly", "InsufficientPermissionPlayTestersOnly",
    ];

    pub fn status_of(name: Option<&str>) -> Option<i32> {
        let name = name?;
        Playability::NAMES.iter().position(|n| *n == name).map(|at| at as i32)
    }
}

/// A Quick Login code. `private_key` is a secret: it never leaves the app's memory.
#[derive(Clone)]
pub struct QuickLoginCode {
    pub realm: String,
    pub code: String,
    pub private_key: String,
    pub expires_utc: Stamp,
    pub image_path: Option<String>,
}

impl std::fmt::Debug for QuickLoginCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QuickLoginCode")
            .field("realm", &self.realm)
            .field("code", &self.code)
            .field("private_key", &crate::core::base::Redacted)
            .field("expires_utc", &self.expires_utc)
            .field("image_path", &self.image_path)
            .finish()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct QuickLoginStatus {
    pub status: String,
    pub account_name: Option<String>,
    pub picture_url: Option<String>,
}

/// A public server of a game, as listed on the game's page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ServerInfo {
    pub job_id: String,
    pub playing: i32,
    pub max_players: i32,
    pub ping: i32,
    pub fps: f64,
    /// Roblox's stand-ins for the players in it (the list's `playerTokens`): each gives a face through the thumbnails
    /// batch, never who it is.
    pub player_tokens: Vec<String>,
}

/// `type`: 0 offline, 1 online (website/app), 2 in game, 3 in Studio, 4 invisible.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Presence {
    pub r#type: i32,
    pub location: Option<String>,
    pub place_id: Option<i64>,
    pub root_place_id: Option<i64>,
    pub job_id: Option<String>,
    pub last_online: Option<Stamp>,
    pub universe_id: Option<i64>,
}


/// How long a 429 asks to wait: Roblox's x-ratelimit-reset (seconds until its window starts over), else Retry-After, else
/// 20 s; 1 to 120 s. Its Retry-After is the shorter and wrong one: recorded 429s (RoALT's fixtures) said "Retry-After: 5"
/// with a reset of 30 (friends) and 50 (server list).
pub(crate) fn rate_limit_wait(res: &HttpResponse) -> Duration {
    let secs = lookups::first_number(res, "x-ratelimit-reset").or_else(|| lookups::retry_after_secs(res)).unwrap_or(20).clamp(1, 120);
    Duration::from_secs(secs as u64)
}

/// Roblox's 429 as Bloxkeep says it, with how long to wait (`rate_limit_wait`).
fn rate_limited_by(res: &HttpResponse) -> Fail {
    RobloxApiException {
        rate_limited: true,
        retry_after: Some(rate_limit_wait(res)),
        ..RobloxApiException::new(l::t("Roblox is rate-limiting requests; try again shortly."))
    }
    .into()
}



/// Said for a pasted cookie that isn't one (`cookie_text_valid`).
pub fn cookie_text_error() -> String {
    l::t("That isn't a whole Roblox cookie: it has characters a cookie never has (\"…\", curly quotes or accents). Copy it again, all of it.")
}

/// HttpRequestException, TaskCanceledException, JsonException, RobloxApiException, KeyNotFoundException or
/// InvalidOperationException: what a Roblox call is expected to fail with.
pub fn is_expected_error(ex: &Fail) -> bool {
    matches!(ex, Fail::Roblox { .. })
        || [HTTP_REQUEST_EXCEPTION, TASK_CANCELED_EXCEPTION, JSON_EXCEPTION, KEY_NOT_FOUND_EXCEPTION, INVALID_OPERATION_EXCEPTION].iter().any(|k| is_fail_kind(ex, k))
}


/// A 403 whose error says the account is moderated (`RobloxApiException::moderated`).
fn is_moderated(status: u16, body: &str) -> bool {
    status == 403 && find_ci(&errors(body).1, "moderated").is_some()
}


/// A refusal from Roblox: a short sentence for the person; what Roblox said goes to the log.
fn refused(what: &str, status: u16, body: &str, cookie_invalid: bool) -> Fail {
    let code = status as i32;
    log::note(&format!("{what}: HTTP {code}, errors {}", errors(body).1));
    if is_moderated(status, body) {
        return RobloxApiException {
            moderated: true,
            ..RobloxApiException::new(l::t("Roblox has a notice on this account to accept first. Open its roblox.com and accept it."))
        }
        .into();
    }
    RobloxApiException {
        cookie_invalid,
        server_error: code >= 500,
        ..RobloxApiException::new(if code >= 500 {
            l::f("Roblox isn't working properly right now (HTTP {0}). Try again in a moment.", &[&code])
        } else {
            l::f("Roblox refused the request (HTTP {0}). Try again in a moment.", &[&code])
        })
    }
    .into()
}

/// A refused password sign-in (/v2/login or a check on the way) in plain words; the attempt is over either way.
/// Codes from auth.roblox.com's /v2/login docs; 16 to 28 only roblox.com's own login page knows (screen time,
/// security questions, blocked, account-switch limits, passkey-only).
fn login_refused(step: &str, status: u16, body: &str) -> Fail {
    let (codes, summary) = errors(body);
    log::note(&format!("Sign-in refused at {step}: HTTP {status}, errors {summary}"));
    let has = |wanted: &[i32]| codes.iter().any(|c| wanted.contains(c));
    let too_many = status == 429 || has(&[7, 15]);
    let server = status >= 500;
    let code = status as i32;
    let message = if too_many {
        l::t("Too many sign-in attempts. Wait a few minutes and try again.")
    } else if has(&[1]) || body.contains("Incorrect username or password") {
        l::t("Incorrect username or password.")
    } else if has(&[4]) {
        l::t("Roblox has locked this account to protect it. Reset its password on roblox.com (Forgot password) and sign in again, or sign in with your phone.")
    } else if has(&[3]) {
        l::t("Enter the username and password.")
    } else if has(&[6]) {
        l::t("Roblox reports a problem with this account (it may be restricted or banned). Check it on roblox.com.")
    } else if has(&[5, 8, 9, 10, 12, 14, 16, 18, 22, 23, 24, 25, 26, 27, 28]) {
        l::t("Roblox doesn't allow a password sign-in for this account here. Sign in with your phone or the browser instead.")
    } else if has(&[2]) {
        l::t("Roblox wants a captcha Bloxkeep didn't get. Try again, or sign in with your phone or the browser.")
    } else if server {
        l::f("Roblox isn't working properly right now (HTTP {0}). Try again in a moment.", &[&code])
    } else {
        l::f("Roblox didn't accept the sign-in (HTTP {0}). Try again, or sign in with your phone or the browser.", &[&code])
    };
    RobloxApiException { rate_limited: too_many, server_error: server, attempt_over: true, ..RobloxApiException::new(message) }.into()
}

/// None when Roblox rejects the cookie (expired, logged out, or invalid).
pub fn get_authenticated_user(cookie: &str, realm: &str, ct: &Cancel) -> Res<Option<RobloxUser>> {
    let req = request("GET", &format!("{}/v1/users/authenticated", realm::api(realm, "users")), Some(cookie), false, realm::GLOBAL);
    let res = send(&req, ct)?;
    if res.status == 401 {
        return Ok(None);
    }
    if res.status == 429 {
        return Err(rate_limited_by(&res));
    }
    let body = res.text();
    if !res.is_success() {
        return Err(refused("Signed-in user", res.status, &body, false));
    }
    let root = parse_json(&body)?;
    Ok(Some(RobloxUser {
        id: get_i64(get_prop(&root, "id")?)?,
        name: get_str(get_prop(&root, "name")?)?.unwrap_or_default(),
        display_name: get_str(get_prop(&root, "displayName")?)?.unwrap_or_default(),
    }))
}

/// Roblox's answer to gamejoin's join-game (what a Roblox window asks when it joins): HTTP status, Roblox's
/// status, message and statusData (raw, cut short). A successful answer's join ticket is left unread.
/// `queue_position`: the account's place in a full game's line, when Roblox gives one (its client shows "Position in queue is N").
#[derive(Clone, Debug, Default)]
pub struct JoinAnswer {
    pub http: i32,
    pub status: Option<i32>,
    pub message: Option<String>,
    pub data: Option<String>,
    pub queue_position: Option<i32>,
    /// Roblox's bot check holding this join (a 403 with its rblx-challenge-* headers), or None.
    pub challenge: Option<JoinChallenge>,
    /// The join named a Job ID and Roblox refused it without a ban: the server is gone, not the game closed to
    /// the account. Seen 2026-10-29: joins to a server that had ended with a system error (PlacelaunchGameEnded) got
    /// status 12, "Unable to join Game 311", every time. Counted as ended so the accounts try another server. Set by
    /// the join check, which knows the target.
    pub server_gone: bool,
    /// A bare "Unable to join Game 211" (no words of a ban) at a place that isn't the game's start place, asked again
    /// at the start place, which answered this status without a 211: not a ban. A game's ban holds for the whole
    /// game, while a 211 at one of its other places came back for a join to a full server (Blox Fruits' Third Sea).
    /// Set by the join check, which knows the game.
    pub start_status: Option<i32>,
}

/// A game's ban as Roblox's join answer records it (JoinAnswer::creator_ban).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CreatorBan {
    /// The game's words (displayReason).
    pub reason: Option<String>,
    pub since: Option<Stamp>,
    /// When a timed ban ends; None for a ban for good.
    pub until: Option<Stamp>,
}

/// Roblox's join answer with only its own note ("Unable to join Game 211"), no words for a person.
pub fn bare_join_refusal(message: &str) -> bool {
    static BARE: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"^\s*Unable to join Game (?-u:\d)+\.?\s*$").unwrap());
    BARE.is_match(message)
}

static JOIN_CODE: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"Unable to join Game ((?-u:\d)+)").unwrap());

impl JoinAnswer {
    /// Status 6: "Requested experience is full"; the client's ConnectionError 518 PlacelaunchGameFull (512 +
    /// the status, as 524 is for 12).
    pub fn full(&self) -> bool {
        self.status == Some(6)
    }

    /// The server has ended: status 5, the client's ConnectionError 517 PlacelaunchGameEnded (Roblox's API dump).
    pub fn ended(&self) -> bool {
        self.status == Some(5) || self.server_gone
    }

    /// Roblox refuses the account this game, for good: a status its client counts as a join error
    /// (FStringGameJoinStatusConsideredError, "12;29;30;31;32;33;" in 0.744), not a wait. Includes `banned`.
    pub fn refused(&self) -> bool {
        !self.server_gone && matches!(self.start_status.or(self.status), Some(12) | Some(29..=33))
    }

    /// The number in "Unable to join Game 211": what the window turns into its own error.
    pub fn code(&self) -> Option<i32> {
        let found = JOIN_CODE.captures(self.message.as_deref()?)?;
        found[1].parse::<i32>().ok()
    }

    /// The game or its moderators banned the account: the answer carries Roblox's ban record (`creator_ban`) and the
    /// ban hasn't ended, or Roblox's words say "banned". "Unable to join Game 211" alone is no ban: it came for a full
    /// server too, and Roblox's own window shows its ban (Join Error 600) only from the record.
    pub fn banned(&self) -> bool {
        self.creator_ban().is_some_and(|b| !b.until.is_some_and(|u| u <= Stamp::utc_now())) || self.says_banned()
    }

    /// Status 12, "Unable to join Game 211", without a ban: refused here, maybe only at this place (see `start_status`).
    pub fn bare_211(&self) -> bool {
        self.status == Some(12) && self.code() == Some(211) && !self.banned()
    }

    /// Roblox's record of a game's ban in the answer, statusData › creatorExperienceBan: what Roblox's own client reads
    /// for its "You were banned from this experience" (Join Error 600), with startTime, durationSeconds and the game's
    /// displayReason. None when the answer has none.
    pub fn creator_ban(&self) -> Option<CreatorBan> {
        let data: Value = serde_json::from_str(self.data.as_deref()?.trim()).ok()?;
        let record = match data.get("creatorExperienceBan")? {
            Value::String(s) => serde_json::from_str::<Value>(s).ok()?,
            v @ Value::Object(_) => v.clone(),
            _ => return None,
        };
        let text = |k: &str| match record.get(k) {
            Some(Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
            Some(Value::Number(n)) => Some(n.to_string()),
            _ => None,
        };
        let since = text("startTime");
        // The end as the kick line's ban metadata gives it: a duration of -1 (or none) is a ban for good.
        let until = crate::core::roblox_log_watcher::ban_end_of(
            &json!({ "beginTimestamp": since.clone().unwrap_or_default(), "durationSeconds": text("durationSeconds").unwrap_or_default() }).to_string(),
        );
        Some(CreatorBan { reason: text("displayReason"), since: since.and_then(|s| Stamp::parse(&s)), until })
    }

    fn says_banned(&self) -> bool {
        self.message.as_deref().is_some_and(|m| contains_ci(m, "banned") || m.to_lowercase().contains(&"bị cấm".to_lowercase()))
    }

    /// The game's own words: after "Moderation message:", or a message or reason in statusData; None otherwise
    /// (the 211 answer carries none).
    pub fn reason(&self) -> Option<String> {
        if let Some(words) = self.creator_ban().and_then(|b| b.reason) {
            return Some(words);
        }
        if let Some(m) = &self.message
            && let Some(at) = find_ci(m, "Moderation message:")
        {
            let words = m[at + 19..].trim();
            if !words.is_empty() {
                return Some(words.to_string());
            }
        }
        let data = self.data.as_deref()?;
        if !data.trim_start().starts_with('{') {
            return None;
        }
        // A JsonException: None.
        if let Ok(Value::Object(root)) = serde_json::from_str::<Value>(data) {
            for (name, value) in &root {
                if let Value::String(said) = value
                    && !said.is_empty()
                    && (contains_ci(name, "message") || contains_ci(name, "reason"))
                {
                    return Some(said.clone());
                }
            }
        }
        None
    }
}

/// The headers carrying a check already answered, as roblox.com sends them on the retried request.
fn add_challenge_headers(req: &mut HttpRequest, answered: &JoinChallenge) {
    req.add_header("rblx-challenge-id", &answered.id);
    req.add_header("rblx-challenge-type", &answered.r#type);
    req.add_header("rblx-challenge-metadata", &base64::engine::general_purpose::STANDARD.encode(answered.metadata_json.as_bytes()));
}

/// Asks Roblox to let the account into a game only to read its answer, after a window waited a minute
/// without getting in and Roblox logged nothing about why.
/// `answered`: a check answered (`continue_challenge`): the join is asked again carrying it, as roblox.com retries a
/// request once its check is passed.
pub fn join_check(cookie: &str, place_id: i64, job_id: Option<&str>, realm: &str, ct: &Cancel, answered: Option<&JoinChallenge>) -> Res<JoinAnswer> {
    let url = format!("{}{}", realm::api(realm, "gamejoin"), if job_id.is_none() { "/v1/join-game" } else { "/v1/join-game-instance" });
    let body = match job_id {
        None => json!({ "placeId": place_id, "isTeleport": false, "gameJoinAttemptId": new_guid().to_string() }),
        Some(job) => json!({ "placeId": place_id, "gameId": job, "isTeleport": false, "gameJoinAttemptId": new_guid().to_string() }),
    };
    let configure = |req: &mut HttpRequest| {
        if let Some(answered) = answered {
            add_challenge_headers(req, answered);
        }
    };
    let res = post_with_csrf(&url, cookie, &body.to_string(), answered.map(|_| &configure as &dyn Fn(&mut HttpRequest)), ct, realm)?;
    let text = res.text();
    // Roblox's bot check ("Challenge is required to authorize the request", 403): which check, and what it carries, by
    // name only (its values tie it to this account).
    let mut challenge = None;
    if let Some(challenge_id) = header(&res, "rblx-challenge-id").filter(|c| !c.is_empty()) {
        let meta = decode_metadata(header(&res, "rblx-challenge-metadata").as_deref());
        let found = JoinChallenge {
            id: challenge_id,
            r#type: header(&res, "rblx-challenge-type").unwrap_or_default(),
            metadata_json: meta.as_ref().map(raw_text).unwrap_or_else(|| "{}".into()),
        };
        // The action and the request it holds are Roblox's own names, nothing of the account's: said as they are.
        fn plain(s: Option<String>) -> String {
            match s {
                Some(s) if !s.is_empty() && s.chars().count() <= 60 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.')) => s,
                _ => "#".into(),
            }
        }
        let fields = match &meta {
            Some(Value::Object(m)) => m.keys().map(|k| safe_name(k)).collect::<Vec<_>>().join(", "),
            _ => "(none)".into(),
        };
        log::note(&format!(
            "Join held for Roblox's check: type '{}', metadata fields {fields}; action '{}', request {} {}",
            safe_name(&found.r#type),
            plain(found.meta("actionType")),
            plain(found.meta("requestMethod")),
            plain(found.meta("requestPath"))
        ));
        challenge = Some(found);
    }
    let (mut status, mut queue, mut message, mut data) = (None, None, None, None);
    if text.trim_start().starts_with('{') {
        let root = parse_json(&text)?;
        if let Some(s @ Value::Number(_)) = try_prop(&root, "status")? {
            status = Some(get_i32(s)?);
        }
        if let Some(q @ Value::Number(_)) = try_prop(&root, "queuePosition")?
            && let Some(place) = try_i32(q)?
            && place > 0
        {
            queue = Some(place);
        }
        if let Some(Value::String(m)) = try_prop(&root, "message")? {
            message = Some(m.clone());
        }
        // A refusal of the request itself: {"errors":[{"code":…,"message":…}]}.
        else if let Some(Value::Array(errors)) = try_prop(&root, "errors")?
            && !errors.is_empty()
            && let Some(Value::String(e)) = try_prop(&errors[0], "message")?
        {
            message = Some(e.clone());
        }
        // Never with a join ticket: only an answer that let the account in holds one, and that one is left unread.
        if status != Some(2)
            && let Some(d @ (Value::Object(_) | Value::String(_))) = try_prop(&root, "statusData")?
        {
            let raw = raw_text(d);
            data = Some(if raw.chars().count() > 1200 { raw.chars().take(1200).collect() } else { raw });
        }
    }
    Ok(JoinAnswer { http: res.status as i32, status, message, data, queue_position: queue, challenge, server_gone: false, start_status: None })
}

/// A public server's address (joinScript › UdmuxEndpoints › Address, else MachineAddress), from the join answer
/// roblox.com gets before it opens that server (server_regions.rs): nothing is joined, and the answer's ticket is
/// neither kept nor written anywhere. None when Roblox gave no address (the server full or gone, a check asked, the
/// account not let in); Err when it refused the asking itself (too many at once, the sign-in gone).
/// `Err` when Roblox stops answering (too many, signed out); `Ok(Err(why))` when it answered without an address, in a few
/// words for the log: the HTTP status, or the join answer's own status and message (its bot check, a server closing).
/// What gamejoin says of one server: its address, the game version it runs (`PlaceVersion`) and when it started
/// (`ServerClaimedTime`, Unix ms; 0 when Roblox doesn't say, about one in four).
#[derive(Clone, Debug)]
pub struct ServerJoin {
    pub address: String,
    pub version: i64,
    pub started_ms: i64,
}

pub fn server_address(cookie: &str, place_id: i64, job_id: &str, ct: &Cancel) -> Res<Result<ServerJoin, String>> {
    // Asked as roblox.com asks, every server answers "join status 12 Unable to join Game 311" (a user's 60 of 60,
    // error.log). Asked as Roblox's own client asks, the same sign-in got the address (status 2), "full" (22), or the
    // real reason (12 "This game is unavailable in your region to comply with regulations.", Blox Fruits and Jailbreak
    // from Vietnam): measured that evening on 7 games.
    server_address_as(cookie, place_id, job_id, ct, true)
}

/// Roblox doesn't open this game where the account is (its gamejoin's own words): no server of it will be placed.
pub fn is_region_blocked(why: &str) -> bool {
    why.contains("unavailable in your region")
}

/// gamejoin's join-game-instance for one server: its address, or why there is none. `as_client`: asked with Roblox's own
/// client's user agent and no website Origin/Referer, as RobloxPlayerBeta asks it.
fn server_address_as(cookie: &str, place_id: i64, job_id: &str, ct: &Cancel, as_client: bool) -> Res<Result<ServerJoin, String>> {
    let url = format!("{}/v1/join-game-instance", realm::api(realm::GLOBAL, "gamejoin"));
    let body = json!({ "placeId": place_id, "gameId": job_id, "isTeleport": false, "gameJoinAttemptId": new_guid().to_string() });
    let client = |req: &mut HttpRequest| {
        req.headers.retain(|(n, _)| !matches!(n.to_ascii_lowercase().as_str(), "user-agent" | "origin" | "referer"));
        req.add_header("User-Agent", "Roblox/WinInet");
    };
    let res = post_with_csrf(&url, cookie, &body.to_string(), as_client.then_some(&client as &dyn Fn(&mut HttpRequest)), ct, realm::GLOBAL)?;
    if res.status == 429 || res.status == 401 {
        return Err(Fail::other(format!("gamejoin answered HTTP {} to a server's address", res.status)));
    }
    if !res.is_success() {
        let check = res.headers_named("rblx-challenge-type").next().map(|t| format!(", check {t}")).unwrap_or_default();
        return Ok(Err(format!("HTTP {}{check}", res.status)));
    }
    let Ok(root) = serde_json::from_str::<Value>(&res.text()) else { return Ok(Err("an answer that isn't JSON".into())) };
    let script = root.get("joinScript");
    let address = script
        .and_then(|s| s.get("UdmuxEndpoints"))
        .and_then(Value::as_array)
        .and_then(|l| l.first())
        .and_then(|e| e.get("Address"))
        .and_then(Value::as_str)
        .or_else(|| script.and_then(|s| s.get("MachineAddress")).and_then(Value::as_str))
        .filter(|a| !a.is_empty());
    let num = |k: &str| script.and_then(|s| s.get(k)).and_then(Value::as_i64).unwrap_or(0);
    Ok(address.map(|a| ServerJoin { address: a.to_string(), version: num("PlaceVersion"), started_ms: num("ServerClaimedTime") }).ok_or_else(|| {
        let status = root.get("status").map(|s| s.to_string()).unwrap_or_else(|| "none".into());
        let message: String = root.get("message").and_then(Value::as_str).unwrap_or_default().chars().take(80).collect();
        format!("join status {status} {message}").trim().to_string()
    }))
}

/// A plain GET of an address that isn't Roblox's, with no sign-in (server_regions.rs asks ipinfo.io this way).
#[track_caller]
pub fn get_plain(url: &str, ct: &Cancel) -> Res<HttpResponse> {
    send(&request("GET", url, None, false, realm::GLOBAL), ct)
}

/// The check on a join (rblx-challenge-* headers): id, kind ("captcha", "captchav2", "proofofwork"…), metadata JSON.
#[derive(Clone, Default, PartialEq)]
pub struct JoinChallenge {
    pub id: String,
    pub r#type: String,
    pub metadata_json: String,
}

/// The metadata (the check's tokens) never printed; JoinAnswer and FriendAnswer print through this.
impl std::fmt::Debug for JoinChallenge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JoinChallenge")
            .field("id", &self.id)
            .field("type", &self.r#type)
            .field("metadata_json", &crate::core::base::Redacted)
            .finish()
    }
}

impl JoinChallenge {
    /// A text field of what the check carries, or None.
    pub fn meta(&self, name: &str) -> Option<String> {
        field(decode_json(&self.metadata_json).as_ref(), name)
    }
    /// What it carries with one field added (the answer: a redemption or captcha token).
    pub fn meta_with(&self, name: &str, value: &str) -> Res<String> {
        with_field(&self.metadata_json, name, value)
    }
}

/// Hands Roblox a check's answer with the account's sign-in, as roblox.com does, and returns the check the
/// retried request carries (echoed, sometimes with a new id, or a different kind to answer in turn).
pub fn continue_challenge(realm: &str, cookie: &str, answered: &JoinChallenge, ct: &Cancel) -> Res<JoinChallenge> {
    let json = json!({ "challengeId": answered.id, "challengeType": answered.r#type, "challengeMetadata": answered.metadata_json }).to_string();
    let res = post_with_csrf(&format!("{}/challenge/v1/continue", realm::api(realm, "apis")), cookie, &json, None, ct, realm)?;
    let body = res.text();
    if !res.is_success() {
        return Err(refused("Check answer", res.status, &body, false));
    }
    let reply = decode_json(&body);
    let fields = match &reply {
        Some(Value::Object(r)) => r.keys().map(|k| safe_name(k)).collect::<Vec<_>>().join(", "),
        _ => "(none)".into(),
    };
    log::note(&format!(
        "Check answer ({}) reply: fields {fields}, type '{}'",
        safe_name(&answered.r#type),
        safe_name(&field(reply.as_ref(), "challengeType").unwrap_or_default())
    ));
    let pick = |name: &str, otherwise: &str| field(reply.as_ref(), name).filter(|v| !v.is_empty()).unwrap_or_else(|| otherwise.to_string());
    Ok(JoinChallenge {
        id: pick("challengeId", &answered.id),
        r#type: pick("challengeType", &answered.r#type),
        metadata_json: pick("challengeMetadata", &answered.metadata_json),
    })
}

/// The FunCaptcha key Roblox uses for `action_type` (its captcha settings name each action), or None.
pub fn get_captcha_key(realm: &str, action_type: &str, ct: &Cancel) -> Res<Option<String>> {
    let req = request("GET", &format!("{}/captcha/v1/metadata", realm::api(realm, "apis")), None, false, realm::GLOBAL);
    let res = send(&req, ct)?;
    let body = res.text();
    if !res.is_success() {
        return Err(refused("Captcha settings", res.status, &body, false));
    }
    let root = parse_json(&body)?;
    let Some(Value::Object(keys)) = try_prop(&root, "funCaptchaPublicKeys")? else {
        return Ok(None);
    };
    // Compared without the underscores: "WebLogin" is ACTION_TYPE_WEB_LOGIN, "Generic" ACTION_TYPE_GENERIC_CHALLENGE (a
    // name it starts). Roblox lists no key of a join's own (2026-10-27): a join's check, seen as "captcha" in the
    // client's log, takes the generic one when nothing else fits.
    fn plain(s: &str) -> String {
        s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect()
    }
    let wanted = format!("ACTIONTYPE{}", plain(action_type));
    let all: Vec<(&String, &str)> = keys.iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s))).collect();
    let key = all
        .iter()
        .find(|(k, _)| plain(k) == wanted)
        .or_else(|| all.iter().find(|(k, _)| plain(k).starts_with(&wanted)))
        .or_else(|| all.iter().find(|(k, _)| k.as_str() == "ACTION_TYPE_GENERIC_CHALLENGE"))
        .map(|(_, v)| v.to_string());
    log::note(&format!(
        "Captcha key for '{}': {} among {}",
        safe_name(action_type),
        if key.is_some() { "found" } else { "none" },
        keys.keys().map(|k| safe_name(k)).collect::<Vec<_>>().join(", ")
    ));
    Ok(key)
}


/// POST with Roblox's CSRF handshake: a 403 with a fresh x-csrf-token is replayed once. Only that refusal:
/// any other 403 (wrong password, locked account, a check) is Roblox's answer, and repeating it could send a
/// password twice.
#[track_caller]
fn post_with_csrf(url: &str, cookie: &str, json_body: &str, configure: Option<&dyn Fn(&mut HttpRequest)>, ct: &Cancel, realm: &str) -> Res<HttpResponse> {
    send_with_csrf("POST", url, cookie, Some(json_body), configure, ct, realm)
}


// ---- JsonElement's ways, on serde_json's Value: the same calls fail where .NET's threw ----

fn kind_name(v: &Value) -> &'static str {
    match v {
        Value::Object(_) => "Object",
        Value::Array(_) => "Array",
        Value::String(_) => "String",
        Value::Number(_) => "Number",
        Value::Bool(true) => "True",
        Value::Bool(false) => "False",
        Value::Null => "Null",
    }
}

#[track_caller]
fn wrong_kind(wanted: &str, v: &Value) -> Fail {
    log::problem(&format!("API: expected {wanted}, received {}", kind_name(v)));
    fail_of(
        INVALID_OPERATION_EXCEPTION,
        format!("The requested operation requires an element of type '{wanted}', but the target element has type '{}'.", kind_name(v)),
    )
}

/// JsonDocument.Parse.
#[track_caller]
pub(crate) fn parse_json(text: &str) -> Res<Value> {
    match serde_json::from_str(text) {
        Ok(value) => Ok(value),
        Err(e) => {
            log::problem(&format!("API: invalid JSON ({:?}, line {}, column {})", e.classify(), e.line(), e.column()));
            Err(fail_of(JSON_EXCEPTION, e))
        }
    }
}

/// TryGetProperty: fails on an element that isn't an object.
#[track_caller]
pub(crate) fn try_prop<'a>(v: &'a Value, name: &str) -> Res<Option<&'a Value>> {
    match v {
        Value::Object(o) => Ok(o.get(name)),
        _ => Err(wrong_kind("Object", v)),
    }
}

/// GetProperty: fails on an element that isn't an object, or without that property.
#[track_caller]
pub(crate) fn get_prop<'a>(v: &'a Value, name: &'static str) -> Res<&'a Value> {
    let Some(value) = try_prop(v, name)? else {
        // Only literal field names, never response data or optional fields.
        log::problem(&format!("API: required field '{name}' is missing"));
        return Err(fail_of(KEY_NOT_FOUND_EXCEPTION, format!("The given key '{name}' was not present in the dictionary.")));
    };
    Ok(value)
}

/// GetString: None for null, fails for anything but a string.
#[track_caller]
pub(crate) fn get_str(v: &Value) -> Res<Option<String>> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) => Ok(Some(s.clone())),
        _ => Err(wrong_kind("String", v)),
    }
}

/// GetInt64.
#[track_caller]
pub(crate) fn get_i64(v: &Value) -> Res<i64> {
    try_i64(v)?.ok_or_else(|| fail_of(FORMAT_EXCEPTION, "The JSON value is not in a supported format."))
}

/// TryGetInt64: fails for anything but a number.
#[track_caller]
pub(crate) fn try_i64(v: &Value) -> Res<Option<i64>> {
    match v {
        Value::Number(n) => Ok(n.as_i64()),
        _ => Err(wrong_kind("Number", v)),
    }
}

/// TryGetInt32: fails for anything but a number.
#[track_caller]
pub(crate) fn try_i32(v: &Value) -> Res<Option<i32>> {
    Ok(try_i64(v)?.and_then(|n| i32::try_from(n).ok()))
}

/// GetInt32.
#[track_caller]
pub(crate) fn get_i32(v: &Value) -> Res<i32> {
    try_i32(v)?.ok_or_else(|| fail_of(FORMAT_EXCEPTION, "The JSON value is not in a supported format."))
}

/// GetDouble.
#[track_caller]
pub(crate) fn get_f64(v: &Value) -> Res<f64> {
    match v {
        Value::Number(n) => Ok(n.as_f64().unwrap_or(0.0)),
        _ => Err(wrong_kind("Number", v)),
    }
}

/// EnumerateArray: fails on an element that isn't an array.
#[track_caller]
pub(crate) fn as_array(v: &Value) -> Res<&Vec<Value>> {
    match v {
        Value::Array(a) => Ok(a),
        _ => Err(wrong_kind("Array", v)),
    }
}

/// EnumerateObject: fails on an element that isn't an object.
#[track_caller]
pub(crate) fn as_object(v: &Value) -> Res<&serde_json::Map<String, Value>> {
    match v {
        Value::Object(o) => Ok(o),
        _ => Err(wrong_kind("Object", v)),
    }
}

/// GetRawText (written again from the value: the same JSON, its spacing normalised).
pub(crate) fn raw_text(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

/// ValueKind.ToString().ToLowerInvariant().
pub(crate) fn kind_lower(v: &Value) -> String {
    kind_name(v).to_ascii_lowercase()
}

// ---- small things of .NET's the layer leans on ----

/// Uri.EscapeDataString: everything but RFC 3986's unreserved characters percent-encoded, as UTF-8.
pub fn escape_data_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Uri.UnescapeDataString: %XX runs that make UTF-8 are decoded; any other is left as it is.
pub fn unescape_data_string(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let hex = |c: u8| (c as char).to_digit(16);
    while i < bytes.len() {
        if bytes[i] == b'%' {
            // A run of escapes, decoded together (a character may take several).
            let start = i;
            let mut run = Vec::new();
            while i + 2 < bytes.len() && bytes[i] == b'%' {
                match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    (Some(h), Some(l)) => {
                        run.push((h * 16 + l) as u8);
                        i += 3;
                    }
                    _ => break,
                }
            }
            if run.is_empty() {
                out.push('%');
                i = start + 1;
                continue;
            }
            match String::from_utf8(run) {
                Ok(text) => out.push_str(&text),
                Err(_) => out.push_str(&s[start..i]),
            }
        } else {
            let ch = s[i..].chars().next().unwrap_or('\u{FFFD}');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}


/// DateTime.TryParse with AssumeUniversal | AdjustToUniversal: a moment written without a zone is UTC.
pub(crate) fn parse_assume_utc(text: &str) -> Option<Stamp> {
    let stamp = Stamp::parse(text)?;
    if stamp.kind() == crate::core::base::Kind::Unspecified { Stamp::parse(&format!("{}Z", text.trim())).map(Stamp::to_utc) } else { Some(stamp.to_utc()) }
}

// Called in an isolated child process so the fake responses cannot affect another test.
#[cfg(test)]
pub(crate) fn test_diagnostics() {
    let ct = Cancel::new();
    let req = HttpRequest::new("GET", "https://example.invalid/PRIVATE?name=PRIVATE");
    let reply = |status| {
        *STAND_IN.write().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(move |_| {
            Ok(HttpResponse { status, body: b"PRIVATE".to_vec(), ..Default::default() })
        }));
    };
    for status in [503, 429, 503, 403] {
        reply(status);
        assert!(get_latest_client_version(&ct).unwrap().is_none());
    }
    reply(200);
    assert!(get_latest_client_version(&ct).is_err());
    let doc = json!({"name":"PRIVATE"});
    assert!(try_prop(&doc, "optional").unwrap().is_none());
    assert!(get_prop(&doc, "userId").is_err());
    assert!(get_i64(&doc["name"]).is_err());
    *STAND_IN.write().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(|_| Err(fail_of(HTTP_REQUEST_EXCEPTION, "Dns Failed PRIVATE"))));
    assert!(send(&req, &ct).is_err());
    let cancelled = Cancel::new();
    cancelled.cancel();
    assert!(send(&req, &cancelled).is_err());
    *STAND_IN.write().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(|r| {
        if r.headers_named("x-csrf-token").next().is_none() {
            Ok(HttpResponse { status: 403, headers: vec![("x-csrf-token".into(), "PRIVATE".into())], ..Default::default() })
        } else {
            Ok(HttpResponse { status: 200, ..Default::default() })
        }
    }));
    assert_eq!(post_with_csrf(&req.url, "", "PRIVATE", None, &ct, realm::GLOBAL).unwrap().status, 200);
}
