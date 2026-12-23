// Pictures by address, as the page shows them: Roblox's (https, avatars and game icons), the app's own files (a path),
// and data: addresses (the dev mock's drawn faces). Each is fetched once by worker threads and kept for the session;
// a view asks with `pic(url, cx)` and gets None until it is there, then the views that asked are drawn again (`Askers`).
//
// Made quick (slow everywhere, avatars, items): a picture from the web is kept on this PC too (cache/pictures), so
// the next run draws it at once; the last asked is fetched first (what the page shows now, not what scrolled past);
// and the workers keep their connections to each server open between pictures.
use crate::threads::Hold;
use std::{
    collections::HashMap,
    io::Read,
    path::PathBuf,
    sync::{
        Arc, Condvar, LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

// The folders pictures are kept in (the core reads them too): bk-base's images.rs.
pub use bk_base::images::{DISK, keep_user, kept_dir, user};

use base64::Engine;
use futures::channel::oneshot;
use gpui_kit::{App, Global, Image, ImageCacheError, ImageFormat, ImageSource, RenderImage, Window};

enum Slot {
    /// On its way: how often it failed before (above 0: still failed() till it comes, so a place shrunk for it
    /// doesn't spring back to full size for the moment the retry takes), when a draw last asked for it, and who did.
    Loading(u32, Arc<AtomicU64>, Askers),
    /// The picture, its own colour when it has one (`tone`), when it was last asked for (a draw asks for every
    /// picture it shows, each time), and its size in pixels when it can be made smaller (not an SVG or a GIF).
    Ready(Arc<Image>, Option<u32>, Instant, Option<(u32, u32)>),
    /// Since when, how many times in a row, and whether the server said it isn't there (404, 403): asked again after
    /// FAILED_RETRY, twice that after the next failure and so on (a moment offline, Roblox's CDN busy), not for the rest
    /// of the run; one the server refused only after GONE_RETRY.
    Failed(Instant, u32, bool),
}

/// The views that asked for something on its way while they were drawn: they alone are drawn again when it comes. Every
/// picture that came drew all of every window anew, with nothing kept as it was, so a page of a hundred pictures was
/// followed by a string of frames that made the rail, the bars and the accounts again as well.
#[derive(Clone, Default)]
pub struct Askers(std::rc::Rc<std::cell::RefCell<(bool, Vec<gpui_kit::EntityId>)>>);

impl Askers {
    /// The view being drawn asks (asked outside a draw: whoever shows it isn't known, and every window is drawn).
    pub fn note(&self) {
        let mut a = self.0.borrow_mut();
        match gpui_kit::view_being_drawn() {
            Some(view) if !a.1.contains(&view) => a.1.push(view),
            Some(_) => {}
            None => a.0 = true,
        }
    }

    /// The same views, to be told on their own.
    fn copy(&self) -> Askers {
        Askers(std::rc::Rc::new(std::cell::RefCell::new(self.0.borrow().clone())))
    }

    /// It came, or didn't: who asked is drawn again.
    pub fn tell(&self, cx: &mut App) {
        let (all, views) = std::mem::take(&mut *self.0.borrow_mut());
        if all {
            #[cfg(feature = "shot")]
            if std::env::var_os("BLOXKEEP_PIC_LOG").is_some() {
                eprintln!("[pic] asked for outside a draw");
            }
            cx.refresh_windows();
            return;
        }
        for view in views {
            // (BLOXKEEP_PIC_LOG=1: one asked for by no part of the main window: the whole of it is made for it.)
            #[cfg(feature = "shot")]
            if std::env::var_os("BLOXKEEP_PIC_LOG").is_some() && !crate::shell::parts::all().contains(&view) {
                eprintln!("[pic] asked for outside the parts, by {view:?}");
            }
            cx.notify(view);
        }
    }
}

const FAILED_RETRY: Duration = Duration::from_secs(60);
const FAILED_MAX: Duration = Duration::from_secs(30 * 60);
const GONE_RETRY: Duration = Duration::from_secs(60 * 60);

/// A picture waiting in the queue that no draw has asked for this long (scrolled away, the page left) is dropped
/// there, not fetched: asked for again, it is queued again.
const STALE: Duration = Duration::from_secs(20);

/// The time since the run started, in ms: when a draw last asked for a picture on its way.
fn ms_now() -> u64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_millis() as u64
}

/// How long a picture that failed `n` times in a row waits before it is asked again.
fn wait_after(n: u32, gone: bool) -> Duration {
    if gone {
        return GONE_RETRY;
    }
    FAILED_RETRY.saturating_mul(1 << n.saturating_sub(1).min(5)).min(FAILED_MAX)
}

/// A smaller copy of a picture, made for the pixels it takes on screen (see `pic_at`).
enum CopyState {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

struct Smaller {
    /// Its longer side in pixels (the key, with `look`: a picture's plain copies all keep its shape).
    long: u32,
    /// A banner copy (`banner_at`): how it fades and its own width and height in pixels; None for a plain copy.
    look: Option<(Fade, u32, u32)>,
    state: CopyState,
    used: Instant,
    /// Who waits for it while it is made.
    askers: Askers,
}

/// How a banner copy of a picture melts away (`banner_at`): from each side, the share of its width or height (in
/// hundredths) over which it goes from nothing to whole, and how much of it shows where whole (hundredths). The fade
/// is in the picture's own pixels, so it melts into whatever is under it: a dark panel, a light one, glass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fade {
    pub left: u8,
    pub right: u8,
    pub top: u8,
    pub foot: u8,
    pub most: u8,
    /// Laid on a dark ground: a bright picture is shown fainter there (a white house glared off a charcoal card), as a
    /// dark one is on a light ground.
    pub dark: bool,
}

/// Whether two copies are of one kind (plain, or a banner that fades the same way), whatever their size.
fn same_kind(a: Option<(Fade, u32, u32)>, b: Option<(Fade, u32, u32)>) -> bool {
    a.map(|l| l.0) == b.map(|l| l.0)
}

/// A copy not drawn for this long while another size of the same picture was drawn after it is let go (a window
/// dragged wider makes a new size every few pixels; the old ones are off screen).
const SUPERSEDED: Duration = Duration::from_secs(10);
/// A copy far out of view this long, its pixels still held, goes (`drop_far`).
const FAR: Duration = Duration::from_secs(20);

/// Past this many pictures kept, the ones no draw has asked for in IDLE are let go (their decoded copy in GPUI's cache
/// and their place on each window's atlas too), oldest first, down to KEEP. A picture asked for lately is never let go,
/// however many there are (a page of 650 friends keeps all 650): a picture on screen is asked for by every draw, and the
/// arrival that runs this came from a draw moments before. One let go and wanted again comes back from this PC's copy
/// (cache/pictures) in a few milliseconds. Without this every picture ever shown (a shop browsed for an hour) stayed
/// decoded in memory for the whole run.
const MAX_READY: usize = 600;
const KEEP: usize = 400;
const IDLE: Duration = Duration::from_secs(600);

/// A picture no window has drawn for this long is let go, however few are kept: its bytes, its sized copies, GPUI's
/// decoded copy and its place on the window's atlas. Measured on a real PC (2026-11-15, twenty minutes of browsing
/// the Roblox tab on the plain Dark theme): 428 MB, of which 62 atlas textures of 4 MB each and ~380 MB of heap,
/// nearly all pictures of pages left minutes before (the same build showing one page: 98 MB, 2 textures). The count
/// rule above only started past 600 pictures and ten minutes, so nothing was ever let go in a normal sitting. One
/// wanted again comes back from this PC's copy (cache/pictures) in a few milliseconds.
const AWAY: Duration = Duration::from_secs(45);
/// How often the pictures away are looked for, and how long the windows get to draw (and so ask for what they show)
/// before the look.
const SWEEP_EVERY: Duration = Duration::from_secs(10);
const SETTLE: Duration = Duration::from_millis(700);
/// Addresses that failed, kept so they aren't asked again and again; past this many the list starts over.
const MAX_FAILED: usize = 2000;

type Fetched = (Vec<u8>, Option<u32>, Option<(u32, u32)>);

/// How a fetch ended.
enum Got {
    Bytes(Fetched),
    /// Not had; true when the server said it isn't there (a 4xx other than "too many"), not worth asking soon.
    Failed(bool),
    /// Left in the queue too long unasked: not fetched.
    Dropped,
}

type Job = (String, oneshot::Sender<Got>, Arc<AtomicU64>);

/// The pictures waiting: taken newest first, so what was asked last (the page as it is now) comes before what a
/// scroll left behind.
struct Queue {
    jobs: Mutex<Vec<Job>>,
    ready: Condvar,
}

pub struct Images {
    slots: HashMap<String, Slot>,
    /// Each picture's smaller copies, by its address.
    copies: HashMap<String, Vec<Smaller>>,
    /// Pictures whose copies keep their pixels in memory: one was wanted again where it wasn't (drawn in two windows,
    /// or the graphics card started over), and letting go again would make it again and again.
    keep_pixels: std::collections::HashSet<String>,
    /// Where each picture drawn from a copy was last painted: in or near the part of the window it shows in, or far out
    /// of it (a tile scrolled far away); since when it is so, and when it was last painted (see `copy`).
    seen: HashMap<String, (bool, Instant, Instant)>,
    queue: Arc<Queue>,
}

impl Global for Images {}

/// How many pictures load from the web at once.
const WORKERS: usize = 12;
/// How many read the pictures this PC has (kept copies, files, data addresses) at once: a lane of their own, so a kept
/// face never waits behind downloads. In one lane, twelve hung downloads (no answer for 20 s, three goes each) held
/// every loader and pictures already on the PC waited the whole time.
const NEAR_WORKERS: usize = 3;

pub fn init(cx: &mut App) {
    let queue = Arc::new(Queue { jobs: Mutex::new(Vec::new()), ready: Condvar::new() });
    let web = Arc::new(Queue { jobs: Mutex::new(Vec::new()), ready: Condvar::new() });
    // Its connections stay open between pictures, one per worker and server: ureq keeps only one per server unless
    // told, so every other worker paid a new TLS handshake for each picture.
    let agent = crate::net::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("Bloxkeep")
        .max_idle_connections(64)
        .max_idle_connections_per_host(WORKERS)
        .build();
    // Every picture is asked of the near lane first; one only the web has goes on to the web lane.
    for i in 0..NEAR_WORKERS {
        let (queue, web) = (queue.clone(), web.clone());
        let _ = crate::threads::keep(&format!("pictures-near-{i}"), move || {
            let (url, done, asked) = take(&queue);
            if ms_now().saturating_sub(asked.load(Ordering::Relaxed)) > STALE.as_millis() as u64 {
                let _ = done.send(Got::Dropped);
                return true;
            }
            match fetch_near(&url) {
                Some(got) => finish(url, done, got),
                None => {
                    web.jobs.hold().push((url, done, asked));
                    web.ready.notify_one();
                }
            }
            true
        });
    }
    for i in 0..WORKERS {
        let web = web.clone();
        let agent = agent.clone();
        // One round a picture (threads::keep: a picture whose bytes panic a decoder costs that picture, not the loader).
        let _ = crate::threads::keep(&format!("pictures-{i}"), move || {
            let (url, done, asked) = take(&web);
            if ms_now().saturating_sub(asked.load(Ordering::Relaxed)) > STALE.as_millis() as u64 {
                let _ = done.send(Got::Dropped);
                return true;
            }
            let got = fetch(&agent, &url);
            finish(url, done, got);
            true
        });
    }
    let _ = crate::threads::own("pictures-prune", prune_often);
    cx.set_global(Images { slots: HashMap::new(), copies: HashMap::new(), keep_pixels: Default::default(), seen: HashMap::new(), queue });
    // Every SWEEP_EVERY: when something may be away, every window is drawn once (a window standing still asks for
    // nothing, so its pictures would look away too), and what none of them asked for in AWAY is let go. A window
    // hidden in the tray or minimized doesn't draw: its pictures go too, and come back when it is shown.
    // BLOXKEEP_SHOT_HIDE=n: a hidden run minimizes its windows after n seconds (to measure what hiding lets go).
    #[cfg(feature = "shot")]
    if let Some(secs) = std::env::var("BLOXKEEP_SHOT_HIDE").ok().and_then(|v| v.parse::<u64>().ok()) {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_secs(secs)).await;
            cx.update(|cx| {
                for w in cx.windows() {
                    let _ = w.update(cx, |_, window, _| window.minimize_window());
                }
                eprintln!("windows minimized");
            });
        })
        .detach();
    }
    // (A moment after the start, out of its way.)
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(8)).await;
        cx.update(|_| crate::effect::at_start());
    })
    .detach();
    // Pictures wanted where their pixels aren't any more (RenderImage::discard_after_upload): made again, and the
    // windows drawn with them.
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            cx.update(|cx| {
                crate::crisp::retired(cx);
                crate::pages::deco::sweep(cx);
                crate::effect::sweep(cx);
                crate::living::sweep();
            });
            let lost = gpui_kit::take_lost_images();
            if !lost.is_empty() {
                cx.update(|cx| {
                    self::lost(&lost, cx);
                    crate::scene::lost(&lost, cx);
                    crate::effect::lost(&lost, cx);
                    // (Drawn from a file or address, `img(path)`: gpui's img.rs.)
                    gpui_kit::forget_lost_resources(&lost, cx);
                    cx.refresh_windows();
                });
            }
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        let mut hidden_since = None;
        loop {
            cx.background_executor().timer(SWEEP_EVERY).await;
            let asked = Instant::now();
            // A quick taskbar toggle must not race an aggressive sweep. The usual size caps
            // still apply. Trim only after two consecutive observations of a hidden window.
            let hidden = cx.update(|cx| none_on_screen(cx));
            if hidden {
                if asked.duration_since(*hidden_since.get_or_insert(asked)) < SWEEP_EVERY {
                    continue;
                }
                cx.update(|cx| {
                    // What the window showed when it left stays (the pictures of its last frame, drawn within a second of
                    // the newest): it comes back at once as it was, with nothing to fetch, decode or upload again. All
                    // the rest goes. (It used to let every picture go and push the whole process's memory out to the page
                    // file, K32EmptyWorkingSet: Task Manager's number fell, but the memory was the same, and bringing the
                    // window back read it all in again and made every picture again, slow and stepped. Windows takes
                    // from a window in the background by itself when Roblox needs the room.)
                    if let Some(last) = last_drawn(cx.global::<Images>()) {
                        trim(cx, Some(last + AWAY - Duration::from_secs(1)));
                    }
                    #[cfg(feature = "shot")]
                    if std::env::var("BLOXKEEP_SHOT_MEM").is_ok() {
                        let (n, bytes, copies, pixels) = held(cx);
                        eprintln!("hidden: pictures kept: {n} ({} KB as fetched), {copies} sized copies ({} KB of pixels)", bytes / 1024, pixels / 1024);
                    }
                });
                continue;
            }
            hidden_since = None;
            cx.update(|cx| drop_far(cx));
            let some = cx.update(|cx| {
                let some = may_be_away(cx.global::<Images>(), asked);
                if some {
                    crate::motion::refresh_others(cx);
                }
                some
            });
            if !some {
                continue;
            }
            // (The main window's parts one after another, each in a frame of its own: all in one was a frame twice as
            // long as a fast screen's, once a minute on a page left open.)
            for part in crate::shell::parts::all() {
                cx.update(|cx| cx.notify(part));
                cx.background_executor().timer(Duration::from_millis(30)).await;
            }
            cx.background_executor().timer(SETTLE).await;
            cx.update(|cx| {
                if none_on_screen(cx) { return; }
                trim(cx, Some(asked));
                // BLOXKEEP_SHOT_MEM=1: a hidden run says what is kept after each look.
                #[cfg(feature = "shot")]
                if std::env::var("BLOXKEEP_SHOT_MEM").is_ok() {
                    let (n, bytes, copies, pixels) = held(cx);
                    eprintln!("pictures kept: {n} ({} KB as fetched), {copies} sized copies ({} KB of pixels)", bytes / 1024, pixels / 1024);
                }
            });
        }
    })
    .detach();
}

