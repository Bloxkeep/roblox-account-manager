// The account's own settings, inside Games (its header's switch), as Roblox's Settings page has them: its email and
// phone (verified or not), birthday and country to read; its About words, who may send it trades and the least a trade
// must be worth to change. Only what Roblox's published API docs (accountinformation, accountsettings) have; the rest
// of Roblox's Settings (privacy, security, parental controls) is on Roblox's own page, opened in the account's website
// window. All of it answers only that account's own sign-in, lent by the app; asked from here (roblox.rs).
use bk_base::cmd::Cmd;
use gpui_kit::component::WindowExt as _;
use gpui_kit::{prelude::*, *};
use crate::time::now_secs as now;
use crate::ask::reply;

use crate::{
    kit::*,
    pages::{
        accounts::{avatar, label},
        friends,
    },
    roblox::{self, AccountSettings, TRADE_PRIVACY, TRADE_VALUE},
    shell::Root,
    theme::*,
};

/// The page's parts, one shown at a time and picked on the left, as Bloxkeep's own Settings has its parts
/// (settings.rs): everything on one long page was too much.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Part {
    #[default]
    Account,
    Privacy,
    Places,
    Trades,
    More,
}

impl Part {
    const ALL: [Part; 5] = [Part::Account, Part::Privacy, Part::Places, Part::Trades, Part::More];
    fn title(self) -> &'static str {
        match self {
            Part::Account => "rs.account",
            Part::Privacy => "rs.privacy",
            Part::Places => "rs.places",
            Part::Trades => "rs.trades",
            Part::More => "rs.moreHead",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Part::Account => "user",
            Part::Privacy => "shield",
            Part::Places => "monitor",
            Part::Trades => "repeat",
            Part::More => "external",
        }
    }
}

#[derive(Default)]
pub struct Data {
    /// The part shown (kept when another account's settings are read).
    pub part: Part,
    /// The Roblox user these are of, the settings (None while they are read), and whether they are being read.
    of: i64,
    got: Option<Result<AccountSettings, String>>,
    reading: bool,
    /// A save on its way ("about", "trade", "value"), and what came of the last one (saved, or why not).
    saving: Option<&'static str>,
    said: Option<Result<(), String>>,
    /// The About words to put in the box (set when they come; the frame puts them in, as that needs the window).
    fill: Option<String>,
    /// Which voice-lock countdown is the live one (a new read stops the old), and whether one runs.
    ticks: u64,
    ticking: bool,
    /// Who sees it online and who may join it (Roblox's words and the choices it offers this account; each None when
    /// Roblox has no such setting for it), None while read.
    vis: Option<(Option<roblox::Choice>, Option<roblox::Choice>)>,
    /// Roblox didn't answer who sees the account (the Privacy card says so instead of "Reading" for good).
    /// Why the visibility read failed (Roblox's code, or the network's words), shown as it is.
    vis_failed: Option<String>,
    /// Who may chat with the account, party with it and see its inventory (roblox::MORE_PRIVACY), None while read.
    more: Option<Result<Vec<(String, roblox::Choice)>, String>>,
    /// The display name being changed, and the change on its way.
    naming: bool,
    name_busy: bool,
    /// Social links (None while read), whether they are being edited, and a save on its way.
    links: Option<Result<roblox::Links, String>>,
    links_edit: bool,
    links_busy: bool,
    /// Roblox's own look for the account and the looks offered; its language and the languages offered (code, name);
    /// the language list open, and when a click outside closed it.
    rtheme: Option<(String, Vec<String>)>,
    rlang: Option<(String, Vec<(String, String)>)>,
    lang_open: bool,
    lang_closed: Option<std::time::Instant>,
    /// Password change: the boxes open, a change on its way.
    pw_edit: bool,
    pw_busy: bool,
    /// Email change: the boxes open, a change on its way.
    mail_edit: bool,
    mail_busy: bool,
    /// 2-step ways on Roblox (mediaType, on), None while read; a change on its way; the way whose Turn off waits for a
    /// second click; a change waiting for the password to be typed (none kept in Bloxkeep): (mediaType, on); and the
    /// recovery codes Roblox gave when the authenticator was turned on, shown once.
    twostep: Option<Result<Vec<(i64, bool)>, String>>,
    ts_busy: bool,
    ts_arm: Option<i64>,
    ts_need: Option<(i64, bool)>,
    codes: Option<Vec<String>>,
    /// Account status, as Roblox's own page has it: nothing against it (Ok None), a ban or a warning, or the read
    /// failed. It was only behind the card's ⋮ menu, where a user never found it.
    held: Option<Result<Option<roblox::Held>, String>>,
    /// The account's violations (Roblox's Account status page lists them), None while read; every one shown or the
    /// first five.
    violations: Option<Result<Vec<roblox::Violation>, String>>,
    vio_all: bool,
    /// The appeal box open (its violation), as Roblox's own box.
    appeal: Option<Appeal>,
    /// Where the account is signed in (Roblox's Settings › Security › Where you're logged in), None while read; every
    /// one shown or the first ten (Roblox's page shows ten, then Show more); the places being logged out now.
    places: Option<Result<roblox::Places, String>>,
    places_all: bool,
    leaving: Vec<String>,
    /// The people the account has blocked (Roblox's Settings › Privacy › Blocked users), None while not asked; read
    /// while `reading_blocked`; the ones being unblocked now.
    blocked: Option<Result<Vec<roblox::Friend>, String>>,
    reading_blocked: bool,
    unblocking: Vec<i64>,
    /// Content maturity (Roblox's Settings › Privacy & content maturity), None while read; the level picked that needs
    /// what Bloxkeep can't do (an age check, a parent), said under the levels.
    maturity: Option<Result<Option<roblox::Maturity>, String>>,
    gated: Option<(String, String)>,
    /// The age group Roblox has for the account (Account info › Age group), and its account PIN: on, and unlocked for
    /// how long (Settings can't be changed while it is locked); an Unlock on its way and Roblox's word on the last.
    age: Option<roblox::Age>,
    pin: Option<roblox::Pin>,
    pin_at: Option<std::time::Instant>,
    unlocking: bool,
    pin_said: Option<String>,
}

/// An appeal being written: the violation, the kind sent (an appeal with a message, or a review of an item fixed
/// since, in Roblox's words), whether Roblox takes it now (None while asked; false: it wants an ID check first, done
/// on its page), and the send on its way or why it failed.
struct Appeal {
    of: roblox::Violation,
    ty: String,
    review: bool,
    ok: Option<bool>,
    busy: bool,
    error: Option<String>,
}

impl Data {
    /// The blocked list is read again next time (someone was blocked or unblocked elsewhere in the app).
    pub fn forget_blocked(&mut self) {
        if !self.reading_blocked {
            self.blocked = None;
        }
    }
}

pub fn want(r: &mut Root, link: &crate::link::Link, cx: &mut Context<Root>) {
    friends::want_sign(r, link, cx);
    let Some((_, user, _)) = friends::signed(r) else { return };
    if r.rset.of != user {
        r.rset = Data { of: user, part: r.rset.part, ..Default::default() };
    }
    // (BLOXKEEP_SHOT_RSET=privacy|places|trades|more: a hidden shot of that part, picked once.)
    #[cfg(feature = "shot")]
    {
        static PICKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !PICKED.swap(true, std::sync::atomic::Ordering::Relaxed)
            && let Some(p) = std::env::var("BLOXKEEP_SHOT_RSET").ok().and_then(|k| Part::ALL.into_iter().find(|p| p.title().ends_with(&k) || (k == "more" && *p == Part::More)))
        {
            r.rset.part = p;
        }
    }
    if r.rset.got.is_none() && !r.rset.reading {
        load(r, cx);
    }
    if r.rset.blocked.is_none() && !r.rset.reading_blocked {
        load_blocked(r, cx);
    }
    // A voice lock's countdown, again on coming back.
    let until = r.rset.got.as_ref().and_then(|g| g.as_ref().ok()).and_then(|s| s.voice.as_ref()).filter(|v| v.banned).and_then(|v| v.until);
    if let (Some(until), false) = (until, r.rset.ticking) {
        tick_voice(r, user, until, cx);
    }
}

fn load(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    r.rset.reading = true;
    let c3 = cookie.clone();
    let held = crate::requests::held(c3);
    reply(held, cx, move |r, got, cx| {
        if r.rset.of == user {
            r.rset.held = Some(got);
            cx.notify();
        }
    });
    load_violations(r, cx);
    let c4 = cookie.clone();
    let places = roblox::run(move || roblox::sessions(&c4).map(roblox::places));
    reply(places, cx, move |r, got, cx| {
        if r.rset.of == user {
            r.rset.places = Some(got);
            cx.notify();
        }
    });
    let c5 = cookie.clone();
    let more = roblox::run(move || (roblox::maturity(&c5), roblox::age(&c5), roblox::pin(&c5)));
    crate::ask::answer(more, cx, move |r, got, cx| {
        let Ok((maturity, age, pin)) = got else { return };
        if r.rset.of == user {
            r.rset.maturity = Some(maturity);
            r.rset.age = age.ok();
            r.rset.pin = pin.ok();
            r.rset.pin_at = Some(std::time::Instant::now());
            cx.notify();
        }
    });
    let c7 = cookie.clone();
    let rx = roblox::run(move || ((roblox::links(&c7), roblox::roblox_theme(&c7, user)), (roblox::roblox_language(&c7), roblox::two_step(&c7, user))));
    crate::ask::answer(rx, cx, move |r, got, cx| {
        let Ok(((links, theme), (lang, twostep))) = got else { return };
        if r.rset.of == user {
            r.rset.twostep = Some(twostep);
            r.rset.links = Some(links);
            r.rset.rtheme = theme.ok();
            r.rset.rlang = lang.ok();
            cx.notify();
        }
    });
    let c6 = cookie.clone();
    let rx = roblox::run(move || roblox::privacy_more(&c6));
    reply(rx, cx, move |r, got, cx| {
        if r.rset.of == user {
            r.rset.more = Some(got);
            cx.notify();
        }
    });
    let c2 = cookie.clone();
    let vis = crate::requests::visibility(c2);
    reply(vis, cx, move |r, got, cx| {
        if r.rset.of == user {
            match got {
                Ok(v) => r.rset.vis = Some(v),
                Err(e) => r.rset.vis_failed = Some(if e.is_empty() { "no answer".into() } else { e }),
            }
            cx.notify();
        }
    });
    let rx = crate::requests::account_settings(cookie);
    reply(rx, cx, move |r, got, cx| {
        if r.rset.of == user {
            r.rset.fill = Some(got.as_ref().ok().and_then(|s| s.about.clone()).unwrap_or_default());
            let until = got.as_ref().ok().and_then(|s| s.voice.as_ref()).filter(|v| v.banned).and_then(|v| v.until);
            r.rset.got = Some(got);
            r.rset.reading = false;
            if let Some(until) = until {
                tick_voice(r, user, until, cx);
            }
            cx.notify();
        }
    });
}

/// A voice lock's countdown, redrawn every 20 s while these settings are shown; at its end Roblox is asked again.
/// The people the account has blocked.
fn load_blocked(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    r.rset.reading_blocked = true;
    let rx = crate::requests::blocked(cookie);
    reply(rx, cx, move |r, got, cx| {
        if r.rset.of == user {
            r.rset.reading_blocked = false;
            r.rset.blocked = Some(got);
            cx.notify();
        }
    });
}

/// Unblocks one of them, after the question Roblox's own list asks.
fn unblock(r: &mut Root, who: i64, name: String, window: &mut Window, cx: &mut Context<Root>) {
    if r.rset.unblocking.contains(&who) {
        return;
    }
    let title = r.i18n.tv("blk.unTitle", &[("name", &name)]);
    let (text, ok) = (r.tr("blk.unText"), r.tr("blk.unblock"));
    r.confirm(title, text, ok, false, None, window, cx, move |r, cx| {
        let Some((_, user, cookie)) = friends::signed(r) else { return };
        r.rset.unblocking.push(who);
        cx.notify();
        let rx = crate::requests::set_blocked(cookie, who, false);
        reply(rx, cx, move |r, got, cx| {
            if r.rset.of != user {
                return;
            }
            r.rset.unblocking.retain(|u| *u != who);
            match got {
                Ok(()) => {
                    if let Some(Ok(l)) = r.rset.blocked.as_mut() {
                        l.retain(|f| f.id != who);
                    }
                    r.toast = Some((r.tr("blk.undone"), "ok".into()));
                }
                Err(why) => r.toast = Some((r.i18n.tv("blk.failed", &[("why", crate::net::why_words(&r.i18n, &why).as_str())]), "bad".into())),
            }
            cx.notify();
        });
    });
}

