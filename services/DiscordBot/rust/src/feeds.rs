// Game feeds (docs/superpowers/specs/2026-11-04-game-feeds-design.md): other games' alert bots post into hidden channels
// of Bloxkeep's server (a Follow, the bot itself invited, or a webhook), one channel per source, and the bot keeps what
// arrives there as it came (/feed raw). A channel /feed show puts under a game reaches the apps too: each message as a
// card (cards_of), sent down the apps' /feeds/connect sockets as it comes. Games and sources live here, so they come and
// go without an app update. /feed is for Bloxkeep's developers only.
use crate::discord;
use crate::js::{self, err, obj, R};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::sync::OnceLock;
use worker::Env;

macro_rules! re {
    ($p:expr) => {{
        static RE: OnceLock<Regex> = OnceLock::new();
        RE.get_or_init(|| Regex::new(&$p).unwrap())
    }};
}
macro_rules! re_m {
    ($p:expr) => {{
        static RE: OnceLock<fancy_regex::Regex> = OnceLock::new();
        RE.get_or_init(|| js::re_m(&$p))
    }};
}

// A feed channel keeps this many messages (new ones and edits), the oldest going first.
pub const RAW_KEPT: f64 = 20.0;
// And this many cards for the apps. Apps listening at once, at most (each a hibernating socket: nothing while quiet).
pub const CARDS_KEPT: f64 = 30.0;
pub const MAX_FEED_SOCKETS: f64 = 20_000.0;
pub const CATEGORY_NAME: &str = "Feeds";

const VIEW: u64 = 1 << 10;
const SEND: u64 = 1 << 11;
const EMBED: u64 = 1 << 14;
const HISTORY: u64 = 1 << 16;
fn ow(id: &Value, kind: u8, allow: u64, deny: u64) -> Value {
    obj(vec![("id", id.clone()), ("type", Value::from(kind)), ("allow", Value::String(allow.to_string())), ("deny", Value::String(deny.to_string()))])
}
// Hidden from everyone but admins; the bot sees it. Only what the bot already has may be put here (Discord refuses more),
// so making these needs Manage Channels, nothing else.
fn hidden(everyone: &Value, bot: &Value) -> Vec<Value> {
    vec![ow(everyone, 0, 0, VIEW), ow(bot, 1, VIEW | SEND | EMBED | HISTORY, 0)]
}
// Another game's bot invited to post there.
fn poster(id: &Value) -> Value {
    ow(id, 1, VIEW | SEND | EMBED | HISTORY, 0)
}

/** `v ?? ''` as a template writes it. */
fn q(v: &Value) -> String {
    if v.is_null() {
        String::new()
    } else {
        js::string(v)
    }
}

/** The text of `t` on a block or a list. */
fn t_of(b: &Value) -> &str {
    js::get(b, "t").as_str().unwrap_or("")
}

/** a === b for two properties, missing (undefined) apart from null; objects are never the same one. */
fn strict_eq(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Value::Null), Some(Value::Null)) => true,
        (Some(Value::Bool(x)), Some(Value::Bool(y))) => x == y,
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(Value::String(x)), Some(Value::String(y))) => x == y,
        _ => false,
    }
}

/** v.key where v may be null: JavaScript's TypeError then. */
fn prop<'a>(v: &'a Value, key: &str) -> R<&'a Value> {
    if v.is_null() {
        Err(err(format!("Cannot read properties of null (reading '{key}')")))
    } else {
        Ok(js::get(v, key))
    }
}

/** `(v ?? []).method(…)` where only an array has the method: its items, or JavaScript's TypeError (what). */
fn items(v: &Value, what: &str) -> R<Vec<Value>> {
    match v {
        Value::Null => Ok(Vec::new()),
        Value::Array(a) => Ok(a.clone()),
        _ => Err(err(what)),
    }
}

/** `for (const x of v ?? [])`: an array's items, a string's characters; anything else is JavaScript's TypeError. */
fn walk(v: &Value, what: impl FnOnce(&Value) -> String) -> R<Vec<Value>> {
    match v {
        Value::Null => Ok(Vec::new()),
        Value::Array(a) => Ok(a.clone()),
        Value::String(s) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        other => Err(err(what(other))),
    }
}

/** What V8 says of `for (const c of value)` when the value can't be walked. */
fn not_iterable(v: &Value) -> String {
    let what = match v {
        Value::Bool(b) => format!("boolean {b}"),
        Value::Number(x) => format!("number {}", js::num_str(x.as_f64().unwrap_or(f64::NAN))),
        _ => "object".into(),
    };
    format!("{what} is not iterable (cannot read property Symbol(Symbol.iterator))")
}

/** Whether v?.length is truthy. */
fn has_length(v: &Value) -> bool {
    match v {
        Value::Array(a) => !a.is_empty(),
        Value::String(s) => !s.is_empty(),
        Value::Object(_) => js::truthy(js::get(v, "length")),
        _ => false,
    }
}

/** Number.isInteger(v) ? v : null */
fn integer_or_null(v: &Value) -> Value {
    match v.as_f64() {
        Some(x) if x.fract() == 0.0 => v.clone(),
        _ => Value::Null,
    }
}

/** Date.parse(v ?? '') || null */
fn date_or_null(v: &Value) -> Value {
    let x = js::date_parse(&q(v));
    if x.is_nan() || x == 0.0 {
        Value::Null
    } else {
        js::n(x)
    }
}

/** A name, lower case, dashes: what a game's id and a feed channel's name are made of. */
fn slug(name: &str) -> String {
    let low = js::normalize(&name.to_lowercase(), "NFD");
    let bare: String = low.chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect::<String>().replace('đ', "d");
    let dashed = re!("[^a-z0-9]+").replace_all(&bare, "-");
    js::cut(&re!("^-+|-+$").replace_all(&dashed, ""), 40)
}

/** A game's id for the apps (what they remember following): its name, lower case, dashes. */
pub fn game_id(name: &str) -> String {
    slug(name)
}

/**
 * Discord's text as plain lines: mentions and pings gone, links as their words, markdown marks gone. Times (<t:…>) and
 * a server's own emoji (<:fruit:123…>, an item's picture) stay: the app shows times in the person's own clock and
 * language, and the emoji as their pictures.
 */
pub fn plain(text: &str) -> String {
    let s = re!(r"<(?:@[!&]?|#)[0-9]{5,25}>").replace_all(text, "");
    let s = re!(r"@(?:everyone|here)(?-u:\b)").replace_all(&s, "");
    // Counted in UTF-16 units, as the pattern without the u flag counts them.
    let s = js::from_units(&re!(format!(r"\[([^\]\n]{{1,200}})\]\(<?https?://[^{})>]+>?\)", js::S)).replace_all(&js::units(&s), "$1"));
    let s = re_m!(format!("{}[ \t]{{0,3}}(?:#{{1,3}}|-#)[ \t]+", js::BOL)).replace_all(&s, "").into_owned();
    let s = re_m!(format!("{}>[ \t]?", js::BOL)).replace_all(&s, "").into_owned();
    let s = re!(r"\*\*|__|~~|\|\||`{1,3}").replace_all(&s, "");
    let s = s.split('\n').map(|l| js::trim(&re!("[ \t]+").replace_all(l, " ")).to_string()).collect::<Vec<_>>().join("\n");
    js::trim(&re!(r"\n{3,}").replace_all(&s, "\n\n")).to_string()
}

/** plain(String(v ?? '')) */
fn plain_v(v: &Value) -> String {
    plain(&q(v))
}

