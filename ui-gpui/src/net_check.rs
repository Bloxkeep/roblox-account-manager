// Statistics › Network: is this PC's network good enough for Roblox, and where on the way it is slow. One check, on
// its own threads, in four steps the page shows as they go:
//   1. the connection: which adapter carries the traffic (a VPN's, a phone's), and whether Windows counts it metered;
//   2. Roblox and the internet: Roblox's client settings (its servers answer), Windows' own connect test (the internet
//      answers), and roblox.com straight (Vietnamese providers block the website, the games still play);
//   3. the way to a Roblox game server: one ICMP probe at each hop count (a trace), its replies placed with ipinfo.io,
//      and pings of the home router (the Wi-Fi's lost packets). A game server never answers a ping,
//      so the last leg stays unknown. Meanwhile lost packets, ping and jitter over UDP, as Cloudflare's speed test
//      measures them (see "UDP" below);
//   4. the speed: Roblox's own player package from its download servers, four downloads at once for 4 to 8 seconds
//      (one on a metered connection, and only when asked: it is about 144 MB), and the ping while they run.
// A network that changes mid-check (a VPN turned on or off) starts it over; see `start`.
// The recent game joins come from Roblox's own logs: from "! Joining game" to "Connection accepted from".
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where the check is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Step {
    #[default]
    Connection,
    Roblox,
    Path,
    Speed,
    Done,
}

/// The adapter the traffic leaves by.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Link {
    #[default]
    Plain,
    Vpn,
    /// A phone's data (a mobile adapter, or a connection Windows counts by the megabyte).
    Mobile,
}

/// One hop of the trace that answered.
#[derive(Clone, Debug)]
pub struct Hop {
    pub ttl: u8,
    pub ip: Ipv4Addr,
    pub ms: u32,
    pub private: bool,
    /// ipinfo.io's words on it: the network's name ("Viettel Group"), its country code and city.
    pub org: String,
    pub country: String,
    pub city: String,
    /// The network's number (AS7552 → 7552); 0 when unknown.
    pub asn: u32,
}

/// The public address and what ipinfo.io says of it.
#[derive(Clone, Debug, Default)]
pub struct Public {
    pub ip: String,
    pub org: String,
    pub asn: u32,
    pub city: String,
    pub country: String,
}

/// IPv6 on this connection.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum V6 {
    #[default]
    Unknown,
    /// It reaches the internet, from this address.
    Works(String),
    /// Through a VPN that carries no IPv6 (most turn it off, so it can't leak past the tunnel).
    VpnOff,
    /// The adapter has no public IPv6 address: the provider or the router gives none.
    NoAddress,
    /// It has one, but nothing answers through it.
    NoRoute,
}

/// What a check found. The page turns it into words.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub link: Link,
    /// The VPN app's name, when its adapter or its network says it ("Proton VPN").
    pub vpn_name: Option<String>,
    /// The VPN app's program, when it runs (its icon is the VPN's logo on the page).
    pub vpn_app: Option<String>,
    /// The adapter the traffic leaves by, as Windows names it ("Wi-Fi", "Ethernet", "ProtonVPN").
    pub adapter: String,
    /// Its DNS servers, in Windows' order.
    pub dns: Vec<std::net::IpAddr>,
    /// The first one's time to look up Roblox's website (the middle of 3), in ms; None: it didn't answer.
    pub dns_ms: Option<f32>,
    /// It answered one of the names the game itself uses with an address that leads nowhere (0.0.0.0, the PC itself, a
    /// private network): it blocks Roblox.
    pub dns_blocks: bool,
    /// It blocks roblox.com's website only, the game's names answering right: what Vietnamese providers' DNS do (Viettel's
    /// gives www.roblox.com 127.0.0.1 and every other Roblox name its real address), and the games play.
    pub dns_web_only: bool,
    /// The address the internet sees this PC by over IPv4, and whose it is and where (ipinfo.io): through a VPN, the
    /// VPN's way out.
    pub public4: Option<Public>,
    /// The PC reaches its router by Wi-Fi, by Windows' word on its own adapter (under a VPN too). False for a cable, a
    /// phone, PPPoE, or an adapter Windows doesn't name: the page then names no medium.
    pub wifi: bool,
    /// Windows' connection test got a page that isn't its own: a network that wants a sign-in first (hotels, schools,
    /// cafés), which hands every address its sign-in page.
    pub portal: bool,
    /// IPv6: whether it reaches the internet, and when not, why.
    pub v6: V6,
    /// The time to Roblox's game server itself (the last game's, from its log): the middle of 5 TCP connections to its
    /// port 443, which it accepts where it answers no ping. None: it didn't answer.
    pub roblox_ms: Option<f32>,
    /// Windows has a network at all.
    pub online: bool,
    pub internet: bool,
    pub roblox: bool,
    /// roblox.com didn't open straight while Roblox's other servers did.
    pub web_blocked: bool,
    /// The trace's hops that answered, nearest first.
    pub hops: Vec<Hop>,
    /// The router's lost pings out of 100, when the first hop is the home router.
    pub router_loss: Option<u32>,
    /// Lost packets out of 100, measured as Cloudflare's own speed test does: 100 UDP packets to a server that answers
    /// every one (Cloudflare's STUN server, else Google's). None: no answer at all (UDP blocked).
    pub loss: Option<u32>,
    /// 20 UDP pings one after another to that server: the middle time (ping) and how much one differs from the next on
    /// average (jitter), in ms.
    pub ping_ms: Option<f32>,
    pub jitter: Option<f32>,
    /// The middle time of UDP pings sent while the speed test filled the line (every 0.4 s, as Cloudflare's).
    pub loaded_ms: Option<f32>,
    /// Megabits a second, and the speed as it went (a sample every quarter second). None: not measured.
    pub speed: Option<f32>,
    pub samples: Vec<f32>,
    /// The speed test was left out to save data.
    pub speed_skipped: bool,
    /// The package's size, for the metered warning.
    pub package_mb: u32,
    /// The address traced to.
    pub target: Option<Ipv4Addr>,
    /// The network kept changing while it was measured (a VPN turned on and off, another Wi-Fi): nothing above is kept.
    pub changed: bool,
}

impl Report {
    /// The ping the page shows: the time to Roblox's game server, else the UDP pings' middle time, else the time to the
    /// last hop that answered.
    pub fn ping(&self) -> Option<u32> {
        self.roblox_ms.or(self.ping_ms).map(|m| m.round() as u32).or_else(|| self.hops.last().map(|h| h.ms))
    }
}

/// A check under way, shared with the page.
#[derive(Default)]
pub struct Run {
    pub step: Mutex<Step>,
    pub report: Mutex<Report>,
    /// Stopped by the page.
    pub stop: AtomicBool,
    /// The measuring is to end now: stopped, or the network changed under it.
    pub abort: AtomicBool,
    pub done: AtomicBool,
    /// How many times the check started over because the network changed.
    pub restarts: std::sync::atomic::AtomicU32,
}

/// How many times a check starts over for a network that changed under it, before it says so instead.
const MAX_RESTARTS: u32 = 2;

/// Starts a check. `speed_anyway`: measure the speed on a metered connection too.
pub fn start(speed_anyway: bool) -> Arc<Run> {
    let run = Arc::new(Run::default());
    let r = run.clone();
    crate::threads::run(move || {
        let target = last_server().unwrap_or(Ipv4Addr::new(128, 116, 50, 33));
        loop {
            // The way out as it stands, watched while the check runs: a VPN turned on or off, or another Wi-Fi, mid-check
            // leaves a report half from one network and half from the other (a speed of a few Mbit/s from downloads cut
            // off, packets "lost" while the route moved), so the check ends there and starts over.
            let first = route_now(target);
            let done = AtomicBool::new(false);
            let moved = crate::threads::scope(|s| {
                let (r, done, first) = (&r, &done, &first);
                let watch = s.spawn(move || {
                    while !done.load(Ordering::SeqCst) && !r.abort.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(250));
                        if route_now(target) != *first {
                            r.abort.store(true, Ordering::SeqCst);
                            return true;
                        }
                    }
                    false
                });
                check(r, speed_anyway, target);
                done.store(true, Ordering::SeqCst);
                watch.join().unwrap_or(false)
            });
            if !moved || r.stop.load(Ordering::SeqCst) {
                break;
            }
            *r.report.lock().unwrap_or_else(|p| p.into_inner()) = Report::default();
            set_step(&r, Step::Connection);
            r.restarts.fetch_add(1, Ordering::SeqCst);
            if r.restarts.load(Ordering::SeqCst) > MAX_RESTARTS || !settled(&r, target) {
                with_report(&r, |rep| rep.changed = true);
                break;
            }
            r.abort.store(false, Ordering::SeqCst);
        }
        *r.step.lock().unwrap_or_else(|p| p.into_inner()) = Step::Done;
        r.done.store(true, Ordering::SeqCst);
    });
    run
}

