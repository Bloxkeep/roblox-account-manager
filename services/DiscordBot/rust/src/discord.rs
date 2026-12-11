// Talking to Discord over HTTP: checking that an interaction really comes from Discord (its Ed25519 signature, with the
// application's public key), the REST calls the bot makes with its token (posting news, editing the board, putting its
// commands in place), and the commands themselves.
use crate::js::{self, R};
use serde_json::Value;
use wasm_bindgen::{JsCast, JsValue};
use worker::{Env, Response};

const API: &str = "https://discord.com/api/v10";
const UA: &str = "DiscordBot (https://github.com/Bloxkeep/roblox-account-manager, 1.0)";
// What the bot needs in a channel: View Channel, Send Messages, Embed Links.
pub const PERMISSIONS: &str = "19456";

pub fn invite_url(env: &Env) -> Option<String> {
    js::var(env, "DISCORD_APP_ID").filter(|v| !v.is_empty()).map(|id| {
        format!("https://discord.com/oauth2/authorize?client_id={id}&scope=bot+applications.commands&permissions={PERMISSIONS}")
    })
}

/** Uint8Array.from(String(s).match(/../g) ?? []).map(b => parseInt(b, 16))) */
fn hex(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    // /../g: two characters at a time, none a line end.
    for line in s.split(|c| c == '\n' || c == '\r' || c == '\u{2028}' || c == '\u{2029}') {
        let units: Vec<u16> = line.encode_utf16().collect();
        for pair in units.chunks(2) {
            if pair.len() < 2 {
                break;
            }
            let text = String::from_utf16_lossy(pair);
            let digits: String = text.trim_start().chars().take_while(|c| c.is_ascii_hexdigit()).collect();
            out.push(u32::from_str_radix(&digits, 16).map(|v| v as u8).unwrap_or(0));
        }
    }
    out
}

fn call(target: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: js_sys::Function = js_sys::Reflect::get(target, &JsValue::from_str(name))?.dyn_into()?;
    let a = js_sys::Array::new();
    for x in args {
        a.push(x);
    }
    f.apply(target, &a)
}

/** Discord signs every interaction; one that doesn't verify is refused (and Discord checks that we refuse it). */
pub async fn verify(public_key: Option<&str>, signature: Option<&str>, timestamp: Option<&str>, body: &str) -> bool {
    let (Some(key), Some(sig), Some(ts)) = (public_key, signature, timestamp) else { return false };
    if key.is_empty() || sig.is_empty() || ts.is_empty() {
        return false;
    }
    let run = async {
        let crypto = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("crypto"))?;
        let subtle = js_sys::Reflect::get(&crypto, &JsValue::from_str("subtle"))?;
        let algorithm = js_sys::Object::new();
        js_sys::Reflect::set(&algorithm, &JsValue::from_str("name"), &JsValue::from_str("Ed25519"))?;
        let usages = js_sys::Array::of1(&JsValue::from_str("verify"));
        let raw = js_sys::Uint8Array::from(&hex(key)[..]);
        let imported = call(&subtle, "importKey", &[JsValue::from_str("raw"), raw.into(), algorithm.into(), JsValue::FALSE, usages.into()])?;
        let k = wasm_bindgen_futures::JsFuture::from(js_sys::Promise::from(imported)).await?;
        let signature = js_sys::Uint8Array::from(&hex(sig)[..]);
        let data = js_sys::Uint8Array::from(format!("{ts}{body}").as_bytes());
        let checked = call(&subtle, "verify", &[JsValue::from_str("Ed25519"), k, signature.into(), data.into()])?;
        let ok = wasm_bindgen_futures::JsFuture::from(js_sys::Promise::from(checked)).await?;
        Ok::<bool, JsValue>(ok.as_bool().unwrap_or(false))
    };
    run.await.unwrap_or(false)
}

/** A REST call with the bot's token; one 429 is waited out (up to 5 s) and tried again. */
pub async fn api(env: &Env, method: &str, path: &str, body: Option<&Value>, headers: &[(&str, &str)]) -> R<Response> {
    let url = format!("{}{}", js::var_or(env, "DISCORD_API", API), path);
    let auth = format!("Bot {}", js::var(env, "DISCORD_TOKEN").unwrap_or_else(|| "undefined".into()));
    let mut all: Vec<(&str, &str)> = vec![("Authorization", &auth), ("Content-Type", "application/json"), ("User-Agent", UA)];
    for (k, v) in headers {
        all.retain(|(had, _)| !had.eq_ignore_ascii_case(k));
        all.push((k, v));
    }
    let text = body.map(js::stringify);
    let mut res = js::fetch(&url, method, &all, text.clone()).await?;
    if res.status_code() == 429 {
        let wait = js::json_of(&mut res).await.map(|d| js::number(js::get(&d, "retry_after"))).filter(|w| *w != 0.0 && !w.is_nan()).unwrap_or(1.0);
        js::sleep(f64::min(5000.0, wait * 1000.0)).await;
        res = js::fetch(&url, method, &all, text).await?;
    }
    Ok(res)
}

/**
 * Where an interaction's own answer is edited: the link Discord gives each command (no bot token needed, good for 15
 * minutes, for that answer only). /pc screenshot hands it to the PC, which sends its pictures there itself.
 */
pub fn reply_url(env: &Env, token: &str) -> String {
    format!("{}/webhooks/{}/{}/messages/@original", js::var_or(env, "DISCORD_API", API), js::var(env, "DISCORD_APP_ID").unwrap_or_else(|| "undefined".into()), token)
}

/** The bot's slash commands (discord.js COMMANDS, written out as JSON by node: the same list, byte for byte). */
pub fn commands() -> Value {
    serde_json::from_str(include_str!("../data/commands.json")).unwrap()
}

/** JSON.stringify(COMMANDS) */
pub const COMMANDS_JSON: &str = include_str!("../data/commands.json");