/// The blocked people as Roblox's Settings › Privacy lists them: each face, name and @name, with Unblock.
fn blocked_card(root: &Root, cx: &mut Context<Root>) -> Div {
    let rs = &root.rset;
    let note = |text: String| div().px(px(20.)).py(px(18.)).text_size(px(T_M)).text_color(c(MUTED)).child(text);
    let card = surface().overflow_hidden().flex().flex_col();
    let list = match &rs.blocked {
        None => return card.child(note(root.tr("vis.reading"))),
        Some(Err(why)) => return card.child(note(root.i18n.tv("blk.listFailed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]))),
        Some(Ok(l)) if l.is_empty() => return card.child(note(root.tr("blk.none"))),
        Some(Ok(l)) => l,
    };
    let rows: Vec<AnyElement> = list
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let pic = (!f.face.is_empty()).then(|| crate::images::pic(&f.face, cx)).flatten();
            let shown = if f.display.is_empty() { f.name.clone() } else { f.display.clone() };
            let (who, name) = (f.id, shown.clone());
            div()
                .min_h(px(60.))
                .px(px(20.))
                .py(px(10.))
                .flex()
                .items_center()
                .gap(px(12.))
                .when(i > 0, |d| d.border_t_1().border_color(c(LINE)))
                .child(face(&shown, pic, 40.))
                .child(title(shown, (!f.name.is_empty()).then(|| format!("@{}", f.name))))
                .child(at_end(Button::new(("blk-un", i), root.tr("blk.unblock")).small().quiet().disabled(rs.unblocking.contains(&who)).on_click(cx.listener(move |r, _, window, cx| unblock(r, who, name.clone(), window, cx)))))
                .into_any_element()
        })
        .collect();
    card.children(rows)
}

fn tick_voice(r: &mut Root, user: i64, until: i64, cx: &mut Context<Root>) {
    r.rset.ticks += 1;
    r.rset.ticking = true;
    let run = r.rset.ticks;
    cx.spawn(async move |this, cx| loop {
        cx.background_executor().timer(std::time::Duration::from_secs(20)).await;
        let on = this
            .update(cx, |r, cx| {
                // (Only while it is shown: back on it, want() starts it again.)
                let shown = r.page == crate::pages::Page::Games && r.games.view == crate::pages::games::View::Settings;
                if r.rset.of != user || r.rset.ticks != run || r.rset.got.is_none() || !shown {
                    if r.rset.ticks == run {
                        r.rset.ticking = false;
                    }
                    return false;
                }
                if now() >= until {
                    again(r, cx);
                    return false;
                }
                cx.notify();
                true
            })
            .unwrap_or(false);
        if !on {
            break;
        }
    })
    .detach();
}

/// What's left of a lock, the two largest parts ("2 d 4 h", "3 h 12 m", "5 m").
fn left(root: &Root, secs: i64) -> String {
    let m = (secs.max(60) + 59) / 60;
    let (d, h, m) = (m / 1440, m / 60 % 24, m % 60);
    let key = if d > 0 { "rs.leftDH" } else if h > 0 { "rs.leftHM" } else { "rs.leftM" };
    root.i18n.tv(key, &[("d", &d.to_string()), ("h", &h.to_string()), ("m", &m.to_string())])
}

/// The frame puts the About words in their box.
pub fn settle(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    if let Some(words) = r.rset.fill.take() {
        r.rset_about.update(cx, |s, cx| s.set_value(words, window, cx));
    }
    // (BLOXKEEP_SHOT_APPEAL=1: a hidden shot of the appeal box, opened once for the first violation open to it.)
    #[cfg(feature = "shot")]
    if std::env::var("BLOXKEEP_SHOT_APPEAL").is_ok() {
        static OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let first = r.rset.violations.as_ref().and_then(|l| l.as_ref().ok()).and_then(|l| l.iter().find(|v| v.appeal.is_some()).cloned());
        if let Some(v) = first.filter(|_| !OPENED.swap(true, std::sync::atomic::Ordering::Relaxed)) {
            start_appeal(r, v, false, window, cx);
        }
    }
}

fn again(r: &mut Root, cx: &mut Context<Root>) {
    if r.rset.reading {
        return;
    }
    r.rset.got = None;
    r.rset.said = None;
    r.rset.places = None;
    load(r, cx);
    cx.notify();
}

/// Logs the account out of these places (Roblox's Log out, one after another), after asking: `title` and `text` say
/// which. Each gone one leaves the list; one Roblox refused stays, and why is said.
fn log_out(r: &mut Root, tokens: Vec<String>, title: String, text: String, window: &mut Window, cx: &mut Context<Root>) {
    if tokens.is_empty() || !r.rset.leaving.is_empty() {
        return;
    }
    r.confirm(title, text, r.tr("rs.logOut"), true, None, window, cx, move |r, cx| {
        let Some((_, user, cookie)) = friends::signed(r) else { return };
        r.rset.leaving = tokens.clone();
        cx.notify();
        let list = tokens.clone();
        let rx = roblox::run(move || list.into_iter().map(|t| { let done = roblox::log_out_session(&cookie, &t); (t, done) }).collect::<Vec<_>>());
        cx.spawn(async move |this, cx| {
            let Ok(done) = rx.await else { return };
            let _ = this.update(cx, |r, cx| {
                if r.rset.of != user {
                    return;
                }
                r.rset.leaving.clear();
                let gone: Vec<&String> = done.iter().filter(|(_, d)| d.is_ok()).map(|(t, _)| t).collect();
                if let Some(Ok(p)) = r.rset.places.as_mut() {
                    p.known.retain(|s| !gone.contains(&&s.token));
                    p.unknown.retain(|s| !gone.contains(&&s.token));
                }
                let failed = done.iter().filter_map(|(_, d)| d.as_ref().err()).count();
                r.toast = Some(match done.iter().find_map(|(_, d)| d.as_ref().err()) {
                    None => (r.i18n.tn("rs.loggedOut", gone.len() as i64, &[]), "ok".into()),
                    Some(why) => (
                        r.i18n.tv("rs.logOutFailed", &[("n", &failed.to_string()), ("why", crate::net::why_words(&r.i18n, why).as_str())]),
                        "bad".into(),
                    ),
                });
                cx.notify();
            });
        })
        .detach();
    });
}

/// A place's device in words, as Roblox's page names it (getDeviceDetails): the Roblox app or Studio on a system, a
/// browser on a system, or an unknown device.
fn device(root: &Root, s: &roblox::Session) -> String {
    let on = |what: String| if s.os.is_empty() { what } else { format!("{what}, {}", s.os) };
    match s.kind.as_str() {
        "App" => on(root.tr("rs.robloxApp")),
        "Studio" => on("Roblox Studio".into()),
        "Browser" => on(if s.app.is_empty() { root.tr("rs.browser") } else { s.app.clone() }),
        _ if !s.os.is_empty() => on(root.tr("rs.robloxApp")),
        _ => root.tr("rs.unknownDevice"),
    }
}

/// The mark beside a place: a console, a browser, the Roblox app, or a PC.
fn device_mark(s: &roblox::Session) -> &'static str {
    let os = s.os.to_ascii_lowercase();
    if os.contains("xbox") || os.contains("playstation") {
        "gamepad"
    } else if s.kind == "Browser" {
        "globe"
    } else if s.kind == "App" {
        "roblox"
    } else {
        "monitor"
    }
}

/// Where, roughly (Roblox's city, region, country), or that Roblox doesn't know.
fn place(root: &Root, s: &roblox::Session) -> String {
    // (Roblox gives a city and its province even when they share a name: "Da Nang, Da Nang, Vietnam".)
    let mut parts: Vec<&str> = s.place.iter().map(String::as_str).collect();
    parts.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    if parts.is_empty() { root.tr("rs.unknownPlace") } else { parts.join(", ") }
}

/// The About words in the box, saved; the box then holds them as Roblox kept them.
fn save_about(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    if r.rset.saving.is_some() {
        return;
    }
    let words = r.rset_about.read(cx).value().to_string();
    r.rset.saving = Some("about");
    r.rset.said = None;
    let rx = crate::requests::set_about(cookie, words);
    reply(rx, cx, move |r, done, cx| {
        if r.rset.of != user {
            return;
        }
        r.rset.saving = None;
        match done {
            Ok(kept) => {
                if let Some(Ok(s)) = r.rset.got.as_mut() {
                    s.about = Some(kept.clone());
                }
                r.rset.fill = Some(kept);
                r.rset.said = Some(Ok(()));
            }
            Err(why) => r.rset.said = Some(Err(why)),
        }
        cx.notify();
    });
}

/// Who may trade (`privacy`) or the least a trade must be worth, set to Roblox's `name` for it: shown at once, put
/// back as it was when Roblox refuses.
fn set_trade(r: &mut Root, privacy: bool, name: String, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let list: &[(&str, i64)] = if privacy { &TRADE_PRIVACY } else { &TRADE_VALUE };
    let Some(n) = list.iter().find(|(k, _)| *k == name).map(|(_, n)| *n) else { return };
    let Some(Ok(s)) = r.rset.got.as_mut() else { return };
    if r.rset.saving.is_some() {
        return;
    }
    let slot = if privacy { &mut s.trade_privacy } else { &mut s.trade_value };
    let before = std::mem::replace(slot, Some(name));
    r.rset.saving = Some(if privacy { "trade" } else { "value" });
    r.rset.said = None;
    let rx = roblox::run(move || if privacy { roblox::set_trade_privacy(&cookie, n) } else { roblox::set_trade_value(&cookie, n) });
    reply(rx, cx, move |r, done, cx| {
        if r.rset.of != user {
            return;
        }
        r.rset.saving = None;
        if let Err(why) = done {
            if let Some(Ok(s)) = r.rset.got.as_mut() {
                *(if privacy { &mut s.trade_privacy } else { &mut s.trade_value }) = before;
            }
            r.rset.said = Some(Err(why));
        } else {
            r.rset.said = Some(Ok(()));
        }
        cx.notify();
    });
}

/// Who sees it online (`online`) or may join it, set to Roblox's `v`: shown at once, put back when Roblox refuses.
fn set_vis(r: &mut Root, online: bool, v: String, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    if r.rset.saving.is_some() {
        return;
    }
    let Some(now) = r.rset.vis.as_mut() else { return };
    let Some(slot) = (if online { now.0.as_mut() } else { now.1.as_mut() }) else { return };
    let before = std::mem::replace(&mut slot.now, v.clone());
    r.rset.saving = Some(if online { "online" } else { "join" });
    r.rset.said = None;
    let rx = roblox::run(move || if online { roblox::set_visibility(&cookie, Some(&v), None) } else { roblox::set_visibility(&cookie, None, Some(&v)) });
    reply(rx, cx, move |r, done, cx| {
        if r.rset.of != user {
            return;
        }
        r.rset.saving = None;
        if let Err(why) = done {
            if let Some(slot) = r.rset.vis.as_mut().and_then(|now| if online { now.0.as_mut() } else { now.1.as_mut() }) {
                slot.now = before;
            }
            r.toast = Some((r.i18n.tv("rs.failed", &[("why", if why.is_empty() { "Roblox" } else { &why })]), "bad".into()));
        }
        cx.notify();
    });
}

/// One of the MORE_PRIVACY settings set to Roblox's `v`: shown at once, put back when Roblox refuses.
fn set_more(r: &mut Root, key: String, v: String, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    if r.rset.saving.is_some() {
        return;
    }
    let Some(Ok(list)) = r.rset.more.as_mut() else { return };
    let Some((_, slot)) = list.iter_mut().find(|(k, _)| *k == key) else { return };
    let before = std::mem::replace(&mut slot.now, v.clone());
    r.rset.saving = Some("privacy");
    let k2 = key.clone();
    let rx = roblox::run(move || roblox::set_privacy(&cookie, &k2, &v));
    reply(rx, cx, move |r, done, cx| {
        if r.rset.of != user {
            return;
        }
        r.rset.saving = None;
        if let Err(why) = done {
            if let Some(Ok(list)) = r.rset.more.as_mut() {
                if let Some((_, slot)) = list.iter_mut().find(|(k, _)| *k == key) {
                    slot.now = before;
                }
            }
            r.toast = Some((r.i18n.tv("rs.failed", &[("why", if why.is_empty() { "Roblox" } else { &why })]), "bad".into()));
        }
        cx.notify();
    });
}

