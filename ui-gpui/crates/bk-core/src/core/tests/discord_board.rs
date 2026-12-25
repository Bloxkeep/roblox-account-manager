// The status message kept up to date in Discord (app/discord.rs), against a little server of the test's own on 127.0.0.1
// (never Discord): one message posted, then edited in place; switched off and on again (or sending itself), a new one is
// posted and the old one deleted, only once the new one is there; another interval counts from now.
use std::{
    net::TcpListener,
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use super::{
    call,
    feedback::{read_request_at, write_response},
    unlock,
    window::quiet_app as app,
    Checks, PASSWORD,
};
use crate::core::{app::App, base::Stamp, rt, vault::Vault};

const HOOK: &str = "https://discord.com/api/webhooks/100000000000000001/abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_abcdef";

#[derive(Default)]
struct State {
    /// "POST", "PATCH 2…1" or "DELETE 2…1", in the order they came.
    heard: Vec<String>,
    posted: usize,
    /// What the next requests get instead of a yes, by method.
    refuse: Vec<(&'static str, u16, String)>,
}

struct Discord(Arc<Mutex<State>>);

impl Discord {
    fn new() -> Discord {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        // SAFETY: set before the App starts any thread that reads the environment.
        unsafe { std::env::set_var("BLOXKEEP_DISCORD_URL", format!("http://{}", listener.local_addr().expect("address"))) };
        let state = Arc::new(Mutex::new(State::default()));
        let keep = state.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let Some((path, got)) = read_request_at(&mut stream) else { continue };
                let mut s = keep.lock().unwrap();
                let id = path.split("/messages/").nth(1).map(String::from);
                s.heard.push(match &id {
                    Some(id) => format!("{} {id}", got.method),
                    None => got.method.clone(),
                });
                if let Some(at) = s.refuse.iter().position(|r| r.0 == got.method) {
                    let (_, status, body) = s.refuse.remove(at);
                    write_response(&mut stream, status, &body);
                } else if got.method == "DELETE" {
                    write_response(&mut stream, 204, "");
                } else {
                    let id = id.unwrap_or_else(|| {
                        s.posted += 1;
                        message(s.posted)
                    });
                    write_response(&mut stream, 200, &json!({ "id": id }).to_string());
                }
            }
        });
        Discord(state)
    }

    /// What came since the last look, once `count` requests are there (and none came after them for a moment).
    async fn heard(&self, count: usize) -> Vec<String> {
        let until = Instant::now() + Duration::from_secs(5);
        while self.0.lock().unwrap().heard.len() < count && Instant::now() < until {
            rt::sleep(Duration::from_millis(20)).await;
        }
        rt::sleep(Duration::from_millis(150)).await;
        std::mem::take(&mut self.0.lock().unwrap().heard)
    }

    fn refuse(&self, method: &'static str, status: u16, body: Value) {
        self.0.lock().unwrap().refuse.push((method, status, body.to_string()));
    }
}

fn message(n: usize) -> String {
    format!("{}", 200000000000000000u64 + n as u64)
}

async fn set(app: &Rc<App>, args: Value) {
    call(app, "setDiscord", args).await.expect("setDiscord");
}

