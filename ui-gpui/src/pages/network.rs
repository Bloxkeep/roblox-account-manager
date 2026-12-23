// Statistics › Network: is the network good enough for Roblox, and where it is slow (net_check.rs measures). Three
// blocks: the verdict with the ping and a button, the speed as it went beside it; the way to Roblox as stops along a
// line (each leg's added milliseconds, a slow leg red); the recent game joins from Roblox's logs with the seconds each
// took to reach the server.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gpui_kit::{prelude::*, *};

use crate::net_check::{self, Hop, Join, Link, Report, Run, Step};
use crate::{kit::*, shell::Root, theme::*};

/// Roblox's own words on the speed it needs (Roblox Support, "Roblox system requirements").
const NEED_MBIT: f32 = 8.;
const JOINS: usize = 6;

#[cfg_attr(not(feature = "shot"), derive(Default))]
pub struct Data {
    run: Option<Arc<Run>>,
    started: Option<Instant>,
    report: Option<Report>,
    /// When the shown report was made (seconds since 1970).
    at: Option<i64>,
    joins: Option<Vec<Join>>,
    joins_asked: Option<Instant>,
    /// When the shown report came in: the way's legs are drawn in from then.
    came: Option<Instant>,
    /// How far the speed line is drawn, kept from frame to frame.
    line: Rc<RefCell<LineMotion>>,
    /// The checking bar as last painted: how full, and the step it moves in and since when.
    bar: Rc<RefCell<(f32, Option<(Step, u32, Instant)>)>>,
    /// The PC's IPv4/IPv6 addresses are shown (hidden until the eye beside them is clicked: pictures of the page get shared).
    show_ip: bool,
}

/// The speed line as last painted: how many of its points are drawn (a fraction: the newest is drawn in as it comes), its
/// height scale and its width in points, each easing to what the samples ask.
#[derive(Default)]
struct LineMotion {
    drawn: f32,
    scale: f32,
    slots: f32,
    at: Option<Instant>,
}

#[cfg(feature = "shot")]
impl Default for Data {
    /// BLOXKEEP_SHOT_NET=<case>: a made-up report to shoot (good, wifi, loss, abroad, off, noint, down, blocked, vpn,
    /// mobile; "never" or unset: none yet).
    fn default() -> Self {
        let case = std::env::var("BLOXKEEP_SHOT_NET").unwrap_or_default();
        // "live": a real check on this PC, waited for, and the real joins.
        if case == "live" {
            let (run, began) = (net_check::start(false), Instant::now());
            let mut last = None;
            while !run.done.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(100));
                let step = *run.step.lock().unwrap_or_else(|p| p.into_inner());
                if last != Some(step) {
                    eprintln!("network check: {step:?} at {:.1} s", began.elapsed().as_secs_f32());
                    last = Some(step);
                }
            }
            let rep = run.report.lock().unwrap_or_else(|p| p.into_inner()).clone();
            eprintln!("network check took {:.1} s: {rep:?}", began.elapsed().as_secs_f32());
            return Data { run: None, started: None, report: Some(rep), at: Some(crate::time::now_secs()), joins: None, joins_asked: None, came: None, line: Rc::default(), bar: Rc::default(), show_ip: false };
        }
        let joins = (case != "never").then(|| {
            [(0, 2753915549, 1.67), (-9, 2753915549, 0.27), (-660, 4442272183, 0.28), (-780, 2753915549, 0.58), (-26000, 189707, 0.24), (-34000, 101277003916102, 0.19)]
                .iter()
                .map(|&(d, place, secs)| Join { at: crate::time::now_secs() - 120 + d, place, secs, server: None })
                .collect()
        });
        Data { run: None, started: None, report: shot_report(&case), at: Some(crate::time::now_secs() - 60), joins, joins_asked: Some(Instant::now()), came: None, line: Rc::default(), bar: Rc::default(), show_ip: false }
    }
}

#[cfg(feature = "shot")]
fn shot_report(case: &str) -> Option<Report> {
    use std::net::Ipv4Addr;
    let hop = |ttl: u8, ip: [u8; 4], ms: u32, org: &str, cc: &str, city: &str| {
        let (asn, org) = net_check::split_org(org);
        Hop { ttl, ip: Ipv4Addr::from(ip), ms, private: Ipv4Addr::from(ip).is_private(), org, country: cc.into(), city: city.into(), asn }
    };
    let home = |r: u32, isp: u32, out: u32, far: u32| {
        vec![
            hop(1, [192, 168, 1, 1], r, "", "", ""),
            hop(3, [125, 212, 189, 44], isp, "AS7552 Viettel Group", "VN", "Hanoi"),
            hop(5, [129, 250, 7, 66], out, "AS2914 NTT America, Inc.", "SG", "Singapore"),
            hop(6, [129, 250, 6, 63], far, "AS2914 NTT America, Inc.", "SG", "Singapore"),
        ]
    };
    let rise = |top: f32| (0..30).map(|i| top * (1. - (-(i as f32) / 3.).exp()) * (1. + 0.03 * ((i as f32) / 2.).sin())).collect::<Vec<_>>();
    let base = Report { online: true, internet: true, roblox: true, hops: home(1, 4, 23, 59), router_loss: Some(0), loss: Some(0), ping_ms: Some(58.6), jitter: Some(1.4), loaded_ms: Some(66.2), speed: Some(448.), samples: rise(448.), package_mb: 144, wifi: true, roblox_ms: Some(61.), adapter: "Wi-Fi".into(), dns: vec!["116.97.90.124".parse().unwrap()], dns_ms: Some(12.), dns_web_only: true, public4: Some(net_check::Public { ip: "116.97.90.124".into(), org: "Viettel Group".into(), asn: 7552, city: "Hanoi".into(), country: "VN".into() }), v6: net_check::V6::Works("2402:800:63b5:1::2".into()), ..Report::default() };
    Some(match case {
        "good" => base,
        "wifi" => Report { hops: home(180, 184, 203, 239), speed: Some(3.2), samples: rise(3.2), ..base },
        "loss" => Report { hops: home(4, 7, 26, 61), router_loss: Some(13), loss: Some(9), jitter: Some(24.), speed: Some(212.), samples: rise(212.), ..base },
        "abroad" => Report { hops: home(1, 4, 151, 186), speed: Some(18.), samples: rise(18.), ..base },
        "off" => Report { online: false, internet: false, roblox: false, hops: Vec::new(), loss: None, ping_ms: None, jitter: None, loaded_ms: None, speed: None, samples: Vec::new(), ..base },
        "noint" => Report { internet: false, roblox: false, loss: None, ping_ms: None, jitter: None, loaded_ms: None, hops: home(2, 0, 0, 0).into_iter().take(1).collect(), speed: None, samples: Vec::new(), ..base },
        "down" => Report { roblox: false, speed: None, samples: Vec::new(), ..base },
        "blocked" => Report { web_blocked: true, ..base },
        "moved" => Report { changed: true, wifi: true, ..Report::default() },
        "jitter" => Report { jitter: Some(58.), loss: Some(5), ..base },
        "bloat" => Report { loaded_ms: Some(212.), ..base },
        "vpn" => Report { v6: net_check::V6::VpnOff, public4: Some(net_check::Public { ip: "134.82.74.124".into(), org: "Proton AG".into(), asn: 208172, city: "Singapore".into(), country: "SG".into() }), link: Link::Vpn, vpn_name: Some("Proton VPN".into()), hops: vec![hop(1, [10, 2, 0, 1], 55, "", "", ""), hop(2, [134, 82, 74, 124], 55, "AS208172 Proton AG", "SG", "Singapore"), hop(4, [79, 127, 194, 50], 56, "", "", "")], router_loss: None, speed: Some(92.), samples: rise(92.), ..base },
        // The same as "loss" and "noint" on a cable: no Wi-Fi in the words.
        "cable" => Report { wifi: false, adapter: "Ethernet".into(), hops: home(4, 7, 26, 61), router_loss: Some(13), loss: Some(9), jitter: Some(24.), ..base },
        "cablenoint" => Report { wifi: false, adapter: "Ethernet".into(), internet: false, roblox: false, loss: None, ping_ms: None, jitter: None, loaded_ms: None, roblox_ms: None, hops: home(2, 0, 0, 0).into_iter().take(1).collect(), speed: None, samples: Vec::new(), ..base },
        // A hotel's Wi-Fi before its sign-in.
        "portal" => Report { internet: false, roblox: false, portal: true, loss: None, ping_ms: None, jitter: None, loaded_ms: None, roblox_ms: None, hops: home(2, 0, 0, 0).into_iter().take(1).collect(), speed: None, samples: Vec::new(), public4: None, v6: net_check::V6::NoAddress, ..base },
        // PPPoE dialled on the PC: no router, the provider's first.
        "pppoe" => Report { wifi: false, adapter: "Viettel PPPoE".into(), hops: home(1, 4, 23, 59).into_iter().skip(1).collect(), v6: net_check::V6::NoAddress, ..base },
        // A phone lent by USB.
        "usb" => Report { link: Link::Mobile, wifi: false, adapter: "Remote NDIS based Internet Sharing Device".into(), hops: home(31, 38, 52, 72), speed: None, samples: Vec::new(), speed_skipped: true, v6: net_check::V6::NoRoute, ..base },
        "mobile" => Report { link: Link::Mobile, hops: home(31, 38, 52, 72), speed: None, samples: Vec::new(), speed_skipped: true, ..base },
        _ => return None,
    })
}

