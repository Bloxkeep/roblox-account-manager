//! A door for the person's own tools on this PC (an assistant's MCP server, a script of theirs): a program asks
//! Bloxkeep to do what its window does (say what is open, start accounts in a game, close their windows) without a
//! click in the window, so a tool that tests Bloxkeep needn't take the mouse and the screen.
//!
//! Shut unless the person opens it: the file `control.on` in Bloxkeep's data folder, there when Bloxkeep starts. Open,
//! it listens on this PC only, at a port Windows picks, and writes that port and a key (new each start) to
//! `control.json` beside it; a request without the key is refused, and so is one from a web page (it carries an
//! Origin). Only the few commands below are taken, each the window's own, run on the core's thread like a click's:
//! nothing secret is answered (no password, cookie or code), the vault isn't unlocked from here, and settings, the
//! vault and the accounts themselves can't be changed.
//!
//! With the word `ui` in control.on the tool may also look at Bloxkeep's window and use it: a picture of the window
//! (taken by Bloxkeep of itself, whatever is in front of it), and the mouse and keys of a person, given to Bloxkeep's
//! own window only, as messages: the real pointer and the keyboard are not touched and no other window can get
//! them. That is everything a person at the window can do, so it is a second switch. Typing is refused while the
//! vault is locked: the password is never typed from here.
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};

use base64::Engine;
use serde_json::{Value, json};
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::ClientToScreen,
    UI::{
        Input::KeyboardAndMouse::{MAPVK_VK_TO_VSC, MapVirtualKeyW},
        WindowsAndMessaging::{GetClientRect, IsIconic, IsWindowVisible, PostMessageW},
    },
};

use crate::core::{
    app::{App, controller},
    log, rt, shell_form, vault,
    win_kit::hwnd,
    window_shot,
};

/// Whether control.on says `ui`: the window may be looked at and used.
static UI: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The commands that look at the window or use it.
const UI_COMMANDS: [&str; 6] = ["window", "picture", "mouse", "scroll", "key", "type"];

/// A request's body, at the most.
const MOST_BODY: usize = 64 * 1024;
/// How long a command may take (a launch of several accounts waits for each window).
const MOST_WAIT: Duration = Duration::from_secs(300);

pub(super) fn start() {
    open(vault::data_dir());
}

/// Opens the door if the data folder says to: the port it listens at.
pub(crate) fn open(dir: &std::path::Path) -> Option<u16> {
    let told = dir.join("control.json");
    if !dir.join("control.on").is_file() {
        // (Shut: a port and key left by an earlier run say nothing true.)
        let _ = std::fs::remove_file(&told);
        return None;
    }
    let ui = std::fs::read_to_string(dir.join("control.on")).is_ok_and(|said| said.split_whitespace().any(|word| word.eq_ignore_ascii_case("ui")));
    UI.store(ui, std::sync::atomic::Ordering::Release);
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) {
        Ok(l) => l,
        Err(e) => {
            log::note(&format!("Control: could not listen on this PC: {e}"));
            return None;
        }
    };
    let port = listener.local_addr().map(|a| a.port()).ok()?;
    let mut random = [0u8; 24];
    getrandom::fill(&mut random).expect("the system's random source");
    let key: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let body = json!({ "port": port, "key": key, "pid": std::process::id(), "version": option_env!("BLOXKEEP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")) }).to_string();
    let temporary = told.with_extension("tmp");
    if std::fs::write(&temporary, body).and_then(|_| std::fs::rename(&temporary, &told)).is_err() {
        let _ = std::fs::remove_file(&temporary);
        log::note("Control: could not write control.json; the door stays shut.");
        return None;
    }
    log::note(if ui { "Control: open for this PC's own tools, the window too (control.on says ui)." } else { "Control: open for this PC's own tools (control.on is in the data folder)." });
    // One request at a time (threads::keep: a request that panics costs that request, not the door).
    let _ = crate::threads::keep("control", move || match listener.accept() {
        Ok((stream, _)) => {
            let _ = serve(stream, &key);
            true
        }
        Err(_) => false,
    });
    Some(port)
}