/// The account's password: the one typed in the box, else the one kept in Bloxkeep (neither: empty, and Roblox says so).
fn with_password(r: &mut Root, then: impl FnOnce(&mut Root, String, &mut Context<Root>) + 'static, cx: &mut Context<Root>) {
    let typed = r.rs_pw_now.read(cx).value().to_string();
    let Some((id, _, _)) = friends::signed(r) else { return };
    let kept = r.accounts().iter().any(|a| a.id == id && a.has_password);
    match r.link.clone() {
        Some(link) if typed.is_empty() && kept => {
            let rx = link.typed::<String>(Cmd::Reveal { field: "password".into(), id });
            cx.spawn(async move |this, cx| {
                let pw = rx.await.ok().and_then(Result::ok).unwrap_or_default();
                let _ = this.update(cx, |r, cx| then(r, pw, cx));
            })
            .detach();
        }
        _ => then(r, typed, cx),
    }
}

/// Bloxkeep's record of the account given a new password or authenticator key (its group and note kept as they are).
fn keep_secret(r: &mut Root, password: Option<String>, key: Option<String>) {
    let Some((id, _, _)) = friends::signed(r) else { return };
    let Some(a) = r.accounts().iter().find(|a| a.id == id).cloned() else { return };
    r.send(Cmd::UpdateAccount { id, authenticator: key, cookie: None, alias: None, group: a.group, note: a.note, password });
}

fn said_err(r: &mut Root, why: String) {
    r.toast = Some((r.i18n.tv("rs.failed", &[("why", if why.is_empty() { "Roblox" } else { &why })]), "bad".into()));
}

/// The password typed changed on Roblox, then kept in Bloxkeep (the next sign-in uses the new one).
fn save_password(r: &mut Root, cx: &mut Context<Root>) {
    let new = r.rs_pw_new.read(cx).value().to_string();
    if new.is_empty() || r.rset.pw_busy {
        return;
    }
    r.rset.pw_busy = true;
    cx.notify();
    with_password(
        r,
        move |r, now, cx| {
            let Some((_, user, cookie)) = friends::signed(r) else { return };
            let n2 = new.clone();
            let rx = roblox::run(move || roblox::change_password(&cookie, &now, &n2));
            reply(rx, cx, move |r, done, cx| {
                r.rset.pw_busy = false;
                if r.rset.of != user {
                    return;
                }
                match done {
                    Ok(()) => {
                        keep_secret(r, Some(new), None);
                        r.rset.pw_edit = false;
                        r.toast = Some((r.tr("rs.pwDone"), "ok".into()));
                    }
                    Err(why) => said_err(r, why),
                }
                cx.notify();
            });
        },
        cx,
    );
}

/// The address typed made the account's email on Roblox (with the password typed, else the one kept in Bloxkeep); it
/// shows as not verified until the link Roblox sends there is opened.
fn save_email(r: &mut Root, cx: &mut Context<Root>) {
    let new = r.rs_mail_new.read(cx).value().trim().to_string();
    if new.is_empty() || r.rset.mail_busy {
        return;
    }
    r.rset.mail_busy = true;
    cx.notify();
    with_password(
        r,
        move |r, now, cx| {
            let Some((_, user, cookie)) = friends::signed(r) else { return };
            let n2 = new.clone();
            let rx = roblox::run(move || roblox::change_email(&cookie, &now, &n2));
            reply(rx, cx, move |r, done, cx| {
                r.rset.mail_busy = false;
                if r.rset.of != user {
                    return;
                }
                match done {
                    Ok(()) => {
                        if let Some(Ok(s)) = r.rset.got.as_mut() {
                            s.email = Some((new, false));
                        }
                        r.rset.mail_edit = false;
                        r.toast = Some((r.tr("rs.mailDone"), "ok".into()));
                    }
                    Err(why) => said_err(r, why),
                }
                cx.notify();
            });
        },
        cx,
    );
}

/// A 2-step change with the account's password: the authenticator turned on (Roblox's key read by the app for its code
/// now, then kept in Bloxkeep so the codes fill in at sign-in; the recovery codes shown once), or a way turned off,
/// or email turned on.
fn two_step_move(r: &mut Root, kind: i64, on: bool, cx: &mut Context<Root>) {
    if r.rset.ts_busy {
        return;
    }
    let Some((id, _, _)) = friends::signed(r) else { return };
    let kept = r.accounts().iter().any(|a| a.id == id && a.has_password);
    if !kept && r.rs_pw_now.read(cx).value().is_empty() {
        r.rset.ts_need = Some((kind, on));
        r.rset.ts_arm = None;
        cx.notify();
        return;
    }
    r.rset.ts_busy = true;
    r.rset.ts_arm = None;
    cx.notify();
    with_password(
        r,
        move |r, pw, cx| {
            let Some((_, user, cookie)) = friends::signed(r) else { return };
            let link = r.link.clone();
            cx.spawn(async move |this, cx| {
                let got: Result<(Option<String>, Vec<String>), String> = if kind == 2 && on {
                    let (c, p) = (cookie.clone(), pw.clone());
                    match roblox::run(move || roblox::authenticator_start(&c, user, &p)).await {
                        Ok(Ok((token, key))) => {
                            let code = match &link {
                                Some(l) => l.typed::<bk_base::reply::TotpNow>(Cmd::TotpCheck { key: key.clone() }).await.ok().and_then(Result::ok).and_then(|v| v.code),
                                None => None,
                            };
                            match code {
                                Some(code) => {
                                    let (c, p) = (cookie.clone(), pw.clone());
                                    match roblox::run(move || roblox::authenticator_finish(&c, user, &token, &code, &p)).await {
                                        Ok(r) => r.map(|codes| (Some(key), codes)),
                                        Err(_) => Err("Roblox".into()),
                                    }
                                }
                                None => Err("Roblox".into()),
                            }
                        }
                        Ok(Err(e)) => Err(e),
                        Err(_) => Err("Roblox".into()),
                    }
                } else {
                    match roblox::run(move || roblox::two_step_set(&cookie, user, kind, on, &pw)).await {
                        Ok(r) => r.map(|_| (None, Vec::new())),
                        Err(_) => Err("Roblox".into()),
                    }
                };
                let _ = this.update(cx, |r, cx| two_step_done(r, user, kind, on, got, cx));
            })
            .detach();
        },
        cx,
    );
}

fn two_step_done(r: &mut Root, user: i64, kind: i64, on: bool, got: Result<(Option<String>, Vec<String>), String>, cx: &mut Context<Root>) {
    r.rset.ts_busy = false;
    if r.rset.of != user {
        return;
    }
    match got {
        Ok((key, codes)) => {
            if let Some(Ok(list)) = r.rset.twostep.as_mut() {
                match list.iter_mut().find(|m| m.0 == kind) {
                    Some(m) => m.1 = on,
                    None => list.push((kind, on)),
                }
            }
            // The key Roblox gave kept with the account (turned off: the kept one taken away).
            match key {
                Some(k) => keep_secret(r, None, Some(k)),
                None if kind == 2 && !on => keep_secret(r, None, Some(String::new())),
                None => {}
            }
            if !codes.is_empty() {
                r.rset.codes = Some(codes);
            }
            r.rset.ts_need = None;
            r.toast = Some((r.tr(if on { "rs.tsOnDone" } else { "rs.tsOffDone" }), "ok".into()));
        }
        Err(why) => said_err(r, why),
    }
    cx.notify();
}

/// The social links typed sent to Roblox (each box as it is: an empty one takes that link off).
fn save_links(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let Some(Ok(old)) = r.rset.links.clone() else { return };
    if r.rset.links_busy {
        return;
    }
    let v = |i: usize| r.rs_links[i].read(cx).value().trim().to_string();
    let mut new = old;
    (new.facebook, new.twitter, new.youtube, new.twitch) = (v(0), v(1), v(2), v(3));
    r.rset.links_busy = true;
    cx.notify();
    let n2 = new.clone();
    let rx = roblox::run(move || roblox::set_links(&cookie, &n2));
    reply(rx, cx, move |r, done, cx| {
        if r.rset.of != user {
            return;
        }
        r.rset.links_busy = false;
        match done {
            Ok(()) => {
                r.rset.links = Some(Ok(new));
                r.rset.links_edit = false;
                r.toast = Some((r.tr("rs.linksDone"), "ok".into()));
            }
            Err(why) => r.toast = Some((r.i18n.tv("rs.failed", &[("why", if why.is_empty() { "Roblox" } else { &why })]), "bad".into())),
        }
        cx.notify();
    });
}

/// Roblox's own look set to `kind`: shown at once, put back when Roblox refuses.
fn set_rtheme(r: &mut Root, kind: String, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let Some((now, _)) = r.rset.rtheme.as_mut() else { return };
    if *now == kind || r.rset.saving.is_some() {
        return;
    }
    let before = std::mem::replace(now, kind.clone());
    r.rset.saving = Some("rtheme");
    let rx = roblox::run(move || roblox::set_roblox_theme(&cookie, user, &kind));
    reply(rx, cx, move |r, done, cx| {
        if r.rset.of != user {
            return;
        }
        r.rset.saving = None;
        if let Err(why) = done {
            if let Some((now, _)) = r.rset.rtheme.as_mut() {
                *now = before;
            }
            r.toast = Some((r.i18n.tv("rs.failed", &[("why", if why.is_empty() { "Roblox" } else { &why })]), "bad".into()));
        }
        cx.notify();
    });
}

/// Roblox's language for the account set to `code`, the same way.
fn set_rlang(r: &mut Root, code: String, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    r.rset.lang_open = false;
    let Some((now, _)) = r.rset.rlang.as_mut() else { return };
    if *now == code || r.rset.saving.is_some() {
        cx.notify();
        return;
    }
    let before = std::mem::replace(now, code.clone());
    r.rset.saving = Some("rlang");
    cx.notify();
    let rx = roblox::run(move || roblox::set_roblox_language(&cookie, &code));
    reply(rx, cx, move |r, done, cx| {
        if r.rset.of != user {
            return;
        }
        r.rset.saving = None;
        if let Err(why) = done {
            if let Some((now, _)) = r.rset.rlang.as_mut() {
                *now = before;
            }
            r.toast = Some((r.i18n.tv("rs.failed", &[("why", if why.is_empty() { "Roblox" } else { &why })]), "bad".into()));
        }
        cx.notify();
    });
}

/// The display name typed sent to Roblox, which checks it (and how long since the last change) itself.
fn save_name(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let name = r.rs_name.read(cx).value().trim().to_string();
    if name.is_empty() || r.rset.name_busy {
        return;
    }
    r.rset.name_busy = true;
    cx.notify();
    let rx = roblox::run(move || roblox::set_display_name(&cookie, user, &name));
    reply(rx, cx, move |r, done, cx| {
        if r.rset.of != user {
            return;
        }
        r.rset.name_busy = false;
        match done {
            Ok(()) => {
                r.rset.naming = false;
                r.toast = Some((r.tr("rs.nameDone"), "ok".into()));
            }
            Err(why) => r.toast = Some((r.i18n.tv("rs.failed", &[("why", if why.is_empty() { "Roblox" } else { &why })]), "bad".into())),
        }
        cx.notify();
    });
}

