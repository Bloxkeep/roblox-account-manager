// Bloxkeep from Discord (remote.rs): the apps' sockets, /pc, its live cards and the bot's emojis made for them.
use super::{spawn, later, Ask, Code, Tok, Waiting, G};
use crate::discord::{api, reply_url};
use crate::emojis::{emoji_name, keys_in, picture_of, put_emojis, MAKE_AT_ONCE, MAX_EMOJIS};
use crate::js::{self, err, obj, R};
use crate::remote::{
    app_command, choices, handle_of, make_code, pc_id, pc_text as PC_TEXT, read_answer, read_code, read_hello, read_icons, ALLOW_FOR, ALL_ACCOUNTS_COMMANDS, ANSWER_WAIT, BOARD_FOR, BOARD_GAP,
    CARD as LAYOUT, CODE_FOR, CODE_GRACE, COMMANDS_PER_MINUTE, MAX_BOARDS, MAX_CODES, MAX_MESSAGE, MAX_PCS, MAX_UNLINKED, MESSAGES_PER_MINUTE, REASKED_GAP, SHOTS_PER_MINUTE, TOKEN_FOR,
    WRONG_CODES, WRONG_WINDOW,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::rc::Rc;
use worker::{Request, Response, WebSocket, WebSocketPair};

/** What a command is for: a linked PC (its row: pc, label), or the words saying why none. */
pub enum Pick {
    Pc(Value),
    Why(String),
}

/** A PC's app while connected: its socket, and what it said about itself. */
pub struct App {
    pub ws: WebSocket,
    pub hello: Value,
}

/** String(x) of an option's value, "undefined" when there is none. */
fn said_as(x: &Value) -> String {
    if x.is_null() {
        "undefined".into()
    } else {
        js::string(x)
    }
}

/** ws.send(JSON.stringify(v)) */
fn tell(ws: &WebSocket, v: &Value) {
    let _ = ws.send_with_str(js::stringify(v));
}

/** Whether the socket is open (readyState === WebSocket.OPEN). */
fn open(ws: &WebSocket) -> bool {
    let raw: &web_sys::WebSocket = ws.as_ref();
    raw.ready_state() == web_sys::WebSocket::OPEN
}

/** x ?? y on values (null standing for undefined too). */
fn or(x: &Value, y: Value) -> Value {
    if x.is_null() {
        y
    } else {
        x.clone()
    }
}

/** A JSON list of strings, as names (autocomplete). */
fn names(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(js::string).collect()).unwrap_or_default()
}

/** (await res.json().catch(() => fallback)) */
async fn json_or(res: &mut Response, fallback: Value) -> Value {
    js::json_of(res).await.unwrap_or(fallback)
}

fn ok(res: &Response) -> bool {
    (200..300).contains(&res.status_code())
}

impl G {
    /** A Bloxkeep app connecting (worker.rs /remote/connect): its socket, one per PC; told at once whether it's linked. */
    pub async fn connect_socket(self: &Rc<Self>, req: &Request) -> R<Response> {
        let url = req.url()?;
        let upgrade = req.headers().get("Upgrade")?;
        if url.path() == "/feeds/connect" && upgrade.as_deref() == Some("websocket") {
            return self.feed_socket().await;
        }
        if url.path() != "/remote/connect" || upgrade.as_deref() != Some("websocket") {
            return Ok(Response::ok("not found")?.with_status(404));
        }
        let auth = req.headers().get("Authorization")?.unwrap_or_default();
        let Some(pc) = pc_id(&strip_bearer(&auth)) else { return Ok(Response::ok("no key")?.with_status(401)) };
        // Apps that aren't linked yet are let in up to a limit, so made-up keys can't fill the object; linked ones always.
        // Counted socket by socket: links of PCs that aren't connected (most of them) once made room for that many more
        // made-up keys (2026-10-30 review).
        let linked = !self.sql().exec("SELECT 1 FROM links WHERE pc = ?", &[pc.clone().into()])?.is_empty();
        if !linked && self.unlinked_sockets()? as f64 >= self.num("MAX_UNLINKED", MAX_UNLINKED) {
            return Ok(Response::ok("busy")?.with_status(503));
        }
        for old in self.sockets(Some(&pc)) {
            let _ = old.close(Some(4000), Some("connected again"));
        }
        let pair = WebSocketPair::new()?;
        let (client, server) = (pair.client, pair.server);
        self.state().accept_websocket_with_tags(&server, &[&pc]);
        js::attach(&server, &json!({ "pc": pc, "hello": null }));
        tell(&server, &self.link_state(&pc)?);
        // Back within the grace its code had once it left (web_socket_close): the code works its full ten minutes again.
        {
            let mut m = self.m.borrow_mut();
            for c in m.codes.values_mut() {
                if c.pc == pc && c.until > js::now() {
                    c.until = c.ends;
                }
            }
        }
        // A link it was asked to allow before it connected again: asked again.
        let ask = self.m.borrow().asking.get(&pc).filter(|a| a.until > js::now()).map(|a| self.ask_message(a));
        if let Some(ask) = ask {
            tell(&server, &ask);
        }
        Ok(Response::from_websocket(client)?)
    }

    /** The sockets of apps whose PC isn't linked. */
    pub fn unlinked_sockets(&self) -> R<usize> {
        let linked: Vec<String> = self.sql().exec("SELECT pc FROM links", &[])?.iter().map(|r| js::string(js::get(r, "pc"))).collect();
        let mut n = 0;
        for ws in self.sockets(None) {
            let pc = js::get(&js::attachment(&ws), "pc").clone();
            // not the game feeds' sockets: they have no PC
            if js::truthy(&pc) && !linked.contains(&js::string(&pc)) {
                n += 1;
            }
        }
        Ok(n)
    }

    /** What a PC is told of a link waiting for its Allow: who asks (their @username and id), and whom it would replace. */
    pub fn ask_message(&self, ask: &Ask) -> Value {
        let user = self.m.borrow().handles.get(&ask.user).cloned().unwrap_or_else(|| ask.user.clone());
        obj(vec![("t", "ask".into()), ("user", user.into()), ("id", ask.user.clone().into()), ("replacing", ask.replacing.clone())])
    }

