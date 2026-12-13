// Pictures for the things in a game's inventory (Game stats › Inventory) that the game gave no public picture for. An app
// sends the names it has no picture for (POST /itempics/want: the game's universe and name, the things' names, nothing
// about the account); the bot looks each one up on the web (Exa, the worker's EXA_API_KEY) a few a day, keeps a
// picture only when the page found is about that thing in that game, and stores it once for everyone: the file in R2
// (bucket bloxkeep-itempics, named by the hash of its bytes, so one picture is never kept twice), and the game's list of
// names → files as u/<universe>.json in the same bucket, written once a tick for the games that got pictures in it. The apps read both from img.letanlex.id.vn (the bucket's own
// address, behind Cloudflare's cache), so showing a picture never calls the worker.
//
// Nothing here names a game: the same rules hold for every one. A thing whose name isn't found stays without a picture.
use crate::js::{self, err, obj, Sql, R};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::OnceLock;
use worker::{durable_object, DurableObject, Env, HttpMetadata, Request, Response, State};

pub const PICS_HOST: &str = "https://img.letanlex.id.vn";
/** Web searches a day (UTC) at most, so the bot's chat keeps most of the month's Exa searches. */
pub const SEARCHES_PER_DAY: f64 = 12.0;
/** Searches per tick of the bot's minute clock. */
const SEARCHES_PER_TICK: f64 = 1.0;
/** R2 writes a day at most (R2 gives a million a month), and the bucket's size at most (10 GB are free). */
const WRITES_PER_DAY: f64 = 2000.0;
const BUCKET_MAX: f64 = 8.0 * 1024.0 * 1024.0 * 1024.0;
/** A name looked up and not found is tried again after this long, at most this many times. */
const RETRY_AFTER: f64 = 7.0 * 24.0 * 3600_000.0;
const TRIES_MAX: f64 = 3.0;
/** What one call may send, and what a picture may weigh. */
const NAMES_MAX: usize = 300;
const NAME_MAX: usize = 80;
const GAME_MAX: usize = 120;
const PICTURE_MAX: usize = 1024 * 1024;
const PICTURE_MIN_SIDE: f64 = 48.0;
/** Sites whose terms forbid fetching their content with a bot. */
const NO_BOTS: [&str; 1] = ["rblxguide.com"];
const EXA_API: &str = "https://api.exa.ai/search";
const UA: &str = "Bloxkeep-bot/1.0 (+https://bloxkeep.github.io/roblox-account-manager)";

fn re(cell: &'static OnceLock<Regex>, pattern: impl FnOnce() -> String) -> &'static Regex {
    cell.get_or_init(|| Regex::new(&pattern()).unwrap())
}

/** String(s ?? '') */
fn str_of(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        v => js::string(v),
    }
}

/** A name as compared: lower case, letters and digits only, single spaces. */
pub fn norm(s: &str) -> String {
    static NOT_WORD: OnceLock<Regex> = OnceLock::new();
    js::trim(&re(&NOT_WORD, || r"[^\p{L}\p{N}]+".into()).replace_all(&s.to_lowercase(), " ")).to_string()
}

/** A thing's name without what tells copies apart: a trailing number (#12) or a bracket ([X1], (Shiny)). */
pub fn bare(s: &str) -> String {
    static TAIL: OnceLock<Regex> = OnceLock::new();
    js::trim(&re(&TAIL, || format!(r"[{0}]*(#[0-9]+|\[[^\]]*\]|\([^)]*\))[{0}]*$", js::S)).replace(s, "")).to_string()
}

/**
 * The names to search a title for, in order: the whole name, then the name without its first word ("Rainbow Mantaris"
 * is a Mantaris, the first word saying which kind of it), when it has two words or more.
 */
pub fn names_to_find(name: &str) -> Vec<String> {
    let whole = norm(&bare(name));
    let words: Vec<&str> = whole.split(' ').collect();
    if words.len() >= 2 {
        vec![whole.clone(), words[1..].join(" ")]
    } else {
        vec![whole]
    }
}

/** The shortest name a thing is found by: two things with the same one may share a picture (a kind of it and it). */
pub fn base_of(name: &str) -> String {
    names_to_find(name).pop().unwrap()
}

/** Whether a page's title is about `key` (whole words). */
pub fn title_has(title: &Value, key: &str) -> bool {
    !key.is_empty() && format!(" {} ", norm(&str_of(title))).contains(&format!(" {key} "))
}

/**
 * A game's name as people search for it: without what its page adds for a while ("[UPD 21.5]", "(FREE GIFT)", emoji),
 * e.g. "[🩷UPD 21.5⛩️] Anime Adventures" is Anime Adventures.
 */
