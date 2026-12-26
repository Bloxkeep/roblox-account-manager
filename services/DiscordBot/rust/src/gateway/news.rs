// News: the sources read every minute, each change posted once, the boards and the online count channel kept up.
use super::commands::board_shown;
use super::{G, COUNT_EVERY, COUNT_LOOK, NOTES_EVERY, NOTES_FOR, MISSED_BUILD, OUTAGE_LOOKS, RELEASE_EVERY, RELEASE_TRIES, REPOST_DEFAULT};
use crate::discord::api;
use crate::js::{self, obj, R};
use crate::sources::{newer, read_latest_tag, read_notes, read_release, read_status, read_watch, release};
use crate::texts::{addressed, board_embed, build_message, count_channel_name, downloads_message, is_count_channel, lang, outage_message, release_message};
use serde_json::{json, Map, Value};

/** One post to the servers that want its kind of news: its message in a language, and the Roblox update waiting for notes. */
struct Post {
    kind: &'static str,
    make: Box<dyn Fn(&str) -> Value>,
    waiting: Option<Value>,
}

fn ok(res: &worker::Response) -> bool {
    (200..300).contains(&res.status_code())
}

/** s.replace(/^v/, '') */
fn bare(s: &str) -> String {
    s.strip_prefix('v').unwrap_or(s).to_string()
}

impl G {
    /** The newest public Bloxkeep, for /latest. */
    pub async fn latest(&self) -> R<Value> {
        let snap = self.snapshot().await?;
        let latest = js::get(&snap, "latest");
        if !latest.is_null() {
            return Ok(latest.clone());
        }
        Ok(match js::get(js::get(&snap, "bloxkeep"), "version") {
            Value::Null => Value::Null,
            Value::String(v) => bare(v).into(),
            _ => return Err(js::err("snap.bloxkeep?.version?.replace is not a function")),
        })
    }

    /** What the sources said last; read now if never yet (a first command before the first minute's look). */
    pub async fn snapshot(&self) -> R<Value> {
        let snap = self.kv().get("snap").await?;
        if !snap.is_null() {
            return Ok(snap);
        }
        self.poll().await
    }

