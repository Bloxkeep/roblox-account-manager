// Game feeds (feeds.rs): what arrives in the hidden feed channels, the cards the apps show, and /feed.
use super::commands::{opt_of, or, reply, sub_of};
use super::{spawn, G, PUBLIC_URL};
use crate::discord::api;
use crate::feeds::{cards_of, game_id, is_notice, make_feed_channel, raw_line, raw_of, CARDS_KEPT, MAX_FEED_SOCKETS, RAW_KEPT};
use crate::js::{self, err, obj, R};
use crate::online::dashboard_key;
use serde_json::{json, Map, Value};
use std::rc::Rc;
use worker::{Response, WebSocketPair};

fn parse(text: &Value) -> R<Value> {
    js::parse(&js::string(text)).ok_or_else(|| err("Unexpected token in JSON"))
}

impl G {
    /** A message (new or edited) in a feed channel, kept as it came; the oldest go past RAW_KEPT. Shown in the apps: its card too. */
    pub fn keep_raw(&self, d: &Value, kind: &str) -> R<()> {
        let sql = self.sql();
        let now = js::now();
        let raw = raw_of(d, kind)?;
        let channel = js::get(d, "channel_id").clone();
        sql.exec("INSERT INTO feed_raw (channel, at, data) VALUES (?, ?, ?)", &[channel.clone(), js::n(now), js::stringify(&raw).into()])?;
        sql.exec(
            "DELETE FROM feed_raw WHERE channel = ? AND rowid NOT IN (SELECT rowid FROM feed_raw WHERE channel = ? ORDER BY rowid DESC LIMIT ?)",
            &[channel.clone(), channel.clone(), js::n(RAW_KEPT)],
        )?;
        // An edit that says nothing of its words (a pin, an embed's picture loading) leaves the card as it was.
        let has = |k: &str| d.get(k).is_some();
        if kind == "edit" && !has("content") && !has("embeds") && !has("components") {
            return Ok(());
        }
        for card in self.keep_card(&js::string(&channel), &raw, now)? {
            self.to_feed_sockets(&obj(vec![("t", "card".into()), ("card", card)]));
        }
        Ok(())
    }

    /**
     * A shown feed's cards for a kept message (the message's id, then id:1, id:2… for the others it holds), stored (the
     * newest CARDS_KEPT); none when the feed isn't shown or it says nothing. An edit that now holds fewer: the rest go.
     */
    pub fn keep_card(&self, channel: &str, raw: &Value, at: f64) -> R<Vec<Value>> {
        let sql = self.sql();
        let feed = sql.exec("SELECT game FROM feeds WHERE channel = ?", &[channel.into()])?.into_iter().next();
        let game = feed.as_ref().map(|f| js::get(f, "game").clone()).unwrap_or(Value::Null);
        if !js::truthy(&game) || !js::truthy(js::get(raw, "id")) || is_notice(raw) {
            return Ok(Vec::new());
        }
        let rid = js::string(js::get(raw, "id"));
        // In the message's order, top first (newest first in the apps, so a millisecond apart).
        let cards: Vec<Value> = cards_of(raw, at)?
            .into_iter()
            .enumerate()
            .map(|(i, made)| {
                let mut c = obj(vec![
                    ("id", if i > 0 { Value::String(format!("{rid}:{i}")) } else { js::get(raw, "id").clone() }),
                    ("src", channel.into()),
                    ("game", game_id(&js::string(&game)).into()),
                    ("at", js::n(at - i as f64)),
                ]);
                crate::ideas::assign(&mut c, &made);
                c
            })
            .collect();
        for card in &cards {
            sql.exec("INSERT OR REPLACE INTO feed_cards (channel, id, at, data) VALUES (?, ?, ?, ?)", &[channel.into(), js::get(card, "id").clone(), js::get(card, "at").clone(), js::stringify(card).into()])?;
        }
        for old in sql.exec("SELECT id FROM feed_cards WHERE channel = ? AND (id = ? OR id LIKE ?)", &[channel.into(), js::get(raw, "id").clone(), format!("{rid}:%").into()])? {
            if !cards.iter().any(|c| js::get(c, "id") == js::get(&old, "id")) {
                self.drop_card(channel, &js::string(js::get(&old, "id")))?;
            }
        }
        sql.exec(
            "DELETE FROM feed_cards WHERE channel = ? AND id NOT IN (SELECT id FROM feed_cards WHERE channel = ? ORDER BY at DESC LIMIT ?)",
            &[channel.into(), channel.into(), js::n(CARDS_KEPT)],
        )?;
        Ok(cards)
    }

