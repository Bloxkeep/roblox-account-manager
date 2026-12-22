// Roblox's yearly Replay of the signed-in account (read in bk_base::replay).
use super::{rate_limited_by, realm, request, send};
use crate::core::base::{Cancel, Res, Stamp};
use bk_base::replay::{self, Answer};

/// The account's Replay, as Roblox's own app asks for it. None when Roblox didn't answer properly; 429 fails, so a
/// round stops there. (Asked for JSON alone: with any other kind allowed Roblox answers in its own binary form.)
pub fn get_replay(cookie: &str, ct: &Cancel) -> Res<Option<Answer>> {
    let mut req = request("GET", "https://apis.roblox.com/landing-page-api/spotlight-collection?spotlightCollectionId=roblox-replay", Some(cookie), false, realm::GLOBAL);
    for h in req.headers.iter_mut().filter(|h| h.0.eq_ignore_ascii_case("Accept")) {
        h.1 = "application/json".to_string();
    }
    let res = send(&req, ct)?;
    if res.status == 429 {
        return Err(rate_limited_by(&res));
    }
    if !res.is_success() {
        return Ok(None);
    }
    let c = Stamp::utc_now().local();
    Ok(Some(replay::read(&res.text(), c.year, c.month)))
}
