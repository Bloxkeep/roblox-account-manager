// Statistics: play time (the old StatsView.tsx's Statistics) and Activity (what the app saw), a switch between them.
// Statistics: four figures with the change from the period before; today as a timeline (an account a row, its stays in
// its game's colour, a red end where one dropped), or for 7 and 30 days a bar a day and the hours of each day; why
// windows dropped; the games as boxes sized by their play time (a click counts only that game); each account as a card
// (7 and 30 days: a click opens its own timeline); by preset. Activity: the events newest first by day, filtered by
// account (a small menu) and kind (chips), exported as CSV, a page more at a time. Figures and events are asked for when
// the page opens and every 30 s while it is shown. The commands are the app's: playStats, activity, exportActivity.
use bk_base::cmd::Cmd;
use std::time::{Duration, Instant};

use gpui_kit::{prelude::*, *};
use gpui_kit::component::input::{InputEvent, InputState};
use bk_base::reply::{PlayStats, StatsAccount};
use serde_json::json;

use crate::{images, kit::*, shell::Root, theme::*};
use crate::time::{civil, day_long, day_short, dm, weekday};
use crate::ask::answer;
use super::log_ink::{self, Area, Mark, cut};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Stats,
    Activity,
    /// What Bloxkeep did and ran into this run, line by line (core/log.rs's Console).
    Console,
    /// Is the network good enough for Roblox (network.rs).
    Network,
}

const PERIODS: [i64; 3] = [1, 7, 30];
const GROUPS: [&str; 5] = ["play", "drops", "schedule", "signin", "updates"];
const PAGE: i64 = 100;
const REFRESH: Duration = Duration::from_secs(30);
/// Home shows this many of the newest events.
const HOME_ROWS: i64 = 6;

pub struct Data {
    pub tab: Tab,
    pub days: i64,
    /// One game's figures only (picked on the games' boxes), by its key.
    pub game: Option<String>,
    pub data: Option<PlayStats>,
    /// The hue of each game of `data` (hues_of).
    hues: std::collections::HashMap<String, f32>,
    failed: bool,
    seq: u64,
    /// 7 and 30 days: the account whose own timeline is open under the cards.
    pub open: Option<String>,
    pub log: Option<bk_base::reply::ActivityPage>,
    log_failed: bool,
    log_seq: u64,
    pub account: String,
    pub group: String,
    limit: i64,
    /// The log's page shown (PAGE lines each; only that page is read).
    log_page: usize,
    /// The account filter's menu is open.
    pub menu: bool,
    account_query: Option<Entity<InputState>>,
    /// Today's clock: the account pointed at (its ring stands out, the middle says its time).
    active: Option<String>,
    last: Option<Instant>,
    /// Hide names as the figures were asked with: turned on or off, they are asked again (the names come from the app).
    hid: Option<bool>,
    pub scroll: ScrollHandle,
    /// Home's "Recent activity": the newest events of every account, when they were asked, and Hide names then.
    home_log: Option<bk_base::reply::ActivityPage>,
    home_at: Option<Instant>,
    /// Home's events are to be asked again shortly (a state came right after the last asking).
    home_due: bool,
    home_hid: Option<bool>,
    /// Home's asking now: an older one's late reply is dropped.
    home_seq: u64,
    /// An export under way: another click waits for it.
    exporting: bool,
    /// The Console: its lines (oldest first, as the app keeps them), the version they are, and whether it is asking now.
    pub con: Option<Vec<bk_base::reply::ConsoleLine>>,
    con_ver: u64,
    con_asking: bool,
    /// Its filters: 0 every line, 1 errors, 2 accounts; one source or account clicked on; one minute of the strip.
    pub con_kind: u8,
    pub con_source: Option<String>,
    pub con_account: Option<String>,
    /// The Console's lines as a list GPUI draws only the visible part of; it follows the newest line while it is at the
    /// bottom.
    con_list: ListState,
    /// The lines as shown (filtered, names hidden, times written), made again only when what they come from changed.
    con_rows: std::cell::RefCell<(Option<ConKey>, std::rc::Rc<Vec<ConRow>>)>,
    /// The Network tab's check and joins.
    pub net: super::network::Data,
}

/// What the shown lines come from: the lines' version, the filters, Hide names.
#[derive(Clone, PartialEq)]
struct ConKey {
    ver: u64,
    kind: u8,
    source: Option<String>,
    account: Option<String>,
    hide: bool,
    /// The search's words, folded (kit::folded).
    q: String,
}

/// One Console line ready to draw.
struct ConRow {
    id: u64,
    at: String,
    source: String,
    /// Its [source]'s colour where the line says how it went (kind_color), else by what it is about (`area`).
    tone: Option<u32>,
    area: Area,
    account: String,
    account_shown: String,
    text: String,
    /// The stretches of `text` with a colour of their own.
    marks: Vec<(std::ops::Range<usize>, Mark)>,
    bad: bool,
    again: Option<String>,
}

impl Default for Data {
    fn default() -> Self {
        // The tab and period last picked (StatsView.tsx's rm.statsTab, rm.statsDays).
        let days = crate::prefs::get("statsDays").and_then(|v| v.as_i64()).filter(|d| PERIODS.contains(d)).unwrap_or(7);
        let picked = crate::prefs::get("statsTab").and_then(|v| v.as_str().map(str::to_string));
        #[cfg(feature = "shot")]
        let picked = std::env::var("BLOXKEEP_SHOT_STATS_TAB").ok().or(picked);
        let tab = match picked.as_deref() {
            Some("activity") => Tab::Activity,
            Some("console") => Tab::Console,
            Some("network") => Tab::Network,
            _ => Tab::Stats,
        };
        Self {
            tab,
            days,
            game: None,
            data: None,
            hues: Default::default(),
            failed: false,
            seq: 0,
            open: None,
            log: None,
            log_failed: false,
            log_seq: 0,
            account: String::new(),
            group: String::new(),
            limit: PAGE,
            log_page: 0,
            menu: false,
            account_query: None,
            active: None,
            last: None,
            hid: None,
            scroll: ScrollHandle::new(),
            home_log: None,
            home_at: None,
            home_due: false,
            home_hid: None,
            home_seq: 0,
            exporting: false,
            con: None,
            con_ver: u64::MAX,
            con_asking: false,
            con_kind: 0,
            con_source: None,
            con_account: None,
            con_list: {
                let l = ListState::new(0, ListAlignment::Top, px(400.)).with_uniform_item_height(px(20.));
                l.set_follow_mode(FollowMode::Tail);
                l
            },
            con_rows: Default::default(),
            net: Default::default(),
        }
    }
}

/// A moment of the figures in seconds since 1970 (0 when not given).
fn secs(at: Option<bk_base::base::Stamp>) -> i64 {
    at.map_or(0, |t| t.unix_secs())
}

// ───────────────────────── asking the app ─────────────────────────

/// Fresh figures and events when the page opens and every 30 s while it is shown.
pub fn want(r: &mut Root, cx: &mut Context<Root>) {
    if r.stats.tab == Tab::Network {
        super::network::want(r, cx);
    }
    let hide = r.state.hide_names;
    if r.stats.hid != Some(hide) {
        r.stats.hid = Some(hide);
        r.stats.last = None;
    }
    if r.stats.last.is_some_and(|t| t.elapsed() < REFRESH) {
        return;
    }
    r.stats.last = Some(Instant::now());
    load_stats(r, cx);
    load_log(r, cx);
    // While the page stays open, the next round comes even if nothing else redraws it.
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(REFRESH + Duration::from_millis(50)).await;
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

/// The figures for the period (and game) picked; a reply to an older request is dropped, a failed one keeps the figures
/// already shown. The app sent a new state (a window opened, joined, dropped, closed): Home's newest events are asked
/// again instead of waiting out their half minute, two seconds apart at the least, as states come in bursts.
pub fn state_changed(r: &mut Root, cx: &mut Context<Root>) {
    const APART: Duration = Duration::from_secs(2);
    let Some(since) = r.stats.home_at.map(|t| t.elapsed()) else { return };
    if since >= APART {
        r.stats.home_at = None;
    } else if !r.stats.home_due {
        r.stats.home_due = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(APART - since).await;
            // (Asked again now: only Home's page shows them, nothing is drawn until they come.)
            let _ = this.update(cx, |r, cx| {
                r.stats.home_due = false;
                r.stats.home_at = None;
                r.want_home_data(cx);
            });
        })
        .detach();
    }
}

/// Home's newest events (every account, every kind), asked when Home opens, when the app's state changes and every
/// 30 s while it is shown.
pub fn want_home(r: &mut Root, cx: &mut Context<Root>) {
    let hide = r.state.hide_names;
    if r.stats.home_hid != Some(hide) {
        r.stats.home_hid = Some(hide);
        r.stats.home_at = None;
    }
    if r.stats.home_at.is_some_and(|t| t.elapsed() < REFRESH) {
        return;
    }
    let Some(link) = r.link.clone() else { return };
    r.stats.home_at = Some(Instant::now());
    r.stats.home_seq += 1;
    let mine = r.stats.home_seq;
    // (Several times the lines shown: a visit comes as several (opened, joined, closed), and Home shows it once.)
    let rx = link.typed::<bk_base::reply::ActivityPage>(Cmd::Activity { account: None, group: None, limit: HOME_ROWS as i64 * 6, offset: 0 });
    cx.spawn(async move |this, cx| {
        let got = rx.await;
        let _ = this.update(cx, |r, cx| {
            if r.stats.home_seq == mine
                && let Ok(Ok(v)) = got
                && r.stats.home_log.as_ref() != Some(&v)
            {
                // (Shown by Home's page alone: an answer the same as the last draws nothing, a new one the page.)
                r.stats.home_log = Some(v);
                r.page_changed(cx);
            }
        });
    })
    .detach();
}

/// Home's foot: the newest stays and events, a line each (when, who, what), and "See all" to Statistics' Activity;
/// a quiet empty box while there are none.
pub fn recent(root: &Root, cx: &mut Context<Root>) -> Option<AnyElement> {
    let log = root.stats.home_log.as_ref()?;
    // One line a visit: an account's lines about one game close together (opened, joined, a bot check solved, a planned
    // restart, closed) are one; the newest says it, with the game, its picture and the time played that any of them
    // knew.
    const VISIT: i64 = 30 * 60;
    let mut visits: Vec<(bk_base::reply::ActivityRow, i64)> = Vec::new();
    for e in &log.entries {
        let at = e.at.unix_secs();
        let same = |v: &(bk_base::reply::ActivityRow, i64)| {
            e.account_id.is_some()
                && v.0.account_id == e.account_id
                && v.1 - at <= VISIT
                && (e.game.is_none() || v.0.game.is_none() || v.0.game == e.game)
        };
        match visits.iter_mut().find(|v| same(v)) {
            Some(v) => {
                v.1 = at;
                if v.0.game.is_none() {
                    v.0.game = e.game.clone();
                }
                if v.0.icon_url.is_none() {
                    v.0.icon_url = e.icon_url.clone();
                }
                if v.0.played_secs.is_none() {
                    v.0.played_secs = e.played_secs;
                    v.0.playing |= e.playing;
                }
            }
            None => visits.push((e.clone(), at)),
        }
    }
    let entries: Vec<&bk_base::reply::ActivityRow> = visits.iter().map(|v| &v.0).take(HOME_ROWS as usize).collect();
    let now = crate::time::now_secs();
    let today = local_day(now);
    let mut list = div().flex().flex_col();
    if entries.is_empty() {
        list = list.child(
            div().h(px(96.)).flex().flex_col().items_center().justify_center().gap(px(8.)).child(icon("history", 20., c(MUTED))).child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("home.recentNone"))),
        );
    }
    for (i, e) in entries.iter().copied().enumerate() {
        let at = e.at.unix_secs();
        let tone = entry_tone(e);
        let (when, under) = if local_day(at) == today { (crate::time::ago(now - at, &root.i18n), clock_at(root, at)) } else { (day_heading(root, local_day(at), today), clock_at(root, at)) };
        let name = e.account.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| if about_roblox(e) { "Roblox".into() } else { "Bloxkeep".into() });
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(8.))
                .py(px(9.))
                .when(i > 0, |d| d.border_t_1().border_color(c(LINE)))
                .child(div().size(px(7.)).flex_none().rounded_full().bg(tone))
                .child(entry_picture(root, e, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap(px(8.))
                                .min_w_0()
                                // (Not said twice: "Roblox" before "Roblox updated to …".)
                                .when(!e.text.starts_with(&format!("{name} ")), |d| d.child(div().flex_none().max_w(px(200.)).truncate().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(name)))
                                .child(div().flex_1().min_w_0().truncate().text_size(px(T_L)).text_color(words_ink(tone)).child(entry_words(root, e, cx))),
                        )
                        .children(entry_lines(root, e, cx))
                        .children(entry_details(root, e)),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(3.))
                        .font_features(tnum())
                        .child(div().text_size(px(T_S)).text_color(c(TEXT_2)).child(when))
                        .child(div().text_size(px(T_XS)).text_color(c(MUTED)).child(under)),
                ),
        );
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(section_head(root.tr("home.recentLog"), None).child(crate::pages::home::see_all(
                "home-log-all",
                root.tr("home.all"),
                cx.listener(|r, _, _, cx| {
                    r.stats.tab = Tab::Activity;
                    r.go(crate::pages::Page::Stats);
                    cx.notify();
                }),
            )))
            .child(card().child(list))
            .into_any_element(),
    )
}

fn load_stats(r: &mut Root, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    r.stats.seq += 1;
    let mine = r.stats.seq;
    let rx = link.typed::<PlayStats>(Cmd::PlayStats { game: r.stats.game.as_deref().map(str::to_string), days: r.stats.days as i64 });
    answer(rx, cx, move |r, got, cx| {
        if r.stats.seq != mine {
            return;
        }
        match got {
            Ok(Ok(v)) => {
                r.stats.hues = hues_of(v.games.iter().map(|g| g.key.as_str()));
                r.stats.data = Some(v);
                r.stats.failed = false;
                // BLOXKEEP_SHOT_SCROLL=900: a shot of the page scrolled down that far, once there is something to scroll.
                #[cfg(feature = "shot")]
                if let Ok(y) = std::env::var("BLOXKEEP_SHOT_SCROLL").map(|v| v.parse::<f32>().unwrap_or(0.)) {
                    r.stats.scroll.set_offset(point(px(0.), px(-y)));
                }
            }
            _ => r.stats.failed = true,
        }
        cx.notify();
    });
}