/// Who may chat with the account, party with it and see its inventory: each with the choices Roblox offers it.
fn more_card(root: &Root, busy: bool, cx: &mut Context<Root>) -> Div {
    let note = |text: String| div().px(px(20.)).py(px(18.)).text_size(px(T_M)).text_color(c(MUTED)).child(text);
    let card = surface().overflow_hidden().flex().flex_col();
    let list = match &root.rset.more {
        None => return card.child(note(root.tr("vis.reading"))),
        Some(Err(why)) => return card.child(note(root.i18n.tv("rs.visFailed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]))),
        Some(Ok(l)) if l.is_empty() => return card.child(note(root.tr("rs.visNone"))),
        Some(Ok(l)) => l,
    };
    card.children(list.iter().filter(|(_, ch)| !ch.options.is_empty()).enumerate().map(|(i, (key, ch))| {
        let this = cx.entity().downgrade();
        let k = key.clone();
        let seg = choices(("rs-more", i), &ch.now, ch.options.iter().map(|v| (v.clone(), vis_word(root, v))).collect(), move |v, cx| {
            if busy {
                return;
            }
            let k = k.clone();
            let _ = this.update(cx, |r, cx| set_more(r, k, v, cx));
        });
        // (The marks the privacy box of several accounts has: pages/visibility.rs.)
        let mark = match key.as_str() {
            "whoCanChatWithMe" => ("message", ONLINE),
            "whoCanOneOnOnePartyWithMe" => ("userPlus", FACE),
            "whoCanGroupPartyWithMe" => ("users", FACE),
            "whoCanSeeMyInventory" => ("backpack", WARN),
            _ => ("link", TEXT_2),
        };
        choice_row(i, mark, root.tr(&format!("rs.p.{key}")), None, seg)
    }))
}

/// Content maturity set to Roblox's `level`: shown at once, put back when Roblox refuses. A level that needs an age
/// check or a parent first isn't sent: what it needs is said under the levels, with Roblox's own page.
fn set_maturity(r: &mut Root, level: String, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    if r.rset.saving.is_some() {
        return;
    }
    let Some(Ok(Some(m))) = r.rset.maturity.as_mut() else { return };
    if let Some(need) = m.options.iter().find(|(v, _)| *v == level).and_then(|(_, need)| need.clone()) {
        r.rset.gated = Some((level, need));
        cx.notify();
        return;
    }
    r.rset.gated = None;
    let before = std::mem::replace(&mut m.now, level.clone());
    r.rset.saving = Some("maturity");
    let rx = crate::requests::set_maturity(cookie, level);
    reply(rx, cx, move |r, done, cx| {
        if r.rset.of != user {
            return;
        }
        r.rset.saving = None;
        if let Err(why) = done {
            if let Some(Ok(Some(m))) = r.rset.maturity.as_mut() {
                m.now = before;
            }
            r.toast = Some((r.i18n.tv("rs.failed", &[("why", if why.is_empty() { "Roblox" } else { &why })]), "bad".into()));
        }
        cx.notify();
    });
}

/// The settings unlocked with the PIN typed (Roblox's "Account PIN Required" › Unlock).
pub fn unlock_pin(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let pin: String = r.rs_pin.read(cx).value().trim().to_string();
    if r.rset.unlocking || pin.is_empty() {
        return;
    }
    r.rset.unlocking = true;
    r.rset.pin_said = None;
    r.rs_pin.update(cx, |s, cx| s.set_value("", window, cx));
    let rx = crate::requests::unlock_pin(cookie, pin);
    reply(rx, cx, move |r, done, cx| {
        if r.rset.of != user {
            return;
        }
        r.rset.unlocking = false;
        match done {
            Ok(p) => {
                r.rset.pin = Some(p);
                r.rset.pin_at = Some(std::time::Instant::now());
            }
            Err(why) => r.rset.pin_said = Some(if why.contains("403") || why.to_lowercase().contains("incorrect") { r.tr("rs.pinWrong") } else { r.i18n.tv("rs.failed", &[("why", if why.is_empty() { "Roblox" } else { &why })]) }),
        }
        cx.notify();
    });
}

/// Locked again before the unlock runs out (Roblox's padlock).
fn lock_pin(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let rx = crate::requests::lock_pin(cookie);
    reply(rx, cx, move |r, done, cx| {
        if r.rset.of == user && done.is_ok() {
            r.rset.pin = Some(roblox::Pin { on: true, left: None });
            cx.notify();
        }
    });
}

/// The seconds the PIN's unlock still lasts now (None locked or off).
fn pin_left(rs: &Data) -> Option<i64> {
    let p = rs.pin.filter(|p| p.on)?;
    let gone = rs.pin_at.map_or(0, |t| t.elapsed().as_secs() as i64);
    p.left.map(|l| l - gone).filter(|l| *l > 0)
}

/// A name (14 px, medium) and what it is under it in muted, as Settings' rows have them.
fn title(text: String, sub: Option<String>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(div().text_size(px(T_L)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).child(text))
        .when_some(sub, |d, s| d.child(div().text_size(px(T_M)).line_height(px(18.)).text_color(c(MUTED)).child(s)))
}

/// A quiet button at the end of a row, its words (not its unseen edge) in line with the values over and under it.
fn at_end(button: impl IntoElement) -> Div {
    div().flex_none().mr(px(-10.)).child(button)
}

/// A setting picked from a few choices: its mark, what it is with what the one picked means under it, and the choices at
/// the right of the same line, or under the words where the room is too narrow for both.
fn choice_row(i: usize, (mark, tone): (&str, u32), what: String, means: Option<String>, choices: impl IntoElement) -> Div {
    div()
        .px(px(20.))
        .py(px(14.))
        .when(i > 0, |d| d.border_t_1().border_color(c(LINE)))
        .flex()
        .gap(px(14.))
        .child(super::release_notes::tile(mark, tone, 36.))
        .child(div().flex_1().min_w_0().min_h(px(36.)).flex().flex_wrap().items_center().gap_x(px(20.)).gap_y(px(10.)).child(title(what, means).min_w(px(175.))).child(choices))
}

/// The choices of a [`choice_row`]: kit's Segmented, going to another line where they don't fit on one.
fn choices(id: impl Into<ElementId>, now: &str, items: Vec<(String, String)>, pick: impl Fn(String, &mut App) + 'static) -> Stateful<Div> {
    let id = id.into();
    let pick = std::rc::Rc::new(pick);
    div()
        .id(id.clone())
        .relative()
        .max_w_full()
        .flex()
        .flex_wrap()
        .gap(px(2.))
        .p(px(3.))
        .rounded(px(R_M))
        .bg(c(INSET))
        .border_1()
        .border_color(c(LINE))
        .child(flow_from(id))
        .children(items.into_iter().enumerate().map(|(i, (value, label))| {
            let pick = pick.clone();
            segment(i, value == now).h(px(H_L - 8.)).px(px(12.)).child(label).on_click(move |_, _, cx| pick(value.clone(), cx))
        }))
        .child(flow_to())
}

/// A row of the account card: its mark, what, and its value (words, or a state word), a hairline above all but the first.
fn row(i: usize, mark: &str, what: String, value: AnyElement) -> Div {
    // At least a line's height, taller when its value is (2-step's two ways, a box being edited, recovery codes).
    div()
        .min_h(px(54.))
        .py(px(9.))
        .px(px(20.))
        .flex()
        .items_center()
        .gap(px(14.))
        .text_size(px(T_L))
        .when(i > 0, |d| d.border_t_1().border_color(c(LINE)))
        .child(super::release_notes::tile(mark, TEXT_2, 32.))
        .child(div().flex_1().min_w(px(90.)).font_weight(FontWeight::MEDIUM).child(what))
        .child(div().min_w_0().flex().items_center().gap(px(10.)).child(value))
}

/// A section: its head (kit::section_head), then its card.
pub(super) fn section(head: impl Into<SharedString>, card: impl IntoElement) -> Div {
    div().flex().flex_col().gap(px(8.)).child(section_head(head, None)).child(card)
}

pub fn page(root: &Root, width: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let rs = &root.rset;
    let (able, viewer) = friends::looking_ref(root);
    let shell = div().id("rsettings").relative().size_full().rounded(px(R_PANEL)).bg(c(PANEL)).overflow_hidden().flex().flex_col();
    let header = div()
        .flex_none()
        .px(px(PAGE_X))
        .pt(px(22.))
        .pb(px(20.))
        .flex()
        .items_center()
        .gap(px(10.))
        .child(crate::pages::games::brand(root))
        .relative().child(crate::pages::games::island(root, cx))
        .child(div().flex_1())
        .when(viewer.is_some(), |d| d.child(IconButton::new("rs-refresh", "refresh").size(H_M).busy(rs.reading).tip(root.tr("fr.refresh")).on_click(cx.listener(|r, _, _, cx| again(r, cx)))));

    let body: AnyElement = if able.is_empty() || friends::nobody(root) {
        friends::need_account(root, "rs-add-acc", "rs.noAccount", "sliders", cx)
    } else {
        match &rs.got {
            // (The page's blocks breathing in their place: a lone "Loading…" over a theme's picture stood on its sun.)
            None => waiting_page(width - 2. * PAGE_X, 120.),
            Some(Err(why)) => empty_note(root.i18n.tv("rs.readFailed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])).into_any_element(),
            Some(Ok(s)) => {
                let compact = width < 760.;
                // (Wide enough for its longest name: "Wo du angemeldet bist" was cut.)
                let longest = Part::ALL.into_iter().map(|p| text_w(cx, &root.tr(p.title()), T_L, true)).fold(0., f32::max);
                let nav_w = if compact { 64. } else { (longest + 76.).clamp(if width < 1100. { 198. } else { 230. }, 280.) };
                let room = width - nav_w - 2. * PAGE_X - if crate::theme::glass_blocks() { PAGE_X + 2. } else { PAGE_X - 9. };
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(nav(root, compact, nav_w, cx))
                    .child(div().flex_1().min_w_0().h_full().child(filled(root, s, viewer, room, cx)))
                    .into_any_element()
            }
        }
    };
    shell.child(header).child(body)
}

/// The parts' list, as Settings' own (settings.rs: the same rows, the same column and widths; icons only when narrow).
fn nav(root: &Root, compact: bool, width: f32, cx: &mut Context<Root>) -> AnyElement {
    let part = root.rset.part;
    let mut list = div().w(px(width)).flex_none().flex().flex_col().gap(px(4.)).px(px(10.)).pt(px(4.)).pb(px(20.));
    for (i, p) in Part::ALL.into_iter().enumerate() {
        let on = p == part;
        let tip: SharedString = root.tr(p.title()).into();
        list = list.child(
            menu_row(("rs-nav", i))
                .relative()
                .h(px(H_L))
                .w_full()
                .px(px(if compact { 0. } else { 12. }))
                .when(compact, |d| d.justify_center().tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into()))
                .border_1()
                .edge(if on { ca(FACE, 0.25) } else { ca(WHITE, 0.) }, if on { ca(FACE, 0.40) } else { ca(WHITE, 0.10) })
                .tones(if on { ca(FACE, 0.11) } else { ca(WHITE, 0.) }, if on { ca(FACE, 0.17) } else { ca(WHITE, 0.05) })
                .text_color(c(if on { TEXT } else { TEXT_2 }))
                .text_size(px(T_L))
                .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .child(icon(p.icon(), 17., if on { c(FACE) } else { c(MUTED) }))
                .when(!compact, |d| d.child(div().flex_1().min_w_0().truncate().child(root.tr(p.title()))))
                .when(on, |d| d.cursor_default())
                .when(!on, |d| {
                    d.on_click(cx.listener(move |r, _, _, cx| {
                        r.rset.part = p;
                        crate::scrolled::handle("rs-body").set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }))
                }),
        );
    }
    if crate::theme::glass_blocks() {
        div()
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .pl(px(PAGE_X))
            .pb(px(16. + crate::scrolled::foot()))
            .child(crate::kit::block_of(R_L, ca(GROUND, 0.34)).min_h_0().flex().flex_col().overflow_hidden().pt(px(12.)).child(div().id("rs-nav").min_h_0().overflow_y_scroll().child(list)))
            .into_any_element()
    } else {
        div().id("rs-nav").h_full().flex_none().overflow_y_scroll().border_r_1().border_color(c(LINE)).bg(ca(GROUND, 0.34)).pl(px(PAGE_X - 10.)).pt(px(12.)).child(list).into_any_element()
    }
}

/// A part's own head, as Settings' (its mark in a tile, its name).
fn part_head(root: &Root, p: Part) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .pb(px(6.))
        .child(div().size(px(46.)).flex_none().rounded(px(R_M)).bg(ca(FACE, 0.12)).flex().items_center().justify_center().child(icon(p.icon(), 21., c(FACE))))
        .child(div().min_w_0().text_size(px(T_FIG)).line_height(px(28.)).font_weight(FontWeight::BOLD).child(root.tr(p.title())))
}

/// `room`: how wide the part's cards are.
fn filled(root: &Root, s: &AccountSettings, viewer: Option<&crate::shell::AccountDto>, room: f32, cx: &mut Context<Root>) -> impl IntoElement {
    let rs = &root.rset;
    let dash = || div().text_color(c(MUTED)).child(root.tr("rs.unknown")).into_any_element();
    let words = |t: String| div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).font_features(tnum()).child(t).into_any_element();

    // The account: who, then what Roblox has of it.
    // (Each with its place in the cards: under 20 how it signs in, from 20 on what Roblox knows of it; and its mark.)
    let mut rows: Vec<(u8, &str, String, AnyElement)> = Vec::new();
    // Account status first: good standing, or what Roblox holds against it and until when, and Roblox's own page.
    let account_id = viewer.map(|a| a.id.clone()).unwrap_or_default();
    let open = at_end(Button::new("rs-status-open", root.tr("rs.statusOpen")).small().quiet().icon_end("external").on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenAppeal { id: account_id.to_string() }))));
    let status: AnyElement = match &rs.held {
            None => div().text_color(c(MUTED)).child(root.tr("vis.reading")).into_any_element(),
            Some(Err(_)) => div().flex().items_center().gap(px(10.)).child(dash()).child(open).into_any_element(),
            Some(Ok(None)) => div().flex().items_center().gap(px(10.)).child(badge(root.tr("rs.statusGood"), Tone::Ok)).child(open).into_any_element(),
            Some(Ok(Some(h))) => div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(badge(if h.kind.is_empty() { root.tr("rs.statusHeld") } else { h.kind.clone() }, if h.kind.to_lowercase().contains("warn") { Tone::Warn } else { Tone::Bad }))
                .when_some(h.ends, |d, t| d.child(div().text_color(c(MUTED)).font_features(tnum()).child(root.i18n.tv("rs.statusEnds", &[("t", &crate::time::day_time(t))]))))
                .child(open)
                .into_any_element(),
    };
    // Email: what Roblox has, and Change (the new address and the password, filled from Bloxkeep when kept there).
    let kept_pw = viewer.is_some_and(|a| a.has_password);
    let mail_now = match &s.email {
        // (Names hidden: an email names its owner as a name does.)
        Some((mail, _)) if !mail.is_empty() && root.hides_names() => badge(root.tr("rs.hidden"), Tone::Muted).into_any_element(),
        Some((mail, ok)) if !mail.is_empty() => div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(px(10.))
            .child(words(mail.clone()))
            .child(badge(root.tr(if *ok { "rs.verified" } else { "rs.unverified" }), if *ok { Tone::Ok } else { Tone::Warn }))
            .into_any_element(),
        Some(_) => badge(root.tr("rs.none"), Tone::Muted).into_any_element(),
        None => dash(),
    };
    rows.push((
        1,
        "message",
        root.tr("rs.email"),
        if rs.mail_edit {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .w(px(320.))
                .child(field(&root.rs_mail_new, Some("message")))
                .when(!kept_pw, |d| d.child(field(&root.rs_pw_now, Some("lock"))))
                .child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr(if kept_pw { "rs.mailKept" } else { "rs.mailNote" })))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(Button::new("rs-mail-save", root.tr("rs.save")).primary().small().disabled(rs.mail_busy).on_click(cx.listener(|r, _, _, cx| save_email(r, cx))))
                        .child(Button::new("rs-mail-no", root.tr("gp.cancel")).quiet().small().on_click(cx.listener(|r, _, _, cx| {
                            r.rset.mail_edit = false;
                            cx.notify();
                        }))),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap(px(10.))
                .child(mail_now)
                .when(s.email.is_some(), |d| {
                    d.child(at_end(Button::new("rs-mail-edit", root.tr("rs.change")).small().quiet().icon("edit").on_click(cx.listener(|r, _, window, cx| {
                        r.rset.mail_edit = true;
                        r.rset.pw_edit = false;
                        for b in [r.rs_mail_new.clone(), r.rs_pw_now.clone()] {
                            b.update(cx, |s, cx| s.set_value("", window, cx));
                        }
                        cx.notify();
                    }))))
                })
                .into_any_element()
        },
    ));
    rows.push((
        2,
        "hash",
        root.tr("rs.phone"),
        match s.phone {
            Some(true) => badge(root.tr("rs.verified"), Tone::Ok).into_any_element(),
            Some(false) => badge(root.tr("rs.none"), Tone::Muted).into_any_element(),
            None => dash(),
        },
    ));
    rows.push((
        21,
        "calendar",
        root.tr("rs.birthday"),
        match s.birthday {
            Some(_) if root.hides_names() => badge(root.tr("rs.hidden"), Tone::Muted).into_any_element(),
            Some((d, m, y)) if root.i18n.lang != "en" => words(crate::lang::cur().dmy(d as i64, m as i64, y as i64)),
            Some((d, m, y)) => words(format!("{y}-{m:02}-{d:02}")),
            None => dash(),
        },
    ));
    if let Some(a) = rs.age.as_ref().filter(|a| !roblox::age_words(&a.group).is_empty()) {
        rows.push((
            22,
            "users",
            root.tr("rs.ageGroup"),
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(words(roblox::age_words(&a.group)))
                .when(a.checked, |d| d.child(badge(root.tr("rs.ageChecked"), Tone::Ok)))
                .into_any_element(),
        ));
    }
    // The display name: shown, and changed here (Roblox decides whether the name may be used, and when).
    let shown_name = viewer.map(|a| a.display_name.clone()).unwrap_or_default();
    let hidden = root.hides_names();
    rows.push((
        20,
        "user",
        root.tr("rs.displayName"),
        if rs.naming {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().w(px(220.)).child(field(&root.rs_name, None).h(px(H_M))))
                .child(Button::new("rs-name-save", root.tr("rs.save")).primary().small().disabled(rs.name_busy).on_click(cx.listener(|r, _, _, cx| save_name(r, cx))))
                .child(Button::new("rs-name-no", root.tr("gp.cancel")).quiet().small().on_click(cx.listener(|r, _, _, cx| {
                    r.rset.naming = false;
                    cx.notify();
                })))
                .into_any_element()
        } else {
            let fill = if hidden { String::new() } else { shown_name.clone() };
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(if hidden { badge(root.tr("rs.hidden"), Tone::Muted).into_any_element() } else if shown_name.is_empty() { dash() } else { words(shown_name.clone()) })
                .child(at_end(Button::new("rs-name-edit", root.tr("rs.change")).small().quiet().icon("edit").on_click(cx.listener(move |r, _, window, cx| {
                    r.rset.naming = true;
                    let n = fill.clone();
                    r.rs_name.update(cx, |s, cx| s.set_value(n, window, cx));
                    cx.notify();
                }))))
                .into_any_element()
        },
    ));
    rows.push((23, "globe", root.tr("rs.country"), s.country.clone().map(words).unwrap_or_else(dash)));
    // Roblox's own look (Light, Dark…) and language, as its Settings › Account info has them.
    if let Some((now, kinds)) = rs.rtheme.as_ref().filter(|t| !t.1.is_empty()) {
        let mut seg = Segmented::new("rs-rtheme", now.clone());
        for k in kinds {
            let key = format!("rs.rtheme.{k}");
            let label = if root.i18n.has(&key) { root.tr(&key) } else { k.clone() };
            seg = seg.item(k.clone(), label);
        }
        let this = cx.entity().downgrade();
        let seg = seg.on_select(move |v, _, cx| {
            let v = v.to_string();
            let _ = this.update(cx, |r, cx| set_rtheme(r, v, cx));
        });
        rows.push((25, "palette", root.tr("rs.rtheme"), div().flex().child(seg).into_any_element()));
    }
    if let Some((now, langs)) = rs.rlang.as_ref().filter(|l| !l.1.is_empty()) {
        let open = rs.lang_open;
        let name = langs.iter().find(|l| l.0 == *now).map(|l| l.1.clone()).unwrap_or_else(|| now.clone());
        let button = tool("rs-rlang", Some("globe"), open).child(tool_words(None, name)).child(tool_chev()).on_click(cx.listener(|r, _, _, cx| {
            let just = r.rset.lang_closed.is_some_and(|at| at.elapsed().as_millis() < 300);
            r.rset.lang_closed = None;
            r.rset.lang_open = !just && !r.rset.lang_open;
            cx.notify();
        }));
        let mut menu = div()
            .id("rs-rlang-menu")
            .occlude()
            .min_w(px(220.))
            .max_h(px(320.))
            .overflow_y_scroll()
            .p(px(4.))
            .rounded(px(R_L))
            .border_1()
            .border_color(ca(WHITE, 0.))
            .flex()
            .flex_col()
            .on_mouse_down_out(cx.listener(|r, _, _, cx| {
                if r.rset.lang_open {
                    r.rset.lang_open = false;
                    r.rset.lang_closed = Some(std::time::Instant::now());
                    cx.notify();
                }
            }));
        for (i, (code, label)) in langs.iter().enumerate() {
            let on = code == now;
            let code = code.clone();
            menu = menu.child(
                menu_row(("rs-rlang-row", i))
                    .text_color(if on { c(TEXT) } else { c(TEXT_2) })
                    .child(div().min_w_0().flex_1().whitespace_nowrap().child(label.clone()))
                    .child(div().w(px(14.)).flex_none().when(on, |d| d.child(icon("check", 14., c(TEXT)))))
                    .on_click(cx.listener(move |r, _, _, cx| set_rlang(r, code.clone(), cx))),
            );
        }
        rows.push((24, "languages", root.tr("rs.rlang"), div().relative().flex().child(button).child(popup(PopAt::BelowRight(TOOL_H + 4.), "rs-rlang-pop", open, menu)).into_any_element()));
    }
    // Password: Change (the one now, filled from Bloxkeep when kept there, and the new one); saved in Bloxkeep too.
    rows.push((
        3,
        "lock",
        root.tr("rs.pw"),
        if rs.pw_edit {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .w(px(320.))
                .when(!kept_pw, |d| d.child(field(&root.rs_pw_now, Some("lock"))))
                .child(field(&root.rs_pw_new, Some("lock")))
                .when(kept_pw, |d| d.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(root.tr("rs.pwKept"))))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(Button::new("rs-pw-save", root.tr("rs.save")).primary().small().disabled(rs.pw_busy).on_click(cx.listener(|r, _, _, cx| save_password(r, cx))))
                        .child(Button::new("rs-pw-no", root.tr("gp.cancel")).quiet().small().on_click(cx.listener(|r, _, _, cx| {
                            r.rset.pw_edit = false;
                            cx.notify();
                        }))),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(badge(root.tr(if kept_pw { "rs.pwSaved" } else { "rs.pwNotSaved" }), Tone::Muted))
                .child(at_end(Button::new("rs-pw-edit", root.tr("rs.change")).small().quiet().icon("edit").on_click(cx.listener(|r, _, window, cx| {
                    r.rset.pw_edit = true;
                    r.rset.mail_edit = false;
                    for b in [r.rs_pw_now.clone(), r.rs_pw_new.clone()] {
                        b.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                    cx.notify();
                }))))
                .into_any_element()
        },
    ));
    // 2-step: the authenticator and email, each on or off, with Turn on / Turn off (a second click to turn off).
    if let Some(Ok(ways)) = &rs.twostep {
        let busy_ts = rs.ts_busy;
        let way = |kind: i64, key: &'static str| {
            let on = ways.iter().any(|m| m.0 == kind && m.1);
            let act: AnyElement = if rs.ts_arm == Some(kind) {
                div()
                    .flex()
                    .gap(px(6.))
                    .child(Button::new(("ts-off-go", kind as u64), root.tr("rs.tsOff")).small().primary().disabled(busy_ts).on_click(cx.listener(move |r, _, _, cx| two_step_move(r, kind, false, cx))))
                    .child(Button::new(("ts-off-no", kind as u64), root.tr("gp.cancel")).small().quiet().on_click(cx.listener(|r, _, _, cx| {
                        r.rset.ts_arm = None;
                        cx.notify();
                    })))
                    .into_any_element()
            } else if on {
                Button::new(("ts-off", kind as u64), root.tr("rs.tsOff")).small().quiet().disabled(busy_ts).on_click(cx.listener(move |r, _, _, cx| {
                    r.rset.ts_arm = Some(kind);
                    cx.notify();
                })).into_any_element()
            } else {
                Button::new(("ts-on", kind as u64), root.tr("rs.tsOn")).small().disabled(busy_ts).on_click(cx.listener(move |r, _, _, cx| two_step_move(r, kind, true, cx))).into_any_element()
            };
            div().flex().items_center().gap(px(10.)).child(div().w(px(130.)).text_size(px(T_M)).child(root.tr(key))).child(badge(root.tr(if on { "rs.tsIsOn" } else { "rs.tsIsOff" }), if on { Tone::Ok } else { Tone::Muted })).child(act)
        };
        let mut col = div().flex().flex_col().gap(px(8.)).child(way(2, "rs.tsApp")).child(way(0, "rs.tsEmail"));
        if let Some((kind, on)) = rs.ts_need {
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().w(px(220.)).child(field(&root.rs_pw_now, Some("lock")).h(px(H_M))))
                    .child(Button::new("ts-need-go", root.tr("rs.tsGo")).small().primary().disabled(busy_ts).on_click(cx.listener(move |r, _, _, cx| two_step_move(r, kind, on, cx)))),
            );
        }
        if let Some(codes) = &rs.codes {
            let all = codes.join("\n");
            col = col.child(
                div()
                    .p(px(12.))
                    .rounded(px(R_M))
                    .bg(c(RAISED_2))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().text_size(px(T_S)).text_color(c(WARN)).child(root.tr("rs.tsCodes")))
                    .child(div().font_family("Consolas").text_size(px(T_M)).flex().flex_wrap().gap_x(px(16.)).gap_y(px(4.)).children(codes.iter().map(|k| div().child(k.clone()))))
                    .child(div().flex().gap(px(8.)).child(Button::new("ts-codes-copy", root.tr("gp.copy")).small().icon("copy").on_click(cx.listener(move |r, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(all.clone()));
                        r.toast = Some((r.tr("t.copied"), "ok".into()));
                        cx.notify();
                    }))).child(Button::new("ts-codes-hide", root.tr("rs.tsCodesDone")).small().quiet().on_click(cx.listener(|r, _, _, cx| {
                        r.rset.codes = None;
                        cx.notify();
                    })))),
            );
        }
        rows.push((4, "shieldCheck", root.tr("rs.ts"), col.into_any_element()));
    }
    // Social links on the profile: the ones set, and Change (a box for each; an empty box takes that link off).
    if let Some(Ok(l)) = &rs.links {
        let set: Vec<(&str, &String)> = [("rs.lk.facebook", &l.facebook), ("rs.lk.twitter", &l.twitter), ("rs.lk.youtube", &l.youtube), ("rs.lk.twitch", &l.twitch)].into_iter().filter(|(_, v)| !v.is_empty()).collect();
        let value = if rs.links_edit {
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .w(px(320.))
                .children((0..4).map(|i| field(&root.rs_links[i], None)))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(Button::new("rs-links-save", root.tr("rs.save")).primary().small().disabled(rs.links_busy).on_click(cx.listener(|r, _, _, cx| save_links(r, cx))))
                        .child(Button::new("rs-links-no", root.tr("gp.cancel")).quiet().small().on_click(cx.listener(|r, _, _, cx| {
                            r.rset.links_edit = false;
                            cx.notify();
                        }))),
                )
                .into_any_element()
        } else {
            let fill = [l.facebook.clone(), l.twitter.clone(), l.youtube.clone(), l.twitch.clone()];
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(if set.is_empty() { div().text_color(c(MUTED)).child(root.tr("rs.linksNone")).into_any_element() } else { words(set.iter().map(|(k, _)| root.tr(k)).collect::<Vec<_>>().join(", ")) })
                .child(at_end(Button::new("rs-links-edit", root.tr("rs.change")).small().quiet().icon("edit").on_click(cx.listener(move |r, _, window, cx| {
                    r.rset.links_edit = true;
                    for (i, v) in fill.iter().enumerate() {
                        let v = v.clone();
                        r.rs_links[i].update(cx, |s, cx| s.set_value(v, window, cx));
                    }
                    cx.notify();
                }))))
                .into_any_element()
        };
        rows.push((26, "link", root.tr("rs.links"), value));
    }
    // Voice chat: on, off (why), or locked: how long is left and when it ends, or for good.
    rows.push((
        27,
        "volume",
        root.tr("rs.voice"),
        match &s.voice {
            None => dash(),
            Some(v) if v.banned => match v.until {
                Some(t) => {
                    let ends = root.i18n.tv("rs.voiceEnds", &[("t", &crate::time::day_time(t))]);
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(div().text_color(c(MUTED)).font_features(tnum()).child(ends))
                        .child(badge(root.i18n.tv("rs.voiceLocked", &[("left", &left(root, t - now()))]), Tone::Warn))
                        .into_any_element()
                }
                None => badge(root.tr("rs.voiceForever"), Tone::Bad).into_any_element(),
            },
            Some(v) if v.on => badge(root.tr("rs.voiceOn"), Tone::Ok).into_any_element(),
            Some(v) if v.eligible && !v.opted => badge(root.tr("rs.voiceOff"), Tone::Muted).into_any_element(),
            Some(_) => badge(root.tr("rs.voiceNo"), Tone::Muted).into_any_element(),
        },
    ));
    // The account PIN: off, locked, or unlocked and for how long (Lock locks it again).
    if let Some(p) = rs.pin {
        rows.push((
            5,
            "key",
            root.tr("rs.pin"),
            match pin_left(rs) {
                _ if !p.on => badge(root.tr("rs.pinOff"), Tone::Muted).into_any_element(),
                None => badge(root.tr("rs.pinLocked"), Tone::Warn).into_any_element(),
                Some(l) => div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(badge(root.i18n.tv("rs.pinOpen", &[("t", &left(root, l))]), Tone::Ok))
                    .child(at_end(Button::new("rs-pin-lock", root.tr("rs.pinLock")).small().quiet().icon("lock").on_click(cx.listener(|r, _, _, cx| lock_pin(r, cx)))))
                    .into_any_element(),
            },
        ));
    }
    let who = viewer.map(|a| {
        let user = Some(a.username.as_str()).filter(|u| !u.is_empty()).map(|u| format!("@{u}"));
        let (presence, tone) = roblox_presence(a);
        let said = vec![(user.unwrap_or_else(|| root.tr("rs.account")), None), (root.tr(presence), Some(c(tone)))];
        // (Its standing with Roblox beside its name, under it where the room is narrow.)
        surface().px(px(20.)).py(px(18.)).flex().flex_wrap().items_center().gap_x(px(20.)).gap_y(px(12.))
            .child(div().flex_1().min_w(px(240.)).child(group_head(avatar(a, 56., RAISED, cx), label(a), facts(said))))
            .child(div().flex_none().flex().items_center().gap(px(12.)).child(div().text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("m.status"))).child(status))
    });
    rows.sort_by_key(|r| r.0);
    let known = rows.split_off(rows.partition_point(|r| r.0 < 20));
    let card_of = |rows: Vec<(u8, &str, String, AnyElement)>| surface().overflow_hidden().flex().flex_col().children(rows.into_iter().enumerate().map(|(i, (_, mark, k, v))| row(i, mark, k, v)));
    let account = div()
        .flex()
        .flex_col()
        .gap(px(SECTION_GAP))
        .children(who)
        .child(section(root.tr("set.g.security"), card_of(rows)))
        .child(section(root.tr("rs.web.info"), card_of(known)));

    let busy = rs.saving.is_some();
    let trades = trades_card(root, s.trade_privacy.as_deref(), s.trade_value.as_deref(), busy, set_trade, cx);
    let vis = rs.vis.as_ref().map(|(o, j)| (o.as_ref(), j.as_ref()));
    let privacy = privacy_card(root, vis, rs.vis_failed.as_deref(), busy, set_vis, cx);
    let maturity = maturity_card(root, busy, viewer, cx);
    // Settings locked by the account PIN: Roblox refuses every change until it is typed (its "Account PIN Required").
    let locked = rs.pin.is_some_and(|p| p.on) && pin_left(rs).is_none();
    let pin_bar = locked.then(|| {
        surface()
            .border_1()
            .border_color(ca(WARN, 0.55))
            .px(px(20.))
            .py(px(14.))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(14.))
            .child(icon("lock", 19., c(WARN)))
            .child(title(root.tr("rs.pinBar"), Some(rs.pin_said.clone().unwrap_or_else(|| root.tr("rs.pinSub")))))
            .child(div().w(px(150.)).child(field(&root.rs_pin, Some("key")).h(px(H_M))))
            .child(Button::new("rs-pin-unlock", root.tr("rs.pinUnlock")).primary().small().disabled(rs.unlocking).on_click(cx.listener(|r, _, window, cx| unlock_pin(r, window, cx))))
    });

    // About me: the box, and Save when it holds something else.
    let typed = root.rset_about.read(cx).value().to_string();
    let changed = s.about.as_deref().unwrap_or_default() != typed;
    // As Settings' rows: its name and what it is, the box under them from the same edge; a foot (a hairline above) only
    // while there is something to say or save. (Save shows once the words differ from Roblox's: a greyed yellow block
    // read as broken.)
    let said = rs.said.as_ref().filter(|_| !(changed && matches!(rs.said, Some(Ok(())))));
    let about = surface()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(div().px(px(20.)).pt(px(16.)).pb(px(18.)).flex().flex_col().gap(px(14.)).child(title(root.tr("rs.bio"), Some(root.tr("rs.aboutSub")))).child(
                div()
                    .relative()
                    .child(crate::kit::text_area(&root.rset_about).pr(px(40.)))
                    .child(
                        div()
                            .absolute()
                            .right(px(6.))
                            .bottom(px(6.))
                            .child(crate::pages::profile::emoji::corner(root, "about", &root.rset_about, false, cx)),
                    ),
            ))
        .when(changed || said.is_some(), |d| {
            d.child(
                div()
                    .min_h(px(56.))
                    .px(px(20.))
                    .py(px(12.))
                    .border_t_1()
                    .border_color(c(LINE))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().flex_1().min_w_0().map(|d| match said {
                        Some(Ok(())) => d.child(div().flex().child(badge(root.tr("rs.saved"), Tone::Ok))),
                        Some(Err(why)) => d.text_size(px(T_S)).text_color(c(BAD)).child(root.i18n.tv("rs.failed", &[("why", crate::net::why_words(&root.i18n, why).as_str())])),
                        None => d.text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("rs.unsaved")),
                    }))
                    .when(changed, |d| d.child(Button::new("rs-save", root.tr("rs.save")).primary().small().disabled(busy).on_click(cx.listener(|r, _, _, cx| save_about(r, cx))))),
            )
        });

    // The rest is Roblox's own page, in the account's website window.
    let id = viewer.map(|a| a.id.clone()).unwrap_or_default();
    let more = web_card("rs-web", ("shield", ONLINE), root.tr("rs.more"), root.tr("rs.moreSub"))
        .w_full()
        .on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenWebsite { page: "settings".into(), place_id: 0, id: id.to_string() })));

    // The part picked: its head, its card, and what goes with it (About me with the account, the blocked people with
    // privacy).
    let part = rs.part;
    let mut inner = div().px(px(PAGE_X)).pt(px(12.)).pb(px(32.)).w_full().flex().flex_col().gap(px(SECTION_GAP)).child(part_head(root, part)).children(pin_bar);
    inner = match part {
        Part::Account => inner.child(account).child(section(root.tr("rs.vio"), violations_card(root, cx))).child(section(root.tr("rs.about"), about)),
        Part::Privacy => inner.child(privacy).child(section(root.tr("rs.morePrivacy"), more_card(root, busy, cx))).child(section(root.tr("rs.maturity"), maturity)).child(section(root.tr("blk.title"), blocked_card(root, cx))),
        Part::Places => inner.child(places_card(root, cx)),
        Part::Trades => inner.child(trades),
        Part::More => inner.child(more).child(section(root.tr("rs.web"), web_pages(root, viewer, room, cx))),
    };
    crate::scrolled::body("rs-body", inner)
}

