// The month's Recap: the story of every account's play over a month, page by page over the whole window, to music.
// Which pages a month has, and in what order, comes from the month itself (`pages_of`): the accounts that played, the
// hours of them all, against the month before, the most at once, the game played most, the games new that month, the
// badges won, the hardest-working account (a race of their hours day by day, then its avatar), what Bloxkeep watched
// over (night hours, drops, rejoins), the longest run of days played through, and a last card to keep (saved or
// copied as a picture). One account alone gets pages of its own instead of the squad's. The pages take their colours
// from the game played most (its own hue, each page turned a little from it) and its picture lies behind the first.
// Each page moves on by itself after a few bars of the music (about eleven seconds); a click or the arrows move on or
// back, Esc closes. What moves is worked out from the time the page has shown, every frame, and its numbers land on the
// music's beat. The song is Elevate (assets/recap/CREDITS.txt), quiet while another music app plays.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{prelude::*, *};
use serde_json::{Value, json};

use crate::ask::answer;
use crate::val::{arr, int, s};
use crate::{images, kit::*, shell::Root, theme::*};

actions!(recap, [RecapClose, RecapBack, RecapNext, RecapMute]);

const CONTEXT: &str = "Recap";
/// The Recap's song: its title and maker, its beats a minute, where its first beat falls (seconds, measured on the
/// file) and how many bars of four beats a page lasts (about eleven seconds).
struct Track {
    title: &'static str,
    by: &'static str,
    bpm: f32,
    first: f32,
    bars: f32,
}

const TRACK: Track = Track { title: "Elevate", by: "Fupi", bpm: 174., first: 0.32, bars: 8. };
const SONG: &[u8] = include_bytes!("../../assets/recap/elevate.mp3");
/// The pages a month's Recap can have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Intro,
    Total,
    Compare,
    Peak,
    Game,
    NewGames,
    Badges,
    Race,
    Watch,
    Streak,
    Last,
}
/// How long the pages wait, from the figures' coming, for the game's picture and the badges.
const WAIT_PICTURES: Duration = Duration::from_secs(6);
/// How loud the music plays, of Windows' 0 to 1000.
const LOUD: f32 = 620.;
const MCI: &str = "BloxkeepRecap";

/// The page's keys, while the Recap shows (they come before the app's own).
pub fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", RecapClose, Some(CONTEXT)),
        KeyBinding::new("left", RecapBack, Some(CONTEXT)),
        KeyBinding::new("right", RecapNext, Some(CONTEXT)),
        KeyBinding::new("space", RecapNext, Some(CONTEXT)),
        KeyBinding::new("m", RecapMute, Some(CONTEXT)),
    ]);
}

fn playing() -> &'static Track {
    &TRACK
}

fn beat() -> f32 {
    60. / playing().bpm
}

fn page_len() -> f32 {
    playing().bars * 4. * beat()
}

pub struct Recap {
    data: Option<Value>,
    failed: bool,
    month: Option<String>,
    /// The month's pages, settled once the game's picture and the badges are in (or WAIT_PICTURES has gone by), and
    /// when the figures came.
    pages: Vec<Page>,
    ready: bool,
    came: Instant,
    cover_done: bool,
    /// The badges the accounts won in the month, newest first (None while they're asked).
    badges: Option<Vec<Value>>,
    page: usize,
    entered: Instant,
    /// The page left last and when, for its way out.
    left: Option<(usize, Instant, f32)>,
    focus: FocusHandle,
    song: Option<Song>,
    muted: bool,
    /// The music's first beat (its position read back once it plays, so the beats line up).
    started: Instant,
    synced: bool,
    /// Where each account's row stands in the race (rows, eased), and the last frame's time.
    race: RefCell<HashMap<String, f32>>,
    last_frame: Cell<Option<Instant>>,
    dt: Cell<f32>,
    /// The game played most's wide picture (Roblox's 768×432), for the last card, and its own colour.
    cover: Option<String>,
    tone: Option<u32>,
    /// Each account's whole-body picture (its id: Roblox's address), for the pages it stands on, and where the figure
    /// stands in it (images::figure_box).
    bodies: HashMap<String, String>,
    boxes: HashMap<String, (f32, f32, f32, f32)>,
    /// Each account's bust (Roblox's 420×420 of its head and shoulders), for the last card.
    busts: HashMap<String, String>,
    /// The month's games' icons in a wall (icon_wall), behind the last page.
    wall: Option<Arc<Image>>,
    /// What saving or copying the picture said, and when.
    note: Option<(String, bool, Instant)>,
    busy: bool,
    seq: u64,
}

// ───────────────────────────── the music ─────────────────────────────

/// The Recap's song, played on Windows' own player (as a profile's song: profile_media.rs), on a loop.
struct Song {
    level: Cell<f32>,
}

