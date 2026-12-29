// Slash commands, the Verify button and its form, and who Bloxkeep's developers are.
use super::{token_hash, G, CAPTCHAS_PER, CAPTCHA_FOR, CAPTCHA_WINDOW, DEVELOPERS_RECHECK, PUBLIC_URL};
use crate::captcha::{captcha, CODE_LENGTH};
use crate::discord::{api, invite_url};
use crate::errors::error_message;
use crate::js::{self, err, obj, R};
use crate::online::{dashboard_key, online_message, DAYS_SHOWN};
use crate::texts::{captcha_message, code_form, download_message, help_message, lang, multi_embed, replies, status_embed, verify_panel};
use serde_json::{json, Map, Value};
use std::rc::Rc;
use worker::Env;

/** x ?? y on values (null standing for undefined too). */
pub fn or(x: &Value, y: Value) -> Value {
    if x.is_null() {
        y
    } else {
        x.clone()
    }
}

/** i.locale ?? i.guild_locale, as lang() takes it. */
pub fn locale_of(i: &Value) -> Option<String> {
    let l = or(js::get(i, "locale"), js::get(i, "guild_locale").clone());
    l.as_str().map(String::from)
}

/** sub?.options?.find(o => o.name === n)?.value */
pub fn opt_of(sub: &Value, n: &str) -> Value {
    js::get(sub, "options").as_array().and_then(|o| o.iter().find(|o| js::get(o, "name").as_str() == Some(n))).map(|o| js::get(o, "value").clone()).unwrap_or(Value::Null)
}

/** i.data.options?.[0] */
pub fn sub_of(i: &Value) -> Value {
    js::get(js::get(i, "data"), "options").as_array().and_then(|o| o.first()).cloned().unwrap_or(Value::Null)
}

/** BigInt(x): a permissions number as Discord sends it (a string of digits). */
pub fn big(x: &Value) -> R<u128> {
    match x {
        Value::Null => Ok(0),
        Value::Number(n) => Ok(n.as_f64().unwrap_or(0.0) as u128),
        Value::String(s) => {
            let t = js::trim(s);
            if t.is_empty() {
                return Ok(0);
            }
            t.parse::<u128>().map_err(|_| err(format!("Cannot convert {s} to a BigInt")))
        }
        Value::Bool(b) => Ok(*b as u128),
        _ => Err(err("Cannot convert value to a BigInt")),
    }
}

/** The reply Discord shows: data with nobody pinged; `mine`: seen only by who asked (flag 64, besides a card's own). */
pub fn reply(data: &Value, mine: bool) -> Value {
    let mut d = data.clone();
    if !d.is_object() {
        d = json!({});
    }
    d["allowed_mentions"] = json!({ "parse": [] });
    if mine {
        let flags = js::get(data, "flags").as_i64().unwrap_or(0);
        d["flags"] = Value::from(flags | 64);
    }
    json!({ "type": 4, "data": d })
}

/** A fingerprint of what a board shows, without its timestamp: the board is edited only when this changes. */
pub fn board_shown(board: &Value) -> R<String> {
    let embeds: Vec<Value> = js::get(board, "embeds")
        .as_array()
        .ok_or_else(|| err("Cannot read properties of undefined (reading 'map')"))?
        .iter()
        .map(|e| {
            let mut e = e.clone();
            if let Some(o) = e.as_object_mut() {
                o.shift_remove("timestamp");
            }
            e
        })
        .collect();
    Ok(token_hash(Some(&js::stringify(&obj(vec![("embeds", Value::Array(embeds)), ("components", or(js::get(board, "components"), json!([])))])))))
}

/**
 * Whether whoever used the command could give this role by hand, by Discord's own rule: Manage Roles (or Administrator)
 * and the role below their highest one, the server's owner above all; never @everyone or a role an app manages. The bot
 * gives /verify's role to anyone who solves the captcha, so without this Manage Server alone would hand out any role
 * under the bot's own (a moderator's, say).
 */
