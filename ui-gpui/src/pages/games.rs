// Games: the games Bloxkeep's bot names (each with its wiki, some with news or a price list) as cards in their own
// pictures: yours first (followed, news unread, played here), then the popular ones. Opened, a game has its page: its
// picture with Follow and its roblox.com page on top, Roblox's figures under it, then Overview (your accounts in it
// over 7 days, the hours it is quiet, what it is: the old Game info), its News, Prices and Wiki. Since 2026-11-09 the
// old Game info page lives here (Home opens a game on it). The rules are GamesView.tsx's: a game shows only with the
// wiki the bot names; the commands are the app's (wikiGames, feedCards, playedGames, gameLooks, gameDetails, wikiGame,
// feedFollow, feedRead, feedSeen, wikiOpen, openGamePage, feedOpen, launch).
use bk_base::cmd::Cmd;
use bk_base::reply::GameDetails;
use bk_base::state::{FeedGameDto, RadarDto};
use std::collections::{HashMap, HashSet};

use gpui_kit::component::carousel::CarouselState;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{prelude::*, *};
use crate::shell::AccountDto;
use serde_json::{Value, json};
use crate::val::s;
use crate::val::int;
use crate::ask::{answer, reply};

use crate::{
    images,
    kit::*,
    pages::{Page, home::clean},
    roblox,
    shell::{HomeTab, Root},
    theme::*,
};

mod corner;
mod cards;
pub(crate) mod one_game;

/// A country's name from its two-letter code, in the app's language.
pub fn country_name(root: &Root, cc: &str) -> String {
    one_game::country(root, cc)
}
mod news;
mod prices;
pub(crate) use corner::*;
pub(crate) use cards::*;
pub(crate) use one_game::*;
use news::*;
use prices::*;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Overview,
    News,
    Prices,
    /// The game's passes (pages/passes.rs).
    Passes,
    /// Its badges, and which accounts have them (pages/badges.rs).
    Badges,
    /// Its private servers the accounts can join (pages/servers.rs).
    Servers,
    /// Its wiki, read here (pages/wiki.rs).
    Wiki,
    /// Its codes (giftcodes), working and expired: a tab of its own (on the overview it was), there once a list
    /// has the game.
    Codes,
}

/// The game open on the page: a card's id (the bot's), or "place:N" for one opened from Home that the bot doesn't name.
#[derive(Clone)]
pub struct Open {
    pub id: String,
    pub place: i64,
    pub name: String,
}

/// What Games shows: the games, the friends (pages/friends.rs), the avatar (pages/avatar.rs), the profile with its
/// Robux and communities, the Marketplace (both pages/profile.rs), or the inbox: messages, notifications and the Robux
/// lines (pages/inbox.rs). One place for what the Roblox app has, so the rail keeps its few buttons; what comes next
/// of Roblox's joins this switch.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Games,
    Friends,
    Avatar,
    Profile,
    Shop,
    Inbox,
    /// The account's own settings (pages/rsettings.rs).
    Settings,
    /// Mods for the Roblox client, for every account (pages/mods.rs).
    Mods,
    /// The private servers the accounts own, all of them together (pages/owned.rs).
    Servers,
    /// The account's communities, a list and the one picked (pages/communities.rs).
    Communities,
}

thread_local! {
    /// Where each view's pill stood in the capsule as it was last drawn (its left from the capsule's, its width):
    /// the yellow under the chosen one goes there.
    static VIEW_SPOTS: std::cell::RefCell<Vec<(f32, f32)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// The capsule's width with its widest name out and nothing open beside it (NaN before it is first made): it
    /// stands where that width would be centred, so its left and the pills before the chosen one keep their places
    /// whichever view is chosen, and what grows (a longer name, the moment) grows to the right.
    static STEADY_W: std::cell::Cell<f32> = const { std::cell::Cell::new(f32::NAN) };
    /// The yellow's own spring (left, width, their speeds, when last stepped): kept here, as the capsule is drawn anew
    /// by each view's header.
    static SLIDE: std::cell::Cell<Option<(f32, f32, f32, f32, std::time::Instant)>> = const { std::cell::Cell::new(None) };
    /// How open each pill is (0 an icon, 1 its name out), with its speed, on a spring of its own, and each name's width
    /// as measured once it was all out: the pill closing and the one opening change together, so the pills between
    /// them slide instead of jumping (the closing one lost its name at once, and every pill after it jumped by that much
    /// in one frame while the other grew).
    static OPEN: std::cell::RefCell<PillsOpen> = const { std::cell::RefCell::new(PillsOpen { o: Vec::new(), v: Vec::new(), name_w: Vec::new(), at: None }) };
}

struct PillsOpen {
    o: Vec<f32>,
    v: Vec<f32>,
    name_w: Vec<f32>,
    at: Option<std::time::Instant>,
}

/// Each pill stepped on toward open (the chosen one) or shut; how open each is now, each name's width (measured, or
/// guessed from its letters until it is), and whether any still moves. The first drawing starts at rest.
fn pills_open(chosen: usize, names: &[usize]) -> (Vec<f32>, Vec<f32>, bool) {
    OPEN.with(|p| {
        let mut p = p.borrow_mut();
        let n = names.len();
        let now = std::time::Instant::now();
        if p.o.len() != n {
            p.o = (0..n).map(|i| if i == chosen { 1. } else { 0. }).collect();
            p.v = vec![0.; n];
            p.name_w = vec![0.; n];
            p.at = Some(now);
        }
        let dt = p.at.map_or(0., |a| now.duration_since(a).as_secs_f32());
        p.at = Some(now);
        let mut moving = false;
        for i in 0..n {
            // (On a scale of 100, so spring_step's rest test fits; nearly critically damped: no bounce in the widths.)
            let (mut x, mut v) = (p.o[i] * 100., p.v[i] * 100.);
            moving |= spring_step(&mut x, &mut v, if i == chosen { 100. } else { 0. }, 300., 33., dt);
            p.o[i] = x / 100.;
            p.v[i] = v / 100.;
        }
        let widths = (0..n).map(|i| if p.name_w[i] > 0. { p.name_w[i] } else { names[i] as f32 * 8.2 + 4. }).collect();
        (p.o.iter().map(|o| o.clamp(0., 1.)).collect(), widths, moving)
    })
}

/// The chosen pill's name measured, once it is all out (the pill's width less its padding, icon and gap).
fn note_name_w(i: usize, w: f32) {
    OPEN.with(|p| {
        if let Some(x) = p.borrow_mut().name_w.get_mut(i) {
            *x = w.max(0.);
        }
    });
}

/// The yellow stepped on toward `to` (left, width) on a spring that hardly passes it (past by a tenth of the way, as a
/// looser one went, it left the chosen pill's icon and first letter outside it); true while it still moves.
fn slide_to(to: (f32, f32)) -> ((f32, f32), bool) {
    let now = std::time::Instant::now();
    let (mut x, mut w, mut vx, mut vw, at) = SLIDE.with(|s| s.get()).unwrap_or((to.0, to.1, 0., 0., now));
    let dt = now.duration_since(at).as_secs_f32();
    let moving = spring_step(&mut x, &mut vx, to.0, 260., 28., dt) | spring_step(&mut w, &mut vw, to.1, 260., 28., dt);
    SLIDE.with(|s| s.set(Some((x, w, vx, vw, now))));
    ((x, w), moving)
}

/// `x` (at speed `v`) carried `dt` seconds on toward `to` by a spring (stiffness `k`, damping `d`), in 2 ms steps and
/// at most 50 ms at once (a frame late after a pause doesn't throw it); true while it still moves, else it is put at
/// `to`, at rest.
fn spring_step(x: &mut f32, v: &mut f32, to: f32, k: f32, d: f32, dt: f32) -> bool {
    let mut dt = dt.min(0.05);
    while dt > 0. {
        let h = dt.min(0.002);
        *v += (-k * (*x - to) - d * *v) * h;
        *x += *v * h;
        dt -= h;
    }
    let moving = (*x - to).abs() > 0.3 || v.abs() > 4.;
    if !moving {
        (*x, *v) = (to, 0.);
    }
    moving
}

thread_local! {
    /// The capsule's moment as drawn: the one shown (kept after it ends, to close with), its own width as last laid
    /// out, and the box's width on its spring (width, speed, when last stepped).
    static LIVE_BOX: std::cell::RefCell<LiveBox> = const { std::cell::RefCell::new(LiveBox { shown: None, own: 0., w: 0., v: 0., at: None }) };
    /// What the moment adds to the capsule's width for the page beside it (`island_width`): opening, its whole width
    /// at once (the page makes room before it has grown into it); closing, the width still shown (the page takes the
    /// room back once it is gone). And whether it is still moving.
    static LIVE_ROOM: std::cell::Cell<(f32, bool)> = const { std::cell::Cell::new((0., false)) };
}

struct LiveBox {
    shown: Option<Live>,
    own: f32,
    w: f32,
    v: f32,
    at: Option<std::time::Instant>,
}

/// The header's switch between them, as one black capsule in the middle of the header (Apple's Dynamic Island for
/// its manner). Plain line icons; the one shown opens into its name, which slides out as the capsule grows; beside
/// the others, what waits there now (friends in a game, unread messages, a watched thing that changed). A name
/// shows on hover.
pub fn views(root: &Root, cx: &mut Context<Root>) -> impl IntoElement {
    let in_game = match &root.friends.list {
        Some(Ok(l)) => l.iter().filter(|f| f.kind == 2).count(),
        _ => 0,
    };
    // Each count stands in one place only, as on roblox.com: the unread messages here, the notifications on the bell, the
    // games' unread news on the games; the rail's Roblox button adds them up (shell.rs). The messages used to be counted
    // on the bell and here at once, and the news only on the rail, found nowhere inside.
    let unread = root.games.corner.unread.1.max(0) as usize;
    let news = root.state.feeds.unread.max(0) as usize;
    let fresh = root.profile.watch.iter().any(|w| w.fresh);
    // (view, icon, words, a count beside it and its colour, a dot)
    let items: [(View, &str, &str, usize, u32, bool); 10] = [
        (View::Games, "grid", "news.title", news, FACE, false),
        (View::Friends, "users", "nav.friends", in_game, OK, false),
        (View::Avatar, "user", "nav.avatar", 0, OK, false),
        (View::Profile, "userGo", "nav.profile", 0, OK, false),
        (View::Communities, "shield", "nav.communities", 0, OK, false),
        (View::Shop, "tag", "nav.shop", 0, OK, fresh),
        (View::Inbox, "message", "nav.inbox", unread, FACE, false),
        (View::Servers, "backpack", "inv.title", 0, OK, false),
        (View::Mods, "layers", "nav.mods", 0, OK, false),
        (View::Settings, "sliders", "nav.settings", 0, OK, false),
    ];
    let this = cx.entity().downgrade();
    let live = live_part(root, cx);
    // (The capsule is of the theme's own shade, and what stands on it of the theme's text.)
    let on_island = |a: f32| ca(TEXT, a);
    // The chosen view's yellow: one pill under them all that slides (and stretches) to the one chosen, where it was
    // last drawn; it follows as that one opens into its name. Before the first drawing each chosen pill is yellow itself.
    let chosen = items.iter().position(|it| it.0 == root.games.view).unwrap_or(0);
    let names: Vec<SharedString> = items.iter().map(|it| root.tr(it.2).into()).collect();
    let (open, name_w, opening) = pills_open(chosen, &names.iter().map(|n| n.chars().count()).collect::<Vec<_>>());
    let all_out = open.get(chosen).is_some_and(|o| *o > 0.999);
    // (A pill shut: its padding and icon, and its count beside them; open: the wider padding, the icon, the gap and the
    // name, its count gone.)
    let shut: Vec<f32> = items.iter().map(|it| 36. + if it.3 > 0 { 6. + (if it.3 > 99 { 3 } else { it.3.to_string().len() }) as f32 * 9. + 2. } else { 0. }).collect();
    let widest = (0..items.len()).map(|j| 50. + name_w.get(j).copied().unwrap_or(150.) - shut[j]).fold(0., f32::max);
    STEADY_W.set(8. + 2. * (items.len() - 1) as f32 + shut.iter().sum::<f32>() + widest);
    let spots = VIEW_SPOTS.with(|s| s.borrow().clone());
    let (at, moving) = match spots.get(chosen) {
        Some(&to) => {
            let (at, moving) = slide_to(to);
            (Some(at), moving || opening)
        }
        None => (None, opening),
    };
    // (It goes a little past where it lands and back, but never out of the capsule: held to the first pill's left and
    // the last one's right.)
    let inside = spots.first().zip(spots.last()).map(|(a, b)| (a.0, b.0 + b.1));
    let at = at.map(|(x, w)| match inside {
        // (Whole at either end: cut short there, it left the last one's icon and first letter outside it.)
        Some((lo, hi)) => {
            let w = w.min(hi - lo);
            (x.min(hi - w).max(lo), w)
        }
        None => (x, w),
    });
    let slider = at.map(|(x, w)| div().absolute().top(px(4.)).left(px(x)).w(px(w.max(0.))).h(px(H_M)).rounded_full().bg(c(FACE)));
    let sliding = slider.is_some();
    // How much of each pill the yellow lies under now: its icon turns dark as much (iOS's segmented control).
    let under = move |i: usize| -> f32 {
        match (at, spots.get(i)) {
            (Some((x, w)), Some(&(l, pw))) if pw > 0. => ((x + w).min(l + pw) - x.max(l)).max(0.) / pw,
            _ => 0.,
        }
    };
    div()
        .relative()
        .on_children_prepainted(move |bounds, window, _| {
            if moving {
                window.request_animation_frame();
            }
            // The pills follow the slider (its own box first, when there is one); `live` may come after them.
            let pills = &bounds[usize::from(sliding)..];
            let Some(first) = pills.first() else { return };
            // (The chosen one all out: its name is as wide as the pill less 14 each side, the icon and the gap.)
            if all_out {
                if let Some(b) = pills.get(chosen) {
                    note_name_w(chosen, f32::from(b.size.width) - 28. - 16. - 6.);
                }
            }
            let origin = first.left() - px(4.);
            let now: Vec<(f32, f32)> = pills.iter().take(10).map(|b| (f32::from(b.left() - origin), f32::from(b.size.width))).collect();
            let moved = VIEW_SPOTS.with(|s| {
                let mut s = s.borrow_mut();
                let moved = *s != now;
                *s = now;
                moved
            });
            // (A frame being drawn can't be refreshed: the part it is in is asked for the next one.)
            if moved {
                window.request_animation_frame();
            }
            // A page laid out by the capsule's width (`beside_island`) is drawn again once it stands still at another
            // width: the capsule moves in a part of its own, not the page's.
            let live_moving = LIVE_ROOM.get().1;
            if !moving
                && !moved
                && let Some(w) = island_width()
                && (w > PAGE_ISLAND_W.get() + 0.5 || (!live_moving && (w - PAGE_ISLAND_W.get()).abs() > 0.5))
            {
                crate::shell::parts::page_next_frame(window);
            }
        })
        .id("rbx-view").flex().flex_none().items_center().gap(px(2.)).h(px(H_M + 8.)).p(px(4.)).rounded_full().bg(island_ground())
        .children(slider)
        .children(items.into_iter().enumerate().map(
        move |(i, (view, ic, _words, n, tone, dot))| {
            let on = root.games.view == view;
            let this = this.clone();
            let name = names[i].clone();
            // How far its name is out, and its count in (the two trade places as the pill opens and shuts).
            let o = open.get(i).copied().unwrap_or(if on { 1. } else { 0. });
            let nw = name_w.get(i).copied().unwrap_or(150.);
            hot(("rbx-view", i))
                .h(px(H_M))
                .flex()
                .flex_none()
                .items_center()
                .rounded_full()
                .px(px(10. + 4. * o))
                .relative()
                .text_size(px(T_M))
                .font_weight(FontWeight::SEMIBOLD)
                // (The view shown: Bloxkeep's yellow, as every chosen pill.)
                .map(|d| match (on, sliding) {
                    (true, true) => d.tones(ca(WHITE, 0.), ca(WHITE, 0.)).text_color(crate::theme::on_text()),
                    (true, false) => d.tones(c(FACE), c(FACE)).text_color(crate::theme::on_text()),
                    _ => d.tones(on_island(0.), on_island(0.1)).cursor_pointer(),
                })
                // (Its icon turns dark as the yellow comes under it, and light again as it leaves.)
                .child(icon(ic, 16., if sliding { mix(on_island(0.7), crate::theme::on_text(), under(i).clamp(0., 1.)) } else if on { crate::theme::on_text() } else { on_island(0.7) }))
                .when(o > 0.002, |d| {
                    // (All out, it takes its own width, which is measured then; on its way, as much of that as it is open.)
                    d.child(div().ml(px(6. * o)).when(!(on && o > 0.999), |d| d.max_w(px(nw * o))).overflow_hidden().whitespace_nowrap().opacity(o).child(name.clone()))
                })
                .when(n > 0 && o < 0.998, |d| {
                    let words = if n > 99 { "99+".to_string() } else { n.to_string() };
                    let cw = words.len() as f32 * 9. + 2.;
                    d.child(
                        div()
                            .ml(px(6. * (1. - o)))
                            .max_w(px(cw * (1. - o)))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .opacity(1. - o)
                            .text_size(px(T_S))
                            .font_weight(FontWeight::BOLD)
                            .font_features(tnum())
                            .text_color(c(tone))
                            .child(words),
                    )
                })
                .when(!on && dot, |d| d.child(div().absolute().top(px(6.)).right(px(6.)).size(px(5.)).rounded_full().bg(c(OK))))
                .when(!on, |d| d.tooltip(move |_, cx| cx.new(|_| Tip(name.clone())).into()))
                .on_click(move |_, _, cx| {
                    let _ = this.update(cx, |r, cx| {
                        // The inbox's count is its unread messages: it opens on them, not on the chats it was last
                        // on.
                        if view == View::Inbox && n > 0 {
                            r.inbox.tab = 1;
                        }
                        r.games.view = view;
                        r.games.home_library = None;
                        r.friends.menu = false;
                        cx.notify();
                    });
                })
        },
    ))
    .children(live)
}