/// Roblox's own pages for what it does only there (buying Robux, Premium, redeeming a gift card or promo code, a
/// parent's controls…), each opened in the account's website window, signed in as it.
fn web_pages(root: &Root, viewer: Option<&crate::shell::AccountDto>, room: f32, cx: &mut Context<Root>) -> Div {
    const PAGES: [(&str, &str, u32); 9] = [
        ("robux", "robux", OK),
        ("premium", "robloxPlus", FACE),
        ("redeem", "gift", WARN),
        ("subscriptions", "calendar", ONLINE),
        ("billing", "tag", TEXT_2),
        ("parental", "users", ONLINE),
        ("notifications", "bell", FACE),
        ("appPermissions", "key", TEXT_2),
        ("info", "user", TEXT_2),
    ];
    let id = viewer.map(|a| a.id.clone()).unwrap_or_default();
    // (One to a line in a narrow window: lower, as their words take one line there.)
    let (cols, w) = grid_fit(room, 270., 12.);
    let (tall, gap) = if cols == 1 { (62., 8.) } else { (78., 12.) };
    grid(gap).children(PAGES.into_iter().enumerate().map(|(i, (page, mark, tone))| {
        let id = id.clone();
        web_card(("rs-web-page", i), (mark, tone), root.tr(&format!("rs.web.{page}")), root.tr(&format!("rs.web.{page}Sub")))
            .w(px(w))
            .h(px(tall))
            .on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenWebsite { page: page.to_string(), place_id: 0, id: id.clone() })))
    }))
}

