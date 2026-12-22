//! Files too big to ship with everyone's app (the profile effects), got when first wanted and kept on this PC from then
//! on, so they work without a connection afterwards.
//!
//! A file is known by its SHA-256, which the app carries for each (`Want`), and its name holds the start of it
//! ("aurora-1a2b3c4d5e6f7a8b.bin"): a thing drawn again is another file beside the old one, on the server as on this PC,
//! so an older and a newer Bloxkeep each find theirs. What came is checked against the hash before it is written, and
//! again each time it is read. It is written whole under another name, then renamed: a half file never has the name.
use crate::threads::Hold;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};

const SERVER: &str = "https://img.letanlex.id.vn/fx";
/// A failed file still wanted is asked for again by itself after these many seconds, then at the last's pace.
const AGAIN: [u64; 4] = [30, 120, 600, 1800];
/// A file no app here knows any more is deleted once unread for this long (another Bloxkeep may still use it).
const UNREAD: Duration = Duration::from_secs(30 * 86400);
/// A half-written file left by a Bloxkeep that was ended is deleted once this old.
const LEFT: Duration = Duration::from_secs(3600);

/// A file wanted: its name on the server and on this PC, its size in bytes and its SHA-256 (64 hex digits, small).
#[derive(Clone, Copy, Debug)]
pub struct Want {
    pub name: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// Why a file didn't come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// No answer, or the connection went halfway.
    Offline,
    /// The server answered with an error.
    Server,
    /// What came isn't the file.
    Damaged,
    /// It couldn't be written on this PC.
    Disk,
}

/// Where a file stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    Away,
    /// Coming: how much of it is in, 0 to 100.
    Coming(u8),
    Failed(Why),
    Here,
}

struct Kept {
    stand: Stand,
    fails: usize,
    failed_at: Option<Instant>,
}

static KNOWN: LazyLock<Mutex<HashMap<&'static str, Kept>>> = LazyLock::new(Default::default);
/// Goes up whenever a file's stand changes, for the pages showing it.
static CHANGES: AtomicU64 = AtomicU64::new(0);

pub fn changes() -> u64 {
    CHANGES.load(Ordering::Relaxed)
}

pub fn folder() -> PathBuf {
    crate::data_folder::kept_or_data().join("effects")
}

fn server() -> String {
    std::env::var("BLOXKEEP_PACKS_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| SERVER.to_owned())
}

fn put(name: &'static str, stand: Stand) {
    let mut known = KNOWN.hold();
    let k = known.entry(name).or_insert(Kept { stand: Stand::Away, fails: 0, failed_at: None });
    match stand {
        Stand::Failed(_) => (k.fails, k.failed_at) = (k.fails + 1, Some(Instant::now())),
        Stand::Here => (k.fails, k.failed_at) = (0, None),
        _ => {}
    }
    if k.stand != stand {
        k.stand = stand;
        CHANGES.fetch_add(1, Ordering::Relaxed);
    }
}

/// Where `want` stands. The disk is asked once (its size alone: `read` checks what is in it).
pub fn stand(want: &Want) -> Stand {
    if let Some(k) = KNOWN.hold().get(want.name) {
        return k.stand;
    }
    let here = fs::metadata(folder().join(want.name)).is_ok_and(|m| m.is_file() && m.len() == want.size);
    let stand = if here { Stand::Here } else { Stand::Away };
    KNOWN.hold().entry(want.name).or_insert(Kept { stand, fails: 0, failed_at: None }).stand
}

/// Gets `want` unless it is here or on its way; `now` false: after a failure, only once its wait is over (`AGAIN`).
/// Returns at once.
pub fn fetch(want: &Want, now: bool) {
    match stand(want) {
        Stand::Here | Stand::Coming(_) => return,
        Stand::Failed(_) if !now => {
            let known = KNOWN.hold();
            let Some(k) = known.get(want.name) else { return };
            let wait = Duration::from_secs(AGAIN[k.fails.saturating_sub(1).min(AGAIN.len() - 1)]);
            if k.failed_at.is_some_and(|t| t.elapsed() < wait) {
                return;
            }
        }
        _ => {}
    }
    put(want.name, Stand::Coming(0));
    let want = *want;
    crate::threads::run(move || {
        // (Work that panicked would leave it coming for good.)
        let done = std::panic::catch_unwind(|| get(&server(), &want, &folder(), &|pct| put(want.name, Stand::Coming(pct))));
        put(want.name, match done {
            Ok(Ok(())) => Stand::Here,
            Ok(Err(why)) => Stand::Failed(why),
            Err(_) => Stand::Failed(Why::Damaged),
        });
    });
}

/// `want`'s bytes from this PC, checked. A file that isn't what it should be is deleted and stands as away, to be got
/// again. Reads the disk: not for the interface's thread.
pub fn read(want: &Want) -> Option<Vec<u8>> {
    // (One on its way isn't here yet: looking for it now would say it is away, and it would be asked for twice.)
    if stand(want) != Stand::Here {
        return None;
    }
    let path = folder().join(want.name);
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            // (Gone, as when someone emptied the folder; anything else may pass, and says so on the page meanwhile.)
            put(want.name, if e.kind() == std::io::ErrorKind::NotFound { Stand::Away } else { Stand::Failed(Why::Disk) });
            return None;
        }
    };
    if hex(&bytes) != want.sha256 {
        let _ = fs::remove_file(&path);
        put(want.name, Stand::Away);
        return None;
    }
    touch(&path);
    Some(bytes)
}

