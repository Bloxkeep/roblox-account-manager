// What the JavaScript bot got from the platform and the language itself, the same here: Date.now(), crypto's random
// numbers, String() and JSON.stringify() of a value, a string's length and slices counted in UTF-16 units, trim(),
// Number() of a setting, fetch().
use serde_json::{Map, Value};
use wasm_bindgen::{JsCast, JsValue};
use worker::{Env, Error, Fetch, Headers, Method, Request, RequestInit, Response};

pub type R<T> = std::result::Result<T, Error>;

/** Date.now() */
#[cfg(target_arch = "wasm32")]
pub fn now() -> f64 {
    js_sys::Date::now()
}
/** The same on the PC, for tests. */
#[cfg(not(target_arch = "wasm32"))]
pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as f64
}

fn crypto() -> web_sys::Crypto {
    js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("crypto")).unwrap().unchecked_into()
}

/** crypto.getRandomValues(new Uint32Array(1))[0] / 2 ** 32 */
pub fn random() -> f64 {
    let mut b = [0u8; 4];
    crypto().get_random_values_with_u8_array(&mut b).unwrap();
    u32::from_ne_bytes(b) as f64 / 4294967296.0
}

/** crypto.getRandomValues(new Uint8Array(n)) */
pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    crypto().get_random_values_with_u8_array(&mut b).unwrap();
    b
}

/** crypto.randomUUID() */
pub fn uuid() -> String {
    crypto().random_uuid()
}

/** new Error(message) */
pub fn err(message: impl Into<String>) -> Error {
    Error::RustError(message.into())
}

/** e.message */
pub fn message(e: &Error) -> String {
    match e {
        Error::RustError(m) => m.clone(),
        Error::JsError(m) => m.clone(),
        other => other.to_string(),
    }
}

// ── numbers ──

/** A number as JSON holds it: a whole one without ".0" (JSON.stringify(3) is "3"). */
pub fn n(x: f64) -> Value {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 9007199254740992.0 {
        Value::from(x as i64)
    } else if x.is_finite() {
        serde_json::Number::from_f64(x).map(Value::Number).unwrap_or(Value::Null)
    } else {
        Value::Null // JSON.stringify(NaN) is "null"
    }
}

/** String(number) */
pub fn num_str(x: f64) -> String {
    if x.is_nan() {
        "NaN".into()
    } else if x.is_infinite() {
        if x > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else if x.fract() == 0.0 && x.abs() < 1e21 {
        format!("{}", x as i128)
    } else {
        format!("{}", x)
    }
}

/** Number(string): "" is 0, anything else not a number NaN. */
pub fn number_of(s: &str) -> f64 {
    let t = trim(s);
    if t.is_empty() {
        return 0.0;
    }
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return i64::from_str_radix(h, 16).map(|v| v as f64).unwrap_or(f64::NAN);
    }
    match t {
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        _ if t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-')) => t.parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/** Number(value) */
pub fn number(v: &Value) -> f64 {
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => *b as i32 as f64,
        Value::Number(x) => x.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => number_of(s),
        Value::Array(a) if a.is_empty() => 0.0,
        Value::Array(a) if a.len() == 1 => number(&a[0]),
        _ => f64::NAN,
    }
}

// ── values ──

/** A value's truth as an if () sees it. */
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(x) => x.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/** String(value) */
pub fn string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(x) => num_str(x.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { string(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/** JSON.stringify(value) */
pub fn stringify(v: &Value) -> String {
    serde_json::to_string(&js_order(v)).unwrap_or_default()
}

/** JSON.parse(text), None where it throws. */
pub fn parse(text: &str) -> Option<Value> {
    serde_json::from_str::<Value>(text).ok().map(|v| js_order(&v))
}

pub static NULL: Value = Value::Null;

/** value?.[key] (null when it isn't there). */
pub fn get<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&NULL)
}

/** typeof value === 'string' */
pub fn as_str(v: &Value) -> Option<&str> {
    v.as_str()
}

/** A plain object from pairs (insertion order kept, as JavaScript's). */
pub fn obj(pairs: Vec<(&str, Value)>) -> Value {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    Value::Object(m)
}

// ── strings, as JavaScript counts them (UTF-16 units) ──

/** string.length */
pub fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}

/** string.slice(start, end), negative counted from the end. */
pub fn slice(s: &str, start: isize, end: Option<isize>) -> String {
    let u: Vec<u16> = s.encode_utf16().collect();
    let len = u.len() as isize;
    let at = |i: isize| -> usize { (if i < 0 { (len + i).max(0) } else { i.min(len) }) as usize };
    let (a, b) = (at(start), at(end.unwrap_or(len)));
    if a >= b {
        return String::new();
    }
    String::from_utf16_lossy(&u[a..b])
}

/** string.slice(0, n) */
pub fn cut(s: &str, n: usize) -> String {
    slice(s, 0, Some(n as isize))
}

/** What JavaScript counts as space (WhiteSpace and LineTerminator): trim() and a regex's \\s. */
pub fn js_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}')
}
/** JavaScript's \\s inside a Rust regex character class (Rust's own \\s also takes U+0085 and leaves out U+FEFF). */
pub const S: &str = r"\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

