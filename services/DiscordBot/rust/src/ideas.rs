// A new post in the community server's #ideas forum gets one answer from the bot, written by Workers AI: the idea in
// short, whether Bloxkeep already does it (from the README's feature list), how big it is and how it could be built;
// 👍 and 👎 go on the post for votes. The answer is in the post's language. worker.rs (Gateway.idea) hears the post and
// posts the answer; this file holds the model, its instructions and the card.
use crate::js::{self, err, obj, R};
use crate::texts::{COLOR_BLURPLE, COLOR_GREEN, COLOR_GREY};
use futures::future::LocalBoxFuture;
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;
use worker::Env;

// Google's Gemini Flash-Lite, thinking first, through Google's OpenAI-style address (the worker's secret GEMINI_API_KEY,
// a free-tier key; Google may use what it's sent to improve its products, PRIVACY.md). Each model has its own free
// quota (500 answers a day, 15 a minute each), so when the first says it's used up (HTTP 429) the next is asked.
pub const GEMINI_MODELS: [&str; 2] = ["gemini-3.5-flash-lite", "gemini-3.1-flash-lite"];
const GEMINI_URL: &str = "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions";
// How long Gemini gets, thinking included, before the next model answers instead.
const GEMINI_WAIT: f64 = 15_000.0;
// When Gemini doesn't answer: OpenRouter's free models (the worker's secret OPENROUTER_API_KEY; 50 answers a day, 20 a
// minute; their providers may keep and use what they're sent, PRIVACY.md), the first of these that answers. Gemma reads
// pictures; Nemotron is the biggest free one. They get this long.
pub const OPENROUTER_MODELS: [&str; 2] = ["google/gemma-4-31b-it:free", "nvidia/nemotron-3-ultra-550b-a55b:free"];
const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1/chat/completions";
const OPENROUTER_WAIT: f64 = 20_000.0;
// Last, Workers AI's: DeepSeek V4.1 Flash, thinking first (paid plan: $0.30 per million tokens in, $1.20
// out; about half a cent an answer with the book, about a fifth of a cent once the book is in its cache).
pub const IDEA_MODEL: &str = "@cf/deepseek-ai/deepseek-v4.1-flash-1017";
// It answers at most this many times a day (UTC), ideas and chat together, so it costs at most about $0.25 a day
// whatever happens; past that only the free models answer.
pub const PAID_PER_DAY: i64 = 40;
// At most this many ideas read a day (UTC), whatever happens: a flood of posts can't run up the bill.
pub const IDEAS_PER_DAY: i64 = 100;
// The post as read: its title and text, cut here.
const POST_MAX: usize = 4000;
// What Bloxkeep does now: the README's feature part, read from GitHub this often (kept in the object meanwhile).
pub const FEATURES_EVERY: f64 = 6.0 * 3600_000.0;
const README: &str = "https://raw.githubusercontent.com/Bloxkeep/roblox-account-manager/main/README.md";
// Used when the README can't be read.
const FEATURES_FALLBACK: &str = concat!(
    "Bloxkeep is a free Windows app (Rust, GPUI) to manage and launch several Roblox accounts: encrypted vault on the PC, ",
    "Multi-Roblox, presets and macros, anti-AFK and auto-rejoin, stats, themes, a Roblox tab (games, friends, avatar, profile, shop, inbox) per account, ",
    "a Discord bot with /pc remote control."
);

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).unwrap())
}

