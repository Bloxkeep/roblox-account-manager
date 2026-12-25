// Roblox's own yearly Replay, told the Recap's way (its pages, colours, song and player card): what Roblox counted for
// an account over the year (bk_base::replay), and, with several accounts, what stands out among all of them first. The
// words are Bloxkeep's, in the app's language; only a game's kind, the play style and slides of a kind not known here
// are written as Roblox wrote them.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bk_base::replay::{ReplayGame, ReplaySlide, ReplayStory};
use bk_base::reply::{ReplayAccount, ReplayData};

use super::*;

/// Roblox's name for it, the same in every language.
pub(super) const NAME: &str = "Roblox Replay";
/// The accounts offered at once on the last page.
const FACES: usize = 10;
/// A face's tile: seen on the dark pages and on the light ones.
const TILE: u32 = 0xe6e2d8;

/// The Replays shown and the account told of.
#[derive(Default)]
pub(super) struct State {
    pub data: ReplayData,
    /// The account told of (of `data.accounts`).
    pub who: usize,
    /// The first of the accounts offered on the last page.
    from: usize,
    /// Games' icons and the most played ones' wide pictures (by universe), and people's busts (by user).
    icons: HashMap<i64, String>,
    covers: HashMap<i64, String>,
    busts: HashMap<i64, String>,
    /// Whole bodies, for the account told of.
    bodies: HashMap<i64, String>,
    /// Where the head and the feet are in it (shares of its height).
    body_ends: HashMap<i64, (f32, f32)>,
    /// The play style's stage, by asset id.
    stage: HashMap<i64, String>,
    /// The colour of a style's picture of light and floor, by asset id.
    tones: HashMap<i64, u32>,
    solid: Solid,
    /// What was asked for already.
    asked: HashSet<(u8, i64)>,
}

impl State {
    pub fn has(&self) -> bool {
        !self.data.accounts.is_empty()
    }
    fn account(&self) -> Option<&ReplayAccount> {
        self.data.accounts.get(self.who)
    }
    /// The colour of the play style Roblox gave the account told of (each style's pictures have their own), and its
    /// darker edge's. The blocks' blue until the picture is here, or without one.
    pub(super) fn paint(&self) -> (u32, u32) {
        self.account().and_then(|a| self.tones.get(&a.story.stage.back)).map_or((pal::BLUE, pal::BLUE_BASE), |t| ground_of(*t))
    }
    fn icon(&self, g: &ReplayGame) -> String {
        self.icons.get(&g.universe_id).cloned().unwrap_or_default()
    }
    fn face(&self, a: &ReplayAccount) -> String {
        self.busts.get(&a.user_id).cloned().or_else(|| a.avatar_url.clone()).unwrap_or_default()
    }
}

/// The pages: all the accounts together where there are several, then what Roblox told of the account.
pub(super) fn pages_of(s: &State) -> Vec<Page> {
    let mut v = vec![Page::Intro];
    if s.data.accounts.len() > 1 {
        v.push(Page::Together);
    }
    if let Some(a) = s.account() {
        let st = &a.story;
        if !st.joined.is_empty() || !st.joined_words.is_empty() {
            v.push(Page::Joined);
        }
        if st.games_played > 0 {
            v.push(Page::Played);
        }
        if !st.genre.is_empty() {
            v.push(Page::Genre);
        }
        if !st.top.is_empty() {
            v.push(Page::TopGame);
        }
        if st.top.len() > 1 {
            v.push(Page::TopFive);
        }
        v.extend(st.more.iter().map(|_| Page::Told));
        if !st.style.is_empty() {
            v.push(Page::Style);
        }
    }
    v.push(Page::Share);
    v
}

// ───────────────────────────── opening, and the figures ─────────────────────────────

/// Opens the Replay over the app.
pub fn open(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if super::begin(r, None, window, cx).is_none() {
        return;
    }
    if let Some(x) = r.recap.as_mut() {
        x.replay = Some(State::default());
    }
    ask(r, cx);
}

/// Asks the core for the Replays; again while Roblox is still being asked for some account.
fn ask(r: &mut Root, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let Some(seq) = r.recap.as_ref().map(|x| x.seq) else { return };
    let rx = link.typed::<ReplayData>(Cmd::Replay);
    answer(rx, cx, move |r, got, cx| {
        let Some(x) = r.recap.as_mut().filter(|x| x.seq == seq) else { return };
        let Some(s) = x.replay.as_mut() else { return };
        let Ok(Ok(data)) = got else {
            // (An answer missed while the story is on: it goes on with what it has.)
            x.failed = !s.has();
            cx.notify();
            return;
        };
        let asking = data.asking;
        take(s, data);
        if x.ready {
            // (More accounts came in: the pages after the first stay where they are, counted from the end.)
            let (old, at) = (x.pages.len(), x.page);
            x.pages = pages_of(s);
            if at > 0 {
                x.page = (x.pages.len() + at).saturating_sub(old).min(x.pages.len() - 1);
            }
            if x.pages.len() != old {
                x.left = None;
            }
        } else if s.has() {
            super::play(x);
            x.entered = Instant::now();
        }
        pictures(r, seq, cx);
        want_solid(r, seq, cx);
        cx.notify();
        if asking {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(1500)).await;
                let _ = this.update(cx, |r, cx| {
                    if r.recap.as_ref().is_some_and(|x| x.seq == seq) {
                        ask(r, cx);
                    }
                });
            })
            .detach();
        }
    });
}

/// New figures in, the same account still told of; the first time the main account, else the one with most games.
fn take(s: &mut State, data: ReplayData) {
    let id = s.account().map(|a| a.id);
    s.data = data;
    let list = &s.data.accounts;
    s.who = id.and_then(|id| list.iter().position(|a| a.id == id)).unwrap_or_else(|| first_told(list));
}

/// The account told of first: the one that played the most games, the earlier of two.
fn first_told(list: &[ReplayAccount]) -> usize {
    list.iter().enumerate().max_by_key(|(i, a)| (a.story.games_played, std::cmp::Reverse(*i))).map_or(0, |(i, _)| i)
}

/// The stages' pictures (blocking). In a shot, BLOXKEEP_SHOT_STAGE names a folder with them (`<id>.png`): another
/// style's.
fn stage_pictures(ids: &[i64]) -> HashMap<i64, String> {
    if cfg!(feature = "shot") && let Ok(dir) = std::env::var("BLOXKEEP_SHOT_STAGE") {
        return ids.iter().map(|id| (*id, format!("{dir}/{id}.png"))).collect();
    }
    crate::roblox::wide_pictures(ids)
}

/// The colour of a style's picture `back` (asset ids; blocking).
fn style_tone(back: i64) -> Option<u32> {
    let url = stage_pictures(&[back]).remove(&back)?;
    images::fetch_bytes(&url)?.1
}

/// The pictures the pages show, asked for once each.
fn pictures(r: &mut Root, seq: u64, cx: &mut Context<Root>) {
    let Some(s) = r.recap.as_mut().filter(|x| x.seq == seq).and_then(|x| x.replay.as_mut()) else { return };
    let (mut icons, mut covers, mut busts) = (Vec::new(), Vec::new(), Vec::new());
    if let Some(a) = s.account() {
        let st = &a.story;
        icons.extend(st.top.iter().chain(&st.played).chain(st.more.iter().flat_map(|m| &m.games)).map(|g| g.universe_id));
        covers.extend(st.top.first().map(|g| g.universe_id));
        busts.push(a.user_id);
        busts.extend(st.more.iter().flat_map(|m| m.users.iter().take(5).copied()));
    }
    let stage: Vec<i64> = s.account().map(|a| a.story.stage).map(|g| vec![g.back, g.platform, g.frame]).unwrap_or_default();
    let bodies: Vec<i64> = s.account().filter(|a| !a.story.style.is_empty()).map(|a| a.user_id).into_iter().collect();
    let all = &s.data.accounts;
    icons.extend(shared(all).map(|(g, _)| g.universe_id));
    busts.extend(oldest(all).map(|a| a.user_id));
    busts.extend(all.iter().skip(s.from).take(FACES).map(|a| a.user_id));
    busts.extend(all.iter().take(4).map(|a| a.user_id));
    busts.extend(skyline(all, 8).iter().map(|a| a.user_id));
    for (kind, ids) in [(0u8, icons), (1, covers), (2, busts), (3, bodies), (4, stage)] {
        let ids: Vec<i64> = ids.into_iter().filter(|u| *u > 0 && s.asked.insert((kind, *u))).collect();
        if ids.is_empty() {
            continue;
        }
        let rx = crate::roblox::run(move || {
            Some(match kind {
                0 => crate::roblox::icons(&ids),
                1 => crate::roblox::covers(&ids, "768x432"),
                2 => crate::roblox::busts(&ids),
                3 => crate::roblox::bodies_large(&ids),
                _ => stage_pictures(&ids),
            })
        });
        answer(rx, cx, move |r, got, cx| {
            let Some(got) = got.ok().flatten() else { return };
            let Some(s) = r.recap.as_mut().filter(|x| x.seq == seq).and_then(|x| x.replay.as_mut()) else { return };
            match kind {
                0 => s.icons.extend(got),
                1 => s.covers.extend(got),
                2 => s.busts.extend(got),
                3 => {
                    for (user, url) in got {
                        s.bodies.insert(user, url.clone());
                        let rx = crate::roblox::run(move || {
                            images::figure_box_at(&url).map(|(_, head, _, feet)| (head, feet))
                        });
                        answer(rx, cx, move |r, got, _| {
                            if let (Some(s), Some(at)) = (r.recap.as_mut().filter(|x| x.seq == seq).and_then(|x| x.replay.as_mut()), got.ok().flatten()) {
                                s.body_ends.insert(user, at);
                            }
                        });
                    }
                }
                _ => {
                    for (id, url) in got.iter().filter(|g| s.data.accounts.iter().any(|a| a.story.stage.back == *g.0)) {
                        let (id, url) = (*id, url.clone());
                        let rx = crate::roblox::run(move || images::fetch_bytes(&url)?.1);
                        answer(rx, cx, move |r, got, cx| {
                            if let (Some(s), Some(tone)) = (r.recap.as_mut().filter(|x| x.seq == seq).and_then(|x| x.replay.as_mut()), got.ok().flatten()) {
                                s.tones.insert(id, tone);
                                cx.notify();
                            }
                        });
                    }
                    s.stage.extend(got);
                }
            }
            cx.notify();
        });
    }
}