/// The joins when the tab opens (again after a minute), read off the UI thread.
pub fn want(r: &mut Root, cx: &mut Context<Root>) {
    if r.stats.net.joins_asked.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
        return;
    }
    r.stats.net.joins_asked = Some(Instant::now());
    let job = cx.background_spawn(async move { net_check::recent_joins(JOINS) });
    crate::ask::answer(job, cx, |r, joins, cx| {
        if let Some(link) = r.link.clone() {
            for j in &joins {
                if !r.games.details.contains_key(&j.place) {
                    crate::pages::games::want_details(r, &link, j.place, cx);
                }
            }
        }
        r.stats.net.joins = Some(joins);
        cx.notify();
    });
}

fn start(r: &mut Root, speed_anyway: bool, cx: &mut Context<Root>) {
    if r.stats.net.run.is_some() {
        return;
    }
    let run = net_check::start(speed_anyway);
    r.stats.net.run = Some(run.clone());
    r.stats.net.started = Some(Instant::now());
    r.stats.net.joins_asked = None;
    *r.stats.net.line.borrow_mut() = LineMotion::default();
    *r.stats.net.bar.borrow_mut() = (0., None);
    // The page follows the check a few times a second until it ends.
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(Duration::from_millis(200)).await;
            let done = run.done.load(Ordering::SeqCst);
            let gone = this
                .update(cx, |r, cx| {
                    if done {
                        let rep = run.report.lock().unwrap_or_else(|p| p.into_inner()).clone();
                        if !run.stop.load(Ordering::SeqCst) {
                            r.stats.net.report = Some(rep);
                            r.stats.net.at = Some(crate::time::now_secs());
                            r.stats.net.came = Some(Instant::now());
                        }
                        r.stats.net.run = None;
                        want(r, cx);
                    }
                    cx.notify();
                })
                .is_err();
            if done || gone {
                break;
            }
        }
    })
    .detach();
}

fn stop(r: &mut Root, cx: &mut Context<Root>) {
    if let Some(run) = r.stats.net.run.take() {
        run.stop.store(true, Ordering::SeqCst);
        run.abort.store(true, Ordering::SeqCst);
    }
    cx.notify();
}

// ───────────────────────── what a report says ─────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Good,
    Warn,
    Bad,
    Plain,
}

