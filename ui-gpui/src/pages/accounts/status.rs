use super::*;
use bk_base::roblox::account_status::{Check, HumanCheck, Report, Session, overall};
use gpui_kit::component::WindowExt as _;
use std::time::Instant;

#[derive(Default)]
struct Cache {
    side: Option<String>,
    generation: u64,
    last: Option<Snapshot>,
}
impl Global for Cache {}

#[derive(Clone)]
struct Snapshot {
    id: String,
    user: i64,
    valid: Option<bool>,
    data: Report,
    started: Instant,
    checked: Option<i64>,
    busy: bool,
    expanded: bool,
    counts_loaded: bool,
}

impl Snapshot {
    fn matches(&self, a: &AccountDto) -> bool {
        self.id == a.id && self.user == a.user_id && self.valid == a.cookie_valid
    }
}

pub(crate) fn clear(cx: &mut App) {
    if cx.try_global::<Cache>().is_some() {
        let cache = cx.default_global::<Cache>();
        cache.generation = cache.generation.wrapping_add(1);
        cache.last = None;
        cache.side = None;
    }
}

fn load(root: &Root, id: &str, details: bool, refresh: bool, w: &mut Window, cx: &mut Context<Root>) {
    let Some(a) = root.accounts().iter().find(|a| a.id == id) else {
        return;
    };
    let cache = cx.default_global::<Cache>();
    if let Some(s) = cache.last.as_mut().filter(|s| s.matches(a)) {
        if s.busy {
            return;
        }
        if details {
            s.expanded = !s.expanded;
            if !s.expanded || s.counts_loaded || s.data.session != Session::Active {
                w.refresh();
                return;
            }
            s.busy = true;
        } else if !refresh && s.started.elapsed().as_secs() < 60 {
            return;
        }
    } else if details {
        return;
    }
    let user = a.user_id;
    if !details {
        let busy = a.cookie_valid != Some(false) && user > 0;
        cache.last = Some(Snapshot {
            id: id.to_string(),
            user,
            valid: a.cookie_valid,
            data: Report::default(),
            started: Instant::now(),
            checked: None,
            busy,
            expanded: false,
            counts_loaded: false,
        });
        if !busy {
            return;
        }
    }
    cache.generation = cache.generation.wrapping_add(1);
    let generation = cache.generation;
    #[cfg(feature = "shot")]
    if let Ok(mode) = std::env::var("BLOXKEEP_SHOT_ACCOUNT_STATUS") {
        let s = cache.last.as_mut().unwrap();
        s.data = Report {
            session: Session::Active,
            joined: Some(1667520000),
            banned: Some(false),
            terms_pending: Some(false),
            standing: Some((String::new(), None)),
            phone: Some(false),
            email: Some(true),
            two_step: Some(true),
            messages: Some(2),
            friends: Some(7),
        };
        s.busy = false;
        s.checked = Some(crate::time::now_secs());
        match mode.as_str() {
            "terms" => s.data.terms_pending = Some(true),
            "warning" => s.data.standing = Some(("Warning".into(), None)),
            "banned" => {
                s.data.banned = Some(true);
                s.data.standing = Some(("Ban 1 Day".into(), Some(crate::time::now_secs() + 1200)));
            }
            "held" => s.data.standing = Some(("Ban 1 Day".into(), Some(crate::time::now_secs() + 1200))),
            "partial" => {
                s.data.two_step = None;
                s.data.terms_pending = None;
                s.data.standing = None;
            }
            "refused" => {
                s.data = Report {
                    session: Session::Refused,
                    ..Default::default()
                }
            }
            "network" => s.data = Report::default(),
            "limited" => {
                s.data = Report {
                    session: Session::Limited,
                    ..Default::default()
                }
            }
            "loading" => {
                s.busy = true;
                s.data = Report::default();
                s.checked = None;
            }
            "details" => {
                s.expanded = true;
                s.counts_loaded = true;
            }
            _ => {}
        }
        w.refresh();
        return;
    }
    let (preview, result) = crate::catalog::account_status(id.to_string(), user, details);
    w.refresh();
    cx.spawn_in(w, async move |this, cx| {
        for (rx, done) in [(preview, false), (result, true)] {
            let data = match rx.await {
                Ok(data) => data,
                Err(_) if !done => continue,
                Err(_) => Report::default(),
            };
            let ok = this.update_in(cx, |r, w, cx| {
                let cache = cx.default_global::<Cache>();
                if cache.generation != generation {
                    return false;
                }
                let Some(s) = cache.last.as_mut() else { return false };
                if !r.accounts().iter().any(|a| s.matches(a)) {
                    cache.last = None;
                    w.refresh();
                    return false;
                }
                if details {
                    s.counts_loaded = true;
                    s.data.messages = data.messages;
                    s.data.friends = data.friends;
                    if data.session != Session::Active {
                        s.data = data;
                    }
                } else {
                    s.data = data;
                }
                if done {
                    s.busy = false;
                    s.checked = Some(crate::time::now_secs());
                }
                w.refresh();
                cx.notify();
                true
            });
            if !matches!(ok, Ok(true)) {
                break;
            }
        }
    })
    .detach();
}