/** The README's features (from "## Features" to "## Download and install"), as plain text for the model. */
pub async fn read_features(env: &Env) -> R<String> {
    let mut res = js::get_url(&js::var_or(env, "README_URL", README), &[("User-Agent", "bloxkeep-bot")]).await?;
    if !(200..300).contains(&res.status_code()) {
        return Err(err(format!("README HTTP {}", res.status_code())));
    }
    let md = res.text().await?;
    let from = md.find("## Features").ok_or_else(|| err("README has no Features part"))?;
    let to = md.find("## Download and install");
    let part = match to {
        Some(to) if to > from => &md[from..to],
        _ => &md[from..],
    };
    static IMG: OnceLock<Regex> = OnceLock::new();
    static BR: OnceLock<Regex> = OnceLock::new();
    static TAG: OnceLock<Regex> = OnceLock::new();
    static LINK: OnceLock<Regex> = OnceLock::new();
    static SPACES: OnceLock<Regex> = OnceLock::new();
    static BLANK: OnceLock<Regex> = OnceLock::new();
    let s = re(&IMG, r#"<img[^>]*alt="([^"]*)"[^>]*>"#).replace_all(part, "");
    let s = re(&BR, r"<br>").replace_all(&s, ": ");
    let s = re(&TAG, r"<[^>]+>").replace_all(&s, " ");
    let s = re(&LINK, r"\[([^\]]+)\]\([^)]+\)").replace_all(&s, "$1");
    let s = re(&SPACES, r"[ \t]+").replace_all(&s, " ");
    let s = re(&BLANK, &format!(r"\n[{}]*\n+", js::S)).replace_all(&s, "\n");
    Ok(js::cut(js::trim(&s), 8000))
}

fn system(features: &str) -> String {
    format!(
        r#"You read feature ideas that users post in the Discord server of Bloxkeep, a free Windows app.
What Bloxkeep does today:
{features}

Bloxkeep is made by one developer, in Rust (GPUI for the interface), Windows only. It talks to Roblox's web APIs and starts the Roblox
client; it never reads or changes the Roblox client's memory, never injects code, never automates gameplay in ways that break
Roblox's Terms of Use, and keeps passwords and cookies only on the user's PC.

Answer with JSON only, in this shape:
{{"lang": "<two-letter code of the post's language>",
 "summary": "<the idea in one or two plain sentences>",
 "exists": "<if Bloxkeep already does this or most of it: where and how, one sentence; else empty>",
 "size": "small" | "medium" | "large" | "no",
 "time": "<rough time for one developer, e.g. '1–2 days'; empty when size is no>",
 "why_no": "<when size is no: why it can't or shouldn't be built (against Roblox's rules, impossible, unsafe); else empty>",
 "plan": ["<3 to 5 short steps saying how it could be built in Bloxkeep>"],
 "ask": "<one question for the poster when the idea is unclear; else empty>"}}
Rules: write every text in the post's language. Be short, concrete and honest, no hype, no emojis. Don't promise it will be
built. Use size "no" only for something against Roblox's rules, unsafe for accounts, or impossible on Windows, and only after
looking for a way that stays outside Roblox: what Windows lets one app do with another's window (its position, size, sound,
priority, memory, a captured picture of it with effects drawn in a see-through window on top), files Roblox reads from its own
folder, its official settings and web APIs. When such a way gives part of the idea, the size is that way's, the plan uses it,
and the summary says which part it can't do. Not knowing whether Roblox allows something isn't a "no": say in the plan that it
has to be checked. Only say "exists" when the list above or the notes below really show it, and look in both before answering."#
    )
}

/**
 * Workers AI's run(model, input, options): the worker's binding, or (the tests, run with wrangler dev --local where the
 * binding can't be reached) a stand-in at AI_URL that gets the model and its input as JSON.
 */
pub async fn ai_run(env: &Env, model: &str, input: &Value, options: Option<&Value>) -> R<Value> {
    if let Some(url) = js::var(env, "AI_URL").filter(|u| !u.is_empty()) {
        let extra = options.map(|o| js::get(o, "extraHeaders")).filter(|h| !h.is_null());
        let headers: Vec<(String, String)> = extra.and_then(|h| h.as_object()).map(|m| m.iter().map(|(k, v)| (k.clone(), js::string(v))).collect()).unwrap_or_default();
        let headers: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let mut body = obj(vec![("model", Value::String(model.into()))]);
        assign(&mut body, input);
        let mut res = js::fetch(&url, "POST", &headers, Some(js::stringify(&body))).await?;
        return js::json(&mut res).await;
    }
    let ai = js::binding(env, "AI");
    let mut args = vec![wasm_bindgen::JsValue::from_str(model), js::to_js(input)];
    if let Some(o) = options {
        args.push(js::to_js(o));
    }
    let out = js::call(&ai, "run", &args).await?;
    Ok(js::from_js(&out))
}

