// The community server: /setup, the trap, #ideas, and the bot that answers in the chat channel (asks.rs).
use super::commands::board_shown;
use super::{spawn, G};
use crate::asks::{
    self, answer, answer_message, help_press, help_words, reads_vietnamese, stuck_line, with_help_buttons, PRIVATE_KEPT, embed_texts, emoji_list, find_gif, gif_message, line_of, mute_notice, name_of, nearest_notes, out_message, pictures_of, place_of, places_of,
    pointer_message, question_of, reaction_of, read_book, search_web, sections_of, spam_line, spam_of, web_query, whole_question, Context, Message, ASKS_PER_DAY, ASKS_PER_PERSON, ASK_GAP,
    BOOK_EVERY, DEVELOPER_TAG, FORGET_AFTER, GAPS_FOR, GAPS_KEPT, GIFS_PER_HOUR, HISTORY, HISTORY_FOR, MUTES_PER_DAY, MUTE_FOR, OUT_EVERY, POINTER_GAP, REACT_MOODS, TOP_EVERY, WEB_PER_DAY, WEB_PER_PERSON,
};
use crate::discord::api;
use crate::ideas::{idea_message, read_features, read_idea, FEATURES_EVERY, IDEAS_PER_DAY, PAID_PER_DAY};
use crate::js::{self, err, obj, R};
use crate::setup::{setup_server, trap_count, trap_embed, TRAP_REASON};
use crate::texts::{lang, presence_lines, words};
use futures::future::{FutureExt, LocalBoxFuture};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;

/** aiOf(env): Workers AI (or the tests' stand-in at AI_URL) is there. */
pub fn has_ai(env: &worker::Env) -> bool {
    js::var(env, "AI_URL").is_some_and(|u| !u.is_empty()) || {
        let ai = js::binding(env, "AI");
        !(ai.is_undefined() || ai.is_null() || ai.as_bool() == Some(false))
    }
}

/** String(name).replace(/[\\*_`~|>]/g, m => `\\${m}`): a name shown as it is in Discord's markdown. */
pub fn escaped(name: &Value) -> String {
    let s = if name.is_null() { String::new() } else { js::string(name) };
    let mut out = String::new();
    for c in s.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '~' | '|' | '>') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/** /\bideas?\b/i: a channel named for ideas. */
pub fn is_ideas_name(name: &str) -> bool {
    static IDEAS: OnceLock<Regex> = OnceLock::new();
    IDEAS.get_or_init(|| Regex::new(&format!(r"(?-u:\b){}(?:{})?(?-u:\b)", js::ci("idea"), js::ci("s"))).unwrap()).is_match(name)
}

/** new Date().toISOString().slice(0, 10) */
pub fn today(now: f64) -> String {
    js::iso(now)[..10].to_string()
}

/** a.some(r => list.includes(r)) for two lists of values. */
fn any_in(a: &Value, list: &Value) -> bool {
    let list = list.as_array().cloned().unwrap_or_default();
    a.as_array().is_some_and(|a| a.iter().any(|r| list.contains(r)))
}

fn status_ok(res: &worker::Response) -> bool {
    (200..300).contains(&res.status_code())
}

impl G {
    /** /setup: answered at once ("thinking"), the work afterwards, its end said in the same answer. */
    pub fn start_setup(self: &Rc<Self>, i: &Value) {
        let me = self.clone();
        let i = i.clone();
        spawn(async move {
            if let Err(e) = me.run_setup(&i).await {
                me.log("setup failed", &js::cut(&js::message(&e), 200));
            }
        });
    }

    pub async fn run_setup(&self, i: &Value) -> R<()> {
        let env = self.env.clone();
        let path = format!("/webhooks/{}/{}/messages/@original", js::string(js::get(i, "application_id")), js::string(js::get(i, "token")));
        let answer = |content: String| {
            let env = env.clone();
            let path = path.clone();
            async move { api(&env, "PATCH", &path, Some(&json!({ "content": js::cut(&content, 2000), "allowed_mentions": { "parse": [] } })), &[]).await.map(|_| ()) }
        };
        // Only Bloxkeep's developers, whoever else manages the server.
        let who = super::commands::or(js::get(js::get(js::get(i, "member"), "user"), "id"), js::get(js::get(i, "user"), "id").clone());
        if !self.is_developer(&who).await? {
            answer("Only Bloxkeep's developers can set up a server with this.".into()).await?;
            return Ok(());
        }
        let mut me = api(&self.env, "GET", "/users/@me", None, &[]).await?;
        let bot = js::get(&js::json(&mut me).await?, "id").clone();
        let guild = js::get(i, "guild_id").clone();
        let who_s = if who.is_null() { None } else { Some(js::string(&who)) };
        let mut result = setup_server(&self.env, &js::string(&guild), &js::string(&bot), who_s.as_deref()).await?;
        let trap = js::get(&result, "trap").clone();
        self.sql().exec(
            "INSERT OR REPLACE INTO traps (guild, channel, exempt, owner, log) VALUES (?, ?, ?, ?, ?)",
            &[guild.clone(), js::get(&trap, "channel").clone(), js::stringify(js::get(&trap, "exempt")).into(), js::get(&trap, "owner").clone(), js::get(&result, "modLog").clone()],
        )?;
        self.m.borrow_mut().traps.insert(
            js::string(&guild),
            obj(vec![
                ("guild", guild.clone()),
                ("channel", js::get(&trap, "channel").clone()),
                ("exempt", js::get(&trap, "exempt").clone()),
                ("owner", js::get(&trap, "owner").clone()),
                ("log", js::get(&result, "modLog").clone()),
            ]),
        );
        let count = js::get(&result, "count").clone();
        if js::truthy(&count) && Some(js::string(&guild)) == self.var("COMMUNITY_GUILD") && guild.is_string() {
            let mut c = count.clone();
            c["at"] = Value::from(0);
            c["looked"] = js::n(js::now());
            self.kv().put("countChannel", &c).await?;
        }
        // The bot's own news: Roblox builds and outages in #roblox-updates, pinging @Roblox updates, with its board there,
        // pinned; new Bloxkeep versions in #bloxkeep-updates (in #roblox-updates when there is none).
        let updates = js::get(&result, "updates").clone();
        let releases = js::get(&result, "releases").clone();
        if js::truthy(&updates) {
            let sql = self.sql();
            let apart = js::truthy(&releases) && releases != updates;
            sql.exec(
                "INSERT OR REPLACE INTO subs (guild, channel, role, roblox, outages, bloxkeep, locale) VALUES (?, ?, ?, 1, 1, ?, ?)",
                &[guild.clone(), updates.clone(), js::get(&result, "pings").clone(), Value::from(i64::from(!apart)), "en-US".into()],
            )?;
            if apart {
                sql.exec("UPDATE subs SET bloxkeep = 0 WHERE guild = ? AND channel != ?", &[guild.clone(), releases.clone()])?;
                sql.exec(
                    "INSERT INTO subs (guild, channel, role, roblox, outages, bloxkeep, locale) VALUES (?, ?, NULL, 0, 0, 1, ?) ON CONFLICT (guild, channel) DO UPDATE SET bloxkeep = 1",
                    &[guild.clone(), releases.clone(), "en-US".into()],
                )?;
                sql.exec("DELETE FROM subs WHERE guild = ? AND roblox = 0 AND outages = 0 AND bloxkeep = 0", &[guild.clone()])?;
            }
            if sql.exec("SELECT guild FROM boards WHERE guild = ? AND kind = 'status'", &[guild.clone()])?.is_empty() {
                let snap = self.snapshot().await?;
                let board = self.board_body("status", lang(Some("en-US")), &snap).await?;
                let u = js::string(&updates);
                let mut res = api(&self.env, "POST", &format!("/channels/{u}/messages"), Some(&board), &[]).await?;
                if status_ok(&res) {
                    let message = js::get(&js::json(&mut res).await?, "id").clone();
                    sql.exec(
                        "INSERT OR REPLACE INTO boards (guild, kind, channel, message, locale, shown) VALUES (?, 'status', ?, ?, ?, ?)",
                        &[guild.clone(), updates.clone(), message.clone(), "en-US".into(), board_shown(&board)?.into()],
                    )?;
                    api(&self.env, "PUT", &format!("/channels/{u}/pins/{}", js::string(&message)), None, &[]).await?;
                    result["made"].as_array_mut().ok_or_else(|| err("result.made.push is not a function"))?.push("board in #roblox-updates".into());
                } else {
                    result["failed"].as_array_mut().ok_or_else(|| err("result.failed.push is not a function"))?.push(format!("board: HTTP {}", res.status_code()).into());
                }
            }
        }
        let list = |k: &str| -> Vec<String> { js::get(&result, k).as_array().cloned().unwrap_or_default().iter().map(js::string).collect() };
        let (made, failed) = (list("made"), list("failed"));
        self.log("setup", &format!("{} made, {} failed", made.len(), failed.len()));
        let mut lines = vec![if made.is_empty() { "Done: everything was already there.".to_string() } else { format!("Done. Made: {}.", made.join(", ")) }];
        if !failed.is_empty() {
            lines.push(format!("Couldn't: {}", failed.join("; ")));
        }
        answer(lines.join("\n")).await
    }