fn row(mark: &'static str, title: String, value: String, tone: u32) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(10.))
        .min_h(px(33.))
        .py(px(5.))
        .text_size(px(T_M))
        .text_color(c(TEXT_2))
        .child(icon2(mark, 16., c(MUTED), c(FACE)))
        .child(div().flex_1().min_w_0().child(title))
        .child(
            div()
                .max_w(relative(0.55))
                .text_right()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tone))
                .child(value),
        )
}

fn group() -> Div {
    div()
        .w_full()
        .px(px(14.))
        .py(px(3.))
        .rounded(px(R_L))
        .bg(ca(TEXT, 0.045))
        .border_1()
        .border_color(ca(TEXT, 0.07))
        .flex()
        .flex_col()
}

fn rule() -> Div {
    div().ml(px(26.)).h(px(1.)).bg(ca(TEXT, 0.075))
}

fn stamp(t: i64) -> String {
    let (y, m, d) = crate::time::civil(t.div_euclid(86400));
    crate::lang::cur().dmy(d, m, y)
}

pub(crate) fn open(root: &mut Root, id: String, window: &mut Window, cx: &mut Context<Root>) {
    want_strips(root, cx);
    load(root, &id, false, false, window, cx);
    let this = cx.weak_entity();
    window.open_dialog(cx, move |dialog, w, cx| {
        let Some(root) = this.upgrade() else { return dialog };
        let r = root.read(cx);
        let frame = framed(dialog, r.tr("m.status"), r.tr("common.close"), |_, w, cx| w.close_dialog(cx))
            .centered()
            .w(px((f32::from(w.viewport_size().width) - 32.).clamp(280., 476.)));
        let Some(a) = r.accounts().iter().find(|a| a.id == id).cloned() else {
            return frame.child(dialog_body(div().child(r.tr("es.unknown"))));
        };
        let Some(s) = cx.try_global::<Cache>().and_then(|g| g.last.clone()).filter(|s| s.matches(&a)) else {
            let owner = this.clone();
            let key = id.clone();
            return frame.child(dialog_body(
                Button::new("status-reload", r.tr("fr.refresh"))
                    .icon("refresh")
                    .on_click(move |_, w, cx| {
                        let _ = owner.update(cx, |r, cx| load(r, &key, false, true, w, cx));
                        w.refresh();
                    }),
            ));
        };
        let hidden = r.state.hide_names;
        let pic = a
            .avatar_url
            .as_deref()
            .filter(|_| !hidden)
            .and_then(|url| images::pic_sq(url, 52., cx));
        let r = root.read(cx);
        let name = label(&a);
        let avatar = match pic {
            Some(src) => div()
                .size(px(52.))
                .flex_none()
                .rounded(px(R_PANEL))
                .overflow_hidden()
                .bg(c(RAISED_2))
                .child(img(src).size_full().object_fit(ObjectFit::Cover)),
            None => super::letter_tile(&name, &a.id, 52.),
        };
        let sub = if hidden {
            String::new()
        } else {
            let mut parts = Vec::new();
            if !a.username.is_empty() && a.username != name {
                parts.push(format!("@{}", a.username));
            }
            if a.user_id > 0 {
                parts.push(format!("ID {}", a.user_id));
            }
            parts.join("    ")
        };
        let head = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.))
            .pb(px(3.))
            .child(avatar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(T_GROUP))
                            .text_color(c(TEXT))
                            .child(name),
                    )
                    .when(!sub.is_empty(), |d| {
                        d.child(div().truncate().text_size(px(T_S)).text_color(c(MUTED)).child(sub))
                    }),
            )
            .when(a.is_main, |d| d.child(badge(r.tr("card.main"), Tone::Muted)))
            .when(a.realm == "vng", |d| d.child(badge("VNG", Tone::Muted)));
        let body = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(head)
            .child(report(r, &a, &s, &this, false));
        let owner = this.clone();
        let key = id.clone();
        let refresh = IconButton::new("status-refresh", "refresh")
            .size(H_L)
            .round()
            .tip(r.tr(if a.cookie_valid == Some(false) { "m.check" } else { "fr.refresh" }))
            .disabled(s.busy)
            .on_click(move |_, w, cx| {
                let _ = owner.update(cx, |r, cx| {
                    if r.accounts().iter().any(|a| a.id == key && a.cookie_valid == Some(false)) {
                        w.close_dialog(cx);
                        super::check_accounts(r, vec![key.clone()], cx);
                    } else {
                        load(r, &key, false, true, w, cx);
                    }
                });
            });
        let mut foot = dialog_foot().child(refresh).child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(T_S))
                .text_color(c(MUTED))
                .when(s.busy, |d| d.child(spinner(15., c(FACE))))
                .when(!s.busy, |d| {
                    d.child(s.checked.map(|t| crate::time::day_time(t)).unwrap_or_default())
                }),
        );
        foot = foot.children(profile(r, &a, &this, true));
        if a.realm != "vng" {
            let owner = this.clone();
            let key = id.clone();
            foot = foot.child(
                Button::new("status-open", r.tr("rs.statusOpen"))
                    .icon_end("external")
                    .tint()
                    .on_click(move |_, w, cx| {
                        w.close_dialog(cx);
                        let _ = owner.update(cx, |r, cx| r.ask_typed::<()>(Cmd::OpenAppeal { id: key.clone() }, cx, |_, _| {}));
                    }),
            );
        }
        frame.child(dialog_body(body)).footer(foot)
    });
}