/** string.trim() */
pub fn trim(s: &str) -> &str {
    s.trim_matches(js_space)
}

/** string.trimEnd() */
pub fn trim_end(s: &str) -> &str {
    s.trim_end_matches(js_space)
}

/** string.trimStart() */
pub fn trim_start(s: &str) -> &str {
    s.trim_start_matches(js_space)
}

/** s.normalize(form): the platform's own on the worker; the same Unicode tables on the PC, for tests. */
#[cfg(target_arch = "wasm32")]
pub fn normalize(s: &str, form: &str) -> String {
    js_sys::JsString::from(s).normalize(form).into()
}
#[cfg(not(target_arch = "wasm32"))]
pub fn normalize(s: &str, form: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    match form {
        "NFC" => s.nfc().collect(),
        "NFD" => s.nfd().collect(),
        "NFKC" => s.nfkc().collect(),
        _ => s.nfkd().collect(),
    }
}

/** encodeURIComponent(s) */
#[cfg(target_arch = "wasm32")]
pub fn encode_uri_component(s: &str) -> String {
    String::from(js_sys::encode_uri_component(s))
}
/** The same on the PC, for tests: every byte but A-Z a-z 0-9 - _ . ! ~ * ' ( ) as %XX. */
#[cfg(not(target_arch = "wasm32"))]
pub fn encode_uri_component(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/** decodeURIComponent(s), None where it throws. */
#[cfg(target_arch = "wasm32")]
pub fn decode_uri_component(s: &str) -> Option<String> {
    js_sys::decode_uri_component(s).ok().map(String::from)
}
/** The same on the PC, for tests: every %XX back to its byte, None for a broken one or bytes that are not UTF-8. */
#[cfg(not(target_arch = "wasm32"))]
pub fn decode_uri_component(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

// ── settings ──

/** env.NAME (a setting or a secret), None when not set. */
pub fn var(env: &Env, name: &str) -> Option<String> {
    if let Ok(v) = env.var(name) {
        return Some(v.to_string());
    }
    if let Ok(v) = env.secret(name) {
        return Some(v.to_string());
    }
    None
}

/** env.NAME || fallback */
pub fn var_or(env: &Env, name: &str, fallback: &str) -> String {
    var(env, name).filter(|v| !v.is_empty()).unwrap_or_else(|| fallback.to_string())
}

/** Number(env.NAME) || fallback */
pub fn num_or(env: &Env, name: &str, fallback: f64) -> f64 {
    let v = var(env, name).map(|v| number_of(&v)).unwrap_or(f64::NAN);
    if v == 0.0 || v.is_nan() {
        fallback
    } else {
        v
    }
}

/** Number(env.NAME ?? fallback) */
pub fn var_num(env: &Env, name: &str, fallback: f64) -> f64 {
    match var(env, name) {
        Some(v) => number_of(&v),
        None => fallback,
    }
}

// ── fetch ──

/** fetch(url, { method, headers, body }) */
pub async fn fetch(url: &str, method: &str, headers: &[(&str, &str)], body: Option<String>) -> R<Response> {
    fetch_signal(url, method, headers, body, None).await
}

/** fetch(url, { method, headers, body, signal }) */
pub async fn fetch_signal(url: &str, method: &str, headers: &[(&str, &str)], body: Option<String>, signal: Option<&worker::AbortSignal>) -> R<Response> {
    let h = Headers::new();
    for (k, v) in headers {
        h.set(k, v)?;
    }
    let mut init = RequestInit::new();
    init.with_method(Method::from(method.to_string())).with_headers(h);
    if let Some(b) = body {
        init.with_body(Some(JsValue::from_str(&b)));
    }
    let req = Request::new_with_init(url, &init)?;
    match signal {
        Some(signal) => Fetch::Request(req).send_with_signal(signal).await,
        None => Fetch::Request(req).send().await,
    }
}

/**
 * What `f` gives within `ms` (AbortSignal.timeout(ms) on the work: None when the time ran out first; `controller`, when
 * given, is aborted then, as the timeout's signal would be).
 */
pub async fn within<T>(ms: f64, controller: Option<worker::AbortController>, f: impl std::future::Future<Output = T>) -> Option<T> {
    use futures::future::{select, Either};
    let f = std::pin::pin!(f);
    let d = std::pin::pin!(worker::Delay::from(std::time::Duration::from_millis(ms.max(0.0) as u64)));
    match select(f, d).await {
        Either::Left((v, _)) => Some(v),
        Either::Right(_) => {
            if let Some(c) = controller {
                c.abort();
            }
            None
        }
    }
}

// ── JavaScript objects the platform gives (bindings with no wrapper of their own) ──

/** env.NAME as it is (undefined when there is none). */
pub fn binding(env: &Env, name: &str) -> JsValue {
    let env: &JsValue = env.as_ref();
    js_sys::Reflect::get(env, &JsValue::from_str(name)).unwrap_or(JsValue::UNDEFINED)
}

/** A thrown JavaScript value as an Error with its message (e.message, else String(e)). */
pub fn js_error(v: JsValue) -> Error {
    let m = js_sys::Reflect::get(&v, &JsValue::from_str("message")).ok().and_then(|m| m.as_string());
    Error::JsError(m.unwrap_or_else(|| v.as_string().unwrap_or_else(|| String::from(js_sys::Object::from(v).to_string()))))
}

/** await target[method](...args), its throw an Error (reading a method of undefined throws as JavaScript says). */
pub async fn call(target: &JsValue, method: &str, args: &[JsValue]) -> R<JsValue> {
    if target.is_undefined() || target.is_null() {
        let what = if target.is_null() { "null" } else { "undefined" };
        return Err(Error::JsError(format!("Cannot read properties of {what} (reading '{method}')")));
    }
    let f = js_sys::Reflect::get(target, &JsValue::from_str(method)).map_err(js_error)?;
    let f: js_sys::Function = f.dyn_into().map_err(|_| Error::JsError(format!("{method} is not a function")))?;
    let list = js_sys::Array::new();
    for a in args {
        list.push(a);
    }
    let out = f.apply(target, &list).map_err(js_error)?;
    wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&out)).await.map_err(js_error)
}

