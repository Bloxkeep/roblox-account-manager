// Online now (online.rs): the apps' beats, the day's people and peaks, what they play, and /online's numbers.
use super::G;
use crate::js::{self, err, obj, R};
use crate::online::{beat_every, community_of, day_of, safe_integer, scramble, GRACE, GRACE_SLACK_SECONDS, RADAR_MINUTES};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

/** "[🌌] Ride A Pet" → "Ride A Pet": a game's name without its update marks and emoji (at most 60 long). */
pub fn game_name(raw: &str) -> String {
    static MARKS: OnceLock<Regex> = OnceLock::new();
    static SPACES: OnceLock<Regex> = OnceLock::new();
    let marks = MARKS.get_or_init(|| Regex::new("[\\[\\]()【】「」\\p{Extended_Pictographic}\u{FE0F}]+").unwrap());
    let spaces = SPACES.get_or_init(|| Regex::new(&format!("[{}]+", js::S)).unwrap());
    let bare = marks.replace_all(raw, " ");
    let bare = spaces.replace_all(&bare, " ");
    let name = js::cut(js::trim(&bare), 60);
    if name.is_empty() {
        js::cut(raw, 60)
    } else {
        name
    }
}

/** What of a PC's last beat the online table keeps (online.rs KEPT), as text for its `state` column. */
fn kept_state(h: Option<&Value>) -> String {
    let h = h.unwrap_or(&js::NULL);
    Value::Object(crate::online::KEPT.iter().map(|k| (k.to_string(), js::get(h, k).clone())).collect()).to_string()
}

/** {...c} without `ranked`. */
fn without_ranked(c: &Value) -> Value {
    let mut c = c.clone();
    if let Some(o) = c.as_object_mut() {
        o.shift_remove("ranked");
    }
    c
}