pub async fn may_give(env: &Env, i: &Value, role: &Value) -> R<bool> {
    let perms = big(js::get(js::get(i, "member"), "permissions"))?;
    if perms & (1 << 28) == 0 && perms & (1 << 3) == 0 {
        return Ok(false);
    }
    let mut res = api(env, "GET", &format!("/guilds/{}", js::string(js::get(i, "guild_id"))), None, &[]).await?;
    if !(200..300).contains(&res.status_code()) {
        return Ok(false);
    }
    let guild = js::json(&mut res).await?;
    let roles = js::get(&guild, "roles");
    let target = roles.as_array().and_then(|r| r.iter().find(|x| js::get(x, "id") == role)).cloned();
    let Some(target) = target else { return Ok(false) };
    if js::truthy(js::get(&target, "managed")) || role == js::get(i, "guild_id") {
        return Ok(false);
    }
    let member = js::get(i, "member");
    if js::get(&guild, "owner_id") == js::get(js::get(member, "user"), "id") {
        return Ok(true);
    }
    let mine: Vec<Value> = js::get(member, "roles").as_array().cloned().unwrap_or_default();
    let all = roles.as_array().ok_or_else(|| err("Cannot read properties of undefined (reading 'filter')"))?;
    let top = all.iter().filter(|x| mine.contains(js::get(x, "id"))).map(|x| js::number(js::get(x, "position"))).fold(0.0, js::max);
    Ok(js::number(js::get(&target, "position")) < top)
}

