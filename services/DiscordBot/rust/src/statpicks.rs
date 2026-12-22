// What players pick in Game stats › Customize, put together for everyone: when enough PCs (MIN_PCS) track the same
// number in a game, by where it sits, it becomes that game's shared choice, and Bloxkeep reads it for every player of
// the game who has set nothing up. A PC sends only what it changed from what it was given (numbers it added or
// renamed, numbers it took away or hid), with the game's universe and the id it is counted online under; nothing about
// an account. Each PC has one say per game: sending again replaces it. The game's shared choice is written as
// s/<universe>.json in the pictures' bucket (itempics.rs), which the apps read from img.letanlex.id.vn, so reading it
// never calls the worker.
//
// Nothing here names a game: the same rule holds for every one.
use crate::js::{self, obj, Sql, R};
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;
use worker::{durable_object, DurableObject, Env, HttpMetadata, Request, Response, State};

/** PCs that must agree on a number before it is everyone's. */
pub const MIN_PCS: f64 = 3.0;
pub const MOST_STATS: usize = 24;
pub const MOST_HIDDEN: usize = 64;
pub const MOST_PATH: usize = 300;
pub const MOST_NAME: usize = 32;
pub const KINDS: [&str; 4] = ["number", "currency", "progress", "text"];
/** R2 writes a day at most for these lists (the pictures keep their own count). */
const WRITES_PER_DAY: f64 = 1000.0;

// Words a name may not hold, whole (English and Vietnamese).
const BAD: [&str; 29] = [
    "fuck", "fucking", "shit", "bitch", "cunt", "nigger", "nigga", "faggot", "retard", "whore", "slut", "porn", "dick", "pussy", "địt", "đụ", "lồn", "buồi", "cặc", "đéo", "đĩ", "óc chó", "vcl", "vkl", "clm",
    "đm", "dm", "dmm", "đmm",
];

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

fn plain_of(t: &str) -> String {
    static NOT_WORD: OnceLock<Regex> = OnceLock::new();
    let lower = js::normalize(t, "NFC").to_lowercase();
    format!(" {} ", js::trim(&re(&NOT_WORD, r"[^\p{L}\p{N}]+").replace_all(&lower, " ")))
}

/** A name with none of the BAD words in it, whole. */
pub fn clean(t: &str) -> bool {
    let p = plain_of(t);
    !BAD.iter().any(|w| p.contains(&format!(" {w} ")))
}

fn text(v: &Value) -> String {
    static SPACES: OnceLock<Regex> = OnceLock::new();
    match v.as_str() {
        Some(s) => js::trim(&re(&SPACES, &format!("[{}]+", js::S)).replace_all(&js::normalize(s, "NFC"), " ")).to_string(),
        None => String::new(),
    }
}

/**
 * A path the apps may send: under the player, short, one line, and with no long run of digits in it (a frame named
 * after the player's own user id, MineNameplate_1234567890, is theirs alone and would say who they are).
 */
pub fn path_ok(p: &Value) -> bool {
    static DIGITS: OnceLock<Regex> = OnceLock::new();
    match p.as_str() {
        Some(p) => p.starts_with("Player/") && js::len16(p) <= MOST_PATH && !p.contains(['\n', '\r']) && !re(&DIGITS, "[0-9]{7,}").is_match(p),
        None => false,
    }
}

pub fn pc_of(v: &Value) -> Option<String> {
    static HEX: OnceLock<Regex> = OnceLock::new();
    let lower = v.as_str()?.to_lowercase();
    re(&HEX, "^[0-9a-f]{32}$").is_match(&lower).then_some(lower)
}