    /** Whether this PC is linked, and to whom (the name Discord showed them by when they last used /pc). */
    pub fn link_state(&self, pc: &str) -> R<Value> {
        let link = self.sql().exec("SELECT user FROM links WHERE pc = ?", &[pc.into()])?.into_iter().next();
        let user = match &link {
            Some(l) => self.m.borrow().names.get(&js::string(js::get(l, "user"))).cloned().unwrap_or(Value::Null),
            None => Value::Null,
        };
        Ok(obj(vec![("t", "link".into()), ("linked", Value::Bool(link.is_some())), ("user", user)]))
    }

    /** The socket of a PC's app, and what it said about itself, while connected. */
    pub fn app_of(&self, pc: &str) -> Option<App> {
        let ws = self.sockets(Some(pc)).into_iter().next()?;
        let hello = js::get(&js::attachment(&ws), "hello").clone();
        Some(App { ws, hello })
    }

    /** The accounts' and presets' names a PC's app last gave (autocomplete). */
    pub fn names_of(&self, pc: &str) -> R<Value> {
        let Some(row) = self.sql().exec("SELECT accounts, presets FROM pc_names WHERE pc = ?", &[pc.into()])?.into_iter().next() else { return Ok(Value::Null) };
        let parse = |k: &str| js::parse(&js::string(js::get(&row, k))).ok_or_else(|| err("Unexpected token in JSON"));
        Ok(obj(vec![("accounts", parse("accounts")?), ("presets", parse("presets")?)]))
    }