fn set_step(run: &Run, s: Step) {
    *run.step.lock().unwrap_or_else(|p| p.into_inner()) = s;
}

fn with_report(run: &Run, f: impl FnOnce(&mut Report)) {
    f(&mut run.report.lock().unwrap_or_else(|p| p.into_inner()));
}

/// The way to `target` as Windows routes it: the adapter it leaves by, and the default routes of the connected adapters
/// (a VPN turned on or off changes the first; another Wi-Fi, the second's router).
fn route_now(target: Ipv4Addr) -> (Option<u32>, Vec<(u32, Ipv4Addr)>) {
    use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetBestInterface, GetIpForwardTable2, MIB_IPFORWARD_TABLE2};
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    let mut index = 0u32;
    // SAFETY: plain out-parameters.
    let best = (unsafe { GetBestInterface(u32::from_ne_bytes(target.octets()), &mut index) } == 0).then_some(index);
    let mut routes = Vec::new();
    let mut table: *mut MIB_IPFORWARD_TABLE2 = std::ptr::null_mut();
    // SAFETY: Windows fills the table; it is read in its bounds and freed with FreeMibTable.
    unsafe {
        if GetIpForwardTable2(AF_INET, &mut table) == 0 && !table.is_null() {
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
            routes = rows
                .iter()
                .filter(|r| r.DestinationPrefix.PrefixLength == 0 && interface_metric(r.InterfaceIndex).is_some())
                .map(|r| (r.InterfaceIndex, Ipv4Addr::from(u32::from_be(r.NextHop.Ipv4.sin_addr.S_un.S_addr))))
                .collect();
            FreeMibTable(table.cast());
        }
    }
    routes.sort_unstable();
    (best, routes)
}

/// Waits for the network to hold still for 2 seconds (a VPN takes a moment to come up or go), up to 20; false when it
/// doesn't, or the check is stopped meanwhile.
fn settled(run: &Run, target: Ipv4Addr) -> bool {
    let since = Instant::now();
    let mut last = route_now(target);
    let mut still = Instant::now();
    while since.elapsed() < Duration::from_secs(20) {
        if run.stop.load(Ordering::SeqCst) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
        let now = route_now(target);
        if now != last {
            last = now;
            still = Instant::now();
        } else if still.elapsed() >= Duration::from_secs(2) && now.0.is_some() {
            return true;
        }
    }
    false
}

fn check(run: &Run, speed_anyway: bool, target: Ipv4Addr) {
    let started = Instant::now();
    // 1. The connection.
    set_step(run, Step::Connection);
    let online = crate::net::online_now();
    let (link, index) = link_kind(target);
    let (adapter, dns) = index.and_then(adapter_info).unwrap_or_default();
    let vpn_name = if link == Link::Vpn { index.and_then(|i| vpn_brand(&adapter_words(i)?)) } else { None };
    let own = if link == Link::Vpn { home_gateway_index() } else { index };
    let wifi = link != Link::Mobile && own.is_some_and(is_wifi);
    with_report(run, |r| {
        r.wifi = wifi;
        r.online = online;
        r.link = link;
        r.vpn_name = vpn_name;
        r.adapter = adapter;
        r.dns = dns.clone();
        r.target = Some(target);
    });
    if run.abort.load(Ordering::SeqCst) {
        return;
    }

    // 2. Roblox and the internet, at once.
    set_step(run, Step::Roblox);
    let (version, (internet, portal), web, (dns_ms, dns_blocks, dns_web_only), ipv6, me) = crate::threads::scope(|s| {
        let version = s.spawn(roblox_version);
        let internet = s.spawn(connect_test);
        let web = s.spawn(|| plain_get("https://www.roblox.com/").is_ok());
        let first = dns.first().copied();
        let lookup = s.spawn(move || first.map_or((None, false, false), dns_check));
        let ipv6 = s.spawn(ipv6_works);
        let me = s.spawn(me);
        (version.join().ok().flatten(), internet.join().unwrap_or((false, false)), web.join().unwrap_or(false), lookup.join().unwrap_or((None, false, false)), ipv6.join().unwrap_or(false), me.join().ok().flatten())
    });
    // Why IPv6 doesn't answer: the VPN, no address on the adapter the PC goes out by, or no way out from it.
    let v6 = if ipv6 {
        V6::Works(index.and_then(global_v6).or_else(|| home_gateway_index().and_then(global_v6)).map(|a| a.to_string()).unwrap_or_default())
    } else if link == Link::Vpn {
        V6::VpnOff
    } else if index.and_then(global_v6).is_none() {
        V6::NoAddress
    } else {
        V6::NoRoute
    };
    let roblox = version.is_some();
    with_report(run, |r| {
        r.internet = internet || roblox;
        r.roblox = roblox;
        r.web_blocked = roblox && !web;
        r.dns_ms = dns_ms;
        r.dns_blocks = dns_blocks;
        r.dns_web_only = dns_web_only;
        r.v6 = v6;
        r.portal = portal;
        r.public4 = me.as_ref().map(|m| m.0.clone());
        r.online = r.online || r.internet;
    });
    if run.abort.load(Ordering::SeqCst) {
        return;
    }

    // 3. The way there, and the router's lost packets.
    set_step(run, Step::Path);
    // All at once, as none of them loads the line: the trace, the router's pings, the UDP packets and the connections to
    // the game server. The router pinged is the one the PC's own adapter sends to, from Windows' routes; without a VPN
    // it counts only when the trace's first hop is that router (through a VPN the first hop is the VPN's server).
    let gateway = home_gateway();
    let (hops, router_loss, udp, roblox_ms) = crate::threads::scope(|s| {
        let loss = gateway.map(|ip| s.spawn(move || series(ip)));
        let udp = s.spawn(|| echo_server().map(|to| (to, udp_loss(to), udp_pings(to, 20, Duration::from_millis(25), &AtomicBool::new(false)))));
        let roblox = s.spawn(move || tcp_time(target, 443));
        let hops = place(trace(target, &run.abort), me.as_ref().and_then(|m| m.1));
        (hops, loss.and_then(|t| t.join().ok()), udp.join().ok().flatten(), roblox.join().ok().flatten())
    });
    let router_loss = router_loss.filter(|_| link == Link::Vpn || hops.first().is_some_and(|h| h.ttl == 1 && h.private && Some(h.ip) == gateway));
    let echo = udp.as_ref().map(|u| u.0);
    with_report(run, |r| {
        // Else the network the VPN leaves by: its owner is usually the VPN's maker ("AS208172 Proton AG").
        if r.link == Link::Vpn && r.vpn_name.is_none() {
            r.vpn_name = hops.iter().find(|h| !h.private && !h.org.is_empty()).and_then(|h| vpn_brand(&h.org.to_lowercase()));
        }
        if let Some(name) = r.vpn_name.clone() {
            r.vpn_app = vpn_app(&name);
        }
        r.hops = hops;
        r.router_loss = router_loss;
        r.roblox_ms = roblox_ms;
        if let Some((_, loss, pings)) = udp {
            r.loss = loss;
            r.ping_ms = middle(&pings);
            r.jitter = jitter(&pings);
        }
        if !r.hops.is_empty() {
            r.online = true;
        }
    });
    if run.abort.load(Ordering::SeqCst) {
        return;
    }

    // 4. The speed.
    let Some(version) = version else { return };
    let size = package_size(&version);
    with_report(run, |r| r.package_mb = (size.unwrap_or(144_000_000) / 1_000_000) as u32);
    if link == Link::Mobile && !speed_anyway {
        with_report(run, |r| r.speed_skipped = true);
        return;
    }
    set_step(run, Step::Speed);
    // (On a phone's data one download only: it stops at the package's size, where four could use four times that.)
    let (speed, loaded) = download_speed(&version, if link == Link::Mobile { 1 } else { STREAMS }, echo, run);
    with_report(run, |r| {
        r.speed = speed;
        r.loaded_ms = middle(&loaded);
    });
    crate::net::note_worked(&format!("Network check ({} s)", started.elapsed().as_secs()));
}

