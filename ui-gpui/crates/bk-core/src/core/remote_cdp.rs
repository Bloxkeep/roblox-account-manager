//! CDP (Chrome DevTools Protocol) client over websocket, for Roblox's own WebView2 window.
//! Connects to the WebView2's remote debugging port (--remote-debugging-port) and sends
//! mouse/key events, evaluates scripts, and queries the DOM, so a bot check is solved inside
//! the Roblox window without closing and reopening it.

use std::{
    net::TcpStream,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use tungstenite::{Message, WebSocket, stream::MaybeTlsStream};

use crate::core::base::{Fail, Res};

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

pub struct CdpSession {
    ws: Socket,
}

impl CdpSession {
    /// Connect to a WebView2's CDP on `port`. Finds the first page target whose URL contains
    /// `url_part` (e.g. "challenge" for the bot check page).
    pub fn connect(port: u16, url_part: &str, timeout: Duration) -> Res<CdpSession> {
        let agent = crate::net::builder().timeout(timeout).build();
        let body: String = agent
            .get(&format!("http://127.0.0.1:{port}/json"))
            .call()
            .map_err(|e| Fail::other(format!("CDP discovery: {e}")))?
            .into_string()
            .map_err(|e| Fail::other(format!("CDP body: {e}")))?;
        let targets: Vec<Value> =
            serde_json::from_str(&body).map_err(|e| Fail::other(format!("CDP parse: {e}")))?;

        let ws_url = targets
            .iter()
            .filter(|t| t["type"].as_str() == Some("page"))
            .find(|t| t["url"].as_str().is_some_and(|u| u.contains(url_part)))
            .and_then(|t| t["webSocketDebuggerUrl"].as_str())
            .ok_or_else(|| Fail::other(format!("CDP: no page with '{url_part}' on port {port}")))?
            .to_string();

        let addr: std::net::SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let stream =
            TcpStream::connect_timeout(&addr, timeout).map_err(|e| Fail::other(format!("CDP tcp: {e}")))?;
        stream.set_read_timeout(Some(timeout)).ok();
        stream.set_write_timeout(Some(timeout)).ok();

        let (ws, _) = tungstenite::client_tls_with_config(&ws_url, stream, None, None)
            .map_err(|e| Fail::other(format!("CDP ws: {e}")))?;

        Ok(CdpSession { ws })
    }

    /// Send a CDP command and wait for its numbered response.
    pub fn call(&mut self, method: &str, params: Value) -> Res<Value> {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let msg = json!({ "id": id, "method": method, "params": params });
        self.ws
            .send(Message::Text(msg.to_string()))
            .map_err(|e| Fail::other(format!("CDP send {method}: {e}")))?;

        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if Instant::now() > deadline {
                return Err(Fail::other(format!("CDP timeout: {method}")));
            }
            let msg = self.ws.read().map_err(|e| Fail::other(format!("CDP read: {e}")))?;
            if let Message::Text(text) = msg {
                let v: Value =
                    serde_json::from_str(&text).map_err(|e| Fail::other(format!("CDP json: {e}")))?;
                if v["id"].as_u64() == Some(id) {
                    if let Some(err) = v.get("error") {
                        return Err(Fail::other(format!("CDP {method}: {err}")));
                    }
                    return Ok(v["result"].clone());
                }
            }
        }
    }

    pub fn enable_domains(&mut self) -> Res<()> {
        self.call("Page.enable", json!({}))?;
        self.call("DOM.enable", json!({}))?;
        self.call("Runtime.enable", json!({}))?;
        Ok(())
    }

    pub fn add_script_on_load(&mut self, source: &str) -> Res<()> {
        self.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": source }))?;
        Ok(())
    }

    pub fn evaluate(&mut self, expression: &str) -> Res<Value> {
        self.call(
            "Runtime.evaluate",
            json!({ "expression": expression, "returnByValue": true }),
        )
    }

    pub fn get_document(&mut self) -> Res<Value> {
        self.call("DOM.getDocument", json!({}))
    }

    pub fn query_selector(&mut self, node_id: u64, selector: &str) -> Res<Value> {
        self.call("DOM.querySelector", json!({ "nodeId": node_id, "selector": selector }))
    }

    pub fn get_box_model(&mut self, node_id: u64) -> Res<Value> {
        self.call("DOM.getBoxModel", json!({ "nodeId": node_id }))
    }

    pub fn mouse(&mut self, event_type: &str, x: f64, y: f64, button: &str, pressure: f64) -> Res<()> {
        self.call(
            "Input.dispatchMouseEvent",
            json!({
                "type": event_type,
                "x": x,
                "y": y,
                "button": button,
                "clickCount": if event_type == "mousePressed" { 1 } else { 0 },
                "pressure": pressure,
            }),
        )?;
        Ok(())
    }

    pub fn key(&mut self, event_type: &str, key: &str) -> Res<()> {
        self.call("Input.dispatchKeyEvent", json!({ "type": event_type, "key": key }))?;
        Ok(())
    }
}