fn serve(mut stream: TcpStream, key: &str) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut parts = first.split_whitespace();
    let (method, path) = (parts.next().unwrap_or_default().to_string(), parts.next().unwrap_or_default().to_string());
    let (mut length, mut from_page, mut given) = (0usize, false, String::new());
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "content-length" => length = v.trim().parse().unwrap_or(0),
                "origin" => from_page = true,
                "x-bloxkeep-key" => given = v.trim().to_string(),
                _ => {}
            }
        }
    }
    if from_page || !same(&given, key) {
        return reply(&mut stream, 403, &json!({ "ok": false, "error": "not allowed" }));
    }
    if method != "POST" || path != "/call" {
        return reply(&mut stream, 404, &json!({ "ok": false, "error": "POST /call" }));
    }
    if length == 0 || length > MOST_BODY {
        return reply(&mut stream, 413, &json!({ "ok": false, "error": "empty or too big" }));
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let Ok(asked) = serde_json::from_slice::<Value>(&body) else {
        return reply(&mut stream, 400, &json!({ "ok": false, "error": "not JSON" }));
    };
    let cmd = asked.get("cmd").and_then(Value::as_str).unwrap_or_default().to_string();
    let args = asked.get("args").cloned().unwrap_or(Value::Null);
    if UI_COMMANDS.contains(&cmd.as_str()) {
        // (The window's own: from this thread. A picture is taken by Windows of the window; the mouse and keys are
        // messages left for it.)
        let answer = if !UI.load(std::sync::atomic::Ordering::Acquire) {
            json!({ "ok": false, "error": "looking at and using the window is off: control.on must say ui (then start Bloxkeep again)" })
        } else if cmd == "type" && locked() != Some(false) {
            json!({ "ok": false, "error": "Bloxkeep is locked: nothing is typed from here until its owner unlocks it" })
        } else {
            match window(&cmd, &args) {
                Ok(result) => json!({ "ok": true, "result": result }),
                Err(why) => json!({ "ok": false, "error": why }),
            }
        };
        log::note(&format!("Control: {cmd} {}.", if answer["ok"] == true { "done" } else { "refused" }));
        stream.set_write_timeout(Some(Duration::from_secs(20)))?;
        return reply(&mut stream, 200, &answer);
    }
    // On the core's thread, in its turn, like a click's command; this thread waits for the answer.
    let (tx, rx) = mpsc::channel::<Value>();
    rt::post(move || {
        App::with(|app| {
            let app = app.clone();
            rt::spawn(async move {
                let _ = tx.send(call(&app, &cmd, &args).await);
            });
        })
    });
    // (The answer may take as long as a launch: the socket's own wait is lifted for it.)
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    match rx.recv_timeout(MOST_WAIT) {
        Ok(answer) => reply(&mut stream, 200, &answer),
        Err(_) => reply(&mut stream, 503, &json!({ "ok": false, "error": "Bloxkeep didn't answer (still starting, or the command took too long)" })),
    }
}

/// Whether the vault is locked, asked of the core's thread (None: no answer).
fn locked() -> Option<bool> {
    let (tx, rx) = mpsc::channel::<bool>();
    rt::post(move || {
        App::with(|app| {
            let _ = tx.send(app.build_state().get("locked").and_then(Value::as_bool).unwrap_or(true));
        })
    });
    rx.recv_timeout(Duration::from_secs(5)).ok()
}

const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MOUSEWHEEL: u32 = 0x020A;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const MK_LBUTTON: usize = 0x0001;
const MK_RBUTTON: usize = 0x0002;
/// Between a move and the press after it, and a press and its release: a frame or two for the window to take each in.
const BEAT: Duration = Duration::from_millis(45);

/// Bloxkeep's window and the size of what it draws, when it can be looked at (in view or behind others; not
/// minimized, not in the tray).
fn own() -> Result<(isize, i32, i32), String> {
    let h = shell_form::own_window();
    // SAFETY: plain queries of our own window.
    if h == 0 || unsafe { IsWindowVisible(hwnd(h)) } == 0 || unsafe { IsIconic(hwnd(h)) } != 0 {
        return Err("Bloxkeep's window is minimized or in the tray: its owner opens it first (it may stay behind other windows)".into());
    }
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: plain call with a RECT on the stack.
    if unsafe { GetClientRect(hwnd(h), &mut r) } == 0 {
        return Err("the window's size couldn't be read".into());
    }
    Ok((h, r.right - r.left, r.bottom - r.top))
}

fn post(h: isize, message: u32, w: usize, l: isize) {
    // SAFETY: a message left for our own window, taken by its thread in its turn.
    unsafe { PostMessageW(hwnd(h), message, w, l) };
}

/// A point in the window (`x`, `y` in its own dots, as the picture at full size shows them), as a message carries it.
fn point(a: &Value, width: i32, height: i32) -> Result<(i32, i32, isize), String> {
    let at = |k: &str| a.get(k).and_then(Value::as_f64).map(|v| v.round() as i32);
    let (Some(x), Some(y)) = (at("x"), at("y")) else { return Err("x and y: a point in the window".into()) };
    if x < 0 || y < 0 || x >= width || y >= height {
        return Err(format!("the point is outside the window ({width} by {height})"));
    }
    Ok((x, y, ((y as isize) << 16) | (x as isize & 0xffff)))
}