/// Tells of another account, from its first page.
fn tell(r: &mut Root, who: usize, cx: &mut Context<Root>) {
    let Some(x) = r.recap.as_mut() else { return };
    let Some(s) = x.replay.as_mut().filter(|s| who < s.data.accounts.len()) else { return };
    s.who = who;
    x.pages = pages_of(s);
    x.page = 1 + x.pages.contains(&Page::Together) as usize;
    x.page = x.page.min(x.pages.len() - 1);
    x.left = None;
    x.note = None;
    x.entered = Instant::now();
    let now = x.entered;
    sync(x, now);
    let seq = x.seq;
    pictures(r, seq, cx);
    want_solid(r, seq, cx);
    cx.notify();
}

// ───────────────────────────── what stands out among the accounts ─────────────────────────────

fn oldest(all: &[ReplayAccount]) -> Option<&ReplayAccount> {
    all.iter().filter(|a| !a.story.joined.is_empty()).min_by(|a, b| a.story.joined.cmp(&b.story.joined))
}

/// The game played most by the most accounts (two at least), and by how many.
fn shared(all: &[ReplayAccount]) -> Option<(&ReplayGame, usize)> {
    let mut count: Vec<(&ReplayGame, usize)> = Vec::new();
    for g in all.iter().filter_map(|a| a.story.top.first()) {
        match count.iter_mut().find(|c| c.0.universe_id == g.universe_id) {
            Some(c) => c.1 += 1,
            None => count.push((g, 1)),
        }
    }
    count.into_iter().rev().max_by_key(|c| c.1).filter(|c| c.1 > 1)
}

/// "2026-10-11" as (year, month, day).
fn day(joined: &str) -> Option<(i64, i64, i64)> {
    let mut p = joined.split('-').map(|n| n.parse::<i64>().ok());
    Some((p.next()??, p.next()??, p.next()??))
}

/// Whole years, and the days, between a day and `today` (days since 1970).
fn age(joined: (i64, i64, i64), today: i64) -> (i64, i64) {
    let (y, m, d) = crate::time::civil(today);
    let years = y - joined.0 - ((m, d) < (joined.1, joined.2)) as i64;
    (years.max(0), (today - crate::time::days_from_civil(joined.0, joined.1, joined.2)).max(0))
}

/// How long the account has been on Roblox, in words; None on its first day.
fn age_words(r: &Root, joined: &str) -> Option<String> {
    let today = (crate::time::now_secs() + crate::time::utc_offset_secs()).div_euclid(86_400);
    let (years, days) = age(day(joined)?, today);
    if years > 0 {
        Some(r.i18n.tn("rp.joined.years", years, &[]))
    } else {
        (days > 0).then(|| r.i18n.tn("rp.joined.days", days, &[]))
    }
}

// ───────────────────────────── the pages ─────────────────────────────

pub(super) fn page_of(r: &Root, page: usize, t: f32, w: f32, h: f32, window: &Window, cx: &mut Context<Root>) -> AnyElement {
    let x = r.recap.as_ref().expect("shown");
    let u = unit(w, h);
    let s = x.replay.as_ref().expect("a Replay");
    let Some(a) = s.account() else { return div().into_any_element() };
    let st = &a.story;
    match kind(x, page) {
        Page::Together => together(r, x, s, t, w, h, u, cx),
        Page::Joined => joined(r, x, s, a, t, w, h, u, cx),
        Page::Played => played(r, x, s, a, t, w, u, cx),
        Page::Genre => genre(r, x, s, a, t, w, h, u, cx),
        Page::TopGame => top_game(r, x, s, a, t, w, h, u, cx),
        Page::TopFive => top_five(r, x, s, a, t, w, h, u, cx),
        Page::Told => {
            // (Which of them: the pages of this kind before it.)
            let nth = x.pages[..page.min(x.pages.len())].iter().filter(|p| **p == Page::Told).count();
            st.more.get(nth).map_or_else(|| div().into_any_element(), |m| told(x, s, a, m, t, w, u, cx))
        }
        Page::Style => style(r, x, s, a, t, w, h, u, window, cx),
        Page::Share => share(r, x, s, t, w, h, u, window, cx),
        _ => intro(r, s, t, u, w, cx),
    }
}

/// Whose page it is: the account's face and name on a tag.
fn who(s: &State, a: &ReplayAccount, ink: u32, u: f32, cx: &mut App) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(10. * u))
        .max_w_full()
        .child(face_tile(&s.face(a), 38. * u, 10. * u, TILE, cx))
        .child(words(a.label.clone(), 20. * u, FontWeight::BOLD, c(ink)).min_w_0().truncate())
}

/// The account's bust by itself (Roblox's picture has no ground), standing on whatever is under it.
fn bust(url: &str, size: f32, cx: &mut App) -> Div {
    let pic = Some(url).filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(u, size, cx));
    div().size(px(size)).flex_none().children(pic.map(|p| img(p).size_full().object_fit(ObjectFit::Cover)))
}

/// The account's character on a card of `ground`, where a page has no figure of Roblox's to draw beside its words.
fn portrait(url: &str, size: f32, ground: u32, base: u32, u: f32, cx: &mut App) -> Div {
    slab(ground, base, 30. * u, 10. * u, div().size(px(size)).rounded(px(30. * u)).overflow_hidden().flex().items_end().justify_center().child(bust(url, size * 0.92, cx)))
}

/// The digits in bricks, three wide and five high, from the top row down.
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// How wide and high a number laid in bricks `side` across is.
fn laid_size(text: &str, side: f32) -> (f32, f32) {
    ((text.len() * 4 - 1) as f32 * side, 5. * side)
}

/// A number laid in bricks that fall in from above, each column from its foot up, from `at` on; once laid, a wave runs
/// through it on every second bar. Each digit takes the next of `colours`.
fn laid(text: &str, side: f32, t: f32, at: f32, colours: &[(u32, u32)]) -> Div {
    let (w, h) = laid_size(text, side);
    let mut bricks: Vec<Div> = Vec::new();
    for (d, n) in text.chars().filter_map(|c| c.to_digit(10)).enumerate() {
        let (face, base) = colours[d % colours.len()];
        // (From the foot up: a brick above lies over the darker edge of the one under it.)
        for row in (0..5usize).rev() {
            for col in 0..3usize {
                if DIGITS[n as usize][row] & (0b100 >> col) == 0 {
                    continue;
                }
                let x = (d * 4 + col) as f32;
                let start = at + d as f32 * 0.16 + (4 - row) as f32 * 0.09 + ((col * 7 + row * 3) % 5) as f32 * 0.025;
                let fall = part(t, start, 0.42);
                // Falls as things do, faster and faster, and hops once off what it lands on.
                let up = if fall < 0.72 { (1. - (fall / 0.72).powi(2)) * 420. } else { let k = (fall - 0.72) / 0.28; 4. * k * (1. - k) * side * 0.22 };
                let wave = (t - at - 1.6).max(0.) / (beat() * 8.);
                let wave = if wave > 0. { part(wave.fract() * beat() * 8., x * 0.035, 0.3) } else { 0. };
                let up = up + 4. * wave * (1. - wave) * side * 0.35;
                bricks.push(
                    div()
                        .absolute()
                        .left(px(x * side))
                        .top(px(row as f32 * side - up))
                        .opacity(if fall > 0. { 1. } else { 0. })
                        .child(slab(face, base, side * 0.2, side * 0.14, div().size(px(side * 0.94)))),
                );
            }
        }
    }
    div().relative().flex_none().w(px(w)).h(px(h + side * 0.1)).children(bricks)
}

/// Little bricks thrown out from a point at `at`, falling back and gone within a second and a half.
fn burst(t: f32, at: f32, x: f32, y: f32, u: f32) -> Vec<Div> {
    let p = t - at;
    if !(0. ..1.5).contains(&p) {
        return Vec::new();
    }
    const COLOURS: [u32; 5] = [pal::RED, pal::GREEN, pal::BLUE, pal::IVORY, pal::FACE];
    (0..26)
        .map(|i| {
            // (Spread evenly round the upper half, each its own speed: the same every time.)
            let a = std::f32::consts::PI * (0.06 + 0.88 * (i as f32 + 0.5) / 26.);
            let v = (330. + ((i * 53) % 7) as f32 * 62.) * u;
            let side = (7. + ((i * 31) % 4) as f32 * 3.) * u;
            div()
                .absolute()
                .left(px(x + a.cos() * v * p - side / 2.))
                .top(px(y - a.sin() * v * p + 620. * u * p * p - side / 2.))
                .size(px(side))
                .rounded(px(side * 0.25))
                .bg(c(COLOURS[i % COLOURS.len()]))
                .opacity(1. - part(p, 1., 0.5))
        })
        .collect()
}

// The year laid in bricks, the accounts' characters looking over it.
fn intro(r: &Root, s: &State, t: f32, u: f32, w: f32, cx: &mut Context<Root>) -> AnyElement {
    const FOUR: [(u32, u32); 4] = [(pal::FACE, pal::FACE_BASE), (pal::BLUE, pal::BLUE_BASE), (pal::GREEN, 0x1f8a50), (pal::RED, 0xa3322b)];
    let year = s.data.year.to_string();
    let side = (44. * u).min(w * 0.76 / 15.);
    let (lw, lh) = laid_size(&year, side);
    // The one told of alone in the middle; with others, one over each digit, the one told of first.
    let mut who: Vec<&ReplayAccount> = s.account().into_iter().collect();
    who.extend(s.data.accounts.iter().enumerate().filter(|(i, _)| *i != s.who).map(|(_, a)| a).take(3));
    let face = side * 3.;
    let step = lw / who.len() as f32;
    let faces: Vec<Div> = who
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let k = spring_soft(part(t, 1.5 + i as f32 * beat() * 2., 0.5));
            let nod = ((t * 2.1 + i as f32 * 1.7).sin() * 0.5 + 0.5) * 5. * u;
            // (Digits stand four bricks apart, the last without its gap.)
            let mid = if who.len() == 4 { (i as f32 * 4. + 1.5) * side } else { (i as f32 + 0.5) * step };
            div().absolute().left(px(mid - face / 2.)).top(px(face * (1. - k) + nod)).child(bust(&s.face(a), face, cx))
        })
        .collect();
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(22. * u))
        .child(rise(div().text_size(px(62. * u)).line_height(px(72. * u)).font_weight(FontWeight::BOLD).text_color(c(pal::TEXT)).whitespace_nowrap().child(NAME), t, 0.1))
        .child(
            div()
                .relative()
                .w(px(lw))
                .h(px(face + lh + side * 0.1))
                // (Kept from showing under the digits' tops till they have come up.)
                .child(div().absolute().left(px(-side)).top_0().w(px(lw + 2. * side)).h(px(face)).overflow_hidden().child(div().absolute().left(px(side)).top_0().w(px(lw)).h(px(face)).children(faces)))
                .child(div().absolute().left_0().top(px(face)).child(laid(&year, side, t, 0.35, &FOUR))),
        )
        .child(rise(div().px(px(40.)).text_center().child(words(r.tr("rp.intro.sub"), 22. * u, FontWeight::MEDIUM, c(pal::TEXT2))), t, 1.3))
        .into_any_element()
}