fn cut(s: &str, n: usize) -> String {
    if js::len16(s) > n {
        format!("{}…", js::slice(s, 0, Some(n as isize - 1)))
    } else {
        s.to_string()
    }
}

/** A link only if it is https and one piece (1 to 1000 units, no space). */
fn https_url(u: &Value) -> Value {
    match u.as_str() {
        Some(s) if s.strip_prefix("https://").is_some_and(|rest| (1..=1000).contains(&js::len16(rest)) && !rest.chars().any(js::js_space)) => u.clone(),
        _ => Value::Null,
    }
}
// Pictures only from Discord's own servers (its copy of an embed's picture, proxy_url): the app loads nothing from
// wherever another game's bot points, which would see each person's address.
fn discord_pic(u: &Value) -> Value {
    let url = https_url(u);
    match url.as_str() {
        Some(s) if re!(r"^https://(?:media\.discordapp\.net|cdn\.discordapp\.com|images-ext-[0-9]+\.discordapp\.net)/").is_match(s) => url,
        _ => Value::Null,
    }
}

/** a ?? b for two pictures. */
fn first_pic(a: Value, b: impl FnOnce() -> Value) -> Value {
    if a.is_null() {
        b()
    } else {
        a
    }
}

// A line naming one item: its picture (a server's emoji or an emoji), its name, a bullet, then its price or count, the way
// stock and spawn bots write them ("<:flame:…> **Flame • <:money:…>`250,000`**").
fn item_re() -> &'static Regex {
    re!(format!(
        r"^[{s}]*(<a?:[A-Za-z0-9_]{{1,40}}:[0-9]{{5,25}}>|\p{{Extended_Pictographic}}\x{{FE0F}}?)?[{s}]*\**[{s}]*([^*•·<`\n]{{1,60}}?)[{s}]*\**[{s}]*[•·][{s}]*\**[{s}]*((?:<a?:[A-Za-z0-9_]{{1,40}}:[0-9]{{5,25}}>[{s}]*)?)`?([^`*\n]{{1,60}}?)`?[{s}]*\**[{s}]*$",
        s = js::S
    ))
}
// A line that is a heading: all of it bold ("**Current Mirage Stock**", "**Normal Stock:**").
fn heading(line: &str) -> Option<String> {
    re!(format!(r"^[{s}]*\*\*([^*\n]{{1,120}}?):?\*\*[{s}]*$", s = js::S)).captures(&js::units(line)).map(|c| js::from_units(&c[1]))
}
const MD_MAX: usize = 4000;
const BLOCKS_MAX: usize = 40;
const GALLERY_MAX: usize = 10;

/**
 * Discord's markdown as the apps show it: pings and mentions out (they mean nothing outside that server), a command's
 * mention as its name; the rest (bold, lists, quotes, code, links, times, a server's emoji) kept for the app to draw.
 */
pub fn md_s(text: &str) -> String {
    let s = re!(r"</([A-Za-z0-9_ -]{1,64}):[0-9]{5,25}>").replace_all(text, "/$1");
    let s = re!(r"<(?:@[!&]?|#)[0-9]{5,25}>|<id:[A-Za-z0-9_]{1,20}>").replace_all(&s, "");
    let s = re!(r"@(?:everyone|here)(?-u:\b)").replace_all(&s, "");
    let s = re_m!(format!("[ \t]+{}", js::EOL)).replace_all(&s, "").into_owned();
    cut(js::trim(&re!(r"\n{3,}").replace_all(&s, "\n\n")), MD_MAX)
}

/** md(String(v ?? '')) */
pub fn md(v: &Value) -> String {
    md_s(&q(v))
}

fn emoji_text(e: &Value) -> String {
    let id = js::get(e, "id");
    if js::truthy(id) && re!("^[0-9]{5,25}$").is_match(&js::string(id)) {
        let name = js::get(e, "name");
        let name = if js::truthy(name) { js::string(name) } else { "e".into() };
        let name = re!("[^A-Za-z0-9_]").replace_all(&name, "");
        let name = if name.is_empty() { "e" } else { &name };
        return format!("<{}:{name}:{}>", if js::truthy(js::get(e, "animated")) { "a" } else { "" }, js::string(id));
    }
    match js::get(e, "name").as_str() {
        Some(s) => js::cut(s, 20),
        None => String::new(),
    }
}

fn media_ext() -> String {
    format!(
        r"\.(?:{}|{}[eE]?{}|{}|{}|{}|{}|{})(?:\?|$)",
        js::ci("png"),
        js::ci("jp"),
        js::ci("g"),
        js::ci("gif"),
        js::ci("webp"),
        js::ci("mp4"),
        js::ci("webm"),
        js::ci("mov")
    )
}

fn is_video(kind: &Value, url: &Value) -> bool {
    re!("^video/").is_match(&q(kind)) || re!(format!(r"\.(?:{}|{}|{})(?:\?|$)", js::ci("mp4"), js::ci("webm"), js::ci("mov"))).is_match(&q(url))
}

/** A picture or video Discord keeps (its own copy first), as a gallery's item. */
fn media_item(m: &Value, extra: Vec<(&str, Value)>) -> Option<Value> {
    let url = first_pic(discord_pic(js::get(m, "proxy_url")), || discord_pic(js::get(m, "url")));
    if url.is_null() {
        return None;
    }
    let video = is_video(js::get(m, "content_type"), &url);
    let mut out = obj(vec![("url", url), ("video", Value::Bool(video)), ("w", js::get(m, "width").clone()), ("h", js::get(m, "height").clone())]);
    for (k, v) in extra {
        out[k] = v;
    }
    Some(out)
}

fn button(b: &Value) -> Value {
    if js::get(b, "type").as_f64() == Some(2.0) {
        obj(vec![
            ("label", Value::String(cut(&q(js::get(b, "label")), 80))),
            ("emoji", Value::String(emoji_text(js::get(b, "emoji")))),
            ("url", if js::get(b, "style").as_f64() == Some(5.0) { https_url(js::get(b, "url")) } else { Value::Null }),
        ])
    } else {
        let placeholder = js::get(b, "placeholder");
        obj(vec![
            ("label", Value::String(cut(&if placeholder.is_null() { "…".to_string() } else { js::string(placeholder) }, 80))),
            ("emoji", Value::String(String::new())),
            ("url", Value::Null),
            ("menu", Value::Bool(true)),
        ])
    }
}

/**
 * Discord's newer layout (components) as the apps' blocks, in order: text, a section (text with a picture or a button
 * beside it), a gallery, a file, a line between, a row of buttons. A box (container) inside is left to the caller.
 */