pub fn search_name(s: &str) -> String {
    static BRACKETS: OnceLock<Regex> = OnceLock::new();
    static OTHER: OnceLock<Regex> = OnceLock::new();
    static SPACES: OnceLock<Regex> = OnceLock::new();
    let s = re(&BRACKETS, || r"\[[^\]]*\]|\([^)]*\)".into()).replace_all(s, " ");
    let s = re(&OTHER, || r"[^\p{L}\p{N}'!&.: -]+".into()).replace_all(&s, " ");
    js::trim(&re(&SPACES, || format!("[{}]+", js::S)).replace_all(&s, " ")).to_string()
}

/** A picture's type and size (pictureSize). */
#[derive(Clone, Copy)]
pub struct Size {
    pub kind: &'static str,
    pub width: f64,
    pub height: f64,
}

/** Width and height of a PNG, JPEG, GIF or WebP from its bytes, with its type; None for anything else. */
pub fn picture_size(b: &[u8]) -> Option<Size> {
    // A byte past the end reads as JavaScript's undefined does in these sums: 0.
    let g = |i: usize| b.get(i).copied().unwrap_or(0) as u32;
    let u16 = |i: usize| (g(i) << 8) | g(i + 1);
    let le16 = |i: usize| g(i) | (g(i + 1) << 8);
    let le24 = |i: usize| g(i) | (g(i + 1) << 8) | (g(i + 2) << 16);
    let u32 = |i: usize| (g(i) << 24) | (g(i + 1) << 16) | (g(i + 2) << 8) | g(i + 3);
    let at = |i: usize, s: &str| s.bytes().enumerate().all(|(k, c)| b.get(i + k) == Some(&c));
    let size = |kind, w: u32, h: u32| Some(Size { kind, width: w as f64, height: h as f64 });
    if b.len() > 24 && b[0] == 0x89 && at(1, "PNG") && at(12, "IHDR") {
        return size("png", u32(16), u32(20));
    }
    if b.len() > 10 && at(0, "GIF8") {
        return size("gif", le16(6), le16(8));
    }
    if b.len() > 30 && at(0, "RIFF") && at(8, "WEBP") {
        if at(12, "VP8 ") && b[23] == 0x9d && b[24] == 0x01 && b[25] == 0x2a {
            return size("webp", le16(26) & 0x3fff, le16(28) & 0x3fff);
        }
        if at(12, "VP8L") && b[20] == 0x2f {
            let v = g(21) | (g(22) << 8) | (g(23) << 16) | (g(24) << 24);
            return size("webp", (v & 0x3fff) + 1, ((v >> 14) & 0x3fff) + 1);
        }
        if at(12, "VP8X") {
            return size("webp", le24(24) + 1, le24(27) + 1);
        }
        return None;
    }
    if b.len() > 4 && b[0] == 0xff && b[1] == 0xd8 {
        let mut i = 2usize;
        while i + 9 < b.len() {
            if b[i] != 0xff {
                i += 1;
                continue;
            }
            let m = b[i + 1];
            if m == 0xd8 || m == 0x01 || (0xd0..=0xd7).contains(&m) {
                i += 2;
                continue;
            }
            if (0xc0..=0xcf).contains(&m) && m != 0xc4 && m != 0xc8 && m != 0xcc {
                return size("jpeg", u16(i + 7), u16(i + 5));
            }
            i += 2 + u16(i + 2) as usize;
        }
    }
    None
}

/**
 * Whether a picture can stand for one thing: an item's picture is about square, while a site's card or a video's
 * frame (the same picture for every page of a site) is wide, about 1.9 : 1.
 */
pub fn looks_like_a_thing(size: Option<Size>) -> bool {
    match size {
        Some(s) => s.width.min(s.height) >= PICTURE_MIN_SIDE && s.width / s.height >= 0.7 && s.width / s.height <= 1.4,
        None => false,
    }
}

/** A result worth fetching a picture from (candidates). */
#[derive(Clone)]
pub struct Candidate {
    pub image: String,
    pub page: Value,
    pub host: String,
    pub matched: String,
}

/** new URL(url).hostname, None where it throws. */
#[cfg(target_arch = "wasm32")]
fn host_of(url: &str) -> Option<String> {
    web_sys::Url::new(url).ok().map(|u| u.hostname())
}
#[cfg(not(target_arch = "wasm32"))]
fn host_of(url: &str) -> Option<String> {
    // Tests on the PC: a plain https?://host[:port]/… reading, enough for the results they give.
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?.split(':').next()?.to_lowercase();
    (!host.is_empty()).then_some(host)
}

/** The results a search gave, as for…of walks them: a list, nothing, or a JavaScript TypeError. */
fn results_of(results: &Value) -> R<Vec<Value>> {
    match results {
        Value::Null => Ok(Vec::new()),
        Value::Array(a) => Ok(a.clone()),
        // A string is walked letter by letter: no letter has an address, so none is a candidate.
        Value::String(_) => Ok(Vec::new()),
        _ => Err(err("results is not iterable")),
    }
}