/// The accounts whose towers stand on the page: those with the most games, the highest in the middle.
fn skyline(all: &[ReplayAccount], room: usize) -> Vec<&ReplayAccount> {
    let mut by: Vec<&ReplayAccount> = all.iter().collect();
    by.sort_by_key(|a| std::cmp::Reverse(a.story.games_played));
    by.truncate(room);
    let mut out = std::collections::VecDeque::new();
    for (i, a) in by.into_iter().enumerate() {
        if i % 2 == 0 { out.push_back(a) } else { out.push_front(a) }
    }
    out.into()
}

// The accounts as a town: each on a tower of bricks as high as the games it played, the one longest on Roblox and the
// game most of them played most on tags beside the heading.
fn together(r: &Root, x: &Recap, s: &State, t: f32, w: f32, h: f32, u: f32, cx: &mut Context<Root>) -> AnyElement {
    let all = &s.data.accounts;
    let land = on_beat(x, 0.5);
    let b = beat();
    let side = (w * 0.07).max(40.);
    let shown = skyline(all, if w < 1000. { 6 } else { 8 });
    let n = shown.len();
    let gap = 26. * u;
    let tw = ((w - 2. * side - gap * (n - 1) as f32) / n as f32).min(132. * u);
    let left = (w - tw * n as f32 - gap * (n - 1) as f32) / 2.;
    let ground = 74. * u;
    let face = tw * 0.92;
    let floor = 27. * u;
    let top = shown.iter().map(|a| a.story.games_played).max().unwrap_or(1).max(1) as f32;
    // (Under the heading, the highest one's face included.)
    let floors = (((h - 78. * u.max(0.95) - 150. * u - ground - face * 0.9) / floor).floor() as usize).clamp(3, 12);
    let colours = [(pal::FACE, pal::FACE_BASE), (pal::IVORY, pal::IVORY_BASE), (pal::GREEN, 0x1f8a50), (pal::RED, 0xa3322b)];
    let towers: Vec<Div> = shown
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let high = ((a.story.games_played as f32 / top * floors as f32).round() as usize).max(1);
            let (paint, base) = colours[i % colours.len()];
            let at = land + i as f32 * b * 0.5;
            let up = at + high as f32 * 0.07 + 0.2;
            let tall = high as f32 * floor;
            let jump = spring_soft(part(t, up, 0.5));
            let bricks = (0..high).map(|f| {
                let k = part(t, at + f as f32 * 0.07, 0.28);
                div()
                    .absolute()
                    .left_0()
                    .bottom(px(f as f32 * floor + (1. - k * k) * 260. * u))
                    .opacity(if k > 0. { 1. } else { 0. })
                    .child(slab(paint, base, 8. * u, 5. * u, div().w(px(tw)).h(px(floor - 5. * u)).flex().items_center().justify_center().when(f + 1 == high && a.story.games_played > 0, |d| {
                        d.child(words(num(a.story.games_played), 17. * u, FontWeight::BOLD, c(pal::INK)))
                    })))
            });
            div()
                .absolute()
                .left(px(left + i as f32 * (tw + gap)))
                .bottom_0()
                .w(px(tw))
                .h(px(ground + tall + face))
                .child(div().absolute().left(px((tw - face) / 2.)).bottom(px(ground + tall + (1. - jump) * 90. * u)).opacity(ease_out(part(t, up, 0.2))).child(bust(&s.face(a), face, cx)))
                .child(div().absolute().left_0().bottom(px(ground)).w(px(tw)).h(px(tall)).children(bricks))
                .child(div().absolute().left(px(-gap * 0.4)).w(px(tw + gap * 0.8)).bottom(px(ground * 0.36)).text_center().child(words(a.label.clone(), 16. * u, FontWeight::BOLD, c(pal::IVORY)).truncate()))
        })
        .collect();
    let mut tags: Vec<(String, Div, String, String)> = Vec::new();
    if let Some(a) = oldest(all) {
        let since = day(&a.story.joined).map_or(String::new(), |(y, ..)| y.to_string());
        tags.push((r.tr("rp.all.oldest"), face_tile(&s.face(a), 44. * u, 11. * u, TILE, cx), a.label.clone(), since));
    }
    if let Some((g, n)) = shared(all) {
        tags.push((r.tr("rp.all.shared"), cover(&s.icon(g), 44. * u, 11. * u, cx), g.name.clone(), format!("{n}/{}", all.len())));
    }
    let tag_w = (w * 0.36).min(400. * u);
    let tags = tags.into_iter().enumerate().map(|(i, (what, pic, name, figure))| {
        let row = div()
            .px(px(12. * u))
            .py(px(8. * u))
            .flex()
            .items_center()
            .gap(px(12. * u))
            .child(pic)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(words(what, 13. * u, FontWeight::SEMIBOLD, ca(pal::INK, 0.62)).line_clamp(2))
                    .child(words(name, 18. * u, FontWeight::BOLD, c(pal::INK)).truncate()),
            )
            .child(words(figure, 24. * u, FontWeight::BOLD, c(pal::INK)).font_features(tnum()).whitespace_nowrap());
        slide(div().w(px(tag_w)).child(slab(pal::IVORY, pal::BLUE_BASE, 14. * u, 4. * u, row)), t, land + (3 + i) as f32 * b, 80. * u)
    });
    div()
        .size_full()
        .relative()
        .child(div().absolute().left_0().right_0().bottom_0().h(px(ground)).bg(c(pal::BLUE_BASE)))
        .children(towers)
        .child(
            frame(w, u).absolute().inset_0().items_start().justify_between().gap(px(30. * u)).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6. * u))
                    .child(rise(words(r.i18n.tv("rp.all.head", &[("year", &s.data.year.to_string())]), 38. * u, FontWeight::BOLD, c(pal::INK)), t, 0.1))
                    .child(rise(words(r.i18n.tn("rp.all.sub", all.len() as i64, &[]), 20. * u, FontWeight::SEMIBOLD, ca(pal::INK, 0.66)), t, 0.3)),
            )
            .child(div().flex_none().flex().flex_col().gap(px(8. * u)).children(tags)),
        )
        .into_any_element()
}

// The day it joined Roblox on a calendar's leaf, and its character hopping from that year to this one, a block a year.
fn joined(r: &Root, x: &Recap, s: &State, a: &ReplayAccount, t: f32, w: f32, h: f32, u: f32, cx: &mut Context<Root>) -> AnyElement {
    let st = &a.story;
    let land = on_beat(x, 0.9);
    let known = day(&st.joined);
    let leaf_w = 210. * u;
    let leaf = known.map(|(y, m, d)| {
        let head = div().h(px(46. * u)).rounded_t(px(20. * u)).bg(c(pal::RED)).px(px(12. * u)).flex().items_center().justify_center().child(words(month_cap(m), 21. * u, FontWeight::BOLD, c(pal::INK)).truncate());
        let body = div().pt(px(2. * u)).pb(px(10. * u)).flex().flex_col().items_center().child(big(&d.to_string(), t, land, 92. * u, 91, pal::INK)).child(words(y.to_string(), 23. * u, FontWeight::BOLD, ca(pal::INK, 0.62)));
        slab(pal::IVORY, pal::IVORY_BASE, 20. * u, 8. * u, div().w(px(leaf_w)).child(head).child(body))
    });
    let mut road: Vec<Div> = Vec::new();
    let mut arrived = land + beat();
    if let Some((from, ..)) = known {
        let side = (w * 0.07).max(40.);
        let years = ((st.year as i64).max(from) - from + 1).min(40);
        let n = years as usize;
        let gap = (10. * u).min((w - 2. * side) / n as f32 * 0.14);
        let bw = ((w - 2. * side - gap * (n - 1) as f32) / n as f32).min(150. * u);
        let left = side + (w - 2. * side - bw * n as f32 - gap * (n - 1) as f32) / 2.;
        let bh = 62. * u;
        let foot = h - 96. * u - bh;
        let start = land + 0.35;
        // (Every hop on the beat while the years are few; a long road is run.)
        let hop = beat().min(2.4 / n as f32);
        arrived = start + (n - 1) as f32 * hop;
        let gone = ((t - start) / hop).clamp(0., (n - 1) as f32);
        let (at, k) = (gone.floor(), gone.fract());
        let face = (124. * u).min(bw * 1.5).max(66. * u);
        let height = (78. * u).min(bw + 20. * u);
        road.extend((0..n).map(|i| {
            let reached = t >= start + (i as f32) * hop - 0.01 && t >= land;
            // Gives a little under the landing.
            let push = part(t, start + i as f32 * hop, 0.3);
            let down = if push > 0. && push < 1. { 4. * push * (1. - push) * 9. * u } else { 0. };
            let last = i + 1 == n;
            let (paint, base) = if !reached { (0xdcd8cd, 0xb9b6ad) } else if last { (pal::FACE, pal::FACE_BASE) } else { [(pal::BLUE, pal::BLUE_BASE), (pal::GREEN, 0x1f8a50), (pal::RED, 0xa3322b)][i % 3] };
            let y = from + i as i64;
            let name = if bw > 58. * u { y.to_string() } else { format!("{:02}", y % 100) };
            div().absolute().left(px(left + i as f32 * (bw + gap))).top(px(foot + down)).child(slab(
                paint,
                base,
                (14. * u).min(bw * 0.24),
                8. * u,
                div().w(px(bw)).h(px(bh)).flex().items_center().justify_center().child(words(name, (24. * u).min(bw * 0.52), FontWeight::BOLD, if reached { c(pal::INK) } else { ca(pal::INK, 0.45) })),
            ))
        }));
        let drop = part(t, land - 0.45, 0.45);
        let up = if t < land { (1. - drop * drop) * 300. * u } else { 4. * k * (1. - k) * height };
        let mid = left + (at + k) * (bw + gap) + bw / 2.;
        road.push(div().absolute().left(px(mid - face / 2.)).top(px(foot - face - up + 2. * u)).opacity(if drop > 0. { 1. } else { 0. }).child(bust(&s.face(a), face, cx)));
        road.extend(burst(t, arrived, left + (n - 1) as f32 * (bw + gap) + bw / 2., foot, u));
    }
    div()
        .size_full()
        .relative()
        .children(road)
        .child(
            frame(w, u).absolute().inset_0().when(known.is_none(), |d| d.items_center()).when(known.is_some(), |d| d.items_start().pt(px(108. * u))).gap(px(50. * u)).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(12. * u))
                    .child(rise(who(s, a, pal::INK, u, cx), t, 0.1))
                    .child(rise(words(r.tr("rp.joined.lead"), 46. * u, FontWeight::BOLD, c(pal::INK)), t, 0.25))
                    // (A date Bloxkeep couldn't take apart, as Roblox wrote it.)
                    .when(known.is_none(), |el| el.child(rise(words(st.joined_words.clone(), 64. * u, FontWeight::BOLD, c(pal::INK)), t, land)))
                    .children(age_words(r, &st.joined).map(|text| {
                        div().flex().pt(px(4. * u)).child(slide(slab(pal::INK, 0x000000, 16. * u, 6. * u, div().px(px(22. * u)).py(px(10. * u)).child(words(text, 24. * u, FontWeight::BOLD, c(pal::FACE)))), t, arrived, -50. * u))
                    })),
            )
            .children(leaf.map(|l| div().flex_none().child(rise(l, t, 0.3))))
            .when(known.is_none(), |d| d.child(div().flex_none().child(rise(portrait(&s.face(a), 300. * u, pal::FACE, pal::FACE_BASE, u, cx), t, 0.4)))),
        )
        .into_any_element()
}