// ───────────────────────── Roblox and the web ─────────────────────────

fn agent() -> ureq::Agent {
    crate::net::builder().timeout_connect(Duration::from_secs(5)).timeout(Duration::from_secs(8)).build()
}

/// A GET that only has to answer (any status counts: the server is there).
fn plain_get(url: &str) -> Result<(), String> {
    match crate::net::builder_direct().timeout_connect(Duration::from_secs(5)).timeout(Duration::from_secs(6)).build().get(url).call() {
        Ok(_) | Err(ureq::Error::Status(..)) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Windows' own connection test: (the internet answers, a sign-in page answered in its place). Its file reads exactly
/// "Microsoft Connect Test"; a network that wants a sign-in first answers it with its own page, or sends it there.
fn connect_test() -> (bool, bool) {
    let got = crate::net::builder_direct().timeout_connect(Duration::from_secs(5)).timeout(Duration::from_secs(6)).redirects(5).build().get("http://www.msftconnecttest.com/connecttest.txt").call();
    match got {
        Ok(r) => {
            let body = r.into_string().unwrap_or_default();
            if body.trim_start().starts_with("Microsoft Connect Test") { (true, false) } else { (false, true) }
        }
        Err(ureq::Error::Status(..)) => (false, true),
        Err(_) => (false, false),
    }
}

/// Roblox's player version now: its client settings answering means Roblox's servers are up.
fn roblox_version() -> Option<String> {
    let v: serde_json::Value = agent().get("https://clientsettings.roblox.com/v2/client-version/WindowsPlayer").call().ok()?.into_string().ok().and_then(|t| serde_json::from_str(&t).ok())?;
    v.get("clientVersionUpload").and_then(|s| s.as_str()).map(str::to_string)
}

fn package_url(version: &str) -> String {
    format!("https://setup.rbxcdn.com/{version}-RobloxApp.zip")
}

fn package_size(version: &str) -> Option<u64> {
    agent().head(&package_url(version)).call().ok()?.header("Content-Length")?.parse().ok()
}

/// How many downloads run at once for the speed: one alone stays under what a fast line gives (measured over a VPN:
/// 341 Mbit/s for one, 426 for four together), so the speed is read the way fast.com reads it, over several.
const STREAMS: usize = 4;

/// Reads Roblox's player package `streams` times at once for 4 to 8 seconds (see the loop for when it ends early): megabits a second over the time after the
/// first half second (a download starts slow), with a sample every quarter second for the page's line.
/// Also UDP pings to `echo` every 0.4 s while the downloads run (the ping under load), returned with the speed.
fn download_speed(version: &str, streams: usize, echo: Option<std::net::SocketAddr>, run: &Run) -> (Option<f32>, Vec<f32>) {
    use std::io::Read;
    use std::sync::atomic::AtomicU64;
    let url = package_url(version);
    let total = AtomicU64::new(0);
    let over = AtomicBool::new(false);
    let ended = std::sync::atomic::AtomicUsize::new(0);
    let start = Instant::now();
    let opened = crate::threads::scope(|s| {
        let readers: Vec<_> = (0..streams)
            .map(|_| {
                let (url, total, over, ended) = (&url, &total, &over, &ended);
                s.spawn(move || {
                    let Ok(res) = agent().get(url).call() else {
                        ended.fetch_add(1, Ordering::SeqCst);
                        return false;
                    };
                    let mut body = res.into_reader();
                    let mut buf = vec![0u8; 256 * 1024];
                    while !over.load(Ordering::SeqCst) {
                        match body.read(&mut buf) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                total.fetch_add(n as u64, Ordering::SeqCst);
                            }
                        }
                    }
                    ended.fetch_add(1, Ordering::SeqCst);
                    true
                })
            })
            .collect();
        let loaded = echo.map(|to| {
            let over = &over;
            s.spawn(move || {
                // Half a second in, once the downloads have filled the line.
                std::thread::sleep(Duration::from_millis(500));
                udp_pings(to, u32::MAX, LOADED_GAP, over)
            })
        });
        let mut mark_at = start;
        let mut window: std::collections::VecDeque<(Instant, u64)> = std::collections::VecDeque::from([(start, 0)]);
        let mut after_ramp: Option<(u64, Instant)> = None;
        let mut seen: Vec<f32> = Vec::new();
        while !run.abort.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(8) && ended.load(Ordering::SeqCst) < streams {
            std::thread::sleep(Duration::from_millis(50));
            let now_bytes = total.load(Ordering::SeqCst);
            if after_ramp.is_none() && start.elapsed() >= Duration::from_millis(500) {
                after_ramp = Some((now_bytes, Instant::now()));
            }
            // The line's points: the speed over the last second, every quarter second. Over a quarter second alone it
            // swings from 0 to twice the average and back (measured over a VPN, by Bloxkeep and by a separate script
            // alike): data comes in bursts, and the line drew the bursts, not the speed.
            if mark_at.elapsed() >= Duration::from_millis(250) {
                mark_at = Instant::now();
                window.push_back((mark_at, now_bytes));
                while window.len() > 1 && mark_at - window[0].0 > Duration::from_millis(1000) {
                    window.pop_front();
                }
                let (from_at, from_bytes) = window[0];
                let secs = (mark_at - from_at).as_secs_f32();
                if secs > 0. {
                    let mbit = (now_bytes - from_bytes) as f32 * 8. / 1_000_000. / secs;
                    with_report(run, |r| r.samples.push(mbit));
                    seen.push(mbit);
                }
            }
            // Done early once the speed holds: from 4 seconds on, when its last 2 seconds stay within a tenth of their
            // average (a line that starts fast and then slows keeps changing, so it runs the whole 8).
            if start.elapsed() >= Duration::from_secs(4) && seen.len() >= 8 {
                let last = &seen[seen.len() - 8..];
                let (lo, hi) = last.iter().fold((f32::MAX, 0f32), |(lo, hi), &v| (lo.min(v), hi.max(v)));
                let avg = last.iter().sum::<f32>() / 8.;
                if avg > 0. && hi - lo <= avg * 0.1 {
                    break;
                }
            }
        }
        over.store(true, Ordering::SeqCst);
        let (end_bytes, end_at) = (total.load(Ordering::SeqCst), Instant::now());
        let opened = readers.into_iter().filter_map(|r| r.join().ok()).filter(|&ok| ok).count();
        let loaded = loaded.and_then(|t| t.join().ok()).unwrap_or_default();
        (opened, end_bytes, end_at, after_ramp, loaded)
    });
    let (opened, bytes_all, end_at, after_ramp, loaded) = opened;
    if opened == 0 || bytes_all == 0 {
        return (None, loaded);
    }
    let (bytes, secs) = match after_ramp {
        Some((b, at)) if end_at - at > Duration::from_millis(300) => (bytes_all - b, (end_at - at).as_secs_f32()),
        _ => (bytes_all, (end_at - start).as_secs_f32()),
    };
    ((secs > 0.).then(|| bytes as f32 * 8. / 1_000_000. / secs), loaded)
}

// ───────────────────────── the connection ─────────────────────────

/// The adapter Windows sends `to` by: a VPN's (a tunnel, a virtual adapter a VPN names), a phone's (mobile broadband,
/// or a connection Windows counts by the megabyte), or a plain one.
/// Also the adapter's index, when Windows names one.
fn link_kind(to: Ipv4Addr) -> (Link, Option<u32>) {
    use windows_sys::Win32::NetworkManagement::IpHelper::GetBestInterface;
    let mut index = 0u32;
    // SAFETY: plain out-parameters.
    if unsafe { GetBestInterface(u32::from_ne_bytes(to.octets()), &mut index) } != 0 {
        return (if metered() { Link::Mobile } else { Link::Plain }, None);
    }
    (adapter_kind(index), Some(index))
}