/**
 * The results worth fetching a picture from, best first, for the thing `name`: a page whose title has its name (the
 * whole name before the shorter one), with a picture, on a site that lets bots in. `used` maps the pictures the game's
 * other things already have to their base_of, so a site's one picture for every page is not taken for a second thing,
 * while "Rainbow Mantaris" may have Mantaris' picture. The page must also be about the game `game`: its name in the title
 * or in the address (a site of its own, stealanegg-wiki.com; a game's page, /games/steal-an-egg/), so a thing of the
 * same name sold in Roblox's avatar shop, or in another game, is not taken.
 */
pub fn candidates(results: &Value, name: &str, used: &HashMap<String, String>, game: &str) -> R<Vec<Candidate>> {
    static WWW: OnceLock<Regex> = OnceLock::new();
    static HTTPS: OnceLock<Regex> = OnceLock::new();
    let mut out: Vec<Candidate> = Vec::new();
    let searched = search_name(game);
    let game_key = norm(if searched.is_empty() { game } else { &searched });
    let game_compact = game_key.replace(' ', "");
    let about_game = |r: &Value| -> R<bool> {
        if game_key.is_empty() || title_has(js::get(r, "title"), &game_key) {
            return Ok(true);
        }
        let url = js::decode_uri_component(&str_of(js::get(r, "url"))).ok_or_else(|| err("URI malformed"))?;
        Ok(norm(&url).replace(' ', "").contains(&game_compact))
    };
    let list = results_of(results)?;
    for key in names_to_find(name) {
        for r in &list {
            let image = str_of(js::get(r, "image"));
            let Some(host) = host_of(&str_of(js::get(r, "url"))) else { continue };
            let host = re(&WWW, || r"^www\.".into()).replace(&host, "").into_owned();
            let taken = used.get(&image).is_some_and(|b| *b != base_of(name));
            if !re(&HTTPS, || "^https://".into()).is_match(&image) || taken || NO_BOTS.iter().any(|h| host == *h || host.ends_with(&format!(".{h}"))) {
                continue;
            }
            if title_has(js::get(r, "title"), &key) && about_game(r)? && !out.iter().any(|c| c.image == image) {
                out.push(Candidate { image: smaller(&image), page: js::get(r, "url").clone(), host, matched: key.clone() });
            }
        }
    }
    Ok(out)
}

/** A Fandom picture asked for at 256 px wide rather than as uploaded (often several hundred KB). */
pub fn smaller(url: &str) -> String {
    static FANDOM: OnceLock<Regex> = OnceLock::new();
    if re(&FANDOM, || format!(r"^https://static\.wikia\.nocookie\.net/{}*/revision/latest(\?|$)", js::DOT)).is_match(url) && !url.contains("/scale-to-width") {
        url.replacen("/revision/latest", "/revision/latest/scale-to-width-down/256", 1)
    } else {
        url.to_string()
    }
}

/** The names an app's call asks for, cleaned: at most NAMES_MAX, each one once. */
pub fn read_want(body: &Value) -> Option<Value> {
    let universe = match body.get("universe") {
        None => f64::NAN,
        Some(u) => js::number(u),
    };
    let game = js::cut(js::trim(&str_of(body.get("game").unwrap_or(&js::NULL))), GAME_MAX);
    let safe = universe.fract() == 0.0 && universe.abs() <= 9007199254740991.0;
    let names_in = body.get("names").and_then(|n| n.as_array());
    if !safe || universe <= 0.0 || game.is_empty() || names_in.is_none() {
        return None;
    }
    let mut seen: Vec<String> = Vec::new();
    let mut names: Vec<Value> = Vec::new();
    for n in names_in.unwrap() {
        let name = js::trim(&bare(&str_of(n))).to_string();
        let key = norm(&name);
        if key.is_empty() || js::len16(&name) > NAME_MAX || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        names.push(Value::String(name));
        if names.len() >= NAMES_MAX {
            break;
        }
    }
    if names.is_empty() {
        return None;
    }
    Some(obj(vec![("universe", js::n(universe)), ("game", Value::String(game)), ("names", Value::Array(names))]))
}

fn hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn today(now: f64) -> String {
    js::cut(&js::iso(now), 10)
}

/** Exa's results for a search (title, page, the page's picture); throws when it can't. */
async fn search_web(env: &Env, query: &str) -> R<Value> {
    let key = js::var(env, "EXA_API_KEY").unwrap_or_else(|| "undefined".into());
    let body = obj(vec![
        ("query", Value::String(query.into())),
        ("type", Value::String("auto".into())),
        ("numResults", Value::from(6)),
        ("contents", obj(vec![("text", obj(vec![("maxCharacters", Value::from(1))]))])),
    ]);
    let controller = worker::AbortController::default();
    let signal = controller.signal();
    let url = js::var_or(env, "EXA_URL", EXA_API);
    js::within(15_000.0, Some(controller), async {
        let mut res = js::fetch_signal(&url, "POST", &[("x-api-key", key.as_str()), ("Content-Type", "application/json")], Some(js::stringify(&body)), Some(&signal)).await?;
        if !(200..300).contains(&res.status_code()) {
            return Err(err(format!("Exa HTTP {}", res.status_code())));
        }
        let out = js::json(&mut res).await?;
        Ok(js::get(&out, "results").clone())
    })
    .await
    .ok_or_else(|| err("The operation was aborted due to timeout"))?
}