    /**
     * A message in a server: posted in that server's trap channel by anyone but its owner, a moderator, an admin or a
     * bot, it gets its sender banned, with their messages from the last hour deleted, and says so in #mod-log.
     */
    pub async fn trap(self: &Rc<Self>, d: &Value) -> R<()> {
        let guild = js::get(d, "guild_id");
        let t = if js::truthy(guild) { self.m.borrow().traps.get(&js::string(guild)).cloned() } else { None };
        let author = js::get(d, "author");
        let Some(t) = t else { return Ok(()) };
        if js::get(d, "channel_id") != js::get(&t, "channel") || js::truthy(js::get(author, "bot")) || js::truthy(js::get(d, "webhook_id")) {
            return Ok(());
        }
        let user = js::get(author, "id").clone();
        if !js::truthy(&user) || &user == js::get(&t, "owner") || any_in(js::get(js::get(d, "member"), "roles"), js::get(&t, "exempt")) {
            return Ok(());
        }
        let key = format!("{}/{}", js::string(guild), js::string(&user));
        if self.m.borrow().banned.contains(&key) {
            return Ok(()); // several messages at once: one ban
        }
        self.m.borrow_mut().banned.insert(key.clone());
        let me = self.clone();
        let k = key.clone();
        super::later(10.0 * 60_000.0, async move {
            me.m.borrow_mut().banned.remove(&k);
        });
        let reason = js::encode_uri_component(TRAP_REASON);
        let res = api(&self.env, "PUT", &format!("/guilds/{}/bans/{}", js::string(guild), js::string(&user)), Some(&json!({ "delete_message_seconds": 3600 })), &[("X-Audit-Log-Reason", &reason)]).await?;
        self.log("trap", &format!("{} HTTP {}", js::string(guild), res.status_code()));
        let ok = status_ok(&res);
        let channel = js::string(js::get(&t, "channel"));
        if ok {
            let _ = self.count_trapped(&js::string(guild), &channel).await;
        }
        let log = js::get(&t, "log");
        if !js::truthy(log) {
            return Ok(());
        }
        let name = escaped(js::get(author, "username"));
        let u = js::string(&user);
        let description = format!("<@{u}> ({name}) posted in <#{channel}>.")
            + &if ok { " Their messages from the last hour were deleted.".to_string() } else { format!(" Discord answered HTTP {}: the bot needs Ban Members, and its role above the member's roles.", res.status_code()) };
        api(
            &self.env,
            "POST",
            &format!("/channels/{}/messages", js::string(log)),
            Some(&json!({
                "embeds": [{
                    "title": if ok { "Banned by the trap" } else { "The trap couldn't ban" },
                    "color": if ok { 0xED4245 } else { 0xFEE75C },
                    "description": description,
                    "footer": { "text": "Bloxkeep · Trap" }, "timestamp": js::iso(js::now()),
                }],
                "allowed_mentions": { "parse": [] },
            })),
            &[],
        )
        .await?;
        Ok(())
    }