impl Song {
    /// The song, from its file in the cache (written there from the app; Windows' player plays files). Songs other
    /// builds fetched into that folder go.
    fn open() -> Option<Song> {
        let dir = images::kept_dir("recap");
        let file = dir.join("elevate.mp3");
        if let Ok(list) = std::fs::read_dir(&dir) {
            for e in list.flatten() {
                let p = e.path();
                if p != file && p.extension().is_some_and(|x| x == "mp3" || x == "part") {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        if std::fs::metadata(&file).map(|m| m.len()).ok() != Some(SONG.len() as u64) {
            std::fs::create_dir_all(&dir).ok()?;
            std::fs::write(&file, SONG).ok()?;
        }
        let file = file.to_string_lossy().to_string();
        if file.contains(['"', '\0']) {
            return None;
        }
        // (A Recap opened again: the one before is let go first.)
        let _ = mci("close BloxkeepRecap");
        mci(&format!("open \"{file}\" type mpegvideo alias {MCI}"))?;
        let _ = mci(&format!("set {MCI} time format milliseconds"));
        let _ = mci(&format!("setaudio {MCI} volume to 0"));
        if mci(&format!("play {MCI} repeat")).is_none() {
            let _ = mci(&format!("close {MCI}"));
            return None;
        }
        Some(Song { level: Cell::new(0.) })
    }

    /// Where the song is now, in seconds.
    fn position(&self) -> Option<f32> {
        mci(&format!("status {MCI} position")).and_then(|v| v.trim().parse::<f32>().ok()).map(|ms| ms / 1000.)
    }

    /// Eases its loudness toward `to` (0 to 1) over the frame's `dt` seconds: in over a second, out faster.
    fn ease(&self, to: f32, dt: f32) {
        let now = self.level.get();
        let rate = if to < now { 3.5 } else { 1.2 };
        let next = if (to - now).abs() < 0.01 { to } else { now + (to - now) * (dt * rate).min(1.) };
        if ((next * LOUD) as i32) != ((now * LOUD) as i32) {
            let _ = mci(&format!("setaudio {MCI} volume to {}", (next * LOUD) as i32));
        }
        self.level.set(next);
    }
}

impl Drop for Song {
    fn drop(&mut self) {
        let _ = mci(&format!("close {MCI}"));
    }
}

fn mci(words: &str) -> Option<String> {
    crate::pages::profile_media::mci(words)
}

// ───────────────────────────── opening and closing ─────────────────────────────

/// Opens the Recap of `month` ("2026-11"; None: the last month that ended with play, else this one) over the app.
pub fn open(r: &mut Root, month: Option<String>, window: &mut Window, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let muted = crate::prefs::get("recapMuted").and_then(|v| v.as_bool()).unwrap_or(false);
    let seq = r.recap.as_ref().map_or(0, |x| x.seq) + 1;
    // (The song plays once the month is known; a Recap opened again keeps its own going till then.)
    let song = r.recap.take().and_then(|mut old| old.song.take());
    let focus = cx.focus_handle();
    window.focus(&focus, cx);
    r.recap = Some(Box::new(Recap {
        data: None,
        failed: false,
        month: month.clone(),
        pages: Vec::new(),
        ready: false,
        came: Instant::now(),
        cover_done: false,
        badges: None,
        page: 0,
        entered: Instant::now(),
        left: None,
        focus,
        song,
        muted,
        started: Instant::now(),
        synced: false,
        race: RefCell::new(HashMap::new()),
        last_frame: Cell::new(None),
        dt: Cell::new(1. / 60.),
        cover: None,
        tone: None,
        bodies: HashMap::new(),
        boxes: HashMap::new(),
        busts: HashMap::new(),
        wall: None,
        note: None,
        busy: false,
        seq,
    }));
    let rx = link.call("recap", json!({ "month": month }));
    answer(rx, cx, move |r, got, cx| {
        let Some(x) = r.recap.as_mut().filter(|x| x.seq == seq) else { return };
        match got {
            Ok(Ok(mut v)) if v.is_object() => {
                set_gone_aside(&mut v);
                if v["done"] == true {
                    banner_done(s(&v, "month"));
                }
                x.month = Some(s(&v, "month").to_string());
                if x.song.is_none() {
                    x.song = Song::open();
                    x.started = Instant::now();
                    x.synced = false;
                }
                x.data = Some(v);
                x.came = Instant::now();
                x.entered = Instant::now();
                x.page = 0;
                want_pictures(r, seq, cx);
            }
            _ => x.failed = true,
        }
        cx.notify();
    });
    cx.notify();
}

/// Closes it, the music with it.
pub fn close(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    r.recap = None;
    window.focus(&r.focus, cx);
    cx.notify();
}

/// The accounts' whole-body pictures and the top game's wide picture and colour, asked once the figures are here.
fn want_pictures(r: &mut Root, seq: u64, cx: &mut Context<Root>) {
    let Some(data) = r.recap.as_ref().and_then(|x| x.data.clone()) else { return };
    // Every account standing on the pages.
    let people: Vec<(String, i64)> = arr(&data, "accounts").iter().filter(|a| int(a, "userId") > 0).take(24).map(|a| (s(a, "id").to_string(), int(a, "userId"))).collect();
    if !people.is_empty() {
        let rx = crate::roblox::run(move || {
            let ids: Vec<i64> = people.iter().map(|p| p.1).collect();
            let got = crate::roblox::bodies(&ids);
            let busts = crate::roblox::busts(&ids);
            let faces: Vec<(String, String)> = people.iter().filter_map(|(id, user)| busts.get(user).map(|u| (id.clone(), u.clone()))).collect();
            let list: Vec<(String, String)> = people.into_iter().filter_map(|(id, user)| got.get(&user).map(|u| (id, u.clone()))).collect();
            // Where each figure stands in its picture, measured on the picture itself (all at once).
            let boxes: Vec<Option<(f32, f32, f32, f32)>> = crate::threads::scope(|sc| {
                let jobs: Vec<_> = list.iter().map(|(_, u)| sc.spawn(move || images::figure_box_at(u))).collect();
                jobs.into_iter().map(|j| j.join().ok().flatten()).collect()
            });
            Some((list.into_iter().zip(boxes).collect::<Vec<((String, String), Option<(f32, f32, f32, f32)>)>>(), faces))
        });
        answer(rx, cx, move |r, got, cx| {
            let Some((list, faces)) = got.ok().flatten() else { return };
            if let Some(x) = r.recap.as_mut().filter(|x| x.seq == seq) {
                x.busts.extend(faces);
                for ((id, url), fig) in list {
                    if let Some(fig) = fig {
                        x.boxes.insert(id.clone(), fig);
                    }
                    x.bodies.insert(id, url);
                }
                cx.notify();
            }
        });
    }
    // The game played most's wide picture and its colour, for the pages' colours, the first page and the last card.
    let games = arr(&data, "games").to_vec();
    if games.is_empty() {
        if let Some(x) = r.recap.as_mut() {
            x.cover_done = true;
        }
    } else {
        let icons: Vec<String> = games.iter().map(|g| s(g, "iconUrl").to_string()).filter(|u| !u.is_empty()).take(8).collect();
        let rx = crate::roblox::run(move || icon_wall(&icons, 1920, 1200));
        answer(rx, cx, move |r, got, cx| {
            if let Some(x) = r.recap.as_mut().filter(|x| x.seq == seq) {
                x.wall = got.ok().flatten();
                cx.notify();
            }
        });
        let rx = crate::roblox::run(move || Some(top_cover(&games)));
        answer(rx, cx, move |r, got, cx| {
            let Some(x) = r.recap.as_mut().filter(|x| x.seq == seq) else { return };
            x.cover_done = true;
            if let Some(made) = got.ok().flatten() {
                x.cover = made.cover;
                x.tone = made.tone;
            }
            cx.notify();
        });
    }
    want_badges(r, &data, seq, cx);
}

/// The badges the accounts won in the month, each asked with its own sign-in (Roblox tells when a badge was won only
/// to a signed-in call). The dev mock sends them ready, in the figures.
fn want_badges(r: &mut Root, data: &Value, seq: u64, cx: &mut Context<Root>) {
    if let Some(list) = data.get("badges").and_then(Value::as_array) {
        if let Some(x) = r.recap.as_mut() {
            x.badges = Some(list.clone());
        }
        return;
    }
    let when = |k: &str| data.get(k).and_then(Value::as_str).and_then(crate::time::iso_secs).unwrap_or(0);
    let (from, to) = (when("from"), when("to"));
    let who: Vec<(String, i64)> = arr(data, "accounts")
        .iter()
        .filter(|a| int(a, "userId") > 0 && a.get("deleted").and_then(Value::as_bool) != Some(true))
        .take(12)
        .map(|a| (s(a, "id").to_string(), int(a, "userId")))
        .collect();
    let link = r.link.clone();
    let (Some(link), true) = (link, from > 0 && to > from && !who.is_empty()) else {
        if let Some(x) = r.recap.as_mut() {
            x.badges = Some(Vec::new());
        }
        return;
    };
    // The game each came from, by its place (the month's games, by their place or universe).
    let places: HashMap<i64, String> =
        arr(data, "games").iter().flat_map(|g| [(int(g, "placeId"), s(g, "name").to_string()), (int(g, "universeId"), s(g, "name").to_string())]).filter(|p| p.0 > 0).collect();
    let calls: Vec<_> = who.iter().map(|w| link.call("robloxSignIn", json!({ "id": w.0 }))).collect();
    let job = async move {
        let got = futures::future::join_all(calls).await;
        let signed: Vec<(String, i64, String)> = who
            .into_iter()
            .zip(got)
            .filter_map(|((id, user), g)| {
                let ck = g.ok()?.ok()?.get("cookie")?.as_str()?.to_string();
                (!ck.is_empty()).then_some((id, user, ck))
            })
            .collect();
        if signed.is_empty() {
            return Vec::new();
        }
        crate::roblox::run(move || crate::roblox::badges_won_all(signed, from, to)).await.unwrap_or_default()
    };
    answer(job, cx, move |r, got, cx| {
        let Some(x) = r.recap.as_mut().filter(|x| x.seq == seq) else { return };
        x.badges = Some(
            got.into_iter()
                .map(|(account, b)| json!({ "account": account, "name": b.name, "pic": b.pic, "at": b.at, "game": places.get(&b.place) }))
                .collect(),
        );
        cx.notify();
    });
}

/// The month's pages, in their order: what it has to tell and nothing it hasn't (one account alone has no race, no
/// most-at-once), a big change against the month before told second.
fn pages_of(d: &Value, badges: &[Value]) -> Vec<Page> {
    let n = arr(d, "accounts").len();
    let change = change_of(d);
    let big = change.is_some_and(|c| c.abs() >= 25.);
    let mut v = vec![Page::Intro, Page::Total];
    if big {
        v.push(Page::Compare);
    }
    if n >= 2 && int(d.get("peak").unwrap_or(&Value::Null), "accounts") >= 2 {
        v.push(Page::Peak);
    }
    if !arr(d, "games").is_empty() {
        v.push(Page::Game);
    }
    if !arr(d, "newGames").is_empty() {
        v.push(Page::NewGames);
    }
    if !badges.is_empty() {
        v.push(Page::Badges);
    }
    if n >= 2 {
        v.push(Page::Race);
    }
    if change.is_some() && !big {
        v.push(Page::Compare);
    }
    if hours(int(d, "nightSeconds")) >= 1 || int(d, "drops") > 0 || int(d, "rejoins") > 0 {
        v.push(Page::Watch);
    }
    if streak_days(d) >= 3 {
        v.push(Page::Streak);
    }
    v.push(Page::Last);
    v
}

/// The month's hours against the month before's, in hundredths (None when the month before isn't known).
fn change_of(d: &Value) -> Option<f32> {
    let before = d.get("before").filter(|b| b.is_object())?;
    let prev = int(before, "totalSeconds");
    (prev > 0).then(|| (int(d, "totalSeconds") - prev) as f32 / prev as f32 * 100.)
}

/// The page shown at `i` of the month's.
fn kind(x: &Recap, i: usize) -> Page {
    x.pages.get(i).copied().unwrap_or(Page::Last)
}

fn go(r: &mut Root, by: i32, cx: &mut Context<Root>) {
    let Some(x) = r.recap.as_mut() else { return };
    let Some(data) = &x.data else { return };
    let last = if empty(data) || !x.ready { 0 } else { x.pages.len().saturating_sub(1) };
    let to = (x.page as i32 + by).clamp(0, last as i32) as usize;
    if to != x.page {
        x.left = Some((x.page, x.entered, by.signum() as f32));
        x.page = to;
        x.entered = Instant::now();
        x.race.borrow_mut().clear();
        sync(x, x.entered);
    }
    cx.notify();
}

fn mute(r: &mut Root, cx: &mut Context<Root>) {
    if let Some(x) = r.recap.as_mut() {
        x.muted = !x.muted;
        crate::prefs::set("recapMuted", json!(x.muted));
    }
    cx.notify();
}

fn empty(data: &Value) -> bool {
    int(data, "totalSeconds") <= 0
}

// ───────────────────────────── the colours and the bricks ─────────────────────────────

use crate::recap_shape::{self as shape, FOOT};

/// The game played most's wide picture and its colour.
struct Made {
    cover: Option<String>,
    tone: Option<u32>,
}

/// The game played most's wide picture (Roblox's 768×432) and the colour of it (of its icon where it has none).
fn top_cover(games: &[Value]) -> Made {
    let Some(g) = games.first() else { return Made { cover: None, tone: None } };
    let u = int(g, "universeId");
    let u = if u > 0 { Some(u) } else { crate::roblox::universe_of(int(g, "placeId")) };
    let cover = u.and_then(|u| crate::roblox::covers(&[u], "768x432").remove(&u));
    let url = cover.clone().unwrap_or_else(|| s(g, "iconUrl").to_string());
    let tone = if url.is_empty() { None } else { images::fetch_bytes(&url).and_then(|(_, tone)| tone) };
    Made { cover, tone }
}


/// White and black at `a` (on the pages' own colours, whatever the theme).
fn white(a: f32) -> Hsla {
    hsla(0., 0., 1., a)
}

fn black(a: f32) -> Hsla {
    hsla(0., 0., 0., a)
}

/// Each page's own colour when the game's isn't known or is grey: deep enough for white words, the night's the darkest.
fn plain_tint(kind: Page) -> u32 {
    match kind {
        Page::Intro => 0x5B21B6,
        Page::Total => 0xC81E6A,
        Page::Compare => 0xA21CAF,
        Page::Peak => 0x0F766E,
        Page::Game => 0x1D4ED8,
        Page::NewGames => 0x0E7490,
        Page::Badges => 0xB45309,
        Page::Race => 0xC2410C,
        Page::Watch => 0x1E1A4D,
        Page::Streak => 0x15803D,
        Page::Last => 0xBE123C,
    }
}

/// A colour's hue (degrees), None for one too grey to have one worth keeping.
fn hue_of(rgb: u32) -> Option<f32> {
    let (r, g, b) = ((rgb >> 16 & 255) as f32 / 255., (rgb >> 8 & 255) as f32 / 255., (rgb & 255) as f32 / 255.);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let chroma = max - min;
    if chroma < 0.1 {
        return None;
    }
    Some(
        if max == r {
            ((g - b) / chroma).rem_euclid(6.)
        } else if max == g {
            (b - r) / chroma + 2.
        } else {
            (r - g) / chroma + 4.
        } * 60.,
    )
}

/// The colour of hue `h` (degrees), saturation `s` and lightness `l` (0 to 1).
fn hsl_rgb(h: f32, s: f32, l: f32) -> u32 {
    let c = (1. - (2. * l - 1.).abs()) * s;
    let hp = h.rem_euclid(360.) / 60.;
    let x = c * (1. - (hp % 2. - 1.).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let m = l - c / 2.;
    let to = |v: f32| ((v + m).clamp(0., 1.) * 255.).round() as u32;
    to(r) << 16 | to(g) << 8 | to(b)
}

/// A page's colour: the game played most's own hue, each page turned a little from it and lighter or darker, deep
/// enough for white words (the night's page the darkest). Yellows go to orange and yellow-greens to green: made deep,
/// a yellow comes out brown.
fn tint(x: &Recap, kind: Page) -> u32 {
    let Some(h) = x.tone.and_then(hue_of) else { return plain_tint(kind) };
    let (turn, sat, light): (f32, f32, f32) = match kind {
        Page::Intro => (0., 0.62, 0.34),
        Page::Total => (14., 0.6, 0.38),
        Page::Compare => (10., 0.55, 0.31),
        Page::Peak => (-16., 0.55, 0.3),
        Page::Game => (0., 0.68, 0.38),
        Page::NewGames => (28., 0.52, 0.32),
        Page::Badges => (-10., 0.62, 0.33),
        Page::Race => (-26., 0.6, 0.36),
        Page::Watch => (0., 0.45, 0.12),
        Page::Streak => (20., 0.55, 0.3),
        Page::Last => (0., 0.66, 0.36),
    };
    let h = (h + turn).rem_euclid(360.);
    let h = if (38. ..70.).contains(&h) { 28. } else if (70. ..90.).contains(&h) { 95. } else { h };
    // (Oranges and reds made dark or grey come out brown: kept bright and full, but for the night's page.)
    let (sat, light) = if (8. ..50.).contains(&h) && kind != Page::Watch { (sat.max(0.74), light.max(0.37)) } else { (sat, light) };
    hsl_rgb(h, sat, light)
}

/// The cream of the pieces cut by a page's edges.
const CREAM: u32 = 0xF4EAD7;

/// An op-art piece behind a page, cut by its edge.
#[derive(Clone, Copy)]
enum Art {
    /// Rings round a point of the page (shares across and down), cream and the page's colour (ink and its colour if
    /// dark).
    Rings(f32, f32, bool),
    /// Stripes of different lengths hanging from the top, at the right or the left.
    Stripes(bool),
    /// Bars from the right edge or the left, one a day of the month, each as long as that day's play.
    Bars(bool),
    /// Rows of dots in a corner (shares across and down), some dark, which ones turning on the beat.
    Dots(f32, f32),
}

/// Each page's own pieces, put where its words are not.
fn arts(kind: Page) -> &'static [Art] {
    use Art::*;
    match kind {
        Page::Intro => &[Rings(0., 1., false), Dots(1., 0.)],
        Page::Total => &[Rings(0., 1., false), Bars(true)],
        Page::Compare => &[Stripes(false), Rings(1., 1., false)],
        Page::Peak => &[Dots(0., 0.), Rings(1., 0.5, false)],
        Page::Game => &[Stripes(true)],
        Page::NewGames => &[Rings(1., 1., false), Stripes(false)],
        Page::Badges => &[Dots(1., 1.), Rings(0., 0.5, false)],
        Page::Race => &[Stripes(true), Rings(0., 1., true), Dots(1., 1.)],
        Page::Streak => &[Stripes(false), Rings(1., 1., false)],
        Page::Watch | Page::Last => &[],
    }
}

/// An op-art piece's shapes on a page `w`×`h` in colour `tint`: they come in from the edge as the page starts and
/// move on the song's beat (`n`, `through`). `loud` 1 draws them cream and ink; towards 0 they go to shades of the
/// page's own colour, for when the window is too narrow to keep them clear of the words.
fn art(piece: Art, tint: u32, daily: &[f32], (n, through): (i64, f32), loud: f32, t: f32, w: f32, h: f32) -> Vec<Div> {
    let cream = over(over(tint, 0xffffff, 0.12), CREAM, loud);
    let ink = over(over(tint, 0x000000, 0.2), over(tint, 0x0d0705, 0.78), loud);
    let round = |x: f32, y: f32, r: f32, colour: u32| div().absolute().left(px(x - r)).top(px(y - r)).w(px(r * 2.)).h(px(r * 2.)).rounded_full().bg(c(colour));
    let mut out = Vec::new();
    match piece {
        Art::Rings(ax, ay, dark) => {
            let step = h * 0.36 / 10.5;
            for i in 0..10 {
                let r = h * 0.36 - i as f32 * step;
                let grow = ease_out(part(t, 0.05 + i as f32 * 0.04, 0.7));
                // (A ripple out from the middle on each beat.)
                let ripple = hop((through - (9 - i) as f32 * 0.025).rem_euclid(1.), step * 0.2);
                let colour = if i % 2 == 1 { tint } else if dark { ink } else { cream };
                out.push(round(ax * w, ay * h, r * grow + ripple, colour));
            }
        }
        Art::Stripes(right) => {
            let (step, wide) = (h * 0.042, h * 0.021);
            let from = if right { w - h * 0.41 } else { h * 0.05 };
            for i in 0..9 {
                let long = h * (0.09 + ((i * 37) % 5) as f32 * 0.028);
                let drop = ease_out(part(t, 0.1 + i as f32 * 0.04, 0.6));
                let jump = hop((through - i as f32 * 0.04).rem_euclid(1.), h * 0.02);
                out.push(div().absolute().left(px(from + i as f32 * step)).top(px(64.)).w(px(wide)).h(px((long + jump) * drop)).bg(c(cream)));
            }
        }
        Art::Bars(right) => {
            let most = daily.iter().copied().fold(0., f32::max).max(1.);
            let lit = n.rem_euclid(daily.len().max(1) as i64) as usize;
            for (i, &secs) in daily.iter().enumerate() {
                let y = h * 0.11 + i as f32 * h * 0.034;
                if y > h {
                    break;
                }
                let reach = ease_out(part(t, 0.1 + i as f32 * 0.025, 0.6));
                let jump = if i == lit { hop(through, h * 0.04) } else { 0. };
                let long = (w * 0.02 + secs / most * w * 0.15) * reach + jump;
                let bar = div().absolute().top(px(y)).w(px(long)).h(px(h * 0.02)).bg(c(if i % 3 == 2 { ink } else { cream }));
                out.push(if right { bar.right_0() } else { bar.left_0() });
            }
        }
        Art::Dots(ax, ay) => {
            let (r, across, down) = (h * 0.024, h * 0.072, h * 0.066);
            let x0 = if ax > 0.5 { w - h * 0.34 } else { h * 0.04 };
            let y0 = if ay > 0.5 { h * 0.82 } else { h * 0.1 };
            let (shadow, off) = (over(tint, 0x000000, 0.35 * loud), h * 0.006);
            for row in 0..4 {
                for col in 0..6 {
                    let x = x0 + col as f32 * across + (row % 2) as f32 * across / 2.;
                    let y = y0 + row as f32 * down;
                    let size = r * ease_out(part(t, 0.15 + (row + col) as f32 * 0.03, 0.4));
                    if size < 0.5 {
                        continue;
                    }
                    let dark = (row * 6 + col + n.rem_euclid(5) as usize) % 5 == 0;
                    out.push(round(x + off, y + off, size, shadow));
                    out.push(round(x, y, size, if dark { ink } else { cream }));
                }
            }
        }
    }
    out
}

/// Behind a page: its colour, the game played most's picture faint behind the first page and the game's, and the
/// page's op-art pieces cut by its edges (the night's page has its sky and town instead, the last the games' wall).
fn backdrop(x: &Recap, d: &Value, page: usize, t: f32, w: f32, h: f32, cx: &mut App) -> Div {
    let kind = kind(x, page);
    let tint = tint(x, kind);
    let scene = matches!(kind, Page::Intro | Page::Game)
        .then(|| x.cover.as_deref().and_then(|u| images::pic_at(u, w, h, cx)))
        .flatten()
        .map(|p| div().absolute().inset_0().opacity(0.17 * ease_out(part(t, 0., 0.8))).child(img(p).size_full().object_fit(ObjectFit::Cover)));
    let daily: Vec<f32> = arr(d, "dailySeconds").iter().map(|v| v.as_f64().unwrap_or(0.) as f32).collect();
    let on = beat_at(x, t);
    // (The pages' words keep to a middle column up to 1080 wide: the pieces are loud only with room beside it.)
    let room = (w - (w - 96.).min(1080.)) / 2.;
    let loud = ((room - h * 0.14) / (h * 0.06)).clamp(0., 1.);
    let pieces = arts(kind).iter().flat_map(|&p| art(p, tint, &daily, on, loud, t, w, h));
    // (The last page: the games' wall drifting slowly side to side on the card's dark ground.)
    let wall = (kind == Page::Last).then(|| x.wall.clone()).flatten().map(|i| {
        div().absolute().top_0().bottom_0().left(px(-80. + (t * 0.12).sin() * 80.)).w(px(w + 160.)).opacity(ease_out(part(t, 0., 0.8))).child(img(i).size_full().object_fit(ObjectFit::Cover))
    });
    let ground = if kind == Page::Last { card_colours(x).0 } else { tint };
    div().absolute().inset_0().overflow_hidden().bg(c(ground)).children(wall).children(scene).children(pieces)
}

/// The month's games' icons laid in a wall turned a little, dimmed on the card's dark ground: what the last page shows
/// behind its card (`w`×`h` pixels, PNG). Drawn once, off the window's thread. None without any icon.
fn icon_wall(urls: &[String], w: u32, h: u32) -> Option<Arc<Image>> {
    const SIDE: u32 = 210;
    const STEP: f32 = 244.;
    const ROUND: f32 = 46.;
    const DIM: f32 = 0.34;
    const GROUND: [f32; 3] = [11., 11., 16.];
    let icons: Vec<image::RgbaImage> = urls
        .iter()
        .filter_map(|u| images::fetch_bytes(u))
        .filter_map(|(b, _)| image::load_from_memory(&b).ok())
        .map(|i| i.resize_exact(SIDE, SIDE, image::imageops::FilterType::Triangle).to_rgba8())
        .collect();
    if icons.is_empty() {
        return None;
    }
    let side = SIDE as f32;
    let (sin, cos) = (-0.24f32).sin_cos();
    let (mx, my) = (w as f32 / 2., h as f32 / 2.);
    let far = STEP * 40.;
    let mut out = image::RgbImage::new(w, h);
    for (x, y, px) in out.enumerate_pixels_mut() {
        let (dx, dy) = (x as f32 + 0.5 - mx, y as f32 + 0.5 - my);
        let v = -dx * sin + dy * cos + far;
        let row = (v / STEP).floor();
        let u = dx * cos + dy * sin + far + if row as i64 % 2 == 1 { STEP / 2. } else { 0. };
        let col = (u / STEP).floor();
        let (lu, lv) = (u - col * STEP, v - row * STEP);
        // (Inside the icon's rounded square: its edge smoothed over a pixel.)
        let q = |l: f32| ((l - side / 2.).abs() - (side / 2. - ROUND)).max(0.);
        let edge = (q(lu).hypot(q(lv)) - ROUND).max(((lu - side / 2.).abs() - side / 2.).max((lv - side / 2.).abs() - side / 2.));
        let cover = (0.5 - edge).clamp(0., 1.);
        let mut rgb = GROUND;
        if cover > 0. {
            let icon = &icons[(col as i64 * 3 + row as i64 * 5).rem_euclid(icons.len() as i64) as usize];
            // (Read between its four nearest pixels.)
            let (fx, fy) = ((lu - 0.5).clamp(0., side - 1.), (lv - 0.5).clamp(0., side - 1.));
            let (ix, iy) = (fx.floor() as u32, fy.floor() as u32);
            let (ax, ay) = (fx - ix as f32, fy - iy as f32);
            let at = |x: u32, y: u32| icon.get_pixel(x.min(SIDE - 1), y.min(SIDE - 1)).0;
            let (p00, p10, p01, p11) = (at(ix, iy), at(ix + 1, iy), at(ix, iy + 1), at(ix + 1, iy + 1));
            for (k, ch) in rgb.iter_mut().enumerate() {
                let top = p00[k] as f32 * (1. - ax) + p10[k] as f32 * ax;
                let low = p01[k] as f32 * (1. - ax) + p11[k] as f32 * ax;
                let a = cover * (p00[3] as f32 / 255.);
                *ch = *ch * (1. - a) + (top * (1. - ay) + low * ay) * DIM * a;
            }
        }
        *px = image::Rgb(rgb.map(|v| v.round().clamp(0., 255.) as u8));
    }
    let mut png = Vec::new();
    out.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(Arc::new(Image::from_bytes(ImageFormat::Png, png)))
}

/// A change in hundredths written with its sign ("+23%", "−12%").
fn signed_share(p: f32) -> String {
    let n = p.round() as i64;
    if n > 0 {
        format!("+{}%", num(n))
    } else if n < 0 {
        format!("\u{2212}{}%", num(-n))
    } else {
        "0%".to_string()
    }
}

/// The streak page's days: the longest run an account played every hour of, else the longest of days played.
fn streak_days(d: &Value) -> i64 {
    let full = d.pointer("/fullStreak/days").and_then(Value::as_i64).unwrap_or(0);
    if full > 0 { full } else { int(d, "playStreak") }
}

/// A page's colour made lighter (`a` over 0) or darker, for what is built on it.
fn shade(tint: u32, a: f32) -> Hsla {
    c(if a >= 0. { over(tint, 0xffffff, a) } else { over(tint, 0x000000, -a) })
}

/// A Roblox brick `w`×`h` in a page's colour: studs along its top, its top face lighter, its right side darker. What is
/// put in it lies over it.
fn brick(tint: u32, w: f32, h: f32) -> Div {
    let studs = ((w / 34.).round() as usize).max(1);
    let stud = (w / studs as f32 * 0.46).min(20.);
    div()
        .w(px(w))
        .h(px(h))
        .flex_none()
        .relative()
        .child(div().absolute().left_0().top(px(-6.)).w(px(w)).h(px(6.)).flex().justify_around().children((0..studs).map(|_| div().w(px(stud)).h_full().rounded_t(px(3.)).bg(shade(tint, 0.36)))))
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(4.))
                .overflow_hidden()
                .bg(shade(tint, 0.2))
                .child(div().absolute().left_0().right_0().top_0().h(px(h.min(9.))).bg(shade(tint, 0.34)))
                .child(div().absolute().top_0().bottom_0().right_0().w(px((w * 0.1).clamp(3., 14.))).bg(shade(tint, 0.08))),
        )
}

/// An account standing: Roblox's whole-body picture of it in a `size` square, the figure (as measured: boxes) drawn
/// by recap_shape::figure_in, its feet FOOT over the square's foot; its face till that has come.
fn body(x: &Recap, a: &Value, size: f32, cx: &mut App) -> Div {
    let id = s(a, "id");
    if let (Some(url), Some(&(l, t, r, b))) = (x.bodies.get(id), x.boxes.get(id)) {
        let (left, top, scale) = crate::recap_shape::figure_in(size, (l, t, r, b));
        if let Some(p) = images::pic_sq(url, scale, cx) {
            return div().size(px(size)).flex_none().relative().child(img(p).absolute().left(px(left)).top(px(top)).size(px(scale)));
        }
    }
    let pic = x.bodies.get(id).and_then(|u| images::pic_sq(u, size, cx));
    div().size(px(size)).flex_none().flex().items_end().justify_center().map(|d| match pic {
        Some(p) => d.child(img(p).size(px(size)).object_fit(ObjectFit::Contain)),
        None => d.pb(px(size * FOOT)).child(avatar(a, size * 0.46, cx)),
    })
}

/// Accounts since taken out of Bloxkeep stand on no page (they have no Roblox picture any more): set aside under
/// "gone", the month's figures keeping their hours and count. All of them kept when none is left.
fn set_gone_aside(v: &mut Value) {
    let Some(list) = v.get("accounts").and_then(Value::as_array).cloned() else { return };
    let (gone, kept): (Vec<Value>, Vec<Value>) = list.into_iter().partition(|a| a.get("deleted").and_then(Value::as_bool) == Some(true));
    if kept.is_empty() || gone.is_empty() {
        return;
    }
    v["accounts"] = Value::Array(kept);
    v["gone"] = Value::Array(gone);
}

/// The beat the song is on at `t` seconds into the page (counted from its first) and how far through it (0 on it).
fn beat_at(x: &Recap, t: f32) -> (i64, f32) {
    let since = if x.entered >= x.started { x.entered.duration_since(x.started).as_secs_f32() } else { -x.started.duration_since(x.entered).as_secs_f32() };
    let q = (since + t) / beat();
    (q.floor() as i64, q - q.floor())
}

/// A little hop on the beat (up and down in the beat's first quarter), `high` at its top.
fn hop(through: f32, high: f32) -> f32 {
    if through < 0.28 { (through / 0.28 * std::f32::consts::PI).sin() * high } else { 0. }
}

// ───────────────────────────── motion ─────────────────────────────

/// How far a move of `run` seconds starting at `at` has gone at `t`: 0 before, 1 after.
fn part(t: f32, at: f32, run: f32) -> f32 {
    ((t - at) / run.max(0.001)).clamp(0., 1.)
}

fn ease_out(p: f32) -> f32 {
    1. - (1. - p).powi(3)
}

fn ease_out_quart(p: f32) -> f32 {
    1. - (1. - p).powi(4)
}

fn ease_in_out(p: f32) -> f32 {
    if p < 0.5 { 4. * p * p * p } else { 1. - (-2. * p + 2.).powi(3) / 2. }
}

/// Rises into place as it fades in (spring_soft: a little past and back).
fn rise(el: impl IntoElement, t: f32, at: f32) -> Div {
    let p = part(t, at, 0.55);
    let k = spring_soft(p);
    div().relative().top(px((1. - k) * 26.)).opacity(ease_out(part(t, at, 0.3))).child(el)
}

/// The seconds from the page's start to the first beat at or after `after` seconds into it.
fn on_beat(x: &Recap, after: f32) -> f32 {
    // (The song's first beat may still be ahead of the page's start.)
    let since = if x.entered >= x.started { x.entered.duration_since(x.started).as_secs_f32() } else { -x.started.duration_since(x.entered).as_secs_f32() };
    let b = beat();
    (((since + after) / b).ceil() * b) - since
}

/// The song's first beat from where the song really is now (read back from Windows' player).
fn sync(x: &mut Recap, now: Instant) {
    if let Some(at) = x.song.as_ref().and_then(Song::position) {
        let off = at - playing().first;
        x.started = if off >= 0. { now - Duration::from_secs_f32(off) } else { now + Duration::from_secs_f32(-off) };
    }
}

/// A number that shuffles before it lands at `land`: random digits as many as its own, then it, with a little pop.
fn shuffled(text: &str, t: f32, land: f32, seed: u64) -> (String, f32) {
    if t >= land {
        let pop = part(t, land, 0.45);
        return (text.to_string(), 1. + 0.1 * (1. - spring(pop)).abs() * (1. - pop));
    }
    let tick = ((t * 22.) as u64).wrapping_mul(2654435761) ^ seed;
    let mut n = tick;
    let out = text
        .chars()
        .map(|ch| {
            if ch.is_ascii_digit() {
                n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                char::from(b'0' + ((n >> 33) % 10) as u8)
            } else {
                ch
            }
        })
        .collect();
    (out, 1.)
}

/// A whole number written the language's way.
fn num(n: i64) -> String {
    crate::lang::cur().thousands(n)
}

fn hours(seconds: i64) -> i64 {
    (seconds as f64 / 3600.).round() as i64
}

// ───────────────────────────── the page ─────────────────────────────

/// The Recap over the whole window (shell/parts.rs: RecapPart), drawn every frame while it moves.
pub fn view(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) -> AnyElement {
    let other_playing = r.music.read(cx).other_playing();
    let Some(x) = r.recap.as_mut() else { return div().into_any_element() };
    let now = Instant::now();
    let dt = x.last_frame.get().map_or(0.016, |t| now.duration_since(t).as_secs_f32().min(0.1));
    x.last_frame.set(Some(now));
    x.dt.set(dt);
    // The beats from where the song really is (read once, a second in).
    if !x.synced && now.saturating_duration_since(x.started) > Duration::from_millis(1200) {
        x.synced = true;
        sync(x, now);
    }
    if let Some(song) = &x.song {
        song.ease(if x.muted || other_playing { 0. } else { 1. }, dt);
    }
    // The month's pages settle once the game's picture and the badges are in, or after WAIT_PICTURES without them.
    if !x.ready && x.data.as_ref().is_some_and(|d| !empty(d)) && ((x.cover_done && x.badges.is_some()) || now.duration_since(x.came) > WAIT_PICTURES) {
        x.pages = pages_of(x.data.as_ref().expect("came"), x.badges.as_deref().unwrap_or(&[]));
        x.ready = true;
        x.page = 0;
        x.entered = now;
        if let Some((page, secs)) = shot_hold() {
            x.page = page.min(x.pages.len() - 1);
            x.entered = now - Duration::from_secs_f32(secs);
        }
    }
    let t = now.duration_since(x.entered).as_secs_f32();
    // Its bars played, the page moves on by itself (the last page stays). The beats are read again from the song as
    // each page comes in (it plays round, and a loop's length is no whole number of beats).
    if x.ready && x.page + 1 < x.pages.len() && t >= page_len() && shot_hold().is_none() {
        x.left = Some((x.page, x.entered, 1.));
        x.page += 1;
        x.entered = now;
        x.race.borrow_mut().clear();
        sync(x, now);
    }
    if x.left.is_some() && now.duration_since(x.entered).as_secs_f32() > 0.35 {
        x.left = None;
    }
    // Still while nothing moves: the last page once it has come in, the music already eased.
    let settling = x.song.as_ref().is_some_and(|s| (s.level.get() - if x.muted || other_playing { 0. } else { 1. }).abs() > 0.01);
    if x.page + 1 < x.pages.len() || t < 4. || x.left.is_some() || settling || !x.ready {
        window.request_animation_frame();
    }
    let x = r.recap.as_ref().expect("shown");
    let size = window.viewport_size();
    let (w, h) = (f32::from(size.width), f32::from(size.height));
    let t = now.duration_since(x.entered).as_secs_f32();
    let body: AnyElement = match &x.data {
        None if x.failed => message(r, "rc.failed", t),
        None => loading(r, t),
        Some(d) if empty(d) => message(r, "rc.empty", t),
        Some(_) if !x.ready => loading(r, t),
        Some(d) => {
            let d = d.clone();
            let page = div().size_full().relative().child(backdrop(x, &d, x.page, t, w, h, cx)).child(div().absolute().inset_0().child(page_of(r, &d, x.page, t, w, h, window, cx)));
            let leaving = x.left.map(|(p, at, by)| {
                let lt = now.duration_since(at).as_secs_f32();
                let out = part(now.duration_since(x.entered).as_secs_f32(), 0., 0.3);
                div()
                    .absolute()
                    .inset_0()
                    .opacity(1. - ease_out(out))
                    .left(px(-by * 40. * ease_out(out)))
                    .child(backdrop(x, &d, p, lt, w, h, cx))
                    .child(div().absolute().inset_0().child(page_of(r, &d, p, lt, w, h, window, cx)))
            });
            div().size_full().relative().children(leaving).child(div().absolute().inset_0().child(page)).into_any_element()
        }
    };
    let x = r.recap.as_ref().expect("shown");
    let focus = x.focus.clone();
    div()
        .id("recap")
        .key_context(CONTEXT)
        .track_focus(&focus)
        .on_action(cx.listener(|r, _: &RecapClose, window, cx| close(r, window, cx)))
        .on_action(cx.listener(|r, _: &RecapBack, _, cx| go(r, -1, cx)))
        .on_action(cx.listener(|r, _: &RecapNext, _, cx| go(r, 1, cx)))
        .on_action(cx.listener(|r, _: &RecapMute, _, cx| mute(r, cx)))
        .size_full()
        .relative()
        .overflow_hidden()
        .bg(c(tint(x, Page::Intro)))
        .font(ui_font())
        .text_color(white(1.))
        // A click on the left third goes back, anywhere else on: under what is on the page, which takes its own.
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .child(div().id("rc-back-zone").w(relative(0.3)).h_full().on_click(cx.listener(|r, _, _, cx| go(r, -1, cx))))
                .child(div().id("rc-next-zone").flex_1().h_full().on_click(cx.listener(|r, _, _, cx| go(r, 1, cx)))),
        )
        .child(div().absolute().inset_0().child(body))
        .child(top(r, now, cx))
        .into_any_element()
}

