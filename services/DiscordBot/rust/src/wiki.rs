// The Wiki tab in the app: each game's items (weapons, gear, bosses…) read by the bot once a day from the game's own
// fan wiki (MediaWiki's API on Fandom) and kept here, so the apps never call the wiki and a game is added here, without
// an app update. A page becomes an item: its name, the box of facts at its top (the infobox: damage, rarity, where to
// get it…), its first lines and its picture. Wiki text is CC BY-SA: the app names the wiki under every item, links its
// page and says the licence. Blox Fruits' price list (prices.rs) shows in the same tab.
use crate::js::{self, ci, err, obj, R};
use regex::Regex;
use serde_json::{json, Value};
use std::sync::OnceLock;

pub const WIKI_EVERY: f64 = 24.0 * 3600_000.0;
pub const WIKI_RETRY: f64 = 60.0 * 60_000.0;
/** Pages read in one go (MediaWiki gives a page's text for 50 pages at most), and requests at most per bot tick. */
const BATCH: usize = 50;
pub const WIKI_REQUESTS_PER_TICK: usize = 6;
pub const WIKI_ITEMS_MAX: usize = 1500;
const FIELDS_MAX: usize = 24;
const FIELD_MAX: usize = 500;
const LEAD_MAX: usize = 420;
const UA: &str = "Bloxkeep-bot/1.0 (+https://bloxkeep.github.io/roblox-account-manager)";

