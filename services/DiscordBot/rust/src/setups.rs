// Game stats setups players share (the app's Game stats › Community): what to track in a game that Bloxkeep's own
// finding missed, by where each number sits, with the name and kind its maker gave it. A setup is data alone (paths,
// names, kinds), never code. Each PC has at most one per game (sharing again replaces it). Others take one (counted once
// a PC), like it, or report it (hidden after REPORTS_HIDE PCs did). "Works" counts the PCs whose numbers came in
// through it in the last day, so one a game update broke sinks by itself. Kept in the StatPicks object's tables.
//
// GET /setups?place=&pc=&sort=top|new (a game's, or all), GET /setups/games?q= (the games, or those whose name holds q),
// GET /setups/{id}?pc= (one whole), POST /setups (share),
// POST /setups/{id}/{take|like|unlike|dislike|undislike|report|works|remove} { pc }.
use crate::js::{self, obj, Sql, R};
use crate::statpicks::{clean, path_ok, pc_of, KINDS, MOST_HIDDEN, MOST_NAME, MOST_STATS};
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;
use worker::{Env, Request, Response, Url};

pub const MOST_TITLE: usize = 60;
pub const MOST_NOTE: usize = 200;
pub const MOST_GAME: usize = 60;
pub const MOST_DATA: usize = 12_000;
pub const REPORTS_HIDE: f64 = 3.0;
pub const SHARES_PER_DAY: f64 = 10.0;
const LISTED: f64 = 50.0;
const GAMES_LISTED: usize = 24;
const DAY: f64 = 86_400_000.0;

fn text(v: &Value) -> String {
    match v.as_str() {
        Some(s) => js::normalize(s, "NFC").split_whitespace().collect::<Vec<_>>().join(" "),
        None => String::new(),
    }
}

fn len(s: &str) -> usize {
    s.chars().count()
}

/** A maker's name: 2 to 20 letters, digits, spaces, dots, dashes, underscores, starting with a letter or digit. */
fn author_ok(a: &str) -> bool {
    static AUTHOR: OnceLock<Regex> = OnceLock::new();
    AUTHOR.get_or_init(|| Regex::new(r"^[\p{L}\p{N}][\p{L}\p{N} ._-]{1,19}$").unwrap()).is_match(a)
}

fn err(e: &str) -> Value {
    obj(vec![("error", Value::String(e.into()))])
}

fn whole(v: f64) -> Option<f64> {
    Some(v).filter(|n| n.fract() == 0.0 && *n > 0.0 && *n <= 9007199254740991.0)
}

/** The setup itself, checked (the collector checks it again): { placeId, stats: [{ path, name, kind? }], hide, auto } or None. */
pub fn read_data(d: &Value, place: f64) -> Option<Value> {
    if js::get(d, "placeId").as_f64() != Some(place) {
        return None;
    }
    let stats_in = js::get(d, "stats").as_array()?;
    if stats_in.len() > MOST_STATS {
        return None;
    }
    let hide_in: Vec<Value> = js::get(d, "hide").as_array().cloned().unwrap_or_default();
    if hide_in.len() > MOST_HIDDEN || !hide_in.iter().all(path_ok) {
        return None;
    }
    let mut stats = Vec::new();
    for s in stats_in {
        let name = text(js::get(s, "name"));
        let kind = js::get(s, "kind");
        if !path_ok(js::get(s, "path")) || name.is_empty() || len(&name) > MOST_NAME || !clean(&name) || !(kind.is_null() || kind.as_str().is_some_and(|k| KINDS.contains(&k))) {
            return None;
        }
        let mut one = obj(vec![("path", js::get(s, "path").clone()), ("name", Value::String(name))]);
        if !kind.is_null() {
            one["kind"] = kind.clone();
        }
        stats.push(one);
    }
    if stats.is_empty() && hide_in.is_empty() {
        return None;
    }
    let mut hide: Vec<Value> = Vec::new();
    for h in hide_in {
        if !hide.contains(&h) {
            hide.push(h);
        }
    }
    let out = obj(vec![
        ("placeId", js::n(place)),
        ("stats", Value::Array(stats)),
        ("hide", Value::Array(hide)),
        ("auto", Value::Bool(js::get(d, "auto").as_bool() != Some(false))),
    ]);
    (js::stringify(&out).len() <= MOST_DATA).then_some(out)
}