/** A JSON value as a plain JavaScript one (objects as objects, not Maps): JSON.parse(JSON.stringify(v)). */
pub fn to_js(v: &Value) -> JsValue {
    js_sys::JSON::parse(&stringify(v)).unwrap_or(JsValue::UNDEFINED)
}

/** A JavaScript value as JSON holds it (JSON.parse(JSON.stringify(v)); undefined is null). */
pub fn from_js(v: &JsValue) -> Value {
    js_sys::JSON::stringify(v).ok().and_then(|s| s.as_string()).and_then(|s| parse(&s)).unwrap_or(Value::Null)
}

/** fetch(url) */
pub async fn get_url(url: &str, headers: &[(&str, &str)]) -> R<Response> {
    fetch(url, "GET", headers, None).await
}

/** await res.json(), None where it throws. */
pub async fn json_of(res: &mut Response) -> Option<Value> {
    let text = res.text().await.ok()?;
    parse(&text)
}

/** await res.json(): its error when the words aren't JSON. */
pub async fn json(res: &mut Response) -> R<Value> {
    let text = res.text().await?;
    serde_json::from_str::<Value>(&text).map(|v| js_order(&v)).map_err(|e| err(format!("{e}")))
}

/** new Promise(r => setTimeout(r, ms)) */
pub async fn sleep(ms: f64) {
    worker::Delay::from(std::time::Duration::from_millis(ms.max(0.0) as u64)).await;
}