fn component_blocks(list: &Value, files: &Value) -> R<Vec<Value>> {
    let mut out = Vec::new();
    for c in walk(list, |_| "(list ?? []) is not iterable".into())? {
        if !c.is_object() && !c.is_array() {
            continue;
        }
        match js::get(&c, "type").as_f64() {
            Some(10.0) => out.push(obj(vec![("t", "md".into()), ("md", md(js::get(&c, "content")).into())])),
            Some(9.0) => {
                let parts = items(js::get(&c, "components"), "(c.components ?? []).filter is not a function")?;
                let text = md_s(&parts.iter().filter(|x| js::get(x, "type").as_f64() == Some(10.0)).map(|x| q(js::get(x, "content"))).collect::<Vec<_>>().join("\n"));
                let a = js::get(&c, "accessory");
                let kind = js::get(a, "type").as_f64();
                let thumb = if kind == Some(11.0) { media_item(js::get(a, "media"), vec![]).map(|m| m["url"].clone()).unwrap_or(Value::Null) } else { Value::Null };
                out.push(obj(vec![("t", "section".into()), ("md", text.into()), ("thumb", thumb), ("button", if kind == Some(2.0) { button(a) } else { Value::Null })]));
            }
            Some(12.0) => {
                let list = items(js::get(&c, "items"), "(c.items ?? []).map is not a function")?;
                let found: Vec<Value> = list
                    .iter()
                    .filter_map(|i| {
                        media_item(
                            js::get(i, "media"),
                            vec![("alt", Value::String(cut(&q(js::get(i, "description")), 200))), ("spoiler", Value::Bool(js::truthy(js::get(i, "spoiler"))))],
                        )
                    })
                    .take(GALLERY_MAX)
                    .collect();
                if !found.is_empty() {
                    out.push(obj(vec![("t", "gallery".into()), ("items", Value::Array(found))]));
                }
            }
            Some(13.0) => {
                let file_url = js::get(js::get(&c, "file"), "url");
                let name = re!("^attachment://").replace(&q(file_url), "").into_owned();
                let all = match files {
                    Value::Null => Vec::new(),
                    Value::Array(a) => a.clone(),
                    _ => return Err(err("files.find is not a function")),
                };
                let mut f = &js::NULL;
                for x in &all {
                    if prop(x, "name")?.as_str() == Some(name.as_str()) || strict_eq(x.get("url"), c.get("file").and_then(|v| v.get("url"))) {
                        f = x;
                        break;
                    }
                }
                let shown = if !js::get(&c, "name").is_null() {
                    js::string(js::get(&c, "name"))
                } else if !js::get(f, "name").is_null() {
                    js::string(js::get(f, "name"))
                } else if !name.is_empty() {
                    name.clone()
                } else {
                    "file".into()
                };
                let size = if !js::get(&c, "size").is_null() { js::get(&c, "size").clone() } else { js::get(f, "size").clone() };
                out.push(obj(vec![("t", "file".into()), ("name", cut(&shown, 120).into()), ("size", size)]));
            }
            Some(14.0) => out.push(obj(vec![
                ("t", "sep".into()),
                ("line", Value::Bool(js::get(&c, "divider") != &Value::Bool(false))),
                ("big", Value::Bool(js::get(&c, "spacing").as_f64() == Some(2.0))),
            ])),
            Some(1.0) => {
                let list = items(js::get(&c, "components"), "(c.components ?? []).map is not a function")?;
                let found: Vec<Value> = list.iter().map(button).filter(|b| js::truthy(&b["label"]) || js::truthy(&b["emoji"])).take(5).collect();
                if !found.is_empty() {
                    out.push(obj(vec![("t", "buttons".into()), ("items", Value::Array(found))]));
                }
            }
            _ => {
                if let Some(text) = js::get(&c, "content").as_str() {
                    out.push(obj(vec![("t", "md".into()), ("md", md_s(text).into())]));
                }
            }
        }
    }
    Ok(out)
}

/** An embed as a list: its own title, author, link, colour and side picture, and its blocks. */
fn embed_list(e: &Value) -> R<Value> {
    let mut blocks = Vec::new();
    if js::truthy(js::get(e, "description")) {
        blocks.push(obj(vec![("t", "md".into()), ("md", md(js::get(e, "description")).into())]));
    }
    let fields: Vec<Value> = items(js::get(e, "fields"), "(e.fields ?? []).filter is not a function")?
        .iter()
        .filter(|f| js::truthy(f) && (js::truthy(js::get(f, "name")) || js::truthy(js::get(f, "value"))))
        .take(25)
        .map(|f| obj(vec![("name", md(js::get(f, "name")).into()), ("value", md(js::get(f, "value")).into()), ("inline", Value::Bool(js::truthy(js::get(f, "inline"))))]))
        .collect();
    if !fields.is_empty() {
        blocks.push(obj(vec![("t", "fields".into()), ("items", Value::Array(fields))]));
    }
    let video = js::get(e, "video");
    let pic = if js::truthy(js::get(video, "proxy_url")) { media_item(video, vec![]) } else { None }.or_else(|| media_item(js::get(e, "image"), vec![]));
    if let Some(pic) = pic {
        blocks.push(obj(vec![("t", "gallery".into()), ("items", Value::Array(vec![pic]))]));
    }
    let footer = js::get(e, "footer");
    if js::truthy(js::get(footer, "text")) || js::truthy(js::get(e, "timestamp")) {
        blocks.push(obj(vec![
            ("t", "footer".into()),
            ("md", md(js::get(footer, "text")).into()),
            ("icon", first_pic(discord_pic(js::get(footer, "proxy_icon_url")), || discord_pic(js::get(footer, "icon_url")))),
            ("at", date_or_null(js::get(e, "timestamp"))),
        ]));
    }
    let title = js::get(e, "title");
    let author = js::get(e, "author");
    Ok(obj(vec![
        ("title", if js::truthy(title) { title.clone() } else { "".into() }),
        ("blocks", Value::Array(blocks)),
        ("picture", media_item(js::get(e, "thumbnail"), vec![]).map(|m| m["url"].clone()).unwrap_or(Value::Null)),
        ("color", integer_or_null(js::get(e, "color"))),
        ("link", https_url(js::get(e, "url"))),
        (
            "author",
            if js::truthy(js::get(author, "name")) {
                obj(vec![
                    ("name", cut(&plain_v(js::get(author, "name")), 80).into()),
                    ("icon", first_pic(discord_pic(js::get(author, "proxy_icon_url")), || discord_pic(js::get(author, "icon_url")))),
                    ("url", https_url(js::get(author, "url"))),
                ])
            } else {
                Value::Null
            },
        ),
    ]))
}

fn blocks_mut(list: &mut Value) -> &mut Vec<Value> {
    list["blocks"].as_array_mut().unwrap()
}

/**
 * What a message shows, as lists of blocks in Discord's order: its own text, files, stickers and poll, then each box of
 * the newer layout (loose components together), then each embed. The message's own part goes on top of the first list
 * (a ping and a line over an embed), or is the only one.
 */
