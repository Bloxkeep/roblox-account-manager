// Roblox's yearly Replay of every account. Roblox gives it out from December to January and only to the account itself,
// so in those months Bloxkeep asks for each signed-in account once, one after another, and keeps what comes (in the
// vault: VaultData::replays): it can be looked back on after Roblox has put it away. An account without one yet is
// asked again a day later.
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use bk_base::replay::{self, Answer};
use bk_base::reply::{ReplayAccount, ReplayData};

use super::App;
use crate::core::base::{Cancel, Res, Stamp};
use crate::core::models::{Account, ReplayKept};
use crate::core::roblox_api::{self, realm};
use crate::core::vault::Vault;
use crate::core::{log, rt};

/// How often the accounts are looked through for one to ask for.
const EVERY: Duration = Duration::from_secs(60 * 60);
/// An account Roblox had none for is asked again after this.
const AGAIN: Duration = Duration::from_secs(24 * 60 * 60);
/// Nothing more is asked this long after Roblox said to slow down.
const RETRY: Duration = Duration::from_secs(10 * 60);
/// Between two accounts.
const SPACING: Duration = Duration::from_millis(1500);

thread_local! {
    /// The vault looked through, and when it is again.
    static DUE: RefCell<Option<(Arc<Vault>, Stamp)>> = const { RefCell::new(None) };
    /// Roblox said to slow down: not before this.
    static HELD: Cell<Option<Stamp>> = const { Cell::new(None) };
    /// The accounts still to be asked for in the round going on; None between rounds.
    static LEFT: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Whether Roblox can be asked for this account's Replay: signed in on roblox.com (Roblox VNG has none).
fn askable(a: &Account) -> bool {
    App::has_robux(a) && realm::normalize(Some(&a.realm)) == realm::GLOBAL
}

/// Whether an account is to be asked for the Replay of `year` now: never answered for, or without one a day ago.
pub(crate) fn wanted(kept: Option<&ReplayKept>, year: i32, now: Stamp) -> bool {
    match kept {
        Some(k) if k.stories.contains_key(&year) => false,
        Some(k) => k.asked_at.is_none_or(|at| now.secs_since(at) >= AGAIN.as_secs_f64() || at > now),
        None => true,
    }
}

impl App {
    pub fn refresh_replays_if_due(self: &Rc<Self>, now: Stamp) {
        let Some(vault) = self.vault_ref() else { return };
        let due = DUE.with_borrow(|d| match d {
            Some((v, at)) if Arc::ptr_eq(v, &vault) => now >= *at,
            _ => true,
        });
        if due && self.network_up() && LEFT.get().is_none() {
            DUE.set(Some((vault, now.plus_secs(EVERY.as_secs_f64()))));
            self.ask_replays(now);
        }
    }

    /// Asks Roblox for the accounts it is still to be asked for, in the background.
    fn ask_replays(self: &Rc<Self>, now: Stamp) {
        let Some(vault) = self.vault_ref() else { return };
        let c = now.local();
        if LEFT.get().is_some() || !replay::in_season(c.month) || !self.network_up() || HELD.get().is_some_and(|at| now < at) {
            return;
        }
        let year = replay::season_year(c.year, c.month);
        let accounts: Vec<(String, i64)> = {
            let d = vault.data();
            let mut seen = HashSet::new();
            d.accounts.iter().filter(|a| askable(a) && wanted(d.replays.get(&a.user_id), year, now) && seen.insert(a.user_id)).map(|a| (a.cookie.clone(), a.user_id)).collect()
        };
        if accounts.is_empty() {
            return;
        }
        LEFT.set(Some(accounts.len()));
        let app = self.clone();
        rt::spawn(async move {
            let _round = Round;
            let (mut failed, mut unread): (Option<String>, usize) = (None, 0);
            for (i, (cookie, user_id)) in accounts.iter().enumerate() {
                if !app.is_vault(&vault) || app.controller.disposed.get() {
                    return;
                }
                let cookie = cookie.clone();
                let got = rt::blocking(move || roblox_api::get_replay(&cookie, &Cancel::new())).await;
                if !app.is_vault(&vault) {
                    return;
                }
                match got {
                    Ok(Some(answer)) => {
                        unread += (answer == Answer::Unread) as usize;
                        app.keep_replay(*user_id, answer, Stamp::utc_now());
                    }
                    Ok(None) => {
                        failed.get_or_insert_with(|| "Roblox didn't say".to_string());
                    }
                    Err(ex) => {
                        failed.get_or_insert_with(|| App::log_kind_of(&ex));
                        if ex.rate_limited() {
                            let at = Stamp::utc_now().plus_secs(RETRY.as_secs_f64());
                            HELD.set(Some(at));
                            DUE.set(Some((vault.clone(), at)));
                            break;
                        }
                    }
                }
                let left = accounts.len() - i - 1;
                LEFT.set(Some(left));
                if left > 0 {
                    rt::sleep(SPACING).await;
                }
            }
            if let Some(kind) = failed {
                log::note(&format!("Roblox Replay: not every account read ({kind}); those kept stay."));
            }
            if unread > 0 {
                log::note(&format!("Roblox Replay: {unread} answer(s) of a shape Bloxkeep doesn't know."));
            }
        });
    }

    /// Keeps what Roblox answered for `user_id`. A Replay kept is never taken away by a later answer without one.
    pub(crate) fn keep_replay(&self, user_id: i64, answer: Answer, now: Stamp) {
        let kept = self.vault_mut(|d| {
            let kept = d.replays.entry(user_id).or_default();
            kept.asked_at = Some(now);
            if let Answer::Story(story) = answer {
                kept.stories.insert(story.year, *story);
            }
        });
        if kept.is_ok() {
            self.persist_soon();
        }
    }

    /// The accounts' Replays of the last year any has one for; the accounts not asked for yet are asked now.
    pub fn replay(self: &Rc<Self>) -> Res<ReplayData> {
        self.ask_replays(Stamp::utc_now());
        self.replays_kept()
    }

    pub(crate) fn replays_kept(&self) -> Res<ReplayData> {
        let (accounts, kept) = self.vault(|d| (d.accounts.clone(), d.replays.clone()))?;
        let mut seen = HashSet::new();
        let accounts: Vec<&Account> = accounts.iter().filter(|a| a.user_id > 0 && seen.insert(a.user_id)).collect();
        let year = accounts.iter().filter_map(|a| kept.get(&a.user_id)?.stories.keys().next_back().copied()).max().unwrap_or(0);
        let pictures = self.controller.avatar_urls.borrow();
        let mut out = ReplayData { year, ..ReplayData::default() };
        for a in accounts {
            let k = kept.get(&a.user_id);
            if let Some(story) = k.and_then(|k| k.stories.get(&year)) {
                out.accounts.push(ReplayAccount { id: a.id, label: self.name_text(a), user_id: a.user_id, avatar_url: pictures.get(&a.user_id).cloned(), story: story.clone() });
            } else if !askable(a) {
                out.unasked += 1;
            } else if k.is_some_and(|k| k.asked_at.is_some()) {
                out.without += 1;
            }
        }
        out.left = LEFT.get().unwrap_or(0) as i64;
        out.asking = LEFT.get().is_some();
        Ok(out)
    }
}

/// The round going on: over when dropped, however it ends.
struct Round;
impl Drop for Round {
    fn drop(&mut self) {
        LEFT.set(None);
    }
}