/** A value one event gives and others wait for, as a JavaScript promise: a request waiting on it is woken in its own
 * context (the platform hands a promise's reaction back to the request that awaits it). A Rust channel or shared future
 * would run the waiter inside the giver's event, whose I/O isn't the waiter's: the platform then stops the module. */
pub struct Signal<T> {
    promise: js_sys::Promise,
    resolve: js_sys::Function,
    value: std::rc::Rc<std::cell::RefCell<Option<T>>>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Signal { promise: self.promise.clone(), resolve: self.resolve.clone(), value: self.value.clone() }
    }
}

impl<T: Clone + 'static> Signal<T> {
    pub fn new() -> Self {
        let mut resolve = None;
        let promise = js_sys::Promise::new(&mut |res, _| resolve = Some(res));
        Signal { promise, resolve: resolve.expect("Promise runs its executor at once"), value: Default::default() }
    }

    /** The first value given is the one every waiter gets (a promise settles once). */
    pub fn give(&self, v: T) {
        if self.value.borrow().is_some() {
            return;
        }
        *self.value.borrow_mut() = Some(v);
        let _ = self.resolve.call0(&JsValue::NULL);
    }

    pub async fn wait(&self) -> T {
        let _ = wasm_bindgen_futures::JsFuture::from(self.promise.clone()).await;
        self.value.borrow().clone().expect("resolved only once given")
    }
}

/** SHA-256 of a string, as hex. */
pub fn sha256_hex(s: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(s.as_bytes()).iter().map(|b| format!("{:02x}", b)).collect()
}

/** btoa(binary string of bytes) */
pub fn base64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/** parseInt(s, 10): the leading digits after any space and a sign, NaN when there are none. */
pub fn parse_int(s: &str) -> f64 {
    let t = trim_start(s);
    let (sign, rest) = match t.chars().next() {
        Some('-') => (-1.0, &t[1..]),
        Some('+') => (1.0, &t[1..]),
        _ => (1.0, t),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    sign * digits.parse::<f64>().unwrap_or(f64::NAN)
}

/** Whether a key is an array index, which JavaScript puts first in an object, in number order. */
fn index_key(k: &str) -> Option<u32> {
    if k == "0" {
        return Some(0);
    }
    if k.is_empty() || k.starts_with('0') || !k.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    k.parse::<u32>().ok().filter(|v| *v != u32::MAX)
}

/** Object.keys(object): index keys first in number order, then the rest as they were made. */
pub fn keys(m: &Map<String, Value>) -> Vec<&String> {
    let mut idx: Vec<(&String, u32)> = m.keys().filter_map(|k| index_key(k).map(|i| (k, i))).collect();
    idx.sort_by_key(|(_, i)| *i);
    let mut out: Vec<&String> = idx.into_iter().map(|(k, _)| k).collect();
    out.extend(m.keys().filter(|k| index_key(k).is_none()));
    out
}

/** An object's keys in JavaScript's order, all the way down (what JSON.parse then JSON.stringify gives). */
pub fn js_order(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut out = Map::new();
            for k in keys(m) {
                out.insert(k.clone(), js_order(&m[k]));
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(js_order).collect()),
        other => other.clone(),
    }
}