/** A PC's say for a game, checked: { pc, universe, stats: [{ path, name, kind }], hide: [path] }, or None. */
pub fn read_vote(b: &Value) -> Option<Value> {
    let pc = pc_of(js::get(b, "pc"));
    let universe = match js::get(b, "universe") {
        Value::Null if b.get("universe").is_none() => f64::NAN,
        u => js::number(u),
    };
    let stats_in = js::get(b, "stats").as_array();
    let safe = universe.fract() == 0.0 && universe.abs() <= 9007199254740991.0;
    if pc.is_none() || !safe || universe <= 0.0 || stats_in.is_none() || stats_in.unwrap().len() > MOST_STATS {
        return None;
    }
    let hide: Vec<Value> = js::get(b, "hide").as_array().cloned().unwrap_or_default();
    if hide.len() > MOST_HIDDEN || !hide.iter().all(path_ok) {
        return None;
    }
    let mut stats = Vec::new();
    let mut seen: Vec<Value> = Vec::new();
    for s in stats_in.unwrap() {
        let name = text(js::get(s, "name"));
        let kind = js::get(s, "kind");
        if !path_ok(js::get(s, "path")) || name.is_empty() || name.chars().count() > MOST_NAME || !clean(&name) || (!kind.is_null() && !kind.as_str().map(|k| KINDS.contains(&k)).unwrap_or(false)) {
            return None;
        }
        let path = js::get(s, "path").clone();
        if seen.contains(&path) {
            continue;
        }
        seen.push(path.clone());
        stats.push(obj(vec![("path", path), ("name", Value::String(name)), ("kind", kind.clone())]));
    }
    let mut hidden: Vec<Value> = Vec::new();
    for p in hide {
        if !hidden.contains(&p) {
            hidden.push(p);
        }
    }
    hidden.retain(|p| !seen.contains(p));
    Some(obj(vec![("pc", Value::String(pc.unwrap())), ("universe", js::n(universe)), ("stats", Value::Array(stats)), ("hide", Value::Array(hidden))]))
}

struct Tally {
    path: Value,
    picks: usize,
    hides: usize,
    names: Vec<(String, usize)>,
    kinds: Vec<(String, usize)>,
    first: usize,
}

fn add(m: &mut Vec<(String, usize)>, k: String) {
    match m.iter_mut().find(|(x, _)| *x == k) {
        Some(e) => e.1 += 1,
        None => m.push((k, 1)),
    }
}

/** [...m].reduce((a, b) => (b[1] > a[1] ? b : a), ['', 0])[0] */
fn most(m: &[(String, usize)]) -> String {
    let mut best = (String::new(), 0);
    for (k, n) in m {
        if *n > best.1 {
            best = (k.clone(), *n);
        }
    }
    best.0
}

/**
 * A game's shared choice from every PC's say (rows of { path, name, kind, pick }: pick 1 tracks it, 0 takes it away):
 * a number goes in once `min` or more PCs track it and more track it than take it away, named as most of them named it
 * (the first such name on a tie) and of the kind most gave it; it is hidden once `min` or more PCs took it away and
 * fewer tracked it. Most tracked first, MOST_STATS at most; two numbers given one name, the one more PCs track keeps it.
 */
pub fn shared(rows: &[Value], min: f64) -> (Vec<Value>, Vec<Value>) {
    let mut by: Vec<Tally> = Vec::new();
    for r in rows {
        let path = js::get(r, "path").clone();
        let at = match by.iter().position(|p| p.path == path) {
            Some(i) => i,
            None => {
                let first = by.len();
                by.push(Tally { path, picks: 0, hides: 0, names: Vec::new(), kinds: Vec::new(), first });
                first
            }
        };
        let p = &mut by[at];
        if js::truthy(js::get(r, "pick")) {
            p.picks += 1;
            add(&mut p.names, js::string(js::get(r, "name")));
            let kind = js::get(r, "kind");
            if js::truthy(kind) {
                add(&mut p.kinds, js::string(kind));
            }
        } else {
            p.hides += 1;
        }
    }
    let mut chosen: Vec<&Tally> = by.iter().filter(|p| p.picks as f64 >= min && p.picks > p.hides).collect();
    chosen.sort_by(|a, b| b.picks.cmp(&a.picks).then(a.first.cmp(&b.first)));
    let mut names: Vec<String> = Vec::new();
    let stats: Vec<Value> = chosen
        .iter()
        .map(|p| {
            let mut s = obj(vec![("path", p.path.clone()), ("name", Value::String(most(&p.names)))]);
            if !p.kinds.is_empty() {
                s["kind"] = Value::String(most(&p.kinds));
            }
            s
        })
        .filter(|s| {
            let lower = js::string(js::get(s, "name")).to_lowercase();
            if names.contains(&lower) {
                false
            } else {
                names.push(lower);
                true
            }
        })
        .take(MOST_STATS)
        .collect();
    let hide: Vec<Value> = by.iter().filter(|p| p.hides as f64 >= min && p.hides > p.picks).map(|p| p.path.clone()).take(MOST_HIDDEN).collect();
    (stats, hide)
}

fn today(now: f64) -> String {
    js::cut(&js::iso(now), 10)
}

