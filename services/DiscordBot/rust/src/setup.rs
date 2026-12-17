// Bloxkeep's community server, set up by the bot itself with /setup (developers only): roles, categories, channels, who
// may post where, Community, AutoMod (spam, mention raids, bad words, a Roblox cookie or free-Robux scam pasted in chat),
// #dont-type-here (a trap: whoever posts there is banned, worker.rs trap), its icon, the rules and welcome posts. Run again,
// it only adds what is missing and updates its own posts. A step Discord refuses is reported; the others still run.
use crate::asks::CHAT_NAME;
use crate::discord::api;
use crate::js::{self, err, obj, R};
use crate::sources::REPO;
use crate::texts::{count_channel_name, is_count_channel, thousands, LOGO, SITE};
use serde_json::Value;
use std::cell::RefCell;
use std::future::Future;
use worker::Env;

const fn b(n: u32) -> u64 {
    1u64 << n
}
const KICK: u64 = b(1);
const BAN: u64 = b(2);
const ADMIN: u64 = b(3);
const MANAGE_CHANNELS: u64 = b(4);
const AUDIT_LOG: u64 = b(7);
const VIEW: u64 = b(10);
const SEND: u64 = b(11);
const MANAGE_MESSAGES: u64 = b(13);
const EMBED: u64 = b(14);
const HISTORY: u64 = b(16);
const MENTION_EVERYONE: u64 = b(17);
const MANAGE_NICKNAMES: u64 = b(27);
const MANAGE_THREADS: u64 = b(34);
const PUBLIC_THREADS: u64 = b(35);
const PRIVATE_THREADS: u64 = b(36);
const SEND_IN_THREADS: u64 = b(38);
const CONNECT: u64 = b(20);
const MODERATE: u64 = b(40);
const TEXT: i64 = 0;
const VOICE: i64 = 2;
const CATEGORY: i64 = 4;
const NEWS: i64 = 5;
const FORUM: i64 = 15;
// The categories Discord makes with a new server, in English and in Vietnamese (the creator's language decides).
const DISCORD_CATEGORIES: [&str; 4] = ["Text Channels", "Voice Channels", "Kênh Chat", "Kênh đàm thoại"];
const ICON: &str = "https://raw.githubusercontent.com/Bloxkeep/roblox-account-manager/main/docs/brand/server-icon.png";
fn setup_url() -> String {
    format!("{REPO}/releases/latest/download/Bloxkeep-Setup.exe")
}
const DESCRIPTION: &str = "Bloxkeep: the free Roblox account manager for Windows. Help, ideas, and Roblox update alerts.";

// Permission overwrites: a role (type 0) or the bot itself (type 1, by its user id).
fn ow(id: &str, kind: i64, allow: u64, deny: u64) -> Value {
    obj(vec![("id", Value::String(id.into())), ("type", Value::from(kind)), ("allow", Value::String(allow.to_string())), ("deny", Value::String(deny.to_string()))])
}
fn bot_can(bot: &str) -> Value {
    ow(bot, 1, VIEW | SEND | EMBED | HISTORY, 0)
}
fn read_only(everyone: &str, md: &str, bot: &str) -> Value {
    Value::Array(vec![ow(everyone, 0, 0, SEND | PUBLIC_THREADS | PRIVATE_THREADS | SEND_IN_THREADS), ow(md, 0, SEND, 0), bot_can(bot)])
}
fn only(everyone: &str, roles: &[&str], bot: &str) -> Value {
    let mut v = vec![ow(everyone, 0, 0, VIEW)];
    v.extend(roles.iter().map(|r| ow(r, 0, VIEW, 0)));
    v.push(bot_can(bot));
    Value::Array(v)
}

const RULES: [&str; 6] = [
    "**Be kind.** No harassment, hate or NSFW.",
    "**Never share your Roblox cookie, password or 2-step codes**, not even with staff. Nobody from Bloxkeep will ever ask. A cookie pasted here is blocked.",
    "**No scams.** No free-Robux or Nitro offers, and no selling or buying accounts or items for real money.",
    "**Right place.** Questions in #help, bugs in #bug-reports, ideas in #ideas, bot commands in #bot-commands.",
    "**Don't post in #dont-type-here.** It bans you on the spot: it's a trap for scam bots and hacked accounts.",
    "Keep to [Discord's Terms](https://discord.com/terms) and [Roblox's Terms of Use](https://www.roblox.com/info/terms). Moderators may remove anything that breaks these.",
];