// ── a Durable Object's SQLite and replies ──

/** ctx.storage.sql: exec(query, ...bindings) with each row as JSON holds it. */
pub struct Sql(JsValue);

impl Sql {
    pub fn of(state: &worker::State) -> Sql {
        Sql(state.storage().sql().as_ref().clone())
    }

    /** this.sql.exec(query, ...binds).toArray() */
    pub fn exec(&self, query: &str, binds: &[Value]) -> R<Vec<Value>> {
        let exec: js_sys::Function = js_sys::Reflect::get(&self.0, &JsValue::from_str("exec")).map_err(js_error)?.unchecked_into();
        let args = js_sys::Array::new();
        args.push(&JsValue::from_str(query));
        for b in binds {
            args.push(&to_js(b));
        }
        let cursor = exec.apply(&self.0, &args).map_err(js_error)?;
        let to_array: js_sys::Function = js_sys::Reflect::get(&cursor, &JsValue::from_str("toArray")).map_err(js_error)?.unchecked_into();
        let rows = to_array.call0(&cursor).map_err(js_error)?;
        Ok(match from_js(&rows) {
            Value::Array(a) => a,
            _ => Vec::new(),
        })
    }

    /** this.sql.exec(query, ...binds).rowsWritten */
    pub fn written(&self, query: &str, binds: &[Value]) -> R<f64> {
        let exec: js_sys::Function = js_sys::Reflect::get(&self.0, &JsValue::from_str("exec")).map_err(js_error)?.unchecked_into();
        let args = js_sys::Array::new();
        args.push(&JsValue::from_str(query));
        for b in binds {
            args.push(&to_js(b));
        }
        let cursor = exec.apply(&self.0, &args).map_err(js_error)?;
        Ok(js_sys::Reflect::get(&cursor, &JsValue::from_str("rowsWritten")).map_err(js_error)?.as_f64().unwrap_or(0.0))
    }

    /** this.sql.exec(query, ...binds).one() */
    pub fn one(&self, query: &str, binds: &[Value]) -> R<Value> {
        let mut rows = self.exec(query, binds)?;
        if rows.len() != 1 {
            return Err(err(if rows.is_empty() { "Expected exactly one result from SQL query, but got no results." } else { "Expected exactly one result from SQL query, but got multiple results." }));
        }
        Ok(rows.remove(0))
    }
}

/** Response.json(value, { status }) */
pub fn json_response(v: &Value, status: u16) -> R<Response> {
    let headers = Headers::new();
    headers.set("content-type", "application/json")?;
    Ok(Response::ok(stringify(v))?.with_status(status).with_headers(headers))
}

/** new Date(ms).toISOString() */
#[cfg(target_arch = "wasm32")]
pub fn iso(ms: f64) -> String {
    js_sys::Date::new(&JsValue::from_f64(ms)).to_iso_string().into()
}
/** The same on the PC, for tests (years 0 to 9999). */
#[cfg(not(target_arch = "wasm32"))]
pub fn iso(ms: f64) -> String {
    let ms = ms as i64;
    let (days, rest) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60, rest % 1000)
}

/** Math.min(a, b): NaN when either is. */
pub fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/** Math.max(a, b): NaN when either is. */
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b || (a == b && a.is_sign_positive()) {
        a
    } else {
        b
    }
}

/** A sort's comparer result as Array.prototype.sort reads it: below 0 first, above 0 after, 0 or NaN the same. */
pub fn order(x: f64) -> std::cmp::Ordering {
    if x < 0.0 {
        std::cmp::Ordering::Less
    } else if x > 0.0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/** HMAC-SHA-256 (crypto.subtle's sign with an HMAC key). */
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let pad = |x: u8| block.iter().map(|b| b ^ x).collect::<Vec<u8>>();
    let inner = Sha256::new().chain_update(pad(0x36)).chain_update(message).finalize();
    Sha256::new().chain_update(pad(0x5c)).chain_update(inner).finalize().into()
}