thread_local! {
    /// Pictures the app draws itself (the logo, the Home banner, decorations, the 3D avatar: `made`), by image: what
    /// kind, and the picture while it lives.
    static MADE: std::cell::RefCell<HashMap<gpui_kit::ImageId, (&'static str, std::sync::Weak<RenderImage>)>> = Default::default();
    /// Kinds of those that were wanted again where their pixels weren't: made keeping them from then on.
    static MADE_KEEP: std::cell::RefCell<std::collections::HashSet<&'static str>> = Default::default();
    /// Those wanted again where their pixels weren't: made again by whoever keeps them (`made_lost`).
    static MADE_LOST: std::cell::RefCell<std::collections::HashSet<gpui_kit::ImageId>> = Default::default();
}

/// A picture the app drew itself (`kind` names what it is): its pixels leave memory once on the graphics card, as the
/// pictures from the web do. Every such picture kept its pixels here as well, for as long as it was shown (the Home
/// banner 1.9 MB, a decoration's frames 4.6 MB, each picture of the 3D avatar up to 5 MB). Wanted again where they
/// aren't (another window, or the graphics card started over), it is `made_lost` and that kind keeps them from then on.
pub fn made(kind: &'static str, picture: RenderImage) -> Arc<RenderImage> {
    gpui_kit::label_picture(picture.id, kind);
    if MADE_KEEP.with(|k| k.borrow().contains(kind)) {
        return Arc::new(picture);
    }
    let picture = Arc::new(picture.discard_after_upload());
    MADE.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() >= 256 {
            m.retain(|_, (_, p)| p.strong_count() > 0);
        }
        m.insert(picture.id, (kind, Arc::downgrade(&picture)));
    });
    picture
}