// The games played in the year, the number laid in bricks, some of the games under it; and a wall of a hundred bricks,
// lit for the players it beats, the account's character on the last lit one.
fn played(r: &Root, x: &Recap, s: &State, a: &ReplayAccount, t: f32, w: f32, u: f32, cx: &mut Context<Root>) -> AnyElement {
    let st = &a.story;
    let land = on_beat(x, 0.6);
    let over = st.games_over.clamp(0, 100) as usize;
    let room = w * if over > 0 { 0.4 } else { 0.48 };
    let text = st.games_played.to_string();
    let side = (40. * u).min(room / (text.len() * 4 - 1) as f32);
    let wall_w = (w * 0.38).min(500. * u);
    let (cols, gap) = (10usize, 6. * u);
    let bw = (wall_w - gap * (cols - 1) as f32) / cols as f32;
    let bh = 23. * u;
    let laid_at = land + 0.4;
    let each = 0.013;
    let rows = 10usize;
    let wall_h = rows as f32 * (bh + gap) - gap;
    let face = 118. * u;
    let place = |i: usize, up: f32| {
        let (row, col) = (i / cols, i % cols);
        div().absolute().left(px(col as f32 * (bw + gap))).bottom(px(row as f32 * (bh + gap) + up)).w(px(bw)).h(px(bh)).rounded(px(6. * u))
    };
    // The empty places first, whole; the lit bricks then fall over them, from the ground up, as a wall is laid.
    let mut bricks: Vec<Div> = (0..rows * cols).map(|i| place(i, 0.).bg(c(pal::RAISED))).collect();
    bricks.extend((0..over).filter_map(|i| {
        let k = part(t, laid_at + i as f32 * each, 0.25);
        (k > 0.).then(|| place(i, (1. - k * k) * 120. * u).bg(c(pal::GREEN)).opacity(ease_out(k)))
    }));
    let stands = over.saturating_sub(1);
    let (row, col) = (stands / cols, stands % cols);
    let up_at = laid_at + over as f32 * each + 0.15;
    let jump = spring_soft(part(t, up_at, 0.5));
    let stand_x = (col as f32 * (bw + gap) + bw / 2. - face / 2.).clamp(0., wall_w - face);
    let games: Vec<&ReplayGame> = if st.played.is_empty() { st.top.iter().take(5).collect() } else { st.played.iter().take(5).collect() };
    // (Large and small, each dropping in on its half beat and then floating by itself.)
    let tiles: Vec<Div> = games
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let size = [92., 64., 80., 58., 72.][i % 5] * u;
            let sway = ((t * 1.5 + i as f32 * 1.9).sin() * 0.5 + 0.5) * 9. * u;
            div().flex_none().pt(px(sway)).child(rise(cover(&s.icon(g), size, size * 0.24, cx), t, land + 0.9 + i as f32 * beat() * 0.5))
        })
        .collect();
    frame(w, u)
        .items_center()
        .gap(px(56. * u))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(20. * u))
                .child(rise(who(s, a, pal::TEXT, u, cx), t, 0.1))
                .child(laid(&text, side, t, land - 0.3, &[(pal::GREEN, 0x1f8a50)]))
                .child(rise(words(r.i18n.tn("rp.games.in", st.games_played, &[("year", &st.year.to_string())]), 32. * u, FontWeight::BOLD, c(pal::TEXT)), t, 0.3))
                .when(!tiles.is_empty(), |el| el.child(div().h(px(102. * u)).flex().items_center().gap(px(12. * u)).children(tiles))),
        )
        .when(over == 0, |el| el.child(div().flex_none().child(rise(portrait(&s.face(a), 320. * u, pal::GREEN, 0x1f8a50, u, cx), t, land))))
        .when(over > 0, |el| {
            el.child(
                div()
                    .flex_none()
                    .w(px(wall_w))
                    .flex()
                    .flex_col()
                    .gap(px(18. * u))
                    .child(
                        div().relative().w_full().h(px(wall_h + face * 0.8)).children(bricks).child(
                            div()
                                .absolute()
                                .left(px(stand_x))
                                .bottom(px((row + 1) as f32 * (bh + gap) - gap + (1. - jump) * 70. * u))
                                .opacity(ease_out(part(t, up_at, 0.2)))
                                .child(bust(&s.face(a), face, cx)),
                        ),
                    )
                    .child(rise(words(r.i18n.tv("rp.games.over", &[("p", &over.to_string())]), 22. * u, FontWeight::BOLD, c(pal::TEXT)), t, up_at)),
            )
        })
        .into_any_element()
}

// The kind of game it kept coming back to; and a hundred players in the stands, those who do the same awake and hopping
// among the sleeping ones, the account's own character in front.
fn genre(r: &Root, x: &Recap, s: &State, a: &ReplayAccount, t: f32, w: f32, h: f32, u: f32, cx: &mut Context<Root>) -> AnyElement {
    let st = &a.story;
    let land = on_beat(x, 0.9);
    let same = st.genre_share.clamp(0, 100) as usize;
    let room = w * 0.54;
    // (Long kinds, "Roleplay & Avatar Sim", stand on two lines.)
    let size = shrink(&st.genre, 92. * u, room - 80. * u, 46. * u);
    let name = slab(pal::INK, 0x000000, 28. * u, 10. * u, div().px(px(36. * u)).py(px(14. * u)).max_w(px(room)).child(words(st.genre.clone(), size, FontWeight::BOLD, c(pal::FACE)).line_clamp(2)));
    const ROWS: usize = 5;
    let awake: HashSet<usize> = (0..same).map(|i| (90 + i * 37) % 100).collect();
    let step = w / 20.;
    let head = step * 0.8;
    let lift = head * 0.62;
    let wake = land + beat() * 2.;
    let mut crowd: Vec<Div> = Vec::new();
    if same > 0 {
        // The back row first: each row in front covers the feet of the one behind it.
        for row in 0..ROWS {
            for col in 0..20 {
                let i = row * 20 + col;
                let on = awake.contains(&i) && t >= wake;
                let phase = ((i * 29) % 17) as f32 / 17.;
                let hop = if on { ((t - wake) / (beat() * 2.) + phase).fract() } else { 0. };
                let up = 4. * hop * (1. - hop) * head * 0.5;
                let breath = if on { 0. } else { ((t * 1.3 + phase * 6.).sin() * 0.5 + 0.5) * 2. * u };
                let left = (col as f32 + if row % 2 == 0 { 0.1 } else { 0.35 }) * step - 0.1 * step;
                let bottom = (ROWS - 1 - row) as f32 * lift - head * 0.28;
                let at = div().absolute().left(px(left)).bottom(px(bottom + up - breath));
                // (The account itself: in the front row, near the middle.)
                if i == 90 {
                    crowd.push(at.child(slab(TILE, pal::FACE_BASE, head * 0.24, 0., face_tile(&s.face(a), head, head * 0.24, pal::FACE, cx))));
                    continue;
                }
                let eye = |x: f32| div().absolute().left(px(head * x)).top(px(head * if on { 0.34 } else { 0.42 })).w(px(head * if on { 0.1 } else { 0.17 })).h(px(head * if on { 0.17 } else { 0.05 })).rounded_full().bg(c(if on { pal::INK } else { 0x17437f }));
                let shade = [0x3f82dc, 0x3777cf, 0x316fc6, 0x2c66b8, 0x265ba8][row];
                crowd.push(at.child(
                    div().relative().size(px(head)).rounded(px(head * 0.24)).bg(c(if on { pal::FACE } else { shade })).child(eye(if on { 0.28 } else { 0.22 })).child(eye(if on { 0.62 } else { 0.61 })).when(on, |d| {
                        d.child(div().absolute().left(px(head * 0.36)).top(px(head * 0.6)).w(px(head * 0.28)).h(px(head * 0.12)).rounded_b(px(head * 0.12)).bg(c(pal::INK)))
                    }),
                ));
            }
        }
    }
    let stands = if same > 0 { (ROWS - 1) as f32 * lift + head } else { 0. };
    let _ = h;
    div()
        .size_full()
        .relative()
        .child(div().absolute().left_0().right_0().bottom_0().h(px(stands)).children(crowd))
        .child(
            frame(w, u)
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(h - stands))
                .items_center()
                .gap(px(50. * u))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(14. * u))
                        .child(rise(who(s, a, pal::INK, u, cx), t, 0.1))
                        .child(rise(words(r.tr("rp.genre.lead"), 38. * u, FontWeight::BOLD, c(pal::INK)), t, 0.25))
                        .child(rise(name, t, land - 0.3)),
                )
                .when(same > 0, |el| {
                    el.child(
                        div()
                            .flex_none()
                            .w(px(w * 0.25))
                            .flex()
                            .flex_col()
                            .child(big(&format!("{same}%"), t, wake, 104. * u, 37, pal::INK))
                            .child(rise(words(r.tr("rp.genre.share"), 22. * u, FontWeight::SEMIBOLD, ca(pal::INK, 0.7)), t, wake)),
                    )
                }),
        )
        .into_any_element()
}

