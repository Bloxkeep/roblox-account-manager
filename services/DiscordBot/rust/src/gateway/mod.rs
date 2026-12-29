// Bloxkeep's Discord bot, online around the clock (the green dot) without a server of its own: a Durable Object holds the
// bot's Gateway connection on Cloudflare's free plan. One object, awake all day, is about 11,000 of the 13,000 GB-s a day
// the plan includes. Heartbeats run on the object's alarm rather than a timer, so they survive Cloudflare restarting it;
// after a restart the next alarm, or the minute's cron at the latest, connects again and resumes the session. Every
// connect, close and restart is logged, and /status says how long the bot has been online, to prove it holds up.
//
// The same object reads the news every minute (sources.rs): a Roblox build coming (from the Roblox watch, before release)
// or live, Roblox having problems or working again, a new public Bloxkeep version. Each is posted once to the channels
// servers chose with /notify (a Roblox update as a card, edited once Roblox's release notes are out), and every board
// (/board) is edited when what it shows changes. Slash commands come over HTTP (/interactions, signed by Discord), so
// they work even while the object reconnects; so do the Verify button and its form (/verify: a captcha drawn by
// captcha.rs, solved in Discord, for a role). It also counts how many people have Bloxkeep open right now (online.rs):
// the app says so to /online/ping while it's open.
//
// The JavaScript bot's object was called over RPC (stub.method(args)); here each method is a path of the object's fetch
// (js::call_object), answered by Gateway::fetch below.
use crate::discord::{self, api};
use crate::js::{self, err, obj, Kv, Sql, R};
use crate::prices::{read_prices, PRICES_EVERY, PRICES_RETRY, PRICE_SOURCES};
use crate::texts::{presence_lines, SITE};
use crate::wiki::{popular_games, read_batch, wiki_sources, WIKI_EVERY, WIKI_ITEMS_MAX, WIKI_REQUESTS_PER_TICK, WIKI_RETRY};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use worker::{durable_object, DurableObject, Env, Request, Response, State, WebSocket};

pub mod commands;
pub mod community;
pub mod feeds;
pub mod news;
pub mod online;
pub mod remote;
pub mod rpc;
pub mod weao;
use worker::worker_sys::{self, DurableObjectState};

pub const GATEWAY: &str = "wss://gateway.discord.gg";
pub const QUERY: &str = "/?v=10&encoding=json";
// Closes after which connecting again can't help (a wrong token, intents not allowed): the bot stops and says why.
pub fn fatal(code: u16) -> Option<&'static str> {
    Some(match code {
        4004 => "token refused",
        4010 => "bad shard",
        4011 => "sharding required",
        4012 => "bad API version",
        4013 => "bad intents",
        4014 => "intents not allowed",
        _ => return None,
    })
}
// Closes that end the session: the next connection identifies again instead of resuming.
pub const SESSION_GONE: [u16; 2] = [4007, 4009];
pub const MAX_EVENTS: f64 = 2000.0;
pub const MAX_BACKOFF: f64 = 60_000.0;
// Bloxkeep's releases are looked at every two minutes (the others every minute): the apps learn of a new one from
// /latest, so they update within minutes of it.
pub const RELEASE_EVERY: f64 = 2.0 * 60_000.0;
// How many looks a new release waits for its notes to be readable before it is posted without them (an hour).
pub const RELEASE_TRIES: f64 = 6.0;
/** A release to post once more (its first post went out wrong); the tests set their own with REPOST_RELEASE. */
pub const REPOST_DEFAULT: &str = "v1.0.20";
/** A Roblox build that went live without its post (small ones weren't posted then), and when it did (ms): posted once. */
pub const MISSED_BUILD: (&str, f64) = ("0.751.0.7511605", 1_798_154_268_000.0);
// An outage counts once two looks in a row say so, and is over after two that say all is well (no posts for a blip).
pub const OUTAGE_LOOKS: f64 = 2.0;
// A Roblox update posted before Roblox's notes were out: they're looked for this often, for this long, and edited in.
pub const NOTES_EVERY: f64 = 10.0 * 60_000.0;
pub const NOTES_FOR: f64 = 14.0 * 24.0 * 3600_000.0;
// The community server's channel that shows how many have Bloxkeep open: renamed at most this often (Discord allows two
// renames of a channel in ten minutes), and looked for this often while there is none (made by hand, say).
pub const COUNT_EVERY: f64 = 6.0 * 60_000.0;
pub const COUNT_LOOK: f64 = 10.0 * 60_000.0;
// The bot's object, kept in eastern North America, next to Discord: slash commands come from Discord's servers there,
// and the posts go back to them. The first object ("bot") was made where the first look at /status came from (Asia),
// which put about 200 ms of ocean on every command; this one takes over its servers' choices and boards (migrate()).
pub const OBJECT: &str = "bot-na";
pub const OLD_OBJECT: &str = "bot";
pub const PLACE: &str = "enam";
// The worker's own address: the dashboard's link (/online) points here.
pub const PUBLIC_URL: &str = "https://bloxkeep-bot.bloxkeep-app.workers.dev";
// The custom status under the bot's name changes this often, through what's true right now (texts.rs presence_lines).
pub const PRESENCE_EVERY: f64 = 20_000.0;
// What the bot hears from Discord: messages in servers, for the trap (who posted where) and the game feeds (what arrived
// in a feed channel: Message Content, a privileged intent, turned on in the Developer Portal). While Discord refuses
// Message Content (close 4014), the bot goes on without it (G::intents). A session made with other intents is not
// resumed but identified again.
pub const MESSAGES: i64 = 1 << 9;
pub const MESSAGE_CONTENT: i64 = 1 << 15;
// A captcha is good for this long, and once: a wrong answer means a new picture. Pictures a person may ask for, per window.
pub const CAPTCHA_FOR: f64 = 5.0 * 60_000.0;
pub const CAPTCHAS_PER: usize = 5;
pub const CAPTCHA_WINDOW: f64 = 10.0 * 60_000.0;
// The community server's invite (/discord) is asked Discord whether it still works at most this often.
pub const INVITE_RECHECK: f64 = 60_000.0;
// The README's downloads badge: the count is read at most every 10 minutes (the Roblox watch counts that often), and
// 5 minutes after it couldn't be.
pub const DOWNLOADS_EVERY: f64 = 10.0 * 60_000.0;
pub const DOWNLOADS_RETRY: f64 = 5.0 * 60_000.0;
// Who Bloxkeep's developers are (the application's owner, or its team's owner and admins) is asked Discord this often.
pub const DEVELOPERS_RECHECK: f64 = 10.0 * 60_000.0;
// Commands put in place without installs on people's own accounts are tried again with them this often.
pub const COMMANDS_RETRY: f64 = 60.0 * 60_000.0;

/** A link waiting for the PC to allow it. */
#[derive(Clone)]
pub struct Ask {
    pub user: String,
    pub label: String,
    pub token: String,
    pub until: f64,
    pub timer: Timer,
    pub replacing: Value,
    pub replaced_at: f64,
}

/** A code to link a PC: whose, until when it works (earlier while its app is gone), and when it ends at most. */
#[derive(Clone)]
pub struct Code {
    pub pc: String,
    pub until: f64,
    pub ends: f64,
}

/** A command's reply link, kept for the PC's later word (a preset's windows all open). */
#[derive(Clone)]
pub struct Tok {
    pub pc: String,
    pub token: String,
    pub until: f64,
}

/** A command waiting for its PC's answer. */
pub struct Waiting {
    pub pc: String,
    pub done: Rc<dyn Fn(Value)>,
    pub late: Option<Timer>,
}

/** A setTimeout that clearTimeout stops: `cancel` before it fires and it never does. */
#[derive(Clone, Default)]
pub struct Timer(Rc<std::cell::Cell<bool>>);

impl Timer {
    pub fn cancel(&self) {
        self.0.set(true);
    }
}

/** setTimeout(f, ms) */
pub fn later(ms: f64, f: impl std::future::Future<Output = ()> + 'static) -> Timer {
    let t = Timer::default();
    let gone = t.clone();
    spawn(async move {
        js::sleep(if ms.is_nan() { 0.0 } else { ms }).await;
        if !gone.0.get() {
            f.await;
        }
    });
    t
}

