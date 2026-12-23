// WEAO (weao.xyz): which Roblox executors are updated for Roblox's live Windows build. Bloxkeep's server follows WEAO's
// #updates into its feed channel #feed-weao (/feed new name:weao), so a post there is the moment to read WEAO's API
// again, and once more two minutes later in case the post came before the API had it; otherwise every 30 minutes (WEAO
// asks for no hard polling). What was read is kept here and given to the apps at /weao, cached a minute at the edge, so
// WEAO sees the bot's few reads and never the apps'. Each executor's logo is copied once into the pictures bucket (R2,
// img.letanlex.id.vn/exe/…): WEAO's own where it has one, else the executor's own site or shop, else its Discord
// server's icon; the apps never reach those sites.
use super::G;
use crate::itempics::PICS_HOST;
use crate::js::{self, err, R};
use serde_json::{json, Map, Value};
use worker::HttpMetadata;

const API: &str = "https://weao.xyz/api";
// WEAO's API answers only this name.
const AGENT: &str = "WEAO-3PService";
// The feed channel whose posts are WEAO's (/feed new puts "feed-" before the name given).
pub const FEED_NAME: &str = "feed-weao";
const EVERY_MS: f64 = 30.0 * 60_000.0;
const AGAIN_MS: f64 = 2.0 * 60_000.0;
// Posts come in bursts (one per executor updated): not read more often than this.
const GAP_MS: f64 = 20_000.0;
const LOGO_MAX: usize = 2 * 1024 * 1024;

/// Executors WEAO has no logo for: their own site's or a shop's picture (checked 2026-12-19).
fn logo_override(name: &str) -> Option<&'static str> {
    Some(match name.to_lowercase().as_str() {
        "photon" => "https://photons.solutions/logo.png",
        "dx9ware v2" => "https://cultofintellect.com/favicon.png",
        "madius" => "https://madius.dev/assets/madius-logo.png",
        "matrix hub" => "https://matrixhubs.shop/assets/img/apple-touch-icon.png",
        "matcha" => "https://lunor.wtf/product-icons/optimized/matcha.webp",
        _ => return None,
    })
}

/// "12/18/2026 at 12:51 AM UTC" or "12/17/2026, 11:48:22 PM UTC" (WEAO's dates, always UTC) in ms since 1970.
pub fn weao_time(s: &str) -> Option<f64> {
    let re = regex::Regex::new(r"^(\d{1,2})/(\d{1,2})/(\d{4})\D+(\d{1,2}):(\d{2})(?::(\d{2}))?\s*(AM|PM)").ok()?;
    let c = re.captures(s.trim())?;
    let n = |i: usize| c.get(i).map_or(Some(0), |m| m.as_str().parse::<i64>().ok());
    let (mo, d, y, mut h, mi, se) = (n(1)?, n(2)?, n(3)?, n(4)?, n(5)?, n(6)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || !(1..=12).contains(&h) || mi > 59 || se > 59 {
        return None;
    }
    h %= 12;
    if &c[7] == "PM" {
        h += 12;
    }
    // Days from 1970-01-01 to the date (Howard Hinnant's days_from_civil).
    let (y, m) = if mo <= 2 { (y - 1, mo + 9) } else { (y, mo - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 86_400 + h * 3600 + mi * 60 + se) * 1000) as f64)
}

/// The invite code of a Discord link ("https://discord.gg/abc", "https://discord.com/invite/abc").
fn invite_code(link: &str) -> Option<String> {
    let rest = link.split_once("discord.gg/").or_else(|| link.split_once("discord.com/invite/"))?.1;
    let code: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    (!code.is_empty()).then_some(code)
}

/// One executor as the apps get it, from WEAO's entry (`logo` filled in after).
pub fn executor_of(e: &Value) -> Value {
    let s = |k: &str| js::get(e, k).as_str().unwrap_or("").to_string();
    let sunc = js::get(e, "sunc");
    // WEAO shows an sUNC figure only when it was measured (its own page's rule).
    let measured = js::truthy(js::get(sunc, "suncScrap")) && js::truthy(js::get(sunc, "suncKey"));
    json!({
        "name": s("title"),
        "logo": "",
        "updated": js::get(e, "updateStatus").as_bool().unwrap_or(false),
        "build": s("rbxversion"),
        "version": s("version"),
        "at": weao_time(&s("updatedDate")),
        "sunc": if measured { js::get(e, "suncPercentage").as_f64().map(Value::from).unwrap_or(Value::Null) } else { Value::Null },
        "detected": js::get(e, "detected").as_bool().unwrap_or(false),
        "free": js::get(e, "free").as_bool().unwrap_or(false),
        "issues": js::get(e, "hasIssues").as_bool().unwrap_or(false),
        "banwave": js::get(e, "possibleBanwave").as_bool().unwrap_or(false),
    })
}