fn activity_filter(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

fn load_log(r: &mut Root, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    r.stats.log_seq += 1;
    let mine = r.stats.log_seq;
    let rx = link.typed::<bk_base::reply::ActivityPage>(Cmd::Activity { account: activity_filter(&r.stats.account), group: activity_filter(&r.stats.group), limit: r.stats.limit as i64, offset: (r.stats.log_page as i64 * PAGE) as i64 });
    answer(rx, cx, move |r, got, cx| {
        if r.stats.log_seq != mine {
            return;
        }
        match got {
            Ok(Ok(v)) => {
                r.stats.log = Some(v);
                // BLOXKEEP_SHOT_SCROLL=900: a shot of the list scrolled down that far.
                #[cfg(feature = "shot")]
                if let Ok(y) = std::env::var("BLOXKEEP_SHOT_SCROLL").map(|v| v.parse::<f32>().unwrap_or(0.)) {
                    r.stats.scroll.set_offset(point(px(0.), px(-y)));
                }
                r.stats.log_failed = false;
            }
            _ => r.stats.log_failed = true,
        }
        cx.notify();
    });
}

pub fn export(r: &mut Root, cx: &mut Context<Root>) {
    let Some(link) = r.link.clone() else { return };
    if r.stats.exporting {
        return;
    }
    r.stats.exporting = true;
    let rx = link.typed::<Option<i64>>(Cmd::ExportActivity { account: activity_filter(&r.stats.account), group: activity_filter(&r.stats.group) });
    answer(rx, cx, move |r, got, cx| {
        r.stats.exporting = false;
        match got {
            Ok(Ok(v)) => {
                let n = v.unwrap_or(0);
                if n > 0 {
                    r.toast = Some((r.i18n.tn("alog.exported", n, &[("n", &thousands(n))]), "ok".into()));
                }
            }
            Ok(Err(e)) => r.toast = Some((e, "bad".into())),
            Err(_) => {}
        }
        cx.notify();
    });
}

// ───────────────────────── words for numbers and times ─────────────────────────

/// "35 phút", "2 giờ 5 phút", "2 giờ" (the old page's playedText).
pub fn played(root: &Root, seconds: i64) -> String {
    let m = seconds.max(0) / 60;
    let h = m / 60;
    if m < 60 {
        root.i18n.tv("dur.min", &[("m", &m.to_string())])
    } else if m % 60 > 0 {
        root.i18n.tv("dur.hour", &[("h", &thousands(h)), ("m", &(m % 60).to_string())])
    } else {
        root.i18n.tv("dur.hours", &[("h", &thousands(h))])
    }
}

fn offset() -> i64 {
    crate::time::utc_offset_secs()
}

/// A moment's local time of day: "07:05" in Vietnamese, "7:05 AM" in English.
fn clock_at(root: &Root, at: i64) -> String {
    let t = (at + offset()).rem_euclid(86400);
    let (h, m) = (t / 3600, t / 60 % 60);
    let _ = root;
    crate::lang::cur().hm(h, m)
}

/// Hour h as a mark on a scale: "07:00", "7 AM".
fn hour_mark(root: &Root, h: i64) -> String {
    let _ = root;
    crate::lang::cur().hour(h)
}

fn local_day(at: i64) -> i64 {
    (at + offset()).div_euclid(86400)
}

/// A day's short name under a bar: "T2"…"CN" / "Mon"…; or its date ("9/11", "11/9") when the period is long.
fn day_label(day: i64, many: bool) -> String {
    if many {
        let (_, m, d) = civil(day);
        return dm(d, m);
    }
    day_short(weekday(day))
}

/// An Activity day's heading: Today, Yesterday, "Thứ Hai, 9 tháng 11", "Monday, November 9" (the year when not this one).
fn day_heading(root: &Root, day: i64, today: i64) -> String {
    if day == today {
        return root.tr("alog.today");
    }
    if day == today - 1 {
        return root.tr("alog.yesterday");
    }
    let (y, m, d) = civil(day);
    let (ty, _, _) = civil(today);
    let name = day_long(weekday(day));
    let l = crate::lang::cur();
    let date = if y != ty { l.date_long(d, m, y) } else { l.day_month(d, m) };
    // (French writes no comma after the day's name: "lundi 9 novembre".)
    if l.code == "fr" {
        format!("{name} {date}")
    } else if l.east_asian() {
        format!("{date} {name}")
    } else {
        format!("{name}, {date}")
    }
}

// ───────────────────────── colours ─────────────────────────

/// The web page's accent on its default theme (app.css --accent): the charts' bars and the clock's hand.
const ACCENT: u32 = 0x22c55e;
/// The busiest hour of the heat map: the accent leaned 40 % towards the text colour (app.css --heat).
const HEAT: u32 = 0x72d59a;
/// The alts board's medals (app.css .cm-board).
const GOLD: u32 = 0xe8b931;
const SILVER: u32 = 0xb8c0cc;
const BRONZE: u32 = 0xc98a55;
const EYE: u32 = 0x1d1a14;

/// A game's own hue in degrees, the same everywhere it shows (clock, boxes, cards), kept off red, which says "dropped".
pub(crate) fn hue_of(key: &str) -> f32 {
    let mut h: u32 = 0;
    for u in key.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(u as u32);
    }
    (40 + h % 280) as f32
}

/// oklch(l c h / alpha) as sRGB (Björn Ottosson's OKLab), clamped into the screen's colours.
pub(crate) fn oklch(l: f32, chroma: f32, deg: f32, alpha: f32) -> Hsla {
    let (a, b) = (chroma * deg.to_radians().cos(), chroma * deg.to_radians().sin());
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let lin = [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ];
    let gamma = |x: f32| {
        let x = x.clamp(0., 1.);
        if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1. / 2.4) - 0.055 }
    };
    Rgba { r: gamma(lin[0]), g: gamma(lin[1]), b: gamma(lin[2]), a: alpha }.into()
}

/// Games' hues, the biggest first: each its own (hue_of), moved on where one before it is too near to tell apart (two
/// greens side by side in one bar).
pub(crate) fn hues_of<'a>(keys: impl Iterator<Item = &'a str>) -> std::collections::HashMap<String, f32> {
    let apart = |a: f32, b: f32| (a - b).abs().min(360. - (a - b).abs());
    let mut taken: Vec<f32> = Vec::new();
    let mut hues = std::collections::HashMap::new();
    for key in keys {
        let own = hue_of(key);
        // (Seven fit 40 degrees apart in the 280 that aren't red.)
        let hue = (0..14).map(|n| 40. + (own - 40. + n as f32 * 20.).rem_euclid(280.)).find(|h| taken.iter().all(|t| apart(*h, *t) >= 38.)).unwrap_or(own);
        if taken.len() < 7 {
            taken.push(hue);
        }
        hues.insert(key.to_string(), hue);
    }
    hues
}

/// A game's colour: its hue at the web page's lightness and strength (app.css --g-l .66, --g-c .14).
fn game_color(root: &Root, key: &str) -> Hsla {
    oklch(0.68, 0.14, root.stats.hues.get(key).copied().unwrap_or_else(|| hue_of(key)), 1.)
}

// ───────────────────────── the page ─────────────────────────

pub fn stats(root: &Root, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let st = &root.stats;
    let on_stats = st.tab == Tab::Stats;
    let data = st.data.as_ref();
    let never = data.is_some_and(|d| d.sessions == 0 && !d.recorded);

    let switch = Segmented::new(
        "st-tab",
        match st.tab {
            Tab::Stats => "s",
            Tab::Activity => "a",
            Tab::Console => "c",
            Tab::Network => "n",
        },
    )
    .item("s", root.tr("stats.title"))
    .item("a", root.tr("alog.title"))
    .item("c", root.tr("con.title"))
    .item("n", root.tr("nw.tab"))
    .on_select({
            let this = cx.entity().downgrade();
            move |v, _, cx| {
                let (t, name) = match v.as_ref() {
                    "a" => (Tab::Activity, "activity"),
                    "c" => (Tab::Console, "console"),
                    "n" => (Tab::Network, "network"),
                    _ => (Tab::Stats, "stats"),
                };
                crate::prefs::set("statsTab", json!(name));
                let _ = this.update(cx, |r, cx| {
                    r.stats.tab = t;
                    r.stats.menu = false;
                    cx.notify();
                });
            }
        });
    let period = PERIODS
        .iter()
        .fold(Segmented::new("st-period", st.days.to_string()), |seg, d| seg.item(d.to_string(), root.tr(&format!("stats.period.{d}"))))
        .on_select({
            let this = cx.entity().downgrade();
            move |v, _, cx| {
                let d: i64 = v.parse().unwrap_or(7);
                let _ = this.update(cx, |r, cx| {
                    if r.stats.days != d {
                        crate::prefs::set("statsDays", json!(d));
                        r.stats.days = d;
                        r.stats.open = None;
                        r.stats.failed = false;
                        // (The old period's figures don't stay up under the new one's name while it is read.)
                        r.stats.data = None;
                        load_stats(r, cx);
                    }
                    cx.notify();
                });
            }
        });

    let inner = width - 2. * SIDE;
    let has_replay = root.recap_home.replay.year > 0;
    // Too narrow for the title, the buttons, the period and the tabs in one row: the last two take a row of their own
    // (on every tab, so the tabs stay put).
    let two_rows = inner < if has_replay { 1260. } else { 1060. };
    let row = || div().flex().items_center().gap(px(12.));
    let first = row()
        // The title with what is counted under it (StatsView.tsx's page head), then the period and the switch.
        .child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(T_TITLE)).line_height(px(38.)).font_weight(FontWeight::BOLD).child(root.tr("nav.stats")))
                .child(div().truncate().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr(match st.tab {
                    Tab::Stats => "stats.note",
                    Tab::Activity => "alog.note",
                    Tab::Console => "con.note",
                    Tab::Network => "nw.note",
                }))),
        )
        .when(on_stats && !never, |d| {
            d.child(Button::new("st-recap", root.tr("rc.open")).icon("calendar").on_click(cx.listener(|r, _, window, cx| crate::pages::recap::open(r, None, window, cx))))
        })
        .when(on_stats && has_replay, |d| {
            d.child(Button::new("st-replay", format!("Roblox Replay {}", root.recap_home.replay.year)).icon("history").on_click(cx.listener(|r, _, window, cx| crate::pages::recap::replay::open(r, window, cx))))
        });
    // (The tabs last, at the right edge: they stay put when a tab without the period shows.)
    let period = (on_stats && !never).then_some(period);
    let header = div().flex_none().px(px(SIDE)).pt(px(22.)).pb(px(16.)).flex().flex_col().gap(px(12.)).map(|d| {
        if two_rows {
            d.child(first).child(row().children(period).child(div().flex_1()).child(switch))
        } else {
            d.child(first.children(period).child(switch))
        }
    });
    let body = match st.tab {
        Tab::Stats => figures(root, inner, cx).into_any_element(),
        Tab::Activity => activity(root, cx).into_any_element(),
        Tab::Console => div().into_any_element(),
        Tab::Network => super::network::page(root, inner, cx).into_any_element(),
    };
    div()
        .id("stats")
        .size_full()
        .rounded(px(R_PANEL))
        .bg(c(PANEL))
        .overflow_hidden()
        .relative()
        .flex()
        .flex_col()
        .child(header)
        .map(|d| {
            if st.tab == Tab::Console {
                d.child(console(root, inner, cx))
            } else {
                d.child(crate::scrolled::with_bar("stats-body", &st.scroll, div().id("stats-body").size_full().pb(px(crate::scrolled::foot())).overflow_y_scroll().track_scroll(&st.scroll).child(div().px(px(SIDE)).pt(px(4.)).pb(px(32.)).child(body))))
            }
        })
        .into_any_element()
}

/// The page's sides (the Accounts page's).
const SIDE: f32 = PAGE_X;

/// A section of the page: a calm panel, a hairline round it.
fn card() -> Div {
    surface().p(px(20.)).flex().flex_col().gap(px(16.))
}
/// A section's head: its title at 16 px (the kit's), what it does at the right.
fn card_title(title: String) -> Div {
    section_head(title, None)
}

fn empty(icon_name: &'static str, title: String, text: Option<String>) -> Div {
    div()
        // (As Automation's empty lists: the same block, size and drop from the head, so the places read as one app.)
        .pt(px(96.))
        .flex()
        .justify_center()
        .child(note_ground(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .child(div().flex_none().child(icon(icon_name, 28., c(MUTED))).mb(px(6.)))
                .child(div().text_size(px(T_SEC)).font_weight(FontWeight::SEMIBOLD).child(title))
                .when_some(text, |d, t| d.child(div().max_w(px(420.)).text_size(px(T_M)).text_color(c(MUTED)).text_center().child(t))),
        ))
}

/// An account's name as the page shows it: names hidden, the list's own "Account N"; a deleted account its old name.
fn name_of(root: &Root, a: &StatsAccount) -> String {
    let hide = root.state.hide_names;
    let id = a.id.to_string();
    let shown = if hide { root.accounts().iter().find(|x| x.id.as_str() == id).map(|x| x.label.as_str().to_string()) } else { a.label.clone() };
    shown.filter(|n| !n.is_empty()).unwrap_or_else(|| root.tr("stats.deleted"))
}

/// A line about Roblox itself (its client updated): Roblox's icon and name, not Bloxkeep's.
fn about_roblox(e: &bk_base::reply::ActivityRow) -> bool {
    e.kind == "robloxUpdated"
}

/// Roblox's own icon, `size` across (its client's, as Settings' launcher list shows it).
fn roblox_mark(size: f32) -> Div {
    let pic = crate::launcher_icons::of("roblox", "", "");
    div().size(px(size)).flex_none().flex().items_center().justify_center().map(|d| match pic {
        Some(p) => d.child(img(p).size(px(size)).rounded(px((size * 0.22).round()))),
        None => d.child(icon("roblox", (size * 0.8).round(), c(TEXT))),
    })
}

/// Who an activity line is about, `w` wide: the account's face and name; for a line about no account (an update, a
/// backup, the vault) Bloxkeep's own mark and name; an account no longer in the vault gets a plain face. No line
/// stands without one.
fn who(root: &Root, e: &bk_base::reply::ActivityRow, w: f32, cx: &mut App) -> Div {
    const FACE: f32 = 20.;
    let account = e.account.as_deref().unwrap_or_default();
    let cell = div().w(px(w)).flex_none().flex().items_center().gap(px(8.)).min_w_0().text_size(px(T_M)).font_weight(FontWeight::MEDIUM);
    if account.is_empty() && about_roblox(e) {
        return cell.text_color(c(MUTED)).child(roblox_mark(FACE)).child("Roblox");
    }
    // A line about the executor picked (WEAO's word on it): its logo and name.
    if let Some(name) = e.executor.as_deref().filter(|n| account.is_empty() && !n.is_empty()) {
        let logo = root.state.roblox_version.executors.iter().find(|x| x.name == name).map(|x| x.logo.clone()).unwrap_or_default();
        let pic = crate::images::pic_sq(&logo, FACE, cx);
        return cell
            .text_color(c(MUTED))
            .child(div().size(px(FACE)).flex_none().map(|d| match pic {
                Some(p) => d.child(img(p).size(px(FACE)).rounded(px(R_XS))),
                None => d.rounded(px(R_XS)).bg(c(RAISED_2)),
            }))
            .child(div().min_w_0().truncate().child(name.to_string()));
    }
    if account.is_empty() {
        return cell.text_color(c(MUTED)).child(crate::crisp::mark(FACE)).child("Bloxkeep");
    }
    let acc = e.account_id.as_deref().filter(|x| !x.is_empty()).and_then(|id| root.accounts().iter().find(|a| a.id.as_str() == id));
    let pic = match acc {
        Some(a) => face_of(a, FACE, cx),
        None => div().size(px(FACE)).flex_none().rounded_full().bg(ca(WHITE, 0.06)).flex().items_center().justify_center().child(icon("user", 12., c(MUTED))),
    };
    cell.child(pic).child(div().min_w_0().truncate().child(account.to_string()))
}

/// An activity line's picture: the game's icon with the account's face on its corner; with no game, the account's
/// face alone (Bloxkeep's mark for a line about no account).
fn entry_picture(root: &Root, e: &bk_base::reply::ActivityRow, cx: &mut App) -> Div {
    const SIZE: f32 = 40.;
    const FACE: f32 = 20.;
    let acc = e.account_id.as_deref().filter(|x| !x.is_empty()).and_then(|id| root.accounts().iter().find(|a| a.id.as_str() == id));
    let face = |size: f32, cx: &mut App| match acc {
        Some(a) => face_of(a, size, cx),
        None if e.account.as_deref().is_some_and(|n| !n.is_empty()) => div().size(px(size)).flex_none().rounded_full().bg(c(RAISED_2)).flex().items_center().justify_center().child(icon("user", (size * 0.6).round(), c(MUTED))),
        None if about_roblox(e) => roblox_mark(size),
        None => div().size(px(size)).flex_none().flex().items_center().justify_center().child(crate::crisp::mark(size)),
    };
    let base = div().size(px(SIZE)).flex_none().relative();
    if e.game.is_none() && e.icon_url.is_none() {
        return base.flex().items_center().justify_center().child(face(28., cx));
    }
    base.child(game_pic(e.icon_url.as_deref().unwrap_or_default(), SIZE, "play", cx))
        .when(acc.is_some() || e.account.as_deref().is_some_and(|n| !n.is_empty()), |d| {
            d.child(div().absolute().right(px(-5.)).bottom(px(-5.)).p(px(2.)).rounded_full().bg(block_ground()).child(face(FACE, cx)))
        })
}

