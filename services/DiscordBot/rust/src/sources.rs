// Where the bot's news comes from, read every minute (worker.rs): Bloxkeep's Roblox watch (the live and test-channel builds
// and what each means for Multi-Roblox), Roblox's status page, Bloxkeep's newest release, and Roblox's release notes until
// they're out. A source that can't be read is left as it was; nothing is announced from it.
use crate::js::{self, err, obj, R};
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;
use worker::{Env, Fetch, Headers, Request, RequestInit, RequestRedirect};

pub const REPO: &str = "https://github.com/Bloxkeep/roblox-account-manager";
const UA: &str = "BloxkeepBot (https://github.com/Bloxkeep/roblox-account-manager)";

// Each one's address can be pointed elsewhere (services/DiscordBot/test runs them against its own fakes).
fn default_url(key: &str) -> String {
    match key {
        "WATCH_URL" => "https://raw.githubusercontent.com/Bloxkeep/roblox-account-manager/roblox-status/multi-status.json".into(),
        "STATUS_URL" => "https://api.status.io/1.0/status/59db90dbcdeb2f04dadcf16d".into(), // status.roblox.com is a status.io page
        "LATEST_URL" => format!("{REPO}/releases/latest"),
        "RELEASE_API_URL" => "https://api.github.com/repos/Bloxkeep/roblox-account-manager/releases/tags/".into(),
        // The install files' downloads, counted by the Roblox watch workflow next to its own file (see read_install_downloads).
        "DOWNLOADS_URL" => "https://raw.githubusercontent.com/Bloxkeep/roblox-account-manager/roblox-status/downloads.json".into(),
        // The repository's files at a tag (…/v1.0.9/RobloxManager/whatsnew.json), served without GitHub's API limit.
        "RELEASE_FILE_URL" => "https://raw.githubusercontent.com/Bloxkeep/roblox-account-manager/".into(),
        "NOTES_URL" => "https://create.roblox.com/docs/release-notes/release-notes-".into(),
        _ => String::new(),
    }
}

