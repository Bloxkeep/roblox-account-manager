// Prices of a game's items (Game news › Values in the app): read by the bot from a values website once a day and sent to
// the apps with the games (worker.rs feeds_now, then { t: 'prices' } when they change). The apps never call the website:
// one read a day here, whatever the number of apps. Pictures go through the bot (/prices/img), so the apps load nothing
// from the website's picture host. A game's prices show while that game is shown in Bloxkeep (/feed show).
use crate::js::{self, err, R};
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

pub const PRICES_EVERY: f64 = 24.0 * 3600_000.0;
pub const PRICES_RETRY: f64 = 60.0 * 60_000.0;
const PAGES_MAX: usize = 20;
const ITEMS_MAX: usize = 400;
const UA: &str = "Bloxkeep-bot/1.0 (+https://bloxkeep.github.io/roblox-account-manager)";

pub struct PriceSource {
    pub game: &'static str,
    pub title: &'static str,
    pub place: Option<f64>,
    pub name: &'static str,
    pub site: &'static str,
    pub api: &'static str,
}

/**
 * Where each game's prices come from. bloxfruitsvalues.com: the list its own pages load (24 items a page). Prices from
 * there are theirs: the app names and links the site under the list.
 */
pub const PRICE_SOURCES: &[PriceSource] = &[PriceSource {
    game: "blox-fruits",
    title: "Blox Fruits",
    place: Some(2753915549.0),
    name: "bloxfruitsvalues.com",
    site: "https://bloxfruitsvalues.com",
    api: "https://bloxfruitsvalues.com/api/v1/items/bloxfruits/all",
}];

fn num(v: &Value) -> Value {
    match v.as_f64() {
        Some(x) if x.is_finite() && x > 0.0 => js::n(x),
        _ => Value::Null,
    }
}

fn str_n(v: &Value, n: usize) -> Option<String> {
    let s = v.as_str()?;
    if js::trim(s).is_empty() || s == "N/A" {
        return None;
    }
    Some(js::cut(js::trim(s), n))
}

