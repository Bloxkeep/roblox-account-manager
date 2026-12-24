// /error: what a Roblox error code means for someone running several accounts, what Bloxkeep does when a window
// gets it, and what the person can do. The codes people ask about most are written out (data/errors.json); any other code of Roblox's list answers with Roblox's own name for it
// (data/error_names.json, from the app's table). What Bloxkeep is said to do is what the app does
// (ui-gpui/src/core/app/rejoin.rs, roblox_codes.rs): change both together.
use crate::js::{self, obj};
use crate::texts::{COLOR_GREEN, COLOR_GREY, COLOR_RED, COLOR_YELLOW, LOGO, SITE};
use serde_json::{Map, Value};
use std::sync::OnceLock;

struct Table {
    known: Map<String, Value>,
    same: Map<String, Value>,
    w: Map<String, Value>,
    asked: Vec<f64>,
    names: Map<String, Value>,
}

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| {
        let e: Value = serde_json::from_str(include_str!("../data/errors.json")).unwrap();
        let names: Value = serde_json::from_str(include_str!("../data/error_names.json")).unwrap();
        Table {
            known: e["known"].as_object().unwrap().clone(),
            same: e["same"].as_object().unwrap().clone(),
            w: e["w"].as_object().unwrap().clone(),
            asked: e["asked"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect(),
            names: names.as_object().unwrap().clone(),
        }
    })
}

// How each written-out code ends for the person: Bloxkeep brings the account back by itself (green), it waits or it
// depends (yellow), or the person has to do something first (red). The embed's colour says it before any words.
const BACK: [f64; 7] = [256.0, 277.0, 278.0, 279.0, 288.0, 292.0, 529.0];
const YOURS: [f64; 7] = [264.0, 268.0, 280.0, 401.0, 403.0, 524.0, 600.0];
fn tone(n: Option<f64>) -> i64 {
    match n {
        Some(n) if BACK.contains(&n) => COLOR_GREEN,
        Some(n) if YOURS.contains(&n) => COLOR_RED,
        _ => COLOR_YELLOW,
    }
}

/** obj[n] for a number n (NaN and others are keys no table has). */
fn key(n: f64) -> String {
    js::num_str(n)
}

/** SAME[n] */
fn same_of(n: f64) -> Option<f64> {
    table().same.get(&key(n)).and_then(|v| v.as_f64())
}

/** KNOWN[n] ?? KNOWN[SAME[n]] */
fn known_of(n: f64) -> Option<&'static Value> {
    let t = table();
    t.known.get(&key(n)).or_else(|| same_of(n).and_then(|s| t.known.get(&key(s))))
}

/** W[l] ?? W.en */
fn words(l: &str) -> &'static Value {
    let t = table();
    t.w.get(l).unwrap_or(&t.w["en"])
}

fn w(l: &str, k: &str) -> String {
    js::string(&words(l)[k])
}

/** known[l] ?? known.en */
fn in_lang<'a>(known: &'a Value, l: &str) -> &'a Value {
    match known.get(l) {
        Some(v) if !v.is_null() => v,
        _ => &known["en"],
    }
}

/** The number in what was typed or picked ("277", "277 · Connection lost"), or NaN. */
fn code_of(v: &Value) -> f64 {
    let s = if v.is_null() { String::new() } else { js::string(v) };
    js::parse_int(js::trim(&s))
}

/** A code's short meaning in language `l`: written out, the same as one written out, or Roblox's name in Bloxkeep's words. */
fn meaning(l: &str, n: f64) -> Option<String> {
    if let Some(known) = known_of(n) {
        return Some(js::string(&in_lang(known, l)[0]));
    }
    let words = table().names.get(&key(n)).and_then(|v| v.get(1)).and_then(|v| v.as_str())?;
    if words.is_empty() {
        return None;
    }
    let first = js::slice(words, 0, Some(1)).to_uppercase();
    Some(format!("{first}{}", js::slice(words, 1, None)))
}

/** The answer to /error for a code, in language `l` ('en' or 'vi'): one embed. The code leads, small (the author
 *  line), its meaning is the title, then what happened, what Bloxkeep does and what to do; Roblox's own name for it
 *  and the codes that mean the same go in the footer. */