/** env[key] || URLS[key] */
fn url(env: Option<&Env>, key: &str) -> String {
    match env {
        Some(env) => js::var_or(env, key, &default_url(key)),
        None => default_url(key),
    }
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

/** "0.744.0.7441080" as numbers, to compare. */
pub fn version_key(v: &Value) -> Vec<f64> {
    let s = if v.is_null() { String::new() } else { js::string(v) };
    let s = s.strip_prefix('v').unwrap_or(&s).to_string();
    s.split(|c| c == '.' || c == '-').map(|n| { let x = js::parse_int(n); if x.is_nan() || x == 0.0 { 0.0 } else { x } }).collect()
}

pub fn newer(a: &Value, b: &Value) -> bool {
    let (x, y) = (version_key(a), version_key(b));
    for i in 0..x.len().max(y.len()) {
        let (p, q) = (x.get(i).copied().unwrap_or(0.0), y.get(i).copied().unwrap_or(0.0));
        if p != q {
            return p > q;
        }
    }
    false
}

/** Roblox's weekly release a build belongs to: "0.744.0.7441080" is 744. */
pub fn release(v: &Value) -> f64 {
    version_key(v).get(1).copied().unwrap_or(0.0)
}

async fn get_json(address: &str) -> R<Value> {
    let mut res = js::get_url(address, &[("User-Agent", UA), ("Accept", "application/json")]).await?;
    if !(200..300).contains(&res.status_code()) {
        return Err(err(format!("HTTP {}", res.status_code())));
    }
    js::json(&mut res).await
}

// Downloads of Bloxkeep's install files over every release (betas too), as the Roblox watch workflow last counted them
// (.github/workflows/roblox-watch.yml, every 10 minutes, its own token). Asked from here, it mostly failed: GitHub allows
// 60 unsigned calls an hour per address, and Cloudflare's addresses are shared with everyone's workers.
pub async fn read_install_downloads(env: &Env) -> R<f64> {
    let d = get_json(&url(Some(env), "DOWNLOADS_URL")).await?;
    match js::get(&d, "installs").as_f64() {
        Some(n) if n.fract() == 0.0 && n >= 0.0 && n.is_finite() => Ok(n),
        _ => Err(err("no count in downloads.json")),
    }
}

// The Roblox watch's file: the live build and a newer test-channel one, each with its Multi-Roblox verdict (same, changed,
// renamed, gone, first; null while the watch hasn't checked it).
pub async fn read_watch(env: &Env) -> R<Value> {
    let d = get_json(&url(Some(env), "WATCH_URL")).await?;
    let builds: Vec<Value> = match js::get(&d, "builds") {
        Value::Null => vec![],
        Value::Array(a) => a.clone(),
        _ => return Err(err("(d.builds ?? []).find is not a function")),
    };
    // (d.builds ?? []).find(b => b.hash === hash)
    let entry = |hash: Option<&Value>| builds.iter().find(|b| b.get("hash") == hash).cloned();
    let build = |b: Option<&Value>| -> Value {
        let Some(b) = b.filter(|b| js::truthy(js::get(b, "version"))) else { return Value::Null };
        let verdict = entry(b.get("hash")).map(|e| js::get(&e, "verdict").clone()).unwrap_or(Value::Null);
        obj(vec![
            ("version", b["version"].clone()),
            ("hash", match b.get("hash") { None | Some(Value::Null) => Value::String(String::new()), Some(h) => h.clone() }),
            ("verdict", verdict),
        ])
    };
    let live = build(d.get("live"));
    let beta = build(d.get("beta"));
    let next = if !beta.is_null() && (live.is_null() || newer(&beta["version"], &live["version"])) { beta } else { Value::Null };
    Ok(obj(vec![("live", live), ("next", next)]))
}

// Roblox's status page: the overall state and each part (User, Player, Creator) with status.io's code (100 working,
// 200 maintenance, 300 slow, 400 partly down, 500 down), and the incident's name when there is one.
pub async fn read_status(env: &Env) -> R<Value> {
    let all = get_json(&url(Some(env), "STATUS_URL")).await?;
    let d = match js::get(&all, "result") { Value::Null => Value::Object(Default::default()), v => v.clone() };
    let code = |v: &Value| { let x = if v.is_null() { f64::NAN } else { js::number(v) }; if x.is_nan() || x == 0.0 { 100.0 } else { x } };
    let parts: Vec<Value> = match js::get(&d, "status") {
        Value::Null => vec![],
        Value::Array(a) => a.iter().map(|s| obj(vec![
            ("name", Value::String(match js::get(s, "name") { Value::Null => String::new(), v => js::string(v) })),
            ("code", js::n(code(js::get(s, "status_code")))),
        ])).collect(),
        _ => return Err(err("(d.status ?? []).map is not a function")),
    };
    let incident = js::get(&d, "incidents").as_array()
        .and_then(|list| list.iter().find(|i| js::truthy(js::get(i, "name"))))
        .map(|i| i["name"].clone())
        .unwrap_or(Value::Null);
    Ok(obj(vec![("code", js::n(code(js::get(js::get(&d, "status_overall"), "status_code")))), ("parts", Value::Array(parts)), ("incident", incident)]))
}

/** Bloxkeep's newest public release ("v1.0.7"): where /releases/latest sends you, no API limit involved. */
pub async fn read_latest_tag(env: &Env) -> R<String> {
    let headers = Headers::new();
    headers.set("User-Agent", UA)?;
    let mut init = RequestInit::new();
    init.with_headers(headers).with_redirect(RequestRedirect::Manual);
    let res = Fetch::Request(Request::new_with_init(&url(Some(env), "LATEST_URL"), &init)?).send().await?;
    let location = res.headers().get("Location")?.unwrap_or_default();
    static TAG: OnceLock<Regex> = OnceLock::new();
    let m = re(&TAG, r"/releases/tag/(v[^/?#]+)$").captures(&location);
    let Some(m) = m else { return Err(err(format!("no release (HTTP {})", res.status_code()))) };
    js::decode_uri_component(&m[1]).ok_or_else(|| err("URI malformed"))
}

const RELEASE_TEXT_MAX: usize = 1500;

/** What a release post says: its highlights (what comes before the first heading), or, for a version with none (1.0.19
 * and 1.0.20 had only Improved and Fixed, and 1.0.20 was posted empty), its lists with their headings in bold. Whole
 * lines only, up to RELEASE_TEXT_MAX. */
pub fn release_text(text: &str) -> String {
    static HEAD: OnceLock<fancy_regex::Regex> = OnceLock::new();
    static HEAD_LINE: OnceLock<fancy_regex::Regex> = OnceLock::new();
    let head = HEAD.get_or_init(|| js::re_m(&format!("{}#{{1,6}} ", js::BOL)));
    let intro = js::trim(head.split(text).next().map(|p| p.unwrap()).unwrap_or("")).to_string();
    let head_line = HEAD_LINE.get_or_init(|| js::re_m(&format!("{}#{{1,6}} +({}+){}", js::BOL, js::DOT, js::EOL)));
    let whole = if intro.is_empty() { js::trim(&head_line.replace_all(text, "**$1**")).to_string() } else { intro };
    let mut out = String::new();
    for line in whole.split('\n') {
        if js::len16(&out) + js::len16(line) + 1 > RELEASE_TEXT_MAX {
            return format!("{}\n…", js::trim_end(&out));
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    out
}

/** release-notes.ps1's headings for whatsnew.json's lists. */
fn list_heads(lang: &str) -> [(&'static str, &'static str); 3] {
    if lang == "vi" {
        [("new", "Mới"), ("improved", "Cải thiện"), ("fixed", "Đã sửa")]
    } else {
        [("new", "New"), ("improved", "Improved"), ("fixed", "Fixed")]
    }
}

// A release's highlights in English and Vietnamese: the lines before its first heading, each side of its "**Tiếng Việt**"
// line (release-notes.ps1). GitHub's API allows 60 unsigned requests an hour per (shared) address; when it doesn't answer
// (1.0.9 was posted with no highlights on 2026-10-23), they come from whatsnew.json at its tag. read: false when neither
// could be read (not a release without highlights), so the post can wait for them.
pub async fn read_release(env: &Env, tag: &str) -> Value {
    let page = format!("{REPO}/releases/tag/{tag}");
    let version = tag.strip_prefix('v').unwrap_or(tag).to_string();
    let mut from_api: Option<Value> = None;
    if let Ok(d) = get_json(&(url(Some(env), "RELEASE_API_URL") + &js::encode_uri_component(tag))).await.and_then(|d| if d.is_null() { Err(err("null")) } else { Ok(d) }) {
        let body = match js::get(&d, "body") { Value::Null => String::new(), v => js::string(v) }.replace('\r', "");
        static VI: OnceLock<fancy_regex::Regex> = OnceLock::new();
        let vi_line = VI.get_or_init(|| js::re_m(&format!(r"{}\*\*Tiếng Việt\*\*[{}]*{}", js::BOL, js::S, js::EOL)));
        let mut parts = vi_line.split(&body).map(|p| p.unwrap());
        let en = parts.next().unwrap_or("").to_string();
        let vi = parts.next().unwrap_or("").to_string();
        let html = js::get(&d, "html_url");
        let published = match js::get(&d, "published_at") { Value::Null => f64::NAN, v => js_sys::Date::parse(&js::string(v)) };
        let vi_text = match release_text(&vi) { t if t.is_empty() => release_text(&en), t => t };
        from_api = Some(obj(vec![
            ("tag", Value::String(tag.into())),
            ("version", Value::String(version.clone())),
            ("url", if js::truthy(html) { html.clone() } else { Value::String(page.clone()) }),
            ("at", if published.is_nan() || published == 0.0 { Value::Null } else { js::n(published) }),
            ("en", Value::String(release_text(&en))),
            ("vi", Value::String(vi_text)),
            ("read", Value::Bool(true)),
        ]));
    }
    if let Some(f) = &from_api {
        if js::truthy(&f["en"]) {
            return f.clone();
        }
    }
    let file = format!("{}{}/RobloxManager/whatsnew.json", url(Some(env), "RELEASE_FILE_URL"), js::encode_uri_component(tag));
    if let Ok(list) = get_json(&file).await {
        let notes = list.as_array().and_then(|l| l.iter().find(|r| r.get("version") == Some(&Value::String(version.clone())))).cloned();
        if let Some(notes) = notes {
            // As release-notes.ps1 writes them: "- **Title**: text", one per highlight, then the lists under their headings.
            let lines = |lang: &str| -> Option<String> {
                let mut all: Vec<String> = Vec::new();
                let highlights = match js::get(&notes, "highlights") { Value::Null => vec![], Value::Array(a) => a.clone(), _ => return None };
                for h in &highlights {
                    let w = js::get(h, lang);
                    // w?.[0]: an array's first item, a string's first letter.
                    let (title, text) = match w {
                        Value::Array(a) => (a.first().cloned().unwrap_or(Value::Null), a.get(1).cloned()),
                        Value::String(s) => {
                            let c: Vec<char> = s.chars().collect();
                            (c.first().map(|x| Value::String(x.to_string())).unwrap_or(Value::Null), c.get(1).map(|x| Value::String(x.to_string())))
                        }
                        _ => continue,
                    };
                    if !js::truthy(&title) {
                        continue;
                    }
                    all.push(format!("- **{}**: {}", js::string(&title), text.map(|t| js::string(&t)).unwrap_or_default()));
                }
                for (kind, head) in list_heads(lang) {
                    let items: Vec<String> = match js::get(js::get(&notes, kind), lang) {
                        Value::Null => vec![],
                        Value::Array(a) => a.iter().filter(|x| js::truthy(x)).map(js::string).collect(),
                        _ => return None,
                    };
                    if !items.is_empty() {
                        all.push(String::new());
                        all.push(format!("#### {head}"));
                        all.extend(items.into_iter().map(|n| format!("- {n}")));
                    }
                }
                Some(release_text(js::trim(&all.join("\n"))))
            };
            if let (Some(en), Some(vi)) = (lines("en"), lines("vi")) {
                return obj(vec![
                    ("tag", Value::String(tag.into())),
                    ("version", Value::String(version.clone())),
                    ("url", from_api.as_ref().map(|f| f["url"].clone()).unwrap_or(Value::String(page.clone()))),
                    ("at", from_api.as_ref().map(|f| f["at"].clone()).unwrap_or(Value::Null)),
                    ("en", Value::String(en.clone())),
                    ("vi", Value::String(if vi.is_empty() { en } else { vi })),
                    ("read", Value::Bool(true)),
                ]);
            }
        }
    }
    from_api.unwrap_or_else(|| obj(vec![
        ("tag", Value::String(tag.into())),
        ("version", Value::String(version)),
        ("url", Value::String(page)),
        ("at", Value::Null),
        ("en", Value::String(String::new())),
        ("vi", Value::String(String::new())),
        ("read", Value::Bool(false)),
    ]))
}

/** Where Roblox's notes for a weekly release are read (744 → .../release-notes-744). */
pub fn notes_page(env: Option<&Env>, n: f64) -> String {
    url(env, "NOTES_URL") + &js::num_str(n)
}

// Roblox's notes for a weekly release (744): each change's kind ("Improvements"/"Fixes") and whether it is Live or Pending;
// null while Roblox hasn't posted them. Read from the data the Creator Hub page carries for its own drawing.
pub async fn read_notes(env: &Env, n: f64) -> R<Value> {
    let mut res = js::get_url(&notes_page(Some(env), n), &[("User-Agent", UA), ("Accept", "text/html")]).await?;
    if res.status_code() == 404 {
        return Ok(Value::Null);
    }
    if !(200..300).contains(&res.status_code()) {
        return Err(err(format!("HTTP {}", res.status_code())));
    }
    let html = res.text().await?;
    static DATA: OnceLock<Regex> = OnceLock::new();
    let m = re(&DATA, r#"<script id="__NEXT_DATA__"[^>]*>([\s\S]*?)</script>"#).captures(&html);
    let list = match m {
        Some(m) => {
            let d: Value = serde_json::from_str(&m[1]).map_err(|e| err(format!("{e}")))?;
            js::get(js::get(js::get(js::get(js::get(&d, "props"), "pageProps"), "data"), "releaseNoteContents"), "content").clone()
        }
        None => Value::Null,
    };
    let Some(list) = list.as_array().filter(|l| !l.is_empty()) else { return Ok(Value::Null) };
    let changes: Vec<Value> = list.iter().filter(|c| js::truthy(js::get(c, "ReleaseNotesText"))).map(|c| obj(vec![
        ("kind", Value::String(if js::get(c, "ReleaseNotesType") == &Value::String("Fixes".into()) { "fix" } else { "better" }.into())),
        ("live", Value::Bool(js::get(c, "Status") == &Value::String("Live".into()))),
        ("text", Value::String(js::string(&c["ReleaseNotesText"]))),
    ])).collect();
    Ok(obj(vec![("url", Value::String(notes_page(None, n))), ("changes", Value::Array(changes))]))
}