/// Whether this picture `made` was wanted where its pixels weren't: whoever keeps it makes it again.
pub fn made_lost(picture: &Arc<RenderImage>) -> bool {
    MADE_LOST.with(|l| !l.borrow().is_empty() && l.borrow().contains(&picture.id))
}

/// Sized copies whose pixels went to the graphics card and are wanted again where they aren't (another window, or the
/// card started over): let go everywhere, made again as the window next asks.
fn lost(ids: &[gpui_kit::ImageId], cx: &mut App) {
    // (The app's own pictures among them: off every window, and made again, keeping their pixels, where they are kept.)
    let mut own = Vec::new();
    MADE.with(|m| {
        let m = m.borrow();
        for id in ids {
            if let Some((kind, p)) = m.get(id) {
                MADE_KEEP.with(|k| k.borrow_mut().insert(*kind));
                MADE_LOST.with(|l| l.borrow_mut().insert(*id));
                own.extend(p.upgrade());
            }
        }
    });
    for p in own {
        cx.drop_image(p, None);
    }
    let mut gone = Vec::new();
    let images = cx.global_mut::<Images>();
    for (url, list) in images.copies.iter_mut() {
        list.retain(|c| match &c.state {
            CopyState::Ready(r) if ids.contains(&r.id) => {
                gone.push(r.clone());
                images.keep_pixels.insert(url.clone());
                false
            }
            _ => true,
        });
    }
    for r in gone {
        cx.drop_image(r, None);
    }
    // The pictures themselves, as GPUI decoded them to draw: their pixels go once on the graphics card too
    // (gpui assets.rs, for_drawing). Wanted where they aren't: decoded again, keeping them from now on.
    let sources = gpui_kit::lost_sources(ids);
    if sources.is_empty() {
        return;
    }
    for id in &sources {
        gpui_kit::keep_pixels_of(*id);
    }
    let originals: Vec<Arc<Image>> = cx
        .global::<Images>()
        .slots
        .values()
        .filter_map(|s| match s {
            Slot::Ready(i, ..) if sources.contains(&i.id) => Some(i.clone()),
            _ => None,
        })
        .collect();
    for window in cx.windows() {
        let _ = window.update(cx, |_, window, cx| {
            for i in &originals {
                if let Some(drawn) = i.clone().get_render_image(window, cx) {
                    let _ = window.drop_image(drawn);
                }
            }
        });
    }
    for i in originals {
        i.remove_asset(cx);
    }
}

/// What is kept now: the pictures and their bytes as fetched, the sized copies and their pixels' bytes (a shot's BLOXKEEP_SHOT_MEM).
#[cfg(feature = "shot")]
pub fn held(cx: &App) -> (usize, u64, usize, u64) {
    let images = cx.global::<Images>();
    let (mut n, mut bytes, mut copies, mut pixels) = (0, 0u64, 0, 0u64);
    for s in images.slots.values() {
        if let Slot::Ready(i, ..) = s {
            n += 1;
            bytes += i.bytes.len() as u64;
        }
    }
    for c in images.copies.values().flatten() {
        if let CopyState::Ready(r) = &c.state {
            copies += 1;
            let size = r.size(0);
            pixels += size.width.0.max(0) as u64 * size.height.0.max(0) as u64 * 4;
        }
    }
    (n, bytes, copies, pixels)
}

/// When the newest picture or copy was last asked for: the last frame any window drew.
fn last_drawn(images: &Images) -> Option<Instant> {
    let slots = images.slots.values().filter_map(|s| if let Slot::Ready(_, _, used, _) = s { Some(*used) } else { None });
    let copies = images.copies.values().flatten().filter(|c| matches!(c.state, CopyState::Ready(_))).map(|c| c.used);
    slots.chain(copies).max()
}

/// No window of the app is on screen: each hidden or minimized (Win32's own answer, by its handle).
fn none_on_screen(cx: &mut App) -> bool {
    let mut any = false;
    let mut shown = false;
    for w in cx.windows() {
        let _ = w.update(cx, |_, window, _| {
            any = true;
            if let Some(h) = crate::hwnd_of(window) {
                let h = h as windows_sys::Win32::Foundation::HWND;
                // SAFETY: plain queries of our own window's handle.
                if unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(h) != 0 && windows_sys::Win32::UI::WindowsAndMessaging::IsIconic(h) == 0 } {
                    shown = true;
                }
            } else {
                shown = true;
            }
        });
    }
    any && !shown
}

/// Whether a picture or a copy was last asked for more than AWAY before `asked`.
fn may_be_away(images: &Images, asked: Instant) -> bool {
    images.slots.values().any(|s| matches!(s, Slot::Ready(_, _, used, _) if *used + AWAY < asked))
        || images.copies.values().flatten().any(|c| matches!(c.state, CopyState::Ready(_)) && c.used + AWAY < asked)
}

/// The most kept, and how long a picture whose address isn't its content is trusted (Roblox's are: a new picture gets
/// a new address).
const DISK_MAX: u64 = 400 << 20;
const DISK_LIFE: Duration = Duration::from_secs(7 * 24 * 3600);

fn disk_name(url: &str) -> PathBuf {
    // A signed address on Roblox's servers (a private picture's) names its file by its path: the token after it is
    // new at each ask, and kept whole it made a new copy at every run.
    let url = if lasting(url) && url.contains("__token__=") { url.split('?').next().unwrap_or(url) } else { url };
    // FNV-1a over the address, twice with different seeds: a name that stays the same from build to build.
    let mut a: u64 = 0xcbf29ce484222325;
    let mut b: u64 = 0x84222325cbf29ce4;
    for &x in url.as_bytes() {
        a = (a ^ x as u64).wrapping_mul(0x100000001b3);
        b = (b ^ x as u64).wrapping_mul(0x100000001b3).rotate_left(5);
    }
    DISK.join(format!("{a:016x}{b:016x}"))
}

/// Roblox's picture servers name each picture by its content.
fn lasting(url: &str) -> bool {
    url.starts_with("https://") && url.split('/').nth(2).is_some_and(|h| h.ends_with(".rbxcdn.com"))
}

fn from_disk(url: &str) -> Option<Vec<u8>> {
    let path = disk_name(url);
    if !lasting(url) {
        let age = std::fs::metadata(&path).ok()?.modified().ok()?.elapsed().unwrap_or_default();
        if age > DISK_LIFE {
            return None;
        }
    }
    let b = std::fs::read(&path).ok()?;
    format_of(&b).is_some().then_some(b)
}

fn to_disk(url: &str, b: &[u8]) {
    let path = disk_name(url);
    let _ = std::fs::create_dir_all(&*DISK);
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, b).is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// A picture's bytes and its own colour, fetched (or read from the cache folder) on the calling thread: for pictures
/// drawn into one of the app's own (the Recap's wall of games).
pub fn fetch_bytes(url: &str) -> Option<(Vec<u8>, Option<u32>)> {
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder().build());
    let b = fetch(&AGENT, url).ok()?;
    format_of(&b)?;
    let tone = tones_of(&b).0;
    Some((b, tone))
}

