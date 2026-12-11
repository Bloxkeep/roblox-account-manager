//! Roblox's own live feed for an account: the site's realtime hub (realtime-signalr.roblox.com/userhub, a SignalR hub
//! over a web socket, signed in with the account's cookie; one without it is refused, 401 "Authentication token is
//! missing"). Roblox pushes its notifications there as they happen:
//! - "PresenceBulkNotifications": a friend went online, joined a game or left one, with where they are now;
//! - "FriendshipNotifications": someone became a friend, stopped being one, or sent a request;
//! - "AvatarAssetOwnershipNotifications": the account got or lost an avatar item (Roblox's app reads the account's
//!   things again on it).
//!
//! The Friends page, a game's Servers tab (friends in that game) and the inventory take these from here and ask Roblox
//! nothing on a timer. Every other kind the hub sends is named
//! once a run in error.log, so what else Roblox pushes can be seen from a real log before anything is built on it.
//!
//! One feed per account looked through, on its own thread; dropping the `Feed` closes it. A feed that can't connect
//! (or drops) connects again by itself, waiting longer after each quick failure.

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Where Roblox says a friend is now, as a push gives it (the same fields as presence.roblox.com's answer).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub user: i64,
    pub kind: i64,
    pub game: String,
    pub place: i64,
    /// The game's start place (a friend in one of its other places still plays that game).
    pub root: i64,
    pub universe: i64,
    pub job: String,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    /// Roblox took the handshake: the feed is open (what happened while it was shut is not pushed again).
    Open,
    /// Where some friends are now.
    Moved(Vec<Place>),
    /// The friends or the requests changed (a friend added or removed, a request sent, taken or refused).
    Friendship,
    /// The account's avatar items changed (one bought, got free, or taken away).
    Owned,
    /// A notification of another kind (its name), not used here.
    Other(String),
    /// The feed closed (why); it connects again by itself.
    Lost(String),
}

/// The open feed: dropped, it closes.
pub struct Feed {
    stop: Arc<AtomicBool>,
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Opens the feed for the account signed in with `cookie`, and what it says (ends when the feed is closed).
pub fn start(cookie: String) -> (Feed, UnboundedReceiver<Event>) {
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, events) = unbounded();
    #[cfg(feature = "core")]
    {
        let stop = stop.clone();
        // (Its own thread, not the pool's: it waits on the socket as long as the feed is open.)
        let _ = crate::threads::own("friends-live", move || run(&cookie, &stop, &tx));
    }
    #[cfg(not(feature = "core"))]
    let _ = (cookie, tx);
    (Feed { stop }, events)
}

/// SignalR's record separator: every message on the socket ends with it.
const END: char = '\u{1e}';

/// What one message of the hub says (None: not a notification: a ping, the handshake's answer).
pub fn read_message(text: &str) -> Option<Event> {
    let v = serde_json::from_str::<serde_json::Value>(text).ok()?;
    if v.get("type").and_then(|t| t.as_i64()) != Some(1) || v.get("target").and_then(|t| t.as_str()) != Some("notification") {
        return None;
    }
    let args = v.get("arguments").and_then(|a| a.as_array())?;
    let kind = args.first().and_then(|a| a.as_str())?;
    match kind {
        "PresenceBulkNotifications" => {}
        "FriendshipNotifications" => return Some(Event::Friendship),
        "AvatarAssetOwnershipNotifications" => return Some(Event::Owned),
        other => return Some(Event::Other(other.to_string())),
    }
    // (The notification's body is JSON in a string: a list of changes.)
    let body: serde_json::Value = match args.get(1) {
        Some(serde_json::Value::String(s)) => serde_json::from_str(s).unwrap_or_default(),
        Some(other) => other.clone(),
        None => return None,
    };
    let int = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0);
    let text = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or_default().trim().to_string();
    let mut out = Vec::new();
    for change in body.as_array().into_iter().flatten() {
        let Some(p) = change.get("PresenceReport").filter(|p| p.is_object()) else { continue };
        let user = if int(p, "userId") > 0 { int(p, "userId") } else { int(change, "UserId") };
        if user <= 0 {
            continue;
        }
        let kind = int(p, "userPresenceType");
        out.push(Place {
            user,
            kind,
            game: if kind == 2 { text(p, "lastLocation") } else { String::new() },
            place: if int(p, "placeId") > 0 { int(p, "placeId") } else { int(p, "rootPlaceId") },
            root: int(p, "rootPlaceId"),
            universe: int(p, "universeId"),
            job: text(p, "gameId"),
        });
    }
    (!out.is_empty()).then_some(Event::Moved(out))
}