fn lists_of(r: &Value) -> R<Vec<Value>> {
    let files = js::get(r, "attachments");
    // A message in the older layout has its rows of buttons under its embeds; in the newer one (flag 1 << 15) everything
    // is in components' own order, and only the files they name are shown.
    let v2 = js::to_int32(js::number(js::get(r, "flags"))) & (1 << 15) != 0;
    let mut mine = Vec::new();
    if js::truthy(js::get(r, "content")) {
        mine.push(obj(vec![("t", "md".into()), ("md", md(js::get(r, "content")).into())]));
    }
    let ext = re!(media_ext());
    let own: Vec<Value> = if v2 {
        Vec::new()
    } else {
        items(files, "(intermediate value)(intermediate value)(intermediate value).map is not a function")?
    };
    let mut shown: Vec<Option<Value>> = Vec::new();
    for a in &own {
        let kind = prop(a, "type")?;
        let media = re!("^(?:image|video)/").is_match(&q(kind)) || (!js::truthy(kind) && ext.is_match(&q(js::get(a, "url"))));
        shown.push(if media {
            media_item(
                &obj(vec![("url", js::get(a, "url").clone()), ("proxy_url", js::get(a, "proxy").clone()), ("content_type", kind.clone()), ("width", js::get(a, "w").clone()), ("height", js::get(a, "h").clone())]),
                vec![("spoiler", Value::Bool(re!("^SPOILER_").is_match(&q(js::get(a, "name")))))],
            )
        } else {
            None
        });
    }
    let pics: Vec<Value> = shown.iter().flatten().take(GALLERY_MAX).cloned().collect();
    if !pics.is_empty() {
        mine.push(obj(vec![("t", "gallery".into()), ("items", Value::Array(pics))]));
    }
    for (i, a) in own.iter().enumerate() {
        if shown[i].is_none() {
            let name = js::get(a, "name");
            mine.push(obj(vec![
                ("t", "file".into()),
                ("name", cut(&if name.is_null() { "file".to_string() } else { js::string(name) }, 120).into()),
                ("size", js::get(a, "size").clone()),
            ]));
        }
    }
    let stickers = match js::get(r, "stickers") {
        Value::Null => Vec::new(),
        Value::Array(a) => a.iter().take(3).cloned().collect(),
        Value::String(_) => Vec::new(),
        _ => return Err(err("(r.stickers ?? []).slice is not a function or its return value is not iterable")),
    };
    for st in &stickers {
        let format = js::get(st, "format").as_f64();
        if re!("^[0-9]{5,25}$").is_match(&q(js::get(st, "id"))) && matches!(format, Some(f) if f == 1.0 || f == 2.0 || f == 4.0) {
            mine.push(obj(vec![
                ("t", "sticker".into()),
                ("url", format!("https://media.discordapp.net/stickers/{}.{}?size=160", js::string(js::get(st, "id")), if format == Some(4.0) { "gif" } else { "webp" }).into()),
                ("name", cut(&q(js::get(st, "name")), 40).into()),
            ]));
        }
    }
    let poll = js::get(r, "poll");
    if js::truthy(js::get(poll, "question")) {
        let results = js::get(poll, "results");
        let counts = js::get(results, "answer_counts");
        let answers = match js::get(poll, "answers") {
            Value::Null => Vec::new(),
            Value::Array(a) => a.iter().take(10).cloned().collect(),
            Value::String(_) => return Err(err("(r.poll.answers ?? []).slice(...).map is not a function")),
            _ => return Err(err("(r.poll.answers ?? []).slice is not a function")),
        };
        let mut said = Vec::new();
        for a in &answers {
            let media = prop(a, "poll_media")?;
            let mut votes = Value::from(0);
            let all = match counts {
                Value::Null => Vec::new(),
                Value::Array(c) => c.clone(),
                _ => return Err(err("counts.find is not a function")),
            };
            for c in &all {
                prop(c, "id")?;
                if strict_eq(c.get("id"), a.get("answer_id")) {
                    let n = js::get(c, "count");
                    if !n.is_null() {
                        votes = n.clone();
                    }
                    break;
                }
            }
            said.push(obj(vec![("text", md(js::get(media, "text")).into()), ("emoji", emoji_text(js::get(media, "emoji")).into()), ("votes", votes)]));
        }
        mine.push(obj(vec![
            ("t", "poll".into()),
            ("q", md(js::get(js::get(poll, "question"), "text")).into()),
            ("done", Value::Bool(js::truthy(js::get(results, "is_finalized")))),
            ("ends", date_or_null(js::get(poll, "expiry"))),
            ("answers", Value::Array(said)),
        ]));
    }
    let mut lists: Vec<Value> = Vec::new();
    let mut loose: Vec<Value> = Vec::new();
    let mut rows: Vec<Value> = Vec::new();
    for c in walk(js::get(r, "components"), not_iterable)? {
        if js::get(&c, "type").as_f64() == Some(17.0) {
            lists.push(obj(vec![
                ("title", "".into()),
                ("blocks", Value::Array(component_blocks(js::get(&c, "components"), files)?)),
                ("picture", Value::Null),
                ("color", integer_or_null(js::get(&c, "accent_color"))),
                ("spoiler", Value::Bool(js::truthy(js::get(&c, "spoiler")))),
            ]));
        } else if c.is_object() || c.is_array() {
            if js::get(&c, "type").as_f64() == Some(1.0) && !v2 {
                rows.push(c);
            } else {
                loose.push(c);
            }
        }
    }
    if !loose.is_empty() {
        let blocks = component_blocks(&Value::Array(loose), files)?;
        lists.insert(0, obj(vec![("title", "".into()), ("blocks", Value::Array(blocks)), ("picture", Value::Null), ("color", Value::Null)]));
    }
    let embeds: Vec<Value> = items(js::get(r, "embeds"), "(r.embeds ?? []).filter is not a function or its return value is not iterable")?.into_iter().filter(|e| e.is_object() || e.is_array()).collect();
    for e in &embeds {
        if let Some(prev) = lists.last_mut() {
            let link = js::get(prev, "link");
            if js::truthy(link)
                && strict_eq(e.get("url"), prev.get("link"))
                && !js::truthy(js::get(e, "title"))
                && !js::truthy(js::get(e, "description"))
                && !has_length(js::get(e, "fields"))
                && (js::truthy(js::get(e, "image")) || js::truthy(js::get(e, "thumbnail")))
            {
                let item = media_item(js::get(e, "image"), vec![]).or_else(|| media_item(js::get(e, "thumbnail"), vec![]));
                if let Some(item) = item {
                    let blocks = blocks_mut(prev);
                    match blocks.iter_mut().find(|b| t_of(b) == "gallery") {
                        Some(g) => {
                            let list = g["items"].as_array_mut().unwrap();
                            if list.len() < GALLERY_MAX {
                                list.push(item);
                            }
                        }
                        None => blocks.push(obj(vec![("t", "gallery".into()), ("items", Value::Array(vec![item]))])),
                    }
                }
                continue;
            }
        }
        let list = embed_list(e)?;
        if js::truthy(&list["title"]) || !list["blocks"].as_array().unwrap().is_empty() || js::truthy(&list["author"]) || js::truthy(&list["picture"]) {
            lists.push(list);
        }
    }
    if !mine.is_empty() {
        match lists.first_mut() {
            Some(first) => {
                blocks_mut(first).splice(0..0, mine);
            }
            None => lists.push(obj(vec![("title", "".into()), ("blocks", Value::Array(mine)), ("picture", Value::Null), ("color", Value::Null)])),
        }
    }
    if !rows.is_empty() {
        let more = component_blocks(&Value::Array(rows), files)?;
        match lists.last_mut() {
            Some(last) => blocks_mut(last).extend(more),
            None => lists.push(obj(vec![("title", "".into()), ("blocks", Value::Array(more)), ("picture", Value::Null), ("color", Value::Null)])),
        }
    }
    Ok(lists)
}

fn text_of(b: &Value) -> String {
    let list = |k: &str| js::get(b, k).as_array().cloned().unwrap_or_default();
    match t_of(b) {
        "md" | "section" | "footer" => q(js::get(b, "md")),
        "fields" => list("items").iter().map(|f| format!("{} {}", js::string(js::get(f, "name")), js::string(js::get(f, "value")))).collect::<Vec<_>>().join("\n"),
        "poll" => std::iter::once(q(js::get(b, "q"))).chain(list("answers").iter().map(|a| q(js::get(a, "text")))).collect::<Vec<_>>().join("\n"),
        "buttons" => list("items").iter().map(|x| q(js::get(x, "label"))).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    }
}

struct Group {
    title: Value,
    blocks: Vec<Value>,
    own: bool,
}

/**
 * A list as cards: split at its bold headings when it has several, each with what is under it ("Normal Stock:" and
 * "Mirage Stock:" in one box are two cards; a heading with nothing under it before the next is left out). Lines naming
 * an item with its price become fields (tiles with the item's picture). Without a heading or a title, a short first line
 * is the card's title.
 */