/// The bar along the top: how far through each page, the month, the music's switch and Close.
fn top(r: &Root, now: Instant, cx: &mut Context<Root>) -> Div {
    let x = r.recap.as_ref().expect("shown");
    let pages = if x.ready { x.pages.len() } else { 1 };
    let t = now.duration_since(x.entered).as_secs_f32();
    let fill = |i: usize| -> f32 {
        if i < x.page {
            1.
        } else if i > x.page {
            0.
        } else if x.page + 1 == pages {
            1.
        } else {
            (t / page_len()).clamp(0., 1.)
        }
    };
    let month = x.data.as_ref().map(|d| month_title(d)).unwrap_or_default();
    let button = |id: &'static str, mark: &'static str, tip: String| {
        hot(id)
            .size(px(36.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .child(icon(mark, 18., white(0.82)))
            .tooltip(move |_, cx| cx.new(|_| Tip(SharedString::from(tip.clone()))).into())
    };
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .px(px(28.))
        .pt(px(10.))
        .flex()
        .flex_col()
        .gap(px(4.))
        // A click on a page's segment opens that page (the segment is taken 8 px over and under its line).
        .child(div().flex().gap(px(6.)).children((0..pages).map(|i| {
            // (The fill is laid in the segment's own row from its left edge, not placed over it: a placed fill
            // sized by a share of the segment landed its own width in from the left.)
            div().id(SharedString::from(format!("rc-seg-{i}"))).flex_1().py(px(8.)).cursor_pointer().on_click(cx.listener(move |r, _, _, cx| {
                cx.stop_propagation();
                let by = r.recap.as_ref().map_or(0, |x| i as i32 - x.page as i32);
                go(r, by, cx);
            })).child(
                div()
                    .h(px(4.))
                    .flex()
                    .rounded_full()
                    .bg(white(0.14))
                    .child(div().h_full().flex_none().rounded_full().w(relative(fill(i))).bg(white(1.))),
            )
        })))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(icon("history", 16., white(1.)))
                .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(r.tr("rc.title")))
                .child(div().text_size(px(T_L)).text_color(white(0.66)).child(month))
                // The song playing and who made it, beside its switch.
                .child(
                    div().flex_1().min_w_0().flex().justify_end().children(x.song.as_ref().map(|_| {
                        let song = playing();
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .min_w_0()
                            .text_size(px(T_M))
                            .text_color(white(0.7))
                            .child(icon("music", 14., white(0.7)))
                            .child(div().truncate().child(format!("{} · {}", song.title, song.by)))
                    })),
                )
                .child(
                    button("rc-mute", if x.muted { "volumeOff" } else { "volume" }, r.tr(if x.muted { "rc.soundOn" } else { "rc.soundOff" }))
                        .on_click(cx.listener(|r, _, _, cx| {
                            cx.stop_propagation();
                            mute(r, cx);
                        })),
                )
                .child(button("rc-close", "x", r.tr("common.close")).on_click(cx.listener(|r, _, window, cx| {
                    cx.stop_propagation();
                    close(r, window, cx);
                }))),
        )
}