#[cfg(feature = "core")]
fn run(cookie: &str, stop: &AtomicBool, tx: &UnboundedSender<Event>) {
    use std::time::{Duration, Instant};
    let mut wait = Duration::from_secs(2);
    while !stop.load(Ordering::Relaxed) {
        let started = Instant::now();
        let why = match listen(cookie, stop, tx) {
            Ok(()) => return,
            Err(e) => e,
        };
        if stop.load(Ordering::Relaxed) || tx.unbounded_send(Event::Lost(why)).is_err() {
            return;
        }
        // A feed that stayed open a while connects again at once; one refused at once waits longer each time (to 5 min).
        wait = if started.elapsed() > Duration::from_secs(120) { Duration::from_secs(2) } else { (wait * 2).min(Duration::from_secs(300)) };
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

/// One connection, until it closes (Err: why) or the feed is dropped (Ok).
#[cfg(feature = "core")]
fn listen(cookie: &str, stop: &AtomicBool, tx: &UnboundedSender<Event>) -> Result<(), String> {
    use std::time::{Duration, Instant};
    use tungstenite::{Message, client::IntoClientRequest, stream::MaybeTlsStream};
    let mut req = "wss://realtime-signalr.roblox.com/userhub".into_client_request().map_err(|e| e.to_string())?;
    req.headers_mut().insert("Cookie", format!(".ROBLOSECURITY={cookie}").parse().map_err(|_| "the sign-in can't be sent".to_string())?);
    let (mut ws, _) = tungstenite::connect(req).map_err(|e| match e {
        tungstenite::Error::Http(r) => format!("HTTP {}", r.status().as_u16()),
        e => e.to_string(),
    })?;
    // Reads wake each second: the feed can be closed, and SignalR wants a ping every 15 s (it drops a quiet client at 30).
    // (A wait on the socket, not a question to Roblox: nothing is sent but the ping.)
    let tick = Some(Duration::from_secs(1));
    match ws.get_mut() {
        MaybeTlsStream::Plain(s) => s.set_read_timeout(tick),
        MaybeTlsStream::Rustls(s) => s.sock.set_read_timeout(tick),
        _ => Ok(()),
    }
    .map_err(|e| e.to_string())?;
    ws.send(Message::Text(format!("{{\"protocol\":\"json\",\"version\":1}}{END}").into())).map_err(|e| e.to_string())?;
    let mut pinged = Instant::now();
    let mut open = false;
    loop {
        if stop.load(Ordering::Relaxed) {
            let _ = ws.close(None);
            return Ok(());
        }
        if pinged.elapsed() >= Duration::from_secs(15) {
            pinged = Instant::now();
            ws.send(Message::Text(format!("{{\"type\":6}}{END}").into())).map_err(|e| e.to_string())?;
        }
        let msg = match ws.read() {
            Ok(m) => m,
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(e) => return Err(e.to_string()),
        };
        let text = match &msg {
            Message::Text(t) => t.as_str().to_string(),
            Message::Close(f) => return Err(format!("closed by Roblox{}", f.as_ref().map(|f| format!(" ({} {})", u16::from(f.code), f.reason)).unwrap_or_default())),
            _ => continue,
        };
        for part in text.split(END).filter(|p| !p.trim().is_empty()) {
            // The handshake's answer: {} (or {"error": ...}).
            if !open {
                open = true;
                if let Some(e) = serde_json::from_str::<serde_json::Value>(part).ok().and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string)) {
                    return Err(format!("handshake refused ({e})"));
                }
                if tx.unbounded_send(Event::Open).is_err() {
                    return Ok(());
                }
                continue;
            }
            // SignalR's Close message.
            if serde_json::from_str::<serde_json::Value>(part).ok().and_then(|v| v.get("type").and_then(|t| t.as_i64())) == Some(7) {
                return Err(format!("closed by Roblox ({})", part.trim()));
            }
            if let Some(ev) = read_message(part)
                && tx.unbounded_send(ev).is_err()
            {
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(kind: &str, body: &str) -> String {
        serde_json::json!({ "type": 1, "target": "notification", "arguments": [kind, body, "0"] }).to_string()
    }

    #[test]
    fn reads_the_hubs_notifications() {
        let inner = r#"[{"UserId":617909727,"Type":"PresenceChanged","PresenceReport":{"userPresenceType":2,"lastLocation":"Some Game","placeId":123,"rootPlaceId":120,"gameId":"0b1c-2d","universeId":456,"userId":617909727},"SequenceNumber":15004}]"#;
        let Some(Event::Moved(got)) = read_message(&note("PresenceBulkNotifications", inner)) else { panic!("no places") };
        assert_eq!(got, vec![Place { user: 617909727, kind: 2, game: "Some Game".into(), place: 123, root: 120, universe: 456, job: "0b1c-2d".into() }]);
        // Offline: no game kept.
        let off = r#"[{"UserId":5,"PresenceReport":{"userPresenceType":0,"lastLocation":"Website","userId":5}}]"#;
        assert_eq!(read_message(&note("PresenceBulkNotifications", off)), Some(Event::Moved(vec![Place { user: 5, ..Default::default() }])));
        assert_eq!(read_message(&note("FriendshipNotifications", r#"{"Type":"FriendshipCreated"}"#)), Some(Event::Friendship));
        assert_eq!(read_message(&note("AvatarAssetOwnershipNotifications", "{}")), Some(Event::Owned));
        assert_eq!(read_message(&note("ChatNotifications", "{}")), Some(Event::Other("ChatNotifications".into())));
        // Pings and the handshake's answer are not notifications.
        assert_eq!(read_message(r#"{"type":6}"#), None);
        assert_eq!(read_message("{}"), None);
    }
}