fn re(cell: &'static OnceLock<Regex>, pattern: impl FnOnce() -> String) -> &'static Regex {
    cell.get_or_init(|| Regex::new(&pattern()).unwrap())
}

/**
 * The games and the wiki categories read for each, in order: a page in two of them goes under the first. The names are
 * the wiki's own (and the game's: players know them in English).
 */
pub fn wiki_sources() -> Vec<Value> {
    vec![
        json!({
            "game": "deepwoken", "name": "Deepwoken", "place": 4111023553u64, "wiki": "https://deepwoken.fandom.com", "title": "Deepwoken Wiki",
            "cats": ["Weapons", "Equipment", "Enchantments", "Oaths", "Mantras", "Resonances", "Murmurs", "Enemies", "Items"],
        }),
        json!({
            "game": "pilgrammed", "name": "Pilgrammed", "place": 6735572261u64, "wiki": "https://pilgrammed-rblx.fandom.com", "title": "Pilgrammed Wiki",
            "cats": ["Weapons", "Accessories", "Armor", "Bosses", "Enemies", "Skills", "Techniques", "Materials", "Quests"],
        }),
    ]
}

/**
 * Games the Games tab shows to everyone, each with its wiki named here (every one opened and checked 2026-11-06: the
 * biggest wiki of the game on Fandom), so the app never has to look for one. Names as players say them; place is the
 * game's start place on Roblox, for its picture and colour. Added or taken out here, the apps have it within the hour,
 * no update.
 */
pub fn popular_games() -> Vec<Value> {
    const GAMES: [(&str, &str, u64, &str); 35] = [
        ("blox-fruits", "Blox Fruits", 2753915549, "https://blox-fruits.fandom.com"),
        ("shindo-life", "Shindo Life", 4616652839, "https://shindo-life-rell.fandom.com"),
        ("king-legacy", "King Legacy", 4520749081, "https://king-legacy-official.fandom.com"),
        ("grand-piece-online", "Grand Piece Online", 1730877806, "https://grand-piece-online.fandom.com"),
        ("fruit-battlegrounds", "Fruit Battlegrounds", 9224601490, "https://official-fruit-battlegrounds.fandom.com"),
        ("anime-adventures", "Anime Adventures", 8304191830, "https://animeadventures.fandom.com"),
        ("anime-vanguards", "Anime Vanguards", 16146832113, "https://animevanguards.fandom.com"),
        ("jujutsu-infinite", "Jujutsu Infinite", 10450270085, "https://jujutsuinfinite.fandom.com"),
        ("the-strongest-battlegrounds", "The Strongest Battlegrounds", 10449761463, "https://the-strongest-battlegrounds-rblx.fandom.com"),
        ("deepwoken", "Deepwoken", 4111023553, "https://deepwoken.fandom.com"),
        ("peroxide", "Peroxide", 9096881148, "https://peroxide-roblox.fandom.com"),
        ("pilgrammed", "Pilgrammed", 6735572261, "https://pilgrammed-rblx.fandom.com"),
        ("pet-simulator-99", "Pet Simulator 99", 8737899170, "https://pet-simulator.fandom.com"),
        ("grow-a-garden", "Grow a Garden", 126884695634066, "https://growagarden.fandom.com"),
        ("ride-a-pet", "Ride A Pet", 124216119978534, "https://ride-a-pet.fandom.com"), // checked 2026-11-06: universe 10035204815
        ("fisch", "Fisch", 16732694052, "https://fisch.fandom.com"),
        ("bee-swarm-simulator", "Bee Swarm Simulator", 1537690962, "https://bee-swarm-simulator.fandom.com"),
        ("bubble-gum-simulator-infinity", "Bubble Gum Simulator Infinity", 85896571713843, "https://bgs-infinity.fandom.com"),
        ("tap-simulator-reborn", "Tap Simulator REBORN", 72858262610964, "https://tap-simulator-reborn.fandom.com"), // checked 2026-11-07: universe 10629695169, the only wiki (small)
        ("sols-rng", "Sol's RNG", 15532962292, "https://sol-rng.fandom.com"),
        ("steal-a-brainrot", "Steal a Brainrot", 109983668079237, "https://stealabrainrot.fandom.com"),
        ("steal-an-egg", "Steal An Egg", 107778070777162, "https://stealanegg.fandom.com"), // checked 2026-11-08: universe 10563114921; the bigger of its two wikis (303 articles)
        ("99-nights-in-the-forest", "99 Nights in the Forest", 79546208627805, "https://99-nights-in-the-forest.fandom.com"),
        ("adopt-me", "Adopt Me!", 920587237, "https://adoptme.fandom.com"),
        ("dress-to-impress", "Dress to Impress", 15101393044, "https://dti-dress-to-impress.fandom.com"),
        ("royale-high", "Royale High", 735030788, "https://royale-high.fandom.com"),
        ("doors", "Doors", 6516141723, "https://doors-game.fandom.com"),
        ("forsaken", "Forsaken", 18687417158, "https://forsaken2024.fandom.com"),
        ("murder-mystery-2", "Murder Mystery 2", 142823291, "https://murder-mystery-2.fandom.com"),
        ("rivals", "Rivals", 17625359962, "https://robloxrivals.fandom.com"),
        ("blade-ball", "Blade Ball", 13772394625, "https://bladeball.fandom.com"),
        ("bedwars", "BedWars", 6872265039, "https://robloxbedwars.fandom.com"),
        ("arsenal", "Arsenal", 286090429, "https://robloxarsenal.fandom.com"),
        ("jailbreak", "Jailbreak", 606849621, "https://jailbreak.fandom.com"),
        ("toilet-tower-defense", "Toilet Tower Defense", 13775256536, "https://toilet-tower-defense-game.fandom.com"),
    ];
    GAMES.iter().map(|(game, name, place, wiki)| json!({ "game": game, "name": name, "place": place, "wiki": wiki })).collect()
}

/** Infobox lines that are about the page, not the item. */
fn skip(k: &str) -> bool {
    static SKIP: OnceLock<Regex> = OnceLock::new();
    re(&SKIP, || {
        let words = [
            ci("image") + "[0-9]*",
            ci("image") + "[sS]?",
            ci("caption") + "[0-9]*",
            ci("name"),
            ci("title"),
            ci("alloyed name"),
            ci("description"),
            ci("desc"),
            ci("quote"),
            ci("gallery"),
            ci("imagewidth"),
            ci("width"),
            ci("m.equip"),
            ci("ref"),
            ci("id"),
            ci("category"),
            ci("killmessage"),
            ci("music"),
            ci("gender"),
            ci("theme"),
        ];
        format!("^({})$", words.join("|"))
    })
    .is_match(k)
}

/** Wikis' short line names, said in full; what LABELS[name] gives in JavaScript, Object's own names included. */
fn labels(k: &str) -> Option<Value> {
    let full = match k {
        "hp" => "HP",
        "xp" | "exp" => "XP",
        "def" => "Defense",
        "dmg" => "Damage",
        "atk" => "Attack",
        "spd" => "Speed",
        "desc" => "Description",
        "reqs" | "req" => "Requirements",
        "mantratype" => "Mantra type",
        "ethercost" => "Ether cost",
        "dmgtype" => "Damage type",
        "dmgtaken" => "Damage taken",
        "poisebreakable" => "Poise breakable",
        "cd" => "Cooldown",
        "lvl" => "Level",
        // An object's inherited names: a function (null once in JSON), and __proto__ the object itself ({}).
        "constructor" | "__defineGetter__" | "__defineSetter__" | "hasOwnProperty" | "__lookupGetter__" | "__lookupSetter__" | "isPrototypeOf" | "propertyIsEnumerable" | "toString" | "valueOf"
        | "toLocaleString" => return Some(Value::Null),
        "__proto__" => return Some(json!({})),
        _ => return None,
    };
    Some(Value::String(full.into()))
}

/** The wiki's API address. */
pub fn api_of(source: &Value) -> String {
    format!("{}/api.php", js::string(js::get(source, "wiki")))
}

/** What readBatch gives: the items, and where the category goes on (None when it is done). */
pub struct Batch {
    pub items: Vec<Value>,
    pub next: Option<Value>,
}

/**
 * One request's worth of a category: up to 50 pages with their text and picture, and where the next one starts (None
 * when the category is done). Throws when the wiki can't be read.
 */
pub async fn read_batch(source: &Value, cat: &str, cont: Option<&Value>, api: Option<&str>) -> R<Batch> {
    let api = api.map(String::from).unwrap_or_else(|| api_of(source));
    let q = web_sys::UrlSearchParams::new().map_err(js::js_error)?;
    let batch = BATCH.to_string();
    let gcmtitle = format!("Category:{cat}");
    for (k, v) in [
        ("action", "query"),
        ("format", "json"),
        ("formatversion", "2"),
        ("generator", "categorymembers"),
        ("gcmtitle", gcmtitle.as_str()),
        ("gcmnamespace", "0"),
        ("gcmlimit", batch.as_str()),
        ("prop", "revisions|pageimages|info"),
        ("rvprop", "content"),
        ("rvslots", "main"),
        ("piprop", "thumbnail"),
        ("pithumbsize", "240"),
        ("inprop", "url"),
        ("redirects", "1"),
    ] {
        q.append(k, v);
    }
    match cont {
        Some(Value::Object(m)) => {
            for (k, v) in m {
                q.set(k, &js::string(v));
            }
        }
        Some(Value::Array(a)) => {
            for (i, v) in a.iter().enumerate() {
                q.set(&i.to_string(), &js::string(v));
            }
        }
        _ => {}
    }
    let mut res = js::get_url(&format!("{api}?{}", String::from(q.to_string())), &[("User-Agent", UA), ("Accept", "application/json")]).await?;
    if !(200..300).contains(&res.status_code()) {
        return Err(err(format!("HTTP {}", res.status_code())));
    }
    let d = js::json(&mut res).await?;
    let error = js::get(&d, "error");
    if js::truthy(error) {
        let why = [js::get(error, "info"), js::get(error, "code")].into_iter().find(|v| !v.is_null()).map(js::string).unwrap_or_else(|| "error".into());
        return Err(err(js::cut(&why, 120)));
    }
    let pages = js::get(js::get(&d, "query"), "pages").as_array().cloned().unwrap_or_default();
    let items = pages.iter().filter_map(|p| wiki_item(p, cat, source)).collect();
    // Revisions come for 50 pages at most: the same category goes on (gcmcontinue) once they all came (no rvcontinue).
    let next = match js::get(&d, "continue") {
        v @ (Value::Object(_) | Value::Array(_)) => Some(v.clone()),
        _ => None,
    };
    Ok(Batch { items, next })
}

fn s_or_null(v: &Value) -> Option<String> {
    v.as_str().map(String::from)
}

/** A page as an item, or None when it has no text (a missing page) or is a list of other pages. */
pub fn wiki_item(page: &Value, cat: &str, source: &Value) -> Option<Value> {
    static REDIRECT: OnceLock<Regex> = OnceLock::new();
    static DESC: OnceLock<Regex> = OnceLock::new();
    static EMPTY: OnceLock<Regex> = OnceLock::new();
    static IMG: OnceLock<Regex> = OnceLock::new();
    let main = js::get(js::get(js::get(page, "revisions").get(0).unwrap_or(&js::NULL), "slots"), "main");
    let text = match js::get(main, "content") {
        Value::Null => js::get(main, "*").clone(),
        v => v.clone(),
    };
    let name = js::get(page, "title").as_str().map(|t| js::trim(t).to_string()).unwrap_or_default();
    let text = text.as_str()?;
    if name.is_empty() || re(&REDIRECT, || format!("^{}", ci("#redirect"))).is_match(text) {
        return None;
    }
    let found = infobox(text);
    let mut fields: Vec<Value> = Vec::new();
    let mut about = String::new();
    for (k, v) in found.as_ref().map(|b| b.params.clone()).unwrap_or_default() {
        if re(&DESC, || format!("^{}({})?$", ci("desc"), ci("ription"))).is_match(&k) && about.is_empty() {
            about = clean(&v, true);
        }
        if skip(&k) || fields.len() >= FIELDS_MAX {
            continue;
        }
        let value = clean(&v, false);
        let empty = re(&EMPTY, || format!(r"^({}|{}|[nN]/?[aA]|{}|\?+|-|{})$", ci("tba"), ci("tbd"), ci("none"), ci("unknown")));
        if !value.is_empty() && !empty.is_match(&value) {
            fields.push(json!([label(&k), cut(&value, FIELD_MAX)]));
        }
    }
    let lead = match lead_of(text, found.as_ref()) {
        l if l.is_empty() => about,
        l => l,
    };
    if fields.is_empty() && lead.is_empty() {
        return None;
    }
    let thumb = js::get(js::get(page, "thumbnail"), "source");
    let wiki = js::string(js::get(source, "wiki"));
    let id = match js::get(page, "pageid") {
        Value::Null => name.clone(),
        v => js::string(v),
    };
    // A subpage ("Admin-Exclusive Content/Ardorblade") is called by its own name.
    let own = name.split('/').next_back().filter(|p| !p.is_empty()).unwrap_or(&name);
    let img = s_or_null(thumb).filter(|t| re(&IMG, || r"^https://static\.wikia\.nocookie\.net/".into()).is_match(t));
    let url = match js::get(page, "fullurl").as_str() {
        Some(u) if u.starts_with(&format!("{wiki}/")) => u.to_string(),
        _ => format!("{wiki}/wiki/{}", js::encode_uri_component(&name.replace(' ', "_"))),
    };
    Some(obj(vec![
        ("id", Value::String(id)),
        ("name", Value::String(js::cut(own, 100))),
        ("cat", Value::String(cat.into())),
        ("fields", Value::Array(fields)),
        ("lead", Value::String(cut(&lead, LEAD_MAX))),
        ("img", img.map(Value::String).unwrap_or(Value::Null)),
        ("url", Value::String(url)),
    ]))
}

/** Where `what` last stands in `s` (a list of UTF-16 units), as lastIndexOf counts; -1 when nowhere. */
fn last_index_of(s: &[u16], what: &str) -> isize {
    let w: Vec<u16> = what.encode_utf16().collect();
    if w.len() > s.len() {
        return -1;
    }
    (0..=s.len() - w.len()).rev().find(|&i| s[i..i + w.len()] == w[..]).map(|i| i as isize).unwrap_or(-1)
}

/** At most n characters, cut after a sentence or between words (…). */
fn cut(s: &str, n: usize) -> String {
    static TAIL: OnceLock<Regex> = OnceLock::new();
    if js::len16(s) <= n {
        return s.to_string();
    }
    let part = js::cut(s, n);
    let units: Vec<u16> = part.encode_utf16().collect();
    let stop = last_index_of(&units, ". ").max(last_index_of(&units, "\n"));
    if stop as f64 > n as f64 * 0.6 {
        js::trim(&js::slice(&part, 0, Some(stop + 1))).to_string()
    } else {
        format!("{}…", re(&TAIL, || format!("[{0}]+[^{0}]*$", js::S)).replace(&part, ""))
    }
}

/** "posture damage" → "Posture damage", "drop_rate" → "Drop rate", "hp" → "HP". */
fn label(k: &str) -> Value {
    static SPACES: OnceLock<Regex> = OnceLock::new();
    let s = k.replace('_', " ");
    let s = js::trim(&re(&SPACES, || format!("[{}]+", js::S)).replace_all(&s, " ")).to_string();
    // Every value LABELS can give is truthy (a name, a function, the object behind __proto__).
    if let Some(full) = labels(&s.to_lowercase()) {
        return full;
    }
    // s.charAt(0).toUpperCase() + s.slice(1): a first letter outside the BMP is half of a pair, which stays as it was.
    let mut chars = s.chars();
    let first = match chars.next() {
        Some(c) if (c as u32) < 0x10000 => c.to_uppercase().collect::<String>() + chars.as_str(),
        _ => s.clone(),
    };
    Value::String(js::cut(&first, 40))
}

/** A template on the page: its name, its text between the braces, where it starts and where it ends (after its }}). */
#[derive(Clone)]
pub struct Template {
    pub name: String,
    pub body: String,
    pub start: usize,
    pub end: usize,
    pub params: Vec<(String, String)>,
}

/** The first template on the page whose name says Infobox (else the first with three named lines): its lines in order. */
pub fn infobox(text: &str) -> Option<Template> {
    static INFOBOX: OnceLock<Regex> = OnceLock::new();
    let mut first: Option<Template> = None;
    for mut t in templates(text) {
        let named: Vec<(String, String)> = parse_params(&t.body).into_iter().filter(|(k, _)| !k.is_empty()).collect();
        if re(&INFOBOX, || ci("infobox")).is_match(&t.name) {
            t.params = named;
            return Some(t);
        }
        if first.is_none() && named.len() >= 3 {
            t.params = named;
            first = Some(t);
        }
    }
    first
}

/** The page's top-level templates ({{…}} not inside another), with where they start and end. */
fn templates(text: &str) -> Vec<Template> {
    let mut found = Vec::new();
    let mut i = 0;
    while let Some(at) = text[i..].find("{{").map(|a| a + i) {
        let Some(end) = match_end(text, at) else { break };
        let body = text[at + 2..end - 2].to_string();
        let name = js::trim(body.split('|').next().unwrap_or("")).to_string();
        found.push(Template { name, body, start: at, end, params: Vec::new() });
        i = end;
    }
    found
}

/** Where the {{ at i closes (just after its }}), or None. Every mark is one byte, so bytes count as JavaScript's units would. */
fn match_end(text: &str, i: usize) -> Option<usize> {
    let b = text.as_bytes();
    let mut depth = 0i64;
    let mut j = i;
    while j + 1 < b.len() {
        if b[j] == b'{' && b[j + 1] == b'{' {
            depth += 1;
            j += 1;
        } else if b[j] == b'}' && b[j + 1] == b'}' {
            depth -= 1;
            j += 1;
            if depth == 0 {
                return Some(j + 1);
            }
        }
        j += 1;
    }
    None
}

/** A template's lines: [name, value] (name '' for an unnamed one), split at | outside {{ }} and [[ ]]. */
fn parse_params(body: &str) -> Vec<(String, String)> {
    static MARKUP: OnceLock<Regex> = OnceLock::new();
    let b = body.as_bytes();
    let mut parts: Vec<Vec<u8>> = Vec::new();
    let (mut depth, mut link) = (0i64, 0i64);
    let mut cur: Vec<u8> = Vec::new();
    let mut j = 0;
    while j < b.len() {
        let two = &b[j..(j + 2).min(b.len())];
        let mark = match two {
            b"{{" => Some((&mut depth, 1)),
            b"}}" => Some((&mut depth, -1)),
            b"[[" => Some((&mut link, 1)),
            b"]]" => Some((&mut link, -1)),
            _ => None,
        };
        if let Some((count, by)) = mark {
            *count += by;
            cur.extend_from_slice(two);
            j += 2;
            continue;
        }
        if b[j] == b'|' && depth == 0 && link == 0 {
            parts.push(std::mem::take(&mut cur));
            j += 1;
            continue;
        }
        cur.push(b[j]);
        j += 1;
    }
    parts.push(cur);
    parts
        .into_iter()
        .skip(1)
        .map(|p| String::from_utf8(p).unwrap())
        .map(|p| {
            // A name has no markup before its "=" (a value can hold one: "[[a|b=c]]").
            match p.find('=') {
                Some(eq) if eq > 0 && !re(&MARKUP, || "[{\\[<]".into()).is_match(&p[..eq]) => (js::trim(&p[..eq]).to_string(), js::trim(&p[eq + 1..]).to_string()),
                _ => (String::new(), js::trim(&p).to_string()),
            }
        })
        .collect()
}

/** The words before the first heading under the infobox; else the first paragraph of the first heading. */
fn lead_of(text: &str, found: Option<&Template>) -> String {
    static HEADING: OnceLock<fancy_regex::Regex> = OnceLock::new();
    static GAP: OnceLock<Regex> = OnceLock::new();
    let rest = match found {
        Some(b) => format!("{}{}", &text[..b.start], &text[b.end..]),
        None => text.to_string(),
    };
    let heading = HEADING.get_or_init(|| js::re_m(&format!("{}==[^=]{}*?==[{}]*{}", js::BOL, js::DOT, js::S, js::EOL)));
    let blocks: Vec<&str> = heading.split(&rest).map(|p| p.unwrap()).collect();
    let gap = re(&GAP, || format!("\n[{}]*\n", js::S));
    for block in blocks.iter().take(if blocks.len() > 1 { 2 } else { 1 }) {
        if let Some(p) = gap.split(block).map(|p| clean(p, true)).find(|p| js::len16(p) > 25) {
            return p;
        }
    }
    String::new()
}

/**
 * Wiki markup as plain text: links as their words, files, galleries, references and tables gone, a small template as
 * its last unnamed value ({{cl|alloyed|75}} → 75), list items on their own lines. In prose (prose) a template standing
 * alone on its line is dropped (a box drawn there, not words).
 */
pub fn clean(s: &str, prose: bool) -> String {
    static COMMENT: OnceLock<Regex> = OnceLock::new();
    static MAGIC: OnceLock<Regex> = OnceLock::new();
    static GALLERY: OnceLock<Regex> = OnceLock::new();
    static REF_ALONE: OnceLock<Regex> = OnceLock::new();
    static REF: OnceLock<Regex> = OnceLock::new();
    static TABLE: OnceLock<Regex> = OnceLock::new();
    static BR: OnceLock<Regex> = OnceLock::new();
    static BOX_LINE: OnceLock<fancy_regex::Regex> = OnceLock::new();
    static ANY_TEMPLATE: OnceLock<Regex> = OnceLock::new();
    static INNER: OnceLock<Regex> = OnceLock::new();
    static BRACES: OnceLock<Regex> = OnceLock::new();
    static FILE: OnceLock<Regex> = OnceLock::new();
    static PIPED: OnceLock<Regex> = OnceLock::new();
    static LINK: OnceLock<Regex> = OnceLock::new();
    static OUT_NAMED: OnceLock<Regex> = OnceLock::new();
    static OUT: OnceLock<Regex> = OnceLock::new();
    static BOLD: OnceLock<Regex> = OnceLock::new();
    static TAG: OnceLock<Regex> = OnceLock::new();
    static LIST: OnceLock<Regex> = OnceLock::new();
    static BULLET: OnceLock<Regex> = OnceLock::new();
    static TABS: OnceLock<Regex> = OnceLock::new();
    static BEFORE_MARK: OnceLock<Regex> = OnceLock::new();
    let mut t = re(&COMMENT, || "(?s)<!--.*?-->".into()).replace_all(s, "").into_owned();
    t = re(&MAGIC, || "__[A-Z]+__".into()).replace_all(&t, "").into_owned();
    t = re(&GALLERY, || format!("{}(?s:.*?){}", ci("<gallery"), ci("</gallery>"))).replace_all(&t, "").into_owned();
    t = re(&REF_ALONE, || format!("{}[^>]*/>", ci("<ref"))).replace_all(&t, "").into_owned();
    t = re(&REF, || format!("{}(?s:.*?){}", ci("<ref"), ci("</ref>"))).replace_all(&t, "").into_owned();
    t = re(&TABLE, || r"(?s)\{\|.*?\|\}".into()).replace_all(&t, "").into_owned();
    t = re(&BR, || format!("{}[{}]*/?>", ci("<br"), js::S)).replace_all(&t, "\n").into_owned();
    if prose {
        let box_line = BOX_LINE.get_or_init(|| js::re_m(&format!(r"{0}[{1}]*\{{\{{[^\n]*\}}\}}[{1}]*{2}", js::BOL, js::S, js::EOL)));
        t = box_line.replace_all(&t, "").into_owned();
    }
    // Templates, innermost first.
    let mut n = 0;
    while n < 50 && re(&ANY_TEMPLATE, || r"\{\{".into()).is_match(&t) {
        let next = re(&INNER, || r"\{\{([^{}]*)\}\}".into())
            .replace_all(&t, |c: &regex::Captures| {
                let parts: Vec<String> = parse_params(&c[1]).into_iter().filter(|(k, _)| k.is_empty()).map(|(_, v)| v).filter(|v| !v.is_empty()).collect();
                parts.last().cloned().unwrap_or_default()
            })
            .into_owned();
        if next == t {
            break;
        }
        t = next;
        n += 1;
    }
    t = re(&BRACES, || r"\{\{|\}\}".into()).replace_all(&t, "").into_owned();
    t = re(&FILE, || format!(r"\[\[(?:{}|{}|{}|{}):[^\]]*\]\]", ci("File"), ci("Image"), ci("Category"), ci("Datei"))).replace_all(&t, "").into_owned();
    t = re(&PIPED, || r"\[\[[^\]|]*\|([^\]]*)\]\]".into()).replace_all(&t, "$1").into_owned();
    t = re(&LINK, || r"\[\[([^\]]*)\]\]".into()).replace_all(&t, "$1").into_owned();
    t = re(&OUT_NAMED, || format!(r"\[https?://[^{0}\]]+[{0}]+([^\]]+)\]", js::S)).replace_all(&t, "$1").into_owned();
    t = re(&OUT, || r"\[https?://[^\]]+\]".into()).replace_all(&t, "").into_owned();
    t = re(&BOLD, || "'''?".into()).replace_all(&t, "").into_owned();
    t = re(&TAG, || "<[^>]+>".into()).replace_all(&t, "").into_owned();
    t = t.replace("&nbsp;", " ").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"");
    let lines: Vec<String> = t
        .split('\n')
        .map(|l| {
            let l = re(&LIST, || format!("^[*#:;]+[{}]*", js::S)).replace(l, |c: &regex::Captures| if re(&BULLET, || "[*#]".into()).is_match(&c[0]) { "• ".to_string() } else { String::new() });
            js::trim(&re(&TABS, || "[ \t]+".into()).replace_all(&l, " ")).to_string()
        })
        .filter(|l| !l.is_empty() && l != "•")
        .collect();
    let joined = lines.join(if prose { " " } else { "\n" });
    js::trim(&re(&BEFORE_MARK, || format!("[{}]+([,.;:])", js::S)).replace_all(&joined, "$1")).to_string()
}

/** Every category of a source, read whole (for tools and checks; the bot reads a few requests per tick). */
pub async fn read_all(source: &Value, api: Option<&str>) -> R<Vec<Value>> {
    let api = api.map(String::from).unwrap_or_else(|| api_of(source));
    let mut seen: Vec<Value> = Vec::new();
    let mut ids: std::collections::HashSet<String> = Default::default();
    for cat in js::get(source, "cats").as_array().cloned().unwrap_or_default() {
        let cat = js::string(&cat);
        let mut cont: Option<Value> = None;
        for _ in 0..40 {
            let Batch { items, next } = read_batch(source, &cat, cont.as_ref(), Some(&api)).await?;
            for i in items {
                let id = js::string(js::get(&i, "id"));
                if ids.insert(id) {
                    seen.push(i);
                }
            }
            match next {
                None => break,
                n => cont = n,
            }
        }
    }
    seen.truncate(WIKI_ITEMS_MAX);
    Ok(seen)
}