/// "November 2026" ("Tháng 11 2026").
fn month_title(d: &Value) -> String {
    let m = int(d, "monthNumber");
    let name = crate::time::month_name(m);
    let mut ch = name.chars();
    let name = match ch.next() {
        Some(f) => f.to_uppercase().collect::<String>() + ch.as_str(),
        None => String::new(),
    };
    format!("{name} {}", int(d, "year"))
}

fn loading(r: &Root, t: f32) -> AnyElement {
    let p = (t * 2.2).sin() * 0.5 + 0.5;
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(div().text_size(px(T_SEC)).text_color(white(0.66)).opacity(0.5 + p * 0.5).child(r.tr("rc.loading")))
        .into_any_element()
}

fn message(r: &Root, key: &str, t: f32) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(rise(div().text_size(px(T_GROUP)).text_color(white(0.82)).child(r.tr(key)), t, 0.1))
        .into_any_element()
}

/// A page's words over its own: a small yellow line, a big line under it.
fn lead(text: String, t: f32) -> Div {
    rise(div().text_size(px(T_GROUP)).font_weight(FontWeight::SEMIBOLD).text_color(white(1.)).child(text), t, 0.1)
}

/// The page's column: in the middle, as wide as reads well.
fn column(w: f32) -> Div {
    div().w(px((w - 96.).min(1080.))).flex().flex_col()
}

fn stage(el: impl IntoElement) -> AnyElement {
    div().size_full().flex().items_center().justify_center().pt(px(56.)).child(el).into_any_element()
}

/// A huge figure (shuffled, then landed with a pop).
fn figure(text: &str, t: f32, land: f32, size: f32, seed: u64) -> Div {
    let (shown, pop) = shuffled(text, t, land, seed);
    div()
        .text_size(px(size * pop))
        .line_height(px(size * 1.08))
        .font_weight(FontWeight::BOLD)
        .font_features(tnum())
        .text_color(if t >= land { white(1.) } else { white(0.82) })
        .whitespace_nowrap()
        .child(shown)
}

fn page_of(r: &Root, d: &Value, page: usize, t: f32, w: f32, h: f32, window: &Window, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    match kind(x, page) {
        Page::Intro => intro(r, d, t, w, h, cx),
        Page::Total => total(r, d, t, w, h, cx),
        Page::Compare => compare(r, d, t, w, h, cx),
        Page::Peak => peak(r, d, t, w, h, cx),
        Page::Game => game(r, d, t, w, h, cx),
        Page::NewGames => new_games(r, d, t, w, h, cx),
        Page::Badges => badges(r, d, t, w, h, cx),
        Page::Race => race(r, d, t, w, cx),
        Page::Watch => watch(r, d, t, w, h, cx),
        Page::Streak => streak(r, d, t, w, cx),
        Page::Last => last(r, d, t, w, h, window, cx),
    }
}

fn avatar(a: &Value, size: f32, cx: &mut App) -> Div {
    let deleted = a.get("deleted").and_then(Value::as_bool).unwrap_or(false);
    let pic = if deleted { None } else { Some(s(a, "avatarUrl")).filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(u, size, cx)) };
    div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .overflow_hidden()
        .bg(black(0.22))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match pic {
            Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Cover)),
            None => d.child(icon("user", size * 0.5, white(0.66))),
        })
}

fn cover(url: &str, size: f32, radius: f32, cx: &mut App) -> Div {
    let pic = Some(url).filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(u, size, cx));
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(radius))
        .overflow_hidden()
        .bg(black(0.22))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match pic {
            Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Cover)),
            None => d.child(icon("gamepad", size * 0.4, white(0.66))),
        })
}

// 1. The month and the accounts that played it: they come up one by one on the beat onto a brick, and hop to it after.
fn intro(r: &Root, d: &Value, t: f32, w: f32, h: f32, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let tint = tint(x, Page::Intro);
    let accounts = arr(d, "accounts");
    let cw = (w - 96.).min(1080.);
    let per = ((cw / 130.).floor() as usize).clamp(3, 8);
    let shown = accounts.len().min(per);
    let more = accounts.len().saturating_sub(shown);
    let b = beat();
    let first = on_beat(x, 0.9);
    let solo = accounts.len() == 1;
    let size = if solo { (h * 0.44).clamp(220., 380.) } else { (cw / per as f32 * 1.6).clamp(170., 270.).min(h * 0.38) };
    let step = size * 0.6;
    let (n, through) = beat_at(x, t);
    let squad = div().flex().items_end().children(accounts.iter().take(shown).enumerate().map(|(i, a)| {
        let at = first + i as f32 * b * 0.5;
        let up = (1. - spring(part(t, at, 0.5))) * size * 0.4;
        let dance = if t > at + 0.6 && (n + i as i64) % 2 == 0 { hop(through, size * 0.07) } else { 0. };
        div().w(px(step)).flex().justify_center().child(div().relative().top(px(up - dance)).opacity(part(t, at, 0.15)).child(body(x, a, size, cx)))
    }));
    let after = first + shown as f32 * b * 0.5;
    let count = (int(d, "accountCount") as f32 * ease_out(part(t, after, 0.9))).round() as i64;
    let title = if accounts.len() == 1 {
        r.i18n.tv("rc.intro.titleSolo", &[("month", &month_title(d)), ("name", s(&accounts[0], "label"))])
    } else {
        r.i18n.tv("rc.intro.title", &[("month", &month_title(d))])
    };
    let ground_w = (step * shown as f32 + size * 0.7 + if more > 0 { 80. } else { 0. }).min(cw);
    stage(
        column(w)
            .items_center()
            .gap(px(16.))
            .child(rise(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(r.tr("rc.title").to_uppercase()), t, 0.05))
            .child(rise(
                div().text_center().text_size(px(if w < 900. { 44. } else { 60. })).line_height(px(if w < 900. { 50. } else { 66. })).font_weight(FontWeight::BOLD).child(title),
                t,
                0.2,
            ))
            .child(
                div()
                    .pt(px(24.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().mb(px(-size * FOOT)).flex().items_end().child(squad).when(more > 0, |d| {
                        d.child(rise(
                            div().pb(px(size * FOOT + 16.)).pl(px(14.)).text_size(px(T_FIG)).font_weight(FontWeight::BOLD).text_color(white(0.82)).child(format!("+{more}")),
                            t,
                            after,
                        ))
                    }))
                    .child(brick(tint, ground_w, 34.)),
            )
            .child(rise(
                div().pt(px(8.)).text_size(px(T_FIG)).text_color(white(0.82)).font_features(tnum()).child(if solo {
                    r.i18n.tv("rc.intro.solo", &[("n", &num(int(d, "daysPlayed"))), ("of", &num(int(d, "daysInMonth")))])
                } else {
                    r.i18n.tv("rc.intro.accounts", &[("n", &num(count))])
                }),
                t,
                after,
            )),
    )
}

// 2. The hours of every account together, and each account standing on a column of bricks as tall as its own.
fn total(r: &Root, d: &Value, t: f32, w: f32, h: f32, cx: &mut Context<Root>) -> AnyElement {
    if arr(d, "accounts").len() == 1 {
        return total_solo(r, d, t, w, h, cx);
    }
    let x = r.recap.as_ref().expect("shown");
    let tint = tint(x, Page::Total);
    let land = on_beat(x, 1.4);
    let total = int(d, "totalSeconds");
    let size = if w < 900. || h < 760. { 84. } else { 132. };
    let days = (total as f64 / 86400.).floor() as i64;
    let cw = (w - 96.).min(1080.);
    let accounts = arr(d, "accounts");
    let n = accounts.len().min(((cw / 120.).floor() as usize).clamp(3, 8));
    let most = accounts.iter().take(n).map(|a| int(a, "seconds")).max().unwrap_or(1).max(1) as f32;
    let col_w = (cw / n.max(1) as f32 - 28.).clamp(64., 132.);
    let tall = (h * 0.24).clamp(70., 300.);
    let fig = (col_w * 1.5).min(170.).min(h * 0.24);
    let b = beat();
    let (beat_n, through) = beat_at(x, t);
    let columns = div().flex().items_end().justify_center().gap(px(28.)).children(accounts.iter().take(n).enumerate().map(|(i, a)| {
        let at = land + 0.3 + i as f32 * b * 0.5;
        let k = ease_out(part(t, at, 1.0));
        let secs = int(a, "seconds");
        let ch = (tall * secs as f32 / most * k).max(14.);
        let dance = if t > at + 1.0 && (beat_n + i as i64) % 2 == 0 { hop(through, fig * 0.06) } else { 0. };
        let shown_hours = (hours(secs) as f32 * k).round() as i64;
        div()
            .w(px(col_w))
            .flex()
            .flex_col()
            .items_center()
            .child(div().relative().top(px(-dance)).mb(px(-fig * FOOT)).opacity(part(t, at, 0.2)).child(body(x, a, fig, cx)))
            .child(
                brick(tint, col_w, ch).flex().justify_center().pt(px(16.)).child(
                    div()
                        .text_size(px(T_L))
                        .font_weight(FontWeight::BOLD)
                        .font_features(tnum())
                        .whitespace_nowrap()
                        .opacity(if ch > 44. { part(t, at + 0.4, 0.3) } else { 0. })
                        .child(r.i18n.tv("rc.hoursShort", &[("n", &num(shown_hours))])),
                ),
            )
            .child(div().pt(px(10.)).w(px(col_w + 24.)).text_center().truncate().text_size(px(T_M)).text_color(white(0.82)).child(s(a, "label").to_string()))
    }));
    stage(
        column(w)
            .items_center()
            .gap(px(12.))
            .child(lead(r.tr("rc.total.lead"), t))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(16.))
                    .child(figure(&num(hours(total)), t, land, size, 11))
                    .child(div().pb(px(size * 0.16)).text_size(px(size * 0.3)).font_weight(FontWeight::SEMIBOLD).opacity(part(t, land, 0.3)).child(r.tr("rc.hours"))),
            )
            .when(days > 0, |el| el.child(rise(div().text_size(px(T_FIG)).text_color(white(0.82)).child(r.i18n.tv("rc.total.days", &[("n", &num(days))])), t, land + 2. * beat())))
            .child(div().pt(px(40.)).flex().justify_center().child(columns))
            .when(accounts.len() > n, |el| {
                el.child(rise(div().pt(px(6.)).text_size(px(T_SEC)).text_color(white(0.72)).child(r.i18n.tv("rc.total.more", &[("n", &num((accounts.len() - n) as i64))])), t, land + 0.3 + n as f32 * b * 0.5))
            }),
    )
}

// 3. The most accounts at once: a counter that rolls, the accounts going by under it.
fn peak(r: &Root, d: &Value, t: f32, w: f32, h: f32, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let n = int(d.get("peak").unwrap_or(&Value::Null), "accounts");
    let land = on_beat(x, 1.8);
    let size: f32 = if w < 900. { 120. } else { 176. };
    let line = size * 1.1;
    let digits: Vec<u32> = n.to_string().chars().filter_map(|ch| ch.to_digit(10)).collect();
    let count = digits.len();
    let roll = div().flex().children(digits.iter().enumerate().map(|(i, digit)| {
        // Each wheel turns twice round and stops on its digit, the last one on the beat.
        let stop = land - (count - 1 - i) as f32 * beat() * 0.5;
        let p = ease_out_quart(part(t, stop - 1.4, 1.4));
        let goal = (20 + digit) as f32;
        let at = goal * p;
        div().h(px(line)).overflow_hidden().child(
            div().relative().top(px(-at * line)).flex().flex_col().children((0..30).map(|k| {
                div().h(px(line)).flex().items_center().text_size(px(size)).font_weight(FontWeight::BOLD).font_features(tnum()).child((k % 10).to_string())
            })),
        )
    }));
    let when = d.pointer("/peak/at").and_then(Value::as_str).and_then(crate::time::iso_secs).map(|secs| {
        let local = secs + crate::time::utc_offset_secs();
        let day = local.div_euclid(86_400);
        let (_, m, dd) = crate::time::civil(day);
        let rest = local.rem_euclid(86_400);
        r.i18n.tv(
            "rc.peak.when",
            &[("day", &format!("{} {}", crate::time::day_long(crate::time::weekday(day)), crate::time::dm(dd, m))), ("time", &crate::time::hm(rest / 3600, rest / 60 % 60))],
        )
    });
    // The accounts walking by under it, on the floor along the page's foot.
    let accounts = arr(d, "accounts");
    let walk = (h * 0.2).clamp(110., 190.);
    let floor = (h * 0.1).clamp(40., 110.);
    let step = walk * 0.72;
    let row: Vec<&Value> = accounts.iter().cycle().take(accounts.len().max(1) * (40 / accounts.len().max(1) + 1)).collect();
    let slide = (t * 46.) % (accounts.len().max(1) as f32 * step);
    let band = div()
        .w(px(w))
        .flex()
        .flex_col()
        .opacity(part(t, land, 0.5))
        .child(
            div().w(px(w)).h(px(walk)).mb(px(-walk * FOOT)).overflow_hidden().relative().child(div().absolute().top_0().left(px(-slide)).flex().children(row.into_iter().take(60).enumerate().map(|(i, a)| {
                let bob = ((t * 7. + i as f32 * 1.3).sin()).abs() * 4.;
                div().w(px(step)).flex().justify_center().child(div().relative().top(px(-bob)).child(body(x, a, walk, cx)))
            }))),
        )
        .child(brick(tint(x, Page::Peak), w, floor));
    let words_h = h - walk * (1. - FOOT) - floor;
    div()
        .size_full()
        .relative()
        .child(div().absolute().left_0().right_0().bottom_0().child(band))
        .child(
            div().absolute().top_0().left_0().right_0().h(px(words_h)).pt(px(56.)).flex().items_center().justify_center().child(
            column(w)
                .items_center()
                .gap(px(10.))
                .child(lead(r.tr("rc.peak.lead"), t))
                .child(div().flex().items_end().gap(px(18.)).child(roll).child(
                    div().pb(px(size * 0.2)).text_size(px(T_FIG)).font_weight(FontWeight::SEMIBOLD).opacity(part(t, land, 0.3)).child(r.tr("rc.peak.unit")),
                ))
                .children(when.map(|wn| rise(div().text_size(px(T_SEC)).text_color(white(0.82)).child(wn), t, land + beat() * 2.))),
            ),
        )
        .into_any_element()
}