pub fn error_embed(l: &str, code: &Value) -> Value {
    let t = table();
    let n = code_of(code);
    let known = known_of(n);
    let name = t.names.get(&key(n)).and_then(|v| v.get(0)).filter(|v| js::truthy(v)).map(js::string);
    // (The codes that mean the same: the written-out one and every code sent to it, but this one.)
    let base = if t.known.contains_key(&key(n)) { Some(n) } else { same_of(n) };
    let mut twins: Vec<f64> = if known.is_some() {
        let base = base.unwrap();
        let mut all = vec![base];
        all.extend(js::keys(&t.same).into_iter().map(|c| js::number_of(c)).filter(|c| same_of(*c) == Some(base)));
        all.into_iter().filter(|c| *c != n).collect()
    } else {
        vec![]
    };
    twins.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut foot: Vec<String> = Vec::new();
    if let Some(name) = &name {
        foot.push(format!("Roblox: {name}"));
    }
    if !twins.is_empty() {
        foot.push(format!("{} {}", w(l, "also"), twins.iter().map(|c| js::num_str(*c)).collect::<Vec<_>>().join(", ")));
    }
    let footer = foot.join("  ·  ");
    let mut head = obj(vec![("author", obj(vec![
        ("name", Value::String(format!("{} {}", w(l, "error"), if n.is_finite() { js::num_str(n) } else { "?".into() }))),
        ("icon_url", Value::String(LOGO.into())),
    ]))]);
    if !footer.is_empty() {
        head["footer"] = obj(vec![("text", Value::String(footer))]);
    }
    let mut out = head;
    if let Some(known) = known {
        let k = in_lang(known, l);
        let todo: Vec<String> = k[3].as_array().map(|a| a.iter().map(js::string).collect()).unwrap_or_default();
        let many = todo.len() > 1;
        out["color"] = Value::from(tone(base));
        out["title"] = k[0].clone();
        out["description"] = k[1].clone();
        out["fields"] = Value::Array(vec![
            obj(vec![("name", Value::String(w(l, "what"))), ("value", k[2].clone())]),
            obj(vec![("name", Value::String(w(l, "todo"))), ("value", Value::String(todo.iter().map(|t| if many { format!("• {t}") } else { t.clone() }).collect::<Vec<_>>().join("\n")))]),
        ]);
        return out;
    }
    out["color"] = Value::from(COLOR_GREY);
    if name.is_some() {
        out["title"] = meaning(l, n).map(Value::String).unwrap_or(Value::Null);
        out["description"] = Value::String(w(l, "other"));
    } else {
        out["title"] = Value::String(w(l, "unknown"));
        out["description"] = Value::String(w(l, "unknownTodo"));
    }
    out["fields"] = Value::Array(vec![]);
    out
}

/** The whole reply: the embed and the guide's button under it. */
pub fn error_message(l: &str, code: &Value) -> Value {
    obj(vec![
        ("embeds", Value::Array(vec![error_embed(l, code)])),
        ("components", Value::Array(vec![obj(vec![
            ("type", Value::from(1)),
            ("components", Value::Array(vec![obj(vec![
                ("type", Value::from(2)),
                ("style", Value::from(5)),
                ("label", Value::String(w(l, "guide"))),
                ("url", Value::String(SITE.into())),
            ])])),
        ])])),
    ])
}

/** String(t).normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/đ/g, 'd').toLowerCase() */
pub fn fold(t: &str) -> String {
    let nfd = js::normalize(t, "NFD");
    nfd.chars().filter(|c| !('\u{0300}'..='\u{036f}').contains(c)).collect::<String>().replace('đ', "d").to_lowercase()
}

/** What to suggest while someone types the code: "277 · Connection lost". A number finds the codes that start with
 *  it; words find the codes whose meaning or Roblox name has them ("kick", "mất kết nối", "Timeout"). Nothing typed:
 *  the codes people ask about most. */