/// An activity sentence's own colour: the plain sentence grey a fifth of the way to its dot's, so a join reads
/// green and a closed window blue at a glance without the words shouting.
fn words_ink(tone: Hsla) -> Hsla {
    mix(c(TEXT_2), tone, 0.2)
}

/// An activity sentence with the one part worth the eye marked: the game's name in its picture's colour (bright text
/// while the picture has none, or with fuller colours off), and an update's version number in the accent.
fn entry_words(root: &Root, e: &bk_base::reply::ActivityRow, cx: &mut App) -> StyledText {
    let text: SharedString = notice_parts(root, &e.text).0.to_string().into();
    let mut marks: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
    if let Some(game) = e.game.as_deref().filter(|g| !g.is_empty())
        && let Some(at) = text.find(game)
    {
        let ink = e.icon_url.as_deref().filter(|_| rich()).and_then(|u| images::tone(u, cx)).map(ink_of).unwrap_or(c(TEXT));
        marks.push((at..at + game.len(), HighlightStyle { color: Some(ink), font_weight: Some(FontWeight::MEDIUM), ..Default::default() }));
    }
    if e.group == "updates"
        && let Some(r) = version_in(&text)
        && !marks.iter().any(|(m, _)| m.start < r.end && r.start < m.end)
    {
        marks.push((r, HighlightStyle { color: Some(c(ACCENT)), font_weight: Some(FontWeight::MEDIUM), ..Default::default() }));
    }
    marks.sort_by_key(|(r, _)| r.start);
    StyledText::new(text).with_highlights(marks)
}

/// Where a version number ("1.1.11", "1.1.12-alpha.3") stands in a sentence: a word that starts with a digit and holds
/// a dot, without the stop or colon after it.
fn version_in(text: &str) -> Option<std::ops::Range<usize>> {
    let mut start = 0;
    for word in text.split(' ') {
        let end = start + word.len();
        let core = word.trim_end_matches(['.', ':', ',', ';']);
        if core.starts_with(|ch: char| ch.is_ascii_digit()) && core.contains('.') && core.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-') {
            return Some(start..start + core.len());
        }
        start = end + 1;
    }
    None
}

/// A notice's sentence and the lines after it. A line kept before 1.1.13 ran the first account on after the sentence
/// ("2 accounts didn't open. Name: why"): cut off there when the words before ": " are one of the accounts' names.
fn notice_parts<'a>(root: &Root, text: &'a str) -> (&'a str, Vec<&'a str>) {
    notice_split(text, |name| root.accounts().iter().any(|a| [&a.label, &a.alias, &a.username].iter().any(|n| !n.is_empty() && n.as_str() == name)))
}

fn notice_split(text: &str, is_name: impl Fn(&str) -> bool) -> (&str, Vec<&str>) {
    let mut lines = text.split('\n').map(str::trim).filter(|l| !l.is_empty());
    let head = lines.next().unwrap_or_default();
    let mut rest: Vec<&str> = lines.collect();
    let joined = head.match_indices(". ").map(|(at, _)| at + 2).find(|&at| {
        head[at..].split_once(": ").is_some_and(|(name, _)| is_name(name))
    });
    match joined {
        Some(at) => {
            rest.insert(0, &head[at..]);
            (head[..at].trim_end(), rest)
        }
        None => (head, rest),
    }
}

/// A notice's lines after its sentence ("2 accounts didn't open." then "Name: why" for each), one a row under it: the
/// account's face and name, then why, each cut to one line. None for a one-line notice.
fn entry_lines(root: &Root, e: &bk_base::reply::ActivityRow, cx: &mut App) -> Option<Div> {
    let rest = notice_parts(root, &e.text).1;
    if rest.is_empty() {
        return None;
    }
    let mut rows = div().flex().flex_col().gap(px(4.)).min_w_0();
    for line in rest {
        let account = line.split_once(": ").and_then(|(name, why)| {
            root.accounts().iter().find(|a| [&a.label, &a.alias, &a.username].iter().any(|n| !n.is_empty() && n.as_str() == name)).map(|a| (a, name, why))
        });
        let row = div().flex().items_center().gap(px(7.)).min_w_0().text_size(px(T_S));
        rows = rows.child(match account {
            Some((a, name, why)) => row
                .child(face_of(a, 16., cx))
                .child(div().flex_none().max_w(px(180.)).truncate().font_weight(FontWeight::MEDIUM).text_color(c(TEXT_2)).child(name.to_string()))
                .child(div().flex_1().min_w_0().truncate().text_color(c(MUTED)).child(why.to_string())),
            None => row.child(div().flex_1().min_w_0().truncate().text_color(c(MUTED)).child(line.to_string())),
        });
    }
    Some(rows)
}

/// What else an activity line knows, as small labels under its sentence: how long the stay it began or ended lasted
/// (or has lasted, still going), how many servers it went through, the preset whose window it was, and Roblox's code in
/// words for a drop. None when it knows nothing more.
fn entry_details(root: &Root, e: &bk_base::reply::ActivityRow) -> Option<Div> {
    let tag = |name: &'static str, text: String, tone: Option<u32>| {
        let (ground, fore) = match tone {
            Some(t) => (ca(t, 0.14), c(t)),
            None => (ca(WHITE, 0.06), c(TEXT_2)),
        };
        div().h(px(20.)).px(px(8.)).flex().flex_none().items_center().gap(px(4.)).rounded(px(R_XS)).bg(ground).text_color(fore).text_size(px(T_XS)).font_features(tnum())
            .child(icon(name, 12., fore))
            .child(div().max_w(px(220.)).truncate().child(text))
    };
    let mut tags: Vec<Div> = Vec::new();
    if let Some(secs) = e.played_secs {
        let t = played(root, secs);
        tags.push(if e.playing { tag("play", root.i18n.tv("activity.playingFor", &[("t", &t)]), Some(OK)) } else { tag("clock", root.i18n.tv("activity.played", &[("t", &t)]), None) });
    }
    if e.servers > 1 {
        tags.push(tag("server", root.i18n.tn("activity.servers", e.servers as i64, &[("n", &e.servers.to_string())]), None));
    }
    if let Some(p) = e.preset.clone() {
        tags.push(tag("layers", p, None));
    }
    if let Some(r) = e.reason.clone() {
        tags.push(tag("alert", r, Some(WARN)));
    }
    (!tags.is_empty()).then(|| div().flex().flex_wrap().gap(px(6.)).children(tags))
}

/// An account's picture; a deleted account's is a plain figure (its old picture may be someone else's by now).
fn face(a: &StatsAccount, size: f32, cx: &mut App) -> Div {
    let name = [a.label.as_deref(), a.username.as_deref()].into_iter().flatten().find(|n| !n.is_empty()).unwrap_or_default();
    let id = a.id.to_string();
    face_parts(a.deleted, a.avatar_url.as_deref().unwrap_or_default(), || crate::pages::accounts::letter(name, &id), size, cx)
}

/// `face` for one of the app's accounts.
fn face_of(a: &crate::shell::AccountDto, size: f32, cx: &mut App) -> Div {
    face_parts(false, a.avatar_url.as_deref().unwrap_or_default(), || crate::pages::accounts::letter_of(a), size, cx)
}

fn face_parts(deleted: bool, url: &str, letter: impl FnOnce() -> (String, Hsla), size: f32, cx: &mut App) -> Div {
    let pic = if deleted { None } else { images::pic_sq(url, size, cx) };
    // (No picture: its first letter on its own hue, as on Home and Accounts; a deleted account, a plain face.)
    let letter = (!deleted && url.is_empty()).then(letter);
    div()
        .size(px(size))
        .flex_none()
        .rounded_full()
        .overflow_hidden()
        .bg(c(RAISED_2))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match (pic, letter) {
            (Some(p), _) => d.child(img(p).size_full().object_fit(ObjectFit::Cover)),
            (None, Some((first, bg))) => d.bg(bg).text_color(c(WHITE)).text_size(px((size * 0.45).round())).font_weight(FontWeight::BOLD).child(first),
            (None, None) if deleted => d.child(icon("user", size * 0.5, c(MUTED))),
            (None, None) => d,
        })
}

pub(super) fn game_pic(url: &str, size: f32, fallback: &'static str, cx: &mut App) -> Div {
    let pic = Some(url).filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(u, size, cx));
    div()
        .size(px(size))
        .flex_none()
        .rounded(px(size * 0.24))
        .overflow_hidden()
        .bg(c(RAISED_2))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match pic {
            Some(p) => d.child(img(p).size_full().object_fit(ObjectFit::Cover)),
            None => d.child(icon(fallback, size * 0.5, c(MUTED))),
        })
}

// ───────────────────────── Statistics ─────────────────────────

/// The figures still on their way, in the shapes they will have: the lead card and the three beside it, the day's
/// timeline, two blocks under it, breathing (a lone "…" on the empty page read as broken while the first figures came).
fn waiting_figures(w: f32) -> Div {
    let w = w.max(200.);
    let row = if w >= WIDE {
        div().flex().gap(px(GRID_GAP)).child(waiting_rows(1, w - GRID_GAP - TRIO_W, 272., 0.)).child(waiting_rows(3, TRIO_W, 80., GRID_GAP))
    } else {
        div().flex().flex_col().gap(px(GRID_GAP)).child(waiting_rows(1, w, 272., 0.)).child(waiting_rows(1, w, 80., 0.))
    };
    let half = if w >= 700. { ((w - GRID_GAP) / 2.).floor() } else { w };
    div().flex().flex_col().gap(px(GRID_GAP)).child(row).child(waiting_rows(1, w, 300., 0.)).child(waiting_rows(2, half, 200., GRID_GAP))
}

fn figures(root: &Root, w: f32, cx: &mut Context<Root>) -> Div {
    let st = &root.stats;
    let Some(d) = st.data.as_ref() else {
        if st.failed {
            return empty("alert", root.tr("stats.error"), None).child(
                div().mt(px(8.)).child(Button::new("st-retry", root.tr("srv.retry")).icon("refresh").on_click(cx.listener(|r, _, _, cx| {
                    r.stats.failed = false;
                    load_stats(r, cx);
                    cx.notify();
                }))),
            );
        }
        return waiting_figures(w);
    };
    if d.sessions == 0 {
        let recorded = d.recorded;
        let e = if recorded { empty("clock", root.tr("stats.emptyPeriod"), None) } else { empty("clock", root.tr("stats.emptyTitle"), Some(root.tr("stats.emptyText"))) };
        if st.game.is_some() {
            return e.child(div().mt(px(8.)).child(Button::new("st-all", root.tr("stats.allGames")).on_click(cx.listener(|r, _, _, cx| pick_game(r, None, cx)))));
        }
        // Nothing ever played: in Home's welcome look, the way to the first play (an account first, then a game) and
        // what this page will show, a block each.
        let none = root.accounts().is_empty();
        if !recorded {
            let main = Button::new("st-first", root.tr(if none { "acc.add" } else { "home.pickGame" })).icon(if none { "plus" } else { "gamepad" }).primary().on_click(cx.listener(move |r, _, _, cx| {
                if none {
                    r.add_account(cx);
                } else {
                    r.go(crate::pages::Page::Games);
                }
                cx.notify();
            }));
            let tab_button = |id: &'static str, label: String, t: Tab, name: &'static str, cx: &mut Context<Root>| {
                div().flex().flex_col().child(Button::new(id, label).small().on_click(cx.listener(move |r, _, _, cx| {
                    crate::prefs::set("statsTab", json!(name));
                    r.stats.tab = t;
                    r.stats.menu = false;
                    cx.notify();
                }))).into_any_element()
            };
            let blocks = vec![
                crate::pages::home::stage_block(root.tr("st.w.time"), crate::pages::home::block_text("clock", ONLINE, None, root.tr("st.w.timeSub"), None), None, false),
                crate::pages::home::stage_block(root.tr("alog.title"), crate::pages::home::block_text("activity", OK, None, root.tr("alog.note"), None), Some(tab_button("st-w-act", root.tr("alog.title"), Tab::Activity, "activity", cx)), false),
                crate::pages::home::stage_block(root.tr("con.title"), crate::pages::home::block_text("code", WARN, None, root.tr("con.note"), None), Some(tab_button("st-w-con", root.tr("con.title"), Tab::Console, "console", cx)), false),
            ];
            return div().pt(px(8.)).child(crate::pages::home::empty_stage(root, 4, None, root.tr("stats.emptyTitle"), root.tr("stats.emptyText"), Some(main.into_any_element()), blocks, None, w, cx));
        }
        return e.when(!recorded, |e| {
            e.child(div().mt(px(10.)).child(Button::new("st-first", root.tr(if none { "acc.add" } else { "home.pickGame" })).icon(if none { "plus" } else { "gamepad" }).primary().on_click(cx.listener(move |r, _, _, cx| {
                if none {
                    r.add_account(cx);
                } else {
                    r.go(crate::pages::Page::Games);
                }
                cx.notify();
            }))))
        });
    }
    let hourly = d.hourly;
    let mut page = div().flex().flex_col().gap(px(GRID_GAP)).child(lead(root, d, w, cx));
    let drops = drops(root, d, cx);
    if hourly {
        // On a wide window the day's clock and why they dropped stand side by side (no empty half under the clock's list).
        let pair = w >= 1280. && drops.is_some();
        let clock_w = if pair { (w * 0.6).floor() } else { w };
        let clock_card = card().child(card_title(root.tr("stats.timeline"))).child(clock(root, d, clock_w - 42., cx));
        if pair {
            let side = div().flex_1().min_w_0().flex().flex_col().gap(px(GRID_GAP)).children(drops);
            return page
                .child(div().flex().items_start().gap(px(GRID_GAP)).child(clock_card.w(px(clock_w)).flex_none()).child(side))
                .child(account_cards(root, d, w, cx))
                .children(by_preset(root, d, cx))
                .child(alts_board(root, w, cx));
        }
        page = page.child(clock_card).children(drops);
    } else {
        // Who played when, an account a track across the days (critique 2026-11-13, P2: a column a day said only
        // how much, the same chart any dashboard has; the tracks say who, which game, and where they dropped).
        let avg = avg_day(d);
        page = page.child(
            card()
                .child(
                    card_title(root.tr("stats.timeline"))
                        .when(avg >= 60, |t| t.child(div().flex_1()).child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.i18n.tv("stats.avgDay", &[("t", &played(root, avg))])))),
                )
                .child(timeline(root, d, None, w - 42., cx)),
        );
        if d.heat.as_ref().is_some_and(|h| !h.is_empty()) {
            page = page.child(heat(root, d, w));
        }
        page = page.children(drops);
    }
    page.child(account_cards(root, d, w, cx)).children(by_preset(root, d, cx)).child(alts_board(root, w, cx))
}

/// One alt on the alts board: a little block head like Bloxkeep's own (Community.tsx's cm-head), eyes and a smile once
/// it is big enough to show them.
fn alt_head(size: f32, tone: Hsla) -> Div {
    let u = size / 20.;
    let eye = |x: f32| div().absolute().left(px(x * u)).top(px(7. * u)).w(px(2.2 * u)).h(px(3.4 * u)).rounded(px(1.1 * u)).bg(c(EYE));
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .child(div().absolute().left(px(u)).top(px(u)).size(px(18. * u)).rounded(px(4.5 * u)).bg(tone))
        .when(size >= 10., |d| d.child(eye(6.)).child(eye(11.8)))
        .when(size >= 16., |d| d.child(div().absolute().left(px(6.6 * u)).top(px(11.2 * u)).w(px(6.8 * u)).h(px(2.4 * u)).border_b_1().border_color(c(EYE)).rounded_b(px(3. * u))))
}