    pub async fn web_socket_message(self: Rc<Self>, ws: WebSocket, raw: worker::WebSocketIncomingMessage) -> R<()> {
        let raw = match raw {
            worker::WebSocketIncomingMessage::String(s) if js::len16(&s) <= MAX_MESSAGE => s,
            _ => {
                let _ = ws.close(Some(1009), Some("too large"));
                return Ok(());
            }
        };
        let Some(m) = js::parse(&raw) else { return Ok(()) };
        let mut me = js::attachment(&ws);
        if me.is_null() {
            me = json!({});
        }
        let pc = js::get(&me, "pc").clone();
        let sql = self.sql();
        if js::truthy(js::get(&me, "feeds")) {
            // a game feeds' socket only listens (its "ping" is answered without waking anything)
            let _ = ws.close(Some(1008), Some("listen only"));
            return Ok(());
        }
        if !js::truthy(&pc) || !(m.is_object() || m.is_array()) {
            return Ok(());
        }
        let pc = js::string(&pc);
        // More than an app ever sends (its names, a code now and then, answers): the socket is closed.
        let now = js::now();
        let count = {
            let mut mem = self.m.borrow_mut();
            mem.heard.retain(|(w, _)| open(w) || js::same_socket(w, &ws));
            let at = match mem.heard.iter().position(|(w, _)| js::same_socket(w, &ws)) {
                Some(i) => i,
                None => {
                    mem.heard.push((ws.clone(), Vec::new()));
                    mem.heard.len() - 1
                }
            };
            let times = &mut mem.heard[at].1;
            times.retain(|t| *t > now - 60_000.0);
            times.push(now);
            times.len()
        };
        if count as f64 > self.num("MESSAGES_PER_MINUTE", MESSAGES_PER_MINUTE) {
            let _ = ws.close(Some(1008), Some("too many messages"));
            return Ok(());
        }
        let t = js::get(&m, "t").as_str().unwrap_or("").to_string();
        let id = js::get(&m, "id").as_str().map(String::from);
        let asked = self.m.borrow().asking.contains_key(&pc);
        if (t == "allow" || t == "deny") && asked {
            // the person at the PC answered a link
            // An answer to someone else's question (another /pc link replaced it while the box was up): nobody is linked by
            // it, and the PC is asked the question it has now. An app that doesn't say whose (1.0.12, 1.0.13): its Allow
            // right after the question changed is taken as one pressed on the old question (2026-10-30 review).
            let gap = self.num("REASKED_GAP_MS", REASKED_GAP);
            let (stale, again) = {
                let mut mem = self.m.borrow_mut();
                let ask = mem.asking.get_mut(&pc).unwrap();
                let stale = match js::get(&m, "user").as_str() {
                    Some(u) => u != ask.user,
                    None => t == "allow" && ask.replaced_at != 0.0 && now - ask.replaced_at < gap,
                };
                if stale {
                    ask.replaced_at = 0.0; // asked again now: the next answer is to this question
                }
                (stale, stale.then(|| ask.clone()))
            };
            if stale {
                tell(&ws, &self.ask_message(&again.unwrap()));
                return Ok(());
            }
            let ask = self.m.borrow_mut().asking.remove(&pc).unwrap();
            ask.timer.cancel();
            let me2 = self.clone();
            let token = ask.token.clone();
            let edit = move |data: Value| {
                let me2 = me2.clone();
                let token = token.clone();
                async move {
                    let mut data = data;
                    data["allowed_mentions"] = json!({ "parse": [] });
                    let app = me2.var("DISCORD_APP_ID").unwrap_or_else(|| "undefined".into());
                    let _ = api(&me2.env, "PATCH", &format!("/webhooks/{app}/{token}/messages/@original"), Some(&data), &[]).await;
                }
            };
            if t == "deny" || ask.until < now {
                tell(&ws, &self.link_state(&pc)?);
                edit(json!({ "content": if t == "deny" { PC_TEXT::refused_link(&ask.label) } else { PC_TEXT::allow_late(&ask.label) } })).await;
                return Ok(());
            }
            sql.exec("INSERT OR REPLACE INTO links (pc, user, label, at) VALUES (?, ?, ?, ?)", &[pc.clone().into(), ask.user.clone().into(), ask.label.clone().into(), js::n(now)])?;
            tell(&ws, &self.link_state(&pc)?);
            edit(json!({ "content": PC_TEXT::linked(&ask.label) })).await;
            return Ok(());
        }
        if t == "hello" {
            // its PC's, accounts' and presets' names (autocomplete), sent again when they change
            // A socket's attachment holds 2 KB: the names (autocomplete) wait in a table, the rest stays with the socket.
            let mut hello = read_hello(&m);
            let o = hello.as_object_mut().unwrap();
            let accounts = o.shift_remove("accounts").unwrap_or(Value::Null);
            let presets = o.shift_remove("presets").unwrap_or(Value::Null);
            sql.exec("INSERT OR REPLACE INTO pc_names (pc, accounts, presets) VALUES (?, ?, ?)", &[pc.clone().into(), js::stringify(&accounts).into(), js::stringify(&presets).into()])?;
            me["hello"] = hello.clone();
            js::attach(&ws, &me);
            sql.exec("UPDATE links SET label = ? WHERE pc = ?", &[js::get(&hello, "name").clone(), pc.clone().into()])?;
            if js::truthy(js::get(&hello, "stats")) {
                // its live cards, again after a restart
                tell(&ws, &self.boards_of(&pc)?);
            }
            return Ok(());
        }
        if t == "code" {
            // a code to link it, replacing any earlier one
            // Connected again with a code still shown (keep): the same one while it still works here, else a new one (a
            // restart forgot it, and typing it would count as a wrong guess).
            let keep = js::get(&m, "keep").as_str().map(String::from);
            if let Some(keep) = &keep {
                let again = {
                    let mut mem = self.m.borrow_mut();
                    match mem.codes.get_mut(keep) {
                        Some(c) if c.pc == pc && c.until > now => {
                            c.until = c.ends;
                            Some(c.until)
                        }
                        _ => None,
                    }
                };
                if let Some(until) = again {
                    tell(&ws, &obj(vec![("t", "code".into()), ("code", keep.clone().into()), ("until", js::n(until))]));
                    return Ok(());
                }
            }
            self.m.borrow_mut().codes.retain(|_, c| !(c.pc == pc || c.until < now));
            // Full: codes of apps not connected make room first (only connected ones, of which there are so many at most, can
            // fill it).
            let max = self.num("MAX_CODES", MAX_CODES);
            if self.m.borrow().codes.len() as f64 >= max {
                let gone: Vec<String> = self.m.borrow().codes.iter().filter(|(_, c)| self.sockets(Some(&c.pc)).is_empty()).map(|(k, _)| k.clone()).collect();
                let mut mem = self.m.borrow_mut();
                for k in gone {
                    mem.codes.remove(&k);
                }
            }
            if self.m.borrow().codes.len() as f64 >= max {
                tell(&ws, &json!({ "t": "busy" }));
                return Ok(());
            }
            let code = {
                let mem = self.m.borrow();
                make_code(|c| mem.codes.contains_key(c))
            };
            let until = now + CODE_FOR;
            // until: earlier while its app is gone (web_socket_close)
            self.m.borrow_mut().codes.insert(code.clone(), Code { pc: pc.clone(), until, ends: until });
            tell(&ws, &obj(vec![("t", "code".into()), ("code", code.into()), ("until", js::n(until))]));
            return Ok(());
        }
        if t == "board" && id.is_some() {
            // a live card's numbers
            return self.edit_board(&ws, &pc, &m).await;
        }
        if t == "unlink" {
            // turned off in the app, or unlinked there
            sql.exec("DELETE FROM links WHERE pc = ?", &[pc.clone().into()])?;
            sql.exec("DELETE FROM pc_names WHERE pc = ?", &[pc.clone().into()])?;
            let ask = {
                let mut mem = self.m.borrow_mut();
                mem.codes.retain(|_, c| c.pc != pc);
                mem.asking.remove(&pc)
            };
            if let Some(a) = ask {
                a.timer.cancel();
            }
            tell(&ws, &self.link_state(&pc)?);
            return Ok(());
        }
        if t == "answer" {
            if let Some(id) = &id {
                if self.m.borrow().answers.get(id).map(|w| w.pc.as_str()) != Some(pc.as_str()) {
                    return Ok(());
                }
                let data = self.with_emojis(read_answer(&m), read_icons(&m)).await?;
                // (Looked up again: making emojis can outlast the quick answer, which then waits as a late one.)
                let done = self.m.borrow().answers.get(id).filter(|w| w.pc == pc).map(|w| w.done.clone());
                if let Some(done) = done {
                    done(data);
                }
                return Ok(());
            }
        }
        if t == "shown" {
            if let Some(id) = &id {
                // a screenshot's pictures sent to Discord by the PC itself
                let mut mem = self.m.borrow_mut();
                if mem.answers.get(id).is_some_and(|w| w.pc == pc) {
                    if let Some(w) = mem.answers.remove(id) {
                        if let Some(late) = w.late {
                            late.cancel();
                        }
                    }
                }
                return Ok(());
            }
        }
        if t == "later" {
            if let Some(id) = &id {
                // how it went, once done (a preset's windows all open)
                let tok = self.m.borrow().tokens.get(id).cloned();
                if let Some(tok) = tok.filter(|t| t.pc == pc && t.until > js::now()) {
                    let app = self.var("DISCORD_APP_ID").unwrap_or_else(|| "undefined".into());
                    let _ = api(&self.env, "POST", &format!("/webhooks/{app}/{}", tok.token), Some(&read_answer(&m)), &[]).await;
                }
            }
        }
        Ok(())
    }

    pub fn web_socket_close(&self, ws: &WebSocket, code: f64) {
        let code = if code == 1005.0 || code == 1006.0 { 1000 } else { code as u16 };
        let _ = ws.close(Some(code), Some("bye"));
        // Its code works only a little longer, unless the PC is connected again on another socket: apps gone don't keep
        // codes for ten minutes (2026-10-30 review: made-up keys connecting, asking and leaving filled the room for codes).
        // Not at once: an app from before (1.0.12, 1.0.13) back after a blip still shows that code, and never asks again.
        let pc = js::get(&js::attachment(ws), "pc").clone();
        let until = js::now() + CODE_GRACE;
        if js::truthy(&pc) {
            let pc = js::string(&pc);
            if !self.sockets(Some(&pc)).iter().any(|other| !js::same_socket(other, ws) && open(other)) {
                for waiting in self.m.borrow_mut().codes.values_mut() {
                    if waiting.pc == pc && waiting.until > until {
                        waiting.until = until;
                    }
                }
            }
        }
    }