// 4. The game played most: its icon stands as a door at the end of a brick road and the accounts walk in one after
// another; the month's other games beside it with their shares.
fn game(r: &Root, d: &Value, t: f32, w: f32, h: f32, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let tint = tint(x, Page::Game);
    let games = arr(d, "games");
    let Some(top) = games.first() else { return message(r, "rc.empty", t) };
    let total = int(d, "totalSeconds").max(1);
    let share = |g: &Value| {
        let p = int(g, "seconds") as f32 / total as f32 * 100.;
        if p < 1. { "<1%".to_string() } else { format!("{}%", p.round() as i64) }
    };
    let pill = |text: String| {
        div().px(px(12.)).py(px(3.)).rounded_full().bg(white(1.)).text_color(c(tint)).text_size(px(T_L)).font_weight(FontWeight::BOLD).font_features(tnum()).child(text)
    };
    let b = beat();
    let land = on_beat(x, 0.6);
    let wide = w >= 1000.;
    let sw = (w - 96.).min(1080.);
    let edge = (w - sw) / 2.;
    let door = (h * 0.26).clamp(140., 230.);
    let fig = door * 0.9;
    let road = 28.;
    let scene_h = door + road + 24.;
    let door_x = edge + if wide { sw * 0.56 - door / 2. } else { sw - door };
    let pop = spring(part(t, land, 0.7));
    // The accounts walking in, one every second beat, round and round.
    let walkers: Vec<&Value> = arr(d, "accounts").iter().take(6).collect();
    let start = land + 0.4;
    let gap = 2. * b;
    let trip = 6. * b;
    let lap = (gap * walkers.len().max(1) as f32).max(trip + gap);
    let from = -fig;
    let to = door_x + door / 2. - fig / 2.;
    let walking = walkers.iter().enumerate().filter_map(|(i, a)| {
        let since = t - start - i as f32 * gap;
        if since < 0. {
            return None;
        }
        let p = since.rem_euclid(lap) / trip;
        if p >= 1. {
            return None;
        }
        // (Into the door at the end: smaller as it goes, and gone.)
        let inn = ((p - 0.86) / 0.14).clamp(0., 1.);
        let size = fig * (1. - 0.45 * inn);
        let left = from + (to - from) * p.min(1.) + (fig - size) / 2.;
        let bob = ((since * std::f32::consts::PI * 2. / b).sin()).abs() * 5.;
        Some(div().absolute().left(px(left)).bottom(px(road - size * FOOT + bob)).opacity(1. - inn).child(body(x, a, size, cx)))
    }).collect::<Vec<_>>();
    let others = games.iter().skip(1).take(4).enumerate().map(|(i, g)| {
        rise(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(cover(s(g, "iconUrl"), 44., 10., cx))
                .child(div().w(px(160.)).truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(s(g, "name").to_string()))
                .child(pill(share(g))),
            t,
            land + 0.6 + i as f32 * b * 0.5,
        )
    }).collect::<Vec<_>>();
    let scene = div()
        .w(px(w))
        .h(px(scene_h))
        .relative()
        .overflow_hidden()
        .child(div().absolute().left_0().bottom_0().child(brick(tint, w, road)))
        .children(walking)
        .child(
            div()
                .absolute()
                .left(px(door_x))
                .bottom(px(road))
                .opacity(part(t, land, 0.2))
                .child(div().relative().top(px((1. - pop) * 50.)).p(px(7.)).rounded(px(door * 0.2 + 7.)).bg(white(1.)).child(cover(s(top, "iconUrl"), door - 14., door * 0.2, cx))),
        )
        .when(wide, |d| d.child(div().absolute().left(px(door_x + door + 48.)).bottom(px(road + 18.)).flex().flex_col().gap(px(12.)).children(others)));
    let top_account = top.pointer("/topAccount/label").and_then(Value::as_str).unwrap_or_default().to_string();
    let after = land + 0.3;
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .pt(px(56.))
        .gap(px(30.))
        .child(
            column(w)
                .gap(px(10.))
                .child(lead(r.tr("rc.game.lead"), t))
                .child(rise(div().text_size(px(if w < 900. { 40. } else { 56. })).line_height(px(if w < 900. { 46. } else { 62. })).font_weight(FontWeight::BOLD).child(s(top, "name").to_string()), t, after))
                .child(rise(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(div().text_size(px(T_FIG)).font_features(tnum()).text_color(white(0.9)).child(r.i18n.tv("rc.game.hours", &[("n", &num(hours(int(top, "seconds"))))])))
                        .child(pill(share(top))),
                    t,
                    after + b,
                ))
                .when(!top_account.is_empty(), |el| {
                    el.child(rise(div().text_size(px(T_SEC)).text_color(white(0.72)).child(r.i18n.tv("rc.game.top", &[("name", &top_account)])), t, after + b * 2.))
                })
                .when(int(d, "gameCount") > 1, |el| {
                    el.child(rise(div().text_size(px(T_SEC)).text_color(white(0.72)).child(r.i18n.tv("rc.game.count", &[("n", &num(int(d, "gameCount")))])), t, after + b * 3.))
                }),
        )
        .child(scene)
        .into_any_element()
}

/// A figure of the month told in a row: its mark, its words and its figure, on a faint plate.
fn fact(mark: &'static str, label: String, value: String, t: f32, at: f32) -> Div {
    rise(
        div()
            .px(px(18.))
            .py(px(12.))
            .rounded(px(R_PANEL))
            .bg(white(0.08))
            .flex()
            .items_center()
            .gap(px(14.))
            .child(icon(mark, 20., white(0.82)))
            .child(div().flex_1().min_w_0().truncate().text_size(px(T_L)).text_color(white(0.82)).child(label))
            .child(div().text_size(px(T_TITLE)).font_weight(FontWeight::BOLD).font_features(tnum()).whitespace_nowrap().child(value)),
        t,
        at,
    )
}

// 2, one account alone. It stands big on its bricks beside its hours, and the month's figures of it in rows.
fn total_solo(r: &Root, d: &Value, t: f32, w: f32, h: f32, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let tint = tint(x, Page::Total);
    let a = &arr(d, "accounts")[0];
    let land = on_beat(x, 1.4);
    let b = beat();
    let total = int(d, "totalSeconds");
    let size = if w < 900. || h < 760. { 96. } else { 150. };
    let wide = w >= 1000.;
    let hero = (h * 0.56).clamp(240., 520.);
    let stand = div()
        .flex()
        .flex_col()
        .items_center()
        .opacity(part(t, 0.2, 0.3))
        .child(div().relative().top(px((1. - spring_soft(part(t, 0.2, 0.7))) * 40.)).mb(px(-hero * FOOT)).child(body(x, a, hero, cx)))
        .child(brick(tint, hero * 0.62, 48.));
    let top_game = arr(d, "games").first();
    let mut facts = vec![("calendar", r.tr("rc.solo.days"), r.i18n.tv("rc.solo.daysOf", &[("n", &num(int(d, "daysPlayed"))), ("of", &num(int(d, "daysInMonth")))]))];
    if int(a, "longestSeconds") > 0 {
        facts.push(("clock", r.tr("rc.solo.longest"), crate::time::span(int(a, "longestSeconds"))));
    }
    if let Some(g) = top_game {
        facts.push(("gamepad", s(g, "name").to_string(), r.i18n.tv("rc.hoursShort", &[("n", &num(hours(int(g, "seconds"))))])));
    }
    if hours(int(d, "nightSeconds")) > 0 {
        facts.push(("moon", r.tr("rc.solo.night"), r.i18n.tv("rc.hoursShort", &[("n", &num(hours(int(d, "nightSeconds"))))])));
    }
    let rows = div().w(px(if wide { 420. } else { (w - 96.).min(520.) })).flex().flex_col().gap(px(10.)).children(
        facts.into_iter().enumerate().map(|(i, (mark, label, value))| fact(mark, label, value, t, land + 2. * b + i as f32 * b * 0.5)),
    );
    let words = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(lead(r.i18n.tv("rc.solo.lead", &[("name", s(a, "label"))]), t))
        .child(
            div()
                .flex()
                .items_end()
                .gap(px(16.))
                .child(figure(&num(hours(total)), t, land, size, 11))
                .child(div().pb(px(size * 0.16)).text_size(px(size * 0.3)).font_weight(FontWeight::SEMIBOLD).opacity(part(t, land, 0.3)).child(r.tr("rc.hours"))),
        )
        .child(div().pt(px(10.)).child(rows));
    let page = if wide {
        column(w).flex_row().items_end().justify_center().gap(px(64.)).child(stand).child(div().pb(px(40.)).child(words))
    } else {
        column(w).items_center().gap(px(20.)).child(words)
    };
    stage(page)
}

// The month against the month before: its change huge, the two months as columns of bricks side by side, the account
// that played most standing on this month's.
fn compare(r: &Root, d: &Value, t: f32, w: f32, h: f32, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let tint = tint(x, Page::Compare);
    let before = d.get("before").cloned().unwrap_or(Value::Null);
    let (prev, now) = (int(&before, "totalSeconds"), int(d, "totalSeconds"));
    let change = change_of(d).unwrap_or(0.);
    let land = on_beat(x, 1.4);
    let b = beat();
    let size = if w < 900. || h < 760. { 110. } else { 168. };
    let prev_name = crate::time::month_name(int(&before, "monthNumber"));
    let this_name = crate::time::month_name(int(d, "monthNumber"));
    let same = change.abs() < 3.;
    let unit = if same {
        r.i18n.tv("rc.compare.same", &[("month", &prev_name)])
    } else if change > 0. {
        r.i18n.tv("rc.compare.more", &[("month", &prev_name)])
    } else {
        r.i18n.tv("rc.compare.less", &[("month", &prev_name)])
    };
    let (night_prev, night_now) = (hours(int(&before, "nightSeconds")), hours(int(d, "nightSeconds")));
    let words = div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .child(lead(r.tr("rc.compare.lead"), t))
        .child(figure(&if same { "=".to_string() } else { signed_share(change) }, t, land, size, 31))
        .child(rise(div().max_w(px(460.)).text_size(px(T_FIG)).font_weight(FontWeight::SEMIBOLD).child(unit), t, land + 0.2))
        .child(rise(
            div().text_size(px(T_SEC)).text_color(white(0.78)).font_features(tnum()).child(r.i18n.tv(
                "rc.compare.hours",
                &[("now", &num(hours(now))), ("prev", &num(hours(prev))), ("month", &prev_name)],
            )),
            t,
            land + b * 2.,
        ))
        .when(night_prev > 0 || night_now > 0, |el| {
            el.child(rise(
                div().text_size(px(T_SEC)).text_color(white(0.78)).font_features(tnum()).child(r.i18n.tv("rc.compare.night", &[("prev", &num(night_prev)), ("now", &num(night_now))])),
                t,
                land + b * 3.,
            ))
        });
    // The two months' columns.
    let tall = (h * 0.42).clamp(140., 400.);
    let most = prev.max(now).max(1) as f32;
    let col_w = if w < 1000. { 110. } else { 150. };
    let fig = col_w * 1.5;
    let column_of = |secs: i64, name: &str, at: f32, dark: bool, top: Option<Div>| {
        let k = ease_out(part(t, at, 1.1));
        let ch = (tall * secs as f32 / most * k).max(18.);
        let shown = (hours(secs) as f32 * k).round() as i64;
        div()
            .w(px(col_w + 40.))
            .flex()
            .flex_col()
            .items_center()
            .children(top)
            .child(
                brick(if dark { over(tint, 0x000000, 0.32) } else { tint }, col_w, ch).flex().justify_center().pt(px(16.)).child(
                    div().text_size(px(T_L)).font_weight(FontWeight::BOLD).font_features(tnum()).whitespace_nowrap().opacity(if ch > 44. { part(t, at + 0.5, 0.3) } else { 0. }).child(r.i18n.tv("rc.hoursShort", &[("n", &num(shown))])),
                ),
            )
            .child(div().pt(px(10.)).text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(white(if dark { 0.66 } else { 1. })).child(name.to_string()))
    };
    let winner = arr(d, "accounts").first().map(|a| {
        let at = land + 1.4;
        div().relative().top(px((1. - spring_soft(part(t, at, 0.6))) * 30.)).opacity(part(t, at, 0.2)).mb(px(-fig * FOOT)).child(body(x, a, fig, cx))
    });
    let columns = div()
        .flex()
        .items_end()
        .gap(px(28.))
        .child(column_of(prev, prev_name, land, true, None))
        .child(column_of(now, this_name, land + b, false, winner));
    let page = if w >= 1000. {
        column(w).flex_row().items_end().gap(px(56.)).child(div().flex_1().min_w_0().pb(px(60.)).child(words)).child(columns)
    } else {
        column(w).items_center().gap(px(28.)).child(words).child(columns)
    };
    stage(page)
}

// The games new to the accounts this month: each on its own brick, coming up one a beat, with its hours and the day
// and account it was first played.
fn new_games(r: &Root, d: &Value, t: f32, w: f32, h: f32, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let tint = tint(x, Page::NewGames);
    let list = arr(d, "newGames");
    let n = list.len();
    let land = on_beat(x, 1.2);
    let b = beat();
    let size = if w < 900. || h < 760. { 110. } else { 160. };
    let cw = (w - 96.).min(1080.);
    let tile = (cw / n.max(2) as f32 - 48.).clamp(130., 220.).min(h * 0.26);
    let tiles = list.iter().enumerate().map(|(i, g)| {
        let at = land + 0.5 + i as f32 * b;
        let pop = spring(part(t, at, 0.6));
        let first = g.pointer("/firstAccount/label").and_then(Value::as_str).unwrap_or_default().to_string();
        let day = int(g, "firstDay");
        div()
            .w(px(tile + 48.))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .relative()
                    .top(px((1. - pop) * 60.))
                    .opacity(part(t, at, 0.2))
                    .p(px(6.))
                    .rounded(px(tile * 0.2 + 6.))
                    .bg(white(1.))
                    .child(cover(s(g, "iconUrl"), tile - 12., tile * 0.2, cx)),
            )
            .child(div().opacity(part(t, at, 0.2)).child(brick(tint, tile * 0.86, 24.)))
            .child(rise(div().pt(px(8.)).w(px(tile + 48.)).text_center().truncate().text_size(px(T_TITLE)).font_weight(FontWeight::BOLD).child(s(g, "name").to_string()), t, at + 0.2))
            .child(rise(div().text_size(px(T_L)).font_features(tnum()).text_color(white(0.9)).child(r.i18n.tv("rc.game.hours", &[("n", &num(hours(int(g, "seconds"))))])), t, at + 0.3))
            .when(day > 0, |el| {
                el.child(rise(
                    div().w(px(tile + 48.)).text_center().truncate().text_size(px(T_M)).text_color(white(0.72)).child(if first.is_empty() {
                        r.i18n.tv("rc.new.day", &[("day", &num(day))])
                    } else {
                        r.i18n.tv("rc.new.dayBy", &[("day", &num(day)), ("name", &first)])
                    }),
                    t,
                    at + 0.4,
                ))
            })
    });
    stage(
        column(w)
            .items_center()
            .gap(px(12.))
            .child(lead(r.tr("rc.new.lead"), t))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(16.))
                    .child(figure(&num(n as i64), t, land, size, 41))
                    .child(div().pb(px(size * 0.16)).text_size(px(size * 0.26)).font_weight(FontWeight::SEMIBOLD).opacity(part(t, land, 0.3)).child(r.tr("rc.new.unit"))),
            )
            .child(div().pt(px(36.)).flex().justify_center().items_start().gap(px(8.)).children(tiles)),
    )
}