impl G {
    /**
     * A beat from a Bloxkeep app (online.rs read_beat): open now, or closing. The answer says when to send the next: later
     * the more are online, so that all the beats together stay within the bot's daily budget (online.rs beat_every).
     */
    pub async fn beat(&self, b: &Value) -> R<Value> {
        let now = js::now();
        let sql = self.sql();
        let day = day_of(now);
        let id = js::string(js::get(b, "id"));
        if js::truthy(js::get(b, "gone")) {
            if self.m.borrow_mut().here.shift_remove(&id).is_some() {
                sql.exec("DELETE FROM online WHERE id = ?", &[id.clone().into()])?;
            }
            // A removal counts once a day per PC (the day's list, under a key of its own), whatever is sent again.
            if js::truthy(js::get(b, "removed")) && self.note_person(&format!("removed:{id}"), now, false).await? {
                let why = js::get(b, "why");
                sql.exec(
                    "INSERT INTO removals (day, why, n) VALUES (?, ?, 1) ON CONFLICT (day, why) DO UPDATE SET n = n + 1",
                    &[day.clone().into(), if why.is_null() { "none".into() } else { why.clone() }],
                )?;
                for kind in ["age", "app"] {
                    let value = js::get(b, kind);
                    if js::truthy(value) {
                        sql.exec(
                            "INSERT INTO removed_from (day, kind, value, n) VALUES (?, ?, ?, 1)\n              ON CONFLICT (day, kind, value) DO UPDATE SET n = n + 1",
                            &[day.clone().into(), kind.into(), value.clone()],
                        )?;
                    }
                }
            }
            return Ok(json!({}));
        }
        // Counted among the day's people once (a restart forgets that it was: the day's list then says so), and only then
        // by how long it has had Bloxkeep and as a new install, so a beat sent again counts nothing twice.
        let counted = self.m.borrow().here.get(&id).map(|h| js::get(h, "counted").clone()).unwrap_or(Value::Null);
        let updated = self.m.borrow().here.get(&id).map(|h| js::get(h, "update").clone()).unwrap_or(Value::Null);
        if counted != Value::String(day.clone()) && self.note_person(&id, now, true).await? {
            if js::truthy(js::get(b, "age")) {
                sql.exec("INSERT INTO ages (day, age, n) VALUES (?, ?, 1) ON CONFLICT (day, age) DO UPDATE SET n = n + 1", &[day.clone().into(), js::get(b, "age").clone()])?;
            }
            if js::truthy(js::get(b, "first")) {
                sql.exec("INSERT INTO installs (day, n) VALUES (?, 1) ON CONFLICT (day) DO UPDATE SET n = n + 1", &[day.clone().into()])?;
                if js::truthy(js::get(b, "back")) {
                    sql.exec("INSERT INTO returns (day, n) VALUES (?, 1) ON CONFLICT (day) DO UPDATE SET n = n + 1", &[day.clone().into()])?;
                }
            }
        }
        // Each update state a PC is in counts once a day for it (the day's list, under a key of its own); looked at only
        // when it changes or the day does.
        if let Some(update) = js::get(b, "update").as_str().map(str::to_string) {
            if (updated.as_str() != Some(update.as_str()) || counted != Value::String(day.clone())) && self.note_person(&format!("update:{update}:{id}"), now, false).await? {
                sql.exec("INSERT INTO updates (day, state, n) VALUES (?, ?, 1) ON CONFLICT (day, state) DO UPDATE SET n = n + 1", &[day.clone().into(), update.into()])?;
            }
        }
        if js::truthy(js::get(b, "watching")) && self.note_person(&format!("watch:{id}"), now, false).await? {
            sql.exec("INSERT INTO watchers (day, n) VALUES (?, 1) ON CONFLICT (day) DO UPDATE SET n = n + 1", &[day.clone().into()])?;
        }
        {
            let mut m = self.m.borrow_mut();
            let was = m.here.get(&id).cloned();
            let since = if js::truthy(js::get(b, "name")) {
                match &was {
                    Some(w) if js::truthy(js::get(w, "name")) => js::get(w, "since").clone(),
                    _ => js::n(now),
                }
            } else {
                Value::Null
            };
            let f = |k: &str| js::get(b, k).clone();
            let h = obj(vec![
                ("until", js::n(now)),
                ("app", f("app")),
                ("lang", f("lang")),
                ("counted", day_of(now).into()),
                ("games", f("games")),
                ("alts", f("alts")),
                ("name", f("name")),
                ("theme", f("theme")),
                ("watching", f("watching")),
                ("update", f("update")),
                ("since", since),
            ]);
            m.here.insert(id.clone(), h);
            for d in js::get(b, "drops").as_array().cloned().unwrap_or_default() {
                m.drops.push(obj(vec![("id", id.clone().into()), ("game", js::get(&d, "game").clone()), ("why", js::get(&d, "why").clone()), ("at", js::n(now))]));
            }
        }
        let count = self.count_here(now);
        let next = self.beat_every(count);
        let until = now + self.online_for(next);
        if let Some(h) = self.m.borrow_mut().here.get_mut(&id) {
            h["until"] = js::n(until);
        }
        sql.exec(
            "INSERT INTO online (id, until, app, lang, state) VALUES (?, ?, ?, ?, ?)\n      ON CONFLICT (id) DO UPDATE SET until = excluded.until, app = excluded.app, lang = excluded.lang, state = excluded.state",
            &[id.clone().into(), js::n(until), js::get(b, "app").clone(), js::get(b, "lang").clone(), kept_state(self.m.borrow().here.get(&id)).into()],
        )?;
        self.note_peak(count, now)?;
        let c = self.community(now);
        let ranked = js::get(&c, "ranked").as_array().cloned().unwrap_or_default();
        let rank = ranked.iter().position(|r| r.as_str() == Some(id.as_str()));
        let mut shown = without_ranked(&c);
        shown["you"] = if js::truthy(js::get(b, "name")) {
            obj(vec![("rank", rank.map(|r| Value::from(r + 1)).unwrap_or(Value::Null)), ("of", Value::from(ranked.len()))])
        } else {
            Value::Null
        };
        Ok(obj(vec![("next", js::n(next)), ("community", shown)]))
    }

    /** The sums alone, for an app not in the count (GET /online/community): no PC's id, no place of its own. */
    pub fn community_shown(&self) -> Value {
        let mut shown = without_ranked(&self.community(js::now()));
        shown["you"] = Value::Null;
        shown
    }