/** What the JavaScript object kept on `this`: lost with the instance, as it was. */
#[derive(Default)]
pub struct Mem {
    pub ws: Option<WebSocket>,
    pub ready: bool,
    pub acked: bool,
    pub interval: f64,
    pub backoff: f64,
    pub connecting: Option<js::Signal<()>>,
    pub traps: Map<String, Value>,
    /** Each person's captcha, by guild:user: its code and until when it holds. */
    pub captchas: HashMap<String, (String, f64)>,
    pub asked: HashMap<String, Vec<f64>>,
    pub codes: HashMap<String, Code>,
    pub answers: HashMap<String, Waiting>,
    pub tokens: HashMap<String, Tok>,
    pub sent: HashMap<String, Vec<f64>>,
    pub shots: HashMap<String, Vec<f64>>,
    pub names: HashMap<String, Value>,
    pub board_edits: HashMap<String, f64>,
    pub board_last: HashMap<String, Value>,
    pub emoji_making: HashMap<String, js::Signal<Result<Value, String>>>,
    pub handles: HashMap<String, String>,
    pub asking: HashMap<String, Ask>,
    pub wrong: HashMap<String, Vec<f64>>,
    /** Each socket's last messages (a WeakMap: gone with the socket). */
    pub heard: Vec<(WebSocket, Vec<f64>)>,
    pub day_key: Value,
    pub here: Map<String, Value>,
    pub drops: Vec<Value>,
    pub universes: Map<String, Value>,
    pub universe_asked: Map<String, Value>,
    pub feeds: Vec<String>,
    pub no_content: bool,
    pub session: Value,
    pub stopped: Value,
    pub retired: bool,
    pub timings: Option<Vec<Value>>,
    /** Where this object runs: None until asked, then the answer (null when it couldn't be read). */
    pub colo: Option<Value>,
    pub feeds_looked_at: Option<f64>,
    /** Bumped to stop the presence's repeating timer (clearInterval). */
    pub presence_timer: u64,
    pub extra: Map<String, Value>,
    pub developers: Option<(Vec<Value>, f64)>,
    pub community_at: Option<f64>,
    pub community_now: Option<Value>,
    pub peak: Value,
    pub banned: std::collections::HashSet<String>,
    pub ideas_seen: std::collections::HashSet<String>,
    pub channels_at: Option<f64>,
    pub channels_list: Value,
    pub features_text: Option<String>,
    pub features_at: f64,
    pub top_at: Option<f64>,
    pub top_list: Option<Vec<String>>,
    /** The book its notes' vectors were made for, its notes, their vectors. */
    pub notes_of: Option<(String, Vec<Value>, Vec<Value>)>,
    pub web_out: Option<String>,
    pub web_by: Option<(String, HashMap<String, i64>)>,
    pub book_at: Option<f64>,
    pub book_text: Option<String>,
    /** The asks looked at, oldest first (a Set kept in order). */
    pub asks_seen: Option<Vec<String>>,
    /// The private help threads (asks.rs "Ask in private"), read once from storage: (thread, whose).
    pub private: Option<Vec<(String, String)>>,
    pub pointed_at: HashMap<String, f64>,
    pub asked_at: HashMap<String, f64>,
    pub said: HashMap<String, Vec<Value>>,
    pub told_out: HashMap<String, f64>,
    pub gif_hour: Option<(f64, i64)>,
    pub emojis_at: Option<f64>,
    pub emojis: Value,
}

/** The object's insides, shared with what it starts (its connection's events, its timers). */
pub struct G {
    pub raw: DurableObjectState,
    pub env: Env,
    pub m: RefCell<Mem>,
}

#[durable_object]
pub struct Gateway {
    g: Rc<G>,
}

impl DurableObject for Gateway {
    fn new(state: State, env: Env) -> Self {
        let g = Rc::new(G { raw: state.as_raw().unchecked_ref::<JsValue>().clone().unchecked_into(), env, m: RefCell::new(Mem { acked: true, interval: 41_250.0, ..Default::default() }) });
        let start = g.clone();
        let _ = state.block_concurrency_while(async move { start.start().await.map_err(|e| worker::Error::from(js::message(&e))) });
        Gateway { g }
    }

    async fn fetch(&self, req: Request) -> worker::Result<Response> {
        self.g.clone().fetch(req).await
    }

    async fn alarm(&self) -> worker::Result<Response> {
        self.g.clone().alarm().await?;
        Response::ok("")
    }

    async fn websocket_message(&self, ws: WebSocket, message: worker::WebSocketIncomingMessage) -> worker::Result<()> {
        self.g.clone().web_socket_message(ws, message).await
    }

    async fn websocket_close(&self, ws: WebSocket, code: usize, _reason: String, _was_clean: bool) -> worker::Result<()> {
        self.g.web_socket_close(&ws, code as f64);
        Ok(())
    }

    async fn websocket_error(&self, _ws: WebSocket, _error: worker::Error) -> worker::Result<()> {
        Ok(())
    }
}

