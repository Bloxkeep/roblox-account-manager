//! Whether Roblox's own Security page (its bot check, which Roblox shows in its window from
//! www.roblox.com/challenge/cdn/hybrid in its own WebView2) can load on this PC. Where it does, a window held on a check
//! is solved there by the person and goes straight into its game, so Bloxkeep never closes it to open it again.
//!
//! In Vietnam the network answers the names www.roblox.com and css.rbxcdn.com with 127.0.0.1, but Roblox's real
//! addresses answer, the check page included (measured 2026-12-17: the page and its scripts 200 through the address
//! DNS-over-HTTPS gives; the site's home and sign-in pages don't answer there). So where those names are blocked, their
//! real addresses are looked up over DNS-over-HTTPS, the check page is fetched through them, and every Roblox window is
//! started with WebView2's own variable telling its pages to use those addresses (`webview_env`). Asked once, then
//! again after an hour in the background.
use std::{
    cell::Cell,
    io,
    net::{IpAddr, SocketAddr, ToSocketAddrs},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use serde_json::Value;

use crate::core::log;

/// How long an answer stands.
const KEPT: Duration = Duration::from_secs(60 * 60);

/// The names Roblox's check page loads from (the page, its scripts and styles, its calls).
const NAMES: &[&str] = &["www.roblox.com", "css.rbxcdn.com", "js.rbxcdn.com", "roblox.com", "apis.roblox.com"];

/// WebView2's variable for more browser switches, read by every WebView2 a program starts (Roblox's included).
pub const WEBVIEW_ARGS_VAR: &str = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";

#[derive(Clone, Debug, PartialEq)]
struct Answer {
    /// The check page loads (directly, or through `rules`).
    loads: bool,
    /// Blocked names and their real addresses, when the page loads only through them.
    rules: Vec<(String, IpAddr)>,
}

/// The last answer and when it came; whether one is being asked.
static STATE: Mutex<(Option<(Answer, Instant)>, bool)> = Mutex::new((None, false));

/// Whether Roblox's own Security page can load in a Roblox window on this PC: Some(true) it can, Some(false) it can't,
/// None not known yet. An answer older than KEPT is asked again in the background (the old one stands meanwhile).
pub fn reachable() -> Option<bool> {
    current(false).map(|a| a.loads)
}

/// As `reachable`, but when nothing is known yet it is asked now (blocking, a few seconds at most), so the first window
/// opened gets the addresses too. Called on a worker thread.
pub fn settled() -> Option<bool> {
    let deadline = Instant::now() + Duration::from_secs(25);
    loop {
        if let Some(a) = current(true) {
            return Some(a.loads);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The variable a Roblox window is started with where its check page loads only through looked-up addresses:
/// WebView2's switches, mapping each blocked name to its real address (Chromium's --host-resolver-rules).
pub fn webview_env() -> Option<(&'static str, String)> {
    webview_env_with(None)
}

/// As `webview_env`, with an optional `--remote-debugging-port=N` for in-window auto-solve (CDP).
pub fn webview_env_with(debug_port: Option<u16>) -> Option<(&'static str, String)> {
    let a = current(false);
    let rules = a.as_ref().filter(|a| a.loads && !a.rules.is_empty());
    let has_rules = rules.is_some();
    let has_port = debug_port.is_some();
    if !has_rules && !has_port {
        return None;
    }
    let mut parts = Vec::new();
    if let Some(a) = rules {
        let maps: Vec<String> = a.rules.iter().map(|(name, ip)| format!("MAP {name} {ip}")).collect();
        parts.push(format!("--host-resolver-rules=\"{}\"", maps.join(",")));
    }
    if let Some(port) = debug_port {
        parts.push(format!("--remote-debugging-port={port}"));
    }
    Some((WEBVIEW_ARGS_VAR, parts.join(" ")))
}

/// The checks' own answer, kept for the next hour (nothing is asked meanwhile): Some(loads) as if asked, None to know
/// nothing again. A check's outcome then doesn't follow the network of the PC it runs on (a real answer came in the
/// middle of the rejoin suite: its first half saw "not known", its end "loads", and expected the other).
pub(crate) fn pin(loads: Option<bool>) {
    let mut state = STATE.lock().unwrap_or_else(|p| p.into_inner());
    *state = (loads.map(|loads| (Answer { loads, rules: Vec::new() }, Instant::now())), false);
}

/// The answer known now. `inline`: with none known, asked on this thread (one asker at a time).
fn current(inline: bool) -> Option<Answer> {
    let mut state = STATE.lock().unwrap_or_else(|p| p.into_inner());
    let known = state.0.as_ref().map(|(a, _)| a.clone());
    let stale = state.0.as_ref().is_none_or(|(_, at)| at.elapsed() >= KEPT);
    if stale && !state.1 {
        state.1 = true;
        if inline && known.is_none() {
            drop(state);
            return Some(store(ask()));
        }
        bk_base::threads::run(|| {
            store(ask());
        });
    }
    known
}

fn store(answer: Answer) -> Answer {
    let mut state = STATE.lock().unwrap_or_else(|p| p.into_inner());
    if state.0.as_ref().map(|(was, _)| was) != Some(&answer) {
        let how = match (answer.loads, answer.rules.is_empty()) {
            (true, true) => "loads on this PC; a bot check is solved in Roblox's own window".to_string(),
            (true, false) => format!(
                "loads only through the real addresses of names this network blocks ({}); Roblox's windows are given them",
                answer.rules.iter().map(|(n, ip)| format!("{n} {ip}")).collect::<Vec<_>>().join(", ")
            ),
            (false, _) => "doesn't load on this PC; a bot check goes through Bloxkeep's window".to_string(),
        };
        log::note(&format!("Roblox's check page: {how}."));
    }
    *state = (Some((answer.clone(), Instant::now())), false);
    answer
}

/// Asked now: the names as this PC resolves them (a block answers 127.0.0.1); blocked ones looked up over
/// DNS-over-HTTPS; then the check page itself, through those addresses.
fn ask() -> Answer {
    // Its lookups wait on the web as an agent's requests do (threads::web_wait).
    crate::threads::web_wait(ask_now)
}

fn ask_now() -> Answer {
    let mut rules = Vec::new();
    for name in NAMES {
        let blocked = match (*name, 443).to_socket_addrs() {
            Ok(a) => {
                let a: Vec<_> = a.collect();
                a.is_empty() || a.iter().all(|s| s.ip().is_loopback() || s.ip().is_unspecified())
            }
            Err(_) => true,
        };
        if !blocked {
            continue;
        }
        match doh(name) {
            Some(ip) => rules.push((name.to_string(), ip)),
            None => log::note(&format!("Roblox's check page: {name} is blocked here and its address couldn't be looked up.")),
        }
    }
    let map = rules.clone();
    let agent = crate::net::builder()
        .redirects(0)
        .timeout(Duration::from_secs(10))
        .resolver(move |netloc: &str| -> io::Result<Vec<SocketAddr>> {
            let (host, port) = netloc.rsplit_once(':').unwrap_or((netloc, "443"));
            let port: u16 = port.parse().unwrap_or(443);
            match map.iter().find(|(n, _)| n.eq_ignore_ascii_case(host)) {
                Some((_, ip)) => Ok(vec![SocketAddr::new(*ip, port)]),
                None => netloc.to_socket_addrs().map(Iterator::collect),
            }
        })
        .build();
    let loads = match agent.get("https://www.roblox.com/challenge/cdn/hybrid").call() {
        Ok(r) => r.status() == 200,
        Err(ureq::Error::Status(code, _)) => {
            log::note(&format!("Roblox's check page: answered {code}."));
            false
        }
        Err(e) => {
            log::note(&format!("Roblox's check page: no answer ({}).", e.kind()));
            false
        }
    };
    Answer { loads, rules: if loads { rules } else { Vec::new() } }
}

static DOH: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder().timeout(Duration::from_secs(6)).build());

// ───────── debug port for in-window auto-solve (CDP) ─────────

/// Per-PID debug port: Roblox's WebView2 listens here for CDP connections.
static DEBUG_PORTS: Mutex<Vec<(i32, u16)>> = Mutex::new(Vec::new());

thread_local! {
    /// The debug port for the next `roblox_launcher::start()` call on this thread. Set right before
    /// `roblox_launcher::launch()`, taken inside `start()`. Thread-local so concurrent launches on
    /// different worker threads don't mix up their ports; on the core thread (single-threaded async),
    /// no `.await` between set and take so no other task interleaves.
    static PENDING_DEBUG_PORT: Cell<u16> = const { Cell::new(0) };
}

/// A free TCP port on 127.0.0.1, for `--remote-debugging-port`.
pub fn pick_debug_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind :0")
        .local_addr()
        .unwrap()
        .port()
}

/// Set the debug port the next `start()` on THIS thread will include in the WebView2 switches.
pub fn set_pending_debug_port(port: u16) {
    PENDING_DEBUG_PORT.with(|c| c.set(port));
}

/// Take the pending debug port (called by `start()` on the same thread); 0 → None.
pub(crate) fn take_pending_debug_port() -> Option<u16> {
    PENDING_DEBUG_PORT.with(|c| {
        let p = c.get();
        c.set(0);
        (p != 0).then_some(p)
    })
}

/// Store a PID's debug port (called when the PID is discovered after launch).
pub fn set_debug_port(pid: i32, port: u16) {
    let mut v = DEBUG_PORTS.lock().unwrap_or_else(|p| p.into_inner());
    v.retain(|(p, _)| *p != pid);
    v.push((pid, port));
}

/// The debug port of a running PID, for connecting to its WebView2 through CDP.
pub fn debug_port_of(pid: i32) -> Option<u16> {
    DEBUG_PORTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .find(|(p, _)| *p == pid)
        .map(|(_, port)| *port)
}

/// Drop a PID's debug port (called when the process ends).
pub fn remove_debug_port(pid: i32) {
    DEBUG_PORTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .retain(|(p, _)| *p != pid);
}

/// A name's first IPv4 address over DNS-over-HTTPS (Cloudflare's, then Google's), by their JSON form.
fn doh(name: &str) -> Option<IpAddr> {
    let asks = [
        format!("https://1.1.1.1/dns-query?name={name}&type=A"),
        format!("https://8.8.8.8/resolve?name={name}&type=A"),
    ];
    asks.iter().find_map(|url| {
        let body: Value = DOH.get(url).set("Accept", "application/dns-json").call().ok()?.into_string().ok().and_then(|t| serde_json::from_str(&t).ok())?;
        body.get("Answer")?.as_array()?.iter().find_map(|a| {
            (a.get("type")?.as_u64()? == 1).then(|| a.get("data")?.as_str()?.parse::<IpAddr>().ok()).flatten()
        })
    })
}