/// The adapter's name as Windows shows it, and its DNS servers.
fn adapter_info(index: u32) -> Option<(String, Vec<std::net::IpAddr>)> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH};
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6};
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_UNICAST;
    let mut size = 16 * 1024u32;
    // SAFETY: Windows fills a buffer of the size it asks for (u64s, for the rows' alignment); the list is read while
    // the buffer lives, each address by the family it says.
    unsafe {
        let mut buf: Vec<u64> = Vec::new();
        for _ in 0..3 {
            buf = vec![0u64; size as usize / 8 + 1];
            match GetAdaptersAddresses(AF_UNSPEC as u32, flags, std::ptr::null(), buf.as_mut_ptr().cast(), &mut size) {
                0 => break,
                111 => continue,
                _ => return None,
            }
        }
        let mut a = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !a.is_null() {
            if (*a).Anonymous1.Anonymous.IfIndex == index {
                let name_ptr = (*a).FriendlyName;
                let name = if name_ptr.is_null() {
                    String::new()
                } else {
                    let len = (0..).take_while(|&i| *name_ptr.add(i) != 0).count();
                    String::from_utf16_lossy(std::slice::from_raw_parts(name_ptr, len))
                };
                let mut dns = Vec::new();
                let mut d = (*a).FirstDnsServerAddress;
                while !d.is_null() {
                    let sa = (*d).Address.lpSockaddr;
                    if !sa.is_null() {
                        match (*sa).sa_family {
                            AF_INET => {
                                let v4 = &*(sa as *const SOCKADDR_IN);
                                dns.push(std::net::IpAddr::V4(Ipv4Addr::from(u32::from_be(v4.sin_addr.S_un.S_addr))));
                            }
                            AF_INET6 => {
                                let v6 = &*(sa as *const SOCKADDR_IN6);
                                let ip = std::net::Ipv6Addr::from(v6.sin6_addr.u.Byte);
                                // (Windows' stand-in servers fec0:0:0:ffff::1-3 on an adapter with no IPv6 DNS.)
                                if ip.segments()[0] != 0xfec0 {
                                    dns.push(std::net::IpAddr::V6(ip));
                                }
                            }
                            _ => {}
                        }
                    }
                    d = (*d).Next;
                }
                return Some((name, dns));
            }
            a = (*a).Next;
        }
        None
    }
}

/// The adapter's public IPv6 address (in 2000::/3), if it has one.
fn global_v6(index: u32) -> Option<std::net::Ipv6Addr> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH};
    use windows_sys::Win32::Networking::WinSock::{AF_INET6, SOCKADDR_IN6};
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 16 * 1024u32;
    // SAFETY: as in adapter_info.
    unsafe {
        let mut buf: Vec<u64> = Vec::new();
        for _ in 0..3 {
            buf = vec![0u64; size as usize / 8 + 1];
            match GetAdaptersAddresses(AF_INET6 as u32, flags, std::ptr::null(), buf.as_mut_ptr().cast(), &mut size) {
                0 => break,
                111 => continue,
                _ => return None,
            }
        }
        let mut a = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !a.is_null() {
            if (*a).Anonymous1.Anonymous.IfIndex == index {
                let mut u = (*a).FirstUnicastAddress;
                while !u.is_null() {
                    let sa = (*u).Address.lpSockaddr;
                    if !sa.is_null() && (*sa).sa_family == AF_INET6 {
                        let ip = std::net::Ipv6Addr::from((*(sa as *const SOCKADDR_IN6)).sin6_addr.u.Byte);
                        if ip.segments()[0] & 0xe000 == 0x2000 {
                            return Some(ip);
                        }
                    }
                    u = (*u).Next;
                }
                return None;
            }
            a = (*a).Next;
        }
        None
    }
}

/// A DNS question for `name`'s IPv4 address (RFC 1035), with id `id`.
fn dns_question(id: u16, name: &str) -> Vec<u8> {
    let mut q = Vec::with_capacity(32);
    q.extend_from_slice(&id.to_be_bytes());
    q.extend_from_slice(&[0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.split('.') {
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    q.extend_from_slice(&[0, 0, 1, 0, 1]);
    q
}

/// The IPv4 addresses in an answer to question `id`; None when it isn't one.
fn dns_addresses(b: &[u8], id: u16) -> Option<Vec<Ipv4Addr>> {
    if b.len() < 12 || b[0..2] != id.to_be_bytes() || b[2] & 0x80 == 0 {
        return None;
    }
    let (qd, an) = (u16::from_be_bytes([b[4], b[5]]), u16::from_be_bytes([b[6], b[7]]));
    let mut i = 12;
    let skip_name = |mut i: usize| -> Option<usize> {
        loop {
            let len = *b.get(i)? as usize;
            if len == 0 {
                return Some(i + 1);
            }
            if len & 0xC0 == 0xC0 {
                return Some(i + 2);
            }
            i += 1 + len;
        }
    };
    for _ in 0..qd {
        i = skip_name(i)? + 4;
    }
    let mut out = Vec::new();
    for _ in 0..an {
        i = skip_name(i)?;
        let head = b.get(i..i + 10)?;
        let (kind, len) = (u16::from_be_bytes([head[0], head[1]]), u16::from_be_bytes([head[8], head[9]]) as usize);
        let data = b.get(i + 10..i + 10 + len)?;
        if kind == 1 && len == 4 {
            out.push(Ipv4Addr::new(data[0], data[1], data[2], data[3]));
        }
        i += 10 + len;
    }
    Some(out)
}

/// The names the game itself looks up to sign in, join and load (each answered by Viettel's DNS while it blocks the
/// website), then the website's.
const GAME_NAMES: [&str; 4] = ["gamejoin.roblox.com", "apis.roblox.com", "clientsettings.roblox.com", "assetdelivery.roblox.com"];
const WEB_NAME: &str = "www.roblox.com";

/// Asks `server` for the game's names and the website's, all at once: the middle time of the game's answers, whether one
/// of the game's names gets an address that leads nowhere (it blocks Roblox), and whether only the website's does.
fn dns_check(server: std::net::IpAddr) -> (Option<f32>, bool, bool) {
    let bind = if server.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
    let Ok(sock) = std::net::UdpSocket::bind(bind) else { return (None, false, false) };
    if sock.connect((server, 53)).is_err() || sock.set_read_timeout(Some(Duration::from_millis(200))).is_err() {
        return (None, false, false);
    }
    let names: Vec<&str> = GAME_NAMES.iter().copied().chain([WEB_NAME]).collect();
    let tag = run_tag() as u16;
    let ids: Vec<u16> = (0..names.len() as u16).map(|n| tag.wrapping_add(n)).collect();
    let sent = Instant::now();
    for (name, &id) in names.iter().zip(&ids) {
        let _ = sock.send(&dns_question(id, name));
    }
    // The answers: (time in ms, it leads nowhere), by name.
    let mut got: Vec<Option<(f32, bool)>> = vec![None; names.len()];
    let mut buf = [0u8; 1500];
    while sent.elapsed() < Duration::from_secs(2) && got.iter().any(Option::is_none) {
        let Ok(len) = sock.recv(&mut buf) else { continue };
        for (i, &id) in ids.iter().enumerate() {
            if let Some(addrs) = dns_addresses(&buf[..len], id) {
                let nowhere = !addrs.is_empty() && addrs.iter().all(|a| a.is_unspecified() || a.is_loopback() || a.is_private() || a.is_link_local());
                got[i].get_or_insert((sent.elapsed().as_secs_f32() * 1000., nowhere));
            }
        }
    }
    let game = &got[..GAME_NAMES.len()];
    let times: Vec<f32> = game.iter().flatten().map(|g| g.0).collect();
    let blocks = game.iter().flatten().any(|g| g.1);
    let web_only = !blocks && got[GAME_NAMES.len()].is_some_and(|g| g.1);
    (middle(&times), blocks, web_only)
}

/// Whether the internet answers over IPv6: a connection to Cloudflare's or Google's public DNS on port 443.
fn ipv6_works() -> bool {
    ["[2606:4700:4700::1111]:443", "[2001:4860:4860::8888]:443"]
        .iter()
        .filter_map(|a| a.parse::<std::net::SocketAddr>().ok())
        .any(|a| std::net::TcpStream::connect_timeout(&a, Duration::from_secs(3)).is_ok())
}

/// The adapter's description and name, lower case ("wireguard tunnel protonvpn").
fn adapter_words(index: u32) -> Option<String> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
    // SAFETY: a zeroed row with its index set, as GetIfEntry2 asks.
    let mut row: MIB_IF_ROW2 = unsafe { std::mem::zeroed() };
    row.InterfaceIndex = index;
    if unsafe { GetIfEntry2(&mut row) } != 0 {
        return None;
    }
    let words = |w: &[u16]| String::from_utf16_lossy(&w[..w.iter().position(|&c| c == 0).unwrap_or(w.len())]).to_lowercase();
    Some(format!("{} {}", words(&row.Description), words(&row.Alias)))
}

/// VPN makers by the words their adapters or networks carry, and their names. Only makers: a network's owner that is
/// none of these (a hosting firm a VPN rents from, as M247) names no VPN.
const VPN_BRANDS: [(&[&str], &str); 22] = [
    (&["proton"], "Proton VPN"),
    (&["nordlynx", "nordvpn", "nord security"], "NordVPN"),
    (&["expressvpn", "express vpn"], "ExpressVPN"),
    (&["surfshark"], "Surfshark"),
    (&["windscribe"], "Windscribe"),
    (&["mullvad"], "Mullvad VPN"),
    (&["cloudflarewarp", "cloudflare warp"], "Cloudflare WARP"),
    (&["tailscale"], "Tailscale"),
    (&["zerotier"], "ZeroTier"),
    (&["cyberghost"], "CyberGhost"),
    (&["private internet access", "privateinternetaccess"], "Private Internet Access"),
    (&["ipvanish"], "IPVanish"),
    (&["hotspot shield", "hotspotshield"], "Hotspot Shield"),
    (&["hide.me", "hideme"], "hide.me"),
    (&["radmin"], "Radmin VPN"),
    (&["hamachi"], "Hamachi"),
    (&["psiphon"], "Psiphon"),
    (&["softether"], "SoftEther VPN"),
    (&["forti"], "FortiClient"),
    (&["anyconnect", "cisco secure client"], "Cisco Secure Client"),
    (&["globalprotect", "palo alto"], "GlobalProtect"),
    (&["openvpn"], "OpenVPN"),
];

/// The running program of the VPN maker named `name` (as VPN_BRANDS names it): a process whose program's name carries
/// one of its words, its window app before its services ("ProtonVPN.Client.exe" before
/// "ProtonVPN.WireGuardService.exe", which runs as the system and can't be read anyway).
fn vpn_app(name: &str) -> Option<String> {
    let keys: Vec<String> = VPN_BRANDS.iter().find(|(_, n)| *n == name)?.0.iter().map(|k| k.replace(' ', "")).collect();
    let mut found: Vec<String> = running_programs()
        .into_iter()
        .filter(|path| {
            let file = std::path::Path::new(path).file_name().map(|f| f.to_string_lossy().to_lowercase().replace(' ', "")).unwrap_or_default();
            keys.iter().any(|k| file.contains(k.as_str()))
        })
        .collect();
    let backstage = |p: &String| ["service", "daemon", "helper", "update", "launcher", "tray"].iter().any(|w| p.to_lowercase().contains(w));
    found.sort_by_key(backstage);
    found.into_iter().next()
}

/// The programs of the running processes this user can read.
#[cfg(windows)]
fn running_programs() -> Vec<String> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        },
    };
    let mut out = Vec::new();
    // SAFETY: a process snapshot walked with a sized entry and closed after; each process opened only to read its path.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, e.th32ProcessID);
            if !process.is_null() {
                let mut buffer = [0u16; 1024];
                let mut size = buffer.len() as u32;
                if QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) != 0 {
                    out.push(String::from_utf16_lossy(&buffer[..size as usize]));
                }
                CloseHandle(process);
            }
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