    /** The PCs a Discord account linked, oldest first. */
    pub fn pcs_of(&self, user: &str) -> R<Vec<Value>> {
        self.sql().exec("SELECT pc, label FROM links WHERE user = ? ORDER BY at", &[user.into()])
    }

    fn which(pcs: &[Value]) -> String {
        PC_TEXT::which_pc(&pcs.iter().map(|p| format!("**{}**", js::string(js::get(p, "label")))).collect::<Vec<_>>().join(", "))
    }

    /** The PC /pc unlink is for: never guessed among several, and of two with one name the one not connected (a PC left behind). */
    pub fn pick_to_unlink(&self, pcs: &[Value], wanted: &Value) -> Pick {
        if pcs.len() > 1 && !js::truthy(wanted) {
            return Pick::Why(Self::which(pcs));
        }
        let w = said_as(wanted).to_lowercase();
        let named: Vec<&Value> = pcs.iter().filter(|p| js::string(js::get(p, "label")).to_lowercase() == w).collect();
        match named.into_iter().find(|p| self.app_of(&js::string(js::get(p, "pc"))).is_none()) {
            Some(p) => Pick::Pc(p.clone()),
            None => self.pick_pc(pcs, wanted),
        }
    }

    /** The PC a command is for: the one named, else the only one, else the only one connected. A string says why none. */
    pub fn pick_pc(&self, pcs: &[Value], wanted: &Value) -> Pick {
        if pcs.is_empty() {
            return Pick::Why(PC_TEXT::NO_PC.into());
        }
        if js::truthy(wanted) {
            let w = said_as(wanted).to_lowercase();
            let named: Vec<&Value> = pcs.iter().filter(|p| js::string(js::get(p, "label")).to_lowercase() == w).collect();
            if named.is_empty() {
                return Pick::Why(PC_TEXT::unknown_pc(&js::string(wanted)));
            }
            return Pick::Pc(named.iter().find(|p| self.app_of(&js::string(js::get(p, "pc"))).is_some()).copied().unwrap_or(named[0]).clone());
        }
        if pcs.len() == 1 {
            return Pick::Pc(pcs[0].clone());
        }
        let up: Vec<&Value> = pcs.iter().filter(|p| self.app_of(&js::string(js::get(p, "pc"))).is_some()).collect();
        if up.len() == 1 {
            Pick::Pc(up[0].clone())
        } else {
            Pick::Why(Self::which(pcs))
        }
    }