/** A share from an app, checked: { pc, place, game, title, note, author, data }, or { error }. */
pub fn read_share(b: &Value) -> Value {
    let pc = pc_of(js::get(b, "pc"));
    let place = js::get(b, "place").as_f64().and_then(whole);
    let (title, note, game, author) = (text(js::get(b, "title")), text(js::get(b, "note")), text(js::get(b, "game")), text(js::get(b, "author")));
    let (Some(pc), Some(place)) = (pc, place) else { return err("bad") };
    if title.is_empty() || len(&title) > MOST_TITLE || len(&note) > MOST_NOTE || len(&game) > MOST_GAME {
        return err("length");
    }
    if !author_ok(&author) {
        return err("author");
    }
    if ![&title, &note, &author].iter().all(|t| clean(t)) {
        return err("words");
    }
    let Some(data) = read_data(js::get(b, "data"), place) else { return err("data") };
    let or_null = |s: String| if s.is_empty() { Value::Null } else { Value::String(s) };
    obj(vec![
        ("pc", Value::String(pc)),
        ("place", js::n(place)),
        ("game", or_null(game)),
        ("title", Value::String(title)),
        ("note", or_null(note)),
        ("author", Value::String(author)),
        ("data", data),
    ])
}

/** The tables (in the StatPicks object). */
pub fn make_tables(sql: &Sql) {
    let _ = sql.exec(
        "CREATE TABLE IF NOT EXISTS setups (id INTEGER PRIMARY KEY AUTOINCREMENT, pc TEXT NOT NULL, place INTEGER NOT NULL,
    game TEXT, title TEXT NOT NULL, note TEXT, author TEXT NOT NULL, data TEXT NOT NULL, at INTEGER NOT NULL, made INTEGER NOT NULL,
    taken INTEGER NOT NULL DEFAULT 0, likes INTEGER NOT NULL DEFAULT 0, dislikes INTEGER NOT NULL DEFAULT 0,
    reports INTEGER NOT NULL DEFAULT 0, UNIQUE (pc, place))",
        &[],
    );
    let _ = sql.exec("CREATE INDEX IF NOT EXISTS setups_place ON setups (place)", &[]);
    // What each PC did to each (once): took it, liked or disliked it, reported it; when numbers last came in through it.
    let _ = sql.exec(
        "CREATE TABLE IF NOT EXISTS setup_marks (setup INTEGER NOT NULL, pc TEXT NOT NULL, kind TEXT NOT NULL, at INTEGER NOT NULL,
    PRIMARY KEY (setup, pc, kind))",
        &[],
    );
}

