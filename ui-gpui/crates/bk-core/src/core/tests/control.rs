// The door for the person's own tools (core/control.rs): shut without control.on; open, it answers only a request
// that carries its key and comes from a program (not a web page); says what is open without anything an account signs
// in with; a launch or a close of an account that isn't there is refused in words; nothing but its few commands.
use std::{
    io::{Read, Write},
    net::TcpStream,
    path::Path,
    time::Duration,
};

use serde_json::{json, Value};

use super::{unlock, window::quiet_app as app, Checks, PASSWORD};
use crate::core::{control, models::Account, roblox_api, roblox_api::{HttpRequest, HttpResponse}, rt, vault::Vault};

/// One request to the door, from a thread of its own (the core's thread answers it meanwhile): status and body.
async fn ask(port: u16, key: &str, origin: bool, body: Value) -> (u16, Value) {
    let (key, body) = (key.to_string(), body.to_string());
    rt::blocking(move || {
        let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) else { return (0, Value::Null) };
        let _ = s.set_read_timeout(Some(Duration::from_secs(20)));
        let extra = if origin { "Origin: https://example.com\r\n" } else { "" };
        // Rejected requests get a reply as soon as the headers arrive. Send this small test request
        // together so a separate body write doesn't race the server closing the connection.
        let request = format!("POST /call HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Bloxkeep-Key: {key}\r\n{extra}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        s.write_all(request.as_bytes()).expect("send the test request");
        let mut text = String::new();
        let _ = s.read_to_string(&mut text);
        let status = text.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        let answer = text.split_once("\r\n\r\n").and_then(|(_, b)| serde_json::from_str(b).ok()).unwrap_or(Value::Null);
        (status, answer)
    })
    .await
}

