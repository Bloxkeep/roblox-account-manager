// The month's Recap: the story of every account's play over a month, page by page over the whole window, to music.
// Which pages a month has, and in what order, comes from the month itself (`pages_of`): the month's hours, against the
// month before, its busiest day, the game played most, the squad (the accounts that played), the hours of the day,
// drops and Bloxkeep's rejoins, the days played, the month's player type, and a player card to keep (saved or copied
// as a picture). Each page has one of the video's flat colours for its ground (the same in the app's light and dark
// themes) and its figures are drawn by the app from the month's own; the first and last pages move over short loops
// made for them (assets/recap/intro.mp4, share.mp4: no words in them, drawn in Blender).
// Each page moves on by itself after a few bars of the music (five or eight seconds); a click or the arrows move on or
// back, Esc closes. What moves is worked out from the time the page has shown, every frame, and its numbers land on the
// music's beat. The song is Elevate (assets/recap/CREDITS.txt), quiet while another music app plays.
use bk_base::cmd::{Cmd, RecapCard, RecapPictureAsk, RecapStat};
use std::cell::Cell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui_kit::{prelude::*, *};
use bk_base::reply::{RecapAccount, RecapData, RecapGame};
use serde_json::json;

use crate::ask::answer;
use crate::recap_shape as shape;
use crate::video::Video;
use crate::{images, kit::*, shell::Root, theme::*};

pub mod replay;

actions!(recap, [RecapClose, RecapBack, RecapNext, RecapMute]);

const CONTEXT: &str = "Recap";
/// The Recap's song: its title and maker, its beats a minute, where its first beat falls (seconds, measured on the
/// file) and how many bars of four beats a page lasts (about five and a half seconds; see `page_len`).
struct Track {
    title: &'static str,
    by: &'static str,
    bpm: f32,
    first: f32,
    bars: f32,
}

const TRACK: Track = Track { title: "Elevate", by: "Fupi", bpm: 174., first: 0.32, bars: 4. };
const SONG: &[u8] = include_bytes!("../../assets/recap/elevate.mp3");
/// The pages a month's Recap can have, and those of Roblox's Replay (replay.rs) from Together to Style.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Intro,
    Total,
    Compare,
    Busiest,
    Game,
    Squad,
    Clock,
    Drops,
    Rejoin,
    Days,
    Persona,
    Together,
    Joined,
    Played,
    Genre,
    TopGame,
    TopFive,
    Told,
    Style,
    Share,
}
/// How loud the music plays, of 0 to 1.
const LOUD: f32 = 0.62;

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

/// How long `kind` shows before it moves on: the song's bars, half again for a page of rows to read (the game's top
/// five, the squad) and for the play style's stage.
fn page_len(kind: Page) -> f32 {
    let more = if matches!(kind, Page::Game | Page::Squad | Page::Together | Page::TopFive | Page::Style) { 1.5 } else { 1. };
    playing().bars * more * 4. * beat()
}

pub struct Recap {
    data: Option<RecapData>,
    /// Roblox's Replay told instead of a month.
    replay: Option<replay::State>,
    failed: bool,
    month: Option<String>,
    /// The month's pages, settled as soon as the figures are in (the game's wide picture comes in behind them; its
    /// page shows the game's icon until then).
    pages: Vec<Page>,
    ready: bool,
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
    last_frame: Cell<Option<Instant>>,
    /// The game played most's wide picture (Roblox's 768×432), for its page and the player card.
    cover: Option<String>,
    /// Each account's bust (Roblox's 420×420 of its head and shoulders), for the squad and the player card.
    busts: HashMap<String, String>,
    /// The loops behind the first page and the last (None where the app's assets aren't beside it).
    films: Option<(Entity<Video>, Entity<Video>)>,
    /// What saving or copying the picture said, and when.
    note: Option<(String, bool, Instant)>,
    busy: bool,
    seq: u64,
}

// ───────────────────────────── the music ─────────────────────────────

/// The Recap's song, played on Media Foundation (song.rs, as a profile's song), on a loop.
struct Song {
    player: crate::song::Song,
    level: Cell<f32>,
}

impl Song {
    /// The song, from its file in the cache (written there from the app; the player plays files). Songs other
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
        let player = crate::song::Song::open(&file)?;
        player.set_volume(0.);
        player.set_loop(true);
        player.play().then(|| Song { player, level: Cell::new(0.) })
    }

    /// Where the song is now, in seconds (None till it has started).
    fn position(&self) -> Option<f32> {
        let ms = self.player.position();
        (ms > 0).then(|| ms as f32 / 1000.)
    }

    /// Eases its loudness toward `to` (0 to 1) over the frame's `dt` seconds: in over a second, out faster.
    fn ease(&self, to: f32, dt: f32) {
        let now = self.level.get();
        let rate = if to < now { 3.5 } else { 1.2 };
        let next = if (to - now).abs() < 0.01 { to } else { now + (to - now) * (dt * rate).min(1.) };
        if next != now {
            self.player.set_volume(next * LOUD);
        }
        self.level.set(next);
    }
}

// ───────────────────────────── opening and closing ─────────────────────────────