/** A picture's bytes, when it is one and not too big; None otherwise. */
async fn fetch_picture(url: &str) -> Option<Vec<u8>> {
    let controller = worker::AbortController::default();
    let signal = controller.signal();
    js::within(15_000.0, Some(controller), async {
        let mut res = js::fetch_signal(url, "GET", &[("User-Agent", UA)], None, Some(&signal)).await.ok()?;
        let length = res.headers().get("content-length").ok().flatten().map(|l| js::number_of(&l)).unwrap_or(0.0);
        if !(200..300).contains(&res.status_code()) || length > PICTURE_MAX as f64 {
            return None;
        }
        let bytes = res.bytes().await.ok()?;
        (!bytes.is_empty() && bytes.len() <= PICTURE_MAX).then_some(bytes)
    })
    .await
    .flatten()
}

/** Asset ids an app may ask about, or give a picture for, in one call. */
const ASSETS_MAX: usize = 100;

/** An asset id as sent: a whole number above zero, at most 20 digits. */
fn asset_id(v: &Value) -> Option<i64> {
    v.as_i64().filter(|i| *i > 0)
}

/**
 * Where an app says Roblox keeps a private picture: only an address on Roblox's own picture servers (https, a host
 * under rbxcdn.com). The bot fetches the picture from there itself; nothing an app sends is stored as a picture.
 */
pub fn roblox_picture_url(url: &str) -> bool {
    url.len() <= 1000
        && url.starts_with("https://")
        && host_of(url).is_some_and(|h| h == "rbxcdn.com" || h.ends_with(".rbxcdn.com"))
}

/** POST /itempics/assets's body: the ids asked about, and the pictures given ({id, url}), as many as ASSETS_MAX each. */
pub fn read_assets(body: &Value) -> Option<(Vec<i64>, Vec<(i64, String)>)> {
    let ask: Vec<i64> = match js::get(body, "ask") {
        Value::Null => Vec::new(),
        Value::Array(a) if a.len() <= ASSETS_MAX => a.iter().map(asset_id).collect::<Option<_>>()?,
        _ => return None,
    };
    let give: Vec<(i64, String)> = match js::get(body, "give") {
        Value::Null => Vec::new(),
        Value::Array(a) if a.len() <= ASSETS_MAX => a
            .iter()
            .map(|g| Some((asset_id(js::get(g, "id"))?, Some(str_of(js::get(g, "url"))).filter(|u| roblox_picture_url(u))?)))
            .collect::<Option<_>>()?,
        _ => return None,
    };
    Some((ask, give))
}

/** The object that keeps what is wanted and found (SQLite), and writes the pictures to R2. One for all games. */
#[durable_object]
pub struct ItemPics {
    state: State,
    env: Env,
}

/** this.day(now): the day's counts so far. */
struct Day {
    d: String,
    searches: f64,
    writes: f64,
}

impl DurableObject for ItemPics {
    fn new(state: State, env: Env) -> Self {
        let sql = Sql::of(&state);
        let _ = sql.exec(
            "CREATE TABLE IF NOT EXISTS pics (universe INTEGER NOT NULL, name TEXT NOT NULL, shown TEXT NOT NULL,
        file TEXT NOT NULL, image TEXT NOT NULL, page TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (universe, name))",
            &[],
        );
        let _ = sql.exec(
            "CREATE TABLE IF NOT EXISTS wants (universe INTEGER NOT NULL, name TEXT NOT NULL, shown TEXT NOT NULL,
        game TEXT NOT NULL, asked INTEGER NOT NULL, tries INTEGER NOT NULL DEFAULT 0, last INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (universe, name))",
            &[],
        );
        let _ = sql.exec("CREATE TABLE IF NOT EXISTS files (file TEXT PRIMARY KEY, bytes INTEGER NOT NULL)", &[]);
        let _ = sql.exec("CREATE TABLE IF NOT EXISTS days (day TEXT PRIMARY KEY, searches INTEGER NOT NULL, writes INTEGER NOT NULL)", &[]);
        // Games whose list in R2 is behind the pictures found: written once at the end of a tick, kept here until it is.
        let _ = sql.exec("CREATE TABLE IF NOT EXISTS stale (universe INTEGER PRIMARY KEY)", &[]);
        // Each game's name as its players' apps last gave it (a found name's want is gone, so it is kept apart).
        let _ = sql.exec("CREATE TABLE IF NOT EXISTS games (universe INTEGER PRIMARY KEY, game TEXT NOT NULL)", &[]);
        // A game's private pictures (the thumbnails answer Roblox's grey stand-in for them), by asset id: the file
        // fetched once from Roblox's own servers (a/<id> in the bucket).
        let _ = sql.exec("CREATE TABLE IF NOT EXISTS assets (id INTEGER PRIMARY KEY, file TEXT NOT NULL, at INTEGER NOT NULL)", &[]);
        let _ = sql.exec("INSERT OR IGNORE INTO games (universe, game) SELECT universe, MAX(game) FROM wants WHERE game != '' GROUP BY universe", &[]);
        ItemPics { state, env }
    }

    async fn fetch(&self, mut req: Request) -> worker::Result<Response> {
        let path = req.path();
        let args = js::object_args(&mut req).await?;
        js::object_reply(match path.as_str() {
            "/want" => self.want(js::get(&args, "want")),
            "/work" => self.work().await,
            "/status" => self.status(),
            "/games" => self.games(),
            "/assets" => self.assets(js::get(&args, "ask"), js::get(&args, "give")).await,
            _ => Err(err(format!("no method {path}"))),
        })
    }
}