/**
 * A call on a Durable Object (what the JavaScript bot did over RPC, stub.method(args)): `path` names the method, `args`
 * its arguments as JSON; the answer is what the method returned, its throw an Error with the same message.
 */
pub async fn call_object(env: &Env, binding: &str, name: &str, path: &str, args: &Value) -> R<Value> {
    let ns = env.durable_object(binding)?;
    let stub = ns.id_from_name(name)?.get_stub()?;
    let mut init = RequestInit::new();
    init.with_method(Method::Post).with_body(Some(JsValue::from_str(&stringify(args))));
    let req = Request::new_with_init(&format!("https://object/{path}"), &init)?;
    let mut res = stub.fetch_with_request(req).await?;
    let text = res.text().await?;
    if res.status_code() == 500 && res.headers().get("x-thrown")?.is_some() {
        return Err(Error::JsError(text));
    }
    parse(&text).ok_or_else(|| err(format!("object answered {}: {text}", res.status_code())))
}

/** What a Durable Object's method gives back to call_object: its value, or its throw (500, marked, the message). */
pub fn object_reply(out: R<Value>) -> R<Response> {
    match out {
        Ok(v) => json_response(&v, 200),
        Err(e) => {
            let headers = Headers::new();
            headers.set("x-thrown", "1")?;
            Ok(Response::ok(message(&e))?.with_status(500).with_headers(headers))
        }
    }
}

/** The arguments a Durable Object's method was called with (call_object). */
pub async fn object_args(req: &mut Request) -> R<Value> {
    Ok(parse(&req.text().await?).unwrap_or(Value::Null))
}

// ── JavaScript's regex pieces Rust's regex has no exact twin for ──

/** /^/m: the start, or just after a line end as JavaScript sees one (\n, \r, U+2028, U+2029). For re_m. */
pub const BOL: &str = "(?:^|(?<=[\n\r\u{2028}\u{2029}]))";
/** /$/m: the end, or just before a line end. For re_m. */
pub const EOL: &str = "(?=[\n\r\u{2028}\u{2029}]|$)";
/** /./ without the s flag: anything but a line end. */
pub const DOT: &str = "[^\n\r\u{2028}\u{2029}]";

/** A pattern with BOL/EOL in it (fancy-regex: lookaround), searched as JavaScript does, with no step limit. */
pub fn re_m(pattern: &str) -> fancy_regex::Regex {
    fancy_regex::RegexBuilder::new(pattern).backtrack_limit(usize::MAX).build().unwrap()
}

/** `word` in any case of its ASCII letters only: what /i does without /u (no ſ for s, no Kelvin sign for k). */
pub fn ci(word: &str) -> String {
    word.chars()
        .map(|c| if c.is_ascii_alphabetic() { format!("[{}{}]", c.to_ascii_lowercase(), c.to_ascii_uppercase()) } else { regex::escape(&c.to_string()) })
        .collect()
}

/** A string as a regex without the u flag reads it: one char per UTF-16 unit, a surrogate as U+100000 plus its offset
 * (a real character up there is itself two surrogates first, so nothing is mistaken). from_units puts it back. */
pub fn units(s: &str) -> String {
    s.encode_utf16().map(|u| if (0xD800..0xE000).contains(&u) { char::from_u32(0x10_0000 + (u as u32 - 0xD800)).unwrap() } else { char::from_u32(u as u32).unwrap() }).collect()
}

pub fn from_units(s: &str) -> String {
    let u: Vec<u16> = s.chars().map(|c| if ('\u{10_0000}'..'\u{10_0800}').contains(&c) { (c as u32 - 0x10_0000 + 0xD800) as u16 } else { c as u16 }).collect();
    String::from_utf16_lossy(&u)
}

/** x | 0: a number as a 32-bit integer (NaN and Infinity are 0). */
pub fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4_294_967_296.0) as u32) as i32
}