/// Opens the Recap of `month` ("2026-11"; None: the last month that ended with play, else this one) over the app.
pub fn open(r: &mut Root, month: Option<String>, window: &mut Window, cx: &mut Context<Root>) {
    let Some((link, seq)) = begin(r, month.clone(), window, cx) else { return };
    let asked = Instant::now();
    let rx = link.typed::<RecapData>(Cmd::Recap { month });
    answer(rx, cx, move |r, got, cx| {
        bk_base::hooks::note_file(&format!("Recap: the month's figures came in {} ms.", asked.elapsed().as_millis()));
        let Some(x) = r.recap.as_mut().filter(|x| x.seq == seq) else { return };
        match got {
            Ok(Ok(mut v)) => {
                set_gone_aside(&mut v);
                x.month = Some(v.month.clone());
                play(x);
                x.data = Some(v);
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

/// The Recap over the app with nothing in it yet; the core to ask and this Recap's number.
fn begin(r: &mut Root, month: Option<String>, window: &mut Window, cx: &mut Context<Root>) -> Option<(crate::link::Link, u64)> {
    let link = r.link.clone()?;
    let muted = crate::prefs::get("recapMuted").and_then(|v| v.as_bool()).unwrap_or(false);
    let seq = r.recap.as_ref().map_or(0, |x| x.seq) + 1;
    // (The song plays once the month is known; a Recap opened again keeps its own going till then, and its loops.)
    let (song, films) = match r.recap.take() {
        Some(mut old) => (old.song.take(), old.films.take()),
        None => (None, None),
    };
    let films = films.or_else(|| {
        let (a, b) = (asset("recap/intro.mp4"), asset("recap/share.mp4"));
        (a.is_file() && b.is_file()).then(|| (cx.new(|cx| Video::under(a, cx)), cx.new(|cx| Video::under(b, cx))))
    });
    let focus = cx.focus_handle();
    window.focus(&focus, cx);
    r.recap = Some(Box::new(Recap {
        data: None,
        replay: None,
        failed: false,
        month,
        pages: Vec::new(),
        ready: false,
        page: 0,
        entered: Instant::now(),
        left: None,
        focus,
        song,
        muted,
        started: Instant::now(),
        synced: false,
        last_frame: Cell::new(None),
        cover: None,
        busts: HashMap::new(),
        films,
        note: None,
        busy: false,
        seq,
    }));
    cx.notify();
    Some((link, seq))
}

/// Starts the song, once there is something to tell.
fn play(x: &mut Recap) {
    if x.song.is_none() {
        x.song = Song::open();
        x.started = Instant::now();
        x.synced = false;
    }
}

/// Closes it, the music with it.
pub fn close(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    r.recap = None;
    window.focus(&r.focus, cx);
    cx.notify();
}

/// The accounts' busts and the top game's wide picture, asked once the figures are here.
fn want_pictures(r: &mut Root, seq: u64, cx: &mut Context<Root>) {
    let Some(data) = r.recap.as_ref().and_then(|x| x.data.clone()) else { return };
    let people: Vec<(String, i64)> = data.accounts.iter().filter_map(|a| Some((a.id.to_string(), a.user_id.filter(|u| *u > 0)?))).take(24).collect();
    if !people.is_empty() {
        let rx = crate::roblox::run(move || {
            let ids: Vec<i64> = people.iter().map(|p| p.1).collect();
            let busts = crate::roblox::busts(&ids);
            Some(people.iter().filter_map(|(id, user)| busts.get(user).map(|u| (id.clone(), u.clone()))).collect::<Vec<(String, String)>>())
        });
        answer(rx, cx, move |r, got, cx| {
            let Some(faces) = got.ok().flatten() else { return };
            if let Some(x) = r.recap.as_mut().filter(|x| x.seq == seq) {
                x.busts.extend(faces);
                cx.notify();
            }
        });
    }
    let games = data.games.clone();
    if games.is_empty() {
        return;
    }
    let rx = crate::roblox::run(move || top_cover(&games));
    answer(rx, cx, move |r, got, cx| {
        let Some(x) = r.recap.as_mut().filter(|x| x.seq == seq) else { return };
        x.cover = got.ok().flatten();
        cx.notify();
    });
}

/// The game played most's wide picture (Roblox's 768×432).
fn top_cover(games: &[RecapGame]) -> Option<String> {
    let g = games.first()?;
    let u = if g.universe_id > 0 { Some(g.universe_id) } else { crate::roblox::universe_of(g.place_id) };
    u.and_then(|u| crate::roblox::covers(&[u], "768x432").remove(&u))
}

/// The month's pages, in their order: what it has to tell and nothing it hasn't (one account alone has no squad, a
/// month without drops no drops).
fn pages_of(d: &RecapData) -> Vec<Page> {
    let mut v = vec![Page::Intro, Page::Total];
    if d.before.as_ref().is_some_and(|b| b.total_seconds > 0) {
        v.push(Page::Compare);
    }
    if d.daily_seconds.iter().filter(|s| **s > 0).count() >= 2 {
        v.push(Page::Busiest);
    }
    if !d.games.is_empty() {
        v.push(Page::Game);
    }
    if d.accounts.len() >= 2 {
        v.push(Page::Squad);
    }
    if d.hour_seconds.len() == 24 {
        v.push(Page::Clock);
    }
    if d.drops > 0 {
        v.push(Page::Drops);
    }
    if d.rejoins > 0 {
        v.push(Page::Rejoin);
    }
    if d.days_played >= 1 && !d.daily_seconds.is_empty() {
        v.push(Page::Days);
    }
    v.push(Page::Persona);
    v.push(Page::Share);
    v
}

/// The page shown at `i` of the month's.
fn kind(x: &Recap, i: usize) -> Page {
    x.pages.get(i).copied().unwrap_or(Page::Share)
}

fn go(r: &mut Root, by: i32, cx: &mut Context<Root>) {
    let Some(x) = r.recap.as_mut() else { return };
    let last = if !told(x) || !x.ready { 0 } else { x.pages.len().saturating_sub(1) };
    let to = (x.page as i32 + by).clamp(0, last as i32) as usize;
    if to != x.page {
        x.left = Some((x.page, x.entered, by.signum() as f32));
        x.page = to;
        x.entered = Instant::now();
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

/// Whether there is something to tell: a month with play in it, or an account's Replay.
fn told(x: &Recap) -> bool {
    match &x.replay {
        Some(s) => s.has(),
        None => x.data.as_ref().is_some_and(|d| !empty(d)),
    }
}

fn empty(data: &RecapData) -> bool {
    data.total_seconds <= 0
}

// ───────────────────────────── the scenes' look ─────────────────────────────

/// The video's colours (Bloxkeep's dark theme): each page has one of them as its ground, whatever the app's theme.
mod pal {
    pub const GROUND: u32 = 0x111215;
    pub const PANEL: u32 = 0x1a1b20;
    pub const RAISED: u32 = 0x25262c;
    pub const RAISED2: u32 = 0x31323a;
    pub const TEXT: u32 = 0xf7f6f2;
    pub const TEXT2: u32 = 0xc9c7c0;
    pub const MUTED: u32 = 0x9a9890;
    pub const FACE: u32 = 0xf6c63a;
    pub const FACE_BASE: u32 = 0x9a7a12;
    pub const INK: u32 = 0x171200;
    pub const GREEN: u32 = 0x3ddc84;
    pub const BLUE: u32 = 0x5aa2ff;
    pub const BLUE_BASE: u32 = 0x2c6bc2;
    pub const RED: u32 = 0xff6257;
    pub const IVORY: u32 = 0xf7f6f2;
    pub const IVORY_BASE: u32 = 0xb9b6ad;
    pub const CREAM: u32 = 0xf3f1ec;
    pub const BAR: u32 = 0x2a2b31;
}

/// A colour as it is: the Recap's own, the same in every theme of the app (theme::c turns the app's own colours to
/// the theme's).
fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// A page's ground and the colour of its words.
fn look(kind: Page) -> (u32, u32) {
    match kind {
        Page::Total | Page::Persona => (pal::FACE, pal::INK),
        Page::Busiest | Page::Joined | Page::TopFive => (pal::CREAM, pal::INK),
        Page::Squad | Page::Together | Page::Genre => (pal::BLUE, pal::INK),
        Page::Drops => (pal::RED, pal::INK),
        Page::Rejoin => (pal::GREEN, pal::INK),
        _ => (pal::GROUND, pal::TEXT),
    }
}

/// A picture's colour made a ground for dark words, and the darker one of its edge: the same hue, lightened till the
/// words read on it (a violet as light as a green is far darker to the eye).
fn ground_of(tone: u32) -> (u32, u32) {
    let hex = |h: Hsla| {
        let v = Rgba::from(h);
        let b = |x: f32| (x.clamp(0., 1.) * 255.).round() as u32;
        b(v.r) << 16 | b(v.g) << 8 | b(v.b)
    };
    let mut h = c(tone);
    // (Lightened, a dull tone turns to mud: a warm one brown, a red one a dusty pink. A grey has no hue to raise.)
    if h.s > 0.15 {
        h.s = h.s.max(0.64);
    }
    while h.l < 0.8 && contrast(hex(h), pal::INK) < 6.5 {
        h.l += 0.01;
    }
    (hex(h), hex(Hsla { l: h.l * 0.55, s: h.s * 0.8, ..h }))
}

/// How far apart two colours are to the eye (WCAG: 1 the same, 21 black on white).
fn contrast(a: u32, b: u32) -> f32 {
    let light = |hex: u32| {
        let part = |shift: u32| {
            let v = ((hex >> shift) & 0xff) as f32 / 255.;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Three of the blocks' colours that stand apart from `ground`, each with its edge's.
fn blocks_on(ground: u32) -> [(u32, u32); 3] {
    const ALL: [(u32, u32); 4] = [(pal::GREEN, 0x1f8a50), (pal::FACE, pal::FACE_BASE), (pal::BLUE, pal::BLUE_BASE), (pal::RED, 0xa3322b)];
    let apart = |a: u32| {
        let d = (c(a).h - c(ground).h).abs();
        d.min(1. - d)
    };
    // (The nearest hue stays out, the other three keep their order.)
    let near = (0..4).min_by(|a, b| apart(ALL[*a].0).total_cmp(&apart(ALL[*b].0))).unwrap_or(0);
    let mut left = (0..4).filter(|i| *i != near).map(|i| ALL[i]);
    std::array::from_fn(|_| left.next().unwrap_or(ALL[0]))
}

/// White and black at `a` (on the pages' own colours, whatever the theme).
fn white(a: f32) -> Hsla {
    hsla(0., 0., 1., a)
}

fn black(a: f32) -> Hsla {
    hsla(0., 0., 0., a)
}

/// `colour` at `a`.
fn ca(colour: u32, a: f32) -> Hsla {
    c(colour).opacity(a)
}

/// The pages' measure: 1 in a window of 1100×720, more in a bigger one.
fn unit(w: f32, h: f32) -> f32 {
    (w / 1100.).min(h / 720.).clamp(0.78, 1.7)
}

/// A page's room: under the bar along the top, in from the sides.
fn frame(w: f32, u: f32) -> Div {
    div().size_full().pt(px((78. * u.min(1.2)).max(74.))).pb(px(30. * u)).px(px((w * 0.07).max(40.))).flex()
}

/// Words at `size`, `weight`, `colour`.
fn words(text: impl Into<SharedString>, size: f32, weight: FontWeight, colour: Hsla) -> Div {
    div().text_size(px(size)).line_height(px(size * 1.2)).font_weight(weight).text_color(colour).child(text.into())
}

/// How wide `text` is drawn on one line at `size` in `weight`.
fn wide(text: &str, size: f32, weight: FontWeight, window: &Window) -> f32 {
    let mut font = crate::theme::ui_font();
    font.weight = weight;
    font.features = tnum();
    let run = TextRun { len: text.len(), font, color: c(pal::TEXT), background_color: None, underline: None, strikethrough: None };
    f32::from(window.text_system().layout_line(text, px(size), &[run], None).width)
}

/// A block as the video draws them: its face over a darker base showing `depth` under it, `content` on the face.
fn slab(face: u32, base: u32, radius: f32, depth: f32, content: impl IntoElement) -> Div {
    div()
        .relative()
        .pb(px(depth))
        .child(div().absolute().left_0().right_0().bottom_0().top(px(depth)).rounded(px(radius)).bg(c(base)))
        .child(div().relative().rounded(px(radius)).bg(c(face)).child(content))
}

/// A big figure (shuffled, then landed with a pop) in `colour`.
fn big(text: &str, t: f32, land: f32, size: f32, seed: u64, colour: u32) -> Div {
    let (shown, pop) = shuffled(text, t, land, seed);
    div()
        .text_size(px(size * pop))
        .line_height(px(size * 1.04))
        .font_weight(FontWeight::BOLD)
        .font_features(tnum())
        .text_color(c(colour))
        .whitespace_nowrap()
        .child(shown)
}

/// A month's name as a title: "Tháng 11", "November".
fn month_cap(m: i64) -> String {
    let n = crate::time::month_name(m);
    let mut ch = n.chars();
    ch.next().map(|f| f.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default()
}

/// A number with one decimal, the language's way ("2,5").
fn dec1(v: f32) -> String {
    let n = (v * 10.).round() as i64;
    if n % 10 == 0 { num(n / 10) } else { format!("{}{}{}", num(n / 10), crate::lang::cur().decimal, n % 10) }
}

/// The hours of the day counted as night: 22 h to 6 h.
fn is_night(hour: usize) -> bool {
    hour >= 22 || hour < 6
}

/// The share (0 to 100) of the month's play between 22 h and 6 h; from its play before 6 h when the hours of the day
/// aren't known.
fn night_share(d: &RecapData) -> f32 {
    let hours = &d.hour_seconds;
    let total = d.total_seconds.max(1) as f32;
    if hours.len() == 24 {
        hours.iter().enumerate().filter(|(h, _)| is_night(*h)).map(|(_, s)| *s).sum::<i64>() as f32 / total * 100.
    } else {
        d.night_seconds as f32 / total * 100.
    }
}

/// Weekend days' play against weekdays', on average (None without both).
fn weekend_ratio(d: &RecapData) -> Option<f32> {
    let daily = &d.daily_seconds;
    let first = crate::time::days_from_civil(d.year as i64, d.month_number as i64, 1);
    let (mut we, mut wd, mut n_we, mut n_wd) = (0., 0., 0., 0.);
    for (i, v) in daily.iter().enumerate() {
        let s = *v as f32;
        if matches!(crate::time::weekday(first + i as i64), 0 | 6) {
            we += s;
            n_we += 1.;
        } else {
            wd += s;
            n_wd += 1.;
        }
    }
    (n_we > 0. && n_wd > 0. && wd > 0.).then(|| (we / n_we) / (wd / n_wd))
}

/// The month's player type: its words' key and its mark ("moon" is drawn as a crescent; the others are icons).
fn persona(d: &RecapData) -> (&'static str, &'static str) {
    let total = d.total_seconds.max(1) as f32;
    let top_share = d.games.first().map_or(0., |g| g.seconds as f32 / total);
    if night_share(d) >= 35. {
        ("rc.s.p.night", "moon")
    } else if d.full_streak.days >= 7 {
        ("rc.s.p.nonstop", "clock")
    } else if d.accounts.len() >= 4 {
        ("rc.s.p.squad", "users")
    } else if top_share >= 0.7 {
        ("rc.s.p.loyal", "starFill")
    } else if d.game_count >= 6 {
        ("rc.s.p.explorer", "globe")
    } else {
        ("rc.s.p.steady", "gamepad")
    }
}

/// A player type's mark `size` across: the night's crescent (`cut` the colour behind it), or its icon.
fn mark(name: &str, size: f32, cut: u32) -> Div {
    if name == "moon" {
        let r = size / 2.;
        return div()
            .size(px(size))
            .flex_none()
            .relative()
            .child(div().absolute().left_0().top_0().size(px(size)).rounded_full().bg(c(pal::FACE)))
            .child(div().absolute().left(px(r * 0.45)).top(px(-r * 0.3)).size(px(size * 0.86)).rounded_full().bg(c(cut)));
    }
    div().size(px(size)).flex_none().child(icon(match name {
        "clock" => "clock",
        "users" => "users",
        "starFill" => "starFill",
        "globe" => "globe",
        _ => "gamepad",
    }, size, c(pal::FACE)))
}

/// The account that played most: its face (Roblox's head and shoulders, else its avatar).
fn face_url(x: &Recap, a: &RecapAccount) -> String {
    x.busts.get(&a.id.to_string()).cloned().unwrap_or_else(|| a.avatar_url.clone().unwrap_or_default())
}

/// A face on a light tile, `size` across.
fn face_tile(url: &str, size: f32, radius: f32, ground: u32, cx: &mut App) -> Div {
    let pic = Some(url).filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(u, size, cx));
    div().size(px(size)).flex_none().rounded(px(radius)).overflow_hidden().bg(c(ground)).flex().items_center().justify_center().map(|d| match pic {
        Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Cover)),
        None => d.child(icon("user", size * 0.5, black(0.4))),
    })
}

fn cover(url: &str, size: f32, radius: f32, cx: &mut App) -> Div {
    let pic = Some(url).filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(u, size, cx));
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(radius))
        .overflow_hidden()
        .bg(c(pal::RAISED))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match pic {
            Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Cover)),
            None => d.child(icon("gamepad", size * 0.4, white(0.66))),
        })
}

/// A file of the app's assets (recap/intro.mp4), beside the exe or where the shot's assets are.
fn asset(rel: &str) -> std::path::PathBuf {
    let base = std::env::var_os("BLOXKEEP_UI_ASSETS").map(std::path::PathBuf::from).unwrap_or_else(|| {
        std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.join("assets"))).unwrap_or_default()
    });
    base.join(rel)
}

/// Behind a page: its ground, and the moving picture made for it (the first page's floating blocks, the last's rays);
/// the pages between have the video's blocks drawn by the app, floating at their edges, and the dark ones a glow of
/// their colour from a corner.
fn backdrop(x: &Recap, page: usize, t: f32, w: f32, h: f32) -> Div {
    let kind = kind(x, page);
    let (ground, _) = look(kind);
    // (The account's own pages, in the colour of the play style Roblox gave it.)
    let own = x.replay.as_ref().map(|s| s.paint().0);
    let ground = own.filter(|_| kind == Page::Genre).unwrap_or(ground);
    let film = match kind {
        Page::Intro if x.replay.is_none() => x.films.as_ref().map(|f| f.0.clone()),
        Page::Share => x.films.as_ref().map(|f| f.1.clone()),
        _ => None,
    };
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .bg(c(ground))
        .when(film.is_none(), |d| d.children(glow(kind, own.unwrap_or(pal::BLUE), w, h)).children(floaters(kind, ground, t, w, h)))
        .children(film.map(|v| div().absolute().inset_0().opacity(ease_out(part(t, 0., 0.6))).child(v)))
}

/// A dark page's colour, as a glow from its top corner.
fn glow(kind: Page, own: u32, w: f32, h: f32) -> Option<Div> {
    let (colour, angle) = match kind {
        Page::Compare | Page::Told => (own, 135.),
        Page::Game | Page::TopGame => (pal::FACE, 225.),
        Page::Clock | Page::Played => (pal::GREEN, 135.),
        Page::Days => (pal::RED, 225.),
        _ => return None,
    };
    let _ = (w, h);
    Some(div().absolute().inset_0().bg(linear_gradient(angle, linear_color_stop(ca(colour, 0.16), 0.), linear_color_stop(ca(colour, 0.), 0.55))))
}

/// The video's blocks at a page's edges: each drops in on the page's start (one after another) and then floats,
/// slowly, up and down. Which edges, and their colours, change from page to page.
fn floaters(kind: Page, ground: u32, t: f32, w: f32, h: f32) -> Vec<Div> {
    let u = unit(w, h);
    // Where blocks may stand (of the page's width and height), clear of the words in the middle.
    const AT: [(f32, f32); 8] = [(0.035, 0.2), (0.95, 0.17), (0.015, 0.56), (0.975, 0.52), (0.06, 0.9), (0.93, 0.88), (0.44, 0.955), (0.64, 0.11)];
    let colours: &[(u32, u32)] = match ground {
        pal::GROUND => &[(pal::FACE, pal::FACE_BASE), (pal::BLUE, pal::BLUE_BASE), (pal::GREEN, 0x1f8a50), (pal::RED, 0xa3322b)],
        pal::FACE => &[(pal::INK, 0x000000), (pal::IVORY, pal::IVORY_BASE), (pal::BLUE, pal::BLUE_BASE)],
        pal::CREAM => &[(pal::FACE, pal::FACE_BASE), (pal::BLUE, pal::BLUE_BASE), (pal::RED, 0xa3322b)],
        _ => &[(pal::FACE, pal::FACE_BASE), (pal::IVORY, pal::IVORY_BASE), (pal::INK, 0x000000)],
    };
    let seed = kind as usize;
    (0..5)
        // (Those pages' own blocks stand along their foot.)
        .filter(|i| {
            let (fx, fy) = AT[(seed * 3 + i * 5) % AT.len()];
            // (The calendar's leaf stands at the right of the day an account joined; the play style has a stage
            // of its own.)
            (!matches!(kind, Page::TopFive | Page::Joined | Page::Genre | Page::Together) || fy < 0.5) && (kind != Page::Joined || fx < 0.9) && kind != Page::Style
        })
        .map(|i| {
            let (fx, fy) = AT[(seed * 3 + i * 5) % AT.len()];
            let (face, base) = colours[(seed + i) % colours.len()];
            let size = (20. + ((seed * 7 + i * 11) % 4) as f32 * 6.) * u;
            let phase = (seed * 13 + i * 29) as f32 * 0.37;
            let drop = spring_soft(part(t, 0.15 + i as f32 * 0.08, 0.7));
            let bob = (t * 1.1 + phase).sin() * 7. * u;
            let sway = (t * 0.45 + phase).cos() * 5. * u;
            div()
                .absolute()
                .left(px(fx * w - size / 2. + sway))
                .top(px(fy * h - size / 2. + bob - (1. - drop) * 60. * u))
                .opacity(ease_out(part(t, 0.15 + i as f32 * 0.08, 0.3)))
                .child(slab(face, base, size * 0.24, size * 0.16, div().size(px(size))))
        })
        .collect()
}

/// Accounts since taken out of Bloxkeep stand on no page (they have no Roblox picture any more): set aside under
/// "gone", the month's figures keeping their hours and count. All of them kept when none is left.
fn set_gone_aside(v: &mut RecapData) {
    if v.accounts.iter().any(|a| !a.deleted) {
        v.accounts.retain(|a| !a.deleted);
    }
}

// ───────────────────────────── motion ─────────────────────────────

/// How far a move of `run` seconds starting at `at` has gone at `t`: 0 before, 1 after.
fn part(t: f32, at: f32, run: f32) -> f32 {
    ((t - at) / run.max(0.001)).clamp(0., 1.)
}

fn ease_out(p: f32) -> f32 {
    1. - (1. - p).powi(3)
}

/// Rises into place as it fades in (spring_soft: a little past and back).
fn rise(el: impl IntoElement, t: f32, at: f32) -> Div {
    let p = part(t, at, 0.55);
    let k = spring_soft(p);
    div().relative().top(px((1. - k) * 26.)).opacity(ease_out(part(t, at, 0.3))).child(el)
}

/// Comes in from the side (`from` px), as the video's cards slide in.
fn slide(el: impl IntoElement, t: f32, at: f32, from: f32) -> Div {
    let k = spring_soft(part(t, at, 0.6));
    div().relative().left(px((1. - k) * from)).opacity(ease_out(part(t, at, 0.3))).child(el)
}

/// The seconds from the page's start to the first beat at or after `after` seconds into it.
fn on_beat(x: &Recap, after: f32) -> f32 {
    // (The song's first beat may still be ahead of the page's start.)
    let since = if x.entered >= x.started { x.entered.duration_since(x.started).as_secs_f32() } else { -x.started.duration_since(x.entered).as_secs_f32() };
    let b = beat();
    (((since + after) / b).ceil() * b) - since
}

/// The song's first beat from where the song really is now (read back from its player).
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

/// Whole hours, the minutes left out (the month's page says them: 2.694 hours and 53 minutes, never 2.695).
fn hours(seconds: i64) -> i64 {
    seconds / 3600
}

// ───────────────────────────── the page ─────────────────────────────

/// The Recap over the whole window (shell/parts.rs: RecapPart), drawn every frame while it moves.
pub fn view(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) -> AnyElement {
    let other_playing = r.music.read(cx).other_playing();
    let Some(x) = r.recap.as_mut() else { return div().into_any_element() };
    let now = Instant::now();
    let dt = x.last_frame.get().map_or(0.016, |t| now.duration_since(t).as_secs_f32().min(0.1));
    x.last_frame.set(Some(now));
    // The beats from where the song really is (read once, a second in).
    if !x.synced && now.saturating_duration_since(x.started) > Duration::from_millis(1200) {
        x.synced = true;
        sync(x, now);
    }
    if let Some(song) = &x.song {
        song.ease(if x.muted || other_playing { 0. } else { 1. }, dt);
    }
    // The month's pages settle as soon as its figures are in.
    if !x.ready && told(x) {
        x.pages = match (&x.replay, &x.data) {
            (Some(s), _) => replay::pages_of(s),
            (None, Some(d)) => pages_of(d),
            _ => Vec::new(),
        };
        x.ready = true;
        x.page = 0;
        x.entered = now;
        if let Some((page, secs)) = shot_hold() {
            x.page = page.min(x.pages.len() - 1);
            x.entered = now - Duration::from_secs_f32(secs);
        }
    }
    // (Shots: BLOXKEEP_SHOT_FREEZE holds the page at that very moment, every frame, and while the wipe still runs the
    // page before is shown leaving.)
    if x.ready && cfg!(feature = "shot") && std::env::var_os("BLOXKEEP_SHOT_FREEZE").is_some() {
        if let Some((_, secs)) = shot_hold() {
            x.entered = now - Duration::from_secs_f32(secs);
            x.left = (secs < 0.35 && x.page > 0).then(|| (x.page - 1, x.entered - Duration::from_secs_f32(page_len(kind(x, x.page - 1))), 1.));
        }
    }
    let t = now.duration_since(x.entered).as_secs_f32();
    // Its bars played, the page moves on by itself (the last page stays). The beats are read again from the song as
    // each page comes in (it plays round, and a loop's length is no whole number of beats).
    if x.ready && x.page + 1 < x.pages.len() && t >= page_len(kind(x, x.page)) && shot_hold().is_none() {
        x.left = Some((x.page, x.entered, 1.));
        x.page += 1;
        x.entered = now;
        sync(x, now);
    }
    if x.left.is_some() && now.duration_since(x.entered).as_secs_f32() > 0.35 {
        x.left = None;
    }
    // Still while nothing moves: the last page once it has come in, the music already eased (its rays turn in the
    // video player, which asks for its own frames).
    let settling = x.song.as_ref().is_some_and(|s| (s.level.get() - if x.muted || other_playing { 0. } else { 1. }).abs() > 0.01);
    if x.page + 1 < x.pages.len() || t < 4. || x.left.is_some() || settling || !x.ready {
        window.request_animation_frame();
    }
    let x = r.recap.as_ref().expect("shown");
    let size = window.viewport_size();
    let (w, h) = (f32::from(size.width), f32::from(size.height));
    let t = now.duration_since(x.entered).as_secs_f32();
    let body: AnyElement = match (&x.replay, &x.data) {
        (Some(s), _) if !s.has() || !x.ready => replay::waiting(r, s, x.failed, t),
        (None, None) if x.failed => message(r, "rc.failed", t),
        (None, None) => loading(r, t),
        (None, Some(d)) if empty(d) => message(r, "rc.empty", t),
        (None, Some(_)) if !x.ready => loading(r, t),
        (_, d) => {
            let d = d.clone();
            let page_of = |r: &Root, d: &Option<RecapData>, page: usize, t: f32, w: f32, h: f32, window: &Window, cx: &mut Context<Root>| match d {
                Some(d) => page_of(r, d, page, t, w, h, window, cx),
                None => replay::page_of(r, page, t, w, h, window, cx),
            };
            let page = div().size_full().relative().child(backdrop(x, x.page, t, w, h)).child(div().absolute().inset_0().child(page_of(r, &d, x.page, t, w, h, window, cx)));
            let leaving = x.left.map(|(p, at, by)| {
                let lt = now.duration_since(at).as_secs_f32();
                let out = part(now.duration_since(x.entered).as_secs_f32(), 0., 0.3);
                div()
                    .absolute()
                    .inset_0()
                    .opacity(1. - ease_out(out))
                    .left(px(-by * 40. * ease_out(out)))
                    .child(backdrop(x, p, lt, w, h))
                    .child(div().absolute().inset_0().child(page_of(r, &d, p, lt, w, h, window, cx)))
            });
            // (The page coming in wipes over the one leaving, from the side it comes from.)
            let wipe = x.left.map_or(1., |(_, _, _)| ease_out(part(t, 0., 0.32)));
            let by = x.left.map_or(1., |l| l.2);
            let shown = div().absolute().top_0().bottom_0().w(px(w * wipe)).overflow_hidden().map(|d| if by >= 0. { d.right_0() } else { d.left_0() }).child(
                div().absolute().top_0().w(px(w)).h(px(h)).map(|d| if by >= 0. { d.right_0() } else { d.left_0() }).child(page),
            );
            div().size_full().relative().children(leaving).child(shown).into_any_element()
        }
    };
    let x = r.recap.as_ref().expect("shown");
    let focus = x.focus.clone();
    let ink = if told(x) && x.ready { look(kind(x, x.page)).1 } else { pal::TEXT };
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
        .bg(c(pal::GROUND))
        .font(ui_font())
        .text_color(c(pal::TEXT))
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
        .child(top(r, now, ink, cx))
        .into_any_element()
}

/// The bar along the top: how far through each page, Bloxkeep's mark and the month, the music's switch and Close, in
/// the page's word colour.
fn top(r: &Root, now: Instant, ink: u32, cx: &mut Context<Root>) -> Div {
    let x = r.recap.as_ref().expect("shown");
    let pages = if x.ready { x.pages.len() } else { 1 };
    let t = now.duration_since(x.entered).as_secs_f32();
    let fill = |i: usize| -> f32 {
        // (Nothing shown yet: no page run through.)
        if !x.ready {
            0.
        } else if i < x.page {
            1.
        } else if i > x.page {
            0.
        } else if x.page + 1 == pages {
            1.
        } else {
            (t / page_len(kind(x, i))).clamp(0., 1.)
        }
    };
    let (title, month) = match &x.replay {
        Some(s) => (replay::NAME.to_string(), if s.has() { s.data.year.to_string() } else { String::new() }),
        None => (r.tr("rc.title"), x.data.as_ref().map(month_title).unwrap_or_default()),
    };
    let button = |id: &'static str, mark: &'static str, tip: String| {
        hot(id)
            .cursor_pointer()
            .size(px(36.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .child(icon(mark, 18., ca(ink, 0.82)))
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
            div().id(SharedString::from(format!("rc-seg-{i}"))).flex_1().py(px(8.)).cursor_pointer().on_click(cx.listener(move |r, _, _, cx| {
                cx.stop_propagation();
                let by = r.recap.as_ref().map_or(0, |x| i as i32 - x.page as i32);
                go(r, by, cx);
            })).child(
                div()
                    .h(px(4.))
                    .flex()
                    .rounded_full()
                    .bg(ca(ink, 0.18))
                    .child(div().h_full().flex_none().rounded_full().w(relative(fill(i))).bg(c(ink))),
            )
        })))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(icon("history", 16., c(ink)))
                .child(div().text_size(px(T_L)).font_weight(FontWeight::BOLD).text_color(c(ink)).child(title))
                .child(div().text_size(px(T_L)).text_color(ca(ink, 0.66)).child(month))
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
                            .text_color(ca(ink, 0.7))
                            .child(icon("music", 14., ca(ink, 0.7)))
                            .child(div().truncate().child(format!("{}, {}", song.title, song.by)))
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
fn month_title(d: &RecapData) -> String {
    format!("{} {}", month_cap(d.month_number as i64), d.year)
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

fn page_of(r: &Root, d: &RecapData, page: usize, t: f32, w: f32, h: f32, window: &Window, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let u = unit(w, h);
    match kind(x, page) {
        Page::Intro => intro(r, d, t, u, window),
        Page::Total => total(r, d, t, w, u, window),
        Page::Compare => compare(r, d, t, w, h, u, window),
        Page::Busiest => busiest(r, d, t, w, h, u),
        Page::Game => game(r, d, t, w, h, u, cx),
        Page::Squad => squad(r, d, t, w, u, cx),
        Page::Clock => clock(r, d, t, w, h, u),
        Page::Drops => drops(r, d, t, w, u),
        Page::Rejoin => rejoin(r, d, t, w, u),
        Page::Days => days(r, d, t, w, h, u),
        Page::Persona => persona_page(r, d, t, w, u),
        Page::Share => share(r, d, t, w, h, u, window, cx),
        // (Roblox's Replay's: replay.rs draws them.)
        Page::Together | Page::Joined | Page::Played | Page::Genre | Page::TopGame | Page::TopFive | Page::Told | Page::Style => div().into_any_element(),
    }
}

// 1. Recap and the month, the Bloxkeep blocks floating round it (a video made for it).
fn intro(r: &Root, d: &RecapData, t: f32, u: f32, window: &Window) -> AnyElement {
    let logo = (92. * u).round();
    let chip = slab(pal::FACE, pal::FACE_BASE, 18. * u, 8. * u, div().px(px(28. * u)).py(px(4. * u)).child(words(month_title(d), 50. * u, FontWeight::BOLD, c(pal::INK)).whitespace_nowrap()));
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(14. * u))
        .child(rise(img(crate::crisp::logo(logo, window)).size(px(logo)), t, 0.1))
        .child(rise(div().text_size(px(128. * u)).line_height(px(140. * u)).font_weight(FontWeight::BOLD).text_color(c(pal::TEXT)).child(r.tr("rc.title")), t, 0.3))
        .child(rise(chip, t, 0.65))
        .child(rise(div().pt(px(10. * u)).child(words(r.tr("rc.s.intro.sub"), 22. * u, FontWeight::MEDIUM, c(pal::TEXT2))), t, 1.05))
        .into_any_element()
}

// 2. The month's hours, huge on yellow; how many days straight that is on a dark tag beside them.
fn total(r: &Root, d: &RecapData, t: f32, w: f32, u: f32, window: &Window) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let land = on_beat(x, 1.2);
    let secs = d.total_seconds;
    let (hrs, mins) = (secs / 3600, secs % 3600 / 60);
    let figure = num(hrs);
    let ink = c(pal::INK);
    let days = secs / 86_400;
    let played = d.days_played.max(1);
    let (line1, line2) = if days >= 1 {
        (r.i18n.tv("rc.s.total.days", &[("n", &num(days))]), r.tr("rc.s.total.nonstop"))
    } else {
        (r.i18n.tv("rc.s.total.perDay", &[("t", &crate::time::span(secs / played))]), r.i18n.tv("rc.s.total.over", &[("n", &num(played))]))
    };
    // The page's width is the figure's, its unit's and the tag's: the tag takes what its words need, up to near half,
    // and the figure what is left, so no language or number of hours runs under the tag.
    let room = w - 2. * (w * 0.07).max(40.) - 40. * u;
    let most = room * 0.46 - 60. * u;
    let (said1, said2) = (wide(&line1, 40. * u, FontWeight::BOLD, window), wide(&line2, 20. * u, FontWeight::MEDIUM, window));
    let (fit1, fit2) = ((most / said1.max(1.)).min(1.), (most / said2.max(1.)).min(1.));
    let said = (said1 * fit1).max(said2 * fit2);
    // (The unit in the form the count takes: "1 hour", "2 hours".)
    let unit = r.i18n.tv("rc.game.hours", &[("n", &figure)]).replace(&figure, "").trim().to_string();
    let across = wide(&figure, 100., FontWeight::BOLD, window) + wide(&unit, 30., FontWeight::BOLD, window);
    let size = (210. * u).min((room - said - 60. * u - 14. * u) * 0.97 / across * 100.);
    let tag = slab(
        pal::INK,
        0x000000,
        22. * u,
        8. * u,
        div()
            .px(px(30. * u))
            .py(px(22. * u))
            .flex()
            .flex_col()
            .gap(px(6. * u))
            .child(words(line1, 40. * u * fit1, FontWeight::BOLD, c(pal::FACE)).whitespace_nowrap())
            .child(words(line2, 20. * u * fit2, FontWeight::MEDIUM, c(pal::TEXT)).whitespace_nowrap()),
    );
    frame(w, u)
        .relative()
        .items_center()
        .gap(px(40. * u))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(6. * u))
                .child(rise(words(r.i18n.tv("rc.s.total.lead", &[("month", &month_cap(d.month_number as i64))]), 30. * u, FontWeight::BOLD, ink), t, 0.15))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(14. * u))
                        .child(big(&figure, t, land, size, 11, pal::INK))
                        .child(div().pb(px(size * 0.16)).opacity(part(t, land, 0.3)).child(words(unit, size * 0.3, FontWeight::BOLD, ink).whitespace_nowrap())),
                )
                .when(mins > 0, |el| el.child(rise(words(r.i18n.tv("rc.s.total.minutes", &[("n", &num(mins))]), 30. * u, FontWeight::SEMIBOLD, ca(pal::INK, 0.62)), t, land + 0.3))),
        )
        .child(div().flex_none().child(slide(tag, t, land + beat() * 2., 60. * u)))
        .child(div().absolute().left(px((w * 0.07).max(40.))).bottom(px(30. * u)).opacity(part(t, land + 0.6, 0.4)).child(words(r.tr("rc.s.only"), 15. * u, FontWeight::MEDIUM, ca(pal::INK, 0.6))))
        .into_any_element()
}