/** Object.assign(target, from) */
pub fn assign(target: &mut Value, from: &Value) {
    if let (Value::Object(t), Value::Object(f)) = (target, from) {
        for (k, v) in f {
            t.insert(k.clone(), v.clone());
        }
    }
}

// Workers AI keeps the start of a prompt it has seen (the instructions and the knowledge book, the same every time) and
// bills it at a fiftieth of the price ($0.006 per million tokens instead of $0.30), on the copy of the model that saw it:
// this name sends the bot's asks to the same copy. The prompts put what changes (the conversation, "Right now") last.
const AI_AFFINITY: &str = "bloxkeep-bot";

/** How many tokens a model read, and how many of them came from its cache (OpenAI's usage shape), when it says. */
fn tokens_of(out: &Value) -> Value {
    let u = js::get(out, "usage");
    let read = js::get(u, "prompt_tokens");
    if !read.is_number() {
        return Value::Null;
    }
    let details = js::get(js::get(u, "prompt_tokens_details"), "cached_tokens");
    let cached = if !details.is_null() {
        details.clone()
    } else if !js::get(u, "cached_tokens").is_null() {
        js::get(u, "cached_tokens").clone()
    } else {
        Value::from(0)
    };
    obj(vec![("read", read.clone()), ("cached", cached)])
}

/** What the caller says about paying for an answer (the day's PAID_PER_DAY); None is "yes". */
pub type MayPay<'a> = Option<&'a dyn Fn() -> LocalBoxFuture<'a, R<bool>>>;
/** A model's answer read into what the caller wants (an object), or why it can't be. */
pub type Parse<'a> = &'a dyn Fn(&Value) -> R<Value>;

pub struct Ask<'a> {
    pub json: bool,
    pub effort: &'a str,
    pub may_pay: MayPay<'a>,
}

impl Default for Ask<'_> {
    fn default() -> Self {
        Ask { json: false, effort: "high", may_pay: None }
    }
}

/** Math.round(x) */
fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/** One of the OpenAI-style addresses (complete below). */
#[allow(clippy::too_many_arguments)]
async fn open_ai_style(name: &str, url: &str, key: &str, messages: &Value, body: Value, wait: f64, headers: &[(&str, &str)], parse: Parse<'_>) -> R<Value> {
    let controller = worker::AbortController::default();
    let signal = controller.signal();
    let work = async {
        let auth = format!("Bearer {key}");
        let mut h: Vec<(&str, &str)> = vec![("Authorization", auth.as_str()), ("Content-Type", "application/json")];
        h.extend_from_slice(headers);
        let mut all = obj(vec![("messages", messages.clone())]);
        assign(&mut all, &body);
        let mut res = js::fetch_signal(url, "POST", &h, Some(js::stringify(&all)), Some(&signal)).await?;
        if !(200..300).contains(&res.status_code()) {
            return Err(err(format!("HTTP {}", res.status_code())));
        }
        let out = js::json(&mut res).await?;
        let e = js::get(&out, "error");
        if !e.is_null() {
            let code = js::get(e, "code");
            return Err(err(js::trim(&format!("error {}", if code.is_null() { String::new() } else { js::string(code) })).to_string()));
        }
        let mut answer = parse(&out)?;
        let by = match js::get(&out, "model") {
            Value::String(m) if !m.is_empty() => Value::String(m.clone()),
            _ => js::get(&body, "model").clone(),
        };
        answer["by"] = by;
        answer["tokens"] = tokens_of(&out);
        Ok(answer)
    };
    match js::within(wait, Some(controller), work).await {
        None => Err(err(format!("{name} silent for {} s", js::num_str(round(wait / 1000.0))))),
        Some(Err(e)) => Err(err(format!("{name} {}", js::message(&e)))),
        Some(Ok(v)) => Ok(v),
    }
}

/**
 * One answer from a model, read by `parse`, from the first that answers something `parse` takes: the free Gemini
 * models (with GEMINI_API_KEY; shared by every use), then OpenRouter's free models (with
 * OPENROUTER_API_KEY), then DeepSeek on Workers AI (paid), if `may_pay` (the day's PAID_PER_DAY, kept by the caller)
 * lets it. Throws when none did. `by` says which model answered, `missed` why the ones before it didn't.
 */
