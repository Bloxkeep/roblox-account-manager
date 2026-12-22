// Where a game's public server runs, for the game page's country pick beside Play. Roblox's server list says nothing of
// it; its join answer (gamejoin's join-game-instance, asked as roblox.com asks before it opens a server) holds the
// server's address (joinScript › UdmuxEndpoints), the same one the Roblox log prints as "UDMUX Address = …". Roblox's
// servers sit in 128.116.x.0/24 blocks, one block per site: the table below is the DevForum list of 2024-07-30 ("Roblox
// server region: a list of Roblox IP ranges and its location"), which matches what this PC's own Roblox logs showed
// (128.116.55.33 Tokyo with DatacenterId 377, 128.116.50.33 Singapore with 372, 2026-11-17). Geo-IP services disagree
// on these (ip-api said Portland for the Tokyo one), so a block not in the table is asked of ipinfo.io once and kept.
// Roblox also runs servers on Amazon's cloud (Cape Town, Querétaro, Frankfurt… a player's real log, 2026-12-01): such
// an address is named by Amazon itself, its reverse DNS name (ec2-…-<region>.compute.amazonaws.com), before any
// geo-IP service is asked; ipinfo.io once placed none of a player's 20 blocks.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use serde_json::Value;

use crate::core::base::Cancel;
use crate::core::log;

/// The same without asking anyone: Some(what is known of the address, None in it when it can't be told), None when
/// `region_of` would have to ask.
pub fn region_known(ip: &str) -> Option<Option<(String, String)>> {
    let block = ip.rsplit_once('.')?.0;
    if let Some((_, cc, city)) = TABLE.iter().find(|(b, _, _)| *b == block) {
        return Some(Some((cc.to_string(), city.to_string())));
    }
    LOOKED.lock().unwrap_or_else(|p| p.into_inner()).get(block).cloned()
}

/// (country code, city) for a server's address, None when it can't be told.
pub fn region_of(ip: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = ip.split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let block = format!("{}.{}.{}", parts[0], parts[1], parts[2]);
    if let Some((cc, city)) = TABLE.iter().find(|(b, _, _)| *b == block).map(|(_, cc, city)| (cc.to_string(), city.to_string())) {
        return Some((cc, city));
    }
    if let Some(found) = LOOKED.lock().unwrap_or_else(|p| p.into_inner()).get(&block) {
        return found.clone();
    }
    // Asked once per block (and not again this run, found or not): only the server's address goes out.
    let found = match amazon_region(ip) {
        Some(at) => Ok(at),
        None => ask_ipinfo(ip),
    };
    if let Err(why) = &found {
        log::note(&format!("Server regions: the block {block}.0/24 isn't in the table, Amazon doesn't name it and ipinfo.io couldn't place it ({why})."));
    }
    let found = found.ok();
    LOOKED.lock().unwrap_or_else(|p| p.into_inner()).insert(block, found.clone());
    found
}

/// An Amazon cloud server's place, from its reverse DNS name: ec2-16-28-169-10.af-south-1.compute.amazonaws.com is in
/// af-south-1, Cape Town. None for any other address, or a region not in the list.
fn amazon_region(ip: &str) -> Option<(String, String)> {
    amazon_place(&reverse_name(ip)?)
}

/// The place an Amazon server's reverse DNS name says: ec2-….<region>.compute.amazonaws.com, or for the oldest
/// region (us-east-1) ec2-….compute-1.amazonaws.com.
pub fn amazon_place(name: &str) -> Option<(String, String)> {
    let name = name.to_ascii_lowercase();
    let region = match name.strip_suffix(".compute.amazonaws.com") {
        Some(rest) => rest.rsplit('.').next()?,
        None => name.strip_suffix(".compute-1.amazonaws.com").map(|_| "us-east-1")?,
    };
    AMAZON.iter().find(|(r, _, _)| *r == region).map(|(_, cc, city)| (cc.to_string(), city.to_string()))
}