/// The capsule's moment: something happening now that it opens for, in place (a friend went into a game, a watched
/// thing got cheaper, a mod is going in). It shows a few seconds, or while `busy`, then the capsule closes again.
#[derive(Clone)]
pub struct Live {
    pub key: String,
    /// A picture (a friend's face, the thing), "" for the icon in its tone.
    pub pic: String,
    pub round: bool,
    pub icon: &'static str,
    pub tone: u32,
    pub title: String,
    pub sub: String,
    pub act: Option<LiveAct>,
    pub busy: bool,
    pub at: std::time::Instant,
}

/// What clicking the moment does.
#[derive(Clone)]
pub enum LiveAct {
    /// Join the friend's server as the account looked through.
    Join { acc: String, place: i64, job: String, user: i64, name: String },
    /// Marketplace › Watching.
    Watching,
    /// Mods › Installed.
    Mods,
}

/// How long a moment stays open.
pub const LIVE_FOR: std::time::Duration = std::time::Duration::from_secs(7);

/// The capsule opens for `l` (in place of one before it); it closes by itself after LIVE_FOR unless busy.
pub fn live_show(r: &mut Root, l: Live, cx: &mut Context<Root>) {
    let key = l.key.clone();
    let busy = l.busy;
    r.games.live = Some(l);
    cx.notify();
    if !busy {
        live_close_later(key, cx);
    }
}

fn live_close_later(key: String, cx: &mut Context<Root>) {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(LIVE_FOR + std::time::Duration::from_millis(60)).await;
        let _ = this.update(cx, |r, cx| {
            if r.games.live.as_ref().is_some_and(|l| l.key == key && !l.busy && l.at.elapsed() >= LIVE_FOR) {
                r.games.live = None;
                cx.notify();
            }
        });
    })
    .detach();
}

/// A busy moment done: said for a few seconds more with its outcome (icon, tone, words), then closed.
pub fn live_done(r: &mut Root, key: &str, icon: &'static str, tone: u32, sub: String, act: Option<LiveAct>, cx: &mut Context<Root>) {
    let Some(l) = r.games.live.as_mut().filter(|l| l.key == key) else { return };
    l.busy = false;
    l.icon = icon;
    l.tone = tone;
    l.pic = String::new();
    l.sub = sub;
    l.act = act;
    l.at = std::time::Instant::now();
    cx.notify();
    live_close_later(key.to_string(), cx);
}

/// The open moment, drawn inside the capsule after the views: its picture, who or what, what happened, and its one
/// action. It slides out as the capsule grows.
fn live_part(root: &Root, cx: &mut Context<Root>) -> Option<AnyElement> {
    // The box opens to the moment's own width and closes to nothing on a spring (critically damped: it doesn't open
    // past its words), the last moment still in it as it closes; a new one in place of another changes width from
    // where it stands. Its own width comes from its last layout (nothing yet: it opens from 0).
    let open = root.games.live.as_ref().filter(|l| l.busy || l.at.elapsed() < LIVE_FOR || (cfg!(feature = "shot") && std::env::var_os("BLOXKEEP_SHOT_LIVE_SHUT").is_none())).cloned();
    // The room the row leaves it: the capsule moved as far left as it goes (island_left), less what stands at its right
    // (the search box at its least). In a small window the capsule stands in the row's line and takes its own room.
    let room = {
        let (row, steady) = (ROW_W.get(), STEADY_W.get());
        if row.is_nan() || steady.is_nan() { f32::INFINITY } else { row - crate::theme::PAGE_X - SEARCH_LEAST - BESIDE_GAP - LEFT_LEAST - steady }
    };
    // (Too little for a face, a few letters and its button: not shown.)
    let open = open.filter(|_| room >= 120.);
    let now = std::time::Instant::now();
    let (l, w, own, moving) = LIVE_BOX.with(|b| {
        let mut b = b.borrow_mut();
        let opening = open.is_some();
        if let Some(l) = open {
            b.shown = Some(l);
        }
        let dt = b.at.map_or(0., |at| now.duration_since(at).as_secs_f32());
        let to = if opening { b.own } else { 0. };
        let (mut w, mut v) = (b.w, b.v);
        // (Still being laid out the first time: kept shut a frame, then it opens to what it measured.)
        #[allow(unused_mut)]
        let mut moving = spring_step(&mut w, &mut v, to, 220., 30., dt) || (opening && b.own == 0.);
        // (A shot draws a few frames only: it shows the moment where the spring ends.)
        #[cfg(feature = "shot")]
        if b.own > 0. {
            (w, v, moving) = (to, 0., false);
        }
        (b.w, b.v, b.at) = (w, v, moving.then_some(now));
        if !opening && !moving {
            b.shown = None;
        }
        LIVE_ROOM.set((if opening { b.own.max(w) } else { w }, moving));
        b.shown.clone().map(|l| (l, w, b.own, moving))
    })?;
    let l = &l;
    let pic = (!l.pic.is_empty()).then(|| crate::images::pic_sq(&l.pic, 24., cx)).flatten();
    let mark = match pic {
        Some(p) => img(p).size(px(24.)).flex_none().map(|p| if l.round { p.rounded_full() } else { p.rounded(px(R_S)) }).into_any_element(),
        // A person without their picture yet: their first letter in a ring, not a coloured icon (it read as a sticker).
        None if l.round => div()
            .size(px(24.))
            .flex_none()
            .rounded_full()
            .bg(ca(WHITE, 0.14))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(T_S))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(TEXT))
            .child(l.title.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default())
            .into_any_element(),
        None => div().size(px(24.)).flex_none().flex().items_center().justify_center().child(icon(l.icon, 16., c(l.tone))).into_any_element(),
    };
    let act = l.act.clone();
    let join = matches!(act, Some(LiveAct::Join { .. }));
    let key = l.key.clone();
    let words = div()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(6.))
        .whitespace_nowrap()
        .text_size(px(T_M))
        // (One size for both: the smaller second half sat lower than the name and looked unfinished.)
        .child(div().min_w_0().flex_shrink_0().max_w(px(160.)).truncate().font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(l.title.clone()))
        .child(div().min_w_0().max_w(px(240.)).truncate().text_color(c(MUTED)).child(l.sub.clone()));
    let mut part = hot("rbx-live")
        // (The hairline before it takes 13 of the room.)
        .when(room.is_finite(), |d| d.max_w(px(room - 13.)))
        .h(px(H_M))
        .pl(px(4.))
        .pr(px(if join { 3. } else { 12. }))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .rounded_full()
        .tones(ca(WHITE, 0.), ca(WHITE, if act.is_some() && !join { 0.06 } else { 0. }))
        .when(act.is_some() && !join, |d| d.cursor_pointer())
        .child(mark)
        .child(words)
        .when(l.busy, |d| {
            // (Going: three dots that breathe in turn, each 0.9 s, in the motion layer (motion.rs): their frames draw
            // the window again, not the page. Still at 0.6 while the window is behind.)
            d.child(div().flex().gap(px(3.)).children((0..3).map(|k| {
                if !looping() {
                    return div().size(px(4.)).rounded_full().bg(c(TEXT_2)).opacity(0.6).into_any_element();
                }
                crate::motion::spot(4., 4., move |b, t, window, _| {
                    let seen = t.map_or(0.6, |t| {
                        let p = (((t / 0.9).fract() + k as f32 / 3.) % 1.) * std::f32::consts::TAU;
                        0.25 + 0.75 * (0.5 + 0.5 * p.sin())
                    });
                    crate::motion::fill_round(window, b, 2., c(TEXT_2).opacity(seen));
                })
                .into_any_element()
            })))
        });
    if let Some(LiveAct::Join { acc, place, job, user, name }) = act.clone() {
        part = part.child(
            // As the chosen view's ground in the same capsule (a white pill was the loudest thing on the page).
            hot("rbx-live-join")
                .ml(px(2.))
                .h(px(H_M - 6.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded_full()
                .tones(ca(WHITE, 0.14), ca(WHITE, 0.22))
                .text_color(c(TEXT))
                .text_size(px(T_S))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .child(root.tr("fr.join"))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.games.live = None;
                    r.launch(Cmd::JoinServer { ids: vec![acc.to_string()], place_id: place, job_id: job.to_string(), force: false, follow: None, follow_user_id: user, follow_name: name.to_string() }, false, cx)
                })),
        );
    } else if let Some(a) = act {
        part = part.on_click(cx.listener(move |r, _, _, cx| {
            match a {
                LiveAct::Watching => {
                    r.games.view = View::Shop;
                    r.profile.watch_view = true;
                    r.profile.watch = crate::itemwatch::list();
                    crate::itemwatch::seen();
                }
                LiveAct::Mods => {
                    r.games.view = View::Mods;
                    r.mods.mine = true;
                }
                LiveAct::Join { .. } => {}
            }
            if r.games.live.as_ref().is_some_and(|l| l.key == key && !l.busy) {
                r.games.live = None;
            }
            cx.notify();
        }));
    }
    let seen = if own > 0. { (w / own).clamp(0., 1.) } else { 0. };
    Some(
        div()
            .overflow_hidden()
            .flex_none()
            .flex()
            .on_children_prepainted(move |bounds, window, _| {
                let Some(b) = bounds.first() else { return };
                let measured = f32::from(b.size.width);
                let changed = LIVE_BOX.with(|x| {
                    let mut x = x.borrow_mut();
                    let changed = (x.own - measured).abs() > 0.5;
                    x.own = measured;
                    if changed && x.at.is_none() {
                        x.at = Some(std::time::Instant::now());
                    }
                    changed
                });
                if moving || changed {
                    window.request_animation_frame();
                }
            })
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    // The box is as wide as the moment less this (a width on the box would squeeze the moment's words
                    // as it lays out, and the moment would never measure its own width); before its first measure,
                    // all of it.
                    .mr(px(-if own > 0. { (own - w).max(0.) } else { 10_000. }))
                    .opacity(seen * seen)
                    // A hairline between the views and the moment: they are two things in one capsule.
                    .child(div().w(px(1.)).h(px(16.)).mx(px(6.)).flex_none().bg(ca(WHITE, 0.14)))
                    .child(part),
            )
            .into_any_element(),
    )
}

/// The room a header `inner` wide (inside its edges, PAGE_X each side) has at the capsule's right, less the gap
/// before what stands there: Games' search box is given no more, or the capsule lay over it (the shots of 2026-11-18).
pub fn beside_island(inner: f32) -> f32 {
    let island = island_width().unwrap_or(410.);
    PAGE_ISLAND_W.set(island);
    let row = inner + 2. * crate::theme::PAGE_X;
    (row - crate::theme::PAGE_X - island_left(row, island) - island - BESIDE_GAP).max(0.)
}

/// Where the capsule `island` wide starts in a header row `width` wide (its edges included): its steady width
/// (STEADY_W) centred while there is room; a wider one (an open moment) moves left so the search box keeps all its
/// width, but no further than the Roblox wordmark (`brand`) and a gap.
fn island_left(width: f32, island: f32) -> f32 {
    let steady = STEADY_W.get();
    let steady = if steady.is_nan() { island } else { steady };
    let centred = (width - steady) / 2.;
    let keeps_search = width - crate::theme::PAGE_X - SEARCH_MOST - BESIDE_GAP - island;
    centred.min(keeps_search).max(LEFT_LEAST).min((width - island).max(0.)).max(0.)
}

/// The furthest left the capsule starts: the page's edge, the wordmark (22 high) and a gap.
const LEFT_LEAST: f32 = crate::theme::PAGE_X + 22. * 5.14 + 24.;
/// Games' search box at its widest (cards.rs).
pub const SEARCH_MOST: f32 = 280.;

/// The capsule's width as it was last drawn.
fn island_width() -> Option<f32> {
    let (live, _) = LIVE_ROOM.get();
    VIEW_SPOTS.with(|s| s.borrow().last().map(|l| l.0 + l.1 + 8. + live))
}

/// What a header row keeps at the capsule's right for its own: Games' search box at its least (cards.rs) and the gap
/// before it. The moment grows no further: past it, the capsule lay over the search box.
pub const SEARCH_LEAST: f32 = 150.;
const BESIDE_GAP: f32 = 12.;

/// Where the capsule stands over a wide page, in the window: its header's row, what of the window the page shows
/// there, and how faded the page is drawn there (it steps in on a fade, `step_in`, and the app comes in on one).
#[derive(Clone, Copy, PartialEq)]
pub struct Slot {
    row: Bounds<Pixels>,
    mask: Bounds<Pixels>,
    opacity: f32,
}

thread_local! {
    /// Where the page last drawn put the capsule (None: it has none, or holds it in line in a small window).
    static SLOT: std::cell::Cell<Option<Slot>> = const { std::cell::Cell::new(None) };
    /// Where the capsule's part last drew it.
    static SLOT_DRAWN: std::cell::Cell<Option<Slot>> = const { std::cell::Cell::new(None) };
    /// The parts' frame's top left in the window (the capsule's part fills the frame).
    static FRAME_AT: std::cell::Cell<Point<Pixels>> = const { std::cell::Cell::new(Point { x: Pixels::ZERO, y: Pixels::ZERO }) };
    /// The capsule's width the page last drawn was laid out by (`beside_island`), NaN when it used none.
    static PAGE_ISLAND_W: std::cell::Cell<f32> = const { std::cell::Cell::new(f32::NAN) };
    /// The width of the header row the capsule is drawn over (NaN: in the row's line, in a small window).
    static ROW_W: std::cell::Cell<f32> = const { std::cell::Cell::new(f32::NAN) };
}

/// The capsule over a header row, in its middle: the row must be `.relative()`.
///
/// Over a wide page the row only keeps its place (`Slot`): the capsule is drawn by a part of the app's own
/// (shell/parts.rs IslandPart, `island_over`) laid over it. Its yellow slides and its pills open over some 40 frames
/// after each click, each one asking for the part it is in to be drawn again: inside the page, that was the whole page
/// every frame (2.5 to 6 ms each in a shot of Avatar and Profile, past a 240 Hz screen's 4.2), now the capsule alone.
pub fn island(root: &Root, cx: &mut Context<Root>) -> impl IntoElement {
    // In a small window it stands in line (the wordmark steps aside, `brand`): centred over the header it lay over
    // the search box and the buttons at the right (860 px wide, 2026-11-15). It takes its room in the row there, so it
    // is the page's own.
    if root.narrow.get() {
        ROW_W.set(f32::NAN);
        return div().flex_none().child(views(root, cx));
    }
    div().absolute().inset_0().child(canvas(|row, window, _| SLOT.set(Some(Slot { row, mask: window.content_mask().bounds, opacity: window.element_opacity() })), |_, _, _, _| {}).size_full())
}

/// The page is being made again: it notes where it puts the capsule as it is laid out (`island`), or nothing.
pub fn slot_reset() {
    SLOT.set(None);
    PAGE_ISLAND_W.set(f32::NAN);
}