/// Where a figure stands in a picture with a see-through ground (Roblox's whole-body pictures, which frame each
/// avatar their own way): the box round its opaque pixels, as shares of the picture's width and height (left, top,
/// right, bottom). `rgba` is the picture's pixels, four bytes each, alpha last.
pub fn figure_box(rgba: &[u8], w: u32, h: u32) -> Option<(f32, f32, f32, f32)> {
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return None;
    }
    let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
    for y in 0..h {
        let row = &rgba[y * w * 4..(y + 1) * w * 4];
        for x in 0..w {
            if row[x * 4 + 3] > 40 {
                l = l.min(x);
                r = r.max(x);
                t = t.min(y);
                b = b.max(y);
            }
        }
    }
    (r > l && b > t).then(|| (l as f32 / w as f32, t as f32 / h as f32, (r + 1) as f32 / w as f32, (b + 1) as f32 / h as f32))
}

/// `figure_box` of the picture at `url` (fetched).
pub fn figure_box_at(url: &str) -> Option<(f32, f32, f32, f32)> {
    let (bytes, _) = fetch_bytes(url)?;
    let pic = image::load_from_memory(&bytes).ok()?.to_rgba8();
    figure_box(pic.as_raw(), pic.width(), pic.height())
}

/// Once a run, a little after it starts: the pictures kept longest go while the folder is over its size.
fn prune_often() {
    std::thread::sleep(Duration::from_secs(30));
    loop {
        prune();
        // A run kept open in the tray for days stays within DISK_MAX too.
        std::thread::sleep(Duration::from_secs(3600));
    }
}

fn prune() {
    let Ok(dir) = std::fs::read_dir(&*DISK) else { return };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = dir
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= DISK_MAX {
        return;
    }
    files.sort_by_key(|f| f.0);
    for (_, len, path) in files {
        if total <= DISK_MAX * 3 / 4 {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= len;
        }
    }
}

/// The picture's bytes, or whether the server said it isn't there (true) rather than failing a moment (false).
/// The next picture to load from a lane's list, waiting for one.
fn take(queue: &Queue) -> Job {
    // (A lock a panicking round held is taken over as it was left: the list is whole between rounds.)
    let mut jobs = queue.jobs.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        // The draw that asked last goes first (the page as it is now, not what a scroll left behind), and within one
        // draw the first asked first: taken from the list's end, a long table's pictures came from its foot up, and
        // the rows on screen got theirs last (a wiki's item icons).
        let next = (0..jobs.len()).max_by_key(|i| (jobs[*i].2.load(Ordering::Relaxed) / 96, std::cmp::Reverse(*i)));
        if let Some(i) = next {
            return jobs.remove(i);
        }
        jobs = queue.ready.wait(jobs).unwrap_or_else(|e| e.into_inner());
    }
}

/// A loaded (or failed) picture handed back, with its colours.
fn finish(url: String, done: oneshot::Sender<Got>, got: Result<Vec<u8>, bool>) {
    let _ = done.send(match got {
        Ok(b) => {
            let (tone, second) = tones_of(&b);
            if let Some(c2) = second {
                let mut book = SECOND.lock().unwrap_or_else(|e| e.into_inner());
                // (Past this many the book starts over: a picture drawn again is read again from the PC's copy.)
                if book.len() >= 4000 {
                    book.clear();
                }
                book.insert(url.clone(), c2);
            }
            let dims = dims_of(&b);
            Got::Bytes((b, tone, dims))
        }
        Err(gone) => {
            if url.starts_with("http") {
                crate::net::note_failed("Picture", &url, if gone { "not there or not a picture" } else { "no answer, asked again later" });
            }
            Got::Failed(gone)
        }
    });
}

/// A picture had without the web: a kept copy, a file, a data address (or a part of one). None when only the web has
/// it.
fn fetch_near(url: &str) -> Option<Result<Vec<u8>, bool>> {
    if let Some((sheet, part)) = url.split_once("#crop=") {
        return fetch_near(sheet).map(|got| got.and_then(|b| cut(&b, part).ok_or(true)));
    }
    if url.starts_with("http://") || url.starts_with("https://") {
        let started = Instant::now();
        let b = from_disk(url)?;
        log(url, started, "disk");
        return Some(Ok(b));
    }
    Some(fetch_local(url))
}