// The badges the accounts won this month: their count, the badges coming up a few a beat on white plates, and the
// accounts that won most.
fn badges(r: &Root, d: &Value, t: f32, w: f32, h: f32, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let list: &[Value] = x.badges.as_deref().unwrap_or(&[]);
    let n = list.len();
    let land = on_beat(x, 1.2);
    let b = beat();
    let size = if w < 900. || h < 760. { 110. } else { 160. };
    let cw = (w - 96.).min(1080.);
    let plate = if h < 760. { 76. } else { 96. };
    let gap = 16.;
    let per_row = (((cw + gap) / (plate + gap)).floor() as usize).clamp(4, 10);
    let shown = n.min(per_row * 2);
    let grid = div().w(px(cw)).flex().flex_wrap().justify_center().gap(px(gap)).children(list.iter().take(shown).enumerate().map(|(i, v)| {
        let at = land + 0.6 + i as f32 * b * 0.25;
        let pop = spring(part(t, at, 0.5));
        let pic = Some(s(v, "pic")).filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(u, plate - 14., cx));
        div()
            .relative()
            .top(px((1. - pop) * 30.))
            .opacity(part(t, at, 0.15))
            .size(px(plate))
            .rounded(px(plate * 0.26))
            .bg(white(1.))
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(px(plate - 14.)).rounded_full().overflow_hidden().bg(black(0.08)).flex().items_center().justify_center().map(|el| match pic {
                Some(p) => el.child(img(p).size_full().object_fit(ObjectFit::Cover)),
                None => el.child(icon("star", plate * 0.4, black(0.3))),
            }))
    }));
    // The accounts that won most, with how many.
    let accounts = arr(d, "accounts");
    let mut by: Vec<(String, usize)> = Vec::new();
    for v in list {
        let id = s(v, "account");
        match by.iter_mut().find(|e| e.0 == id) {
            Some(e) => e.1 += 1,
            None => by.push((id.to_string(), 1)),
        }
    }
    by.sort_by(|a, b| b.1.cmp(&a.1));
    let after = land + 0.6 + shown as f32 * b * 0.25 + b;
    let winners = div().flex().flex_wrap().justify_center().gap(px(12.)).children(by.iter().take(if accounts.len() > 1 { 4 } else { 0 }).enumerate().filter_map(|(i, (id, k))| {
        let a = accounts.iter().find(|a| s(a, "id") == id)?;
        Some(rise(
            div()
                .pl(px(6.))
                .pr(px(16.))
                .py(px(6.))
                .rounded_full()
                .bg(white(0.1))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(avatar(a, 34., cx))
                .child(div().max_w(px(160.)).truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(s(a, "label").to_string()))
                .child(div().text_size(px(T_L)).font_weight(FontWeight::BOLD).font_features(tnum()).child(num(*k as i64))),
            t,
            after + i as f32 * b * 0.5,
        ))
    }));
    let newest = list.first().map(|v| {
        let name = s(v, "name").to_string();
        match v.get("game").and_then(Value::as_str).filter(|g| !g.is_empty()) {
            Some(g) => r.i18n.tv("rc.badges.newestIn", &[("name", &name), ("game", g)]),
            None => r.i18n.tv("rc.badges.newest", &[("name", &name)]),
        }
    });
    stage(
        column(w)
            .items_center()
            .gap(px(12.))
            .child(lead(r.tr("rc.badges.lead"), t))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(16.))
                    .child(figure(&num(n as i64), t, land, size, 51))
                    .child(div().pb(px(size * 0.16)).text_size(px(size * 0.26)).font_weight(FontWeight::SEMIBOLD).opacity(part(t, land, 0.3)).child(r.tr("rc.badges.unit"))),
            )
            .children(newest.map(|text| rise(div().max_w(px(cw)).truncate().text_size(px(T_SEC)).text_color(white(0.8)).child(text), t, land + b)))
            .child(div().pt(px(24.)).child(grid))
            .when(n > shown, |el| el.child(rise(div().text_size(px(T_SEC)).text_color(white(0.72)).child(r.i18n.tv("rc.badges.more", &[("n", &num((n - shown) as i64))])), t, after)))
            .child(div().pt(px(14.)).child(winners)),
    )
}

/// The race's rows: each account's hours up to day `day` (and part of the next).
fn played_by(a: &Value, day: f32) -> f32 {
    let daily = arr(a, "daily");
    let whole = day.floor() as usize;
    let mut sum: f32 = daily.iter().take(whole).filter_map(Value::as_i64).map(|v| v as f32).sum();
    if let Some(v) = daily.get(whole).and_then(Value::as_i64) {
        sum += v as f32 * (day - whole as f32);
    }
    sum / 3600.
}

// 5. The hardest-working account: the accounts race through the month, then the winner turns to face you.
fn race(r: &Root, d: &Value, t: f32, w: f32, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let runners: Vec<&Value> = arr(d, "accounts").iter().filter(|a| a.get("daily").is_some_and(Value::is_array)).collect();
    let Some(winner) = arr(d, "accounts").first() else { return message(r, "rc.empty", t) };
    let days = int(d, "daysInMonth").max(1) as f32;
    let end = on_beat(x, 5.2);
    let p = ease_in_out(part(t, 0.7, end - 0.7));
    let day = p * days;
    let values: Vec<(String, f32)> = runners.iter().map(|a| (s(a, "id").to_string(), played_by(a, day))).collect();
    let most = values.iter().map(|v| v.1).fold(0.01, f32::max);
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|a, b| values[*b].1.partial_cmp(&values[*a].1).unwrap_or(std::cmp::Ordering::Equal));
    let dt = x.dt.get();
    let row_h = 56.;
    let mut places = x.race.borrow_mut();
    let rows_w = if w < 1000. { w - 96. } else { (w - 96.) * 0.58 };
    let rows = div().w(px(rows_w)).h(px(row_h * runners.len() as f32)).relative().children(order.iter().enumerate().map(|(rank, i)| {
        let (id, v) = &values[*i];
        let place = places.entry(id.clone()).or_insert(rank as f32);
        *place += (rank as f32 - *place) * (dt * 9.).min(1.);
        let a = runners[*i];
        let first = rank == 0 && *v > 0.;
        let bar_w = ((rows_w - 240.) * v / most).max(4.);
        div()
            .absolute()
            .top(px(*place * row_h))
            .left_0()
            .right_0()
            .h(px(row_h - 10.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(avatar(a, 38., cx))
            .child(div().w(px(110.)).truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(s(a, "label").to_string()))
            .child(div().h(px(26.)).w(px(bar_w)).rounded(px(6.)).bg(if first { white(1.) } else { white(0.18) }))
            .child(div().text_size(px(T_L)).font_features(tnum()).text_color(white(0.82)).child(r.i18n.tv("rc.hoursShort", &[("n", &num(v.round() as i64))])))
    }));
    drop(places);
    let counter = div()
        .text_size(px(T_SEC))
        .font_features(tnum())
        .text_color(white(0.66))
        .child(r.i18n.tv("rc.race.day", &[("n", &(day.ceil().max(1.) as i64).to_string())]));
    // The winner, once the race is run.
    let won = end + 0.15;
    let stand = if w < 1000. { 230. } else { 300. };
    let face_el = div().flex().flex_col().items_center().child(div().mb(px(-stand * FOOT)).child(body(x, winner, stand, cx))).child(brick(tint(x, Page::Race), stand * 0.55, 46.));
    let winner_box = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(8.))
        .opacity(ease_out(part(t, won, 0.4)))
        .child(div().relative().top(px((1. - spring_soft(part(t, won, 0.6))) * 30.)).child(face_el))
        .child(div().text_size(px(T_STAGE)).font_weight(FontWeight::BOLD).child(s(winner, "label").to_string()))
        .child(div().text_size(px(T_FIG)).font_features(tnum()).text_color(white(1.)).child(r.i18n.tv("rc.game.hours", &[("n", &num(hours(int(winner, "seconds"))))])))
        .child(
            div()
                .text_size(px(T_L))
                .text_color(white(0.82))
                .child(r.i18n.tv("rc.race.longest", &[("t", &crate::time::span(int(winner, "longestSeconds")))])),
        );
    let wide = w >= 1000.;
    stage(
        column(w)
            .gap(px(22.))
            .child(div().flex().items_end().child(lead(r.tr("rc.race.lead"), t)).child(div().flex_1()).child(counter))
            .child(if wide {
                div().flex().items_center().gap(px(28.)).child(rows).child(div().flex_1().flex().justify_center().child(winner_box))
            } else if t < won {
                div().child(rows)
            } else {
                div().flex().justify_center().child(winner_box)
            }),
    )
}

// 6. What Bloxkeep watched over, by night: the night's hours, the drops by why, and the accounts on their bricks under
// the stars; now and then one falls off and is put back on, as Bloxkeep did each time it rejoined.
fn watch(r: &Root, d: &Value, t: f32, w: f32, h: f32, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let tint = tint(x, Page::Watch);
    let land = on_beat(x, 1.4);
    let size = if w < 900. || h < 760. { 80. } else { 120. };
    let b = beat();
    let wide = w >= 1000.;
    let kinds = arr(d, "dropKinds");
    let chips = div().flex().flex_wrap().gap(px(12.)).children(kinds.iter().enumerate().map(|(i, k)| {
        let at = land + 2. * b + i as f32 * b;
        let n = (int(k, "times") as f32 * ease_out(part(t, at, 0.8))).round() as i64;
        rise(
            div()
                .px(px(16.))
                .py(px(12.))
                .rounded(px(R_PANEL))
                .bg(white(0.08))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(T_TITLE)).font_weight(FontWeight::BOLD).font_features(tnum()).child(num(n)))
                .child(div().text_size(px(T_M)).text_color(white(0.82)).child(r.tr(&format!("stats.why.{}", s(k, "kind"))))),
            t,
            at,
        )
    }));
    let rejoin_at = land + (2 + kinds.len()) as f32 * b + b;
    let rejoins = int(d, "rejoins");
    let words = div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(lead(r.tr("rc.watch.lead"), t))
        .child(div().flex().items_end().gap(px(16.)).child(figure(&num(hours(int(d, "nightSeconds"))), t, land, size, 61)).child(
            div().pb(px(size * 0.18)).max_w(px(300.)).text_size(px(T_FIG)).font_weight(FontWeight::SEMIBOLD).opacity(part(t, land, 0.3)).child(r.tr("rc.watch.night")),
        ))
        .when(!kinds.is_empty(), |el| el.child(rise(div().pt(px(8.)).text_size(px(T_SEC)).text_color(white(0.7)).child(r.i18n.tv("rc.watch.drops", &[("n", &num(int(d, "drops")))])), t, land + b)).child(chips))
        .when(rejoins > 0, |el| {
            el.child(rise(
                div()
                    .pt(px(10.))
                    .flex()
                    .items_end()
                    .gap(px(12.))
                    .child(div().text_size(px(56.)).font_weight(FontWeight::BOLD).font_features(tnum()).child(num((rejoins as f32 * ease_out(part(t, rejoin_at, 0.9))).round() as i64)))
                    .child(div().flex_1().min_w_0().pb(px(10.)).text_size(px(T_FIG)).text_color(white(0.82)).child(r.tr("rc.watch.rejoins"))),
                t,
                rejoin_at,
            ))
        });
    // The sky: stars twinkling, and the moon.
    let stars = (0..48).map(|i| {
        let fx = ((i * 7919 + 13) % 997) as f32 / 997.;
        let fy = ((i * 104729 + 7) % 991) as f32 / 991.;
        let dot = 2. + (i % 3) as f32;
        let glow = 0.25 + 0.5 * ((t * (0.7 + fx) + i as f32).sin()).abs();
        div().absolute().left(px(fx * w)).top(px(56. + fy * (h * 0.7))).size(px(dot)).rounded_full().bg(white(glow))
    });
    // A town of brick blocks along the foot, a few windows lit, studs along the roofs.
    let mut town = Vec::new();
    let mut at = -20.;
    let mut i = 0usize;
    while at < w {
        let bw = 80. + ((i * 37) % 5) as f32 * 26.;
        let bh = h * (0.1 + ((i * 53) % 7) as f32 * 0.024);
        let cols = ((bw - 20.) / 24.).floor().max(1.) as usize;
        let rows = ((bh - 30.) / 30.).floor().max(0.) as usize;
        let windows = (0..rows * cols).map(move |k| {
            let lit = (k * 31 + i * 17 + (k / cols) * 7) % 6 == 0;
            div().w(px(10.)).h(px(14.)).rounded(px(2.)).bg(if lit { hsla(45. / 360., 0.95, 0.72, 0.8) } else { white(0.05) })
        });
        let studs = ((bw / 30.).floor() as usize).max(2);
        town.push(
            div()
                .absolute()
                .left(px(at))
                .bottom_0()
                .w(px(bw))
                .flex()
                .flex_col()
                .child(div().w(px(bw)).h(px(6.)).flex().justify_around().children((0..studs).map(|_| div().w(px(12.)).h_full().rounded_t(px(2.)).bg(shade(tint, -0.22)))))
                .child(div().w(px(bw)).h(px(bh)).bg(shade(tint, -0.28)).pt(px(16.)).px(px(10.)).flex().flex_wrap().gap_x(px(14.)).gap_y(px(16.)).children(windows)),
        );
        at += bw + 8. + ((i * 29) % 3) as f32 * 10.;
        i += 1;
    }
    let moon = (w * 0.06).clamp(56., 96.);
    let sky = div()
        .absolute()
        .inset_0()
        .opacity(part(t, 0., 0.8))
        .children(stars)
        .children(town)
        .child(div().absolute().left(px(w * 0.84)).top(px(h * 0.14)).size(px(moon)).rounded_full().bg(white(0.92)).child(div().absolute().left(px(moon * 0.32)).top(px(-moon * 0.14)).size(px(moon)).rounded_full().bg(c(tint))));
    // The accounts on their bricks; one falls off every fourth beat and is put back on.
    let standing: Vec<&Value> = arr(d, "accounts").iter().take(if wide { 4 } else if w >= 760. { 2 } else { 0 }).collect();
    let m = standing.len().max(1);
    let fig = if wide && h >= 760. { 150. } else { 104. };
    let (blk_w, blk_h) = (fig * 0.68, fig * 0.46);
    let start = land + 2. * b;
    let cycle = 4. * b;
    let turn = (t > start).then(|| {
        let q = (t - start) / cycle;
        (q.floor() as usize % m, q - q.floor())
    });
    let scene = div().flex().items_end().gap(px(26.)).children(standing.iter().enumerate().map(|(i, a)| {
        let (dy, seen, back) = match turn {
            Some((who, p)) if who == i => {
                if p < 0.3 {
                    let q = p / 0.3;
                    (q * q * h * 0.5, 1. - q, 0.)
                } else if p < 0.55 {
                    (0., 0., 0.)
                } else {
                    let q = ((p - 0.55) / 0.3).min(1.);
                    (-(1. - spring(q)) * fig * 1.6, (q * 4.).min(1.), if p > 0.7 { 1. - ((p - 0.7) / 0.3) } else { 0. })
                }
            }
            _ => (0., 1., 0.),
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .opacity(part(t, land + i as f32 * b * 0.5, 0.3))
            .child(div().h(px(30.)).opacity(back).child(div().px(px(10.)).py(px(2.)).rounded_full().bg(white(1.)).text_color(c(tint)).text_size(px(T_L)).font_weight(FontWeight::BOLD).child("+1")))
            .child(div().relative().top(px(dy)).opacity(seen).mb(px(-fig * FOOT)).child(body(x, a, fig, cx)))
            .child(brick(over(tint, 0xffffff, 0.12), blk_w, blk_h))
    }));
    let page = column(w).flex_row().items_end().gap(px(40.)).child(div().flex_1().min_w_0().child(words)).child(scene);
    div().size_full().relative().child(sky).child(div().absolute().inset_0().child(stage(page))).into_any_element()
}

