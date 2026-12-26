// The worker's own doors: Discord's slash commands and buttons (/interactions), the apps' beats, badge, latest version,
// Wiki tab and item pictures, the dashboard, and the minute's cron. Everything that keeps state goes to the bot's object
// (gateway), called on a path per method (gateway/rpc.rs).
use crate::calls::{once_more, CallError};
use crate::discord::verify;
use crate::errors::error_choices;
use crate::gateway::{DOWNLOADS_EVERY, OBJECT, PLACE};
use crate::itempics::{asset_pictures, pictures_status, want_pictures, work_pictures};
use crate::js::{self, obj, R};
use crate::online::{dashboard_key, dashboard_page, read_beat, DAYS_SHOWN};
use crate::prices::PRICE_SOURCES;
use crate::statpicks::{dump_shapes, picks_status, say_picks, say_shapes};
use crate::texts::lang;
use crate::wiki::{popular_games, wiki_sources};
use serde_json::{json, Value};
use std::sync::OnceLock;
use wasm_bindgen::{JsCast, JsValue};
use worker::{event, Cache, Context, Env, Headers, Request, Response, ScheduleContext, ScheduledEvent};

/** The bot's object's name. */
fn bot_name(env: &Env) -> String {
    js::var(env, "OBJECT_NAME").filter(|n| !n.is_empty()).unwrap_or_else(|| OBJECT.into())
}

/** The bot's object: made in eastern North America the first time, then wherever it is. */
fn bot(env: &Env) -> R<worker::Stub> {
    env.durable_object("GATEWAY")?.get_by_name_with_location_hint(&bot_name(env), PLACE)
}

/** A call to the bot's object (one of its methods, rpc.rs): its answer, or what it threw (Cloudflare's `retryable` kept). */
pub async fn call(env: &Env, method: &str, args: Value) -> Result<Value, CallError> {
    let thrown = |e: JsValue| CallError { retryable: js_sys::Reflect::get(&e, &"retryable".into()).ok().and_then(|r| r.as_bool()) == Some(true), message: js::message(&js::js_error(e)) };
    let ns = js::binding(env, "GATEWAY");
    let f = |target: &JsValue, name: &str| -> Result<js_sys::Function, CallError> {
        js_sys::Reflect::get(target, &name.into()).map_err(thrown)?.dyn_into::<js_sys::Function>().map_err(|_| CallError { retryable: false, message: format!("{name} is not a function") })
    };
    let id = f(&ns, "idFromName")?.call1(&ns, &bot_name(env).into()).map_err(thrown)?;
    let hint = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&hint, &"locationHint".into(), &PLACE.into());
    let stub = f(&ns, "get")?.call2(&ns, &id, &hint).map_err(thrown)?;
    let init = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&init, &"method".into(), &"POST".into());
    let _ = js_sys::Reflect::set(&init, &"body".into(), &js::stringify(&args).into());
    let promise: js_sys::Promise = f(&stub, "fetch")?.call2(&stub, &format!("https://object/{method}").into(), &init).map_err(thrown)?.unchecked_into();
    let got = wasm_bindgen_futures::JsFuture::from(promise).await.map_err(thrown)?;
    let mut res = Response::from(got.unchecked_into::<web_sys::Response>());
    let text = res.text().await?;
    if res.status_code() == 500 && res.headers().get("x-thrown")?.is_some() {
        return Err(CallError { retryable: false, message: text });
    }
    js::parse(&text).ok_or_else(|| CallError { retryable: false, message: format!("object answered {}: {text}", res.status_code()) })
}

/** A call someone waits for, made once more if the object was starting over (a deploy: calls.rs). */
pub async fn ask(env: &Env, method: &str, args: Value) -> Result<Value, CallError> {
    once_more(|| (), |_| call(env, method, args.clone())).await
}

fn thrown(e: CallError) -> worker::Error {
    worker::Error::JsError(e.message)
}

/** Response.json(value, { status, headers }) */
fn json_with(v: &Value, status: u16, headers: &[(&str, &str)]) -> R<Response> {
    let h = Headers::new();
    h.set("content-type", "application/json")?;
    for (k, v) in headers {
        h.set(k, v)?;
    }
    Ok(Response::ok(js::stringify(v))?.with_status(status).with_headers(h))
}