// The game played most: its picture, and where the account stands among its players, on a line from first to last.
fn top_game(r: &Root, x: &Recap, s: &State, a: &ReplayAccount, t: f32, w: f32, h: f32, u: f32, cx: &mut Context<Root>) -> AnyElement {
    let st = &a.story;
    let g = &st.top[0];
    let land = on_beat(x, 0.9);
    let side = (w * 0.07).max(40.);
    let col = (w - 2. * side) * 0.5;
    let pic_h = (col * 0.5625).min(h * 0.5);
    let picture = s.covers.get(&g.universe_id).and_then(|url| images::pic_at(url, col, pic_h, cx));
    let art = div().w(px(col)).h(px(pic_h)).rounded(px(22. * u)).overflow_hidden().bg(c(pal::RAISED)).map(|el| match picture {
        Some(p) => el.child(img(p).size_full().object_fit(ObjectFit::Cover)),
        None => el.flex().items_center().justify_center().child(cover(&s.icon(g), pic_h * 0.7, 24. * u, cx)),
    });
    let first = slab(pal::FACE, pal::FACE_BASE, 14. * u, 5. * u, div().px(px(16. * u)).py(px(4. * u)).child(words("#1", 34. * u, FontWeight::BOLD, c(pal::INK))));
    let share = st.top_share;
    let ruler = {
        let k = ease_out(part(t, land + beat(), 0.9));
        let filled = 1. - (share as f32 / 100.).min(0.98);
        // (Its character runs along to where it stands, hopping as it goes; on a tile, dark clothes showing on the dark page.)
        let along = (filled * k).max(0.03);
        let step = if k < 1. { ((t * 9.).sin().abs()) * 12. * u } else { 0. };
        let face = 74. * u;
        div()
            .relative()
            .w_full()
            .pt(px(face + 6. * u))
            .child(div().absolute().top(px(-step)).left_0().right(px(face)).h(px(face)).child(div().absolute().left(relative(along)).top_0().child(face_tile(&s.face(a), face, 18. * u, TILE, cx))))
            .child(div().w_full().h(px(18. * u)).rounded_full().bg(c(pal::RAISED2)).child(div().h_full().rounded_full().w(relative(along)).bg(c(pal::FACE))))
    };
    frame(w, u)
        .items_center()
        .gap(px(48. * u))
        .child(div().flex_none().relative().child(rise(slab(pal::FACE, pal::FACE_BASE, 26. * u, 8. * u, div().p(px(6. * u)).child(art)), t, 0.3)).child(div().absolute().left(px(-14. * u)).top(px(-18. * u)).child(rise(first, t, land))))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(12. * u))
                .child(rise(who(s, a, pal::TEXT, u, cx), t, 0.1))
                .child(rise(words(r.i18n.tv("rp.top.kicker", &[("year", &st.year.to_string())]), 20. * u, FontWeight::BOLD, c(pal::FACE)), t, 0.2))
                .child(rise(words(g.name.clone(), 42. * u, FontWeight::BOLD, c(pal::TEXT)).max_h(px(42. * u * 2.4)).overflow_hidden(), t, 0.3))
                .when(share > 0, |el| {
                    el.child(
                        div()
                            .pt(px(16. * u))
                            .flex()
                            .flex_col()
                            .gap(px(12. * u))
                            .child(rise(words(r.i18n.tv("rp.top.share", &[("p", &share.to_string())]), 24. * u, FontWeight::BOLD, c(pal::TEXT)), t, land + 0.2))
                            .child(rise(ruler, t, land + 0.2)),
                    )
                }),
        )
        .into_any_element()
}

// The games played most, on steps from the first down.
fn top_five(r: &Root, x: &Recap, s: &State, a: &ReplayAccount, t: f32, w: f32, h: f32, u: f32, cx: &mut Context<Root>) -> AnyElement {
    let games: Vec<ReplayGame> = a.story.top.iter().take(5).cloned().collect();
    let n = games.len();
    let land = on_beat(x, 0.5);
    let gap = 16. * u;
    let room = w - 2. * (w * 0.07).max(40.);
    let step = ((room - gap * (n - 1) as f32) / n as f32).min(190. * u);
    let tile = (step * 0.72).min(128. * u);
    // (What the window leaves under the heading, over the names.)
    let tall = (h - 78. * u.min(1.2) - 30. * u - 60. * u - tile - 100. * u).clamp(90. * u, 330. * u);
    // (The first step last, as a prize-giving goes.)
    let colours = [(pal::FACE, pal::FACE_BASE), (pal::BLUE, pal::BLUE_BASE), (pal::GREEN, 0x1f8a50), (pal::RED, 0xa3322b), (pal::IVORY, pal::IVORY_BASE)];
    let steps: Vec<Div> = games
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let at = land + (n - 1 - i) as f32 * beat();
            let k = ease_out(part(t, at, 0.5));
            let full = tall * (1. - i as f32 * 0.17);
            let (face, base) = colours[i];
            div()
                .w(px(step))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10. * u))
                .child(rise(cover(&s.icon(g), tile, 20. * u, cx), t, at + 0.2))
                .child(slab(
                    face,
                    base,
                    16. * u,
                    7. * u,
                    div().w(px(step)).h(px((full * k).max(20. * u))).overflow_hidden().pt(px(6. * u)).flex().justify_center().child(words((i + 1).to_string(), 46. * u, FontWeight::BOLD, c(pal::INK))),
                ))
                .child(
                    // (Two lines kept for every name, so the steps stand on one ground.)
                    div().w_full().h(px(17. * u * 2.5)).overflow_hidden().text_center().opacity(ease_out(part(t, at + 0.2, 0.3))).child(words(g.name.clone(), 17. * u, FontWeight::BOLD, c(pal::INK)).line_clamp(2)),
                )
        })
        .collect();
    frame(w, u)
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(30. * u))
                .child(rise(words(r.i18n.tv("rp.five.head", &[("top", &n.to_string()), ("year", &a.story.year.to_string())]), 44. * u, FontWeight::BOLD, c(pal::INK)), t, 0.1))
                .child(div().min_w_0().max_w(px(w * 0.3)).child(rise(who(s, a, pal::INK, u, cx), t, 0.1))),
        )
        .child(div().flex_1().min_h_0().flex().items_end().justify_center().gap(px(gap)).children(steps))
        .into_any_element()
}

// The account and one other player (the one it played with most): they run in from both sides, meet on the beat and
// hop by turns, Roblox's words under them.
fn duo(x: &Recap, s: &State, a: &ReplayAccount, friend: i64, m: &ReplaySlide, t: f32, w: f32, u: f32, cx: &mut Context<Root>) -> AnyElement {
    let meet = on_beat(x, 0.8);
    let size = 214. * u;
    let room = w - 2. * (w * 0.07).max(40.);
    let mark = shrink(&m.mark, 76. * u, room - 80. * u, 30. * u);
    let run = 0.45;
    let far = w * 0.55;
    // Faster and faster till they meet, then thrown a little apart and back.
    let k = part(t, meet - run, run);
    let push = part(t, meet, 0.4);
    let apart = (1. - k * k) * far + 4. * push * (1. - push) * 34. * u;
    let bar = beat() * 2.;
    let hop = |late: f32| {
        let p = ((t - meet - 0.5 - late).max(0.) / bar).fract();
        if t < meet + 0.5 + late || p > 0.5 { 0. } else { 4. * (p * 2.) * (1. - p * 2.) * 26. * u }
    };
    // (While they run they hop along too.)
    let along = if k < 1. { (t * 11.).sin().abs() * 22. * u } else { 0. };
    let empty = String::new();
    let theirs = s.busts.get(&friend).unwrap_or(&empty);
    let me = div().absolute().left(px(-apart)).bottom(px(along + hop(0.))).child(portrait(&s.face(a), size, s.paint().0, s.paint().1, u, cx));
    // (Theirs a colour apart from the account's own, and from the name's yellow below.)
    let (paint, base) = super::blocks_on(s.paint().0).into_iter().find(|b| b.0 != pal::FACE).unwrap_or((pal::GREEN, 0x1f8a50));
    let them = div().absolute().right(px(-apart)).bottom(px(along + hop(beat()))).child(portrait(theirs, size, paint, base, u, cx));
    let line = |text: &str| words(text.to_string(), 34. * u, FontWeight::BOLD, c(pal::TEXT)).text_center();
    frame(w, u)
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(14. * u))
        .child(div().relative().flex_none().w(px(size * 2. + 12. * u)).h(px(size + 44. * u)).children(burst(t, meet, size + 6. * u, size * 0.6, u)).child(me).child(them))
        .when(!m.before.is_empty(), |el| el.child(rise(line(&m.before), t, meet)))
        .child(rise(
            slab(pal::FACE, pal::FACE_BASE, 24. * u, 8. * u, div().max_w(px(room)).px(px(34. * u)).py(px(8. * u)).child(words(m.mark.clone(), mark, FontWeight::BOLD, c(pal::INK)).truncate())),
            t,
            meet + 0.1,
        ))
        .when(!m.after.is_empty(), |el| el.child(rise(line(&m.after), t, meet + 0.25)))
        .when(!m.line.is_empty(), |el| {
            el.child(div().pt(px(6. * u)).child(rise(slab(pal::IVORY, pal::IVORY_BASE, 999., 4. * u, div().px(px(22. * u)).py(px(8. * u)).child(words(m.line.clone(), 20. * u, FontWeight::BOLD, c(pal::INK)))), t, meet + beat())))
        })
        .into_any_element()
}

// A slide of a kind not known here, in Roblox's own words, with its games and people.
fn told(x: &Recap, s: &State, a: &ReplayAccount, m: &ReplaySlide, t: f32, w: f32, u: f32, cx: &mut Context<Root>) -> AnyElement {
    let mut others = m.users.iter().filter(|p| **p != a.user_id);
    if let (Some(friend), None, false) = (others.next(), others.next(), m.mark.is_empty()) {
        return duo(x, s, a, *friend, m, t, w, u, cx);
    }
    let land = on_beat(x, 0.9);
    let room = w - 2. * (w * 0.07).max(40.);
    let size = shrink(&m.mark, 84. * u, room - 80. * u, 30. * u);
    let games: Vec<Div> = m.games.iter().take(5).map(|g| cover(&s.icon(g), 96. * u, 20. * u, cx)).collect();
    let people: Vec<Div> = m.users.iter().take(5).map(|p| face_tile(s.busts.get(p).map_or("", |b| b), 96. * u, 24. * u, pal::RAISED2, cx)).collect();
    let line = |text: &str| words(text.to_string(), 36. * u, FontWeight::BOLD, c(pal::TEXT)).text_center();
    frame(w, u)
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(18. * u))
        .child(rise(who(s, a, pal::TEXT, u, cx), t, 0.1))
        .when(!people.is_empty() || !games.is_empty(), |el| el.child(rise(div().flex().gap(px(14. * u)).children(people).children(games), t, 0.3)))
        .when(!m.before.is_empty(), |el| el.child(rise(line(&m.before), t, 0.3)))
        .when(!m.mark.is_empty(), |el| {
            el.child(rise(slab(pal::FACE, pal::FACE_BASE, 24. * u, 8. * u, div().max_w(px(room)).px(px(34. * u)).py(px(10. * u)).child(words(m.mark.clone(), size, FontWeight::BOLD, c(pal::INK)).truncate())), t, land - 0.2))
        })
        .when(!m.after.is_empty(), |el| el.child(rise(line(&m.after), t, land)))
        .when(!m.line.is_empty(), |el| el.child(rise(words(m.line.clone(), 22. * u, FontWeight::MEDIUM, c(pal::TEXT2)).text_center(), t, land + 0.3)))
        .into_any_element()
}