/** Why the trap bans: the ban's audit reason, and how the trap's catches are counted (trap_count). */
pub const TRAP_REASON: &str = "Posted in #dont-type-here, the trap for scam bots and hacked accounts";

/** The trap's post in #dont-type-here; caught: how many it has banned so far (no count when unknown). */
pub fn trap_embed(caught: Option<f64>) -> Value {
    let mut e = obj(vec![
        ("title", Value::String("Don't type here".into())),
        (
            "description",
            Value::String(
                [
                    "**Anything posted here bans its sender at once**, and deletes their messages from the last hour in every channel.",
                    "Scam bots and hacked accounts post in every channel they can, this one included, so this is where they get caught. People reading this: just leave it be.",
                    "-# Moderators and bots are not affected.",
                ]
                .join("\n\n"),
            ),
        ),
        ("color", Value::from(0xED4245)),
        ("thumbnail", obj(vec![("url", Value::String(LOGO.into()))])),
        ("footer", obj(vec![("text", Value::String("Bloxkeep".into())), ("icon_url", Value::String(LOGO.into()))])),
    ]);
    if let Some(c) = caught.filter(|c| c.fract() == 0.0 && c.is_finite()) {
        e["fields"] = Value::Array(vec![obj(vec![("name", Value::String("Caught".into())), ("value", Value::String(thousands(c))), ("inline", Value::Bool(true))])]);
    }
    e
}

/** How many the trap has banned: the server's bans given for its reason (None when Discord won't list them). get(path): the JSON or None. */
pub async fn trap_count<G, F>(get: G, guild_id: &str) -> Option<f64>
where
    G: Fn(String) -> F,
    F: Future<Output = Option<Value>>,
{
    let mut n = 0.0;
    let mut after: Option<String> = None;
    for _ in 0..50 {
        let path = format!("/guilds/{guild_id}/bans?limit=1000{}", after.as_ref().filter(|a| !a.is_empty()).map(|a| format!("&after={a}")).unwrap_or_default());
        let list = get(path).await?;
        let list = list.as_array()?;
        n += list.iter().filter(|b| js::get(b, "reason").as_str() == Some(TRAP_REASON)).count() as f64;
        if list.len() < 1000 {
            break;
        }
        after = list.last().map(|l| js::get(js::get(l, "user"), "id")).filter(|v| !v.is_null()).map(js::string);
    }
    Some(n)
}

/** What a step that went wrong is called in the report (e.message). */
type Step<T> = R<T>;

struct Run<'a> {
    env: &'a Env,
    made: RefCell<Vec<String>>,
    failed: RefCell<Vec<String>>,
}

impl<'a> Run<'a> {
    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> R<Value> {
        let mut res = api(self.env, method, path, body.as_ref(), &[]).await?;
        if !(200..300).contains(&res.status_code()) {
            let text = res.text().await.unwrap_or_default();
            return Err(err(format!("HTTP {} {}", res.status_code(), js::cut(&text, 160))));
        }
        if res.status_code() == 204 {
            return Ok(Value::Null);
        }
        js::json(&mut res).await
    }
    async fn step<T, F: Future<Output = Step<T>>>(&self, name: &str, f: F) -> Option<T> {
        match f.await {
            Ok(v) => Some(v),
            Err(e) => {
                self.failed.borrow_mut().push(format!("{name}: {}", js::message(&e)));
                None
            }
        }
    }
}

/** Object.assign(target, from) */
fn assign(target: &mut Value, from: &Value) {
    if let (Value::Object(t), Value::Object(f)) = (target, from) {
        for (k, v) in f {
            t.insert(k.clone(), v.clone());
        }
    }
}

fn id(v: &Value) -> String {
    js::string(js::get(v, "id"))
}