fn shown(r: &Value, pc: &str) -> Value {
    let names: Vec<Value> = js::parse(&js::string(js::get(r, "data")))
        .and_then(|d| d.get("stats").and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .iter()
        .map(|s| js::get(s, "name").clone())
        .collect();
    let vote = js::string(js::get(r, "vote"));
    let num = |k: &str| match js::get(r, k) {
        Value::Null => js::n(0.0),
        v => v.clone(),
    };
    obj(vec![
        ("id", js::get(r, "id").clone()),
        ("place", js::get(r, "place").clone()),
        ("game", js::get(r, "game").clone()),
        ("title", js::get(r, "title").clone()),
        ("note", js::get(r, "note").clone()),
        ("author", js::get(r, "author").clone()),
        ("at", js::get(r, "at").clone()),
        ("stats", Value::Array(names)),
        ("taken", num("taken")),
        ("likes", num("likes")),
        ("dislikes", num("dislikes")),
        ("works", num("works")),
        ("liked", Value::Bool(vote == "like")),
        ("disliked", Value::Bool(vote == "dislike")),
        ("mine", Value::Bool(!pc.is_empty() && js::string(js::get(r, "pc")) == pc)),
    ])
}

const WITH_MARKS: &str = "SELECT s.*, (SELECT COUNT(*) FROM setup_marks m WHERE m.setup = s.id AND m.kind = 'works' AND m.at >= ?) AS works,
  (SELECT m.kind FROM setup_marks m WHERE m.setup = s.id AND m.kind IN ('like', 'dislike') AND m.pc = ?) AS vote FROM setups s";

/** The setups for a game (place), or of all games: working in the last day first, then likes less dislikes, then taken (or newest). */
pub fn list(sql: &Sql, place: Option<f64>, pc: &str, newest: bool, now: f64) -> R<Value> {
    let order = if newest { "s.at DESC" } else { "works DESC, s.likes - s.dislikes DESC, s.taken DESC, s.at DESC" };
    let mut binds = vec![js::n(now - DAY), Value::String(pc.into()), js::n(REPORTS_HIDE)];
    if let Some(p) = place {
        binds.push(js::n(p));
    }
    binds.push(js::n(LISTED));
    let q = format!("{WITH_MARKS} WHERE s.reports < ? {} ORDER BY {order} LIMIT ?", if place.is_some() { "AND s.place = ?" } else { "" });
    Ok(obj(vec![("setups", Value::Array(sql.exec(&q, &binds)?.iter().map(|r| shown(r, pc)).collect()))]))
}

/** One setup whole, to use. */
pub fn one(sql: &Sql, id: f64, pc: &str, now: f64) -> R<Value> {
    let rows = sql.exec(&format!("{WITH_MARKS} WHERE s.id = ? AND s.reports < ?"), &[js::n(now - DAY), Value::String(pc.into()), js::n(id), js::n(REPORTS_HIDE)])?;
    let setup = match rows.first() {
        Some(r) => {
            let mut s = shown(r, pc);
            s["data"] = js::parse(&js::string(js::get(r, "data"))).unwrap_or(Value::Null);
            s
        }
        None => Value::Null,
    };
    Ok(obj(vec![("setup", setup)]))
}

/** The games with setups, most setups first; with `q`, only those whose name holds it (any case). */
pub fn games(sql: &Sql, q: &str) -> R<Value> {
    let like = format!("%{}%", q.to_lowercase().replace(['%', '_', '\\'], ""));
    let rows = sql.exec(
        "SELECT place, MAX(game) AS game, COUNT(*) AS n FROM setups WHERE reports < ? AND (? = '' OR lower(game) LIKE ?)
    GROUP BY place ORDER BY n DESC, place LIMIT ?",
        &[js::n(REPORTS_HIDE), Value::String(q.into()), Value::String(like), Value::from(GAMES_LISTED)],
    )?;
    let games = rows
        .iter()
        .map(|r| obj(vec![("place", js::get(r, "place").clone()), ("game", js::get(r, "game").clone()), ("setups", js::get(r, "n").clone()), ("tracking", js::n(0.0))]))
        .collect();
    Ok(obj(vec![("games", Value::Array(games))]))
}

/** Shares this PC's setup for the game, or replaces the one it shared before (its likes and takes stay). */
pub fn share(sql: &Sql, s: &Value, now: f64) -> R<Value> {
    let pc = js::get(s, "pc").clone();
    let today = js::number(js::get(&sql.one("SELECT COUNT(*) AS n FROM setups WHERE pc = ? AND at >= ?", &[pc.clone(), js::n(now - DAY)])?, "n"));
    if today >= SHARES_PER_DAY {
        return Ok(err("many"));
    }
    let data = Value::String(js::stringify(js::get(s, "data")));
    let g = |k: &str| js::get(s, k).clone();
    if let Some(was) = sql.exec("SELECT id FROM setups WHERE pc = ? AND place = ?", &[pc.clone(), g("place")])?.first() {
        let id = js::get(was, "id").clone();
        sql.exec("UPDATE setups SET game = ?, title = ?, note = ?, author = ?, data = ?, at = ? WHERE id = ?", &[g("game"), g("title"), g("note"), g("author"), data, js::n(now), id.clone()])?;
        return Ok(obj(vec![("id", id)]));
    }
    sql.exec(
        "INSERT INTO setups (pc, place, game, title, note, author, data, at, made) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        &[pc, g("place"), g("game"), g("title"), g("note"), g("author"), data, js::n(now), js::n(now)],
    )?;
    let id = js::get(&sql.one("SELECT last_insert_rowid() AS id", &[])?, "id").clone();
    Ok(obj(vec![("id", id)]))
}

fn column(kind: &str) -> Option<&'static str> {
    match kind {
        "take" => Some("taken"),
        "like" => Some("likes"),
        "dislike" => Some("dislikes"),
        "report" => Some("reports"),
        _ => None,
    }
}