// A shortcut never selects the card or bubbles into its double-click-to-play action.
pub(super) fn shortcut(root: &Root, a: &AccountDto, at: &str, size: f32, cx: &mut Context<Root>) -> Div {
    let id = id_of(a);
    no_pick(
        IconButton::new(SharedString::from(format!("{at}-status-{id}")), "shieldCheck")
            .size(size)
            .tip(root.tr("m.status"))
            .on_click(cx.listener(move |r, _, window, cx| {
                cx.stop_propagation();
                open(r, id.clone(), window, cx);
            })),
    )
}

/// Only an explicit tab click asks for a report. Hovering, scrolling and
/// switching to another account can't start a request or show the last user's data.
pub(super) fn panel(r: &Root, a: &AccountDto, cx: &mut Context<Root>) -> (Div, Option<Div>) {
    let snap = cx
        .try_global::<Cache>()
        .filter(|g| g.side.as_deref() == Some(a.id.as_str()))
        .and_then(|g| g.last.as_ref())
        .filter(|s| s.matches(a))
        .cloned();
    let info = snap.is_some();
    let key = id_of(a);
    let mut tabs = div()
        .relative()
        .child(flow_from("detail-tabs"))
        .w_full()
        .flex()
        .items_center()
        .gap(px(3.))
        .p(px(3.))
        .bg(c(INSET))
        .rounded(px(R_M));
    for (is_status, icon_name, label) in [(false, "activity", "alog.title"), (true, "shieldCheck", "m.status")] {
        let chosen = info == is_status;
        let id = key.clone();
        let color = if chosen { crate::theme::on_text() } else { c(TEXT_2) };
        let tab = segment(if is_status { "detail-status" } else { "detail-activity" }, chosen)
            .flex_1()
            .min_w_0()
            .justify_center()
            .h(px(H_L - 6.))
            .gap(px(6.))
            .text_size(px(T_S))
            .child(icon(icon_name, 14., color))
            .child(div().min_w_0().truncate().child(r.tr(label)))
            .on_click(cx.listener(move |r, _, w, cx| {
                if chosen {
                    return;
                }
                cx.default_global::<Cache>().side = is_status.then(|| id.clone());
                if is_status {
                    load(r, &id, false, false, w, cx);
                }
                cx.notify();
            }));
        tabs = tabs.child(tab);
    }
    let tabs = tabs.child(flow_to());
    let body = snap.map(|s| {
        let owner = cx.weak_entity();
        let key = id_of(a);
        let refresh = IconButton::new("side-refresh", "refresh")
            .round()
            .size(H_S)
            .disabled(s.busy)
            .tip(r.tr(if a.cookie_valid == Some(false) { "m.check" } else { "fr.refresh" }))
            .on_click(cx.listener(move |r, _, w, cx| {
                if r.accounts().iter().any(|a| a.id == key && a.cookie_valid == Some(false)) {
                    super::check_accounts(r, vec![key.clone()], cx);
                } else {
                    load(r, &key, false, true, w, cx);
                }
                cx.notify();
            }));
        let id = id_of(a);
        let meta = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(T_S))
            .text_color(c(MUTED))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(!r.state.hide_names && a.user_id > 0, |d| d.child(format!("ID {}", a.user_id))),
            )
            .when(s.busy, |d| d.child(spinner(14., c(FACE))))
            .when(!s.busy, |d| d.child(s.checked.map(crate::time::day_time).unwrap_or_default()))
            .child(refresh);
        let more = Button::new("side-status-full", r.tr("gp.more"))
            .small()
            .tint()
            .icon_end("chevronRight")
            .on_click(cx.listener(move |r, _, w, cx| open(r, id.clone(), w, cx)));
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(meta)
            .child(report(r, a, &s, &owner, true))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .children(profile(r, a, &owner, false))
                    .child(more),
            )
    });
    (tabs, body)
}