impl G {
    /** A slash command (worker.rs checked Discord's signature): the reply Discord shows. */
    pub async fn interaction(self: &Rc<Self>, i: &Value) -> R<Value> {
        let l = lang(locale_of(i).as_deref());
        let r = replies(l);
        let name = js::get(js::get(i, "data"), "name").as_str().unwrap_or("").to_string();
        if js::get(js::get(i, "data"), "name").as_str() == Some("pc") {
            return self.pc_command(i).await;
        }
        let snap = self.snapshot().await?;
        let invite = invite_url(&self.env);
        match name.as_str() {
            "help" => return Ok(reply(&help_message(l, invite.as_deref()), false)),
            "download" => return Ok(reply(&download_message(l, js::get(js::get(&snap, "bloxkeep"), "version"), invite.as_deref()), false)),
            "multi" => return Ok(reply(&json!({ "embeds": [multi_embed(l, js::get(&snap, "watch"))] }), false)),
            "robloxstatus" => {
                let status = or(js::get(&snap, "status"), json!({ "code": 100, "parts": [], "incident": null }));
                return Ok(reply(&json!({ "embeds": [status_embed(l, &status)] }), false));
            }
            "error" => {
                let code = opt_of(&js::get(i, "data").clone(), "code");
                return Ok(reply(&error_message(l, &code), false));
            }
            "feed" => return self.feed_command(i).await,
            "online" => {
                // anyone, in the channel; Bloxkeep's developers get it all, seen only by them
                let who = or(js::get(js::get(js::get(i, "member"), "user"), "id"), js::get(js::get(i, "user"), "id").clone());
                if !self.is_developer(&who).await? {
                    return Ok(reply(&online_message(&self.online_now(DAYS_SHOWN)?, None, &Value::Null, false, &[], &[]), false));
                }
                let key = dashboard_key(self.var("DISCORD_TOKEN").as_deref());
                let base = self.var("PUBLIC_URL").filter(|b| !b.is_empty()).unwrap_or_else(|| PUBLIC_URL.into());
                let link = key.map(|k| format!("{base}/online?key={k}"));
                let o = self.online_now(DAYS_SHOWN)?;
                let reach = self.bot_reach().await?;
                let gaps = self.gaps_now(js::now()).await?;
                // (A store that can't be reached leaves the line out, never the card.)
                let pics = crate::itempics::pictures_by_game(&self.env).await.unwrap_or_default();
                return Ok(reply(&online_message(&o, link.as_deref(), &reach, true, &gaps, &pics), true));
            }
            _ => {}
        }
        if !js::truthy(js::get(i, "guild_id")) {
            return Ok(reply(&json!({ "content": r.guild_only }), true));
        }
        // Discord shows these to people who can manage the server only; checked again here all the same.
        if big(js::get(js::get(i, "member"), "permissions"))? & (1 << 5) == 0 {
            return Ok(reply(&json!({ "content": r.no_right }), true));
        }
        let sub = sub_of(i);
        let opt = |n: &str| opt_of(&sub, n);
        let sql = self.sql();
        let guild = js::get(i, "guild_id").clone();
        let locale = or(&or(js::get(i, "guild_locale"), js::get(i, "locale").clone()), "en-US".into());
        let sub_name = js::get(&sub, "name").as_str().unwrap_or("");
        let here = lang(locale.as_str());
        if name == "notify" && sub_name == "set" {
            let channel = opt("channel");
            let role = opt("role");
            let kinds: Vec<(&str, Value)> = ["roblox", "outages", "bloxkeep"].iter().map(|k| (*k, or(&opt(k), Value::Bool(true)))).collect();
            if !kinds.iter().any(|(_, on)| js::truthy(on)) {
                return Ok(reply(&json!({ "content": r.no_kinds }), true));
            }
            // A first post there says what will come, and proves the bot may post in that channel.
            let posted = replies(here);
            let named = kinds.iter().filter(|(_, on)| js::truthy(on)).map(|(k, _)| posted.kind(k).unwrap_or("undefined")).collect::<Vec<_>>().join(", ");
            let hello = api(&self.env, "POST", &format!("/channels/{}/messages", js::string(&channel)), Some(&json!({ "content": (posted.hello)(&named), "allowed_mentions": { "parse": [] } })), &[]).await?;
            if !(200..300).contains(&hello.status_code()) {
                return Ok(reply(&json!({ "content": (r.cant_post)(&js::string(&channel)) }), true));
            }
            let plus = |v: &Value| Value::from(js::truthy(v) as i64);
            sql.exec(
                "INSERT OR REPLACE INTO subs (guild, channel, role, roblox, outages, bloxkeep, locale) VALUES (?, ?, ?, ?, ?, ?, ?)",
                &[guild.clone(), channel.clone(), role.clone(), plus(&kinds[0].1), plus(&kinds[1].1), plus(&kinds[2].1), locale.clone()],
            )?;
            // Each kind goes to one channel: the kinds chosen here leave the server's other channels, emptied ones dropped.
            for (k, on) in &kinds {
                if js::truthy(on) {
                    sql.exec(&format!("UPDATE subs SET {k} = 0 WHERE guild = ? AND channel != ?"), &[guild.clone(), channel.clone()])?;
                }
            }
            sql.exec("DELETE FROM subs WHERE guild = ? AND roblox = 0 AND outages = 0 AND bloxkeep = 0", &[guild.clone()])?;
            let muted = js::truthy(&role) && js::get(js::get(js::get(js::get(js::get(i, "data"), "resolved"), "roles"), &js::string(&role)), "mentionable") == &Value::Bool(false);
            let list = kinds.iter().filter(|(_, on)| js::truthy(on)).map(|(k, _)| r.kind(k).unwrap_or("undefined")).collect::<Vec<_>>().join(", ");
            let role_s = if role.is_null() { None } else { Some(js::string(&role)) };
            let mut content = (r.notify_on)(&js::string(&channel), role_s.as_deref(), &list);
            if muted {
                content += &(r.role_muted)(&js::string(&role));
            }
            return Ok(reply(&json!({ "content": content }), true));
        }
        if name == "notify" && sub_name == "off" {
            sql.exec("DELETE FROM subs WHERE guild = ?", &[guild.clone()])?;
            return Ok(reply(&json!({ "content": r.notify_off }), true));
        }
        if name == "notify" && sub_name == "show" {
            let all = sql.exec("SELECT * FROM subs WHERE guild = ?", &[guild.clone()])?;
            if all.is_empty() {
                return Ok(reply(&json!({ "content": r.notify_none }), true));
            }
            let lines: Vec<String> = all
                .iter()
                .map(|s| {
                    let kinds = ["roblox", "outages", "bloxkeep"].iter().filter(|k| js::truthy(js::get(s, k))).map(|k| r.kind(k).unwrap_or("undefined")).collect::<Vec<_>>().join(", ");
                    let role = js::get(s, "role");
                    (r.notify_on)(&js::string(js::get(s, "channel")), if role.is_null() { None } else { Some(role.as_str().unwrap_or("")) }, &kinds)
                })
                .collect();
            return Ok(reply(&json!({ "content": lines.join("\n") }), true));
        }
        if name == "board" && sub_name == "set" {
            let channel = opt("channel");
            let kind = or(&opt("kind"), "status".into());
            let board = self.board_body(&js::string(&kind), here, &snap).await?;
            let mut res = api(&self.env, "POST", &format!("/channels/{}/messages", js::string(&channel)), Some(&board), &[]).await?;
            if !(200..300).contains(&res.status_code()) {
                return Ok(reply(&json!({ "content": (r.cant_post)(&js::string(&channel)) }), true));
            }
            let message = js::get(&js::json(&mut res).await?, "id").clone();
            sql.exec(
                "INSERT OR REPLACE INTO boards (guild, kind, channel, message, locale, shown) VALUES (?, ?, ?, ?, ?, ?)",
                &[guild.clone(), kind, channel.clone(), message, locale.clone(), board_shown(&board)?.into()],
            )?;
            return Ok(reply(&json!({ "content": (r.board_on)(&js::string(&channel)) }), true));
        }
        if name == "board" && sub_name == "off" {
            sql.exec("DELETE FROM boards WHERE guild = ? AND kind = ?", &[guild.clone(), or(&opt("kind"), "status".into())])?;
            return Ok(reply(&json!({ "content": r.board_off }), true));
        }
        if name == "verify" && sub_name == "set" {
            let channel = opt("channel");
            let role = opt("role");
            if !may_give(&self.env, i, &role).await? {
                return Ok(reply(&json!({ "content": (r.verify_no_right)(&js::string(&role)) }), true));
            }
            let mut res = api(&self.env, "POST", &format!("/channels/{}/messages", js::string(&channel)), Some(&verify_panel(here)), &[]).await?;
            if !(200..300).contains(&res.status_code()) {
                return Ok(reply(&json!({ "content": (r.cant_post)(&js::string(&channel)) }), true));
            }
            let id = js::get(&js::json(&mut res).await?, "id").clone();
            sql.exec("INSERT OR REPLACE INTO verify (guild, channel, role, message) VALUES (?, ?, ?, ?)", &[guild.clone(), channel.clone(), role.clone(), id])?;
            return Ok(reply(&json!({ "content": (r.verify_on)(&js::string(&channel), &js::string(&role)) }), true));
        }
        if name == "verify" && sub_name == "off" {
            sql.exec("DELETE FROM verify WHERE guild = ?", &[guild])?;
            return Ok(reply(&json!({ "content": r.verify_off }), true));
        }
        Ok(reply(&json!({ "content": "?" }), true))
    }