    /** What the apps play now (online.rs community_of), worked out at most every 20 seconds (every beat in the checks). */
    pub fn community(&self, now: f64) -> Value {
        let every = self.num("COMMUNITY_EVERY_MS", 20_000.0);
        {
            let m = self.m.borrow();
            if let (Some(at), Some(c)) = (m.community_at, &m.community_now) {
                if at != 0.0 && now - at < every {
                    return c.clone();
                }
            }
        }
        self.count_here(now);
        let min = match self.var("COMMUNITY_MIN").filter(|v| !v.is_empty()) {
            Some(v) => {
                let n = js::number_of(&v);
                obj(vec![("game", js::n(n)), ("radar", js::n(n))])
            }
            None => json!({}),
        };
        let mut m = self.m.borrow_mut();
        let keep: Vec<Value> = m.drops.iter().filter(|d| js::number(js::get(d, "at")) >= now - RADAR_MINUTES * 60_000.0).cloned().collect();
        let from = keep.len().saturating_sub(5000);
        m.drops = keep[from..].to_vec();
        let c = community_of(&m.here, &m.drops, &m.universes, now, &min);
        m.community_now = Some(c.clone());
        m.community_at = Some(now);
        c
    }

    /**
     * The names of the games the apps play that the bot hasn't read yet, from Roblox (50 in one ask; each asked again
     * after an hour at the most once it failed).
     */
    pub async fn name_universes(&self, now: f64) -> R<()> {
        let mut want: Vec<Value> = Vec::new();
        {
            let m = self.m.borrow();
            for h in m.here.values() {
                for u in js::get(h, "games").as_array().cloned().unwrap_or_default() {
                    let k = js::string(&u);
                    let asked = m.universe_asked.get(&k).map(js::number).unwrap_or(0.0);
                    if !m.universes.contains_key(&k) && now - asked > 3600_000.0 && !want.contains(&u) {
                        want.push(u);
                    }
                }
            }
        }
        let list: Vec<Value> = want.into_iter().take(50).collect();
        if list.is_empty() {
            return Ok(());
        }
        {
            let mut m = self.m.borrow_mut();
            for u in &list {
                m.universe_asked.insert(js::string(u), js::n(now));
            }
        }
        let base = self.var("ROBLOX_GAMES_URL").filter(|u| !u.is_empty()).unwrap_or_else(|| "https://games.roblox.com/v1/games?universeIds=".into());
        let ids = list.iter().map(js::string).collect::<Vec<_>>().join(",");
        let mut got = js::fetch(&format!("{base}{ids}"), "GET", &[("User-Agent", "Bloxkeep-bot/1.0")], None).await?;
        if !(200..300).contains(&got.status_code()) {
            return Err(err(format!("games {}", got.status_code())));
        }
        let body = js::json(&mut got).await?;
        for g in js::get(&body, "data").as_array().cloned().unwrap_or_default() {
            let Some(id) = safe_integer(js::get(&g, "id")) else { continue };
            let Some(raw) = js::get(&g, "name").as_str() else { continue };
            if js::trim(raw).is_empty() {
                continue;
            }
            let name = game_name(raw);
            let place = safe_integer(js::get(&g, "rootPlaceId")).map(js::n).unwrap_or(Value::Null);
            self.m.borrow_mut().universes.insert(js::num_str(id), obj(vec![("name", name.clone().into()), ("place", place.clone())]));
            self.sql().exec("INSERT OR REPLACE INTO universes (id, name, place, at) VALUES (?, ?, ?, ?)", &[js::n(id), name.into(), place, js::n(now)])?;
        }
        Ok(())
    }

    pub fn beat_every(&self, count: f64) -> f64 {
        let budget = self.var("BEAT_BUDGET").map(|v| js::number_of(&v)).filter(|n| *n != 0.0 && !n.is_nan());
        beat_every(count, budget)
    }