pub async fn complete(env: &Env, messages: &Value, parse: Parse<'_>, ask: Ask<'_>) -> R<Value> {
    let mut misses: Vec<String> = Vec::new();
    let done = |mut v: Value, misses: &[String]| {
        let missed = misses.join("; ");
        v["missed"] = if missed.is_empty() { Value::Null } else { Value::String(missed) };
        v
    };
    // The next Gemini model only when one said its quota is used (429): that answer comes at once. One that stayed silent
    // has had its wait, so OpenRouter goes next rather than another wait.
    if let Some(key) = js::var(env, "GEMINI_API_KEY").filter(|k| !k.is_empty()) {
        let tried: R<Value> = async {
            let mut said: Vec<String> = Vec::new();
            for model in GEMINI_MODELS {
                let body = obj(vec![("model", Value::String(model.into())), ("reasoning_effort", Value::String(ask.effort.into()))]);
                match open_ai_style("Gemini", &js::var_or(env, "GEMINI_URL", GEMINI_URL), &key, messages, body, js::num_or(env, "GEMINI_WAIT_MS", GEMINI_WAIT), &[], parse).await {
                    Ok(v) => return Ok(v),
                    Err(e) => {
                        let m = js::message(&e);
                        said.push(m.strip_prefix("Gemini ").unwrap_or(&m).to_string());
                        if m != "Gemini HTTP 429" {
                            break;
                        }
                    }
                }
            }
            let mut once: Vec<String> = Vec::new();
            for s in said {
                if !once.contains(&s) {
                    once.push(s);
                }
            }
            Err(err(format!("Gemini {}", once.join(" / "))))
        }
        .await;
        match tried {
            Ok(v) => return Ok(done(v, &misses)),
            Err(e) => misses.push(js::message(&e)),
        }
    }
    if let Some(key) = js::var(env, "OPENROUTER_API_KEY").filter(|k| !k.is_empty()) {
        let mut body = obj(vec![
            ("model", Value::String(OPENROUTER_MODELS[0].into())),
            ("models", Value::Array(OPENROUTER_MODELS.iter().map(|m| Value::String((*m).into())).collect())),
            ("reasoning", obj(vec![("effort", Value::String(ask.effort.into()))])),
        ]);
        if ask.json {
            body["response_format"] = obj(vec![("type", Value::String("json_object".into()))]);
        }
        let headers = [("HTTP-Referer", "https://bloxkeep.github.io/roblox-account-manager/"), ("X-Title", "Bloxkeep bot")];
        match open_ai_style("OpenRouter", &js::var_or(env, "OPENROUTER_URL", OPENROUTER_URL), &key, messages, body, js::num_or(env, "OPENROUTER_WAIT_MS", OPENROUTER_WAIT), &headers, parse).await {
            Ok(v) => return Ok(done(v, &misses)),
            Err(e) => misses.push(js::message(&e)),
        }
    }
    let deepseek: R<Value> = async {
        let pay = match ask.may_pay {
            Some(f) => f().await?,
            None => true,
        };
        if !pay {
            return Err(err("DeepSeek not asked: the day's paid answers are used"));
        }
        let run = async {
            let mut input = obj(vec![("messages", messages.clone())]);
            if ask.json {
                input["response_format"] = obj(vec![("type", Value::String("json_object".into()))]);
            }
            input["reasoning_effort"] = Value::String(ask.effort.into());
            input["max_completion_tokens"] = Value::from(6000);
            input["temperature"] = serde_json::json!(0.3);
            let options = obj(vec![("extraHeaders", obj(vec![("x-session-affinity", Value::String(AI_AFFINITY.into()))]))]);
            let out = ai_run(env, IDEA_MODEL, &input, Some(&options)).await?;
            let mut answer = parse(&out)?;
            answer["by"] = Value::String(IDEA_MODEL.into());
            answer["tokens"] = tokens_of(&out);
            Ok::<Value, worker::Error>(answer)
        };
        run.await.map_err(|e| err(format!("DeepSeek {}", js::message(&e))))
    }
    .await;
    match deepseek {
        Ok(v) => Ok(done(v, &misses)),
        Err(e) => {
            misses.push(js::message(&e));
            Err(err(misses.join("; ")))
        }
    }
}

