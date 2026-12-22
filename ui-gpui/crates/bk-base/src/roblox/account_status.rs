//! Only the selected account is queried. Keep contact information and raw replies out of the UI.
use super::{both, get_once, routed};
use serde_json::Value;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    Active,
    Refused,
    Limited,
    #[default]
    Unknown,
}

#[derive(Default, Clone)]
pub struct Report {
    pub session: Session,
    pub joined: Option<i64>,
    pub banned: Option<bool>,
    pub standing: Option<(String, Option<i64>)>,
    /// Only the outcome, never agreement IDs, account age data or the text of any notice.
    pub terms_pending: Option<bool>,
    pub email: Option<bool>,
    pub phone: Option<bool>,
    pub two_step: Option<bool>,
    pub messages: Option<i64>,
    pub friends: Option<i64>,
}

/// Per-row results in the order displayed. A closed game is outside the
/// scope of a local check. Missing API replies never count as a pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Clear,
    Attention,
    Blocked,
    Unknown,
    NotApplicable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HumanCheck {
    NoWindow,
    InGame,
    Required,
    Unknown,
}

impl Report {
    pub fn checks(&self, expired: bool, known_ban: bool, human: HumanCheck) -> [Check; 5] {
        use Check::*;
        let session = match self.session {
            _ if expired => Blocked,
            Session::Active => Clear,
            Session::Refused => Attention,
            _ => Unknown,
        };
        // A profile may still say "not banned" while Moderation already has
        // a restriction. Never present a green all-clear for that conflict.
        let restriction = self.standing.as_ref().is_some_and(|(kind, _)| {
            let kind = kind.trim().to_ascii_lowercase();
            !kind.is_empty() && !kind.starts_with("warn") && !kind.contains("reminder")
        });
        let ban = match self.banned {
            Some(true) => Blocked,
            Some(false) if restriction => Attention,
            Some(false) => Clear,
            None if known_ban => Blocked,
            None => Unknown,
        };
        let standing = match &self.standing {
            Some((kind, _)) if !kind.is_empty() => Attention,
            Some(_) if ban == Clear => Clear,
            _ => Unknown,
        };
        let terms = match self.terms_pending {
            Some(true) => Attention,
            Some(false) => Clear,
            None => Unknown,
        };
        let verification = match human {
            HumanCheck::Required => Attention,
            HumanCheck::InGame => Clear,
            HumanCheck::NoWindow => NotApplicable,
            HumanCheck::Unknown => Unknown,
        };
        [session, ban, standing, terms, verification]
    }
}

pub fn overall(checks: &[Check; 5]) -> Check {
    use Check::*;
    for priority in [Blocked, Attention, Unknown] {
        if checks.contains(&priority) { return priority; }
    }
    Clear
}

// The agreements endpoint can show the entire list to anonymous callers.
// Confirm nonempty responses with a signed-in, same-host read as in the Roblox tab.
fn pending_terms(value: Value, signed_in: impl FnOnce() -> bool) -> Option<bool> {
    let list = value.as_array()?;
    if list.is_empty() { return Some(false); }
    if list.iter().any(|a| !a["id"].as_str().is_some_and(|id| !id.trim().is_empty())) {
        return None;
    }
    signed_in().then_some(true)
}

fn two_step(d: &Value) -> Option<bool> {
    let mut known = false;
    for m in d.get("methods")?.as_array()? {
        // Password, recovery codes and passkeys alone do not establish that 2-step is on.
        let supported = match m.get("mediaType") {
            Some(Value::String(s)) => matches!(s.as_str(), "Email" | "SMS" | "Authenticator" | "SecurityKey"),
            Some(n) => matches!(n.as_i64(), Some(0 | 1 | 2 | 4)),
            _ => false,
        };
        if supported && let Some(on) = m.get("enabled").and_then(Value::as_bool) {
            if on { return Some(true); }
            known = true;
        }
    }
    known.then_some(false)
}

fn session(reply: Result<Value, String>, user: i64) -> Session {
    match reply {
        Ok(v) if user > 0 && v.get("id").and_then(Value::as_i64) == Some(user) => Session::Active,
        Err(e) if e == "Roblox 401" => Session::Refused,
        Err(e) if e == "Roblox 429" => Session::Limited,
        _ => Session::Unknown,
    }
}

fn count(v: Value) -> Option<i64> {
    v.get("count")?.as_i64().filter(|n| *n >= 0)
}