/** The object that keeps every PC's say and writes each game's shared choice to R2. One for all games. */
#[durable_object]
pub struct StatPicks {
    state: State,
    env: Env,
}

impl DurableObject for StatPicks {
    fn new(state: State, env: Env) -> Self {
        let sql = Sql::of(&state);
        // What ctx.blockConcurrencyWhile ran: every statement is synchronous, so nothing can come between them anyway.
        let _ = sql.exec(
            "CREATE TABLE IF NOT EXISTS says (universe INTEGER NOT NULL, pc TEXT NOT NULL, path TEXT NOT NULL,
        name TEXT NOT NULL, kind TEXT, pick INTEGER NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (universe, pc, path))",
            &[],
        );
        let _ = sql.exec("CREATE INDEX IF NOT EXISTS says_universe ON says (universe)", &[]);
        // What was written for each game last, so a say that changes nothing writes nothing.
        let _ = sql.exec("CREATE TABLE IF NOT EXISTS lists (universe INTEGER PRIMARY KEY, body TEXT NOT NULL, at INTEGER NOT NULL)", &[]);
        let _ = sql.exec("CREATE TABLE IF NOT EXISTS days (day TEXT PRIMARY KEY, writes INTEGER NOT NULL)", &[]);
        // What each PC's collector saw in a game (shapes, below): one row a PC a game, the newest.
        let _ = sql.exec(
            "CREATE TABLE IF NOT EXISTS shapes (universe INTEGER NOT NULL, pc TEXT NOT NULL, place INTEGER NOT NULL, body TEXT NOT NULL,
        at INTEGER NOT NULL, PRIMARY KEY (universe, pc))",
            &[],
        );
        // Setups players share in Game stats › Community (setups.rs).
        crate::setups::make_tables(&sql);
        StatPicks { state, env }
    }

    async fn fetch(&self, mut req: Request) -> worker::Result<Response> {
        let path = req.path();
        let args = js::object_args(&mut req).await?;
        js::object_reply(match path.as_str() {
            "/say" => self.say(js::get(&args, "v"), js::now()).await,
            "/status" => self.status(),
            "/shape" => self.shape(js::get(&args, "v"), js::now()),
            "/dump" => self.dump(),
            "/setupList" => {
                let place = js::get(&args, "place").as_f64();
                crate::setups::list(&Sql::of(&self.state), place, &js::string(js::get(&args, "pc")), js::get(&args, "newest") == &Value::Bool(true), js::now())
            }
            "/setupOne" => crate::setups::one(&Sql::of(&self.state), js::number(js::get(&args, "id")), &js::string(js::get(&args, "pc")), js::now()),
            "/setupGames" => crate::setups::games(&Sql::of(&self.state), &js::string(js::get(&args, "q"))),
            "/setupShare" => crate::setups::share(&Sql::of(&self.state), js::get(&args, "s"), js::now()),
            "/setupMark" => crate::setups::mark(&Sql::of(&self.state), js::number(js::get(&args, "id")), &js::string(js::get(&args, "pc")), &js::string(js::get(&args, "what")), js::now()),
            _ => Err(js::err(format!("no method {path}"))),
        })
    }
}