    /** /pc: link, unlink here, or a command handed to the PC and its answer shown (edited in when it comes late). */
    pub async fn pc_command(self: &Rc<Self>, i: &Value) -> R<Value> {
        let user = or(js::get(js::get(i, "member"), "user"), js::get(i, "user").clone());
        let sub = js::get(js::get(i, "data"), "options").as_array().and_then(|o| o.first()).cloned().unwrap_or(Value::Null);
        let opt = |n: &str| -> Value { js::get(&sub, "options").as_array().and_then(|o| o.iter().find(|o| js::get(o, "name").as_str() == Some(n))).map(|o| js::get(o, "value").clone()).unwrap_or(Value::Null) };
        let mine = |data: Value| -> Value {
            let mut d = json!({ "allowed_mentions": { "parse": [] } });
            crate::ideas::assign(&mut d, &data);
            d["flags"] = Value::from(64);
            json!({ "type": 4, "data": d })
        };
        let sql = self.sql();
        let now = js::now();
        let user_id = js::get(&user, "id");
        if !js::truthy(user_id) {
            return Ok(mine(json!({ "content": "?" })));
        }
        let user_id = js::string(user_id);
        {
            let name = [js::get(&user, "global_name"), js::get(&user, "username")].into_iter().find(|v| js::truthy(v)).cloned().unwrap_or(Value::Null);
            let mut m = self.m.borrow_mut();
            m.names.insert(user_id.clone(), name);
            m.handles.insert(user_id.clone(), handle_of(&user));
        }
        let times: Vec<f64> = self.m.borrow().sent.get(&user_id).cloned().unwrap_or_default().into_iter().filter(|t| *t > now - 60_000.0).collect();
        if times.len() as f64 >= self.num("COMMANDS_PER_MINUTE", COMMANDS_PER_MINUTE) {
            return Ok(mine(json!({ "content": PC_TEXT::TOO_FAST })));
        }
        let mut times = times;
        times.push(now);
        self.m.borrow_mut().sent.insert(user_id.clone(), times);
        let sub_name = js::get(&sub, "name").as_str().map(String::from);
        let token = js::string(js::get(i, "token"));
        if sub_name.as_deref() == Some("link") {
            // A few wrong codes per person in ten minutes, so codes can't be guessed.
            let wrong: Vec<f64> = self.m.borrow().wrong.get(&user_id).cloned().unwrap_or_default().into_iter().filter(|t| *t > now - WRONG_WINDOW).collect();
            if wrong.len() >= WRONG_CODES {
                return Ok(mine(json!({ "content": PC_TEXT::TOO_MANY_WRONG })));
            }
            let typed = read_code(&opt("code"));
            let code = self.m.borrow().codes.get(&typed).cloned();
            let Some(code) = code.filter(|c| c.until >= now) else {
                let mut wrong = wrong;
                wrong.push(now);
                self.m.borrow_mut().wrong.insert(user_id.clone(), wrong);
                return Ok(mine(json!({ "content": PC_TEXT::BAD_CODE })));
            };
            let pcs = self.pcs_of(&user_id)?;
            if !pcs.iter().any(|p| js::string(js::get(p, "pc")) == code.pc) && pcs.len() >= MAX_PCS {
                return Ok(mine(json!({ "content": PC_TEXT::too_many_pcs() })));
            }
            let app = self.app_of(&code.pc);
            let label = app.as_ref().map(|a| js::get(&a.hello, "name").clone()).filter(|n| !n.is_null()).map(|n| js::string(&n)).unwrap_or_else(|| "PC".into());
            let Some(app) = app else { return Ok(mine(json!({ "content": PC_TEXT::offline(&label) }))) };
            self.m.borrow_mut().codes.remove(&typed);
            // An app from before links could be allowed (1.0.12, whose hello never says it can ask): linked at once, as it was.
            // One whose hello isn't known is asked, never linked unasked.
            if js::truthy(&app.hello) && !js::truthy(js::get(&app.hello, "ask")) {
                sql.exec("INSERT OR REPLACE INTO links (pc, user, label, at) VALUES (?, ?, ?, ?)", &[code.pc.clone().into(), user_id.clone().into(), label.clone().into(), js::n(now)])?;
                tell(&app.ws, &self.link_state(&code.pc)?);
                return Ok(mine(json!({ "content": PC_TEXT::linked(&label) })));
            }
            // Not linked yet: the person at the PC allows it in Bloxkeep first, which says who asks (and whom it replaces).
            let before = self.m.borrow().asking.get(&code.pc).cloned();
            if let Some(b) = &before {
                b.timer.cancel();
            }
            let was = sql.exec("SELECT user FROM links WHERE pc = ?", &[code.pc.clone().into()])?.into_iter().next().map(|r| js::get(&r, "user").clone()).unwrap_or(Value::Null);
            let allow_for = self.num("ALLOW_FOR_MS", ALLOW_FOR);
            let timer = {
                let me = self.clone();
                let (pc, token, label) = (code.pc.clone(), token.clone(), label.clone());
                later(allow_for, async move {
                    if me.m.borrow().asking.get(&pc).map(|a| a.token.as_str()) != Some(token.as_str()) {
                        return;
                    }
                    me.m.borrow_mut().asking.remove(&pc);
                    if let Some(app) = me.app_of(&pc) {
                        if let Ok(state) = me.link_state(&pc) {
                            tell(&app.ws, &state);
                        }
                    }
                    let id = me.var("DISCORD_APP_ID").unwrap_or_else(|| "undefined".into());
                    let body = json!({ "content": PC_TEXT::allow_late(&label), "allowed_mentions": { "parse": [] } });
                    let _ = api(&me.env, "PATCH", &format!("/webhooks/{id}/{token}/messages/@original"), Some(&body), &[]).await;
                })
            };
            let replacing = if js::truthy(&was) && js::string(&was) != user_id {
                Value::String(self.m.borrow().handles.get(&js::string(&was)).cloned().unwrap_or_else(|| "another Discord account".into()))
            } else {
                Value::Null
            };
            // Someone else's question still up on the PC: an answer that doesn't say whose comes too soon after this to be
            // to this one (see web_socket_message).
            let replaced_at = match &before {
                Some(b) if b.until > now && b.user != user_id => now,
                _ => 0.0,
            };
            let ask = Ask { user: user_id.clone(), label: label.clone(), token: token.clone(), until: now + allow_for, timer, replacing, replaced_at };
            tell(&app.ws, &self.ask_message(&ask));
            self.m.borrow_mut().asking.insert(code.pc.clone(), ask);
            return Ok(mine(json!({ "content": PC_TEXT::allow_first(&label) })));
        }
        let pcs = self.pcs_of(&user_id)?;
        let pick = if sub_name.as_deref() == Some("unlink") { self.pick_to_unlink(&pcs, &opt("pc")) } else { self.pick_pc(&pcs, &opt("pc")) };
        let pc = match pick {
            Pick::Why(why) => return Ok(mine(json!({ "content": why }))),
            Pick::Pc(pc) => pc,
        };
        let pc_id = js::string(js::get(&pc, "pc"));
        let label = js::string(js::get(&pc, "label"));
        let app = self.app_of(&pc_id);
        if sub_name.as_deref() == Some("unlink") {
            sql.exec("DELETE FROM links WHERE pc = ?", &[pc_id.clone().into()])?;
            if let Some(app) = &app {
                tell(&app.ws, &self.link_state(&pc_id)?);
            }
            return Ok(mine(json!({ "content": PC_TEXT::unlinked(&label) })));
        }
        let name = sub_name.unwrap_or_default();
        let Some(field) = app_command(&name) else { return Ok(mine(json!({ "content": "?" }))) };
        if name == "stats" && opt("live") == Value::Bool(false) {
            // works with the PC off too
            return Ok(mine(self.stop_boards(&user_id, &pc, app.as_ref())?));
        }
        let Some(app) = app else { return Ok(mine(json!({ "content": PC_TEXT::offline(&label) }))) };
        // A screenshot is always "thinking…" first: the PC is handed this answer's own link (reply_url) and edits its
        // pictures in itself, so they never pass through here. Fewer of them a minute than other commands.
        // So is starting Watch remotely: its link is the key to the PC's screen, and the PC puts it in itself.
        let watch = name == "watch" && opt("action") != Value::String("stop".into());
        let has = |k: &str| js::truthy(js::get(&app.hello, k));
        if name == "watch" && !has("watch") {
            return Ok(mine(json!({ "content": PC_TEXT::update_first_watch(&label) })));
        }
        if name == "stats" && !has("stats") {
            return Ok(mine(json!({ "content": PC_TEXT::update_first_stats(&label) })));
        }
        if name == "stats" && opt("live") == Value::Bool(true) {
            return Ok(mine(self.start_board(&user_id, &pc, &app, &opt("game")).await?));
        }
        let shot = name == "screenshot" || watch;
        if name == "screenshot" && !has("shots") {
            return Ok(mine(json!({ "content": PC_TEXT::update_first(&label) })));
        }
        if shot && !watch {
            let shots: Vec<f64> = self.m.borrow().shots.get(&user_id).cloned().unwrap_or_default().into_iter().filter(|t| *t > now - 60_000.0).collect();
            if shots.len() >= SHOTS_PER_MINUTE {
                return Ok(mine(json!({ "content": PC_TEXT::shots_too_fast() })));
            }
            let mut shots = shots;
            shots.push(now);
            self.m.borrow_mut().shots.insert(user_id.clone(), shots);
        }
        let id = js::uuid();
        {
            let mut m = self.m.borrow_mut();
            m.tokens.retain(|_, t| t.until >= now);
            m.tokens.insert(id.clone(), Tok { pc: pc_id.clone(), token: token.clone(), until: now + TOKEN_FOR });
        }
        let answer = if shot {
            None
        } else {
            let answer = js::Signal::<Value>::new();
            let given = answer.clone();
            let timer = later(self.num("ANSWER_WAIT_MS", ANSWER_WAIT), async move { given.give(Value::Null) });
            let given = answer.clone();
            let done: Rc<dyn Fn(Value)> = Rc::new(move |a: Value| {
                timer.cancel();
                given.give(a);
            });
            self.m.borrow_mut().answers.insert(id.clone(), Waiting { pc: pc_id.clone(), done, late: None });
            Some(answer)
        };
        let mut command = obj(vec![
            ("t", "command".into()),
            ("id", id.clone().into()),
            ("command", name.clone().into()),
            ("value", match field { Some(f) => Value::String({ let v = opt(f); if v.is_null() { String::new() } else { js::string(&v) } }), None => Value::Null }),
        ]);
        if shot {
            command["reply"] = Value::String(reply_url(&self.env, &token));
        }
        tell(&app.ws, &command);
        if let Some(answer) = answer {
            let quick = answer.wait().await;
            if js::truthy(&quick) {
                self.m.borrow_mut().answers.remove(&id);
                return Ok(json!({ "type": 4, "data": quick }));
            }
        }
        // Slow (a busy PC): "thinking…" now, the answer edited in when it comes, or a word that it didn't after a minute.
        let edit = {
            let me = self.clone();
            let token = token.clone();
            Rc::new(move |data: Value| {
                let me = me.clone();
                let token = token.clone();
                spawn(async move {
                    let app = me.var("DISCORD_APP_ID").unwrap_or_else(|| "undefined".into());
                    let _ = api(&me.env, "PATCH", &format!("/webhooks/{app}/{token}/messages/@original"), Some(&data), &[]).await;
                });
            })
        };
        let late = {
            let me = self.clone();
            let (id, edit, label) = (id.clone(), edit.clone(), label.clone());
            later(self.num("ANSWER_LATE_MS", 60_000.0), async move {
                if me.m.borrow_mut().answers.remove(&id).is_some() {
                    edit(json!({ "content": PC_TEXT::no_answer(&label), "allowed_mentions": { "parse": [] } }));
                }
            })
        };
        let done: Rc<dyn Fn(Value)> = {
            let me = Rc::downgrade(self);
            let (id, late2) = (id.clone(), late.clone());
            Rc::new(move |a: Value| {
                late2.cancel();
                if let Some(me) = me.upgrade() {
                    me.m.borrow_mut().answers.remove(&id);
                }
                edit(a);
            })
        };
        self.m.borrow_mut().answers.insert(id, Waiting { pc: pc_id, done, late: Some(late) });
        Ok(json!({ "type": 5, "data": { "flags": 64 } }))
    }