// ───────────────────────────── the avatar, solid ─────────────────────────────

/// The account's avatar as Roblox's 3D model, for the play style's page: asked for with its own sign-in once its story
/// is told, let go with the Replay. Without one (no sign-in, Roblox gave none) its flat picture stands there.
#[derive(Default)]
struct Solid {
    /// Whose it is (Roblox user), once asked for.
    of: i64,
    model: Option<Arc<crate::mesh::Model>>,
    /// Where its head and feet are in its picture, standing still (of the picture's height, from the top).
    ends: (f32, f32),
    /// The picture shown now; one more is being drawn.
    frame: RefCell<Option<Arc<RenderImage>>>,
    drawing: Cell<bool>,
}

/// The side of its picture, in dots.
const SOLID: usize = 704;

fn want_solid(r: &mut Root, seq: u64, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    let Some(s) = r.recap.as_mut().filter(|x| x.seq == seq).and_then(|x| x.replay.as_mut()) else { return };
    let Some((id, user)) = s.account().filter(|a| !a.story.style.is_empty() && a.user_id > 0).map(|a| (a.id, a.user_id)) else { return };
    if s.solid.of == user {
        return;
    }
    if let Some(old) = std::mem::replace(&mut s.solid, Solid { of: user, ..Solid::default() }).frame.take() {
        cx.drop_image(old, None);
    }
    let rx = link.typed::<bk_base::reply::RobloxSession>(Cmd::RobloxSignIn { id: Some(id.to_string()) });
    answer(rx, cx, move |r, got, cx| {
        let cookie = got.ok().and_then(Result::ok).filter(|v| v.id == Some(id)).and_then(|v| v.cookie).unwrap_or_default();
        let still = move |r: &Root| r.recap.as_ref().is_some_and(|x| x.seq == seq && x.replay.as_ref().is_some_and(|s| s.solid.of == user));
        let shot = cfg!(feature = "shot") && std::env::var_os("BLOXKEEP_SHOT_MODEL").is_some();
        if !still(r) || (cookie.is_empty() && !shot) {
            return;
        }
        let rx = crate::roblox::run(move || {
            #[cfg(feature = "shot")]
            let blocks = std::env::var("BLOXKEEP_SHOT_MODEL").is_ok_and(|v| v == "blocks").then(crate::mesh::blocks).flatten();
            #[cfg(not(feature = "shot"))]
            let blocks = None;
            let model = match blocks {
                Some(m) => m,
                None => {
                    let m = crate::roblox::solid(&cookie, user, None).ok()?;
                    crate::mesh::Model::parse(&m.obj, &m.mtl, &m.pictures, m.eye, m.min, m.max)?
                }
            };
            const SMALL: usize = 176;
            let dots = model.draw(crate::mesh::View { zoom: 1., alone: true, ..Default::default() }, SMALL);
            let (_, head, _, feet) = images::figure_box(&dots, SMALL as u32, SMALL as u32)?;
            Some((Arc::new(model), (head, feet)))
        });
        answer(rx, cx, move |r, got, cx| {
            let Some((model, ends)) = got.ok().flatten().filter(|_| still(r)) else { return };
            if let Some(s) = r.recap.as_mut().and_then(|x| x.replay.as_mut()) {
                s.solid.model = Some(model);
                s.solid.ends = ends;
                cx.notify();
            }
        });
    });
}

/// Has the avatar drawn as `view` looks at it, off the window's thread, one picture at a time.
fn draw_solid(seq: u64, s: &State, view: crate::mesh::View, cx: &mut Context<Root>) {
    let Some(model) = s.solid.model.clone().filter(|_| !s.solid.drawing.get()) else { return };
    s.solid.drawing.set(true);
    let user = s.solid.of;
    let (tx, rx) = futures::channel::oneshot::channel();
    crate::threads::run(move || {
        // (Four cores at most: the page's own frames, and a game beside it, want the rest.)
        let _ = tx.send(model.draw_on(view, SOLID, 4));
    });
    answer(rx, cx, move |r, got, cx| {
        let Some(s) = r.recap.as_ref().filter(|x| x.seq == seq).and_then(|x| x.replay.as_ref()).filter(|s| s.solid.of == user) else { return };
        s.solid.drawing.set(false);
        let Some(buffer) = got.ok().and_then(|dots| image::RgbaImage::from_raw(SOLID as u32, SOLID as u32, dots)) else { return };
        let new = images::made("replay avatar", RenderImage::new(vec![image::Frame::new(buffer)]));
        if let Some(old) = s.solid.frame.borrow_mut().replace(new) {
            cx.drop_image(old, None);
        }
    });
}