impl StatPicks {
    /** Replaces a PC's say for a game, then writes the game's shared choice when it changed. */
    async fn say(&self, v: &Value, now: f64) -> R<Value> {
        let sql = Sql::of(&self.state);
        let universe = js::get(v, "universe").clone();
        let pc = js::get(v, "pc").clone();
        let at = js::n(now);
        sql.exec("DELETE FROM says WHERE universe = ? AND pc = ?", &[universe.clone(), pc.clone()])?;
        for s in js::get(v, "stats").as_array().cloned().unwrap_or_default() {
            sql.exec(
                "INSERT INTO says (universe, pc, path, name, kind, pick, at) VALUES (?, ?, ?, ?, ?, 1, ?)",
                &[universe.clone(), pc.clone(), js::get(&s, "path").clone(), js::get(&s, "name").clone(), js::get(&s, "kind").clone(), at.clone()],
            )?;
        }
        for p in js::get(v, "hide").as_array().cloned().unwrap_or_default() {
            sql.exec("INSERT INTO says (universe, pc, path, name, kind, pick, at) VALUES (?, ?, ?, '', NULL, 0, ?)", &[universe.clone(), pc.clone(), p, at.clone()])?;
        }
        let min = js::num_or(&self.env, "STATPICKS_MIN", MIN_PCS);
        let (stats, hide) = shared(&sql.exec("SELECT path, name, kind, pick FROM says WHERE universe = ? ORDER BY at, path", &[universe.clone()])?, min);
        let count = stats.len();
        let empty = stats.is_empty() && hide.is_empty();
        let body = if empty { String::new() } else { js::stringify(&obj(vec![("universe", universe.clone()), ("stats", Value::Array(stats)), ("hide", Value::Array(hide))])) };
        let was = sql.exec("SELECT body FROM lists WHERE universe = ?", &[universe.clone()])?.first().map(|r| js::get(r, "body").clone()).filter(|b| !b.is_null());
        let was = was.map(|b| js::string(&b)).unwrap_or_default();
        let bucket = js::binding(&self.env, "ITEMPICS");
        if body == was || !bucket.is_truthy() {
            return Ok(obj(vec![("shared", Value::from(count))]));
        }
        let d = today(now);
        let writes = sql.exec("SELECT writes FROM days WHERE day = ?", &[Value::String(d.clone())])?.first().map(|r| js::get(r, "writes").clone()).filter(|w| !w.is_null()).map(|w| js::number(&w)).unwrap_or(0.0);
        if writes >= WRITES_PER_DAY {
            return Ok(obj(vec![("shared", Value::from(count)), ("later", Value::Bool(true))]));
        }
        let key = format!("s/{}.json", js::string(&universe));
        let r2 = self.env.bucket("ITEMPICS")?;
        if empty {
            r2.delete(&key).await?;
        } else {
            r2.put(&key, body.clone())
                .http_metadata(HttpMetadata { content_type: Some("application/json".into()), cache_control: Some("public, max-age=600".into()), ..Default::default() })
                .execute()
                .await?;
        }
        sql.exec(
            "INSERT INTO lists (universe, body, at) VALUES (?, ?, ?) ON CONFLICT (universe) DO UPDATE SET body = excluded.body, at = excluded.at",
            &[universe.clone(), Value::String(body), at.clone()],
        )?;
        sql.exec("INSERT INTO days (day, writes) VALUES (?, 1) ON CONFLICT (day) DO UPDATE SET writes = writes + 1", &[Value::String(d)])?;
        sql.exec("DELETE FROM days WHERE day < ?", &[Value::String(today(now - 40.0 * 86_400_000.0))])?;
        Ok(obj(vec![("shared", Value::from(count))]))
    }

    /** Counts for /status. */
    fn status(&self) -> R<Value> {
        let sql = Sql::of(&self.state);
        let n = |q: &str| sql.one(q, &[]).map(|r| js::get(&r, "n").clone());
        Ok(obj(vec![
            ("games", n("SELECT COUNT(DISTINCT universe) AS n FROM says")?),
            ("pcs", n("SELECT COUNT(DISTINCT pc) AS n FROM says")?),
            ("shared", n("SELECT COUNT(*) AS n FROM lists WHERE body != ''")?),
            ("shapeGames", n("SELECT COUNT(DISTINCT universe) AS n FROM shapes")?),
            ("shapes", n("SELECT COUNT(*) AS n FROM shapes")?),
        ]))
    }

    /** Keeps a PC's newest shapes for a game; past MOST_SHAPE_ROWS the oldest go. */
    fn shape(&self, v: &Value, now: f64) -> R<Value> {
        let sql = Sql::of(&self.state);
        sql.exec(
            "INSERT INTO shapes (universe, pc, place, body, at) VALUES (?, ?, ?, ?, ?)
        ON CONFLICT (universe, pc) DO UPDATE SET place = excluded.place, body = excluded.body, at = excluded.at",
            &[js::get(v, "universe").clone(), js::get(v, "pc").clone(), js::get(v, "place").clone(), Value::String(js::stringify(js::get(v, "shapes"))), js::n(now)],
        )?;
        sql.exec(
            "DELETE FROM shapes WHERE rowid IN (SELECT rowid FROM shapes ORDER BY at DESC LIMIT -1 OFFSET ?)",
            &[js::n(MOST_SHAPE_ROWS)],
        )?;
        Ok(obj(vec![("kept", Value::Bool(true))]))
    }