/** Date.parse(text): ms, NaN when it isn't a date. */
#[cfg(target_arch = "wasm32")]
pub fn date_parse(text: &str) -> f64 {
    js_sys::Date::parse(text)
}
/** The same on the PC, for tests: ISO dates as Discord writes them (YYYY-MM-DD, then THH:MM[:SS[.fff…]] and Z or ±HH:MM). */
#[cfg(not(target_arch = "wasm32"))]
pub fn date_parse(text: &str) -> f64 {
    let re = regex::Regex::new(r"^([0-9]{4})-([0-9]{2})-([0-9]{2})(?:T([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.([0-9]+))?)?(Z|[+-][0-9]{2}:[0-9]{2})?)?$").unwrap();
    let Some(c) = re.captures(text) else { return f64::NAN };
    let n = |i: usize| c.get(i).map(|m| m.as_str().parse::<i64>().unwrap()).unwrap_or(0);
    let (y, m, d) = (n(1), n(2), n(3));
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || n(4) > 24 || n(5) > 59 || n(6) > 59 {
        return f64::NAN;
    }
    let (yy, mm) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + (153 * mm + 2) / 5 + d - 1;
    let days = era * 146_097 + doe - 719_468;
    let ms = c.get(7).map(|f| format!("{:0<3}", &f.as_str()[..f.as_str().len().min(3)]).parse::<i64>().unwrap()).unwrap_or(0);
    let mut t = days * 86_400_000 + n(4) * 3_600_000 + n(5) * 60_000 + n(6) * 1000 + ms;
    match c.get(8).map(|z| z.as_str()) {
        Some("Z") => {}
        Some(z) => {
            let off = z[1..3].parse::<i64>().unwrap() * 60 + z[4..6].parse::<i64>().unwrap();
            t -= if z.starts_with('-') { -off } else { off } * 60_000;
        }
        // A date and time with no zone is local time; tests run with the PC on UTC rules for this.
        None => {}
    }
    t as f64
}

/** ctx.storage's own calls (get, put, delete, the alarm), made on the JavaScript object as the bot made them. */
pub struct Kv(pub JsValue);

impl Kv {
    pub fn of(state: &worker::State) -> Kv {
        Kv(JsValue::from(state.storage().as_raw()))
    }

    /** await storage.get(key), null when there is none. */
    pub async fn get(&self, key: &str) -> R<Value> {
        Ok(from_js(&call(&self.0, "get", &[JsValue::from_str(key)]).await?))
    }

    /** await storage.put(key, value) */
    pub async fn put(&self, key: &str, v: &Value) -> R<()> {
        call(&self.0, "put", &[JsValue::from_str(key), to_js(v)]).await.map(|_| ())
    }

    /** storage.put(key, value), not waited for (its write still lands before the object's next output). */
    pub fn put_now(&self, key: &str, v: &Value) {
        if let Ok(f) = js_sys::Reflect::get(&self.0, &JsValue::from_str("put")) {
            let f: js_sys::Function = f.unchecked_into();
            let _ = f.call2(&self.0, &JsValue::from_str(key), &to_js(v));
        }
    }

    /** await storage.put({ key: value, … }) */
    pub async fn put_all(&self, entries: &Value) -> R<()> {
        call(&self.0, "put", &[to_js(entries)]).await.map(|_| ())
    }

    /** await storage.delete(key) */
    pub async fn delete(&self, key: &str) -> R<()> {
        call(&self.0, "delete", &[JsValue::from_str(key)]).await.map(|_| ())
    }