/// WEAO's Windows executors that it shows (not hidden), in its own order.
pub fn windows_executors(list: &Value) -> Vec<Value> {
    let mut all: Vec<&Value> = list
        .as_array()
        .map(|a| a.iter().filter(|e| js::get(e, "platform").as_str() == Some("Windows") && !js::truthy(js::get(e, "hidden"))).collect())
        .unwrap_or_default();
    all.sort_by(|a, b| js::number(js::get(a, "index")).partial_cmp(&js::number(js::get(b, "index"))).unwrap_or(std::cmp::Ordering::Equal));
    all.into_iter().filter(|e| !js::get(e, "title").as_str().unwrap_or("").is_empty()).cloned().collect()
}

async fn get_json(url: &str) -> R<Value> {
    let mut res = js::fetch(url, "GET", &[("User-Agent", AGENT)], None).await?;
    if !(200..300).contains(&res.status_code()) {
        return Err(err(format!("HTTP {} from {url}", res.status_code())));
    }
    js::json(&mut res).await
}

impl G {
    /** What the apps get at /weao: Roblox's live Windows build and each executor's state, as last read. */
    pub async fn weao(&self) -> R<Value> {
        let kept = self.kv().get("weao").await?;
        Ok(js::get(&kept, "out").clone())
    }

    /** A message in a feed channel: WEAO's channel's posts read WEAO again (now, and two minutes later). */
    pub async fn weao_post(&self, channel: &str) -> R<()> {
        let named = self.sql().exec("SELECT name FROM feeds WHERE channel = ?", &[channel.into()])?;
        if named.first().and_then(|r| js::get(r, "name").as_str().map(str::to_string)).as_deref() != Some(FEED_NAME) {
            return Ok(());
        }
        let kv = self.kv();
        let mut kept = kv.get("weao").await?;
        if !kept.is_object() {
            kept = json!({});
        }
        kept["again"] = js::n(js::now() + AGAIN_MS);
        kv.put("weao", &kept).await?;
        self.refresh_weao(true).await
    }

    /** Every minute (ensure): read WEAO when its time has come (30 minutes, or the second read after a post). */
    pub async fn refresh_weao(&self, posted: bool) -> R<()> {
        let kv = self.kv();
        let mut kept = kv.get("weao").await?;
        if !kept.is_object() {
            kept = json!({});
        }
        let now = js::now();
        let read = js::number(js::get(&kept, "read"));
        let again = js::number(js::get(&kept, "again"));
        let due = if posted { now - read >= GAP_MS } else { now - read >= EVERY_MS || (again > 0.0 && now >= again) };
        if !due {
            return Ok(());
        }
        if !posted && again > 0.0 && now >= again {
            kept["again"] = Value::Null;
        }
        // Marked read before the reads: a failing WEAO is tried again at the next turn, not every minute.
        kept["read"] = js::n(now);
        kv.put("weao", &kept).await?;
        let (list, current) = (get_json(&format!("{API}/status/exploits")).await?, get_json(&format!("{API}/versions/current")).await?);
        let live = js::get(&current, "WindowsResponse");
        let mut logos = js::get(&kept, "logos").as_object().cloned().unwrap_or_default();
        let before: Map<String, Value> = js::get(js::get(&kept, "out"), "executors")
            .as_array()
            .map(|a| a.iter().map(|e| (js::string(js::get(e, "name")), js::get(e, "updated").clone())).collect())
            .unwrap_or_default();
        let mut executors = Vec::new();
        let mut moved = Vec::new();
        for e in windows_executors(&list) {
            let mut x = executor_of(&e);
            let name = js::string(js::get(&x, "name"));
            match self.weao_logo(&name, &e, &mut logos).await {
                Ok(Some(file)) => x["logo"] = format!("{PICS_HOST}/{file}").into(),
                Ok(None) => {}
                Err(e) => self.log("weao", &format!("{name}'s logo: {}", js::message(&e))),
            }
            if before.get(&name).is_some_and(|b| *b != x["updated"]) {
                moved.push(format!("{name} {}", if x["updated"].as_bool() == Some(true) { "updated" } else { "behind" }));
            }
            executors.push(x);
        }
        if executors.is_empty() {
            return Err(err("WEAO listed no Windows executor"));
        }
        let out = json!({
            "at": now,
            "roblox": {
                "version": js::get(live, "version").clone(),
                "build": js::get(&current, "Windows").clone(),
                "at": js::get(live, "timestamp").as_f64().map(|t| Value::from(t * 1000.0)).unwrap_or(Value::Null),
            },
            "executors": executors,
        });
        kept["out"] = out;
        kept["logos"] = Value::Object(logos);
        kv.put("weao", &kept).await?;
        if !moved.is_empty() || posted {
            self.log("weao", &if moved.is_empty() { "read after a post, nothing changed".into() } else { moved.join(", ") });
        }
        Ok(())
    }