    /**
     * Everything kept, for measuring how Bloxkeep picks numbers: each game's shapes and the PCs' says, a PC as a number
     * of this dump only (its id never leaves).
     */
    fn dump(&self) -> R<Value> {
        let sql = Sql::of(&self.state);
        let mut pcs: Vec<String> = Vec::new();
        let mut index = |pc: &Value| {
            let pc = js::string(pc);
            match pcs.iter().position(|p| *p == pc) {
                Some(i) => i,
                None => {
                    pcs.push(pc);
                    pcs.len() - 1
                }
            }
        };
        let shapes: Vec<Value> = sql
            .exec("SELECT universe, pc, place, body, at FROM shapes ORDER BY universe, at", &[])?
            .iter()
            .map(|r| {
                obj(vec![
                    ("universe", js::get(r, "universe").clone()),
                    ("pc", Value::from(index(js::get(r, "pc")))),
                    ("place", js::get(r, "place").clone()),
                    ("at", js::get(r, "at").clone()),
                    ("shapes", js::parse(&js::string(js::get(r, "body"))).unwrap_or(Value::Null)),
                ])
            })
            .collect();
        let says: Vec<Value> = sql
            .exec("SELECT universe, pc, path, name, kind, pick FROM says ORDER BY universe", &[])?
            .iter()
            .map(|r| {
                obj(vec![
                    ("universe", js::get(r, "universe").clone()),
                    ("pc", Value::from(index(js::get(r, "pc")))),
                    ("path", js::get(r, "path").clone()),
                    ("name", js::get(r, "name").clone()),
                    ("kind", js::get(r, "kind").clone()),
                    ("pick", js::get(r, "pick").clone()),
                ])
            })
            .collect();
        Ok(obj(vec![("shapes", Value::Array(shapes)), ("says", Value::Array(says))]))
    }
}

/** Rows of shapes kept at most (a PC a game each). */
const MOST_SHAPE_ROWS: f64 = 20_000.0;
/** Lines of one game's shapes at most (the collector lists 200). */
pub const MOST_SHAPES: usize = 240;

/**
 * A PC's shapes for a game, checked: { pc, universe, place, shapes: [{ p, n, f, k, x, v, m, a, d, o }] }, or None. Each
 * line is a number the collector saw: where (p, a path under the player), its name (n), from a value or a screen
 * (f "v"/"s"), what it holds (k "n" number, "t" words, "b" on/off), the number rounded to three digits (x), whether
 * its screen was open (v), whether it moved while read (m), whether Bloxkeep tracked it on its own (a), the kind it
 * gave it (d). A line whose path or name fails is left out, not the whole say.
 */
pub fn read_shapes(b: &Value) -> Option<Value> {
    let pc = pc_of(js::get(b, "pc"))?;
    let whole = |v: &Value| v.as_f64().filter(|n| n.fract() == 0.0 && *n > 0.0 && *n <= 9007199254740991.0);
    let universe = whole(js::get(b, "universe"))?;
    let place = whole(js::get(b, "place"))?;
    let lines = js::get(b, "shapes").as_array()?;
    if lines.len() > MOST_SHAPES {
        return None;
    }
    let flag = |v: &Value| Value::Bool(v.as_bool() == Some(true));
    let mut out = Vec::new();
    for l in lines {
        let name = text(js::get(l, "n"));
        let f = js::get(l, "f").as_str().filter(|f| matches!(*f, "v" | "s"));
        let k = js::get(l, "k").as_str().filter(|k| matches!(*k, "n" | "t" | "b"));
        let d = js::get(l, "d");
        if !path_ok(js::get(l, "p")) || name.chars().count() > 48 || !clean(&name) || f.is_none() || k.is_none() || !(d.is_null() || d.as_str().is_some_and(|k| KINDS.contains(&k) || k == "time")) {
            continue;
        }
        let x = js::get(l, "x").as_f64().filter(|x| x.is_finite()).map(js::n).unwrap_or(Value::Null);
        let v = js::get(l, "v");
        out.push(obj(vec![
            ("p", js::get(l, "p").clone()),
            ("n", Value::String(name)),
            ("f", Value::String(f.unwrap().into())),
            ("k", Value::String(k.unwrap().into())),
            ("x", x),
            ("v", if v.is_boolean() { v.clone() } else { Value::Null }),
            ("m", flag(js::get(l, "m"))),
            ("a", flag(js::get(l, "a"))),
            ("d", d.clone()),
        ]));
    }
    Some(obj(vec![("pc", Value::String(pc)), ("universe", js::n(universe)), ("place", js::n(place)), ("shapes", Value::Array(out))]))
}