/// The newest other drawing of the same thing on this PC (`aurora-….bin` for "aurora"), its hash checked against its
/// name: shown until the one wanted is here. Reads the disk.
pub fn older(id: &str, want: &Want) -> Option<Vec<u8>> {
    let mut found: Vec<(SystemTime, PathBuf, String)> = fs::read_dir(folder())
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let start = name.strip_suffix(".bin")?.strip_prefix(id)?.strip_prefix('-')?.to_owned();
            (name != want.name && start.len() == 16).then_some(())?;
            Some((e.metadata().ok()?.modified().ok()?, e.path(), start))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().find_map(|(_, path, start)| fs::read(path).ok().filter(|b| hex(b).starts_with(&start)))
}

/// Deletes half-written files left behind, and files not among `known` that nothing has read for a month.
pub fn tidy(known: &[&str]) {
    for e in fs::read_dir(folder()).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let age = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).unwrap_or_default();
        let gone = if name.ends_with(".part") { age > LEFT } else { name.ends_with(".bin") && !known.contains(&name.as_str()) && age > UNREAD };
        if gone {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// Marks a file as read today (`tidy` goes by it).
fn touch(path: &Path) {
    let old = fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > Duration::from_secs(86400));
    if old {
        let _ = fs::File::options().write(true).open(path).and_then(|f| f.set_modified(SystemTime::now()));
    }
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

static HTTP: LazyLock<ureq::Agent> =
    LazyLock::new(|| crate::net::builder().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(20)).timeout_write(Duration::from_secs(10)).build());