/** A token's fingerprint, so a stop remembers which token was refused without keeping the token itself. */
pub fn token_hash(token: Option<&str>) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(token.unwrap_or("").as_bytes())[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/** String(e?.message ?? e).slice(0, n) */
pub fn said(e: &worker::Error, n: usize) -> String {
    js::cut(&js::message(e), n)
}

/** A promise not waited for: run on its own (the JavaScript bot's `x().catch(…)`). */
pub fn spawn(f: impl std::future::Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(f);
}

impl G {
    pub fn state(&self) -> State {
        State::from(self.raw.unchecked_ref::<JsValue>().clone().unchecked_into::<DurableObjectState>())
    }

    pub fn sql(&self) -> Sql {
        Sql::of(&self.state())
    }

    pub fn kv(&self) -> Kv {
        Kv::of(&self.state())
    }

    /** env.NAME as text, None when it isn't set. */
    pub fn var(&self, name: &str) -> Option<String> {
        js::var(&self.env, name)
    }

    /** Number(env.NAME ?? fallback) */
    pub fn num(&self, name: &str, fallback: f64) -> f64 {
        js::var_num(&self.env, name, fallback)
    }

    /** Number(env.NAME) || fallback */
    pub fn num_or(&self, name: &str, fallback: f64) -> f64 {
        js::num_or(&self.env, name, fallback)
    }

    pub fn token(&self) -> Option<String> {
        self.var("DISCORD_TOKEN").filter(|t| !t.is_empty())
    }

    /** this.ctx.getWebSockets(tag) */
    pub fn sockets(&self, tag: Option<&str>) -> Vec<WebSocket> {
        match tag {
            Some(t) => self.state().get_websockets_with_tag(t),
            None => self.state().get_websockets(),
        }
    }

    /** The constructor's blockConcurrencyWhile. */
    async fn start(self: Rc<Self>) -> R<()> {
        let sql = self.sql();
        let kv = self.kv();
        sql.exec("CREATE TABLE IF NOT EXISTS events (at INTEGER NOT NULL, kind TEXT NOT NULL, detail TEXT)", &[])?;
        // Where each server wants its news, and which kinds; its language for the posts. A server may split the kinds
        // over several channels (Roblox's news in one, Bloxkeep's in another), each kind in one channel only.
        sql.exec(
            "CREATE TABLE IF NOT EXISTS subs (guild TEXT NOT NULL, channel TEXT NOT NULL, role TEXT,
        roblox INTEGER NOT NULL, outages INTEGER NOT NULL, bloxkeep INTEGER NOT NULL, locale TEXT, PRIMARY KEY (guild, channel))",
            &[],
        )?;
        // Made before that, with one channel per server: the same rows in the new shape.
        if sql.exec("PRAGMA table_info(subs)", &[])?.iter().filter(|c| js::truthy(js::get(c, "pk"))).count() == 1 {
            sql.exec(
                "CREATE TABLE subs_new (guild TEXT NOT NULL, channel TEXT NOT NULL, role TEXT,
          roblox INTEGER NOT NULL, outages INTEGER NOT NULL, bloxkeep INTEGER NOT NULL, locale TEXT, PRIMARY KEY (guild, channel))",
                &[],
            )?;
            sql.exec("INSERT INTO subs_new SELECT guild, channel, role, roblox, outages, bloxkeep, locale FROM subs", &[])?;
            sql.exec("DROP TABLE subs", &[])?;
            sql.exec("ALTER TABLE subs_new RENAME TO subs", &[])?;
        }
        // Each server's boards, one of each kind (status, downloads): the message edited in place, and a fingerprint of
        // what it shows now.
        sql.exec(
            "CREATE TABLE IF NOT EXISTS boards (guild TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'status', channel TEXT NOT NULL,
        message TEXT NOT NULL, locale TEXT, shown TEXT, PRIMARY KEY (guild, kind))",
            &[],
        )?;
        // Made before there were kinds, with one board per server: the same rows as status boards.
        if !sql.exec("PRAGMA table_info(boards)", &[])?.iter().any(|c| js::get(c, "name").as_str() == Some("kind")) {
            sql.exec(
                "CREATE TABLE boards_new (guild TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'status', channel TEXT NOT NULL,
          message TEXT NOT NULL, locale TEXT, shown TEXT, PRIMARY KEY (guild, kind))",
                &[],
            )?;
            sql.exec("INSERT INTO boards_new (guild, kind, channel, message, locale, shown) SELECT guild, 'status', channel, message, locale, shown FROM boards", &[])?;
            sql.exec("DROP TABLE boards", &[])?;
            sql.exec("ALTER TABLE boards_new RENAME TO boards", &[])?;
        }
        // Roblox updates posted before Roblox's notes were out, to edit them in: which release, which post, as it was made.
        sql.exec(
            "CREATE TABLE IF NOT EXISTS waiting (release INTEGER NOT NULL, kind TEXT NOT NULL, build TEXT NOT NULL,
        channel TEXT NOT NULL, message TEXT NOT NULL, locale TEXT, role TEXT, at INTEGER NOT NULL)",
            &[],
        )?;
        // Each server's trap channel (/setup): who posts there is banned, unless an owner or one of these roles.
        sql.exec("CREATE TABLE IF NOT EXISTS traps (guild TEXT PRIMARY KEY, channel TEXT NOT NULL, exempt TEXT NOT NULL, owner TEXT, log TEXT)", &[])?;
        let mut traps = Map::new();
        for mut t in sql.exec("SELECT * FROM traps", &[])? {
            let exempt = js::parse(&js::string(js::get(&t, "exempt"))).ok_or_else(|| err("Unexpected token in JSON"))?;
            t["exempt"] = exempt;
            traps.insert(js::string(js::get(&t, "guild")), t);
        }
        // Each server's verification (/verify): the role whoever solves the captcha gets, and the button's message.
        sql.exec("CREATE TABLE IF NOT EXISTS verify (guild TEXT PRIMARY KEY, channel TEXT NOT NULL, role TEXT NOT NULL, message TEXT)", &[])?;
        // The Bloxkeep apps open now (online.rs): each one's id, until when it counts as online (its next beat is due well
        // before), its version and language, and what it said it plays (`state`: its games, accounts, board name, theme,
        // Watch remotely: online.rs KEPT). Kept on disk only so that a restart doesn't make everyone vanish, or their games
        // and themes go blank, until their next beat (minutes apart once many are online); a row goes once it's stale.
        sql.exec("CREATE TABLE IF NOT EXISTS online (id TEXT PRIMARY KEY, until INTEGER NOT NULL, app TEXT NOT NULL, lang TEXT NOT NULL, state TEXT)", &[])?;
        if !sql.exec("PRAGMA table_info(online)", &[])?.iter().any(|c| js::get(c, "name").as_str() == Some("state")) {
            sql.exec("ALTER TABLE online ADD COLUMN state TEXT", &[])?;
        }
        // The most online at once on each day (Vietnam time), and when.
        sql.exec("CREATE TABLE IF NOT EXISTS peaks (day TEXT PRIMARY KEY, peak INTEGER NOT NULL, at INTEGER NOT NULL)", &[])?;
        // How many different PCs had Bloxkeep open on each day (Vietnam time). The day's list holds each one's id scrambled
        // with that day's key (dayKey: random, made for the day), and the list and the key go once the day is over, so
        // nothing leads back to an id or links one day's list to another's: only each day's number stays.
        sql.exec("CREATE TABLE IF NOT EXISTS seen (day TEXT NOT NULL, key TEXT NOT NULL, PRIMARY KEY (day, key))", &[])?;
        sql.exec("CREATE TABLE IF NOT EXISTS people (day TEXT PRIMARY KEY, n INTEGER NOT NULL)", &[])?;
        // Who stays, counted the same way (numbers per day, nothing per PC): new installs (an app's first "open"), the
        // day's people by how long they've had Bloxkeep, and removals by reason (from the uninstaller).
        sql.exec("CREATE TABLE IF NOT EXISTS installs (day TEXT PRIMARY KEY, n INTEGER NOT NULL)", &[])?;
        // Of those, the PCs that had Bloxkeep before and removed it (the app's first beat says `back`): a number per day.
        sql.exec("CREATE TABLE IF NOT EXISTS returns (day TEXT PRIMARY KEY, n INTEGER NOT NULL)", &[])?;
        // The PCs that had Watch remotely on that day, each once.
        sql.exec("CREATE TABLE IF NOT EXISTS watchers (day TEXT PRIMARY KEY, n INTEGER NOT NULL)", &[])?;
        sql.exec("CREATE TABLE IF NOT EXISTS ages (day TEXT NOT NULL, age TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (day, age))", &[])?;
        // PCs in each update state a day (online.rs UPDATES).
        sql.exec("CREATE TABLE IF NOT EXISTS updates (day TEXT NOT NULL, state TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (day, state))", &[])?;
        sql.exec("CREATE TABLE IF NOT EXISTS removals (day TEXT NOT NULL, why TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (day, why))", &[])?;
        // Removals by how long the PC had Bloxkeep (kind "age") and by the version removed ("app"), when the uninstaller says.
        sql.exec(
            "CREATE TABLE IF NOT EXISTS removed_from (day TEXT NOT NULL, kind TEXT NOT NULL, value TEXT NOT NULL,
        n INTEGER NOT NULL, PRIMARY KEY (day, kind, value))",
            &[],
        )?;
        // Bloxkeep on people's PCs, controlled from Discord (remote.rs): each PC linked to one Discord account, and the
        // PC's name as its app last said it (to name it while it's offline).
        sql.exec("CREATE TABLE IF NOT EXISTS pc_names (pc TEXT PRIMARY KEY, accounts TEXT NOT NULL, presets TEXT NOT NULL)", &[])?;
        sql.exec("CREATE TABLE IF NOT EXISTS links (pc TEXT PRIMARY KEY, user TEXT NOT NULL, label TEXT NOT NULL, at INTEGER NOT NULL)", &[])?;
        // Live game stats cards (/pc stats live): a DM message the PC's numbers are edited into, until `until`.
        sql.exec(
            "CREATE TABLE IF NOT EXISTS stat_boards (id TEXT PRIMARY KEY, pc TEXT NOT NULL, user TEXT NOT NULL, channel TEXT NOT NULL,
        message TEXT NOT NULL, game TEXT NOT NULL, until INTEGER NOT NULL)",
            &[],
        )?;
        // The bot's own emojis made from pictures in /pc stats cards (emojis.rs): a picture's KEY → the emoji, and when it
        // was last used (the least used lately go past MAX_EMOJIS).
        sql.exec("CREATE TABLE IF NOT EXISTS app_emojis (key TEXT PRIMARY KEY, id TEXT NOT NULL, name TEXT NOT NULL, used INTEGER NOT NULL)", &[])?;
        // An app's "ping" keeping its socket open is answered without waking anything.
        if let Ok(pair) = worker_sys::WebSocketRequestResponsePair::new("ping", "pong") {
            self.state().set_websocket_auto_response(&pair);
        }
        let day_key = kv.get("dayKey").await?; // { day, key }
        let mut here = Map::new();
        for r in sql.exec("SELECT * FROM online", &[])? {
            let mut h = obj(vec![("until", js::get(&r, "until").clone()), ("app", js::get(&r, "app").clone()), ("lang", js::get(&r, "lang").clone())]);
            if let Some(Value::Object(kept)) = js::get(&r, "state").as_str().and_then(|s| serde_json::from_str::<Value>(s).ok()) {
                for k in crate::online::KEPT {
                    if let Some(v) = kept.get(*k) {
                        h[*k] = v.clone();
                    }
                }
            }
            here.insert(js::string(js::get(&r, "id")), h);
        }
        // What the apps play (online.rs community_of): their drops of the last minutes in memory alone; the names of the
        // games (Roblox universes) kept, read from Roblox once each.
        sql.exec("CREATE TABLE IF NOT EXISTS universes (id INTEGER PRIMARY KEY, name TEXT, place INTEGER, at INTEGER NOT NULL)", &[])?;
        let mut universes = Map::new();
        for r in sql.exec("SELECT * FROM universes WHERE name IS NOT NULL", &[])? {
            universes.insert(js::string(js::get(&r, "id")), obj(vec![("name", js::get(&r, "name").clone()), ("place", js::get(&r, "place").clone())]));
        }
        // Game feeds (feeds.rs): the hidden channels whose messages are kept, and the last RAW_KEPT of each, as they came.
        sql.exec("CREATE TABLE IF NOT EXISTS feeds (channel TEXT PRIMARY KEY, guild TEXT NOT NULL, name TEXT NOT NULL, at INTEGER NOT NULL)", &[])?;
        sql.exec("CREATE TABLE IF NOT EXISTS feed_raw (channel TEXT NOT NULL, at INTEGER NOT NULL, data TEXT NOT NULL)", &[])?;
        // A feed shown in the apps (/feed show): its game (and that game's place on Roblox) and what it is; its cards.
        for column in ["game TEXT", "title TEXT", "place INTEGER"] {
            let _ = sql.exec(&format!("ALTER TABLE feeds ADD COLUMN {column}"), &[]); // there already
        }
        sql.exec(
            "CREATE TABLE IF NOT EXISTS feed_cards (channel TEXT NOT NULL, id TEXT NOT NULL, at INTEGER NOT NULL,
        data TEXT NOT NULL, PRIMARY KEY (channel, id))",
            &[],
        )?;
        // The Wiki tab (wiki.rs): each game's items as last read whole, and the read under way (swapped in once complete).
        for table in ["wiki_items", "wiki_stage"] {
            sql.exec(
                &format!(
                    "CREATE TABLE IF NOT EXISTS {table} (game TEXT NOT NULL, id TEXT NOT NULL, cat TEXT NOT NULL, n INTEGER NOT NULL,
          data TEXT NOT NULL, PRIMARY KEY (game, id))"
                ),
                &[],
            )?;
        }
        let feeds: Vec<String> = sql.exec("SELECT channel FROM feeds", &[])?.iter().map(|r| js::string(js::get(r, "channel"))).collect();
        let no_content = js::truthy(&kv.get("noContent").await?); // Discord refused Message Content: not asked for
        let session = kv.get("session").await?; // { id, url, seq }
        let stopped = kv.get("stopped").await?;
        let retired = js::truthy(&kv.get("retired").await?); // handed over to the object that replaced it
        {
            let mut m = self.m.borrow_mut();
            m.traps = traps;
            m.day_key = day_key;
            m.here = here;
            m.universes = universes;
            let mut seen = Vec::new();
            for f in feeds {
                if !seen.contains(&f) {
                    seen.push(f);
                }
            }
            m.feeds = seen;
            m.no_content = no_content;
            m.session = session;
            m.stopped = stopped;
            m.retired = retired;
        }
        // A new instance: the first one, or Cloudflare restarted the object (the connection went with it). The time of the
        // old one's last heartbeat answer marks when it stopped being online.
        let last = kv.get("lastBeat").await?;
        self.log("woke", &if last.is_null() { String::new() } else { js::string(&last) });
        // Woken by anything (a deploy, a restart, a look at /status): connect in a moment rather than at the next cron.
        let (stopped, retired) = {
            let m = self.m.borrow();
            (js::truthy(&m.stopped), m.retired)
        };
        if self.token().is_some() && !stopped && !retired && kv.get_alarm().await?.is_none() {
            kv.set_alarm(js::now() + 1000.0).await?;
        }
        Ok(())
    }

    /** From the cron, every minute: connected, or connecting now. Stopped by a refused token, it starts over once the token is another. */
    pub async fn ensure(self: Rc<Self>, version: &Value) -> R<()> {
        // After a deploy the object goes on with the code it started with for as long as its connection is open (20 minutes
        // and more); the cron, already the new code, says which version that is, and an older object starts over on it.
        let mine = js::from_js(&js::binding(&self.env, "CF_VERSION"));
        let mine = js::get(&mine, "id");
        if js::truthy(version) && js::truthy(mine) && version != mine {
            let raw: &JsValue = self.raw.as_ref();
            if let Ok(f) = js_sys::Reflect::get(raw, &JsValue::from_str("abort")) {
                let _ = f.unchecked_into::<js_sys::Function>().call1(raw, &JsValue::from_str("a newer version of the bot was deployed"));
            }
            return Ok(());
        }
        self.count_here(js::now()); // the apps that stopped saying they're open, forgotten
        if self.token().is_none() || self.m.borrow().retired {
            return Ok(()); // not set yet (the worker's settings): nothing to connect with
        }
        let stopped_token = js::get(&self.m.borrow().stopped, "token").clone();
        if js::truthy(&self.m.borrow().stopped) && stopped_token != Value::String(token_hash(self.token().as_deref())) {
            self.restart().await?;
        }
        if js::truthy(&self.m.borrow().stopped) {
            return Ok(());
        }
        if self.m.borrow().ws.is_none() {
            self.clone().connect().wait().await;
        } else if self.kv().get_alarm().await?.is_none() {
            let interval = self.m.borrow().interval;
            self.kv().set_alarm(js::now() + interval).await?;
        }
        // No news posted before the old object handed over its servers' choices (it then posts nothing more).
        if !self.migrate().await? {
            return Ok(());
        }
        self.register_commands().await?;
        self.clone().poll().await?;
        if let Err(e) = self.refresh_prices(false).await {
            self.log("prices", &said(&e, 200));
        }
        if let Err(e) = self.refresh_wiki().await {
            self.log("wiki", &said(&e, 200));
        }
        if let Err(e) = self.refresh_weao(false).await {
            self.log("weao", &said(&e, 200));
        }
        if let Err(e) = self.clone().drop_gone_feeds(false).await {
            self.log("feed", &said(&e, 200));
        }
        if let Err(e) = self.name_universes(js::now()).await {
            self.log("games", &said(&e, 200));
        }
        Ok(())
    }

    // ───────────────────────────── moving ─────────────────────────────

    /**
     * Once: the old object's servers' choices, boards, news state and log copied here, and the old one told to stop (it
     * drops its connection and never connects again). Tried again every minute until the old one answers: just after a
     * deploy it may still run code from before this existed. True once done (or when there is nothing to take over).
     */
    pub async fn migrate(&self) -> R<bool> {
        let kv = self.kv();
        if js::truthy(&kv.get("migrated").await?) {
            return Ok(true);
        }
        let name = self.var("OLD_OBJECT_NAME").unwrap_or_else(|| OLD_OBJECT.into());
        if !name.is_empty() {
            let ns = self.env.durable_object("GATEWAY")?;
            let old = ns.id_from_name(&name)?;
            if old != self.state().id() {
                let data = match js::call_object(&self.env, "GATEWAY", &name, "retire", &Value::Null).await {
                    Ok(d) => d,
                    Err(e) => {
                        self.log("migrate failed", &said(&e, 200));
                        return Ok(false);
                    }
                };
                let sql = self.sql();
                for k in ["subs", "boards", "events"] {
                    if !js::get(&data, k).is_array() {
                        return Err(err(format!("data.{k} is not iterable")));
                    }
                }
                let list = |k: &str| js::get(&data, k).as_array().cloned().unwrap_or_default();
                // Choices made here meanwhile win over the old ones.
                for s in list("subs") {
                    let f = |k: &str| js::get(&s, k).clone();
                    sql.exec(
                        "INSERT OR IGNORE INTO subs (guild, channel, role, roblox, outages, bloxkeep, locale) VALUES (?, ?, ?, ?, ?, ?, ?)",
                        &[f("guild"), f("channel"), f("role"), f("roblox"), f("outages"), f("bloxkeep"), f("locale")],
                    )?;
                }
                for b in list("boards") {
                    let f = |k: &str| js::get(&b, k).clone();
                    sql.exec("INSERT OR IGNORE INTO boards (guild, channel, message, locale, shown) VALUES (?, ?, ?, ?, ?)", &[f("guild"), f("channel"), f("message"), f("locale"), f("shown")])?;
                }
                for e in list("events") {
                    sql.exec("INSERT INTO events (at, kind, detail) VALUES (?, ?, ?)", &[js::get(&e, "at").clone(), js::get(&e, "kind").clone(), js::get(&e, "detail").clone()])?;
                }
                let snap = js::get(&data, "snap");
                if js::truthy(snap) && !js::truthy(&kv.get("snap").await?) {
                    kv.put("snap", snap).await?;
                }
                self.log("migrated", &format!("{} subscriptions, {} boards", list("subs").len(), list("boards").len()));
            }
        }
        kv.put("migrated", &Value::Bool(true)).await?;
        Ok(true)
    }

    /** The old object's side: everything it holds, handed over, and it stops for good. */
    pub async fn retire(&self) -> R<Value> {
        self.m.borrow_mut().retired = true;
        let kv = self.kv();
        kv.put("retired", &Value::Bool(true)).await?;
        kv.delete_alarm().await?;
        self.drop_ws(1000);
        self.log("retired", "handed over");
        let sql = self.sql();
        let snap = kv.get("snap").await?;
        Ok(obj(vec![
            ("subs", Value::Array(sql.exec("SELECT * FROM subs", &[])?)),
            ("boards", Value::Array(sql.exec("SELECT * FROM boards", &[])?)),
            ("events", Value::Array(sql.exec("SELECT at, kind, detail FROM events ORDER BY at, rowid", &[])?)),
            ("snap", snap),
        ]))
    }

    /**
     * Where the app's Discord button goes (/discord): an invite into Bloxkeep's community server that never expires, made
     * by the bot in the channel newcomers see (the /verify channel). Made again whenever it stops working (someone deleted
     * it, or Discord dropped it); while that can't be done, Bloxkeep's website.
     */
    pub async fn invite(&self) -> R<String> {
        let Some(guild) = self.var("COMMUNITY_GUILD").filter(|g| !g.is_empty()) else { return Ok(SITE.into()) };
        if self.token().is_none() {
            return Ok(SITE.into());
        }
        let recheck = self.num("INVITE_RECHECK_MS", INVITE_RECHECK);
        let kv = self.kv();
        let kept = kv.get("invite").await?; // { code, checked }
        let code = js::string(js::get(&kept, "code"));
        if js::truthy(&kept) && js::now() - js::number(js::get(&kept, "checked")) < recheck {
            return Ok(format!("https://discord.gg/{code}"));
        }
        if js::truthy(&kept) {
            // Only "unknown invite" means it's gone; Discord being slow or busy doesn't.
            let check = api(&self.env, "GET", &format!("/invites/{code}"), None, &[]).await?;
            if check.status_code() != 404 {
                if (200..300).contains(&check.status_code()) {
                    kv.put("invite", &obj(vec![("code", js::get(&kept, "code").clone()), ("checked", js::n(js::now()))])).await?;
                }
                return Ok(format!("https://discord.gg/{code}"));
            }
        }
        let channel = self.sql().exec("SELECT channel FROM verify WHERE guild = ?", &[guild.into()])?.first().map(|r| js::get(r, "channel").clone()).unwrap_or(Value::Null);
        if !js::truthy(&channel) {
            return Ok(SITE.into());
        }
        let reason = js::encode_uri_component("The invite behind the Bloxkeep app's Discord button");
        let mut res = api(
            &self.env,
            "POST",
            &format!("/channels/{}/invites", js::string(&channel)),
            Some(&json!({ "max_age": 0, "max_uses": 0, "unique": true })),
            &[("X-Audit-Log-Reason", &reason)],
        )
        .await?;
        if !(200..300).contains(&res.status_code()) {
            self.log("invite failed", &format!("HTTP {}", res.status_code()));
            return Ok(SITE.into());
        }
        let made = js::get(&js::json(&mut res).await?, "code").clone();
        kv.put("invite", &obj(vec![("code", made.clone()), ("checked", js::n(js::now()))])).await?;
        let made = js::string(&made);
        self.log("invite", &if js::truthy(&kept) { format!("{code} stopped working, made {made}") } else { format!("made {made}") });
        Ok(format!("https://discord.gg/{made}"))
    }

    /**
     * The install files' downloads for the README's badge (null before the count was first read): the Roblox watch's
     * count (sources.rs read_install_downloads), read at most every 10 minutes. When it can't be read, the last count stays
     * rather than the badge going to "unknown".
     */
    pub async fn downloads(&self) -> R<Value> {
        let every = self.num("DOWNLOADS_EVERY_MS", DOWNLOADS_EVERY);
        let kv = self.kv();
        let mut kept = kv.get("downloads").await?;
        if kept.is_null() {
            kept = json!({ "n": null, "next": 0 });
        }
        if js::now() < js::number(js::get(&kept, "next")) {
            return Ok(js::get(&kept, "n").clone());
        }
        match crate::sources::read_install_downloads(&self.env).await {
            Ok(n) => {
                kept["n"] = js::n(n);
                kept["next"] = js::n(js::now() + every);
            }
            Err(e) => {
                kept["next"] = js::n(js::now() + js::min(every, DOWNLOADS_RETRY));
                self.log("downloads", &js::message(&e));
            }
        }
        kv.put("downloads", &kept).await?;
        Ok(js::get(&kept, "n").clone())
    }

    // ───────────────────────────── prices ─────────────────────────────

    /** A feed channel no more: what it got is forgotten, and the apps lose its cards. */
    pub async fn forget_feed(&self, channel: &str) -> R<()> {
        let sql = self.sql();
        let shown = sql.exec("SELECT game FROM feeds WHERE channel = ?", &[channel.into()])?.first().map(|r| js::get(r, "game").clone()).unwrap_or(Value::Null);
        sql.exec("DELETE FROM feeds WHERE channel = ?", &[channel.into()])?;
        sql.exec("DELETE FROM feed_raw WHERE channel = ?", &[channel.into()])?;
        sql.exec("DELETE FROM feed_cards WHERE channel = ?", &[channel.into()])?;
        self.m.borrow_mut().feeds.retain(|c| c != channel);
        if js::truthy(&shown) {
            let now = self.feeds_now().await?;
            self.to_feed_sockets(&now);
        }
        Ok(())
    }

    /**
     * Feed channels deleted in Discord are forgotten (2026-11-06: Deepwoken's was deleted and stayed in the apps; /feed
     * remove can't pick a deleted channel). Looked at once an hour, and on /feed list.
     */
    pub async fn drop_gone_feeds(self: Rc<Self>, now: bool) -> R<()> {
        if !now && js::now() - self.m.borrow().feeds_looked_at.unwrap_or(0.0) < 3600_000.0 {
            return Ok(());
        }
        self.m.borrow_mut().feeds_looked_at = Some(js::now());
        let feeds = self.m.borrow().feeds.clone();
        for channel in feeds {
            let res = api(&self.env, "GET", &format!("/channels/{channel}"), None, &[]).await?;
            if res.status_code() == 404 {
                self.forget_feed(&channel).await?;
                self.log("feed", &format!("gone {channel}"));
            }
        }
        Ok(())
    }

    /**
     * The games' price lists (prices.rs), each read once a day (an hour after a failed read; now with /feed prices). The
     * apps ask for them in their Wiki tab (/wiki). A failed read keeps the last list. Returns what happened to each source.
     */
    pub async fn refresh_prices(&self, force: bool) -> R<Vec<Value>> {
        let every = self.num("PRICES_EVERY_MS", PRICES_EVERY);
        let mut done = Vec::new();
        let kv = self.kv();
        for source in PRICE_SOURCES {
            let key = format!("prices:{}", source.game);
            let mut kept = kv.get(&key).await?;
            if kept.is_null() {
                kept = json!({ "at": 0, "next": 0, "items": [] });
            }
            if !force && js::now() < js::number(js::get(&kept, "next")) {
                continue;
            }
            let api_url = self.var("PRICES_API").filter(|a| !a.is_empty()).unwrap_or_else(|| source.api.into());
            match read_prices(source, &api_url).await {
                Ok(items) => {
                    let items = Value::Array(items);
                    let changed = js::stringify(&items) != js::stringify(js::get(&kept, "items"));
                    let n = items.as_array().map_or(0, |a| a.len());
                    crate::ideas::assign(&mut kept, &obj(vec![("at", js::n(js::now())), ("next", js::n(js::now() + every)), ("items", items), ("error", Value::Null)]));
                    kv.put(&key, &kept).await?;
                    self.log("prices", &format!("{}: {n} items{}", source.game, if changed { "" } else { ", unchanged" }));
                    done.push(obj(vec![("source", source.value()), ("n", Value::from(n)), ("changed", Value::Bool(changed))]));
                }
                Err(e) => {
                    kept["next"] = js::n(js::now() + js::min(every, PRICES_RETRY));
                    kept["error"] = Value::String(said(&e, 200));
                    kv.put(&key, &kept).await?;
                    self.log("prices", &format!("{}: {}", source.game, js::string(&kept["error"])));
                    let n = js::get(&kept, "items").as_array().map_or(0, |a| a.len());
                    done.push(obj(vec![("source", source.value()), ("error", kept["error"].clone()), ("n", Value::from(n))]));
                }
            }
        }
        Ok(done)
    }

    /** A list as the apps get it: where it's from, when it was read, its items (pictures through /prices/img). */
    pub fn prices_of(&self, source: &crate::prices::PriceSource, kept: &Value) -> Value {
        let base = self.var("PUBLIC_URL").filter(|b| !b.is_empty()).unwrap_or_else(|| PUBLIC_URL.into());
        let items: Vec<Value> = js::get(kept, "items")
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|mut i| {
                let img = js::get(&i, "img").clone();
                i["img"] = if js::truthy(&img) { Value::String(format!("{base}/prices/img?u={}", js::encode_uri_component(&js::string(&img)))) } else { Value::Null };
                i
            })
            .collect();
        obj(vec![("source", obj(vec![("name", source.name.into()), ("url", source.site.into())])), ("at", js::get(kept, "at").clone()), ("items", Value::Array(items))])
    }

    // ───────────────────────────── wiki ─────────────────────────────

    /**
     * The games' wikis (wiki.rs), each read whole once a day, a few requests a minute (the cron's tick) so no tick does
     * much: pages go into wiki_stage and replace a game's items once all its categories came. A failed read drops the read
     * under way, keeps the last items and tries again in an hour.
     */
    pub async fn refresh_wiki(&self) -> R<()> {
        let sql = self.sql();
        let now = js::now();
        let kv = self.kv();
        let mut state = kv.get("wiki").await?;
        if state.is_null() {
            state = json!({ "next": 0, "at": {}, "job": null, "error": null });
        }
        if !js::truthy(js::get(&state, "job")) {
            if now < js::number(js::get(&state, "next")) {
                return Ok(());
            }
            sql.exec("DELETE FROM wiki_stage", &[])?;
            state["job"] = json!({ "s": 0, "c": 0, "cont": null });
        }
        let sources = wiki_sources();
        let budget = self.num("WIKI_REQUESTS", WIKI_REQUESTS_PER_TICK as f64);
        let wiki_api = self.var("WIKI_API").filter(|a| !a.is_empty());
        let mut n = 0.0;
        let run: R<()> = async {
            while n < budget && js::truthy(js::get(&state, "job")) {
                n += 1.0;
                let s = js::number(&state["job"]["s"]) as usize;
                let c = js::number(&state["job"]["c"]) as usize;
                let source = &sources[s];
                let cats = js::get(source, "cats").as_array().cloned().unwrap_or_default();
                let cat = js::string(&cats[c]);
                let cont = js::get(&state["job"], "cont").clone();
                let batch = read_batch(source, &cat, if js::truthy(&cont) { Some(&cont) } else { None }, wiki_api.as_deref()).await?;
                let game = js::get(source, "game").clone();
                let mut count = js::number(js::get(&sql.exec("SELECT COUNT(*) AS n FROM wiki_stage WHERE game = ?", &[game.clone()])?[0], "n"));
                for item in &batch.items {
                    if count < WIKI_ITEMS_MAX as f64
                        && sql.written(
                            "INSERT OR IGNORE INTO wiki_stage VALUES (?, ?, ?, ?, ?)",
                            &[game.clone(), js::get(item, "id").clone(), js::get(item, "cat").clone(), js::n(count), Value::String(js::stringify(item))],
                        )? > 0.0
                    {
                        count += 1.0;
                    }
                }
                if let Some(next) = batch.next.filter(js::truthy) {
                    state["job"]["cont"] = next;
                    continue;
                }
                state["job"]["cont"] = Value::Null;
                state["job"]["c"] = Value::from(c + 1);
                if c + 1 < cats.len() {
                    continue;
                }
                // The game read whole: its items now.
                sql.exec("DELETE FROM wiki_items WHERE game = ?", &[game.clone()])?;
                sql.exec("INSERT INTO wiki_items SELECT * FROM wiki_stage WHERE game = ?", &[game.clone()])?;
                sql.exec("DELETE FROM wiki_stage WHERE game = ?", &[game.clone()])?;
                if !state["at"].is_object() {
                    return Err(err(format!("Cannot set properties of {} (setting '{}')", if state["at"].is_null() { "null" } else { "undefined" }, js::string(&game))));
                }
                state["at"][js::string(&game)] = js::n(js::now());
                self.log("wiki", &format!("{}: {} items", js::string(&game), js::num_str(count)));
                state["job"]["c"] = Value::from(0);
                state["job"]["s"] = Value::from(s + 1);
                if s + 1 >= sources.len() {
                    state["job"] = Value::Null;
                    state["error"] = Value::Null;
                    state["next"] = js::n(js::now() + self.num("WIKI_EVERY_MS", WIKI_EVERY));
                }
            }
            Ok(())
        }
        .await;
        if let Err(e) = run {
            let s = js::number(&state["job"]["s"]) as usize;
            let game = sources.get(s).map(|g| js::string(js::get(g, "game"))).unwrap_or_else(|| "undefined".into());
            state["error"] = Value::String(format!("{game}: {}", said(&e, 160)));
            self.log("wiki", &js::string(&state["error"]));
            sql.exec("DELETE FROM wiki_stage", &[])?;
            state["job"] = Value::Null;
            state["next"] = js::n(js::now() + js::min(self.num("WIKI_EVERY_MS", WIKI_EVERY), WIKI_RETRY));
        }
        kv.put("wiki", &state).await?;
        Ok(())
    }

    /** The Wiki tab's games: those with a price list or items, in that order, with how many and when they were read. */
    pub async fn wiki_index(&self) -> R<Value> {
        let mut games: Vec<Value> = Vec::new();
        let mut counts = Map::new();
        for r in self.sql().exec("SELECT game, COUNT(*) AS n FROM wiki_items GROUP BY game", &[])? {
            counts.insert(js::string(js::get(&r, "game")), js::get(&r, "n").clone());
        }
        let wiki = self.kv().get("wiki").await?;
        let at = js::get(&wiki, "at").clone();
        // Every game comes with its wiki: the app opens it straight away (popular_games, else the source's own).
        let popular = popular_games();
        let wiki_of = |id: &str, own: Value| popular.iter().find(|g| js::get(g, "game").as_str() == Some(id)).map(|g| js::get(g, "wiki").clone()).filter(|w| !w.is_null()).unwrap_or(own);
        for source in PRICE_SOURCES {
            let kept = self.kv().get(&format!("prices:{}", source.game)).await?;
            let n = js::get(&kept, "items").as_array().map_or(0, |a| a.len());
            if n > 0 {
                games.push(obj(vec![
                    ("id", source.game.into()),
                    ("name", source.title.into()),
                    ("place", source.place.map(js::n).unwrap_or(Value::Null)),
                    ("kind", "prices".into()),
                    ("count", Value::from(n)),
                    ("at", js::get(&kept, "at").clone()),
                    ("wiki", wiki_of(source.game, Value::Null)),
                ]));
            }
        }
        for source in wiki_sources() {
            let game = js::string(js::get(&source, "game"));
            let count = counts.get(&game).cloned().unwrap_or(Value::Null);
            if js::truthy(&count) {
                games.push(obj(vec![
                    ("id", game.clone().into()),
                    ("name", js::get(&source, "name").clone()),
                    ("place", js::get(&source, "place").clone()),
                    ("kind", "wiki".into()),
                    ("count", count),
                    ("at", js::get(&at, &game).clone()),
                    ("wiki", wiki_of(&game, js::get(&source, "wiki").clone())),
                ]));
            }
        }
        // The rest of the games everyone sees.
        for g in &popular {
            if !games.iter().any(|had| js::get(had, "id") == js::get(g, "game")) {
                games.push(obj(vec![
                    ("id", js::get(g, "game").clone()),
                    ("name", js::get(g, "name").clone()),
                    ("place", js::get(g, "place").clone()),
                    ("kind", "game".into()),
                    ("count", Value::from(0)),
                    ("at", Value::Null),
                    ("wiki", js::get(g, "wiki").clone()),
                ]));
            }
        }
        Ok(obj(vec![("games", Value::Array(games))]))
    }

    /** One game of the Wiki tab: its price list, or its wiki's items in the order read (categories in the source's order). */
    pub async fn wiki_game(&self, id: &str) -> R<Value> {
        if let Some(prices) = PRICE_SOURCES.iter().find(|s| s.game == id) {
            let kept = self.kv().get(&format!("prices:{id}")).await?;
            if js::get(&kept, "items").as_array().map_or(0, |a| a.len()) == 0 {
                return Ok(Value::Null);
            }
            let mut out = obj(vec![("id", id.into()), ("name", prices.title.into()), ("kind", "prices".into())]);
            crate::ideas::assign(&mut out, &self.prices_of(prices, &kept));
            return Ok(out);
        }
        let Some(source) = wiki_sources().into_iter().find(|s| js::get(s, "game").as_str() == Some(id)) else { return Ok(Value::Null) };
        let mut items = Vec::new();
        for r in self.sql().exec("SELECT data FROM wiki_items WHERE game = ? ORDER BY n", &[id.into()])? {
            items.push(js::parse(&js::string(js::get(&r, "data"))).ok_or_else(|| err("Unexpected token in JSON"))?);
        }
        if items.is_empty() {
            return Ok(Value::Null);
        }
        let wiki = self.kv().get("wiki").await?;
        let at = js::get(js::get(&wiki, "at"), id).clone();
        let cats: Vec<Value> = js::get(&source, "cats").as_array().cloned().unwrap_or_default().into_iter().filter(|c| items.iter().any(|i| js::get(i, "cat") == c)).collect();
        Ok(obj(vec![
            ("id", id.into()),
            ("name", js::get(&source, "name").clone()),
            ("kind", "wiki".into()),
            ("at", at),
            ("source", obj(vec![("name", js::get(&source, "title").clone()), ("url", js::get(&source, "wiki").clone())])),
            ("license", json!({ "name": "CC BY-SA", "url": "https://creativecommons.org/licenses/by-sa/3.0/" })),
            ("cats", Value::Array(cats)),
            ("items", Value::Array(items)),
        ]))
    }

    /** Whether a picture may go through /prices/img: only one an item of a list has now. */
    pub async fn price_image(&self, url: &Value) -> R<bool> {
        for source in PRICE_SOURCES {
            let kept = self.kv().get(&format!("prices:{}", source.game)).await?;
            if js::get(&kept, "items").as_array().is_some_and(|l| l.iter().any(|i| js::get(i, "img") == url)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /** How long a slash command took between Cloudflare's edge and this object, and where it entered (for /status). */
    pub fn note_interaction(&self, colo: &Value, name: &Value, ms: &Value) {
        let mut m = self.m.borrow_mut();
        let t = m.timings.get_or_insert_with(Vec::new);
        t.push(obj(vec![("at", js::iso(js::now()).into()), ("colo", colo.clone()), ("name", name.clone()), ("ms", ms.clone())]));
        let over = t.len().saturating_sub(20);
        t.drain(0..over);
    }

    /** Where this object runs (Cloudflare's code for the place, "IAD", "SIN"…), asked once per instance. */
    pub async fn place(&self) -> Value {
        if let Some(c) = self.m.borrow().colo.clone() {
            return c;
        }
        let url = self.var("TRACE_URL").filter(|u| !u.is_empty()).unwrap_or_else(|| "https://www.cloudflare.com/cdn-cgi/trace".into());
        let colo = match js::get_url(&url, &[]).await {
            Ok(mut res) => match res.text().await {
                Ok(trace) => {
                    let re = js::re_m(&format!("{}colo=([A-Za-z0-9_]+)", js::BOL));
                    re.captures(&trace).ok().flatten().and_then(|c| c.get(1).map(|m| Value::String(m.as_str().to_string()))).unwrap_or(Value::Null)
                }
                Err(_) => Value::Null,
            },
            Err(_) => Value::Null,
        };
        self.m.borrow_mut().colo = Some(colo.clone());
        colo
    }

    // ───────────────────────────── commands ─────────────────────────────

    /** The slash commands, put in place with Discord again whenever their list (discord.rs) changes. */
    pub async fn register_commands(&self) -> R<()> {
        let Some(app) = self.var("DISCORD_APP_ID").filter(|a| !a.is_empty()) else { return Ok(()) };
        let commands = discord::commands();
        let want = token_hash(Some(&js::stringify(&commands)));
        let kv = self.kv();
        let had = kv.get("commands").await?;
        // Put in place without installs on people's own accounts (below): asked again every hour, so turning that on in
        // the Developer Portal is taken up without a deploy.
        if had == Value::String(want.clone())
            || (had == Value::String(format!("{want}:servers")) && js::now() - js::number(&kv.get("commandsAt").await?) < self.num("COMMANDS_RETRY_MS", COMMANDS_RETRY))
        {
            return Ok(());
        }
        let path = format!("/applications/{app}/commands");
        let mut res = api(&self.env, "PUT", &path, Some(&commands), &[]).await?;
        // Refused (the application not set up for installs on people's own accounts yet, Developer Portal › Installation):
        // /pc in servers and the bot's DMs only, rather than no commands updated at all.
        let mut note = "registered";
        if res.status_code() == 400 {
            let servers: Vec<Value> = commands
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|mut c| {
                    if js::truthy(js::get(&c, "integration_types")) {
                        c["integration_types"] = json!([0]);
                        let contexts: Vec<Value> = js::get(&c, "contexts").as_array().cloned().unwrap_or_default().into_iter().filter(|k| k.as_f64() != Some(2.0)).collect();
                        c["contexts"] = Value::Array(contexts);
                    }
                    c
                })
                .collect();
            res = api(&self.env, "PUT", &path, Some(&Value::Array(servers)), &[]).await?;
            note = "registered without user installs";
        }
        let ok = (200..300).contains(&res.status_code());
        if ok {
            let commands = if note == "registered" { want } else { format!("{want}:servers") };
            kv.put_all(&obj(vec![("commands", commands.into()), ("commandsAt", js::n(js::now()))])).await?;
        }
        self.log("commands", &if ok { note.to_string() } else { format!("HTTP {}", res.status_code()) });
        Ok(())
    }

    // ───────────────────────────── the connection ─────────────────────────────

    pub async fn alarm(self: Rc<Self>) -> R<()> {
        let (stopped, retired, has_ws, acked) = {
            let m = self.m.borrow();
            (js::truthy(&m.stopped), m.retired, m.ws.is_some(), m.acked)
        };
        if stopped || retired {
            return Ok(());
        }
        if !has_ws {
            self.connect().wait().await;
            return Ok(());
        }
        if !acked {
            // Discord stopped answering heartbeats: the connection is dead even if it looks open.
            self.log("zombie", "");
            self.drop_ws(4000);
            self.connect().wait().await;
            return Ok(());
        }
        let (seq, interval) = {
            let mut m = self.m.borrow_mut();
            m.acked = false;
            (js::get(&m.session, "seq").clone(), m.interval)
        };
        self.send(&json!({ "op": 1, "d": seq }));
        self.kv().set_alarm(js::now() + interval).await?;
        Ok(())
    }

    /** One attempt at a time: the cron and the alarm may both ask. */
    pub fn connect(self: Rc<Self>) -> js::Signal<()> {
        if let Some(c) = self.m.borrow().connecting.clone() {
            return c;
        }
        let done = js::Signal::new();
        self.m.borrow_mut().connecting = Some(done.clone());
        let (me, given) = (self.clone(), done.clone());
        spawn(async move {
            let _ = me.clone().open().await;
            me.m.borrow_mut().connecting = None;
            given.give(());
        });
        done
    }

    async fn open(self: Rc<Self>) -> R<()> {
        if self.token().is_none() {
            return Ok(());
        }
        let (resume, base) = {
            let m = self.m.borrow();
            if js::truthy(&m.stopped) || m.ws.is_some() {
                return Ok(());
            }
            let s = &m.session;
            let resume = js::truthy(js::get(s, "id")) && js::truthy(js::get(s, "url")) && js::get(s, "intents").as_f64() == Some(self.intents_of(m.no_content) as f64);
            let base = self.var("GATEWAY_URL").filter(|u| !u.is_empty()).unwrap_or_else(|| if resume { js::string(js::get(s, "url")) } else { GATEWAY.into() });
            (resume, base)
        };
        let attempt: R<()> = async {
            let http = regex::Regex::new("^ws").unwrap().replace(&base, "http").into_owned();
            let url = format!("{}{QUERY}", regex::Regex::new("/+$").unwrap().replace(&http, ""));
            let res = js::fetch(&url, "GET", &[("Upgrade", "websocket")], None).await?;
            let status = res.status_code();
            let Some(ws) = res.websocket() else { return Err(err(format!("HTTP {status}"))) };
            ws.accept()?;
            {
                let mut m = self.m.borrow_mut();
                m.ws = Some(ws.clone());
                m.ready = false;
                m.acked = true;
            }
            self.extra_set("resuming", Value::Bool(resume));
            let me = self.clone();
            let socket = ws.clone();
            spawn(async move {
                use futures::StreamExt;
                use worker::WebsocketEvent;
                let Ok(mut events) = socket.events() else { return };
                while let Some(ev) = events.next().await {
                    match ev {
                        Ok(WebsocketEvent::Message(m)) => {
                            let data = m.text().unwrap_or_else(|| String::from_utf8_lossy(&m.bytes().unwrap_or_default()).into_owned());
                            spawn(me.clone().on_message(socket.clone(), data));
                        }
                        Ok(WebsocketEvent::Close(c)) => spawn(me.clone().on_close(socket.clone(), c.code(), c.reason())),
                        Err(_) => spawn(me.clone().on_close(socket.clone(), 1006, "error".into())),
                    }
                }
            });
            self.log("connect", if resume { "resume" } else { "identify" });
            Ok(())
        }
        .await;
        if let Err(e) = attempt {
            self.log("connect failed", &said(&e, 200));
            self.retry().await?;
        }
        Ok(())
    }

    /** Something the JavaScript object set on `this` once (this.resuming and the like). */
    pub fn extra_set(&self, k: &str, v: Value) {
        self.m.borrow_mut().extra.insert(k.into(), v);
    }

    pub fn extra(&self, k: &str) -> Value {
        self.m.borrow().extra.get(k).cloned().unwrap_or(Value::Null)
    }

    async fn on_message(self: Rc<Self>, ws: WebSocket, data: String) {
        if !self.m.borrow().ws.as_ref().is_some_and(|cur| js::same_socket(cur, &ws)) {
            return;
        }
        let Some(msg) = js::parse(&data) else { return };
        {
            let mut m = self.m.borrow_mut();
            if !js::get(&msg, "s").is_null() && js::truthy(&m.session) {
                m.session["seq"] = msg["s"].clone();
            }
        }
        let op = js::get(&msg, "op").as_f64();
        let d = js::get(&msg, "d");
        match op {
            Some(10.0) => {
                // Hello: start heartbeating (the first one after a random part of the interval), then identify or resume.
                let beat = js::get(d, "heartbeat_interval");
                let interval = {
                    let mut m = self.m.borrow_mut();
                    if js::truthy(beat) {
                        m.interval = js::number(beat);
                    }
                    m.interval
                };
                if js::truthy(&self.extra("resuming")) {
                    let s = self.m.borrow().session.clone();
                    self.send(&json!({ "op": 6, "d": { "token": self.var("DISCORD_TOKEN"), "session_id": s["id"], "seq": js::get(&s, "seq") } }));
                } else {
                    self.send(&json!({ "op": 2, "d": self.identity() }));
                }
                let _ = self.kv().set_alarm(js::now() + (interval * js::random()).floor()).await;
            }
            Some(11.0) => {
                // Heartbeat answered: the session (with its sequence number) saved now and then, not at every message.
                self.m.borrow_mut().acked = true;
                let kv = self.kv();
                kv.put_now("lastBeat", &js::n(js::now()));
                let s = self.m.borrow().session.clone();
                if js::truthy(&s) {
                    kv.put_now("session", &s);
                }
            }
            Some(1.0) => {
                // Discord asks for a heartbeat now.
                let seq = js::get(&self.m.borrow().session, "seq").clone();
                self.send(&json!({ "op": 1, "d": seq }));
            }
            Some(7.0) => {
                // Discord asks to reconnect (and resume).
                self.log("reconnect asked", "");
                self.drop_ws(4000);
                self.clone().connect().wait().await;
            }
            Some(9.0) => {
                // Invalid session: resumable or not, said by d.
                self.log("invalid session", if js::truthy(d) { "resumable" } else { "new session" });
                if !js::truthy(d) {
                    let _ = self.forget_session().await;
                }
                self.drop_ws(4000);
                let backoff = 1000.0 + (js::random() * 4000.0).floor(); // Discord: wait 1–5 s before identifying again
                self.m.borrow_mut().backoff = backoff;
                let _ = self.kv().set_alarm(js::now() + backoff).await;
            }
            Some(0.0) => {
                let t = js::get(&msg, "t").as_str().unwrap_or("");
                if t == "MESSAGE_DELETE" {
                    let channel = js::string(js::get(d, "channel_id"));
                    if self.m.borrow().feeds.iter().any(|c| *c == channel) && !js::get(d, "channel_id").is_null() {
                        let _ = self.drop_card(&channel, &js::string(js::get(d, "id")));
                    }
                    return;
                }
                if t == "MESSAGE_CREATE" || t == "MESSAGE_UPDATE" {
                    // Every message in every server the bot is in: kept cheap, and the session saved only now and then (below).
                    let channel = js::string(js::get(d, "channel_id"));
                    if self.m.borrow().feeds.iter().any(|c| *c == channel) && !js::get(d, "channel_id").is_null() {
                        // A throw here ended the JavaScript handler before the rest.
                        if self.keep_raw(d, if t == "MESSAGE_CREATE" { "new" } else { "edit" }).is_err() {
                            return;
                        }
                        // WEAO's channel: its post says an executor's state changed (weao.rs).
                        if t == "MESSAGE_CREATE" {
                            let me = self.clone();
                            spawn(async move {
                                if let Err(e) = me.weao_post(&channel).await {
                                    me.log("weao", &said(&e, 200));
                                }
                            });
                        }
                    }
                    if t == "MESSAGE_CREATE" {
                        let (a, b, c) = (self.clone(), self.clone(), self.clone());
                        let (d1, d2, d3) = (d.clone(), d.clone(), d.clone());
                        spawn(async move {
                            let _ = a.trap(&d1).await;
                        });
                        spawn(async move {
                            if let Err(e) = b.clone().idea(&d2).await {
                                b.log("idea", &format!("failed: {}", js::message(&e)));
                            }
                        });
                        spawn(async move {
                            if let Err(e) = c.clone().ask(&d3).await {
                                c.log("ask", &format!("failed: {}", js::message(&e)));
                            }
                        });
                    }
                    return;
                }
                if t == "READY" {
                    let session = obj(vec![
                        ("id", js::get(d, "session_id").clone()),
                        ("url", js::get(d, "resume_gateway_url").clone()),
                        ("seq", js::get(&msg, "s").clone()),
                        ("intents", Value::from(self.intents())),
                    ]);
                    self.m.borrow_mut().session = session;
                    let name = js::get(js::get(d, "user"), "username");
                    self.online("ready", &if name.is_null() { String::new() } else { js::string(name) });
                } else if t == "RESUMED" {
                    self.online("resumed", "");
                }
                let s = self.m.borrow().session.clone();
                if js::truthy(&s) {
                    self.kv().put_now("session", &s);
                }
            }
            _ => {}
        }
    }

    pub fn online(self: &Rc<Self>, kind: &str, detail: &str) {
        {
            let mut m = self.m.borrow_mut();
            m.ready = true;
            m.backoff = 0.0;
        }
        self.log(kind, detail);
        self.rotate_presence();
    }

    /** The custom status under the bot's name, moving through what's true right now; stops with the connection. */
    pub fn rotate_presence(self: &Rc<Self>) {
        let gen = {
            let mut m = self.m.borrow_mut();
            m.presence_timer += 1;
            m.presence_timer
        };
        let every = self.num_or("PRESENCE_EVERY_MS", PRESENCE_EVERY);
        let me = self.clone();
        spawn(async move {
            let mut n: usize = 0;
            loop {
                js::sleep(every).await;
                if me.m.borrow().presence_timer != gen {
                    return;
                }
                let (has_ws, ready) = {
                    let m = me.m.borrow();
                    (m.ws.is_some(), m.ready)
                };
                if !has_ws || !ready {
                    me.m.borrow_mut().presence_timer += 1;
                    return;
                }
                let snap = me.kv().get("snap").await.unwrap_or(Value::Null);
                let lines = presence_lines(&snap, me.count_here(js::now()));
                let line = lines[n % lines.len()].clone();
                n += 1;
                me.send(&json!({ "op": 3, "d": { "since": null, "activities": [{ "type": 4, "name": "Custom Status", "state": line }], "status": "online", "afk": false } }));
            }
        });
    }

    async fn on_close(self: Rc<Self>, ws: WebSocket, code: u16, reason: String) {
        if !self.m.borrow().ws.as_ref().is_some_and(|cur| js::same_socket(cur, &ws)) {
            return;
        }
        {
            let mut m = self.m.borrow_mut();
            m.ws = None;
            m.ready = false;
        }
        self.log("closed", js::trim(&format!("{code} {reason}")));
        let kv = self.kv();
        if code == 4014 && !self.m.borrow().no_content {
            // Message Content not turned on: go on without it (the feeds come empty)
            self.m.borrow_mut().no_content = true;
            let _ = kv.put("noContent", &Value::Bool(true)).await;
            self.log("no message content", "going on without it");
            let _ = self.retry().await;
            return;
        }
        if let Some(why) = fatal(code) {
            let stopped = obj(vec![("code", Value::from(code)), ("why", why.into()), ("at", js::n(js::now())), ("token", token_hash(self.var("DISCORD_TOKEN").as_deref()).into())]);
            self.m.borrow_mut().stopped = stopped.clone();
            let _ = kv.put("stopped", &stopped).await;
            let _ = kv.delete_alarm().await;
            self.log("stopped", &format!("{code} {why}"));
            return;
        }
        if SESSION_GONE.contains(&code) {
            let _ = self.forget_session().await;
        }
        let _ = self.retry().await;
    }

    /** Connects again after a pause: 1 s, doubling while it keeps failing, at most a minute. */
    pub async fn retry(&self) -> R<()> {
        let backoff = {
            let mut m = self.m.borrow_mut();
            m.backoff = js::min(if m.backoff != 0.0 { m.backoff * 2.0 } else { 1000.0 }, MAX_BACKOFF);
            m.backoff
        };
        self.kv().set_alarm(js::now() + backoff).await
    }

    /** Closes the connection on our side; its close event is then ignored (the caller connects again itself). */
    pub fn drop_ws(&self, code: u16) {
        let ws = {
            let mut m = self.m.borrow_mut();
            m.ready = false;
            m.presence_timer += 1;
            m.ws.take()
        };
        if let Some(ws) = ws {
            let _ = ws.close(Some(code), Some("reconnect")); // already closed
        }
    }

    pub async fn forget_session(&self) -> R<()> {
        self.m.borrow_mut().session = Value::Null;
        self.kv().delete("session").await
    }

    fn intents_of(&self, no_content: bool) -> i64 {
        if no_content {
            MESSAGES
        } else {
            MESSAGES | MESSAGE_CONTENT
        }
    }

    pub fn intents(&self) -> i64 {
        self.intents_of(self.m.borrow().no_content)
    }

    pub fn identity(&self) -> Value {
        json!({
            "token": self.var("DISCORD_TOKEN"),
            "intents": self.intents(),
            "properties": { "os": "linux", "browser": "bloxkeep", "device": "bloxkeep" },
            "presence": { "since": null, "activities": [{ "type": 4, "name": "Custom Status", "state": presence_lines(&Value::Null, f64::NAN)[0] }], "status": "online", "afk": false },
        })
    }

    pub fn send(&self, payload: &Value) {
        if let Some(ws) = self.m.borrow().ws.as_ref() {
            let _ = ws.send_with_str(js::stringify(payload)); // closing meanwhile: the close event takes it from here
        }
    }

    pub fn log(&self, kind: &str, detail: &str) {
        let sql = self.sql();
        let _ = sql.exec("INSERT INTO events (at, kind, detail) VALUES (?, ?, ?)", &[js::n(js::now()), kind.into(), detail.into()]);
        let _ = sql.exec("DELETE FROM events WHERE rowid IN (SELECT rowid FROM events ORDER BY at DESC LIMIT -1 OFFSET ?)", &[js::n(MAX_EVENTS)]);
    }

    /**
     * How the bot is doing, and how long it has been online since it first connected (to judge the green dot over days;
     * the time before, without a token, isn't counted).
     */
    pub async fn status(&self) -> R<Value> {
        let all = self.sql().exec("SELECT at, kind, detail FROM events ORDER BY at, rowid", &[])?;
        let first = all.iter().position(|e| js::get(e, "kind").as_str() == Some("connect"));
        let events: &[Value] = match first {
            Some(i) => &all[i..],
            None => &[],
        };
        let now = js::now();
        let at = |e: &Value| js::number(js::get(e, "at"));
        let (mut online_ms, mut since, mut restarts, mut connects, mut longest_off_ms) = (0.0, None::<f64>, 0, 0, 0.0);
        let mut off_since = events.first().map(at).unwrap_or(now);
        let go_offline = |t: f64, since: &mut Option<f64>, online_ms: &mut f64, off_since: &mut f64| {
            if let Some(s) = *since {
                *online_ms += js::max(0.0, t - s);
                *since = None;
                *off_since = t;
            }
        };
        for e in events {
            let kind = js::get(e, "kind").as_str().unwrap_or("");
            match kind {
                "ready" | "resumed" => {
                    if since.is_none() {
                        longest_off_ms = js::max(longest_off_ms, at(e) - off_since);
                        since = Some(at(e));
                    }
                }
                "woke" => {
                    restarts += 1;
                    // The old instance was online until its last answered heartbeat.
                    let beat = js::number(js::get(e, "detail"));
                    let last_beat = if beat != 0.0 && !beat.is_nan() { beat } else { at(e) };
                    let t = match since {
                        Some(s) => js::max(s, js::min(last_beat, at(e))),
                        None => at(e),
                    };
                    go_offline(t, &mut since, &mut online_ms, &mut off_since);
                }
                "closed" | "zombie" | "stopped" => go_offline(at(e), &mut since, &mut online_ms, &mut off_since),
                "connect" => connects += 1,
                _ => {}
            }
        }
        match since {
            Some(s) => online_ms += now - s,
            None => longest_off_ms = js::max(longest_off_ms, now - off_since),
        }
        let span_ms = if events.is_empty() { 0.0 } else { now - at(&events[0]) };
        let (state, stopped, timings, interval) = {
            let m = self.m.borrow();
            let state = if self.var("DISCORD_TOKEN").filter(|t| !t.is_empty()).is_none() {
                "no token"
            } else if m.retired {
                "retired"
            } else if js::truthy(&m.stopped) {
                "stopped"
            } else if m.ready {
                "online"
            } else if m.ws.is_some() {
                "connecting"
            } else {
                "offline"
            };
            (state, m.stopped.clone(), m.timings.clone().unwrap_or_default(), m.interval)
        };
        let round = |x: f64| (x + 0.5).floor();
        let recent: Vec<Value> = all[all.len().saturating_sub(40)..]
            .iter()
            .map(|e| {
                let detail = js::get(e, "detail");
                let mut o = obj(vec![("at", js::iso(at(e)).into())]);
                o["kind"] = js::get(e, "kind").clone();
                if js::get(e, "kind").as_str() != Some("woke") && js::truthy(detail) {
                    o["detail"] = detail.clone();
                }
                o
            })
            .collect();
        Ok(obj(vec![
            ("state", state.into()),
            ("stopped", stopped),
            ("place", self.place().await),
            ("interactions", Value::Array(timings)),
            ("heartbeatMs", js::n(interval)),
            ("lastBeat", self.kv().get("lastBeat").await?),
            (
                "log",
                obj(vec![
                    ("from", events.first().map(|e| Value::String(js::iso(at(e)))).unwrap_or(Value::Null)),
                    ("hours", js::n(round(span_ms / 36e4) / 10.0)),
                    ("onlinePct", if span_ms != 0.0 { js::n(round(online_ms / span_ms * 10000.0) / 100.0) } else { Value::Null }),
                    ("longestOfflineSec", js::n(round(longest_off_ms / 1000.0))),
                    ("restarts", Value::from(restarts)), // Cloudflare starting the object again since the first connect
                    ("connects", Value::from(connects)),
                ]),
            ),
            ("recent", Value::Array(recent)),
        ]))
    }

    /** Starts over after a fatal close, a new token set since: the log is kept. */
    pub async fn restart(&self) -> R<()> {
        {
            let mut m = self.m.borrow_mut();
            m.stopped = Value::Null;
            m.backoff = 0.0;
        }
        self.kv().delete("stopped").await?;
        self.forget_session().await?;
        self.drop_ws(1000);
        self.log("restart", "new token");
        Ok(())
    }
}