    /**
     * A new post in the community server's #ideas forum (its first message has the thread's own id): Workers AI reads
     * it once (ideas.rs) and the bot answers in the thread, then puts 👍 and 👎 on the post for votes.
     */
    pub async fn idea(self: Rc<Self>, d: &Value) -> R<()> {
        let guild = self.var("COMMUNITY_GUILD").filter(|g| !g.is_empty());
        let author = js::get(d, "author");
        let Some(guild) = guild else { return Ok(()) };
        if !has_ai(&self.env) || js::get(d, "guild_id").as_str() != Some(guild.as_str()) || js::get(d, "id") != js::get(d, "channel_id") || js::truthy(js::get(author, "bot")) || js::truthy(js::get(d, "webhook_id")) {
            return Ok(());
        }
        let id = js::string(js::get(d, "id"));
        if self.m.borrow().ideas_seen.contains(&id) || js::truthy(&self.kv().get(&format!("idea:{id}")).await?) {
            return Ok(());
        }
        self.m.borrow_mut().ideas_seen.insert(id.clone());
        let Some(forum) = self.ideas_forum().await? else { return Ok(()) };
        let channel = js::string(js::get(d, "channel_id"));
        let mut res = api(&self.env, "GET", &format!("/channels/{channel}"), None, &[]).await?;
        let thread = if status_ok(&res) { js::json(&mut res).await? } else { Value::Null };
        if js::get(&thread, "parent_id") != js::get(&forum, "id") {
            return Ok(());
        }
        self.kv().put(&format!("idea:{id}"), &js::n(js::now())).await?;
        let day = today(js::now());
        let used = self.kv().get("ideas-day").await?;
        let count = if js::get(&used, "day").as_str() == Some(day.as_str()) { js::number(js::get(&used, "count")) } else { 0.0 };
        if count >= self.num_or("IDEAS_PER_DAY", IDEAS_PER_DAY as f64) {
            self.log("idea", &format!("skipped {id}: the day's {} ideas are used", js::num_str(count)));
            return Ok(());
        }
        self.kv().put("ideas-day", &obj(vec![("day", day.into()), ("count", js::n(count + 1.0))])).await?;
        {
            let env = self.env.clone();
            let path = format!("/channels/{channel}/typing");
            spawn(async move {
                let _ = api(&env, "POST", &path, None, &[]).await;
            });
        }
        let names: HashMap<String, Value> = js::get(&forum, "available_tags").as_array().cloned().unwrap_or_default().iter().map(|t| (js::string(js::get(t, "id")), js::get(t, "name").clone())).collect();
        let tags: Vec<Value> = js::get(&thread, "applied_tags").as_array().cloned().unwrap_or_default().iter().filter_map(|i| names.get(&js::string(i)).cloned()).filter(js::truthy).collect();
        let text_of = |v: &Value| if v.is_null() { String::new() } else { js::string(v) };
        let post = obj(vec![("title", text_of(js::get(&thread, "name")).into()), ("text", text_of(js::get(d, "content")).into()), ("tags", Value::Array(tags))]);
        let features = self.features().await;
        let book = self.book().await;
        let me = self.clone();
        let may_pay = move || -> LocalBoxFuture<'_, R<bool>> {
            let me = me.clone();
            async move { me.may_pay().await }.boxed_local()
        };
        let idea = read_idea(&self.env, &features, &post, &book, Some(&may_pay)).await?;
        let sent = api(&self.env, "POST", &format!("/channels/{channel}/messages"), Some(&idea_message(&idea, &id)), &[]).await?;
        let mut reacted = Vec::new();
        for emoji in ["👍", "👎"] {
            reacted.push(api(&self.env, "PUT", &format!("/channels/{channel}/messages/{id}/reactions/{}/@me", js::encode_uri_component(emoji)), None, &[]).await?.status_code());
        }
        let missed = js::get(&idea, "missed");
        self.log(
            "idea",
            &(format!(
                "{id} {} {} by {}{}: answer HTTP {}, votes HTTP {}",
                js::string(js::get(&idea, "lang")),
                js::string(js::get(&idea, "size")),
                js::string(js::get(&idea, "by")),
                if js::truthy(missed) { format!(" ({})", js::string(missed)) } else { String::new() },
                sent.status_code(),
                reacted.iter().map(|s| s.to_string()).collect::<Vec<_>>().join("/")
            ) + if sent.status_code() == 403 { " (the bot needs Send Messages in Threads in #ideas)" } else { "" }
                + if reacted.contains(&403) { " (the bot needs Add Reactions in #ideas)" } else { "" }),
        );
        Ok(())
    }

    /**
     * The community server's channels, asked Discord at most hourly; the last list while it can't be. A message from a
     * channel the list doesn't have (one made or remade since) asks again, at most once a minute (posts in forums, which
     * the list never has, would otherwise ask on every message).
     */
    pub async fn community_channels(&self, seen: Option<&Value>) -> R<Vec<Value>> {
        let (age, unknown) = {
            let m = self.m.borrow();
            let age = match m.channels_at {
                Some(at) if at != 0.0 => js::now() - at,
                _ => f64::INFINITY,
            };
            let unknown = seen.is_some_and(|s| js::truthy(s)) && m.channels_list.as_array().is_some_and(|l| !l.iter().any(|c| Some(js::get(c, "id")) == seen));
            (age, unknown)
        };
        if age < 3600_000.0 && !(unknown && age >= 60_000.0) {
            return Ok(self.m.borrow().channels_list.as_array().cloned().unwrap_or_default());
        }
        let guild = self.var("COMMUNITY_GUILD").unwrap_or_else(|| "undefined".into());
        let mut res = api(&self.env, "GET", &format!("/guilds/{guild}/channels"), None, &[]).await?;
        if status_ok(&res) {
            let list = js::json(&mut res).await?;
            let mut m = self.m.borrow_mut();
            m.channels_list = list;
            m.channels_at = Some(js::now());
        }
        Ok(self.m.borrow().channels_list.as_array().cloned().unwrap_or_default())
    }

    /** The community server's #ideas forum (its id and tags). */
    pub async fn ideas_forum(&self) -> R<Option<Value>> {
        Ok(self.community_channels(None).await?.into_iter().find(|c| js::get(c, "type").as_f64() == Some(15.0) && is_ideas_name(js::get(c, "name").as_str().unwrap_or(""))))
    }

    /** What Bloxkeep does now, for the model: the README's features, read again every few hours. */
    pub async fn features(&self) -> String {
        {
            let m = self.m.borrow();
            if let Some(t) = m.features_text.as_ref().filter(|t| !t.is_empty()) {
                if js::now() - m.features_at < FEATURES_EVERY {
                    return t.clone();
                }
            }
        }
        match read_features(&self.env).await {
            Ok(t) => {
                let mut m = self.m.borrow_mut();
                m.features_text = Some(t);
                m.features_at = js::now();
            }
            Err(e) => self.log("idea", &format!("README not read: {}", js::message(&e))),
        }
        self.m.borrow().features_text.clone().unwrap_or_default()
    }

    /**
     * Whether the paid model (ideas.rs complete) may answer once more today: true, and counted, while the day's
     * PAID_PER_DAY (UTC) aren't used; the first time they are, a log line says so.
     */
    pub async fn may_pay(&self) -> R<bool> {
        let day = today(js::now());
        let most = self.num_or("PAID_PER_DAY", PAID_PER_DAY as f64);
        let used = self.kv().get("paid-day").await?;
        let n = if js::get(&used, "day").as_str() == Some(day.as_str()) { js::get(&used, "n").clone() } else { Value::from(0) };
        let full = js::truthy(js::get(&used, "full"));
        if js::number(&n) >= most {
            if !full {
                self.kv().put("paid-day", &obj(vec![("day", day.clone().into()), ("n", n.clone()), ("full", Value::Bool(true))])).await?;
            }
            if !full {
                self.log("ask", &format!("the day's {} paid answers are used: only the free model answers until tomorrow (UTC)", js::num_str(most)));
            }
            return Ok(false);
        }
        self.kv().put("paid-day", &obj(vec![("day", day.into()), ("n", js::n(js::number(&n) + 1.0))])).await?;
        Ok(true)
    }

    /** Roblox's most played games now (asks.rs top_games), read at most every TOP_EVERY; empty when Roblox can't be read. */
    pub async fn top_games(&self) -> Vec<String> {
        {
            let m = self.m.borrow();
            if let Some(at) = m.top_at.filter(|a| *a != 0.0) {
                if js::now() - at < TOP_EVERY {
                    return m.top_list.clone().unwrap_or_default();
                }
            }
        }
        match asks::top_games(&self.env).await {
            Ok(list) => self.m.borrow_mut().top_list = Some(list),
            Err(e) => self.log("ask", &format!("top games not read: {}", js::message(&e))),
        }
        self.m.borrow_mut().top_at = Some(js::now());
        self.m.borrow().top_list.clone().unwrap_or_default()
    }

    /**
     * The book's notes closest to a message (asks.rs nearest_notes), often none. The notes' vectors are made once for each
     * book read and kept in the object. Nothing when Workers AI can't be asked: the whole book is still there.
     */
    pub async fn near_notes(&self, book: &str, question: &str, whole: &str) -> Vec<Value> {
        // Their own words first; with the message before them only when those find nothing, or a new question would be
        // looked up as the last one. Both in one call.
        let mut texts: Vec<String> = Vec::new();
        for t in [question, whole] {
            let t = js::slice(t, 0, Some(1000));
            if js::len16(&t) >= 3 && !texts.contains(&t) {
                texts.push(t);
            }
        }
        if book.is_empty() || whole.is_empty() || texts.is_empty() {
            return Vec::new();
        }
        let tried: R<Vec<Value>> = async {
            let same = self.m.borrow().notes_of.as_ref().is_some_and(|(b, _, _)| b == book);
            if !same {
                let notes = sections_of(book);
                let texts: Vec<String> = notes.iter().map(|n| js::string(js::get(n, "text"))).collect();
                let vectors = embed_texts(&self.env, &texts).await?;
                self.m.borrow_mut().notes_of = Some((book.to_string(), notes, vectors));
            }
            let got = embed_texts(&self.env, &texts).await?;
            let m = self.m.borrow();
            let (_, notes, vectors) = m.notes_of.as_ref().unwrap();
            Ok(got.iter().map(|v| nearest_notes(notes, vectors, v)).find(|n| !n.is_empty()).unwrap_or_default())
        }
        .await;
        match tried {
            Ok(n) => n,
            Err(e) => {
                self.log("ask", &format!("notes not searched: {}", js::message(&e)));
                Vec::new()
            }
        }
    }

    /**
     * A web search before the answer (asks.rs search_web) for a message the book has no note for and that asks something
     * (web_query): {query, lines} found, {why} when it wasn't searched, or null when there's nothing to search. Within the
     * day's WEB_PER_DAY in all (kept on disk) and WEB_PER_PERSON for one person; none for the rest of the day once Exa says
     * the month's searches are used (HTTP 402).
     */
    pub async fn web_search(&self, text: &str, history: &[String], name: &str, who: &str, day: &str, notes: &[Value]) -> R<Value> {
        if self.var("EXA_API_KEY").filter(|k| !k.is_empty()).is_none() || !notes.is_empty() {
            return Ok(Value::Null);
        }
        let query = web_query(text, history, name);
        if query.is_empty() {
            return Ok(Value::Null);
        }
        if self.m.borrow().web_out.as_deref() == Some(day) {
            return Ok(json!({ "why": "Exa's searches are used" }));
        }
        let used = self.kv().get("web-day").await?;
        let count = if js::get(&used, "day").as_str() == Some(day) { js::number(js::get(&used, "n")) } else { 0.0 };
        if count >= self.num_or("WEB_PER_DAY", WEB_PER_DAY as f64) {
            return Ok(json!({ "why": format!("the day's {} searches are used", js::num_str(count)) }));
        }
        let theirs = {
            let mut m = self.m.borrow_mut();
            if m.web_by.as_ref().map(|(d, _)| d.as_str()) != Some(day) {
                m.web_by = Some((day.to_string(), HashMap::new()));
            }
            m.web_by.as_ref().unwrap().1.get(who).copied().unwrap_or(0)
        };
        if theirs >= WEB_PER_PERSON {
            return Ok(json!({ "why": format!("their {theirs} searches today are used") }));
        }
        self.m.borrow_mut().web_by.as_mut().unwrap().1.insert(who.to_string(), theirs + 1);
        self.kv().put("web-day", &obj(vec![("day", day.into()), ("n", js::n(count + 1.0))])).await?;
        match search_web(&self.env, &query).await {
            Ok(lines) => Ok(obj(vec![("query", query.into()), ("lines", Value::Array(lines.into_iter().map(Value::String).collect()))])),
            Err(e) => {
                let message = js::message(&e);
                if message.ends_with("HTTP 402") {
                    self.m.borrow_mut().web_out = Some(day.to_string());
                }
                Ok(json!({ "why": message }))
            }
        }
    }

    /** The knowledge book (asks.rs), read again every BOOK_EVERY; the last one read while it can't be. */
    pub async fn book(&self) -> String {
        {
            let m = self.m.borrow();
            if let Some(at) = m.book_at.filter(|a| *a != 0.0) {
                if js::now() - at < BOOK_EVERY {
                    return m.book_text.clone().unwrap_or_default();
                }
            }
        }
        match read_book(&self.env).await {
            Ok(t) => self.m.borrow_mut().book_text = Some(t),
            Err(e) => self.log("ask", &format!("book not read: {}", js::message(&e))),
        }
        self.m.borrow_mut().book_at = Some(js::now());
        self.m.borrow().book_text.clone().unwrap_or_default()
    }

    /**
     * A message in the community server where the bot talks (asks.rs): every message in the chat channel that isn't
     * for someone else, a mention in a #help post; a mention anywhere else gets a pointer. Not a new #ideas post (idea
     * answers those). One per person every ASK_GAP. Past ASKS_PER_DAY answers a day, or ASKS_PER_PERSON for one person (not
     * Bloxkeep's developers), only the free models answer: never the paid one, never silence because of a count.
     */
    pub async fn ask(self: Rc<Self>, d: &Value) -> R<()> {
        let guild = self.var("COMMUNITY_GUILD").filter(|g| !g.is_empty());
        let me_id = self.var("DISCORD_APP_ID").unwrap_or_default();
        let me = Value::String(me_id.clone());
        let author = js::get(d, "author");
        let who_v = js::get(author, "id").clone();
        let Some(guild) = guild else { return Ok(()) };
        if !has_ai(&self.env) || js::get(d, "guild_id").as_str() != Some(guild.as_str()) || js::truthy(js::get(author, "bot")) || js::truthy(js::get(d, "webhook_id")) || !js::truthy(&who_v) {
            return Ok(());
        }
        let who = js::string(&who_v);
        let id = js::string(js::get(d, "id"));
        let channel = js::string(js::get(d, "channel_id"));
        // A message is looked at once, also across a restart: a deploy or eviction loses the object's memory, and the
        // resumed connection then hands over again what came since the last saved sequence number (a message answered
        // twice, a person muted and told so twice). The ids it went on to answer are kept in storage.
        if self.m.borrow().asks_seen.is_none() {
            let kept = self.kv().get("asks-seen").await?;
            let mut seen: Vec<String> = Vec::new();
            for k in kept.as_array().cloned().unwrap_or_default() {
                let k = js::string(&k);
                if !seen.contains(&k) {
                    seen.push(k);
                }
            }
            // `this.asksSeen ??= new Set(await …)`: assigned once the read is done, over one a message read meanwhile made.
            self.m.borrow_mut().asks_seen = Some(seen);
        }
        {
            let mut m = self.m.borrow_mut();
            let seen = m.asks_seen.as_mut().unwrap();
            if seen.contains(&id) {
                return Ok(());
            }
            seen.push(id.clone());
            if seen.len() > 500 {
                let from = seen.len() - 100;
                *seen = seen[from..].to_vec();
            }
        }
        let seen_kept = || -> Value {
            let m = self.m.borrow();
            let seen = m.asks_seen.as_ref().unwrap();
            let from = seen.len().saturating_sub(100);
            Value::Array(seen[from..].iter().cloned().map(Value::String).collect())
        };
        let mentions = js::get(d, "mentions").as_array().cloned().unwrap_or_default();
        let mentioned = mentions.iter().any(|u| js::get(u, "id") == &me);
        let places = places_of(&self.community_channels(Some(js::get(d, "channel_id"))).await?);
        let mut place = "chat";
        // "Still stuck" pressed under an answer: asked again by the button (help_pressed), not a message to weigh up.
        let again = js::truthy(js::get(d, "stuck"));
        let private = self.private_threads().await?.iter().any(|(t, _)| *t == channel);
        if private || again {
            place = if private { "private" } else if Some(js::get(d, "channel_id")) == places.get("chat") { "chat" } else { "help" };
            let to_others = !again && mentions.iter().any(|u| js::get(u, "id") != &me);
            if to_others {
                return Ok(());
            }
        } else if Some(js::get(d, "channel_id")) != places.get("chat") {
            if !mentioned {
                return Ok(());
            }
            let mut res = api(&self.env, "GET", &format!("/channels/{channel}"), None, &[]).await?;
            let parent = if status_ok(&res) { js::get(&js::json(&mut res).await?, "parent_id").clone() } else { Value::Null };
            let parent = if parent.is_null() { None } else { Some(js::string(&parent)) };
            place = place_of(&places, &channel, parent.as_deref(), js::get(d, "id") == js::get(d, "channel_id"));
            if place == "idea" {
                return Ok(());
            }
            if place == "other" {
                let now = js::now();
                let last = self.m.borrow().pointed_at.get(&who).copied().unwrap_or(0.0);
                if now - last >= POINTER_GAP {
                    self.m.borrow_mut().pointed_at.insert(who.clone(), now);
                    let sent = api(&self.env, "POST", &format!("/channels/{channel}/messages"), Some(&pointer_message(&places, &id)), &[]).await?;
                    self.log("ask", &format!("{id} outside the places: pointer HTTP {}", sent.status_code()));
                }
                return Ok(());
            }
        } else {
            // In the chat channel, people talking to each other are left alone, and so is a message with no words.
            let refd = js::get(d, "referenced_message");
            let to_others = mentions.iter().any(|u| js::get(u, "id") != &me && !js::truthy(js::get(u, "bot")))
                || (js::truthy(refd) && js::get(js::get(refd, "author"), "id") != &me && !js::truthy(js::get(js::get(refd, "author"), "bot")));
            if !mentioned && to_others {
                return Ok(());
            }
            let empty = |k: &str| js::get(d, k).as_array().map_or(true, |a| a.is_empty());
            if question_of(js::get(d, "content"), &me_id).is_empty() && empty("attachments") && empty("sticker_items") {
                return Ok(());
            }
        }

        let now = js::now();
        let last = self.m.borrow().asked_at.get(&who).copied().unwrap_or(0.0);
        // Spam, measured: a short time out and one light line, instead of an answer.
        let content = js::get(d, "content");
        let text = js::trim(&if content.is_null() { String::new() } else { js::string(content) }).to_lowercase();
        let text = if text.is_empty() {
            js::get(d, "sticker_items").as_array().cloned().unwrap_or_default().iter().map(|s| { let i = js::get(s, "id"); if i.is_null() { String::new() } else { js::string(i) } }).collect::<Vec<_>>().join(",")
        } else {
            text
        };
        let said: Vec<Value> = {
            let mut m = self.m.borrow_mut();
            let mut said: Vec<Value> = m.said.get(&who).cloned().unwrap_or_default().into_iter().filter(|x| now - js::number(js::get(x, "at")) < 120_000.0).collect();
            said.push(obj(vec![("at", js::n(now)), ("text", text.into())]));
            let from = said.len().saturating_sub(10);
            m.said.insert(who.clone(), said[from..].to_vec());
            if m.said.len() > 300 {
                m.said.retain(|_, list| now - list.last().map(|x| js::number(js::get(x, "at"))).unwrap_or(0.0) <= 120_000.0);
            }
            said
        };
        let content_s = if content.is_null() { String::new() } else { js::string(content) };
        let spam = if again { String::new() } else { spam_of(&said, now) };
        let spam_until = if !spam.is_empty() { self.mute(d, &format!("spam: {spam}")).await? } else { None };
        if let Some(until) = spam_until {
            self.kv().put("asks-seen", &seen_kept()).await?;
            let line = api(&self.env, "POST", &format!("/channels/{channel}/messages"), Some(&spam_line(&content_s, "", &id, &mute_notice(&who, until, &[&content_s]))), &[]).await?;
            self.log("ask", &format!("{id} {place}: muted for spam ({spam}), line HTTP {}", line.status_code()));
            return Ok(());
        }
        if !again && now - last < self.num_or("ASK_GAP_MS", ASK_GAP) {
            self.log("ask", &format!("skipped {id}: the same person wrote {} s ago", js::num_str(((now - last) / 1000.0 + 0.5).floor())));
            return Ok(());
        }
        let day = today(now);
        let used = self.kv().get("asks-day").await?;
        let count = if js::get(&used, "day").as_str() == Some(day.as_str()) { js::number(js::get(&used, "count")) } else { 0.0 };
        let person = self.kv().get(&format!("who:{who}")).await?;
        let theirs = if js::get(&person, "day").as_str() == Some(day.as_str()) { js::number(js::get(&person, "n")) } else { 0.0 };
        let free_only = if count >= self.num_or("ASKS_PER_DAY", ASKS_PER_DAY as f64) {
            format!("the day's {} answers are used", js::num_str(count))
        } else if theirs >= self.num_or("ASKS_PER_PERSON", ASKS_PER_PERSON as f64) && !self.is_developer(&who_v).await? {
            format!("their {} answers today are used", js::num_str(theirs))
        } else {
            String::new()
        };
        self.m.borrow_mut().asked_at.insert(who.clone(), now);
        self.kv().put("asks-seen", &seen_kept()).await?;
        self.m.borrow_mut().asked_at.retain(|_, at| now - *at <= ASK_GAP);
        self.kv().put("asks-day", &obj(vec![("day", day.clone().into()), ("count", js::n(count + 1.0))])).await?;
        if js::get(&used, "day").as_str() != Some(day.as_str()) {
            let me = self.clone();
            spawn(async move {
                let _ = me.forget_old_people(now).await;
            });
        }
        {
            let env = self.env.clone();
            let path = format!("/channels/{channel}/typing");
            spawn(async move {
                let _ = api(&env, "POST", &path, None, &[]).await;
            });
        }

        let question = question_of(content, &me_id);
        let attachments = js::get(d, "attachments").clone();
        let name = name_of(d);
        let ((history, notes), emojis, book, features, snap, pictures, top) = futures::join!(
            async {
                let (history, book) = futures::join!(self.recent_lines(d, place, now), self.book());
                let asked = history.as_ref().map(|h| whole_question(&question, h, &name)).unwrap_or_else(|_| question.clone());
                (history, self.near_notes(&book, &question, &asked).await)
            },
            self.community_emojis(),
            self.book(),
            self.features(),
            async { self.snapshot().await.unwrap_or(Value::Null) },
            pictures_of(&attachments),
            self.top_games(),
        );
        let history = history?;
        let emojis = emojis?;
        let web = self.web_search(&question, &history, &name, &who, &day, &notes).await?;
        let no_mute = if place == "chat" && js::truthy(&person) { self.mute_block(d).await? } else { String::new() };
        let mut live = vec![format!("Today: {day} (UTC).")];
        let lines = presence_lines(&snap, self.count_here(now));
        live.extend(lines[..lines.len().saturating_sub(1)].iter().cloned());
        if !top.is_empty() {
            live.push(String::new());
            live.push("Most played on Roblox now (Roblox's Top Playing Now chart, players in game):".into());
            live.extend(top.iter().cloned());
        }
        let commands = words("en").cmds.iter().map(|(c, t)| format!("{c}: {t}")).collect::<Vec<_>>().join("\n")
            + "\n/pc status, /pc stats, /pc preset, /pc close, /pc switch, /pc screenshot, /pc watch, /pc link, /pc unlink";
        let web_lines: Vec<String> = js::get(&web, "lines").as_array().map(|l| l.iter().map(js::string).collect()).unwrap_or_default();
        let web_query_s = js::get(&web, "query").as_str().unwrap_or("").to_string();
        let context = Context { book: book.clone(), features, live: live.join("\n"), places: places.clone(), commands, emoji: emoji_list(&emojis) };
        let never = || -> LocalBoxFuture<'_, R<bool>> { async { Ok(false) }.boxed_local() };
        let me2 = self.clone();
        let pay = move || -> LocalBoxFuture<'_, R<bool>> {
            let me = me2.clone();
            async move { me.may_pay().await }.boxed_local()
        };
        let message = if again { stuck_line(&name, &question) } else { self.tagged_line(d, &me_id).await };
        // What the answer goes under: their message, also when a button asked again.
        let under = if again { js::string(js::get(d, "stuck")) } else { id.clone() };
        let got = answer(
            &self.env,
            &context,
            Message {
                history: &history,
                message: &message,
                name: &name,
                person: &person,
                place,
                pictures: Some(&pictures),
                notes: &notes,
                web: if web.is_null() || js::get(&web, "lines").is_null() { None } else { Some((&web_query_s, &web_lines)) },
                no_mute: &no_mute,
                may_pay: if free_only.is_empty() { Some(&pay) } else { Some(&never) },
                now,
            },
        )
        .await;
        let note_s = js::get(&person, "note").as_str().unwrap_or("").to_string();
        let mut got = match got {
            Ok(g) => g,
            Err(e) => {
                // No model could answer: say so (once an hour per person) instead of going quiet.
                let told = self.m.borrow().told_out.get(&who).copied().unwrap_or(0.0);
                if now - told >= OUT_EVERY {
                    {
                        let mut m = self.m.borrow_mut();
                        m.told_out.retain(|_, at| now - *at < OUT_EVERY);
                        m.told_out.insert(who.clone(), now);
                    }
                    let out = api(&self.env, "POST", &format!("/channels/{channel}/messages"), Some(&out_message(&content_s, &note_s, &id)), &[]).await?;
                    return Err(err(format!("{}; told them so, HTTP {}", js::message(&e), out.status_code())));
                }
                return Err(e);
            }
        };
        let mut sent: Option<u16> = None;
        let mut reacted: Option<u16> = None;
        let mut muted = String::new();
        let mut until: Option<f64> = None;
        let reply_of = |g: &Value| js::get(g, "reply").as_str().unwrap_or("").to_string();
        // The model's mute: only someone it has talked with before, never for a first message. Words written for a time
        // out that didn't happen ("take 5 more minutes") would be a lie: they're left out.
        if js::truthy(js::get(&got, "mute")) && place == "chat" {
            let r = reply_of(&got);
            until = if js::truthy(&person) && no_mute.is_empty() { self.mute(d, &format!("the AI: {}", if r.is_empty() { "(no words)" } else { &r })).await? } else { None };
            muted = if until.is_some() {
                ", muted".into()
            } else {
                format!(
                    ", not muted ({}){}",
                    if !js::truthy(&person) { "new" } else if !no_mute.is_empty() { no_mute.as_str() } else { "Discord refused" },
                    if r.is_empty() { "" } else { ", its words left out" }
                )
            };
            if until.is_none() {
                got["reply"] = "".into();
            }
        }
        let reply = reply_of(&got);
        let notice = until.map(|u| mute_notice(&who, u, &[&content_s, &reply])).unwrap_or_default();
        if !reply.is_empty() || !notice.is_empty() {
            let mut message = answer_message(&reply, &under, &notice);
            // Under an answer about Bloxkeep or Roblox, not under a chat, a joke or a question of the bot's own.
            let section = js::get(&got, "section").as_str().unwrap_or("");
            let helped = !reply.is_empty() && notice.is_empty() && !section.is_empty() && section != "none";
            if helped || (again && !reply.is_empty()) {
                message = with_help_buttons(message, reads_vietnamese(&reply), &who, &under, !private && place == "chat");
            }
            sent = Some(api(&self.env, "POST", &format!("/channels/{channel}/messages"), Some(&message), &[]).await?.status_code());
        }
        // A GIF the model asked for, in the chat channel only, after the words (or as the answer when there are none).
        let mut gif = String::new();
        let wanted = js::get(&got, "gif").clone();
        if js::truthy(&wanted) && place == "chat" && self.var("GIPHY_API_KEY").is_some_and(|k| !k.is_empty()) {
            let hour = (now / 3600_000.0).floor();
            let had = self.m.borrow().gif_hour.filter(|(h, _)| *h == hour).map(|(_, n)| n).unwrap_or(0);
            let w = js::string(&wanted);
            if had >= GIFS_PER_HOUR {
                gif = format!(", no gif \"{w}\" (the hour's {GIFS_PER_HOUR} are used)");
            } else {
                self.m.borrow_mut().gif_hour = Some((hour, had + 1));
                match find_gif(&self.env, &w).await {
                    Ok(url) => {
                        let posted = api(&self.env, "POST", &format!("/channels/{channel}/messages"), Some(&gif_message(&url, if reply.is_empty() { Some(&id) } else { None })), &[]).await;
                        gif = match posted {
                            Ok(p) => format!(", gif \"{w}\" HTTP {}", p.status_code()),
                            Err(e) => format!(", no gif \"{w}\" ({})", js::message(&e)),
                        };
                    }
                    Err(e) => gif = format!(", no gif \"{w}\" ({})", js::message(&e)),
                }
            }
        }
        // A reaction only where one fits the message (the model's "mood"): never on a question, a problem, someone upset.
        let mood = js::get(&got, "mood");
        let fits = !again && mood.as_str().is_some_and(|m| REACT_MOODS.contains(&m));
        let react = js::get(&got, "react").clone();
        let reaction = if js::truthy(&react) && fits { reaction_of(&js::string(&react), &emojis) } else { None };
        let dropped = if js::truthy(&react) && !fits {
            format!(", react \"{}\" left off ({})", js::string(&react), if js::truthy(mood) { js::string(mood) } else { "no mood".into() })
        } else {
            String::new()
        };
        if let Some(r) = &reaction {
            reacted = Some(api(&self.env, "PUT", &format!("/channels/{channel}/messages/{id}/reactions/{}/@me", js::encode_uri_component(r)), None, &[]).await?.status_code());
        }
        let note = js::get(&got, "note");
        let note = if js::truthy(note) { note.clone() } else if js::truthy(js::get(&person, "note")) { js::get(&person, "note").clone() } else { "".into() };
        self.kv().put(&format!("who:{who}"), &obj(vec![("seen", js::n(now)), ("note", note), ("day", day.clone().into()), ("n", js::n(theirs + 1.0))])).await?;
        let gap = js::get(&got, "gap");
        if js::truthy(gap) {
            let mut gaps: Vec<Value> = self.kv().get("gaps").await?.as_array().cloned().unwrap_or_default().into_iter().filter(|g| now - js::number(js::get(g, "at")) < GAPS_FOR).collect();
            gaps.push(obj(vec![("at", js::n(now)), ("topic", gap.clone())]));
            let from = gaps.len().saturating_sub(GAPS_KEPT);
            self.kv().put("gaps", &Value::Array(gaps[from..].to_vec())).await?;
        }
        let t = js::get(&got, "tokens");
        let tokens = if js::truthy(t) { format!(", {}/{} tokens cached", js::string(js::get(t, "cached")), js::string(js::get(t, "read"))) } else { String::new() };
        let pics = if !pictures.seen.is_empty() || pictures.skipped > 0 {
            format!(", {} picture(s) seen{}", pictures.seen.len(), if pictures.skipped > 0 { format!(", {} not", pictures.skipped) } else { String::new() })
        } else {
            String::new()
        };
        let s = |k: &str| js::get(&got, k).clone();
        let opt = |k: &str, f: &dyn Fn(String) -> String| if js::truthy(&s(k)) { f(js::string(&s(k))) } else { String::new() };
        let web_part = if web.is_null() {
            String::new()
        } else if !js::get(&web, "lines").is_null() {
            format!(", web: {} result(s)", web_lines.len())
        } else {
            format!(", web not searched ({})", js::string(js::get(&web, "why")))
        };
        let line = format!(
            "{id} {place} by {}{}{}{}{}{}{}{}{}",
            js::string(&s("by")),
            opt("missed", &|m| format!(" ({m})")),
            if book.is_empty() { " without the book" } else { "" },
            if notes.is_empty() { String::new() } else { format!(", beside it {}", notes.iter().map(|n| format!("\"{}\"", js::string(js::get(n, "title")))).collect::<Vec<_>>().join(", ")) },
            opt("section", &|x| format!(", section \"{x}\"")),
            web_part,
            if free_only.is_empty() { String::new() } else { format!(", free models only ({free_only})") },
            pics,
            tokens
        ) + &opt("looked", &|l| format!(", looked up \"{l}\"{}", if js::truthy(&s("lookupError")) { format!(" ({})", js::string(&s("lookupError"))) } else { String::new() }))
            + ": "
            + &format!(
                "{}{muted}{gif}{dropped}{}",
                sent.map(|c| format!("answer HTTP {c}")).unwrap_or_else(|| "no answer".into()),
                reacted.map(|c| format!(", react HTTP {c}")).unwrap_or_default()
            )
            + if sent == Some(403) { " (the bot needs Send Messages there)" } else { "" }
            + if reacted == Some(403) { " (the bot needs Add Reactions there)" } else { "" };
        self.log("ask", &line);
        Ok(())
    }

    /**
     * Why the sender of `d` can't be timed out now, or '' when they can: Bloxkeep's developers, the server's owner and
     * its moderators (the trap's exempt roles) never; someone timed out already not again until it ends (their messages
     * sent just before it still come in); anyone else up to MUTES_PER_DAY times a day.
     */
    pub async fn mute_block(&self, d: &Value) -> R<String> {
        let who = js::get(js::get(d, "author"), "id").clone();
        let day = today(js::now());
        let t = self.m.borrow().traps.get(&js::string(js::get(d, "guild_id"))).cloned().unwrap_or(Value::Null);
        if !js::truthy(&who) || &who == js::get(&t, "owner") || any_in(js::get(js::get(d, "member"), "roles"), js::get(&t, "exempt")) || self.is_developer(&who).await? {
            return Ok("a developer or moderator".into());
        }
        let done = self.kv().get("muted").await?;
        let w = js::string(&who);
        if js::number(js::get(js::get(&done, "until"), &w)) > js::now() {
            return Ok("timed out right now".into());
        }
        let ids = if js::get(&done, "day").as_str() == Some(day.as_str()) { js::get(&done, "ids").as_array().cloned().unwrap_or_default() } else { Vec::new() };
        let times = ids.iter().filter(|i| **i == who).count();
        Ok(if times as i64 >= MUTES_PER_DAY { format!("timed out {times} times today already") } else { String::new() })
    }

    /**
     * A 5-minute time out for the sender of `d` in the community server, when mute_block allows it. Said in #mod-log.
     * When it ends (a time) once Discord has done it, else None.
     */
    pub async fn mute(&self, d: &Value, why: &str) -> R<Option<f64>> {
        let who = js::get(js::get(d, "author"), "id").clone();
        let day = today(js::now());
        let t = self.m.borrow().traps.get(&js::string(js::get(d, "guild_id"))).cloned().unwrap_or(Value::Null);
        if !self.mute_block(d).await?.is_empty() {
            return Ok(None);
        }
        let done = self.kv().get("muted").await?;
        let now = js::now();
        let mut ends: Map<String, Value> = js::get(&done, "until").as_object().map(|o| o.iter().filter(|(_, at)| js::number(at) > now).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
        let until = now + self.num_or("MUTE_FOR_MS", MUTE_FOR); // shorter only in tests
        let w = js::string(&who);
        ends.insert(w.clone(), js::n(until));
        let mut ids = if js::get(&done, "day").as_str() == Some(day.as_str()) { js::get(&done, "ids").as_array().cloned().unwrap_or_default() } else { Vec::new() };
        ids.push(who.clone());
        self.kv().put("muted", &obj(vec![("day", day.into()), ("ids", Value::Array(ids)), ("until", Value::Object(ends))])).await?;
        let reason = js::encode_uri_component(&js::slice(&format!("Bloxkeep bot, 5 minutes: {why}"), 0, Some(400)));
        let guild = js::string(js::get(d, "guild_id"));
        let res = api(&self.env, "PATCH", &format!("/guilds/{guild}/members/{w}"), Some(&json!({ "communication_disabled_until": js::iso(until) })), &[("X-Audit-Log-Reason", &reason)]).await?;
        self.log("mute", &format!("{} HTTP {}: {}", js::string(js::get(d, "id")), res.status_code(), js::slice(why, 0, Some(120))));
        let log = js::get(&t, "log");
        let ok = status_ok(&res);
        if js::truthy(log) {
            let name = escaped(js::get(js::get(d, "author"), "username"));
            let description = format!("<@{w}> ({name}) in <#{}>: {}", js::string(js::get(d, "channel_id")), js::slice(why, 0, Some(300)))
                + &if ok { String::new() } else { format!(" Discord answered HTTP {}: the bot needs Timeout Members, and its role above the member's roles.", res.status_code()) };
            let _ = api(
                &self.env,
                "POST",
                &format!("/channels/{}/messages", js::string(log)),
                Some(&json!({
                    "embeds": [{
                        "title": if ok { "Muted 5 minutes by the bot" } else { "The bot couldn't mute" },
                        "color": if ok { 0xFEE75C } else { 0xED4245 },
                        "description": description,
                        "footer": { "text": "Bloxkeep · Chat" }, "timestamp": js::iso(js::now()),
                    }],
                    "allowed_mentions": { "parse": [] },
                })),
                &[],
            )
            .await;
        }
        Ok(if ok { Some(until) } else { None })
    }

    /**
     * The messages before `d` the model reads: the last HISTORY within HISTORY_FOR, oldest first; in a #help post its
     * first message too (the question). Needs Read Message History; nothing when that's refused.
     */
    pub async fn recent_lines(&self, d: &Value, place: &str, now: f64) -> R<Vec<String>> {
        let me = self.var("DISCORD_APP_ID").unwrap_or_default();
        let channel = js::string(js::get(d, "channel_id"));
        let id = js::string(js::get(d, "id"));
        let mut res = api(&self.env, "GET", &format!("/channels/{channel}/messages?before={id}&limit={HISTORY}"), None, &[]).await?;
        let list = if status_ok(&res) { js::json(&mut res).await? } else { json!([]) };
        let mut list: Vec<Value> = list
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|m| {
                let ts = js::get(m, "timestamp");
                !js::truthy(ts) || now - js::date_parse(&js::string(ts)) < HISTORY_FOR
            })
            .collect();
        list.reverse();
        if place == "help" && js::get(d, "id") != js::get(d, "channel_id") && !list.iter().any(|m| js::get(m, "id") == js::get(d, "channel_id")) {
            let mut first = api(&self.env, "GET", &format!("/channels/{channel}/messages/{channel}"), None, &[]).await?;
            if status_ok(&first) {
                list.insert(0, js::json(&mut first).await?);
            }
        }
        let mut lines = Vec::new();
        for m in &list {
            lines.push(self.tagged_line(m, &me).await);
        }
        Ok(lines)
    }

    /** The private help threads, newest last. */
    async fn private_threads(&self) -> R<Vec<(String, String)>> {
        if let Some(list) = &self.m.borrow().private {
            return Ok(list.clone());
        }
        let kept = self.kv().get("private-help").await?;
        let list: Vec<(String, String)> = kept.as_array().cloned().unwrap_or_default().iter().map(|p| (js::string(js::get(p, "thread")), js::string(js::get(p, "who")))).collect();
        self.m.borrow_mut().private = Some(list.clone());
        Ok(list)
    }

    async fn keep_private(&self, thread: String, who: &str) -> R<()> {
        let mut list = self.private_threads().await?;
        list.push((thread, who.to_string()));
        let from = list.len().saturating_sub(PRIVATE_KEPT);
        let list = list[from..].to_vec();
        let kept = list.iter().map(|(t, w)| obj(vec![("thread", t.clone().into()), ("who", w.clone().into())])).collect();
        self.m.borrow_mut().private = Some(list);
        self.kv().put("private-help", &Value::Array(kept)).await
    }

    /**
     * A press on one of the buttons under an answer (asks.rs with_help_buttons): the answer to Discord, or None for
     * another button. The answer keeps its words and loses its buttons, with a line on what was pressed.
     */
    pub async fn help_pressed(self: &Rc<Self>, i: &Value) -> R<Option<Value>> {
        let id = js::get(js::get(i, "data"), "custom_id").as_str().unwrap_or("").to_string();
        let Some((what, who, asked)) = help_press(&id) else { return Ok(None) };
        let (what, who, asked) = (what.to_string(), who.to_string(), asked.to_string());
        let message = js::get(i, "message").clone();
        let words = js::get(&message, "content").as_str().unwrap_or("").to_string();
        let w = help_words(reads_vietnamese(&words));
        let only_them = |text: &str| json!({ "type": 4, "data": { "content": text, "flags": 64, "allowed_mentions": { "parse": [] } } });
        let member = js::get(js::get(i, "member"), "user");
        if js::get(member, "id").as_str() != Some(who.as_str()) {
            return Ok(Some(only_them(w.not_yours)));
        }
        let channel = js::string(js::get(i, "channel_id"));
        let with = |line: &str| json!({ "type": 7, "data": { "content": format!("{words}\n{line}"), "components": [], "allowed_mentions": { "parse": [] } } });
        match what.as_str() {
            "ok" => {
                self.log("ask", &format!("{asked}: \"that fixed it\" pressed"));
                Ok(Some(with(w.fixed)))
            }
            "no" => {
                self.log("ask", &format!("{asked}: \"still stuck\" pressed"));
                let again = self.clone();
                let press = js::string(js::get(i, "id"));
                let guild = js::get(i, "guild_id").clone();
                let member = member.clone();
                spawn(async move {
                    if let Err(e) = again.clone().ask_again(&press, &guild, &channel, &asked, &member).await {
                        again.log("ask", &format!("{asked}: asked again, failed: {}", js::message(&e)));
                    }
                });
                Ok(Some(with(w.stuck)))
            }
            "private" => {
                let open = json!({ "name": w.thread, "type": 12, "auto_archive_duration": 1440, "invitable": false });
                let mut res = api(&self.env, "POST", &format!("/channels/{channel}/threads"), Some(&open), &[]).await?;
                if !status_ok(&res) {
                    self.log("ask", &format!("{asked}: no private thread, HTTP {} (the bot needs Create Private Threads and Send Messages in Threads)", res.status_code()));
                    return Ok(Some(only_them(w.no_thread)));
                }
                let thread = js::string(js::get(&js::json(&mut res).await?, "id"));
                self.keep_private(thread.clone(), &who).await?;
                let me = self.clone();
                let (to, about) = (thread.clone(), words.clone());
                spawn(async move {
                    // Their question and the answer so far go along, so nobody has to say it twice. (The mention adds them.)
                    let mut res = match api(&me.env, "GET", &format!("/channels/{channel}/messages/{asked}"), None, &[]).await {
                        Ok(res) => res,
                        Err(_) => return,
                    };
                    let me_id = me.var("DISCORD_APP_ID").unwrap_or_default();
                    let question = if status_ok(&res) { js::json_of(&mut res).await.map(|m| question_of(js::get(&m, "content"), &me_id)).unwrap_or_default() } else { String::new() };
                    let quote = |t: &str| js::cut(t, 700).lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n");
                    let mut text = format!("<@{who}> {}", w.opened);
                    if !question.is_empty() {
                        text += &format!("\n{}", quote(&question));
                    }
                    text += &format!("\n\n{}", js::cut(&about, 900));
                    let body = json!({ "content": text, "flags": 4, "allowed_mentions": { "parse": [], "users": [who] } });
                    let sent = api(&me.env, "POST", &format!("/channels/{to}/messages"), Some(&body), &[]).await;
                    me.log("ask", &format!("{asked}: private thread opened, first message HTTP {}", sent.map(|s| s.status_code()).unwrap_or(0)));
                });
                Ok(Some(with(&format!("{}: <#{thread}>", w.moved))))
            }
            _ => Ok(None),
        }
    }

    /** "Still stuck": the question answered once more, the answer that didn't help known to the model. */
    async fn ask_again(self: Rc<Self>, press: &str, guild: &Value, channel: &str, asked: &str, member: &Value) -> R<()> {
        let mut res = api(&self.env, "GET", &format!("/channels/{channel}/messages/{asked}"), None, &[]).await?;
        let first = if status_ok(&res) { js::json(&mut res).await? } else { json!({}) };
        let d = obj(vec![
            ("id", press.into()),
            ("channel_id", channel.into()),
            ("guild_id", guild.clone()),
            ("author", member.clone()),
            ("content", js::get(&first, "content").clone()),
            ("attachments", js::get(&first, "attachments").clone()),
            ("mentions", json!([])),
            ("stuck", asked.into()),
        ]);
        self.ask(&d).await
    }

    /** A message as the model's line (asks.rs line_of), marked when one of Bloxkeep's developers wrote it. */
    async fn tagged_line(&self, m: &Value, me: &str) -> String {
        let line = line_of(m, me);
        let who = js::get(js::get(m, "author"), "id");
        if js::truthy(who) && who.as_str() != Some(me) && self.is_developer(who).await.unwrap_or(false) {
            format!("{DEVELOPER_TAG}{line}")
        } else {
            line
        }
    }

    /** People not talked with for FORGET_AFTER: forgotten (once a day). */
    pub async fn forget_old_people(&self, now: f64) -> R<()> {
        let gone: Vec<String> = self.kv().list("who:").await?.into_iter().filter(|(_, p)| now - js::number(js::get(p, "seen")) > FORGET_AFTER).map(|(k, _)| k).collect();
        for part in gone.chunks(128) {
            self.kv().delete_many(part).await?;
        }
        let gaps = self.kv().get("gaps").await?.as_array().cloned().unwrap_or_default();
        let kept: Vec<Value> = gaps.iter().filter(|g| now - js::number(js::get(g, "at")) < GAPS_FOR).cloned().collect();
        if kept.len() < gaps.len() {
            self.kv().put("gaps", &Value::Array(kept)).await?;
        }
        Ok(())
    }

    /** The community server's custom emoji, asked Discord at most hourly. */
    pub async fn community_emojis(&self) -> R<Vec<Value>> {
        {
            let m = self.m.borrow();
            if let Some(at) = m.emojis_at.filter(|a| *a != 0.0) {
                if js::now() - at < 3600_000.0 {
                    return Ok(m.emojis.as_array().cloned().unwrap_or_default());
                }
            }
        }
        let guild = self.var("COMMUNITY_GUILD").unwrap_or_else(|| "undefined".into());
        let mut res = api(&self.env, "GET", &format!("/guilds/{guild}/emojis"), None, &[]).await?;
        if status_ok(&res) {
            let list = js::json(&mut res).await?;
            self.m.borrow_mut().emojis = list;
        }
        self.m.borrow_mut().emojis_at = Some(js::now());
        Ok(self.m.borrow().emojis.as_array().cloned().unwrap_or_default())
    }

    /** The trap's post shows how many it has caught: the server's bans for the trap's reason, counted again after each. */
    pub async fn count_trapped(&self, guild: &str, channel: &str) -> R<()> {
        // A call that throws (no answer, or one that isn't JSON) ends it there, as the awaited JavaScript call did.
        let thrown: Rc<std::cell::RefCell<Option<worker::Error>>> = Default::default();
        let env = self.env.clone();
        let failed = thrown.clone();
        let get = move |path: String| {
            let (env, failed) = (env.clone(), failed.clone());
            async move {
                let got: R<Option<Value>> = async {
                    let mut res = api(&env, "GET", &path, None, &[]).await?;
                    Ok(if status_ok(&res) { Some(js::json(&mut res).await?) } else { None })
                }
                .await;
                got.unwrap_or_else(|e| {
                    failed.borrow_mut().get_or_insert(e);
                    None
                })
            }
        };
        let threw = || thrown.borrow_mut().take().map_or(Ok(()), Err);
        let n = trap_count(&get, guild).await;
        threw()?;
        let me = get("/users/@me".into()).await;
        threw()?;
        let list = get(format!("/channels/{channel}/messages?limit=20")).await;
        threw()?;
        let post = match (&me, &list) {
            (Some(me), Some(Value::Array(list))) => list.iter().find(|m| js::get(js::get(m, "author"), "id") == js::get(me, "id")).cloned(),
            _ => None,
        };
        if let (Some(n), Some(post)) = (n, post) {
            if n.fract() == 0.0 {
                api(&self.env, "PATCH", &format!("/channels/{channel}/messages/{}", js::string(js::get(&post, "id"))), Some(&json!({ "embeds": [trap_embed(Some(n))] })), &[]).await?;
            }
        }
        Ok(())
    }
}