#[cfg(not(windows))]
fn running_programs() -> Vec<String> {
    Vec::new()
}

/// The VPN maker these words name (an adapter's description and name, or a network's owner), if any.
fn vpn_brand(words: &str) -> Option<String> {
    VPN_BRANDS.iter().find(|(keys, _)| keys.iter().any(|k| words.contains(k))).map(|(_, name)| name.to_string())
}

/// What the adapter with this index is: a VPN's, a phone's, or a plain one.
fn adapter_kind(index: u32) -> Link {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
    // SAFETY: a zeroed row with its index set, as GetIfEntry2 asks.
    let mut row: MIB_IF_ROW2 = unsafe { std::mem::zeroed() };
    row.InterfaceIndex = index;
    if unsafe { GetIfEntry2(&mut row) } != 0 {
        return if metered() { Link::Mobile } else { Link::Plain };
    }
    let named = adapter_words(index).unwrap_or_default();
    const VPN_NAMES: [&str; 14] = ["vpn", "wireguard", "wintun", "tap-windows", "tap adapter", "openvpn", "proton", "nordlynx", "tailscale", "zerotier", "cloudflare warp", "fortinet", "anyconnect", "softether"];
    // (A tunnel or PPP adapter, or a virtual one: Hyper-V's switches are virtual too and aren't VPNs.)
    let tunnel = matches!(row.Type, 23 | 131) || row.TunnelType != 0 || (row.Type == 53 && !named.contains("hyper-v"));
    // A phone lent by USB or Bluetooth shows as a cable-like adapter of its own.
    const PHONE_NAMES: [&str; 6] = ["remote ndis", "rndis", "apple mobile device ethernet", "iphone", "android", "bluetooth"];
    // PPPoE dialled on the PC (its WAN Miniport) is the provider's line itself, not a VPN, though Windows types it PPP.
    let dialled = named.contains("pppoe") || named.contains("broadband connection") || named.contains("băng thông rộng");
    if !dialled && (VPN_NAMES.iter().any(|n| named.contains(n)) || tunnel) {
        return Link::Vpn;
    }
    if matches!(row.Type, 243 | 244) || PHONE_NAMES.iter().any(|n| named.contains(n)) || metered() {
        return Link::Mobile;
    }
    Link::Plain
}

/// The adapter is Wi-Fi (802.11) by Windows' word on its type or medium.
fn is_wifi(index: u32) -> bool {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
    // SAFETY: a zeroed row with its index set, as GetIfEntry2 asks.
    let mut row: MIB_IF_ROW2 = unsafe { std::mem::zeroed() };
    row.InterfaceIndex = index;
    if unsafe { GetIfEntry2(&mut row) } != 0 {
        return false;
    }
    // (IF_TYPE_IEEE80211 71; NdisPhysicalMediumWirelessLan 1, NdisPhysicalMediumNative802_11 9.)
    row.Type == 71 || row.PhysicalMediumType == 9 || row.PhysicalMediumType == 1
}

/// The router the PC's own adapter sends to (see `home_route`).
fn home_gateway() -> Option<Ipv4Addr> {
    home_route().map(|r| r.1)
}

/// The PC's own adapter under a VPN (see `home_route`).
fn home_gateway_index() -> Option<u32> {
    home_route().map(|r| r.0)
}

/// The PC's own adapter and the router it sends to: the default route of an adapter that isn't a VPN's (a VPN adds its
/// own routes over it, and keeps the adapter's to reach its server), the one Windows prefers.
fn home_route() -> Option<(u32, Ipv4Addr)> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIpForwardTable2, MIB_IPFORWARD_TABLE2};
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    let mut table: *mut MIB_IPFORWARD_TABLE2 = std::ptr::null_mut();
    // SAFETY: Windows fills the table; it is read in its bounds and freed with FreeMibTable.
    unsafe {
        if GetIpForwardTable2(AF_INET, &mut table) != 0 || table.is_null() {
            return None;
        }
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
        let best = rows
            .iter()
            .filter(|r| r.DestinationPrefix.PrefixLength == 0)
            .filter_map(|r| Some((r.Metric.saturating_add(interface_metric(r.InterfaceIndex)?), r.InterfaceIndex, Ipv4Addr::from(u32::from_be(r.NextHop.Ipv4.sin_addr.S_un.S_addr)))))
            .filter(|(_, _, hop)| !hop.is_unspecified())
            .filter(|&(_, index, _)| adapter_kind(index) != Link::Vpn)
            .min_by_key(|&(metric, _, _)| metric)
            .map(|(_, index, hop)| (index, hop));
        FreeMibTable(table.cast());
        best
    }
}