// The play style Roblox gave the account, on the stage Roblox made for that style: dark at first; the light comes on,
// and the avatar drops into it, turning, and lands on the beat. The platform gives, a ring runs out over the floor,
// bricks fly; then small bricks rise in the light while it cheers and looks about.
fn style(r: &Root, x: &Recap, s: &State, a: &ReplayAccount, t: f32, w: f32, h: f32, u: f32, window: &Window, cx: &mut Context<Root>) -> AnyElement {
    let st = &a.story;
    let own = s.paint();
    let land = on_beat(x, 1.3);
    let since = t - land;
    let mid = w / 2.;
    // What stands on the page, top to bottom, and the room left over shared above and below it.
    const TALL: f32 = 592.;
    let top = 72. + ((h - 72. - TALL * u) / 2.).max(0.);
    let floor = top + 334. * u;
    let tall = 286. * u;
    let pic = |id: i64, cx: &mut Context<Root>| s.stage.get(&id).and_then(|url| images::pic(url, cx));
    // The light: a flicker, then on; brighter for a moment as the avatar lands.
    let on = if t < land - 0.55 { 0. } else if t < land - 0.47 { 0.5 } else if t < land - 0.36 { 0.12 } else { 0.5 + 0.5 * ease_out(part(t, land - 0.36, 0.36)) };
    let pulse = if since > 0. { (-(since / beat()).fract() * 3.).exp() } else { 0. };
    let lit = on * (0.86 + 0.14 * pulse);
    // Roblox's picture of the light and the floor (768×432, its light at 61.5 % down), over the whole page with that
    // light behind the platform.
    let back = pic(st.stage.back, cx).map(|p| {
        const LIGHT: f32 = 0.615;
        let at = floor + 6. * u;
        let k = (w / 768.).max(at / (LIGHT * 432.)).max((h - at) / ((1. - LIGHT) * 432.));
        div().absolute().left(px(mid - 384. * k)).top(px(at - LIGHT * 432. * k)).w(px(768. * k)).h(px(432. * k)).opacity(lit).child(img(p).size_full().object_fit(ObjectFit::Fill))
    });
    // The platform gives under the landing and comes back.
    let give = if since > 0. { (since * 16.).sin() * (-since * 6.).exp() * 9. * u } else { 0. };
    let pw = 400. * u;
    let platform = match pic(st.stage.platform, cx) {
        // (768×345, its top's middle a quarter down.)
        Some(p) => {
            let ph = pw * 345. / 768.;
            let base = |o: f32, p: Arc<gpui::Image>| div().absolute().left(px(mid - pw / 2.)).top(px(floor - ph * 0.25 + give)).w(px(pw)).h(px(ph)).opacity(o).child(img(p).size_full().object_fit(ObjectFit::Fill));
            vec![base(0.22 + 0.78 * lit, p)]
        }
        // Without it, two courses of bricks.
        None => {
            let row = |n: usize, y: f32, face: u32, dark: u32| {
                let (bw, gap) = (78. * u, 5. * u);
                let wide = n as f32 * bw + (n - 1) as f32 * gap;
                div().absolute().left(px(mid - wide / 2.)).top(px(floor + y * u + give)).flex().gap(px(gap)).children((0..n).map(move |_| slab(face, dark, 9. * u, 6. * u, div().w(px(bw)).h(px(26. * u)))))
            };
            vec![row(3, 0., pal::IVORY, pal::IVORY_BASE), row(5, 37., own.0, own.1)]
        }
    };
    // A ring out over the floor from under it.
    let ring = |late: f32| {
        let k = part(t, land + late, 0.9);
        let o = (1. - k) * 0.8;
        let r = pw * (0.45 + 1.3 * ease_out(k));
        (k > 0. && k < 1.).then(|| {
            canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    let (cx, cy) = (f32::from(b.center().x), f32::from(b.center().y));
                    let (rx, ry) = (r, r * 0.23);
                    let mut pb = PathBuilder::stroke(px((5. * (1. - k) + 1.) * u));
                    pb.move_to(point(px(cx - rx), px(cy)));
                    pb.arc_to(point(px(rx), px(ry)), px(0.), false, true, point(px(cx + rx), px(cy)));
                    pb.arc_to(point(px(rx), px(ry)), px(0.), false, true, point(px(cx - rx), px(cy)));
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, ca(pal::IVORY, o));
                    }
                },
            )
            .absolute()
            .left_0()
            .top(px(floor + 20. * u - 100. * u))
            .w_full()
            .h(px(200. * u))
        })
    };
    // Little bricks rising in the light, each its own way and speed.
    let rising: Vec<Div> = (0..16)
        .filter(|_| since > 0.5)
        .filter_map(|i| {
            let len = 2.6 + ((i * 37) % 9) as f32 * 0.22;
            let p = (since - 0.5) / len + ((i * 61) % 16) as f32 / 16.;
            if p < 1. && (since - 0.5) < 0.02 {
                return None;
            }
            let p = p.fract();
            let from = ((i * 47) % 31) as f32 / 30. - 0.5;
            let side = (5. + ((i * 29) % 4) as f32 * 2.) * u;
            let sway = (since * 1.6 + i as f32 * 2.1).sin() * 9. * u;
            let colour = [own.0, pal::IVORY, pal::FACE][i % 3];
            Some(
                div()
                    .absolute()
                    .left(px(mid + from * pw * 0.94 + sway - side / 2.))
                    .top(px(floor - p * 330. * u))
                    .size(px(side))
                    .rounded(px(side * 0.25))
                    .bg(c(colour))
                    .opacity((part(p, 0., 0.15) * (1. - part(p, 0.55, 0.45)) * part(since, 0.5, 0.8)).clamp(0., 1.)),
            )
        })
        .collect();
    // The avatar: down out of the dark, faster and faster; it squashes as it lands and springs back.
    let fall = part(t, land - 0.42, 0.42);
    let squash = if since > 0. { 1. - (since * 15.).cos() * (-since * 7.).exp() * 0.11 } else { 1.04 };
    let above = (1. - fall * fall) * (floor + tall * 0.3);
    if fall > 0. || s.solid.frame.borrow().is_none() {
        // (Turning as it falls; it faces you as it lands, throws its arms up, then looks to one side and the other,
        // and waves.)
        let g = since - 0.15;
        let cheer = crate::mesh::gesture_length(crate::mesh::CHEER);
        let waves = since - cheer - beat() * 4.;
        let act = match (g, waves) {
            (g, _) if (0. ..cheer).contains(&g) => crate::mesh::Act { kind: crate::mesh::CHEER, g, ..Default::default() },
            (_, g) if (0. ..crate::mesh::gesture_length(crate::mesh::WAVE)).contains(&g) => crate::mesh::Act { kind: crate::mesh::WAVE, g, ..Default::default() },
            _ => Default::default(),
        };
        let yaw = if since < 0. { -std::f32::consts::TAU * (1. - part(t, land - 0.42, 0.34)) } else { (since * 0.9).sin() * 0.55 * part(since, 0.8, 1.2) };
        draw_solid(x.seq, s, crate::mesh::View { zoom: 1., yaw, t: since.max(0.) + 0.01, act, alone: true, ..Default::default() }, cx);
    }
    let solid = s.solid.frame.borrow().clone().filter(|_| s.solid.model.is_some());
    let (picture, (head, feet)): (Option<ImageSource>, (f32, f32)) = match solid {
        Some(p) => (Some(ImageSource::Render(p)), s.solid.ends),
        None => match s.bodies.get(&a.user_id).filter(|b| !b.is_empty()) {
            Some(b) => (images::pic_sq(b, tall * 1.3, cx), s.body_ends.get(&a.user_id).copied().unwrap_or((0.1, 0.9))),
            None => (images::pic_sq(&s.face(a), tall, cx), (0., 1.)),
        },
    };
    // (Its picture made as large as stands it `tall`; its feet a little below the middle of the platform's top.)
    let side = tall / (feet - head).max(0.4);
    let foot = floor + 10. * u + give - above;
    let figure = picture.filter(|_| fall > 0.).map(|p| {
        let (fw, fh) = (side * (2. - squash), side * squash);
        div().absolute().left(px(mid - fw / 2.)).top(px(foot - feet * fh)).w(px(fw)).h(px(fh)).child(img(p).size_full().object_fit(ObjectFit::Fill))
    });
    // Its shadow on the platform, gathering as it comes down.
    let shade = (fall > 0.).then(|| {
        let (sw, sh) = (tall * 0.5 * (0.5 + 0.5 * fall), tall * 0.1 * (0.5 + 0.5 * fall));
        canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                let (cx, cy) = (f32::from(b.center().x), f32::from(b.center().y));
                for i in 0..14 {
                    let k = 1. - i as f32 * 0.065;
                    let (rx, ry) = (sw / 2. * k, sh / 2. * k);
                    let mut pb = PathBuilder::fill();
                    pb.move_to(point(px(cx - rx), px(cy)));
                    pb.arc_to(point(px(rx), px(ry)), px(0.), false, true, point(px(cx + rx), px(cy)));
                    pb.arc_to(point(px(rx), px(ry)), px(0.), false, true, point(px(cx - rx), px(cy)));
                    if let Ok(path) = pb.build() {
                        window.paint_path(path, black(0.07 * fall));
                    }
                }
            },
        )
        .absolute()
        .left(px(mid - sw / 2.))
        .top(px(floor + 4. * u + give - sh / 2.))
        .w(px(sw))
        .h(px(sh))
    });
    // The tilted frame springs open behind it as it lands, and breathes on the beat.
    let frame = pic(st.stage.frame, cx).filter(|_| since > 0.).map(|p| {
        let k = spring_soft(part(t, land, 0.6)) * (1. + 0.025 * pulse);
        let size = tall * 1.02 * (0.4 + 0.6 * k);
        div().absolute().left(px(mid - size / 2.)).top(px(floor - tall * 0.56 - size / 2.)).size(px(size)).opacity(ease_out(part(t, land, 0.2))).child(img(p).size_full().object_fit(ObjectFit::Fill))
    });
    let mut chips: Vec<String> = Vec::new();
    if st.games_played > 0 {
        chips.push(r.i18n.tn("rc.s.chip.games", st.games_played, &[]));
    }
    if !st.genre.is_empty() {
        chips.push(st.genre.clone());
    }
    chips.extend(st.top.first().map(|g| g.name.clone()));
    let room = w - 2. * (w * 0.07).max(40.);
    let chips = chips.into_iter().take(3).enumerate().map(|(i, text)| {
        rise(slab(pal::IVORY, pal::IVORY_BASE, 999., 4. * u, div().max_w(px(room * 0.36)).px(px(16. * u)).py(px(6. * u)).child(words(text, 16. * u, FontWeight::BOLD, c(pal::INK)).truncate())), t, land + beat() * (2.5 + i as f32 * 0.5))
    });
    let size = shrink(&st.style, 48. * u, room - 72. * u, 24. * u);
    // (The name lands with a knock: a little large, then its own size.)
    let k = 1. + 0.16 * (1. - ease_out(part(t, land + beat(), 0.18)));
    let name = slab(pal::FACE, pal::FACE_BASE, 22. * u, 8. * u, div().max_w(px(room)).px(px(34. * u * k)).h(px(68. * u)).flex().items_center().child(words(st.style.clone(), size * k, FontWeight::BOLD, c(pal::INK)).truncate()));
    let _ = window;
    div()
        .size_full()
        .relative()
        .overflow_hidden()
        .children(back)
        .children(frame)
        .children(ring(0.))
        .children(ring(0.18))
        .children(platform)
        .children(shade)
        .children(rising)
        .children(burst(t, land, mid, floor, u * 1.4))
        .children(figure)
        .child(
            div().absolute().top(px(top)).left(px(40.)).right(px(40.)).text_center().child(rise(words(r.i18n.tv("rp.style.kicker", &[("name", &a.label)]), 26. * u, FontWeight::BOLD, c(pal::TEXT)).truncate(), t, 0.1)),
        )
        .child(
            div()
                .absolute()
                .top(px(floor + 92. * u))
                .left_0()
                .right_0()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(10. * u))
                .child(div().opacity(ease_out(part(t, land + beat(), 0.1))).child(name))
                .when(!st.style_line.is_empty(), |el| el.child(rise(words(st.style_line.clone(), 20. * u, FontWeight::SEMIBOLD, c(pal::TEXT2)).max_w(px(room)).truncate(), t, land + beat() * 2.)))
                .child(div().flex().gap(px(10. * u)).children(chips)),
        )
        .into_any_element()
}

/// The player card of the account told of.
pub(super) fn card_spec(r: &Root, s: &State) -> Option<RecapCard> {
    let a = s.account()?;
    let st: &ReplayStory = &a.story;
    let top = st.top.first();
    let mut stats = Vec::new();
    if st.top_share > 0 {
        stats.push(RecapStat { value: r.i18n.tv("rp.card.top", &[("p", &st.top_share.to_string())]), label: top.map(|g| g.name.clone()).unwrap_or_default() });
    } else if let Some(g) = top {
        stats.push(RecapStat { value: "#1".into(), label: g.name.clone() });
    }
    // (A long kind, "Roleplay & Avatar Sim", has no room in its box: how many players it beats stands there.)
    if !st.genre.is_empty() && st.genre.chars().count() <= 11 {
        stats.push(RecapStat { value: st.genre.clone(), label: r.tr("rp.card.genre") });
    } else if st.games_over > 0 {
        stats.push(RecapStat { value: format!("{}%", st.games_over), label: r.tr("rp.card.over") });
    }
    if let Some((y, ..)) = day(&st.joined) {
        stats.push(RecapStat { value: y.to_string(), label: r.tr("rp.card.joined") });
    }
    let games = r.i18n.tn("rc.s.chip.games", st.games_played, &[]);
    // (Without a play style the most played game's name stands there; without a count, the year.)
    Some(RecapCard {
        brand: "BLOXKEEP".into(),
        title: format!("{NAME} {}", st.year),
        art: top.and_then(|g| s.covers.get(&g.universe_id).or_else(|| s.icons.get(&g.universe_id))).cloned().unwrap_or_default(),
        face: s.face(a),
        name: a.label.clone(),
        sub: if st.style_line.is_empty() { top.map(|g| g.name.clone()).unwrap_or_default() } else { st.style_line.clone() },
        persona: if st.style.is_empty() { top.map(|g| g.name.clone()).unwrap_or_default() } else { st.style.clone() },
        mark: "starFill".into(),
        big: if st.games_played > 0 { games } else { st.year.to_string() },
        stats,
    })
}