// 3. Against the month before: two bars, the change on a tag over this month's, and the hours more or less.
fn compare(r: &Root, d: &RecapData, t: f32, w: f32, h: f32, u: f32, window: &Window) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let before = d.before.clone().unwrap_or_default();
    let (now, prev) = (d.total_seconds, before.total_seconds.max(1));
    let ch = (now - prev) as f32 / prev as f32 * 100.;
    let prev_name = month_cap(before.month_number as i64);
    let head = if ch >= 3. { "rc.s.cmp.more" } else if ch <= -3. { "rc.s.cmp.less" } else { "rc.s.cmp.same" };
    let diff = hours(now) - hours(prev);
    let weeks = d.days_in_month.max(28) as f32 / 7.;
    let weekly = (diff.abs() as f32 / weeks).round() as i64;
    let land = on_beat(x, 0.9);
    let b = beat();
    let card = slab(
        pal::PANEL,
        pal::RAISED,
        20. * u,
        6. * u,
        div()
            .px(px(26. * u))
            .py(px(18. * u))
            .flex()
            .flex_col()
            .gap(px(4. * u))
            .child(words(format!("{}{}", if diff >= 0 { "+" } else { "\u{2212}" }, r.i18n.tv("rc.game.hours", &[("n", &num(diff.abs()))])), 44. * u, FontWeight::BOLD, c(pal::FACE)))
            .when(weekly >= 1, |el| {
                el.child(words(r.i18n.tv(if diff >= 0 { "rc.s.cmp.weekMore" } else { "rc.s.cmp.weekLess" }, &[("n", &num(weekly))]), 17. * u, FontWeight::MEDIUM, c(pal::TEXT2)))
            }),
    );
    // The two bars.
    let tall = (h * 0.5).min(420. * u);
    let most = now.max(prev) as f32;
    let bar_w = (120. * u).min(w * 0.12);
    let bar = |secs: i64, at: f32, face: u32, base: u32, label_ink: u32, name: String, pill: Option<Div>| {
        let k = ease_out(part(t, at, 0.9));
        let hgt = (tall * secs as f32 / most * k).max(44. * u);
        // (Its hours stay on the bar: in short, and smaller, where the whole words are wider than it.)
        let n = num(hours(secs));
        let across = |s: &str| wide(s, 22. * u, FontWeight::BOLD, window);
        let mut label = r.i18n.tv("rc.game.hours", &[("n", &n)]);
        if across(&label) > bar_w - 14. * u {
            label = r.i18n.tv("rc.hoursShort", &[("n", &n)]);
        }
        let label_size = 22. * u * ((bar_w - 14. * u) / across(&label).max(1.)).min(1.);
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10. * u))
            .children(pill)
            .child(slab(
                face,
                base,
                16. * u,
                if base == face { 0. } else { 6. * u },
                div().w(px(bar_w)).h(px(hgt)).pt(px(14. * u)).flex().justify_center().child(
                    div().opacity(part(t, at + 0.5, 0.3)).child(words(label, label_size, FontWeight::BOLD, c(label_ink)).whitespace_nowrap()),
                ),
            ))
            .child(words(name, 16. * u, FontWeight::SEMIBOLD, c(pal::MUTED)))
    };
    let up = ch >= 0.;
    let pill = slab(
        if up { pal::GREEN } else { pal::RED },
        if up { 0x1f8a50 } else { 0xa3322b },
        999.,
        4. * u,
        div().px(px(14. * u)).py(px(4. * u)).child(words(format!("{} {}%", if up { "\u{25B2}" } else { "\u{25BC}" }, num(ch.abs().round() as i64)), 18. * u, FontWeight::BOLD, c(pal::INK)).whitespace_nowrap()),
    );
    let chart = div()
        .flex()
        .items_end()
        .gap(px(40. * u))
        .child(bar(prev, land, pal::RAISED2, pal::RAISED2, pal::TEXT, prev_name.clone(), None))
        .child(bar(now, land + b, pal::FACE, pal::FACE_BASE, pal::INK, month_cap(d.month_number as i64), Some(div().opacity(part(t, land + b * 2., 0.3)).child(pill))));
    frame(w, u)
        .items_center()
        .gap(px(40. * u))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(14. * u))
                .child(rise(words(r.i18n.tv("rc.s.cmp.kicker", &[("month", &prev_name)]), 20. * u, FontWeight::BOLD, c(pal::FACE)), t, 0.1))
                .child(rise(words(r.tr(head), 52. * u, FontWeight::BOLD, c(pal::TEXT)), t, 0.3))
                .child(div().pt(px(18. * u)).child(slide(card, t, land + b * 3., -50. * u))),
        )
        .child(div().flex_none().w(px(w * 0.36)).flex().justify_center().child(chart))
        .into_any_element()
}