fn profile(r: &Root, a: &AccountDto, owner: &WeakEntity<Root>, dialog: bool) -> Option<AnyElement> {
    if a.user_id <= 0 || r.state.hide_names || a.cookie_valid == Some(false) {
        return None;
    }
    let owner = (*owner).clone();
    let id = id_of(a);
    Some(
        Button::new(if dialog { "status-profile" } else { "side-profile" }, r.tr("nav.profile"))
            .small()
            .quiet()
            .icon("user")
            .on_click(move |_, w, cx| {
                if dialog {
                    w.close_dialog(cx);
                }
                let _ = owner.update(cx, |r, cx| {
                    if r.state.hide_names || !r.accounts().iter().any(|a| a.id == id) {
                        return;
                    }
                    r.go(crate::pages::Page::Games);
                    crate::pages::tabs::open(r, id.clone());
                    crate::pages::profile::show_own(r);
                    cx.notify();
                });
            })
            .into_any_element(),
    )
}

/// Cache one sum per play history snapshot. An open session contributes only
/// through the snapshot's timestamp. Clip stays spanning the week boundary.
fn week_time(r: &Root, id: &str) -> Option<i64> {
    let raw = r.games.history.as_ref()?;
    thread_local! {
        static LAST: std::cell::RefCell<Option<(u64, String, i64)>> = const { std::cell::RefCell::new(None) };
    }
    LAST.with(|cache| {
        if let Some((ver, key, total)) = &*cache.borrow()
            && *ver == r.played_ver
            && key == id
        {
            return Some(*total);
        }
        let week = raw.now - 7 * 86_400_000;
        let seconds = raw
            .sessions
            .iter()
            .filter(|s| s.account == id)
            .map(|s| {
                let end = s.end.unwrap_or(raw.now).min(raw.now);
                (end - s.start.max(week)).max(0)
            })
            .sum::<i64>()
            / 1000;
        *cache.borrow_mut() = Some((r.played_ver, id.to_owned(), seconds));
        Some(seconds)
    })
}