/// The adapter's own metric, which Windows adds to a route's to pick among them; None for one that isn't connected (its
/// route stays in the table) or can't be read.
fn interface_metric(index: u32) -> Option<u32> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetIpInterfaceEntry, MIB_IPINTERFACE_ROW};
    use windows_sys::Win32::Networking::WinSock::AF_INET;
    // SAFETY: a zeroed row with its family and index set, as GetIpInterfaceEntry asks.
    let mut row: MIB_IPINTERFACE_ROW = unsafe { std::mem::zeroed() };
    row.Family = AF_INET;
    row.InterfaceIndex = index;
    if unsafe { GetIpInterfaceEntry(&mut row) } != 0 || !row.Connected {
        return None;
    }
    Some(row.Metric)
}

/// Windows counts the internet connection by the megabyte (a phone's hotspot it knows, mobile data).
fn metered() -> bool {
    use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else { return false };
    let Ok(cost) = profile.GetConnectionCost() else { return false };
    cost.NetworkCostType().is_ok_and(|t| t == NetworkCostType::Fixed || t == NetworkCostType::Variable) || cost.Roaming().unwrap_or(false)
}

// ───────────────────────── the way there ─────────────────────────

const IP_SUCCESS: u32 = 0;
const IP_TTL_EXPIRED_TRANSIT: u32 = 11013;
const MAX_HOPS: u8 = 20;

/// One ICMP echo to `to` that may live `ttl` hops: who answered, and after how many milliseconds.
fn probe(to: Ipv4Addr, ttl: u8, timeout_ms: u32) -> Option<(Ipv4Addr, u32, bool)> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{ICMP_ECHO_REPLY, IP_OPTION_INFORMATION, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho};
    // SAFETY: the handle is closed below; the reply buffer is big enough for one reply and its data, as IcmpSendEcho asks.
    unsafe {
        let h = IcmpCreateFile();
        if h.is_null() || h as isize == -1 {
            return None;
        }
        let data = [0x42u8; 32];
        let opts = IP_OPTION_INFORMATION { Ttl: ttl, Tos: 0, Flags: 0, OptionsSize: 0, OptionsData: std::ptr::null_mut() };
        let mut reply = vec![0u8; std::mem::size_of::<ICMP_ECHO_REPLY>() + data.len() + 64];
        let n = IcmpSendEcho(h, u32::from_ne_bytes(to.octets()), data.as_ptr().cast(), data.len() as u16, &opts, reply.as_mut_ptr().cast(), reply.len() as u32, timeout_ms);
        IcmpCloseHandle(h);
        if n == 0 {
            return None;
        }
        let r = &*(reply.as_ptr() as *const ICMP_ECHO_REPLY);
        let from = Ipv4Addr::from(r.Address.to_ne_bytes());
        match r.Status {
            IP_SUCCESS => Some((from, r.RoundTripTime, true)),
            IP_TTL_EXPIRED_TRANSIT => Some((from, r.RoundTripTime, false)),
            _ => None,
        }
    }
}