    /** A message deleted in a feed channel: its cards go, in the apps too. */
    pub fn drop_card(&self, channel: &str, id: &str) -> R<()> {
        let sql = self.sql();
        for row in sql.exec("SELECT id FROM feed_cards WHERE channel = ? AND (id = ? OR id LIKE ?)", &[channel.into(), id.into(), format!("{id}:%").into()])? {
            let gone = js::get(&row, "id").clone();
            sql.exec("DELETE FROM feed_cards WHERE channel = ? AND id = ?", &[channel.into(), gone.clone()])?;
            self.to_feed_sockets(&obj(vec![("t", "gone".into()), ("id", gone)]));
        }
        Ok(())
    }

    /**
     * What an app is told when it connects (and all of them when a feed is shown or hidden): the games, their sources, the
     * cards.
     */
    pub async fn feeds_now(&self) -> R<Value> {
        let sql = self.sql();
        let mut games: Map<String, Value> = Map::new();
        for f in sql.exec("SELECT channel, game, title, place FROM feeds WHERE game IS NOT NULL ORDER BY at", &[])? {
            let id = game_id(&js::string(js::get(&f, "game")));
            let g = games.entry(id.clone()).or_insert_with(|| obj(vec![("id", id.clone().into()), ("name", js::get(&f, "game").clone()), ("place", Value::Null), ("sources", json!([]))]));
            if g["place"].is_null() {
                g["place"] = js::get(&f, "place").clone();
            }
            let title = or(js::get(&f, "title"), "".into());
            g["sources"].as_array_mut().unwrap().push(obj(vec![("id", js::get(&f, "channel").clone()), ("title", title)]));
        }
        let mut cards = Vec::new();
        for r in sql.exec("SELECT c.data FROM feed_cards c JOIN feeds f ON f.channel = c.channel WHERE f.game IS NOT NULL ORDER BY c.at DESC", &[])? {
            cards.push(parse(js::get(&r, "data"))?);
        }
        Ok(obj(vec![("t", "feeds".into()), ("games", Value::Array(games.into_iter().map(|(_, g)| g).collect())), ("cards", Value::Array(cards))]))
    }

    /** An app listening for game feeds (worker.rs /feeds/connect): no key, it only listens; told everything at once. */
    pub async fn feed_socket(&self) -> R<Response> {
        if self.sockets(Some("feeds")).len() as f64 >= self.num("MAX_FEED_SOCKETS", MAX_FEED_SOCKETS) {
            return Ok(Response::ok("busy")?.with_status(503));
        }
        let now = self.feeds_now().await?;
        let pair = WebSocketPair::new()?;
        self.state().accept_websocket_with_tags(&pair.server, &["feeds"]);
        js::attach(&pair.server, &json!({ "feeds": true }));
        let _ = pair.server.send_with_str(js::stringify(&now));
        Ok(Response::from_websocket(pair.client)?)
    }

    pub fn to_feed_sockets(&self, message: &Value) {
        let text = js::stringify(message);
        for ws in self.sockets(Some("feeds")) {
            let _ = ws.send_with_str(&text); // gone meanwhile
        }
    }

    /** What a feed channel kept, newest first: the dashboard key's /feeds/raw.json, and /feed raw. */
    pub fn feed_raw(&self, channel: &str) -> R<Vec<Value>> {
        let mut out = Vec::new();
        for r in self.sql().exec("SELECT at, data FROM feed_raw WHERE channel = ? ORDER BY rowid DESC", &[channel.into()])? {
            let mut kept = obj(vec![("keptAt", js::iso(js::number(js::get(&r, "at"))).into())]);
            crate::ideas::assign(&mut kept, &parse(js::get(&r, "data"))?);
            out.push(kept);
        }
        Ok(out)
    }