pub async fn run(c: &mut Checks, _dir: &str) {
    let discord = Discord::new();
    Vault::create(PASSWORD, None).expect("vault").save().expect("saved");
    let (app, _said) = app();
    unlock(&app).await;
    app.set_discord_webhook(HOOK).expect("webhook");
    let start = Stamp::utc_now();
    let tick = |minutes: f64| app.tick_discord(start.plus_secs(minutes * 60.0), &[]);
    let edit = |n: usize| format!("PATCH {}", message(n));
    let delete = |n: usize| format!("DELETE {}", message(n));
    let post = || "POST".to_string();

    set(&app, json!({ "enabled": true })).await;
    set(&app, json!({ "board": true, "boardMinutes": 5 })).await;
    tick(0.1);
    let heard = discord.heard(1).await;
    c.check("switched on: one message is posted", heard == [post()], heard);

    let mut heard = Vec::new();
    for n in 1..=3 {
        tick(n as f64 * 6.0);
        heard.extend(discord.heard(1).await);
    }
    c.check("then that message is edited in place, never a new one", heard == [edit(1), edit(1), edit(1)], heard);

    set(&app, json!({ "board": true })).await;
    tick(18.5);
    let heard = discord.heard(1).await;
    c.check("switched on while on already: still the same message", heard == [edit(1)], heard);

    set(&app, json!({ "board": false })).await;
    set(&app, json!({ "board": true })).await;
    tick(19.0);
    let heard = discord.heard(2).await;
    c.check("switched off and on again: a new message, then the old one is deleted", heard == [post(), delete(1)], heard);
    tick(25.0);
    let heard = discord.heard(1).await;
    c.check("the new message is the one edited from then on", heard == [edit(2)], heard);

    set(&app, json!({ "enabled": false })).await;
    set(&app, json!({ "enabled": true })).await;
    tick(25.5);
    let heard = discord.heard(2).await;
    c.check("sending itself switched off and on again: the same, right away", heard == [post(), delete(2)], heard);

    // Discord down while the new one is posted: the old one stays until the new one is there.
    discord.refuse("POST", 503, json!({}));
    set(&app, json!({ "board": false })).await;
    set(&app, json!({ "board": true })).await;
    tick(26.0);
    let first = discord.heard(1).await;
    tick(28.0);
    let then = discord.heard(2).await;
    c.check("the old message is deleted only once the new one is there", first == [post()] && then == [post(), delete(3)], (first, then));

    // The old one was deleted by hand: nothing to say about it.
    discord.refuse("DELETE", 404, json!({ "code": 10008, "message": "Unknown Message" }));
    set(&app, json!({ "board": false })).await;
    set(&app, json!({ "board": true })).await;
    tick(28.5);
    let first = discord.heard(2).await;
    tick(34.5);
    let then = discord.heard(1).await;
    c.check("an old message deleted by hand already is no trouble", first == [post(), delete(4)] && then == [edit(5)], (first, then));

    // Discord asks to wait with the deletion: tried again.
    discord.refuse("DELETE", 429, json!({ "retry_after": 1.0 }));
    set(&app, json!({ "board": false })).await;
    set(&app, json!({ "board": true })).await;
    tick(35.0);
    let heard = discord.heard(3).await;
    c.check("a deletion Discord puts off is tried again", heard == [post(), delete(5), delete(5)], heard);

    // Another interval counts from now, not from the end of the one before.
    set(&app, json!({ "boardMinutes": 60 })).await;
    tick(35.5);
    let picked = discord.heard(1).await;
    tick(60.0);
    let waits = discord.heard(0).await;
    set(&app, json!({ "boardMinutes": 2 })).await;
    tick(60.5);
    let at_once = discord.heard(1).await;
    tick(62.6);
    let after_two = discord.heard(1).await;
    c.check(
        "another interval: updated at once, then as often as it says",
        picked == [edit(6)] && waits.is_empty() && at_once == [edit(6)] && after_two == [edit(6)],
        (picked, waits, at_once, after_two),
    );
    set(&app, json!({ "boardMinutes": 2 })).await;
    tick(62.8);
    let heard = discord.heard(0).await;
    c.check("the same interval picked again: nothing extra goes out", heard.is_empty(), heard);

    // Locked right after it was switched on again: the message there is kept up to date, none is left behind.
    call(&app, "lock", json!({})).await.expect("lock");
    let _ = discord.heard(1).await; // its last edit says locked
    unlock(&app).await;
    tick(63.0);
    tick(64.0);
    let heard = discord.heard(1).await;
    c.check("unlocked again: the same message goes on", heard == [edit(6)], heard);
}