// 7. The longest run of days an account played through: the month's days as a row of bricks lighting up, and the
// account that kept it walking along them.
fn streak(r: &Root, d: &Value, t: f32, w: f32, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let tint = tint(x, Page::Streak);
    let land = on_beat(x, 1.5);
    let size = if w < 900. { 120. } else { 176. };
    let full = d.pointer("/fullStreak/days").and_then(Value::as_i64).unwrap_or(0);
    let (n, unit, who) = if full > 0 {
        (full, r.tr("rc.streak.full"), d.pointer("/fullStreak/label").and_then(Value::as_str).map(str::to_string))
    } else {
        (int(d, "playStreak"), r.tr("rc.streak.played"), None)
    };
    let list = arr(d, "fullDayList");
    let daily = arr(d, "dailySeconds");
    let cw = (w - 96.).min(1080.);
    let days = list.len().max(1);
    let gap = 5.;
    let bw = ((cw - gap * (days - 1) as f32) / days as f32).clamp(14., 34.).floor();
    let bh = (bw * 0.72).max(16.);
    let lit_at = |i: usize| land + 0.3 + i as f32 * 0.05;
    let bricks = div().flex().items_end().gap(px(gap)).children(list.iter().enumerate().map(|(i, f)| {
        let lit = f.as_bool() == Some(true) && t >= lit_at(i);
        let played = daily.get(i).and_then(Value::as_i64).unwrap_or(0) > 0;
        let pop = if lit { spring(part(t, lit_at(i), 0.4)) } else { 1. };
        div().relative().top(px((1. - pop) * -8.)).opacity(if played || lit { 1. } else { 0.4 }).child(
            brick(if lit { 0xE9E9EE } else { tint }, bw, bh)
                .flex()
                .items_center()
                .justify_center()
                .child(div().text_size(px(T_XS)).font_features(tnum()).text_color(if lit { c(tint) } else { white(0.7) }).child((i + 1).to_string())),
        )
    }));
    // The one that kept it, walking along the days as they light (from the run's first day to its last).
    let fig = (bw * 5.).clamp(120., 160.);
    let holder = d.pointer("/fullStreak/account").filter(|_| full > 0).and_then(|id| arr(d, "accounts").iter().find(|a| a.get("id") == Some(id)));
    let last_day = d.pointer("/fullStreak/lastDay").and_then(Value::as_i64).unwrap_or(0);
    let walker = holder.filter(|_| last_day > 0).map(|a| {
        let end = (last_day - 1).max(0) as f32;
        let begin = (end - (full - 1) as f32).max(0.);
        let at = (begin + (t - lit_at(begin as usize)) / 0.05).clamp(begin, end);
        let moving = at > begin && at < end;
        let bob = if moving { ((t * 14.).sin()).abs() * 4. } else { 0. };
        div()
            .absolute()
            .left(px(at * (bw + gap) + bw / 2. - fig / 2.))
            .bottom(px(bh - fig * FOOT + bob))
            .opacity(part(t, lit_at(begin as usize) - 0.2, 0.3))
            .child(body(x, a, fig, cx))
    });
    stage(
        column(w)
            .items_center()
            .gap(px(14.))
            .child(lead(r.tr("rc.streak.lead"), t))
            .child(div().flex().items_end().gap(px(18.)).child(figure(&num(n), t, land, size, 71)).child(
                div().pb(px(size * 0.18)).max_w(px(380.)).text_size(px(T_FIG)).font_weight(FontWeight::SEMIBOLD).opacity(part(t, land, 0.3)).child(unit),
            ))
            .children(who.map(|name| rise(div().text_size(px(T_SEC)).text_color(white(0.82)).child(r.i18n.tv("rc.streak.by", &[("name", &name)])), t, land + 2. * beat())))
            .child(div().pt(px(fig * (1. - FOOT) + 18.)).relative().child(bricks).children(walker)),
    )
}

// 8. The card to keep, a team's season poster: the month's hours huge, the accounts on a podium of bricks as tall as
// their hours, three blocks of figures and the game played most; saved or copied as a picture (core/recap_card.rs
// draws the same card from the same words, recap_shape the same places).
fn last(r: &Root, d: &Value, t: f32, w: f32, h: f32, window: &Window, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let spec = card_spec(r, x, d);
    let side = 280.;
    let wide = w >= 1000.;
    // (Beside its buttons as tall as the window leaves; over them, as wide as it leaves, scrolled, in a narrow one.)
    let k = if wide { ((h - 56. - 40.) / shape::H).min((w - 96. - side - 40.) / shape::W).min(1.) } else { ((w - 40.) / shape::W).min(0.62) };
    let up = spring_soft(part(t, 0.05, 0.7));
    let card = card_view(x, &spec, k, t, window, cx).relative().top(px((1. - up) * 40.)).opacity(ease_out(part(t, 0.05, 0.35)));
    let busy = x.busy;
    let note = x.note.as_ref().filter(|n| n.2.elapsed() < Duration::from_secs(4)).map(|n| (n.0.clone(), n.1));
    let action = |id: &'static str, mark: &'static str, words: String, main: bool| {
        hot(id)
            .h(px(44.))
            .px(px(18.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .tones(if main { white(1.) } else { white(0.16) }, if main { white(0.86) } else { white(0.24) })
            .text_color(if main { black(0.88) } else { white(1.) })
            .child(icon(mark, 16., if main { black(0.88) } else { white(1.) }))
            .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(words))
    };
    let months = arr(d, "months").to_vec();
    let this = s(d, "month").to_string();
    let switch = div().flex().flex_wrap().gap(px(8.)).children(months.iter().filter(|m| m["done"] == true || s(m, "key") == this).map(|m| {
        let key = s(m, "key").to_string();
        let on = key == this;
        let name = {
            let n = crate::time::month_name(int(m, "month"));
            let mut ch = n.chars();
            ch.next().map(|f| f.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default()
        };
        chip(SharedString::from(format!("rc-month-{key}")), on).child(name).on_click(cx.listener(move |r, _, window, cx| {
            cx.stop_propagation();
            if !on {
                open(r, Some(key.clone()), window, cx);
            }
        }))
    }));
    let buttons = div()
        .flex()
        .gap(px(10.))
        .map(|el| if wide { el.flex_col().w(px(side)) } else { el.flex_wrap().items_center() })
        .opacity(ease_out(part(t, 0.8, 0.4)))
        .child(action("rc-save", "download", r.tr("rc.save"), true).on_click(cx.listener(|r, _, _, cx| {
            cx.stop_propagation();
            picture(r, false, cx);
        })))
        .child(action("rc-copy", "copy", r.tr("rc.copy"), false).on_click(cx.listener(|r, _, _, cx| {
            cx.stop_propagation();
            picture(r, true, cx);
        })))
        .child(action("rc-again", "repeat", r.tr("rc.again"), false).on_click(cx.listener(|r, _, _, cx| {
            cx.stop_propagation();
            if let Some(x) = r.recap.as_mut() {
                x.left = None;
                x.page = 0;
                x.entered = Instant::now();
            }
            cx.notify();
        })))
        .when(busy, |el| el.child(div().text_size(px(T_M)).text_color(white(0.72)).child(r.tr("rc.making"))))
        .children(note.map(|(words, ok)| div().text_size(px(T_M)).text_color(if ok { c(OK) } else { c(BAD) }).child(words)))
        .when(months.len() > 1, |el| el.child(div().pt(px(if wide { 14. } else { 0. })).child(switch)));
    // (On a panel of the card's ground: the wall behind is busy.)
    let buttons = div().p(px(20.)).rounded(px(20.)).bg(c(card_colours(x).0).opacity(0.92)).child(buttons);
    if wide {
        return div().size_full().pt(px(56.)).flex().items_center().justify_center().gap(px(40.)).child(card).child(div().h(px(shape::H * k)).flex().flex_col().justify_end().child(buttons)).into_any_element();
    }
    div()
        .id("rc-last")
        .size_full()
        .overflow_y_scroll()
        .child(div().min_h_full().pt(px(64.)).pb(px(24.)).flex().flex_col().items_center().justify_center().gap(px(18.)).child(card).child(div().w(px(shape::W * k)).child(buttons)))
        .into_any_element()
}

/// The last card's colours: its ground (nearly black, a touch of the page's colour), the page's colour made light
/// (the tags, the frames, the rows' lines), the page's colour itself (the shadows) and the dark words on the light.
fn card_colours(x: &Recap) -> (u32, u32, u32, u32) {
    let deep = tint(x, Page::Last);
    (over(0x0a0a0f, deep, 0.1), over(deep, 0xffffff, 0.5), deep, over(deep, 0x0a0a0f, 0.85))
}

/// What the last card shows, in the language shown: the same words for the page and for the picture (core/recap_card.rs).
/// One account alone has its days played under the figure where a squad has its count; the change from the month
/// before follows when it is known.
fn card_spec(r: &Root, x: &Recap, d: &Value) -> Value {
    let accounts = arr(d, "accounts");
    let solo = accounts.len() == 1;
    let most = accounts.iter().map(|a| int(a, "seconds")).max().unwrap_or(1).max(1) as f32;
    let faces: Vec<Value> = accounts
        .iter()
        .take(shape::SHOWN)
        .map(|a| {
            let id = s(a, "id");
            json!({
                "name": s(a, "label").to_uppercase(),
                "hours": r.i18n.tv("rc.hoursShort", &[("n", &num(hours(int(a, "seconds"))))]),
                "share": int(a, "seconds") as f32 / most,
                "picture": x.busts.get(id),
                "avatarUrl": s(a, "avatarUrl"),
            })
        })
        .collect();
    let total = int(d, "totalSeconds").max(1) as f32;
    let games: Vec<Value> = arr(d, "games")
        .iter()
        .take(3)
        .enumerate()
        .map(|(i, g)| {
            json!({
                "rank": format!("#{}", i + 1),
                "name": s(g, "name"),
                "hours": r.i18n.tv("rc.hoursShort", &[("n", &num(hours(int(g, "seconds"))))]),
                "share": (int(g, "seconds") as f32 / total).min(1.),
                "icon": s(g, "iconUrl"),
            })
        })
        .collect();
    let lead = if solo {
        r.i18n.tv("rc.intro.solo", &[("n", &num(int(d, "daysPlayed"))), ("of", &num(int(d, "daysInMonth")))])
    } else {
        r.i18n.tv("rc.intro.accounts", &[("n", &num(int(d, "accountCount")))])
    };
    let (sub, change) = match change_of(d) {
        None => (lead, String::new()),
        Some(ch) => {
            let prev = crate::time::month_name(int(d.get("before").unwrap_or(&Value::Null), "monthNumber"));
            let key = if ch.abs() < 3. { "rc.compare.same" } else if ch > 0. { "rc.compare.more" } else { "rc.compare.less" };
            let mark = if ch.abs() < 3. { String::new() } else { format!("{}{}%", if ch > 0. { "+" } else { "−" }, num(ch.abs().round() as i64)) };
            (format!("{lead} · {}", r.i18n.tv(key, &[("month", &prev)])), mark)
        }
    };
    let (ground, light, deep, ink) = card_colours(x);
    json!({
        "brand": "Bloxkeep",
        "tag": r.tr("rc.title").to_uppercase(),
        "month": month_title(d).to_uppercase(),
        "kicker": if solo { r.i18n.tv("rc.solo.lead", &[("name", s(&accounts[0], "label"))]) } else { r.tr("rc.total.lead") }.to_uppercase(),
        "value": num(hours(int(d, "totalSeconds"))),
        "unit": r.tr("rc.hours"),
        "sub": sub,
        "change": change,
        "faces": faces,
        "more": accounts.len().saturating_sub(shape::SHOWN),
        "games": games,
        "colors": { "ground": rgb_hex(ground), "light": rgb_hex(light), "deep": rgb_hex(deep), "ink": rgb_hex(ink) },
    })
}

/// The card drawn on the page at `k` of its picture's size: it comes up, the busts pop in one by one on the half-beat
/// (the most hours first) and hop to the beat after, the figure lands, the games' rows rise and fill to their shares.
fn card_view(x: &Recap, spec: &Value, k: f32, t: f32, window: &Window, cx: &mut App) -> Div {
    use shape::*;
    let (ground, light, deep, ink) = card_colours(x);
    let z = |v: f32| px(v * k);
    let line = |size: f32| div().text_size(z(size)).line_height(z(size * LINE)).whitespace_nowrap();
    let at = |left: f32, top: f32| div().absolute().left(z(left)).top(z(top));
    let inner = W - 2. * PAD;
    let b = beat();
    let tx = |key: &str| s(spec, key).to_string();

    // Studs in rows over the top, fading as they go down.
    let cols = (W / STUD_STEP).floor() as usize;
    let x0 = (W - (cols - 1) as f32 * STUD_STEP) / 2. - STUD / 2.;
    let mut studs = Vec::new();
    for row in 0.. {
        let y = STUD_STEP / 2. + row as f32 * STUD_STEP;
        let a = 0.2 * (1. - y / STUDS_TO).max(0.).powf(1.4);
        if a < 0.02 {
            break;
        }
        for i in 0..cols {
            studs.push(at(x0 + i as f32 * STUD_STEP, y - STUD / 2.).size(z(STUD)).rounded_full().bg(c(over(ground, light, a * 0.5))).border(z(2.)).border_color(c(over(ground, light, a))));
        }
    }

    let head = at(PAD, HEAD_Y)
        .w(z(inner))
        .h(z(HEAD_H))
        .flex()
        .items_center()
        .gap(z(12.))
        .child(img(crate::crisp::logo(44. * k, window)).flex_none().size(z(44.)))
        .child(line(HEAD).font_weight(FontWeight::BOLD).text_color(white(1.)).child(tx("brand")))
        .child(line(HEAD).font_weight(FontWeight::BOLD).text_color(c(light)).child(tx("tag")))
        .child(div().flex_1())
        .child(
            div()
                .flex_none()
                .h(z(HEAD_H - 4.))
                .px(z(14.))
                .rounded(z(6.))
                .border(z(2.))
                .border_color(c(light))
                .bg(c(ground))
                .flex()
                .items_center()
                .child(line(24.).font_weight(FontWeight::BOLD).text_color(c(light)).child(tx("month"))),
        );

    // The busts, each with its tag.
    let list = arr(spec, "faces");
    let shares: Vec<f32> = list.iter().map(|a| a.get("share").and_then(Value::as_f64).unwrap_or(0.) as f32).collect();
    let (beat_n, through) = beat_at(x, t);
    let mut busts = Vec::new();
    for (i, (f, a)) in faces(&shares).iter().zip(list).enumerate() {
        let come = 0.35 + i as f32 * b * 0.5;
        let d = f.d * spring_soft(part(t, come, 0.55));
        if d < 1. {
            continue;
        }
        let dance = if t > come + 1.2 && (beat_n + i as i64) % 2 == 0 { hop(through, f.d * 0.035) } else { 0. };
        let url = [s(a, "picture"), s(a, "avatarUrl")].into_iter().find(|u| !u.is_empty()).unwrap_or_default();
        let pic = images::pic_sq(url, d * k, cx);
        busts.push(
            at(f.x - d / 2., f.y - d / 2. - dance)
                .size(z(d))
                .rounded_full()
                .overflow_hidden()
                .bg(c(CIRCLES[i % CIRCLES.len()]))
                .children(pic.map(|p| img(p).size_full().object_fit(ObjectFit::Cover))),
        );
        let shown = part(t, come + 0.3, 0.3);
        let plate = div()
            .relative()
            .min_w_0()
            .h(z(TAG_H))
            .px(z(12.))
            .flex()
            .flex_col()
            .justify_center()
            .bg(c(light))
            .child(line(TAG).min_w_0().truncate().font_weight(FontWeight::BOLD).text_color(c(ink)).child(s(a, "name").to_string()))
            .child(line(TAG_HOURS).font_features(tnum()).text_color(c(over(light, ink, 0.62))).child(s(a, "hours").to_string()));
        busts.push(
            at(f.x - f.tag / 2., tag_top(f) - dance + (1. - shown) * 12.)
                .w(z(f.tag))
                .flex()
                .justify_center()
                .opacity(shown)
                .child(div().relative().flex().max_w(z(f.tag)).child(div().absolute().left(z(4.)).top(z(4.)).right(z(-4.)).bottom(z(-4.)).bg(c(deep))).child(plate)),
        );
    }
    let more = spec.get("more").and_then(Value::as_u64).unwrap_or(0);
    if more > 0 {
        busts.push(
            at(W - PAD - MORE_D, MORE_Y)
                .size(z(MORE_D))
                .rounded_full()
                .border(z(2.))
                .border_color(c(light))
                .bg(c(ground))
                .flex()
                .items_center()
                .justify_center()
                .opacity(part(t, 0.35 + shares.len() as f32 * b * 0.5, 0.3))
                .child(line(30.).font_weight(FontWeight::BOLD).text_color(c(light)).child(format!("+{more}"))),
        );
    }

    // The words over the figure, the figure and its unit, and what is under them.
    let land = 0.9;
    let kicker = at(PAD, KICKER_Y)
        .w(z(inner))
        .h(z(KICKER * LINE))
        .flex()
        .items_center()
        .gap(z(12.))
        .opacity(part(t, 0.5, 0.3))
        .child(div().flex_none().size(z(12.)).bg(c(YELLOW)))
        .child(line(KICKER).min_w_0().truncate().font_weight(FontWeight::BOLD).text_color(c(YELLOW)).child(tx("kicker")));
    let (shown, _) = shuffled(&tx("value"), t, land, 21);
    let value = at(PAD - 8., VALUE_Y)
        .flex()
        .items_start()
        .gap(z(18.))
        .child(line(VALUE).font_weight(FontWeight::BOLD).font_features(tnum()).text_color(c(YELLOW)).child(shown))
        .child(line(UNIT).mt(z(VALUE - UNIT)).font_weight(FontWeight::BOLD).text_color(white(1.)).opacity(part(t, land, 0.3)).child(tx("unit")));
    let change = tx("change");
    let sub = at(PAD, SUB_Y)
        .w(z(inner))
        .h(z(CHIP_H))
        .flex()
        .items_center()
        .gap(z(14.))
        .opacity(part(t, land + 0.2, 0.3))
        .child(line(SUB).min_w_0().truncate().text_color(white(0.84)).child(tx("sub")))
        .when(!change.is_empty(), |el| {
            el.child(div().flex_none().h(z(CHIP_H)).px(z(12.)).flex().items_center().bg(c(YELLOW)).child(line(26.).font_weight(FontWeight::BOLD).font_features(tnum()).text_color(c(0x0a0a0f)).child(change)))
        });

    // The games played most.
    let rows = arr(spec, "games").iter().take(3).enumerate().map(|(i, g)| {
        let top = row_top(i);
        let come = land + 0.35 + i as f32 * b * 0.5;
        let share = g.get("share").and_then(Value::as_f64).unwrap_or(0.) as f32;
        let filled = (inner - 2. * ROW_LINE) * share * ease_out(part(t, come + 0.25, 0.8));
        at(PAD, top - RANK_H).child(rise(
            div()
                .relative()
                .w(z(inner + SHADOW))
                .h(z(RANK_H + ROW_H + SHADOW))
                .child(div().absolute().left_0().top_0().h(z(RANK_H)).px(z(10.)).flex().items_center().bg(c(light)).child(line(20.).font_weight(FontWeight::BOLD).text_color(c(ink)).child(s(g, "rank").to_string())))
                .child(div().absolute().left(z(SHADOW)).top(z(RANK_H + SHADOW)).w(z(inner)).h(z(ROW_H)).bg(c(deep)))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top(z(RANK_H))
                        .w(z(inner))
                        .h(z(ROW_H))
                        .border(z(ROW_LINE))
                        .border_color(c(light))
                        .bg(c(ground))
                        .child(div().absolute().left_0().top_0().bottom_0().w(z(filled)).bg(c(over(ground, light, 0.14))))
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .pl(z(14.))
                                .pr(z(24.))
                                .flex()
                                .items_center()
                                .gap(z(18.))
                                .child(cover(s(g, "icon"), ICON * k, 12. * k, cx))
                                .child(line(ROW).flex_1().min_w_0().truncate().font_weight(FontWeight::BOLD).text_color(white(1.)).child(s(g, "name").to_string()))
                                .child(line(ROW).flex_none().font_weight(FontWeight::BOLD).font_features(tnum()).text_color(c(light)).child(s(g, "hours").to_string())),
                        ),
                ),
            t,
            come,
        ))
    });
    div()
        .relative()
        .flex_none()
        .w(z(W))
        .h(z(H))
        .rounded(z(RADIUS))
        .overflow_hidden()
        .bg(c(ground))
        .children(studs)
        .child(head)
        .children(busts)
        .child(kicker)
        .child(value)
        .child(sub)
        .children(rows)
}