impl ItemPics {
    fn sql(&self) -> Sql {
        Sql::of(&self.state)
    }

    /**
     * Puts the names not found or waiting yet in the line. Answers with how many went in (queued, what older apps read),
     * the pictures already found for the names asked (pics: name as compared → file and page, as in the game's list, so
     * an app needn't wait for that list's cache), and how many of them are still being looked for (waiting; a name
     * looked for TRIES_MAX times and not found is neither).
     */
    fn want(&self, w: &Value) -> R<Value> {
        let sql = self.sql();
        let now = js::n(js::now());
        let universe = js::get(w, "universe").clone();
        let game = js::get(w, "game").clone();
        let (mut queued, mut waiting) = (0, 0);
        let mut pics = Map::new();
        if !str_of(&game).is_empty() {
            sql.exec("INSERT OR REPLACE INTO games (universe, game) VALUES (?, ?)", &[universe.clone(), game.clone()])?;
        }
        for shown in js::get(w, "names").as_array().cloned().unwrap_or_default() {
            let name = Value::String(norm(&str_of(&shown)));
            if let Some(p) = sql.exec("SELECT file, page FROM pics WHERE universe = ? AND name = ?", &[universe.clone(), name.clone()])?.into_iter().next() {
                pics.insert(str_of(&name), obj(vec![("file", js::get(&p, "file").clone()), ("page", js::get(&p, "page").clone())]));
                continue;
            }
            let before = sql.exec("SELECT tries FROM wants WHERE universe = ? AND name = ?", &[universe.clone(), name.clone()])?;
            if let Some(b) = before.first() {
                sql.exec("UPDATE wants SET game = ? WHERE universe = ? AND name = ?", &[game.clone(), universe.clone(), name.clone()])?;
                if js::number(js::get(b, "tries")) < TRIES_MAX {
                    waiting += 1;
                }
                continue;
            }
            sql.exec("INSERT INTO wants (universe, name, shown, game, asked) VALUES (?, ?, ?, ?, ?)", &[universe.clone(), name, shown, game.clone(), now.clone()])?;
            queued += 1;
            waiting += 1;
        }
        Ok(obj(vec![("queued", Value::from(queued)), ("waiting", Value::from(waiting)), ("pics", Value::Object(pics))]))
    }

    fn day(&self, now: f64) -> R<Day> {
        let sql = self.sql();
        let d = today(now);
        let row = sql.exec("SELECT searches, writes FROM days WHERE day = ?", &[Value::String(d.clone())])?.into_iter().next();
        if row.is_none() {
            sql.exec("INSERT INTO days (day, searches, writes) VALUES (?, 0, 0)", &[Value::String(d.clone())])?;
        }
        sql.exec("DELETE FROM days WHERE day < ?", &[Value::String(today(now - 40.0 * 24.0 * 3600_000.0))])?;
        let field = |k: &str| row.as_ref().map(|r| js::get(r, k).clone()).filter(|v| !v.is_null()).map(|v| js::number(&v)).unwrap_or(0.0);
        Ok(Day { searches: field("searches"), writes: field("writes"), d })
    }

    fn count(&self, d: &str, what: &str) -> R<()> {
        let set = if what == "searches" { "searches = searches" } else { "writes = writes" };
        self.sql().exec(&format!("UPDATE days SET {set} + ? WHERE day = ?"), &[Value::from(1), Value::String(d.into())])?;
        Ok(())
    }

    /**
     * One tick: looks up the oldest waiting names, within the day's searches and writes, then writes once the list of
     * each game that got a picture (and of any game whose list failed to go out before), with or without searches left.
     */
    async fn work(&self) -> R<Value> {
        if !js::binding(&self.env, "ITEMPICS").is_truthy() {
            return Ok(obj(vec![("searched", Value::from(0))]));
        }
        let (searched, found) = if js::var(&self.env, "EXA_API_KEY").filter(|k| !k.is_empty()).is_some() { self.search().await? } else { (0, 0) };
        let written = self.write_stale().await?;
        Ok(obj(vec![("searched", Value::from(searched)), ("found", Value::from(found)), ("lists", Value::from(written))]))
    }