/** take | like | unlike | dislike | undislike | report | works | remove, by a PC. A like takes back the PC's dislike, and
 * the other way round. */
pub fn mark(sql: &Sql, id: f64, pc: &str, what: &str, now: f64) -> R<Value> {
    let Some(s) = sql.exec("SELECT id, pc FROM setups WHERE id = ?", &[js::n(id)])?.into_iter().next() else { return Ok(err("gone")) };
    let (idv, pcv) = (js::n(id), Value::String(pc.into()));
    if what == "remove" {
        if js::string(js::get(&s, "pc")) != pc {
            return Ok(err("not yours"));
        }
        sql.exec("DELETE FROM setups WHERE id = ?", &[idv.clone()])?;
        sql.exec("DELETE FROM setup_marks WHERE setup = ?", &[idv])?;
        return Ok(obj(vec![]));
    }
    let take_back = |kind: &str| -> R<()> {
        let k = Value::String(kind.into());
        if !sql.exec("SELECT 1 AS x FROM setup_marks WHERE setup = ? AND pc = ? AND kind = ?", &[idv.clone(), pcv.clone(), k.clone()])?.is_empty() {
            sql.exec("DELETE FROM setup_marks WHERE setup = ? AND pc = ? AND kind = ?", &[idv.clone(), pcv.clone(), k])?;
            if let Some(c) = column(kind) {
                sql.exec(&format!("UPDATE setups SET {c} = MAX({c} - 1, 0) WHERE id = ?"), &[idv.clone()])?;
            }
        }
        Ok(())
    };
    if what == "unlike" || what == "undislike" {
        take_back(&what[2..])?;
        return Ok(obj(vec![]));
    }
    if !["take", "like", "dislike", "report", "works"].contains(&what) || (what == "report" && js::string(js::get(&s, "pc")) == pc) {
        return Ok(err("bad"));
    }
    if what == "like" || what == "dislike" {
        take_back(if what == "like" { "dislike" } else { "like" })?;
    }
    let w = Value::String(what.into());
    let had = !sql.exec("SELECT 1 AS x FROM setup_marks WHERE setup = ? AND pc = ? AND kind = ?", &[idv.clone(), pcv.clone(), w.clone()])?.is_empty();
    sql.exec(
        "INSERT INTO setup_marks (setup, pc, kind, at) VALUES (?, ?, ?, ?) ON CONFLICT (setup, pc, kind) DO UPDATE SET at = excluded.at",
        &[idv.clone(), pcv, w, js::n(now)],
    )?;
    if let (false, Some(c)) = (had, column(what)) {
        sql.exec(&format!("UPDATE setups SET {c} = {c} + 1 WHERE id = ?"), &[idv])?;
    }
    Ok(obj(vec![]))
}