/// A page of Roblox's website as a card: the whole of it opens the page.
fn web_card(id: impl Into<ElementId>, (mark, tone): (&str, u32), what: String, sub: String) -> Hot {
    card(id)
        .h(px(78.))
        .px(px(16.))
        .flex()
        .items_center()
        .gap(px(12.))
        .cursor_pointer()
        .child(super::release_notes::tile(mark, tone, 38.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().truncate().text_size(px(T_L)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).child(what))
                .child(div().text_size(px(T_S)).line_height(px(16.)).text_color(c(MUTED)).line_clamp(2).child(sub)),
        )
        .child(icon("external", 14., c(DIM)))
}

/// A place's row: its mark in its colour, what it is over where and when (the place cut short when long, never the time), and what
/// can be done to it.
fn place_row(i: usize, (mark, tone): (&str, u32), what: String, sub: (String, Option<String>), end: Option<AnyElement>) -> AnyElement {
    let (at, when) = sub;
    div()
        .min_h(px(62.))
        .px(px(20.))
        .py(px(10.))
        .flex()
        .items_center()
        .gap(px(14.))
        .when(i > 0, |d| d.border_t_1().border_color(c(LINE)))
        .child(super::release_notes::tile(mark, tone, 36.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(div().truncate().text_size(px(T_L)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).child(what))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .text_size(px(T_M))
                        .line_height(px(18.))
                        .text_color(c(MUTED))
                        .font_features(tnum())
                        // The comma ends the place's own text: as a piece of its own it stood a space away from the
                        // place ("Vietnam , Yesterday").
                        .child(div().min_w_0().truncate().child(if when.is_some() { format!("{at},") } else { at }))
                        .when_some(when, |d, w| d.child(div().flex_none().pl(px(4.)).whitespace_nowrap().child(w))),
                ),
        )
        .children(end.map(|e| div().flex_none().flex().items_center().gap(px(10.)).child(e)))
        .into_any_element()
}

