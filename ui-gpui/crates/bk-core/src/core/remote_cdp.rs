//! CDP (Chrome DevTools Protocol) over a websocket into Roblox's own WebView2, which Bloxkeep starts
//! with --remote-debugging-port when Auto-solve captcha is on. The in-process door
//! (ICoreWebView2::CallDevToolsProtocolMethod, see captcha_form) only reaches a WebView Bloxkeep made
//! itself; this one reaches the browser inside Roblox's window, so its bot check is pressed where it
//! stands and the account goes straight in, with no window to close and reopen.

use std::{
    io,
    net::{SocketAddr, TcpStream},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tungstenite::{Message, WebSocket, stream::MaybeTlsStream};

use crate::core::base::{Fail, Res};
use crate::core::log;

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// How long one command may take to be answered.
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// How long one read off the socket waits. Shorter than CALL_TIMEOUT on purpose: an empty read is
/// not an answer, so the loop in `call` keeps waiting until its own deadline instead of giving up.
const READ_TIMEOUT: Duration = Duration::from_millis(400);

pub struct CdpSession {
    ws: Socket,
    dropped: bool,
}

impl CdpSession {
    /// Connects to the browser's debug port on `port` and opens the first page whose address holds
    /// any of `url_parts`. The error names every page that was open, so a miss can be read in error.log.
    pub fn connect(port: u16, url_parts: &[&str], timeout: Duration) -> Res<CdpSession> {
        let agent = crate::net::builder().timeout(timeout).build();
        let body: String = agent
            .get(&format!("http://127.0.0.1:{port}/json"))
            .call()
            .map_err(|e| Fail::other(format!("CDP: no answer from the debug port {port} ({e})")))?
            .into_string()
            .map_err(|e| Fail::other(format!("CDP: the debug port {port} answered unreadably ({e})")))?;
        let targets: Vec<Value> =
            serde_json::from_str(&body).map_err(|e| Fail::other(format!("CDP: the target list didn't parse ({e})")))?;

        let pages: Vec<&Value> = targets.iter().filter(|t| t["type"].as_str() == Some("page")).collect();
        let ws_url = pages
            .iter()
            .find(|t| t["url"].as_str().is_some_and(|u| url_parts.iter().any(|part| u.contains(part))))
            .and_then(|t| t["webSocketDebuggerUrl"].as_str())
            .ok_or_else(|| {
                let seen: Vec<&str> = pages.iter().filter_map(|t| t["url"].as_str()).collect();
                Fail::other(format!(
                    "CDP: no page holding any of {url_parts:?} on port {port}; the pages open are [{}]",
                    seen.join(", ")
                ))
            })?
            .to_string();

        let addr: SocketAddr = format!("127.0.0.1:{port}")
            .parse()
            .map_err(|e| Fail::other(format!("CDP: port {port} isn't an address ({e})")))?;
        let stream = TcpStream::connect_timeout(&addr, timeout)
            .map_err(|e| Fail::other(format!("CDP: the debug port {port} refused a connection ({e})")))?;
        // The handshake is read with the caller's timeout; the short one goes on once it is through.
        stream.set_read_timeout(Some(timeout)).ok();
        stream.set_write_timeout(Some(timeout)).ok();
        stream.set_nodelay(true).ok();

        let (ws, _) = tungstenite::client(&ws_url, MaybeTlsStream::Plain(stream))
            .map_err(|e| Fail::other(format!("CDP: the websocket handshake failed ({e})")))?;
        if let MaybeTlsStream::Plain(s) = ws.get_ref() {
            s.set_read_timeout(Some(READ_TIMEOUT)).ok();
        }

        Ok(CdpSession { ws, dropped: false })
    }

    /// The socket closed under a command: the page or its window is gone, not merely slow to answer.
    pub fn dropped(&self) -> bool {
        self.dropped
    }

    /// Sends one command and waits for the answer carrying its own number. Answers to commands that
    /// already timed out, and events (which carry no number), are passed over.
    pub fn call(&mut self, method: &str, params: Value) -> Res<Value> {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let msg = json!({ "id": id, "method": method, "params": params });
        self.ws
            .send(Message::Text(msg.to_string()))
            .map_err(|e| Fail::other(format!("CDP: couldn't send {method} ({e})")))?;

        let deadline = Instant::now() + CALL_TIMEOUT;
        loop {
            if Instant::now() > deadline {
                return Err(Fail::other(format!(
                    "CDP: {method} wasn't answered in {:.0} s",
                    CALL_TIMEOUT.as_secs_f32()
                )));
            }
            match self.ws.read() {
                Ok(Message::Text(text)) => {
                    let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                    if v["id"].as_u64() != Some(id) {
                        continue;
                    }
                    if let Some(err) = v.get("error") {
                        return Err(Fail::other(format!("CDP: {method} was refused ({err})")));
                    }
                    return Ok(v["result"].clone());
                }
                Ok(_) => continue,
                // Nothing to read yet: the deadline above decides when to stop, not one empty read.
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {}
                Err(e) => {
                    self.dropped = true;
                    return Err(Fail::other(format!("CDP: the window dropped the connection on {method} ({e})")));
                }
            }
        }
    }

    /// Page alone. Runtime.enable is the call a bot check watches for most (it makes the page's
    /// execution contexts and console observable, which a page can tell apart from a plain browser);
    /// nothing here needs it, since the button is found through DOM and nothing evaluates script in
    /// the page. DOM.enable isn't needed either: getDocument and getBoxModel answer without it.
    pub fn prepare(&mut self) -> Res<()> {
        self.call("Page.enable", json!({}))?;
        // Roblox's window sits behind Bloxkeep's while this runs, so the page would read
        // document.hasFocus() as false, which a sensor weighs against it.
        if let Err(e) = self.call("Emulation.setFocusEmulationEnabled", json!({ "enabled": true })) {
            log::note(&format!("In-window solve: this browser has no focus emulation ({e})."));
        }
        Ok(())
    }

    /// A script every document of this page runs before its own scripts, until the session ends.
    pub fn add_script_on_load(&mut self, source: &str) -> Res<()> {
        self.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": source }))?;
        Ok(())
    }

    pub fn reload(&mut self) -> Res<()> {
        self.call("Page.reload", json!({ "ignoreCache": false }))?;
        Ok(())
    }

    /// Where the page stands, read off its own history rather than by evaluating script in it.
    pub fn url(&mut self) -> Res<String> {
        let history = self.call("Page.getNavigationHistory", json!({}))?;
        let at = history["currentIndex"].as_u64().unwrap_or(0) as usize;
        Ok(history["entries"]
            .as_array()
            .and_then(|e| e.get(at))
            .and_then(|e| e["url"].as_str())
            .unwrap_or_default()
            .to_string())
    }

    /// The whole tree, through frames and closed shadow roots.
    pub fn document_pierced(&mut self) -> Res<Value> {
        self.call("DOM.getDocument", json!({ "depth": -1, "pierce": true }))
    }

    pub fn query_all(&mut self, node: i64, selector: &str) -> Res<Value> {
        self.call("DOM.querySelectorAll", json!({ "nodeId": node, "selector": selector }))
    }

    /// The content box of a node: Ok(None) when it has none worth pressing (hidden decoys have none), Err
    /// when the window couldn't be asked, which says nothing about the node.
    pub fn box_model(&mut self, node: i64) -> Res<Option<(f64, f64, f64, f64)>> {
        let model = match self.call("DOM.getBoxModel", json!({ "nodeId": node })) {
            Ok(m) => m,
            // A node with no box (not rendered) is refused by name; that is an answer, not a failure.
            Err(e) if !self.dropped && e.to_string().contains("was refused") => return Ok(None),
            Err(e) => return Err(e),
        };
        let Some(q) = model["model"]["content"].as_array().map(|a| a.iter().filter_map(Value::as_f64).collect::<Vec<f64>>()) else {
            return Ok(None);
        };
        let (Some(x), Some(y), Some(x2), Some(y2)) = (q.first(), q.get(1), q.get(2), q.get(5)) else { return Ok(None) };
        let (w, h) = (x2 - x, y2 - y);
        Ok((w >= 4.0 && h >= 4.0).then_some((*x, *y, w, h)))
    }

    /// The page's own size in CSS pixels, for keeping the idle cursor on it.
    pub fn viewport(&mut self) -> (f64, f64) {
        let Ok(m) = self.call("Page.getLayoutMetrics", json!({})) else { return (1280.0, 720.0) };
        let v = &m["cssLayoutViewport"];
        (
            v["clientWidth"].as_f64().filter(|w| *w > 1.0).unwrap_or(1280.0),
            v["clientHeight"].as_f64().filter(|h| *h > 1.0).unwrap_or(720.0),
        )
    }

    /// How many of the renderer window's own pixels one CSS pixel is: the screen's scaling times the
    /// browser's zoom. DevTools speaks CSS pixels; a window message speaks the window's. Both sizes of the
    /// same layout viewport are asked for, so the scrollbar falls out of the ratio.
    pub fn pixel_scale(&mut self) -> f64 {
        let Ok(m) = self.call("Page.getLayoutMetrics", json!({})) else { return 1.0 };
        let device = m["layoutViewport"]["clientWidth"].as_f64().unwrap_or(0.0);
        let css = m["cssLayoutViewport"]["clientWidth"].as_f64().unwrap_or(0.0);
        if device > 1.0 && css > 1.0 && (0.5..=4.0).contains(&(device / css)) { device / css } else { 1.0 }
    }

    /// One mouse step into the page, with the same fields the in-process solver sends. A refused step
    /// is logged and passed over rather than ending the press: one lost move is not a lost hold.
    pub fn mouse(&mut self, kind: &str, x: f64, y: f64, held: bool) {
        let mut params = json!({
            "type": kind,
            "x": x,
            "y": y,
            "button": if kind == "mouseMoved" && !held { "none" } else { "left" },
            "buttons": if held { 1 } else { 0 },
            "clickCount": if kind == "mouseMoved" { 0 } else { 1 },
            "pointerType": "mouse",
        });
        // A pressed mouse button reads as pressure ~0.5 to a page; without force a DevTools press reads 0.
        // Two sine waves at different phases widen the range (~0.35-0.70) without random noise, so the
        // same point always reads the same pressure, as a real sensor would.
        if held {
            let a = (x * 7.0 + y * 3.0).sin();
            let b = (x * 2.3 - y * 5.7).sin();
            params["force"] = json!(0.5 + a * 0.12 + b * 0.08);
        }
        if let Err(e) = self.call("Input.dispatchMouseEvent", params) {
            log::note(&format!("In-window solve: the window refused a {kind} ({e})."));
        }
    }

    /// A scroll of the wheel. deltaX and deltaY are required for a wheel step: without them the
    /// browser refuses the call outright.
    pub fn wheel(&mut self, x: f64, y: f64, down: f64) {
        if let Err(e) = self.call(
            "Input.dispatchMouseEvent",
            json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": 0, "deltaY": down, "pointerType": "mouse" }),
        ) {
            log::note(&format!("In-window solve: the window refused a scroll ({e})."));
        }
    }

    /// One key, with the codes a page needs to see it as a key at all (a bare `key` reaches nothing).
    pub fn key(&mut self, kind: &str, key: &str, code: &str, windows_key: i32) {
        if let Err(e) = self.call(
            "Input.dispatchKeyEvent",
            json!({ "type": kind, "key": key, "code": code, "windowsVirtualKeyCode": windows_key }),
        ) {
            log::note(&format!("In-window solve: the window refused a {key} key ({e})."));
        }
    }
}
