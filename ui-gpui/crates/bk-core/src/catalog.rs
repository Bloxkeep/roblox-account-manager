//! Core-owned Roblox queries. Only an account id crosses the window boundary.
//! Resolve it on the core thread, then perform all blocking work on the pool.
use bk_base::roblox::{self, Friend, Game, GameEvent, HomeGames, Shift, Sort};
use futures::channel::oneshot::{self, Receiver};

type Query<T> = Receiver<Result<T, String>>;

fn with_session<T: Send + 'static>(
    account: Option<String>,
    work: impl FnOnce(Option<String>) -> T + Send + 'static,
) -> Receiver<T> {
    let (tx, rx) = oneshot::channel();
    #[cfg(feature = "core")]
    crate::core::rt::post(move || {
        crate::core::app::App::with(|app| {
            if tx.is_canceled() {
                return;
            }
            let session = app.roblox_sign_in(account.as_deref());
            let cookie = match account {
                Some(wanted) if session.id.is_none_or(|id| id.to_string() != wanted) => None,
                _ => session.cookie,
            };
            bk_base::threads::run(move || {
                let _ = tx.send(work(cookie));
            });
        })
    });
    #[cfg(not(feature = "core"))]
    {
        let _ = account;
        bk_base::threads::run(move || {
            let _ = tx.send(work(Some(String::new())));
        });
    }
    rx
}

/// Account details are read only for the explicitly selected user.
pub type AccountReport = roblox::account_status::Report;
pub fn account_status(id: String, user: i64, details: bool) -> (Receiver<AccountReport>, Receiver<AccountReport>) {
    let (tx, preview) = oneshot::channel();
    let result = with_session(Some(id), move |cookie| {
        roblox::account_status::read(cookie.as_deref(), user, details, |report| tx.send(report).is_ok())
    });
    (preview, result)
}

pub fn chart_account() -> Receiver<bool> {
    with_session(None, |cookie| cookie.is_some())
}
pub fn charts() -> Query<Vec<Sort>> {
    with_session(None, |cookie| roblox::sorts(cookie.as_deref()))
}
pub fn chart(sort: Sort, device: String, country: String) -> Query<Vec<Game>> {
    with_session(None, move |cookie| {
        roblox::sort_games(cookie.as_deref(), &sort, &device, &country)
    })
}
pub fn chart_filters() -> Query<Vec<roblox::ChartFilter>> {
    roblox::run(roblox::chart_filters)
}
pub fn search(query: String) -> Query<Vec<Game>> {
    roblox::run(move || roblox::search(&query))
}
pub fn home(id: String) -> Query<HomeGames> {
    with_session(Some(id), |cookie| {
        roblox::home_games(&cookie.ok_or("Not signed in")?)
    })
}
pub fn events(id: String, universe: i64) -> Query<Vec<GameEvent>> {
    with_session(Some(id), move |cookie| {
        roblox::game_events(&cookie.ok_or("Not signed in")?, universe)
    })
}
pub fn mine(id: String, universe: i64) -> Query<(Option<bool>, Option<bool>, Option<bool>)> {
    with_session(Some(id), move |cookie| {
        roblox::game_mine(&cookie.ok_or("Not signed in")?, universe)
    })
}
pub type FriendList = (Result<Vec<Friend>, String>, Vec<Friend>, Vec<Shift>);
pub fn friends(id: String, user: i64) -> Receiver<FriendList> {
    with_session(Some(id), move |cookie| {
        let Some(cookie) = cookie else {
            return (Err("Not signed in".into()), vec![], vec![]);
        };
        let (mut got, requests) = roblox::both(
            || roblox::friends(&cookie, user),
            || roblox::requests(&cookie).unwrap_or_default(),
        );
        let shifts = got
            .as_mut()
            .map(|list| roblox::friend_shifts(user, list))
            .unwrap_or_default();
        (got, requests, shifts)
    })
}