    /** /feed, Bloxkeep's developers only: a hidden channel per source, and what arrived in each. */
    pub async fn feed_command(self: &Rc<Self>, i: &Value) -> R<Value> {
        let mine = |content: String| reply(&json!({ "content": js::cut(&content, 2000) }), true);
        let who = or(js::get(js::get(js::get(i, "member"), "user"), "id"), js::get(js::get(i, "user"), "id").clone());
        if !self.is_developer(&who).await? {
            return Ok(mine("Only Bloxkeep's developers can use this.".into()));
        }
        let guild = js::get(i, "guild_id").clone();
        if !js::truthy(&guild) {
            return Ok(mine("In a server only.".into()));
        }
        let sub = sub_of(i);
        let opt = |n: &str| opt_of(&sub, n);
        let sql = self.sql();
        // Message Content refused before: asked for again (turned on since, perhaps); refused again, the bot goes on without.
        let no_content = self.m.borrow().no_content;
        let content_note = if no_content {
            "\nMessage Content is off: messages arrive, but their text and embeds come empty. Turn it on (Developer Portal → Bot → Message Content Intent); the bot asks for it again at your next /feed."
        } else {
            ""
        };
        if no_content {
            self.m.borrow_mut().no_content = false;
            self.kv().delete("noContent").await?;
            self.drop_ws(4000);
            let me = self.clone();
            spawn(async move {
                me.connect().wait().await;
            });
        }
        let sub_name = js::get(&sub, "name").as_str().unwrap_or("").to_string();
        if sub_name == "new" {
            let mut me = api(&self.env, "GET", "/users/@me", None, &[]).await?;
            let bot = if (200..300).contains(&me.status_code()) { js::get(&js::json(&mut me).await?, "id").clone() } else { Value::Null };
            if !js::truthy(&bot) {
                return Ok(mine("Couldn't ask Discord who the bot is. Try again.".into()));
            }
            let made = make_feed_channel(&self.env, &guild, &bot, &opt("name"), &opt("bot")).await?;
            let error = js::get(&made, "error");
            if error.as_str() == Some("name") {
                return Ok(mine("Give it a name with letters or digits, like shindo-spawn.".into()));
            }
            if js::truthy(error) {
                return Ok(mine(if js::truthy(js::get(&made, "refused")) {
                    "Discord refused: the bot needs Manage Channels in this server (Server Settings → Roles → its role). Give it that, then run this again.".into()
                } else {
                    format!("Discord refused ({}). Try again.", js::string(error))
                }));
            }
            let channel = js::string(js::get(&made, "channel"));
            let name = js::string(js::get(&made, "name"));
            sql.exec("INSERT OR REPLACE INTO feeds (channel, guild, name, at) VALUES (?, ?, ?, ?)", &[channel.clone().into(), guild.clone(), name.clone().into(), js::n(js::now())])?;
            {
                let mut m = self.m.borrow_mut();
                if !m.feeds.contains(&channel) {
                    m.feeds.push(channel.clone());
                }
            }
            let was_made = js::truthy(js::get(&made, "made"));
            self.log("feed", &format!("{} {name}", if was_made { "made" } else { "kept" }));
            let their = js::get(&made, "bot");
            return Ok(mine(format!(
                "{} <#{channel}>, hidden, under Feeds.{} Bring a source into it: Follow their channel into it, or invite their bot and have it post there. Then /feed raw shows what came.{content_note}",
                if was_made { "Made" } else { "Already there:" },
                if js::truthy(their) { format!(" <@{}> may post there.", js::string(their)) } else { String::new() }
            )));
        }
        if sub_name == "list" {
            self.clone().drop_gone_feeds(true).await?;
            let rows = sql.exec(
                "SELECT f.channel, f.name, f.game, f.title, COUNT(r.at) AS n, MAX(r.at) AS last FROM feeds f\n        LEFT JOIN feed_raw r ON r.channel = f.channel WHERE f.guild = ? GROUP BY f.channel ORDER BY f.at",
                &[guild.clone()],
            )?;
            if rows.is_empty() {
                return Ok(mine(format!("No feed channels yet: /feed new makes one.{content_note}")));
            }
            let lines: Vec<String> = rows
                .iter()
                .map(|r| {
                    let n = js::get(r, "n");
                    let kept = if js::truthy(n) { format!("{} kept, last <t:{}:R>", js::string(n), js::num_str((js::number(js::get(r, "last")) / 1000.0).floor())) } else { "nothing yet".into() };
                    let shown = if js::truthy(js::get(r, "game")) { format!(" · in Bloxkeep: {} › {}", js::string(js::get(r, "game")), js::string(js::get(r, "title"))) } else { String::new() };
                    format!("<#{}>: {kept}{shown}", js::string(js::get(r, "channel")))
                })
                .collect();
            return Ok(mine(format!("{}\n{} apps listening.{content_note}", lines.join("\n"), self.sockets(Some("feeds")).len())));
        }
        if sub_name == "prices" {
            let done = self.refresh_prices(true).await?;
            let lines: Vec<String> = done
                .iter()
                .map(|d| {
                    let name = js::string(js::get(js::get(d, "source"), "name"));
                    let n = js::string(js::get(d, "n"));
                    if js::truthy(js::get(d, "error")) {
                        format!("{name}: couldn't read it ({}). The last list stays ({n} items); tried again in an hour.", js::string(js::get(d, "error")))
                    } else {
                        format!("{name}: {n} items{}. Next read in a day.", if js::truthy(js::get(d, "changed")) { ", new in the apps' Wiki tab" } else { ", nothing changed" })
                    }
                })
                .collect();
            let text = lines.join("\n");
            return Ok(mine(if text.is_empty() { "No price lists.".into() } else { text }));
        }
        let channel_v = opt("channel");
        let channel = if channel_v.is_null() { "undefined".to_string() } else { js::string(&channel_v) };
        if !channel_v.is_string() || !self.m.borrow().feeds.contains(&channel) {
            return Ok(mine(format!("<#{channel}> isn't a feed channel. /feed list shows them.")));
        }
        if sub_name == "raw" {
            let kept = self.feed_raw(&channel)?;
            let key = dashboard_key(self.var("DISCORD_TOKEN").as_deref());
            let base = self.var("PUBLIC_URL").filter(|b| !b.is_empty()).unwrap_or_else(|| PUBLIC_URL.into());
            let link = key.map(|k| format!("\nAll of it, as it came: {base}/feeds/raw.json?key={k}&channel={channel}")).unwrap_or_default();
            if kept.is_empty() {
                return Ok(mine(format!("Nothing has arrived in <#{channel}> yet.{content_note}")));
            }
            let mut lines = Vec::new();
            for r in kept.iter().take(8) {
                lines.push(format!("• {}", raw_line(r)?));
            }
            return Ok(mine(format!("<#{channel}>, newest first:\n{}{link}{content_note}", lines.join("\n"))));
        }
        if sub_name == "show" {
            let text = |v: Value| js::trim(&if v.is_null() { String::new() } else { js::string(&v) }).to_string();
            let game = text(opt("game"));
            let title = text(opt("title"));
            let place = opt("place");
            if game_id(&game).is_empty() {
                return Ok(mine("Give the game a name with letters or digits, like Blox Fruits.".into()));
            }
            // The game's place, said once, goes for all its feeds (that game's only: 2026-11-06 Deepwoken's went to Blox Fruits').
            sql.exec("UPDATE feeds SET game = ?, title = ?, place = ? WHERE channel = ?", &[game.clone().into(), title.clone().into(), place.clone(), channel.clone().into()])?;
            if js::truthy(&place) {
                for f in sql.exec("SELECT channel, game FROM feeds WHERE game IS NOT NULL AND channel != ?", &[channel.clone().into()])? {
                    if game_id(&js::string(js::get(&f, "game"))) == game_id(&game) {
                        sql.exec("UPDATE feeds SET place = ? WHERE channel = ?", &[place.clone(), js::get(&f, "channel").clone()])?;
                    }
                }
            }
            // What it kept already shows at once, oldest first.
            sql.exec("DELETE FROM feed_cards WHERE channel = ?", &[channel.clone().into()])?;
            for r in sql.exec("SELECT at, data FROM feed_raw WHERE channel = ? ORDER BY rowid", &[channel.clone().into()])? {
                self.keep_card(&channel, &parse(js::get(&r, "data"))?, js::number(js::get(&r, "at")))?;
            }
            let now = self.feeds_now().await?;
            self.to_feed_sockets(&now);
            let shown = js::number(js::get(&sql.exec("SELECT COUNT(*) AS n FROM feed_cards WHERE channel = ?", &[channel.clone().into()])?[0], "n"));
            self.log("feed", &format!("shown {game} · {title}"));
            return Ok(mine(format!(
                "<#{channel}> shows in Bloxkeep under {game} as “{title}”{}. Open apps get it now.",
                if shown != 0.0 { format!(" ({} already there)", js::num_str(shown)) } else { String::new() }
            )));
        }
        if sub_name == "hide" {
            sql.exec("UPDATE feeds SET game = NULL WHERE channel = ?", &[channel.clone().into()])?;
            sql.exec("DELETE FROM feed_cards WHERE channel = ?", &[channel.clone().into()])?;
            let now = self.feeds_now().await?;
            self.to_feed_sockets(&now);
            return Ok(mine(format!("<#{channel}> no longer shows in Bloxkeep. What it gets is still kept here (/feed raw).")));
        }
        if sub_name == "remove" {
            self.forget_feed(&channel).await?;
            return Ok(mine(format!("<#{channel}> is no longer a feed: what it got is forgotten. The channel itself stays; delete it in Discord if you like.")));
        }
        Ok(mine("Unknown /feed command.".into()))
    }
}