// 4. The busiest day: a bar a day, the highest green with its hours on a tag.
fn busiest(r: &Root, d: &RecapData, t: f32, w: f32, h: f32, u: f32) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let daily: Vec<i64> = d.daily_seconds.clone();
    let n = daily.len().max(1);
    let (peak, most) = daily.iter().enumerate().max_by_key(|(_, v)| **v).map(|(i, v)| (i, *v)).unwrap_or((0, 1));
    let most_f = most.max(1) as f32;
    let land = on_beat(x, 0.7);
    let side = (w * 0.07).max(40.);
    let cw = w - 2. * side;
    let gap = (6. * u).min(cw / n as f32 * 0.25);
    let bw = (cw - gap * (n - 1) as f32) / n as f32;
    let tall = h * 0.36;
    let every = if bw >= 22. { 1 } else { 5 };
    let bars = div().w(px(cw)).h(px(tall + 60. * u)).flex().items_end().gap(px(gap)).children(daily.iter().enumerate().map(|(i, &v)| {
        let at = land + i as f32 * 0.025;
        let k = ease_out(part(t, at, 0.7));
        let hgt = (tall * v as f32 / most_f * k).max(if v > 0 { 6. } else { 3. });
        let top_day = i == peak;
        div()
            .w(px(bw))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6. * u))
            .when(top_day, |el| {
                el.child(div().opacity(part(t, land + 1.2, 0.3)).child(slab(pal::INK, 0x000000, 999., 3. * u, div().px(px(12. * u)).py(px(3. * u)).child(words(r.i18n.tv("rc.game.hours", &[("n", &num(hours(v)))]), 16. * u, FontWeight::BOLD, c(pal::FACE)).whitespace_nowrap()))))
            })
            .child(div().w_full().h(px(hgt)).rounded_t(px((bw * 0.3).min(8.))).rounded_b(px(3.)).bg(c(if top_day { pal::GREEN } else { pal::BAR })))
            .child(div().h(px(16. * u)).text_size(px(12. * u)).text_color(ca(pal::INK, if top_day { 0.9 } else { 0.5 })).font_weight(if top_day { FontWeight::BOLD } else { FontWeight::MEDIUM }).children(((i + 1) % every == 0 || i == 0 || top_day).then(|| (i + 1).to_string())))
    }));
    let usual = {
        let mut on: Vec<i64> = daily.iter().copied().filter(|v| *v > 0).collect();
        on.sort();
        on.get(on.len() / 2).copied().unwrap_or(0)
    };
    let times = if usual > 0 { most as f32 / usual as f32 } else { 0. };
    let sub = if times >= 2. {
        r.i18n.tv("rc.s.peak.sub", &[("n", &num(hours(most))), ("x", &num(times.round() as i64))])
    } else {
        r.i18n.tv("rc.s.peak.sub1", &[("n", &num(hours(most)))])
    };
    frame(w, u)
        .flex_col()
        .justify_between()
        .child(rise(words(r.tr("rc.s.peak.head"), 50. * u, FontWeight::BOLD, c(pal::INK)), t, 0.15))
        .child(bars)
        .child(
            rise(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4. * u))
                    .child(words(r.i18n.tv("rc.s.peak.day", &[("day", &r.i18n.tv("rc.race.day", &[("n", &(peak + 1).to_string())]))]), 40. * u, FontWeight::BOLD, c(pal::INK)))
                    .child(words(sub, 19. * u, FontWeight::MEDIUM, ca(pal::INK, 0.62))),
                t,
                land + 1.5,
            ),
        )
        .into_any_element()
}