/// The card as a picture: saved to a file the user picks, or put on the clipboard. The words are the page's, in the
/// language shown; the app draws it (core/recap_card.rs).
fn picture(r: &mut Root, copy: bool, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let Some(x) = r.recap.as_ref() else { return };
    let Some(d) = x.data.clone() else { return };
    if x.busy {
        return;
    }
    let seq = x.seq;
    let mut words = card_spec(r, x, &d);
    words["file"] = json!(format!("Bloxkeep-Recap-{}.png", s(&d, "month")));
    words["copy"] = json!(copy);
    words["saveTitle"] = json!(r.tr("rc.save"));
    words["filter"] = json!(r.tr("rc.pngFile"));
    if let Some(x) = r.recap.as_mut() {
        x.busy = true;
    }
    let rx = link.call("recapPicture", words);
    answer(rx, cx, move |r, got, cx| {
        let done_word = r.tr(if copy { "rc.copied" } else { "rc.saved" });
        let fail_word = r.tr("rc.pictureFailed");
        let Some(x) = r.recap.as_mut().filter(|x| x.seq == seq) else { return };
        x.busy = false;
        x.note = match got {
            Ok(Ok(Value::Null)) => None,
            Ok(Ok(_)) => Some((done_word, true, Instant::now())),
            _ => Some((fail_word, false, Instant::now())),
        };
        cx.notify();
        // (The note goes after its four seconds.)
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(4100)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    });
    cx.notify();
}

/// `top` at `a` over `base`.
fn over(base: u32, top: u32, a: f32) -> u32 {
    let mix = |sh: u32| (((base >> sh & 255) as f32) * (1. - a) + ((top >> sh & 255) as f32) * a).round() as u32;
    mix(16) << 16 | mix(8) << 8 | mix(0)
}

fn rgb_hex(v: u32) -> String {
    format!("#{v:06x}")
}

// ───────────────────────────── at a month's start ─────────────────────────────

/// Last month's Recap offered at the top of Home in a month's first week, till it's watched or put away: its games' wall
/// under the Recap's first colour, the month, how many accounts played and their hours, Watch and a close mark.
struct Banner {
    month: String,
    number: i64,
    accounts: i64,
    hours: i64,
    /// The accounts' whole-body pictures (Roblox's addresses), standing at its right.
    bodies: Vec<String>,
}

thread_local! {
    /// Asked once a run whether last month's Recap is to be offered.
    static ASKED: Cell<bool> = const { Cell::new(false) };
    static BANNER: RefCell<Option<Banner>> = const { RefCell::new(None) };
}

/// The month a Recap was last watched or put away ("2026-11"): its banner isn't offered again.
const DONE_PREF: &str = "recapDone";

/// The first week of a month, once a run: when last month had play and its Recap wasn't watched or put away, its banner
/// on Home (and its song fetched ahead).
pub fn announce(r: &mut Root, cx: &mut Context<Root>) {
    if ASKED.with(|a| a.get()) || r.locked() || r.state.is_null() {
        return;
    }
    let Some(link) = r.link.clone() else { return };
    ASKED.with(|a| a.set(true));
    let (y, m, d) = {
        let secs = crate::time::now_secs() + crate::time::utc_offset_secs();
        crate::time::civil(secs.div_euclid(86_400))
    };
    let shot = cfg!(feature = "shot") && std::env::var("BLOXKEEP_SHOT_BANNER").is_ok();
    if d > 7 && !shot {
        return;
    }
    let (ly, lm) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
    let key = format!("{ly:04}-{lm:02}");
    if crate::prefs::get(DONE_PREF).and_then(|v| v.as_str().map(str::to_string)).as_deref() == Some(key.as_str()) && !shot {
        return;
    }
    let rx = link.call("recap", json!({ "month": key }));
    answer(rx, cx, move |_, got, cx| {
        let Ok(Ok(v)) = got else { return };
        if s(&v, "month") != key || v["done"] != true || empty(&v) {
            return;
        }
        BANNER.with(|b| {
            *b.borrow_mut() = Some(Banner {
                month: key.clone(),
                number: lm as i64,
                accounts: int(&v, "accountCount"),
                hours: hours(int(&v, "totalSeconds")),
                bodies: Vec::new(),
            })
        });
        cx.notify();
        let users: Vec<i64> = arr(&v, "accounts").iter().map(|a| int(a, "userId")).filter(|u| *u > 0).take(5).collect();
        if users.is_empty() {
            return;
        }
        let rx = crate::roblox::run(move || {
            let got = crate::roblox::bodies(&users);
            Some(users.iter().filter_map(|u| got.get(u).cloned()).collect::<Vec<String>>())
        });
        answer(rx, cx, move |_, got, cx| {
            let Some(urls) = got.ok().flatten() else { return };
            BANNER.with(|b| {
                if let Some(banner) = b.borrow_mut().as_mut().filter(|x| x.month == key) {
                    banner.bodies = urls;
                }
            });
            cx.notify();
        });
    });
}

/// Puts the banner away for good (its month's Recap watched, or closed).
fn banner_done(month: &str) {
    crate::prefs::set(DONE_PREF, json!(month));
    BANNER.with(|b| {
        let mut b = b.borrow_mut();
        if b.as_ref().is_some_and(|x| x.month == month) {
            *b = None;
        }
    });
}

/// The banner on Home, `w` wide, while there is one.
pub fn home_banner(r: &Root, w: f32, cx: &mut Context<Root>) -> Option<AnyElement> {
    let (month, number, accounts, hours_n, bodies) =
        BANNER.with(|b| b.borrow().as_ref().map(|x| (x.month.clone(), x.number, x.accounts, x.hours, x.bodies.clone())))?;
    if r.locked() {
        return None;
    }
    let name = {
        let n = crate::time::month_name(number);
        let mut ch = n.chars();
        ch.next().map(|f| f.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default()
    };
    let narrow = w < 640.;
    let tall = if narrow { 168. } else { 148. };
    let tint = plain_tint(Page::Intro);
    let watch_month = month.clone();
    let watch = hot("home-recap-watch")
        .h(px(42.))
        .px(px(20.))
        .rounded_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .tones(white(1.), white(0.86))
        .text_color(black(0.88))
        .child(icon("play", 16., black(0.88)))
        .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).child(r.tr("rc.readyOpen")))
        .on_click(cx.listener(move |r, _, window, cx| {
            banner_done(&watch_month);
            open(r, Some(watch_month.clone()), window, cx);
        }));
    let close_month = month.clone();
    let shut = hot("home-recap-close")
        .size(px(32.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .tones(black(0.), white(0.16))
        .child(icon("x", 16., white(0.85)))
        .tooltip({
            let tip = r.tr("common.close");
            move |_, cx| cx.new(|_| Tip(SharedString::from(tip.clone()))).into()
        })
        .on_click(cx.listener(move |_, _, _, cx| {
            banner_done(&close_month);
            cx.notify();
        }));
    // The accounts that played, standing on the brick along its foot.
    let fig = tall + 8.;
    let squad: Vec<Div> = bodies
        .iter()
        .filter_map(|u| images::pic_sq(u, fig, cx))
        .map(|p| div().w(px(fig * 0.56)).flex().justify_center().child(img(p).size(px(fig)).flex_none().object_fit(ObjectFit::Contain)))
        .collect();
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(div().text_size(px(T_M)).font_weight(FontWeight::BOLD).text_color(white(0.8)).child(r.tr("rc.title").to_uppercase()))
        .child(div().truncate().text_size(px(if narrow { 24. } else { 30. })).line_height(px(if narrow { 30. } else { 36. })).font_weight(FontWeight::BOLD).text_color(white(1.)).child(r.i18n.tv("rc.ready", &[("month", &name)])))
        .child(
            div()
                .truncate()
                .text_size(px(T_L))
                .font_features(tnum())
                .text_color(white(0.82))
                .child(format!("{} · {}", r.i18n.tv("rc.intro.accounts", &[("n", &num(accounts))]), r.i18n.tv("rc.game.hours", &[("n", &num(hours_n))]))),
        );
    Some(
        div()
            .id("home-recap")
            .w(px(w))
            .h(px(tall))
            .flex_none()
            .relative()
            .rounded(px(R_PANEL))
            .overflow_hidden()
            .bg(c(tint))
            .child(div().absolute().left_0().bottom_0().child(brick(tint, w, 14.)))
            .child(div().absolute().top(px(10.)).right(px(10.)).child(shut))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .px(px(28.))
                    .pr(px(56.))
                    .flex()
                    .when(narrow, |d| d.flex_col().justify_center().gap(px(14.)))
                    .when(!narrow, |d| d.items_center().gap(px(24.)))
                    .child(words)
                    .when(!narrow && !squad.is_empty(), |d| {
                        d.child(div().h_full().flex().items_end().child(div().relative().top(px(fig * FOOT - 14.)).flex().items_end().children(squad)))
                    })
                    .child(div().flex().child(watch)),
            )
            .into_any_element(),
    )
}

/// BLOXKEEP_SHOT_RECAP=page:seconds: a shot's Recap held on that page (from 0), that far into it, and not moving on.
fn shot_hold() -> Option<(usize, f32)> {
    if !cfg!(feature = "shot") {
        return None;
    }
    let v = std::env::var("BLOXKEEP_SHOT_RECAP").ok()?;
    let (page, secs) = v.split_once(':')?;
    Some((page.parse().ok()?, secs.parse().ok()?))
}