fn fetch(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, bool> {
    // A part of a sheet of many pictures ("…#crop=x,y,w,h", in the sheet's own pixels): the sheet (kept as any
    // picture is), cut.
    if let Some((sheet, part)) = url.split_once("#crop=") {
        return cut(&fetch(agent, sheet)?, part).ok_or(true);
    }
    let started = Instant::now();
    let web = url.starts_with("http://") || url.starts_with("https://");
    if web && let Some(b) = from_disk(url) {
        log(url, started, "disk");
        return Ok(b);
    }
    let got = fetch_now(agent, url);
    if web && let Some(b) = got.as_ref().ok().filter(|b| format_of(b).is_some()) {
        to_disk(url, b);
        log(url, started, "web");
    }
    got
}

/// The part `x,y,w,h` of a picture, as a PNG; None when it isn't a picture this app reads or the part lies outside it.
fn cut(bytes: &[u8], part: &str) -> Option<Vec<u8>> {
    let n: Vec<u32> = part.split(',').map(|v| v.trim().parse().ok()).collect::<Option<_>>()?;
    let [x, y, w, h] = n[..] else { return None };
    let sheet = image::load_from_memory(bytes).ok()?;
    if x >= sheet.width() || y >= sheet.height() || w == 0 || h == 0 {
        return None;
    }
    let piece = sheet.crop_imm(x, y, w.min(sheet.width() - x), h.min(sheet.height() - y));
    let mut out = std::io::Cursor::new(Vec::new());
    piece.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// BLOXKEEP_PIC_LOG=1: each picture's time printed (where it came from, how long it took).
fn log(url: &str, started: Instant, from: &str) {
    static ON: LazyLock<bool> = LazyLock::new(|| std::env::var("BLOXKEEP_PIC_LOG").is_ok());
    if *ON {
        eprintln!("[pic] {from} {:>5} ms {}", started.elapsed().as_millis(), url.chars().take(90).collect::<String>());
    }
}

fn fetch_now(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, bool> {
    if url.starts_with("http://") || url.starts_with("https://") {
        // A page of many pictures (an inventory shelf) has some of them refused or cut off now and then: each gets
        // three goes, a little apart. A server that says the picture isn't there (404, 403...) is not asked again.
        for round in 0..3u64 {
            if round > 0 {
                std::thread::sleep(std::time::Duration::from_millis(500 * round));
            }
            let r = match agent.get(url).call() {
                Ok(r) => r,
                Err(ureq::Error::Status(code, _)) if (400..500).contains(&code) && code != 408 && code != 429 => return Err(true),
                Err(_) => continue,
            };
            let mut bytes = Vec::new();
            if r.into_reader().take(16 << 20).read_to_end(&mut bytes).is_ok() && !bytes.is_empty() {
                return Ok(bytes);
            }
        }
        return Err(false);
    }
    fetch_local(url)
}

/// A data address or a file.
fn fetch_local(url: &str) -> Result<Vec<u8>, bool> {
    if let Some(rest) = url.strip_prefix("data:") {
        let (meta, body) = rest.split_once(',').ok_or(true)?;
        return if meta.ends_with(";base64") {
            base64::engine::general_purpose::STANDARD.decode(body).map_err(|_| true)
        } else {
            Ok(percent_encoding::percent_decode_str(body).collect())
        };
    }
    std::fs::read(url.strip_prefix("file:///").unwrap_or(url)).map_err(|_| true)
}

/// Whether these bytes are a picture this app reads.
pub fn is_picture(b: &[u8]) -> bool {
    format_of(b).is_some()
}

fn format_of(b: &[u8]) -> Option<ImageFormat> {
    Some(match b {
        [0x89, b'P', b'N', b'G', ..] => ImageFormat::Png,
        [0xff, 0xd8, ..] => ImageFormat::Jpeg,
        [b'G', b'I', b'F', ..] => ImageFormat::Gif,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => ImageFormat::Webp,
        [b'B', b'M', ..] => ImageFormat::Bmp,
        _ if b.iter().take(256).collect::<Vec<_>>().windows(4).any(|w| w == [&b'<', &b's', &b'v', &b'g']) => ImageFormat::Svg,
        _ => return None,
    })
}

/// That colour, and the picture's second one: the next most voted hue at least a sixth of the wheel away, when it has
/// a good share of the votes (a game's logo is often two colours: Blox Fruits' blue and orange). A game's name is
/// written in them (kit::game_name).
fn tones_of(b: &[u8]) -> (Option<u32>, Option<u32>) {
    let format = match format_of(b) {
        Some(ImageFormat::Png) => image::ImageFormat::Png,
        Some(ImageFormat::Webp) => image::ImageFormat::WebP,
        _ => return (None, None),
    };
    let Some(img) = image::load_from_memory_with_format(b, format).ok().map(|i| i.to_rgba8()) else { return (None, None) };
    let (w, h) = img.dimensions();
    let step = (w.max(h) / 48).max(1) as usize;
    // Twelve slices of the colour wheel: each pixel votes for its own with how vivid and bright it is.
    let mut votes = [(0f64, 0f64, 0f64, 0f64); 12];
    for y in (0..h).step_by(step) {
        for x in (0..w).step_by(step) {
            let p = img.get_pixel(x, y).0;
            if p[3] < 128 {
                continue;
            }
            let (r, g, bl) = (p[0] as f64 / 255., p[1] as f64 / 255., p[2] as f64 / 255.);
            let (mx, mn) = (r.max(g).max(bl), r.min(g).min(bl));
            let spread = mx - mn;
            if spread < 0.12 {
                continue;
            }
            let hue = if mx == r { ((g - bl) / spread).rem_euclid(6.) } else if mx == g { (bl - r) / spread + 2. } else { (r - g) / spread + 4. } * 60.;
            let k = spread * spread * mx;
            let v = &mut votes[((hue / 30.) as usize).min(11)];
            *v = (v.0 + k, v.1 + hue.to_radians().cos() * k, v.2 + hue.to_radians().sin() * k, v.3 + spread * k);
        }
    }
    let Some(first) = (0..12).max_by(|a, b| votes[*a].0.total_cmp(&votes[*b].0)).filter(|i| votes[*i].0 > 0.) else { return (None, None) };
    let apart = |i: usize| {
        let d = (i as i32 - first as i32).rem_euclid(12);
        d.min(12 - d) >= 2
    };
    let second = (0..12).filter(|i| apart(*i)).max_by(|a, b| votes[*a].0.total_cmp(&votes[*b].0)).filter(|i| votes[*i].0 >= 0.2 * votes[first].0);
    // A slice's colour: its hue at a fixed lightness and its own strength.
    let paint = |best: (f64, f64, f64, f64)| {
        let hue = best.2.atan2(best.1).to_degrees().rem_euclid(360.);
        let strength = (best.3 / best.0).clamp(0.45, 0.8);
        let light = 0.56;
        let chroma = (1. - (2. * light - 1f64).abs()) * strength;
        let x = chroma * (1. - ((hue / 60.).rem_euclid(2.) - 1.).abs());
        let (r, g, bl) = match (hue / 60.) as u32 {
            0 => (chroma, x, 0.),
            1 => (x, chroma, 0.),
            2 => (0., chroma, x),
            3 => (0., x, chroma),
            4 => (x, 0., chroma),
            _ => (chroma, 0., x),
        };
        let m = light - chroma / 2.;
        let byte = |v: f64| ((v + m).clamp(0., 1.) * 255.).round() as u32;
        byte(r) << 16 | byte(g) << 8 | byte(bl)
    };
    (Some(paint(votes[first])), second.map(|i| paint(votes[i])))
}

/// The second colours of the pictures fetched this run, by address (few and small: kept for the run).
static SECOND: LazyLock<Mutex<HashMap<String, u32>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The second colour of the picture at an address, once it has loaded (see `tones_of`).
pub fn tone2(url: &str) -> Option<u32> {
    SECOND.hold().get(url).copied()
}

/// `image`'s CatmullRom resize, a row at a time: `image` first fills a float copy as wide as the picture and as tall as
/// the result (16 bytes a pixel), 29 MB for one big game picture halved, and several were made at once: Rust's heap
/// went 88 -> 129 MB at a real start (alpha.16). Here only one float row is kept. The same weights as
/// `image` (each output pixel weighs the input pixels its widened kernel covers).
fn catmull_rom(src: &image::RgbaImage, w: u32, h: u32) -> image::RgbaImage {
    resize_part(src, (0, 0, src.width(), src.height()), w, h, Kernel::CatmullRom)
}

/// The filters `resize_part` weighs with, as `image`'s of the same names.
#[derive(Clone, Copy)]
pub(crate) enum Kernel {
    CatmullRom,
    Triangle,
}

/// The part `(x, y, width, height)` of `src` made `w`×`h`, a row at a time as `catmull_rom` (no cut copy of the part,
/// no float copy of the picture): the theme's picture (scene.rs) went through `image`'s crop and resize, and Rust's
/// heap rose by some 140 MB each time it was drawn in a large window (a 19.8 MB cut copy, an 80 MB float
/// copy at about 2860 x 1470).
pub(crate) fn resize_part(src: &image::RgbaImage, part: (u32, u32, u32, u32), w: u32, h: u32, kernel: Kernel) -> image::RgbaImage {
    // Per output pixel along one side: the first input pixel and the weights from it on, summing to 1.
    let weights = |from: u32, to: u32| -> Vec<(usize, Vec<f32>)> {
        let ratio = from as f32 / to as f32;
        let scale = ratio.max(1.);
        let support = match kernel {
            Kernel::CatmullRom => 2.,
            Kernel::Triangle => 1.,
        } * scale;
        let kernel = |x: f32| {
            let a = x.abs();
            match kernel {
                Kernel::CatmullRom => (if a < 1. { 9. * a * a * a - 15. * a * a + 6. } else if a < 2. { -3. * a * a * a + 15. * a * a - 24. * a + 12. } else { 0. }) / 6.,
                Kernel::Triangle => (1. - a).max(0.),
            }
        };
        (0..to)
            .map(|o| {
                let centre = (o as f32 + 0.5) * ratio;
                let left = ((centre - support).floor().max(0.) as usize).min(from as usize - 1);
                let right = ((centre + support).ceil() as usize).min(from as usize).max(left + 1);
                let mut ws: Vec<f32> = (left..right).map(|i| kernel((i as f32 - centre + 0.5) / scale)).collect();
                let sum: f32 = ws.iter().sum();
                if sum.abs() > f32::EPSILON {
                    ws.iter_mut().for_each(|v| *v /= sum);
                }
                (left, ws)
            })
            .collect()
    };
    let (iw, ih) = src.dimensions();
    let (px0, py0) = (part.0.min(iw.saturating_sub(1)), part.1.min(ih.saturating_sub(1)));
    let (sw, sh) = (part.2.clamp(1, iw - px0), part.3.clamp(1, ih - py0));
    let (w, h) = (w.max(1), h.max(1));
    let across = weights(sw, w);
    let down = weights(sh, h);
    let raw = src.as_raw();
    let (stride, from) = (iw as usize * 4, px0 as usize * 4);
    let width = sw as usize * 4;
    let mut row = vec![0f32; width];
    let mut out = image::RgbaImage::new(w, h);
    for (y, (top, wy)) in down.iter().enumerate() {
        row.iter_mut().for_each(|v| *v = 0.);
        for (k, &f) in wy.iter().enumerate() {
            let at = (py0 as usize + top + k) * stride + from;
            let line = &raw[at..at + width];
            for (acc, &v) in row.iter_mut().zip(line) {
                *acc += f * v as f32;
            }
        }
        for (x, (left, wx)) in across.iter().enumerate() {
            let mut px = [0f32; 4];
            for (j, &f) in wx.iter().enumerate() {
                let at = (left + j) * 4;
                for c in 0..4 {
                    px[c] += f * row[at + c];
                }
            }
            out.put_pixel(x as u32, y as u32, image::Rgba(px.map(|v| v.round().clamp(0., 255.) as u8)));
        }
    }
    out
}

/// A picture's size in pixels, read from its header, when a smaller copy can be made of it: not an SVG (GPUI draws
/// those at their size) nor a GIF (a copy would stop it moving).
fn dims_of(b: &[u8]) -> Option<(u32, u32)> {
    if matches!(format_of(b), None | Some(ImageFormat::Svg | ImageFormat::Gif)) {
        return None;
    }
    image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?.into_dimensions().ok().filter(|(w, h)| *w > 0 && *h > 0)
}

/// The picture made `w`×`h` pixels with a filter that weighs every pixel it covers (GPUI's own drawing samples four
/// pixels of the full picture, so a 150 px face shown at 45 px came out jagged): the colours weighed by their alpha, so
/// the see-through edge round an avatar doesn't darken. Kept as GPUI keeps pictures: blue, green, red, alpha, not
/// premultiplied.
pub(crate) fn shrink(bytes: &[u8], w: u32, h: u32, sigma: f32) -> Option<RenderImage> {
    let mut decoder = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let orientation = image::ImageDecoder::orientation(&mut decoder).ok()?;
    let mut picture = image::DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(orientation);
    let mut rgba = picture.into_rgba8();
    let (sw, sh) = rgba.dimensions();
    // A picture turned on its side by its EXIF note: the copy turns with it.
    let (w, h) = if sw != sh && (sw > sh) != (w > h) && w != h { (h, w) } else { (w, h) };
    for p in rgba.pixels_mut() {
        let a = p[3] as u32;
        for c in &mut p.0[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    // A picture many times bigger is first boxed down to twice the size (each pixel counted once, quick), so the
    // finer filter has little to do.
    if sw > w * 3 && sh > h * 3 {
        rgba = image::imageops::thumbnail(&rgba, w * 2, h * 2);
    }
    let mut out = catmull_rom(&rgba, w, h);
    // A blurred copy (sigma above 0): blurred while its colours are still weighed by their alpha.
    if sigma > 0. {
        out = image::imageops::fast_blur(&out, sigma);
    }
    for p in out.pixels_mut() {
        let a = p[3];
        for c in &mut p.0[..3] {
            let v = (*c).min(a);
            *c = if a == 0 { 0 } else { ((v as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 };
        }
        p.0.swap(0, 2);
    }
    Some(RenderImage::new(vec![image::Frame::new(out)]))
}

/// A banner copy of a picture: cut to `w`×`h` pixels from its middle (as ObjectFit::Cover would show it), then made
/// to melt away toward the sides `fade` names, in its own pixels (its alpha), so the same copy melts into any ground.
pub(crate) fn banner(bytes: &[u8], w: u32, h: u32, fade: Fade) -> Option<RenderImage> {
    let rgba = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (sw, sh) = rgba.dimensions();
    let (w, h) = (w.max(1), h.max(1));
    // (The part of the picture with the box's shape, from its middle.)
    let (pw, ph) = if sw as u64 * h as u64 > sh as u64 * w as u64 { (((sh as u64 * w as u64) / h as u64).max(1) as u32, sh) } else { (sw, ((sw as u64 * h as u64) / w as u64).max(1) as u32) };
    let mut out = resize_part(&rgba, ((sw - pw.min(sw)) / 2, (sh - ph.min(sh)) / 2, pw, ph), w, h, Kernel::CatmullRom);
    let smooth = |t: f32| {
        let t = t.clamp(0., 1.);
        t * t * (3. - 2. * t)
    };
    let side = |share: u8, at: f32| if share == 0 { 1. } else { smooth(at / (share as f32 / 100.)) };
    // How light the picture is, on the whole (0 to 1): the further from its ground, the fainter it is laid, so a white
    // picture on a dark card and a dark one on a light card stand out no more than the others.
    let n = (w as f64 * h as f64).max(1.);
    let luma = (out.pixels().map(|p| 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64).sum::<f64>() / n / 255.) as f32;
    let off = if fade.dark { luma - 0.32 } else { 0.68 - luma };
    let most = fade.most as f32 / 100. * (1. - 0.9 * off.max(0.)).clamp(0.55, 1.);
    for (x, y, p) in out.enumerate_pixels_mut() {
        let (fx, fy) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
        let a = most * side(fade.left, fx) * side(fade.right, 1. - fx) * side(fade.top, fy) * side(fade.foot, 1. - fy);
        p[3] = (p[3] as f32 * a).round().clamp(0., 255.) as u8;
        // (Kept as GPUI keeps pictures: blue, green, red, alpha, not premultiplied.)
        p.0.swap(0, 2);
    }
    Some(RenderImage::new(vec![image::Frame::new(out)]))
}

/// The longer side, in pixels, of the copy a box of `bw`×`bh` pixels wants of a `w`×`h` picture filling it (as
/// ObjectFit::Cover), or None when the picture is near that size already. Rounded up to a step, so a box that grows
/// a few pixels at a time (a window dragged wider) doesn't ask for a new copy each frame.
fn copy_long(w: u32, h: u32, bw: f32, bh: f32) -> Option<u32> {
    let f = (bw / w as f32).max(bh / h as f32);
    if !(f > 0. && f < 0.8) {
        return None;
    }
    let long = (w.max(h) as f32 * f).ceil().max(1.) as u32;
    let step = if long <= 128 { 8 } else if long <= 256 { 16 } else { 32 };
    Some(long.div_ceil(step) * step).filter(|l| *l < w.max(h))
}

fn copy_dims(w: u32, h: u32, long: u32) -> (u32, u32) {
    let k = long as f64 / w.max(h) as f64;
    (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1))
}

enum Use {
    Copy(Arc<RenderImage>),
    Original,
    Wait,
}

/// The copy of the picture at `url` whose longer side is `long` pixels: made off the UI thread the first time, and
/// meanwhile the nearest size already made (else nothing, for a moment, rather than the jagged original).
///
/// `near`: as it is painted, whether its box is in or near the part of the window it shows in (None as it is laid out).
/// A copy is made only for a picture painted near view: one far out of it (a tile of a long list scrolled far away)
/// waits until it comes near. Made for every tile of a list, the copies of those never drawn kept their pixels, as only
/// a drawn one gives them to the graphics card: on a real PC, 491 copies and 79 MB of pixels after a few pages of games
/// (error.log, 2026-11-20).
fn copy(url: &str, long: u32, original: &Arc<Image>, (w, h): (u32, u32), sigma: f32, look: Option<(Fade, u32, u32)>, near: Option<bool>, cx: &mut App) -> Use {
    let now = Instant::now();
    let images = cx.global_mut::<Images>();
    if let Some(near) = near {
        match images.seen.get_mut(url) {
            Some(s) if s.0 == near => s.2 = now,
            Some(s) => *s = (near, now, now),
            None => {
                images.seen.insert(url.to_string(), (near, now, now));
            }
        }
    }
    // (Laid out: near when painted near the last time.)
    let may_make = near.unwrap_or_else(|| images.seen.get(url).is_some_and(|s| s.0));
    // (A shot comparing with copies made for every picture, near or not: BLOXKEEP_SHOT_ALL_COPIES.)
    #[cfg(feature = "shot")]
    let may_make = may_make || std::env::var_os("BLOXKEEP_SHOT_ALL_COPIES").is_some();
    if !images.copies.contains_key(url) {
        images.copies.insert(url.to_string(), Vec::new());
    }
    let Some(copies) = images.copies.get_mut(url) else { return Use::Original };
    match copies.iter_mut().find(|c| c.long == long && c.look == look) {
        Some(c) => {
            c.used = now;
            match &c.state {
                CopyState::Ready(r) => return Use::Copy(r.clone()),
                CopyState::Failed => return Use::Original,
                CopyState::Loading => c.askers.note(),
            }
        }
        None if may_make => {
            let askers = Askers::default();
            askers.note();
            copies.push(Smaller { long, look, state: CopyState::Loading, used: now, askers });
            let discard = !images.keep_pixels.contains(url);
            let bytes = original.clone();
            let (cw, ch) = copy_dims(w, h, long);
            let made = cx.background_executor().spawn(async move {
                match look {
                    Some((fade, bw, bh)) => banner(&bytes.bytes, bw, bh, fade),
                    None => shrink(&bytes.bytes, cw, ch, sigma),
                }
            });
            let key = url.to_string();
            cx.spawn(async move |cx| {
                let made = made.await;
                let _ = cx.update(|cx| {
                    let images = cx.global_mut::<Images>();
                    // Let go meanwhile (its picture was): dropped with it.
                    let Some(c) = images.copies.get_mut(&key).and_then(|l| l.iter_mut().find(|c| c.long == long && c.look == look)) else { return };
                    c.state = match made {
                        // (Its pixels go once they are on the graphics card: kept there, not twice; `lost` if wanted
                        // again where they aren't.)
                        Some(r) => {
                            gpui_kit::label_picture(r.id, if discard { "copy" } else { "copy (kept)" });
                            CopyState::Ready(Arc::new(if discard { r.discard_after_upload() } else { r }))
                        }
                        None => CopyState::Failed,
                    };
                    let askers = c.askers.clone();
                    came(&askers, cx);
                });
            })
            .detach();
        }
        None => {}
    }
    let copies = cx.global_mut::<Images>().copies.get_mut(url);
    let nearest = copies.and_then(|l| {
        // (Of the same kind: a plain picture is never shown for a banner that melts away, nor the other way round.)
        l.iter_mut().filter(|c| matches!(c.state, CopyState::Ready(_)) && same_kind(c.look, look)).min_by_key(|c| c.long.abs_diff(long))
    });
    match nearest {
        Some(c) => {
            c.used = now;
            match &c.state {
                CopyState::Ready(r) => Use::Copy(r.clone()),
                _ => Use::Wait,
            }
        }
        None => Use::Wait,
    }
}

/// For error.log's memory line: the pictures kept, their files' bytes (as fetched, not decoded), and the smaller
/// copies made of them.
pub fn kept(cx: &App) -> (usize, usize, usize) {
    let Some(images) = cx.try_global::<Images>() else { return (0, 0, 0) };
    let (mut n, mut bytes) = (0, 0);
    for s in images.slots.values() {
        if let Slot::Ready(image, ..) = s {
            n += 1;
            bytes += image.bytes.len();
        }
    }
    (n, bytes, images.copies.values().map(Vec::len).sum())
}

/// The own colour of the picture at an address, once it has loaded (asking starts the load).
pub fn tone(url: &str, cx: &mut App) -> Option<u32> {
    pic(url, cx)?;
    match cx.global::<Images>().slots.get(url) {
        Some(Slot::Ready(_, tone, _, _)) => *tone,
        _ => None,
    }
}

/// Lets go of the pictures not asked for longest once more than MAX_READY are kept, and starts the failed list over
/// past MAX_FAILED; the smaller copies the same way, and also those whose picture went, and those not drawn for
/// SUPERSEDED while another size of theirs was drawn since. Run outside any window's drawing (a picture's arrival), so
/// every window's atlas can be reached. Says whether any went: a part kept as drawn may still show it.
fn trim(cx: &mut App, asked: Option<Instant>) -> bool {
    let images = cx.global_mut::<Images>();
    // (The pictures away: every window drew after `asked`, so one last asked for more than AWAY before it is on none.)
    let away = |used: Instant| asked.is_some_and(|a| used + AWAY < a);
    let failed = images.slots.values().filter(|s| matches!(s, Slot::Failed(..))).count();
    if failed > MAX_FAILED {
        images.slots.retain(|_, s| !matches!(s, Slot::Failed(..)));
    }
    let now = Instant::now();
    let count = images.slots.values().filter(|s| matches!(s, Slot::Ready(..))).count();
    let mut gone: Vec<Arc<Image>> = Vec::new();
    if asked.is_some() {
        let keys: Vec<String> = images.slots.iter().filter_map(|(k, s)| matches!(s, Slot::Ready(_, _, used, _) if away(*used)).then(|| k.clone())).collect();
        for k in keys {
            if let Some(Slot::Ready(i, _, _, _)) = images.slots.remove(&k) {
                gone.push(i);
            }
        }
        let kept: std::collections::HashSet<u64> = images.slots.values().filter_map(|s| if let Slot::Ready(i, _, _, _) = s { Some(i.id) } else { None }).collect();
        gone.retain(|i| !kept.contains(&i.id));
    } else if count > MAX_READY {
        let mut idle: Vec<(Instant, String)> = images
            .slots
            .iter()
            .filter_map(|(k, s)| match s {
                Slot::Ready(_, _, used, _) if now.duration_since(*used) >= IDLE => Some((*used, k.clone())),
                _ => None,
            })
            .collect();
        idle.sort_unstable_by_key(|(used, _)| *used);
        gone = idle
            .iter()
            .take(count.saturating_sub(KEEP))
            .filter_map(|(_, k)| match images.slots.remove(k) {
                Some(Slot::Ready(i, _, _, _)) => Some(i),
                _ => None,
            })
            .collect();
        // Two addresses with the same bytes share one decoded picture in GPUI (its id is the bytes' hash): one still
        // kept keeps it drawn.
        let kept: std::collections::HashSet<u64> = images.slots.values().filter_map(|s| if let Slot::Ready(i, _, _, _) = s { Some(i.id) } else { None }).collect();
        gone.retain(|i| !kept.contains(&i.id));
    }
    // The copies. One whose picture isn't kept can't be drawn (pic_at needs the picture first).
    let mut gone_copies: Vec<Arc<RenderImage>> = Vec::new();
    let slots = &images.slots;
    images.copies.retain(|url, list| {
        let kept = matches!(slots.get(url.as_str()), Some(Slot::Ready(..)));
        // (Another size drawn since takes a copy's place only if it is of the same kind: a banner and the plain
        // picture are drawn side by side, neither in place of the other.)
        let latest = |look: Option<(Fade, u32, u32)>| list.iter().filter(|c| same_kind(c.look, look)).map(|c| c.used).max();
        let latest: Vec<Option<Instant>> = list.iter().map(|c| latest(c.look)).collect();
        let mut at = 0;
        list.retain_mut(|c| {
            let latest = latest[at];
            at += 1;
            if matches!(c.state, CopyState::Loading) {
                return true;
            }
            let idle = now.duration_since(c.used);
            let superseded = idle >= SUPERSEDED && latest.is_some_and(|l| l > c.used);
            if kept && !superseded && !away(c.used) {
                return true;
            }
            if let CopyState::Ready(r) = &c.state {
                gone_copies.push(r.clone());
            }
            false
        });
        !list.is_empty()
    });
    let ready = images.copies.values().flatten().filter(|c| matches!(c.state, CopyState::Ready(_))).count();
    if ready > MAX_READY {
        let mut idle: Vec<(Instant, String, u32, Option<(Fade, u32, u32)>)> = images
            .copies
            .iter()
            .flat_map(|(k, l)| l.iter().map(move |c| (k, c)))
            .filter(|(_, c)| matches!(c.state, CopyState::Ready(_)) && now.duration_since(c.used) >= IDLE)
            .map(|(k, c)| (c.used, k.clone(), c.long, c.look))
            .collect();
        idle.sort_unstable_by_key(|(used, _, _, _)| *used);
        for (_, k, long, look) in idle.into_iter().take(ready.saturating_sub(KEEP)) {
            if let Some(list) = images.copies.get_mut(&k)
                && let Some(at) = list.iter().position(|c| c.long == long && c.look == look)
                && let CopyState::Ready(r) = list.remove(at).state
            {
                gone_copies.push(r);
            }
        }
        images.copies.retain(|_, l| !l.is_empty());
    }
    if gone.is_empty() && gone_copies.is_empty() {
        return false;
    }
    for window in cx.windows() {
        let _ = window.update(cx, |_, window, cx| {
            for i in &gone {
                if let Some(drawn) = i.clone().get_render_image(window, cx) {
                    let _ = window.drop_image(drawn);
                }
            }
            for r in &gone_copies {
                let _ = window.drop_image(r.clone());
            }
        });
    }
    for i in gone {
        i.remove_asset(cx);
    }
    true
}

/// A picture (or a copy of one) came or failed: the views that asked for it are drawn again; all of every window when
/// others were let go for it.
fn came(askers: &Askers, cx: &mut App) {
    if trim(cx, None) {
        #[cfg(feature = "shot")]
        if std::env::var_os("BLOXKEEP_PIC_LOG").is_some() {
            eprintln!("[pic] others let go");
        }
        cx.refresh_windows();
    } else {
        askers.tell(cx);
    }
}

/// Whether a box is in or near the part of the window it shows in: within that part's own width and height of it.
fn near_view(at: gpui_kit::Bounds<gpui_kit::Pixels>, shown: gpui_kit::Bounds<gpui_kit::Pixels>) -> bool {
    let around = gpui_kit::Bounds::new(shown.origin - gpui_kit::point(shown.size.width, shown.size.height), gpui_kit::size(shown.size.width * 3., shown.size.height * 3.));
    at.intersects(&around)
}

/// Copies of pictures far out of view for `FAR` that still hold their pixels (never drawn, so never given to the
/// graphics card) go; made again as their picture comes near (`copy`).
fn drop_far(cx: &mut App) {
    #[cfg(feature = "shot")]
    if std::env::var_os("BLOXKEEP_SHOT_ALL_COPIES").is_some() {
        return;
    }
    let now = Instant::now();
    let images = cx.global_mut::<Images>();
    let mut gone: Vec<Arc<RenderImage>> = Vec::new();
    for (url, list) in images.copies.iter_mut() {
        // (Far for FAR and still painted lately: on the page, out of view. Not painted at all: the sweep's own rules.)
        let Some(&(false, since, last)) = images.seen.get(url.as_str()) else { continue };
        if now.duration_since(since) < FAR || now.duration_since(last) > FAR {
            continue;
        }
        list.retain(|c| match &c.state {
            CopyState::Ready(r) if r.holds_pixels() => {
                gone.push(r.clone());
                false
            }
            _ => true,
        });
    }
    images.copies.retain(|_, l| !l.is_empty());
    // (Places not painted for a long time: forgotten.)
    images.seen.retain(|_, s| now.duration_since(s.2) < Duration::from_secs(600));
    if gone.is_empty() {
        return;
    }
    for window in cx.windows() {
        let _ = window.update(cx, |_, window, _| {
            for r in &gone {
                let _ = window.drop_image(r.clone());
            }
        });
    }
}

/// The picture at an address for a box of `w`×`h` logical px that it fills (ObjectFit::Cover; a square box for a
/// face or an icon), once it has loaded; asking starts the load. A picture much bigger than the box's pixels on this
/// window's screen is drawn from a copy made at those pixels (see `shrink`), kept per size; one near its size as it is.
pub fn pic_at(url: &str, w: f32, h: f32, cx: &mut App) -> Option<ImageSource> {
    let original = pic(url, cx)?;
    let dims = match cx.global::<Images>().slots.get(url) {
        Some(Slot::Ready(_, _, _, dims)) => *dims,
        _ => None,
    };
    let Some(dims) = dims else { return Some(ImageSource::Image(original)) };
    let key = url.to_string();
    let load = move |window: &mut Window, cx: &mut App| -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let scale = window.scale_factor();
        // (A picture shown at about its own size gets a copy at that size too, not GPUI's own decoded picture: a copy's
        // pixels leave memory once on the graphics card, GPUI's stay.)
        let long = copy_long(dims.0, dims.1, w * scale, h * scale).unwrap_or(dims.0.max(dims.1));
        let near = gpui_kit::painting_view().map(|(at, shown)| near_view(at, shown));
        let made = copy(&key, long, &original, dims, 0., None, near, cx);
        match made {
            Use::Copy(r) => Some(Ok(r)),
            Use::Original => original.clone().use_render_image(window, cx).map(Ok),
            Use::Wait => None,
        }
    };
    Some(ImageSource::Custom(Arc::new(load)))
}

/// The picture at an address as a banner for a box of `w`×`h` logical px: cut to the box's shape from its middle and
/// melting away as `fade` says (see `banner`), made off the UI thread at the box's pixels on this window's screen and
/// kept and let go as the other copies are. Nothing while it loads, nor for a picture that can't be cut (an SVG, a
/// GIF): a banner is never shown whole without its fade. Draw it with ObjectFit::Cover (a size made for a box a few
/// pixels off, shown meanwhile, keeps its shape).
pub fn banner_at(url: &str, w: f32, h: f32, fade: Fade, cx: &mut App) -> Option<ImageSource> {
    let original = pic(url, cx)?;
    let dims = match cx.global::<Images>().slots.get(url) {
        Some(Slot::Ready(_, _, _, dims)) => *dims,
        _ => None,
    }?;
    let key = url.to_string();
    let load = move |window: &mut Window, cx: &mut App| -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let scale = window.scale_factor();
        // (In steps of 8 pixels: a box that grows a few pixels at a time doesn't ask for a new copy each frame.)
        let step = |v: f32| (((v * scale) / 8.).ceil().max(1.) as u32) * 8;
        let (bw, bh) = (step(w), step(h));
        let near = gpui_kit::painting_view().map(|(at, shown)| near_view(at, shown));
        match copy(&key, bw.max(bh), &original, dims, 0., Some((fade, bw, bh)), near, cx) {
            Use::Copy(r) => Some(Ok(r)),
            Use::Original | Use::Wait => None,
        }
    };
    Some(ImageSource::Custom(Arc::new(load)))
}

/// A loaded picture's size in pixels (None while it loads, or for an SVG or a GIF): what a box drawn at the
/// picture's own shape needs.
pub fn dims(url: &str, cx: &App) -> Option<(u32, u32)> {
    match cx.global::<Images>().slots.get(url) {
        Some(Slot::Ready(_, _, _, dims)) => *dims,
        Some(Slot::Loading(_, _, askers)) => {
            askers.note();
            None
        }
        _ => None,
    }
}

/// `pic_at`, with the picture itself (what kit::fade_in keys its fade on).
pub fn pic_pair(url: &str, w: f32, h: f32, cx: &mut App) -> Option<(ImageSource, Arc<Image>)> {
    let original = pic(url, cx)?;
    Some((pic_at(url, w, h, cx)?, original))
}

/// Whether the picture at an address could not be had (offline, gone, not a picture): a place kept for it can
/// shrink to a quiet line instead of standing empty at full size.
pub fn failed(url: &str, cx: &App) -> bool {
    match cx.global::<Images>().slots.get(url) {
        Some(Slot::Failed(..)) => true,
        Some(Slot::Loading(n, _, askers)) => {
            askers.note();
            *n > 0
        }
        _ => false,
    }
}

/// `pic_at` for a square box (a face, an icon).
pub fn pic_sq(url: &str, size: f32, cx: &mut App) -> Option<ImageSource> {
    pic_at(url, size, size, cx)
}

/// The picture at an address, once it has loaded; asking starts the load.
pub fn pic(url: &str, cx: &mut App) -> Option<Arc<Image>> {
    if url.is_empty() {
        return None;
    }
    let images = cx.global_mut::<Images>();
    match images.slots.get_mut(url) {
        Some(Slot::Ready(i, _, used, _)) => {
            *used = Instant::now();
            return Some(i.clone());
        }
        Some(Slot::Loading(_, asked, askers)) => {
            asked.store(ms_now(), Ordering::Relaxed);
            askers.note();
            return None;
        }
        Some(Slot::Failed(at, n, gone)) if at.elapsed() < wait_after(*n, *gone) => return None,
        _ => {}
    }
    let fails = match images.slots.get(url) {
        Some(Slot::Failed(_, n, _)) => *n,
        _ => 0,
    };
    let asked = Arc::new(AtomicU64::new(ms_now()));
    let askers = Askers::default();
    askers.note();
    images.slots.insert(url.to_string(), Slot::Loading(fails, asked.clone(), askers.clone()));
    let (tx, rx) = oneshot::channel();
    images.queue.jobs.hold().push((url.to_string(), tx, asked));
    images.queue.ready.notify_one();
    let key = url.to_string();
    cx.spawn(async move |cx| {
        let got = rx.await.unwrap_or(Got::Failed(false));
        let _ = cx.update(|cx| {
            let images = cx.global_mut::<Images>();
            let slot = match got {
                // Not asked for lately: let go. (A part kept as drawn asks for nothing meanwhile: drawn again, it asks
                // anew if it still shows it.)
                Got::Dropped => {
                    images.slots.remove(&key);
                    askers.tell(cx);
                    return;
                }
                Got::Bytes((b, tone, dims)) => match format_of(&b) {
                    Some(f) => Slot::Ready(Arc::new(Image::from_bytes(f, b)), tone, Instant::now(), dims),
                    None => Slot::Failed(Instant::now(), fails + 1, true),
                },
                Got::Failed(gone) => Slot::Failed(Instant::now(), fails + 1, gone),
            };
            let retry = if let Slot::Failed(_, n, gone) = &slot { Some(wait_after(*n, *gone)) } else { None };
            images.slots.insert(key, slot);
            // (Failed: who asked asks again once it may be fetched anew; a part kept as drawn wouldn't by itself.)
            if let Some(wait) = retry {
                let again = askers.copy();
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(wait + Duration::from_millis(50)).await;
                    cx.update(|cx| again.tell(cx));
                })
                .detach();
            }
            came(&askers, cx);
        });
    })
    .detach();
    None
}