    /** Notes a PC in the day's list (scrambled); whether it is new there today. person: counted among the day's people. */
    pub async fn note_person(&self, id: &str, now: f64, person: bool) -> R<bool> {
        let day = day_of(now);
        let sql = self.sql();
        if js::get(&self.m.borrow().day_key, "day").as_str() != Some(day.as_str()) {
            let key = obj(vec![("day", day.clone().into()), ("key", format!("{}{}", js::uuid(), js::uuid()).into())]);
            self.m.borrow_mut().day_key = key.clone();
            self.kv().put("dayKey", &key).await?;
            sql.exec("DELETE FROM seen WHERE day < ?", &[day.clone().into()])?;
        }
        let k = js::string(js::get(&self.m.borrow().day_key, "key"));
        let key = scramble(&k, id);
        let fresh = sql.written("INSERT OR IGNORE INTO seen (day, key) VALUES (?, ?)", &[day.clone().into(), key.into()])? > 0.0;
        if fresh && person {
            sql.exec("INSERT INTO people (day, n) VALUES (?, 1) ON CONFLICT (day) DO UPDATE SET n = n + 1", &[day.into()])?;
        }
        Ok(fresh)
    }

    /** How long a beat that says the next comes in `next` seconds keeps its app online (shorter in the checks). */
    pub fn online_for(&self, next: f64) -> f64 {
        self.num_or("ONLINE_FOR_MS", (next * GRACE + GRACE_SLACK_SECONDS) * 1000.0)
    }

    /** How many are online now; the ones that stopped saying so are forgotten on the way. */
    pub fn count_here(&self, now: f64) -> f64 {
        let gone: Vec<String> = self.m.borrow().here.iter().filter(|(_, h)| now > js::number(js::get(h, "until"))).map(|(k, _)| k.clone()).collect();
        for id in gone {
            self.m.borrow_mut().here.shift_remove(&id);
            let _ = self.sql().exec("DELETE FROM online WHERE id = ?", &[id.into()]);
        }
        self.m.borrow().here.len() as f64
    }

    /** Today's peak, raised when more are online than ever before today. */
    pub fn note_peak(&self, count: f64, now: f64) -> R<()> {
        let day = day_of(now);
        if js::get(&self.m.borrow().peak, "day").as_str() != Some(day.as_str()) {
            let row = self.sql().exec("SELECT * FROM peaks WHERE day = ?", &[day.clone().into()])?.into_iter().next();
            self.m.borrow_mut().peak = row.unwrap_or_else(|| obj(vec![("day", day.clone().into()), ("peak", Value::from(0)), ("at", js::n(now))]));
        }
        if count <= js::number(js::get(&self.m.borrow().peak, "peak")) {
            return Ok(());
        }
        self.m.borrow_mut().peak = obj(vec![("day", day.clone().into()), ("peak", js::n(count)), ("at", js::n(now))]);
        self.sql().exec("INSERT OR REPLACE INTO peaks (day, peak, at) VALUES (?, ?, ?)", &[day.into(), js::n(count), js::n(now)])?;
        Ok(())
    }