pub fn error_choices(l: &str, typed: &Value) -> Value {
    let t_ = table();
    let typed = if typed.is_null() { String::new() } else { js::string(typed) };
    let t = fold(js::trim(&typed));
    let mut all: Vec<f64> = Vec::new();
    let keys = |m: &Map<String, Value>| js::keys(m).into_iter().map(|k| js::number_of(k)).collect::<Vec<f64>>();
    for n in t_.asked.iter().copied().chain(keys(&t_.known)).chain(keys(&t_.same)).chain(keys(&t_.names)) {
        if !all.contains(&n) {
            all.push(n);
        }
    }
    let line = |n: f64| js::cut(&format!("{} · {}", js::num_str(n), meaning(l, n).unwrap_or_default()), 100);
    let hits: Vec<f64> = if t.is_empty() {
        t_.asked.clone()
    } else if t.bytes().all(|b| b.is_ascii_digit()) {
        let mut h: Vec<f64> = all.iter().copied().filter(|n| js::num_str(*n).starts_with(&t)).collect();
        let asked = |n: f64| t_.asked.contains(&n) as i32;
        h.sort_by(|a, b| {
            let first = if js::num_str(*a) == t { -1 } else if js::num_str(*b) == t { 1 } else { 0 };
            let order = if first != 0 { first } else if asked(*b) - asked(*a) != 0 { asked(*b) - asked(*a) } else if a < b { -1 } else if a > b { 1 } else { 0 };
            order.cmp(&0)
        });
        h
    } else {
        let spaced: String = t.split(js::js_space).collect();
        all.iter().copied().filter(|n| {
            let name = t_.names.get(&key(*n)).and_then(|v| v.get(0)).map(|v| if v.is_null() { String::new() } else { js::string(v) }).unwrap_or_default();
            fold(&line(*n)).contains(&t) || fold(&name).contains(&spaced)
        }).collect()
    };
    let choices: Vec<Value> = hits.into_iter().filter(|n| meaning(l, *n).map(|m| !m.is_empty()).unwrap_or(false)).take(25)
        .map(|n| obj(vec![("name", Value::String(line(n))), ("value", Value::String(js::num_str(n)))])).collect();
    obj(vec![("type", Value::from(8)), ("data", obj(vec![("choices", Value::Array(choices))]))])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn text(v: &Value) -> &str {
        v.as_str().unwrap_or_default()
    }

    /// The other-device errors describe the app's own rejoining: it waits for the other session to leave, for a global
    /// account with Auto-rejoin on.
    #[test]
    fn the_other_device_errors_say_when_bloxkeep_waits() {
        for code in [273, 276] {
            for (l, wanted) in [
                ("en", ["waits while the other device plays", "global Roblox account with Auto-rejoin on", "no longer in a game"]),
                ("vi", ["chờ khi thiết bị kia còn chơi", "Roblox quốc tế đã bật Tự vào lại", "không còn ở trong game"]),
            ] {
                let answer = error_embed(l, &json!(code));
                assert!(text(&answer["author"]["name"]).contains(&code.to_string()), "{answer}");
                for w in wanted {
                    assert!(text(&answer["fields"][0]["value"]).contains(w), "{code} {l}: {w}: {answer}");
                }
                assert!(text(&answer["fields"][1]["value"]).contains("Roblox VNG"), "{answer}");
            }
        }
    }

    fn choices(l: &str, typed: &str) -> Vec<Value> {
        error_choices(l, &json!(typed))["data"]["choices"].as_array().unwrap().clone()
    }
    fn names(typed: &str) -> Vec<String> {
        choices("en", typed).iter().map(|c| text(&c["name"]).to_string()).collect()
    }

    /// While typing: the most asked with nothing typed, codes by their first digits, codes by words.
    #[test]
    fn suggestions_while_typing() {
        let first = names("");
        assert!(first.len() > 10 && first.len() <= 25 && first[0].starts_with("277 · "), "{first:?}");
        let by_digits = names("27");
        assert!(by_digits.iter().all(|n| n.starts_with("27")) && by_digits.iter().any(|n| n == "277 · Connection lost"), "{by_digits:?}");
        assert_eq!(names("277")[0], "277 · Connection lost");
        assert!(names("kick").iter().any(|n| n.starts_with("267 ")));
        assert!(names("timeout").iter().any(|n| n.starts_with("266 ")));
        assert!(choices("vi", "mat ket noi").iter().any(|c| c["value"] == "277"));
        assert!(choices("en", &"x".repeat(200)).is_empty());
        for c in choices("en", "2") {
            let value = text(&c["value"]);
            assert!(js::len16(text(&c["name"])) <= 100 && !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()), "{c}");
        }
    }

    /// A picked suggestion's value and a typed line both answer for their number.
    #[test]
    fn what_was_picked_or_typed_is_answered() {
        let embed = |typed: &str| error_message("en", &json!(typed))["embeds"][0].clone();
        assert_eq!(embed("277")["title"], "Connection lost");
        assert_eq!(embed("277 · Connection lost")["author"]["name"], "Roblox error 277");
        assert!(text(&embed("266")["footer"]["text"]).contains("Same as 277"));
        assert_eq!(embed("abc")["author"]["name"], "Roblox error ?");
    }
}