/** What /setup made (or found) that the bot keeps using, and what it did; runner: who ran it (made an Admin). */
pub async fn setup_server(env: &Env, guild_id: &str, bot: &str, runner: Option<&str>) -> R<Value> {
    let run = Run { env, made: RefCell::new(vec![]), failed: RefCell::new(vec![]) };
    let g = format!("/guilds/{guild_id}");
    let everyone = guild_id; // @everyone's role id is the server's id
    let guild = run.call("GET", &g, None).await?;
    let mut roles: Vec<Value> = run.call("GET", &format!("{g}/roles"), None).await?.as_array().cloned().unwrap_or_default();
    // The channels, each kept once: what is found or made is named by its id from here on.
    let channels: RefCell<Vec<Value>> = RefCell::new(run.call("GET", &format!("{g}/channels"), None).await?.as_array().cloned().unwrap_or_default());
    let by_id = |id_: &str| channels.borrow().iter().find(|c| id(c) == id_).cloned();

    // A role by its name, with or without an emoji after it: made with ours, found with whichever the server gave it.
    async fn role(run: &Run<'_>, g: &str, roles: &mut Vec<Value>, name: &str, icon: &str, body: Value) -> R<Value> {
        let found = roles.iter().find(|x| {
            let n = js::string(js::get(x, "name"));
            n == name || n.starts_with(&format!("{name} "))
        });
        if let Some(r) = found {
            return Ok(r.clone());
        }
        let mut b = obj(vec![("name", Value::String(format!("{name} {icon}")))]);
        assign(&mut b, &body);
        let r = run.call("POST", &format!("{g}/roles"), Some(b)).await?;
        roles.push(r.clone());
        run.made.borrow_mut().push(format!("@{name}"));
        Ok(r)
    }
    async fn channel(run: &Run<'_>, g: &str, channels: &RefCell<Vec<Value>>, name: &str, kind: i64, parent: Option<&Value>, body: Value) -> R<String> {
        let found = channels.borrow().iter().position(|x| js::get(x, "name").as_str() == Some(name) && js::get(x, "type").as_i64() == Some(kind));
        match found {
            None => {
                let mut b = obj(vec![("name", Value::String(name.into())), ("type", Value::from(kind))]);
                if let Some(p) = parent {
                    b["parent_id"] = js::get(p, "id").clone();
                }
                assign(&mut b, &body);
                let c = run.call("POST", &format!("{g}/channels"), Some(b)).await?;
                let cid = id(&c);
                channels.borrow_mut().push(c);
                run.made.borrow_mut().push(if kind == CATEGORY { name.to_string() } else { format!("#{name}") });
                Ok(cid)
            }
            Some(at) => {
                let (cid, parent_id) = {
                    let list = channels.borrow();
                    (id(&list[at]), js::get(&list[at], "parent_id").clone())
                };
                if let Some(p) = parent {
                    if &parent_id != js::get(p, "id") {
                        let changed = run.call("PATCH", &format!("/channels/{cid}"), Some(obj(vec![("parent_id", js::get(p, "id").clone())]))).await?;
                        if let Some(c) = channels.borrow_mut().iter_mut().find(|c| id(c) == cid) {
                            assign(c, &changed);
                        }
                    }
                }
                Ok(cid)
            }
        }
    }

    // Roles, top to bottom: Admin (everything), Moderator, then the one members take for a ping when Roblox updates.
    let admin = role(&run, &g, &mut roles, "Admin", "👑", obj(vec![("permissions", Value::String(ADMIN.to_string())), ("color", Value::from(0xED4245)), ("hoist", Value::Bool(true))])).await?;
    let md = role(
        &run,
        &g,
        &mut roles,
        "Moderator",
        "🛡️",
        obj(vec![
            ("permissions", Value::String((KICK | BAN | AUDIT_LOG | MANAGE_MESSAGES | MANAGE_NICKNAMES | MANAGE_THREADS | MODERATE).to_string())),
            ("color", Value::from(0x5865F2)),
            ("hoist", Value::Bool(true)),
        ]),
    )
    .await?;
    // Members may not ping the whole server: @everyone, @here and every role ping are for Admin and Moderator alone
    // (Discord gives @everyone that right in a new server).
    if let Some(all) = roles.iter().find(|r| id(r) == everyone).cloned() {
        let perms: u64 = js::string(js::get(&all, "permissions")).parse().unwrap_or(0);
        if perms & MENTION_EVERYONE != 0 {
            let to = (perms & !MENTION_EVERYONE).to_string();
            if run.step("@everyone pings", run.call("PATCH", &format!("{g}/roles/{everyone}"), Some(obj(vec![("permissions", Value::String(to))])))).await.is_some() {
                run.made.borrow_mut().push("@everyone may not ping @everyone or @here".into());
            }
        }
    }
    let pings = role(&run, &g, &mut roles, "Roblox updates", "🔔", obj(vec![("permissions", Value::String("0".into())), ("color", Value::from(0xF5C933)), ("mentionable", Value::Bool(true))])).await?;
    let position = |r: &Value| match js::get(r, "position") {
        Value::Null => 1.0,
        v => js::number(v),
    };
    let top = [&admin, &md, &pings].iter().map(|r| position(r)).fold(f64::NEG_INFINITY, f64::max);
    let order: Vec<Value> = [&admin, &md, &pings].iter().enumerate().map(|(i, r)| obj(vec![("id", js::get(r, "id").clone()), ("position", js::n(top - i as f64))])).collect();
    run.step("role order", run.call("PATCH", &format!("{g}/roles"), Some(Value::Array(order)))).await;
    if let Some(runner) = runner.filter(|r| !r.is_empty()) {
        run.step("Admin for you", run.call("PUT", &format!("{g}/members/{runner}/roles/{}", id(&admin)), None)).await;
    }

    // What Discord made with the server: its first text channel ("chung" in Vietnamese) becomes #general, its voice
    // channel "General"; both move into Community below, and Discord's categories go once empty.
    let defaults: Vec<Value> = channels
        .borrow()
        .iter()
        .filter(|c| js::get(c, "type").as_i64() == Some(CATEGORY) && js::get(c, "name").as_str().map(|n| DISCORD_CATEGORIES.contains(&n)).unwrap_or(false))
        .cloned()
        .collect();
    let in_default = |c: &Value| defaults.iter().any(|d| js::get(d, "id") == js::get(c, "parent_id"));
    let theirs = |kind: i64| channels.borrow().iter().find(|c| js::get(c, "type").as_i64() == Some(kind) && in_default(c)).cloned();
    let has_general = channels.borrow().iter().any(|c| js::get(c, "type").as_i64() == Some(TEXT) && js::get(c, "name").as_str() == Some("general"));
    if !has_general {
        if let Some(t) = theirs(TEXT) {
            let cid = id(&t);
            if let Some(changed) = run.step("rename #general", run.call("PATCH", &format!("/channels/{cid}"), Some(obj(vec![("name", Value::String("general".into()))])))).await {
                if let Some(c) = channels.borrow_mut().iter_mut().find(|c| id(c) == cid) {
                    assign(c, &changed);
                }
            }
        }
    }
    if let Some(v) = theirs(VOICE) {
        if js::get(&v, "name").as_str() != Some("General") {
            let cid = id(&v);
            if let Some(changed) = run.step("rename General", run.call("PATCH", &format!("/channels/{cid}"), Some(obj(vec![("name", Value::String("General".into()))])))).await {
                if let Some(c) = channels.borrow_mut().iter_mut().find(|c| id(c) == cid) {
                    assign(c, &changed);
                }
            }
        }
    }

    let none = || Value::Object(Default::default());
    let info_id = channel(&run, &g, &channels, "Info", CATEGORY, None, none()).await?;
    let community_id = channel(&run, &g, &channels, "Community", CATEGORY, None, none()).await?;
    let support_id = channel(&run, &g, &channels, "Support", CATEGORY, None, none()).await?;
    let md_id = id(&md);
    let staff_id = channel(&run, &g, &channels, "Staff", CATEGORY, None, obj(vec![("permission_overwrites", only(everyone, &[&md_id], bot))])).await?;
    let info = by_id(&info_id).unwrap_or(Value::Null);
    let community = by_id(&community_id).unwrap_or(Value::Null);
    let support = by_id(&support_id).unwrap_or(Value::Null);
    let staff = by_id(&staff_id).unwrap_or(Value::Null);
    // The trap: everyone may post, and whoever does is banned (scam bots and hacked accounts post in every channel).
    // The count as a voice channel's name at the very top, in no category (Discord puts a category's voice channels after its
    // text ones): seen by all, joined by none, renamed by the bot alone (update_count_channel). One found by name stays put.
    let found_count = channels.borrow().iter().find(|x| js::get(x, "type").as_i64() == Some(VOICE) && is_count_channel(&js::string(js::get(x, "name")))).cloned();
    let count = match found_count {
        Some(c) => Some(c),
        None => {
            run.step("online count", async {
                let c = run
                    .call(
                        "POST",
                        &format!("{g}/channels"),
                        Some(obj(vec![
                            ("name", Value::String(count_channel_name("0"))),
                            ("type", Value::from(VOICE)),
                            ("permission_overwrites", Value::Array(vec![ow(everyone, 0, 0, CONNECT), ow(bot, 1, VIEW | CONNECT | MANAGE_CHANNELS, 0)])),
                        ])),
                    )
                    .await?;
                channels.borrow_mut().push(c.clone());
                run.made.borrow_mut().push(js::string(js::get(&c, "name")));
                Ok(c)
            })
            .await
        }
    };
    let ro = || read_only(everyone, &md_id, bot);
    let trap_id = channel(&run, &g, &channels, "dont-type-here", TEXT, Some(&info), obj(vec![("topic", Value::String("Don't type here: posting bans you at once. A trap for scam bots and hacked accounts.".into()))])).await?;
    let welcome_id = channel(&run, &g, &channels, "welcome", TEXT, Some(&info), obj(vec![("topic", Value::String("What Bloxkeep is, and where to go here".into())), ("permission_overwrites", ro())])).await?;
    let rules_id = channel(&run, &g, &channels, "rules", TEXT, Some(&info), obj(vec![("topic", Value::String("Read these before you post".into())), ("permission_overwrites", ro())])).await?;
    let general_id = channel(&run, &g, &channels, "general", TEXT, Some(&community), obj(vec![("topic", Value::String("Anything about Bloxkeep and Roblox".into()))])).await?;
    let general_vn_id = channel(&run, &g, &channels, "general-vn", TEXT, Some(&community), obj(vec![("topic", Value::String("Trò chuyện bằng tiếng Việt".into()))])).await?;
    // Where people talk with the bot (asks.rs answers every message there): one already named with it stays.
    let found_ask = channels.borrow().iter().find(|x| js::get(x, "type").as_i64() == Some(TEXT) && js::get(x, "name").as_str().unwrap_or("").contains(CHAT_NAME)).map(id);
    let ask_id = match found_ask {
        Some(a) => a,
        None => {
            channel(
                &run,
                &g,
                &channels,
                CHAT_NAME,
                TEXT,
                Some(&community),
                obj(vec![
                    ("topic", Value::String("Talk to Bloxkeep's bot: questions about Bloxkeep and Roblox, no ping needed. It's an AI and can be wrong.".into())),
                    ("rate_limit_per_user", Value::from(5)),
                ]),
            )
            .await?
        }
    };
    let commands_id = channel(&run, &g, &channels, "bot-commands", TEXT, Some(&community), obj(vec![("topic", Value::String("Bot commands here: /help, /download, /robloxstatus and the other bots' commands".into()))])).await?;
    let mod_chat_id = channel(&run, &g, &channels, "mod-chat", TEXT, Some(&staff), obj(vec![("permission_overwrites", only(everyone, &[&md_id], bot))])).await?;
    let mod_log_id = channel(
        &run,
        &g,
        &channels,
        "mod-log",
        TEXT,
        Some(&staff),
        obj(vec![("topic", Value::String("AutoMod alerts and Discord updates".into())), ("permission_overwrites", only(everyone, &[&md_id], bot))]),
    )
    .await?;

    let voices: Vec<Value> = channels.borrow().iter().filter(|c| js::get(c, "type").as_i64() == Some(VOICE) && in_default(c)).cloned().collect();
    for v in voices {
        let cid = id(&v);
        if let Some(changed) = run
            .step(&format!("move {}", js::string(js::get(&v, "name"))), run.call("PATCH", &format!("/channels/{cid}"), Some(obj(vec![("parent_id", Value::String(community_id.clone()))]))))
            .await
        {
            if let Some(c) = channels.borrow_mut().iter_mut().find(|c| id(c) == cid) {
                assign(c, &changed);
            }
        }
    }
    for d in &defaults {
        let empty = !channels.borrow().iter().any(|c| js::get(c, "parent_id") == js::get(d, "id"));
        if empty {
            let did = id(d);
            run.step(&format!("remove {}", js::string(js::get(d, "name"))), async {
                run.call("DELETE", &format!("/channels/{did}"), None).await?;
                let mut list = channels.borrow_mut();
                if let Some(at) = list.iter().position(|c| id(c) == did) {
                    list.remove(at);
                }
                Ok(())
            })
            .await;
        }
    }

    // Community: announcement channels and forums; members verified (an account older than 5 minutes), media scanned for all, notifications for mentions only.
    let features: Vec<Value> = match js::get(&guild, "features") {
        Value::Array(a) => a.clone(),
        _ => return Err(err("Cannot read properties of undefined (reading 'includes')")),
    };
    if !features.iter().any(|f| f.as_str() == Some("COMMUNITY")) {
        run.step("Community", async {
            let mut all = features.clone();
            all.push(Value::String("COMMUNITY".into()));
            run.call(
                "PATCH",
                &g,
                Some(obj(vec![
                    ("features", Value::Array(all)),
                    ("verification_level", Value::from(2)),
                    ("explicit_content_filter", Value::from(2)),
                    ("default_message_notifications", Value::from(1)),
                    ("rules_channel_id", Value::String(rules_id.clone())),
                    ("public_updates_channel_id", Value::String(mod_log_id.clone())),
                    ("description", Value::String(DESCRIPTION.into())),
                    ("preferred_locale", Value::String("en-US".into())),
                ])),
            )
            .await?;
            run.made.borrow_mut().push("Community".into());
            Ok(())
        })
        .await;
    }
    let announcements_id = run
        .step(
            "#announcements",
            channel(&run, &g, &channels, "announcements", NEWS, Some(&info), obj(vec![("topic", Value::String("New Bloxkeep versions and news".into())), ("permission_overwrites", ro())])),
        )
        .await;
    let updates_id = run
        .step(
            "#roblox-updates",
            channel(
                &run,
                &g,
                &channels,
                "roblox-updates",
                NEWS,
                Some(&info),
                obj(vec![
                    ("topic", Value::String("Roblox builds coming and live, and outages. Follow it from your own server too.".into())),
                    ("permission_overwrites", ro()),
                ]),
            ),
        )
        .await;
    // New Bloxkeep versions have their own channel: one named so by hand (with an emoji before it, say) stays where it is.
    let found_releases = channels
        .borrow()
        .iter()
        .find(|x| matches!(js::get(x, "type").as_i64(), Some(TEXT) | Some(NEWS)) && js::get(x, "name").as_str().unwrap_or("").contains("bloxkeep-updates"))
        .map(id);
    let made_releases = found_releases.is_none();
    let releases_id = match found_releases {
        Some(r) => Some(r),
        None => {
            run.step(
                "#bloxkeep-updates",
                channel(&run, &g, &channels, "bloxkeep-updates", NEWS, Some(&info), obj(vec![("topic", Value::String("New Bloxkeep versions: what each one adds and fixes.".into())), ("permission_overwrites", ro())])),
            )
            .await
        }
    };
    let forum = |name: &'static str, topic: &'static str, tags: &'static [&'static str]| {
        let channels = &channels;
        let run = &run;
        let g = &g;
        let support = &support;
        async move {
            run.step(
                &format!("#{name}"),
                channel(
                    run,
                    g,
                    channels,
                    name,
                    FORUM,
                    Some(support),
                    obj(vec![
                        ("topic", Value::String(topic.into())),
                        ("available_tags", Value::Array(tags.iter().map(|t| obj(vec![("name", Value::String((*t).into()))])).collect())),
                        ("default_sort_order", Value::from(0)),
                    ]),
                ),
            )
            .await
        }
    };
    let help_id = forum("help", "One question per post. Say what you did, what happened, and your Bloxkeep version.", &["Question", "Multi-Roblox", "Accounts", "Launching", "Solved"]).await;
    let bugs_id = forum("bug-reports", "One bug per post: the steps, what happened, what you expected. Settings › Send feedback can attach the error log.", &["Bug", "Crash", "Fixed", "Can't reproduce"]).await;
    let ideas_id = forum("ideas", "One idea per post. React to the ones you want.", &["Idea", "Planned", "Done", "Not planned"]).await;

    let community_voices: Vec<Option<String>> =
        channels.borrow().iter().filter(|c| js::get(c, "type").as_i64() == Some(VOICE) && js::get(c, "parent_id").as_str() == Some(community_id.as_str())).map(|c| Some(id(c))).collect();
    let mut third = vec![Some(general_id.clone()), Some(general_vn_id.clone()), Some(ask_id.clone()), Some(commands_id.clone())];
    third.extend(community_voices);
    let groups: Vec<Vec<Option<String>>> = vec![
        vec![Some(info_id.clone()), Some(community_id.clone()), Some(support_id.clone()), Some(staff_id.clone())],
        {
            let mut info = vec![Some(trap_id.clone()), Some(welcome_id.clone()), Some(rules_id.clone()), announcements_id.clone(), updates_id.clone()];
            if made_releases {
                info.push(releases_id.clone());
            }
            info
        },
        third,
        vec![help_id.clone(), bugs_id.clone(), ideas_id.clone()],
        vec![Some(mod_chat_id.clone()), Some(mod_log_id.clone())],
    ];
    let order: Vec<Value> = groups
        .iter()
        .flat_map(|list| list.iter().flatten().enumerate().map(|(position, c)| obj(vec![("id", Value::String(c.clone())), ("position", Value::from(position))])).collect::<Vec<_>>())
        .collect();
    run.step("order", run.call("PATCH", &format!("{g}/channels"), Some(Value::Array(order)))).await;

    // No onboarding: newcomers get in through the bot's own captcha in #verify (/verify set, by hand: its Keeper role sees
    // the server), and Discord's onboarding wants channels open to everyone.

    // AutoMod, alerts to #mod-log.
    run.step("AutoMod", async {
        let have: Vec<String> = run.call("GET", &format!("{g}/auto-moderation/rules"), None).await?.as_array().cloned().unwrap_or_default().iter().map(|r| js::string(js::get(r, "name"))).collect();
        let block = |message: Option<&str>| {
            let mut b = obj(vec![("type", Value::from(1))]);
            if let Some(m) = message {
                b["metadata"] = obj(vec![("custom_message", Value::String(m.into()))]);
            }
            b
        };
        let alert = obj(vec![("type", Value::from(2)), ("metadata", obj(vec![("channel_id", Value::String(mod_log_id.clone()))]))]);
        let list = vec![
            obj(vec![
                ("name", Value::String("Roblox cookies and scams".into())),
                ("trigger_type", Value::from(1)),
                (
                    "trigger_metadata",
                    obj(vec![
                        // A Roblox cookie, wherever it is in a message; free Robux or Nitro and their tools.
                        ("regex_patterns", Value::Array(vec![Value::String("_\\|WARNING:-DO-NOT-SHARE-THIS".into()), Value::String("\\.ROBLOSECURITY".into())])),
                        (
                            "keyword_filter",
                            Value::Array(
                                ["free robux", "*freerobux*", "robux generator", "robux hack", "free nitro", "nitro giveaway", "cookie logger"].iter().map(|k| Value::String((*k).into())).collect(),
                            ),
                        ),
                    ]),
                ),
                ("actions", Value::Array(vec![block(Some("Blocked: never share your Roblox cookie, and no free-Robux or Nitro offers here.")), alert.clone()])),
            ]),
            obj(vec![("name", Value::String("Spam".into())), ("trigger_type", Value::from(3)), ("actions", Value::Array(vec![block(None), alert.clone()]))]),
            obj(vec![
                ("name", Value::String("Mention spam".into())),
                ("trigger_type", Value::from(5)),
                ("trigger_metadata", obj(vec![("mention_total_limit", Value::from(5)), ("mention_raid_protection_enabled", Value::Bool(true))])),
                ("actions", Value::Array(vec![block(None), alert.clone()])),
            ]),
            obj(vec![
                ("name", Value::String("Bad words".into())),
                ("trigger_type", Value::from(4)),
                ("trigger_metadata", obj(vec![("presets", Value::Array(vec![Value::from(1), Value::from(2), Value::from(3)]))])),
                ("actions", Value::Array(vec![block(None)])),
            ]),
        ];
        for rule in list {
            let name = js::string(js::get(&rule, "name"));
            if !have.contains(&name) {
                run.step(&format!("AutoMod {name}"), async {
                    let mut body = obj(vec![("event_type", Value::from(1)), ("enabled", Value::Bool(true))]);
                    assign(&mut body, &rule);
                    run.call("POST", &format!("{g}/auto-moderation/rules"), Some(body)).await?;
                    run.made.borrow_mut().push(format!("AutoMod: {name}"));
                    Ok(())
                })
                .await;
            }
        }
        Ok(())
    })
    .await;

    if !js::truthy(js::get(&guild, "icon")) {
        run.step("icon", async {
            let mut res = js::get_url(&js::var_or(env, "ICON_URL", ICON), &[]).await?;
            let bytes = res.bytes().await?;
            run.call("PATCH", &g, Some(obj(vec![("icon", Value::String(format!("data:image/png;base64,{}", js::base64(&bytes))))]))).await?;
            run.made.borrow_mut().push("icon".into());
            Ok(())
        })
        .await;
    }

    // The bot's posts in #welcome and #rules: updated in place when run again.
    let links = obj(vec![
        ("type", Value::from(1)),
        (
            "components",
            Value::Array(
                [("Download", setup_url()), ("GitHub", REPO.to_string()), ("Website", SITE.to_string())]
                    .iter()
                    .map(|(label, url)| obj(vec![("type", Value::from(2)), ("style", Value::from(5)), ("label", Value::String((*label).into())), ("url", Value::String(url.clone()))]))
                    .collect(),
            ),
        ),
    ]);
    let embed = |title: &str, description: String, color: i64| {
        obj(vec![
            ("title", Value::String(title.into())),
            ("description", Value::String(description)),
            ("color", Value::from(color)),
            ("thumbnail", obj(vec![("url", Value::String(LOGO.into()))])),
            ("footer", obj(vec![("text", Value::String("Bloxkeep".into())), ("icon_url", Value::String(LOGO.into()))])),
        ])
    };
    let post = |cid: Option<String>, body: Value| {
        let run = &run;
        let channels = &channels;
        async move {
            let Some(cid) = cid else { return };
            let name = channels.borrow().iter().find(|c| id(c) == cid).map(|c| js::string(js::get(c, "name"))).unwrap_or_else(|| "undefined".into());
            run.step(&format!("post in #{name}"), async {
                let list = run.call("GET", &format!("/channels/{cid}/messages?limit=20"), None).await?;
                let mine = list.as_array().and_then(|l| l.iter().find(|m| js::get(js::get(m, "author"), "id").as_str() == Some(bot)).cloned());
                if let Some(m) = mine {
                    run.call("PATCH", &format!("/channels/{cid}/messages/{}", id(&m)), Some(body.clone())).await?;
                } else {
                    let mut b = body.clone();
                    b["allowed_mentions"] = obj(vec![("parse", Value::Array(vec![]))]);
                    run.call("POST", &format!("/channels/{cid}/messages"), Some(b)).await?;
                    run.made.borrow_mut().push(format!("post in #{name}"));
                }
                Ok(())
            })
            .await;
        }
    };
    let caught = trap_count(|path| { let run = &run; async move { run.call("GET", &path, None).await.ok() } }, guild_id).await;
    post(Some(trap_id.clone()), obj(vec![("embeds", Value::Array(vec![trap_embed(caught)]))])).await;
    let rules_text = RULES.iter().enumerate().map(|(i, r)| format!("**{}.** {r}", i + 1)).collect::<Vec<_>>().join("\n\n");
    post(Some(rules_id.clone()), obj(vec![("embeds", Value::Array(vec![embed("Rules", rules_text, 0xED4245)]))])).await;
    let at = |c: &Option<String>, fallback: &str| c.as_ref().map(|c| format!("<#{c}>")).unwrap_or_else(|| fallback.to_string());
    let welcome = [
        "Bloxkeep is a free Windows app for your Roblox accounts: sign in once, open several Roblox windows at once, presets, auto-rejoin and play-time statistics. Everything stays on your PC.".to_string(),
        format!("**Start here:** {}, then download Bloxkeep below.", at(&Some(rules_id.clone()), "#rules")),
        format!("**Quick question?** Ask the bot in {}, no ping needed.", at(&Some(ask_id.clone()), &format!("#{CHAT_NAME}"))),
        format!("**Need help?** Post in {}. **Found a bug?** {}. **An idea?** {}.", at(&help_id, "#help"), at(&bugs_id, "#bug-reports"), at(&ideas_id, "#ideas")),
        format!("**Roblox updates:** {} says when a Roblox build is coming, and whether Multi-Roblox still works on it.", at(&updates_id, "#roblox-updates")),
        format!("**New Bloxkeep versions** come in {}.", at(&releases_id, "#bloxkeep-updates")),
        format!("-# English in every channel; Vietnamese in {}.", at(&Some(general_vn_id.clone()), "#general-vn")),
    ]
    .join("\n\n");
    post(Some(welcome_id.clone()), obj(vec![("embeds", Value::Array(vec![embed("Welcome to Bloxkeep", welcome, 0x5865F2)])), ("components", Value::Array(vec![links]))])).await;

    let made = run.made.borrow().clone();
    let failed = run.failed.borrow().clone();
    Ok(obj(vec![
        ("made", Value::Array(made.into_iter().map(Value::String).collect())),
        ("failed", Value::Array(failed.into_iter().map(Value::String).collect())),
        ("updates", updates_id.map(Value::String).unwrap_or(Value::Null)),
        ("releases", releases_id.map(Value::String).unwrap_or(Value::Null)),
        ("pings", js::get(&pings, "id").clone()),
        ("modLog", Value::String(mod_log_id.clone())),
        ("count", count.map(|c| obj(vec![("id", js::get(&c, "id").clone()), ("name", js::get(&c, "name").clone())])).unwrap_or(Value::Null)),
        (
            "trap",
            obj(vec![
                ("channel", Value::String(trap_id)),
                ("exempt", Value::Array(vec![js::get(&admin, "id").clone(), js::get(&md, "id").clone()])),
                ("owner", match js::get(&guild, "owner_id") { Value::Null => Value::Null, v => v.clone() }),
            ]),
        ),
    ]))
}