    /** A PC's live cards still running, as its app is told them (it sends each one's numbers every minute). */
    pub fn boards_of(&self, pc: &str) -> R<Value> {
        let rows = self.sql().exec("SELECT id, game FROM stat_boards WHERE pc = ? AND until > ?", &[pc.into(), js::n(js::now())])?;
        Ok(obj(vec![("t", "boards".into()), ("boards", Value::Array(rows.iter().map(|r| obj(vec![("id", js::get(r, "id").clone()), ("game", js::get(r, "game").clone())])).collect()))]))
    }

    /** /pc stats live:True: a card in the person's DMs (any game, or the one named), its numbers edited in by the PC. */
    pub async fn start_board(&self, user: &str, pc: &Value, app: &App, game: &Value) -> R<Value> {
        let sql = self.sql();
        let now = js::now();
        if sql.exec("SELECT id FROM stat_boards WHERE user = ? AND until > ?", &[user.into(), js::n(now)])?.len() >= MAX_BOARDS {
            return Ok(json!({ "content": PC_TEXT::too_many_boards() }));
        }
        let label = js::string(js::get(pc, "label"));
        let channel = match api(&self.env, "POST", "/users/@me/channels", Some(&json!({ "recipient_id": user })), &[]).await {
            Ok(mut dm) if ok(&dm) => js::get(&json_or(&mut dm, json!({})).await, "id").clone(),
            _ => Value::Null,
        };
        let first = json!({ "flags": LAYOUT, "components": [{ "type": 17, "accent_color": 0x4E5058, "components": [{ "type": 10, "content": PC_TEXT::board_starting(&label) }] }], "allowed_mentions": { "parse": [] } });
        let message = if js::truthy(&channel) {
            match api(&self.env, "POST", &format!("/channels/{}/messages", js::string(&channel)), Some(&first), &[]).await {
                Ok(mut posted) if ok(&posted) => js::get(&json_or(&mut posted, json!({})).await, "id").clone(),
                _ => Value::Null,
            }
        } else {
            Value::Null
        };
        if !js::truthy(&message) {
            return Ok(json!({ "content": PC_TEXT::NO_DM }));
        }
        let id = js::uuid();
        let until = now + self.num("BOARD_FOR_MS", BOARD_FOR);
        sql.exec("DELETE FROM stat_boards WHERE until <= ?", &[js::n(now)])?;
        let game = if game.is_null() { String::new() } else { js::string(game) };
        sql.exec(
            "INSERT INTO stat_boards (id, pc, user, channel, message, game, until) VALUES (?, ?, ?, ?, ?, ?, ?)",
            &[id.into(), js::get(pc, "pc").clone(), user.into(), channel.clone(), message.clone(), js::slice(&game, 0, Some(100)).into(), js::n(until)],
        )?;
        tell(&app.ws, &self.boards_of(&js::string(js::get(pc, "pc")))?);
        let link = format!("https://discord.com/channels/@me/{}/{}", js::string(&channel), js::string(&message));
        Ok(json!({ "content": PC_TEXT::board_started(&link, (until / 1000.0 + 0.5).floor()) }))
    }