/// The alts board (Community.tsx's AltsBoard): the PCs running the most accounts now, the first three in gold, silver
/// and bronze, this PC marked; it is joined under a name typed here (shown to everyone; empty: off the board). Each PC
/// is a row with a bar of its accounts against the leader's: the block head stays as the board's mark (a row of up to
/// 200 little heads each was noise, review 6.2).
fn alts_board(root: &Root, w: f32, cx: &mut Context<Root>) -> Div {
    let cm = root.state.community.as_ref().map(|c| &c.data);
    let counted = Some(root.state.count_online) != Some(false);
    let name = root.state.board_name.as_deref().unwrap_or_default().to_string();
    let board: &[bk_base::state::BoardDto] = cm.map_or(&[], |c| &c.board);
    let rank = cm.and_then(|c| c.you.as_ref()).and_then(|y| y.rank).unwrap_or(0);
    let of = cm.and_then(|c| c.you.as_ref()).map_or(0, |y| y.of);
    let most = board.iter().map(|b| b.alts).max().unwrap_or(0).max(1);
    let narrow = w < 900.;

    // The head: the board's own block head, its title and liveness, and the sums on the right.
    let mut head = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(14.))
        .child(alt_head(30., c(GOLD)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(T_H)).font_weight(FontWeight::SEMIBOLD).child(root.tr("cm.board")))
                .when(cm.is_some(), |d| {
                    d.child(div().flex().items_center().gap(px(6.)).text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("cm.liveSub")))
                }),
        );
    if let Some(data) = cm {
        let (alts, pcs) = (data.alts.unwrap_or(0), data.pcs.unwrap_or(0));
        let per = if pcs > 0 { format!("{:.1}", alts as f64 / pcs as f64) } else { "0".into() };
        let per = crate::lang::cur().decimal(&per);
        let fact = |n: String, label: String| {
            div()
                .min_w(px(84.))
                .flex()
                .flex_col()
                .gap(px(1.))
                .px(px(12.))
                .py(px(7.))
                .rounded(px(R_M))
                .bg(c(RAISED))
                .child(div().text_size(px(T_L)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(n))
                .child(div().text_size(px(T_XS)).text_color(c(MUTED)).child(label))
        };
        head = head.child(div().flex_1()).child(
            div().flex().flex_wrap().gap(px(8.)).child(fact(thousands(alts), root.tr("cm.accounts"))).child(fact(thousands(pcs), root.tr("cm.pcs"))).child(fact(per, root.tr("cm.perPc"))),
        );
    }
    let mut card = card().child(head);
    if cm.is_none() {
        card = card.child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("news.connecting")));
    } else if board.is_empty() {
        card = card.child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("cm.empty")));
    } else {
        let mut rows = div().flex().flex_col();
        for (i, b) in board.iter().enumerate() {
            let me = !name.is_empty() && rank == i as i64 + 1;
            let first = i == 0;
            let alts = b.alts;
            let medal = [GOLD, SILVER, BRONZE].get(i).copied();
            let tone = if me { c(OK) } else { medal.map_or(ca(TEXT_2, 0.45), c) };
            let rank_cell = div().w(px(24.)).flex_none().flex().justify_center().map(|d| match medal {
                Some(m) => d.child(
                    div().size(px(22.)).rounded(px(R_XS)).bg(c(m)).flex().items_center().justify_center().text_size(px(T_S)).font_weight(FontWeight::BOLD).text_color(c(EYE)).child((i + 1).to_string()),
                ),
                None => d.text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).font_features(tnum()).child((i + 1).to_string()),
            });
            let you = div().flex_none().px(px(6.)).py(px(1.)).rounded(px(R_XS)).bg(ca(OK, 0.16)).text_color(c(OK)).text_size(px(T_XS)).font_weight(FontWeight::SEMIBOLD).child(root.tr("cm.you"));
            let name_cell = div()
                .w(px(if narrow { 150. } else { 220. }))
                .flex_none()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .min_w_0()
                        .child(div().min_w_0().truncate().text_size(px(if first { T_L } else { T_M })).font_weight(FontWeight::SEMIBOLD).child(b.name.clone()))
                        .when(me, |d| d.child(you)),
                )
                .when(first, |d| d.child(div().text_size(px(T_XS)).text_color(mix(c(GOLD), c(TEXT), 0.3)).child(root.tr("cm.leader"))));
            let part = (alts as f32 / most as f32).clamp(0.02, 1.);
            let bar = div().flex_1().min_w_0().h(px(8.)).rounded_full().bg(c(RAISED_2)).child(div().h_full().w(relative(part)).rounded_full().bg(tone));
            let count = div()
                .w(px(76.))
                .flex_none()
                .flex()
                .items_baseline()
                .justify_end()
                .gap(px(4.))
                .font_features(tnum())
                .child(div().text_size(px(if first { T_L } else { T_M })).font_weight(FontWeight::SEMIBOLD).child(thousands(alts)))
                .child(div().text_size(px(T_XS)).text_color(c(MUTED)).child(root.tr("cm.alts")));
            rows = rows.child(
                div()
                    .min_h(px(if first { 52. } else { 40. }))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .rounded(px(R_M))
                    .when(first, |d| d.bg(ca(GOLD, 0.07)))
                    .when(me && !first, |d| d.bg(ca(OK, 0.06)))
                    .when(i > 1, |d| d.border_t_1().border_color(c(LINE)))
                    .child(rank_cell)
                    .child(name_cell)
                    .child(bar)
                    .child(count),
            );
        }
        card = card.child(rows);
    }
    // This PC at the foot: what it is on the board, and the name it joins under, kept with Save (or Enter).
    let foot = if !counted {
        div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("cm.joinOff"))
    } else {
        let on_board = !name.is_empty() && rank > 0 && rank as usize <= board.len();
        let mine = if on_board { board[rank as usize - 1].alts } else { root.accounts().iter().filter(|a| a.state.as_str() == "running").count() as i64 };
        let line = if on_board {
            Some(root.i18n.tv("cm.youLine", &[("name", &name), ("r", &rank.to_string()), ("n", &thousands(of)), ("a", &thousands(mine))]))
        } else if !name.is_empty() && rank > 0 {
            Some(root.i18n.tv("cm.yourRank", &[("r", &rank.to_string()), ("n", &thousands(of))]))
        } else if !name.is_empty() && cm.is_some_and(|c| c.you.is_some()) {
            Some(root.tr("cm.notYet"))
        } else {
            None
        };
        let typed: String = root.board_name.read(cx).value().trim().chars().take(20).collect();
        let changed = typed != name;
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(24.))
            .gap_y(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(260.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(root.tr(if name.is_empty() { "cm.join" } else { "cm.nameOn" })))
                    .when_some(line, |d, text| d.child(div().text_size(px(T_S)).text_color(c(TEXT_2)).child(text)))
                    .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("cm.joinNote"))),
            )
            .child(
                div().flex().items_center().gap(px(8.)).child(div().w(px(220.)).child(field(&root.board_name, None))).child(
                    Button::new("cm-save", root.tr("rs.save")).primary().disabled(!changed).on_click(cx.listener(|r, _, _, cx| {
                        let name: String = r.board_name.read(cx).value().trim().chars().take(20).collect();
                        r.send(Cmd::SetBoardName { name: name.to_string() });
                        cx.notify();
                    })),
                ),
            )
    };
    card.child(div().pt(px(16.)).border_t_1().border_color(c(LINE)).child(foot))
}

fn pick_game(r: &mut Root, key: Option<String>, cx: &mut Context<Root>) {
    if r.stats.game != key {
        r.stats.data = None;
        r.stats.failed = false;
    }
    r.stats.game = key;
    r.stats.open = None;
    load_stats(r, cx);
    cx.notify();
}

/// From this width the three figures stand beside the lead card, TRIO_W wide; under it they share a row under it.
const WIDE: f32 = 900.;
const TRIO_W: f32 = 300.;

/// How a figure changed from the period before.
fn change(root: &Root, d: &PlayStats, now: i64, before: Option<i64>, more_is_good: bool) -> Option<Div> {
    let period = if d.hourly { 1 } else { Some(d.days as i64).filter(|n| *n > 0).unwrap_or(d.buckets.len() as i64) };
    let before = before.filter(|b| *b > 0)?;
    let pct = ((now - before) as f64 / before as f64 * 100.).round() as i64;
    let vs = root.tr(&format!("stats.vs.{period}"));
    let line = div().min_w_0().flex().items_center().gap(px(5.)).text_size(px(T_S)).line_height(px(16.));
    Some(if pct == 0 {
        line.text_color(c(MUTED)).child(div().min_w_0().truncate().child(format!("{} {vs}", root.tr("stats.noChange"))))
    } else {
        let good = (pct > 0) == more_is_good;
        line.child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(if good { OK } else { BAD }))
                .flex_none()
                .child(format!("{} {} %", if pct > 0 { "↑" } else { "↓" }, thousands(pct.abs()))),
        )
        .child(div().min_w_0().truncate().text_color(c(MUTED)).child(vs))
    })
}

/// The page's first row: the period's play time with the games it went to, then accounts played, drops and the longest
/// stay.
fn lead(root: &Root, d: &PlayStats, w: f32, cx: &mut Context<Root>) -> Div {
    let prev = d.previous.as_ref();
    let all = root.accounts().len() as i64;
    let played_n = d.accounts.iter().filter(|a| a.seconds > 0 && !a.deleted).count() as i64;
    let kicks = d.kicks as i64;
    let beside = w >= WIDE;
    let muted = |t: String| div().text_size(px(T_S)).line_height(px(16.)).text_color(c(MUTED)).truncate().child(t);
    let long_sub = d.longest.as_ref().map(|l| {
        let id = l.account.to_string();
        let who = root.accounts().iter().find(|a| a.id.as_str() == id);
        let name = if root.state.hide_names { who.map(|a| a.label.as_str().to_string()) } else { l.label.clone() }
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| root.tr("stats.deleted"));
        muted([name, l.game.clone().unwrap_or_default()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "))
    });
    let figure = |mark: &'static str, tone: u32, label: String, value: Div, sub: Option<Div>| {
        surface().flex_1().min_w_0().p(px(14.)).flex().items_center().gap(px(14.)).when(beside, |d| d.child(super::release_notes::tile(mark, tone, 40.))).child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(px(T_S)).line_height(px(16.)).text_color(c(TEXT_2)).truncate().child(label))
                .child(value.text_size(px(T_GROUP)).line_height(px(26.)).font_weight(FontWeight::BOLD).text_color(c(TEXT)).font_features(tnum()).truncate())
                .children(sub),
        )
    };
    let idle = (all - played_n).max(0);
    let trio = div()
        .flex()
        .gap(px(GRID_GAP))
        .map(|d| if beside { d.w(px(TRIO_W)).flex_none().flex_col() } else if w < 560. { d.flex_col() } else { d })
        .child(figure(
            "users",
            ONLINE,
            root.tr("stats.played"),
            div().flex().items_baseline().child(thousands(played_n)).child(div().text_size(px(T_L)).text_color(c(MUTED)).child(format!("/{}", thousands(all)))),
            (all > 0).then(|| muted(if idle == 0 { root.tr("stats.allPlayed") } else { root.i18n.tv("stats.idleN", &[("n", &thousands(idle))]) })),
        ))
        .child(figure("power", BAD, root.tr("stats.kicks"), div().child(thousands(kicks)), change(root, d, kicks, prev.map(|p| p.kicks as i64), false)))
        .child(figure("trophy", WARN, root.tr("stats.longest"), div().child(d.longest.as_ref().map(|l| played(root, l.seconds)).unwrap_or("—".into())), long_sub));
    let lead_w = if beside { w - GRID_GAP - TRIO_W } else { w };
    // (Beside the three figures the card is as tall as they are: with one row of games the bars take the room left.)
    let one_row = d.games.iter().filter(|g| g.seconds > 0).count() <= games_per_row(lead_w - 40.) as usize;
    let tall = if beside && one_row && root.stats.game.is_none() { 128. } else { 60. };
    let head = div()
        .flex()
        .items_end()
        .gap(px(20.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .self_start()
                .flex()
                .flex_col()
                .child(div().text_size(px(T_M)).line_height(px(18.)).font_weight(FontWeight::MEDIUM).text_color(c(TEXT_2)).truncate().child(root.tr("stats.total")))
                .child(div().text_size(px(if lead_w >= 480. { 42. } else { T_TITLE })).line_height(px(54.)).font_weight(FontWeight::BOLD).font_features(tnum()).truncate().child(played(root, d.total_seconds)))
                .children(change(root, d, d.total_seconds, prev.map(|p| p.total_seconds), true)),
        )
        .children(day_bars(root, d, lead_w, tall));
    let lead = surface().p(px(20.)).flex().flex_col().gap(px(18.)).child(head).child(games(root, d, lead_w - 40., cx));
    if beside {
        div().flex().gap(px(GRID_GAP)).child(lead.flex_1().min_w_0()).child(trio)
    } else {
        div().flex().flex_col().gap(px(GRID_GAP)).child(lead).child(trio)
    }
}

/// Beside the play time: a bar a day (an hour, over one day), the last, today's, bright; each day of a week named.
fn day_bars(root: &Root, d: &PlayStats, w: f32, tall: f32) -> Option<Div> {
    let hourly = d.hourly;
    let mut of: Vec<(i64, i64)> = d.buckets.iter().map(|x| (secs(x.start), x.seconds)).collect();
    // Today's hours still to come are not drawn (they read as hours with no play).
    if hourly {
        while of.last().is_some_and(|x| x.1 == 0) {
            of.pop();
        }
    }
    let n = of.len();
    let top = of.iter().map(|x| x.1).max().unwrap_or(0);
    let many = n > 10;
    if w < 620. || n < 2 || top <= 0 {
        return None;
    }
    let bar_w = if many { 6. } else { 22. };
    Some(div().flex_none().flex().items_end().gap(px(if many { 3. } else { 8. })).children(of.into_iter().enumerate().map(|(i, (start, v))| {
        let last = !hourly && i + 1 == n;
        let name = if hourly { clock_at(root, start) } else if last { root.tr("alog.today") } else { day_label(local_day(start), many) };
        let under = if hourly { hour_mark(root, (start + offset()).rem_euclid(86400) / 3600) } else { day_label(local_day(start), false) };
        let tip: SharedString = format!("{name}: {}", played(root, v)).into();
        div()
            .id(("st-day", i))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
            .child(
                div().h(px(tall)).w(px(bar_w)).flex().items_end().child(
                    div()
                        .w_full()
                        .h(px((v as f32 / top as f32 * tall).max(4.)))
                        .rounded(px(if many { 3. } else { R_XS }))
                        .bg(if last { c(TEXT_2) } else { ca(TEXT, 0.16) }),
                ),
            )
            .when(!many, |d| d.child(div().text_size(px(T_XS)).line_height(px(13.)).text_color(c(if last { TEXT } else { MUTED })).child(under)))
    })))
}

/// How many of `games` stand side by side in `w`.
fn games_per_row(w: f32) -> u16 {
    ((w / 210.).floor() as u16).clamp(1, 4)
}