/// Last in the page: the capsule's part is drawn again in this frame (it comes after the page) when the page put the
/// capsule elsewhere than the part last drew it, or left it out.
pub fn slot_check(island: EntityId) -> impl IntoElement {
    canvas(
        move |_, window, _| {
            if SLOT.get() != SLOT_DRAWN.get() {
                window.redraw_view_in_frame(island);
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}

/// First in the parts' frame: notes its top left.
pub fn frame_mark() -> impl IntoElement {
    canvas(|b, _, _| FRAME_AT.set(b.origin), |_, _, _, _| {}).absolute().top_0().left_0().size_0()
}

/// The capsule where the page last drawn put it (IslandPart), cut to what of the window the page shows there.
pub fn island_over(root: &Root, cx: &mut Context<Root>) -> Option<AnyElement> {
    let slot = SLOT.get();
    SLOT_DRAWN.set(slot);
    let Slot { row, mask, opacity } = slot?;
    let at = FRAME_AT.get();
    Some(
        div()
            .absolute()
            .left(mask.left() - at.x)
            .top(mask.top() - at.y)
            .w(mask.size.width)
            .h(mask.size.height)
            .overflow_hidden()
            .opacity(opacity)
            .child(
                div()
                    .absolute()
                    .left(row.left() - mask.left())
                    .top(row.top() - mask.top())
                    .w(row.size.width)
                    .h(row.size.height)
                    .flex()
                    .items_center()
                    .map(|d| {
                        // (The row's width first: the moment sizes itself by it.)
                        let w = f32::from(row.size.width);
                        ROW_W.set(w);
                        let v = views(root, cx);
                        d.pl(px(island_left(w, island_width().unwrap_or(STEADY_W.get())))).child(v)
                    }),
            )
            .into_any_element(),
    )
}

/// Roblox's wordmark at the head of its pages; not in a small window, where the view capsule needs its room.
pub fn brand(root: &Root) -> Div {
    let d = div().h(px(38.)).flex().items_center();
    if root.narrow.get() { d } else { d.child(crate::kit::roblox_word(22., c(TEXT))) }
}

/// What the page asked the app for, and what it is showing.
#[derive(Default)]
pub struct Data {
    pub view: View,
    pub home_library: Option<HomeTab>,
    /// The capsule's open moment, if any (Live).
    pub live: Option<Live>,
    /// Over every Roblox page: the account's Robux, what is unread and whether Roblox holds it (corner, held_bar).
    pub corner: Corner,
    pub wiki_games: Option<Vec<Value>>,
    pub wiki_failed: bool,
    pub cards: Option<Vec<bk_base::events::FeedCard>>,
    pub details: HashMap<i64, GameDetails>,
    pub prices: HashMap<String, Value>,
    asked_wiki: bool,
    /// When the list was last asked for again for a game the news brought that it lacked (by its id).
    asked_again: HashMap<String, std::time::Instant>,
    asked_cards: bool,
    asked_details: HashSet<i64>,
    asked_prices: HashSet<String>,
    seen_sent: bool,
    read_sent: Option<String>,
    pub open: Option<Open>,
    /// The view the open game was opened from (the Marketplace's New free, a profile's board): its Back goes there.
    pub back_to: Option<View>,
    pub tab: Tab,
    pub about: bool,
    /// The page of the game's pictures its page's top shows (place, page): the dots over them turn it.
    pub strip: (i64, usize),
    /// Each game's codes (game_codes.rs: Roblox Den and its wiki), by place: None while asked. Whether every working
    /// one is shown (else the first few), and the expired ones.
    pub codes: HashMap<i64, Option<bk_base::reply::GameCodes>>,
    pub codes_all: bool,
    pub codes_old: bool,
    social: Option<GameSocial>,
    community: Option<GameCommunity>,
    /// The game page's scroll (a shot scrolls it down with BLOXKEEP_SHOT_SCROLL).
    pub page_scroll: ScrollHandle,
    join_search: Option<Entity<InputState>>,
    join_scroll: UniformListScrollHandle,
    pub kind: Option<String>,
    /// A game's news: only this source's posts (none: every source).
    pub source: Option<String>,
    /// The news read before the game was shown this time, and when that was: what came after keeps its New mark for
    /// a minute on screen; then the mark moves up to what has been read since.
    pub mark: Option<(String, f64, std::time::Instant)>,
    /// News alerts' words box: the game it holds the words of, the words the app has saved, and (set while drawing)
    /// what it should hold next, which the frame puts in before it draws again.
    pub words_for: Option<String>,
    pub words_saved: String,
    pub words_want: std::cell::RefCell<Option<(String, String)>>,
    /// Roblox's charts and search, asked from here (roblox.rs): whether a chart account is available,
    /// the rows, the row shown, each row's games, the icons, and a search with its answer (None while it runs).
    chart_signed_in: Option<bool>,
    asked_chart_account: bool,
    pub sorts: Option<Result<Vec<roblox::Sort>, String>>,
    asked_sorts: bool,
    pub sort_at: Option<String>,
    /// The charts' filters as Roblox gives them (device, country: None while asked), what is picked in each (Roblox's
    /// option ids; empty: Roblox's own pick), the genre picked (none: every genre; picked here, from the genres the
    /// charts' games carry), the filter whose menu is open, and a count bumped at each pick so a chart asked before it
    /// isn't shown after.
    pub chart_filters: Option<Vec<roblox::ChartFilter>>,
    asked_filters: bool,
    pub chart_device: String,
    pub chart_country: String,
    pub chart_genre: Option<String>,
    pub chart_menu: Option<&'static str>,
    filter_gen: u64,
    pub rows: HashMap<String, Result<Vec<roblox::Game>, String>>,
    asked_rows: HashSet<String>,
    /// Each chart row's page (the arrows): the first game shown, the way it last went (-1 back, 1 on) and which step
    /// it was (its slide starts again for the next).
    row_at: HashMap<String, (usize, f32, u32)>,
    /// Counted up by each vault switch (forget_sign_in): a sign-in, chart or row reply asked before it is dropped.
    sign_gen: u64,
    /// The games list (`list`) as last made, by the fingerprint of what it was made from.
    list_cache: std::cell::RefCell<Option<(u64, std::rc::Rc<Vec<Game>>)>>,
    /// The price list's items in the order shown (its fingerprint with the words and kind, then their places), and the
    /// page of that list shown.
    price_cache: std::cell::RefCell<Option<(u64, std::rc::Rc<Vec<usize>>)>>,
    price_cap: std::cell::Cell<(u64, usize)>,
    /// The page of news cards shown, for the game and source shown ("id|source").
    news_cap: std::cell::RefCell<Option<(String, usize)>>,
    pub icons: HashMap<i64, String>,
    asked_icons: HashSet<i64>,
    /// The games whose wide picture was asked for, and those drawn wide (art) with none yet, noted while drawing:
    /// ask_covers asks Roblox for them once the frame is made. What is drawn decides: a list kept apart from the drawing
    /// left games shown wide with their 150 px icon blown up, blurred (Throw a Seed, and -21).
    asked_covers: HashSet<i64>,
    need_covers: std::cell::RefCell<HashSet<i64>>,
    /// Their wide pictures, for the board's tiles; and a sharper one for the game that leads a chart.
    pub covers: HashMap<i64, String>,
    pub covers_big: HashMap<i64, String>,
    asked_big: HashSet<i64>,
    /// A game's page: the play history as the app handed it last (raw stays, history.rs), and each game's accounts
    /// summed from it here (by place), which the app's gameDetails summed until 2026-11-11.
    pub(crate) history: Option<crate::history::PlayHistory>,
    /// A game's own pictures (by place) and the carousel that turns through them (GPUI Component's), with its
    /// gameplay clip first when it has one (`shot_clips`), as Roblox's page has it.
    pub shots: HashMap<i64, (Vec<String>, Entity<CarouselState>)>,
    /// A game's gameplay clip (Roblox's "GamePreviewVideo"), first in its row of pictures, by place.
    pub shot_clips: HashMap<i64, Entity<crate::video::Video>>,
    /// A paid-access game's price and whether the account Play would take first still has to buy it (the app's
    /// gameAccess), by (place, account), with when it was asked: Roblox's page shows the price in place of Play then.
    access: HashMap<(i64, String), (Option<(i64, Option<bool>)>, std::time::Instant)>,
    /// Paid-access games being bought now, by place (its Buy says so and waits).
    buying: HashSet<i64>,
    asked_shots: HashSet<i64>,
    /// A game's events that are on or to come (Roblox's Events), by place: asked once the account's sign-in is in.
    pub events: HashMap<i64, Vec<roblox::GameEvent>>,
    asked_events: HashSet<i64>,
    /// How often each asking that came back empty was asked again (may_retry): an empty answer can be Roblox's true
    /// one (a game with no pictures, no details), so it isn't asked forever.
    retries: HashMap<String, u8>,
    /// The gameplay clips the tiles play under the mouse (pages/clips.rs).
    pub clips: crate::pages::clips::Clips,
    pub stays: HashMap<i64, Vec<Value>>,
    /// The servers the accounts were in lately, by the place shown (history::recent_servers): {job, place, at, now,
    /// accounts: [{id, name, now}]}.
    pub recent_servers: HashMap<i64, Vec<Value>>,
    /// The country pick beside Play (region_button): each game's servers with their country (None while asked), its
    /// menu open, when it last closed, a Play waiting on the answer to take a server, and a line saying none was there.
    pub regions: HashMap<i64, Option<Result<bk_base::reply::RegionsFound, String>>>,
    pub region_menu: bool,
    /// Each game's favourite and vote of the account looked through, by universe.
    pub mine: HashMap<i64, Mine>,
    region_closed: Option<std::time::Instant>,
    region_play: Option<i64>,
    region_note: Option<String>,
    pub found: Option<(String, Option<Result<Vec<roblox::Game>, String>>)>,
    /// The communities the same search found (Roblox's Search › Communities), under its games.
    pub clubs_found: Option<(String, Option<Result<Vec<roblox::ClubHit>, String>>)>,
    /// Each change of the box's words, so a search asked while typing goes only for the last of them.
    pub typed: u64,
    /// Play on a game's page: the game (its Open id) and the accounts ticked to join it.
    pub picking: Option<(String, HashSet<String>)>,
    /// That row stands open with no account to tick yet (`tick_first`).
    pub pick_first: bool,
    /// That row was just opened: the page is scrolled to where it is whole.
    pub pick_show: std::rc::Rc<std::cell::Cell<bool>>,
    /// The server Play's row joins (its Job ID), when it was opened from the Servers tab; none: any server.
    pub pick_job: Option<String>,
    /// A server link pasted on the game's page (a private server's, a share link, a game link with its server): Play's
    /// row joins through it instead of the game's own link.
    pub pick_link: Option<String>,
    /// A friend's server in another place of the game (a sub-place): Play's row joins that place, not the game's own.
    pub pick_place: Option<i64>,
    /// The game page's box for that link or a Job ID (made while a game is open: a box needs the window).
    link_box: Option<Entity<InputState>>,
    /// The charts' rows that don't fit their line are shown (the More menu is open).
    pub more_sorts: bool,
    /// Keep playing shows every game, not only the first ones.
    pub keep_all: bool,
    /// The game page whose "Your accounts here" shows every account, not only the first `YOURS_FIRST`.
    pub yours_all: Option<i64>,
    home_games: Option<(i64, roblox::HomeGames)>,
    home_asked: Option<(i64, std::time::Instant)>,
    recommended_all: bool,
    /// The game page's switch to another game (GamesView.tsx's Switcher): open, when it was last closed by a click
    /// outside (so a click on the name closes it rather than opening it again), and its search box (made while it
    /// is open with more than 6 games; a box needs the window, so `settle_words` makes it).
    switching: bool,
    switch_closed: Option<std::time::Instant>,
    switch_q: Option<Entity<InputState>>,
    /// Roblox's own search for what the switch's box holds (asked a third of a second after the last key): the
    /// words asked and the answer, None while it comes.
    switch_found: Option<(String, Option<Result<Vec<roblox::Game>, String>>)>,
    switch_typed: u64,
}

/// What the account looked through has done with a game: favourited it, voted it up or down (None: neither, or not
/// known yet), and whether a change is on its way.
#[derive(Clone, Copy, Default)]
pub struct Mine {
    of: i64,
    asked: bool,
    fav: Option<bool>,
    vote: Option<bool>,
    busy: bool,
    /// Roblox takes no vote from this account now (its "PlayGame": not played lately; a vote it gave earlier stays and
    /// can't be changed until it plays again): the thumbs are dimmed and say why.
    no_vote: bool,
}

impl Mine {
    /// Why Roblox takes no vote now: not played yet, or, with a vote given earlier, not played again since.
    fn no_vote_words(&self) -> &'static str {
        if self.vote.is_some() { "gp.votePlayAgain" } else { "gp.votePlayFirst" }
    }
}

struct GameSocial {
    universe: i64,
    viewer: String,
    asked: std::time::Instant,
    links: Vec<bk_base::reply::SocialLink>,
}

fn social_viewer(root: &Root) -> Option<&str> {
    let eligible = crate::pages::friends::able_ref(root);
    match root.friends.account.as_deref() {
        Some(id) => eligible.into_iter().find(|a| a.id.as_str() == id).map(|a| a.id.as_str()),
        None => eligible.first().map(|a| a.id.as_str()),
    }
}

fn community_viewer(root: &Root) -> &str {
    let (_, viewer) = crate::pages::friends::looking_ref(root);
    viewer.filter(|a| a.realm.as_str().is_empty()).map_or("", |a| a.id.as_str())
}

struct GameCommunity {
    group: i64,
    viewer: String,
    request: std::time::Instant,
    busy: bool,
    data: Option<bk_base::reply::CommunityInfo>,
    error: Option<String>,
}

fn request_community(root: &mut Root, group: i64, action: &'static str, cx: &mut Context<Root>) {
    let Some(link) = root.link.clone() else { return };
    let viewer = community_viewer(root).to_string();
    let data = root.games.community.take().filter(|p| p.group == group && p.viewer == viewer).and_then(|p| p.data);
    let request = std::time::Instant::now();
    root.games.community = Some(GameCommunity { group, viewer: viewer.clone(), request, busy: true, data, error: None });
    let rx = link.typed::<bk_base::reply::CommunityInfo>(Cmd::GameCommunity { action: action.to_string(), group_id: group as i64, id: viewer.to_string() });
    answer(rx, cx, move |r, result, cx| {
        let unavailable = r.tr("gp.communityError");
        let Some(p) = r.games.community.as_mut().filter(|p| p.request == request) else { return };
        p.busy = false;
        match result {
            Ok(Ok(v)) => p.data = Some(v),
            Ok(Err(e)) => p.error = Some(e.to_string()),
            Err(_) => p.error = Some(unavailable),
        }
        cx.notify();
    });
    cx.notify();
}

fn open_community(root: &mut Root, group: i64, cx: &mut Context<Root>) {
    if root.games.community.as_ref().is_some_and(|p| p.group == group && p.viewer == community_viewer(root)) {
        root.games.community = None;
        cx.notify();
    } else {
        request_community(root, group, "", cx);
    }
}

fn community_panel(root: &Root, group: i64, cx: &mut Context<Root>) -> Option<Div> {
    let p = root.games.community.as_ref().filter(|p| p.group == group && p.viewer == community_viewer(root))?;
    let empty = bk_base::reply::CommunityInfo::default();
    let data = p.data.as_ref().unwrap_or(&empty);
    let title = data.name.as_str();
    let head = section_head(if title.is_empty() { root.tr("gp.communityTitle") } else { title.to_string() }, None)
        .child(IconButton::new("gp-community-close", "x").size(H_M).tip(root.tr("common.close")).on_click(cx.listener(|r, _, _, cx| {
            r.games.community = None;
            cx.notify();
        })));
    let state = data.state.as_str();
    let viewer = root.accounts().iter().find(|a| a.id.as_str() == p.viewer).map(crate::pages::accounts::label);
    let mut panel = surface().p(px(16.)).flex().flex_col().gap(px(8.)).child(head);
    if let Some(n) = data.members {
        panel = panel.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(
            root.i18n.tv("gp.communityMembers", &[("n", &thousands(n))])));
    }
    if !data.description.as_str().is_empty() {
        panel = panel.child(div().text_size(px(T_M)).line_clamp(3).text_color(c(TEXT_2)).child(data.description.as_str().to_string()));
    }
    let mut actions = div().flex().flex_wrap().items_center().gap(px(8.)).text_size(px(T_S)).text_color(c(MUTED));
    if let Some(viewer) = viewer {
        actions = actions.child(root.i18n.tv("gp.communityAs", &[("name", &viewer)]));
    }
    match state {
        "join" => {
            actions = actions.child(Button::new("gp-community-join", root.tr(if data.approval { "gp.communityRequest" } else { "gp.communityJoin" }))
                .small().disabled(p.busy).on_click(cx.listener(move |r, _, _, cx| request_community(r, group, "join", cx))));
        }
        "member" => {
            let group_name = title.to_string();
            let id = p.viewer.clone();
            actions = actions.child(Button::new("gp-community-leave", root.tr("gp.communityLeave")).small().disabled(p.busy)
                .on_click(cx.listener(move |r, _, window, cx| {
                    let id = id.clone();
                    r.confirm(r.tr("gp.communityLeave"), group_name.clone(), r.tr("gp.communityLeave"), true, None, window, cx, move |r, cx| {
                        if community_viewer(r) == id {
                            request_community(r, group, "leave", cx);
                        }
                    });
                })));
        }
        "pending" => actions = actions.child(root.tr("gp.communityPending")),
        "owner" => actions = actions.child(root.tr("gp.communityOwner")),
        "guest" => actions = actions.child(root.tr("gp.communityGuest")),
        _ => {}
    }
    if p.busy {
        actions = actions.child(spinner(13., c(MUTED))).child(root.tr("av.reading"));
    } else if p.error.is_some() {
        actions = actions.child(Button::new("gp-community-retry", root.tr("srv.retry")).small()
            .on_click(cx.listener(move |r, _, _, cx| request_community(r, group, "", cx))));
    }
    Some(panel.child(actions).when_some(p.error.clone(), |d, text| d.child(div().text_size(px(T_S)).text_color(c(BAD)).child(text))))
}

/// Whether the account looked through has favourited or voted this game: asked once for each (its own sign-in).
fn want_mine(r: &mut Root, universe: i64, cx: &mut Context<Root>) {
    // BLOXKEEP_SHOT_FAV=1: a hidden shot's game favourited (its accounts are made up: nobody to ask as).
    #[cfg(feature = "shot")]
    if std::env::var_os("BLOXKEEP_SHOT_FAV").is_some() {
        r.games.mine.insert(universe, Mine { asked: true, fav: Some(true), ..Default::default() });
        return;
    }
    let Some((id, user, _)) = crate::pages::friends::signed(r).filter(|(_, _, c)| universe > 0 && !c.is_empty()) else { return };
    if r.games.mine.get(&universe).is_some_and(|m| m.of == user && m.asked) {
        return;
    }
    r.games.mine.insert(universe, Mine { of: user, asked: true, ..Default::default() });
    let rx = crate::catalog::mine(id, universe);
    crate::ask::reply(rx, cx, move |r, got, cx| {
        match got {
            Ok((fav, vote, can)) => {
                if let Some(m) = r.games.mine.get_mut(&universe).filter(|m| m.of == user && !m.busy) {
                    (m.fav, m.vote, m.no_vote) = (fav, vote, can == Some(false));
                    cx.notify();
                }
            }
            Err(_) => ask_later(format!("mine:{user}:{universe}"), cx, move |r, _| {
                // (Not over what was clicked meanwhile.)
                if r.games.mine.get(&universe).is_some_and(|m| m.of == user && !m.busy && m.fav.is_none() && m.vote.is_none()) {
                    r.games.mine.remove(&universe);
                }
            }),
        }
    });
}

/// Favourite (`vote` None) or vote the game up or down as the account looked through: shown at once with its count,
/// put back with Roblox's reason when it refuses. A click on the thumb already chosen takes the vote back, as Roblox's
/// own page does (it said "a vote given stays", and nothing could be unliked).
fn set_mine(r: &mut Root, place: i64, universe: i64, vote: Option<bool>, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = crate::pages::friends::signed(r).filter(|(_, _, c)| !c.is_empty()) else {
        r.toast = Some((r.tr("gp.needSign"), "bad".into()));
        cx.notify();
        return;
    };
    let before = r.games.mine.get(&universe).copied().filter(|m| m.of == user).unwrap_or(Mine { of: user, asked: true, ..Default::default() });
    // (The same thumb again: the vote taken back.)
    let again = vote.is_some() && before.vote == vote;
    if before.busy {
        return;
    }
    // (Roblox refuses taking a vote back too while the account may not vote: "Play game required", as Roblox's own page
    // greys both thumbs then.)
    if vote.is_some() && before.no_vote {
        r.toast = Some((r.tr(before.no_vote_words()), "bad".into()));
        cx.notify();
        return;
    }
    let mut now = Mine { busy: true, ..before };
    let fav_to = !before.fav.unwrap_or(false);
    match vote {
        None => now.fav = Some(fav_to),
        Some(up) => now.vote = if again { None } else { Some(up) },
    }
    match vote {
        None if fav_to => crate::icon_play::again(format!("fav-{universe}")),
        Some(up) if !again => crate::icon_play::again(format!("vote-{up}-{universe}")),
        _ => {}
    }
    r.games.mine.insert(universe, now);
    // The counts follow at once (and go back with the rest when Roblox refuses).
    let counts = move |r: &mut Root, back: bool| {
        let Some(d) = r.games.details.get_mut(&place) else { return };
        let add = |n: &mut i64, by: i64| *n = (*n + if back { -by } else { by }).max(0);
        match vote {
            None => add(&mut d.favorites, if fav_to { 1 } else { -1 }),
            Some(up) => {
                if !again {
                    add(if up { &mut d.up_votes } else { &mut d.down_votes }, 1);
                }
                if let Some(was) = before.vote {
                    add(if was { &mut d.up_votes } else { &mut d.down_votes }, -1);
                }
            }
        }
    };
    counts(r, false);
    cx.notify();
    let cookie_back = cookie.clone();
    let rx = roblox::run(move || match vote {
        None => roblox::set_favorite(&cookie, universe, fav_to),
        Some(_) if again => roblox::clear_vote(&cookie, universe, place),
        Some(up) => roblox::set_vote(&cookie, universe, up),
    });
    crate::ask::reply(rx, cx, move |r, done, cx| {
        let ours = r.games.mine.get(&universe).is_some_and(|m| m.of == user);
        if let Err(why) = done {
            // (A vote's 403 is Roblox's "Play game required": the account hasn't played it, for a vote taken back too.)
            let play_first = vote.is_some() && why.contains("403");
            if ours {
                r.games.mine.insert(universe, Mine { no_vote: before.no_vote || play_first, ..before });
                counts(r, true);
            }
            r.toast = Some(if play_first {
                (r.tr(before.no_vote_words()), "bad".into())
            } else {
                (r.i18n.tv("rs.failed", &[("why", if why.is_empty() { "Roblox" } else { &why })]), "bad".into())
            });
        } else if let Some(m) = r.games.mine.get_mut(&universe).filter(|_| ours) {
            m.busy = false;
            // A vote taken back: what Roblox holds now, read back, so the thumbs show its answer, not a guess.
            if again {
                let rx = crate::requests::game_mine(cookie_back, universe);
                crate::ask::reply(rx, cx, move |r, got, cx| {
                    if let (Ok((_, held, _)), Some(m)) = (got, r.games.mine.get_mut(&universe).filter(|m| m.of == user && !m.busy)) {
                        m.vote = held;
                        // (Roblox kept the vote after all: its count back too.)
                        if held.is_some() && held == before.vote {
                            counts(r, true);
                        }
                        cx.notify();
                    }
                });
            }
        }
        cx.notify();
    });
}

fn want_social(r: &mut Root, universe: i64, link: &crate::link::Link, cx: &mut Context<Root>) {
    let Some(viewer) = social_viewer(r).filter(|_| universe > 0).map(str::to_string) else { return };
    let same = |social: &GameSocial| social.universe == universe && social.viewer == viewer;
    if r.games.social.as_ref().is_some_and(|social| same(social) && social.asked.elapsed().as_secs() < 90) {
        return;
    }
    let asked = std::time::Instant::now();
    let links = r.games.social.take().filter(same).map_or_else(Vec::new, |social| social.links);
    r.games.social = Some(GameSocial { universe, viewer: viewer.clone(), asked, links });
    let generation = r.games.sign_gen;
    let rx = link.typed::<Vec<bk_base::reply::SocialLink>>(Cmd::GameSocialLinks { universe_id: universe as i64, id: viewer.to_string() });
    cx.spawn(async move |this, cx| {
        let links = rx.await.ok().and_then(Result::ok);
        let _ = this.update(cx, |r, cx| {
            if r.games.sign_gen == generation
                && let Some(social) = &mut r.games.social
                && social.asked == asked
            {
                social.links = links.unwrap_or_default();
                cx.notify();
            }
        });
    }).detach();
}

/// A game card's ground reaches this far past its picture (it eases in under the mouse); cards stand so close that
/// their pictures are `GRID_GAP` apart, on the same columns as every row of tiles on Games home ([`home_fit`]).
const CPAD: f32 = 6.;
const CGAP: f32 = GRID_GAP - 2. * CPAD;

/// Every row of pictures on Games home (keep playing, the charts, your games, with a wiki) on one grid: its columns
/// and a picture's width, so the rows line up down the page and each ends where the room does.
fn home_fit(width: f32) -> (usize, f32) {
    grid_fit(width, TILE, GRID_GAP)
}

/// A game on the page, gathered from every side: the bot's news and lists, the picks, this PC's play, the community.
#[derive(Clone)]
pub struct Game {
    pub id: String,
    pub name: String,
    pub place: i64,
    pub news: Option<FeedGameDto>,
    pub prices: bool,
    pub wiki: Option<String>,
    pub played: Option<f64>,
    pub playing: i64,
    pub added: bool,
    pub icon: Option<String>,
}

/// A game's name to match the same game from two sides ("[🎃] Blox Fruits", "🔥 UPD 24 Blox Fruits", "Blox Fruits").
fn same_name(name: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for ch in name.chars() {
        match ch {
            '[' | '(' | '【' => depth += 1,
            ']' | ')' | '】' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    let words: Vec<String> = out
        .split_whitespace()
        .map(|w| w.to_lowercase())
        .filter(|w| !matches!(w.as_str(), "upd" | "update" | "new" | "event") && !(w.starts_with('x') && w[1..].chars().all(|c| c.is_ascii_digit()) && w.len() > 1))
        .collect();
    let joined: String = words.join("").chars().filter(|c| c.is_alphanumeric()).collect();
    // "UPD 24 Blox Fruits": the number after UPD goes too.
    let trimmed = joined.trim_start_matches(|c: char| c.is_ascii_digit());
    if trimmed.is_empty() { joined } else { trimmed.to_string() }
}

fn same(a_place: i64, a_name: &str, b_place: i64, b_name: &str) -> bool {
    let n = same_name(a_name);
    (a_place > 0 && a_place == b_place) || (!n.is_empty() && n == same_name(b_name))
}

/// A cheap fingerprint of some JSON, to keep a cache by: a walk of the tree, with long strings (pictures in base64)
/// sampled rather than read whole.
pub fn sig_of(v: &Value, h: &mut std::collections::hash_map::DefaultHasher) {
    use std::hash::Hash;
    match v {
        Value::Null => 0u8.hash(h),
        Value::Bool(b) => (1u8, b).hash(h),
        Value::Number(n) => (2u8, n.as_i64(), n.as_f64().map(f64::to_bits)).hash(h),
        Value::String(t) => {
            3u8.hash(h);
            let b = t.as_bytes();
            if b.len() <= 512 {
                b.hash(h);
            } else {
                b.len().hash(h);
                b[..128].hash(h);
                b[b.len() - 128..].hash(h);
                let step = b.len() / 128;
                b.iter().step_by(step).for_each(|x| x.hash(h));
            }
        }
        Value::Array(l) => {
            (4u8, l.len()).hash(h);
            l.iter().for_each(|x| sig_of(x, h));
        }
        Value::Object(o) => {
            (5u8, o.len()).hash(h);
            for (k, x) in o {
                k.hash(h);
                sig_of(x, h);
            }
        }
    }
}

fn mine(g: &Game) -> bool {
    g.news.is_some() || g.played.is_some() || g.added
}

fn followed(g: &Game) -> bool {
    g.news.as_ref().is_some_and(|n| n.followed)
}

fn unread(g: &Game) -> i64 {
    g.news.as_ref().map_or(0, |n| i64::from(n.unread))
}

/// One card per game, as GamesView: followed first, then news unread, played here, added here, played by others.
/// Kept until what it is made from changes (it is asked for several times a frame).
pub fn list(root: &Root) -> std::rc::Rc<Vec<Game>> {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    {
        use std::hash::Hash;
        root.state.wikis.games.hash(&mut h);
        root.state.feeds.games.hash(&mut h);
        root.state.community.as_ref().map(|c| &c.data.games).hash(&mut h);
    }
    h.write_u8(9);
    root.games.wiki_games.iter().flatten().for_each(|w| sig_of(w, &mut h));
    h.write_u8(9);
    h.write_u64(root.played_ver as u64);
    let key = h.finish();
    if let Some((k, l)) = root.games.list_cache.borrow().as_ref()
        && *k == key
    {
        return l.clone();
    }
    let l = std::rc::Rc::new(build_list(root));
    *root.games.list_cache.borrow_mut() = Some((key, l.clone()));
    l
}

fn build_list(root: &Root) -> Vec<Game> {
    let mut by: Vec<Game> = Vec::new();
    let picks = &root.state.wikis.games;
    for n in &root.state.feeds.games {
        by.push(Game {
            id: n.id.as_str().into(),
            name: n.name.as_str().into(),
            place: n.place.unwrap_or(0),
            news: Some(n.clone()),
            prices: false,
            wiki: None,
            played: None,
            playing: 0,
            added: false,
            icon: n.icon_url.as_deref().map(str::to_string),
        });
    }
    for w in root.games.wiki_games.iter().flatten() {
        let id = s(w, "id");
        let site = Some(s(w, "wiki")).filter(|u| !u.is_empty()).map(str::to_string).or_else(|| {
            picks.iter().find(|p| p.id == id).map(|p| p.site.clone()).filter(|u| !u.is_empty())
        });
        let prices = s(w, "kind") == "prices";
        match by.iter_mut().find(|g| g.id == id) {
            Some(g) => {
                g.wiki = site;
                g.prices |= prices;
                if g.place <= 0 {
                    g.place = int(w, "place");
                }
            }
            None => by.push(Game {
                id: id.into(),
                name: s(w, "name").into(),
                place: int(w, "place"),
                news: None,
                prices,
                wiki: site,
                played: None,
                playing: 0,
                added: false,
                icon: None,
            }),
        }
    }
    // Games added here before (their wiki picked then) stay.
    for p in picks {
        if p.added && !p.site.is_empty() && !by.iter().any(|g| g.id == p.id) {
            by.push(Game {
                id: p.id.as_str().into(),
                name: p.name.as_str().into(),
                place: p.place,
                news: None,
                prices: false,
                wiki: Some(p.site.clone()),
                played: None,
                playing: 0,
                added: true,
                icon: p.img.clone(),
            });
        }
    }
    for p in root.played.iter().flatten() {
        let hours = p.hours;
        if let Some(g) = by.iter_mut().find(|g| same(p.place, &p.name, g.place, &g.name)) {
            g.played = Some(g.played.unwrap_or(0.) + hours);
        }
    }
    let community: &[bk_base::state::CommunityGameDto] = root.state.community.as_ref().map_or(&[], |c| &c.data.games);
    for g in by.iter_mut() {
        g.playing = community.iter().filter(|c| same(c.place.unwrap_or(0), c.name.as_deref().unwrap_or_default(), g.place, &g.name)).map(|c| c.pcs).max().unwrap_or(0);
    }
    by.retain(|g| g.wiki.is_some());
    by.sort_by(|a, b| {
        mine(b)
            .cmp(&mine(a))
            .then(followed(b).cmp(&followed(a)))
            .then(unread(b).cmp(&unread(a)))
            .then(b.played.unwrap_or(0.).total_cmp(&a.played.unwrap_or(0.)))
            .then(a.added.cmp(&b.added))
            .then(b.playing.cmp(&a.playing))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    by
}

fn icon_of(root: &Root, g: &Game) -> Option<String> {
    crate::pages::home::look(root, g.place, "icon").map(str::to_string).or_else(|| g.icon.clone().filter(|u| !u.is_empty()))
}

thread_local! {
    /// Each wiki's site logo (None: it has none, or didn't say), and the wikis asked this run.
    static LOGOS: std::cell::RefCell<HashMap<String, Option<String>>> = std::cell::RefCell::new(HashMap::new());
    static LOGOS_ASKED: std::cell::RefCell<std::collections::HashSet<String>> = std::cell::RefCell::new(std::collections::HashSet::new());
}

/// A game's own logo, as the game draws its name: its wiki's site logo (the wiki's "File:Site-logo.png": Blox Fruits'
/// is the game's blue and orange lettering on nothing). Roblox itself gives no logo, only the icon and the cover. Asked
/// once a run per wiki; None for a game with no wiki, a wiki with no logo, or until the answer comes.
pub fn logo_of(root: &Root, place: i64, name: &str, cx: &mut Context<Root>) -> Option<String> {
    if !rich() {
        return None;
    }
    let site = list(root).iter().find(|g| same(place, name, g.place, &g.name)).and_then(|g| g.wiki.clone()).filter(|w| !w.is_empty())?;
    if let Some(known) = LOGOS.with(|l| l.borrow().get(&site).cloned()) {
        return known;
    }
    if LOGOS_ASKED.with(|a| a.borrow_mut().insert(site.clone())) {
        let link = root.link.clone()?;
        cx.spawn(async move |this, cx| {
            let d = crate::pages::wiki::api(&link, &site, json!({ "action": "query", "titles": "File:Site-logo.png", "prop": "imageinfo", "iiprop": "url|size" })).await;
            let logo = d
                .as_ref()
                .and_then(|d| d.pointer("/query/pages"))
                .and_then(Value::as_array)
                .and_then(|l| l.first())
                .and_then(|p| p.pointer("/imageinfo/0"))
                // (A logo too small to read as one, a favicon-sized mark, is left for the name in words; so is one about as
                // tall as wide, a mascot or an egg rather than lettering: a screenshot had an egg in place of the game's
                // name, "what ?". A name drawn in letters runs wide.)
                .filter(|i| {
                    let (w, h) = (i.get("width").and_then(Value::as_i64).unwrap_or(0), i.get("height").and_then(Value::as_i64).unwrap_or(0));
                    w >= 120 && h > 0 && w as f64 >= 1.6 * h as f64
                })
                .and_then(|i| i.get("url").and_then(Value::as_str))
                .filter(|u| crate::wikitext::wiki_img(u))
                .map(str::to_string);
            LOGOS.with(|l| l.borrow_mut().insert(site, logo));
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }
    None
}

/// That logo as a picture `h` tall (as wide as its own shape makes it, no wider than `max_w`), once it has loaded.
pub fn logo_img(root: &Root, place: i64, name: &str, h: f32, max_w: f32, cx: &mut Context<Root>) -> Option<AnyElement> {
    // BLOXKEEP_SHOT_NOLOGO=1: a shot's games have no logo, their names stand in words (a long name's room).
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_NOLOGO").is_ok() {
        return None;
    }
    let url = logo_of(root, place, name, cx)?;
    images::pic(&url, cx)?;
    let (pw, ph) = images::dims(&url, cx)?;
    let (mut w, mut tall) = (h * pw as f32 / ph.max(1) as f32, h);
    if w > max_w {
        tall *= max_w / w;
        w = max_w;
    }
    let (pic, original) = images::pic_pair(&url, w, tall, cx)?;
    // (It fades in where the name stood in words: it came in one frame, the hero's title jumping from words to logo.)
    Some(div().flex_none().w(px(w.round())).h(px(tall.round())).child(crate::kit::fade_in(img(pic).size_full().object_fit(ObjectFit::Contain), &original)).into_any_element())
}

/// The start place of the game whose page is shown, when it has one.
pub fn shown_place(r: &Root) -> Option<i64> {
    let open = r.games.open.as_ref()?;
    let place = list(r).iter().find(|g| g.id == open.id).map(|g| g.place).filter(|p| *p > 0).unwrap_or(open.place);
    (place > 0).then_some(place)
}

/// Opens a game's page from elsewhere (Home): its card when the bot names it, else its page with Overview only.
pub fn open_place(r: &mut Root, place: i64, name: &str) {
    let open = list(r)
        .iter()
        .find(|g| same(place, name, g.place, &g.name))
        .map(|g| Open { id: g.id.clone(), place: if g.place > 0 { g.place } else { place }, name: g.name.clone() })
        .unwrap_or_else(|| Open { id: format!("place:{place}"), place, name: clean(name) });
    r.games.open = Some(open);
    r.games.back_to = None;
    r.games.tab = Tab::Overview;
    r.games.about = false;
    r.go(Page::Games);
}

/// A game's page opened from another view of these pages (the Marketplace, a profile): its Back returns to that view.
pub fn open_place_from(r: &mut Root, place: i64, name: &str) {
    let from = (r.page == Page::Games && r.games.view != View::Games).then_some(r.games.view);
    r.games.view = View::Games;
    open_place(r, place, name);
    r.games.back_to = from;
}

/// Where a game's details from last time are kept (Roblox's public words on it; never the accounts' names): the cache
/// folder, a hidden shot's own (BLOXKEEP_KEPT).
fn details_file(place: i64) -> std::path::PathBuf {
    images::kept_dir("game-details").join(format!("{place}.json"))
}

/// The details kept from last time, if any.
fn details_kept(place: i64) -> Option<GameDetails> {
    let mut v: GameDetails = crate::net::saved("Game details", &details_file(place))?;
    // (The accounts' week on it is the vault's, asked fresh.)
    v.accounts.clear();
    Some(v)
}

/// Keeps a game's details for the next start, without the accounts on it (they are the vault's, and named).
fn keep_details(place: i64, v: &GameDetails, cx: &mut Context<Root>) {
    let kept = GameDetails { accounts: Vec::new(), ..v.clone() };
    let path = details_file(place);
    cx.background_spawn(async move {
        let r = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&path, serde_json::to_string(&kept).unwrap_or_default()));
        crate::net::wrote("Game details", &path, r);
        // (The game's kind, for Game stats' own finding.)
        crate::game_stats::setup::note_genres(kept.universe, &kept.genres);
    })
    .detach();
}

/// A game's details from Roblox (its words, players, votes, creator), asked once for `place`: its page, and Home's
/// hero for the game on the stage.
pub fn want_details(r: &mut Root, link: &crate::link::Link, place: i64, cx: &mut Context<Root>) {
    if place > 0 && r.games.asked_details.insert(place) {
        // What Roblox said last time shows at once (Home's words and figures, the page's head), and Roblox's answer
        // replaces it when it comes: it took a second or more to come each start.
        if !r.games.details.contains_key(&place)
            && let Some(v) = details_kept(place)
        {
            r.games.details.insert(place, v);
        }
        let rx = link.typed::<GameDetails>(Cmd::GameDetails { place_id: place });
        cx.spawn(async move |this, cx| {
            let got = rx.await.ok().and_then(Result::ok);
            let failed = got.is_none();
            let _ = this.update(cx, |r, cx| {
                if let Some(v) = got {
                    let universe = v.universe;
                    keep_details(place, &v, cx);
                    r.games.details.insert(place, v);
                    settle_stays(r, place);
                    want_shots(r, place, universe, cx);
                    want_events(r, place, universe, cx);
                }
                cx.notify();
            });
            if failed {
                cx.background_executor().timer(RETRY).await;
                let _ = this.update(cx, |r, cx| {
                    if may_retry(r, format!("details:{place}")) {
                        r.games.asked_details.remove(&place);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }
}

/// How long an asking that failed (no network a moment, Roblox busy) waits before it may be asked again: asked once
/// for the session made a passing failure stay; asked at once again would spin while it lasts.
pub const RETRY: std::time::Duration = std::time::Duration::from_secs(30);

/// Times an asking that came back empty is asked again before that answer is taken as it is.
const RETRIES: u8 = 2;

/// One more asking again of this (by its key), while it has some left.
fn may_retry(r: &mut Root, key: String) -> bool {
    let n = r.games.retries.entry(key).or_insert(0);
    *n += 1;
    *n <= RETRIES
}

/// A failed answer: `forget` drops what says it was asked, after a while, so that it is asked again (twice at most).
pub(super) fn ask_later(key: String, cx: &mut Context<Root>, forget: impl FnOnce(&mut Root, &mut Context<Root>) + 'static) {
    crate::ask::later(RETRY, cx, move |r, cx| {
        if may_retry(r, key) {
            forget(r, cx);
        }
    });
}

/// How long before a game still missing from the list is asked about again (the bot keeps its list 10 minutes).
const AGAIN_EVERY: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// A game the news brings (a feed shown on the bot at once) that the list hasn't got, added to the bot meanwhile, asks
/// for the list again past what the app keeps: its card showed only after Bloxkeep was opened again (owner, Steal An
/// Egg, 2026-11-08). Each missing game at most every 10 minutes, so one the bot has no wiki for doesn't ask on and on.
fn ask_again(r: &mut Root, link: &crate::link::Link, cx: &mut Context<Root>) {
    let Some(list) = &r.games.wiki_games else { return };
    let missing: Vec<String> = r
        .state
        .feeds
        .games
        .iter()
        .map(|n| n.id.clone())
        .filter(|id| !id.is_empty() && !list.iter().any(|g| s(g, "id") == id))
        .collect();
    let now = std::time::Instant::now();
    if !missing.iter().any(|id| r.games.asked_again.get(id).is_none_or(|at| now.duration_since(*at) >= AGAIN_EVERY)) {
        return;
    }
    for id in missing {
        r.games.asked_again.insert(id, now);
    }
    let rx = link.call(Cmd::WikiGames { again: true });
    cx.spawn(async move |this, cx| {
        if let Some(Ok(v)) = rx.await.ok() {
            let _ = this.update(cx, |r, cx| {
                r.games.wiki_games = Some(v.get("games").and_then(Value::as_array).cloned().unwrap_or_default());
                r.games.wiki_failed = false;
                cx.notify();
            });
        }
    })
    .detach();
}

/// What the page needs from the app, asked once each: the bot's games, the news, the games' pictures, and for the
/// open game its figures and its price list. Read and seen marks go back as the page shows them.
/// The games that have a wiki (and which wiki), asked once: every page wants it, since a game's own logo comes from its
/// wiki (`logo_of`) and Home shows a game first.
pub fn want_wikis(r: &mut Root, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    if !r.games.asked_wiki {
        r.games.asked_wiki = true;
        let rx = link.call(Cmd::WikiGames { again: false });
        cx.spawn(async move |this, cx| {
            let got = rx.await.ok();
            let failed = !matches!(got, Some(Ok(_)));
            let _ = this.update(cx, |r, cx| {
                r.games.wiki_failed = failed;
                match got {
                    Some(Ok(v)) => r.games.wiki_games = Some(v.get("games").and_then(Value::as_array).cloned().unwrap_or_default()),
                    // (What came before stays shown.)
                    _ => {
                        r.games.wiki_games.get_or_insert_with(Vec::new);
                    }
                }
                cx.notify();
            });
            // Failed (no network a moment): asked again, or the tab stays empty until the app restarts.
            if failed {
                cx.background_executor().timer(RETRY).await;
                let _ = this.update(cx, |r, cx| {
                    r.games.asked_wiki = false;
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

pub fn want(r: &mut Root, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    want_wikis(r, cx);
    ask_again(r, &link, cx);
    if !r.games.asked_cards {
        r.games.asked_cards = true;
        let rx = link.typed::<Vec<bk_base::events::FeedCard>>(Cmd::FeedCards);
        cx.spawn(async move |this, cx| {
            let got = rx.await.ok().and_then(Result::ok);
            let failed = got.is_none();
            let _ = this.update(cx, |r, cx| {
                match got {
                    Some(v) => r.games.cards = Some(v),
                    None => {
                        r.games.cards.get_or_insert_with(Vec::new);
                    }
                }
                cx.notify();
            });
            if failed {
                cx.background_executor().timer(RETRY).await;
                let _ = this.update(cx, |r, cx| {
                    r.games.asked_cards = false;
                    cx.notify();
                });
            }
        })
        .detach();
    }
    want_roblox(r, &link, cx);
    let fresh = r.state.feeds.fresh as i64;
    if fresh > 0 && !r.games.seen_sent {
        r.games.seen_sent = true;
        link.send(Cmd::FeedSeen);
    } else if fresh == 0 {
        r.games.seen_sent = false;
    }
    let all = list(r);
    let mut places: Vec<i64> = all.iter().map(|g| g.place).collect();
    if let Some(o) = &r.games.open {
        places.push(o.place);
    }
    r.want_looks(places, cx);

    let Some(mut open) = r.games.open.clone() else { return };
    // Opened by its place before the bot's games had come (open_place found none then): once they have, the page is
    // that game's, with its News, Values and Wiki tabs and its Follow button.
    if open.id.starts_with("place:")
        && open.place > 0
        && let Some(g) = all.iter().find(|g| g.place == open.place)
    {
        open = Open { id: g.id.clone(), place: open.place, name: g.name.clone() };
        r.games.open = Some(open.clone());
    }
    let game = all.iter().find(|g| g.id == open.id);
    let place = game.map(|g| g.place).filter(|p| *p > 0).unwrap_or(open.place);
    if r.games.tab == Tab::Wiki
        && let Some(g) = game
        && let Some(site) = g.wiki.clone()
    {
        let name = g.name.to_string();
        crate::pages::wiki::want(r, &site, &name, cx);
    }
    // (Its events once more here: the sign-in may come after the details did.)
    if let Some(universe) = r.games.details.get(&place).map(|v| v.universe).filter(|_| place > 0) {
        want_events(r, place, universe, cx);
        want_mine(r, universe, cx);
        let name = r.games.details.get(&place).map(|v| v.name.clone()).unwrap_or_default();
        want_codes(r, place, universe, name, cx);
        if r.games.tab == Tab::Overview {
            want_social(r, universe, &link, cx);
        }
    }
    if place > 0 && !r.games.stays.contains_key(&place) {
        settle_stays(r, place);
    }
    want_details(r, &link, place, cx);
    if r.games.view == View::Games {
        want_access(r, &link, place, cx);
    }
    // The countries its servers run in, asked as soon as its page shows, once a run (not only when the country menu
    // beside Play is opened). Each round shows what it found at once, so the menu fills while the rest are asked; a
    // failed or cut-short asking is asked again when the menu opens.
    if place > 0 && r.games.view == View::Games && !r.games.regions.contains_key(&place) {
        load_regions(r, place, cx);
    }
    if game.is_some_and(|g| g.prices) && r.games.asked_prices.insert(open.id.clone()) {
        let rx = link.call(Cmd::WikiGame { id: open.id.to_string() });
        let id = open.id.clone();
        cx.spawn(async move |this, cx| {
            let got = rx.await.ok().and_then(Result::ok);
            let failed = got.is_none();
            let _ = this.update(cx, |r, cx| {
                // (A list had before stays shown while a new asking failed.)
                if !failed || !r.games.prices.get(&id).is_some_and(|v| !v.is_null()) {
                    r.games.prices.insert(id.clone(), got.unwrap_or(Value::Null));
                }
                cx.notify();
            });
            // Failed (offline a moment): asked again, or Prices said "offline" until the app restarted.
            if failed {
                cx.background_executor().timer(RETRY).await;
                let _ = this.update(cx, |r, cx| {
                    r.games.asked_prices.remove(&id);
                    cx.notify();
                });
            }
        })
        .detach();
    }
    // The news: read once shown (what came after the last read keeps its New mark while the game stays open).
    if let Some(n) = game.and_then(|g| g.news.as_ref()) {
        let read = n.read as f64;
        let follow = n.followed;
        if r.games.tab == Tab::News && r.games.cards.is_some() {
            // (Never read before: nothing is New against that, or every post was "New" at once. The mark
            // goes when the page is left (shell), so a later visit counts from the last read.) (A game that posts
            // every few minutes had every card "New" while its page stayed open: a card is New for its first minute on
            // screen.)
            let stale = r.games.mark.as_ref().is_none_or(|(id, _, at)| *id != open.id || at.elapsed().as_secs() >= 60);
            if stale {
                let next = if follow && read > 0. { read } else { f64::INFINITY };
                r.games.mark = Some((open.id.clone(), next, std::time::Instant::now()));
                // (Redrawn when the minute is up while some card shows New, so the marks go by themselves.)
                let marked = r.games.cards.iter().flatten().any(|c| c.game == open.id && c.at as f64 > next);
                if marked {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(std::time::Duration::from_secs(61)).await;
                        let _ = this.update(cx, |_, cx| cx.notify());
                    })
                    .detach();
                }
            }
            if follow && n.unread > 0 && r.games.read_sent.as_deref() != Some(open.id.as_str()) {
                r.games.read_sent = Some(open.id.clone());
                link.send(Cmd::FeedRead { game: open.id.to_string() });
            }
        } else if r.games.tab != Tab::News {
            r.games.mark = None;
        }
        if n.unread == 0 && r.games.read_sent.as_deref() == Some(open.id.as_str()) {
            r.games.read_sent = None;
        }
    }
}

/// The words box takes the words of the game now shown (news' alerts asked for it while drawing).
pub fn settle_words(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    settle_switch(r, window, cx);
    settle_link(r, window, cx);
    if !r.games.picking.as_ref().zip(r.games.open.as_ref()).is_some_and(|((game, _), open)| *game == open.id) {
        r.games.join_search = None;
    } else if r.games.join_search.is_none() {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("gp.pickSearch")));
        cx.subscribe(&search, |r: &mut Root, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                r.games.join_scroll.0.borrow().base_handle.set_offset(point(px(0.), px(0.)));
                cx.notify();
            }
        }).detach();
        r.games.join_scroll.0.borrow().base_handle.set_offset(point(px(0.), px(0.)));
        // Hidden shots use the same editor Change event as typed input.
        #[cfg(feature = "shot")]
        if let Ok(query) = std::env::var("BLOXKEEP_SHOT_JOIN_QUERY") {
            search.update(cx, |input, cx| input.replace_all(query, window, cx));
        }
        r.games.join_search = Some(search);
    }
    let Some((game, words)) = r.games.words_want.borrow_mut().take() else { return };
    r.games.words_for = Some(game);
    r.games.words_saved = words.clone();
    r.news_words.update(cx, |s, cx| s.set_value(words, window, cx));
}

/// The game page's link box, made while a game is open (Enter joins through it), gone when none is.
fn settle_link(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if r.games.open.is_none() {
        r.games.link_box = None;
        return;
    }
    if r.games.link_box.is_some() {
        return;
    }
    let e = cx.new(|cx| InputState::new(window, cx).placeholder(r.tr("gp.linkHint")));
    cx.subscribe(&e, |r: &mut Root, _, ev: &InputEvent, cx| match ev {
        InputEvent::PressEnter { .. } => {
            join_link(r, cx);
            cx.notify();
        }
        InputEvent::Change => cx.notify(),
        _ => {}
    })
    .detach();
    r.games.link_box = Some(e);
}

/// What was pasted in the link box: a Roblox link (a private server's, a share link, a game link with its server)
/// goes to the launch as it is (the app reads every kind, game_target.rs); a bare Job ID picks that server. Then Play's
/// row opens to tick the accounts.
fn join_link(r: &mut Root, cx: &mut Context<Root>) {
    let text = r.games.link_box.as_ref().map(|e| e.read(cx).value().trim().to_string()).unwrap_or_default();
    if text.is_empty() {
        return;
    }
    let lower = text.to_lowercase();
    let is_link = lower.contains("roblox.com") || lower.starts_with("roblox://") || lower.contains("ro.blox.com");
    let job = Some(text.as_str()).filter(|t| t.len() == 36 && t.chars().all(|ch| ch.is_ascii_hexdigit() || ch == '-') && t.matches('-').count() == 4);
    if is_link {
        crate::pages::games::pick_for_server(r, String::new());
        r.games.pick_job = None;
        r.games.pick_link = Some(text);
    } else if let Some(j) = job {
        let j = j.to_string();
        pick_for_server(r, j);
        r.games.pick_link = None;
    } else {
        r.toast = Some((r.tr("gp.linkBad"), "warn".into()));
    }
}

/// The switch to another game, while it is open with more than 6 games: its search box, made and typed into at once
/// (GamesView.tsx's Switcher; Enter opens the first game found). Closed, the box goes, so it opens empty next time.
fn settle_switch(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let wanted = r.games.switching && r.games.open.is_some();
    if !wanted {
        r.games.switch_q = None;
        r.games.switch_found = None;
        return;
    }
    // (Always a box now, however few games there are: it finds any game on Roblox too.)
    if r.games.switch_q.is_some() {
        return;
    }
    let hint = r.i18n.tv("games.search", &[("n", &list(r).len().to_string())]);
    let e = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
    cx.subscribe(&e, |r: &mut Root, _, ev: &InputEvent, cx| match ev {
        InputEvent::PressEnter { .. } => {
            // The best of yours, else Roblox's first.
            if let Some(id) = switch_list(r, cx).first().map(|g| g.id.clone()) {
                switch_to(r, &id);
            } else if let Some(g) = switch_roblox(r).into_iter().next() {
                r.games.switching = false;
                open_place(r, g.place, &g.name);
            }
            cx.notify();
        }
        InputEvent::Change => switch_ask_soon(r, cx),
        _ => {}
    })
    .detach();
    e.update(cx, |st, cx| st.focus(window, cx));
    r.games.switch_q = Some(e);
}

/// What the switch's box holds, as typed.
fn switch_words(root: &Root, cx: &App) -> String {
    root.games.switch_q.as_ref().map(|e| e.read(cx).value().trim().to_string()).unwrap_or_default()
}

/// The games the switch lists: every game, the ones that answer the words in its box best first (name_match).
fn switch_list(root: &Root, cx: &App) -> Vec<Game> {
    let q = switch_words(root, cx);
    ranked(list(root).iter().cloned(), &q, |g| g.name.as_str())
}

/// Roblox's games for the box's words that aren't already among yours.
fn switch_roblox(root: &Root) -> Vec<roblox::Game> {
    let mine: HashSet<i64> = list(root).iter().map(|g| g.place).filter(|p| *p > 0).collect();
    match &root.games.switch_found {
        Some((_, Some(Ok(l)))) => l.iter().filter(|g| !mine.contains(&g.place)).take(8).cloned().collect(),
        _ => Vec::new(),
    }
}

/// Roblox asked for the box's words a third of a second after the last key (two letters or more).
fn switch_ask_soon(r: &mut Root, cx: &mut Context<Root>) {
    let q = switch_words(r, cx);
    r.games.switch_typed += 1;
    cx.notify();
    if q.chars().count() < 2 {
        r.games.switch_found = None;
        return;
    }
    if r.games.switch_found.as_ref().is_none_or(|(at, _)| *at != q) {
        // (The last answer's games stay until the new one comes.)
        let kept = r.games.switch_found.take().and_then(|(_, got)| got).filter(|g| g.as_ref().is_ok_and(|g| !g.is_empty()));
        r.games.switch_found = Some((q.clone(), kept));
    }
    let seq = r.games.switch_typed;
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(std::time::Duration::from_millis(330)).await;
        let go = this.update(cx, |r, _| r.games.switch_typed == seq).unwrap_or(false);
        if !go {
            return;
        }
        let ask = q.clone();
        let got = crate::catalog::search(ask).await.unwrap_or_else(|_| Err(String::new()));
        if let Err(e) = &got {
            crate::net::note_failed("Game switch: Roblox's search didn't answer.", "https://apis.roblox.com/search-api/omni-search", e);
        }
        let _ = this.update(cx, |r, cx| {
            if r.games.switch_found.as_ref().is_some_and(|(at, _)| *at == q) {
                r.games.switch_found = Some((q, Some(got)));
                cx.notify();
            }
        });
    })
    .detach();
}

/// Another game picked in the switch: its page, on the same tab when it has one (the page falls back to Overview).
fn switch_to(r: &mut Root, id: &str) {
    r.games.switching = false;
    let all = list(r);
    if let Some(g) = all.iter().find(|g| g.id == id) {
        if r.games.open.as_ref().is_some_and(|o| o.id == g.id) {
            return;
        }
        r.games.open = Some(Open { id: g.id.clone(), place: g.place, name: g.name.clone() });
        r.games.about = false;
        r.games.source = None;
        r.games.picking = None;
        r.games.pick_job = None;
        r.games.pick_link = None;
        r.games.pick_place = None;
        r.games.page_scroll.set_offset(point(px(0.), px(0.)));
    }
}

/// "Notify me": off, every post, or only posts with some words (kept as the box is left), as NewsView.tsx's Alerts.
fn alerts(root: &Root, feed: &FeedGameDto, cx: &mut Context<Root>) -> Div {
    let id = feed.id.clone();
    let mode = Some(feed.alert.mode.as_str()).filter(|m| !m.is_empty()).unwrap_or("off").to_string();
    let words = feed.alert.words.join(", ");
    if mode == "words" && root.games.words_for.as_deref() != Some(id.as_str()) && root.games.words_want.borrow().is_none() {
        *root.games.words_want.borrow_mut() = Some((id.clone(), words));
        let this = cx.entity();
        cx.defer(move |cx| this.update(cx, |_, cx| cx.notify()));
    }
    let mut seg = div().relative().flex().gap(px(2.)).p(px(3.)).rounded(px(R_M)).bg(c(RAISED)).child(flow_from("news-tell-row"));
    for m in ["off", "all", "words"] {
        let game = id.clone();
        seg = seg.child(
            segment(SharedString::from(format!("news-tell-{m}")), mode == m)
                .h(px(H_M - 6.))
                .px(px(10.))
                .text_size(px(T_M))
                .cursor_pointer()
                .child(root.tr(&format!("news.tell.{m}")))
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.send(Cmd::FeedAlert { game: game.to_string(), mode: Some(m.to_string()), words: None });
                    cx.notify();
                })),
        );
    }
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .child(div().flex().items_center().gap(px(7.)).text_size(px(T_M)).text_color(c(TEXT_2)).child(icon("bell", 14., c(TEXT_2))).child(root.tr("news.tellMe")))
        .child(seg.child(flow_to()))
        .when(mode == "words", |d| d.child(field(&root.news_words, None).w(px(300.)).h(px(H_M))))
}

/// A game's events, asked once its details have named its universe and an account's sign-in is in (Roblox gives
/// them to a signed-in account only). A refusal is in error.log (the Roblox tab's own line) and isn't asked again.
fn want_events(r: &mut Root, place: i64, universe: i64, cx: &mut Context<Root>) {
    // (A hidden shot with BLOXKEEP_SHOT_EVENTS reads its file, signed in or not.)
    let shot = cfg!(feature = "shot") && std::env::var("BLOXKEEP_SHOT_EVENTS").is_ok();
    let Some(id) = crate::pages::friends::signed(r).filter(|s| !s.2.is_empty()).map(|s| s.0).or_else(|| shot.then(String::new)) else { return };
    if universe <= 0 || !r.games.asked_events.insert(place) {
        return;
    }
    let rx = crate::catalog::events(id, universe);
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(list)) = rx.await {
            let _ = this.update(cx, |r, cx| {
                r.games.events.insert(place, list);
                cx.notify();
            });
        }
    })
    .detach();
}

/// The game's codes, asked once a run for each game (the answer is kept a while there too).
fn want_codes(r: &mut Root, place: i64, universe: i64, name: String, cx: &mut Context<Root>) {
    if universe <= 0 || name.is_empty() || r.games.codes.contains_key(&place) {
        return;
    }
    let Some(link) = r.link.clone() else { return };
    r.games.codes.insert(place, None);
    let rx = link.typed::<bk_base::reply::GameCodes>(Cmd::GameCodes { name, universe, place_id: place });
    cx.spawn(async move |this, cx| {
        let got = rx.await;
        let _ = this.update(cx, |r, cx| {
            let codes = got.ok().and_then(Result::ok).unwrap_or_else(|| bk_base::reply::GameCodes { failed: "Bloxkeep".into(), ..Default::default() });
            if !codes.failed.is_empty() {
                ask_later(format!("codes:{place}"), cx, move |r, _| {
                    r.games.codes.remove(&place);
                });
            }
            r.games.codes.insert(place, Some(codes));
            cx.notify();
        });
    })
    .detach();
}

/// A code to copy, as About shows it: "Code", the code in the accent, Copy (a user picked it). An expired one
/// quieter, its code struck out, still copyable.
fn code_chip(root: &Root, id: (&'static str, usize), code: &str, works: bool, cx: &mut Context<Root>) -> Stateful<Div> {
    let copy = code.to_string();
    div()
        .id(id)
        .flex_none()
        .h(px(H_M))
        .pl(px(12.))
        .pr(px(5.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded_full()
        .when(works, |d| d.bg(ca(FACE, 0.14)).border_1().border_color(ca(FACE, 0.35)).hover(|d| d.bg(ca(FACE, 0.2))))
        .when(!works, |d| d.bg(ca(WHITE, 0.04)).border_1().border_color(ca(WHITE, 0.12)).hover(|d| d.bg(ca(WHITE, 0.08))))
        .cursor_pointer()
        .text_size(px(T_M))
        .child(div().text_color(c(MUTED)).child(root.tr("gp.code")))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if works { c(FACE) } else { c(MUTED) })
                .when(!works, |d| d.line_through())
                .child(copy.clone()),
        )
        .child(
            div()
                .h(px(22.))
                .px(px(9.))
                .flex()
                .items_center()
                .rounded_full()
                .when(works, |d| d.bg(c(FACE)).text_color(c(INK)))
                .when(!works, |d| d.bg(ca(WHITE, 0.1)).text_color(c(TEXT_2)))
                .text_size(px(T_S))
                .font_weight(FontWeight::SEMIBOLD)
                .child(root.tr("gp.copy")),
        )
        .on_click(cx.listener(move |r, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
            r.toast = Some((r.i18n.tv("gp.codeCopied", &[("code", &copy)]), "ok".into()));
            cx.notify();
        }))
}

/// The Codes table's heads, for the expired codes' table under it.
fn heads_again(root: &Root, col: f32, added: f32, copy: f32) -> Div {
    let head = |words: String| div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(words);
    div()
        .flex()
        .items_center()
        .gap(px(16.))
        .px(px(16.))
        .h(px(36.))
        .child(head(root.tr("gc.colCode")).w(px(col)).flex_none())
        .child(head(root.tr("gc.colReward")).flex_1().min_w_0())
        .when(added > 0., |d| d.child(head(root.tr("gc.colAdded")).w(px(added)).flex_none()))
        .child(div().w(px(copy)).flex_none())
}

/// How many working codes show before "Show all".
const CODES_FIRST: usize = 8;

/// The game's codes (giftcodes): the working ones, each to copy with what it gives and "New" for a week, the rest under
/// Show all; the expired ones behind their own button, as Roblox Den's page keeps them; where they came from at the
/// foot. None while asked or when no list has the game.
fn codes_block(root: &Root, place: i64, cx: &mut Context<Root>) -> Option<Div> {
    let v = root.games.codes.get(&place)?.as_ref()?;
    let list = &v.codes;
    if list.is_empty() {
        return None;
    }
    let live: Vec<&bk_base::reply::GameCode> = list.iter().filter(|c| c.works).collect();
    let old: Vec<&bk_base::reply::GameCode> = list.iter().filter(|c| !c.works).collect();
    let now = crate::time::now_secs();
    // A table (the chips and rewards apart read as two lists): the code, what it gives, when it was added, Copy; a line
    // between rows, the heads small above them, as the code sites' tables. The code's column as wide as the longest
    // code needs (about 8.4 px a letter), within reason.
    let longest = list.iter().map(|c| c.code.chars().count()).max().unwrap_or(8) as f32;
    let col = (longest * 8.4 + 70.).clamp(170., 340.);
    // When it was added, a column only when a list gives a date for one (none does for most games: a column of dashes).
    let dated = list.iter().any(|c| crate::time::iso_secs(&c.added).is_some());
    let added_w: f32 = if dated { 120. } else { 0. };
    const COPY: f32 = 84.;
    let row = |i: usize, code: &bk_base::reply::GameCode, on: bool, cx: &mut Context<Root>| {
        let added = crate::time::iso_secs(&code.added);
        let new = on && added.is_some_and(|t| now - t < 7 * 86_400);
        let copy = code.code.clone();
        div()
            .id((if on { "gc-live" } else { "gc-old" }, i))
            .flex()
            .items_center()
            .gap(px(16.))
            .px(px(16.))
            .min_h(px(46.))
            .py(px(6.))
            .border_t_1()
            .border_color(ca(WHITE, 0.06))
            .hover(|d| d.bg(ca(WHITE, 0.03)))
            .child(
                div()
                    .w(px(col))
                    .flex_none()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).text_size(px(T_M)).text_color(if on { c(TEXT) } else { c(MUTED) }).when(!on, |d| d.line_through()).child(copy.clone()))
                    .when(new, |d| {
                        d.child(div().flex_none().h(px(20.)).px(px(7.)).flex().items_center().rounded(px(R_XS)).bg(ca(ONLINE, 0.16)).text_color(c(ONLINE)).text_size(px(T_XS)).font_weight(FontWeight::SEMIBOLD).child(root.tr("gc.new")))
                    }),
            )
            .child(div().flex_1().min_w_0().text_size(px(T_M)).line_height(px(20.)).text_color(if on { c(TEXT_2) } else { c(MUTED) }).child(code.reward.clone()))
            .when(dated, |d| d.child(div().w(px(added_w)).flex_none().text_size(px(T_S)).text_color(c(MUTED)).child(added.map(|t| crate::time::ago(now - t, &root.i18n)).unwrap_or_else(|| "—".into()))))
            .child(
                div().w(px(COPY)).flex_none().flex().justify_end().child(
                    Button::new(SharedString::from(format!("gc-copy-{}-{i}", if on { "l" } else { "o" })), root.tr("gp.copy"))
                        .small()
                        .icon("copy")
                        .on_click(cx.listener(move |r, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                            r.toast = Some((r.i18n.tv("gp.codeCopied", &[("code", &copy)]), "ok".into()));
                            cx.notify();
                        })),
                ),
            )
    };
    let shown = if root.games.codes_all { live.len() } else { live.len().min(CODES_FIRST) };
    let mut rows = crate::kit::block().flex().flex_col().overflow_hidden().child(heads_again(root, col, added_w, COPY));
    for (i, code) in live.iter().take(shown).enumerate() {
        rows = rows.child(row(i, code, true, cx));
    }
    if live.is_empty() {
        rows = rows.child(div().px(px(16.)).py(px(12.)).border_t_1().border_color(ca(WHITE, 0.06)).text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("gc.noneWorking")));
    }
    let link = |id: &'static str, words: String, open: bool, cx: &mut Context<Root>, f: fn(&mut Root)| {
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(4.))
            .cursor_pointer()
            .text_size(px(T_M))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(TEXT_2))
            .hover(|d| d.text_color(c(TEXT)))
            .child(words)
            .child(icon(if open { "chevronUp" } else { "chevronDown" }, 14., c(MUTED)))
            .on_click(cx.listener(move |r, _, _, cx| {
                f(r);
                cx.notify();
            }))
    };
    let mut more = div().mt(px(6.)).flex().flex_wrap().gap_x(px(22.)).gap_y(px(8.));
    if live.len() > CODES_FIRST {
        let open = root.games.codes_all;
        more = more.child(link("gc-all", if open { root.tr("gp.less") } else { root.i18n.tv("gc.all", &[("n", &live.len().to_string())]) }, open, cx, |r| r.games.codes_all = !r.games.codes_all));
    }
    if !old.is_empty() {
        let open = root.games.codes_old;
        more = more.child(link("gc-old", root.i18n.tv(if open { "gc.hideOld" } else { "gc.showOld" }, &[("n", &old.len().to_string())]), open, cx, |r| r.games.codes_old = !r.games.codes_old));
    }
    let mut olds = crate::kit::block().flex().flex_col().overflow_hidden().child(heads_again(root, col, added_w, COPY));
    if root.games.codes_old {
        for (i, code) in old.iter().enumerate() {
            olds = olds.child(row(i, code, false, cx));
        }
    }
    // Where they came from: each list, a click opens it.
    let mut foot = div().mt(px(10.)).flex().flex_wrap().items_center().gap_x(px(6.)).gap_y(px(4.)).text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("gc.from"));
    for (i, src) in v.sources.iter().enumerate() {
        let url = src.page.clone();
        if i > 0 {
            foot = foot.child(crate::kit::sep());
        }
        foot = foot.child(div().id(("gc-src", i)).cursor_pointer().text_color(c(TEXT_2)).hover(|d| d.text_color(c(TEXT))).child(src.name.clone()).on_click(move |_, _, cx| cx.open_url(&url)));
    }
    if v.case_sensitive {
        foot = foot.child(crate::kit::sep()).child(root.tr("gc.case"));
    }
    let count = root.i18n.tv("gc.count", &[("n", &live.len().to_string())]);
    Some(
        div()
            .flex()
            .flex_col()
            .child(heading(root.tr("gc.title"), Some(count)))
            .child(rows.mt(px(10.)))
            .child(more)
            .when(root.games.codes_old, |d| d.child(olds.mt(px(8.))))
            .child(foot),
    )
}