pub async fn run(c: &mut Checks, dir: &str) {
    *roblox_api::STAND_IN.write().unwrap() = Some(Box::new(|_req: &HttpRequest| Ok(HttpResponse { status: 404, headers: Vec::new(), body: b"{}".to_vec() })));
    let folder = Path::new(dir);
    let seed = Vault::create(PASSWORD, None).expect("vault");
    {
        let mut d = seed.data();
        d.accounts.push(Account { username: "Alpha".into(), user_id: 3001, cookie: "_TEST_control_A".into(), password: "pw-of-alpha".into(), cookie_valid: Some(true), ..Default::default() });
        d.accounts.push(Account { username: "Beta".into(), user_id: 3002, cookie: "_TEST_control_B".into(), cookie_valid: Some(true), ..Default::default() });
    }
    seed.save().expect("saved");
    drop(seed);

    // Shut: no control.on, nothing listens, and a control.json left by an earlier run is taken away.
    let told = folder.join("control.json");
    std::fs::write(&told, r#"{"port":1,"key":"old"}"#).unwrap();
    c.check("without control.on the door stays shut", control::open(folder).is_none(), ());
    c.check("and what an earlier run wrote is gone", !told.exists(), ());

    let (app, _said) = app();
    std::fs::write(folder.join("control.on"), "").unwrap();
    let port = control::open(folder);
    c.check("with control.on it opens", port.is_some(), ());
    let Some(port) = port else { return };
    let written: Value = serde_json::from_str(&std::fs::read_to_string(&told).unwrap_or_default()).unwrap_or(Value::Null);
    let key = written["key"].as_str().unwrap_or_default().to_string();
    c.check("control.json says the port and a long key", written["port"] == port && key.len() == 48, &written);

    let (status, _) = ask(port, "wrong", false, json!({ "cmd": "status" })).await;
    c.check("a request without the key is refused", status == 403, status);
    let (status, _) = ask(port, &key, true, json!({ "cmd": "status" })).await;
    c.check("a web page's request is refused even with the key", status == 403, status);

    // Locked: it says so, names nobody, and starts nothing.
    let (status, locked) = ask(port, &key, false, json!({ "cmd": "status" })).await;
    c.check("locked: status says locked and lists no account", status == 200 && locked["result"]["locked"] == true && locked["result"]["accounts"].as_array().is_some_and(Vec::is_empty), &locked);
    let (_, refused) = ask(port, &key, false, json!({ "cmd": "launch", "args": { "accounts": ["Alpha"], "place": "1818" } })).await;
    c.check("locked: a launch is refused", refused["ok"] == false, &refused);

    unlock(&app).await;
    let (status, open) = ask(port, &key, false, json!({ "cmd": "status" })).await;
    let text = open.to_string();
    let names: Vec<&str> = open["result"]["accounts"].as_array().map(|l| l.iter().filter_map(|a| a["username"].as_str()).collect()).unwrap_or_default();
    c.check("unlocked: status lists the accounts", status == 200 && open["ok"] == true && names == ["Alpha", "Beta"], &names);
    c.check("an account that isn't open has no window", open["result"]["accounts"][0]["window"].is_null() && open["result"]["accounts"][0]["state"] == "idle", &open["result"]["accounts"][0]);
    c.check("nothing an account signs in with is in the answer", !text.contains("_TEST_control") && !text.contains("pw-of-alpha") && !text.to_lowercase().contains("cookie") && !text.to_lowercase().contains("password"), ());

    let (_, nobody) = ask(port, &key, false, json!({ "cmd": "launch", "args": { "accounts": ["Gamma"], "place": "1818" } })).await;
    c.check("a launch of an account that isn't there is refused in words", nobody["ok"] == false && nobody["error"].as_str().is_some_and(|e| e.contains("gamma")), &nobody);
    let (_, nothing) = ask(port, &key, false, json!({ "cmd": "launch", "args": { "accounts": [], "place": "1818" } })).await;
    c.check("a launch of nobody is refused", nothing["ok"] == false, &nothing);
    let (_, bad_place) = ask(port, &key, false, json!({ "cmd": "launch", "args": { "accounts": ["alpha"], "place": "not a game" } })).await;
    c.check("a launch to something that is no game is refused by the app's own check", bad_place["ok"] == false, &bad_place);
    let (_, closed) = ask(port, &key, false, json!({ "cmd": "close", "args": { "accounts": ["BETA"] } })).await;
    c.check("a close of an account with no window goes through (any case of the name)", closed["ok"] == true, &closed);
    // The window's own commands: off unless control.on says ui.
    for cmd in ["window", "picture", "mouse", "scroll", "key", "type"] {
        let (_, no) = ask(port, &key, false, json!({ "cmd": cmd, "args": { "x": 5, "y": 5, "key": "enter", "text": "a" } })).await;
        c.check(&format!("{cmd} is refused while control.on doesn't say ui"), no["ok"] == false && no["error"].as_str().is_some_and(|e| e.contains("control.on must say ui")), &no);
    }
    // Said: a second door (this run's own) takes them. There is no window here, and it says so instead of guessing.
    std::fs::write(folder.join("control.on"), "ui
").unwrap();
    let ui_port = control::open(folder).unwrap_or(0);
    let ui_key = serde_json::from_str::<Value>(&std::fs::read_to_string(&told).unwrap_or_default()).ok().and_then(|v| v["key"].as_str().map(str::to_string)).unwrap_or_default();
    c.check("with ui in control.on a door opens with a key of its own", ui_port != 0 && ui_port != port && ui_key.len() == 48 && ui_key != key, ui_port);
    for cmd in ["window", "picture", "mouse", "scroll", "key", "type"] {
        let (_, no) = ask(ui_port, &ui_key, false, json!({ "cmd": cmd, "args": { "x": 5, "y": 5, "key": "enter", "text": "a" } })).await;
        c.check(&format!("{cmd} with no window to use says the window isn't open"), no["ok"] == false && no["error"].as_str().is_some_and(|e| e.contains("minimized or in the tray")), &no);
    }
    let _ = super::call(&app, "lock", json!({})).await;
    let (_, no) = ask(ui_port, &ui_key, false, json!({ "cmd": "type", "args": { "text": "a" } })).await;
    c.check("locked: nothing is typed", no["ok"] == false && no["error"].as_str().is_some_and(|e| e.contains("locked")), &no);
    unlock(&app).await;
    for cmd in ["unlock", "reveal", "getState", "deleteAccounts", "setSettings", "lock"] {
        let (_, no) = ask(ui_port, &ui_key, false, json!({ "cmd": cmd, "args": { "password": PASSWORD } })).await;
        c.check(&format!("{cmd} is not a command of the door"), no["ok"] == false && no["error"].as_str().is_some_and(|e| e.starts_with("unknown command")), &no);
    }
}