    /** The tick's web searches: (searched, found). */
    async fn search(&self) -> R<(u32, u32)> {
        let sql = self.sql();
        let now = js::now();
        let (mut searched, mut found) = (0, 0);
        let per_day = js::num_or(&self.env, "PICS_SEARCHES_PER_DAY", SEARCHES_PER_DAY);
        let per_tick = js::num_or(&self.env, "PICS_PER_TICK", SEARCHES_PER_TICK);
        let mut k = 0.0;
        while k < per_tick {
            k += 1.0;
            let day = self.day(now)?;
            if day.searches >= per_day || day.writes + 2.0 > WRITES_PER_DAY {
                break;
            }
            let Some(next) = sql
                .exec(
                    "SELECT universe, name, shown, game, tries FROM wants WHERE tries < ? AND (last = 0 OR last < ?)
        ORDER BY tries, asked LIMIT 1",
                    &[js::n(TRIES_MAX), js::n(now - RETRY_AFTER)],
                )?
                .into_iter()
                .next()
            else {
                break;
            };
            self.count(&day.d, "searches")?;
            searched += 1;
            let game = str_of(js::get(&next, "game"));
            let searched_name = search_name(&game);
            let query = format!("{} roblox {}", if searched_name.is_empty() { &game } else { &searched_name }, str_of(js::get(&next, "shown")));
            let key = [js::n(now), js::get(&next, "universe").clone(), js::get(&next, "name").clone()];
            let results = match search_web(&self.env, &query).await {
                Ok(r) => r,
                Err(_) => {
                    sql.exec("UPDATE wants SET last = ? WHERE universe = ? AND name = ?", &key)?;
                    break; // Exa out of searches or down: try later
                }
            };
            if self.take(&next, &results, &day.d).await? {
                found += 1;
            } else {
                sql.exec("UPDATE wants SET tries = tries + 1, last = ? WHERE universe = ? AND name = ?", &key)?;
            }
        }
        Ok((searched, found))
    }

    /** Writes the lists marked stale, each once; one that fails stays marked for the next tick. How many went out. */
    async fn write_stale(&self) -> R<u32> {
        let sql = self.sql();
        let now = js::now();
        let mut written = 0;
        for r in sql.exec("SELECT universe FROM stale ORDER BY universe", &[])? {
            let day = self.day(now)?;
            if day.writes + 1.0 > WRITES_PER_DAY {
                break;
            }
            let universe = js::get(&r, "universe").clone();
            if self.write_list(&universe).await.is_err() {
                continue;
            }
            sql.exec("DELETE FROM stale WHERE universe = ?", &[universe])?;
            self.count(&day.d, "writes")?;
            written += 1;
        }
        Ok(written)
    }

    /** Keeps the first candidate picture that is a thing's picture; true when one was kept. */
    async fn take(&self, want: &Value, results: &Value, d: &str) -> R<bool> {
        let sql = self.sql();
        let universe = js::get(want, "universe").clone();
        let shown = str_of(js::get(want, "shown"));
        let mut used: HashMap<String, String> = HashMap::new();
        for r in sql.exec("SELECT image, shown FROM pics WHERE universe = ?", &[universe.clone()])? {
            used.insert(str_of(js::get(&r, "image")), base_of(&str_of(js::get(&r, "shown"))));
        }
        for c in candidates(results, &shown, &used, &str_of(js::get(want, "game")))? {
            let bytes = fetch_picture(&c.image).await;
            let size = bytes.as_deref().and_then(picture_size);
            if !looks_like_a_thing(size) {
                continue;
            }
            let (bytes, size) = (bytes.unwrap(), size.unwrap());
            let file = format!("p/{}.{}", hex(&bytes), size.kind);
            let kept = !sql.exec("SELECT 1 FROM files WHERE file = ?", &[Value::String(file.clone())])?.is_empty();
            if !kept {
                let total = js::number(js::get(&sql.one("SELECT COALESCE(SUM(bytes), 0) AS n FROM files", &[])?, "n"));
                if total + bytes.len() as f64 > BUCKET_MAX {
                    return Ok(false);
                }
                let length = bytes.len();
                self.env
                    .bucket("ITEMPICS")?
                    .put(&file, bytes)
                    .http_metadata(HttpMetadata {
                        content_type: Some(format!("image/{}", size.kind)),
                        cache_control: Some("public, max-age=31536000, immutable".into()),
                        ..Default::default()
                    })
                    .custom_metadata(HashMap::from([("page".to_string(), str_of(&c.page))]))
                    .execute()
                    .await?;
                sql.exec("INSERT INTO files (file, bytes) VALUES (?, ?)", &[Value::String(file.clone()), Value::from(length)])?;
                self.count(d, "writes")?;
            }
            sql.exec(
                "INSERT OR REPLACE INTO pics (universe, name, shown, file, image, page, at) VALUES (?, ?, ?, ?, ?, ?, ?)",
                &[universe.clone(), js::get(want, "name").clone(), js::get(want, "shown").clone(), Value::String(file), Value::String(c.image.clone()), c.page.clone(), js::n(js::now())],
            )?;
            sql.exec("DELETE FROM wants WHERE universe = ? AND name = ?", &[universe.clone(), js::get(want, "name").clone()])?;
            sql.exec("INSERT OR IGNORE INTO stale (universe) VALUES (?)", &[universe.clone()])?;
            return Ok(true);
        }
        Ok(false)
    }