    /**
     * A press on Verify (a new captcha, its picture in `png`), on "Enter the code" (the form), or the code typed in (the
     * role, when right). Everything is seen only by that person; worker.rs sends Discord the answer, with the picture
     * (here as base64, the object's answer being JSON).
     */
    pub async fn component(self: &Rc<Self>, i: &Value) -> R<Value> {
        if let Some(done) = self.help_pressed(i).await? {
            return Ok(json!({ "reply": done }));
        }
        let l = lang(locale_of(i).as_deref());
        let r = replies(l);
        let id = js::get(js::get(i, "data"), "custom_id").as_str().unwrap_or("").to_string();
        let has_id = js::get(js::get(i, "data"), "custom_id").is_string();
        let mine = |data: Value| -> Value {
            let mut d = data;
            d["flags"] = Value::from(64);
            d["allowed_mentions"] = json!({ "parse": [] });
            json!({ "type": 4, "data": d })
        };
        // After the form: the captcha's message itself is changed to say how it went (its picture and button gone).
        let instead = |content: &str| json!({ "type": 7, "data": { "content": content, "embeds": [], "components": [], "attachments": [] } });
        let guild = js::get(i, "guild_id").clone();
        let v = if js::truthy(&guild) { self.sql().exec("SELECT * FROM verify WHERE guild = ?", &[guild.clone()])?.into_iter().next() } else { None };
        let user = js::get(js::get(js::get(i, "member"), "user"), "id").clone();
        let key = format!("{}:{}", if guild.is_null() { "undefined".into() } else { js::string(&guild) }, if user.is_null() { "undefined".into() } else { js::string(&user) });
        let (Some(v), true) = (v, js::truthy(&user)) else { return Ok(json!({ "reply": mine(json!({ "content": r.verify_not_set })) })) };
        let role = js::get(&v, "role").clone();
        if js::get(js::get(i, "member"), "roles").as_array().is_some_and(|rs| rs.contains(&role)) {
            return Ok(json!({ "reply": if has_id && id == "verify-form" { instead(r.verify_already) } else { mine(json!({ "content": r.verify_already })) } }));
        }
        if has_id && id == "verify" {
            let now = js::now();
            let recent: Vec<f64> = self.m.borrow().asked.get(&key).cloned().unwrap_or_default().into_iter().filter(|t| now - t < CAPTCHA_WINDOW).collect();
            if recent.len() >= CAPTCHAS_PER {
                return Ok(json!({ "reply": mine(json!({ "content": r.verify_slow })) }));
            }
            let mut recent = recent;
            recent.push(now);
            self.m.borrow_mut().asked.insert(key.clone(), recent);
            let (code, png) = captcha(self.var("CAPTCHA_CODE").as_deref()).await;
            self.m.borrow_mut().captchas.insert(key, (code, now + CAPTCHA_FOR));
            return Ok(json!({ "reply": mine(captcha_message(l)), "png": js::base64(&png) }));
        }
        if has_id && id == "verify-code" {
            return Ok(json!({ "reply": { "type": 9, "data": code_form(l, CODE_LENGTH) } }));
        }
        if has_id && id == "verify-form" {
            let value = js::get(js::get(js::get(i, "data"), "components").as_array().and_then(|c| c.first()).map(|c| js::get(c, "components")).and_then(|c| c.as_array()).and_then(|c| c.first()).unwrap_or(&Value::Null), "value").clone();
            let typed: String = (if value.is_null() { String::new() } else { js::string(&value) }).chars().filter(|c| !js::js_space(*c)).collect::<String>().to_uppercase();
            let waiting = self.m.borrow_mut().captchas.remove(&key);
            let Some((code, until)) = waiting.filter(|(_, until)| js::now() <= *until) else { return Ok(json!({ "reply": instead(r.verify_expired) })) };
            let _ = until;
            if typed != code {
                return Ok(json!({ "reply": instead(r.verify_wrong) }));
            }
            let reason = js::encode_uri_component("Solved the captcha (/verify)");
            let res = api(&self.env, "PUT", &format!("/guilds/{}/members/{}/roles/{}", js::string(&guild), js::string(&user), js::string(&role)), None, &[("X-Audit-Log-Reason", &reason)]).await?;
            self.log("verified", &format!("{} {}", js::string(&guild), res.status_code()));
            let ok = (200..300).contains(&res.status_code());
            return Ok(json!({ "reply": instead(&if ok { r.verify_done.to_string() } else { (r.verify_cant)(&js::string(&role)) }) }));
        }
        Ok(json!({ "reply": mine(json!({ "content": "?" })) }))
    }