/** new Response(text, { status, headers }) */
fn text_with(text: &str, status: u16, headers: &[(&str, &str)]) -> R<Response> {
    let h = Headers::new();
    h.set("content-type", "text/plain;charset=UTF-8")?;
    for (k, v) in headers {
        h.set(k, v)?;
    }
    Ok(Response::ok(text)?.with_status(status).with_headers(h))
}

/** The rate limit on the apps' doors (a few dozen a minute from one address); the address is only its key, never kept. */
async fn limited(request: &Request, env: &Env) -> R<bool> {
    let Ok(limiter) = env.rate_limiter("PING_LIMITER") else { return Ok(false) };
    let key = request.headers().get("CF-Connecting-IP")?.filter(|k| !k.is_empty()).unwrap_or_else(|| "unknown".into());
    Ok(!limiter.limit(key).await?.success)
}

/**
 * A Bloxkeep app saying it's open (or closing). Small bodies only, and a few dozen a minute from one address at most
 * (an internet café's PCs share one); the address is only the rate limit's key, never kept.
 */
async fn ping(mut request: Request, env: &Env) -> R<Response> {
    if limited(&request, env).await? {
        return json_with(&json!({ "error": "rate" }), 429, &[]);
    }
    let raw = request.text().await?;
    if js::len16(&raw) > 3000 {
        return json_with(&json!({ "error": "too large" }), 413, &[]);
    }
    let beat = js::parse(&raw).and_then(|v| read_beat(&v));
    let Some(beat) = beat else { return json_with(&json!({ "error": "bad beat" }), 400, &[]) };
    match call(env, "beat", json!([beat])).await {
        Ok(v) => json_with(&v, 200, &[]),
        Err(_) => json_with(&json!({ "error": "busy" }), 503, &[]), // the object starting over (a deploy): the next beat counts
    }
}

/** Number(x).toFixed(digits), as JavaScript rounds it. */
fn to_fixed(x: f64, digits: u8) -> String {
    js_sys::Number::from(x).to_fixed(digits).map(String::from).unwrap_or_else(|_| format!("{x:.*}", digits as usize))
}

/**
 * The README's downloads badge (shields.io's endpoint badge reads this): the install files' downloads, as the bot's
 * object last read them (Gateway.downloads), kept as long per Cloudflare location. "unknown" only before the count was
 * ever read.
 */
async fn downloads_badge(env: &Env, ctx: &Context) -> R<Response> {
    let key = "https://bloxkeep-bot.invalid/badge/downloads";
    let cache = Cache::default();
    if let Some(hit) = cache.get(key, false).await? {
        return Ok(hit);
    }
    let n = ask(env, "downloads", json!([])).await.unwrap_or(Value::Null);
    if n.is_null() {
        return json_with(&json!({ "schemaVersion": 1, "label": "downloads", "message": "unknown", "color": "lightgrey", "isError": true }), 200, &[("Cache-Control", "max-age=300")]);
    }
    let x = js::number(&n);
    let message = if x >= 1000.0 {
        let t = to_fixed(x / 1000.0, if x >= 10_000.0 { 0 } else { 1 });
        format!("{}k", t.strip_suffix(".0").unwrap_or(&t))
    } else {
        js::string(&n)
    };
    let seconds = (js::var_num(env, "DOWNLOADS_EVERY_MS", DOWNLOADS_EVERY) / 1000.0).floor();
    let mut res = json_with(&json!({ "schemaVersion": 1, "label": "downloads", "message": message, "color": "brightgreen" }), 200, &[("Cache-Control", &format!("public, max-age={}", js::num_str(seconds)))])?;
    if seconds > 0.0 {
        let copy = res.cloned()?;
        ctx.wait_until(async move {
            let _ = Cache::default().put(key, copy).await;
        });
    }
    Ok(res)
}