fn metrics(r: &Root, a: &AccountDto, inline: bool) -> Div {
    let duration = |n: Option<i64>| n.map(|s| crate::pages::stats::played(r, s)).unwrap_or_else(|| "—".into());
    let mut strip = div()
        .w_full()
        .flex()
        .items_center()
        .rounded(px(R_L))
        .py(px(10.))
        .bg(ca(FACE, 0.075));
    for (i, (mark, label, value)) in [
        ("robux", "Robux".to_owned(), robux_of(a).unwrap_or_else(|| "—".into())),
        ("clock", r.tr("stats.period.1"), duration(today_totals(&a.id).map(|x| x.0))),
        ("calendar", r.tr("dc.days.7"), duration(week_time(r, &a.id))),
    ]
    .into_iter()
    .enumerate()
    {
        if i == 0 && inline {
            continue;
        }
        if i > usize::from(inline) {
            strip = strip.child(div().h(px(28.)).w(px(1.)).bg(ca(TEXT, 0.1)));
        }
        strip = strip.child(
            div()
                .flex_1()
                .min_w_0()
                .px(px(4.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(3.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(T_S))
                        .text_color(c(TEXT_2))
                        .child(icon(mark, 13., c(FACE)))
                        .child(label),
                )
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(T_M))
                        .font_features(tnum())
                        .text_color(c(TEXT))
                        .child(value),
                ),
        );
    }
    strip
}

fn human_check(a: &AccountDto) -> HumanCheck {
    #[cfg(feature = "shot")]
    match std::env::var("BLOXKEEP_SHOT_ACCOUNT_STATUS").as_deref() {
        Ok("challenge") => return HumanCheck::Required,
        Ok("offline") => return HumanCheck::NoWindow,
        Ok("good" | "terms" | "banned") => return HumanCheck::InGame,
        _ => {}
    }
    if held(a) || super::waits_on_check(a) {
        HumanCheck::Required
    } else if !is_local(a) {
        HumanCheck::NoWindow
    } else if a.conn() == "ingame" {
        HumanCheck::InGame
    } else {
        HumanCheck::Unknown
    }
}

fn check_colour(check: Check) -> u32 {
    match check {
        Check::Clear => OK,
        Check::Attention => WARN,
        Check::Blocked => BAD,
        Check::Unknown | Check::NotApplicable => MUTED,
    }
}