    /**
     * Private pictures: each one given that isn't kept yet is fetched from Roblox's servers and kept (a/<id>; the
     * first that comes stays), within the day's writes and the bucket's size; then the ids asked about that are kept.
     */
    async fn assets(&self, ask: &Value, give: &Value) -> R<Value> {
        let sql = self.sql();
        let ids = |v: &Value| v.as_array().map(|a| a.iter().filter_map(asset_id).collect::<Vec<_>>()).unwrap_or_default();
        let mut stored = 0;
        if js::binding(&self.env, "ITEMPICS").is_truthy() {
            for g in give.as_array().into_iter().flatten() {
                let (Some(id), url) = (asset_id(js::get(g, "id")), str_of(js::get(g, "url"))) else { continue };
                if !roblox_picture_url(&url) || !sql.exec("SELECT 1 FROM assets WHERE id = ?", &[Value::from(id)])?.is_empty() {
                    continue;
                }
                let day = self.day(js::now())?;
                if day.writes >= WRITES_PER_DAY {
                    break;
                }
                let Some(bytes) = fetch_picture(&url).await else { continue };
                let Some(size) = picture_size(&bytes) else { continue };
                let total = js::number(js::get(&sql.one("SELECT COALESCE(SUM(bytes), 0) AS n FROM files", &[])?, "n"));
                if total + bytes.len() as f64 > BUCKET_MAX {
                    break;
                }
                let file = format!("a/{id}");
                let length = bytes.len();
                self.env
                    .bucket("ITEMPICS")?
                    .put(&file, bytes)
                    .http_metadata(HttpMetadata {
                        content_type: Some(format!("image/{}", size.kind)),
                        cache_control: Some("public, max-age=31536000, immutable".into()),
                        ..Default::default()
                    })
                    .execute()
                    .await?;
                sql.exec("INSERT OR REPLACE INTO files (file, bytes) VALUES (?, ?)", &[Value::String(file.clone()), Value::from(length)])?;
                sql.exec("INSERT OR IGNORE INTO assets (id, file, at) VALUES (?, ?, ?)", &[Value::from(id), Value::String(file), js::n(js::now())])?;
                self.count(&day.d, "writes")?;
                stored += 1;
            }
        }
        let mut have = Vec::new();
        for id in ids(ask) {
            if !sql.exec("SELECT 1 FROM assets WHERE id = ?", &[Value::from(id)])?.is_empty() {
                have.push(Value::from(id));
            }
        }
        Ok(obj(vec![("have", Value::Array(have)), ("stored", Value::from(stored))]))
    }

    /** The game's list for the apps: names (as compared) → file, and the page each one came from (CC BY-SA asks it). */
    async fn write_list(&self, universe: &Value) -> R<()> {
        let mut pics = Map::new();
        for r in self.sql().exec("SELECT name, file, page FROM pics WHERE universe = ? ORDER BY name", &[universe.clone()])? {
            pics.insert(str_of(js::get(&r, "name")), obj(vec![("file", js::get(&r, "file").clone()), ("page", js::get(&r, "page").clone())]));
        }
        // An object's keys come out as JavaScript orders them: names that are numbers first, smallest first.
        let body = js::stringify(&js::js_order(&obj(vec![("universe", universe.clone()), ("pics", Value::Object(pics))])));
        self.env
            .bucket("ITEMPICS")?
            .put(&format!("u/{}.json", js::string(universe)), body)
            .http_metadata(HttpMetadata { content_type: Some("application/json".into()), cache_control: Some("public, max-age=600".into()), ..Default::default() })
            .execute()
            .await?;
        Ok(())
    }

    /** Counts for /status: waiting, found, files and their size, today's searches. */
    fn status(&self) -> R<Value> {
        let sql = self.sql();
        let n = |q: &str| sql.one(q, &[]).map(|r| js::get(&r, "n").clone());
        let day = self.day(js::now())?;
        Ok(obj(vec![
            ("waiting", n("SELECT COUNT(*) AS n FROM wants WHERE tries < 3")?),
            ("notFound", n("SELECT COUNT(*) AS n FROM wants WHERE tries >= 3")?),
            ("found", n("SELECT COUNT(*) AS n FROM pics")?),
            ("files", n("SELECT COUNT(*) AS n FROM files")?),
            ("bytes", n("SELECT COALESCE(SUM(bytes), 0) AS n FROM files")?),
            ("searchesToday", js::n(day.searches)),
            ("listsBehind", n("SELECT COUNT(*) AS n FROM stale")?),
        ]))
    }
}