/** A cached answer of the object's (the newest version, what the community plays): kept `seconds` per Cloudflare location. */
async fn cached_answer(env: &Env, ctx: &Context, key: &'static str, method: &str, field: &str, seconds_var: &str, seconds: f64) -> R<Response> {
    let cache = Cache::default();
    if let Some(hit) = cache.get(key, false).await? {
        return Ok(hit);
    }
    let v = ask(env, method, json!([])).await.unwrap_or(Value::Null);
    let seconds = js::var_num(env, seconds_var, seconds);
    let keep = js::truthy(&v) && seconds > 0.0;
    let control = if keep { format!("public, max-age={}", js::num_str(seconds)) } else { "no-store".into() };
    let mut res = json_with(&obj(vec![(field, v)]), 200, &[("Cache-Control", &control)])?;
    if keep {
        let copy = res.cloned()?;
        ctx.wait_until(async move {
            let _ = Cache::default().put(key, copy).await;
        });
    }
    Ok(res)
}

/**
 * An item's picture for the apps' price lists: only one a list has now (the object says), fetched once and kept a week
 * per Cloudflare location, so the website's picture host sees a few reads a week rather than one per app.
 */
async fn price_image(u: &str, env: &Env, ctx: &Context) -> R<Response> {
    let key = format!("https://bloxkeep-bot.invalid/prices/img?u={}", js::encode_uri_component(u));
    let cache = Cache::default();
    if let Some(hit) = cache.get(key.as_str(), false).await? {
        return Ok(hit);
    }
    if !u.starts_with("https://") || !js::truthy(&ask(env, "priceImage", json!([u])).await.unwrap_or(Value::Bool(false))) {
        return text_with("not found", 404, &[]);
    }
    let got = js::fetch(u, "GET", &[("User-Agent", "Bloxkeep-bot/1.0 (+https://bloxkeep.github.io/roblox-account-manager)")], None).await.ok();
    let content_type = got.as_ref().and_then(|g| g.headers().get("Content-Type").ok().flatten()).unwrap_or_default();
    static IMAGE: OnceLock<regex::Regex> = OnceLock::new();
    let image = IMAGE.get_or_init(|| regex::Regex::new("^image/(png|jpeg|webp|gif)$").unwrap());
    let ok = got.as_ref().is_some_and(|g| (200..300).contains(&g.status_code()));
    if !ok || !image.is_match(js::trim(content_type.split(';').next().unwrap_or(""))) {
        return text_with("not found", 404, &[("Cache-Control", "max-age=600")]);
    }
    let body = got.unwrap().bytes().await?;
    if body.len() > 2_000_000 {
        return text_with("too big", 404, &[]);
    }
    let h = Headers::new();
    h.set("Content-Type", &content_type)?;
    h.set("Cache-Control", "public, max-age=604800")?;
    h.set("X-Content-Type-Options", "nosniff")?;
    let mut res = Response::from_bytes(body)?.with_headers(h);
    let copy = res.cloned()?;
    ctx.wait_until(async move {
        let _ = Cache::default().put(key.as_str(), copy).await;
    });
    Ok(res)
}

/** The games the list is made of, as a short word: a new game (a deploy) makes the list's cache key a new one. */
pub fn games_key() -> &'static str {
    static KEY: OnceLock<String> = OnceLock::new();
    KEY.get_or_init(|| {
        let part = |v: &Value| if v.is_null() { String::new() } else { js::string(v) };
        let mut list: Vec<String> = popular_games().iter().chain(wiki_sources().iter()).map(|g| format!("{}:{}:{}", part(js::get(g, "game")), part(js::get(g, "place")), part(js::get(g, "wiki")))).collect();
        list.extend(PRICE_SOURCES.iter().map(|g| format!("{}:{}:", g.game, g.place.map(js::num_str).unwrap_or_default())));
        let h = list.join(",").encode_utf16().fold(7u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32));
        radix36(h)
    })
}

/** n.toString(36) */
fn radix36(mut n: u32) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap()
}

/**
 * The Wiki tab's list of games (/wiki) and one game's items (/wiki/<game>): kept 10 minutes per Cloudflare location, so
 * many apps opening the tab wake the object a few times an hour (an app keeps what it got for longer).
 */
