// Pictures inside a card's words (/pc stats): the app writes {{i:KEY}} where a picture goes and gives each KEY's
// address (a game's own icon for a number, on Roblox's picture server) or none (one of Bloxkeep's icons, STAT_ICONS
// b<name>). Discord shows pictures inside words only as emojis, so each becomes one of the bot's own emojis (an
// application emoji: 2000 at most, usable everywhere), made once and kept.
use crate::js;
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::OnceLock;

// Emojis kept at most (Discord allows 2000 an application): past it the least used lately go.
pub const MAX_EMOJIS: f64 = 1900.0;
// Made in one card at most (each is a picture fetched and sent to Discord): the rest wait for the next card.
pub const MAKE_AT_ONCE: usize = 8;
pub const MAX_PICTURE: usize = 256 * 1024;

fn token() -> &'static Regex {
    static T: OnceLock<Regex> = OnceLock::new();
    T.get_or_init(|| Regex::new(r"\{\{i:([A-Za-z0-9_]{1,28})\}\}").unwrap())
}

/** Bloxkeep's own icons (stat-icons.js STAT_ICONS, written out as JSON by node). */
pub fn stat_icons() -> &'static serde_json::Map<String, Value> {
    static I: OnceLock<serde_json::Map<String, Value>> = OnceLock::new();
    I.get_or_init(|| serde_json::from_str(include_str!("../data/stat_icons.json")).unwrap())
}

/** Every text of a card's components (their places, to change them): texts(components). */
fn texts<'a>(components: &'a mut Value, out: &mut Vec<&'a mut Value>) {
    let Some(list) = components.as_array_mut() else { return };
    for c in list.iter_mut() {
        walk(c, out);
    }
}

/** One component: its words, then its components' words, then its accessory's (texts([c.accessory])). */
fn walk<'a>(c: &'a mut Value, out: &mut Vec<&'a mut Value>) {
    let is_text = js::get(c, "type").as_f64() == Some(10.0) && js::get(c, "content").is_string();
    let Value::Object(map) = c else { return };
    let (mut content, mut inner, mut accessory) = (None, None, None);
    for (k, v) in map.iter_mut() {
        match k.as_str() {
            "content" if is_text => content = Some(v),
            "components" => inner = Some(v),
            "accessory" => accessory = Some(v),
            _ => {}
        }
    }
    if let Some(v) = content {
        out.push(v);
    }
    if let Some(v) = inner {
        texts(v, out);
    }
    if let Some(v) = accessory {
        if js::truthy(v) {
            walk(v, out);
        }
    }
}

/** The KEYs a card's words ask pictures for. */
pub fn keys_in(components: &Value) -> Vec<String> {
    let mut copy = components.clone();
    let mut found = Vec::new();
    texts(&mut copy, &mut found);
    let mut keys: Vec<String> = Vec::new();
    for t in found {
        let s = t.as_str().unwrap_or("");
        for m in token().captures_iter(s) {
            let k = m[1].to_string();
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    keys
}

/** The card with each {{i:KEY}} made the emoji found for it, or taken out (with the space after it) when none. */
pub fn put_emojis(components: &mut Value, found: &HashMap<String, String>) {
    static WITH_SPACE: OnceLock<Regex> = OnceLock::new();
    let re = WITH_SPACE.get_or_init(|| Regex::new(r"\{\{i:([A-Za-z0-9_]{1,28})\}\} ?").unwrap());
    let mut list = Vec::new();
    texts(components, &mut list);
    for t in list {
        let s = t.as_str().unwrap_or("").to_string();
        let changed = re.replace_all(&s, |c: &regex::Captures| match found.get(&c[1]) {
            Some(e) if !e.is_empty() => format!("{e} "),
            _ => String::new(),
        });
        *t = Value::String(changed.into_owned());
    }
}

/** An emoji's name for a KEY (2 to 32 letters, digits or _). */
pub fn emoji_name(key: &str) -> String {
    js::cut(&format!("bk_{key}"), 32)
}

/** A picture's address the bot may fetch: https on Roblox's picture servers only (or the hosts EMOJI_HOSTS names). */
pub fn picture_ok(address: &str, hosts: &str) -> bool {
    let Ok(u) = web_sys::Url::new(address) else { return false };
    let host = u.hostname();
    (u.protocol() == "https:" || hosts != "rbxcdn.com") && hosts.split(',').any(|h| host == h || host.ends_with(&format!(".{h}")))
}

/** A KEY's picture as a data address Discord takes for an emoji: Bloxkeep's own, or fetched from its address. */
pub async fn picture_of(key: &str, address: Option<&str>, hosts: &str) -> Option<String> {
    if let Some(name) = key.strip_prefix('b') {
        return stat_icons().get(name).and_then(|v| v.as_str()).map(String::from);
    }
    let address = address.filter(|a| !a.is_empty())?;
    if !picture_ok(address, hosts) {
        return None;
    }
    let mut res = js::get_url(address, &[]).await.ok()?;
    if !(200..300).contains(&res.status_code()) {
        return None;
    }
    let bytes = res.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > MAX_PICTURE {
        return None;
    }
    let kind = match bytes[0] {
        0x89 => "image/png",
        0xff => "image/jpeg",
        0x47 => "image/gif",
        _ => "image/webp",
    };
    Some(format!("data:{kind};base64,{}", js::base64(&bytes)))
}