// 5. The game of the month: its name, its wide picture, its hours and share, the next four under them.
fn game(r: &Root, d: &RecapData, t: f32, w: f32, h: f32, u: f32, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let games = &d.games;
    let Some(topg) = games.first() else { return message(r, "rc.empty", t) };
    let total = d.total_seconds.max(1);
    let share = (topg.seconds as f32 / total as f32 * 100.).round() as i64;
    let land = on_beat(x, 0.9);
    let b = beat();
    let side = (w * 0.07).max(40.);
    let col = (w - 2. * side) * 0.48;
    let pic_h = (col * 0.5625).min(h * 0.42);
    let picture = x.cover.as_deref().and_then(|url| images::pic_at(url, col, pic_h, cx));
    let art = div().w(px(col)).h(px(pic_h)).rounded(px(22. * u)).overflow_hidden().bg(c(pal::RAISED)).map(|el| match picture {
        Some(p) => el.child(img(p).size_full().object_fit(ObjectFit::Cover)),
        None => el.flex().items_center().justify_center().child(cover(topg.icon_url.as_deref().unwrap_or_default(), pic_h * 0.7, 24. * u, cx)),
    });
    let rows = games.iter().skip(1).take(4).enumerate().map(|(i, g)| {
        let who = g.top_account.as_ref().and_then(|a| a.label.clone()).unwrap_or_default();
        rise(
            div()
                .flex()
                .items_center()
                .gap(px(14. * u))
                .child(div().w(px(18. * u)).child(words((i + 2).to_string(), 18. * u, FontWeight::BOLD, c(pal::MUTED))))
                .child(cover(g.icon_url.as_deref().unwrap_or_default(), 50. * u, 12. * u, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(words(g.name.clone(), 19. * u, FontWeight::BOLD, c(pal::TEXT)).truncate())
                        .when(!who.is_empty(), |el| el.child(words(r.i18n.tv("rc.game.top", &[("name", &who)]), 14. * u, FontWeight::MEDIUM, c(pal::MUTED)).truncate())),
                )
                .child(words(r.i18n.tv("rc.hoursShort", &[("n", &num(hours(g.seconds)))]), 20. * u, FontWeight::BOLD, c(pal::TEXT)).whitespace_nowrap()),
            t,
            land + b * (2. + i as f32 * 0.5),
        )
    });
    frame(w, u)
        .items_center()
        .gap(px(48. * u))
        .child(
            div()
                .w(px(col))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(10. * u))
                .child(rise(words(r.tr("rc.s.game.kicker"), 20. * u, FontWeight::BOLD, c(pal::FACE)), t, 0.1))
                .child(rise(words(topg.name.clone(), 46. * u, FontWeight::BOLD, c(pal::TEXT)).max_h(px(46. * u * 2.4)).overflow_hidden(), t, 0.3))
                .child(div().pt(px(8. * u)).child(rise(art, t, 0.55))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(14. * u))
                .child(big(&r.i18n.tv("rc.game.hours", &[("n", &num(hours(topg.seconds)))]), t, land, 68. * u, 5, pal::FACE))
                .child(rise(words(r.i18n.tv("rc.s.game.share", &[("p", &num(share))]), 20. * u, FontWeight::MEDIUM, c(pal::TEXT2)), t, land + 0.3))
                .child(div().pt(px(12. * u)).flex().flex_col().gap(px(12. * u)).children(rows)),
        )
        .into_any_element()
}

// 6. The squad: each account on a card, its face, name, game and hours; the one that played most is the MVP.
fn squad(r: &Root, d: &RecapData, t: f32, w: f32, u: f32, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let accounts = &d.accounts;
    let shown = accounts.len().min(5);
    let all = (r.accounts().len()).max(d.account_count as usize);
    let land = on_beat(x, 0.6);
    let b = beat();
    let card_w = (w * 0.42).min(560. * u);
    let cards = accounts.iter().take(shown).enumerate().map(|(i, a)| {
        let game = a.top_game.as_ref().map(|g| g.name.clone()).unwrap_or_default();
        let row = div()
            .px(px(16. * u))
            .py(px(12. * u))
            .flex()
            .items_center()
            .gap(px(14. * u))
            .child(face_tile(&face_url(x, a), 50. * u, 12. * u, 0xe6e2d8, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(words(a.label.clone().unwrap_or_default(), 20. * u, FontWeight::BOLD, c(pal::INK)).truncate())
                    .when(!game.is_empty(), |el| el.child(words(r.i18n.tv("rc.s.squad.most", &[("game", &game)]), 14. * u, FontWeight::MEDIUM, ca(pal::INK, 0.6)).truncate())),
            )
            .child(words(r.i18n.tv("rc.hoursShort", &[("n", &num(hours(a.seconds)))]), 24. * u, FontWeight::BOLD, c(pal::INK)).whitespace_nowrap());
        let card = div().relative().w(px(card_w)).child(slab(pal::IVORY, pal::BLUE_BASE, 18. * u, 6. * u, row)).when(i == 0, |el| {
            el.child(div().absolute().top(px(-12. * u)).right(px(18. * u)).child(slab(pal::FACE, pal::FACE_BASE, 8. * u, 3. * u, div().px(px(10. * u)).py(px(2. * u)).child(words(r.tr("rc.s.mvp"), 14. * u, FontWeight::BOLD, c(pal::INK))))))
        });
        slide(card, t, land + i as f32 * b * 0.5, 80. * u)
    });
    let more = accounts.len().saturating_sub(shown);
    frame(w, u)
        .items_center()
        .gap(px(40. * u))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(10. * u))
                .child(rise(words(r.tr("rc.s.squad.head"), 48. * u, FontWeight::BOLD, c(pal::INK)), t, 0.1))
                .child(rise(words(r.i18n.tv("rc.s.squad.sub", &[("n", &num(accounts.len() as i64)), ("of", &num(all as i64))]), 22. * u, FontWeight::SEMIBOLD, ca(pal::INK, 0.62)), t, 0.3)),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(12. * u))
                .children(cards)
                .when(more > 0, |el| el.child(rise(words(r.i18n.tv("rc.total.more", &[("n", &num(more as i64))]), 16. * u, FontWeight::SEMIBOLD, ca(pal::INK, 0.7)), t, land + shown as f32 * b * 0.5))),
        )
        .into_any_element()
}

// 7. The hours of the day as a clock face: a bar an hour round it, as long as the month's play in that hour.
fn clock(r: &Root, d: &RecapData, t: f32, w: f32, h: f32, u: f32) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let hours_of: Vec<f32> = d.hour_seconds.iter().map(|v| *v as f32).collect();
    let most = hours_of.iter().copied().fold(0., f32::max).max(1.);
    let peak = hours_of.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal)).map_or(0, |p| p.0);
    let head = match peak {
        h if is_night(h) => "rc.s.clock.night",
        6..=11 => "rc.s.clock.morning",
        12..=17 => "rc.s.clock.day",
        _ => "rc.s.clock.evening",
    };
    // The hours the words speak of are the lit ones: the night's when they say night, else the busiest.
    let night = is_night(peak);
    let land = on_beat(x, 0.6);
    let size = (h * 0.68).min(w * 0.4);
    let grown: Vec<f32> = (0..24).map(|i| ease_out(part(t, land + i as f32 * 0.04, 0.6))).collect();
    let dial = {
        let hours_of = hours_of.clone();
        canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                let (cx0, cy0) = (f32::from(b.origin.x) + size / 2., f32::from(b.origin.y) + size / 2.);
                let (r0, reach, wide) = (size * 0.27, size * 0.19, size * 0.034);
                for (i, v) in hours_of.iter().enumerate() {
                    let a = i as f32 / 24. * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    let long = size * 0.025 + reach * (v / most) * grown[i];
                    let (from, to) = (r0, r0 + long);
                    let mut pb = PathBuilder::stroke(px(wide));
                    pb.move_to(point(px(cx0 + from * a.cos()), px(cy0 + from * a.sin())));
                    pb.line_to(point(px(cx0 + to * a.cos()), px(cy0 + to * a.sin())));
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, c(if if night { is_night(i) } else { *v >= most * 0.6 } { pal::FACE } else { pal::RAISED2 }));
                    }
                }
            },
        )
        .size(px(size))
    };
    let label = |text: String, left: f32, top: f32| div().absolute().left(px(left)).top(px(top)).w(px(60. * u)).ml(px(-30. * u)).text_center().child(words(text, 14. * u, FontWeight::SEMIBOLD, c(pal::MUTED)));
    let ring = size * 0.5 - 2.;
    let face = div()
        .relative()
        .size(px(size))
        .flex_none()
        .child(dial)
        .child(label("0".into(), size / 2., size / 2. - ring - 8. * u))
        .child(label("6".into(), size / 2. + ring, size / 2. - 9. * u))
        .child(label("12".into(), size / 2., size / 2. + ring - 10. * u))
        .child(label("18".into(), size / 2. - ring, size / 2. - 9. * u))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .opacity(part(t, land + 1.0, 0.4))
                .child(words(r.i18n.tv("rc.s.clock.hour", &[("n", &peak.to_string())]), 46. * u, FontWeight::BOLD, c(pal::FACE)))
                .child(words(r.tr("rc.s.clock.peak"), 14. * u, FontWeight::MEDIUM, c(pal::MUTED))),
        );
    let night = night_share(d).round() as i64;
    let card = slab(
        pal::PANEL,
        pal::RAISED,
        20. * u,
        6. * u,
        div()
            .px(px(24. * u))
            .py(px(18. * u))
            .flex()
            .items_center()
            .gap(px(18. * u))
            .child(words(format!("{}%", num(night)), 50. * u, FontWeight::BOLD, c(pal::FACE)).whitespace_nowrap())
            .child(div().max_w(px(220. * u)).child(words(r.tr("rc.s.clock.share"), 16. * u, FontWeight::MEDIUM, c(pal::TEXT2)))),
    );
    frame(w, u)
        .items_center()
        .gap(px(40. * u))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(14. * u))
                .child(rise(words(r.tr("rc.s.clock.kicker"), 20. * u, FontWeight::BOLD, c(pal::FACE)), t, 0.1))
                .child(rise(words(r.tr(head), 52. * u, FontWeight::BOLD, c(pal::TEXT)), t, 0.3))
                .child(div().pt(px(18. * u)).child(slide(card, t, land + 1.6, -50. * u))),
        )
        .child(face)
        .into_any_element()
}

// 8. Drops: how many times Roblox put an account out, by why, and that Bloxkeep brought them back.
fn drops(r: &Root, d: &RecapData, t: f32, w: f32, u: f32) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let land = on_beat(x, 0.9);
    let b = beat();
    let kinds = &d.drop_kinds;
    let most = kinds.iter().map(|k| k.times as i64).max().unwrap_or(1).max(1) as f32;
    let rows = kinds.iter().take(4).enumerate().map(|(i, k)| {
        let at = land + b * (1. + i as f32 * 0.5);
        let n = k.times as i64;
        let fill = n as f32 / most * ease_out(part(t, at + 0.3, 0.8));
        let row = div()
            .px(px(18. * u))
            .py(px(12. * u))
            .flex()
            .flex_col()
            .gap(px(8. * u))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(words(r.tr(&format!("stats.why.{}", k.kind)), 16. * u, FontWeight::SEMIBOLD, c(pal::INK)).truncate()))
                    .child(words(num(n), 20. * u, FontWeight::BOLD, c(pal::INK))),
            )
            .child(div().h(px(8. * u)).rounded_full().bg(c(0xe6e1d8)).flex().child(div().h_full().rounded_full().w(relative(fill)).bg(c(pal::RED))));
        slide(div().w(px((w * 0.3).min(440. * u))).child(slab(pal::IVORY, pal::IVORY_BASE, 14. * u, 5. * u, row)), t, at, 70. * u)
    });
    let rejoins = d.rejoins;
    let tag = (rejoins > 0).then(|| {
        slab(
            pal::INK,
            0x000000,
            18. * u,
            7. * u,
            div().px(px(24. * u)).py(px(16. * u)).max_w(px(w * 0.46)).child(words(r.i18n.tv("rc.s.drops.back", &[("n", &num(rejoins))]), 21. * u, FontWeight::BOLD, c(pal::FACE))),
        )
    });
    frame(w, u)
        .items_center()
        .gap(px(40. * u))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(6. * u))
                .child(rise(words(r.tr("rc.s.drops.kicker"), 20. * u, FontWeight::BOLD, ca(pal::INK, 0.62)), t, 0.1))
                // (Its word on the figure's own line, as the hours page has it: under it, it stood a line's air away.)
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(14. * u))
                        .child(big(&num(d.drops as i64), t, land, 170. * u, 31, pal::INK))
                        .child(div().pb(px(170. * u * 0.16)).opacity(part(t, land, 0.3)).child(words(r.tr("rc.s.drops.unit"), 48. * u, FontWeight::BOLD, c(pal::INK)))),
                )
                .children(tag.map(|tg| div().pt(px(22. * u)).child(slide(tg, t, land + b * 4., -50. * u)))),
        )
        .child(div().flex_none().flex().flex_col().gap(px(12. * u)).children(rows))
        .into_any_element()
}