    /** /pc stats live:False: the person's live cards from that PC stop, each saying so under its last numbers. */
    pub fn stop_boards(self: &Rc<Self>, user: &str, pc: &Value, app: Option<&App>) -> R<Value> {
        let sql = self.sql();
        let pc_id = js::get(pc, "pc").clone();
        let rows = sql.exec("SELECT id, channel, message FROM stat_boards WHERE pc = ? AND user = ?", &[pc_id.clone(), user.into()])?;
        sql.exec("DELETE FROM stat_boards WHERE pc = ? AND user = ?", &[pc_id.clone(), user.into()])?;
        for r in &rows {
            let rid = js::string(js::get(r, "id"));
            let last = {
                let mut m = self.m.borrow_mut();
                m.board_edits.remove(&rid);
                m.board_last.get(&rid).cloned()
            };
            let card = board_card(last.as_ref(), PC_TEXT::BOARD_STOPPED)?;
            let me = self.clone();
            let path = format!("/channels/{}/messages/{}", js::string(js::get(r, "channel")), js::string(js::get(r, "message")));
            spawn(async move {
                let _ = api(&me.env, "PATCH", &path, Some(&card), &[]).await;
            });
            self.m.borrow_mut().board_last.remove(&rid);
        }
        if let Some(app) = app {
            tell(&app.ws, &self.boards_of(&js::string(&pc_id))?);
        }
        Ok(json!({ "content": if rows.is_empty() { PC_TEXT::NO_BOARDS.to_string() } else { PC_TEXT::boards_stopped(rows.len()) } }))
    }

    /**
     * A live card's numbers from its PC, edited in (once a minute at most); one that ended, was deleted in Discord or whose
     * PC was unlinked goes, and the PC is told.
     */
    pub async fn edit_board(self: &Rc<Self>, ws: &WebSocket, pc: &str, m: &Value) -> R<()> {
        let sql = self.sql();
        let now = js::now();
        let b = sql
            .exec("SELECT s.* FROM stat_boards s JOIN links l ON l.pc = s.pc AND l.user = s.user WHERE s.id = ? AND s.pc = ?", &[js::get(m, "id").clone(), pc.into()])?
            .into_iter()
            .next();
        let Some(b) = b else {
            sql.exec("DELETE FROM stat_boards WHERE id = ? AND pc = ?", &[js::get(m, "id").clone(), pc.into()])?;
            tell(ws, &self.boards_of(pc)?);
            return Ok(());
        };
        let bid = js::string(js::get(&b, "id"));
        if now - self.m.borrow().board_edits.get(&bid).copied().unwrap_or(0.0) < self.num("BOARD_GAP_MS", BOARD_GAP) {
            return Ok(());
        }
        self.m.borrow_mut().board_edits.insert(bid.clone(), now);
        let until = js::number(js::get(&b, "until"));
        let ended = until <= now;
        let answer = self.with_emojis(read_answer(m), read_icons(m)).await?;
        // (Words only, a game gone from Game stats: in a card all the same, as the message was posted.)
        let components = match js::get(&answer, "components") {
            Value::Null => json!([{ "type": 17, "accent_color": 0x4E5058, "components": [{ "type": 10, "content": or(js::get(&answer, "content"), "…".into()) }] }]),
            c => c.clone(),
        };
        self.m.borrow_mut().board_last.insert(bid.clone(), components.clone());
        let line = if ended { PC_TEXT::BOARD_ENDED.to_string() } else { PC_TEXT::board_live((until / 1000.0 + 0.5).floor()) };
        let card = board_card(Some(&components), &line)?;
        let path = format!("/channels/{}/messages/{}", js::string(js::get(&b, "channel")), js::string(js::get(&b, "message")));
        let status = api(&self.env, "PATCH", &path, Some(&card), &[]).await.ok().map(|r| r.status_code());
        if ended || status == Some(404) || status == Some(403) {
            sql.exec("DELETE FROM stat_boards WHERE id = ?", &[bid.clone().into()])?;
            {
                let mut mem = self.m.borrow_mut();
                mem.board_edits.remove(&bid);
                mem.board_last.remove(&bid);
            }
            tell(ws, &self.boards_of(pc)?);
        }
        Ok(())
    }

    /** A card's {{i:KEY}} made the bot's emojis (emojis.rs): those it has, and up to MAKE_AT_ONCE new ones made now. */
    pub async fn with_emojis(self: &Rc<Self>, mut data: Value, icons: HashMap<String, String>) -> R<Value> {
        if !js::truthy(js::get(&data, "components")) {
            return Ok(data);
        }
        let keys = keys_in(&data["components"]);
        if keys.is_empty() {
            return Ok(data);
        }
        let sql = self.sql();
        let now = js::now();
        let mut found = HashMap::new();
        let mut made = 0;
        for key in keys {
            if let Some(row) = sql.exec("SELECT id, name FROM app_emojis WHERE key = ?", &[key.clone().into()])?.into_iter().next() {
                sql.exec("UPDATE app_emojis SET used = ? WHERE key = ?", &[js::n(now), key.clone().into()])?;
                found.insert(key, format!("<:{}:{}>", js::string(js::get(&row, "name")), js::string(js::get(&row, "id"))));
                continue;
            }
            if made >= MAKE_AT_ONCE {
                continue;
            }
            made += 1;
            let emoji = self.make_emoji(&key, icons.get(&key).cloned()).wait().await.map_err(err)?;
            if js::truthy(&emoji) {
                found.insert(key, format!("<:{}:{}>", js::string(js::get(&emoji, "name")), js::string(js::get(&emoji, "id"))));
            }
        }
        put_emojis(&mut data["components"], &found);
        Ok(data)
    }

    /** One of the bot's emojis made from a picture (once: two cards asking at the same time share it); null when it can't be. */
    pub fn make_emoji(self: &Rc<Self>, key: &str, address: Option<String>) -> js::Signal<Result<Value, String>> {
        if let Some(f) = self.m.borrow().emoji_making.get(key) {
            return f.clone();
        }
        let making = js::Signal::new();
        self.m.borrow_mut().emoji_making.insert(key.to_string(), making.clone());
        let (me, k, done) = (self.clone(), key.to_string(), making.clone());
        spawn(async move {
            let out = me.make_emoji_now(&k, address).await.map_err(|e| js::message(&e));
            me.m.borrow_mut().emoji_making.remove(&k);
            done.give(out);
        });
        making
    }

