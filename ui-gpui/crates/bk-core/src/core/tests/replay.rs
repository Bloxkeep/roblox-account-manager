// Roblox's yearly Replay as kept in the vault (app/replay.rs): who is asked for, what is kept and for how long, and
// what the page is given. Offline: nothing is asked of Roblox.
use super::{unlock, window::quiet_app as app, Checks, PASSWORD};
use crate::core::{
    app::replay::wanted,
    base::Stamp,
    models::{Account, ReplayKept},
    roblox_api::realm,
    vault::Vault,
};
use bk_base::replay::{Answer, ReplayGame, ReplayStory};

pub async fn run(c: &mut Checks, _dir: &str) {
    let now = Stamp::utc_now();
    let story = |year: i32, n: i64| Answer::Story(Box::new(ReplayStory { year, games_played: n, top: vec![ReplayGame { universe_id: 7, name: "A".into() }], ..ReplayStory::default() }));
    let kept = |hours: f64, year: Option<i32>| ReplayKept { asked_at: Some(now.plus_secs(-hours * 3600.)), stories: year.map(|y| (y, ReplayStory::default())).into_iter().collect() };
    c.check("an account never asked for is asked for", wanted(None, 2026, now), ());
    c.check("…one without a Replay not again the same day", !wanted(Some(&kept(3., None)), 2026, now), ());
    c.check("…but a day later", wanted(Some(&kept(25., None)), 2026, now), ());
    c.check("…and one whose Replay is kept never again", !wanted(Some(&kept(900., Some(2026))), 2026, now), ());
    c.check("…till the next year's", wanted(Some(&kept(8000., Some(2026))), 2027, now), ());

    let seed = Vault::create(PASSWORD, None).expect("vault");
    {
        let mut d = seed.data();
        for (user_id, realm, cookie) in [(11, realm::GLOBAL, "x"), (12, realm::GLOBAL, "x"), (13, realm::GLOBAL, ""), (14, realm::VNG, "x"), (11, realm::GLOBAL, "x")] {
            d.accounts.push(Account { username: format!("U{user_id}"), user_id, realm: realm.to_string(), cookie: cookie.into(), ..Default::default() });
        }
    }
    seed.save().expect("saved");
    drop(seed);
    let (app, _said) = app();
    app.power.network_up.set(false);
    unlock(&app).await;

    let d = app.replays_kept().expect("unlocked");
    c.check("before Roblox has answered: no year, no accounts, the signed-out and the VNG one told apart", (d.year, d.accounts.len(), d.without, d.unasked) == (0, 0, 0, 2), &d);
    app.keep_replay(12, Answer::Without, now);
    app.keep_replay(11, story(2026, 6), now);
    let d = app.replays_kept().expect("unlocked");
    c.check("an account kept twice stands once, with its Replay", (d.year, d.accounts.len(), d.accounts[0].story.games_played) == (2026, 1, 6), &d);
    c.check("…and the one without is counted", (d.without, d.unasked) == (1, 2), &d);
    app.keep_replay(11, Answer::Without, now);
    app.keep_replay(11, Answer::Unread, now);
    c.check("a Replay kept stays when Roblox has put it away", app.replays_kept().expect("unlocked").accounts.len() == 1, ());
    let written = app.vault(|d| serde_json::to_string(&d.replays).unwrap_or_default()).expect("unlocked");
    let read: std::collections::BTreeMap<i64, ReplayKept> = serde_json::from_str(&written).unwrap_or_default();
    c.check("…and comes back as it was written", read.get(&11).and_then(|k| k.stories.get(&2026)).is_some_and(|s| s.games_played == 6 && s.top.len() == 1), &written);
    app.keep_replay(12, story(2027, 9), now);
    let d = app.replays_kept().expect("unlocked");
    c.check("the page shows the newest year any account has", (d.year, d.accounts.len(), d.accounts[0].user_id) == (2027, 1, 12), &d);
}
