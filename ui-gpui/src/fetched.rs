//! Pictures only some people see (the profile effects' sprite strips, the network logos), kept on img.letanlex.id.vn
//! instead of in the program: fetched the first time they are shown and kept in the cache folder from then on, so they
//! show without the internet after that. Each pack is named by its sha256, so a kept copy never goes stale.
//!
//! A fetch that fails leaves the caller's stand-in showing (an effect's still, Windows' globe) and is tried again
//! later, ever more slowly (`Tries`).

use std::{
    io::Read,
    path::PathBuf,
    sync::LazyLock,
    time::{Duration, Instant},
};

/// Where the packs are.
pub const HOST: &str = "https://img.letanlex.id.vn";

/// The kept copy of `name` in the cache folder `sub` (not pruned with the pictures: these are few and small).
fn kept(sub: &str, name: &str) -> PathBuf {
    crate::images::kept_dir(sub).join(name)
}

/// `name` (in the cache folder `sub`): the kept copy when `good` takes it, else `path` on the web (bytes `range` of it
/// when given, both ends included), kept when `good` takes it. None when neither has it.
pub fn bytes(sub: &str, name: &str, path: &str, range: Option<(u64, u64)>, good: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
    let file = kept(sub, name);
    if let Ok(b) = std::fs::read(&file) {
        if good(&b) {
            return Some(b);
        }
        let _ = std::fs::remove_file(&file);
    }
    let b = web(path, range)?;
    if !good(&b) {
        return None;
    }
    let _ = std::fs::create_dir_all(crate::images::kept_dir(sub));
    let tmp = file.with_extension("tmp");
    if std::fs::write(&tmp, &b).is_ok() && std::fs::rename(&tmp, &file).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    Some(b)
}

fn web(path: &str, range: Option<(u64, u64)>) -> Option<Vec<u8>> {
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder().timeout(Duration::from_secs(30)).build());
    let url = format!("{HOST}/{path}");
    for round in 0..3u64 {
        if round > 0 {
            std::thread::sleep(Duration::from_millis(700 * round));
        }
        let mut ask = AGENT.get(&url);
        if let Some((a, b)) = range {
            ask = ask.set("Range", &format!("bytes={a}-{b}"));
        }
        let r = match ask.call() {
            Ok(r) => r,
            // Not there (a pack not put up): asking again won't find it.
            Err(ureq::Error::Status(code, _)) if (400..500).contains(&code) && code != 408 && code != 429 => return None,
            Err(_) => continue,
        };
        let mut b = Vec::new();
        if r.into_reader().take(64 << 20).read_to_end(&mut b).is_ok() && !b.is_empty() {
            return Some(b);
        }
    }
    None
}

/// The sha256 of `b`, as lowercase hex.
pub fn sha256(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// When a failed fetch may be tried again: 10 s after the first failure, a minute after the second, then every 5
/// minutes.
#[derive(Clone, Copy, Default)]
pub struct Tries {
    failed: u32,
    at: Option<Instant>,
}

impl Tries {
    pub fn due(&self) -> bool {
        let wait = match self.failed {
            0 => return true,
            1 => 10,
            2 => 60,
            _ => 300,
        };
        self.at.is_none_or(|at| at.elapsed() >= Duration::from_secs(wait))
    }

    pub fn failed(&mut self) {
        self.failed += 1;
        self.at = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tries_wait_longer_each_time() {
        let mut t = super::Tries::default();
        assert!(t.due());
        t.failed();
        assert!(!t.due());
        t.at = Some(std::time::Instant::now() - std::time::Duration::from_secs(11));
        assert!(t.due());
        t.failed();
        t.at = Some(std::time::Instant::now() - std::time::Duration::from_secs(11));
        assert!(!t.due());
        t.at = Some(std::time::Instant::now() - std::time::Duration::from_secs(61));
        assert!(t.due());
    }
}