/// The games the time went to: one thick bar in pieces, the most played first, and under it each game with its time
/// and share. A click counts only that game in every figure on the page; the game again, or the chip, counts all
/// again.
fn games(root: &Root, d: &PlayStats, w: f32, cx: &mut Context<Root>) -> Div {
    const SHOWN: usize = 12;
    let of: Vec<&bk_base::reply::StatsGame> = d.games.iter().filter(|g| g.seconds > 0).collect();
    let total = d.games_seconds.max(1);
    let picked = root.stats.game.clone();
    let rest: i64 = of.iter().skip(SHOWN).map(|g| g.seconds).sum();
    let mut bar = div().h(px(12.)).w_full().flex().gap(px(4.));
    let mut list = div().grid().grid_cols(games_per_row(w)).gap_x(px(12.)).gap_y(px(4.));
    for (i, g) in of.iter().take(SHOWN).enumerate() {
        let key = g.key.clone();
        let share = (g.seconds as f64 / total as f64 * 100.).round() as i64;
        let on = picked.as_deref() == Some(key.as_str());
        let faint = picked.is_some() && !on;
        let tone = game_color(root, &key);
        let time = played(root, g.seconds);
        let tip: SharedString = format!("{}: {time}, {} %", g.name, thousands(share)).into();
        bar = bar.child(
            div()
                .id(("st-piece", i))
                .flex_basis(px(0.))
                .flex_grow(g.seconds as f32)
                .min_w(px(12.))
                .h_full()
                .rounded_full()
                .bg(if faint { Hsla { a: 0.3, ..tone } } else { tone })
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()),
        );
        let pic = g.icon_url.as_deref().filter(|u| !u.is_empty()).and_then(|u| images::pic_sq(u, 34., cx));
        let next = if on { None } else { Some(key.clone()) };
        let quiet = ca(TEXT, 0.);
        list = list.child(
            hot(("gl", i))
                .p(px(6.))
                .ml(px(-6.))
                .min_w_0()
                .rounded(px(R_M))
                .flex()
                .items_center()
                .gap(px(10.))
                .cursor_pointer()
                .tones(if on { ca(TEXT, 0.08) } else { quiet }, ca(TEXT, 0.06))
                // Its piece's colour, beside its picture.
                .child(div().w(px(4.)).h(px(28.)).flex_none().rounded_full().bg(if faint { Hsla { a: 0.3, ..tone } } else { tone }))
                .child(
                    div()
                        .size(px(34.))
                        .flex_none()
                        .rounded(px(R_S))
                        .overflow_hidden()
                        .bg(mix(c(RAISED), tone, 0.4))
                        .when_some(pic, |d, p| d.child(img(p).size_full().object_fit(ObjectFit::Cover))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().truncate().text_size(px(T_M)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(g.name.clone()))
                        .child(
                            div()
                                .flex()
                                .gap(px(6.))
                                .text_size(px(T_S))
                                .line_height(px(16.))
                                .font_features(tnum())
                                .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT_2)).child(format!("{} %", thousands(share))))
                                .child(div().min_w_0().truncate().text_color(c(MUTED)).child(time)),
                        ),
                )
                .on_click(cx.listener(move |r, _, _, cx| pick_game(r, next.clone(), cx))),
        );
    }
    if rest > 0 {
        bar = bar.child(div().flex_basis(px(0.)).flex_grow(rest as f32).min_w(px(12.)).h_full().rounded_full().bg(ca(TEXT, 0.16)));
    }
    let chip = picked.as_ref().map(|k| {
        let name = d.games.iter().find(|g| g.key == *k).map(|g| g.name.clone()).unwrap_or("…".into());
        div().flex().child(Button::new("gl-chip", root.i18n.tv("stats.onlyGame", &[("game", &name)])).icon_end("x").small().tint().on_click(cx.listener(|r, _, _, cx| pick_game(r, None, cx))))
    });
    div().flex().flex_col().gap(px(12.)).child(bar).child(list).children(chip)
}

/// Each account's stays from the period's start up to now (two hours at least), each in its game's colour with its icon
/// (its name too where it fits), a red end where one dropped. Today every account's; `only` one account's.
fn timeline(root: &Root, d: &PlayStats, only: Option<&str>, w: f32, cx: &mut Context<Root>) -> Div {
    let hourly = d.hourly;
    let since = secs(d.since);
    let now = crate::time::now_secs();
    let span = (now - since).max(2 * 3600) as f32;
    let at = |t: i64| ((t - since) as f32 / span).clamp(0., 1.);
    let name_w = if only.is_some() { 0. } else { 150. };
    let track_w = (w - name_w - if only.is_some() { 0. } else { 12. }).max(100.);
    let accounts = &d.accounts;
    let icons = &d.icons;
    let mut rows = div().flex().flex_col().gap(px(8.));
    let mut any_drop = false;
    for (k, row) in d.timeline.iter().enumerate() {
        if only.is_some_and(|o| o != row.id.to_string()) {
            continue;
        }
        let Some(a) = accounts.iter().find(|x| x.id == row.id) else { continue };
        let mut track = div().relative().h(px(24.)).w(px(track_w)).rounded(px(R_XS)).bg(ca(WHITE, 0.04));
        // Where stays dropped: drawn over every stay once they are all down, as the stay after a drop (a rejoin a
        // minute later) starts where it ended and would cover a mark drawn inside the one that dropped.
        let mut drop_at: Vec<f32> = Vec::new();
        for (i, seg) in row.segments.iter().enumerate() {
            let (from, to) = (secs(seg.from), secs(seg.to));
            let (x0, x1) = (at(from), at(to));
            let seg_w = ((x1 - x0) * track_w).max(3.);
            let key = seg.game.as_str();
            let dropped = seg.reason.as_deref().is_some_and(|r| !r.is_empty());
            any_drop |= dropped;
            let pic = icons.get(key).filter(|_| seg_w >= 26.).and_then(|u| images::pic(u, cx));
            let name = seg.name.clone().unwrap_or_default();
            let mut tip = vec![name.clone(), format!("{} – {}", stay_clock(root, hourly, from), stay_clock(root, hourly, to)), played(root, to - from)];
            if dropped {
                tip.push(root.tr(&format!("stats.why.{}", seg.reason.as_deref().unwrap_or_default())));
            }
            let tip: SharedString = tip.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ").into();
            track = track.child(
                div()
                    .id(SharedString::from(format!("tl-{k}-{i}")))
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(x0 * track_w))
                    .w(px(seg_w))
                    .rounded(px(R_S))
                    .overflow_hidden()
                    .bg(game_color(root, key))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(3.))
                    .when_some(pic, |d, p| d.child(img(p).size(px(18.)).flex_none().rounded(px(R_XS - 3.))))
                    .when(seg_w >= 110., |d| d.child(div().min_w_0().truncate().text_size(px(T_S)).font_weight(FontWeight::SEMIBOLD).text_color(c(TEXT)).child(name)))
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()),
            );
            if dropped {
                drop_at.push(x0 * track_w + seg_w);
            }
        }
        for x in drop_at {
            track = track.child(div().absolute().top(px(-2.)).bottom(px(-2.)).left(px((x - 1.5).clamp(0., track_w - 3.))).w(px(3.)).rounded(px(1.5)).bg(c(BAD)));
        }
        let label = name_of(root, a);
        rows = rows.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .when(only.is_none(), |d| {
                    d.child(
                        div()
                            .w(px(name_w))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(face(a, 22., cx))
                            .child(div().min_w_0().truncate().text_size(px(T_M)).child(label)),
                    )
                })
                .child(track),
        );
    }
    // The hours (today) or days under the tracks.
    let buckets = &d.buckets;
    let hours = span / 3600.;
    let every = if hourly {
        if hours <= 6. { 1 } else if hours <= 12. { 2 } else if hours <= 18. { 3 } else { 6 }
    } else if buckets.len() > 10 {
        5
    } else {
        1
    };
    let mut axis = div().relative().h(px(16.)).w(px(track_w)).ml(px(if only.is_some() { 0. } else { name_w + 12. }));
    for (i, b) in buckets.iter().enumerate() {
        let start = secs(b.start);
        let n = if hourly { i } else { buckets.len() - 1 - i };
        if n % every != 0 || at(start) > 0.95 {
            continue;
        }
        let label = if hourly { hour_mark(root, (start + offset()).rem_euclid(86400) / 3600) } else { day_label(local_day(start), every > 1) };
        axis = axis.child(div().absolute().left(px(at(start) * track_w)).top_0().text_size(px(T_S)).text_color(c(MUTED)).child(label));
    }
    rows.child(axis).when(any_drop, |d| {
        d.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(T_S))
                .text_color(c(MUTED))
                .child(div().w(px(3.)).h(px(12.)).rounded_full().bg(c(BAD)))
                .child(root.tr("stats.kicks")),
        )
    })
}

// ───────────────────────── today as a clock ─────────────────────────
// StatsViz.tsx's Clock, on its own 400×400 dial scaled to the box: midnight at the top, clockwise.

const DIAL: f32 = 380.;
const C_MID: f32 = 200.;
const R_OUT: f32 = 158.;
const R_IN: f32 = 66.;
const MAX_RINGS: usize = 24;

/// Where on the dial (in its own 400 units) a moment of the day is.
fn dial_point(r: f32, turn: f32) -> (f32, f32) {
    let a = turn * std::f32::consts::TAU;
    (C_MID + r * a.sin(), C_MID - r * a.cos())
}

/// One account's ring: its radius, how strongly it shows, and its stays (from, to as parts of the day, colour, dropped).
struct Ring {
    r: f32,
    alpha: f32,
    stays: Vec<(f32, f32, Hsla, bool)>,
}

/// Today: a ring per account (the most played outside), its stays as arcs in their game's colour, a red notch where one
/// dropped, the hand at now. The middle says today's play time and the windows open now; an account pointed at in the
/// list beside it says its own, and the other rings step back.
fn clock(root: &Root, d: &PlayStats, w: f32, cx: &mut Context<Root>) -> Div {
    let since = secs(d.since);
    let turn = |t: i64| ((t - since) as f32 / 86400.).clamp(0., 1.);
    let accounts = &d.accounts;
    let shown: Vec<&bk_base::reply::StatsTimelineRow> = d.timeline.iter().filter(|r| accounts.iter().any(|a| a.id == r.id)).take(MAX_RINGS).collect();
    let n = shown.len().max(1) as f32;
    let band = 16_f32.min((R_OUT - R_IN) / n);
    let stroke = (band - if n > 12. { 1. } else { 2. }).max(2.);
    let now = turn(crate::time::now_secs());
    let active = root.stats.active.clone();
    let icons = &d.icons;
    let k = DIAL / 400.;

    let mut rings = Vec::new();
    let mut marks: Vec<AnyElement> = Vec::new();
    let mut games: Vec<(String, String)> = Vec::new();
    let mut any_drop = false;
    for (i, row) in shown.iter().enumerate() {
        let r = R_OUT - band * i as f32 - band / 2.;
        let dim = active.as_deref().is_some_and(|a| a != row.id.to_string());
        let mut stays = Vec::new();
        for seg in &row.segments {
            let key = seg.game.as_str();
            let (a0, a1) = (turn(secs(seg.from)), turn(secs(seg.to)));
            let dropped = seg.reason.as_deref().is_some_and(|r| !r.is_empty());
            any_drop |= dropped;
            if !games.iter().any(|(g, _)| g == key) {
                games.push((key.to_string(), seg.name.clone().unwrap_or_default()));
            }
            stays.push((a0, a1, game_color(root, key), dropped));
            // Its game's icon at the stay's start, where the arc is long and wide enough: a little over the arc's width
            // (at the arc's own width it came out ~12 px, unreadable, review 6.1), on a dark hairline so it parts from
            // the arc under it.
            let size = (stroke + 6.).min(20.);
            if stroke >= 8. && a1 - a0 > 0.05 {
                if let Some(p) = icons.get(key).and_then(|u| images::pic(u, cx)) {
                    let (x, y) = dial_point(r, a0 + 0.025_f32.min((a1 - a0) / 2.));
                    marks.push(
                        img(p)
                            .absolute()
                            .left(px((x - size / 2.) * k))
                            .top(px((y - size / 2.) * k))
                            .size(px(size * k))
                            .rounded(px(R_XS))
                            .border_1()
                            .border_color(ca(0x000000, 0.55))
                            .when(dim, |i| i.opacity(0.25))
                            .into_any_element(),
                    );
                }
            }
        }
        rings.push(Ring { r, alpha: if dim { 0.25 } else { 1. }, stays });
    }
    let inner_edge = R_OUT - band * shown.len() as f32 - 6.;

    let dial_paint = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let k = f32::from(bounds.size.width) / 400.;
            let at = |(x, y): (f32, f32)| point(px(ox + x * k), px(oy + y * k));
            let line = |window: &mut Window, from: (f32, f32), to: (f32, f32), width: f32, color: Hsla| {
                let mut pb = PathBuilder::stroke(px(width * k));
                pb.move_to(at(from));
                pb.line_to(at(to));
                if let Ok(path) = pb.build() {
                    window.paint_path(path, color);
                }
            };
            // An arc from one part of the day to another (a whole ring as two halves).
            let arc = |window: &mut Window, r: f32, from: f32, to: f32, width: f32, color: Hsla| {
                let to = to.max(from + 0.0015).min(from + 0.9995);
                let mut pb = PathBuilder::stroke(px(width * k));
                pb.move_to(at(dial_point(r, from)));
                if to - from > 0.5 {
                    let mid = (from + to) / 2.;
                    pb.arc_to(point(px(r * k), px(r * k)), px(0.), false, true, at(dial_point(r, mid)));
                }
                pb.arc_to(point(px(r * k), px(r * k)), px(0.), false, true, at(dial_point(r, to)));
                if let Ok(path) = pb.build() {
                    window.paint_path(path, color);
                }
            };
            for h in 0..24 {
                let t = h as f32 / 24.;
                let big = h % 6 == 0;
                line(window, dial_point(R_OUT + 8., t), dial_point(R_OUT + if big { 17. } else { 13. }, t), 1.5, if big { c(MUTED) } else { ca(WHITE, 0.12) });
            }
            for ring in &rings {
                let well = ca(0x000000, 0.28 * ring.alpha);
                arc(window, ring.r, 0., 0.5, stroke, well);
                arc(window, ring.r, 0.5, 1., stroke, well);
                for (a0, a1, color, _) in &ring.stays {
                    arc(window, ring.r, *a0, *a1, stroke, color.opacity(ring.alpha));
                }
                for (_, a1, _, dropped) in &ring.stays {
                    if *dropped {
                        let (r0, r1) = (ring.r - stroke / 2. - 2., ring.r + stroke / 2. + 2.);
                        line(window, dial_point(r0, *a1), dial_point(r1, *a1), 2.5, c(BAD).opacity(ring.alpha));
                    }
                }
            }
            // The hand crosses the rings only, never the words in the middle; its dot sits at the hour ring.
            line(window, dial_point(inner_edge, now), dial_point(R_OUT + 10., now), 2., c(ACCENT));
            let (px_, py_) = dial_point(R_OUT + 10., now);
            let pin = Bounds::new(point(px(ox + (px_ - 3.5) * k), px(oy + (py_ - 3.5) * k)), size(px(7. * k), px(7. * k)));
            window.paint_quad(fill(pin, c(ACCENT)).corner_radii(px(3.5 * k)));
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();

    // The hours at the quarters, further out at the sides so they clear their ticks.
    let mut dial = div().relative().flex_none().size(px(DIAL)).child(dial_paint).children(marks);
    for h in [0, 6, 12, 18] {
        let (x, y) = dial_point(R_OUT + if h % 12 != 0 { 40. } else { 30. }, h as f32 / 24.);
        dial = dial.child(
            div()
                .absolute()
                .left(px(x * k - 32.))
                .top(px(y * k - 8.))
                .w(px(64.))
                .h(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(T_S))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(MUTED))
                .font_features(tnum())
                .child(hour_mark(root, h)),
        );
    }
    let focus = active.as_deref().and_then(|id| accounts.iter().find(|a| a.id.to_string() == id));
    let windows = root.metrics(cx).roblox_count as i64;
    let middle_small = match focus {
        Some(a) => name_of(root, a),
        None if windows > 0 => root.i18n.tn("stats.runningNow", windows, &[]),
        None => root.tr("alog.today"),
    };
    dial = dial.child(
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .child(div().text_size(px(T_FIG)).font_weight(FontWeight::SEMIBOLD).font_features(tnum()).child(played(root, focus.map_or(d.total_seconds, |a| a.seconds))))
            // As wide as the space inside the rings (the inner ring's width left "now" alone on a second line, review
            // 6.1); wrapped onto a second line rather than cut only when that is still too narrow.
            .child(div().max_w(px((inner_edge.max(R_IN) * 2. - 20.) * k)).text_center().line_height(px(16.)).line_clamp(2).text_size(px(T_S)).text_color(c(MUTED)).child(middle_small)),
    );

    // Beside it: the accounts with their drops and time, the games' key under them.
    let mut list = div().flex().flex_col().gap(px(2.));
    for (i, row) in shown.iter().enumerate() {
        let id = row.id.to_string();
        let Some(a) = accounts.iter().find(|x| x.id == row.id) else { continue };
        let kicks = a.kicks as i64;
        let on = active.as_deref() == Some(id.as_str());
        let kicks_tip: SharedString = root.i18n.tn("stats.kicksN", kicks, &[]).into();
        list = list.child(
            div()
                .id(("clk-acc", i))
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(8.))
                .py(px(5.))
                .rounded(px(R_M))
                .when(on, |d| d.bg(ca(WHITE, 0.06)))
                .on_hover(cx.listener(move |r, over: &bool, _, cx| {
                    let next = if *over { Some(id.clone()) } else { None };
                    if *over || r.stats.active.as_deref() == Some(id.as_str()) {
                        r.stats.active = next;
                        cx.notify();
                    }
                }))
                .child(face(a, 34., cx))
                .child(div().flex_1().min_w_0().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(name_of(root, a)))
                .when(kicks > 0, |d| {
                    d.child(
                        div()
                            .id(("clk-kicks", i))
                            .flex_none()
                            .min_w(px(18.))
                            .h(px(18.))
                            .px(px(5.))
                            .rounded_full()
                            .bg(ca(BAD, 0.18))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(T_XS))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(BAD))
                            .child(kicks.to_string())
                            .tooltip(move |_, cx| cx.new(|_| Tip(kicks_tip.clone())).into()),
                    )
                })
                .child(div().flex_none().text_size(px(T_M)).text_color(c(TEXT_2)).font_features(tnum()).child(played(root, a.seconds))),
        );
    }
    let mut key = div().flex().flex_wrap().gap_x(px(14.)).gap_y(px(6.)).text_size(px(T_S)).text_color(c(TEXT_2));
    for (g, name) in &games {
        let name = if name.is_empty() { "…".to_string() } else { name.clone() };
        key = key.child(div().flex().items_center().gap(px(6.)).child(div().size(px(10.)).rounded(px(3.)).bg(game_color(root, g))).child(name));
    }
    if any_drop {
        key = key.child(div().flex().items_center().gap(px(6.)).child(div().w(px(3.)).h(px(10.)).rounded(px(1.)).bg(c(BAD))).child(root.tr("stats.kicks")));
    }
    let more = d.timeline.len().saturating_sub(shown.len());
    let wide = w >= DIAL + 300.;
    // Beside the dial it runs the dial's height: the accounts from its top, the games' key at its foot (centred, a
    // short list left the card's lower right empty, review 6.1).
    let side = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(14.))
        .when(wide, |d| d.self_stretch().justify_between().py(px(12.)))
        .child(div().flex().flex_col().gap(px(14.)).child(list).when(more > 0, |d| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.i18n.tn("stats.moreRings", more as i64, &[])))))
        .child(key);
    div()
        .flex()
        .gap(px(32.))
        .map(|d| if wide { d.items_center() } else { d.flex_col().items_center() })
        .child(dial)
        .child(if wide { side.flex_1().max_w(px(560.)) } else { side.w_full() })
}