/// A word on a picture (an event's kind, its date): a solid chip on the picture, as the Home tiles' window count.
fn photo_chip(text: String, dot: Option<u32>) -> Div {
    div()
        .h(px(24.))
        .px(px(9.))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .rounded(px(R_XS))
        .bg(ca(GROUND, 0.86))
        .text_size(px(T_S))
        .font_weight(FontWeight::SEMIBOLD)
        .font_features(tnum())
        .text_color(c(TEXT))
        .when_some(dot, |d, tone| d.child(div().size(px(7.)).rounded_full().bg(c(tone))))
        .child(text)
}

/// Going to an event or not, from its Notify me: shown at once, sent to Roblox, put back (with a notice) when Roblox
/// refuses.
fn toggle_going(r: &mut Root, place: i64, id: String, cx: &mut Context<Root>) {
    let Some((_, _, cookie)) = crate::pages::friends::signed(r).filter(|s| !s.2.is_empty()) else { return };
    let ask = id.clone();
    let flip = move |r: &mut Root| -> Option<bool> {
        let e = r.games.events.get_mut(&place)?.iter_mut().find(|e| e.id == id)?;
        e.going = !e.going;
        e.count = e.count.map(|n| (n + if e.going { 1 } else { -1 }).max(0));
        Some(e.going)
    };
    let Some(going) = flip(r) else { return };
    cx.notify();
    let rx = crate::requests::set_going(cookie, ask, going);
    cx.spawn(async move |this, cx| {
        let got = rx.await.unwrap_or_else(|_| Err(String::new()));
        if let Err(why) = got {
            let _ = this.update(cx, |r, cx| {
                crate::net::note_failed("Game events: Notify me wasn't taken.", "https://apis.roblox.com/virtual-events/v1/virtual-events/#/rsvps", &why);
                let _ = flip(r);
                r.toast = Some((r.tr("gp.evNotTaken"), "bad".into()));
                cx.notify();
            });
        }
    })
    .detach();
}