/// Every hop count probed at once, three tries each (the quickest kept); the hops that answered, nearest first, cut at
/// the target if it answered.
fn trace(to: Ipv4Addr, stop: &AtomicBool) -> Vec<Hop> {
    let found: Vec<_> = crate::threads::scope(|s| {
        (1..=MAX_HOPS)
        .map(|ttl| {
            s.spawn(move || {
                let mut best: Option<(Ipv4Addr, u32, bool)> = None;
                for _ in 0..3 {
                    if let Some(got) = probe(to, ttl, 1200) {
                        if best.is_none_or(|b| got.1 < b.1) {
                            best = Some(got);
                        }
                    }
                }
                best.map(|b| (ttl, b))
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .filter_map(|t| t.join().ok().flatten())
        .collect()
    });
    if stop.load(Ordering::SeqCst) {
        return Vec::new();
    }
    let mut hops = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (ttl, (ip, ms, reached)) in found {
        // (A hop that shows up twice, a router answering for a few counts, is kept once, nearest.)
        if seen.insert(ip) {
            hops.push(Hop { ttl, ip, ms: ms.max(if ttl == 1 { 0 } else { 1 }), private: is_private(ip), org: String::new(), country: String::new(), city: String::new(), asn: 0 });
        }
        if reached {
            break;
        }
    }
    // Times along a way only grow; a quicker reply further on (another path's) is lifted to the one before it.
    for i in 1..hops.len() {
        if hops[i].ms < hops[i - 1].ms {
            hops[i].ms = hops[i - 1].ms;
        }
    }
    hops
}

// ───────────────────────── UDP: loss, ping, jitter ─────────────────────────
//
// As Cloudflare's speed test (github.com/cloudflare/speedtest): loss from 100 UDP packets sent in batches of 10 every
// 10 ms to a server that answers each one, ping as the middle of pings sent one after another, jitter as the average
// change from one to the next, and the ping again while the download fills the line. Cloudflare sends its packets
// through its TURN relay; a STUN server answers a lone packet with no sign-in. Games run over UDP too, so this is the
// loss a game sees, where a router's pings are answered at a slow rate only (a VPN's router lost 21 of 100 pings sent
// 50 ms apart while Cloudflare's and Google's STUN servers answered all 100 UDP packets sent at once, on the same line).

/// The servers asked, in turn: Cloudflare's, then Google's.
const ECHO_SERVERS: [&str; 2] = ["stun.cloudflare.com:3478", "stun.l.google.com:19302"];
const LOSS_PACKETS: u32 = 100;
const LOSS_BATCH: u32 = 10;
const LOSS_GAP: Duration = Duration::from_millis(10);
/// How long to wait for late answers after the last packet.
const LOSS_WAIT: Duration = Duration::from_secs(3);
/// The gap between pings while the download runs.
const LOADED_GAP: Duration = Duration::from_millis(400);
const MAGIC: u32 = 0x2112_A442;

/// The first echo server that answers a ping, by its IPv4 address.
fn echo_server() -> Option<std::net::SocketAddr> {
    use std::net::ToSocketAddrs;
    ECHO_SERVERS.iter().find_map(|host| {
        let to = host.to_socket_addrs().ok()?.find(|a| a.is_ipv4())?;
        let answered = !udp_pings(to, 3, Duration::ZERO, &AtomicBool::new(false)).is_empty();
        answered.then_some(to)
    })
}

/// A STUN binding request (RFC 5389): 20 bytes, its id carrying the packet's number.
fn stun_request(tag: u32, n: u32) -> [u8; 20] {
    let mut b = [0u8; 20];
    b[0..2].copy_from_slice(&1u16.to_be_bytes());
    b[4..8].copy_from_slice(&MAGIC.to_be_bytes());
    b[8..12].copy_from_slice(&tag.to_be_bytes());
    b[16..20].copy_from_slice(&n.to_be_bytes());
    b
}

/// The number in a STUN answer to one of this run's requests.
fn stun_answer(b: &[u8], tag: u32) -> Option<u32> {
    (b.len() >= 20 && b[0..2] == [0x01, 0x01] && b[4..8] == MAGIC.to_be_bytes() && b[8..12] == tag.to_be_bytes()).then(|| u32::from_be_bytes([b[16], b[17], b[18], b[19]]))
}

fn udp_socket(to: std::net::SocketAddr) -> Option<std::net::UdpSocket> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect(to).ok()?;
    Some(sock)
}

/// A tag for this run's packets, so an answer to an earlier run's is never counted.
fn run_tag() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(Instant::now().elapsed().as_nanos());
    h.finish() as u32
}

/// Lost out of 100: LOSS_PACKETS packets in batches, answers counted until LOSS_WAIT after the last one goes quiet.
/// None when none came back.
fn udp_loss(to: std::net::SocketAddr) -> Option<u32> {
    let sock = udp_socket(to)?;
    sock.set_read_timeout(Some(Duration::from_millis(2))).ok()?;
    let tag = run_tag();
    let mut got = vec![false; LOSS_PACKETS as usize];
    let mut buf = [0u8; 576];
    let mut read = |got: &mut Vec<bool>| {
        if let Ok(n) = sock.recv(&mut buf) {
            if let Some(i) = stun_answer(&buf[..n], tag).filter(|&i| i < LOSS_PACKETS) {
                got[i as usize] = true;
                return true;
            }
        }
        false
    };
    let mut n = 0;
    while n < LOSS_PACKETS {
        for _ in 0..LOSS_BATCH.min(LOSS_PACKETS - n) {
            let _ = sock.send(&stun_request(tag, n));
            n += 1;
        }
        let until = Instant::now() + LOSS_GAP;
        while Instant::now() < until {
            read(&mut got);
        }
    }
    let mut quiet_since = Instant::now();
    while quiet_since.elapsed() < LOSS_WAIT && got.iter().any(|g| !g) {
        if read(&mut got) {
            quiet_since = Instant::now();
        }
    }
    let answered = got.iter().filter(|&&g| g).count() as u32;
    (answered > 0).then(|| (LOSS_PACKETS - answered) * 100 / LOSS_PACKETS)
}

/// Up to `count` pings one after another, `gap` apart, until `over`: the times of those answered, in ms (a ping not
/// answered within a second is left out).
fn udp_pings(to: std::net::SocketAddr, count: u32, gap: Duration, over: &AtomicBool) -> Vec<f32> {
    let Some(sock) = udp_socket(to) else { return Vec::new() };
    let tag = run_tag();
    let mut times = Vec::new();
    let mut buf = [0u8; 576];
    for n in 0..count {
        if over.load(Ordering::SeqCst) {
            break;
        }
        let sent = Instant::now();
        if sock.send(&stun_request(tag, n)).is_err() {
            break;
        }
        while let Some(left) = Duration::from_secs(1).checked_sub(sent.elapsed()).filter(|d| !d.is_zero()) {
            let _ = sock.set_read_timeout(Some(left));
            match sock.recv(&mut buf) {
                Ok(len) if stun_answer(&buf[..len], tag) == Some(n) => {
                    times.push(sent.elapsed().as_secs_f32() * 1000.);
                    break;
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        if let Some(rest) = gap.checked_sub(sent.elapsed()) {
            std::thread::sleep(rest);
        }
    }
    times
}

/// The middle value (Cloudflare's "latency" is the median of its pings).
fn middle(times: &[f32]) -> Option<f32> {
    let mut t = times.to_vec();
    t.sort_by(|a, b| a.total_cmp(b));
    match t.len() {
        0 => None,
        n if n % 2 == 1 => Some(t[n / 2]),
        n => Some((t[n / 2 - 1] + t[n / 2]) / 2.),
    }
}

/// The average change from one ping to the next, in the order sent; None with fewer than two.
fn jitter(times: &[f32]) -> Option<f32> {
    (times.len() >= 2).then(|| times.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / (times.len() - 1) as f32)
}

// ───────────────────────── the home router ─────────────────────────

/// How many pings measure lost packets and jitter, and how far apart. A router answers pings sent to it at a slow
/// rate only: the same router (a VPN's, four hops out) lost 21 of 100 pings sent 50 ms apart, 4 of 40 at 250 ms and 1
/// of 30 one a second, so a quick burst counts as lost what the router merely didn't answer. One a second, as Windows'
/// own ping sends them.
const PINGS: u32 = 15;
const PING_GAP: Duration = Duration::from_millis(1000);

/// PINGS pings of the home router PING_GAP apart: lost out of 100 (the Wi-Fi's own losses, which the UDP loss above
/// can't tell from the rest of the way).
fn series(to: Ipv4Addr) -> u32 {
    // First 20 pings 50 ms apart, a second in all: a router that answers every one lost none (the owner's answered 40 of
    // 40 at 20 ms apart). Only when some go unanswered is it asked again at Windows' pace, since that may be a router
    // that answers quick pings at a slow rate only.
    let mut quick_lost = 0;
    for i in 0..20 {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(50));
        }
        if !matches!(probe(to, 64, 900), Some((_, _, true))) {
            quick_lost += 1;
        }
    }
    if quick_lost == 0 {
        return 0;
    }
    let mut lost = 0;
    for i in 0..PINGS {
        if i > 0 {
            std::thread::sleep(PING_GAP);
        }
        if !matches!(probe(to, 64, 900), Some((_, _, true))) {
            lost += 1;
        }
    }
    (lost * 100 + PINGS / 2) / PINGS
}

fn is_private(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1])
}

/// The public hops' network, country and city from ipinfo.io, asked at once (the server menu asks it the same way). A
/// place the reply's time rules out is dropped (the network's name kept): an answer back in `ms` comes from at most
/// ms × 100 km away (light in fibre covers about 200 km a millisecond, there and back), counted from where the world
/// sees this PC, with room for the PC being elsewhere in its country. IP-to-place lists often name where a range is registered,
/// not where it is: a VPN's server 56 ms from Vietnam was put in London, 9,000 km off.
/// `home`: where the world sees this PC (see `me`).
fn place(mut hops: Vec<Hop>, home: Option<(f64, f64)>) -> Vec<Hop> {
    let found: Vec<(usize, Option<Found>)> = crate::threads::scope(|s| {
        let asks: Vec<_> = hops.iter().enumerate().filter(|(_, h)| !h.private).map(|(i, h)| (i, h.ip)).map(|(i, ip)| (i, s.spawn(move || ipinfo(ip)))).collect();
        asks.into_iter().map(|(i, t)| (i, t.join().ok().flatten())).collect()
    });
    for (i, got) in found {
        if let Some(f) = got {
            hops[i].org = f.org;
            hops[i].asn = f.asn;
            let possible = match (home, f.at) {
                (Some(h), Some(at)) => km_between(h, at) <= hops[i].ms as f64 * KM_PER_MS + COUNTRY_ROOM_KM,
                _ => true,
            };
            if possible {
                hops[i].country = f.country;
                hops[i].city = f.city;
            }
        }
    }
    hops
}

/// How far an answer can come from per millisecond of its round trip (light in fibre, there and back).
const KM_PER_MS: f64 = 100.0;
/// Room for the PC standing away from where its address is placed (an address is placed by its network, not by the house).
const COUNTRY_ROOM_KM: f64 = 1500.0;

struct Found {
    org: String,
    asn: u32,
    country: String,
    city: String,
    /// Latitude and longitude, as ipinfo.io places it.
    at: Option<(f64, f64)>,
}

/// ipinfo.io's "org": "AS7552 Viettel Group" → (7552, "Viettel Group"); no number → (0, the words).
pub(crate) fn split_org(org: &str) -> (u32, String) {
    match org.split_once(' ') {
        Some((a, rest)) if a.starts_with("AS") => (a[2..].parse().unwrap_or(0), rest.to_string()),
        _ => (0, org.to_string()),
    }
}

fn ipinfo(ip: Ipv4Addr) -> Option<Found> {
    let v: serde_json::Value = agent().get(&format!("https://ipinfo.io/{ip}/json")).call().ok()?.into_string().ok().and_then(|t| serde_json::from_str(&t).ok())?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let (asn, org) = split_org(&s("org"));
    let at = s("loc").split_once(',').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
    Some(Found { org, asn, country: s("country"), city: s("city"), at })
}

/// This PC's public IPv4 address as ipinfo.io sees it, whose it is, and where (through a VPN, the VPN's way out, which
/// the trace's later hops are measured past). Not Windows' region for the place: a PC in Vietnam set to the United
/// States is common.
fn me() -> Option<(Public, Option<(f64, f64)>)> {
    let v: serde_json::Value = agent().get("https://ipinfo.io/json").call().ok()?.into_string().ok().and_then(|t| serde_json::from_str(&t).ok())?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let (asn, org) = split_org(&s("org"));
    let at = s("loc").split_once(',').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
    Some((Public { ip: s("ip"), org, asn, city: s("city"), country: s("country") }, at))
}

/// The time to set up a TCP connection to `to`:`port` (its answer to the first packet), the middle of 5 started 0.2 s
/// apart, each waiting up to 2 s on its own (one after another, a server that never answers took 11 s).
fn tcp_time(to: Ipv4Addr, port: u16) -> Option<f32> {
    let addr = std::net::SocketAddr::from((to, port));
    let times: Vec<f32> = crate::threads::scope(|s| {
        let tries: Vec<_> = (0..5u64)
            .map(|i| {
                s.spawn(move || {
                    std::thread::sleep(Duration::from_millis(200 * i));
                    let t = Instant::now();
                    std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(2)).ok().map(|_| t.elapsed().as_secs_f32() * 1000.)
                })
            })
            .collect();
        tries.into_iter().filter_map(|t| t.join().ok().flatten()).collect()
    });
    middle(&times)
}

/// Great-circle distance in km.
fn km_between(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la1, lo1, la2, lo2) = (a.0.to_radians(), a.1.to_radians(), b.0.to_radians(), b.1.to_radians());
    let h = ((la2 - la1) / 2.).sin().powi(2) + la1.cos() * la2.cos() * ((lo2 - lo1) / 2.).sin().powi(2);
    2. * 6371. * h.sqrt().asin()
}