/// A stay's ends: the time today; its weekday and time over 7 and 30 days.
fn stay_clock(root: &Root, hourly: bool, at: i64) -> String {
    if hourly { clock_at(root, at) } else { format!("{} {}", day_label(local_day(at), false), clock_at(root, at)) }
}

/// The average play time a day over the period: from the first day played when the period starts before the records
/// do, else over all its days.
fn avg_day(d: &PlayStats) -> i64 {
    let sec: Vec<i64> = d.buckets.iter().map(|b| b.seconds).collect();
    let n = sec.len();
    let first = if d.previous.is_none() { sec.iter().position(|x| *x > 0) } else { Some(0) };
    let counted = match first {
        Some(f) => n - f,
        None => n,
    };
    d.total_seconds / counted.max(1) as i64
}

/// 7 and 30 days by hour: a row a day (today last), a cell an hour, the brighter the more windows ran in it.
fn heat(root: &Root, d: &PlayStats, w: f32) -> Div {
    let heat: &[Vec<f64>] = d.heat.as_deref().unwrap_or_default();
    let most = heat.iter().flatten().copied().fold(0.01_f64, f64::max);
    let first_day = local_day(secs(d.since));
    let last = heat.len().saturating_sub(1);
    let many = heat.len() > 10;
    let level = |v: f64| if v <= 0. { 0 } else { ((v / most * 4.).ceil() as usize).min(4) };
    // Five steps of the heat colour (app.css .heat): an empty hour the well, the others the heat faded into it, so an hour
    // played still stands out from an empty one.
    // (An empty hour a faint light well, not black: black cells in a row of green read as holes, 2026-11-13.)
    let tone = |l: usize| if l == 0 { ca(TEXT, 0.06) } else { ca(HEAT, [0., 0.55, 0.7, 0.85, 1.][l]) };
    let label_w = 58.;
    let cell_h = if many { 9. } else { 18. };
    let (gap, corner) = if many { (2., 2.) } else { (3., R_XS) };
    let cells_w = (w - 42. - label_w - 8.).max(240.);
    // Today's hours still to come: an outline, not the black of an hour nobody played (they read as broken, critique
    // 2026-11-13).
    let now_hour = (crate::time::now_secs() + offset()).rem_euclid(86400) / 3600;
    // A cell's tip is put together only when it shows (720 cells on 30 days): the words with their gaps, the hours.
    let tip_words: SharedString = root.i18n.tv("stats.heatTip", &[]).into();
    let marks: std::rc::Rc<Vec<String>> = std::rc::Rc::new((0..24).map(|h| hour_mark(root, h)).collect());
    let mut grid = div().flex().flex_col().gap(px(gap));
    let mut hours = div().relative().h(px(20.)).ml(px(label_w + 8.)).w(px(cells_w));
    for k in 0..8 {
        hours = hours.child(div().absolute().left(px(k as f32 * 3. / 24. * cells_w)).text_size(px(T_S)).text_color(c(MUTED)).child(hour_mark(root, k * 3)));
    }
    grid = grid.child(hours);
    for (i, row) in heat.iter().enumerate() {
        let day = first_day + i as i64;
        let day_text: SharedString = if i == last { root.tr("alog.today") } else { day_label(day, many) }.into();
        let shown = !many || (last - i) % 5 == 0;
        let mut line = div().h(px(cell_h)).flex().items_center().gap(px(8.)).child(
            div()
                .w(px(label_w))
                .flex_none()
                .whitespace_nowrap()
                .text_size(px(T_S))
                .text_color(c(if i == last { TEXT } else { MUTED }))
                .child(if shown { day_text.clone() } else { SharedString::default() }),
        );
        let mut cells = div().flex().gap(px(gap)).w(px(cells_w));
        for (h, v) in row.iter().enumerate() {
            let v = *v;
            let (words, day, marks) = (tip_words.clone(), day_text.clone(), marks.clone());
            cells = cells.child(
                div()
                    .id(SharedString::from(format!("ht-{i}-{h}")))
                    .flex_1()
                    .h(px(cell_h))
                    .rounded(px(corner))
                    .map(|d| if i == last && h as i64 > now_hour { d.border_1().border_color(ca(TEXT, 0.07)) } else { d.bg(tone(level(v))) })
                    .tooltip(move |_, cx| {
                        let n = crate::lang::cur().decimal(&format!("{}", (v * 10.).round() / 10.));
                        let tip = words.replace("{d}", &day).replace("{h}", marks.get(h).map_or("", String::as_str)).replace("{n}", &n);
                        cx.new(|_| Tip(tip.into())).into()
                    }),
            );
        }
        line = line.child(cells);
        grid = grid.child(line);
    }
    let mut key = div().flex().items_center().gap(px(3.)).text_size(px(T_S)).text_color(c(MUTED)).child(div().mr(px(3.)).child(root.tr("stats.heatLess")));
    for l in 0..5 {
        key = key.child(div().size(px(11.)).rounded(px(3.)).bg(tone(l)));
    }
    key = key.child(div().ml(px(3.)).child(root.tr("stats.heatMore")));
    card().child(card_title(root.tr("stats.byHour")).child(div().flex_1()).child(key)).child(grid)
}

/// The time disconnects cost, by why they happened.
fn drops(root: &Root, d: &PlayStats, cx: &mut Context<Root>) -> Option<Div> {
    let losses = &d.losses;
    if losses.is_empty() {
        return None;
    }
    let total: i64 = losses.iter().map(|l| l.seconds).sum();
    let accounts = &d.accounts;
    let mut list = div().flex().flex_col();
    for (i, l) in losses.iter().enumerate() {
        let names: Vec<String> = l.accounts.iter().filter_map(|id| accounts.iter().find(|a| a.id == *id)).map(|a| name_of(root, a)).collect();
        let times = l.times as i64;
        // What would have prevented it, when it is off: Anti-AFK for idling, Auto-rejoin for the rest (StatsView.tsx).
        let fix = match l.kind.as_str() {
            "idle" if !root.state.settings.as_ref().map(|x| &x.anti_afk).copied().unwrap_or(false) => Some("stats.do.antiAfk"),
            "other" if l.accounts.iter().map(|id| id.to_string()).any(|id| root.accounts().iter().any(|a| a.id.as_str() == id && !a.auto_rejoin)) => Some("stats.do.rejoin"),
            _ => None,
        };
        let detail = [root.i18n.tn("stats.timesN", times, &[("n", &thousands(times))]), names.join(", ")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .py(px(12.))
                .when(i > 0, |d| d.border_t_1().border_color(c(LINE)))
                .child(if l.kind == "idle" { super::release_notes::tile("moon", WARN, 34.) } else { super::release_notes::tile("power", BAD, 34.) })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(root.tr(&format!("stats.why.{}", l.kind))))
                        .child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(detail)),
                )
                // (Under a minute lost says nothing: "≈ 0 min lost".)
                .when(l.seconds >= 60, |d| d.child(div().flex_none().text_size(px(T_M)).text_color(c(TEXT_2)).child(root.i18n.tv("stats.lost", &[("t", &played(root, l.seconds))]))))
                .when_some(fix, |d, key| {
                    d.child(Button::new(("sd-fix", i), root.tr(key)).small().on_click(cx.listener(|r, _, _, cx| {
                        r.settings.part = crate::pages::settings::Part::Perf;
                        r.go(crate::pages::Page::Settings);
                        cx.notify();
                    })))
                }),
        );
    }
    let lost_tip: SharedString = root.tr("stats.lostTip").into();
    Some(
        card()
            .child(
                card_title(root.tr("stats.drops")).child(div().flex_1()).child(
                    div()
                        .id("sd-lost")
                        .text_size(px(T_H))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(tnum())
                        .text_color(c(BAD))
                        .child(root.i18n.tv("stats.lost", &[("t", &played(root, total))]))
                        .tooltip(move |_, cx| cx.new(|_| Tip(lost_tip.clone())).into()),
                ),
            )
            .child(list),
    )
}

/// A game's picture, from the period's games.
fn game_icon<'a>(d: &'a PlayStats, key: &str) -> Option<&'a str> {
    d.games.iter().find(|g| g.key == key).and_then(|g| g.icon_url.as_deref()).filter(|u| !u.is_empty())
}

fn account_cards(root: &Root, d: &PlayStats, w: f32, cx: &mut Context<Root>) -> Div {
    let tn = |k: &str, n: i64| root.i18n.tn(k, n, &[]);
    let hourly = d.hourly;
    let accounts = &d.accounts;
    let most = accounts.iter().flat_map(|a| a.buckets.iter().flatten().map(|v| *v as f64)).fold(1_f64, f64::max);
    let inner = w - 42.;
    // As many a row as fit at 230 px, but no more than there are accounts: a few share the row out (up to 460 px each)
    // instead of leaving its right half empty.
    let per_row = ((inner + 10.) / (230. + 10.)).floor().clamp(1., accounts.len().max(1) as f32);
    let card_w = ((inner - (per_row - 1.) * 10.) / per_row).floor().min(460.);
    let open = root.stats.open.clone();
    let mut grid = div().flex().flex_wrap().gap(px(10.));
    for (i, a) in accounts.iter().enumerate() {
        let id = a.id.to_string();
        let can = !hourly && d.timeline.iter().any(|r| r.id == a.id);
        let on = can && open.as_deref() == Some(id.as_str());
        let label = name_of(root, a);
        let deleted = a.deleted;
        // (In its most played game's colour, as that game's piece above.)
        let tone = a.top_game.as_ref().map_or(ca(TEXT, 0.3), |g| game_color(root, &g.key));
        let mut bars = div().h(px(34.)).flex().items_end().gap(px(3.));
        for v in a.buckets.iter().flatten().map(|v| *v as f64) {
            let h = if v > 0. { (v / most * 34.).max(3.) } else { 0. };
            bars = bars.child(div().flex_1().h(px(h as f32)).rounded(px(3.)).bg(tone));
        }
        let top = a.top_game.as_ref();
        let top_pic = top.and_then(|g| game_icon(d, &g.key)).and_then(|u| images::pic_sq(u, 18., cx));
        let kicks = a.kicks as i64;
        let streak = a.streak as i64;
        let streak_tip: SharedString = root.tr("stats.streakTip").into();
        let body = div()
            .id(("sa", i))
            .w(px(card_w))
            .rounded(px(R_L))
            .bg(ca(TEXT, if on { 0.1 } else { 0.045 }))
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(face(a, 34., cx))
                    .child(div().min_w_0().flex_1().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(label.clone()))
                    .when(deleted && label != root.tr("stats.deleted"), |d| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("stats.deletedTag"))))
                    .when(can, |d| d.child(icon(if on { "chevronUp" } else { "chevronDown" }, 14., c(MUTED)))),
            )
            .child(div().text_size(px(T_FIG)).font_weight(FontWeight::BOLD).font_features(tnum()).child(played(root, a.seconds)))
            .child(bars)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(T_S))
                    .min_w_0()
                    .when_some(top, |d, g| {
                        d.child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .children(top_pic.map(|p| img(p).size(px(18.)).flex_none().rounded(px(R_XS)).object_fit(ObjectFit::Cover)))
                                .child(div().min_w_0().truncate().text_color(c(TEXT_2)).child(g.name.clone())),
                        )
                    })
                    .when(top.is_none(), |d| d.child(div().flex_1()))
                    .when(kicks > 0, |d| d.child(div().flex_none().text_color(c(BAD)).child(tn("stats.kicksN", kicks)))),
            )
            .when(streak >= 2, |d| {
                d.child(
                    div()
                        .id(("sa-streak", i))
                        .self_start()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(T_S))
                        .text_color(c(TEXT_2))
                        .child(icon("calendar", 12., c(TEXT_2)))
                        .child(root.i18n.tn("stats.streak", streak, &[]))
                        .tooltip(move |_, cx| cx.new(|_| Tip(streak_tip.clone())).into()),
                )
            });
        let tip: SharedString = root.tr("stats.showPlayed").into();
        grid = grid.child(if can {
            focusable(body)
                .cursor_pointer()
                .hover(move |d| d.bg(ca(TEXT, if on { 0.12 } else { 0.08 })))
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
                .on_click(cx.listener(move |r, _, _, cx| {
                    r.stats.open = if r.stats.open.as_deref() == Some(id.as_str()) { None } else { Some(id.clone()) };
                    cx.notify();
                }))
                .into_any_element()
        } else {
            body.into_any_element()
        });
    }
    let below = open.filter(|id| !hourly && d.timeline.iter().any(|r| r.id.to_string() == *id)).map(|id| {
        surface().p(px(14.)).child(timeline(root, d, Some(&id), inner - 28., cx))
    });
    card().child(card_title(root.tr("stats.byAccount"))).child(grid).children(below)
}