/// Join from an event that is on: the game's Play row opens at the top of the page, the accounts picked on the
/// Accounts page ticked.
fn join_event(r: &mut Root, cx: &mut Context<Root>) {
    let Some(open) = r.games.open.as_ref().map(|o| o.id.clone()) else { return };
    r.games.picking = Some((open, preselected_join_accounts(r)));
    r.games.pick_job = None;
    r.games.pick_link = None;
    r.games.pick_place = None;
    r.games.page_scroll.set_offset(point(px(0.), px(0.)));
    cx.notify();
}

/// An event's own page, opened here (not on roblox.com): from its picture or its name.
fn event_page(place: i64, id: &str, cx: &mut Context<Root>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let id = id.to_string();
    cx.listener(move |r, _, w, cx| open_event(r, place, id.clone(), w, cx))
}

/// An event's kind in words. (A kind Roblox adds later, with no word here yet: its own name in words, "specialEvent"
/// as "Special event", not the key.)
fn ev_kind(root: &Root, k: &str) -> String {
    let key = format!("gp.evKind.{k}");
    if k.is_empty() {
        return String::new();
    }
    if root.i18n.has(&key) {
        return root.tr(&key);
    }
    let mut out = String::new();
    for (i, ch) in k.chars().enumerate() {
        match (i, ch.is_uppercase()) {
            (0, _) => out.extend(ch.to_uppercase()),
            (_, true) => {
                out.push(' ');
                out.extend(ch.to_lowercase());
            }
            _ => out.push(ch),
        }
    }
    out
}