// ───────────────────────── Roblox's logs ─────────────────────────

/// A game join read from Roblox's log: when (seconds since 1970), the place, and the seconds it took to reach the
/// server.
#[derive(Clone, Debug, PartialEq)]
pub struct Join {
    pub at: i64,
    pub place: i64,
    pub secs: f32,
    pub server: Option<Ipv4Addr>,
}

/// Roblox's log folders: the usual client's, the Microsoft Store edition's, Roblox VNG's (BLOXKEEP_ROBLOX_LOGS: a
/// shot's made-up ones).
fn log_dirs() -> Vec<std::path::PathBuf> {
    if let Ok(d) = std::env::var("BLOXKEEP_ROBLOX_LOGS")
        && !d.is_empty()
    {
        return vec![d.into()];
    }
    let local = bk_base::data_folder::local_app_data();
    ["Roblox", "RobloxPCGDK", "RobloxPCVNG"].iter().map(|n| local.join(n).join("logs")).collect()
}

/// The newest joins first, from the newest 25 logs.
pub fn recent_joins(most: usize) -> Vec<Join> {
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf)> = log_dirs()
        .iter()
        .flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".log"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    let mut joins = Vec::new();
    for (_, path) in files.into_iter().take(25) {
        let Ok(bytes) = std::fs::read(&path) else { continue };
        joins.extend(joins_in(&String::from_utf8_lossy(&bytes)));
        if joins.len() >= most * 3 {
            break;
        }
    }
    joins.sort_by(|a, b| b.at.cmp(&a.at));
    joins.truncate(most);
    joins
}

/// The joins in one log: each "! Joining game" with the "Connection accepted from" after it.
fn joins_in(text: &str) -> Vec<Join> {
    let mut out = Vec::new();
    let mut open: Option<(f64, i64, Option<Ipv4Addr>)> = None;
    for line in text.lines() {
        if let Some(at) = line.find("! Joining game '") {
            let Some(t) = stamp(line) else { continue };
            let place = line[at..].split(" place ").nth(1).and_then(|r| r.split_whitespace().next()).and_then(|p| p.parse().ok()).unwrap_or(0);
            open = Some((t, place, None));
        } else if let Some(at) = line.find("UDMUX Address = ") {
            if let Some(o) = open.as_mut() {
                o.2 = line[at + 16..].split(|c: char| c == ',' || c.is_whitespace()).next().and_then(|a| a.parse().ok());
            }
        } else if line.contains("Connection accepted from")
            && let Some((t0, place, server)) = open.take()
            && let Some(t) = stamp(line)
            && t >= t0
            && place > 0
        {
            out.push(Join { at: t0 as i64, place, secs: (t - t0) as f32, server });
        }
    }
    out
}

/// A log line's time: "2026-12-17T15:45:11.123Z,…" in seconds since 1970.
fn stamp(line: &str) -> Option<f64> {
    let s = line.get(..23)?;
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se, ms) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?, n(20..23)?);
    let days = crate::time::days_from_civil(y, mo, d);
    Some((days * 86400 + h * 3600 + mi * 60 + se) as f64 + ms as f64 / 1000.)
}

/// The server of the newest join (Roblox's game servers: traced to, so the way measured is the way games go).
fn last_server() -> Option<Ipv4Addr> {
    recent_joins(5).into_iter().find_map(|j| j.server)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stun_answers_are_matched_to_their_run() {
        let ask = stun_request(7, 42);
        assert_eq!(&ask[0..2], &[0, 1]);
        let mut answer = ask.to_vec();
        answer[0..2].copy_from_slice(&[1, 1]);
        answer.extend_from_slice(&[0; 12]);
        assert_eq!(stun_answer(&answer, 7), Some(42));
        assert_eq!(stun_answer(&answer, 8), None, "another run's answer");
        assert_eq!(stun_answer(&ask, 7), None, "a request is no answer");
    }

    #[test]
    fn a_vpn_is_named_by_its_maker_only() {
        assert_eq!(vpn_brand("wireguard tunnel protonvpn").as_deref(), Some("Proton VPN"));
        assert_eq!(vpn_brand("as208172 proton ag").as_deref(), Some("Proton VPN"));
        assert_eq!(vpn_brand("nordlynx tunnel nordlynx").as_deref(), Some("NordVPN"));
        assert_eq!(vpn_brand("as9009 m247 europe srl"), None, "a hosting firm names no VPN");
        assert_eq!(vpn_brand("wireguard tunnel wg0"), None);
    }

    #[test]
    fn a_dns_answer_is_read() {
        let q = dns_question(0x1234, "www.roblox.com");
        let mut a = q.clone();
        a[2] = 0x81;
        a[7] = 1;
        // One answer: a pointer to the question's name, type A, class IN, a TTL, four bytes.
        a.extend_from_slice(&[0xC0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 128, 116, 54, 3]);
        assert_eq!(dns_addresses(&a, 0x1234), Some(vec![Ipv4Addr::new(128, 116, 54, 3)]));
        assert_eq!(dns_addresses(&a, 0x1235), None, "another question's answer");
        assert_eq!(dns_addresses(&q, 0x1234), None, "a question is no answer");
    }

    #[test]
    fn ping_is_the_middle_and_jitter_the_average_change() {
        assert_eq!(middle(&[60., 58., 90., 57.]), Some(59.));
        assert_eq!(middle(&[3.]), Some(3.));
        assert_eq!(middle(&[]), None);
        assert_eq!(jitter(&[10., 12., 11.]), Some(1.5));
        assert_eq!(jitter(&[10.]), None);
    }

    /// The real servers, on this PC's line: `cargo test ... live_udp -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_link() {
        let (link, index) = link_kind(Ipv4Addr::new(128, 116, 50, 33));
        let own = if link == Link::Vpn { home_gateway_index() } else { index };
        println!("link {link:?} index {index:?} own {own:?} wifi {:?} words {:?}", own.map(is_wifi), own.and_then(adapter_words));
        println!("connect test {:?}  roblox tcp {:?}  me {:?}", connect_test(), tcp_time(Ipv4Addr::new(128, 116, 54, 33), 443), me().map(|m| (m.0.org, m.0.city)));
        println!("v6 address {:?}", own.and_then(global_v6));
    }

    #[test]
    #[ignore]
    fn live_udp() {
        let to = echo_server().expect("an echo server answers");
        let pings = udp_pings(to, 20, Duration::from_millis(25), &AtomicBool::new(false));
        let (_, index) = link_kind(Ipv4Addr::new(128, 116, 50, 33));
        let (adapter, dns) = index.and_then(adapter_info).unwrap_or_default();
        println!("adapter {adapter:?}, dns {dns:?}, lookup {:?}, ipv6 {}", dns.first().map(|&d| dns_check(d)), ipv6_works());
        println!("{to}: loss {:?} %, ping {:?}, jitter {:?}, {} answered", udp_loss(to), middle(&pings), jitter(&pings), pings.len());
    }

    #[test]
    fn a_place_the_time_rules_out() {
        let (vietnam, london, singapore) = ((16.17, 107.83), (51.51, -0.13), (1.29, 103.85));
        let fits = |at, ms: f64| km_between(vietnam, at) <= ms * KM_PER_MS + COUNTRY_ROOM_KM;
        assert!(!fits(london, 56.), "{}", km_between(vietnam, london));
        assert!(fits(singapore, 56.));
        assert!(fits(london, 200.));
    }

    #[test]
    fn a_join_is_read_from_its_lines() {
        let log = "2026-12-17T15:45:02.100Z,1.0,a,6 [FLog::Output] ! Joining game 'abc' place 2753915549 at 10.0.0.2\n\
                   2026-12-17T15:45:02.200Z,1.0,a,6 [FLog::Network] UDMUX Address = 128.116.50.33, Port = 55012 | RCC Server Address = 10.1.1.1\n\
                   2026-12-17T15:45:02.368Z,1.0,a,6 [FLog::Network] Connection accepted from 128.116.50.33|55012\n";
        let j = joins_in(log);
        assert_eq!(j.len(), 1);
        assert_eq!(j[0].place, 2753915549);
        assert!((j[0].secs - 0.268).abs() < 0.002);
        assert_eq!(j[0].server, Some(Ipv4Addr::new(128, 116, 50, 33)));
    }
}