    /**
     * An executor's logo in the bucket (its file there), copied once per source: WEAO's, else a known site's or shop's,
     * else its Discord server's icon. None when it has none that is a picture.
     */
    async fn weao_logo(&self, name: &str, e: &Value, logos: &mut Map<String, Value>) -> R<Option<String>> {
        let mut src = js::get(js::get(e, "slug"), "logo").as_str().unwrap_or("").to_string();
        if src.is_empty() {
            src = logo_override(name).unwrap_or("").to_string();
        }
        if src.is_empty() {
            if let Some(code) = invite_code(js::get(e, "discordlink").as_str().unwrap_or("")) {
                // Asked as the bot: Discord turns away the same question asked without signing in from Cloudflare.
                let mut res = crate::discord::api(&self.env, "GET", &format!("/invites/{code}"), None, &[]).await?;
                if !(200..300).contains(&res.status_code()) {
                    return Err(err(format!("Discord's invite {code}: HTTP {}", res.status_code())));
                }
                let invite = js::json(&mut res).await?;
                let g = js::get(&invite, "guild");
                if let (Some(id), Some(icon)) = (js::get(g, "id").as_str(), js::get(g, "icon").as_str()) {
                    src = format!("https://cdn.discordapp.com/icons/{id}/{icon}.png?size=256");
                }
            }
        }
        if src.is_empty() {
            return Ok(None);
        }
        let had = logos.get(name).cloned().unwrap_or(Value::Null);
        if js::get(&had, "src").as_str() == Some(src.as_str()) {
            return Ok(js::get(&had, "file").as_str().map(str::to_string));
        }
        let mut res = js::fetch(&src, "GET", &[("User-Agent", "Bloxkeep-bot/1.0 (+https://bloxkeep.github.io/roblox-account-manager)")], None).await?;
        if !(200..300).contains(&res.status_code()) {
            return Err(err(format!("HTTP {}", res.status_code())));
        }
        let kind = res.headers().get("Content-Type").ok().flatten().unwrap_or_default();
        let ext = match kind.split(';').next().unwrap_or("").trim() {
            "image/png" => "png",
            "image/jpeg" => "jpeg",
            "image/webp" => "webp",
            other => return Err(err(format!("not a picture the apps read ({other})"))),
        };
        let bytes = res.bytes().await?;
        if bytes.is_empty() || bytes.len() > LOGO_MAX {
            return Err(err(format!("{} bytes", bytes.len())));
        }
        let file = format!("exe/{}.{ext}", &js::sha256_hex(&src)[..16]);
        self.env
            .bucket("ITEMPICS")?
            .put(&file, bytes)
            .http_metadata(HttpMetadata {
                content_type: Some(format!("image/{ext}")),
                cache_control: Some("public, max-age=31536000, immutable".into()),
                ..Default::default()
            })
            .execute()
            .await?;
        logos.insert(name.to_string(), json!({ "src": src, "file": file }));
        Ok(Some(file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_weao_dates() {
        // 2026-12-18 00:51 UTC and 2026-12-17 23:48:22 UTC
        assert_eq!(weao_time("12/18/2026 at 12:51 AM UTC"), Some(1_797_555_060_000.0));
        assert_eq!(weao_time("12/17/2026, 11:48:22 PM UTC"), Some(1_797_551_302_000.0));
        assert_eq!(weao_time("05/23/2026 at 8:21 AM UTC"), Some(1_779_524_460_000.0));
        assert_eq!(weao_time("soon"), None);
        assert_eq!(weao_time("13/01/2026 at 1:00 AM UTC"), None);
    }

    #[test]
    fn reads_invite_codes() {
        assert_eq!(invite_code("https://discord.gg/QaheZpKzsX").as_deref(), Some("QaheZpKzsX"));
        assert_eq!(invite_code("https://discord.com/invite/matchalattewin").as_deref(), Some("matchalattewin"));
        assert_eq!(invite_code("https://getwave.gg"), None);
    }

    #[test]
    fn keeps_windows_executors_shown() {
        let list = json!([
            { "title": "B", "platform": "Windows", "index": 2, "updateStatus": true, "sunc": { "suncScrap": "x", "suncKey": "y" }, "suncPercentage": 100 },
            { "title": "A", "platform": "Windows", "index": 1, "updateStatus": false, "sunc": {}, "suncPercentage": 98 },
            { "title": "H", "platform": "Windows", "index": 0, "hidden": true },
            { "title": "M", "platform": "Mac", "index": 0 }
        ]);
        let got: Vec<Value> = windows_executors(&list).iter().map(executor_of).collect();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0]["name"], "A");
        assert_eq!(got[0]["sunc"], Value::Null);
        assert_eq!(got[1]["sunc"], 100.0);
        assert_eq!(got[1]["updated"], true);
    }
}