/// Segments represent the rows below in order, not a risk score. When
/// there is no local game, the human check is labelled but not scored.
fn checks_card(r: &Root, a: &AccountDto, s: &Snapshot, inline: bool) -> Div {
    let data = &s.data;
    let human = human_check(a);
    let expired = a.cookie_valid == Some(false);
    let checks = data.checks(expired, a.banned, human);
    let checking = s.busy && !s.expanded;
    let outcome = overall(&checks);
    let (title, mark) = match outcome {
        Check::Blocked if checks[1] == Check::Blocked => ("status.blocked", "alert"),
        Check::Blocked => ("card.expired", "key"),
        Check::Attention => ("status.attention", "alert"),
        Check::Clear => ("status.good", "check"),
        _ if checking => ("status.checking", "clock"),
        _ if data.session == Session::Limited => ("status.throttled", "clock"),
        _ if data.session == Session::Unknown => ("status.unavailable", "info"),
        _ => ("status.incomplete", "info"),
    };
    let tone = check_colour(outcome);
    let passed = checks.iter().filter(|&&c| c == Check::Clear).count();
    let mut meter = div().flex_none().flex().items_center().gap(px(3.));
    let mut total = 0;
    for check in checks {
        if check == Check::NotApplicable {
            continue;
        }
        total += 1;
        let fill = if check == Check::Unknown {
            ca(TEXT, 0.15)
        } else {
            c(check_colour(check))
        };
        meter = meter.child(div().rounded_full().h(px(5.)).w(px(if inline { 9. } else { 14. })).bg(fill));
    }
    let head = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(12.))
        .py(px(10.))
        .bg(ca(tone, 0.11))
        .child(
            div()
                .flex_none()
                .size(px(22.))
                .rounded_full()
                .bg(ca(tone, 0.17))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(mark, 15., c(tone))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_size(px(if inline { T_S } else { T_M }))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(if tone == MUTED { TEXT_2 } else { tone }))
                .child(r.tr(title)),
        )
        // (Banned: how many of the other checks passed says nothing any more.)
        .when(!a.banned, |d| {
            d.child(
                div()
                    .flex_none()
                    .font_features(tnum())
                    .text_size(px(T_S))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c(TEXT_2))
                    .child(format!("{passed}/{total}")),
            )
            .child(meter)
        });

    let pending = || if checking { "…".to_owned() } else { r.tr("es.unknown") };
    let session = match checks[0] {
        Check::Blocked => r.tr("card.expired"),
        Check::Clear => r.tr("status.active"),
        Check::Attention => r.tr("status.refused"),
        _ if data.session == Session::Limited => r.tr("status.throttled"),
        _ => pending(),
    };
    let ban = match checks[1] {
        Check::Blocked => r.tr("card.banned"),
        Check::Clear => r.tr("status.clean"),
        Check::Attention => r.tr("status.review"),
        _ => pending(),
    };
    let standing = match &data.standing {
        Some((kind, until)) if !kind.is_empty() => {
            let suffix = until
                .map(|t| format!(", {}", r.i18n.tv("rs.statusEnds", &[("t", &crate::time::day_time(t))])))
                .unwrap_or_default();
            format!("{kind}{suffix}")
        }
        _ if checks[2] == Check::Clear => r.tr("rs.statusGood"),
        _ => pending(),
    };
    let terms = match data.terms_pending {
        Some(true) => r.tr("status.review"),
        Some(false) => r.tr("status.noTerms"),
        None => pending(),
    };
    let verification = r.tr(match human {
        HumanCheck::NoWindow => "status.noWindow",
        HumanCheck::Required => "status.required",
        HumanCheck::InGame => "status.inGame",
        HumanCheck::Unknown => "es.unknown",
    });

    let mut rows = div().w_full().px(px(12.)).py(px(3.)).flex().flex_col();
    for (i, (symbol, label, value)) in [
        ("key", "status.session", session),
        ("shield", "status.ban", ban),
        ("shieldCheck", "status.standing", standing),
        ("book", "status.terms", terms),
        ("user", "status.human", verification),
    ]
    .into_iter()
    .enumerate()
    {
        if i > 0 {
            rows = rows.child(rule());
        }
        let check = checks[i];
        let ink = check_colour(check);
        rows = rows.child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_h(px(32.))
                .py(px(4.))
                .child(icon(symbol, 15., c(MUTED)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal()
                        .text_size(px(if inline { T_S } else { T_M }))
                        .text_color(c(TEXT_2))
                        .child(r.tr(label)),
                )
                .child(
                    div()
                        .max_w(relative(0.55))
                        .text_right()
                        .whitespace_normal()
                        .text_size(px(T_S))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(ink))
                        .when(matches!(check, Check::Attention | Check::Blocked), |d| {
                            d.bg(ca(ink, 0.11)).rounded(px(R_XS)).px(px(7.)).py(px(2.))
                        })
                        .child(value),
                ),
        );
    }
    div()
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .rounded(px(R_L))
        .overflow_hidden()
        .border_1()
        .border_color(ca(tone, 0.23))
        .bg(ca(TEXT, 0.035))
        .child(head)
        .child(rows)
}