/// A foreground check never retries a refused call. Respect the shared per-host cooldown.
pub fn read(cookie: Option<&str>, user: i64, details: bool, preview: impl FnOnce(Report) -> bool) -> Report {
    let Some(cookie) = cookie.filter(|s| !s.is_empty() && user > 0) else { return Report::default() };
    let ask = |url: &str| {
        crate::net::wait_cool(&routed(url, Some(cookie)));
        get_once(url, Some(cookie))
    };
    let session = session(ask("https://users.roblox.com/v1/users/authenticated"), user);
    let mut report = Report { session, ..Default::default() };
    if session != Session::Active { return report; }
    if details {
        let (messages, friends) = both(
            || ask("https://privatemessages.roblox.com/v1/messages/unread/count").ok().and_then(count),
            || ask("https://friends.roblox.com/v1/user/friend-requests/count").ok().and_then(count),
        );
        report.messages = messages;
        report.friends = friends;
    } else {
        let (profile, standing) = both(
            || ask(&format!("https://users.roblox.com/v1/users/{user}")).ok(),
            || ask("https://usermoderation.roblox.com/v1/not-approved").ok(),
        );
        if let Some(v) = profile.filter(|v| v["id"].as_i64() == Some(user)) {
            report.joined = v["created"].as_str().and_then(crate::time::iso_secs);
            report.banned = v["isBanned"].as_bool();
        }
        if let Some(v) = standing.filter(Value::is_object) {
            let kind = v["punishmentTypeDescription"].as_str().unwrap_or_default().trim();
            if !kind.is_empty() || report.banned == Some(false) && v.get("errors").is_none() {
                report.standing = Some((kind.chars().take(60).collect(), v["endDate"].as_str().and_then(crate::time::iso_secs)));
            }
        }
        if !preview(report.clone()) { return report; }
        let (email, phone) = both(
            || ask("https://accountsettings.roblox.com/v1/email").ok().and_then(|v| v["verified"].as_bool()),
            || ask("https://accountinformation.roblox.com/v1/phone").ok().and_then(|v| v["isVerified"].as_bool()),
        );
        report.email = email;
        report.phone = phone;
        let (two_step, terms) = both(
            || ask(&format!("https://twostepverification.roblox.com/v1/users/{user}/configuration")).ok().as_ref().and_then(two_step),
            || {
                let value = ask("https://apis.roblox.com/user-agreements/v1/agreements-resolution/web").ok()?;
                pending_terms(value, || {
                    ask("https://apis.roblox.com/user-settings-api/v1/account-insights/age-group")
                        .is_ok_and(|v| v["isChecked"].is_boolean() || v["ageGroupTranslationKey"].is_string())
                })
            },
        );
        report.two_step = two_step;
        report.terms_pending = terms;
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_matching_user_is_active() {
        assert!(session(Ok(json!({"id": 3})), 3) == Session::Active);
        assert!(session(Ok(json!({"id": 5})), 3) == Session::Unknown);
        assert!(session(Err("Roblox 429".into()), 3) == Session::Limited);
        assert!(session(Err("Roblox 401".into()), 3) == Session::Refused);
        assert!(session(Err("timeout".into()), 3) == Session::Unknown);
    }
    #[test]
    fn missing_is_not_disabled_or_zero() {
        assert_eq!(count(json!({})), None);
        assert_eq!(count(json!({"count":0})), Some(0));
        assert_eq!(two_step(&json!({"methods":[]})), None);
        assert_eq!(two_step(&json!({"methods":[{"mediaType":6,"enabled":true}]})), None);
        assert_eq!(two_step(&json!({"methods":[{"mediaType":2,"enabled":false}]})), Some(false));
        assert_eq!(two_step(&json!({"methods":[{"mediaType":"Authenticator","enabled":true}]})), Some(true));
    }
    #[test]
    fn only_confirmed_agreements_count() {
        assert_eq!(pending_terms(json!([]), || panic!("unneeded request")), Some(false));
        assert_eq!(pending_terms(json!({"errors":[]}), || true), None);
        assert_eq!(pending_terms(json!([{}]), || true), None);
        assert_eq!(pending_terms(json!([{"id":"a"}]), || false), None);
        assert_eq!(pending_terms(json!([{"id":"a"}]), || true), Some(true));
    }

    #[test]
    fn a_moderation_restriction_overrides_a_clean_profile_but_a_warning_is_not_a_ban() {
        use Check::*;
        let mut r = Report {
            banned: Some(false), standing: Some(("Ban 1 Day".into(), None)), ..Default::default()
        };
        let checks = |r: &Report| r.checks(false, false, HumanCheck::NoWindow);
        assert_eq!(&checks(&r)[1..3], &[Attention, Attention]);
        assert_eq!(overall(&checks(&r)), Attention);
        r.standing = Some(("Warning".into(), None));
        assert_eq!(&checks(&r)[1..3], &[Clear, Attention]);
        r.banned = Some(true);
        assert_eq!(checks(&r)[1], Blocked);
    }

    #[test]
    fn incomplete_checks_are_never_good() {
        use Check::*;
        let mut report = Report {
            session: Session::Active, banned: Some(false), standing: Some((String::new(), None)),
            terms_pending: Some(false), ..Default::default()
        };
        let status = |r: &Report, human| overall(&r.checks(false, false, human));
        assert_eq!(status(&report, HumanCheck::InGame), Clear);
        assert_eq!(status(&report, HumanCheck::Required), Attention);
        assert_eq!(status(&report, HumanCheck::Unknown), Unknown);
        assert_eq!(report.checks(false, false, HumanCheck::NoWindow)[4], NotApplicable);
        assert_eq!(overall(&report.checks(true, false, HumanCheck::NoWindow)), Blocked);
        report.terms_pending = None;
        assert_eq!(status(&report, HumanCheck::InGame), Unknown);
        report.terms_pending = Some(true);
        assert_eq!(status(&report, HumanCheck::InGame), Attention);
        report.banned = Some(true);
        assert_eq!(status(&report, HumanCheck::InGame), Blocked);
        assert_eq!(status(&Report::default(), HumanCheck::NoWindow), Unknown);
        assert_eq!(overall(&Report::default().checks(false, true, HumanCheck::NoWindow)), Blocked);
    }
}