/// A named key's code.
fn key_code(name: &str) -> Option<u32> {
    Some(match name.to_ascii_lowercase().as_str() {
        "enter" | "return" => 0x0D,
        "escape" | "esc" => 0x1B,
        "tab" => 0x09,
        "backspace" => 0x08,
        "delete" => 0x2E,
        "space" => 0x20,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        _ => return None,
    })
}

/// One command of the window's own, on the door's thread.
fn window(cmd: &str, a: &Value) -> Result<Value, String> {
    let (h, width, height) = own()?;
    match cmd {
        "window" => Ok(json!({ "width": width, "height": height })),
        "picture" => {
            // `settle`: wait (that many ms at the most) until the window has stopped changing, and say how long it
            // took: how long a page took to come up after the click before.
            let settle = a.get("settle").and_then(Value::as_u64).unwrap_or(0).min(15_000);
            let most = a.get("width").and_then(Value::as_i64).unwrap_or(1600).clamp(200, 3840) as i32;
            let started = std::time::Instant::now();
            let take = || window_shot::as_it_is(h).ok_or_else(|| "the window couldn't be pictured".to_string());
            let mut shot = take()?;
            let mut settled = None;
            if settle > 0 {
                let mut still_since = started.elapsed();
                while started.elapsed() < Duration::from_millis(settle) {
                    std::thread::sleep(Duration::from_millis(120));
                    let next = take()?;
                    if next.pixels == shot.pixels {
                        // (Twice the same, 120 ms apart: it stands.)
                        settled = Some(still_since.as_millis() as u64);
                        break;
                    }
                    still_since = started.elapsed();
                    shot = next;
                }
            }
            let jpeg = window_shot::jpeg_of(&shot, most).ok_or("the picture couldn't be made a JPEG")?;
            let scale = (most as f64 / shot.width as f64).min(1.);
            Ok(json!({ "jpeg": base64::engine::general_purpose::STANDARD.encode(jpeg), "width": shot.width, "height": shot.height, "scale": scale, "settledMs": settled, "asked": settle }))
        }
        "mouse" => {
            let (_, _, at) = point(a, width, height)?;
            let does = a.get("action").and_then(Value::as_str).unwrap_or("click");
            post(h, WM_MOUSEMOVE, 0, at);
            match does {
                "move" => {}
                "click" | "double" => {
                    for _ in 0..if does == "double" { 2 } else { 1 } {
                        std::thread::sleep(BEAT);
                        post(h, WM_LBUTTONDOWN, MK_LBUTTON, at);
                        std::thread::sleep(BEAT);
                        post(h, WM_LBUTTONUP, 0, at);
                    }
                }
                "right" => {
                    std::thread::sleep(BEAT);
                    post(h, WM_RBUTTONDOWN, MK_RBUTTON, at);
                    std::thread::sleep(BEAT);
                    post(h, WM_RBUTTONUP, 0, at);
                }
                _ => return Err("action: move, click, double or right".into()),
            }
            Ok(Value::Null)
        }
        "scroll" => {
            let (x, y, at) = point(a, width, height)?;
            let lines = a.get("lines").and_then(Value::as_f64).unwrap_or(3.).clamp(-50., 50.);
            post(h, WM_MOUSEMOVE, 0, at);
            std::thread::sleep(BEAT);
            // (The wheel's message says where on the screen, not in the window; down is below zero.)
            let mut on_screen = POINT { x, y };
            // SAFETY: plain call with a POINT on the stack.
            unsafe { ClientToScreen(hwnd(h), &mut on_screen) };
            let turn = (-(lines * 120.).round() as i32 as i16) as u16 as usize;
            post(h, WM_MOUSEWHEEL, turn << 16, ((on_screen.y as isize) << 16) | (on_screen.x as isize & 0xffff));
            Ok(Value::Null)
        }
        "key" => {
            let name = a.get("key").and_then(Value::as_str).unwrap_or_default();
            let code = key_code(name).ok_or("key: enter, escape, tab, backspace, delete, space, left, up, right, down, home, end, pageup or pagedown")?;
            // SAFETY: plain query.
            let scan = unsafe { MapVirtualKeyW(code, MAPVK_VK_TO_VSC) } as isize;
            post(h, WM_KEYDOWN, code as usize, (scan << 16) | 1);
            std::thread::sleep(BEAT);
            post(h, WM_KEYUP, code as usize, (scan << 16) | 0xC000_0001);
            Ok(Value::Null)
        }
        "type" => {
            let text = a.get("text").and_then(Value::as_str).unwrap_or_default();
            if text.is_empty() || text.chars().count() > 200 || text.chars().any(char::is_control) {
                return Err("text: up to 200 characters, no line breaks".into());
            }
            for unit in text.encode_utf16() {
                post(h, WM_CHAR, unit as usize, 1);
                std::thread::sleep(Duration::from_millis(8));
            }
            Ok(Value::Null)
        }
        _ => Err("unknown".into()),
    }
}