fn report(r: &Root, a: &AccountDto, s: &Snapshot, this: &WeakEntity<Root>, inline: bool) -> Div {
    let data = &s.data;
    let active = data.session == Session::Active;
    let pending = || if s.busy { "…".to_string() } else { r.tr("es.unknown") };
    let mut body = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(checks_card(r, a, s, inline))
        .child(metrics(r, a, inline));
    if !inline {
        let cap = fps_limit(a).or_else(|| (a.fps_cap > 0).then_some(i64::from(a.fps_cap)));
        let flags = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(div().text_size(px(T_S)).text_color(c(TEXT_2)).child(r.tr("m.autoRejoin")))
            .child(badge(r.tr(if rejoin_on(a) { "pill.on" } else { "pill.off" }), Tone::Muted))
            .when_some(cap, |d, f| d.child(badge(format!("{f} FPS"), Tone::Muted)));

        body = body.child(flags);
    }
    if active || s.busy {
        let security = |mark, title, value: Option<bool>, toggle| {
            let (state, tone) = match value {
                Some(true) => (r.tr(if toggle { "rs.tsIsOn" } else { "rs.verified" }), OK),
                Some(false) => (r.tr(if toggle { "rs.tsIsOff" } else { "rs.unverified" }), TEXT_2),
                None => (pending(), MUTED),
            };
            row(mark, r.tr(title), state, tone)
        };
        body = body.child(
            group()
                .child(security("lock", "rs.ts", data.two_step, true))
                .child(rule())
                .child(security("message", "rs.email", data.email, false))
                .child(rule())
                .child(security("user", "rs.phone", data.phone, false)),
        );
        let owner = (*this).clone();
        let key = id_of(a);
        let expand = Button::new("status-details", r.tr("set.details"))
            .quiet()
            .small()
            .icon_end(if s.expanded { "chevronUp" } else { "chevronDown" })
            .disabled(s.busy)
            .on_click(move |_, w, cx| {
                let _ = owner.update(cx, |r, cx| {
                    load(r, &key, true, false, w, cx);
                    cx.notify();
                });
            });
        let joined = data.joined.map(|t| {
            let age = r
                .i18n
                .tv("rc.s.cal.days", &[("n", &thousands((crate::time::now_secs() - t).max(0) / 86_400))]);
            let separator = if inline { "\n" } else { ", " };
            format!("{}  {}{separator}{age}", r.tr("tabs.vngJoined"), stamp(t))
        });
        let mut more = div().w_full().flex().flex_col().gap(px(4.)).child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(8.))
                .when(joined.is_some(), |d| d.child(icon("calendar", 15., c(MUTED))))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .whitespace_normal()
                        .text_size(px(T_S))
                        .text_color(c(TEXT_2))
                        .child(joined.unwrap_or_default()),
                )
                .child(expand),
        );
        if s.expanded {
            let count = |n: Option<i64>| n.map(|n| n.to_string()).unwrap_or_else(pending);
            more = more.child(
                group()
                    .child(row("userPlus", r.tr("status.friends"), count(data.friends), TEXT))
                    .child(rule())
                    .child(row("message", r.tr("status.messages"), count(data.messages), TEXT)),
            );
            if !inline {
                let mut local = group().child(row(
                    "history",
                    r.tr("ui.lastOpen"),
                    a.last_used
                        .map(|v| crate::time::day_time(v.unix_secs()))
                        .unwrap_or_else(|| r.tr("card.never")),
                    TEXT,
                ));
                if !r.state.hide_names && !a.display_name.is_empty() && a.display_name != label(a) {
                    local = local
                        .child(rule())
                        .child(row("user", r.tr("rs.displayName"), a.display_name.clone(), TEXT));
                }
                if !r.state.hide_names && !a.group.is_empty() {
                    local = local.child(rule()).child(row("users", r.tr("am.group"), a.group.clone(), TEXT));
                }
                if let Some(game) = shown_game(r, a) {
                    local = local.child(rule()).child(row(
                        "gamepad",
                        r.tr(if game.now { "acc.nowPlaying" } else { "acc.lastGame" }),
                        game.name,
                        TEXT,
                    ));
                }
                more = more.child(local);
            }
        }
        body = body.child(more);
    } else {
        let note = if data.session == Session::Limited {
            "status.limited"
        } else if data.session == Session::Refused {
            "status.check"
        } else {
            "status.network"
        };
        if a.cookie_valid != Some(false) {
            body = body.child(
                div()
                    .w_full()
                    .flex()
                    .gap(px(8.))
                    .items_start()
                    .text_color(c(TEXT_2))
                    .text_size(px(T_M))
                    .child(div().flex_none().pt(px(2.)).child(icon("info", 16., c(WARN))))
                    .child(div().flex_1().min_w_0().whitespace_normal().line_height(px(20.)).child(r.tr(note))),
            );
        }
    }
    body
}