/** POST /statshapes from an app: what its collector saw in a game, for measuring Bloxkeep's own picking. */
pub async fn say_shapes(mut request: Request, env: &Env) -> R<Response> {
    if !has(env, "STATPICK_STORE") {
        return js::json_response(&obj(vec![("error", Value::String("off".into()))]), 503);
    }
    if has(env, "PING_LIMITER") {
        let ip = request.headers().get("CF-Connecting-IP")?.filter(|i| !i.is_empty()).unwrap_or_else(|| "unknown".into());
        let got = js::call(&js::binding(env, "PING_LIMITER"), "limit", &[js::to_js(&obj(vec![("key", Value::String(format!("shapes:{ip}")))]))]).await?;
        if !js::truthy(js::get(&js::from_js(&got), "success")) {
            return js::json_response(&obj(vec![("error", Value::String("rate".into()))]), 429);
        }
    }
    let raw = request.text().await?;
    if js::len16(&raw) > 80_000 {
        return js::json_response(&obj(vec![("error", Value::String("too large".into()))]), 413);
    }
    let Some(say) = js::parse(&raw).and_then(|b| read_shapes(&b)) else {
        return js::json_response(&obj(vec![("error", Value::String("bad request".into()))]), 400);
    };
    match store(env, "shape", obj(vec![("v", say)])).await {
        Ok(v) => js::json_response(&v, 200),
        Err(e) => js::json_response(&obj(vec![("error", Value::String(js::message(&e)))]), 500),
    }
}

/** GET /statshapes/dump, with the STATSHAPES_KEY secret in X-Dump-Key: everything kept. Without the secret set, none. */
pub async fn dump_shapes(request: Request, env: &Env) -> R<Response> {
    let key = js::var(env, "STATSHAPES_KEY").filter(|k| k.len() >= 24);
    let given = request.headers().get("X-Dump-Key")?;
    if key.is_none() || given != key || !has(env, "STATPICK_STORE") {
        return js::json_response(&obj(vec![("error", Value::String("not found".into()))]), 404);
    }
    match store(env, "dump", obj(vec![])).await {
        Ok(v) => js::json_response(&v, 200),
        Err(e) => js::json_response(&obj(vec![("error", Value::String(js::message(&e)))]), 500),
    }
}

/** A call on the one StatPicks object (store(env).method(args) in the JavaScript bot). */
pub(crate) async fn store(env: &Env, method: &str, args: Value) -> R<Value> {
    js::call_object(env, "STATPICK_STORE", "statpicks", method, &args).await
}

fn has(env: &Env, name: &str) -> bool {
    js::binding(env, name).is_truthy()
}

/** POST /statpicks from an app. */
pub async fn say_picks(mut request: Request, env: &Env) -> R<Response> {
    if !has(env, "STATPICK_STORE") {
        return js::json_response(&obj(vec![("error", Value::String("off".into()))]), 503);
    }
    if has(env, "PING_LIMITER") {
        let ip = request.headers().get("CF-Connecting-IP")?.filter(|i| !i.is_empty()).unwrap_or_else(|| "unknown".into());
        let got = js::call(&js::binding(env, "PING_LIMITER"), "limit", &[js::to_js(&obj(vec![("key", Value::String(format!("picks:{ip}")))]))]).await?;
        if !js::truthy(js::get(&js::from_js(&got), "success")) {
            return js::json_response(&obj(vec![("error", Value::String("rate".into()))]), 429);
        }
    }
    let raw = request.text().await?;
    if js::len16(&raw) > 40_000 {
        return js::json_response(&obj(vec![("error", Value::String("too large".into()))]), 413);
    }
    let Some(vote) = js::parse(&raw).and_then(|b| read_vote(&b)) else {
        return js::json_response(&obj(vec![("error", Value::String("bad request".into()))]), 400);
    };
    match store(env, "say", obj(vec![("v", vote)])).await {
        Ok(v) => js::json_response(&v, 200),
        Err(_) => js::json_response(&obj(vec![("error", Value::String("busy".into()))]), 503),
    }
}

/** For /status. */
pub async fn picks_status(env: &Env) -> R<Value> {
    if has(env, "STATPICK_STORE") {
        store(env, "status", obj(vec![])).await
    } else {
        Ok(Value::Null)
    }
}