// 9. Rejoins: the times Bloxkeep put an account back in its game by itself.
fn rejoin(r: &Root, d: &RecapData, t: f32, w: f32, u: f32) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let land = on_beat(x, 0.8);
    let n = d.rejoins;
    let drops_n = d.drops as i64;
    let tile = (200. * u).min(w * 0.22);
    let turn = ease_out(part(t, 0.2, 1.4)) * std::f32::consts::TAU + (t * 0.6).sin() * 0.12;
    let icon_tile = slab(
        pal::INK,
        0x000000,
        tile * 0.24,
        tile * 0.06,
        div().size(px(tile)).flex().items_center().justify_center().child(icon("refresh", tile * 0.56, c(pal::GREEN)).with_transformation(Transformation::rotate(radians(turn)))),
    );
    frame(w, u)
        .items_center()
        .gap(px(40. * u))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(10. * u))
                .child(big(&r.i18n.tv("rc.s.rejoin.times", &[("n", &num(n))]), t, land, 150. * u, 41, pal::INK))
                .child(rise(div().max_w(px(w * 0.5)).child(words(r.tr("rc.s.rejoin.sub"), 32. * u, FontWeight::BOLD, c(pal::INK))), t, land + 0.3))
                .when(drops_n > 0, |el| el.child(rise(words(r.i18n.tv("rc.s.rejoin.of", &[("n", &num(drops_n))]), 18. * u, FontWeight::SEMIBOLD, ca(pal::INK, 0.62)), t, land + 0.8))),
        )
        .child(div().flex_none().pr(px(30. * u)).child(rise(icon_tile, t, 0.15)))
        .into_any_element()
}

// 10. The days played: the month as a calendar, each day as green as its play.
fn days(r: &Root, d: &RecapData, t: f32, w: f32, h: f32, u: f32) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let land = on_beat(x, 0.6);
    let daily: Vec<i64> = d.daily_seconds.clone();
    let dim = daily.len().max(28);
    let most = daily.iter().copied().max().unwrap_or(1).max(1) as f32;
    let first = crate::time::days_from_civil(d.year as i64, d.month_number as i64, 1);
    // Weeks from Monday, as the app's calendars.
    let lead = (crate::time::weekday(first) + 6) % 7;
    let weeks = (lead as usize + dim).div_ceil(7);
    let cell = ((h * 0.62 - 30. * u) / weeks as f32).min(w * 0.42 / 7.).min(62. * u) - 6. * u;
    let level = |v: i64| -> Hsla {
        if v <= 0 {
            c(pal::RAISED)
        } else {
            let k = v as f32 / most;
            ca(pal::GREEN, if k < 0.25 { 0.3 } else if k < 0.5 { 0.52 } else if k < 0.75 { 0.76 } else { 1. })
        }
    };
    let names = div().flex().gap(px(6. * u)).children((0..7).map(|i| div().w(px(cell)).text_center().child(words(crate::time::day_short((i + 1) % 7), 12. * u, FontWeight::SEMIBOLD, c(pal::MUTED)))));
    let (daily, level) = (&daily, &level);
    let grid = div().flex().flex_col().gap(px(6. * u)).children((0..weeks).map(|wk| {
        div().flex().gap(px(6. * u)).children((0..7).map(move |col| {
            let i = wk as i64 * 7 + col as i64 - lead;
            let cellv = (i >= 0 && (i as usize) < daily.len()).then(|| daily[i as usize]);
            let at = land + (wk * 7 + col) as f32 * 0.018;
            let shown = ease_out(part(t, at, 0.35));
            div().size(px(cell)).rounded(px(cell * 0.22)).map(|el| match cellv {
                Some(v) => el.bg(level(v)).opacity(shown).flex().items_center().justify_center().child(
                    words((i + 1).to_string(), 11. * u, FontWeight::SEMIBOLD, if v > 0 && v as f32 / most >= 0.5 { c(pal::INK) } else { ca(pal::TEXT, 0.45) }),
                ),
                None => el,
            })
        }))
    }));
    let streak = d.play_streak;
    frame(w, u)
        .items_center()
        .gap(px(48. * u))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(8. * u))
                .child(big(&r.i18n.tv("rc.s.cal.days", &[("n", &num(d.days_played))]), t, land, 110. * u, 51, pal::GREEN))
                .child(rise(words(r.i18n.tv("rc.s.cal.of", &[("n", &num(d.days_in_month))]), 24. * u, FontWeight::BOLD, c(pal::TEXT)), t, land + 0.3))
                .when(streak >= 2, |el| el.child(rise(words(r.i18n.tv("rc.s.cal.streak", &[("n", &num(streak))]), 18. * u, FontWeight::MEDIUM, c(pal::MUTED)), t, land + 0.6))),
        )
        .child(div().flex_none().flex().flex_col().gap(px(10. * u)).child(names).child(grid))
        .into_any_element()
}

// 11. The player type: a dark card with its mark and its name, three facts on tags beside it.
fn persona_page(r: &Root, d: &RecapData, t: f32, w: f32, u: f32) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let (key, mark_name) = persona(d);
    let name = r.tr(key);
    let land = on_beat(x, 0.9);
    let b = beat();
    // The name's first half yellow, the rest white, as the video writes it.
    let parts: Vec<&str> = name.split_whitespace().collect();
    let half = parts.len().div_ceil(2);
    let (one, two) = (parts[..half].join(" "), parts[half..].join(" "));
    let card_w = (w * 0.44).min(560. * u);
    let card = slab(
        pal::INK,
        0x000000,
        30. * u,
        10. * u,
        div()
            .w(px(card_w))
            .px(px(34. * u))
            .pt(px(30. * u))
            .pb(px(34. * u))
            .relative()
            .flex()
            .flex_col()
            .gap(px(18. * u))
            .child(mark(mark_name, 72. * u, pal::INK))
            .children([(card_w * 0.78, 28. * u, 7.), (card_w * 0.88, 70. * u, 5.), (card_w * 0.66, 92. * u, 4.)].map(|(l, tp, sz)| {
                div().absolute().left(px(l)).top(px(tp)).size(px(sz * u)).rounded(px(1.)).bg(white(0.9)).opacity(0.4 + 0.6 * ((t * 1.7 + l).sin() * 0.5 + 0.5))
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(words(one, 60. * u, FontWeight::BOLD, c(pal::FACE)))
                    .when(!two.is_empty(), |el| el.child(words(two, 60. * u, FontWeight::BOLD, c(pal::TEXT)))),
            ),
    );
    let total = d.total_seconds.max(1);
    let mut chips: Vec<String> = Vec::new();
    let night = night_share(d).round() as i64;
    if night >= 10 {
        chips.push(r.i18n.tv("rc.s.chip.night", &[("p", &num(night))]));
    }
    let accounts = &d.accounts;
    if accounts.len() >= 2 {
        chips.push(r.i18n.tv("rc.s.chip.mvp", &[("name", accounts[0].label.as_deref().unwrap_or_default()), ("n", &num(hours(accounts[0].seconds)))]));
    } else if let Some(l) = &d.longest {
        chips.push(r.i18n.tv("rc.race.longest", &[("t", &crate::time::span(l.seconds))]));
    }
    if let Some(k) = weekend_ratio(d).filter(|k| *k >= 1.3) {
        chips.push(r.i18n.tv("rc.s.chip.weekend", &[("x", &dec1(k))]));
    }
    if chips.len() < 3 && d.game_count > 1 {
        chips.push(r.i18n.tv("rc.s.chip.games", &[("n", &num(d.game_count))]));
    }
    if chips.len() < 3 && total >= 3600 {
        chips.push(r.i18n.tv("rc.s.chip.days", &[("n", &num(d.days_played))]));
    }
    let tags = chips.into_iter().take(3).enumerate().map(|(i, text)| {
        slide(
            div().ml(px([0., 26., 10.][i] * u)).child(slab(pal::IVORY, pal::IVORY_BASE, 999., 4. * u, div().px(px(20. * u)).py(px(9. * u)).child(words(text, 18. * u, FontWeight::BOLD, c(pal::INK))))),
            t,
            land + b * (2. + i as f32),
            60. * u,
        )
    });
    frame(w, u)
        .items_center()
        .gap(px(44. * u))
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(18. * u))
                .child(rise(words(r.tr("rc.s.persona.kicker"), 24. * u, FontWeight::BOLD, c(pal::INK)), t, 0.1))
                .child(rise(card, t, land - 0.4)),
        )
        .child(div().flex_1().min_w_0().flex().flex_col().items_start().gap(px(16. * u)).children(tags))
        .into_any_element()
}

/// The player card's words and pictures, in the language shown: the same for the page and for the picture
/// (core/recap_card.rs).
fn card_spec(r: &Root, x: &Recap, d: &RecapData) -> RecapCard {
    let accounts = &d.accounts;
    let top = accounts.first();
    let solo = accounts.len() == 1;
    let all = (r.accounts().len()).max(d.account_count as usize);
    let (key, mark_name) = persona(d);
    let games = &d.games;
    let mut stats = Vec::new();
    if let Some(g) = games.first() {
        stats.push(RecapStat { value: r.i18n.tv("rc.hoursShort", &[("n", &num(hours(g.seconds)))]), label: g.name.clone() });
    }
    stats.push(RecapStat { value: num(d.days_played), label: r.tr("rc.s.stat.days") });
    if d.rejoins > 0 {
        stats.push(RecapStat { value: num(d.rejoins), label: r.tr("rc.s.stat.rejoins") });
    } else {
        stats.push(RecapStat { value: num(d.game_count), label: r.tr("rc.s.stat.games") });
    }
    RecapCard {
        brand: "BLOXKEEP".into(),
        title: format!("{}: {}", r.tr("rc.title"), month_title(d)),
        art: x.cover.clone().unwrap_or_else(|| games.first().and_then(|g| g.icon_url.clone()).unwrap_or_default()),
        face: top.map(|a| face_url(x, a)).unwrap_or_default(),
        name: top.and_then(|a| a.label.clone()).unwrap_or_default(),
        sub: if solo {
            r.i18n.tv("rc.intro.solo", &[("n", &num(d.days_played)), ("of", &num(d.days_in_month))])
        } else {
            r.i18n.tv("rc.s.squad.sub", &[("n", &num(accounts.len() as i64)), ("of", &num(all as i64))])
        },
        persona: r.tr(key),
        mark: mark_name.to_string(),
        big: r.i18n.tv("rc.game.hours", &[("n", &num(hours(d.total_seconds)))]),
        stats,
    }
}

/// About the size `text` (bold) takes to fit `room` at `size`, not under `least`: the app's font is about 0.6 of its size
/// a letter, figures and words alike.
fn shrink(text: &str, size: f32, room: f32, least: f32) -> f32 {
    shape::fit_size(size, text.chars().count() as f32 * size * 0.6, room, least)
}