fn cards_of_list(l: &Value, at: f64) -> Vec<Value> {
    let body = |b: &Value| t_of(b) != "sep";
    let mut groups: Vec<Group> = Vec::new();
    // An embed's own title stays: a bold line over it (the message's text) is words, not a heading.
    let mut g = Group { title: js::get(l, "title").clone(), blocks: Vec::new(), own: js::truthy(js::get(l, "title")) };
    let flush = |text: &mut Vec<String>, g: &mut Group| {
        let m = js::trim(&text.join("\n")).to_string();
        if !m.is_empty() {
            g.blocks.push(obj(vec![("t", "md".into()), ("md", m.into())]));
        }
        text.clear();
    };
    for b in js::get(l, "blocks").as_array().cloned().unwrap_or_default() {
        if t_of(&b) != "md" {
            g.blocks.push(b);
            continue;
        }
        let mut text: Vec<String> = Vec::new();
        for line in q(js::get(&b, "md")).split('\n') {
            let head = if !(g.own && !g.blocks.iter().any(body)) { heading(line) } else { None };
            if let Some(head) = head {
                flush(&mut text, &mut g);
                let next = Group { title: Value::String(js::trim(&head).to_string()), blocks: Vec::new(), own: false };
                let old = std::mem::replace(&mut g, next);
                if old.blocks.iter().any(body) {
                    groups.push(old);
                }
                continue;
            }
            let item = if re!("<t:[0-9]").is_match(line) { None } else { item_re().captures(line) };
            // An item has its picture or a number (a price, a count): "Sea 3 · Castle on the Sea" is words.
            if let Some(c) = item {
                let pic = c.get(1).map(|m| m.as_str()).filter(|s| !s.is_empty());
                let count = c.get(4).map_or("", |m| m.as_str());
                if pic.is_some() || re!("[0-9]").is_match(count) {
                    flush(&mut text, &mut g);
                    let name = format!("{}{}", pic.map(|p| format!("{p} ")).unwrap_or_default(), js::trim(&c[2]));
                    let value = format!("{}{}", js::trim(c.get(3).map_or("", |m| m.as_str())), js::trim(count));
                    let f = obj(vec![("name", cut(&plain(&name), 80).into()), ("value", cut(&plain(&value), 300).into()), ("inline", Value::Bool(true)), ("item", Value::Bool(true))]);
                    let joins = g.blocks.last().is_some_and(|last| {
                        let list = js::get(last, "items").as_array();
                        t_of(last) == "fields" && list.is_some_and(|l| l.first().is_some_and(|x| js::truthy(js::get(x, "item"))) && l.len() < 25)
                    });
                    if joins {
                        g.blocks.last_mut().unwrap()["items"].as_array_mut().unwrap().push(f);
                    } else {
                        g.blocks.push(obj(vec![("t", "fields".into()), ("items", Value::Array(vec![f]))]));
                    }
                    continue;
                }
            }
            text.push(line.to_string());
        }
        flush(&mut text, &mut g);
    }
    if g.blocks.iter().any(body) || js::truthy(&g.title) {
        groups.push(g);
    }
    let mut out = Vec::new();
    for g in groups {
        let mut title = plain_v(&g.title);
        let mut blocks = g.blocks.clone();
        while blocks.last().is_some_and(|b| t_of(b) == "sep") {
            blocks.pop();
        }
        if title.is_empty() && blocks.first().is_some_and(|b| t_of(b) == "md") {
            let text = q(js::get(&blocks[0], "md"));
            let mut lines = text.split('\n');
            let head = lines.next().unwrap_or("");
            let rest: Vec<&str> = lines.collect();
            if js::len16(&plain(head)) <= 120 && !re!(format!(r"^[{}]*(?:```|>)", js::S)).is_match(head) {
                title = plain(head);
                let more = js::trim(&rest.join("\n")).to_string();
                if !more.is_empty() {
                    blocks[0] = obj(vec![("t", "md".into()), ("md", more.into())]);
                } else {
                    blocks.remove(0);
                }
            }
        }
        let fields: Vec<Value> = blocks
            .iter()
            .filter(|b| t_of(b) == "fields")
            .flat_map(|b| js::get(b, "items").as_array().cloned().unwrap_or_default())
            .map(|f| obj(vec![("name", cut(&plain_v(js::get(&f, "name")), 80).into()), ("value", cut(&plain_v(js::get(&f, "value")), 300).into())]))
            .filter(|f| js::truthy(&f["name"]) || js::truthy(&f["value"]))
            .take(25)
            .collect();
        let text = cut(&plain(&blocks.iter().filter(|b| t_of(b) != "fields").map(text_of).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")), 1500);
        if title.is_empty() && !blocks.iter().any(body) {
            continue;
        }
        let all = std::iter::once(q(&g.title)).chain(blocks.iter().map(text_of)).collect::<Vec<_>>().join(" ");
        let until = re!(r"<t:([0-9]{9,11})(?::[tTdDfFR])?>").captures_iter(&all).map(|m| js::number_of(&m[1]) * 1000.0).find(|ms| *ms > at).map(js::n).unwrap_or(Value::Null);
        let image = blocks
            .iter()
            .find(|b| t_of(b) == "gallery")
            .and_then(|b| js::get(b, "items").as_array().and_then(|l| l.iter().find(|i| !js::truthy(js::get(i, "video"))).map(|i| js::get(i, "url").clone())))
            .unwrap_or(Value::Null);
        let shown: Vec<Value> = blocks
            .iter()
            .take(BLOCKS_MAX)
            .map(|b| {
                if t_of(b) == "fields" {
                    let list: Vec<Value> = js::get(b, "items")
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .into_iter()
                        .map(|f| match f {
                            Value::Object(m) => Value::Object(m.into_iter().filter(|(k, _)| k != "item").collect::<Map<String, Value>>()),
                            other => other,
                        })
                        .collect();
                    obj(vec![("t", "fields".into()), ("items", Value::Array(list))])
                } else {
                    b.clone()
                }
            })
            .collect();
        let mut card = obj(vec![
            ("title", cut(&title, 200).into()),
            ("text", text.into()),
            ("fields", Value::Array(fields)),
            ("picture", js::get(l, "picture").clone()),
            ("image", image),
            ("author", js::get(l, "author").clone()),
            ("link", js::get(l, "link").clone()),
            ("color", js::get(l, "color").clone()),
            ("until", until),
            ("blocks", Value::Array(shown)),
        ]);
        if js::truthy(js::get(l, "spoiler")) {
            card["spoiler"] = Value::Bool(true);
        }
        out.push(card);
    }
    out
}

/**
 * A kept message (raw_of) as the cards the apps show, one for each thing it tells (an embed, a box of Discord's newer
 * layout, a heading's part of one). Each card has its blocks in Discord's order (what the app draws: text with Discord's
 * markdown, fields, sections, galleries, files, lines, buttons, a footer, a poll, a sticker), and, for alerts and lists,
 * a title, its words as plain text, its items as name/value, a picture, a big picture, who posted it, a colour, and when
 * it ends (the first time in it still ahead of when it came: "changes <t:…:R>"). The message's poster (its name and
 * picture) stands for a card that names none. at: when it came (ms).
 */
pub fn cards_of(r: &Value, at: f64) -> R<Vec<Value>> {
    let author = js::get(r, "author");
    let poster = if js::truthy(js::get(author, "name")) {
        let (id, avatar) = (js::get(author, "id"), js::get(author, "avatar"));
        let icon = if js::truthy(avatar) && re!("^[0-9]{5,25}$").is_match(&q(id)) && re!("^(?:a_)?[0-9a-f]{32}$").is_match(&js::string(avatar)) {
            Value::String(format!("https://cdn.discordapp.com/avatars/{}/{}.webp?size=64", js::string(id), js::string(avatar)))
        } else {
            Value::Null
        };
        obj(vec![("name", cut(&plain_v(js::get(author, "name")), 80).into()), ("icon", icon)])
    } else {
        Value::Null
    };
    let mut cards: Vec<Value> = lists_of(r)?.iter().flat_map(|l| cards_of_list(l, at)).collect();
    for c in &mut cards {
        if c["author"].is_null() {
            c["author"] = poster.clone();
        }
    }
    cards.truncate(10);
    Ok(cards)
}

/** The first card of a message, or null (kept for what read one card before). */
pub fn card_of(r: &Value, at: f64) -> R<Value> {
    Ok(cards_of(r, at)?.into_iter().next().unwrap_or(Value::Null))
}

/** A channel name Discord takes: lower case, dashes, "feed-" in front. */
pub fn feed_channel_name(name: &str) -> Option<String> {
    let slug = slug(name);
    (!slug.is_empty()).then(|| format!("feed-{}", slug.strip_prefix("feed-").unwrap_or(&slug)))
}

/** An object of the pairs whose value is there (JSON.stringify leaves out what is undefined). */
fn defined(pairs: Vec<(&str, Option<Value>)>) -> Value {
    let mut m = Map::new();
    for (k, v) in pairs {
        if let Some(v) = v {
            m.insert(k.to_string(), v);
        }
    }
    Value::Object(m)
}

/** v.key ?? fallback, as a present value. */
fn or(v: &Value, key: &str, fallback: Value) -> Value {
    match js::get(v, key) {
        Value::Null => fallback,
        x => x.clone(),
    }
}

/** What is kept of a message in a feed channel: what a source's map may read, and how it came (Follow, webhook, bot). */
pub fn raw_of(d: &Value, kind: &str) -> R<Value> {
    let author = js::get(d, "author");
    let author = if js::truthy(author) {
        let name = match author.get("global_name") {
            Some(Value::Null) | None => author.get("username").cloned(),
            Some(v) => Some(v.clone()),
        };
        defined(vec![
            ("id", author.get("id").cloned()),
            ("name", name),
            ("avatar", Some(or(author, "avatar", Value::Null))),
            ("bot", Some(Value::Bool(js::truthy(js::get(author, "bot"))))),
        ])
    } else {
        Value::Null
    };
    let attachments = items(js::get(d, "attachments"), "(d.attachments ?? []).map is not a function")?
        .iter()
        .map(|a| {
            prop(a, "filename")?;
            Ok(defined(vec![
                ("name", a.get("filename").cloned()),
                ("url", a.get("url").cloned()),
                ("proxy", Some(or(a, "proxy_url", Value::Null))),
                ("type", Some(or(a, "content_type", Value::Null))),
                ("size", Some(or(a, "size", Value::Null))),
                ("w", Some(or(a, "width", Value::Null))),
                ("h", Some(or(a, "height", Value::Null))),
            ]))
        })
        .collect::<R<Vec<Value>>>()?;
    let stickers = items(js::get(d, "sticker_items"), "(d.sticker_items ?? []).map is not a function")?
        .iter()
        .map(|t| {
            prop(t, "id")?;
            Ok(defined(vec![("id", t.get("id").cloned()), ("name", t.get("name").cloned()), ("format", t.get("format_type").cloned())]))
        })
        .collect::<R<Vec<Value>>>()?;
    let at = match js::get(d, "edited_timestamp") {
        Value::Null => or(d, "timestamp", Value::Null),
        x => x.clone(),
    };
    Ok(defined(vec![
        ("kind", Some(kind.into())),
        ("id", d.get("id").cloned()),
        ("type", Some(or(d, "type", json!(0)))),
        ("at", Some(at)),
        ("author", Some(author)),
        ("webhook", Some(or(d, "webhook_id", Value::Null))),
        ("flags", Some(or(d, "flags", json!(0)))),
        ("from", Some(or(d, "message_reference", Value::Null))),
        ("content", Some(or(d, "content", "".into()))),
        ("embeds", Some(or(d, "embeds", json!([])))),
        ("components", Some(or(d, "components", json!([])))),
        ("attachments", Some(Value::Array(attachments))),
        ("stickers", Some(Value::Array(stickers))),
        ("poll", Some(or(d, "poll", Value::Null))),
    ]))
}

/**
 * Discord's own notice in a channel rather than a post: "<someone> has added <server> #<channel> to this channel" when a
 * channel is followed (type 12, 2026-11-06: an empty card in the apps), a pin, a join... Kept before "type" was (a
 * follow's notice): it names the channel it follows and no message, and carries nothing to show.
 */
pub fn is_notice(raw: &Value) -> bool {
    let kind = js::get(raw, "type");
    if js::truthy(kind) && !matches!(kind.as_f64(), Some(t) if t == 0.0 || t == 19.0 || t == 20.0) {
        return true;
    }
    let from = js::get(raw, "from");
    !js::truthy(kind)
        && js::truthy(from)
        && !js::truthy(js::get(from, "message_id"))
        && !has_length(js::get(raw, "embeds"))
        && !has_length(js::get(raw, "attachments"))
        && !has_length(js::get(raw, "components"))
        && !has_length(js::get(raw, "stickers"))
        && !js::truthy(js::get(raw, "poll"))
}

/**
 * /feed new: the hidden Feeds category (made once), and a channel in it for the source; the game's bot, if named, may
 * post there. Returns { channel, name, made } or { error }.
 */
pub async fn make_feed_channel(env: &Env, guild: &Value, bot: &Value, name: &Value, their_bot: &Value) -> R<Value> {
    let api = |method: &'static str, path: String, body: Option<Value>| async move { discord::api(env, method, &path, body.as_ref(), &[]).await };
    let refused = |status: u16| obj(vec![("error", format!("HTTP {status}").into()), ("refused", Value::Bool(status == 403))]);
    let Some(channel_name) = feed_channel_name(&js::string(name)) else {
        return Ok(obj(vec![("error", "name".into())]));
    };
    let guild_text = js::string(guild);
    let mut list = api("GET", format!("/guilds/{guild_text}/channels"), None).await?;
    if !(200..300).contains(&list.status_code()) {
        return Ok(obj(vec![("error", format!("HTTP {}", list.status_code()).into())]));
    }
    let channels = js::json(&mut list).await?;
    let Value::Array(channels) = channels else {
        return Ok(obj(vec![("error", "no channel list".into())]));
    };
    let mut category = Value::Null;
    for c in &channels {
        if prop(c, "type")?.as_f64() == Some(4.0) {
            let name = match c.get("name") {
                Some(Value::String(s)) => s.to_lowercase(),
                None => return Err(err("Cannot read properties of undefined (reading 'toLowerCase')")),
                Some(Value::Null) => return Err(err("Cannot read properties of null (reading 'toLowerCase')")),
                Some(_) => return Err(err("c.name.toLowerCase is not a function")),
            };
            if name == CATEGORY_NAME.to_lowercase() {
                category = c.clone();
                break;
            }
        }
    }
    if category.is_null() {
        let body = json!({ "name": CATEGORY_NAME, "type": 4, "permission_overwrites": hidden(guild, bot) });
        let mut res = api("POST", format!("/guilds/{guild_text}/channels"), Some(body)).await?;
        if !(200..300).contains(&res.status_code()) {
            return Ok(refused(res.status_code()));
        }
        category = js::json(&mut res).await?;
    }
    prop(&category, "id")?;
    let mut found = None;
    for c in &channels {
        if prop(c, "type")?.as_f64() == Some(0.0) && js::get(c, "name").as_str() == Some(channel_name.as_str()) && strict_eq(c.get("parent_id"), category.get("id")) {
            found = Some(c.clone());
            break;
        }
    }
    if let Some(found) = found {
        // There already: the game's bot, if named, may post there from now on.
        if js::truthy(their_bot) {
            let p = poster(their_bot);
            let body = json!({ "type": p["type"], "allow": p["allow"], "deny": p["deny"] });
            let res = api("PUT", format!("/channels/{}/permissions/{}", js::string(js::get(&found, "id")), js::string(&p["id"])), Some(body)).await?;
            if !(200..300).contains(&res.status_code()) {
                return Ok(refused(res.status_code()));
            }
        }
        return Ok(obj(vec![("channel", js::get(&found, "id").clone()), ("name", channel_name.into()), ("made", Value::Bool(false)), ("bot", their_bot.clone())]));
    }
    let mut overwrites = hidden(guild, bot);
    if js::truthy(their_bot) {
        overwrites.push(poster(their_bot));
    }
    let body = defined(vec![
        ("name", Some(channel_name.clone().into())),
        ("type", Some(json!(0))),
        ("parent_id", category.get("id").cloned()),
        ("topic", Some("Game feed: what arrives here is kept as it came (/feed raw)".into())),
        ("permission_overwrites", Some(Value::Array(overwrites))),
    ]);
    let mut res = api("POST", format!("/guilds/{guild_text}/channels"), Some(body)).await?;
    if !(200..300).contains(&res.status_code()) {
        return Ok(refused(res.status_code()));
    }
    let made = js::json(&mut res).await?;
    Ok(obj(vec![("channel", js::get(&made, "id").clone()), ("name", channel_name.into()), ("made", Value::Bool(true)), ("bot", their_bot.clone())]))
}

/** A kept message in a few words, for /feed list and /feed raw. */
pub fn raw_line(r: &Value) -> R<String> {
    let embeds = js::get(r, "embeds");
    let e = match embeds {
        Value::Array(a) => a.first().cloned().unwrap_or(Value::Null),
        Value::String(s) if !s.is_empty() => Value::String(js::slice(s, 0, Some(1))),
        Value::Object(_) => js::get(embeds, "0").clone(),
        _ => Value::Null,
    };
    let how = if js::truthy(js::get(r, "from")) {
        "Follow"
    } else if js::truthy(js::get(r, "webhook")) {
        "webhook"
    } else if js::truthy(js::get(js::get(r, "author"), "bot")) {
        "bot"
    } else {
        "person"
    };
    let mut what = js::get(&e, "title").clone();
    if !js::truthy(&what) {
        what = js::get(js::get(&e, "author"), "name").clone();
    }
    if !js::truthy(&what) {
        what = js::get(r, "content").clone();
    }
    if !js::truthy(&what) {
        what = cards_of(r, js::now())?.first().map(|c| c["title"].clone()).unwrap_or(Value::Null);
    }
    if !js::truthy(&what) {
        what = Value::String(if has_length(js::get(r, "attachments")) { "file" } else { "(empty)" }.into());
    }
    let words = re!(format!("[{}]+", js::S)).replace_all(&js::string(&what), " ").into_owned();
    Ok(format!("{} · {how} · {}", if js::get(r, "kind").as_str() == Some("edit") { "edited" } else { "new" }, js::slice(&words, 0, Some(80))))
}

/// Game news cards: every kind of thing Discord lets another game's bot post becomes blocks the app draws, in Discord's
/// order.
#[cfg(test)]
mod tests {
    use super::*;

    const PIC: &str = "https://media.discordapp.net/attachments/1/2/boss.png";

    fn cards(message: Value) -> Vec<Value> {
        cards_of(&message, js::date_parse("2026-11-05T12:00:00Z")).unwrap()
    }
    fn kinds(card: &Value) -> String {
        card["blocks"].as_array().unwrap().iter().map(t_of).collect::<Vec<_>>().join(",")
    }
    fn starts(v: &Value, with: &str) -> bool {
        v.as_str().is_some_and(|s| s.starts_with(with))
    }
    /// The same number, whole or not in the JSON.
    fn is(v: &Value, n: f64) -> bool {
        v.as_f64() == Some(n)
    }

    #[test]
    fn markdown_is_kept_and_pings_are_out() {
        assert_eq!(
            md_s("<@&123456789012> **Boss** spawned @everyone in <#123456789012>, use </join:123456789012>\n> quoted\n```\ncode\n```"),
            "**Boss** spawned  in , use /join\n> quoted\n```\ncode\n```"
        );
    }

    #[test]
    fn an_embed_with_everything_it_can_have() {
        let all = cards(json!({
            "content": "<@&123456789012> new boss!", "author": { "id": "123456789012", "name": "BossBot", "avatar": null }, "flags": 0,
            "embeds": [{
                "title": "Dough King", "url": "https://example.com/boss", "description": "**Spawned** in *Sea 3*\n- Island: Castle\n- HP: `5,000,000`",
                "color": 0xff8800, "author": { "name": "Boss Alerts", "icon_url": "https://cdn.discordapp.com/icons/1/a.png", "url": "https://example.com" },
                "thumbnail": { "url": "https://x.test/t.png", "proxy_url": "https://images-ext-1.discordapp.net/external/t.png" },
                "fields": [
                    { "name": "Server", "value": "EU", "inline": true }, { "name": "Players", "value": "12/12", "inline": true },
                    { "name": "Ends", "value": "<t:4102444800:R>", "inline": false },
                ],
                "image": { "url": PIC, "proxy_url": PIC, "width": 800, "height": 400 },
                "footer": { "text": "Boss Alerts v2", "icon_url": "https://cdn.discordapp.com/icons/1/b.png" }, "timestamp": "2026-11-05T11:59:00Z",
            }],
            "components": [{ "type": 1, "components": [
                { "type": 2, "style": 5, "label": "Join", "url": "https://www.roblox.com/games/2753915549", "emoji": { "name": "🎮" } },
                { "type": 2, "style": 1, "label": "Remind me", "custom_id": "x" },
            ] }],
        }));
        let e = &all[0];
        assert_eq!(all.len(), 1);
        assert!(e["title"] == "Dough King" && e["author"]["name"] == "Boss Alerts" && is(&e["color"], 0xff8800 as f64), "{e}");
        assert!(e["picture"] == "https://images-ext-1.discordapp.net/external/t.png" && e["link"] == "https://example.com/boss", "{e}");
        assert_eq!(kinds(e), "md,md,fields,gallery,footer,buttons");
        let b = &e["blocks"];
        assert_eq!(b[0]["md"], "new boss!", "the ping line, without the ping");
        assert!(starts(&b[1]["md"], "**Spawned** in *Sea 3*\n- Island"), "{}", b[1]);
        let inline: Vec<bool> = b[2]["items"].as_array().unwrap().iter().map(|f| f["inline"] == true).collect();
        assert_eq!(inline, [true, true, false]);
        assert!(
            b[4]["md"] == "Boss Alerts v2" && is(&b[4]["at"], js::date_parse("2026-11-05T11:59:00Z")) && b[4]["icon"] == "https://cdn.discordapp.com/icons/1/b.png",
            "{}", b[4]
        );
        // A link opens; another bot's button only shows.
        assert!(b[5]["items"][0]["url"] == "https://www.roblox.com/games/2753915549" && b[5]["items"][0]["emoji"] == "🎮" && b[5]["items"][1]["url"].is_null(), "{}", b[5]);
        assert!(is(&e["until"], 4102444800000.0), "until, from a field's time: {}", e["until"]);
    }

    #[test]
    fn pictures_only_through_discord() {
        let away = &cards(json!({ "content": "x", "embeds": [{ "title": "A", "image": { "url": "https://evil.test/a.png" }, "thumbnail": { "url": "https://evil.test/b.png" } }] }))[0];
        assert!(away["picture"].is_null() && !kinds(away).contains("gallery"), "{away}");
    }

    #[test]
    fn embeds_with_one_link_make_one_gallery() {
        let picture = |i: i32| json!({ "url": format!("https://media.discordapp.net/a/{i}.png") });
        let grid = cards(json!({ "embeds": [
            { "url": "https://example.com/p", "title": "Fruits", "image": picture(1) },
            { "url": "https://example.com/p", "image": picture(2) }, { "url": "https://example.com/p", "image": picture(3) },
        ] }));
        let gallery = grid[0]["blocks"].as_array().unwrap().iter().find(|b| t_of(b) == "gallery").unwrap();
        assert!(grid.len() == 1 && gallery["items"].as_array().unwrap().len() == 3, "{grid:?}");
    }

    /// Discord's newer layout: a box with a section beside a picture, a gallery, a file, a line, a select menu.
    #[test]
    fn a_box_of_discords_newer_layout() {
        let all = cards(json!({
            "flags": 1 << 15, "author": { "id": "123456789012", "name": "SpawnBot", "avatar": "a_0123456789abcdef0123456789abcdef" },
            "attachments": [{ "name": "map.txt", "url": "https://cdn.discordapp.com/attachments/1/2/map.txt", "size": 2048, "type": "text/plain" }],
            "components": [{ "type": 17, "accent_color": 0x3388ff, "spoiler": true, "components": [
                { "type": 10, "content": "## Mirage Island\nSpawned <t:1762340000:R>" },
                { "type": 9, "components": [{ "type": 10, "content": "**Server** EU-West" }], "accessory": { "type": 11, "media": { "url": PIC, "proxy_url": PIC } } },
                { "type": 9, "components": [{ "type": 10, "content": "Join fast" }], "accessory": { "type": 2, "style": 5, "label": "Open", "url": "https://example.com/j" } },
                { "type": 14, "divider": true, "spacing": 2 },
                { "type": 12, "items": [
                    { "media": { "url": PIC, "proxy_url": PIC }, "description": "the island", "spoiler": true },
                    { "media": { "url": "https://cdn.discordapp.com/attachments/1/2/clip.mp4", "content_type": "video/mp4" } },
                ] },
                { "type": 13, "file": { "url": "attachment://map.txt" } },
                { "type": 1, "components": [{ "type": 3, "placeholder": "Pick a server", "custom_id": "s" }] },
            ] }],
        }));
        let c = &all[0];
        assert!(all.len() == 1 && is(&c["color"], 0x3388ff as f64) && c["spoiler"] == true, "{c}");
        assert_eq!(kinds(c), "md,section,section,sep,gallery,file,buttons");
        let b = &c["blocks"];
        assert!(c["title"] == "Mirage Island" && b[0]["md"] == "Spawned <t:1762340000:R>", "its first line, a Discord heading, is the title: {c}");
        assert!(b[1]["thumb"] == PIC && b[1]["md"] == "**Server** EU-West", "{}", b[1]);
        assert!(b[2]["button"]["url"] == "https://example.com/j" && b[2]["button"]["label"] == "Open", "{}", b[2]);
        assert!(js::truthy(&b[3]["line"]) && js::truthy(&b[3]["big"]), "{}", b[3]);
        assert!(b[4]["items"][0]["alt"] == "the island" && b[4]["items"][0]["spoiler"] == true && b[4]["items"][1]["video"] == true, "{}", b[4]);
        assert!(b[5]["name"] == "map.txt" && is(&b[5]["size"], 2048.0), "{}", b[5]);
        assert!(b[6]["items"][0]["menu"] == true && b[6]["items"][0]["label"] == "Pick a server", "{}", b[6]);
        assert_eq!(c["author"]["icon"], "https://cdn.discordapp.com/avatars/123456789012/a_0123456789abcdef0123456789abcdef.webp?size=64");
    }

    #[test]
    fn a_plain_message_with_pictures_a_file_a_sticker_and_a_poll() {
        let all = cards(json!({
            "content": "Full moon tonight 🌕\nGet ready", "author": { "name": "MoonBot" },
            "attachments": [
                { "name": "moon.png", "url": "https://cdn.discordapp.com/attachments/1/2/moon.png", "proxy": "https://media.discordapp.net/attachments/1/2/moon.png", "type": "image/png", "w": 512, "h": 512 },
                { "name": "SPOILER_x.png", "url": "https://cdn.discordapp.com/attachments/1/2/SPOILER_x.png", "type": "image/png" },
                { "name": "log.zip", "url": "https://cdn.discordapp.com/attachments/1/2/log.zip", "type": "application/zip", "size": 10_000_000 },
            ],
            "stickers": [{ "id": "749054660769218631", "name": "Wave", "format": 1 }, { "id": "749054660769218632", "name": "Lottie", "format": 3 }],
            "poll": {
                "question": { "text": "Which fruit?" },
                "answers": [{ "answer_id": 1, "poll_media": { "text": "Kitsune", "emoji": { "name": "🦊" } } }, { "answer_id": 2, "poll_media": { "text": "Dragon" } }],
                "expiry": "2026-11-06T12:00:00Z", "results": { "is_finalized": false, "answer_counts": [{ "id": 1, "count": 7 }] },
            },
        }));
        let (p, b) = (&all[0], &all[0]["blocks"]);
        assert!(p["title"] == "Full moon tonight 🌕" && b[0]["md"] == "Get ready", "first line as title, the rest as text: {p}");
        assert_eq!(kinds(p), "md,gallery,file,sticker,poll", "one sticker: a Lottie one is left out");
        assert!(b[1]["items"][0]["url"] == "https://media.discordapp.net/attachments/1/2/moon.png" && b[1]["items"][1]["spoiler"] == true, "{}", b[1]);
        assert_eq!(b[3]["url"], "https://media.discordapp.net/stickers/749054660769218631.webp?size=160");
        let a = &b[4]["answers"];
        assert!(b[4]["q"] == "Which fruit?" && is(&a[0]["votes"], 7.0) && a[0]["emoji"] == "🦊" && is(&a[1]["votes"], 0.0), "{}", b[4]);
    }

    #[test]
    fn a_stock_box_is_split_at_its_headings() {
        let stock = cards(json!({ "flags": 1 << 15, "components": [{ "type": 17, "components": [{
            "type": 10,
            "content": "**Normal Stock:**\n<:flame:123456789012> **Flame • <:money:223456789012>`250,000`**\n**Mirage Stock:**\n🍌 **Banana • `1,000`**\nChanges <t:4102444800:R>",
        }] }] }));
        assert_eq!(stock.len(), 2, "{stock:?}");
        assert!(stock[0]["title"] == "Normal Stock" && kinds(&stock[0]) == "fields" && stock[0]["blocks"][0]["items"][0]["inline"] == true, "{}", stock[0]);
        assert!(stock[1]["title"] == "Mirage Stock" && kinds(&stock[1]) == "fields,md" && is(&stock[1]["until"], 4102444800000.0), "{}", stock[1]);
    }

    #[test]
    fn a_kind_not_known_yet_keeps_its_words() {
        let later = cards(json!({ "flags": 1 << 15, "components": [{ "type": 99, "content": "A new kind of thing" }] }));
        assert_eq!(later[0]["title"], "A new kind of thing");
    }
}