/// A day as this PC's calendar writes it short.
fn ev_day(secs: i64) -> String {
    let (_, m, d) = crate::time::civil((secs + crate::time::utc_offset_secs()).div_euclid(86_400));
    crate::time::dm(d, m)
}

/// A moment with its weekday: "Tue, 12/01 06:00".
fn ev_moment(secs: i64) -> String {
    let days = (secs + crate::time::utc_offset_secs()).div_euclid(86_400);
    format!("{}, {}", crate::time::day_short(crate::time::weekday(days)), crate::time::day_time(secs))
}

/// When an event runs, short: its first and last day, or its day and time when it starts and ends the same day.
fn ev_span(e: &roblox::GameEvent) -> String {
    let (a, b) = (ev_day(e.start), ev_day(e.end));
    if a == b { crate::time::day_time(e.start) } else { format!("{a} – {b}") }
}

/// A fact with its mark (a day, a count).
fn ev_fact(mark: &'static str, text: String) -> Div {
    div().flex().flex_none().items_center().gap(px(6.)).child(icon(mark, 15., c(MUTED))).child(text)
}

/// "On now · ends in" in green, or "Starts in", over the clock.
fn ev_status(root: &Root, e: &roblox::GameEvent, now: i64) -> Div {
    let on = e.start <= now;
    let tone = if on { OK } else { TEXT_2 };
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(px(T_S))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c(tone))
        .child(icon("clock", 15., c(tone)))
        .child(root.tr(if on { "gp.evEndsLabel" } else { "gp.evStartsLabel" }))
}