/// The same key, compared without stopping at the first difference.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

fn reply(stream: &mut TcpStream, code: u16, body: &Value) -> std::io::Result<()> {
    let word = match code {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        413 => "Payload Too Large",
        _ => "Service Unavailable",
    };
    let body = body.to_string();
    write!(stream, "HTTP/1.1 {code} {word}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
    stream.flush()
}

/// One command, on the core's thread. The answer is `{ok, result}` or `{ok: false, error}` in the app's own words.
async fn call(app: &Rc<App>, cmd: &str, a: &Value) -> Value {
    let done = |r: crate::core::base::Res<Value>| match r {
        Ok(result) => json!({ "ok": true, "result": result }),
        Err(fail) => json!({ "ok": false, "error": controller::error_text(&fail) }),
    };
    let answer = match cmd {
        "status" => json!({ "ok": true, "result": status(app) }),
        "launch" => match ids(app, a) {
            Ok(ids) => {
                let place = match a.get("place") {
                    Some(Value::Number(n)) => n.to_string(),
                    Some(Value::String(s)) => s.clone(),
                    _ => String::new(),
                };
                let job = a.get("job").and_then(Value::as_str).unwrap_or_default();
                let force = a.get("force").and_then(Value::as_bool).unwrap_or(false);
                done(app.handle("launch", &json!({ "ids": ids, "placeInput": place, "jobId": job, "force": force })).await)
            }
            Err(why) => json!({ "ok": false, "error": why }),
        },
        "close" if a.get("all").and_then(Value::as_bool) == Some(true) => done(app.handle("closeAll", &json!({ "force": true })).await),
        "close" => match ids(app, a) {
            Ok(ids) => done(app.handle("closeAccounts", &json!({ "ids": ids, "force": true })).await),
            Err(why) => json!({ "ok": false, "error": why }),
        },
        "cancelLaunch" => done(app.handle("cancelLaunch", &Value::Null).await),
        _ => json!({ "ok": false, "error": "unknown command: status, launch, close, cancelLaunch; with ui in control.on also window, picture, mouse, scroll, key, type" }),
    };
    log::note(&format!("Control: {} {}.", if matches!(cmd, "status" | "launch" | "close" | "cancelLaunch") { cmd } else { "an unknown command" }, if answer["ok"] == true { "done" } else { "refused" }));
    answer
}

/// What is open: the version, whether the vault is locked, and each account with its window and game. Only what the
/// window's own list shows; nothing an account signs in with.
fn status(app: &Rc<App>) -> Value {
    let state = app.build_state();
    let accounts: Vec<Value> = state
        .get("accounts")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|x| {
                    let session = &x["session"];
                    json!({
                        "id": x["id"], "userId": x["userId"], "username": x["username"], "label": x["label"], "group": x["group"],
                        "state": x["state"],
                        "window": if session.is_null() { Value::Null } else { json!({
                            "pid": session["pid"], "since": session["since"], "phase": session["phase"], "connection": session["connection"],
                            "placeId": session["jobPlaceId"], "jobId": session["jobId"], "game": session["game"], "reason": session["reason"],
                        }) },
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({ "version": option_env!("BLOXKEEP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")), "locked": state.get("locked").cloned().unwrap_or(Value::Bool(accounts.is_empty())), "accounts": accounts })
}

/// The accounts asked for (`accounts`: each an id, a username or the name shown, any case), as ids.
fn ids(app: &Rc<App>, a: &Value) -> Result<Vec<String>, String> {
    let wanted: Vec<String> = a.get("accounts").and_then(Value::as_array).map(|l| l.iter().filter_map(|v| v.as_str().map(|s| s.trim().to_lowercase())).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
    if wanted.is_empty() {
        return Err("accounts: a list of usernames".into());
    }
    let state = app.build_state();
    let list = state.get("accounts").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for name in &wanted {
        let found = list.iter().find(|x| ["id", "username", "label"].iter().any(|k| x[*k].as_str().is_some_and(|v| v.to_lowercase() == *name)));
        match found.and_then(|x| x["id"].as_str()) {
            Some(id) => out.push(id.to_string()),
            None => return Err(format!("no account named {name} (the vault may be locked)")),
        }
    }
    Ok(out)
}