/// The name an IPv4 address's reverse DNS gives (its PTR record), from Windows' resolver.
fn reverse_name(ip: &str) -> Option<String> {
    use windows_sys::Win32::Networking::WinSock::{AF_INET, GetNameInfoW, IN_ADDR, IN_ADDR_0, NI_NAMEREQD, SOCKADDR, SOCKADDR_IN, WSADATA, WSAStartup};
    let addr: std::net::Ipv4Addr = ip.parse().ok()?;
    // Winsock counts its starts; one more for this run is harmless (the app's other sockets started it already).
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| unsafe {
        let mut data: WSADATA = std::mem::zeroed();
        WSAStartup(0x0202, &mut data);
    });
    let sa = SOCKADDR_IN { sin_family: AF_INET, sin_port: 0, sin_addr: IN_ADDR { S_un: IN_ADDR_0 { S_addr: u32::from_ne_bytes(addr.octets()) } }, sin_zero: [0; 8] };
    let mut host = [0u16; 1025];
    let ok = unsafe {
        GetNameInfoW(&sa as *const SOCKADDR_IN as *const SOCKADDR, std::mem::size_of::<SOCKADDR_IN>() as i32, host.as_mut_ptr(), host.len() as u32, std::ptr::null_mut(), 0, NI_NAMEREQD as i32)
    };
    if ok != 0 {
        return None;
    }
    let len = host.iter().position(|c| *c == 0).unwrap_or(host.len());
    Some(String::from_utf16_lossy(&host[..len]))
}

/// Amazon's cloud regions (their codes in the server's reverse DNS name) and where each is.
const AMAZON: &[(&str, &str, &str)] = &[
    ("us-east-1", "US", "Ashburn"),
    ("us-east-2", "US", "Columbus"),
    ("us-west-1", "US", "San Jose"),
    ("us-west-2", "US", "Portland"),
    ("ca-central-1", "CA", "Montreal"),
    ("ca-west-1", "CA", "Calgary"),
    ("mx-central-1", "MX", "Querétaro"),
    ("sa-east-1", "BR", "São Paulo"),
    ("eu-west-1", "IE", "Dublin"),
    ("eu-west-2", "GB", "London"),
    ("eu-west-3", "FR", "Paris"),
    ("eu-central-1", "DE", "Frankfurt"),
    ("eu-central-2", "CH", "Zurich"),
    ("eu-south-1", "IT", "Milan"),
    ("eu-south-2", "ES", "Zaragoza"),
    ("eu-north-1", "SE", "Stockholm"),
    ("il-central-1", "IL", "Tel Aviv"),
    ("me-south-1", "BH", "Manama"),
    ("me-central-1", "AE", "Dubai"),
    ("af-south-1", "ZA", "Cape Town"),
    ("ap-south-1", "IN", "Mumbai"),
    ("ap-south-2", "IN", "Hyderabad"),
    ("ap-east-1", "HK", "Hong Kong"),
    ("ap-east-2", "TW", "Taipei"),
    ("ap-southeast-1", "SG", "Singapore"),
    ("ap-southeast-2", "AU", "Sydney"),
    ("ap-southeast-3", "ID", "Jakarta"),
    ("ap-southeast-4", "AU", "Melbourne"),
    ("ap-southeast-5", "MY", "Kuala Lumpur"),
    ("ap-southeast-7", "TH", "Bangkok"),
    ("ap-northeast-1", "JP", "Tokyo"),
    ("ap-northeast-2", "KR", "Seoul"),
    ("ap-northeast-3", "JP", "Osaka"),
];

static LOOKED: LazyLock<Mutex<HashMap<String, Option<(String, String)>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// ipinfo.io's place for the address; Err says why not (for error.log: the HTTP status, or what failed).
fn ask_ipinfo(ip: &str) -> Result<(String, String), String> {
    let res = crate::core::roblox_api::get_plain(&format!("https://ipinfo.io/{ip}/json"), &Cancel::new()).map_err(|e| format!("{e:?}").chars().take(120).collect::<String>())?;
    if !res.is_success() {
        return Err(format!("HTTP {}", res.status));
    }
    let v: Value = serde_json::from_str(&res.text()).map_err(|_| "not JSON".to_string())?;
    let cc = v.get("country").and_then(Value::as_str).filter(|c| c.len() == 2).ok_or("no country")?.to_uppercase();
    let city = v.get("city").and_then(Value::as_str).unwrap_or_default().to_string();
    Ok((cc, city))
}