    async fn make_emoji_now(&self, key: &str, address: Option<String>) -> R<Value> {
        let sql = self.sql();
        let app = self.var("DISCORD_APP_ID").unwrap_or_else(|| "undefined".into());
        let name = emoji_name(key);
        let hosts = self.var("EMOJI_HOSTS").unwrap_or_else(|| "rbxcdn.com".into());
        let Some(image) = picture_of(key, address.as_deref(), &hosts).await else { return Ok(Value::Null) };
        // Room first: the least used lately go.
        let over = js::number(js::get(&sql.exec("SELECT COUNT(*) AS n FROM app_emojis", &[])?[0], "n")) - (self.num("MAX_EMOJIS", MAX_EMOJIS) - 1.0);
        if over > 0.0 {
            for old in sql.exec("SELECT key, id FROM app_emojis ORDER BY used LIMIT ?", &[js::n(over)])? {
                let _ = api(&self.env, "DELETE", &format!("/applications/{app}/emojis/{}", js::string(js::get(&old, "id"))), None, &[]).await;
                sql.exec("DELETE FROM app_emojis WHERE key = ?", &[js::get(&old, "key").clone()])?;
            }
        }
        let mut emoji = match api(&self.env, "POST", &format!("/applications/{app}/emojis"), Some(&json!({ "name": name, "image": image })), &[]).await {
            Ok(mut res) if ok(&res) => json_or(&mut res, Value::Null).await,
            _ => Value::Null,
        };
        // One of that name made before (a restart forgot it): found among the bot's emojis.
        if !js::truthy(js::get(&emoji, "id")) {
            let all = match api(&self.env, "GET", &format!("/applications/{app}/emojis"), None, &[]).await {
                Ok(mut res) if ok(&res) => or(js::get(&json_or(&mut res, json!({})).await, "items"), json!([])),
                _ => json!([]),
            };
            emoji = all.as_array().and_then(|a| a.iter().find(|e| js::get(e, "name").as_str() == Some(name.as_str()))).cloned().unwrap_or(Value::Null);
        }
        if !js::truthy(js::get(&emoji, "id")) {
            return Ok(Value::Null);
        }
        sql.exec("INSERT OR REPLACE INTO app_emojis (key, id, name, used) VALUES (?, ?, ?, ?)", &[key.into(), js::get(&emoji, "id").clone(), name.clone().into(), js::n(js::now())])?;
        Ok(obj(vec![("id", js::get(&emoji, "id").clone()), ("name", name.into())]))
    }

    /** /pc's autocomplete: the person's PCs, and the chosen (or only) PC's presets or accounts, as its app last said them. */
    pub fn pc_choices(&self, i: &Value) -> R<Value> {
        let user = js::get(&or(js::get(js::get(i, "member"), "user"), js::get(i, "user").clone()), "id").clone();
        let sub = js::get(js::get(i, "data"), "options").as_array().and_then(|o| o.first()).cloned().unwrap_or(Value::Null);
        let options = js::get(&sub, "options").as_array().cloned().unwrap_or_default();
        let focused = options.iter().find(|o| js::truthy(js::get(o, "focused"))).cloned();
        let pcs = if js::truthy(&user) { self.pcs_of(&js::string(&user))? } else { Vec::new() };
        let typed = focused.as_ref().map(|f| js::get(f, "value").clone()).unwrap_or(Value::Null);
        let answer = |list: Vec<String>| json!({ "type": 8, "data": { "choices": choices(&list, &typed) } });
        let Some(focused) = focused else { return Ok(answer(Vec::new())) };
        let fname = js::get(&focused, "name").as_str().unwrap_or("");
        if fname == "pc" {
            return Ok(answer(pcs.iter().map(|p| js::string(js::get(p, "label"))).collect()));
        }
        let wanted = options.iter().find(|o| js::get(o, "name").as_str() == Some("pc")).map(|o| js::get(o, "value").clone()).unwrap_or(Value::Null);
        let pc = match self.pick_pc(&pcs, &wanted) {
            Pick::Pc(p) => Some(js::string(js::get(&p, "pc"))),
            Pick::Why(_) => None,
        };
        let hello = match &pc {
            Some(pc) if self.app_of(pc).is_some() => self.names_of(pc)?,
            _ => Value::Null,
        };
        if fname == "name" {
            return Ok(answer(names(js::get(&hello, "presets"))));
        }
        if fname == "game" {
            // the games its Game stats tracks, kept with its socket
            return Ok(answer(pc.and_then(|pc| self.app_of(&pc)).map(|a| names(js::get(&a.hello, "games"))).unwrap_or_default()));
        }
        if fname == "account" {
            let sub_name = js::get(&sub, "name").as_str().unwrap_or("");
            let mut list: Vec<String> = if ALL_ACCOUNTS_COMMANDS.contains(&sub_name) { vec![PC_TEXT::ALL_ACCOUNTS.into()] } else { Vec::new() };
            list.extend(names(js::get(&hello, "accounts")));
            return Ok(answer(list));
        }
        Ok(answer(Vec::new()))
    }
}

/** (header ?? '').replace(/^Bearer\s+/i, '') */
fn strip_bearer(h: &str) -> String {
    let head: String = h.chars().take(6).collect();
    if head.eq_ignore_ascii_case("bearer") {
        let rest = &h[head.len()..];
        let trimmed = rest.trim_start_matches(js::js_space);
        if trimmed.len() < rest.len() {
            return trimmed.to_string();
        }
    }
    h.to_string()
}

/** A live card as it is edited in: its last card (or none) with a small line at its foot (when it stops updating). */
pub fn board_card(components: Option<&Value>, line: &str) -> R<Value> {
    let mut card = components.cloned().filter(|c| !c.is_null()).unwrap_or_else(|| json!([{ "type": 17, "accent_color": 0x4E5058, "components": [] }]));
    let foot = json!({ "type": 10, "content": line });
    let list = card.as_array_mut().ok_or_else(|| err("card.findLast is not a function"))?;
    match list.iter_mut().rev().find(|c| js::get(c, "type").as_f64() == Some(17.0)) {
        Some(b) => match b.get_mut("components").and_then(|c| c.as_array_mut()) {
            Some(c) => c.push(foot),
            None => return Err(err("Cannot read properties of undefined (reading 'push')")),
        },
        None => list.push(foot),
    }
    Ok(obj(vec![("flags", Value::from(LAYOUT)), ("components", card), ("allowed_mentions", json!({ "parse": [] }))]))
}