/// The card drawn on the page at `k` of its picture's size (recap_shape): it flips up into place, the hours land, the
/// figures rise.
fn card_view(spec: &RecapCard, k: f32, t: f32, window: &Window, cx: &mut App) -> Div {
    use shape::*;
    let z = |v: f32| px(v * k);
    let at = |left: f32, top: f32| div().absolute().left(z(left)).top(z(top));
    let tx = |key: &str| match key {
        "brand" => spec.brand.clone(),
        "title" => spec.title.clone(),
        "art" => spec.art.clone(),
        "face" => spec.face.clone(),
        "name" => spec.name.clone(),
        "sub" => spec.sub.clone(),
        "persona" => spec.persona.clone(),
        "mark" => spec.mark.clone(),
        _ => spec.big.clone(),
    };
    let line = |size: f32| div().text_size(z(size)).line_height(z(size * LINE)).whitespace_nowrap();
    let art_url = tx("art");
    let art = images::pic_at(&art_url, inner() * k, ART_H * k, cx);
    let face = Some(tx("face")).filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(&u, FACE * k, cx));
    let land = 0.9;
    let (shown, pop) = shuffled(&tx("big"), t, land, 77);
    let stats: Vec<RecapStat> = spec.stats.clone();
    let body = div()
        .absolute()
        .left(z(RIM))
        .top(z(RIM))
        .w(z(CARD_W - 2. * RIM))
        .h(z(CARD_H - 2. * RIM))
        .rounded(z(BODY_R))
        .bg(c(BODY));
    div()
        .relative()
        .flex_none()
        .w(z(CARD_W))
        .h(z(CARD_H + DEPTH))
        .child(div().absolute().left_0().top(z(DEPTH)).w(z(CARD_W)).h(z(CARD_H)).rounded(z(FRAME_R)).bg(c(YELLOW_BASE)))
        .child(div().absolute().left_0().top_0().w(z(CARD_W)).h(z(CARD_H)).rounded(z(FRAME_R)).bg(c(YELLOW)))
        .child(body)
        .child(at(LOGO_X, LOGO_Y).child(img(crate::crisp::logo(LOGO * k, window)).size(z(LOGO))))
        .child(
            at(TITLE_X, TITLE_Y)
                .w(z(CARD_W - PAD - TITLE_X))
                .flex()
                .items_center()
                .gap(z(16.))
                .child(line(TITLE).flex_1().min_w_0().truncate().font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(tx("title")))
                .child(line(BRAND).flex_none().font_weight(FontWeight::BOLD).text_color(c(YELLOW)).child(tx("brand"))),
        )
        .child(at(PAD, ART_Y).w(z(inner())).h(z(ART_H)).rounded(z(ART_R)).overflow_hidden().bg(c(RAISED)).children(art.map(|p| img(p).size_full().object_fit(ObjectFit::Cover))))
        .child(
            at(FACE_X, FACE_Y)
                .opacity(part(t, 0.5, 0.3))
                .child(slab(IVORY, YELLOW_BASE, FACE_R * k, FACE_DEPTH * k, div().size(z(FACE)).rounded(z(FACE_R)).overflow_hidden().children(face.map(|p| img(p).size_full().object_fit(ObjectFit::Cover))))),
        )
        .child(at(NAME_X, NAME_Y).w(z(CARD_W - PAD - NAME_X)).child(line(NAME).truncate().font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(tx("name"))))
        .child(at(NAME_X, SUB_Y).w(z(CARD_W - PAD - NAME_X)).child(line(SUB).truncate().text_color(c(MUTED)).child(tx("sub"))))
        .child(
            at(PAD + 8., TYPE_Y)
                .w(z(inner() - 8.))
                .h(z(TYPE * LINE))
                .flex()
                .items_center()
                .gap(z(20.))
                .opacity(part(t, 0.7, 0.3))
                .child(mark(&tx("mark"), MARK * k, BODY))
                .child(line(TYPE).flex_1().min_w_0().truncate().font_weight(FontWeight::BOLD).text_color(c(YELLOW)).child(tx("persona"))),
        )
        .child(at(PAD - 6., BIG_Y).w(z(inner())).h(z(BIG * LINE)).flex().items_center().child(line(shrink(&tx("big"), BIG, inner(), 80.) * pop).truncate().font_weight(FontWeight::BOLD).font_features(tnum()).text_color(c(TEXT)).child(shown)))
        .children(stats.iter().take(3).enumerate().map(|(i, st)| {
            let (left, wd) = stat_box(i);
            at(left, STAT_Y).child(rise(
                div()
                    .w(z(wd))
                    .h(z(STAT_H))
                    .rounded(z(STAT_R))
                    .bg(c(RAISED))
                    .px(z(26.))
                    .pt(z(22.))
                    .flex()
                    .flex_col()
                    .gap(z(14.))
                    .child({
                        let value = st.value.clone();
                        let size = shrink(&value, STAT_VALUE, wd - 52., 30.);
                        div().h(z(STAT_VALUE * LINE)).flex().items_end().child(line(size).truncate().font_weight(FontWeight::BOLD).text_color(c(TEXT)).child(value))
                    })
                    .child(line(STAT_LABEL).truncate().text_color(c(MUTED)).child(st.label.clone())),
                t,
                land + 0.4 + i as f32 * 0.12,
            ))
        }))
}

// 12. The player card to keep: it flips up over the rays (a video made for it), Save, Copy and Watch again beside it.
fn share(r: &Root, d: &RecapData, t: f32, w: f32, h: f32, u: f32, window: &Window, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let spec = card_spec(r, x, d);
    let months = d.months.clone();
    let this = d.month.clone();
    let switch = div().flex().flex_wrap().gap(px(8.)).children(months.iter().filter(|m| m.done || m.key == this).map(|m| {
        let key = m.key.clone();
        let on = key == this;
        div()
            .id(SharedString::from(format!("rc-month-{key}")))
            .cursor_pointer()
            .px(px(12.))
            .py(px(6.))
            .rounded_full()
            .bg(c(if on { pal::FACE } else { pal::RAISED }))
            .text_size(px(T_M))
            .font_weight(FontWeight::BOLD)
            .text_color(c(if on { pal::INK } else { pal::TEXT2 }))
            .child(month_cap(m.month as i64))
            .on_click(cx.listener(move |r, _, window, cx| {
            cx.stop_propagation();
            if !on {
                open(r, Some(key.clone()), window, cx);
            }
        }))
    }));
    // (Roblox's own Replay of the year, beside the months.)
    let year = r.recap_home.replay.year;
    let switch = switch.when(year > 0, |el| {
        el.child(
            div()
                .id("rc-replay")
                .cursor_pointer()
                .px(px(12.))
                .py(px(6.))
                .rounded_full()
                .bg(c(pal::BLUE))
                .text_size(px(T_M))
                .font_weight(FontWeight::BOLD)
                .text_color(c(pal::INK))
                .child(format!("{} {year}", replay::NAME))
                .on_click(cx.listener(|r, _, window, cx| {
                    cx.stop_propagation();
                    replay::open(r, window, cx);
                })),
        )
    });
    let under = (months.len() > 1 || year > 0).then(|| div().pt(px(14.)).child(switch).into_any_element());
    share_page(r, x, &spec, under, t, w, h, u, window, cx)
}