/// Play time by preset (and what wasn't opened from one), each with its accounts, drops and share.
fn by_preset(root: &Root, d: &PlayStats, cx: &mut Context<Root>) -> Option<Div> {
    let presets = &d.presets;
    if presets.is_empty() {
        return None;
    }
    let total = d.total_seconds.max(1);
    let mut list = div().flex().flex_col().gap(px(4.));
    for (i, p) in presets.iter().enumerate() {
        let own = !p.id.is_nil();
        let name = if own { p.name.clone() } else { root.tr("stats.noPreset") };
        let kicks = p.kicks as i64;
        let share = (p.seconds as f64 / total as f64 * 100.).round() as i64;
        let detail = [
            root.i18n.tn("stats.accountsN", p.accounts, &[]),
            if kicks > 0 { root.i18n.tn("stats.kicksN", kicks, &[]) } else { String::new() },
            format!("{} %", thousands(share)),
        ]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
        let tip: Option<SharedString> = (!own).then(|| root.tr("stats.noPresetTip").into());
        list = list.child(
            div()
                .id(("sp", i))
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(R_M))
                .hover(|d| d.bg(ca(WHITE, 0.045)))
                .child(if own { game_pic(p.icon_url.as_deref().unwrap_or_default(), 34., "layers", cx) } else { game_pic("", 34., "user", cx) })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().truncate().text_size(px(T_M)).font_weight(FontWeight::SEMIBOLD).child(name))
                        .child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(detail)),
                )
                .child(div().flex_none().text_size(px(T_M)).font_features(tnum()).text_color(c(TEXT_2)).child(played(root, p.seconds)))
                .when_some(tip, |d, t| d.tooltip(move |_, cx| cx.new(|_| Tip(t.clone())).into())),
        );
    }
    let only_none = presets.iter().all(|p| p.id.is_nil());
    Some(
        card()
            .child(card_title(root.tr("stats.byPreset")))
            .child(list)
            .when(only_none, |d| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("stats.presetNote")))),
    )
}

// ───────────────────────── Activity ─────────────────────────

fn activity(root: &Root, cx: &mut Context<Root>) -> Div {
    let st = &root.stats;
    let log = st.log.as_ref();
    let mut seen = std::collections::HashSet::new();
    let named: Vec<_> = log.into_iter().flat_map(|l| &l.accounts).filter_map(|a| {
        let id = a.id.as_str();
        (!id.is_empty() && seen.insert(id)).then(|| (id, a.label.as_str()))
    }).collect();

    // The account filter: a button with a small list under it (a second click closes it).
    let current = if st.account.is_empty() {
        root.tr("alog.allAccounts")
    } else {
        named.iter().find(|(id, _)| *id == st.account).map(|(_, l)| l.to_string()).unwrap_or_else(|| root.tr("alog.allAccounts"))
    };
    let trigger = std::rc::Rc::new(std::cell::Cell::new(None::<Bounds<Pixels>>));
    let at = trigger.clone();
    let mut picker = div().relative().flex_none().child(
        tool("al-acc", Some("user"), st.menu).child(div().max_w(px(180.)).truncate().child(current)).child(tool_chev()).on_click(cx.listener(|r, _, window, cx| {
            r.stats.menu = !r.stats.menu;
            r.stats.account_query = r.stats.menu.then(|| {
                let hint = r.tr("ui.accSearch");
                let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
                cx.subscribe(&input, |_, _, _: &InputEvent, cx| cx.notify()).detach();
                input
            });
            cx.notify();
        })),
    ).child(canvas(move |bounds, _, _| at.set(Some(bounds)), |_, _, _, _| {}).absolute().inset_0());
    if crate::pages::accounts::pop_alive("al-acc-pop", st.menu) {
        let accounts: std::collections::HashMap<_, _> = root.accounts().iter().map(|a| (a.id.as_str(), a)).collect();
        let query = st.account_query.as_ref().map(|q| folded(q.read(cx).value().trim())).unwrap_or_default();
        let mut items = vec![(String::new(), root.tr("alog.allAccounts"), None)];
        items.extend(named.iter().filter_map(|&(id, label)| {
            let account = accounts.get(id).copied();
            let username = account.map(|a| a.username.as_str()).unwrap_or_default();
            let matches = query.is_empty() || folded(label).contains(query.as_str()) || folded(username).contains(query.as_str());
            matches.then(|| (id.to_string(), label.to_string(), Some(account.cloned())))
        }));
        let mut menu = div()
            .id("al-acc-menu")
            .occlude()
            .w(px(240.))
            .p(px(4.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(move |r, event: &MouseDownEvent, _, cx| {
                if r.stats.menu && !trigger.get().is_some_and(|b| b.contains(&event.position)) {
                    r.stats.menu = false;
                    r.stats.account_query = None;
                    cx.notify();
                }
            }));
        if named.len() > 12 {
            menu = menu.children(st.account_query.as_ref().map(|input| div().p(px(4.)).child(field(input, Some("search")))));
        }
        let this = cx.weak_entity();
        let selected = st.account.clone();
        let height = (items.len() as f32 * H_M).min(9. * H_M);
        let rows = uniform_list(SharedString::from(format!("al-accounts-{query}")), items.len(), move |range, _, cx| range.map(|i| {
            let (id, label, who) = &items[i];
            let on = *id == selected;
            let lead = match who {
                Some(Some(a)) => face_of(a, 22., cx),
                // (An account deleted since: a plain face.)
                Some(None) => face(&StatsAccount { deleted: true, ..Default::default() }, 22., cx),
                None => div().size(px(22.)).flex_none().rounded_full().bg(c(RAISED_2)).flex().items_center().justify_center().child(icon("users", 12., c(TEXT_2))),
            };
            let (id, this) = (id.clone(), this.clone());
            menu_row(("al-acc-i", i)).w_full().gap(px(10.))
                .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                .child(lead).child(div().min_w_0().flex_1().truncate().child(label.clone()))
                .when(on, |d| d.child(icon("check", 13., c(TEXT))))
                .on_click(move |_, _, cx| {
                    let _ = this.update(cx, |r, cx| {
                        r.stats.menu = false;
                        r.stats.account_query = None;
                        r.stats.account = id.clone();
                        r.stats.limit = PAGE;
                        r.stats.log_page = 0;
                        load_log(r, cx);
                        cx.notify();
                    });
                })
        }).collect::<Vec<_>>()).h(px(height)).w_full();
        menu = menu.child(div().h(px(height)).overflow_hidden().child(rows));
        picker = picker.child(popup(PopAt::BelowLeft(TOOL_H + 4.), "al-acc-pop", st.menu, menu));
    }

    // The kinds, as the Accounts page's filters (the chosen one the yellow block).
    let mut kinds = div().relative().flex().flex_wrap().items_center().gap(px(4.)).min_w_0().flex_1().child(flow_from("al-kinds"));
    let mut all: Vec<(String, String)> = vec![(String::new(), root.tr("alog.allKinds"))];
    all.extend(GROUPS.iter().map(|g| (g.to_string(), root.tr(&format!("alog.g.{g}")))));
    for (i, (g, label)) in all.into_iter().enumerate() {
        let on = g == st.group;
        kinds = kinds.child(
            chip(("al-g", i), on)
                .child(label)
                .on_click(cx.listener(move |r, _, _, cx| {
                    if r.stats.group != g {
                        r.stats.group = g.clone();
                        r.stats.limit = PAGE;
                        r.stats.log_page = 0;
                        load_log(r, cx);
                        cx.notify();
                    }
                })),
        );
    }
    let total = log.map(|l| l.total as i64).unwrap_or(0);
    let tools = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(picker)
        .child(tool_rule())
        .child(kinds.child(flow_to()))
        .child(Button::new("al-export", root.tr("alog.export")).icon("download").small().disabled(total == 0).on_click(cx.listener(|r, _, _, cx| export(r, cx))));

    div().flex().flex_col().gap(px(GRID_GAP)).child(tools).child(card().child(log_list(root, cx)))
}

fn log_list(root: &Root, cx: &mut Context<Root>) -> Div {
    let st = &root.stats;
    let note = |t: String| div().py(px(24.)).text_center().text_size(px(T_M)).text_color(c(MUTED)).child(t);
    let Some(log) = st.log.as_ref() else {
        if st.log_failed {
            return note(root.tr("alog.error")).flex().justify_center().items_center().gap(px(10.)).child(
                Button::new("al-retry", root.tr("srv.retry")).small().on_click(cx.listener(|r, _, _, cx| {
                    r.stats.log_failed = false;
                    load_log(r, cx);
                    cx.notify();
                })),
            );
        }
        return note("…".into());
    };
    let entries = &log.entries;
    if entries.is_empty() {
        let filtered = !st.account.is_empty() || !st.group.is_empty();
        return note(root.tr(if filtered { "alog.emptyFilter" } else { "alog.empty" }));
    }
    let now = crate::time::now_secs();
    let today = local_day(now);
    // A line each, its day's heading over the day's first: only the lines near the view are made (crate::near), a page
    // more at a time making the list ever longer.
    let key = crate::near::sig((entries.len(), &st.account, &st.group, entries.first().map(|e| e.at.unix_secs())));
    let line = |i: usize, cx: &mut Context<Root>| {
        let e = &entries[i];
        let at = e.at.unix_secs();
        let day = local_day(at);
        let day_first = i == 0 || local_day(entries[i - 1].at.unix_secs()) != day;
        let mut list = div().w_full().flex().flex_col();
        if day_first {
            list = list.child(
                div()
                    .pt(px(if i == 0 { 2. } else { 16. }))
                    .pb(px(6.))
                    .text_size(px(T_S))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(MUTED))
                    .child(day_heading(root, day, today)),
            );
        }
        let tone = entry_tone(e);
        let tip: SharedString = if day == today { format!("{}, {}", crate::time::ago(now - at, &root.i18n), clock_at(root, at)) } else { clock_at(root, at) }.into();
        list = list.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(8.))
                .min_h(px(36.))
                .when(!day_first, |d| d.border_t_1().border_color(c(LINE)))
                .hover(|d| d.bg(ca(WHITE, 0.045)))
                .child(div().size(px(7.)).flex_none().rounded_full().bg(tone))
                .child(
                    div()
                        .id(("al-t", i))
                        .w(px(if crate::lang::cur().meridiem.is_some() { 66. } else { 40. }))
                        .flex_none()
                        .text_size(px(T_S))
                        .font_features(tnum())
                        .text_color(c(MUTED))
                        .child(clock_at(root, at))
                        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()),
                )
                .child(who(root, e, 140., cx))
                .child(div().flex_1().min_w_0().py(px(6.)).flex().flex_col().gap(px(4.)).child(div().text_size(px(T_M)).text_color(words_ink(tone)).child(entry_words(root, e, cx))).children(entry_lines(root, e, cx)).children(entry_details(root, e))),
        );
        list.into_any_element()
    };
    let list = div().flex().flex_col().child(crate::near::measured_in(Some(&st.scroll), crate::near::FROM, "al-rows", entries.len(), key, 37., 0., |i| line(i, cx)));
    // A page at a time (crate::pages::pager): the app reads only that page of the log.
    let total = log.total;
    let list = list.children(crate::pages::pager(root, "al-page", st.log_page, PAGE as usize, total, false, false, |r, to, cx| {
        r.stats.log_page = to;
        r.stats.scroll.set_offset(point(px(0.), px(0.)));
        load_log(r, cx);
        cx.notify();
    }, cx));
    list
}

// ───────────────────────── Console ─────────────────────────

/// Asks the app for its Console lines every second while the tab is shown (only what changed comes back), and stops
/// when the page or the tab changes.
fn console_watch(r: &mut Root, cx: &mut Context<Root>) {
    if r.stats.con_asking {
        return;
    }
    let Some(link) = r.link.clone() else { return };
    r.stats.con_asking = true;
    cx.spawn(async move |this, cx| {
        loop {
            let Ok((go, ver)) = this.update(cx, |r, _| (r.page == crate::pages::Page::Stats && r.stats.tab == Tab::Console && !r.locked(), r.stats.con_ver)) else { return };
            if !go {
                let _ = this.update(cx, |r, _| r.stats.con_asking = false);
                return;
            }
            let got = link.typed::<Option<bk_base::reply::ConsoleSnapshot>>(Cmd::Console { version: Some(ver as _) }).await;
            let _ = this.update(cx, |r, cx| {
                if let Ok(Ok(Some(v))) = got
                {
                    r.stats.con_ver = v.version;
                    r.stats.con = Some(v.lines);
                    cx.notify();
                }
            });
            cx.background_executor().timer(Duration::from_secs(1)).await;
        }
    })
    .detach();
}

/// An account's name as the Console shows it: with Hide names on (and always in a copy) "Account 1", "Account 2"…
/// in the order they first show up; the names inside the lines' words are swapped the same way.
struct Masks(Vec<(String, String)>);

impl Masks {
    fn new(lines: &[bk_base::reply::ConsoleLine], hide: bool, word: &str) -> Self {
        let mut out: Vec<(String, String)> = Vec::new();
        if hide {
            for l in lines {
                let a = l.account.as_str();
                if !a.is_empty() && !out.iter().any(|(n, _)| n == a) {
                    let shown = format!("{word} {}", out.len() + 1);
                    out.push((a.to_string(), shown));
                }
            }
            // Longest first: "Alt 12" is swapped before "Alt 1" could eat its start.
            out.sort_by_key(|(n, _)| std::cmp::Reverse(n.len()));
        }
        Self(out)
    }
    fn name(&self, a: &str) -> String {
        self.0.iter().find(|(n, _)| n == a).map(|(_, m)| m.clone()).unwrap_or_else(|| a.to_string())
    }
    fn words(&self, t: &str) -> String {
        self.0.iter().fold(t.to_string(), |t, (n, m)| t.replace(n.as_str(), m))
    }
}

fn is_error(l: &bk_base::reply::ConsoleLine) -> bool {
    l.kind.as_str() == "error"
}
/// An activity line's dot: joined green, dropped or signed out amber, failed red; the rest by what it is about: play
/// (a window closed, restarted) blue, Bloxkeep's and Roblox's updates violet, sign-ins teal, schedules gold.
fn entry_tone(e: &bk_base::reply::ActivityRow) -> Hsla {
    match e.tone.as_str() {
        "ok" => c(OK),
        "warn" => c(WARN),
        "bad" => c(BAD),
        _ => c(match e.group.as_str() {
            "play" => 0x4db8ff,
            "updates" => 0xb388ff,
            "signin" => 0x2ec4b6,
            "schedule" => 0xffb547,
            _ => DIM,
        }),
    }
}

fn is_account(l: &bk_base::reply::ConsoleLine) -> bool {
    !l.account.as_str().is_empty()
}

/// What a line's source is coloured when the line says how it went: errors red, an account dropped or signed out amber,
/// one in its game green. Any other: by what it is about (log_ink.rs).
fn kind_color(l: &bk_base::reply::ConsoleLine) -> Option<u32> {
    match l.tone.as_str() {
        "bad" => Some(BAD),
        "warn" => Some(WARN),
        "ok" => Some(OK),
        _ => None,
    }
}

/// 13:05 (the Console's times are 24-hour in both languages, as a log's are).
fn hh_mm(local: i64) -> String {
    format!("{:02}:{:02}", local.div_euclid(3600).rem_euclid(24), local.div_euclid(60).rem_euclid(60))
}