/// Gets `want` from `server` into `folder`.
fn get(server: &str, want: &Want, folder: &Path, progress: &dyn Fn(u8)) -> Result<(), Why> {
    let answer = HTTP.get(&format!("{server}/{}", want.name)).call().map_err(|e| match e {
        ureq::Error::Status(..) => Why::Server,
        ureq::Error::Transport(_) => Why::Offline,
    })?;
    let mut from = answer.into_reader().take(want.size + 1);
    let mut bytes = Vec::with_capacity(want.size as usize);
    let mut part = [0u8; 32 * 1024];
    let mut said = 0;
    loop {
        match from.read(&mut part) {
            Ok(0) => break,
            Ok(n) => bytes.extend_from_slice(&part[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Why::Offline),
        }
        let pct = (bytes.len() as u64 * 100 / want.size.max(1)).min(99) as u8;
        if pct >= said + 4 {
            said = pct;
            progress(pct);
        }
    }
    if hex(&bytes) != want.sha256 {
        return Err(Why::Damaged);
    }
    keep(&folder.join(want.name), &bytes).map_err(|_| Why::Disk)
}

fn keep(to: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    fs::create_dir_all(to.parent().unwrap_or(Path::new(".")))?;
    let part = to.with_extension(format!("{}-{}.part", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let done = (|| {
        let mut f = fs::File::create(&part)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&part, to)
    })();
    if done.is_err() {
        let _ = fs::remove_file(&part);
        // (Another Bloxkeep put it there meanwhile, and holds it open.)
        if fs::read(to).is_ok_and(|b| b == bytes) {
            return Ok(());
        }
    }
    done
}

/// A pack's files by name: how many there are, then each one's name and bytes, both with their length before them
/// (four bytes, the smallest first). None when it isn't one.
pub fn files(pack: &[u8]) -> Option<Vec<(String, &[u8])>> {
    fn take<'a>(from: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (a, b) = (from.get(..n)?, from.get(n..)?);
        *from = b;
        Some(a)
    }
    fn long(from: &mut &[u8]) -> Option<usize> {
        Some(u32::from_le_bytes(take(from, 4)?.try_into().ok()?) as usize)
    }
    let mut from = pack;
    (take(&mut from, 4)? == b"BKFX").then_some(())?;
    let n = long(&mut from)?;
    let mut out = Vec::new();
    for _ in 0..n {
        let len = long(&mut from)?;
        let name = std::str::from_utf8(take(&mut from, len)?).ok()?.to_owned();
        let len = long(&mut from)?;
        out.push((name, take(&mut from, len)?));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A server on this PC that answers each call with the next of `answers` (sent as it is, then hung up).
    fn serve(answers: Vec<Vec<u8>>) -> String {
        let on = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", on.local_addr().unwrap());
        crate::threads::own("test-server", move || {
            for a in answers {
                let (mut s, _) = on.accept().unwrap();
                let mut asked = [0u8; 2048];
                let _ = s.read(&mut asked);
                let _ = s.write_all(&a);
            }
        })
        .unwrap();
        at
    }
    fn ok(body: &[u8], says: usize) -> Vec<u8> {
        [format!("HTTP/1.1 200 OK\r\nContent-Length: {says}\r\nConnection: close\r\n\r\n").as_bytes(), body].concat()
    }
    fn want(body: &[u8]) -> Want {
        let sha: &'static str = Box::leak(hex(body).into_boxed_str());
        Want { name: Box::leak(format!("t-{}.bin", &sha[..16]).into_boxed_str()), size: body.len() as u64, sha256: sha }
    }
    fn place(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bk-packs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }
    fn left(d: &Path) -> usize {
        fs::read_dir(d).map(|l| l.count()).unwrap_or(0)
    }

    #[test]
    fn only_the_whole_right_file_is_kept() {
        let body: Vec<u8> = (0..200_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let w = want(&body);
        let mut bad = body.clone();
        bad[1234] ^= 1;
        let d = place("get");
        let page = b"<html>Sign in to this Wi-Fi</html>";
        for (answer, why) in [
            (ok(&body[..90_000], body.len()), Why::Offline),
            (ok(&bad, bad.len()), Why::Damaged),
            (ok(page, page.len()), Why::Damaged),
            (ok(&[body.clone(), body.clone()].concat(), body.len() * 2), Why::Damaged),
            (b"HTTP/1.1 503 Busy\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(), Why::Server),
            (b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(), Why::Server),
        ] {
            assert_eq!(get(&serve(vec![answer]), &w, &d, &|_| {}), Err(why));
            assert_eq!(left(&d), 0, "nothing left behind after {why:?}");
        }
        // (Nobody listens there.)
        assert_eq!(get("http://127.0.0.1:9", &w, &d, &|_| {}), Err(Why::Offline));
        let said = Mutex::new(Vec::new());
        assert_eq!(get(&serve(vec![ok(&body, body.len())]), &w, &d, &|p| said.hold().push(p)), Ok(()));
        assert!(fs::read(d.join(w.name)).unwrap() == body && left(&d) == 1);
        assert!(said.hold().windows(2).all(|p| p[0] < p[1]) && !said.hold().is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_folder_that_cannot_be_written_says_so() {
        let body = b"drawn".to_vec();
        let d = place("disk");
        fs::write(&d, b"a file where the folder should be").unwrap();
        assert_eq!(get(&serve(vec![ok(&body, body.len())]), &want(&body), &d, &|_| {}), Err(Why::Disk));
        let _ = fs::remove_file(&d);
    }

    #[test]
    fn a_pack_gives_its_files_and_a_cut_one_gives_none() {
        let mut p = b"BKFX".to_vec();
        p.extend(2u32.to_le_bytes());
        for (n, b) in [("effect.json", &b"{}"[..]), ("a.png", &b"png"[..])] {
            p.extend((n.len() as u32).to_le_bytes());
            p.extend(n.as_bytes());
            p.extend((b.len() as u32).to_le_bytes());
            p.extend(b);
        }
        assert_eq!(files(&p).unwrap(), vec![("effect.json".to_owned(), &b"{}"[..]), ("a.png".to_owned(), &b"png"[..])]);
        for cut in 0..p.len() {
            assert!(files(&p[..cut]).is_none());
        }
    }

    #[test]
    fn kept_files_are_checked_and_an_older_drawing_stands_in() {
        // (The one test that uses the real folder's name: its own data folder, set before anything asks for it.)
        let d = place("kept");
        unsafe { std::env::set_var("BLOXKEEP_KEPT", &d) };
        let dir = folder();
        fs::create_dir_all(&dir).unwrap();
        let (new, old) = (want(b"the new drawing"), want(b"the old drawing"));
        assert_eq!(stand(&new), Stand::Away);
        put(new.name, Stand::Coming(40));
        assert_eq!((read(&new), stand(&new)), (None, Stand::Coming(40)));
        fs::write(dir.join(old.name), b"the old drawing").unwrap();
        fs::write(dir.join("t-0123456789abcdef.bin"), b"not what its name says").unwrap();
        fs::write(dir.join("tt-0123456789abcdef.bin"), b"another thing's").unwrap();
        assert_eq!(older("t", &new).as_deref(), Some(&b"the old drawing"[..]));
        // Spoilt on the disk: deleted, and away again.
        fs::write(dir.join(new.name), b"the new drawinG").unwrap();
        put(new.name, Stand::Here);
        assert_eq!(read(&new), None);
        assert_eq!((stand(&new), dir.join(new.name).exists()), (Stand::Away, false));
        fs::write(dir.join(new.name), b"the new drawing").unwrap();
        put(new.name, Stand::Here);
        assert_eq!(read(&new).as_deref(), Some(&b"the new drawing"[..]));
        // Tidying: an unknown one unread for long goes, the known and the lately read stay, an old half file goes.
        let back = |n: &str, days: u64| fs::File::options().write(true).open(dir.join(n)).unwrap().set_modified(SystemTime::now() - Duration::from_secs(days * 86400)).unwrap();
        fs::write(dir.join("x.1-1.part"), b"half").unwrap();
        for (n, days) in [(new.name, 90), (old.name, 3), ("t-0123456789abcdef.bin", 90), ("x.1-1.part", 1)] {
            back(n, days);
        }
        tidy(&[new.name]);
        let there = |n: &str| dir.join(n).exists();
        assert_eq!([there(new.name), there(old.name), there("t-0123456789abcdef.bin"), there("x.1-1.part")], [true, true, false, false]);
        let _ = fs::remove_dir_all(&d);
    }
}