    /** [...await storage.list({ prefix })]: its keys and values, in key order. */
    pub async fn list(&self, prefix: &str) -> R<Vec<(String, Value)>> {
        let opts = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&opts, &JsValue::from_str("prefix"), &JsValue::from_str(prefix));
        let map: js_sys::Map = call(&self.0, "list", &[opts.into()]).await?.unchecked_into();
        let mut out = Vec::new();
        map.for_each(&mut |v, k| out.push((k.as_string().unwrap_or_default(), from_js(&v))));
        Ok(out)
    }

    /** await storage.delete([keys]) */
    pub async fn delete_many(&self, keys: &[String]) -> R<()> {
        let list = js_sys::Array::new();
        for k in keys {
            list.push(&JsValue::from_str(k));
        }
        call(&self.0, "delete", &[list.into()]).await.map(|_| ())
    }

    /** await storage.getAlarm(): ms, or None. */
    pub async fn get_alarm(&self) -> R<Option<f64>> {
        Ok(call(&self.0, "getAlarm", &[]).await?.as_f64())
    }

    /** await storage.setAlarm(ms) */
    pub async fn set_alarm(&self, at: f64) -> R<()> {
        call(&self.0, "setAlarm", &[JsValue::from_f64(at)]).await.map(|_| ())
    }

    /** await storage.deleteAlarm() */
    pub async fn delete_alarm(&self) -> R<()> {
        call(&self.0, "deleteAlarm", &[]).await.map(|_| ())
    }
}

/** ws.serializeAttachment(value), the value as a plain object. */
pub fn attach(ws: &worker::WebSocket, v: &Value) {
    let raw: &web_sys::WebSocket = ws.as_ref();
    let raw: &JsValue = raw.as_ref();
    if let Ok(f) = js_sys::Reflect::get(raw, &JsValue::from_str("serializeAttachment")) {
        let f: js_sys::Function = f.unchecked_into();
        let _ = f.call1(raw, &to_js(v));
    }
}

/** ws.deserializeAttachment(), null when there is none. */
pub fn attachment(ws: &worker::WebSocket) -> Value {
    let raw: &web_sys::WebSocket = ws.as_ref();
    let raw: &JsValue = raw.as_ref();
    js_sys::Reflect::get(raw, &JsValue::from_str("deserializeAttachment"))
        .ok()
        .and_then(|f| f.unchecked_into::<js_sys::Function>().call0(raw).ok())
        .map(|v| from_js(&v))
        .unwrap_or(Value::Null)
}

/** Whether two sockets are the same one (===). */
pub fn same_socket(a: &worker::WebSocket, b: &worker::WebSocket) -> bool {
    let (a, b): (&web_sys::WebSocket, &web_sys::WebSocket) = (a.as_ref(), b.as_ref());
    js_sys::Object::is(a.as_ref(), b.as_ref())
}

/**
 * String(a).localeCompare(String(b), 'en', { numeric: true }) for the texts it meets here (versions, language codes):
 * CLDR's root order, digits read as numbers, case only breaking ties (lower first), punctuation before digits before
 * letters.
 */
pub fn locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    #[derive(PartialEq, Eq, PartialOrd, Ord, Clone)]
    enum El {
        Punct(u32),
        Num(usize, String),
        Letter(String),
    }
    const PUNCT: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    fn els(s: &str) -> (Vec<El>, Vec<bool>) {
        let mut out = Vec::new();
        let mut case = Vec::new();
        let cs: Vec<char> = s.chars().collect();
        let mut i = 0;
        while i < cs.len() {
            let c = cs[i];
            if c.is_ascii_digit() {
                let start = i;
                while i < cs.len() && cs[i].is_ascii_digit() {
                    i += 1;
                }
                let digits: String = cs[start..i].iter().collect();
                let t = digits.trim_start_matches('0');
                let t = if t.is_empty() { "0" } else { t };
                out.push(El::Num(t.len(), t.to_string()));
                continue;
            }
            match PUNCT.find(c) {
                Some(p) => out.push(El::Punct(p as u32)),
                None => {
                    out.push(El::Letter(c.to_lowercase().collect()));
                    case.push(c.is_uppercase());
                }
            }
            i += 1;
        }
        (out, case)
    }
    let (ea, ca) = els(a);
    let (eb, cb) = els(b);
    match ea.cmp(&eb) {
        Ordering::Equal => ca.cmp(&cb),
        o => o,
    }
}