impl Kind {
    fn tone(self) -> Hsla {
        match self {
            Kind::Good => c(OK),
            Kind::Warn => c(WARN),
            Kind::Bad => c(BAD),
            Kind::Plain => c(MUTED),
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Kind::Good => "check",
            Kind::Warn => "alert",
            Kind::Bad => "x",
            Kind::Plain => "activity",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Leg {
    Good,
    Warn,
    Bad,
    /// Broken here: nothing answered past it.
    Cut,
    /// Not reached.
    Grey,
    /// Can't be measured (a game server doesn't answer pings).
    Unknown,
    /// Inside a VPN's tunnel.
    Tunnel,
    /// Being measured now.
    Measuring,
}

impl Leg {
    fn tone(self) -> Hsla {
        match self {
            Leg::Good | Leg::Tunnel => c(OK),
            Leg::Warn | Leg::Measuring => c(WARN),
            Leg::Bad | Leg::Cut => c(BAD),
            Leg::Grey | Leg::Unknown => c(LINE),
        }
    }
}

/// Where a stop stands on the way.
#[derive(Clone, Copy, PartialEq)]
enum Spot {
    Pc,
    Router,
    Isp,
    Abroad,
    Far,
    Vpn,
    Roblox,
}

struct Stop {
    spot: Spot,
    name: String,
    ms: Option<u32>,
    /// The network it stands in (0: unknown): its logo is the stop's picture.
    asn: u32,
    /// The country it stands in (empty: unknown or this PC's own): its flag sits on the picture's corner.
    cc: String,
}

struct Way {
    stops: Vec<Stop>,
    legs: Vec<(Leg, String)>,
    /// Roblox's stop: reached (green), not answering (red), not reached (grey).
    end: Leg,
}

struct Verdict {
    kind: Kind,
    title: String,
    line: String,
    chip: Option<(String, &'static str)>,
    note: Option<(String, &'static str)>,
    /// Roblox's status page under the note.
    status_link: bool,
}

/// A network's name made short: "Viettel Group" → "Viettel", "FPT Telecom Company" → "FPT Telecom".
fn short_org(org: &str) -> String {
    const PLAIN: [&str; 12] = ["group", "corporation", "corp", "corp.", "jsc", "inc", "inc.", "llc", "ltd", "ltd.", "company", "limited"];
    let mut words: Vec<&str> = org.split_whitespace().skip_while(|w| w.len() > 2 && w.starts_with("AS") && w[2..].chars().all(|c| c.is_ascii_digit())).collect();
    while words.len() > 1 && words.last().is_some_and(|w| PLAIN.contains(&w.to_lowercase().trim_end_matches(',')) || w.ends_with(',')) {
        words.pop();
    }
    let s = words.join(" ");
    if s.chars().count() > 22 { s.chars().take(20).collect::<String>() + "…" } else { s }
}

fn place_name(h: &Hop) -> String {
    if !h.city.is_empty() {
        return h.city.clone();
    }
    crate::countries::name(&h.country, crate::lang::cur().code == "vi").map(str::to_string).unwrap_or_else(|| h.country.clone())
}

/// The stops of a measured way: the PC, the router, the provider's last hop, the first hop abroad, the last that
/// answered, then Roblox.
fn way_of(root: &Root, rep: &Report) -> Way {
    let hops = &rep.hops;
    let pc = || Stop { spot: Spot::Pc, name: root.tr("nw.pc"), ms: Some(0), asn: 0, cc: String::new() };
    let roblox = || Stop { spot: Spot::Roblox, name: "Roblox".into(), ms: rep.roblox_ms.map(|m| m.round() as u32), asn: 0, cc: String::new() };
    if rep.link == Link::Vpn {
        // The VPN's server is the tunnel's other end, the first hop; where it stands is where its own network leaves to
        // the internet, the first public hop (a VPN's "country" may be a name only: one sold as Cambodia answered from
        // Singapore). The last router that answers, past it, is a stop of its own.
        let mut stops = vec![pc()];
        let mut legs = Vec::new();
        if let Some(server) = hops.first() {
            let exit = hops.iter().find(|h| !h.private);
            let placed = exit.map(place_name).filter(|n| !n.is_empty());
            // (The flag only where the place was kept: one the reply's time ruled out names no country.)
            let vpn_cc = exit.filter(|h| !h.city.is_empty() || !h.country.is_empty()).map(|h| h.country.clone()).unwrap_or_default();
            let name = match placed {
                Some(p) => format!("{}, {p}", root.tr("nw.vpnserver")),
                None => root.tr("nw.vpnserver"),
            };
            stops.push(Stop { spot: Spot::Vpn, name, ms: Some(server.ms), asn: 0, cc: vpn_cc });
            legs.push((Leg::Tunnel, format!("+{} ms", server.ms)));
            if let Some(last) = hops.last().filter(|l| !l.private && l.ttl > server.ttl && exit.is_some_and(|e| e.ip != l.ip)) {
                let name = Some(place_name(last)).filter(|n| !n.is_empty()).unwrap_or_else(|| short_org(&last.org));
                // (Nothing known of it, no place and no network's name: left out rather than shown blank.)
                if !name.is_empty() {
                    let add = last.ms.saturating_sub(server.ms);
                    stops.push(Stop { spot: Spot::Far, name, ms: Some(last.ms), asn: last.asn, cc: last.country.clone() });
                    legs.push((if add >= 100 { Leg::Bad } else { Leg::Good }, format!("+{add} ms")));
                }
            }
        }
        let before = stops.last().and_then(|s| s.ms).unwrap_or(0);
        stops.push(roblox());
        legs.push(roblox_leg(root, rep, before));
        return Way { stops, legs, end: Leg::Good };
    }
    let mut stops = vec![pc()];
    let mut rest = hops.as_slice();
    if let Some(h) = hops.first().filter(|h| h.ttl == 1 && h.private) {
        stops.push(Stop { spot: Spot::Router, name: root.tr(&if rep.link == Link::Mobile { "nw.phone".to_string() } else { wired("nw.router", rep.wifi) }), ms: Some(h.ms), asn: 0, cc: String::new() });
        rest = &hops[1..];
    }
    let first_public = rest.iter().find(|h| !h.private);
    let home = first_public.map(|h| h.country.clone()).unwrap_or_default();
    let org = first_public.map(|h| h.org.clone()).unwrap_or_default();
    // The provider's last hop: still at home, on the provider's network (or inside it, unnamed).
    let isp = rest.iter().rposition(|h| h.private || (h.country == home && (h.org == org || h.org.is_empty())));
    let abroad = rest.iter().position(|h| !h.private && !h.country.is_empty() && !home.is_empty() && h.country != home);
    let last = rest.len().checked_sub(1);
    if let Some(i) = isp.filter(|&i| Some(i) != last || abroad.is_none()) {
        let name = if org.is_empty() { root.tr("nw.isp") } else { short_org(&org) };
        stops.push(Stop { spot: Spot::Isp, name, ms: Some(rest[i].ms), asn: first_public.map_or(0, |h| h.asn), cc: home.clone() });
    }
    if let Some(a) = abroad.filter(|&a| Some(a) != last) {
        stops.push(Stop { spot: Spot::Abroad, name: root.tr("nw.abroad"), ms: Some(rest[a].ms), asn: rest[a].asn, cc: rest[a].country.clone() });
    }
    if let Some(l) = last.filter(|&l| Some(l) != isp || abroad.is_some()) {
        let h = &rest[l];
        stops.push(Stop { spot: Spot::Far, name: place_name(h), ms: Some(h.ms), asn: h.asn, cc: h.country.clone() });
    }
    stops.push(roblox());
    let mut legs: Vec<(Leg, String)> = Vec::new();
    for i in 0..stops.len() - 1 {
        let (a, b) = (&stops[i], &stops[i + 1]);
        if b.spot == Spot::Roblox {
            legs.push(roblox_leg(root, rep, a.ms.unwrap_or(0)));
            continue;
        }
        let Some(bm) = b.ms else {
            legs.push((Leg::Unknown, root.tr("nw.cant")));
            continue;
        };
        let add = bm.saturating_sub(a.ms.unwrap_or(0));
        let lossy = b.spot == Spot::Router && rep.router_loss.is_some_and(|l| l >= 3);
        // (A phone's hotspot adds 20-40 ms by itself: only a lossy one is marked.)
        let slow_router = b.spot == Spot::Router && add >= 30 && rep.link != Link::Mobile;
        let leg = if add >= 100 { Leg::Bad } else if lossy || slow_router { Leg::Warn } else { Leg::Good };
        let label = if lossy { root.tr("nw.drop").replace("{0}", &rep.router_loss.unwrap_or(0).to_string()) } else { format!("+{add} ms") };
        legs.push((leg, label));
    }
    Way { stops, legs, end: Leg::Good }
}

/// The last leg, to Roblox's game server: what its connections took past the stop before (`before` ms), or that it
/// didn't answer.
fn roblox_leg(root: &Root, rep: &Report, before: u32) -> (Leg, String) {
    match rep.roblox_ms {
        Some(ms) => {
            let add = (ms.round() as u32).saturating_sub(before);
            (if add >= 100 { Leg::Bad } else { Leg::Good }, format!("+{add} ms"))
        }
        None => (Leg::Unknown, root.tr("nw.rbx.silent")),
    }
}

/// Words that name Wi-Fi (the router, its losses) for a PC Windows says is on Wi-Fi; else `key`.any, which names no
/// medium (a cable, PPPoE, an adapter Windows doesn't name).
fn wired(key: &str, wifi: bool) -> String {
    if wifi { key.to_string() } else { format!("{key}.any") }
}

/// The way with nothing measured: the usual stops, grey; `cut` legs answered up to (then a break), `measuring` the leg
/// under way.
fn bare_way(root: &Root, reached: usize, cut: bool, measuring: bool, wifi: bool) -> Way {
    let spots = [(Spot::Pc, root.tr("nw.pc")), (Spot::Router, root.tr(wired("nw.router", wifi).as_str())), (Spot::Isp, root.tr("nw.isp")), (Spot::Roblox, "Roblox".to_string())];
    let stops = spots.into_iter().enumerate().map(|(i, (spot, name))| Stop { spot, name, ms: (i == 0).then_some(0), asn: 0, cc: String::new() }).collect::<Vec<_>>();
    let legs = (0..stops.len() - 1)
        .map(|i| {
            if i < reached {
                (Leg::Good, String::new())
            } else if i == reached && cut {
                (Leg::Cut, root.tr("nw.lost"))
            } else if measuring {
                (Leg::Measuring, root.tr("nw.measuring"))
            } else {
                (Leg::Grey, String::new())
            }
        })
        .collect();
    Way { stops, legs, end: Leg::Grey }
}

fn verdict(root: &Root, rep: &Report) -> (Verdict, Way) {
    let v = |kind, title: &str, line: String| Verdict { kind, title: root.tr(title), line, chip: None, note: None, status_link: false };
    let has_router = rep.hops.first().is_some_and(|h| h.ttl == 1 && h.private);
    if rep.changed {
        return (v(Kind::Warn, "nw.moved.title", root.tr("nw.moved.line")), bare_way(root, 0, false, false, rep.wifi));
    }
    if !rep.online && rep.hops.is_empty() {
        return (v(Kind::Bad, "nw.off.title", root.tr("nw.off.line")), bare_way(root, 0, true, false, rep.wifi));
    }
    if rep.portal && !rep.roblox {
        return (v(Kind::Bad, "nw.portal.title", root.tr("nw.portal.line")), bare_way(root, usize::from(has_router), true, false, rep.wifi));
    }
    if !rep.internet && !rep.roblox {
        let mut way = bare_way(root, usize::from(has_router), true, false, rep.wifi);
        if let (true, Some(h)) = (has_router, rep.hops.first()) {
            way.stops[1].ms = Some(h.ms);
            way.legs[0].1 = format!("+{} ms", h.ms);
        }
        return (v(Kind::Bad, "nw.noint.title", root.tr(&wired("nw.noint.line", rep.wifi))), way);
    }
    let mut way = way_of(root, rep);
    if !rep.roblox {
        if let Some(l) = way.legs.last_mut() {
            *l = (Leg::Cut, root.tr("nw.noreply"));
        }
        way.end = Leg::Bad;
        let mut out = v(Kind::Bad, "nw.down.title", root.tr("nw.down.line"));
        out.note = Some((root.tr("nw.down.status"), "external"));
        out.status_link = true;
        return (out, way);
    }
    let ping = rep.ping().unwrap_or(0);
    let slow = rep.speed.is_some_and(|s| s < 4.);
    // The leg that adds the most, when it is a slow one.
    let worst = way.legs.iter().enumerate().filter(|(_, (l, _))| *l == Leg::Bad).map(|(i, _)| i).max_by_key(|&i| way.stops[i + 1].ms.unwrap_or(0).saturating_sub(way.stops[i].ms.unwrap_or(0)));
    let where_slow = worst.map(|i| match way.stops[i + 1].spot {
        Spot::Router if !rep.wifi => "nw.where.router.any",
        Spot::Router => "nw.where.router",
        Spot::Isp => "nw.where.isp",
        Spot::Abroad => "nw.where.abroad",
        _ => "nw.where.far",
    });
    // The Wi-Fi is blamed only when real traffic is lost too: a router may skip pings while passing games' packets.
    let loss = rep.router_loss.filter(|&l| l >= 3 && rep.loss.is_none_or(|u| u >= 1));
    // Thresholds as Cloudflare's speed test scores a connection for games: packet loss from 5 % costs it, a ping that
    // rises 100 ms or more under load counts against it.
    let rise = rep.loaded_ms.zip(rep.ping_ms).map(|(l, p)| (l - p).max(0.).round() as u32);
    let mut out = if slow || ping >= 200 {
        v(Kind::Bad, "nw.weak.title", root.tr(where_slow.unwrap_or(if slow { "nw.where.speed" } else { "nw.where.far" })))
    } else if let Some(w) = where_slow {
        v(Kind::Warn, "nw.slow.title", root.tr(w))
    } else if let Some(l) = loss {
        v(Kind::Warn, if rep.wifi { "nw.flaky.title" } else { "nw.flaky.title.any" }, root.tr(&wired("nw.loss", rep.wifi)).replace("{0}", &l.to_string()))
    } else if let Some(l) = rep.loss.filter(|&l| l >= 5) {
        v(Kind::Warn, "nw.unsteady.title", root.tr("nw.farloss.line").replace("{0}", &l.to_string()))
    } else if rep.jitter.is_some_and(|j| j >= 40.) {
        v(Kind::Warn, "nw.unsteady.title", root.tr("nw.jitter.line"))
    } else if let Some(r) = rise.filter(|&r| r >= 100) {
        v(Kind::Warn, "nw.unsteady.title", root.tr("nw.bloat.line").replace("{0}", &r.to_string()))
    } else if ping >= 120 {
        v(Kind::Warn, "nw.slow.title", root.tr("nw.where.far"))
    } else {
        v(Kind::Good, "nw.ok.title", root.tr("nw.ok.line"))
    };
    if rep.dns_blocks && out.kind != Kind::Bad {
        out = v(Kind::Warn, "nw.dnsblock.title", root.tr("nw.dnsblock.line"));
    } else if out.kind == Kind::Good && rep.web_blocked {
        out = v(Kind::Warn, "nw.blocked.title", root.tr("nw.blocked.line"));
        out.chip = Some((root.tr("nw.blocked.chip"), "shield"));
    }
    match rep.link {
        Link::Vpn => {
            if out.kind == Kind::Good {
                out.line = root.tr("nw.vpn.line");
            }
            out.chip = Some((rep.vpn_name.clone().unwrap_or_else(|| "VPN".into()), "lock"));
        }
        Link::Mobile if rep.speed_skipped && out.kind == Kind::Good => {
            out = v(Kind::Plain, "nw.mobile.title", root.tr("nw.mobile.line").replace("{0}", &rep.package_mb.to_string()));
        }
        _ => {}
    }
    (out, way)
}

// ───────────────────────── the page ─────────────────────────

pub fn page(root: &Root, w: f32, cx: &mut Context<Root>) -> Div {
    let st = &root.stats.net;
    let run = st.run.clone();
    let shown = run.as_ref().map(|r| r.report.lock().unwrap_or_else(|p| p.into_inner()).clone());
    let rep = st.report.as_ref();
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(hero(root, w, run.as_deref(), shown.as_ref(), cx))
        .child(path_card(root, w, run.as_deref(), rep, cx))
        .when_some(rep.filter(|_| run.is_none()), |d, rep| d.child(conn_card(root, rep, cx)))
        .child(joins_card(root, w, cx))
}

fn card() -> Div {
    surface().p(px(24.)).flex().flex_col().gap(px(16.))
}

fn hero(root: &Root, w: f32, run: Option<&Run>, live: Option<&Report>, cx: &mut Context<Root>) -> Div {
    let st = &root.stats.net;
    let rep = st.report.as_ref();
    let stack = w < 860.;
    let left = match (run, rep) {
        (Some(run), _) => checking(root, run, cx),
        (None, Some(rep)) => verdict_side(root, rep, cx),
        (None, None) => {
            let v = Verdict { kind: Kind::Plain, title: root.tr("nw.never.title"), line: root.tr("nw.never.line"), chip: None, note: None, status_link: false };
            verdict_block(&v, None, root.tr("nw.check"), false, None, None, cx)
        }
    };
    // The speed: as it goes while measuring, else the last report's.
    let speed_from = live.filter(|r| !r.samples.is_empty()).or(rep);
    let skipped = rep.is_some_and(|r| r.speed_skipped) && run.is_none();
    let measuring = run.is_some_and(|r| *r.step.lock().unwrap_or_else(|p| p.into_inner()) == Step::Speed);
    let speed_w = if stack { w - 48. } else { (w - 48. - 24.) * 0.58 };
    surface()
        .p(px(24.))
        .flex()
        .when(stack, |d| d.flex_col())
        .gap(px(24.))
        .child(div().flex_1().min_w_0().child(left))
        .child(speed_panel(root, speed_w, speed_from, measuring, skipped))
}

fn verdict_side(root: &Root, rep: &Report, cx: &mut Context<Root>) -> Div {
    let (v, _) = verdict(root, rep);
    let at = root.stats.net.at.map(|t| root.tr("nw.at").replace("{0}", &clock(t)));
    let mobile_skip = rep.speed_skipped;
    let label = root.tr(if mobile_skip { "nw.mobile.run" } else { "nw.again" });
    let under = if mobile_skip { Some(root.tr("nw.mobile.free")) } else { at };
    let ping = rep.ping().map(|p| (p, if p >= 200 { c(BAD) } else if p >= 120 { c(WARN) } else { c(TEXT) }));
    let jitter = rep.jitter.map(|j| (ms_text(j), "ms", if j >= 40. { c(WARN) } else { c(TEXT) }));
    // The UDP loss (what a game loses), else the router's when UDP got no answer. Marked as Cloudflare scores it for
    // games: from 1 % it costs, from 5 % it counts against, from 25 % it is bad.
    let lost = rep.loss.or(rep.router_loss).map(|l| (format!("{l}"), "%", if l >= 25 { c(BAD) } else if l >= 5 { c(WARN) } else { c(TEXT) }));
    let busy = rep.loaded_ms.map(|l| {
        let up = rep.ping_ms.is_some_and(|p| l - p >= 100.);
        (format!("{}", l.round() as u32), "ms", if up { c(WARN) } else { c(TEXT) })
    });
    let mut extra = vec![(root.tr("nw.jitter"), jitter), (root.tr("nw.lossfig"), lost)];
    if busy.is_some() {
        extra.push((root.tr("nw.loaded"), busy));
    }
    let vpn_pic = rep.vpn_app.as_deref().and_then(|p| crate::launcher_icons::icon_in(p, 0, 32));
    // No way out (offline, no internet, a sign-in page): the figures would be the router's alone, read as the game's.
    let figures = (rep.internet || rep.roblox).then_some((ping, extra));
    verdict_block(&v, figures, label, mobile_skip, under, vpn_pic, cx)
}

/// A time in ms as the page shows it: one decimal under 10 ms (0.4), whole above.
fn ms_text(ms: f32) -> String {
    if ms < 9.95 { crate::lang::cur().decimal(&format!("{ms:.1}")) } else { format!("{}", ms.round() as u32) }
}

/// The verdict: its mark and title (a chip after it), the line under, the ping, the button and when.
type Figures = (Option<(u32, Hsla)>, Vec<(String, Option<(String, &'static str, Hsla)>)>);

/// The ground of a tile within a card: a tint of the words' colour, so it shows on a white card too.
fn tile_ground() -> Hsla {
    c(TEXT).opacity(0.045)
}

/// One figure in its own tile, the tiles side by side and of one width: its name small on top (as the Connection
/// card's), then the number big and its unit.
fn figure(name: String, value: Option<(String, &'static str, Hsla)>) -> Div {
    let (num, unit, ink) = value.unwrap_or(("–".into(), "", c(DIM)));
    div()
        .flex_1()
        // (Wide enough for its name whole: the tiles wrap two by two rather than cut it.)
        .min_w(px(104.))
        .flex()
        .flex_col()
        .gap(px(4.))
        .px(px(14.))
        .py(px(12.))
        .rounded(px(R_L))
        .bg(tile_ground())
        .child(div().text_size(px(T_S)).line_height(px(16.)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(name))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(4.))
                .child(div().text_size(px(T_STAGE)).line_height(px(34.)).font_weight(FontWeight::BOLD).text_color(ink).child(num))
                .when(!unit.is_empty(), |d| d.child(div().text_size(px(T_M)).text_color(c(MUTED)).child(unit))),
        )
}

/// `vpn_pic`: the VPN app's icon, for the VPN chip.
fn verdict_block(v: &Verdict, ping: Option<Figures>, label: String, speed_anyway: bool, under: Option<String>, vpn_pic: Option<Arc<RenderImage>>, cx: &mut Context<Root>) -> Div {
    let tone = v.kind.tone();
    let mark_ink = if v.kind == Kind::Plain { c(TEXT) } else { c(INK) };
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(14.))
                .child(div().flex_none().size(px(40.)).rounded_full().bg(if v.kind == Kind::Plain { c(TEXT).opacity(0.1) } else { tone }).flex().items_center().justify_center().child(icon(v.kind.icon(), 20., mark_ink)))
                // (Whole, on two lines when it is long: a cut verdict says nothing.)
                .child(div().flex_1().min_w_0().text_size(px(T_STAGE)).line_height(px(40.)).font_weight(FontWeight::BOLD).child(v.title.clone()))
                .when_some(v.chip.clone(), |d, (text, ic)| d.child(chip(text, ic, if ic == "lock" { vpn_pic.clone() } else { None }))),
        )
        .child(div().text_size(px(T_SEC)).text_color(c(MUTED)).child(v.line.clone()))
        .when_some(ping, |d, (p, extra)| {
            d.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(10.))
                    .child(figure("Ping".into(), p.map(|p| (p.0.to_string(), "ms", p.1))))
                    .children(extra.into_iter().map(|(name, value)| figure(name, value))),
            )
        })
        .child(
            div()
                .pt(px(4.))
                .flex()
                .items_center()
                .gap(px(16.))
                .child(Button::new("net-run", label).icon("refresh").primary().on_click(cx.listener(move |r, _, _, cx| start(r, speed_anyway, cx))))
                .when_some(under, |d, t| d.child(div().text_size(px(T_M)).text_color(c(DIM)).child(t))),
        )
        .when_some(v.note.clone(), |d, (text, ic)| {
            let link = v.status_link;
            d.child(
                div()
                    .id("net-note")
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(7.))
                    .rounded(px(R_M))
                    .bg(c(WARN).opacity(0.12))
                    .border_1()
                    .border_color(c(WARN).opacity(0.35))
                    .child(icon(ic, 14., c(WARN)))
                    .child(div().text_size(px(T_M)).text_color(c(TEXT)).child(text))
                    .when(link, |d| d.cursor_pointer().on_click(|_, _, cx| cx.open_url("https://status.roblox.com/"))),
            )
        })
}

/// A chip after the title: its icon (or `pic`, the VPN app's own) and words.
fn chip(text: String, ic: &'static str, pic: Option<Arc<RenderImage>>) -> Div {
    let mark = match pic {
        Some(p) => img(p).size(px(16.)).into_any_element(),
        None => icon(ic, 13., c(TEXT)).into_any_element(),
    };
    div().flex_none().flex().items_center().gap(px(6.)).px(px(10.)).py(px(4.)).rounded_full().border_1().border_color(c(LINE)).bg(c(RAISED)).child(mark).child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(text))
}

fn checking(root: &Root, run: &Run, cx: &mut Context<Root>) -> Div {
    let step = *run.step.lock().unwrap_or_else(|p| p.into_inner());
    let again = run.restarts.load(Ordering::SeqCst);
    let words = match step {
        // (Back at the start after the network changed: waiting for it to settle, then the check again.)
        Step::Connection if again > 0 => "nw.restart",
        Step::Connection => "nw.step.online",
        Step::Roblox => "nw.step.roblox",
        Step::Path => "nw.step.path",
        Step::Speed | Step::Done => "nw.step.speed",
    };
    // Where each step starts on the bar and where it creeps to, and how long it usually takes (the path's pings run
    // 4 s, the speed 4 to 8): the bar moves on at every frame, slowing as it nears the step's end, and goes back only when
    // the check starts over.
    let (from, to, secs) = match step {
        Step::Connection => (0.02, 0.1, 1.),
        Step::Roblox => (0.1, 0.25, 2.),
        Step::Path => (0.25, 0.55, 4.),
        Step::Speed | Step::Done => (0.55, 0.98, 6.),
    };
    let kept = root.stats.net.bar.clone();
    let bar = crate::motion::here(move |b, _, window, _| {
        let now = Instant::now();
        let mut kept = kept.borrow_mut();
        if kept.1.is_some_and(|k| k.1 != again) {
            kept.0 = 0.;
        }
        let since = match kept.1 {
            Some((s, n, at)) if s == step && n == again => now - at,
            _ => {
                kept.1 = Some((step, again, now));
                Duration::ZERO
            }
        };
        let k = 1. - (-since.as_secs_f32() / secs * 2.2).exp();
        // (Eased toward its place, so a step that ends early slides on instead of jumping.)
        let goal = (from + (to - from) * k).max(kept.0);
        let part = kept.0 + (goal - kept.0) * 0.18;
        kept.0 = part;
        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
        crate::motion::fill_round(window, b, h / 2., c(RAISED));
        crate::motion::fill_round(window, Bounds::new(b.origin, size(px((w * part).max(h)), px(h))), h / 2., c(FACE));
        true
    });
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(div().flex().items_center().gap(px(14.)).child(div().flex_none().size(px(40.)).rounded_full().bg(c(RAISED)).flex().items_center().justify_center().child(spinner(20., c(FACE)))).child(div().text_size(px(T_STAGE)).line_height(px(40.)).font_weight(FontWeight::BOLD).child(root.tr("nw.checking"))))
        .child(div().text_size(px(T_SEC)).text_color(c(MUTED)).child(root.tr(words)))
        .child(div().mt(px(6.)).h(px(6.)).w_full().max_w(px(420.)).child(bar.size_full()))
        .child(div().pt(px(4.)).child(Button::new("net-stop", root.tr("nw.stop")).icon("stop").on_click(cx.listener(|r, _, _, cx| stop(r, cx)))))
}

fn speed_panel(root: &Root, w: f32, rep: Option<&Report>, measuring: bool, skipped: bool) -> Div {
    let speed = rep.and_then(|r| r.speed);
    let samples: Vec<f32> = rep.map(|r| r.samples.clone()).unwrap_or_default();
    let shown_speed = speed.or(if measuring { samples.last().copied() } else { None });
    let slow = speed.is_some_and(|s| s < 4.);
    let tone = if slow { c(BAD) } else { c(FACE) };
    let figure = shown_speed.map(|s| if s >= 100. { format!("{s:.0}") } else if s >= 10. { format!("{s:.0}") } else { crate::lang::cur().decimal(&format!("{s:.1}")) });
    let empty = if skipped { root.tr("nw.mobile.skipped") } else if rep.is_some() && !measuring { root.tr("nw.failed") } else { root.tr("nw.unmeasured") };
    div()
        .w(px(w))
        .flex_none()
        .h(px(230.))
        .rounded(px(R_L))
        .bg(c(INSET))
        .overflow_hidden()
        .relative()
        .child(
            div()
                .absolute()
                .top(px(18.))
                .left(px(22.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(root.tr("nw.speed")))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(8.))
                        .child(div().text_size(px(42.)).line_height(px(50.)).font_weight(FontWeight::BOLD).text_color(if figure.is_none() { c(DIM) } else if slow { c(BAD) } else { c(TEXT) }).child(figure.clone().unwrap_or("–".into())))
                        .when(figure.is_some(), |d| d.child(div().pb(px(8.)).text_size(px(T_SEC)).line_height(px(22.)).text_color(c(MUTED)).child("Mbit/s"))),
                ),
        )
        .map(|d| {
            if samples.len() >= 2 {
                d.child(graph(samples, tone, measuring, root.stats.net.line.clone())).child(div().absolute().right(px(18.)).top(px(18.)).child(need_tag(root, slow)))
            } else {
                d.child(div().absolute().left(px(22.)).right(px(22.)).bottom(px(28.)).flex().flex_col().gap(px(10.)).child(div().text_size(px(T_M)).text_color(c(DIM)).child(empty)).child(div().h(px(2.)).w_full().bg(c(LINE))))
            }
        })
}

fn need_tag(root: &Root, slow: bool) -> Div {
    let tone = if slow { c(BAD) } else { c(OK) };
    div().px(px(9.)).py(px(3.)).rounded(px(R_XS)).bg(tone.opacity(0.16)).text_size(px(T_S)).font_weight(FontWeight::BOLD).text_color(tone).child(root.tr("nw.need"))
}

/// Points across the line while the speed is measured: 8 seconds, one every quarter second (net_check's samples). The
/// line grows to the right along them instead of squeezing as each comes.
const SLOTS: f32 = 32.;

/// The speed as it went: a smooth filled line over the lower part, and Roblox's need as a dashed line at its height.
/// Painted anew at every frame while it moves: the newest point is drawn in, the height and width ease to new values.
fn graph(samples: Vec<f32>, tone: Hsla, measuring: bool, kept: Rc<RefCell<LineMotion>>) -> impl IntoElement {
    crate::motion::here(move |b, _, window, _| {
        let (x0, y0, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
        let n = samples.len() as f32;
        let most = samples.iter().copied().fold(NEED_MBIT * 1.6, f32::max) * 1.12;
        let slots = if measuring { n.max(SLOTS) } else { n.max(1.) };
        let mut m = kept.borrow_mut();
        let now = Instant::now();
        let dt = m.at.map_or(0., |t| (now - t).as_secs_f32().min(0.1));
        m.at = Some(now);
        if m.scale <= 0. {
            *m = LineMotion { drawn: if measuring { 0. } else { n }, scale: most, slots, at: Some(now) };
        }
        let ease = |from: f32, to: f32, rate: f32| from + (to - from) * (1. - (-dt * rate).exp());
        // A new point is drawn in over a quarter second (the time to the next), faster when it lags behind.
        m.drawn = (m.drawn + dt * 4. * (1. + (n - m.drawn - 1.).max(0.) * 2.)).min(n);
        m.scale = ease(m.scale, most, 6.);
        m.slots = ease(m.slots, slots, 5.);
        let moving = m.drawn < n - 0.001 || (m.scale - most).abs() > most * 0.002 || (m.slots - slots).abs() > 0.01;
        let (drawn, scale, slots) = (m.drawn, m.scale, m.slots);
        drop(m);

        // The line keeps clear of the bottom edge (its stroke whole, the zero line above the card's rounded foot) and
        // of the right one; the fill reaches the bottom.
        let top = y0 + h * 0.42;
        let foot = y0 + h - 12.;
        let right = w - 4.;
        let y_of = |v: f32| foot - (foot - top) * (v / scale).clamp(0., 1.);
        let x_of = |i: f32| x0 + right * i / slots;
        let mut pts = vec![(x_of(0.), foot)];
        pts.extend(samples.iter().enumerate().map(|(i, &v)| (x_of(i as f32 + 1.), y_of(v))));
        // A smooth curve through the points (Catmull-Rom, its tension a half), cut where the drawing has reached.
        let mut curve: Vec<(f32, f32)> = Vec::new();
        let at = |i: isize| pts[i.clamp(0, pts.len() as isize - 1) as usize];
        const STEPS: usize = 8;
        for i in 0..pts.len().saturating_sub(1) {
            let (p0, p1, p2, p3) = (at(i as isize - 1), at(i as isize), at(i as isize + 1), at(i as isize + 2));
            for k in 0..STEPS {
                let t = k as f32 / STEPS as f32;
                if i as f32 + t > drawn {
                    break;
                }
                let c = |a: f32, b: f32, c: f32, d: f32| 0.5 * ((2. * b) + (-a + c) * t + (2. * a - 5. * b + 4. * c - d) * t * t + (-a + 3. * b - 3. * c + d) * t * t * t);
                // (Kept inside the band: an overshoot below zero would dip under the foot.)
                curve.push((c(p0.0, p1.0, p2.0, p3.0), c(p0.1, p1.1, p2.1, p3.1).min(foot)));
            }
        }
        let tip_i = drawn.floor() as usize;
        if tip_i + 1 < pts.len() {
            let f = drawn - tip_i as f32;
            let (a, b2) = (pts[tip_i], pts[tip_i + 1]);
            curve.push((a.0 + (b2.0 - a.0) * f, a.1 + (b2.1 - a.1) * f));
        } else if let Some(&last) = pts.last() {
            curve.push(last);
        }
        if curve.len() >= 2 {
            let ground = y0 + h;
            let mut area = PathBuilder::fill();
            let mut poly: Vec<_> = curve.iter().map(|&(x, y)| point(px(x), px(y))).collect();
            let end_x = curve.last().map_or(x0, |p| p.0);
            // (Its foot follows the panel's round corners, so the fill doesn't stand square past them.)
            let r = R_L;
            let foot_at = |x: f32| {
                let off = (x0 + r - x).max(x - (x0 + w - r)).clamp(0., r);
                ground - r + (r * r - off * off).max(0.).sqrt()
            };
            poly.push(point(px(end_x), px(foot_at(end_x))));
            for k in (0..=8).rev() {
                let x = x0 + w - r + r * k as f32 / 8.;
                if x < end_x {
                    poly.push(point(px(x), px(foot_at(x))));
                }
            }
            for k in (0..=8).rev() {
                let x = x0 + r * k as f32 / 8.;
                if x < end_x {
                    poly.push(point(px(x), px(foot_at(x))));
                }
            }
            area.add_polygon(&poly, true);
            if let Ok(p) = area.build() {
                window.paint_path(p, tone.opacity(0.16));
            }
            let mut line = PathBuilder::stroke(px(2.5));
            for (i, &(x, y)) in curve.iter().enumerate() {
                if i == 0 { line.move_to(point(px(x), px(y))) } else { line.line_to(point(px(x), px(y))) }
            }
            if let Ok(p) = line.build() {
                window.paint_path(p, tone);
            }
            // The tip while measuring: where the speed is now.
            if measuring {
                let (x, y) = *curve.last().unwrap_or(&(x0, foot));
                window.paint_quad(fill(Bounds::new(point(px(x - 6.), px(y - 6.)), size(px(12.), px(12.))), c(INSET)).corner_radii(px(6.)));
                window.paint_quad(fill(Bounds::new(point(px(x - 4.), px(y - 4.)), size(px(8.), px(8.))), tone).corner_radii(px(4.)));
            }
        }
        let need_y = y_of(NEED_MBIT);
        let need = if samples.last().is_some_and(|&v| v < NEED_MBIT) { c(BAD) } else { c(OK) };
        let mut x = x0 + 4.;
        while x < x0 + w - 4. {
            window.paint_quad(fill(Bounds::new(point(px(x), px(need_y - 1.)), size(px(6.), px(2.))), need.opacity(0.85)).corner_radii(px(1.)));
            x += 12.;
        }
        moving
    })
    .absolute()
    .left_0()
    .top_0()
    .size_full()
}

fn path_card(root: &Root, w: f32, run: Option<&Run>, rep: Option<&Report>, cx: &mut App) -> Div {
    let (way, note) = match (run, rep) {
        (Some(run), _) => {
            let step = *run.step.lock().unwrap_or_else(|p| p.into_inner());
            let wifi = run.report.lock().unwrap_or_else(|p| p.into_inner()).wifi;
            (bare_way(root, 0, false, matches!(step, Step::Path), wifi), None)
        }
        (None, Some(rep)) => {
            let (v, way) = verdict(root, rep);
            let _ = v;
            (way, (rep.link == Link::Vpn).then(|| (root.tr("nw.vpn.note"), "alert")))
        }
        (None, None) => (bare_way(root, 0, false, false, true), None),
    };
    let inner = w - 48.;
    card()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(div().text_size(px(T_SEC)).font_weight(FontWeight::BOLD).child(root.tr("nw.path")))
                .when_some(note, |d, (text, ic)| d.child(div().flex().items_center().gap(px(8.)).px(px(12.)).py(px(6.)).rounded(px(R_M)).bg(c(WARN).opacity(0.12)).border_1().border_color(c(WARN).opacity(0.35)).child(icon(ic, 14., c(WARN))).child(div().text_size(px(T_M)).child(text)))),
        )
        .child(way_line(&way, inner, if run.is_none() { root.stats.net.came } else { None }, rep.filter(|_| run.is_none()).and_then(|r| r.vpn_app.as_deref()), cx))
}

/// Windows' own icon library: its icons for this PC, a networked PC, the internet and a lock.
const WINDOWS_ICONS: &str = r"C:\Windows\System32\imageres.dll";

/// A stop's picture: Windows' own icon for it, the VPN app's icon for its server, Roblox's for Roblox (64 dots, drawn at
/// 34 px). None: drawn as a plain icon (no picture read).
fn stop_picture(spot: Spot, vpn_app: Option<&str>, asn: u32, cx: &mut App) -> Option<Arc<RenderImage>> {
    const SIDE: u32 = 64;
    let windows = |index: i32| crate::launcher_icons::icon_in(WINDOWS_ICONS, index, SIDE);
    match spot {
        Spot::Pc => windows(104),
        Spot::Router => windows(20),
        // The network's own logo, else Windows' globe.
        Spot::Isp | Spot::Abroad | Spot::Far => crate::isp_logos::logo(asn, SIDE, cx).or_else(|| windows(170)),
        Spot::Vpn => vpn_app.and_then(|p| crate::launcher_icons::icon_in(p, 0, SIDE)).or_else(|| windows(170)),
        Spot::Roblox => crate::launcher_icons::roblox(SIDE),
    }
}

/// The stops along a line: each one's block over its dot, its name and time under; each leg's label over it. A report
/// that `came` a moment ago has its legs drawn in from the PC outward, one after another.
fn way_line(way: &Way, w: f32, came: Option<Instant>, vpn_app: Option<&str>, cx: &mut App) -> Div {
    let n = way.stops.len().max(2);
    let pad = 70.;
    let span = (w - 2. * pad).max(100.);
    let x_of = |i: usize| pad + span * i as f32 / (n - 1) as f32;
    let (block_top, line_y) = (6., 98.);
    let mut el = div().relative().w(px(w)).h(px(170.));
    for (i, (leg, label)) in way.legs.iter().enumerate() {
        let (a, b) = (x_of(i), x_of(i + 1));
        let tone = leg.tone();
        el = match leg {
            Leg::Unknown | Leg::Cut | Leg::Measuring => {
                let mut x = a + 12.;
                let mut d = el;
                while x < b - 12. {
                    d = d.child(div().absolute().left(px(x)).top(px(line_y - 2.)).w(px(9.)).h(px(4.)).rounded(px(2.)).bg(tone));
                    x += 17.;
                }
                if *leg == Leg::Cut {
                    d = d.child(div().absolute().left(px((a + b) / 2. - 12.)).top(px(line_y - 12.)).size(px(24.)).rounded_full().bg(c(BAD)).flex().items_center().justify_center().child(icon("x", 13., c(INK))));
                }
                d
            }
            _ => {
                // From dot edge to dot edge, on a faint track: drawn in from its start, a leg every 0.18 s.
                let (from, to) = (a + 11., b - 11.);
                let order = i as f32;
                let sweep = crate::motion::here(move |bx, _, window, _| {
                    let (x, y, w) = (f32::from(bx.origin.x), f32::from(bx.origin.y), f32::from(bx.size.width));
                    crate::motion::fill_round(window, Bounds::new(point(px(x), px(y)), size(px(w), px(4.))), 2., c(TEXT).opacity(0.1));
                    let t = came.map_or(1., |at| ((at.elapsed().as_secs_f32() - order * 0.18) / 0.5).clamp(0., 1.));
                    let k = 1. - (1. - t).powi(3);
                    if k > 0. {
                        crate::motion::fill_round(window, Bounds::new(point(px(x), px(y)), size(px((w * k).max(4.)), px(4.))), 2., tone);
                    }
                    t < 1.
                });
                el.child(div().absolute().left(px(from)).top(px(line_y - 2.)).w(px(to - from)).h(px(4.)).child(sweep.size_full()))
            }
        };
        if !label.is_empty() {
            let ink = if matches!(leg, Leg::Grey | Leg::Unknown) { c(DIM) } else { tone };
            let up = if *leg == Leg::Cut { 40. } else { 30. };
            el = el.child(div().absolute().left(px((a + b) / 2. - 80.)).top(px(line_y - up)).w(px(160.)).text_center().text_size(px(T_S)).font_weight(FontWeight::BOLD).text_color(ink).child(label.clone()));
        }
    }
    for (i, s) in way.stops.iter().enumerate() {
        let x = x_of(i);
        let last = i + 1 == way.stops.len();
        let before = i.checked_sub(1).map(|k| way.legs[k].0);
        let reached = s.ms.is_some() || (last && way.end != Leg::Grey) || i == 0;
        let (ground, edge, ink) = if last {
            match way.end {
                Leg::Good => (c(OK).opacity(0.14), c(OK), c(OK)),
                Leg::Bad => (c(BAD).opacity(0.14), c(BAD), c(BAD)),
                _ => (tile_ground(), c(LINE), c(DIM)),
            }
        } else if let Some(l @ (Leg::Bad | Leg::Warn)) = before {
            (l.tone().opacity(0.14), l.tone(), l.tone())
        } else if reached {
            (c(TEXT).opacity(0.07), c(LINE), c(TEXT))
        } else {
            (tile_ground(), c(LINE), c(DIM))
        };
        let face = match stop_picture(s.spot, vpn_app, s.asn, cx) {
            Some(pic) => img(pic).size(px(34.)).into_any_element(),
            None => icon(
                match s.spot {
                    Spot::Pc => "monitor",
                    Spot::Router => "home",
                    Spot::Isp => "cloud",
                    Spot::Abroad | Spot::Far => "globe",
                    Spot::Vpn => "globe",
                    Spot::Roblox => "server",
                },
                24.,
                ink,
            )
            .into_any_element(),
        };
        let dot = if last && way.end == Leg::Bad { c(BAD) } else if reached { c(OK) } else { c(LINE) };
        el = el
            .child(div().absolute().left(px(x - 28.)).top(px(block_top)).size(px(56.)).rounded(px(R_L)).bg(ground).border_1().border_color(edge).flex().items_center().justify_center().child(face))
            // The country's flag on the block's lower right corner, ringed in the card's colour.
            .when(s.cc.len() == 2, |d| {
                d.child(div().absolute().left(px(x + 12.)).top(px(block_top + 40.)).p(px(2.)).rounded(px(R_XS)).bg(c(PANEL)).child(super::games::flag(&s.cc, 20., cx)))
            })
            .child(div().absolute().left(px(x - 8.)).top(px(line_y - 8.)).size(px(16.)).rounded_full().bg(c(PANEL)).border_2().border_color(dot).flex().items_center().justify_center().when(dot != c(LINE), |d| d.child(div().size(px(6.)).rounded_full().bg(dot))))
            .child(div().absolute().left(px(x - 90.)).top(px(line_y + 18.)).w(px(180.)).text_center().truncate().text_size(px(T_L)).font_weight(FontWeight::BOLD).text_color(if reached { c(TEXT) } else { c(DIM) }).child(s.name.clone()))
            .when(true, |d| {
                d.when_some(s.ms, |d, ms| {
                    let ink = match before {
                        Some(l @ (Leg::Bad | Leg::Warn)) => l.tone(),
                        _ => c(MUTED),
                    };
                    d.child(div().absolute().left(px(x - 60.)).top(px(line_y + 40.)).w(px(120.)).text_center().text_size(px(T_S)).text_color(ink).child(format!("{ms} ms")))
                })
            });
    }
    el
}

fn clock(at: i64) -> String {
    let t = (at + crate::time::utc_offset_secs()).rem_euclid(86400);
    crate::lang::cur().hm(t / 3600, t / 60 % 60)
}

/// Well-known public DNS servers by their addresses.
const PUBLIC_DNS: [(&str, &str); 14] = [
    ("1.1.1.1", "Cloudflare"),
    ("1.0.0.1", "Cloudflare"),
    ("8.8.8.8", "Google"),
    ("8.8.4.4", "Google"),
    ("9.9.9.9", "Quad9"),
    ("149.112.112.112", "Quad9"),
    ("208.67.222.222", "OpenDNS"),
    ("208.67.220.220", "OpenDNS"),
    ("94.140.14.14", "AdGuard"),
    ("94.140.15.15", "AdGuard"),
    ("2606:4700:4700::1111", "Cloudflare"),
    ("2606:4700:4700::1001", "Cloudflare"),
    ("2001:4860:4860::8888", "Google"),
    ("2001:4860:4860::8844", "Google"),
];

/// Whose DNS server this is: a public one's name, else the VPN's, the router's (a private address) or the provider's.
fn dns_owner(root: &Root, rep: &Report, ip: std::net::IpAddr) -> String {
    let text = ip.to_string();
    if let Some((_, name)) = PUBLIC_DNS.iter().find(|(a, _)| *a == text) {
        return name.to_string();
    }
    let private = match ip {
        std::net::IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
        std::net::IpAddr::V6(v6) => (v6.segments()[0] & 0xfe00) == 0xfc00 || (v6.segments()[0] & 0xffc0) == 0xfe80,
    };
    root.tr(match (private, rep.link) {
        (true, Link::Vpn) => "nw.dns.vpn",
        (true, _) => "nw.dns.router",
        (false, _) => "nw.dns.isp",
    })
}

/// The connection's own facts: the adapter the traffic leaves by, its DNS (whose, its address, how fast it found
/// Roblox) and whether IPv4 and IPv6 reach the internet.
fn conn_card(root: &Root, rep: &Report, cx: &mut Context<Root>) -> Div {
    let title = |name: String| div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(name);
    let shown = root.stats.net.show_ip;
    // The title with the eye that shows or hides the addresses, on both IP cards at once.
    let eye_head = |id: &'static str, name: String| {
        div().flex().items_center().justify_between().child(title(name)).child(
            div()
                .id(id)
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(R_XS))
                .cursor_pointer()
                .hover(|d| d.bg(c(TEXT).opacity(0.08)))
                .child(crate::kit::icon(if shown { "eyeOff" } else { "eye" }, 14., c(MUTED)))
                .on_click(cx.listener(|r, _, _, cx| {
                    r.stats.net.show_ip = !r.stats.net.show_ip;
                    cx.notify();
                })),
        )
    };
    let addr = |a: &str| if shown { a.to_string() } else { "••••••••".to_string() };
    let fact_with = |head: Div, value: String, ink: Hsla, under: Option<String>| {
        div()
            .flex_1()
            .min_w(px(180.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(16.))
            .rounded(px(R_L))
            .bg(tile_ground())
            .child(head)
            .child(div().text_size(px(T_L)).font_weight(FontWeight::BOLD).text_color(ink).truncate().child(value))
            // (A line each: the address and how fast it answered on one cut the second short.)
            .children(under.into_iter().flat_map(|u| u.split('\n').map(str::to_string).collect::<Vec<_>>()).map(|u| div().text_size(px(T_M)).text_color(c(MUTED)).truncate().child(u)))
    };
    let fact = |name: String, value: String, ink: Hsla, under: Option<String>| fact_with(title(name), value, ink, under);
    let adapter = if rep.adapter.is_empty() { "–".to_string() } else { rep.adapter.clone() };
    let dns = match rep.dns.first() {
        None => fact(root.tr("nw.dns"), "–".into(), c(DIM), None),
        Some(&first) => {
            let owner = dns_owner(root, rep, first);
            let addrs = rep.dns.iter().take(2).map(|a| a.to_string()).collect::<Vec<_>>().join(", ");
            // (Blocking the website only is the provider's own rule in Vietnam: said, not marked, as the games play.)
            let (value, ink) = if rep.dns_blocks {
                (root.tr("nw.dns.blocks"), c(BAD))
            } else if rep.dns_web_only {
                (root.tr("nw.dns.webonly"), c(TEXT))
            } else {
                (owner, c(TEXT))
            };
            let under = match rep.dns_ms {
                Some(ms) => format!("{addrs}\n{}", root.tr("nw.dns.time").replace("{0}", &format!("{}", ms.round() as u32))),
                None => format!("{addrs}\n{}", root.tr("nw.dns.silent")),
            };
            fact(root.tr("nw.dns"), value, ink, Some(under))
        }
    };
    // IPv4: who the internet sees this PC as (the provider, or the VPN), its address (hidden until asked), and where it
    // is placed.
    let v4 = match &rep.public4 {
        Some(p) => {
            let place = [p.city.as_str(), p.country.as_str()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(", ");
            let head = if p.ip.is_empty() { title("IPv4".into()) } else { eye_head("nw-eye4", "IPv4".into()) };
            fact_with(head, if p.org.is_empty() { root.tr("nw.works") } else { p.org.clone() }, c(TEXT), Some(format!("{}\n{place}", addr(&p.ip)).trim_end().to_string()))
        }
        None if rep.internet => fact("IPv4".into(), root.tr("nw.works"), c(TEXT), None),
        None => fact("IPv4".into(), root.tr("nw.notthere"), c(BAD), None),
    };
    // IPv6: in use (its address, hidden the same way), or why not.
    let v6 = match &rep.v6 {
        net_check::V6::Works(a) if !a.is_empty() => fact_with(eye_head("nw-eye6", "IPv6".into()), root.tr("nw.v6.on"), c(TEXT), Some(addr(a))),
        net_check::V6::Works(_) => fact("IPv6".into(), root.tr("nw.v6.on"), c(TEXT), None),
        net_check::V6::VpnOff => fact("IPv6".into(), root.tr("nw.v6.off"), c(MUTED), Some(root.tr("nw.v6.vpn"))),
        net_check::V6::NoAddress => fact("IPv6".into(), root.tr("nw.v6.off"), c(MUTED), Some(root.tr("nw.v6.noaddr"))),
        net_check::V6::NoRoute => fact("IPv6".into(), root.tr("nw.v6.off"), c(WARN), Some(root.tr("nw.v6.noroute"))),
        net_check::V6::Unknown => fact("IPv6".into(), "–".into(), c(DIM), None),
    };
    card()
        .child(div().text_size(px(T_SEC)).font_weight(FontWeight::BOLD).child(root.tr("nw.conn")))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(12.))
                .child(fact(root.tr("nw.adapter"), adapter, c(TEXT), None))
                .child(dns)
                .child(v4)
                .child(v6),
        )
}