/// The Console: a log as a log reads, one line each, oldest at the top and the newest at the bottom, in a monospace
/// face on the darkest ground: `13:44:22 [Rejoin] Main: the words ×31`. A click on a [source] or an account shows only
/// its lines.
fn console(root: &Root, width: f32, cx: &mut Context<Root>) -> Div {
    let st = &root.stats;
    if !st.con_asking {
        let this = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = this.update(cx, |r, cx| console_watch(r, cx));
        });
    }
    let empty_vec = Vec::new();
    let all = st.con.as_ref().unwrap_or(&empty_vec);
    let hide = root.state.hide_names;
    let masks = Masks::new(all, hide, &root.tr("con.account"));

    let (n_err, n_acc) = (all.iter().filter(|l| is_error(l)).count(), all.iter().filter(|l| is_account(l)).count());
    let kinds = [(0u8, root.tr("con.all"), all.len()), (1, root.tr("con.errors"), n_err), (2, root.tr("con.accounts"), n_acc)];
    let mut row = div().relative().flex().items_center().gap(px(6.)).child(flow_from("con-kinds"));
    for (k, label, n) in kinds {
        let on = st.con_kind == k;
        row = row.child(chip(("con-kind", k as usize), on).child(label).child(chip_count(n, on)).on_click(cx.listener(move |r, _, _, cx| {
            r.stats.con_kind = k;
            r.stats.con_list.set_follow_mode(FollowMode::Tail);
            cx.notify();
        })));
    }
    // What was clicked to narrow it down, each with its own way back.
    let narrowed: Vec<(&'static str, String)> =
        [st.con_source.clone().map(|v| ("source", format!("[{v}]"))), st.con_account.clone().map(|v| ("account", masks.name(&v)))].into_iter().flatten().collect();
    if !narrowed.is_empty() {
        row = row.child(tool_rule());
    }
    for (i, (what, value)) in narrowed.into_iter().enumerate() {
        row = row.child(tool(("con-narrow", i), None, true).child(value).child(icon("x", 12., c(MUTED))).on_click(cx.listener(move |r, _, _, cx| {
            if what == "source" {
                r.stats.con_source = None;
            } else {
                r.stats.con_account = None;
            }
            r.stats.con_list.set_follow_mode(FollowMode::Tail);
            cx.notify();
        })));
    }
    row = row.child(div().flex_1()).child(div().w(px(if width < 760. { 180. } else { 260. })).flex_shrink(1.).min_w(px(120.)).child(field(&root.con_q, Some("search")))).child(
        tool("con-copy", Some("copy"), false).child(root.tr("con.copy")).on_click(cx.listener(|r, _, _, cx| {
            let Some(all) = r.stats.con.as_ref() else { return };
            // Always without names: a copy goes into bug reports and Discord.
            let masks = Masks::new(all, true, &r.tr("con.account"));
            let text: Vec<String> = visible_lines(&r.stats, all).map(|l| plain_line(l, &masks)).collect();
            if text.is_empty() {
                return;
            }
            cx.write_to_clipboard(ClipboardItem::new_string(text.join("\n")));
            let n = text.len() as i64;
            r.toast = Some((r.i18n.tn("con.copied", n, &[("n", &thousands(n))]), "ok".into()));
            cx.notify();
        })),
    );
    row = row.child(tool("con-clear", Some("trash"), false).child(root.tr("con.clear")).on_click(cx.listener(|r, _, _, cx| {
        if let Some(link) = r.link.clone() {
            link.send(Cmd::ConsoleClear);
        }
        r.stats.con = Some(Vec::new());
        r.stats.con_ver = r.stats.con_ver.wrapping_add(1);
        cx.notify();
    }))).child(flow_to());

    let q = folded(root.con_q.read(cx).value().trim());
    let rows = con_rows(st, all, &masks, hide, &q);
    let mono = |d: Div| d.font_family("Consolas").text_size(px(T_M)).line_height(px(20.));
    let log = if st.con.is_none() || rows.is_empty() {
        let words = if st.con.is_none() {
            "…".to_string()
        } else {
            root.tr(if all.is_empty() { "con.emptyNote" } else { "con.none" })
        };
        div().size_full().px(px(16.)).py(px(10.)).child(mono(div()).text_color(c(DIM)).child(words)).into_any_element()
    } else {
        // Only the lines in view (and a little around them) are made and drawn: 1,500 lines cost what 40 do.
        let this = cx.entity().downgrade();
        let rows_for = rows.clone();
        let q_marks = q.clone();
        // Give each virtual row a definite width. An auto-sized root in GPUI's list can measure
        // the text at its unwrapped width even when the viewport is narrower.
        let row_width = (width - 14. - 2. - 20.).max(80.);
        let lines = list(st.con_list.clone(), move |ix, _, _| {
            let Some(row) = rows_for.get(ix) else { return div().into_any_element() };
            let id = row.id as usize;
            let source = row.source.clone();
            let account = row.account.clone();
            let ink = |color: Hsla| HighlightStyle { color: Some(color), ..Default::default() };
            let tint = |color| ink(c(color));
            // The words: the app's notes about itself set back, an account's and an error's forward, the rest between.
            let body = c(if row.bad || !row.account.is_empty() { TEXT } else if row.area == Area::Own && row.tone.is_none() { MUTED } else { TEXT_2 });
            let hue = row.area.hue().map(|h| readable(ink_of(h), c(GROUND)));
            let mut text = format!("{} ", row.at);
            let mut highlights = vec![(0..row.at.len(), tint(DIM))];
            let source_start = text.len();
            text.push_str(&format!("[{}]", row.source));
            let source_range = source_start..text.len();
            highlights.push((source_range.clone(), ink(row.tone.map(c).or(hue).unwrap_or(body))));
            let mut filters = vec![source_range];
            text.push(' ');
            if !account.is_empty() {
                let start = text.len();
                text.push_str(&row.account_shown);
                text.push(':');
                let range = start..text.len();
                highlights.push((range.clone(), HighlightStyle { font_weight: Some(FontWeight::BOLD), ..tint(TEXT) }));
                filters.push(range);
                text.push(' ');
            }
            let words_at = text.len();
            text.push_str(&row.text);
            // The searched words marked in the line's words, as a browser's find does (the [source] and the name keep
            // their own colours: a text's marks may not overlap).
            let hits = found(&row.text, &q_marks);
            let mut parts: Vec<_> = hits.iter().map(|r| (r.clone(), HighlightStyle { background_color: Some(ca(FACE, 0.3)), color: Some(c(TEXT)), ..Default::default() })).collect();
            parts.extend(cut(&row.marks, &hits).into_iter().map(|(r, m)| {
                (r, ink(match m {
                    Mark::Good => c(OK),
                    Mark::Trouble => c(if row.bad { BAD } else { WARN }),
                    Mark::Value => hue.map_or(c(TEXT), |h| mix(h, c(TEXT), 0.4)),
                    Mark::Id => c(MUTED),
                }))
            }));
            parts.sort_by_key(|(r, _)| r.start);
            highlights.extend(parts.into_iter().map(|(r, h)| (words_at + r.start..words_at + r.end, h)));
            if let Some(again) = &row.again {
                text.push_str("  ");
                let start = text.len();
                text.push_str(again);
                highlights.push((start..text.len(), tint(WARN)));
            }
            let this = this.clone();
            let words = InteractiveText::new(("con-words", id), StyledText::new(text).with_highlights(highlights))
                .on_click(filters, move |index, _, cx| {
                    let _ = this.update(cx, |r, cx| {
                        if index == 0 {
                            r.stats.con_source = Some(source.clone());
                        } else {
                            r.stats.con_account = Some(account.clone());
                        }
                        r.stats.con_list.set_follow_mode(FollowMode::Tail);
                        cx.notify();
                    });
                });
            mono(div()).id(("con-line", id))
                .w(px(row_width)).mx(px(10.)).px(px(6.))
                .rounded(px(R_XS)).hover(|d| d.bg(ca(WHITE, 0.035)))
                .whitespace_normal().text_color(body)
                .when(row.bad, |d| d.bg(ca(BAD, 0.1)))
                .child(words).into_any_element()
        }).size_full().py(px(10.));
        // Reserve the scrollbar's gutter and keep the tail fully readable.
        div().relative().size_full().pr(px(14.)).child(lines)
            .child(crate::pages::auto::scroll_bar_named("con-body-bar", &st.con_list))
            .into_any_element()
    };
    div()
        .flex_1()
        .min_h_0()
        .px(px(SIDE))
        .pb(px(SIDE + crate::scrolled::foot()))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(row)
        .child(div().flex_1().min_h_0().flex().flex_col().rounded(px(R_M)).bg(c(GROUND)).border_1().border_color(c(LINE)).overflow_hidden().child(log))
}

/// Copy uses the same selection as the list. Masks are built from all lines so account numbers stay stable.
fn visible_lines<'a>(st: &'a Data, all: &'a [bk_base::reply::ConsoleLine]) -> impl Iterator<Item = &'a bk_base::reply::ConsoleLine> {
    all
        .iter()
        .filter(|l| match st.con_kind {
            1 => is_error(l),
            2 => is_account(l),
            _ => true,
        })
        .filter(|l| st.con_source.as_deref().is_none_or(|v| l.source.as_str() == v))
        .filter(|l| st.con_account.as_deref().is_none_or(|v| l.account.as_str() == v))
}

/// The lines to show, made again only when the lines, the filters or Hide names changed. The list is told: following
/// the newest line it goes on following; read further up it stays on the line it was showing.
fn con_rows(st: &Data, all: &[bk_base::reply::ConsoleLine], masks: &Masks, hide: bool, q: &str) -> std::rc::Rc<Vec<ConRow>> {
    let key = ConKey { ver: st.con_ver, kind: st.con_kind, source: st.con_source.clone(), account: st.con_account.clone(), hide, q: q.to_string() };
    let mut cache = st.con_rows.borrow_mut();
    if cache.0.as_ref() == Some(&key) {
        return cache.1.clone();
    }
    let off = crate::time::utc_offset_secs();
    let rows: Vec<ConRow> = visible_lines(st, all)
        // (Searched as the line reads: its [source], the account's name as shown and its words.)
        .filter(|l| q.is_empty() || folded(&format!("[{}] {} {}", l.source.as_str(), masks.name(l.account.as_str()), masks.words(l.text.as_str()))).contains(q))
        .map(|l| {
            let t = l.at + off;
            let times = l.times;
            let account = l.account.as_str().to_string();
            let text = masks.words(l.text.as_str());
            let area = log_ink::area(l.source.as_str(), &text);
            ConRow {
                id: l.id,
                at: format!("{}:{:02}", hh_mm(t), t.rem_euclid(60)),
                source: l.source.as_str().to_string(),
                tone: kind_color(l),
                account_shown: masks.name(&account),
                account,
                marks: log_ink::marks(&text, area),
                area,
                text,
                bad: is_error(l),
                again: (times > 1).then(|| format!("×{times} → {}", hh_mm(l.last + off))),
            }
        })
        .collect();
    let list = &st.con_list;
    let same_view = cache.0.as_ref().is_some_and(|k| k.kind == key.kind && k.source == key.source && k.account == key.account && k.q == key.q);
    if same_view && !list.is_following_tail() {
        // Read further up: the line at the top stays at the top (lines come at the end, old ones go at the start).
        let top = list.logical_scroll_top();
        let top_id = cache.1.get(top.item_ix).map(|r| r.id);
        list.reset(rows.len());
        let ix = top_id.and_then(|id| rows.iter().position(|r| r.id == id)).unwrap_or(0);
        list.scroll_to(ListOffset { item_ix: ix, offset_in_item: top.offset_in_item });
    } else {
        list.reset(rows.len());
        list.set_follow_mode(FollowMode::Tail);
    }
    let rows = std::rc::Rc::new(rows);
    *cache = (Some(key), rows.clone());
    rows
}

/// Where `q` (folded, kit::folded) is found in `text`, compared folded as the search is, as byte ranges of `text`.
fn found(text: &str, q: &str) -> Vec<std::ops::Range<usize>> {
    let q: Vec<char> = q.chars().collect();
    if q.is_empty() {
        return Vec::new();
    }
    // Each character folded on its own, with where it starts and ends in `text`.
    let chars: Vec<(usize, usize, char)> = text.char_indices().map(|(i, ch)| (i, i + ch.len_utf8(), folded(&ch.to_string()).chars().next().unwrap_or(ch))).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + q.len() <= chars.len() {
        if chars[i..i + q.len()].iter().zip(&q).all(|(c, w)| c.2 == *w) {
            out.push(chars[i].0..chars[i + q.len() - 1].1);
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

/// One line as copied, including the severity and the last time a folded line came.
fn plain_line(l: &bk_base::reply::ConsoleLine, masks: &Masks) -> String {
    let off = crate::time::utc_offset_secs();
    let t = l.at + off;
    let last = l.last + off;
    let times = l.times;
    let acc = l.account.as_str();
    format!(
        "{}:{:02} {}[{}] {}{}{}",
        hh_mm(t),
        t.rem_euclid(60),
        match l.kind.as_str() { "error" => "[ERROR] ", "warn" => "[WARN] ", _ => "" },
        masks.words(l.source.as_str()),
        if acc.is_empty() { String::new() } else { format!("{}: ", masks.name(acc)) },
        masks.words(l.text.as_str()),
        if times > 1 { format!(" (×{times} → {}:{:02})", hh_mm(last), last.rem_euclid(60)) } else { String::new() }
    )
}

#[cfg(test)]
mod console_tests {
    use super::{Data, Masks, plain_line, version_in, visible_lines};
    use serde_json::json;

    #[test]
    fn version_in_a_sentence() {
        let t = "Bloxkeep 1.1.11 is ready to install: it installs when Bloxkeep restarts.";
        assert_eq!(version_in(t).map(|r| &t[r]), Some("1.1.11"));
        let t = "Đã tải Bloxkeep 1.1.12-alpha.3.";
        assert_eq!(version_in(t).map(|r| &t[r]), Some("1.1.12-alpha.3"));
        assert_eq!(version_in("Roblox window closed."), None);
        assert_eq!(version_in("Played 3 min"), None);
    }

    #[test]
    fn copy_respects_filters_and_masks_names_outside_the_selection() {
        let lines: Vec<bk_base::reply::ConsoleLine> = vec![
            json!({"kind":"launched", "source":"Games", "account":"HiddenName", "text":"opened"}),
            json!({"kind":"note", "source":"Rejoin", "text":"unrelated"}),
            json!({"kind":"error", "source":"Rejoin", "text":"HiddenName failed  [core/app/rejoin.rs:18]", "times":3, "at":1, "last":23}),
            json!({"kind":"error", "source":"Other", "text":"unrelated"}),
        ].into_iter().map(|line| serde_json::from_value(line).unwrap()).collect();
        let mut st = Data { con_kind: 1, con_source: Some("Rejoin".into()), ..Default::default() };
        let masks = Masks::new(&lines, true, "Account");
        let copied: Vec<_> = visible_lines(&st, &lines).map(|l| plain_line(l, &masks)).collect();
        assert_eq!(copied.len(), 1);
        assert!(copied[0].contains("[ERROR] [Rejoin] Account 1 failed  [core/app/rejoin.rs:18] (×3 → "));
        assert!(copied[0].ends_with(":23)"));
        st.con_account = Some("HiddenName".into());
        assert_eq!(visible_lines(&st, &lines).count(), 0);
        st.con_kind = 2;
        st.con_source = None;
        assert_eq!(visible_lines(&st, &lines).count(), 1);
    }
}

#[cfg(test)]
mod notice_tests {
    use super::notice_split;

    #[test]
    fn each_account_is_its_own_line() {
        let name = |n: &str| n == "Kaz1ned" || n == "loczutaku123";
        // As written now: the list starts on its own line.
        let (head, rest) = notice_split("2 accounts didn't open. \nKaz1ned: Roblox refused.\nloczutaku123: Signed out", name);
        assert_eq!(head, "2 accounts didn't open.");
        assert_eq!(rest, ["Kaz1ned: Roblox refused.", "loczutaku123: Signed out"]);
        // As kept before: the first account ran on after the sentence.
        let (head, rest) = notice_split("2 accounts didn't open. Kaz1ned: Roblox refused. Try again.\nloczutaku123: Signed out", name);
        assert_eq!(head, "2 accounts didn't open.");
        assert_eq!(rest, ["Kaz1ned: Roblox refused. Try again.", "loczutaku123: Signed out"]);
        // A sentence with a colon that isn't an account's name stays whole.
        let (head, rest) = notice_split("Roblox updated. Note: windows reopen", name);
        assert_eq!(head, "Roblox updated. Note: windows reopen");
        assert!(rest.is_empty());
        // In Vietnamese, and a one-line notice.
        let (head, rest) = notice_split("1 tài khoản không mở được. Kaz1ned: Roblox từ chối", name);
        assert_eq!((head, rest), ("1 tài khoản không mở được.", vec!["Kaz1ned: Roblox từ chối"]));
        assert_eq!(notice_split("Bloxkeep 1.1.13 is ready", name), ("Bloxkeep 1.1.13 is ready", vec![]));
    }
}