async fn wiki(path: &str, env: &Env, ctx: &Context) -> R<Response> {
    let id = if path == "/wiki" {
        None
    } else {
        Some(String::from(js_sys::decode_uri_component(&path["/wiki/".len()..]).map_err(js::js_error)?))
    };
    static ID: OnceLock<regex::Regex> = OnceLock::new();
    if id.as_ref().is_some_and(|i| !ID.get_or_init(|| regex::Regex::new("^[a-z0-9-]{1,40}$").unwrap()).is_match(i)) {
        return json_with(&json!({ "error": "not found" }), 404, &[]);
    }
    // The list's key changes with its games, so a new game (a deploy) isn't hidden behind the old list for 10 minutes.
    let key = format!("https://bloxkeep-bot.invalid/wiki{}", match &id {
        Some(i) if !i.is_empty() => format!("/{i}"),
        _ => format!("?g={}", games_key()),
    });
    let cache = Cache::default();
    if let Some(hit) = cache.get(key.as_str(), false).await? {
        return Ok(hit);
    }
    let body = match &id {
        Some(i) => ask(env, "wikiGame", json!([i])).await,
        None => ask(env, "wikiIndex", json!([])).await,
    };
    let Ok(body) = body else { return json_with(&json!({ "error": "busy" }), 503, &[("Cache-Control", "no-store")]) };
    if body.is_null() {
        return json_with(&json!({ "error": "not found" }), 404, &[("Cache-Control", "max-age=60")]);
    }
    let seconds = js::var_num(env, "WIKI_CACHE_S", 600.0);
    let control = if seconds > 0.0 { format!("public, max-age={}", js::num_str(seconds)) } else { "no-store".into() };
    let mut res = json_with(&body, 200, &[("Cache-Control", &control)])?;
    if seconds > 0.0 {
        let copy = res.cloned()?;
        ctx.wait_until(async move {
            let _ = Cache::default().put(key.as_str(), copy).await;
        });
    }
    Ok(res)
}

/** The dashboard's doors: open only with the key /online gives. */
fn key_ok(url: &worker::Url, env: &Env) -> bool {
    let key = dashboard_key(js::var(env, "DISCORD_TOKEN").as_deref());
    let given = url.query_pairs().find(|(k, _)| k == "key").map(|(_, v)| v.to_string());
    key.is_some() && given == key
}

/** The captcha's picture with the answer, as the file its embed shows (multipart: payload_json, files[0]). */
fn with_picture(reply: &Value, png: &[u8]) -> R<Response> {
    let global = js_sys::global();
    let make = |name: &str, args: &js_sys::Array| -> R<JsValue> {
        let class: js_sys::Function = js_sys::Reflect::get(&global, &name.into()).map_err(js::js_error)?.unchecked_into();
        js_sys::Reflect::construct(&class, args).map_err(js::js_error)
    };
    let form = make("FormData", &js_sys::Array::new())?;
    let append: js_sys::Function = js_sys::Reflect::get(&form, &"append".into()).map_err(js::js_error)?.unchecked_into();
    append.call2(&form, &"payload_json".into(), &js::stringify(reply).into()).map_err(js::js_error)?;
    let bytes = js_sys::Uint8Array::from(png);
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type("image/png");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&js_sys::Array::of1(&bytes), &opts).map_err(js::js_error)?;
    append.call3(&form, &"files[0]".into(), &blob, &"captcha.png".into()).map_err(js::js_error)?;
    let res = make("Response", &js_sys::Array::of1(&form))?;
    Ok(Response::from(res.unchecked_into::<web_sys::Response>()))
}

/** request.cf?.colo ?? null */
fn colo_of(request: &Request) -> Value {
    request.cf().map(|cf| Value::String(cf.colo())).unwrap_or(Value::Null)
}

/** A panic's message in the Worker's log (the object's too: one module), not only "unreachable". */
#[event(start)]
fn start() {
    console_error_panic_hook::set_once();
}