fn str_v(v: &Value) -> Value {
    str_n(v, 40).map(Value::String).unwrap_or(Value::Null)
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

/** Date.parse(text) || null */
fn date_parse(text: &str) -> Value {
    let t = js_sys::Date::parse(text);
    if t.is_nan() || t == 0.0 { Value::Null } else { js::n(t) }
}

/** An item as the apps get it: its name, kind, picture, values, demand (of 10), trend, prices in Beli and Robux, its page. */
pub fn price_item(i: &Value, site: Option<&str>) -> Option<Value> {
    if !i.is_object() {
        return None;
    }
    let name = str_n(js::get(i, "name"), 80)?;
    let m = match js::get(i, "metadata") {
        v @ Value::Object(_) => v.clone(),
        _ => Value::Object(Default::default()),
    };
    let image = match js::get(i, "image") { Value::Null => String::new(), v => js::string(v) };
    let pics: Vec<String> = image.split(',').map(|s| js::trim(s).to_string()).collect();
    // The picture host's copy first (made to be linked to), else the site's own.
    static HOST: OnceLock<Regex> = OnceLock::new();
    static OWN: OnceLock<Regex> = OnceLock::new();
    let host = re(&HOST, r"(?i-u)^https://i\.postimg\.cc/[\w-]{1,40}/[\w.%()-]{1,120}\.(png|jpe?g|webp|gif)$");
    let own = re(&OWN, r"^https://bloxfruitsvalues\.com/api/bloxfruits/item-image/[0-9]{1,6}$");
    let img = pics.iter().find(|u| host.is_match(u)).or_else(|| pics.iter().find(|u| own.is_match(u))).cloned();
    let category = str_n(js::get(i, "category"), 40).unwrap_or_else(|| "Other".into());
    let id = match (js::get(i, "itemId"), js::get(i, "id")) {
        (Value::Null, Value::Null) => name.clone(),
        (Value::Null, v) => js::string(v),
        (v, _) => js::string(v),
    };
    let updated = match js::get(i, "updatedAt") { Value::Null => String::new(), v => js::string(v) };
    static SPACES: OnceLock<Regex> = OnceLock::new();
    let spaces = re(&SPACES, &format!("[{}]+", js::S));
    let page = |s: &str| js::encode_uri_component(&spaces.replace_all(&s.to_lowercase(), "-"));
    let rarity = match str_v(js::get(&m, "tier")) { Value::Null => str_v(js::get(i, "rarity")), v => v };
    Some(js::obj(vec![
        ("id", Value::String(js::cut(&id, 60))),
        ("name", Value::String(name.clone())),
        ("category", Value::String(category.clone())),
        ("rarity", rarity),
        ("type", str_v(js::get(&m, "fruitType"))),
        ("img", img.map(Value::String).unwrap_or(Value::Null)),
        ("value", num(js::get(&m, "regValue"))),
        ("perm", num(js::get(&m, "permValue"))),
        ("demand", num(js::get(&m, "regDemand"))),
        ("permDemand", num(js::get(&m, "permDemand"))),
        ("trend", str_v(js::get(&m, "regTrend"))),
        ("permTrend", str_v(js::get(&m, "permTrend"))),
        ("beli", num(js::get(&m, "beliPrice"))),
        ("robux", num(js::get(&m, "robuxPrice"))),
        ("bestFor", str_v(js::get(&m, "bestUsedFor"))),
        ("updated", date_parse(&updated)),
        // The site's page for it: its kind and name, lower case, spaces as dashes ("limiteds/vibe-(frame-break)").
        ("url", match site {
            Some(site) if !site.is_empty() => Value::String(format!("{site}/values/{}/{}", page(&category), page(&name))),
            _ => Value::Null,
        }),
    ]))
}

/** Every item of a source, page by page. Errs when the site can't be read (the last list then stays). */
pub async fn read_prices(source: &PriceSource, api_url: &str) -> R<Vec<Value>> {
    let mut items: Vec<Value> = Vec::new();
    for page in 1..=PAGES_MAX {
        let mut res = js::get_url(&format!("{api_url}?page={page}&limit=24"), &[("User-Agent", UA), ("Accept", "application/json")]).await?;
        if !(200..300).contains(&res.status_code()) {
            return Err(err(format!("HTTP {}", res.status_code())));
        }
        let d = match js::json(&mut res).await {
            Ok(d) => d,
            Err(e) => return Err(e),
        };
        let Some(list) = js::get(&d, "items").as_array() else { return Err(err("no items in the answer")) };
        items.extend(list.iter().filter_map(|i| price_item(i, Some(source.site))));
        if !js::truthy(js::get(js::get(&d, "pagination"), "hasMore")) || items.len() >= ITEMS_MAX {
            break;
        }
    }
    if items.is_empty() {
        return Err(err("no items"));
    }
    // One of each (a page read while the list moved can repeat one): new Map(items.map(i => [i.id, i])).values().
    let mut order: Vec<String> = Vec::new();
    let mut by: std::collections::HashMap<String, Value> = Default::default();
    for i in items {
        let id = js::string(js::get(&i, "id"));
        if !by.contains_key(&id) {
            order.push(id.clone());
        }
        by.insert(id, i);
    }
    Ok(order.into_iter().filter_map(|id| by.remove(&id)).take(ITEMS_MAX).collect())
}

impl PriceSource {
    /** The source as the JavaScript object it was (its keys in that order). */
    pub fn value(&self) -> serde_json::Value {
        crate::js::obj(vec![
            ("game", self.game.into()),
            ("title", self.title.into()),
            ("place", self.place.map(crate::js::n).unwrap_or(serde_json::Value::Null)),
            ("name", self.name.into()),
            ("site", self.site.into()),
            ("api", self.api.into()),
        ])
    }
}