fn joins_card(root: &Root, w: f32, cx: &mut Context<Root>) -> Div {
    let joins = root.stats.net.joins.clone().unwrap_or_default();
    let head = div()
        .flex()
        .items_center()
        .justify_between()
        .child(div().text_size(px(T_SEC)).font_weight(FontWeight::BOLD).child(root.tr("nw.joins")))
        .when(!joins.is_empty(), |d| d.child(div().text_size(px(T_M)).text_color(c(DIM)).child(root.tr("nw.joins.what"))));
    if joins.is_empty() {
        let text = if root.stats.net.joins.is_none() { String::new() } else { root.tr("nw.joins.none.line") };
        return card().child(head).child(
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .p(px(20.))
                .rounded(px(R_L))
                .bg(tile_ground())
                .child(super::release_notes::tile("gamepad", MUTED, 40.))
                .child(div().flex().flex_col().gap(px(2.)).child(div().text_size(px(T_L)).font_weight(FontWeight::BOLD).text_color(c(MUTED)).child(root.tr("nw.joins.none.title"))).when(!text.is_empty(), |d| d.child(div().text_size(px(T_M)).text_color(c(MUTED)).child(text)))),
        );
    }
    let cols = if w < 760. { 3 } else { joins.len().min(JOINS) };
    let gap = 12.;
    let tile_w = (w - 48. - gap * (cols as f32 - 1.)) / cols as f32;
    let today = (crate::time::now_secs() + crate::time::utc_offset_secs()).div_euclid(86400);
    let tiles = joins.iter().take(cols * 2).map(|j| {
        let d = root.games.details.get(&j.place);
        let name = d.map(|d| d.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Place {}", j.place));
        let pic = d.and_then(|d| d.icon_url.clone()).unwrap_or_default();
        let day = (j.at + crate::time::utc_offset_secs()).div_euclid(86400);
        let when = if day == today {
            clock(j.at)
        } else {
            let (_, m, dd) = crate::time::civil(day);
            format!("{} {}", crate::lang::cur().dm(dd, m), clock(j.at))
        };
        let tone = if j.secs < 0.5 { c(OK) } else if j.secs < 1.5 { c(WARN) } else { c(BAD) };
        let secs = root.tr("nw.sec").replace("{0}", &crate::lang::cur().decimal(&format!("{:.2}", j.secs)));
        div()
            .w(px(tile_w))
            .flex_none()
            .p(px(14.))
            .rounded(px(R_L))
            .bg(tile_ground())
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(super::stats::game_pic(&pic, 40., "gamepad", cx))
                    .child(div().min_w_0().flex().flex_col().gap(px(2.)).child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::BOLD).child(name)).child(div().text_size(px(T_S)).text_color(c(DIM)).child(when))),
            )
            .child(div().text_size(px(T_SEC)).font_weight(FontWeight::BOLD).text_color(tone).child(secs))
            .child(div().h(px(4.)).w_full().rounded_full().bg(c(TEXT).opacity(0.1)).child(div().h_full().w(relative((j.secs / 2.).clamp(0.04, 1.))).rounded_full().bg(tone)))
    });
    card().child(head).child(div().flex().flex_wrap().gap(px(gap)).children(tiles))
}