/// The account's violations, as Roblox's Account status page lists them: what was moderated, when and for which
/// rules, and where its appeal stands (or until when it may be appealed: on Roblox's page, above). Five, then Show more.
fn violations_card(root: &Root, cx: &mut Context<Root>) -> Div {
    let rs = &root.rset;
    let note = |text: String| div().px(px(20.)).py(px(18.)).text_size(px(T_M)).text_color(c(MUTED)).child(text);
    let card = surface().overflow_hidden().flex().flex_col();
    let list = match &rs.violations {
        None => return card.child(note(root.tr("vis.reading"))),
        Some(Err(why)) => return card.child(note(root.i18n.tv("rs.vioFailed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]))),
        Some(Ok(l)) if l.is_empty() => return card.child(note(root.tr("rs.vioNone"))),
        Some(Ok(l)) => l,
    };
    let shown = if rs.vio_all { list.len() } else { list.len().min(5) };
    let mut rows: Vec<AnyElement> = list
        .iter()
        .take(shown)
        .enumerate()
        .map(|(i, v)| {
            let mark = match v.kind {
                "chat" => "message",
                "avatar" | "accessory" | "look" | "bundle" => "user",
                "audio" => "music",
                "image" => "image",
                "experience" => "gamepad",
                "behavior" => "shield",
                _ => "layers",
            };
            let mut rules: Vec<String> = v.rules.iter().map(|k| super::games::rule_of(k)).filter(|k| *k != "other").map(|k| root.tr(&format!("rn.rule.{k}"))).collect();
            rules.dedup();
            let mut sub: Vec<String> = v.at.map(|t| date(root, t)).into_iter().collect();
            sub.extend(rules.first().map(|r| capital(r)).into_iter().chain(rules.iter().skip(1).cloned()));
            let end = match v.state {
                "denied" => Some(badge(root.tr("rs.vioDenied"), Tone::Bad).into_any_element()),
                "accepted" => Some(badge(root.tr("rs.vioAccepted"), Tone::Ok).into_any_element()),
                "inactive" => Some(badge(root.tr("rs.vioInactive"), Tone::Muted).into_any_element()),
                "unavailable" => Some(badge(root.tr("rs.vioNoAppeal"), Tone::Muted).into_any_element()),
                _ => None,
            };
            // Open to appeal: until when, and Appeal (and Ask for review, where Roblox allows it) as Roblox's page has
            // them; one it takes by its support form only opens its page.
            let end = end.or_else(|| {
                let by = v.appeal_by?;
                let mut d = div().flex().items_center().gap(px(10.)).child(div().text_size(px(T_M)).text_color(c(MUTED)).font_features(tnum()).whitespace_nowrap().child(root.i18n.tv("rs.vioBy", &[("t", &date(root, by))])));
                let busy = rs.appeal.is_some();
                if v.how == "inline" && !v.name.is_empty() && (v.appeal.is_some() || v.review.is_some()) {
                    for (review, ty) in [(true, &v.review), (false, &v.appeal)] {
                        if ty.is_some() {
                            let one = v.clone();
                            let key = if review { "rs.apReview" } else { "rs.apSend" };
                            d = d.child(Button::new((if review { "rs-ap-review" } else { "rs-ap" }, i), root.tr(key)).small().quiet().disabled(busy).on_click(cx.listener(move |r, _, window, cx| start_appeal(r, one.clone(), review, window, cx))));
                        }
                    }
                } else {
                    d = d.child(Button::new(("rs-ap-web", i), root.tr("rs.apSend")).small().quiet().icon_end("external").on_click(cx.listener(|r, _, _, _| open_status(r))));
                }
                Some(d.into_any_element())
            });
            place_row(i, (mark, if v.state == "accepted" || v.state == "inactive" { TEXT_2 } else { BAD }), root.tr(&format!("rs.vk.{}", v.kind)), (sub.join(", "), None), end)
        })
        .collect();
    if list.len() > 5 {
        let all = rs.vio_all;
        let words = if all { root.tr("gp.less") } else { root.i18n.tv("rs.placesMore", &[("n", &(list.len() - shown).to_string())]) };
        let more = Button::new("rs-vio-more", words)
            .small()
            .quiet()
            .icon_end(if all { "chevronUp" } else { "chevronDown" })
            .on_click(cx.listener(move |r, _, _, cx| {
                r.rset.vio_all = !all;
                cx.notify();
            }));
        rows.push(div().px(px(20.)).py(px(10.)).border_t_1().border_color(c(LINE)).flex().justify_center().child(more).into_any_element());
    }
    card.children(rows)
}

fn load_violations(r: &mut Root, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let rx = crate::requests::violations(cookie, user);
    reply(rx, cx, move |r, got, cx| {
        if r.rset.of == user {
            r.rset.violations = Some(got);
            cx.notify();
        }
    });
}

/// Roblox's own page of the account's standing, signed in as it (where an appeal it won't take here is made).
fn open_status(r: &mut Root) {
    if let Some((id, _, _)) = friends::signed(r) {
        r.send(Cmd::OpenAppeal { id: id.to_string() });
    }
}

/// Appeal (or Ask for review): Roblox's appeal box, asking Roblox meanwhile whether it takes the appeal now.
fn start_appeal(r: &mut Root, v: roblox::Violation, review: bool, window: &mut Window, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let ty = if review { v.review.clone() } else { v.appeal.clone() };
    let Some(ty) = ty else { return };
    if r.rset.appeal.is_some() {
        return;
    }
    let id = v.id.clone();
    r.rset.appeal = Some(Appeal { of: v, ty, review, ok: None, busy: false, error: None });
    let hint = r.tr("rs.apHint");
    r.rs_appeal.update(cx, |st, cx| {
        st.set_value("", window, cx);
        st.set_placeholder(hint, window, cx);
    });
    let rx = crate::requests::appeal_ok(cookie, user, id);
    cx.spawn_in(window, async move |this, cx| {
        let got = rx.await;
        let _ = this.update_in(cx, |r, window, _| {
            if let Some(a) = r.rset.appeal.as_mut().filter(|_| r.rset.of == user) {
                // (Not known: Roblox's page then shows the box as well, and Roblox says at Send.)
                a.ok = Some(!matches!(got, Ok(Ok(false))));
                window.refresh();
            }
        });
    })
    .detach();
    let this = cx.weak_entity();
    let keys = r.rs_appeal.read(cx).focus_handle(cx);
    window.open_dialog(cx, move |dialog, _, cx| {
        let Some(root) = this.upgrade() else { return dialog };
        let r = root.read(cx);
        let Some(a) = r.rset.appeal.as_ref() else { return dialog };
        let what = r.tr(&format!("rs.vk.{}", a.of.kind));
        let typed = r.rs_appeal.read(cx).value().to_string();
        let n = typed.chars().count();
        let (title, text) = if a.review {
            (r.tr("rs.apReviewTitle"), r.i18n.tv("rs.apReviewText", &[("type", &what.to_lowercase())]))
        } else {
            (r.tr("rs.apTitle"), r.tr("rs.apText"))
        };
        let mut body = div().flex().flex_col().gap(px(14.)).child(div().text_size(px(T_M)).line_height(px(20.)).text_color(c(TEXT_2)).child(text));
        let needs_id = a.ok == Some(false);
        if needs_id {
            body = body.child(form_error(r.tr("rs.apIdv")));
        } else if !a.review {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(text_area(&r.rs_appeal))
                    .child(div().flex().justify_end().text_size(px(T_S)).font_features(tnum()).text_color(c(if n > APPEAL_MAX { BAD } else { MUTED })).child(format!("{n}/{APPEAL_MAX}"))),
            );
        }
        if let Some(why) = a.error.clone() {
            body = body.child(form_error(why));
        }
        if !needs_id && !a.review {
            body = body.child(div().text_size(px(T_S)).text_color(c(MUTED)).child(r.tr("rs.apOnce")));
        }
        let (cancel, go, shut, esc) = (this.clone(), this.clone(), this.clone(), this.clone());
        let mut foot = dialog_foot().child(Button::new("rs-ap-cancel", r.tr("common.cancel")).on_click(move |_, w, cx| {
            let _ = cancel.update(cx, |r, cx| leave_appeal(r, w, cx));
        }));
        foot = if needs_id {
            foot.child(Button::new("rs-ap-web", r.tr("rs.apOnRoblox")).primary().icon_end("external").on_click(move |_, w, cx| {
                let _ = go.update(cx, |r, _| {
                    r.rset.appeal = None;
                    open_status(r);
                });
                w.close_dialog(cx);
            }))
        } else {
            let can = a.ok.is_some() && !a.busy && (a.review || (n <= APPEAL_MAX && !typed.trim().is_empty()));
            foot.child(Button::new("rs-ap-go", r.tr("rs.apGo")).primary().disabled(!can).on_click(move |_, w, cx| {
                let _ = go.update(cx, |r, cx| send_appeal(r, w, cx));
            }))
        };
        esc_closes(framed(dialog, title, r.tr("common.close"), move |_, w, cx| {
            let _ = shut.update(cx, |r, cx| leave_appeal(r, w, cx));
        }), move |w, cx| {
            let _ = esc.update(cx, |r, cx| leave_appeal(r, w, cx));
        })
        .w(px(DIALOG_W))
        .entrance(gpui_kit::component::dialog::DialogEntrance::FadeSlide)
        .centered()
        // (A click beside it doesn't close it: that would throw away what was written.)
        .overlay_closable(false)
        .child(dialog_body(body))
        .footer(foot)
    });
    window.focus(&keys, cx);
}

/// Cancel, Esc and the ×: closed, asking first when something was written that isn't on its way.
fn leave_appeal(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let close = |r: &mut Root, window: &mut Window, cx: &mut Context<Root>| {
        r.rset.appeal = None;
        window.close_dialog(cx);
    };
    let busy = r.rset.appeal.as_ref().is_some_and(|a| a.busy);
    if !busy && !r.rs_appeal.read(cx).value().trim().is_empty() {
        r.ask_discard(window, cx, close);
    } else {
        close(r, window, cx);
    }
}

/// Roblox's limit for an appeal's words.
const APPEAL_MAX: usize = 1000;

/// Send: the appeal goes, the box closes and the list is read again; a refusal is said in the box (Roblox's 403: it
/// wants the identity checked first after all).
fn send_appeal(r: &mut Root, window: &mut Window, cx: &mut Context<Root>) {
    let Some((_, user, cookie)) = friends::signed(r) else { return };
    let message = r.rs_appeal.read(cx).value().trim().to_string();
    let Some(a) = r.rset.appeal.as_mut().filter(|a| !a.busy) else { return };
    a.busy = true;
    a.error = None;
    let (name, ty) = (a.of.name.clone(), a.ty.clone());
    let message = if a.review { String::new() } else { message };
    window.refresh();
    let rx = crate::requests::send_appeal(cookie, user, name, ty, message);
    cx.spawn_in(window, async move |this, cx| {
        let got = rx.await.unwrap_or_else(|_| Err(String::new()));
        let _ = this.update_in(cx, |r, window, cx| {
            if r.rset.of != user {
                return;
            }
            if r.rset.appeal.is_none() {
                return;
            }
            match got {
                Ok(()) => {
                    r.rset.appeal = None;
                    window.close_dialog(cx);
                    r.toast = Some((r.tr("rs.apSent"), "ok".into()));
                    // (Its state is Roblox's to say now: read again.)
                    r.rset.violations = None;
                    load_violations(r, cx);
                }
                Err(why) => {
                    let words = (why != "Roblox 403").then(|| r.i18n.tv("rs.apFailed", &[("why", crate::net::why_words(&r.i18n, &why).as_str())]));
                    if let Some(a) = r.rset.appeal.as_mut() {
                        a.busy = false;
                        match words {
                            None => a.ok = Some(false),
                            Some(w) => a.error = Some(w),
                        }
                    }
                }
            }
            window.refresh();
            cx.notify();
        });
    })
    .detach();
}

/// A day with its year, as the birthday row says one (this PC's clock).
fn date(root: &Root, secs: i64) -> String {
    let (y, m, d) = crate::time::civil((secs + crate::time::utc_offset_secs()).div_euclid(86_400));
    if root.i18n.lang != "en" { crate::lang::cur().dmy(d, m, y) } else { format!("{y}-{m:02}-{d:02}") }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Where the account is signed in, as Roblox's Settings › Security has it and Discord's Devices lays it out: this PC
/// first (Bloxkeep's own sign-in, with the Roblox windows opened from it: never logged out from here), then every other
/// place, the latest used first (ten, then Show more), each with Log out; old ones Roblox knows nothing of as one row;
/// at the foot, Log out of every other place.
fn places_card(root: &Root, cx: &mut Context<Root>) -> Div {
    let rs = &root.rset;
    let note = |text: String| div().px(px(20.)).py(px(18.)).text_size(px(T_M)).text_color(c(MUTED)).child(text);
    let card = surface().overflow_hidden().flex().flex_col();
    let p = match &rs.places {
        None => return card.child(note(root.tr("vis.reading"))),
        Some(Err(why)) => return card.child(note(root.i18n.tv("rs.placesFailed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]))),
        Some(Ok(p)) => p,
    };
    let leaving = !rs.leaving.is_empty();
    let now = now();
    let mut rows: Vec<AnyElement> = Vec::new();
    if let Some(t) = &p.this {
        let sub = (place(root, t), (p.here > 0).then(|| root.i18n.tn("rs.thisWindows", p.here as i64, &[])));
        rows.push(place_row(rows.len(), ("monitor", OK), root.tr("rs.thisDevice"), sub, Some(badge(root.tr("rs.inUse"), Tone::Ok).into_any_element())));
    }
    let shown = if rs.places_all { p.known.len() } else { p.known.len().min(10) };
    for (i, s) in p.known.iter().take(shown).enumerate() {
        let (what, at) = (device(root, s), place(root, s));
        let sub = (at.clone(), Some(crate::time::ago(now - s.last.unwrap_or(now), &root.i18n)));
        let token = s.token.clone();
        let title = root.tr("rs.logOutOneTitle");
        let text = root.i18n.tv("rs.logOutOne", &[("device", &what), ("place", &at)]);
        let out = Button::new(("rs-out", i), root.tr("rs.logOut"))
            .small()
            .quiet()
            .disabled(leaving)
            .on_click(cx.listener(move |r, _, window, cx| log_out(r, vec![token.clone()], title.clone(), text.clone(), window, cx)));
        let end = div().flex().items_center().gap(px(10.)).when(s.trusted, |d| d.child(badge(root.tr("rs.trusted"), Tone::Muted))).child(at_end(out));
        rows.push(place_row(rows.len(), (device_mark(s), TEXT_2), what, sub, Some(end.into_any_element())));
    }
    // Show more, and once all are out Show less (it folds back to the first 10).
    if p.known.len() > 10 {
        let all = rs.places_all;
        let words = if all { root.tr("gp.less") } else { root.i18n.tv("rs.placesMore", &[("n", &(p.known.len() - shown).to_string())]) };
        let more = Button::new("rs-places-more", words)
            .small()
            .quiet()
            .icon_end(if all { "chevronUp" } else { "chevronDown" })
            .on_click(cx.listener(move |r, _, _, cx| {
                r.rset.places_all = !all;
                cx.notify();
            }));
        rows.push(div().px(px(20.)).py(px(10.)).border_t_1().border_color(c(LINE)).flex().justify_center().child(more).into_any_element());
    }
    if !p.unknown.is_empty() {
        let n = p.unknown.len();
        let tokens: Vec<String> = p.unknown.iter().map(|s| s.token.clone()).collect();
        let title = root.i18n.tn("rs.logOutManyTitle", n as i64, &[]);
        let text = root.tr("rs.logOutUnknown");
        let out = Button::new("rs-out-unknown", root.tr("rs.logOut"))
            .small()
            .quiet()
            .disabled(leaving)
            .on_click(cx.listener(move |r, _, window, cx| log_out(r, tokens.clone(), title.clone(), text.clone(), window, cx)));
        rows.push(place_row(rows.len(), ("history", TEXT_2), root.i18n.tn("rs.unknownCount", n as i64, &[]), (root.tr("rs.unknownSub"), None), Some(at_end(out).into_any_element())));
    }
    let others: Vec<String> = p.known.iter().chain(&p.unknown).map(|s| s.token.clone()).collect();
    if rows.is_empty() {
        return card.child(note(root.tr("rs.placesNone")));
    }
    let foot = if others.is_empty() {
        div().px(px(20.)).py(px(14.)).border_t_1().border_color(c(LINE)).text_size(px(T_M)).text_color(c(MUTED)).child(root.tr("rs.onlyHere"))
    } else {
        let n = others.len();
        let title = root.i18n.tn("rs.logOutManyTitle", n as i64, &[]);
        let text = root.tr("rs.logOutOthers");
        div()
            .min_h(px(56.))
            .px(px(20.))
            .py(px(12.))
            .border_t_1()
            .border_color(c(LINE))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().flex_1().min_w_0().text_size(px(T_M)).line_height(px(18.)).text_color(c(MUTED)).child(root.tr("rs.othersNote")))
            .child(
                Button::new("rs-out-others", root.tr("rs.logOutAll"))
                    .small()
                    .danger()
                    .disabled(leaving)
                    .on_click(cx.listener(move |r, _, window, cx| log_out(r, others.clone(), title.clone(), text.clone(), window, cx))),
            )
    };
    card.children(rows).child(foot)
}

/// Sets one of the account's choices: privacy or not (trades: who or the least worth; privacy: online or joining),
/// to Roblox's word for it.
pub(super) type Pick = fn(&mut Root, bool, String, &mut Context<Root>);

/// Trades: who may send them and the least one must be worth (Roblox's words for each now, None unknown).
pub(super) fn trades_card(root: &Root, privacy: Option<&str>, value: Option<&str>, busy: bool, pick: Pick, cx: &mut Context<Root>) -> Div {
    let choice = |is_privacy: bool| {
        let (list, at): (&[(&str, i64)], Option<&str>) = if is_privacy { (&TRADE_PRIVACY, privacy) } else { (&TRADE_VALUE, value) };
        let items = list.iter().map(|(name, _)| (name.to_string(), root.tr(&format!("{}.{name}", if is_privacy { "rs.tp" } else { "rs.tv" })))).collect();
        let this = cx.entity().downgrade();
        choices(if is_privacy { "rs-tp" } else { "rs-tv" }, at.unwrap_or_default(), items, move |name, cx| {
            if busy {
                return;
            }
            let _ = this.update(cx, |r, cx| pick(r, is_privacy, name, cx));
        })
    };
    surface()
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(choice_row(0, ("repeat", ONLINE), root.tr("rs.tradeWho"), None, choice(true)))
        .child(choice_row(1, ("sliders", WARN), root.tr("rs.tradeValue"), Some(root.tr("rs.tradeValueSub")), choice(false)))
}

/// Privacy: who sees it online and who may join it, with the choices Roblox offers this account (None while read,
/// `failed` why the read failed); under each, what the picked one means (the line used to explain "No one" whatever
/// was picked, and read as if it were).
pub(super) fn privacy_card(root: &Root, vis: Option<(Option<&roblox::Choice>, Option<&roblox::Choice>)>, failed: Option<&str>, busy: bool, pick: Pick, cx: &mut Context<Root>) -> Div {
    let seen = |online: bool, choice: &roblox::Choice| {
        let items = choice.options.iter().map(|v| (v.clone(), vis_word(root, v))).collect();
        let this = cx.entity().downgrade();
        choices(if online { "rs-online" } else { "rs-join" }, &choice.now, items, move |v, cx| {
            if busy {
                return;
            }
            let _ = this.update(cx, |r, cx| pick(r, online, v, cx));
        })
    };
    let means = |online: bool, now: &str| -> Option<String> {
        let key = format!("{}.{now}", if online { "rs.onlineIs" } else { "rs.joinIs" });
        root.i18n.has(&key).then(|| root.tr(&key))
    };
    let note = |text: String| div().px(px(20.)).py(px(18.)).text_size(px(T_M)).text_color(c(MUTED)).child(text);
    surface().overflow_hidden().flex().flex_col().map(|d| match vis {
        None => d.child(note(match failed { Some(why) => root.i18n.tv("rs.visFailed", &[("why", why)]), None => root.tr("vis.reading") })),
        Some((online, join)) => {
            let rows: Vec<Div> = [(true, online), (false, join)]
                .into_iter()
                .filter_map(|(o, c)| c.filter(|c| !c.options.is_empty()).map(|c| (o, c)))
                .enumerate()
                .map(|(i, (o, ch))| choice_row(i, if o { ("eye", OK) } else { ("userGo", ONLINE) }, root.tr(if o { "rs.online" } else { "rs.join" }), means(o, &ch.now), seen(o, ch)))
                .collect();
            if rows.is_empty() { d.child(note(root.tr("rs.visNone"))) } else { d.children(rows) }
        }
    })
}

/// Content maturity as Roblox's Settings has it: the four levels (the ones Roblox offers this account), what the one
/// picked may contain, and, when a level needs an age check or a parent, that said with Roblox's own page. Where the
/// place's own age ratings decide (Vietnam), only Roblox's note.
fn maturity_card(root: &Root, busy: bool, viewer: Option<&crate::shell::AccountDto>, cx: &mut Context<Root>) -> Div {
    let rs = &root.rset;
    let note = |text: String| div().px(px(20.)).py(px(18.)).text_size(px(T_M)).text_color(c(MUTED)).child(text);
    let card = surface().overflow_hidden().flex().flex_col();
    let m = match &rs.maturity {
        None => return card.child(note(root.tr("vis.reading"))),
        Some(Err(why)) => return card.child(note(root.i18n.tv("rs.matFailed", &[("why", crate::net::why_words(&root.i18n, why).as_str())]))),
        Some(Ok(None)) => return card.child(note(root.tr("rs.matNone"))),
        Some(Ok(Some(m))) => m,
    };
    if m.local {
        return card.child(note(root.tr("rs.matLocal")));
    }
    let items = m.options.iter().map(|(v, _)| (v.clone(), root.tr(&format!("rs.mat.{v}")))).collect();
    let this = cx.entity().downgrade();
    let seg = choices("rs-maturity", &m.now, items, move |v, cx| {
        if busy {
            return;
        }
        let _ = this.update(cx, |r, cx| set_maturity(r, v, cx));
    });
    let means = format!("rs.matIs.{}", m.now);
    let id = viewer.map(|a| a.id.clone()).unwrap_or_default();
    let gate = rs.gated.as_ref().map(|(_, need)| {
        let words = if need.contains("Parent") || need == "Inherited" { root.tr("rs.matParent") } else { root.tr("rs.matVerify") };
        div()
            .px(px(20.))
            .py(px(12.))
            .border_t_1()
            .border_color(c(LINE))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().flex_1().min_w_0().text_size(px(T_M)).line_height(px(18.)).text_color(c(WARN)).child(words))
            .child(Button::new("rs-mat-verify", root.tr("rs.verify")).small().icon("external").on_click(cx.listener(move |r, _, _, _| r.send(Cmd::OpenWebsite { page: "settings".into(), place_id: 0, id: id.to_string() }))))
    });
    card.child(choice_row(0, ("shieldCheck", OK), root.tr("rs.matLevel"), Some(root.tr("rs.maturitySub")), seg))
        // (What the level picked may hold, from the words' own edge.)
        .when(root.i18n.has(&means), |d| d.child(div().pl(px(70.)).pr(px(20.)).pb(px(16.)).text_size(px(T_M)).line_height(px(18.)).text_color(c(TEXT_2)).child(root.tr(&means))))
    .children(gate)
}

/// The account's status as Roblox shows it to others (its presence): the words' key and their colour.
pub(super) fn roblox_presence(a: &crate::shell::AccountDto) -> (&'static str, u32) {
    match Some(a.presence_type()).filter(|t| !t.is_empty()) {
        Some("ingame") => ("rs.presence.playing", OK),
        Some("online" | "studio") => ("rs.presence.online", ONLINE),
        Some("offline") if !crate::pages::accounts::is_local(a) => ("rs.presence.offline", TEXT_2),
        Some("invisible") => ("rs.presence.invisible", TEXT_2),
        _ if crate::pages::accounts::is_local(a) => ("rs.presence.local", TEXT_2),
        _ => ("rs.presence.unknown", TEXT_2),
    }
}

/// A privacy choice in words: Roblox's word for it ("All", "FriendsAndFollowing"…), as its Settings page names it.
pub fn vis_word(root: &Root, v: &str) -> String {
    let key = format!("vis.{v}");
    if root.i18n.has(&key) { root.tr(&key) } else { v.to_string() }
}