    /**
     * Every minute: the sources read again, each change posted once to the servers that want that kind of news, and the
     * boards edited where what they show has changed. The first look only takes note (nothing old is announced).
     */
    pub async fn poll(&self) -> R<Value> {
        let prev = self.kv().get("snap").await?;
        let had = !prev.is_null();
        let now = js::now();
        let mut snap = if had { prev.clone() } else { json!({ "announced": {}, "outage": { "down": false, "bad": 0, "good": 0, "since": null } }) };
        let release_due = !had || now - js::number(js::get(&prev, "releaseAt")) >= self.num_or("RELEASE_EVERY_MS", RELEASE_EVERY);
        let env = self.env.clone();
        let (watch, status, tag) = futures::join!(
            async { read_watch(&env).await.unwrap_or(Value::Null) },
            async { read_status(&env).await.unwrap_or(Value::Null) },
            async {
                if release_due {
                    read_latest_tag(&env).await.ok()
                } else {
                    None
                }
            },
        );
        let tag = tag.filter(|t| !t.is_empty());
        let mut posts: Vec<Post> = Vec::new();
        let mut missed: Option<Value> = None;
        let mut changed = false;
        let differs = |key: &str, now: &Value| prev.get(key).map(js::stringify) != Some(js::stringify(now));
        if js::truthy(&watch) {
            changed = changed || differs("watch", &watch);
            snap["watch"] = watch.clone();
            // A build gone live always, said to be a fix when it is within the release already out. A build coming, once the
            // watch has checked it: a new weekly release always, a fix only when it changes something for Multi-Roblox (it
            // goes live minutes later, and is posted then).
            let worth = |build: &Value, before: &Value| {
                let verdict = js::get(build, "verdict");
                !js::truthy(before) || release(js::get(build, "version")) != release(before) || (js::truthy(verdict) && verdict.as_str() != Some("same"))
            };
            // With Roblox's notes when they're out already; else posted without, and the notes edited in later (add_notes). A
            // fix has none of its own: nothing is waited for.
            let update = |kind: &'static str, build: Value| {
                let env = self.env.clone();
                async move {
                    let notes = read_notes(&env, release(js::get(&build, "version"))).await.unwrap_or(Value::Null);
                    let waiting = if js::truthy(&notes) || kind == "fix" { None } else { Some(obj(vec![("kind", kind.into()), ("build", build.clone())])) };
                    let b = build.clone();
                    Post { kind: "roblox", make: Box::new(move |l| build_message(l, kind, &b, &notes, now)), waiting }
                }
            };
            // Only forward: GitHub's raw files can answer from an older copy for a few minutes after the watch writes a newer
            // one, and an older build read again must not be announced again (0.746 was posted twice on 2026-11-04).
            let next = js::get(&watch, "next").clone();
            let a = snap["announced"].clone();
            let (coming, live) = (js::get(&a, "coming").clone(), js::get(&a, "live").clone());
            let nv = js::get(&next, "version").clone();
            if js::truthy(js::get(&next, "verdict")) && coming != nv && (!js::truthy(&live) || newer(&nv, &live)) && (!js::truthy(&coming) || newer(&nv, &coming)) {
                if had && worth(&next, if coming.is_null() { &live } else { &coming }) {
                    posts.push(update("coming", next.clone()).await);
                }
                snap["announced"]["coming"] = nv.clone();
            }
            let wl = js::get(&watch, "live").clone();
            let live = js::get(&snap["announced"], "live").clone();
            let lv = js::get(&wl, "version").clone();
            if js::truthy(&wl) && live != lv && (!js::truthy(&live) || newer(&lv, &live)) {
                if had {
                    let fix = js::truthy(&live) && release(&lv) == release(&live);
                    posts.push(update(if fix { "fix" } else { "live" }, wl.clone()).await);
                }
                snap["announced"]["live"] = lv;
            } else if had && lv.as_str() == Some(MISSED_BUILD.0) && js::get(&snap, "madeUp").as_str() != Some(MISSED_BUILD.0) {
                // The build that went live unposted, while it is still the one out: once, in Bloxkeep's own server only (old
                // news elsewhere).
                snap["madeUp"] = MISSED_BUILD.0.into();
                missed = Some(wl);
            }
        }
        if js::truthy(&status) {
            changed = changed || differs("status", &status);
            snap["status"] = status.clone();
            let bad = js::get(&status, "code").as_f64().is_some_and(|c| c >= 300.0);
            let o = &mut snap["outage"];
            o["bad"] = if bad { js::n(js::number(&o["bad"]) + 1.0) } else { Value::from(0) };
            o["good"] = if bad { Value::from(0) } else { js::n(js::number(&o["good"]) + 1.0) };
            if !js::truthy(&o["down"]) && js::number(&o["bad"]) >= OUTAGE_LOOKS {
                o["down"] = Value::Bool(true);
                o["since"] = js::n(now);
                if had {
                    let s = status.clone();
                    posts.push(Post { kind: "outages", make: Box::new(move |l| outage_message(l, "down", &s, None)), waiting: None });
                }
            } else if js::truthy(&o["down"]) && js::number(&o["good"]) >= OUTAGE_LOOKS {
                let since = o["since"].as_f64();
                o["down"] = Value::Bool(false);
                o["since"] = Value::Null;
                let s = status.clone();
                posts.push(Post { kind: "outages", make: Box::new(move |l| outage_message(l, "up", &s, since)), waiting: None });
            }
        }
        if release_due {
            snap["releaseAt"] = js::n(now);
        }
        // What /latest says, as soon as the tag is out (the post waits for its notes, below).
        if let Some(t) = tag.as_ref().filter(|t| !t.contains('-')) {
            snap["latest"] = bare(t).into();
        }
        let announced_before = js::get(&snap["announced"], "release").clone();
        if let Some(t) = tag.as_ref().filter(|t| announced_before.as_str() != Some(t.as_str()) && !t.contains('-')) {
            let rel = read_release(&self.env, t).await;
            // Its notes not readable yet (GitHub not answering): asked again at the next look, for up to RELEASE_TRIES looks,
            // rather than posted without its highlights.
            let tries = if js::get(js::get(&snap, "releaseTries"), "tag").as_str() == Some(t.as_str()) { js::number(js::get(js::get(&snap, "releaseTries"), "n")) + 1.0 } else { 1.0 };
            if !js::truthy(js::get(&rel, "read")) && tries < RELEASE_TRIES {
                snap["releaseTries"] = obj(vec![("tag", t.clone().into()), ("n", js::n(tries))]);
            } else {
                if let Some(o) = snap.as_object_mut() {
                    o.shift_remove("releaseTries");
                }
                changed = true;
                let at = js::get(&rel, "at");
                snap["bloxkeep"] = obj(vec![("version", js::get(&rel, "version").clone()), ("url", js::get(&rel, "url").clone()), ("at", if at.is_null() { js::n(now) } else { at.clone() })]);
                let was = js::get(&snap["announced"], "release").clone();
                if had && (!js::truthy(&was) || newer(&Value::String(t.clone()), &was)) {
                    let r = rel.clone();
                    posts.push(Post { kind: "bloxkeep", make: Box::new(move |l| release_message(l, &r)), waiting: None });
                }
                snap["announced"]["release"] = t.clone().into();
            }
        }
        // The newest version's date (the downloads board's "Released"), once, when it was announced before dates were kept;
        // 0 when GitHub didn't say.
        let at_missing = snap.get("bloxkeep").is_some_and(|b| js::truthy(b) && b.get("at").is_none());
        if release_due && at_missing && tag.as_deref() == Some(format!("v{}", js::string(js::get(&snap["bloxkeep"], "version"))).as_str()) {
            let rel = read_release(&self.env, tag.as_deref().unwrap()).await;
            let at = js::get(&rel, "at");
            snap["bloxkeep"]["at"] = if at.is_null() { Value::from(0) } else { at.clone() };
        }
        // Posted once more, the release whose first post went out wrong (1.0.20's was empty, 2026-11-07): only while it is
        // still the newest, announced before this look (not twice in a row), once its notes read, and never twice (snap.reposted).
        let repost = self.var("REPOST_RELEASE").unwrap_or_else(|| REPOST_DEFAULT.into());
        if !repost.is_empty() && tag.as_deref() == Some(repost.as_str()) && announced_before.as_str() == Some(repost.as_str()) && js::get(&snap, "reposted").as_str() != Some(repost.as_str()) {
            let rel = read_release(&self.env, &repost).await;
            if js::truthy(js::get(&rel, "read")) && js::truthy(js::get(&rel, "en")) {
                snap["reposted"] = repost.clone().into();
                changed = true;
                posts.push(Post { kind: "bloxkeep", make: Box::new(move |l| release_message(l, &rel)), waiting: None });
            }
        }
        if changed || !js::truthy(js::get(&snap, "changedAt")) {
            snap["changedAt"] = js::n(now);
        }
        self.kv().put("snap", &snap).await?;
        for p in &posts {
            self.broadcast(p.kind, &*p.make, p.waiting.as_ref(), None).await?;
        }
        if let (Some(b), Some(home)) = (&missed, self.var("COMMUNITY_GUILD").filter(|g| !g.is_empty())) {
            self.broadcast("roblox", &|l| build_message(l, "fix", b, &Value::Null, MISSED_BUILD.1), None, Some(&home)).await?;
        }
        self.add_notes(now).await?;
        self.update_boards(&snap).await?;
        self.update_count_channel(now).await?;
        Ok(snap)
    }

    /**
     * The community server's channel that shows how many have Bloxkeep open now ("🟢 Using Bloxkeep: 3": /setup makes it,
     * or one named so by hand that the bot may manage): renamed when the number changes, at most every six minutes, and
     * looked for every ten minutes while there is none.
     */
    pub async fn update_count_channel(&self, now: f64) -> R<()> {
        let guild = self.var("COMMUNITY_GUILD").filter(|g| !g.is_empty());
        let Some(guild) = guild else { return Ok(()) };
        if self.token().is_none() {
            return Ok(());
        }
        let mut was = self.kv().get("countChannel").await?;
        if was.is_null() {
            was = json!({ "id": null, "name": null, "at": 0, "looked": 0 });
        }
        let mut c = was.clone();
        if !js::truthy(js::get(&c, "id")) && now - js::number(js::get(&c, "looked")) >= self.num_or("COUNT_LOOK_MS", COUNT_LOOK) {
            c["looked"] = js::n(now);
            let mut res = api(&self.env, "GET", &format!("/guilds/{guild}/channels"), None, &[]).await?;
            let list = if ok(&res) { js::json(&mut res).await? } else { json!([]) };
            let found = list.as_array().and_then(|l| l.iter().find(|x| js::get(x, "type").as_f64() == Some(2.0) && is_count_channel(js::get(x, "name").as_str().unwrap_or(""))).cloned());
            if let Some(f) = found {
                c["id"] = js::get(&f, "id").clone();
                c["name"] = js::get(&f, "name").clone();
            }
        }
        let want = count_channel_name(&js::num_str(self.count_here(now)));
        let id = js::get(&c, "id").clone();
        if js::truthy(&id) && js::get(&c, "name").as_str() != Some(want.as_str()) && now - js::number(js::get(&c, "at")) >= self.num_or("COUNT_EVERY_MS", COUNT_EVERY) {
            c["at"] = js::n(now);
            let res = api(&self.env, "PATCH", &format!("/channels/{}", js::string(&id)), Some(&json!({ "name": want })), &[]).await?;
            if ok(&res) {
                c["name"] = want.clone().into();
            } else if res.status_code() == 404 {
                // deleted: looked for again within the hour
                c["id"] = Value::Null;
                c["name"] = Value::Null;
            }
            self.log("count channel", &format!("{want} {}", res.status_code()));
        }
        if js::stringify(&c) != js::stringify(&was) {
            self.kv().put("countChannel", &c).await?;
        }
        Ok(())
    }

    /**
     * One post to every server that wants this kind of news, in its language, pinging its role if it chose one. A Roblox
     * update still `waiting` for Roblox's notes is kept, to edit them in once they're out. `only`: that server alone.
     */
    pub async fn broadcast(&self, kind: &str, make: &dyn Fn(&str) -> Value, waiting: Option<&Value>, only: Option<&str>) -> R<()> {
        if self.token().is_none() {
            return Ok(());
        }
        let sql = self.sql();
        for s in sql.exec(&format!("SELECT * FROM subs WHERE {kind} = 1"), &[])? {
            if only.is_some_and(|g| js::string(js::get(&s, "guild")) != g) {
                continue;
            }
            let locale = js::get(&s, "locale").as_str().map(String::from);
            let role = js::get(&s, "role").as_str().map(String::from);
            let channel = js::string(js::get(&s, "channel"));
            let mut res = api(&self.env, "POST", &format!("/channels/{channel}/messages"), Some(&addressed(&make(lang(locale.as_deref())), role.as_deref())), &[]).await?;
            if res.status_code() == 404 {
                // the channel is gone: so is the subscription
                sql.exec("DELETE FROM subs WHERE guild = ? AND channel = ?", &[js::get(&s, "guild").clone(), js::get(&s, "channel").clone()])?;
            } else if ok(&res) {
                let id = js::get(&js::json(&mut res).await?, "id").clone();
                if let Some(w) = waiting {
                    let build = js::get(w, "build");
                    sql.exec(
                        "INSERT INTO waiting VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                        &[js::n(release(js::get(build, "version"))), js::get(w, "kind").clone(), js::stringify(build).into(), js::get(&s, "channel").clone(), id.clone(), js::get(&s, "locale").clone(), js::get(&s, "role").clone(), js::n(js::now())],
                    )?;
                }
                // Published, for the servers following an announcement channel (a text channel: Discord says no). An edit
                // reaches them too.
                api(&self.env, "POST", &format!("/channels/{channel}/messages/{}/crosspost", js::string(&id)), None, &[]).await?;
            }
            self.log("posted", &format!("{kind} {} {}", js::string(js::get(&s, "guild")), res.status_code()));
        }
        Ok(())
    }

    /**
     * Roblox's notes looked for (every ten minutes, for two weeks) for each release posted without them; once they're out,
     * each of its posts is edited to show them. A post that was deleted, or can't be edited any more, is let go.
     */
    pub async fn add_notes(&self, now: f64) -> R<()> {
        let sql = self.sql();
        sql.exec("DELETE FROM waiting WHERE at < ?", &[js::n(now - NOTES_FOR)])?;
        let releases: Vec<f64> = sql.exec("SELECT DISTINCT release FROM waiting", &[])?.iter().map(|r| js::number(js::get(r, "release"))).collect();
        let kept = self.kv().get("notesAsked").await?;
        let mut asked: Map<String, Value> = kept.as_object().map(|o| o.iter().filter(|(n, _)| releases.contains(&js::number_of(n))).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
        for n in &releases {
            let key = js::num_str(*n);
            let at = asked.get(&key).filter(|v| !v.is_null()).map(js::number).unwrap_or(0.0);
            if now - at < self.num_or("NOTES_EVERY_MS", NOTES_EVERY) {
                continue;
            }
            asked.insert(key, js::n(now));
            let notes = read_notes(&self.env, *n).await.unwrap_or(Value::Null);
            if !js::truthy(&notes) {
                continue;
            }
            for p in sql.exec("SELECT rowid, * FROM waiting WHERE release = ?", &[js::n(*n)])? {
                let build = js::parse(&js::string(js::get(&p, "build"))).ok_or_else(|| js::err("Unexpected token in JSON"))?;
                let locale = js::get(&p, "locale").as_str().map(String::from);
                let role = js::get(&p, "role").as_str().map(String::from);
                let body = addressed(&build_message(lang(locale.as_deref()), &js::string(js::get(&p, "kind")), &build, &notes, js::number(js::get(&p, "at"))), role.as_deref());
                let res = api(&self.env, "PATCH", &format!("/channels/{}/messages/{}", js::string(js::get(&p, "channel")), js::string(js::get(&p, "message"))), Some(&body), &[]).await?;
                let s = res.status_code();
                if ok(&res) || ((400..500).contains(&s) && s != 429) {
                    sql.exec("DELETE FROM waiting WHERE rowid = ?", &[js::get(&p, "rowid").clone()])?;
                }
                self.log("notes", &format!("{} {} {s}", js::num_str(*n), js::string(js::get(&p, "channel"))));
            }
        }
        self.kv().put("notesAsked", &Value::Object(asked)).await
    }

    /** A board's message by its kind: the status board (Roblox, Multi-Roblox, outages, Bloxkeep) or the downloads board. */
    pub async fn board_body(&self, kind: &str, l: &str, snap: &Value) -> R<Value> {
        Ok(if kind == "downloads" { downloads_message(l, snap, &self.downloads().await?) } else { json!({ "embeds": [board_embed(l, snap)], "allowed_mentions": { "parse": [] } }) })
    }

    /** Each board edited when what it shows has changed; one whose message was deleted is forgotten. */
    pub async fn update_boards(&self, snap: &Value) -> R<()> {
        if self.token().is_none() {
            return Ok(());
        }
        let sql = self.sql();
        for b in sql.exec("SELECT * FROM boards", &[])? {
            let locale = js::get(&b, "locale").as_str().map(String::from);
            let board = self.board_body(&js::string(js::get(&b, "kind")), lang(locale.as_deref()), snap).await?;
            let shown = board_shown(&board)?;
            if js::get(&b, "shown").as_str() == Some(shown.as_str()) {
                continue;
            }
            let res = api(&self.env, "PATCH", &format!("/channels/{}/messages/{}", js::string(js::get(&b, "channel")), js::string(js::get(&b, "message"))), Some(&board), &[]).await?;
            if ok(&res) {
                sql.exec("UPDATE boards SET shown = ? WHERE guild = ? AND kind = ?", &[shown.into(), js::get(&b, "guild").clone(), js::get(&b, "kind").clone()])?;
            } else if res.status_code() == 404 {
                sql.exec("DELETE FROM boards WHERE guild = ? AND kind = ?", &[js::get(&b, "guild").clone(), js::get(&b, "kind").clone()])?;
            }
        }
        Ok(())
    }
}