#[event(fetch)]
async fn fetch(mut request: Request, env: Env, ctx: Context) -> R<Response> {
    let url = request.url()?;
    let path = url.path().to_string();
    let method = request.method();
    let post = method == worker::Method::Post;
    if path == "/status" {
        let mut status = call(&env, "status", json!([])).await.map_err(thrown)?;
        status["itemPictures"] = pictures_status(&env).await.unwrap_or(Value::Null);
        status["statPicks"] = picks_status(&env).await.unwrap_or(Value::Null);
        return json_with(&status, 200, &[("Cache-Control", "no-store")]);
    }
    if path == "/itempics/want" && post {
        // an app's inventory things with no picture (itempics.rs)
        return want_pictures(request, &env).await;
    }
    if path == "/itempics/assets" && post {
        // a game's private pictures: which are kept, and the ones an app got from Roblox (itempics.rs)
        return asset_pictures(request, &env).await;
    }
    if path == "/statshapes" && post {
        // what a PC's collector saw in a game, for measuring Bloxkeep's own picking (statpicks.rs)
        return say_shapes(request, &env).await;
    }
    if path == "/statshapes/dump" {
        return dump_shapes(request, &env).await;
    }
    if path == "/setups" || path.starts_with("/setups/") {
        // setups players share in Game stats › Community (setups.rs)
        return crate::setups::route(request, &url, &env).await;
    }
    if path == "/statpicks" && post {
        // what a PC tracks in a game, for everyone's shared choice (statpicks.rs)
        return say_picks(request, &env).await;
    }
    if path == "/discord" {
        // the app's Discord button
        let to = call(&env, "invite", json!([])).await.map_err(thrown)?;
        let h = Headers::new();
        h.set("Location", &js::string(&to))?;
        h.set("Cache-Control", "no-store")?;
        return Ok(Response::empty()?.with_status(302).with_headers(h));
    }
    if path == "/badge/downloads" {
        // the README's downloads badge
        return downloads_badge(&env, &ctx).await;
    }
    if path == "/online/ping" && post {
        // a Bloxkeep app, open now (online.rs)
        return ping(request, &env).await;
    }
    if path == "/online/community" {
        // what Bloxkeep's users play, for an app not in the count: sums only
        return cached_answer(&env, &ctx, "https://bloxkeep-bot.invalid/online/community", "communityShown", "community", "COMMUNITY_CACHE_S", 30.0).await;
    }
    if path == "/online" || path == "/online.json" {
        // the dashboard, with the key /online gives
        if !key_ok(&url, &env) {
            return json_with(&json!({ "error": "not found" }), 404, &[]);
        }
        let no_store = [("Cache-Control", "no-store"), ("X-Robots-Tag", "noindex")];
        if path == "/online" {
            let h = Headers::new();
            h.set("Content-Type", "text/html; charset=utf-8")?;
            for (k, v) in no_store {
                h.set(k, v)?;
            }
            return Ok(Response::ok(dashboard_page())?.with_headers(h));
        }
        // ?days=: further back than the days shown, a year at most (every day is kept)
        let back = url.query_pairs().find(|(k, _)| k == "days").and_then(|(_, v)| v.parse::<usize>().ok()).unwrap_or(DAYS_SHOWN).clamp(1, 366);
        let now = ask(&env, "onlineNow", json!([back])).await.map_err(thrown)?;
        return json_with(&now, 200, &no_store);
    }
    if path == "/feeds/raw.json" {
        // what a feed channel kept, as it came (/feed raw gives the link)
        if !key_ok(&url, &env) {
            return json_with(&json!({ "error": "not found" }), 404, &[]);
        }
        let channel = url.query_pairs().find(|(k, _)| k == "channel").map(|(_, v)| v.to_string()).unwrap_or_default();
        let kept = ask(&env, "feedRaw", json!([channel])).await.map_err(thrown)?;
        return json_with(&kept, 200, &[("Cache-Control", "no-store"), ("X-Robots-Tag", "noindex")]);
    }
    if path == "/latest" {
        // which Bloxkeep is out: an open app checks for it at once (rather than within the hour)
        return cached_answer(&env, &ctx, "https://bloxkeep-bot.invalid/latest", "latest", "version", "LATEST_CACHE_S", 60.0).await;
    }
    if path == "/weao" {
        // which executors are updated for Roblox's live build, as WEAO says (gateway/weao.rs): the apps' Roblox version
        return cached_answer(&env, &ctx, "https://bloxkeep-bot.invalid/weao", "weao", "weao", "WEAO_CACHE_S", 60.0).await;
    }
    if path == "/wiki" || path.starts_with("/wiki/") {
        // the apps' Wiki tab (wiki.rs, prices.rs)
        return wiki(&path, &env, &ctx).await;
    }
    if path == "/prices/img" {
        // an item's picture in a price list (prices.rs)
        let u = url.query_pairs().find(|(k, _)| k == "u").map(|(_, v)| v.to_string()).unwrap_or_default();
        return price_image(&u, &env, &ctx).await;
    }
    if path == "/feeds/connect" || path == "/remote/connect" {
        // a Bloxkeep app listening for game feeds (feeds.rs), or one that can be controlled from Discord (remote.rs)
        if limited(&request, &env).await? {
            return text_with("rate", 429, &[]);
        }
        return bot(&env)?.fetch_with_request(request).await;
    }
    if path == "/interactions" && post {
        let body = request.text().await?;
        let header = |n: &str| request.headers().get(n).ok().flatten();
        if !verify(js::var(&env, "DISCORD_PUBLIC_KEY").as_deref(), header("X-Signature-Ed25519").as_deref(), header("X-Signature-Timestamp").as_deref(), &body).await {
            return text_with("bad signature", 401, &[]);
        }
        let i = js::parse(&body).ok_or_else(|| js::err("Unexpected token in JSON"))?;
        let kind = js::get(&i, "type").as_f64();
        let data = js::get(&i, "data");
        if kind == Some(1.0) {
            // Discord checking the address
            return json_with(&json!({ "type": 1 }), 200, &[]);
        }
        if kind == Some(2.0) && js::get(data, "name").as_str() == Some("setup") {
            // Many calls to Discord: "thinking…" now (seen only by them), the result when it's done.
            let (env2, i2) = (env.clone(), i.clone());
            ctx.wait_until(async move {
                let _ = call(&env2, "startSetup", json!([i2])).await;
            });
            return json_with(&json!({ "type": 5, "data": { "flags": 64 } }), 200, &[]);
        }
        let note = |name: Value, started: f64| {
            let (env2, colo) = (env.clone(), colo_of(&request));
            ctx.wait_until(async move {
                let _ = call(&env2, "noteInteraction", json!([colo, name, js::now() - started])).await;
            });
        };
        if kind == Some(2.0) {
            let started = js::now();
            let reply = ask(&env, "interaction", json!([i])).await.map_err(thrown)?;
            let name = js::get(data, "name");
            note(if name.is_null() { "".into() } else { name.clone() }, started);
            return json_with(&reply, 200, &[]);
        }
        if kind == Some(4.0) {
            // what to suggest while someone types (/error's codes here; /pc's from its PCs)
            if js::get(data, "name").as_str() == Some("error") {
                let locale = crate::gateway::commands::locale_of(&i);
                let focused = js::get(data, "options").as_array().and_then(|o| o.iter().find(|o| js::truthy(js::get(o, "focused")))).map(|o| js::get(o, "value").clone()).unwrap_or(Value::Null);
                return json_with(&error_choices(lang(locale.as_deref()), &focused), 200, &[]);
            }
            let choices = ask(&env, "pcChoices", json!([i])).await.map_err(thrown)?;
            return json_with(&choices, 200, &[]);
        }
        if kind == Some(3.0) || kind == Some(5.0) {
            // a button pressed, a form sent (/verify)
            let started = js::now();
            let got = ask(&env, "component", json!([i])).await.map_err(thrown)?;
            let name = js::get(data, "custom_id");
            note(if name.is_null() { "".into() } else { name.clone() }, started);
            let reply = js::get(&got, "reply").clone();
            let png = js::get(&got, "png");
            let png = if js::truthy(png) {
                use base64::Engine;
                base64::engine::general_purpose::STANDARD.decode(js::string(png)).map_err(|e| js::err(e.to_string()))?
            } else {
                Vec::new()
            };
            if png.is_empty() {
                return json_with(&reply, 200, &[]);
            }
            return with_picture(&reply, &png);
        }
        return json_with(&json!({ "error": "unsupported" }), 400, &[]);
    }
    json_with(&json!({ "error": "not found" }), 404, &[])
}

#[event(scheduled)]
async fn scheduled(_event: ScheduledEvent, env: Env, ctx: ScheduleContext) {
    let version = js_sys::Reflect::get(&js::binding(&env, "CF_VERSION"), &"id".into()).ok().map(|v| js::from_js(&v)).unwrap_or(Value::Null);
    let env2 = env.clone();
    // an object starting over rejects this call
    ctx.wait_until(async move {
        let _ = call(&env2, "ensure", json!([version])).await;
    });
    // inventory pictures: one web look-up a minute at most (itempics.rs)
    ctx.wait_until(async move {
        let _ = work_pictures(&env).await;
    });
}