/** The routes (see the top): at most what PING_LIMITER lets one address ask a minute, under its own key. */
pub async fn route(mut request: Request, url: &Url, env: &Env) -> R<Response> {
    if !js::binding(env, "STATPICK_STORE").is_truthy() {
        return js::json_response(&err("off"), 503);
    }
    if js::binding(env, "PING_LIMITER").is_truthy() {
        let ip = request.headers().get("CF-Connecting-IP")?.filter(|i| !i.is_empty()).unwrap_or_else(|| "unknown".into());
        let got = js::call(&js::binding(env, "PING_LIMITER"), "limit", &[js::to_js(&obj(vec![("key", Value::String(format!("setups:{ip}")))]))]).await?;
        if !js::truthy(js::get(&js::from_js(&got), "success")) {
            return js::json_response(&err("rate"), 429);
        }
    }
    let parts: Vec<String> = url.path().split('/').filter(|p| !p.is_empty()).map(str::to_owned).collect();
    let param = |k: &str| url.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
    let pc = pc_of(&Value::String(param("pc").unwrap_or_default())).unwrap_or_default();
    let id_of = |s: &str| s.parse::<f64>().ok().and_then(whole);
    async fn answer(env: &Env, method: &str, args: Value, bad: u16) -> R<Response> {
        match crate::statpicks::store(env, method, args).await {
            Ok(v) => {
                let status = if v.get("error").is_some() { bad } else { 200 };
                js::json_response(&v, status)
            }
            Err(_) => js::json_response(&err("busy"), 503),
        }
    }
    if request.method() == worker::Method::Get {
        if parts.len() == 2 && parts[1] == "games" {
            let q: String = text(&Value::String(param("q").unwrap_or_default())).chars().take(MOST_GAME).collect();
            return answer(env, "setupGames", obj(vec![("q", Value::String(q))]), 400).await;
        }
        if parts.len() == 1 {
            let place = param("place").and_then(|p| id_of(&p)).map(js::n).unwrap_or(Value::Null);
            let newest = param("sort").as_deref() == Some("new");
            return answer(env, "setupList", obj(vec![("place", place), ("pc", Value::String(pc)), ("newest", Value::Bool(newest))]), 400).await;
        }
        if let (2, Some(id)) = (parts.len(), id_of(&parts[1])) {
            return answer(env, "setupOne", obj(vec![("id", js::n(id)), ("pc", Value::String(pc))]), 400).await;
        }
        return js::json_response(&err("not found"), 404);
    }
    if request.method() != worker::Method::Post {
        return js::json_response(&err("not found"), 404);
    }
    let raw = request.text().await?;
    if js::len16(&raw) > 16_000 {
        return js::json_response(&err("too large"), 413);
    }
    let Some(body) = js::parse(&raw) else { return js::json_response(&err("bad"), 400) };
    if parts.len() == 1 {
        let s = read_share(&body);
        if s.get("error").is_some() {
            return js::json_response(&s, 400);
        }
        return answer(env, "setupShare", obj(vec![("s", s)]), 429).await;
    }
    let (Some(id), Some(who)) = (parts.get(1).and_then(|p| id_of(p)), pc_of(js::get(&body, "pc"))) else { return js::json_response(&err("bad"), 400) };
    if parts.len() != 3 {
        return js::json_response(&err("bad"), 400);
    }
    answer(env, "setupMark", obj(vec![("id", js::n(id)), ("pc", Value::String(who)), ("what", Value::String(parts[2].clone()))]), 400).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_share_is_checked_like_the_javascript_one() {
        let pc = "0123456789abcdef0123456789abcdef";
        let good = json!({ "pc": pc, "place": 42, "title": "  Money  and   gems ", "author": "Noob_1", "data": { "placeId": 42, "stats": [{ "path": "Player/leaderstats/Money", "name": "Money", "kind": "currency" }] } });
        let s = read_share(&good);
        assert!(s.get("error").is_none(), "{s}");
        assert_eq!(s["title"], "Money and gems");
        assert_eq!(s["data"]["auto"], true);
        let mut bad = good.clone();
        bad["author"] = json!("!x");
        assert_eq!(read_share(&bad)["error"], "author");
        let mut bad = good.clone();
        bad["data"]["placeId"] = json!(43);
        assert_eq!(read_share(&bad)["error"], "data");
        let mut bad = good.clone();
        bad["data"]["stats"][0]["path"] = json!("Player/Nameplate_1234567890/Money");
        assert_eq!(read_share(&bad)["error"], "data");
        let mut bad = good;
        bad["title"] = json!("đm game");
        assert_eq!(read_share(&bad)["error"], "words");
    }
}