    /** What /online and the dashboard show: online now, by version and language, today's peak and the last `back` days' peaks. */
    pub fn online_now(&self, back: usize) -> R<Value> {
        let now = js::now();
        let count = self.count_here(now);
        let tally = |key: &str| -> Value {
            let mut counts: Vec<(Value, f64)> = Vec::new();
            for h in self.m.borrow().here.values() {
                let v = js::get(h, key).clone();
                match counts.iter_mut().find(|(k, _)| *k == v) {
                    Some(c) => c.1 += 1.0,
                    None => counts.push((v, 1.0)),
                }
            }
            let name = |v: &Value| js::string(v);
            counts.sort_by(|a, b| match js::order(b.1 - a.1) {
                std::cmp::Ordering::Equal => js::locale_compare(&name(&a.0), &name(&b.0)),
                o => o,
            });
            Value::Array(counts.into_iter().map(|(name, n)| obj(vec![("name", name), ("n", js::n(n))])).collect())
        };
        let days: Vec<String> = (0..back).rev().map(|n| day_of(now - n as f64 * 86_400_000.0)).collect();
        let sql = self.sql();
        let first: Value = days[0].clone().into();
        let by_day = |table: &str| -> R<Map<String, Value>> {
            let mut m = Map::new();
            for r in sql.exec(&format!("SELECT * FROM {table} WHERE day >= ?"), &[first.clone()])? {
                m.insert(js::string(js::get(&r, "day")), r);
            }
            Ok(m)
        };
        let peaks = by_day("peaks")?;
        let people = by_day("people")?;
        let installs = by_day("installs")?;
        let returns = by_day("returns")?;
        let watchers = by_day("watchers")?;
        let mut ages: Map<String, Value> = Map::new();
        let mut why: Map<String, Value> = Map::new();
        let mut updates: Map<String, Value> = Map::new();
        for r in sql.exec("SELECT * FROM updates WHERE day >= ?", &[first.clone()])? {
            let e = updates.entry(js::string(js::get(&r, "day"))).or_insert_with(|| json!({}));
            e[js::string(js::get(&r, "state"))] = js::get(&r, "n").clone();
        }
        for r in sql.exec("SELECT * FROM ages WHERE day >= ?", &[first.clone()])? {
            let e = ages.entry(js::string(js::get(&r, "day"))).or_insert_with(|| json!({}));
            e[js::string(js::get(&r, "age"))] = js::get(&r, "n").clone();
        }
        for r in sql.exec("SELECT * FROM removals WHERE day >= ?", &[first.clone()])? {
            let e = why.entry(js::string(js::get(&r, "day"))).or_insert_with(|| json!({}));
            e[js::string(js::get(&r, "why"))] = js::get(&r, "n").clone();
        }
        let mut gone_ages: Map<String, Value> = Map::new();
        let mut gone_apps: Map<String, Value> = Map::new();
        for r in sql.exec("SELECT * FROM removed_from WHERE day >= ?", &[first.clone()])? {
            let into = if js::get(&r, "kind").as_str() == Some("age") { &mut gone_ages } else { &mut gone_apps };
            let e = into.entry(js::string(js::get(&r, "day"))).or_insert_with(|| json!({}));
            e[js::string(js::get(&r, "value"))] = js::get(&r, "n").clone();
        }
        // People: none counted yet today is 0; an earlier day without a number is one from before they were counted (null).
        let today = days.last().cloned().unwrap_or_default();
        let shown: Vec<Value> = days
            .iter()
            .map(|day| {
                let p = peaks.get(day);
                let removed: f64 = why.get(day).and_then(|w| w.as_object()).map(|w| w.values().map(js::number).sum()).unwrap_or(0.0);
                obj(vec![
                    ("day", day.clone().into()),
                    ("peak", p.map(|p| js::get(p, "peak").clone()).filter(|v| !v.is_null()).unwrap_or(Value::from(0))),
                    ("at", p.map(|p| js::get(p, "at").clone()).unwrap_or(Value::Null)),
                    ("people", people.get(day).map(|r| js::get(r, "n").clone()).filter(|v| !v.is_null()).unwrap_or(if *day == today { Value::from(0) } else { Value::Null })),
                    ("installs", installs.get(day).map(|r| js::get(r, "n").clone()).filter(|v| !v.is_null()).unwrap_or(Value::from(0))),
                    ("returns", returns.get(day).map(|r| js::get(r, "n").clone()).filter(|v| !v.is_null()).unwrap_or(Value::from(0))),
                    ("watchers", watchers.get(day).map(|r| js::get(r, "n").clone()).filter(|v| !v.is_null()).unwrap_or(Value::from(0))),
                    ("ages", ages.get(day).cloned().unwrap_or_else(|| json!({}))),
                    ("updates", updates.get(day).cloned().unwrap_or_else(|| json!({}))),
                    ("removed", js::n(removed)),
                    ("why", why.get(day).cloned().unwrap_or_else(|| json!({}))),
                    ("goneAges", gone_ages.get(day).cloned().unwrap_or_else(|| json!({}))),
                    ("goneApps", gone_apps.get(day).cloned().unwrap_or_else(|| json!({}))),
                ])
            })
            .collect();
        let watching = self.m.borrow().here.values().filter(|h| js::truthy(js::get(h, "watching"))).count();
        let for_minutes = (self.online_for(self.beat_every(count)) / 60_000.0 + 0.5).floor();
        let apps = tally("app");
        let languages = tally("lang");
        let updates_now = tally("update");
        Ok(obj(vec![
            ("now", js::n(count)),
            ("watching", Value::from(watching)),
            ("at", js::iso(now).into()),
            ("forMinutes", js::n(for_minutes)),
            ("today", shown.last().cloned().unwrap_or(Value::Null)),
            ("days", Value::Array(shown)),
            ("apps", apps),
            ("languages", languages),
            ("updatesNow", updates_now),
            ("community", without_ranked(&self.community(now))),
        ]))
    }
}