/// The time left as three boxes: days, hours, minutes.
fn ev_clock(root: &Root, secs: i64) -> Div {
    let s = secs.max(0);
    let parts = [(s / 86_400, "gp.evDays"), (s % 86_400 / 3_600, "gp.evHours"), (s % 3_600 / 60, "gp.evMins")];
    div().flex().gap(px(8.)).children(parts.into_iter().map(|(n, key)| {
        div()
            .flex_1()
            .min_w_0()
            .h(px(56.))
            .rounded(px(R_M))
            .bg(ca(WHITE, 0.07))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(div().text_size(px(T_GROUP)).line_height(px(23.)).font_weight(FontWeight::BOLD).font_features(tnum()).child(format!("{n:02}")))
            .child(div().text_size(px(T_XS)).text_color(c(MUTED)).child(root.tr(key)))
    }))
}

/// Join when the event is on (the game's Play row, the accounts picked); else Notify me (or Going, pressed again to
/// take it back), for a signed-in account only. `close`: the event's window shuts first.
fn ev_act(root: &Root, place: i64, e: &roblox::GameEvent, id: (&'static str, usize), now: i64, close: bool, this: WeakEntity<Root>) -> Button {
    use gpui_kit::component::WindowExt as _;
    if e.start <= now {
        return Button::new(id, root.tr("gp.evJoin")).icon("play").primary().on_click(move |_, w, cx| {
            if close {
                w.close_dialog(cx);
            }
            let _ = this.update(cx, |r, cx| join_event(r, cx));
        });
    }
    let signed = crate::pages::friends::signed(root).is_some_and(|s| !s.2.is_empty());
    let (going, ev) = (e.going, e.id.clone());
    let b = Button::new(id, root.tr(if going { "gp.evGoing" } else { "gp.evNotify" })).icon(if going { "check" } else { "bell" });
    let b = if going { b.tint() } else { b };
    b.disabled(!signed).on_click(move |_, _, cx| {
        let _ = this.update(cx, |r, cx| toggle_going(r, place, ev.clone(), cx));
    })
}

/// A game's events as cards, each its picture over its name, line, days and going count, the time left in boxes and
/// Join or Notify me (one event alone: its picture beside its words). A card's picture or name opens the event's page
/// here. None when nothing is on or to come.
fn events_block(root: &Root, place: i64, width: f32, cx: &mut Context<Root>) -> Option<AnyElement> {
    let list = root.games.events.get(&place).filter(|l| !l.is_empty())?;
    let now = crate::time::now_secs();
    let this = cx.weak_entity();
    let inner = (width - 2.).max(200.);
    let shown: Vec<(usize, &roblox::GameEvent)> = list.iter().take(9).enumerate().collect();
    let n = shown.len();
    let alone = n == 1 && inner >= 760.;
    // Equal cards sharing the row: up to 3 on a wide page, 2 on a middling one, and 4 as two rows of two, so no row
    // is left with one card and a hole.
    let most = if inner >= 900. { 3 } else if inner >= 520. { 2 } else { 1 };
    let per = match n.min(most) {
        3 if n % 3 != 0 && n % 2 == 0 => 2,
        p => p.max(1),
    };
    let gap = GAP + 2.;
    let tw = ((inner - gap * (per as f32 - 1.)) / per as f32).floor();
    let mut grid = div().flex().flex_wrap().gap(px(gap));
    for (idx, e) in shown {
        let pw = if alone { (tw * 0.5).floor() } else { tw };
        let ph = (pw * 9. / 16.).round();
        let pic = (!e.pic.is_empty()).then(|| images::pic_pair(&e.pic, pw, ph, cx)).flatten();
        let kind = ev_kind(root, &e.kind);
        let picture = div()
            .id(("gp-ev-pic", idx))
            .relative()
            .w(px(pw))
            .h(px(ph))
            .flex_none()
            .bg(ca(WHITE, 0.045))
            .map(|d| if alone { d.rounded_l(px(R_L)) } else { d.rounded_t(px(R_L)) })
            .overflow_hidden()
            .cursor_pointer()
            .on_click(event_page(place, &e.id, cx))
            .when_some(pic, |d, p| d.child(fade_in(img(p.0).size_full().object_fit(ObjectFit::Cover), &p.1)))
            .when(!kind.is_empty(), |d| d.child(div().absolute().left(px(12.)).top(px(12.)).child(photo_chip(kind, None))));
        let on = e.start <= now;
        let sub = Some(e.sub.clone()).filter(|t| !t.is_empty()).or_else(|| Some(e.about.clone()).filter(|t| !t.is_empty()));
        let about = Some(e.about.clone()).filter(|a| alone && !a.is_empty() && *a != e.sub);
        let meta = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(16.))
            .gap_y(px(4.))
            .text_size(px(T_S))
            .text_color(c(TEXT_2))
            .font_features(tnum())
            .child(ev_fact("calendar", ev_span(e)))
            .when_some(e.count, |d, n| d.child(ev_fact("users", root.i18n.tv("gp.evPeople", &[("n", &thousands(n))]))));
        let words = div()
            .flex_1()
            .min_w_0()
            .px(px(18.))
            .pt(px(16.))
            .pb(px(18.))
            .flex()
            .flex_col()
            .child(
                // (In a row of its own: the title is as wide as its words, and takes the mouse there alone.)
                div().flex().child(div()
                    .id(("gp-ev-name", idx))
                    .min_w_0()
                    .cursor_pointer()
                    .text_size(px(T_SEC))
                    .line_height(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .hover(|d| d.text_color(c(FACE)))
                    .on_click(event_page(place, &e.id, cx))
                    .child(e.title.clone())),
            )
            .when_some(sub, |d, t| d.child(div().mt(px(2.)).text_size(px(T_M)).text_color(c(MUTED)).truncate().child(t)))
            .when_some(about, |d, a| d.child(div().mt(px(8.)).text_size(px(T_M)).line_height(px(20.)).text_color(c(TEXT_2)).line_clamp(3).child(a)))
            .child(div().mt(px(10.)).child(meta))
            .when(alone, |d| d.child(div().flex_1()))
            .child(div().mt(px(16.)).child(ev_status(root, e, now)))
            .child(div().mt(px(8.)).child(ev_clock(root, if on { e.end - now } else { e.start - now })))
            .child(div().mt(px(16.)).child(ev_act(root, place, e, ("gp-ev-act", idx), now, false, this.clone()).wide()));
        grid = grid.child(
            div()
                .w(px(tw))
                .flex()
                .map(|d| if alone { d.flex_row() } else { d.flex_col() })
                .rounded(px(R_L))
                .map(|d| glass_ground(d, R_L))
                .shadow(block_edge())
                .child(picture)
                .child(words),
        );
    }
    let sub = root.i18n.tv("gp.evCount", &[("n", &list.len().min(9).to_string())]);
    Some(div().flex().flex_col().gap(px(12.)).child(heading(root.tr("gp.events"), Some(sub))).child(grid).into_any_element())
}

/// An event's page in a window over the game's, as Roblox's event page has it: its picture with its kind, name, line,
/// when it starts and ends, Join or Notify me, its link to copy and roblox.com's page; then how many are going and
/// the time left, its words in full and who holds it. Read again each time it draws (Notify me shows at once).
fn open_event(r: &mut Root, place: i64, id: String, window: &mut Window, cx: &mut Context<Root>) {
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::component::dialog::DialogEntrance;
    if window.has_active_dialog(cx) {
        return;
    }
    let close: SharedString = r.tr("common.close").into();
    let title: SharedString = r.tr("gp.evPage").into();
    let this = cx.weak_entity();
    window.open_dialog(cx, move |dialog, _, cx| {
        let now = crate::time::now_secs();
        let got = this.upgrade().and_then(|e| {
            let r = e.read(cx);
            let ev = r.games.events.get(&place)?.iter().find(|x| x.id == id)?.clone();
            let d = r.games.details.get(&place);
            let host = d.map(|d| d.creator.clone()).filter(|h| !h.is_empty());
            let verified = d.is_some_and(|d| d.creator_verified);
            let on = ev.start <= now;
            let link = format!("https://www.roblox.com/events/{}", ev.id);
            let copy_word = r.tr("gp.linkCopied");
            let (go, go2) = (this.clone(), this.clone());
            let keys = div()
                .mt(px(16.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(ev_act(r, place, &ev, ("gp-evd-act", 0), now, true, this.clone()).big())
                .child(Button::new("gp-evd-copy", r.tr("gp.evCopy")).icon("link").big().on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                    let word = copy_word.clone();
                    let _ = go.update(cx, |r, cx| {
                        r.toast = Some((word, "ok".into()));
                        cx.notify();
                    });
                }))
                .child({
                    let ev_id = ev.id.clone();
                    Button::new("gp-evd-roblox", r.tr("gp.evOpenRoblox")).icon_end("external").big().on_click(move |_, _, cx| {
                        let ev_id = ev_id.clone();
                        let _ = go2.update(cx, |r, _| r.send(Cmd::OpenRobloxPage { kind: "event".into(), id: ev_id.to_string() }));
                    })
                });
            let words = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(px(T_FIG)).line_height(px(30.)).font_weight(FontWeight::BOLD).child(ev.title.clone()))
                .when(!ev.sub.is_empty(), |d| d.child(div().mt(px(4.)).text_size(px(T_L)).line_height(px(20.)).text_color(c(TEXT_2)).child(ev.sub.clone())))
                .child(div().mt(px(8.)).text_size(px(T_M)).text_color(c(TEXT_2)).font_features(tnum()).child(ev_fact("calendar", format!("{} – {}", ev_moment(ev.start), ev_moment(ev.end)))))
                .child(keys);
            let going = ev.count.map(|n| {
                div()
                    .w(px(200.))
                    .flex_none()
                    .rounded(px(R_M))
                    .bg(ca(WHITE, 0.05))
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(4.))
                    .child(icon("users", 18., c(FACE)))
                    .child(div().mt(px(4.)).text_size(px(T_STAGE)).line_height(px(30.)).font_weight(FontWeight::BOLD).font_features(tnum()).child(thousands(n)))
                    .child(div().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(r.tr("gp.evGoingNow")))
            });
            let time = div()
                .flex_1()
                .min_w_0()
                .rounded(px(R_M))
                .bg(ca(WHITE, 0.05))
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(ev_status(r, &ev, now))
                .child(ev_clock(r, if on { ev.end - now } else { ev.start - now }));
            let about = Some(ev.about.clone()).filter(|a| !a.is_empty()).map(|a| {
                div()
                    .mt(px(22.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(heading(r.tr("gp.evAbout"), None))
                    .child(div().text_size(px(T_M)).line_height(px(21.)).text_color(c(TEXT_2)).child(a))
            });
            let host = host.map(|h| {
                div()
                    .mt(px(20.))
                    .pt(px(14.))
                    .border_t_1()
                    .border_color(c(LINE))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(T_M))
                    .child(div().text_color(c(MUTED)).child(r.tr("gp.evHost")))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(FACE))
                            .child(h)
                            .when(verified, |d| d.child(icon("creatorVerified", 16., rgb(0x335fff).into()))),
                    )
            });
            let rest = div()
                .mt(px(22.))
                .flex()
                .gap(px(12.))
                .children(going)
                .child(time);
            Some((ev.pic.clone(), ev_kind(r, &ev.kind), words, rest, about, host))
        });
        let body = match got {
            Some((pic_url, kind, words, rest, about, host)) => {
                let (pw, ph) = (320., 180.);
                let pic = (!pic_url.is_empty()).then(|| images::pic_pair(&pic_url, pw, ph, cx)).flatten();
                let picture = div()
                    .relative()
                    .w(px(pw))
                    .h(px(ph))
                    .flex_none()
                    .rounded(px(R_L))
                    .overflow_hidden()
                    .bg(ca(WHITE, 0.045))
                    .when_some(pic, |d, p| d.child(fade_in(img(p.0).size_full().object_fit(ObjectFit::Cover), &p.1)))
                    .when(!kind.is_empty(), |d| d.child(div().absolute().left(px(12.)).top(px(12.)).child(photo_chip(kind, None))));
                div()
                    .flex()
                    .flex_col()
                    .child(div().flex().items_start().gap(px(22.)).child(picture).child(words))
                    .child(rest)
                    .children(about)
                    .children(host)
                    .into_any_element()
            }
            // (The event ended and left the list while open.)
            None => div().py(px(24.)).text_color(c(MUTED)).child("—").into_any_element(),
        };
        framed(dialog, title.clone(), close.clone(), |_, w, cx| w.close_dialog(cx))
            .w(px(780.))
            .centered()
            .entrance(DialogEntrance::FadeSlide)
            .child(dialog_body(body))
    });
}

/// A shot's event page, open (BLOXKEEP_SHOT_EVENT=n: the list's nth).
#[cfg(feature = "shot")]
pub fn shot_event(r: &mut Root, place: i64, n: usize, window: &mut Window, cx: &mut Context<Root>) {
    if let Some(id) = r.games.events.get(&place).and_then(|l| l.get(n)).map(|e| e.id.clone()) {
        open_event(r, place, id, window, cx);
    }
}
/// A game's own pictures, asked once its details have named its universe.
fn want_shots(r: &mut Root, place: i64, universe: i64, cx: &mut Context<Root>) {
    if universe <= 0 || !r.games.asked_shots.insert(place) {
        return;
    }
    want_shot_clip(r, place, universe, cx);
    let rx = crate::requests::shots(universe);
    cx.spawn(async move |this, cx| {
        let got = rx.await.unwrap_or_default();
        // (None at all is a failed asking: Roblox sends its placeholder for a game without pictures.)
        let failed = got.is_empty();
        let _ = this.update(cx, |r, cx| {
            if !got.is_empty() {
                let state = cx.new(|_| CarouselState::new(got.len() + usize::from(r.games.shot_clips.contains_key(&place))));
                // (Shots: the row moved to picture n, BLOXKEEP_SHOT_PIC.)
                #[cfg(feature = "shot")]
                if let Some(n) = std::env::var("BLOXKEEP_SHOT_PIC").ok().and_then(|v| v.parse::<usize>().ok()) {
                    state.update(cx, |s, cx| s.set_selected_index(n, cx));
                }
                r.games.shots.insert(place, (got, state));
                cx.notify();
            }
        });
        if failed {
            cx.background_executor().timer(RETRY).await;
            let _ = this.update(cx, |r, _| {
                if may_retry(r, format!("shots:{place}")) {
                    r.games.asked_shots.remove(&place);
                }
            });
        }
    })
    .detach();
}