/// The last page: the player card, what to do with it, and `under` it another month or account to tell of.
fn share_page(r: &Root, x: &Recap, spec: &RecapCard, under: Option<AnyElement>, t: f32, w: f32, h: f32, u: f32, window: &Window, cx: &mut Context<Root>) -> AnyElement {
    let side = 280. * u.min(1.2);
    let k = ((h - 78. - 30.) / (shape::CARD_H + shape::DEPTH)).min((w - 120. - side - 48.) / shape::CARD_W).clamp(0.2, 1.);
    let up = spring_soft(part(t, 0.1, 0.8));
    let card = card_view(spec, k, t, window, cx).top(px((1. - up) * 60.)).opacity(ease_out(part(t, 0.1, 0.35)));
    let busy = x.busy;
    let note = x.note.as_ref().filter(|n| n.2.elapsed() < Duration::from_secs(4)).map(|n| (n.0.clone(), n.1));
    let action = |id: &'static str, mark: &'static str, text: String, main: bool| {
        let inside = div()
            .h(px(50. * u.min(1.2)))
            .px(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .child(icon(mark, 18., c(if main { pal::INK } else { pal::TEXT })))
            .child({
                let size = shrink(&text, T_H * u.min(1.2), side - 68., 10.);
                div().min_w_0().truncate().text_size(px(size)).font_weight(FontWeight::BOLD).text_color(c(if main { pal::INK } else { pal::TEXT })).child(text)
            });
        hot(id).cursor_pointer().w_full().rounded(px(16.)).child(if main { slab(pal::FACE, pal::FACE_BASE, 16., 5., inside) } else { slab(pal::RAISED, pal::PANEL, 16., 5., inside) })
    };
    let buttons = div()
        .w(px(side))
        .flex()
        .flex_col()
        .gap(px(12.))
        .opacity(ease_out(part(t, 1.2, 0.4)))
        .child(action("rc-save", "download", r.tr("rc.s.save"), true).on_click(cx.listener(|r, _, _, cx| {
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
        .when(busy, |el| el.child(div().text_size(px(T_M)).text_color(c(pal::TEXT2)).child(r.tr("rc.making"))))
        .children(note.map(|(text, ok)| {
            slab(if ok { pal::GREEN } else { pal::RED }, if ok { 0x1f8a50 } else { 0xa3322b }, 999., 4., div().px(px(16.)).py(px(8.)).flex().items_center().gap(px(8.)).child(icon(if ok { "check" } else { "alert" }, 15., c(pal::INK))).child(div().text_size(px(T_L)).font_weight(FontWeight::BOLD).text_color(c(pal::INK)).child(text)))
        }))
        .children(under);
    div().size_full().pt(px(78.)).pb(px(30.)).flex().items_center().justify_center().gap(px(48.)).child(card).child(buttons).into_any_element()
}

/// The card as a picture: saved to a file the user picks, or put on the clipboard. The words are the page's, in the
/// language shown; the app draws it (core/recap_card.rs).
fn picture(r: &mut Root, copy: bool, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let Some(x) = r.recap.as_ref() else { return };
    let told = match (&x.replay, &x.data) {
        (Some(s), _) => replay::card_spec(r, s).map(|card| (card, format!("Bloxkeep-Replay-{}.png", s.data.year))),
        (None, Some(d)) => Some((card_spec(r, x, d), format!("Bloxkeep-Recap-{}.png", d.month))),
        _ => None,
    };
    let Some((card, file)) = told else { return };
    if x.busy {
        return;
    }
    let seq = x.seq;
    let words = RecapPictureAsk {
        card,
        file,
        copy,
        save_title: r.tr("rc.save"),
        filter: r.tr("rc.pngFile"),
    };
    if let Some(x) = r.recap.as_mut() {
        x.busy = true;
    }
    // (Nothing back: the save was called off.)
    let rx = link.typed::<Option<()>>(Cmd::RecapPicture(words));
    answer(rx, cx, move |r, got, cx| {
        let done_word = r.tr(if copy { "rc.copied" } else { "rc.saved" });
        let fail_word = r.tr("rc.pictureFailed");
        let Some(x) = r.recap.as_mut().filter(|x| x.seq == seq) else { return };
        x.busy = false;
        x.note = match got {
            Ok(Ok(None)) => None,
            Ok(Ok(Some(()))) => Some((done_word, true, Instant::now())),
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

// ───────────────────────────── at a month's start ─────────────────────────────

/// Last month's Recap offered at the top of Home in a month's first week, till it's watched or put away: the Recap's
/// yellow with its blocks, the month, how many accounts played and their hours, Watch and a close mark.
struct Banner {
    month: String,
    number: i64,
    accounts: i64,
    hours: i64,
    /// The accounts' busts (Roblox's addresses), on tiles at its right.
    faces: Vec<String>,
    /// Put away: it goes, with what it says still on it.
    away: bool,
}

/// How far in a banner is, and where it is going (0 or 1).
#[derive(Clone, Copy, Default)]
struct Slide {
    from: f32,
    to: f32,
    at: Option<Instant>,
}

impl Slide {
    fn now(self) -> f32 {
        let k = self.at.map_or(1., |at| (at.elapsed().as_secs_f32() * 1000. / BANNER_MS).min(1.));
        self.from + (self.to - self.from) * bezier(0.3, 0., 0.1, 1., k)
    }
    fn moving(self) -> bool {
        self.at.is_some_and(|at| at.elapsed().as_secs_f32() * 1000. < BANNER_MS)
    }
}

/// How long a banner takes to come and to go.
const BANNER_MS: f32 = 420.;

/// The banners on Home, kept in Root (`Root::recap_home`).
#[derive(Default)]
pub struct Data {
    /// How far in the Replay's banner and the Recap's are.
    slides: [Cell<Slide>; 2],
    /// Asked once a run whether last month's Recap is to be offered.
    asked: bool,
    banner: Option<Banner>,
    /// Roblox's Replay: its banner, and whether there is one to offer.
    pub replay: replay::Offer,
}

/// The month a Recap was last watched or put away ("2026-11"): its banner isn't offered again. (Named anew with the
/// Recap told as the video tells it: a month put away on the old pages is offered once more.)
const DONE_PREF: &str = "recapSeen";

/// The first week of a month, once a run: when last month had play and its banner wasn't closed, its banner on Home.
/// Watching the Recap (from the banner or from Statistics) leaves the banner be: only its close puts it away.
pub fn announce(r: &mut Root, cx: &mut Context<Root>) {
    replay::announce(r, cx);
    if r.recap_home.asked || r.locked() || !r.has_state() {
        return;
    }
    let Some(link) = r.link.clone() else { return };
    r.recap_home.asked = true;
    let (y, m, d) = {
        let secs = crate::time::now_secs() + crate::time::utc_offset_secs();
        crate::time::civil(secs.div_euclid(86_400))
    };
    let shot = cfg!(feature = "shot") && std::env::var("BLOXKEEP_SHOT_BANNER").is_ok();
    // (December 2026, the month this Recap came: November's banner stays the whole month, before the year is out.)
    let launch = (y, m) == (2026, 12);
    if d > 7 && !shot && !launch {
        return;
    }
    let (ly, lm) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
    let key = format!("{ly:04}-{lm:02}");
    if crate::prefs::get(DONE_PREF).and_then(|v| v.as_str().map(str::to_string)).as_deref() == Some(key.as_str()) && !shot {
        return;
    }
    let rx = link.typed::<RecapData>(Cmd::Recap { month: Some(key.to_string()) });
    answer(rx, cx, move |r, got, cx| {
        let Ok(Ok(v)) = got else { return };
        if v.month != key || !v.done || empty(&v) {
            return;
        }
        {
            r.recap_home.banner = Some(Banner {
                month: key.clone(),
                number: lm as i64,
                accounts: v.account_count,
                hours: hours(v.total_seconds),
                faces: Vec::new(),
                away: false,
            })
        };
        cx.notify();
        let users: Vec<i64> = v.accounts.iter().filter_map(|a| a.user_id).filter(|u| *u > 0).take(4).collect();
        if users.is_empty() {
            return;
        }
        let rx = crate::roblox::run(move || {
            let got = crate::roblox::busts(&users);
            Some(users.iter().filter_map(|u| got.get(u).cloned()).collect::<Vec<String>>())
        });
        answer(rx, cx, move |r, got, cx| {
            let Some(urls) = got.ok().flatten() else { return };
            {
                if let Some(banner) = r.recap_home.banner.as_mut().filter(|x| x.month == key) {
                    banner.faces = urls;
                }
            };
            cx.notify();
        });
    });
}

/// Puts the banner away for good (its month's Recap watched, or closed).
fn banner_done(d: &mut Data, month: &str) {
    crate::prefs::set(DONE_PREF, json!(month));
    {
        if let Some(b) = d.banner.as_mut().filter(|x| x.month == month) {
            b.away = true;
        }
    };
}

/// Between two banners on one row.
const BANNER_GAP: f32 = 14.;

/// The banners on Home in a row `w` wide: Roblox's Replay and the month's Recap, side by side while both are out, the
/// whole row for one alone. One that is put away closes and the other widens into its place.
pub fn home_banners(r: &Root, w: f32, window: &mut Window, cx: &mut Context<Root>) -> Option<AnyElement> {
    let month = r.recap_home.banner.as_ref().filter(|_| !r.locked()).map(|x| {
        let look = BannerLook {
            ground: pal::FACE,
            kicker: r.tr("rc.title").to_uppercase(),
            title: r.i18n.tv("rc.ready", &[("month", &month_cap(x.number))]),
            // (Each figure with its own word after it, "7 accounts, 197 hours": "Accounts that played: 7, 197 hours"
            // read as the one number 7,197.)
            line: format!("{}, {}", r.i18n.tn("gs.accountsN", x.accounts, &[]), r.i18n.tn("rc.game.hours", x.hours, &[])),
            faces: x.faces.clone(),
        };
        (look, !x.away)
    });
    let looks = [replay::banner(r), month];
    // How far in each is. (One there is nothing of any more is gone at once: the vault was locked.)
    let mut moving = false;
    let k: [f32; 2] = std::array::from_fn(|i| {
        let slide = &r.recap_home.slides[i];
        let Some((_, here)) = &looks[i] else {
            slide.set(Slide::default());
            return 0.;
        };
        let to = *here as u8 as f32;
        let mut s = slide.get();
        if s.to != to {
            s = if motion_allowed() { Slide { from: s.now(), to, at: Some(Instant::now()) } } else { Slide { from: to, to, at: None } };
            slide.set(s);
        }
        moving |= s.moving();
        s.now()
    });
    if moving {
        window.request_animation_frame();
    }
    let most = k[0].max(k[1]);
    if most <= 0.001 && !moving {
        return None;
    }
    let sum = (k[0] + k[1]).max(0.001);
    let gap = BANNER_GAP * k[0].min(k[1]);
    let half = (w - BANNER_GAP) / 2.;
    // How much of the row each has, and how wide it is laid out: one that is closing keeps the width it had.
    let room = k.map(|k| (w - gap) * k / sum);
    let laid = room.map(|v| v.max(half));
    let opened = laid.map(|v| banner_opened(v, half, w));
    let tall = mix(BANNER_NARROW, BANNER_WIDE, opened[0].max(opened[1]));
    let mut row = div().w(px(w)).h(px(tall * most)).mb(px(-SECTION_GAP * (1. - most))).flex_none().relative().overflow_hidden();
    let mut left = 0.;
    for (i, look) in looks.into_iter().enumerate() {
        let Some((look, _)) = look.filter(|_| k[i] > 0.001) else { continue };
        let ground = look.ground;
        let el = banner_view(r, look, i == 0, (laid[i], tall, opened[i]), half, w, window, cx);
        // (Beside another it closes sideways, towards its own end of the row. The ground is this part's, so its corners
        // stay round at every width.)
        let shown = div().absolute().top_0().left(px(left)).w(px(room[i])).h(px(tall)).rounded(px(R_PANEL)).overflow_hidden().bg(c(ground)).opacity(k[i]);
        row = row.child(shown.child(if i == 0 { div().absolute().top_0().left_0().child(el) } else { div().absolute().top_0().right_0().child(el) }));
        left += room[i] + gap;
    }
    Some(row.into_any_element())
}

/// A banner's height with its button under its words, and with it beside them.
const BANNER_NARROW: f32 = 168.;
const BANNER_WIDE: f32 = 148.;

/// How far a banner `w` wide is from the narrow layout (0) to the wide one (1): one of the two at rest, and between
/// them only while it widens from half the row to all of it.
fn banner_opened(w: f32, half: f32, full: f32) -> f32 {
    const WIDE: f32 = 640.;
    if half >= WIDE {
        1.
    } else if full < WIDE {
        0.
    } else {
        let k = part(w, half, (full - half).max(1.));
        k * k * (3. - 2. * k)
    }
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// A banner's colour, words and the accounts on it.
struct BannerLook {
    ground: u32,
    kicker: String,
    title: String,
    line: String,
    faces: Vec<String>,
}

/// A banner on Home (the Replay's, or the month's Recap's): its words, the accounts' faces, Watch and a close mark, laid
/// out `w` wide and `tall` high, `q` of the way from the narrow layout to the wide one.
#[allow(clippy::too_many_arguments)]
fn banner_view(r: &Root, look: BannerLook, replay: bool, (w, tall, q): (f32, f32, f32), half: f32, full: f32, window: &Window, cx: &mut Context<Root>) -> AnyElement {
    let ground = look.ground;
    const IN: f32 = 28.;
    let label = r.tr("rc.readyOpen");
    // (Its mark, its words and the room round them.)
    let button = 20. + 16. + 8. + wide(&label, T_L, FontWeight::BOLD, window).ceil() + 1. + 20.;
    let [id, watch_id, shut_id] = if replay { ["home-replay", "home-replay-watch", "home-replay-close"] } else { ["home-recap", "home-recap-watch", "home-recap-close"] };
    let watch = hot(watch_id)
        .cursor_pointer()
        .w(px(button))
        .h(px(H_XL))
        .px(px(20.))
        .rounded(px(R_M))
        .flex()
        .items_center()
        .gap(px(8.))
        .tones(c(pal::INK), c(0x2a2410))
        .text_color(c(ground))
        .child(icon("play", 16., c(ground)))
        .child(div().text_size(px(T_L)).font_weight(FontWeight::BOLD).whitespace_nowrap().child(label))
        .on_click(cx.listener(move |r, _, window, cx| {
            if replay {
                return replay::open(r, window, cx);
            }
            if let Some(month) = r.recap_home.banner.as_ref().map(|b| b.month.clone()) {
                open(r, Some(month), window, cx);
            }
        }));
    let shut = hot(shut_id)
        .cursor_pointer()
        .size(px(H_M))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .tones(black(0.), black(0.1))
        .child(icon("x", 16., ca(pal::INK, 0.8)))
        .tooltip({
            let tip = r.tr("common.close");
            move |_, cx| cx.new(|_| Tip(SharedString::from(tip.clone()))).into()
        })
        .on_click(cx.listener(move |r, _, _, cx| {
            if replay {
                replay::banner_done(r);
            } else if let Some(month) = r.recap_home.banner.as_ref().map(|b| b.month.clone()) {
                banner_done(&mut r.recap_home, &month);
            }
            cx.notify();
        }));
    // The accounts that played, their faces on light tiles, a little turned: beside Watch in the wide layout, across
    // from it in the narrow one. (Going from one to the other the first set goes, then the other comes.)
    let squad = |n: usize, tile: f32, over: f32, cx: &mut Context<Root>| {
        let at = [4., -6., 6., -2.].map(|v| v * tile / 66.);
        let faces: Vec<Div> = look
            .faces
            .iter()
            .take(n)
            .enumerate()
            .map(|(i, u)| div().ml(px(if i == 0 { 0. } else { -over })).relative().top(px(at[i % 4])).child(slab(pal::IVORY, pal::IVORY_BASE, tile * 0.24, 4., face_tile(u, tile, tile * 0.24, pal::IVORY, cx))))
            .collect();
        let n = faces.len() as f32;
        (div().flex().items_center().children(faces), if n > 0. { n * tile - (n - 1.) * over } else { 0. })
    };
    let (many, few) = (if full >= 900. { 4 } else if full >= 760. { 2 } else { 0 }, if half >= 380. { 4 } else { 0 });
    // The wide layout's places, in a banner as wide as it will be at rest there.
    let rest = if half >= 640. { w } else { full };
    let (big_squad, big_w) = squad(many, 66., 12., cx);
    let (small_squad, small_w) = squad(if q < 1. { few } else { 0 }, 40., 8., cx);
    // Words: as large as fit on a line in the narrow layout, large in the wide one.
    let narrow_room = w - IN - 56.;
    let small = [T_FIG, T_GROUP, T_SEC].into_iter().find(|s| wide(&look.title, *s, FontWeight::BOLD, window) <= half - IN - 56.).unwrap_or(T_SEC);
    let wide_room = rest - IN - 24. - if big_w > 0. { big_w + 24. } else { 0. } - button - 56.;
    let large = [T_TITLE, 26., T_FIG].into_iter().find(|s| wide(&look.title, *s, FontWeight::BOLD, window) <= wide_room).unwrap_or(T_FIG);
    let size = mix(small, large, q);
    let title_h = mix(30., 36., q);
    let words_h = 18. + 4. + title_h + 4. + 20.;
    let words = div()
        .absolute()
        .left(px(IN))
        .top(px((tall - mix(H_XL + 14., 0., q) - words_h) / 2.))
        .w(px(mix(narrow_room, wide_room.min(narrow_room), q).max(60.)))
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(div().truncate().text_size(px(T_M)).line_height(px(18.)).font_weight(FontWeight::BOLD).text_color(ca(pal::INK, 0.7)).child(look.kicker.clone()))
        .child(div().truncate().text_size(px(size)).line_height(px(title_h)).font_weight(FontWeight::BOLD).text_color(c(pal::INK)).child(look.title.clone()))
        .child(div().truncate().text_size(px(T_L)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).font_features(tnum()).text_color(ca(pal::INK, 0.72)).child(look.line.clone()));
    // (Watch goes along under the words first, then up beside them.)
    let across = ease_out(part(q, 0., 0.7));
    let up = part(q, 0.5, 0.5);
    let under = (tall - H_XL - 14. - words_h) / 2. + words_h + 14.;
    let watch = div().absolute().left(px(mix(IN, w - 56. - button, across))).top(px(mix(under, (tall - H_XL) / 2., up * up * (3. - 2. * up)))).child(watch);
    // (The small faces go before Watch gets to them, the large ones come once the title is clear of their place.)
    let small_seen = 1. - part(q, 0., 0.12);
    let clear = IN + wide(&look.title, size, FontWeight::BOLD, window) + 20. + big_w + 24. + button + 56.;
    let big_seen = part(w, clear, 60.).max(part(q, 0.9, 0.1)) * part(q, 0.5, 0.1);
    // Blocks as the video draws them, at the banner's edges and clear of its words and buttons.
    let [first, second, third] = blocks_on(ground);
    let blocks = [(0.38, -18., 30., first), (0.965, 104., 26., second), (mix(0.6, 0.3, q), tall - mix(12., 22., q), 22., third)];
    div()
        .id(id)
        .w(px(w))
        .h(px(tall))
        .flex_none()
        .relative()
        .rounded(px(R_PANEL))
        .overflow_hidden()
        .children(blocks.into_iter().map(|(x, y, side, (face, base))| div().absolute().left(px(w * x)).top(px(y)).opacity(0.85).child(slab(face, base, side * 0.22, side * 0.14, div().size(px(side))))))
        .child(words)
        .when(small_w > 0. && small_seen > 0., |d| d.child(div().absolute().right(px(IN + 8.)).top(px(under)).opacity(small_seen).child(small_squad)))
        .when(big_w > 0. && big_seen > 0., |d| d.child(div().absolute().right(px(56. + button + 24.)).top(px((tall - 70.) / 2.)).opacity(big_seen).child(big_squad)))
        .child(watch)
        .child(div().absolute().top(px(10.)).right(px(10.)).child(shut))
        .into_any_element()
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