    /** The topics the bot's notes didn't answer in the last 7 days, the most asked first: [{topic, n}]. */
    pub async fn gaps_now(&self, now: f64) -> R<Vec<Value>> {
        let mut counts: Map<String, Value> = Map::new();
        let gaps = self.kv().get("gaps").await?;
        for g in gaps.as_array().cloned().unwrap_or_default() {
            if now - js::number(js::get(&g, "at")) > 7.0 * 86_400_000.0 {
                continue;
            }
            let topic = js::get(&g, "topic").as_str().ok_or_else(|| err("g.topic.toLowerCase is not a function"))?.to_string();
            let key = topic.to_lowercase();
            let seen = counts.entry(key).or_insert_with(|| obj(vec![("topic", topic.into()), ("n", Value::from(0))]));
            seen["n"] = js::n(js::number(&seen["n"]) + 1.0);
        }
        let mut list: Vec<Value> = counts.into_iter().map(|(_, v)| v).collect();
        list.sort_by(|a, b| js::order(js::number(&b["n"]) - js::number(&a["n"])));
        Ok(list)
    }

    /** Bloxkeep's developers: the application's owner, or its team's owner and admins (asked Discord now and then). */
    pub async fn is_developer(&self, who: &Value) -> R<bool> {
        if !js::truthy(who) {
            return Ok(false);
        }
        let stale = self.m.borrow().developers.as_ref().map_or(true, |(_, at)| js::now() - at > DEVELOPERS_RECHECK);
        if stale {
            let mut res = api(&self.env, "GET", "/oauth2/applications/@me", None, &[]).await?;
            let app = js::json_of(&mut res).await.unwrap_or_else(|| json!({}));
            let team = js::get(&app, "team");
            let ids: Vec<Value> = if js::truthy(team) {
                let mut ids = vec![js::get(team, "owner_user_id").clone()];
                for m in js::get(team, "members").as_array().cloned().unwrap_or_default() {
                    if js::get(&m, "role").as_str() == Some("admin") && js::get(&m, "membership_state").as_f64() == Some(2.0) {
                        ids.push(js::get(js::get(&m, "user"), "id").clone());
                    }
                }
                ids
            } else {
                vec![js::get(js::get(&app, "owner"), "id").clone()]
            };
            self.m.borrow_mut().developers = Some((ids.into_iter().filter(js::truthy).collect(), js::now()));
        }
        Ok(self.m.borrow().developers.as_ref().is_some_and(|(ids, _)| ids.contains(who)))
    }

    /** How far the bot reaches, for /online: Discord's approximate counts (none if it's slow, an answer has 3 s) and the PCs linked. */
    pub async fn bot_reach(&self) -> R<Value> {
        let env = self.env.clone();
        let ask = async move {
            match api(&env, "GET", "/applications/@me", None, &[]).await {
                Ok(mut res) => js::json_of(&mut res).await.unwrap_or_else(|| json!({})),
                Err(_) => json!({}),
            }
        };
        let app = js::within(1500.0, None, ask).await.unwrap_or_else(|| json!({}));
        let linked = js::get(&self.sql().exec("SELECT COUNT(*) AS n FROM links", &[])?[0], "n").clone();
        Ok(obj(vec![("servers", js::get(&app, "approximate_guild_count").clone()), ("installs", js::get(&app, "approximate_user_install_count").clone()), ("linked", linked)]))
    }
}