const TABLE: &[(&str, &str, &str)] = &[
    ("128.116.115", "US", "Seattle"),
    // Roblox's own blocks players met that the 2024 list hasn't (ipinfo.io, AS22697 Roblox, checked 2026-12-02).
    ("128.116.14", "US", "Dallas"),
    ("128.116.2", "US", "Atlanta"),
    ("128.116.56", "US", "Ashburn"),
    ("128.116.86", "BR", "São Paulo"),
    ("128.116.13", "FR", "Paris"),
    ("128.116.54", "SG", "Singapore"),
    ("128.116.116", "US", "Los Angeles"),
    ("128.116.1", "US", "Los Angeles"),
    ("128.116.63", "US", "Los Angeles"),
    ("128.116.95", "US", "Dallas"),
    ("128.116.101", "US", "Chicago"),
    ("128.116.48", "US", "Chicago"),
    ("128.116.22", "US", "Atlanta"),
    ("128.116.99", "US", "Atlanta"),
    ("128.116.45", "US", "Miami"),
    ("128.116.127", "US", "Miami"),
    ("128.116.102", "US", "Ashburn"),
    ("128.116.53", "US", "Ashburn"),
    ("128.116.32", "US", "New York"),
    ("128.116.117", "US", "San Jose"),
    ("209.206.42", "US", "San Jose"),
    ("209.206.43", "US", "San Jose"),
    ("128.116.33", "GB", "London"),
    ("128.116.119", "GB", "London"),
    ("128.116.21", "NL", "Amsterdam"),
    ("128.116.4", "FR", "Paris"),
    ("128.116.122", "FR", "Paris"),
    ("128.116.5", "DE", "Frankfurt"),
    ("128.116.44", "DE", "Frankfurt"),
    ("128.116.123", "DE", "Frankfurt"),
    ("128.116.31", "PL", "Warsaw"),
    ("128.116.124", "PL", "Warsaw"),
    ("128.116.104", "IN", "Mumbai"),
    ("128.116.55", "JP", "Tokyo"),
    ("128.116.120", "JP", "Tokyo"),
    ("128.116.50", "SG", "Singapore"),
    ("128.116.97", "SG", "Singapore"),
    ("128.116.51", "AU", "Sydney"),
    ("128.116.30", "HK", "Hong Kong"),
    ("128.116.118", "HK", "Hong Kong"),
];

/// The place of each server found so far (a server stays where it is), by its Job ID.
static JOBS: LazyLock<Mutex<HashMap<String, (String, String)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn known(job: &str) -> Option<(String, String)> {
    JOBS.lock().unwrap_or_else(|p| p.into_inner()).get(job).cloned()
}

/// Each server's game version and start (Unix ms, 0 unknown), by its Job ID: what gamejoin said when it was placed.
static FACTS: LazyLock<Mutex<HashMap<String, (i64, i64)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn facts(job: &str) -> Option<(i64, i64)> {
    FACTS.lock().unwrap_or_else(|p| p.into_inner()).get(job).copied()
}

pub fn keep_facts(job: &str, version: i64, started_ms: i64) {
    let mut all = FACTS.lock().unwrap_or_else(|p| p.into_inner());
    if all.len() > 5000 {
        all.clear();
    }
    all.insert(job.to_string(), (version, started_ms));
}

/// The servers asked about this run, placed or not: a server Roblox gave no address for isn't asked again and again
/// while the page finds the rest a few at a time.
static TRIED: LazyLock<Mutex<std::collections::HashSet<String>>> = LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));

pub fn tried(job: &str) -> bool {
    TRIED.lock().unwrap_or_else(|p| p.into_inner()).contains(job)
}

pub fn mark_tried(job: &str) {
    let mut all = TRIED.lock().unwrap_or_else(|p| p.into_inner());
    if all.len() > 5000 {
        all.clear();
    }
    all.insert(job.to_string());
}

pub fn keep(job: &str, at: (String, String)) {
    let mut jobs = JOBS.lock().unwrap_or_else(|p| p.into_inner());
    if jobs.len() > 5000 {
        jobs.clear();
    }
    jobs.insert(job.to_string(), at);
}