// The player card to keep, and the other accounts' faces to tell of next.
fn share(r: &Root, x: &Recap, s: &State, t: f32, w: f32, h: f32, u: f32, window: &Window, cx: &mut Context<Root>) -> AnyElement {
    let Some(spec) = card_spec(r, s) else { return div().into_any_element() };
    let all = &s.data.accounts;
    let from = s.from.min(all.len().saturating_sub(1)) / FACES * FACES;
    let turn = |id: &'static str, mark: &'static str, to: Option<usize>, cx: &mut Context<Root>| {
        let b = hot(id).size(px(H_S)).rounded_full().flex().items_center().justify_center().child(icon(mark, 16., ca(pal::TEXT, if to.is_some() { 0.9 } else { 0.25 })));
        match to {
            Some(to) => b.cursor_pointer().on_click(cx.listener(move |r, _, _, cx| {
                cx.stop_propagation();
                let Some(x) = r.recap.as_mut() else { return };
                let seq = x.seq;
                if let Some(s) = x.replay.as_mut() {
                    s.from = to;
                }
                pictures(r, seq, cx);
                want_solid(r, seq, cx);
                cx.notify();
            })),
            None => b.on_click(|_, _, cx| cx.stop_propagation()),
        }
    };
    // (Five in a row, whatever the window.)
    let face = (280. * u.min(1.2) - 4. * 8.) / 5. - 6.;
    let faces: Vec<AnyElement> = all
        .iter()
        .enumerate()
        .skip(from)
        .take(FACES)
        .map(|(i, a)| {
            let on = i == s.who;
            let tip = a.label.clone();
            div()
                .id(SharedString::from(format!("rp-who-{i}")))
                .cursor_pointer()
                .p(px(3.))
                .rounded(px(15.))
                .bg(c(if on { pal::FACE } else { pal::PANEL }))
                .child(face_tile(&s.face(a), face.floor() - 1., 12., pal::IVORY, cx))
                .tooltip(move |_, cx| cx.new(|_| Tip(SharedString::from(tip.clone()))).into())
                .on_click(cx.listener(move |r, _, _, cx| {
                    cx.stop_propagation();
                    tell(r, i, cx);
                }))
                .into_any_element()
        })
        .collect();
    let many = all.len() > FACES;
    let end = (from + FACES).min(all.len());
    let pager = many.then(|| {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(turn("rp-who-back", "chevronLeft", from.checked_sub(FACES), cx))
            .child(div().text_size(px(T_M)).font_features(tnum()).text_color(c(pal::TEXT2)).child(format!("{}–{} / {}", from + 1, end, all.len())))
            .child(turn("rp-who-next", "chevronRight", (end < all.len()).then_some(end), cx))
    });
    let under = (all.len() > 1 || s.data.asking).then(|| {
        div()
            .pt(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .when(all.len() > 1, |el| el.child(div().text_size(px(T_M)).font_weight(FontWeight::BOLD).text_color(c(pal::TEXT2)).child(r.tr("rp.others"))).child(div().flex().flex_wrap().gap(px(8.)).children(faces)))
            .children(pager)
            .when(s.data.asking && s.data.left > 0, |el| el.child(div().text_size(px(T_M)).text_color(c(pal::MUTED)).child(r.i18n.tn("rp.asking", s.data.left, &[]))))
            .into_any_element()
    });
    share_page(r, x, &spec, under, t, w, h, u, window, cx)
}

/// What stands in the window's middle before there is a Replay to tell: still asking, or none.
pub(super) fn waiting(r: &Root, s: &State, failed: bool, t: f32) -> AnyElement {
    if failed {
        return message(r, "rp.failed", t);
    }
    // (year 0 and no round going on: Roblox has answered, or no account can be asked for.)
    if !s.data.asking && (s.data.without > 0 || s.data.unasked > 0) {
        return message(r, if s.data.without > 0 { "rp.none" } else { "rp.signedOut" }, t);
    }
    if !s.data.asking && t > 4. {
        return message(r, "rp.failed", t);
    }
    let p = (t * 2.2).sin() * 0.5 + 0.5;
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .child(div().text_size(px(T_SEC)).text_color(white(0.66)).opacity(0.5 + p * 0.5).child(r.tr("rp.loading")))
        .when(s.data.left > 0, |el| el.child(div().text_size(px(T_M)).text_color(white(0.5)).child(r.i18n.tn("rp.asking", s.data.left, &[]))))
        .into_any_element()
}

// ───────────────────────────── where it is offered ─────────────────────────────

/// The Replay's banner on Home, and the last year there is one of.
#[derive(Default)]
pub struct Offer {
    asked: bool,
    /// The year of the Replays kept (0: none known), offered in Statistics and on the Recap's last page.
    pub year: i32,
    accounts: i64,
    faces: Vec<String>,
    /// The colour of the first told account's play style; known (or not to be had) once `ready`.
    tone: Option<u32>,
    ready: bool,
}

/// The Replay year put away on Home.
const DONE_PREF: &str = "replaySeen";

/// Learns, once the vault is open, whether there are Replays to offer; again while Roblox is still being asked.
pub fn announce(r: &mut Root, cx: &mut Context<Root>) {
    if r.locked() || !r.has_state() {
        // (Another vault may be opened next, with other accounts.)
        r.recap_home.replay = Offer::default();
        return;
    }
    if r.recap_home.replay.asked {
        return;
    }
    let Some(link) = r.link.clone() else { return };
    r.recap_home.replay.asked = true;
    let rx = link.typed::<ReplayData>(Cmd::Replay);
    answer(rx, cx, move |r, got, cx| {
        let Ok(Ok(v)) = got else { return };
        if r.locked() {
            return;
        }
        let o = &mut r.recap_home.replay;
        let news = (o.year, o.accounts) != (v.year, v.accounts.len() as i64);
        (o.year, o.accounts) = (v.year, v.accounts.len() as i64);
        if v.asking {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(10)).await;
                let _ = this.update(cx, |r, cx| {
                    r.recap_home.replay.asked = false;
                    announce(r, cx);
                });
            })
            .detach();
        }
        if !news {
            return;
        }
        cx.notify();
        // (The banner waits for its colour, so it comes in it instead of changing to it.)
        let back = v.accounts.get(first_told(&v.accounts)).map_or(0, |a| a.story.stage.back);
        let rx = crate::roblox::run(move || Some(style_tone(back).filter(|_| back > 0)));
        answer(rx, cx, move |r, got, cx| {
            let o = &mut r.recap_home.replay;
            o.tone = got.ok().flatten().flatten().or(o.tone);
            o.ready = true;
            cx.notify();
        });
        let users: Vec<i64> = v.accounts.iter().map(|a| a.user_id).filter(|u| *u > 0).take(4).collect();
        let rx = crate::roblox::run(move || {
            let got = crate::roblox::busts(&users);
            Some(users.iter().filter_map(|u| got.get(u).cloned()).collect::<Vec<String>>())
        });
        answer(rx, cx, move |r, got, cx| {
            if let Some(urls) = got.ok().flatten() {
                r.recap_home.replay.faces = urls;
                cx.notify();
            }
        });
    });
}

/// The banner while the year's Replays are out, and whether it stays (it hasn't been put away).
pub(super) fn banner(r: &Root) -> Option<(BannerLook, bool)> {
    let o = &r.recap_home.replay;
    let (_, m, _) = crate::time::civil((crate::time::now_secs() + crate::time::utc_offset_secs()).div_euclid(86_400));
    if o.year == 0 || !o.ready || r.locked() || !bk_base::replay::in_season(m as u32) {
        return None;
    }
    let look = BannerLook {
        ground: o.tone.map_or(pal::BLUE, |t| ground_of(t).0),
        kicker: NAME.to_uppercase(),
        title: r.i18n.tv("rp.ready", &[("year", &o.year.to_string())]),
        line: r.i18n.tn("rp.all.sub", o.accounts, &[]),
        faces: o.faces.clone(),
    };
    Some((look, crate::prefs::get(DONE_PREF).and_then(|v| v.as_i64()) != Some(o.year as i64)))
}

/// Puts the banner away for this year.
pub(super) fn banner_done(r: &Root) {
    crate::prefs::set(DONE_PREF, json!(r.recap_home.replay.year));
}

#[cfg(test)]
mod tests {
    // (By name: everything of GPUI's would bring its own #[test].)
    use super::{Page, ReplayAccount, ReplayGame, ReplaySlide, ReplayStory, State, age, day, oldest, pages_of, shared, skyline};

    fn account(user_id: i64, joined: &str, played: i64, top: &[i64]) -> ReplayAccount {
        ReplayAccount {
            user_id,
            label: format!("U{user_id}"),
            story: ReplayStory {
                year: 2026,
                joined: joined.into(),
                games_played: played,
                top: top.iter().map(|u| ReplayGame { universe_id: *u, name: format!("G{u}") }).collect(),
                ..ReplayStory::default()
            },
            ..ReplayAccount::default()
        }
    }

    #[test]
    fn dark_words_read_on_every_styles_colour() {
        for tone in [0x4d7be0, 0x2fb35a, 0x8a3fe0, 0xd9364f, 0xe08a2f, 0xd7c93a, 0x35b9c4, 0x1a1ae6] {
            let (ground, edge) = super::ground_of(tone);
            assert!(super::super::contrast(ground, super::pal::INK) >= 6.4, "{tone:06x} -> {ground:06x}");
            assert!(super::super::contrast(ground, edge) > 1.5, "{ground:06x} on {edge:06x}");
            let blocks = super::super::blocks_on(ground);
            assert!(blocks.iter().all(|b| b.0 != ground) && blocks[0] != blocks[1] && blocks[1] != blocks[2]);
        }
        assert_eq!(super::super::blocks_on(super::pal::FACE).map(|b| b.0), [super::pal::GREEN, super::pal::BLUE, super::pal::RED]);
        assert_eq!(super::super::blocks_on(super::pal::BLUE).map(|b| b.0), [super::pal::GREEN, super::pal::FACE, super::pal::RED]);
    }

    #[test]
    fn finds_what_stands_out_among_the_accounts() {
        let all = [account(1, "2019-05-02", 6, &[7, 8]), account(2, "", 40, &[8]), account(3, "2016-01-30", 40, &[8, 7]), account(4, "2024-01-01", 0, &[])];
        assert_eq!(oldest(&all).map(|a| a.user_id), Some(3));
        assert_eq!(shared(&all).map(|(g, n)| (g.universe_id, n)), Some((8, 2)));
        assert!(shared(&all[..2]).is_none(), "each its own game");
        assert!(oldest(&[]).is_none());
    }

    #[test]
    fn stands_the_highest_tower_in_the_middle() {
        let all: Vec<ReplayAccount> = [5, 40, 12, 30, 1].iter().enumerate().map(|(i, n)| account(i as i64, "", *n, &[])).collect();
        assert_eq!(skyline(&all, 8).iter().map(|a| a.story.games_played).collect::<Vec<_>>(), [5, 30, 40, 12, 1]);
        assert_eq!(skyline(&all, 3).iter().map(|a| a.story.games_played).collect::<Vec<_>>(), [30, 40, 12]);
        assert!(skyline(&[], 8).is_empty());
    }

    #[test]
    fn counts_years_from_the_day_itself() {
        let today = crate::time::days_from_civil(2026, 12, 22);
        assert_eq!(age((2019, 12, 22), today), (7, 2557));
        assert_eq!(age((2019, 12, 23), today).0, 6);
        assert_eq!(age((2026, 10, 11), today), (0, 72));
        assert_eq!(age((2027, 1, 1), today), (0, 0));
        assert_eq!((day("2026-10-11"), day(""), day("soon")), (Some((2026, 10, 11)), None, None));
    }

    #[test]
    fn has_a_page_only_for_what_roblox_told() {
        let mut s = State::default();
        assert_eq!(pages_of(&s), [Page::Intro, Page::Share]);
        s.data.accounts = vec![account(1, "2019-05-02", 6, &[7, 8])];
        assert_eq!(pages_of(&s), [Page::Intro, Page::Joined, Page::Played, Page::TopGame, Page::TopFive, Page::Share]);
        s.data.accounts.push(account(2, "", 0, &[7]));
        s.who = 1;
        assert_eq!(pages_of(&s), [Page::Intro, Page::Together, Page::TopGame, Page::Share]);
        s.data.accounts[1].story.more = vec![ReplaySlide::default(); 2];
        s.data.accounts[1].story.style = "X".into();
        assert_eq!(pages_of(&s)[3..], [Page::Told, Page::Told, Page::Style, Page::Share]);
    }
}