/** What a model said about one post (title, tags, text), checked (complete above). */
pub async fn read_idea(env: &Env, features: &str, post: &Value, book: &str, may_pay: MayPay<'_>) -> R<Value> {
    let tags: Vec<String> = js::get(post, "tags").as_array().map(|t| t.iter().map(|x| if x.is_null() { String::new() } else { js::string(x) }).collect()).unwrap_or_default();
    let text = js::get(post, "text");
    let lines: Vec<(String, bool)> = vec![
        (format!("Title: {}", undefined_or(js::get(post, "title"))), true),
        (if tags.is_empty() { String::new() } else { format!("Tags: {}", tags.join(", ")) }, !tags.is_empty()),
        (String::new(), true),
        (js::string(text), js::truthy(text)),
    ];
    let user = js::cut(&lines.into_iter().filter(|(_, keep)| *keep).map(|(l, _)| l).collect::<Vec<_>>().join("\n"), POST_MAX);
    let mut system = system(if features.is_empty() { FEATURES_FALLBACK } else { features });
    if !book.is_empty() {
        system.push_str(&format!("\n\nWhat users run into with Bloxkeep, and its known limits (use it to judge what exists and what can't be done):\n{book}"));
    }
    let messages = Value::Array(vec![
        obj(vec![("role", Value::String("system".into())), ("content", Value::String(system))]),
        obj(vec![("role", Value::String("user".into())), ("content", Value::String(user))]),
    ]);
    complete(env, &messages, &parse_idea, Ask { json: true, may_pay, ..Default::default() }).await
}

/** `${v}` where v may be missing (undefined). */
fn undefined_or(v: &Value) -> String {
    if v.is_null() {
        "undefined".into()
    } else {
        js::string(v)
    }
}

/** typeof v === 'string' ? v.trim() : '' */
pub fn s(v: &Value) -> String {
    v.as_str().map(|t| js::trim(t).to_string()).unwrap_or_default()
}

/** out?.choices?.[0]?.message?.content ?? out?.response ?? '' */
pub fn content_of(out: &Value) -> Value {
    let c = js::get(js::get(js::get(out, "choices").get(0).unwrap_or(&js::NULL), "message"), "content");
    if !c.is_null() {
        return c.clone();
    }
    let r = js::get(out, "response");
    if !r.is_null() {
        return r.clone();
    }
    Value::String(String::new())
}

/** A model's answer (OpenAI's shape) as the card's fields; its JSON may come wrapped in a code block or words. */
fn parse_idea(out: &Value) -> R<Value> {
    let text = content_of(out);
    let json = if matches!(text, Value::Object(_) | Value::Array(_)) {
        text
    } else {
        let raw = js::string(&text);
        let piece = match (raw.find('{'), raw.rfind('}')) {
            (Some(from), Some(to)) if to > from => &raw[from..=to],
            _ => raw.as_str(),
        };
        serde_json::from_str::<Value>(piece).map(|v| js::js_order(&v)).map_err(|e| err(format!("{e}")))?
    };
    if json.is_null() {
        return Err(err("Cannot read properties of null (reading 'lang')"));
    }
    let lang = js::cut(&s(js::get(&json, "lang")).to_lowercase(), 2);
    let size = match js::get(&json, "size").as_str() {
        Some(x @ ("small" | "medium" | "large" | "no")) => x.to_string(),
        _ => "medium".into(),
    };
    let plan: Vec<Value> = js::get(&json, "plan").as_array().map(|p| p.iter().map(s).filter(|x| !x.is_empty()).take(5).map(Value::String).collect()).unwrap_or_default();
    let idea = obj(vec![
        ("lang", Value::String(if lang.is_empty() { "en".into() } else { lang })),
        ("summary", Value::String(s(js::get(&json, "summary")))),
        ("exists", Value::String(s(js::get(&json, "exists")))),
        ("size", Value::String(size)),
        ("time", Value::String(s(js::get(&json, "time")))),
        ("whyNo", Value::String(s(js::get(&json, "why_no")))),
        ("plan", Value::Array(plan)),
        ("ask", Value::String(s(js::get(&json, "ask")))),
    ]);
    if js::get(&idea, "summary").as_str() == Some("") {
        return Err(err("the model gave no summary"));
    }
    Ok(idea)
}

