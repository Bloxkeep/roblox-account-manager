//! Session selection shared by Core queries and the remaining UI features that need a session.
//! Resolution runs on the core thread and respects the auto-lock state.
use super::App;
use super::controller::parse_guid;
use crate::core::roblox_api::realm;

impl App {
    /// robloxSignIn { id }: that account's sign-in (Friends looks through one account); without it, the app's pick: the
    /// main account when it has a good sign-in, else any roblox.com account's (as the app's own calls use). Its ids go
    /// with it, so the window knows whose it holds. A Roblox VNG account's is lent only when asked for by its id (its
    /// own tab), marked as VNG's (roblox::vng::mark) so the Roblox tab sends its calls to VNG's hosts, never roblox.com.
    pub fn roblox_sign_in(&self, id: Option<&str>) -> bk_base::reply::RobloxSession {
        let wanted = id.and_then(parse_guid);
        // Behind the idle lock screen no sign-in goes out, as no other answer does.
        let vault = if self.auto_lock.screen_locked.get() { None } else { self.controller.vault.borrow().clone() };
        let from = vault.and_then(|v| {
            let data = v.data();
            // OrderByDescending(a => a.IsMain).First(): the first main account, else the first one (min_by_key keeps the first).
            data.accounts
                .iter()
                .filter(|a| a.cookie_valid != Some(false) && !a.cookie.is_empty() && (a.realm == realm::GLOBAL || wanted.is_some()) && wanted.is_none_or(|w| a.id == w))
                .min_by_key(|a| !a.is_main)
                .cloned()
        });
        if let Some(a) = from.as_ref().filter(|a| a.realm == realm::VNG) {
            crate::roblox::vng::mark(&a.cookie);
        }
        bk_base::reply::RobloxSession {
            realm: from.as_ref().map(|a| realm::normalize(Some(a.realm.as_str())).to_string()),
            user_id: from.as_ref().map_or(0, |a| a.user_id),
            id: from.as_ref().map(|a| a.id),
            cookie: from.map(|a| a.cookie),
        }
    }
}
