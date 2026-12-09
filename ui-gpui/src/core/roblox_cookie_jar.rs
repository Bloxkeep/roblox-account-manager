//! Roblox's cookie jar, shared by every Roblox client on the PC (%LOCALAPPDATA%\Roblox\LocalStorage\RobloxCookies.dat:
//! JSON whose CookiesData is the cookies as text, DPAPI-protected for the user, base64). It keeps the sign-in of the
//! account a client last signed in with. A client sends that sign-in along when it redeems the next sign-in ticket,
//! so when Roblox has since put a notice on that account ("User is moderated"), every account's ticket is refused
//! with 403 at redeem, whichever account it is for. A player's error.log (2026-12-05): the account last opened was
//! moderated, and from then on every account's window showed "Authentication Failed, Error Code: 403" (the redeem
//! answer 53 bytes long, the length of Roblox's "User is moderated" error); removing and adding the accounts again
//! changed nothing. Only the sign-in is taken out: the other cookies (the device's tracker id among them) stay.
use base64::Engine;
use serde_json::Value;

use super::base::{Fail, Res, local_app_data};
use super::relaunch::dpapi;

/// The cookie's name, as Roblox writes it.
const SIGN_IN: &str = ".ROBLOSECURITY";

fn jar_path() -> std::path::PathBuf {
    local_app_data().join("Roblox").join("LocalStorage").join("RobloxCookies.dat")
}

/// The jar's entries ("; " between them, each a cookie line of tab-separated fields: domain, subdomains, path, secure,
/// expiry, name, value) without the sign-in ones, and how many were taken out.
fn without_sign_in(text: &str) -> (String, usize) {
    let mut removed = 0;
    let kept: Vec<&str> = text
        .split("; ")
        .filter(|entry| {
            let is_sign_in = entry.split('\t').nth(5).is_some_and(|name| name == SIGN_IN);
            removed += usize::from(is_sign_in);
            !is_sign_in
        })
        .collect();
    (kept.join("; "), removed)
}

/// Takes the stored sign-in out of Roblox's shared cookie jar, so the next client redeems its ticket with no other
/// account's sign-in sent along. Ok(0): no jar, or none in it. An error: the jar couldn't be read or written (the
/// launch goes on all the same).
pub fn forget_sign_in() -> Res<usize> {
    let path = jar_path();
    let raw = match std::fs::read(&path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(Fail::other(format!("couldn't read Roblox's cookie jar: {e}"))),
    };
    let mut json: Value = serde_json::from_slice(&raw).map_err(|e| Fail::other(format!("Roblox's cookie jar isn't JSON: {e}")))?;
    let Some(data) = json.get("CookiesData").and_then(Value::as_str) else {
        return Ok(0);
    };
    let sealed = base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| Fail::other(format!("Roblox's cookie jar isn't base64: {e}")))?;
    let open = dpapi(&sealed, &[], false)?;
    let text = String::from_utf8_lossy(&open).into_owned();
    let (kept, removed) = without_sign_in(&text);
    if removed == 0 {
        return Ok(0);
    }
    let resealed = dpapi(kept.as_bytes(), &[], true)?;
    json["CookiesData"] = Value::String(base64::engine::general_purpose::STANDARD.encode(resealed));
    let body = serde_json::to_vec(&json).map_err(|e| Fail::other(e.to_string()))?;
    std::fs::write(&path, body).map_err(|e| Fail::other(format!("couldn't write Roblox's cookie jar: {e}")))?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::without_sign_in;

    #[test]
    fn only_the_sign_in_goes() {
        let text = "#HttpOnly_.roblox.com\tTRUE\t/\tFALSE\t0\tGuestData\tUserID=-1; .roblox.com\tTRUE\t/\tTRUE\t1\t.ROBLOSECURITY\t_|WARNING|_AB; .roblox.com\tTRUE\t/\tFALSE\t2\tRBXEventTrackerV2\tbrowserid=5";
        let (kept, removed) = without_sign_in(text);
        assert_eq!(removed, 1);
        assert_eq!(kept, "#HttpOnly_.roblox.com\tTRUE\t/\tFALSE\t0\tGuestData\tUserID=-1; .roblox.com\tTRUE\t/\tFALSE\t2\tRBXEventTrackerV2\tbrowserid=5");
    }
}