impl ItemPics {
    /** How many pictures were found for each game, most first: [{universe, game, n}]. */
    fn games(&self) -> R<Value> {
        let rows = self.sql().exec(
            "SELECT p.universe AS universe, COALESCE(g.game, '') AS game, COUNT(*) AS n FROM pics p LEFT JOIN games g ON g.universe = p.universe
        GROUP BY p.universe ORDER BY n DESC, p.universe",
            &[],
        )?;
        Ok(Value::Array(rows))
    }
}

/** A call on the one ItemPics object (store(env).method(args) in the JavaScript bot). */
async fn store(env: &Env, method: &str, args: Value) -> R<Value> {
    js::call_object(env, "ITEMPIC_STORE", "itempics", method, &args).await
}

fn has(env: &Env, name: &str) -> bool {
    js::binding(env, name).is_truthy()
}

/** POST /itempics/want from an app. */
pub async fn want_pictures(mut request: Request, env: &Env) -> R<Response> {
    let reply = |error: &str, status: u16| js::json_response(&obj(vec![("error", Value::String(error.into()))]), status);
    if !has(env, "ITEMPIC_STORE") {
        return reply("off", 503);
    }
    if has(env, "PING_LIMITER") {
        let ip = request.headers().get("CF-Connecting-IP")?.filter(|i| !i.is_empty()).unwrap_or_else(|| "unknown".into());
        let got = js::call(&js::binding(env, "PING_LIMITER"), "limit", &[js::to_js(&obj(vec![("key", Value::String(format!("pics:{ip}")))]))]).await?;
        if !js::truthy(js::get(&js::from_js(&got), "success")) {
            return reply("rate", 429);
        }
    }
    let raw = request.text().await?;
    if js::len16(&raw) > 40_000 {
        return reply("too large", 413);
    }
    let Some(want) = js::parse(&raw).and_then(|b| read_want(&b)) else {
        return reply("bad request", 400);
    };
    match store(env, "want", obj(vec![("want", want)])).await {
        Ok(v) => js::json_response(&v, 200),
        Err(_) => reply("busy", 503),
    }
}

/** POST /itempics/assets from an app: which private pictures are kept (ask), and the ones it got from Roblox (give). */
pub async fn asset_pictures(mut request: Request, env: &Env) -> R<Response> {
    let reply = |error: &str, status: u16| js::json_response(&obj(vec![("error", Value::String(error.into()))]), status);
    if !has(env, "ITEMPIC_STORE") {
        return reply("off", 503);
    }
    if has(env, "PING_LIMITER") {
        let ip = request.headers().get("CF-Connecting-IP")?.filter(|i| !i.is_empty()).unwrap_or_else(|| "unknown".into());
        let got = js::call(&js::binding(env, "PING_LIMITER"), "limit", &[js::to_js(&obj(vec![("key", Value::String(format!("assets:{ip}")))]))]).await?;
        if !js::truthy(js::get(&js::from_js(&got), "success")) {
            return reply("rate", 429);
        }
    }
    let raw = request.text().await?;
    if js::len16(&raw) > 200_000 {
        return reply("too large", 413);
    }
    let Some((ask, give)) = js::parse(&raw).and_then(|b| read_assets(&b)) else {
        return reply("bad request", 400);
    };
    let give: Vec<Value> = give.into_iter().map(|(id, url)| obj(vec![("id", Value::from(id)), ("url", Value::String(url))])).collect();
    let ask: Vec<Value> = ask.into_iter().map(Value::from).collect();
    match store(env, "assets", obj(vec![("ask", Value::Array(ask)), ("give", Value::Array(give))])).await {
        Ok(v) => js::json_response(&v, 200),
        Err(_) => reply("busy", 503),
    }
}

/** The bot's minute clock: one look-up when there is one waiting. */
pub async fn work_pictures(env: &Env) -> R<Value> {
    if has(env, "ITEMPIC_STORE") {
        store(env, "work", obj(vec![])).await
    } else {
        Ok(Value::Null)
    }
}

/** For /status. */
/** How many pictures players' apps got found for each game, most first ([{universe, game, n}]; none without the store). */
pub async fn pictures_by_game(env: &Env) -> R<Vec<Value>> {
    if !has(env, "ITEMPIC_STORE") {
        return Ok(Vec::new());
    }
    Ok(store(env, "games", obj(vec![])).await?.as_array().cloned().unwrap_or_default())
}

pub async fn pictures_status(env: &Env) -> R<Value> {
    if has(env, "ITEMPIC_STORE") {
        store(env, "status", obj(vec![])).await
    } else {
        Ok(Value::Null)
    }
}