struct Labels {
    short: &'static str,
    exists: &'static str,
    size: &'static str,
    plan: &'static str,
    ask: &'static str,
    no: &'static str,
    sizes: [(&'static str, &'static str); 4],
    footer: &'static str,
}

static EN: Labels = Labels {
    short: "In short",
    exists: "Already in Bloxkeep",
    size: "Size",
    plan: "How it could be built",
    ask: "A question for you",
    no: "Why it can't be built",
    sizes: [("small", "Small"), ("medium", "Medium"), ("large", "Large"), ("no", "Not possible")],
    footer: "Bloxkeep AI · an automatic first look, not a promise · vote with 👍 or 👎 on the post",
};
static VI: Labels = Labels {
    short: "Tóm lại",
    exists: "Bloxkeep đã có",
    size: "Độ lớn",
    plan: "Cách có thể làm",
    ask: "Hỏi thêm bạn",
    no: "Vì sao không làm được",
    sizes: [("small", "Nhỏ"), ("medium", "Vừa"), ("large", "Lớn"), ("no", "Không làm được")],
    footer: "Bloxkeep AI · nhận xét tự động, không phải lời hứa · bình chọn bằng 👍 hoặc 👎 trên bài",
};

/** s.length > n ? `${s.slice(0, n - 1)}…` : s */
pub fn cut(s: &str, n: usize) -> String {
    if js::len16(s) > n {
        format!("{}…", js::cut(s, n - 1))
    } else {
        s.to_string()
    }
}

/** The bot's answer in the post's thread. */
pub fn idea_message(idea: &Value, post_id: &str) -> Value {
    let w = match js::get(idea, "lang").as_str() {
        Some("vi") => &VI,
        _ => &EN,
    };
    let text = |k: &str| js::string(js::get(idea, k));
    let size = text("size");
    let size_word = w.sizes.iter().find(|(k, _)| *k == size).map(|(_, v)| *v);
    let field = |name: &str, value: Option<String>| {
        let mut f = obj(vec![("name", Value::String(name.into()))]);
        if let Some(v) = value {
            f["value"] = Value::String(v);
        }
        f
    };
    let mut fields = Vec::new();
    if js::truthy(js::get(idea, "exists")) {
        fields.push(field(w.exists, Some(cut(&text("exists"), 1000))));
    }
    let time = js::get(idea, "time");
    fields.push(field(
        w.size,
        if size == "no" || !js::truthy(time) {
            size_word.map(String::from)
        } else {
            Some(format!("{} · {}", size_word.unwrap_or("undefined"), cut(&js::string(time), 60)))
        },
    ));
    if size == "no" && js::truthy(js::get(idea, "whyNo")) {
        fields.push(field(w.no, Some(cut(&text("whyNo"), 1000))));
    }
    let plan: Vec<Value> = js::get(idea, "plan").as_array().cloned().unwrap_or_default();
    if size != "no" && !plan.is_empty() {
        let list = plan.iter().enumerate().map(|(i, p)| format!("{}. {}", i + 1, js::string(p))).collect::<Vec<_>>().join("\n");
        fields.push(field(w.plan, Some(cut(&list, 1000))));
    }
    if js::truthy(js::get(idea, "ask")) {
        fields.push(field(w.ask, Some(cut(&text("ask"), 500))));
    }
    let color = if size == "no" {
        COLOR_GREY
    } else if js::truthy(js::get(idea, "exists")) {
        COLOR_GREEN
    } else {
        COLOR_BLURPLE
    };
    obj(vec![
        (
            "embeds",
            Value::Array(vec![obj(vec![
                ("title", Value::String(w.short.into())),
                ("description", Value::String(cut(&text("summary"), 1000))),
                ("color", Value::from(color)),
                ("fields", Value::Array(fields)),
                ("footer", obj(vec![("text", Value::String(w.footer.into()))])),
            ])]),
        ),
        ("message_reference", obj(vec![("message_id", Value::String(post_id.into())), ("fail_if_not_exists", Value::Bool(false))])),
        ("allowed_mentions", obj(vec![("parse", Value::Array(vec![]))])),
    ])
}