/// A game's gameplay clip, fetched once its pictures are in (~10 MB the first time, kept on this PC as a tile's is):
/// it goes first in the row, the row's turning made again for one more.
fn want_shot_clip(r: &mut Root, place: i64, universe: i64, cx: &mut Context<Root>) {
    if r.games.shot_clips.contains_key(&place) {
        return;
    }
    let dir = images::kept_dir("videos");
    let rx = roblox::run(move || roblox::preview_video(universe).and_then(|asset| roblox::video_file(asset, &dir)));
    cx.spawn(async move |this, cx| {
        let Ok(Some(path)) = rx.await else { return };
        let _ = this.update(cx, |r, cx| {
            let video = cx.new(|cx| crate::video::Video::new(path, cx));
            // Not playable on this PC (no decoder): the pictures alone.
            cx.subscribe(&video, move |r, _, _: &crate::video::Failed, cx| {
                r.games.shot_clips.remove(&place);
                restate_shots(r, place, cx);
            })
            .detach();
            r.games.shot_clips.insert(place, video);
            restate_shots(r, place, cx);
        });
    })
    .detach();
}

/// The row's turning made again for what it holds now (its clip came or went), at its start.
fn restate_shots(r: &mut Root, place: i64, cx: &mut Context<Root>) {
    let clip = usize::from(r.games.shot_clips.contains_key(&place));
    if let Some((pics, state)) = r.games.shots.get_mut(&place) {
        let n = pics.len() + clip;
        *state = cx.new(|_| CarouselState::new(n));
    }
    cx.notify();
}

/// A game's accounts over 7 days, summed here from the raw stays once both they and the game's details (which name
/// its universe) are in: history::game_accounts, rows shaped as the app's gameDetails gave them. An account still in
/// the app goes by its name there; one deleted, by the name its last stay kept.
pub fn set_play_history(r: &mut Root, raw: crate::history::PlayHistory) {
    r.games.history = Some(raw);
    r.games.stays.clear();
    r.games.recent_servers.clear();
    if let Some(place) = shown_place(r) {
        settle_stays(r, place);
    }
}

fn settle_stays(r: &mut Root, place: i64) {
    let Some(raw) = &r.games.history else { return };
    let (sessions, known, now) = (&raw.sessions, &raw.games, raw.now);
    let universe = r.games.details.get(&place).map(|d| d.universe).filter(|u| *u > 0)
        .unwrap_or_else(|| crate::history::universe_of(&sessions, &known, place));
    let bans = &raw.bans;
    let rows: Vec<Value> = crate::history::game_accounts(&sessions, &known, place, universe, now)
        .into_iter()
        .map(|stay| {
            let account = r.accounts().iter().find(|a| a.id.as_str() == stay.account);
            let name = account.map(crate::pages::accounts::label).filter(|n| !n.is_empty()).or(stay.label.clone()).unwrap_or_else(|| "–".into());
            let banned = account.is_some() && bans.iter().any(|b| b.account == stay.account && crate::history::same_game(&known, b.place, place));
            json!({
                "id": stay.account, "name": name, "minutes": (stay.seconds / 60.).round_ties_even() as i64, "kicks": stay.kicks,
                "kickWhy": if stay.idle { Value::from("AFK") } else { Value::Null }, "drops": stay.drops,
                "now": if stay.now { "ingame" } else if banned { "banned" } else { "" },
                "lastMs": if stay.now { Value::Null } else { Value::from(stay.last) },
            })
        })
        .collect();
    r.games.stays.insert(place, rows);
    let recent: Vec<Value> = crate::history::recent_servers(&sessions, place, universe, now)
        .into_iter()
        .map(|v| {
            let accounts: Vec<Value> = v
                .accounts
                .iter()
                .map(|w| {
                    let account = r.accounts().iter().find(|a| a.id.as_str() == w.account);
                    let name = account.map(crate::pages::accounts::label).filter(|n| !n.is_empty()).or(w.label.clone()).unwrap_or_else(|| "–".into());
                    json!({ "id": w.account, "name": name, "now": w.now })
                })
                .collect();
            json!({ "job": v.job, "place": v.place, "at": v.at, "now": v.now(), "accounts": accounts })
        })
        .collect();
    // (Cleared here: the ones from before then are left out, the one an account is in now stays.)
    let cleared = crate::prefs::get("recentCleared").and_then(|v| v.get(place.to_string()).and_then(Value::as_i64)).unwrap_or(0);
    let recent: Vec<Value> = recent.into_iter().filter(|v| v.get("now").and_then(Value::as_bool) == Some(true) || int(v, "at") > cleared).collect();
    r.games.recent_servers.insert(place, recent);
}

/// Recent servers' Clear: the game's servers up to now are no longer shown there (its play history is kept).
pub fn clear_recent_servers(r: &mut Root, place: i64) {
    let mut all = crate::prefs::get("recentCleared").filter(Value::is_object).unwrap_or_else(|| json!({}));
    all[place.to_string()] = json!(crate::time::now_secs() * 1000);
    crate::prefs::set("recentCleared", all);
    settle_stays(r, place);
}

impl Data {
    /// The vault or its accounts changed: the sign-in lent for the charts may be another vault's (or none was lent
    /// while there was no account), so it is asked again, with the rows it got.
    pub fn forget_sign_in(&mut self) {
        self.community = None;
        // (A reply still on its way is for the sign-in before: it is dropped.)
        self.sign_gen += 1;
        self.social = None;
        self.history = None;
        self.stays.clear();
        self.home_games = None;
        self.home_asked = None;
        self.recommended_all = false;
        if !self.asked_chart_account {
            return;
        }
        self.chart_signed_in = None;
        self.asked_chart_account = false;
        self.sorts = None;
        self.asked_sorts = false;
        self.rows.clear();
        self.asked_rows.clear();
    }
}

/// A pick in the charts' filters: a device or country asks every chart again for it (what was shown goes); a genre
/// only narrows what came.
pub(crate) fn pick_chart_filter(r: &mut Root, kind: &'static str, value: Option<String>, cx: &mut Context<Root>) {
    r.games.chart_menu = None;
    match kind {
        "genre" => r.games.chart_genre = value,
        "device" | "country" => {
            let value = value.unwrap_or_default();
            let slot = if kind == "device" { &mut r.games.chart_device } else { &mut r.games.chart_country };
            if *slot != value {
                *slot = value;
                r.games.filter_gen += 1;
                r.games.rows.clear();
                r.games.asked_rows.clear();
                r.games.row_at.clear();
                r.games.retries.retain(|k, _| !k.starts_with("row:"));
            }
        }
        _ => {}
    }
    cx.notify();
}

/// Roblox's charts: a sign-in from the app first, then the rows, then the row shown, then the icons of what's shown.
/// The active Roblox account's Continue and Recommended for you rows share one request.
fn want_home_games(r: &mut Root, cx: &mut Context<Root>) {
    let Some((id, user, cookie)) = crate::pages::friends::signed(r) else { return };
    if r.games.open.is_some() || r.games.view != View::Games || cookie.is_empty()
        || r.games.home_asked.is_some_and(|(u, t)| u == user && t.elapsed().as_secs() < 90)
    {
        return;
    }
    let asked_at = std::time::Instant::now();
    let sign_gen = r.games.sign_gen;
    r.games.home_asked = Some((user, asked_at));
    let rx = crate::catalog::home(id.clone());
    reply(rx, cx, move |r, got, cx| {
        if r.games.sign_gen != sign_gen || r.games.home_asked != Some((user, asked_at))
            || crate::pages::friends::signed(r).is_none_or(|(active, _, _)| active != id)
        {
            return;
        }
        if let Ok(home) = got {
            let places = home.continued.iter().map(|g| g.place).collect();
            r.games.home_games = Some((user, home));
            r.want_looks(places, cx);
        }
        cx.notify();
    });
}

fn active_home_games(root: &Root) -> Option<&roblox::HomeGames> {
    let (_, user, _) = crate::pages::friends::signed(root)?;
    root.games.home_games.as_ref().filter(|(id, _)| *id == user).map(|(_, home)| home)
}

fn want_roblox(r: &mut Root, _link: &crate::link::Link, cx: &mut Context<Root>) {
    want_home_games(r, cx);
    let sign = r.games.sign_gen;
    if !r.games.asked_chart_account {
        r.games.asked_chart_account = true;
        crate::ask::answer(crate::catalog::chart_account(), cx, move |r, got, cx| {
            if r.games.sign_gen != sign { return; }
            r.games.chart_signed_in = Some(got.unwrap_or(false));
            cx.notify();
        });
    }
    if r.games.chart_signed_in.is_none() { return; }
    if !r.games.asked_sorts {
        r.games.asked_sorts = true;
        let rx = crate::catalog::charts();
        cx.spawn(async move |this, cx| {
            let got = rx.await.unwrap_or_else(|_| Err(String::new()));
            let failed = got.is_err();
            let _ = this.update(cx, |r, cx| {
                if r.games.sign_gen == sign {
                    r.games.sorts = Some(got);
                    // (BLOXKEEP_SHOT_SORT=up-and-coming: a hidden shot with that chart picked in the filter.)
                    #[cfg(feature = "shot")]
                    if let Ok(id) = std::env::var("BLOXKEEP_SHOT_SORT") {
                        r.games.sort_at = Some(id);
                    }
                    // An answer: the tries start over, so a few passing failures over a long session don't end them.
                    if !failed {
                        r.games.retries.remove("sorts");
                    }
                    cx.notify();
                }
            });
            // Failed: asked again after a while (the charts said "failed" until the app restarted).
            if failed {
                cx.background_executor().timer(RETRY).await;
                let _ = this.update(cx, |r, cx| {
                    if r.games.sign_gen == sign && may_retry(r, "sorts".into()) {
                        r.games.asked_sorts = false;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }
    if !r.games.asked_filters {
        r.games.asked_filters = true;
        crate::ask::answer(crate::catalog::chart_filters(), cx, |r, got, cx| {
            match got {
                Ok(Ok(filters)) => r.games.chart_filters = Some(filters),
                _ => ask_later("filters".into(), cx, |r, _| r.games.asked_filters = false),
            }
            cx.notify();
        });
    }
    // Every chart is a row of its own now (rows that step sideways, as Roblox's charts page has them), so
    // each is asked; the first dozen.
    let every: Vec<roblox::Sort> = match &r.games.sorts {
        Some(Ok(sorts)) => sorts.iter().enumerate().filter(|(k, s)| *k < CHART_ROWS || r.games.sort_at.as_deref() == Some(s.id.as_str())).map(|(_, s)| s.clone()).collect(),
        _ => Vec::new(),
    };
    for sort in every {
        if r.games.asked_rows.insert(sort.id.clone()) {
            let id = sort.id.clone();
            let fgen = r.games.filter_gen;
            let rx = crate::catalog::chart(sort, r.games.chart_device.clone(), r.games.chart_country.clone());
            cx.spawn(async move |this, cx| {
                let got = rx.await.unwrap_or_else(|_| Err(String::new()));
                let failed = got.is_err();
                let _ = this.update(cx, |r, cx| {
                    if r.games.sign_gen == sign && r.games.filter_gen == fgen {
                        r.games.rows.insert(id.clone(), got);
                        if !failed {
                            r.games.retries.remove(&format!("row:{id}"));
                        }
                        cx.notify();
                    }
                });
                if failed {
                    cx.background_executor().timer(RETRY).await;
                    let _ = this.update(cx, |r, cx| {
                        if r.games.sign_gen == sign && r.games.filter_gen == fgen && may_retry(r, format!("row:{id}")) {
                            r.games.asked_rows.remove(&id);
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }
    }
    let mut want: Vec<i64> = Vec::new();
    if let Some(home) = active_home_games(r) {
        want.extend(home.recommended.iter().map(|g| g.universe));
    }
    // A row's pictures as far as its next page (24 at least): the rest come as it is stepped through.
    // (Icons only: a tile drawn wide asks for its own wide picture as it is drawn, art and ask_covers.)
    if let Some(Ok(sorts)) = &r.games.sorts {
        for sort in sorts.iter().take(CHART_ROWS) {
            if let Some(Ok(list)) = r.games.rows.get(&sort.id) {
                let at = r.games.row_at.get(&sort.id).map_or(0, |a| a.0);
                let upto = (at + 24).min(list.len());
                want.extend(list[..upto].iter().map(|g| g.universe));
            }
        }
        if let Some(Ok(list)) = r.games.sort_at.as_ref().and_then(|id| r.games.rows.get(id)) {
            want.extend(list.iter().map(|g| g.universe));
        }
    }
    if let Some((_, Some(Ok(list)))) = &r.games.found {
        want.extend(list.iter().map(|g| g.universe));
    }
    // (The first games of the chart shown, under a game's page.)
    if let Some(Ok(list)) = shown_sort(r).and_then(|s| r.games.rows.get(&s.id)) {
        want.extend(list.iter().take(12).map(|g| g.universe));
    }
    if let Some((_, Some(Ok(list)))) = &r.games.switch_found {
        want.extend(list.iter().take(8).map(|g| g.universe));
    }
    want.retain(|u| *u > 0 && !r.games.icons.contains_key(u) && !r.games.asked_icons.contains(u));
    want.sort_unstable();
    want.dedup();
    if !want.is_empty() {
        r.games.asked_icons.extend(want.iter().copied());
        let asked = want.clone();
        let rx = crate::requests::icons(want);
        cx.spawn(async move |this, cx| {
            let icons = rx.await.unwrap_or_default();
            // (Roblox answers every game, a placeholder for one without an icon: one left out wasn't answered.)
            let missed: Vec<i64> = asked.into_iter().filter(|u| !icons.contains_key(u)).collect();
            let _ = this.update(cx, |r, cx| {
                // (Icons are the same whoever is signed in: one asked before a vault switch is still right.)
                r.games.icons.extend(icons);
                cx.notify();
            });
            if !missed.is_empty() {
                cx.background_executor().timer(RETRY).await;
                let _ = this.update(cx, |r, cx| {
                    for u in &missed {
                        if may_retry(r, format!("icon:{u}")) {
                            r.games.asked_icons.remove(u);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
    // The game that leads the chart shown is drawn big: a sharper picture for it.
    let lead = shown_sort(r).and_then(|s| r.games.rows.get(&s.id).and_then(|l| l.as_ref().ok()).and_then(|l| l.first()).map(|g| g.universe)).filter(|u| *u > 0);
    if let Some(u) = lead {
        if r.games.asked_big.insert(u) {
            let rx = crate::requests::covers(vec![u], "768x432".into());
            cx.spawn(async move |this, cx| {
                let got = rx.await.unwrap_or_default();
                let failed = !got.contains_key(&u);
                let _ = this.update(cx, |r, cx| {
                    r.games.covers_big.extend(got);
                    cx.notify();
                });
                if failed {
                    cx.background_executor().timer(RETRY).await;
                    let _ = this.update(cx, |r, cx| {
                        if may_retry(r, format!("big:{u}")) {
                            r.games.asked_big.remove(&u);
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }
    }
}

/// The charts' row shown: the one picked, else the first.
fn shown_sort(r: &Root) -> Option<roblox::Sort> {
    let Some(Ok(sorts)) = &r.games.sorts else { return None };
    r.games.sort_at.as_ref().and_then(|id| sorts.iter().find(|s| s.id == *id)).or(sorts.first()).cloned()
}

/// Roblox's search as the box is typed in: its words held a moment (a third of a second without a key) are asked,
/// as Roblox's own search box does, not only on Enter. Until the answer comes, the page says it is looking, not
/// "Nothing matches".
pub fn search_soon(r: &mut Root, cx: &mut Context<Root>) {
    let q = r.game_search.read(cx).value().trim().to_string();
    r.games.typed += 1;
    if q.is_empty() {
        r.games.found = None;
        cx.notify();
        return;
    }
    // (Shown as being looked for at once, the last answer's games kept until the new one comes.)
    if r.games.found.as_ref().is_none_or(|(at, _)| *at != q) {
        let kept = r.games.found.take().and_then(|(_, got)| got).filter(|g| g.as_ref().is_ok_and(|g| !g.is_empty()));
        r.games.found = Some((q.clone(), kept));
    }
    cx.notify();
    let seq = r.games.typed;
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(std::time::Duration::from_millis(330)).await;
        let _ = this.update(cx, |r, cx| {
            if r.games.typed == seq {
                search(r, cx);
            }
        });
    })
    .detach();
}

/// Roblox's search for what Games' box holds (Enter, or a moment after the last key).
pub fn search(r: &mut Root, cx: &mut Context<Root>) {
    let q = r.game_search.read(cx).value().trim().to_string();
    if q.is_empty() {
        r.games.found = None;
        cx.notify();
        return;
    }
    r.go(Page::Games);
    r.games.open = None;
    r.games.view = View::Games;
    r.games.home_library = None;
    r.games.found = Some((q.clone(), None));
    r.games.clubs_found = Some((q.clone(), None));
    cx.notify();
    let (ask, q2) = (q.clone(), q.clone());
    let rx = crate::requests::club_search(ask);
    reply(rx, cx, move |r, got, cx| {
        if r.games.clubs_found.as_ref().is_some_and(|(at, _)| *at == q2) {
            r.games.clubs_found = Some((q2, Some(got)));
            cx.notify();
        }
    });
    let ask = q.clone();
    let rx = crate::catalog::search(ask);
    reply(rx, cx, move |r, got, cx| {
        if r.games.found.as_ref().is_some_and(|(at, _)| *at == q) {
            r.games.found = Some((q, Some(got)));
            cx.notify();
        }
    });
}

